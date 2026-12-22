use app::http::handlers::stream::{self, rewrite_playlist};
use app::models::{Track, TrackStatus, User};
use laravel::model::create;
use laravel::storage;
use laravel::testing::prelude::*;
use laravel::url;

async fn ready_track() -> laravel::Result<Track> {
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "Song",
        status: TrackStatus::Ready,
        duration_ms: 30_000,
    })
    .await?;

    storage::put(
        &track.hls_master_key(),
        "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=140800\n128k/index.m3u8\n",
    )
    .await?;
    storage::put(
        &format!("{}/128k/index.m3u8", track.hls_dir()),
        "#EXTM3U\n#EXTINF:6.0,\nseg_000.ts\n#EXT-X-ENDLIST\n",
    )
    .await?;
    storage::put(&format!("{}/128k/seg_000.ts", track.hls_dir()), "ts").await?;
    Ok(track)
}

#[laravel::test]
async fn rewriting_keeps_tags_and_replaces_uris(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let out = rewrite_playlist("#EXTM3U\n#EXTINF:6.0,\nseg_000.ts\n", async |line| {
        Ok(format!("SIGNED({line})"))
    })
    .await?;
    assert_eq!(out, "#EXTM3U\n#EXTINF:6.0,\nSIGNED(seg_000.ts)\n");
    Ok(())
}

#[laravel::test]
async fn a_listener_gets_a_signed_link_for_a_ready_track(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let track = ready_track().await?;
    let listener = User::factory().create().await?;

    app.get(format!("/api/v1/tracks/{}/stream", track.id))
        .acting_as(&listener)
        .await
        .assert_ok()
        .assert_json_path("expires_in", 7200);
    Ok(())
}

#[laravel::test]
async fn a_processing_track_cannot_be_streamed(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "WIP",
        status: TrackStatus::Processing
    })
    .await?;

    app.get(format!("/api/v1/tracks/{}/stream", track.id))
        .acting_as(&artist)
        .await
        .assert_status(409);
    Ok(())
}

#[laravel::test]
async fn playlists_without_a_valid_signature_are_forbidden(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let track = ready_track().await?;

    app.get(format!("/api/v1/stream/{}/master.m3u8", track.id))
        .await
        .assert_status(403);
    app.get(format!("/api/v1/stream/{}/128k/index.m3u8?signature=forged", track.id))
        .await
        .assert_status(403);
    Ok(())
}

#[laravel::test]
async fn a_signed_master_playlist_points_at_signed_variants(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let track = ready_track().await?;
    let link = url::temporary_signed_route(stream::master, 1.hours(), track.id)?;

    let response = app.get(&link).await;
    response
        .assert_ok()
        .assert_header("content-type", "application/vnd.apple.mpegurl");

    let body = response.text();
    assert!(body.contains(&format!("/api/v1/stream/{}/128k/index.m3u8?", track.id)));
    assert!(body.contains("signature="));
    assert!(body.contains("#EXT-X-STREAM-INF"));
    Ok(())
}

#[laravel::test]
async fn an_expired_link_stops_working(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let track = ready_track().await?;
    let link = url::temporary_signed_route(stream::master, 1.hours(), track.id)?;

    app.travel(2.hours());

    app.get(&link).await.assert_status(403);
    Ok(())
}

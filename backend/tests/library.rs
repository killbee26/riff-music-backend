use std::time::Duration;

use app::models::{Track, TrackStatus, User};
use laravel::model::create;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn ready(artist: &User, title: &str) -> laravel::Result<Track> {
    // UUIDv7 sorts by time; a tiny pause guarantees distinct milliseconds.
    tokio::time::sleep(Duration::from_millis(3)).await;
    create!(Track {
        artist_id: artist.id,
        title: title,
        status: TrackStatus::Ready,
        duration_ms: 1000
    })
    .await
}

fn json_of(text: String) -> Value {
    serde_json::from_str(&text).expect("valid JSON")
}

#[laravel::test]
async fn the_feed_pages_newest_first_and_hides_unfinished_tracks(app: Application) -> laravel::Result<()> {
    let artist = User::factory().artist().create().await?;
    let listener = User::factory().create().await?;
    let a = ready(&artist, "A").await?;
    let b = ready(&artist, "B").await?;
    let c = ready(&artist, "C").await?;
    create!(Track {
        artist_id: artist.id,
        title: "WIP",
        status: TrackStatus::Processing
    })
    .await?;

    let page1 = json_of(
        app.get("/api/v1/tracks?limit=2")
            .acting_as(&listener)
            .await
            .assert_ok()
            .text(),
    );
    let ids: Vec<&str> = page1["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [c.id.to_string(), b.id.to_string()]);
    let cursor = page1["next_cursor"].as_str().expect("has a next page");

    let page2 = json_of(
        app.get(format!("/api/v1/tracks?limit=2&cursor={cursor}"))
            .acting_as(&listener)
            .await
            .assert_ok()
            .text(),
    );
    assert_eq!(page2["data"][0]["id"].as_str().unwrap(), a.id.to_string());
    assert!(page2["next_cursor"].is_null());
    Ok(())
}

#[laravel::test]
async fn liking_is_idempotent(app: Application) -> laravel::Result<()> {
    let artist = User::factory().artist().create().await?;
    let listener = User::factory().create().await?;
    let track = ready(&artist, "Song").await?;
    let url = format!("/api/v1/tracks/{}/like", track.id);

    app.put(&url).acting_as(&listener).await.assert_status(204);
    app.put(&url).acting_as(&listener).await.assert_status(204);
    app.assert_database_count("likes", 1).await;

    app.delete(&url).acting_as(&listener).await.assert_status(204);
    app.delete(&url).acting_as(&listener).await.assert_status(204);
    app.assert_database_count("likes", 0).await;
    Ok(())
}

#[laravel::test]
async fn unfinished_tracks_cannot_be_liked(app: Application) -> laravel::Result<()> {
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "WIP",
        status: TrackStatus::Processing
    })
    .await?;

    app.put(format!("/api/v1/tracks/{}/like", track.id))
        .acting_as(&artist)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn playlists_add_reorder_and_stay_private(app: Application) -> laravel::Result<()> {
    let artist = User::factory().artist().create().await?;
    let owner = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let one = ready(&artist, "One").await?;
    let two = ready(&artist, "Two").await?;

    let created = json_of(
        app.post("/api/v1/playlists")
            .acting_as(&owner)
            .json(json!({ "name": "Mix" }))
            .await
            .assert_status(201)
            .text(),
    );
    let pid = created["id"].as_str().unwrap().to_string();
    let tracks_url = format!("/api/v1/playlists/{pid}/tracks");

    app.post(&tracks_url)
        .acting_as(&owner)
        .json(json!({ "track_id": one.id }))
        .await
        .assert_status(204);
    app.post(&tracks_url)
        .acting_as(&owner)
        .json(json!({ "track_id": two.id }))
        .await
        .assert_status(204);
    app.post(&tracks_url)
        .acting_as(&owner)
        .json(json!({ "track_id": two.id }))
        .await
        .assert_status(204); // duplicate: no-op
    app.assert_database_count("playlist_tracks", 2).await;

    // Swap the two tracks (positions collide mid-transaction → deferrable constraint).
    app.put(format!("/api/v1/playlists/{pid}/order"))
        .acting_as(&owner)
        .json(json!({ "track_ids": [two.id, one.id] }))
        .await
        .assert_status(204);

    let shown = json_of(
        app.get(format!("/api/v1/playlists/{pid}"))
            .acting_as(&owner)
            .await
            .assert_ok()
            .text(),
    );
    assert_eq!(shown["tracks"][0]["title"], "Two");
    assert_eq!(shown["tracks"][1]["title"], "One");

    // A stale or incomplete order is rejected.
    app.put(format!("/api/v1/playlists/{pid}/order"))
        .acting_as(&owner)
        .json(json!({ "track_ids": [one.id] }))
        .await
        .assert_status(422);

    // Other users can't see it.
    app.get(format!("/api/v1/playlists/{pid}"))
        .acting_as(&stranger)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn an_invalid_cursor_is_rejected_not_a_server_error(app: Application) -> laravel::Result<()> {
    let listener = User::factory().create().await?;
    let status = app
        .get("/api/v1/tracks?cursor=not-a-uuid")
        .acting_as(&listener)
        .await
        .status();
    assert!(status == 400 || status == 422, "got {status}");
    let _ = Uuid::nil(); // keeps the import used
    Ok(())
}

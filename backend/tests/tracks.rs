use app::jobs::transcode_track::TranscodeTrack;
use app::models::{Track, User};
use laravel::model::create;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_listener_cannot_create_tracks(app: Application) -> laravel::Result<()> {
    let listener = User::factory().create().await?;

    app.post("/api/v1/tracks")
        .acting_as(&listener)
        .json(json!({ "title": "Nope" }))
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test]
async fn an_artist_gets_a_presigned_upload_url(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let artist = User::factory().artist().create().await?;

    app.post("/api/v1/tracks")
        .acting_as(&artist)
        .json(json!({ "title": "  First Song  " }))
        .await
        .assert_status(201)
        .assert_json_path("track.title", "First Song")
        .assert_json_path("track.status", "pending_upload");

    app.assert_database_count("tracks", 1).await;
    Ok(())
}

#[laravel::test]
async fn completing_without_a_file_is_rejected(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "Song"
    })
    .await?;

    app.post(format!("/api/v1/tracks/{}/complete", track.id))
        .acting_as(&artist)
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn completing_twice_queues_exactly_one_job(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let queue = queue::fake();
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "Song"
    })
    .await?;
    storage::put(&track.source_key(), "fake audio bytes").await?;

    for _ in 0..2 {
        app.post(format!("/api/v1/tracks/{}/complete", track.id))
            .acting_as(&artist)
            .await
            .assert_ok()
            .assert_json_path("status", "processing");
    }

    queue.assert_pushed_times::<TranscodeTrack>(1);
    queue.assert_pushed_where::<TranscodeTrack>(|job| job.track_id == track.id && job.queue() == "media");
    Ok(())
}

#[laravel::test]
async fn another_artist_cannot_complete_my_track(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let owner = User::factory().artist().create().await?;
    let intruder = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: owner.id,
        title: "Mine"
    })
    .await?;

    app.post(format!("/api/v1/tracks/{}/complete", track.id))
        .acting_as(&intruder)
        .await
        .assert_status(404);
    Ok(())
}

#[laravel::test]
async fn unfinished_tracks_are_invisible_to_others(app: Application) -> laravel::Result<()> {
    let owner = User::factory().artist().create().await?;
    let listener = User::factory().create().await?;
    let track = create!(Track {
        artist_id: owner.id,
        title: "WIP"
    })
    .await?;

    app.get(format!("/api/v1/tracks/{}", track.id))
        .acting_as(&listener)
        .await
        .assert_status(404);
    app.get(format!("/api/v1/tracks/{}", track.id))
        .acting_as(&owner)
        .await
        .assert_ok();
    Ok(())
}

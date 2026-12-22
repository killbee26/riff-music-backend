use std::path::Path;

use app::jobs::transcode_track::{self, TranscodeTrack, parse_loudnorm, parse_probe};
use app::models::{Track, TrackStatus, User};
use laravel::model::create;
use laravel::process::{self, FakeResult, Invocation};
use laravel::storage;
use laravel::testing::prelude::*;

const PROBE_OK: &str = r#"{"streams":[{"codec_type":"audio"}],"format":{"duration":"183.42"}}"#;
const LOUDNORM_OK: &str = r#"[Parsed_loudnorm_0 @ 0x1]
{
	"input_i" : "-9.87",
	"input_tp" : "-0.20",
	"input_lra" : "6.10",
	"input_thresh" : "-20.10",
	"output_i" : "-14.01",
	"output_tp" : "-1.50",
	"output_lra" : "5.20",
	"output_thresh" : "-24.20",
	"normalization_type" : "linear",
	"target_offset" : "0.01"
}"#;

// ── pure functions: no app needed ──

#[test]
fn probe_accepts_audio_and_reads_duration() {
    assert_eq!(parse_probe(PROBE_OK), Ok(183_420));
}

#[test]
fn probe_rejects_video_only_and_overlong_files() {
    assert!(parse_probe(r#"{"streams":[{"codec_type":"video"}],"format":{"duration":"10"}}"#).is_err());
    assert!(parse_probe(r#"{"streams":[{"codec_type":"audio"}],"format":{"duration":"901"}}"#).is_err());
    assert!(parse_probe("not json").is_err());
}

#[test]
fn loudnorm_json_is_found_at_the_end_of_stderr() {
    let l = parse_loudnorm(LOUDNORM_OK).expect("parsed");
    assert_eq!(l.input_i, "-9.87");
    assert!((l.lufs() - -9.87).abs() < 0.001);
}

// ── the job, end to end, with faked ffprobe/ffmpeg ──

async fn processing_track() -> laravel::Result<Track> {
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "Song",
        status: TrackStatus::Processing
    })
    .await?;
    storage::put(&track.source_key(), "fake audio").await?;
    Ok(track)
}

/// Pretend to be ffmpeg: write the HLS files where the real one would.
fn fake_hls_encoder(invocation: &Invocation) -> FakeResult {
    let args = invocation.arguments();
    let last = Path::new(args.last().unwrap()); // .../hls/%v/index.m3u8
    let out_dir = last.parent().unwrap().parent().unwrap();

    std::fs::write(out_dir.join("master.m3u8"), "#EXTM3U\n").unwrap();
    for rate in transcode_track::BITRATES {
        std::fs::create_dir_all(out_dir.join(rate)).unwrap();
        std::fs::write(out_dir.join(rate).join("index.m3u8"), "#EXTM3U\n").unwrap();
        std::fs::write(out_dir.join(rate).join("seg_000.ts"), "ts").unwrap();
    }
    process::result()
}

#[laravel::test]
async fn a_good_upload_becomes_ready_with_hls_in_storage(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("s3")?;
    let _processes = process::fake()
        .with("ffprobe *", PROBE_OK)
        .with("ffmpeg * -f null -", process::result().error_output(LOUDNORM_OK))
        .with("ffmpeg *", fake_hls_encoder);
    let track = processing_track().await?;

    app.job(TranscodeTrack { track_id: track.id }).await.assert_succeeded();

    let track = Track::find(track.id).await?.unwrap();
    assert_eq!(track.status, TrackStatus::Ready);
    assert_eq!(track.duration_ms, Some(183_420));
    disk.assert_exists(&format!("hls/{}/master.m3u8", track.id)).await;
    disk.assert_exists(&format!("hls/{}/128k/seg_000.ts", track.id)).await;
    Ok(())
}

#[laravel::test]
async fn a_non_audio_file_fails_without_retrying(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let _processes = process::fake().with(
        "ffprobe *",
        r#"{"streams":[{"codec_type":"video"}],"format":{"duration":"5"}}"#,
    );
    let track = processing_track().await?;

    // Succeeds as a JOB (so no retries) but the TRACK is failed.
    app.job(TranscodeTrack { track_id: track.id }).await.assert_succeeded();

    let track = Track::find(track.id).await?.unwrap();
    assert_eq!(track.status, TrackStatus::Failed);
    assert_eq!(track.failure_reason.as_deref(), Some("The file has no audio."));
    Ok(())
}

#[laravel::test]
async fn an_ffmpeg_timeout_fails_the_attempt_so_the_queue_retries(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("s3")?;
    let _processes = process::fake()
        .with("ffprobe *", PROBE_OK)
        .with("ffmpeg * -f null -", process::result().error_output(LOUDNORM_OK))
        .with("ffmpeg *", process::result().timed_out());
    let track = processing_track().await?;

    app.job(TranscodeTrack { track_id: track.id }).await.assert_failed();

    // Still processing: a later attempt can succeed.
    let track = Track::find(track.id).await?.unwrap();
    assert_eq!(track.status, TrackStatus::Processing);
    Ok(())
}

#[laravel::test]
async fn a_track_that_is_not_processing_is_left_alone(app: Application) -> laravel::Result<()> {
    let processes = process::fake();
    let artist = User::factory().artist().create().await?;
    let track = create!(Track {
        artist_id: artist.id,
        title: "Song"
    })
    .await?; // pending_upload

    app.job(TranscodeTrack { track_id: track.id }).await.assert_succeeded();

    processes.assert_nothing_ran();
    Ok(())
}

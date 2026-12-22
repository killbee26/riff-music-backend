use crate::models::{Track, TrackStatus};
use laravel::prelude::ToSpan;
use laravel::process::Process;
use laravel::queue::{Queueable, job};
use laravel::str::Uuid;
use laravel::stream::TryStreamExt;
use laravel::{db, storage};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;

pub const MAX_DURATION_MS: i64 = 15 * 60 * 1000;
pub const TARGET_LUFS: f64 = -14.0;
pub const BITRATES: [&str; 3] = ["64k", "128k", "256k"];

/// A user-facing reason. Returned when the INPUT is bad, so retrying won't help.
type Rejection = &'static str;

#[derive(Queueable)]
pub struct TranscodeTrack {
    pub track_id: Uuid,
}

#[job(queue="media", tries = 3, backoff = [30.seconds(), 2.minutes()], timeout = 10.minutes())]
impl TranscodeTrack {
    async fn handle(self) -> laravel::Result<()> {
        // Idempotent: deleted, already ready, or failed meanwhile → nothing to do.
        let Some(track) = Track::find(self.track_id).await? else {
            return Ok(());
        };

        if track.status != TrackStatus::Processing {
            return Ok(());
        }

        let work = WorkDir::new(track.id)?;
        let input = work.path().join("source");
        download(&track.source_key(), &input).await?;

        let duration_ms = match probe(&input).await? {
            Ok(ms) => ms,
            Err(reason) => return mark_failed(track.id, reason).await,
        };

        let loudness = match measure_loudness(&input).await? {
            Ok(measured) => measured,
            Err(reason) => return mark_failed(track.id, reason).await,
        };

        let out_dir = work.path().join("hls");
        encode_hls(&input, &out_dir, &loudness).await?;

        let uploaded = upload_dir(&out_dir, &track.hls_dir()).await?;

        if uploaded == 0 || !out_dir.join("master.m3u8").exists() {
            return Err(laravel::Error::msg("ffmpeg produced no HLS output"));
        }

        mark_ready(track.id, duration_ms, loudness.lufs()).await
    }

    async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        tracing::error!(track_id = %self.track_id, %error, "transcoding failed permanently");
        mark_failed(self.track_id, "Processing failed. Please try uploading the file again.").await
    }
}

#[derive(Deserialize)]
struct FfProbeOutput {
    #[serde(default)]
    streams: Vec<FfProbeStream>,
    format: Option<FfProbeFormat>,
}

#[derive(Deserialize)]
struct FfProbeStream {
    codec_type: String,
}
#[derive(Deserialize)]
struct FfProbeFormat {
    duration: Option<String>,
}

pub fn parse_probe(json: &str) -> Result<i64, Rejection> {
    let out: FfProbeOutput = serde_json::from_str(json).map_err(|_| "The file could not be read as audio")?;

    if !out.streams.iter().any(|s| s.codec_type == "audio") {
        return Err("The file has no audio.");
    }

    let seconds: f64 = out
        .format
        .and_then(|f| f.duration)
        .and_then(|d| d.parse().ok())
        .ok_or("Could not determine the track length.")?;

    let ms = (seconds * 1000.0).round() as i64;
    if ms <= 0 {
        return Err("Could not determine the track length.");
    }

    if ms > MAX_DURATION_MS {
        return Err("Tracks can be at most 15 minutes long.");
    }
    Ok(ms)
}

async fn probe(input: &Path) -> laravel::Result<Result<i64, Rejection>> {
    let input = path_str(input);
    let result = Process::new([
        "ffprobe",
        "-v",
        "error",
        "-show_entries",
        "stream=codec_type:format=duration",
        "-of",
        "json",
        input.as_str(),
    ])
    .timeout(1.minutes())
    .run()
    .await?;

    if result.failed() {
        return Ok(Err("The file could not be read as an audio."));
    }

    Ok(parse_probe(&result.output()))
}

// ───────────── ffmpeg pass 1: measure loudness ─────────────

#[derive(Debug, Deserialize)]
pub struct Loudness {
    pub input_i: String,
    pub input_tp: String,
    pub input_lra: String,
    pub input_thresh: String,
    pub target_offset: String,
}

impl Loudness {
    pub fn lufs(&self) -> f32 {
        self.input_i.parse().unwrap_or(TARGET_LUFS as f32)
    }
}

/// loudnorm prints a JSON block at the end of stderr; take the last {...}.
pub fn parse_loudnorm(stderr: &str) -> Option<Loudness> {
    let start = stderr.rfind('{')?;
    let end = stderr.rfind('}')?;

    if end < start {
        return None;
    }

    serde_json::from_str(&stderr[start..=end]).ok()
}

async fn measure_loudness(input: &Path) -> laravel::Result<Result<Loudness, Rejection>> {
    let input = path_str(input);
    let filter = format!("loudnorm=I={TARGET_LUFS}:TP=-1.5:LRA=11:print_format=json");
    let result = Process::new([
        "ffmpeg",
        "-hide_banner",
        "-nostats",
        "-i",
        input.as_str(),
        "-af",
        filter.as_str(),
        "-f",
        "null",
        "-",
    ])
    .timeout(3.minutes())
    .idle_timeout(60.seconds())
    .run()
    .await?
    .ensure_successful()?;

    match parse_loudnorm(&result.error_output()) {
        // A silent file measures as "-inf": there's nothing to normalize or play.
        Some(l) if l.input_i.parse::<f64>().is_ok_and(f64::is_finite) => Ok(Ok(l)),
        Some(_) => Ok(Err("The file is silent.")),
        None => Err(laravel::Error::msg("could not read loudnorm output")), // transient
    }
}

// ───────────── ffmpeg pass 2: normalize + HLS at 3 bitrates ─────────────

pub fn hls_args(input: &str, out_dir: &Path, l: &Loudness) -> Vec<String> {
    let filter = format!(
        "[0:a]loudnorm=I={TARGET_LUFS}:TP=-1.5:LRA=11:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true,aresample=44100,asplit=3[a0][a1][a2]",
        l.input_i, l.input_tp, l.input_lra, l.input_thresh, l.target_offset
    );

    let stream_map = BITRATES
        .iter()
        .enumerate()
        .map(|(i, rate)| format!("a:{i},name:{rate}"))
        .collect::<Vec<_>>()
        .join(" ");

    let mut args: Vec<String> = ["ffmpeg", "-y", "-v", "error", "-i", input, "-filter_complex", &filter]
        .iter()
        .map(|s| s.to_string())
        .collect();

    for i in 0..BITRATES.len() {
        args.extend(["-map".into(), format!("[a{i}]")]);
    }
    args.extend(["-c:a".into(), "aac".into()]);
    for (i, rate) in BITRATES.iter().enumerate() {
        args.extend([format!("-b:a:{i}"), rate.to_string()]);
    }

    args.extend(
        [
            "-ac",
            "2",
            "-f",
            "hls",
            "-hls_time",
            "6",
            "-hls_playlist_type",
            "vod",
            "-hls_segment_filename",
            &path_str(&out_dir.join("%v").join("seg_%03d.ts")),
            "-master_pl_name",
            "master.m3u8",
            "-var_stream_map",
            &stream_map,
            &path_str(&out_dir.join("%v").join("index.m3u8")),
        ]
        .iter()
        .map(|s| s.to_string()),
    );

    args
}

async fn encode_hls(input: &Path, out_dir: &Path, loudness: &Loudness) -> laravel::Result<()> {
    for rate in BITRATES {
        tokio::fs::create_dir_all(out_dir.join(rate)).await?;
    }
    Process::new(hls_args(&path_str(input), out_dir, loudness))
        .timeout(6.minutes())
        .idle_timeout(60.seconds())
        .run()
        .await?
        .ensure_successful()?;
    Ok(())
}

async fn download(key: &str, to: &Path) -> laravel::Result<()> {
    let mut source = storage::read_stream(key).await?;
    let mut file = tokio::fs::File::create(to).await?;
    while let Some(chunk) = source.stream.try_next().await? {
        file.write_all(&chunk).await?;
    }
    file.flush().await?;
    Ok(())
}

async fn upload_dir(dir: &Path, prefix: &str) -> laravel::Result<usize> {
    let mut count = 0;
    let mut pending = vec![dir.to_path_buf()];

    while let Some(current) = pending.pop() {
        let mut entries = tokio::fs::read_dir(&current).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if entry.file_type().await?.is_dir() {
                pending.push(path);
                continue;
            }
            // Windows paths use '\', storage keys must use '/'.
            let relative = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let bytes = tokio::fs::read(&path).await?;
            storage::put(&format!("{prefix}/{relative}"), bytes).await?;
            count += 1;
        }
    }
    Ok(count)
}

async fn mark_ready(id: Uuid, duration_ms: i64, lufs: f32) -> laravel::Result<()> {
    let (duration, now) = (duration_ms as i32, laravel::now().timestamp());
    db::query!(
        "UPDATE tracks SET status = 'ready', duration_ms = {duration}, loudness_lufs = {lufs},
                failure_reason = NULL, updated_at = {now}
         WHERE id = {id} AND status = 'processing'"
    )
    .update()
    .await?;
    Ok(())
}

async fn mark_failed(id: Uuid, reason: &str) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::query!(
        "UPDATE tracks SET status = 'failed', failure_reason = {reason}, updated_at = {now}
         WHERE id = {id} AND status = 'processing'"
    )
    .update()
    .await?;
    Ok(())
}

fn path_str(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

struct WorkDir(PathBuf);

impl WorkDir {
    fn new(id: Uuid) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("riff-transcode-{id}"));
        let _ = std::fs::remove_dir_all(&path); // leftovers from a crashed attempt
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

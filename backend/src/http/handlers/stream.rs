use std::future::Future;

use laravel::prelude::*;
use laravel::storage;
use laravel::str::Uuid;
use laravel::stream::TryStreamExt;
use laravel::url;
use serde_json::json;

use crate::jobs::transcode_track::BITRATES;
use crate::models::{Track, User};
use crate::policies::TrackPolicy;
const LINK_TTL_SECS: i64 = 2 * 60 * 60;

pub async fn show(user: Authenticated<User>, track: Track) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(TrackPolicy::view, &track).await?;

    if !track.is_playable() {
        laravel::abort!(409, "This track is still processing!");
    }

    let url = url::temporary_signed_route(master, 2.hours(), track.id)?;
    Ok(Json(json!({
        "url":url,
        "expires_in": LINK_TTL_SECS
    })))
}

pub async fn master(Params(track_id): Params<Uuid>) -> laravel::Result<Response> {
    let track = playable(track_id).await?;
    let playlist = read_text(&track.hls_master_key()).await?;

    let body = rewrite_playlist(&playlist, async |line| {
        let line = line.replace('\\', "/");
        let Some(rate) = BITRATES.iter().find(|r| line.ends_with(&format!("{r}/index.m3u8"))) else {
            return Err(laravel::Error::msg(format!("unexpected variant line: {line}")));
        };
        url::temporary_signed_route(variant, 2.hours(), (track.id, *rate))
    })
    .await?;

    Ok(playlist_response(body))
}

pub async fn variant(Params((track_id, rendition)): Params<(Uuid, String)>) -> laravel::Result<Response> {
    if !BITRATES.contains(&rendition.as_str()) {
        laravel::abort!(404);
    }
    let track = playable(track_id).await?;
    let dir = format!("{}/{rendition}", track.hls_dir());
    let playlist = read_text(&format!("{dir}/index.m3u8")).await?;

    let body = rewrite_playlist(&playlist, async |line| {
        let name = line.split(['/', '\\']).next().unwrap_or(&line);
        Ok(storage::temporary_url(&format!("{dir}/{name}"), 2.hours())
            .await?
            .to_string())
    })
    .await?;

    Ok(playlist_response(body))
}

pub async fn rewrite_playlist<F, Fut>(playlist: &str, mut sign: F) -> laravel::Result<String>
where
    F: FnMut(String) -> Fut,
    Fut: Future<Output = laravel::Result<String>>,
{
    let mut out = String::with_capacity(playlist.len() * 3);
    for line in playlist.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            out.push_str(trimmed);
        } else {
            out.push_str(&sign(trimmed.to_string()).await?);
        }

        out.push('\n');
    }
    Ok(out)
}

async fn playable(track_id: Uuid) -> laravel::Result<Track> {
    let track = Track::find(track_id).await?.or_abort(404)?;

    if !track.is_playable() {
        laravel::abort!(404);
    }
    Ok(track)
}

async fn read_text(key: &str) -> laravel::Result<String> {
    let mut file = storage::read_stream(key).await?;
    let mut bytes = Vec::new();
    while let Some(chunk) = file.stream.try_next().await? {
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| laravel::Error::msg("playlist is not in UTF-8"))
}

fn playlist_response(body: String) -> Response {
    body.with_headers([
        ("content-type", "application/vnd.apple.mpegurl"),
        ("cache_control", "private, no-store"),
    ])
}

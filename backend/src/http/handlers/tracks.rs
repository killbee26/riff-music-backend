use std::collections::BTreeMap;
use laravel::db;
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;
use laravel::validation::invalid;
use serde_json::{json, Value};

use crate::http::resources::TrackResource;
use crate::jobs::transcode_track::TranscodeTrack;
use crate::models::{Track, User};
use crate::policies::TrackPolicy;
pub const MAX_UPLOAD_BYTES: u64 = 50 * 1024 * 1024; // 50 MB

#[laravel::input]
#[validate(anyone)]
pub struct StoreTrack {
    #[validate(required, max_length(200))]
    title: String,
    #[validate(max_length(32))]
    license: Option<String>,
    #[validate(max_length(500))]
    attribution: Option<String>
}

pub async fn store(user: Authenticated<User>, Valid(form): Valid<StoreTrack>) ->  laravel::Result<Created<Value>> {
    user.authorize(TrackPolicy::create, ()).await?;

    let track = create!( Track {
        artist_id: user.id,
        title: form.title.trim(),
        license: form.license.clone(),
        attribution: form.attribution.clone(),
    })
        .await?;

    let upload = storage::temporary_upload_url(&track.source_key(), 15.minutes()).await?;


    let headers: BTreeMap<String, String> = upload
        .headers
        .iter()
        .filter_map(|(name, value)| Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned())))
        .collect();

    Ok(Created(json!({
        "track" : TrackResource::from(&track),
        "upload": {
            "url": upload.url,
            "method": upload.method.as_str(),
            "header": headers
        },
        "max_bytes": MAX_UPLOAD_BYTES
    })))
}

pub async fn complete(user: Authenticated<User>, track: Track) -> laravel::Result<Json<TrackResource>> {
    user.authorize(TrackPolicy::manage, &track).await?;

    let key = track.source_key();
    if !storage::exists(&key).await? {
        invalid!(file => "No uploaded file was found. Upload it first.");
    }

    let size = storage::size(&key).await?;
    if size > MAX_UPLOAD_BYTES {
        storage::delete(&key).await?;
        invalid!(file => "The file is larger than 50MB.");
    }

    let (id, size, now) = (track.id, size as i64, laravel::now().timestamp());

    db::transaction(async |tx| {
        let moved = db::query!(
            tx,
            "UPDATE tracks
             SET status = 'processing', failure_reason = NULL, size_bytes = {size}, updated_at = {now}
             WHERE id = {id} AND status IN ('pending_upload', 'failed')"
            )
            .update()
            .await?;

        if moved == 1 {
            TranscodeTrack {track_id: id}.dispatch().await?;
        }

        Ok(())
        })
        .await?;
    let fresh = Track::find(id).await?.or_abort(404)?;
    Ok(Json(TrackResource::from(&fresh)))
}



pub async fn show(user: Authenticated<User>, track: Track) -> laravel::Result<Json<TrackResource>> {
    user.authorize(TrackPolicy::view, &track).await?;
    Ok(Json(TrackResource::from(&track)))
}

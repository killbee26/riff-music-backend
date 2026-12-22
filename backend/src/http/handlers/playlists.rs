use std::collections::BTreeSet;

use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::validation::invalid;
use serde::Serialize;
use serde_json::json;

use crate::http::handlers::feed::TrackCard;
use crate::models::{Playlist, Track, User};
use crate::policies::TrackPolicy;
use crate::policies::playlist::PlaylistPolicy;

#[derive(Debug, Serialize, db::FromRow)]
pub struct PlaylistSummary {
    pub id: Uuid,
    pub name: String,
    pub track_count: i64,
}

#[laravel::input]
#[validate(anyone)]
pub struct PlaylistName {
    #[validate(required, max_length(100))]
    name: String,
}

///POST /playlists
pub async fn store(
    user: Authenticated<User>,
    Valid(form): Valid<PlaylistName>,
) -> laravel::Result<Created<serde_json::Value>> {
    let playlist = create!(Playlist {
        owner_id: user.id,
        name: form.name.trim(),
    })
    .await?;
    Ok(Created(json!({
        "id": playlist.id,
        "name": playlist.name,
        "track_count": 0
    })))
}

///GET /playlists:mine newest first
pub async fn index(user: Authenticated<User>) -> laravel::Result<Json<Vec<PlaylistSummary>>> {
    let me = user.id as i64;
    let rows = db::query!(
        "SELECT p.id, p.name, (SELECT count(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) AS track_count
         FROM playlists p WHERE p.owner_id = {me}
         ORDER BY p.id DESC"
    )
    .select_as::<PlaylistSummary>()
    .await?;

    Ok(Json(rows))
}

//GET /playlists/{playlist}: get playlist with its tracks

pub async fn show(user: Authenticated<User>, playlist: Playlist) -> laravel::Result<Json<serde_json::Value>> {
    user.authorize(PlaylistPolicy::manage, &playlist).await?;

    let (me, pid) = (user.id as i64, playlist.id);
    let tracks = db::query!(
        "SELECT t.id, t.title, t.duration_ms, t.artist_id, u.name AS artist_name,
                (SELECT count(*) FROM likes l WHERE l.track_id = t.id) AS like_count,
                EXISTS (SELECT 1 FROM likes l WHERE l.track_id = t.id AND l.user_id = {me}) AS liked
         FROM playlist_tracks pt
         JOIN tracks t ON t.id = pt.track_id
         JOIN users u ON u.id = t.artist_id
         WHERE pt.playlist_id = {pid} AND t.status = 'ready'
         ORDER BY pt.position"
    )
    .select_as::<TrackCard>()
    .await?;

    Ok(Json(json!(
        {
            "id": playlist.id,
            "name":playlist.name,
            "tracks": tracks
        }
    )))
}

//PATCH /playlist/{playlist}:  rename
pub async fn update(
    user: Authenticated<User>,
    playlist: Playlist,
    Valid(form): Valid<PlaylistName>,
) -> laravel::Result<NoContent> {
    user.authorize(PlaylistPolicy::manage, &playlist).await?;
    let (pid, name, now) = (playlist.id, form.name.trim(), laravel::now().timestamp());

    db::query!("UPDATE playlists SET name = {name}, updated_at = {now} WHERE id = {pid}")
        .update()
        .await?;
    Ok(NoContent)
}

/// DELETE /playlists/{playlist}: its playlist_tracks rows cascade.
pub async fn destroy(user: Authenticated<User>, playlist: Playlist) -> laravel::Result<NoContent> {
    user.authorize(PlaylistPolicy::manage, &playlist).await?;
    let pid = playlist.id;
    db::query!("DELETE FROM playlists WHERE id = {pid}").delete().await?;

    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
pub struct AddTrack {
    #[validate(required)]
    track_id: Uuid,
}

#[derive(db::FromRow)]
struct Slot {
    n: i64,
    next: i32,
}

enum Added {
    Ok,
    Full,
}

pub const MAX_PLAYLIST_TRACKS: i64 = 500;

pub async fn add_track(
    user: Authenticated<User>,
    playlist: Playlist,
    Valid(form): Valid<AddTrack>,
) -> laravel::Result<NoContent> {
    user.authorize(PlaylistPolicy::manage, &playlist).await?;

    let track = Track::find(form.track_id).await?.or_abort(404)?;
    user.authorize(TrackPolicy::view, &track).await?;

    if !track.is_playable() {
        invalid!(track_id => "That track is not ready yet.");
    }

    let (pid, tid) = (playlist.id, track.id);
    let outcome = db::transaction(async |tx| {
        db::query!(tx, "SELECT id FROM playlists WHERE id = {pid} FOR UPDATE")
            .select_one()
            .await?;

        let slot: Option<Slot> = db::query!(
            tx,
            "SELECT count(*) AS n, COALESCE(MAX(position) + 1, 0) AS next
            FROM playlist_tracks WHERE playlist_id = {pid}"
        )
        .select_one_as()
        .await?;

        let slot = slot.unwrap_or(Slot { n: 0, next: 0 });

        if slot.n >= MAX_PLAYLIST_TRACKS {
            return Ok(Added::Full);
        }

        let next = slot.next;
        db::query!(
            tx,
            "INSERT INTO playlist_tracks (playlist_id, track_id, position)
             VALUES ({pid}, {tid}, {next})
             ON CONFLICT (playlist_id, track_id) DO NOTHING"
        )
        .insert()
        .await?;
        Ok(Added::Ok)
    })
    .await?;

    if let Added::Full = outcome {
        invalid!(track_id => "Playlist can hold at most 500 tacks.");
    }
    Ok(NoContent)
}

/// DELETE /playlists/{playlist}/tracks/{track}: gaps in positions are fine.
pub async fn remove_track(
    user: Authenticated<User>,
    Params((pid, tid)): Params<(Uuid, Uuid)>,
) -> laravel::Result<NoContent> {
    let playlist = Playlist::find(pid).await?.or_abort(404)?;
    user.authorize(PlaylistPolicy::manage, &playlist).await?;
    db::query!("DELETE FROm playlist_tracks WHERE playlist_id = {pid} AND track_id = {tid}")
        .delete()
        .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
pub struct Reorder {
    #[validate(required)]
    track_ids: Vec<Uuid>,
}

#[derive(db::FromRow)]
pub struct TrackIdRow {
    track_id: Uuid,
}

pub async fn reorder(
    user: Authenticated<User>,
    playlist: Playlist,
    Valid(form): Valid<Reorder>,
) -> laravel::Result<NoContent> {
    user.authorize(PlaylistPolicy::manage, &playlist).await?;

    let wanted = form.track_ids.clone();
    let unique: BTreeSet<Uuid> = wanted.iter().copied().collect();
    if unique.len() != wanted.len() {
        invalid!(track_ids => "Each track may appear only once.");
    }

    let pid = playlist.id;
    let matched = db::transaction(async |tx| {
        db::query!(tx, "SELECT id from playlists WHERE id = {pid} FOR UPDATE")
            .select_one()
            .await?;

        let current: BTreeSet<Uuid> = db::query!(tx, "SELECT track_id FROM playlist_tracks WHERE playlist_id = {pid}")
            .select_as::<TrackIdRow>()
            .await?
            .into_iter()
            .map(|r| r.track_id)
            .collect();

        if current != unique {
            return Ok(false);
        }

        for (position, track_id) in wanted.iter().enumerate() {
            let (position, track_id) = (position as i32, *track_id);
            db::query!(
                tx,
                "UPDATE playlist_tracks SET position = {position}
                WHERE playlist_id = {pid} AND track_id = {track_id}"
            )
            .update()
            .await?;
        }
        Ok(true)
    })
    .await?;

    if !matched {
        invalid!(track_ids => "The list must contain exactly rhe playlists current tracks.");
    }
    Ok(NoContent)
}

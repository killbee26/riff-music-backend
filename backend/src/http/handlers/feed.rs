use laravel::auth::{Authenticated, Authorizable};
use laravel::db;
use laravel::http::NoContent;
use laravel::prelude::{Json, Query};
use laravel::str::Uuid;
use serde::Serialize;
use serde_json::json;
use crate::models::{Track, User};
use crate::policies::TrackPolicy;

#[derive(Debug, Serialize, db::FromRow)]
pub struct TrackCard {
    pub id: Uuid,
    pub title: String,
    pub duration_ms: Option<i32>,
    pub artist_id: i64,
    pub artist_name: String,
    pub like_count: i64,
    pub liked: bool
}
#[laravel::query]
pub struct FeedQuery {
    #[default]
    cursor: String,
    limit: Option<i64>,
}


pub const DEFAULT_PAGE: i64 = 20;
pub const MAX_PAGE: i64 = 50;



///GET /tracks?cursor=<last id>&limit=20
///
pub async fn index(
    user: Authenticated<User>,
    Query(FeedQuery { cursor, limit }): Query<FeedQuery>,
) -> laravel::Result<Json<serde_json::Value>> {
    let cursor: Option<Uuid> = if cursor.is_empty() {
        None
    } else {
        match cursor.parse::<Uuid>() {
            Ok(id) => Some(id),
            Err(_) => laravel::validation::invalid!(cursor => "The cursor is invalid."),
        }
    };
    let limit = limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let fetch  = limit + 1;
    let me = user.id as i64;



    let mut rows: Vec<TrackCard> = db::query!(
        "SELECT t.id, t.title, t.duration_ms, t.artist_id, u.name AS artist_name,
                (SELECT count(*) FROM likes l WHERE l.track_id = t.id) AS like_count,
                EXISTS (SELECT 1 FROM likes l WHERE l.track_id = t.id AND l.user_id = {me}) AS liked
         FROM tracks t
         JOIN users u ON u.id = t.artist_id
         WHERE t.status = 'ready'
           AND ({cursor}::uuid IS NULL OR t.id < {cursor})
         ORDER BY t.id DESC
         LIMIT {fetch}"
    )
        .select_as::<TrackCard>()
        .await?;

    let has_more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let next_cursor = if has_more { rows.last().map(|r| r.id) } else { None };


    Ok(Json(json!({"data": rows, "next_cursor": next_cursor})))
}

#[derive(Debug, Serialize, db::FromRow)]
pub struct MyTrack {
    pub id: Uuid,
    pub title: String,
    pub status: String,
    pub duraton_ms: Option<i32>,
    pub failure_reason: Option<String>
}

//GET /me/tracks:  an artists uploads in every state (for the upload screen)
pub async fn mine(user: Authenticated<User>) -> laravel::Result<Json<Vec<MyTrack>>> {
    let me = user.id as i64;
    let rows = db::query!(
        "SELECT id, title, status, duration_ms, failure_reason
         FROM tracks WHERE artist_id = {me}
         ORDER BY id DESC LIMIT 200"
    )
        .select_as::<MyTrack>()
        .await?;
    Ok(Json(rows))
}


///PUT /tracs/{track}/like: idempotent
pub async fn like(user:Authenticated<User>, track: Track) -> laravel::Result<NoContent> {
    user.authorize(TrackPolicy::view, &track).await?;
    if !track.is_playable() {
        laravel::abort!(404);
    }

    let (me, track_id) = (user.id as i64, track.id);

    db::query!("INSERT INTO likes (user_id, track_id) VALUES ({me}, {track_id}) ON CONFLICT DO NOTHING")
        .insert()
        .await?;

    Ok(NoContent)
}


/// DELETE /tracks/{track}/like: idempotent (unliking twice is fine).
pub async fn unlike(user: Authenticated<User>, track: Track) -> laravel::Result<NoContent> {
    let (me, track_id) = (user.id as i64, track.id);
    db::query!("DELETE FROM likes WHERE user_id = {me} AND track_id = {track_id}")
        .delete()
        .await?;
    Ok(NoContent)
}

/// GET /me/likes: most recently liked first (uses likes_user_id_created_at_index).
pub async fn likes(user: Authenticated<User>) -> laravel::Result<Json<Vec<TrackCard>>> {
    let me = user.id as i64;
    let rows = db::query!(
        "SELECT t.id, t.title, t.duration_ms, t.artist_id, u.name AS artist_name,
                (SELECT count(*) FROM likes x WHERE x.track_id = t.id) AS like_count,
                TRUE AS liked
         FROM likes l
         JOIN tracks t ON t.id = l.track_id
         JOIN users u ON u.id = t.artist_id
         WHERE l.user_id = {me} AND t.status = 'ready'
         ORDER BY l.created_at DESC
         LIMIT 500"
    )
        .select_as::<TrackCard>()
        .await?;
    Ok(Json(rows))
}
use laravel::str::Uuid;
use serde::Serialize;
use crate::auth::tokens::TokenPair;
use crate::models::{Role, Track, TrackStatus, User};

#[derive(Serialize)]
pub struct UserResource {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub email_verified: bool,
}


#[derive(Serialize)]
pub struct AuthResponse {
    pub user: UserResource,
    #[serde(flatten)]
    pub tokens: TokenPair
}


#[derive(Serialize)]
pub struct TrackResource {
    pub id: Uuid,
    pub title: String,
    pub status: TrackStatus,
    pub duration_ms: Option<i32>,
    pub artist_id: u64,
    pub failure_reason: Option<String>,
}


impl From<&Track> for TrackResource {
    fn from(track: &Track) -> Self {
        Self {
            id: track.id,
            title: track.title.clone(),
            status: track.status,
            duration_ms: track.duration_ms,
            artist_id: track.artist_id,
            failure_reason: track.failure_reason.clone(),
        }
    }
}

impl From<&User> for UserResource {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
            role: user.role,
            email_verified: user.email_verified_at.is_some(),
        }
    }
}

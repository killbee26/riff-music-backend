use laravel::auth::{Access, policy};

use crate::models::{Playlist, User};

pub struct PlaylistPolicy;

#[policy]
impl PlaylistPolicy {
    pub fn manage(user: &User, playlist: &Playlist) -> Access {
        if playlist.owner_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

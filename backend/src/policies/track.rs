use crate::models::{Track, User};
use laravel::auth::{Access, policy};

pub struct TrackPolicy;

#[policy]
impl TrackPolicy {
    fn before(user: &User) -> Option<bool> {
        user.is_admin().then_some(true)
    }

    pub fn create(user: &User) -> bool {
        user.is_artist()
    }

    pub fn view(user: &User, track: &Track) -> Access {
        if track.is_playable() || track.artist_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }

    pub fn manage(user: &User, track: &Track) -> Access {
        if track.artist_id == user.id {
            Access::allow()
        } else {
            Access::deny_as_not_found()
        }
    }
}

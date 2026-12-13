use laravel::model::{model, BelongsTo};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use crate::models::User;

#[model]
pub struct Playlist {
    pub id: Uuid,
    pub owner_id: u64,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,


    #[belongs_to]
    pub owner: BelongsTo<User>,
}
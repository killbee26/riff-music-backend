
use laravel::model::{model, BelongsTo};
use laravel::time::Timestamp;
use laravel::str::Uuid;
use serde::{Deserialize, Serialize};
use laravel::Enum;

use crate::models::User;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all="snake_case")]
pub enum TokenKind {
    Access,
    Refresh
}

#[model]
pub struct ApiToken {
    pub id: Uuid,                     // `create` generates a UUIDv7
    pub user_id: u64,
    pub family_id: Uuid,
    pub kind: TokenKind,
    #[serde(skip)]
    pub token_hash: String,           // never serialized into a response
    pub device_name: Option<String>,
    pub expires_at: Timestamp,
    pub last_used_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub replaced_by: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
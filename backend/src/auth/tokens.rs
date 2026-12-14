use laravel::model::create;
use laravel::str::{self, Uuid};
use laravel::time::{Dates, ToSpan};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::models::{ApiToken, TokenKind, User};

/// Prefixes make tokens recognisable: secret scanners can spot leaked ones,
/// and the guard can reject a refresh token used as an access token.
pub const ACCESS_PREFIX: &str = "riff_at_";
pub const REFRESH_PREFIX: &str = "riff_rt_";

pub const ACCESS_TTL_MINUTES: i64 = 15;
pub const REFRESH_TTL_DAYS: i64 = 30;



#[derive(Debug, Serialize)]
pub struct TokenPair {
    pub token_type: &'static str,
    pub access_token: String,
    pub expires_in: i64,
    pub refresh_token: String
}


/// SHA-256 → 64 lowercase hex chars (matches the api_tokens_hash_format_check constraint).
/// hashing function
pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

/// 48 random letters/digits ≈ 285 bits of entropy, from the OS's secure RNG.
fn generate(prefix: &str) -> String {
    format!("{prefix}{}", str::random(48))
}

pub async fn issue_pair(
    user: &User,
    family_id: Uuid,
    device_name: Option<String>,
) -> laravel::Result<TokenPair> {
    let now = laravel::now();
    let access = generate(ACCESS_PREFIX);
    let refresh = generate(REFRESH_PREFIX);

    create!(ApiToken {
        user_id: user.id,
        family_id: family_id,
        kind: TokenKind::Access,
        token_hash: hash(&access),
        device_name: device_name.clone(),
        expires_at: now.plus(ACCESS_TTL_MINUTES.minutes()).timestamp(),
    }).await?;


    create!(ApiToken {
        user_id: user.id,
        family_id: family_id,
        kind: TokenKind::Refresh,
        token_hash: hash(&refresh),
        device_name: device_name,
        expires_at: now.plus(REFRESH_TTL_DAYS.days()).timestamp(),
    }).await?;


    Ok(TokenPair {
        token_type: "Bearer",
        access_token: access,
        expires_in: ACCESS_TTL_MINUTES * 60,
        refresh_token: refresh,
    })
}



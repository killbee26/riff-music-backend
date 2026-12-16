use laravel::db;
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



/// The columns refresh needs, read with a row lock.
/// Postgres computes `revoked` / `expired`, so we don't decode timestamps in Rust.
#[derive(Debug, db::FromRow)]
struct RefreshRow {
    id: Uuid,
    user_id: i64,
    family_id: Uuid,
    device_name: Option<String>,
    revoked: bool,
    expired: bool,
}


pub enum RefreshOutcome {
    Rotated(User, TokenPair),
    Reused,
    Invalid,
}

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

/// Revoke every still-active token in a family (one device session).
/// Joins the surrounding transaction automatically when called inside one.
pub async fn revoke_family(family_id: Uuid) -> laravel::Result<u64> {
    let now = laravel::now().timestamp();
    db::query!(
        "UPDATE api_tokens SET revoked_at = {now}, updated_at = {now}
         WHERE family_id = {family_id} AND revoked_at IS NULL"
    )
        .update()
        .await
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


pub async fn rotate(refresh_token: &str) -> laravel::Result<RefreshOutcome> {
    if !refresh_token.starts_with(REFRESH_PREFIX) {
        return Ok(RefreshOutcome::Invalid);
    }

    let token_hash = hash(refresh_token);
    let now = laravel::now().timestamp(); // bound from Rust, so app.travel() still works in tests

    db::transaction(async |tx| {
        let row: Option<RefreshRow> = db::query!(
            tx,
            "SELECT id, user_id, family_id, device_name,
                    (revoked_at IS NOT NULL) AS revoked,
                    (expires_at <= {now})   AS expired
             FROM api_tokens
             WHERE token_hash = {token_hash} AND kind = 'refresh'
             FOR UPDATE"
        )
            .select_one_as()
            .await?;

        let Some(row) = row else {
            return Ok(RefreshOutcome::Invalid);
        };

        if row.revoked {
            revoke_family(row.family_id).await?;
            return Ok(RefreshOutcome::Reused);
        }

        if row.expired {
            return Ok(RefreshOutcome::Invalid);
        }


        let Some(user) = User::find(row.user_id as u64).await? else {
            return Ok(RefreshOutcome::Invalid);
        };

        revoke_family(row.family_id).await?;
        let pair = issue_pair(&user, row.family_id, row.device_name.clone()).await?;

        let (old_id, new_hash) = (row.id, hash(&pair.refresh_token));
        db::query!(
            tx,
            "UPDATE api_tokens
             SET replaced_by = (SELECT id FROM api_tokens WHERE token_hash = {new_hash})
             WHERE id = {old_id}"
        )
            .update()
            .await?;
        Ok(RefreshOutcome::Rotated(user, pair))
    })
        .await
}

/// Logs a user out everywhere (used after a password reset).
pub async fn revoke_all_for_user(user_id: u64) -> laravel::Result<u64> {
    let (id, now) = (user_id as i64, laravel::now().timestamp());
    db::query!(
        "UPDATE api_tokens SET revoked_at = {now}, updated_at = {now}
         WHERE user_id = {id} AND revoked_at IS NULL"
    )
        .update()
        .await
}



use jsonwebtoken::{decode_header, Algorithm, DecodingKey, Validation, decode};
use jsonwebtoken::jwk::JwkSet;
use laravel::{cache, db, OrAbort};
use laravel::http::client;
use laravel::model::create;
use laravel::prelude::ToSpan;
use serde::Deserialize;
use crate::models::User;

pub const CERTS_URL: &str = "https://www.googleapis.com/oauth2/v3/certs";
const JWKS_CACHE_KEY: &str = "google.jwks";
const ISSUERS: [&str; 2] = ["accounts.google.com","https://accounts.google.com"];

#[derive(Debug, Deserialize)]
pub struct GoogleIdentity {
    pub sub: String,
    pub email: String,
    #[serde(default)]
    pub email_verified: bool,
    pub name: Option<String>,
}


async fn google_keys(force_refresh: bool) -> laravel::Result<JwkSet> {
    if force_refresh {
        cache::forget(JWKS_CACHE_KEY).await?;
    }
    cache::remember(JWKS_CACHE_KEY, 1.hour(), async || {
        let keys: JwkSet = client::get(CERTS_URL).timeout(5.seconds()).await?.json()?;
        Ok(keys)
    } )
        .await
}


pub async fn verify(id_token: &str,client_ids: &[String]) -> laravel::Result<Option<GoogleIdentity>> {
    if client_ids.is_empty() {
        return Ok(None);
    }

    let Ok(header) = decode_header(id_token) else {
        return Ok(None);
    };

    if header.alg != Algorithm::RS256 {
        return Ok(None);
    }
    let Some(kid) = header.kid else {
        return Ok(None)
    };


    let mut keys = google_keys(false).await?;
    if keys.find(&kid).is_none() {
        keys = google_keys(true).await?;
    }
    let Some(jwk) = keys.find(&kid) else {
        return Ok(None);
    };
    let Ok(key) = DecodingKey::from_jwk(jwk) else {
        return Ok(None);
    };

    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_audience(client_ids);
    validation.set_issuer(&ISSUERS);
    validation.set_required_spec_claims(&["exp","iss","aud","sub"]);

    let Ok(data) = decode::<GoogleIdentity>(id_token, &key, &validation) else {
        return Ok(None);
    };

    if !data.claims.email_verified {
        return Ok(None);
    }

    Ok(Some(data.claims))
}


pub async fn find_or_create_user(identity: &GoogleIdentity) -> laravel::Result<User> {
    let email = identity.email.to_lowercase();
    let sub = identity.sub.clone();

    if let Some(user) =
        User::first_where(User::provider.eq("google") & User::provider_id.eq(&sub)).await?
    {
        return Ok(user);
    }

    if let Some(user) = User::first_where(User::email.eq(&email)).await? {
        let (id, now) = (user.id as i64,laravel::now().timestamp());

        db::query!(
            "UPDATE users SET
                provider = 'google',
                provider_id = {sub},
                password = CASE WHEN email_verified_at IS NULL THEN NULL ELSE password END,
                email_verified_at = COALESCE(email_verified_at, {now}),
                updated_at = {now}
             WHERE id = {id}"
        )
            .update()
            .await?;


        return User::find(user.id).await?.or_abort(500);
    }


    let name = identity.name.clone().unwrap_or_else(|| email.clone());

    create!(User {
        name: &name,
        email: &email,
        email_verified_at: laravel::now().timestamp(),
        provider: "google",
        provider_id: &sub
    })
        .await

}
use app::models::User;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::Value;

const KID: &str = "test-key-1";
const CLIENT_ID: &str = "test-client.apps.googleusercontent.com";

fn google_app() -> Application {
    app::testing::configure()
        .with_env("GOOGLE_CLIENT_IDS", CLIENT_ID)
        .create()
}

/// Our test public key, published the way Google publishes its keys.
fn fake_google_keys() -> Value {
    let modulus = include_str!("fixtures/google_test_key.modulus")
        .trim()
        .trim_start_matches("Modulus=");
    let n = URL_SAFE_NO_PAD.encode(hex::decode(modulus).unwrap());
    json!({ "keys": [{ "kty": "RSA", "alg": "RS256", "use": "sig", "kid": KID, "n": n, "e": "AQAB" }] })
}

fn claims(sub: &str, email: &str) -> Value {
    let now = get_current_timestamp();
    json!({
        "iss": "https://accounts.google.com",
        "aud": CLIENT_ID,
        "sub": sub,
        "email": email,
        "email_verified": true,
        "name": "Google User",
        "iat": now,
        "exp": now + 3600,
    })
}

fn sign(claims: &Value) -> String {
    let key = EncodingKey::from_rsa_pem(include_bytes!("fixtures/google_test_key.pem")).unwrap();
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(KID.into());
    encode(&header, claims, &key).unwrap()
}

#[laravel::test(app = google_app)]
async fn a_new_google_user_is_created_without_a_password(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&claims("g-1", "New@Gmail.com")) }))
        .await
        .assert_ok()
        .assert_json_path("user.email", "new@gmail.com")
        .assert_json_path("user.email_verified", true);

    let user = User::first_where(User::email.eq("new@gmail.com")).await?.unwrap();
    assert!(user.password.is_none());
    assert_eq!(user.provider_id.as_deref(), Some("g-1"));
    Ok(())
}

#[laravel::test(app = google_app)]
async fn signing_in_twice_reuses_the_same_account(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let token = sign(&claims("g-2", "same@gmail.com"));

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": token.clone() }))
        .await
        .assert_ok();
    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": token }))
        .await
        .assert_ok();

    app.assert_database_count("users", 1).await;
    Ok(())
}

#[laravel::test(app = google_app)]
async fn linking_a_verified_account_keeps_its_password(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let existing = User::factory().create().await?; // factory = verified email

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&claims("g-3", &existing.email)) }))
        .await
        .assert_ok();

    let user = User::find(existing.id).await?.unwrap();
    assert!(user.password.is_some());
    assert_eq!(user.provider.as_deref(), Some("google"));
    Ok(())
}

#[laravel::test(app = google_app)]
async fn linking_an_unverified_account_removes_the_squatters_password(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let squatter = User::factory().unverified().create().await?;

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&claims("g-4", &squatter.email)) }))
        .await
        .assert_ok();

    let user = User::find(squatter.id).await?.unwrap();
    assert!(user.password.is_none());
    assert!(user.email_verified_at.is_some());
    Ok(())
}

#[laravel::test(app = google_app)]
async fn a_token_for_another_app_is_rejected(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let mut c = claims("g-5", "x@gmail.com");
    c["aud"] = json!("someone-elses-app.apps.googleusercontent.com");

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&c) }))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test(app = google_app)]
async fn an_expired_token_is_rejected(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let mut c = claims("g-6", "x@gmail.com");
    c["exp"] = json!(get_current_timestamp() - 3600);

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&c) }))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test(app = google_app)]
async fn an_unverified_google_email_is_rejected(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let mut c = claims("g-7", "x@gmail.com");
    c["email_verified"] = json!(false);

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": sign(&c) }))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test(app = google_app)]
async fn an_hs256_token_is_rejected(app: Application) -> laravel::Result<()> {
    let _http = client::fake().with("googleapis.com/oauth2/v3/certs", fake_google_keys());
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some(KID.into());
    let forged = encode(
        &header,
        &claims("g-8", "x@gmail.com"),
        &EncodingKey::from_secret(b"guess").unwrap(),
    )
    .unwrap();

    app.post("/api/v1/auth/google")
        .json(json!({ "id_token": forged }))
        .await
        .assert_status(401);
    Ok(())
}

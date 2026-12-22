use app::auth::tokens;
use app::models::User;
use laravel::str;
use laravel::testing::prelude::*;

#[laravel::test]
fn token_hashes_are_64_lowercase_hex_chars() {
    let hash = tokens::hash("riff_at_example");
    assert_eq!(hash.len(), 64);
    assert!(hash.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
    assert_eq!(hash, tokens::hash("riff_at_example")); // deterministic
}

#[laravel::test]
async fn me_without_a_token_is_401(app: Application) {
    app.get("/api/v1/me").await.assert_status(401);
}

#[laravel::test]
async fn me_with_a_valid_access_token_returns_the_user(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    app.get("/api/v1/me")
        .header("authorization", format!("Bearer {}", pair.access_token))
        .await
        .assert_ok()
        .assert_json_path("email", user.email.as_str());

    Ok(())
}

#[laravel::test]
async fn a_refresh_token_cannot_be_used_as_an_access_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    app.get("/api/v1/me")
        .header("authorization", format!("Bearer {}", pair.refresh_token))
        .await
        .assert_status(401);

    Ok(())
}

#[laravel::test]
async fn an_expired_access_token_is_401(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    app.travel(16.minutes()); // the test clock moves, no sleeping

    app.get("/api/v1/me")
        .header("authorization", format!("Bearer {}", pair.access_token))
        .await
        .assert_status(401);

    Ok(())
}

#[laravel::test]
async fn the_database_never_stores_the_plain_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    app.assert_database_has("api_tokens", json!({ "token_hash": tokens::hash(&pair.access_token) }))
        .await;
    app.assert_database_count("api_tokens", 2).await;

    Ok(())
}

use app::models::User;
use laravel::model::create;
use laravel::testing::prelude::*;

fn register_payload(email: &str) -> serde_json::Value {
    json!({
        "name": "Kavan",
        "email": email,
        "password": "correct-horse-1",
        "password_confirmation": "correct-horse-1",
    })
}

#[laravel::test]
async fn register_creates_a_listener_and_returns_tokens(app: Application) -> laravel::Result<()> {
    app.post("/api/v1/auth/register")
        .json(register_payload("kavan@example.com"))
        .await
        .assert_status(201)
        .assert_json_path("user.email", "kavan@example.com")
        .assert_json_path("user.role", "listener")
        .assert_json_path("token_type", "Bearer");

    app.assert_database_count("api_tokens", 2).await;
    Ok(())
}

#[laravel::test]
async fn register_lowercases_the_email(app: Application) -> laravel::Result<()> {
    app.post("/api/v1/auth/register")
        .json(register_payload("Kavan@Example.COM"))
        .await
        .assert_status(201);

    app.assert_database_has("users", json!({ "email": "kavan@example.com" }))
        .await;
    Ok(())
}

#[laravel::test]
async fn register_rejects_an_email_taken_in_different_case(app: Application) -> laravel::Result<()> {
    app.post("/api/v1/auth/register")
        .json(register_payload("kavan@example.com"))
        .await
        .assert_status(201);

    app.post("/api/v1/auth/register")
        .json(register_payload("KAVAN@example.com"))
        .await
        .assert_status(422);
    Ok(())
}

#[laravel::test]
async fn nobody_can_register_as_admin(app: Application) -> laravel::Result<()> {
    let mut payload = register_payload("sneaky@example.com");
    payload["role"] = json!("admin"); // unknown field → ignored

    app.post("/api/v1/auth/register")
        .json(payload)
        .await
        .assert_status(201)
        .assert_json_path("user.role", "listener");
    Ok(())
}

#[laravel::test]
async fn login_with_correct_credentials_returns_tokens(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?; // factory password is "password"

    app.post("/api/v1/auth/login")
        .json(json!({ "email": user.email, "password": "password" }))
        .await
        .assert_ok()
        .assert_json_path("token_type", "Bearer");
    Ok(())
}

#[laravel::test]
async fn wrong_password_and_unknown_email_look_identical(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.post("/api/v1/auth/login")
        .json(json!({ "email": user.email, "password": "wrong-password" }))
        .await
        .assert_status(422)
        .assert_json_path("message", "These credentials do not match our records.");

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "nobody@example.com", "password": "wrong-password" }))
        .await
        .assert_status(422)
        .assert_json_path("message", "These credentials do not match our records.");
    Ok(())
}

#[laravel::test]
async fn the_sixth_failed_login_is_throttled(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let bad = json!({ "email": user.email, "password": "wrong-password" });

    for _ in 0..5 {
        app.post("/api/v1/auth/login")
            .json(bad.clone())
            .await
            .assert_status(422);
    }
    app.post("/api/v1/auth/login").json(bad).await.assert_status(429);
    Ok(())
}

#[laravel::test]
async fn a_google_only_account_cannot_log_in_with_a_password(app: Application) -> laravel::Result<()> {
    create!(User {
        name: "G User",
        email: "g@example.com",
        provider: "google",
        provider_id: "google-123",
    })
    .await?;

    app.post("/api/v1/auth/login")
        .json(json!({ "email": "g@example.com", "password": "anything-at-all" }))
        .await
        .assert_status(422);
    Ok(())
}

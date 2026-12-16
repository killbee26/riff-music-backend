use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::testing::prelude::*;
use app::auth::tokens;
use laravel::str;

#[laravel::test]
async fn a_known_email_gets_a_reset_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;

    app.post("/api/v1/auth/forgot-password")
        .json(json!({ "email": user.email }))
        .await
        .assert_ok();

    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 1);
    Ok(())
}

#[laravel::test]
async fn an_unknown_email_gets_the_same_answer_and_no_mail(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    app.post("/api/v1/auth/forgot-password")
        .json(json!({ "email": "nobody@example.com" }))
        .await
        .assert_ok()
        .assert_json_path("message", "If that email has an account, we've sent it a reset link.");

    assert_eq!(mail.queued::<ResetPasswordEmail>().len(), 0);
    Ok(())
}


#[laravel::test]
async fn resetting_the_password_logs_out_every_device(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = User::factory().create().await?;
    let phone = tokens::issue_pair(&user, str::uuid7(), Some("phone".into())).await?;

    // 1. The app asks for a link.
    app.post("/api/v1/auth/forgot-password")
        .json(json!({ "email": user.email }))
        .await
        .assert_ok();

    let emails = mail.queued::<ResetPasswordEmail>();
    let token = &emails[0].mailable().token;

    // 2. The user resets in the browser.
    app.post("/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", user.email.as_str()),
            ("password", "brand-new-pass-1"),
            ("password_confirmation", "brand-new-pass-1"),
        ])
        .await
        .assert_redirect();

    // 3. The old mobile session is dead...
    app.get("/api/v1/me")
        .header("authorization", format!("Bearer {}", phone.access_token))
        .await
        .assert_status(401);

    // 4. ...and the new password works.
    app.post("/api/v1/auth/login")
        .json(json!({ "email": user.email, "password": "brand-new-pass-1" }))
        .await
        .assert_ok();

    Ok(())
}


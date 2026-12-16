use app::models::User;
use laravel::auth::ResetPasswordEmail;
use laravel::mail;
use laravel::testing::prelude::*;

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
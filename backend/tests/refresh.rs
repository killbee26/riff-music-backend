use app::auth::tokens::{self, RefreshOutcome};
use app::models::User;
use laravel::str;
use laravel::testing::prelude::*;

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

#[laravel::test]
async fn refresh_returns_a_new_pair_and_kills_the_old_access_token(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = tokens::issue_pair(&user, str::uuid7(), None).await?;

    let RefreshOutcome::Rotated(_, second) = tokens::rotate(&first.refresh_token).await? else {
        panic!("expected a rotation");
    };

    app.get("/api/v1/me")
        .header("authorization", bearer(&first.access_token))
        .await
        .assert_status(401);
    app.get("/api/v1/me")
        .header("authorization", bearer(&second.access_token))
        .await
        .assert_ok();
    Ok(())
}

#[laravel::test]
async fn reusing_an_old_refresh_token_revokes_the_whole_family(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = tokens::issue_pair(&user, str::uuid7(), None).await?;

    // The legitimate app rotates...
    let RefreshOutcome::Rotated(_, second) = tokens::rotate(&first.refresh_token).await? else {
        panic!("expected a rotation");
    };

    // ...then an attacker replays the stolen OLD refresh token.
    assert!(matches!(
        tokens::rotate(&first.refresh_token).await?,
        RefreshOutcome::Reused
    ));

    // Everything in the family is dead, including the legitimate new tokens.
    app.get("/api/v1/me")
        .header("authorization", bearer(&second.access_token))
        .await
        .assert_status(401);
    assert!(matches!(
        tokens::rotate(&second.refresh_token).await?,
        RefreshOutcome::Reused
    ));
    Ok(())
}

#[laravel::test]
async fn the_refresh_endpoint_returns_401_for_reuse(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let first = tokens::issue_pair(&user, str::uuid7(), None).await?;
    tokens::rotate(&first.refresh_token).await?;

    app.post("/api/v1/auth/refresh")
        .json(json!({ "refresh_token": first.refresh_token }))
        .await
        .assert_status(401);
    Ok(())
}

#[laravel::test]
async fn an_expired_refresh_token_is_rejected(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    app.travel(31.days());

    assert!(matches!(
        tokens::rotate(&pair.refresh_token).await?,
        RefreshOutcome::Invalid
    ));
    Ok(())
}

#[laravel::test]
async fn an_access_token_cannot_be_used_to_refresh(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let user = User::factory().create().await?;
    let pair = tokens::issue_pair(&user, str::uuid7(), None).await?;

    assert!(matches!(
        tokens::rotate(&pair.access_token).await?,
        RefreshOutcome::Invalid
    ));
    Ok(())
}

#[laravel::test]
async fn logout_kills_this_device_but_not_others(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let phone = tokens::issue_pair(&user, str::uuid7(), Some("phone".into())).await?;
    let tablet = tokens::issue_pair(&user, str::uuid7(), Some("tablet".into())).await?;

    app.post("/api/v1/auth/logout")
        .header("authorization", bearer(&phone.access_token))
        .await
        .assert_status(204);

    app.get("/api/v1/me")
        .header("authorization", bearer(&phone.access_token))
        .await
        .assert_status(401);
    assert!(matches!(
        tokens::rotate(&phone.refresh_token).await?,
        RefreshOutcome::Reused
    ));

    app.get("/api/v1/me")
        .header("authorization", bearer(&tablet.access_token))
        .await
        .assert_ok();
    Ok(())
}

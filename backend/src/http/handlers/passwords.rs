use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::inertia;
use laravel::inertia::{props, Page};
use laravel::prelude::{Params, Query, Redirect, Valid};
use crate::auth::tokens;
use crate::models::User;

#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}
#[laravel::auth::page(reset_password)]
pub async fn show_reset_password(
    Params(token): Params<String>,
    Query(ResetLink { email }): Query<ResetLink>
) ->  Page {
    inertia::render("auth/ResetPassword", props! { "token" => token, "email" =>  email })
}


#[laravel::input]
#[validate(anyone)]
pub struct ResetPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required,email)]
    email: String,
    #[validate(required,password,confirmed)]
    password: Password,
}

pub async fn reset_password(
    passwords: Passwords<User>,
    Valid(form): Valid<ResetPassword>,
) -> laravel::Result<Redirect> {
    let user = passwords.reset(&form.email, &form.token, &form.password).await?;

    // Our mobile tokens aren't sessions, so log them out ourselves:
    // a reset after a stolen phone must kick the thief's app out too.
    tokens::revoke_all_for_user(user.id).await?;

    Ok(Redirect::to("/password-reset-complete"))
}

pub async fn show_reset_complete() -> Page {
    inertia::render("auth/ResetComplete", props! {})
}
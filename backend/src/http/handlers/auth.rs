use laravel::{hash, rate_limit};
use laravel::auth::Passwords;
use laravel::hash::Password;
use laravel::http::{Created, NoContent};
use laravel::str;
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::config::Section;
use laravel::validation::{invalid, ValidRequest};
use serde_json::json;
use serde_json::Value;
use crate::auth::{google, tokens};
use crate::auth::tokens::RefreshOutcome;
use crate::config::services::Google;
use crate::http::resources::{AuthResponse, UserResource};
use crate::models::{ApiToken, Role, User};
#[laravel::input]
#[validate(anyone)]
pub struct Register {
    #[validate(required, max_length(100))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, max_length(255), unique(User::email))]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
    #[serde(default)]
    as_artist: bool,
    #[validate(max_length(100))]
    device_name: Option<String>,
}

pub async fn register(Valid(form): Valid<Register>) -> laravel::Result<Created<AuthResponse>> {
    let password = hash::make(&form.password).await?;

    let user =  create!(
        User {
            name: &form.name,
            email: &form.email,
            password: Some(password),
            role: if form.as_artist { Role::Artist } else { Role::Listener }
        }
    ).await?;

    let tokens = tokens::issue_pair(&user, str::uuid7(), form.device_name.clone()).await?;

    Ok(Created(AuthResponse {
        user: UserResource::from(&user),
        tokens,
    }))
}


// ---------------------------------Login-----------------------------



#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[validate(max_length(100))]
    device_name: Option<String>,
}


pub async fn login(login: ValidRequest<Login>) -> laravel::Result<Json<AuthResponse>> {
    let limit = Limit::per_minute(5);
    let key = format!("login:{}|{}", login.email, login.request().ip());

    // Already locked out? → 429 before we touch the database.
    rate_limit::check(&key,limit).await??;

    let user = User::first_where(User::email.eq(&login.email)).await?;

    let valid = match &user {
        Some(user) => match &user.password {
            Some(stored) => hash::check(&login.password, stored).await,
            None => false,
        }
        None => {
            let _ = hash::make(&login.password).await;
            false
        }
    };

    let Some(user) = user.filter(|_| valid) else {
        rate_limit::hit(&key, limit).await?;
        invalid!(email => "These credentials do not match our records.")
    };

    rate_limit::clear(&key).await?;

    let tokens = tokens::issue_pair(&user, str::uuid7(), login.device_name.clone()).await?;

    Ok(Json(AuthResponse {
        user: UserResource::from(&user),
        tokens,
    }))
}



// ------------------------- Refresh ---------------------------

#[laravel::input]
#[validate(anyone)]
pub struct Refresh {
    #[validate(required, max_length(100))]
    refresh_token: String,
}



pub async fn refresh(Valid(form): Valid<Refresh>) ->  laravel::Result<Json<AuthResponse>> {
    match tokens::rotate(&form.refresh_token).await? {
        RefreshOutcome::Rotated(user, tokens) => Ok(Json(AuthResponse {
            user: UserResource::from(&user),
            tokens,
        })),

        RefreshOutcome::Reused | RefreshOutcome::Invalid => {
            laravel::abort!(401,"Invalid refresh token.");
        }
    }
}


//----------------------Logout----------------------------


pub async fn logout(Authenticated(user): Authenticated<User>, request: Request) -> laravel::Result<NoContent> {
    let token = request.bearer_token().unwrap_or_default();

    let current =  ApiToken::first_where(
        ApiToken::token_hash.eq(tokens::hash(token)) & ApiToken::user_id.eq(user.id),
    ).await?;

    if let Some(current) = current {
        tokens::revoke_family(current.family_id).await?;
    }

    Ok(NoContent)
}


/// ----------------- Google oauth2.0 -------------------
#[laravel::input]
#[validate(anyone)]
pub struct GoogleLogin {
    #[validate(required, max_length(4096))]
    id_token: String,
    #[validate(max_length(100))]
    device_name: Option<String>
}


pub async fn google(config: Section<Google>, Valid(form): Valid<GoogleLogin>) -> laravel::Result<Json<AuthResponse>> {
    let Some(identity) = google::verify(&form.id_token, &config.client_ids).await? else {
        laravel::abort!(401,"Invalid google Token.");
    };

    let user = google::find_or_create_user(&identity).await?;
    let tokens = tokens::issue_pair(&user, str::uuid7(), form.device_name.clone()).await?;

    Ok(Json(AuthResponse {
        user: UserResource::from(&user),
        tokens
    }))
}


#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String
}


pub async fn forgot_password(passwords: Passwords<User>, Valid(form): Valid<ForgotPassword>) -> laravel::Result<Json<Value>> {
    passwords.send_reset_link(&form.email).await?;

    Ok(Json(json!({
        "message": "If that email has an account, we've sent it a reset link."
    })))
}
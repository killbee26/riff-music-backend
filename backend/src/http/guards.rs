use laravel::auth::RequestGuard;
use laravel::container::singleton;
use laravel::prelude::*;

use crate::auth::tokens::{self, ACCESS_PREFIX};
use crate::models::{ApiToken, TokenKind, User};

#[singleton]
pub struct ApiTokens;


impl RequestGuard for ApiTokens {
    type User = User;


    async fn user(&self, request: &Request) -> laravel::Result<Option<User>> {
        let Some(token) = request.bearer_token() else {
            return Ok(None);
        };

        if !token.starts_with(ACCESS_PREFIX) {
            return Ok(None);
        };

        let found = ApiToken::first_where(
            ApiToken::token_hash.eq(tokens::hash(token))
                & ApiToken::kind.eq(TokenKind::Access)
                & ApiToken::revoked_at.is_null(),
        ).await?;

        let Some(access) = found else {
            return Ok(None)
        };

        if access.expires_at <= laravel::now().timestamp() {
            return Ok(None)
        };

        User::find(access.user_id).await
    }
}
use laravel::prelude::*;

use crate::http::resources::UserResource;
use crate::models::User;

pub async fn show(Authenticated(user): Authenticated<User>) -> Json<UserResource> {
    Json(UserResource::from(&user))
}

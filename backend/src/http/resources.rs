use serde::Serialize;


use crate::models::{Role, User};

#[derive(Serialize)]
pub struct UserResource {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub role: Role,
    pub email_verified: bool,
}

impl From<&User> for UserResource {
    fn from(user: &User) -> Self {
        Self {
            id: user.id,
            name: user.name.clone(),
            email: user.email.clone(),
            role: user.role,
            email_verified: user.email_verified_at.is_some(),
        }
    }
}

use laravel::auth::RedirectIfAuthenticated;
use laravel::prelude::*;

use crate::http::handlers::{passwords, welcome};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route.fallback(async || laravel::abort(404));

    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/reset-password/{token}", passwords::show_reset_password);
        route.post("/reset-password", passwords::reset_password);
        route.get("/password-reset-complete", passwords::show_reset_complete);
    });
}

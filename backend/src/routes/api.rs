use laravel::auth::Authenticate;
use laravel::http::middleware::Throttle;
use laravel::prelude::*;
use serde_json::json;


use crate::http::guards::ApiTokens;
use crate::http::handlers::{auth, me};


pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.middleware(Authenticate::via::<ApiTokens>()).group(|route| {
        route.get("/me", me::show);
        route.post("/auth/logout", auth::logout);
    });

    route.prefix("/auth").group(|route| {
        route
            .post("/register", auth::register)
            .middleware(Throttle::per_minute(10).bucket("register"));
        route.post("/login", auth::login);
        route
            .post("/refresh", auth::refresh)
            .middleware(Throttle::per_minute(30).bucket("refresh"));
        route
            .post("/google", auth::google)
            .middleware(Throttle::per_minute(20).bucket("google"));
        route
            .post("/forgot-password", auth::forgot_password)
            .middleware(Throttle::per_minute(5).bucket("forgot-password"));
    });


}

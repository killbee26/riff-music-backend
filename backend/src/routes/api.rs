use laravel::auth::Authenticate;
use laravel::http::middleware::{Throttle, ValidateSignature};
use laravel::prelude::*;
use serde_json::json;


use crate::http::guards::ApiTokens;
use crate::http::handlers::{auth, feed, me, playlists, stream, tracks};


pub fn routes(route: &mut Router) {
    route.get("/version", async || Json(json!({ "laravel": laravel::VERSION })));

    route.middleware(Authenticate::via::<ApiTokens>()).group(|route| {
        route.get("/me", me::show);
        route.post("/auth/logout", auth::logout);

        //Track
        route.post("/tracks", tracks::store);
        route.get("/tracks/{track}", tracks::show);
        route.post("/tracks/{track}/complete", tracks::complete);

        route.get("/tracks/{track}/stream", stream::show);

        route.get("/tracks", feed::index);
        route.get("/me/tracks", feed::mine);
        route.get("/me/likes", feed::likes);
        route.put("/tracks/{track}/like", feed::like);
        route.delete("/tracks/{track}/like", feed::unlike);

        route.get("/playlists", playlists::index);
        route.post("/playlists", playlists::store);
        route.get("/playlists/{playlist}", playlists::show);
        route.patch("/playlists/{playlist}", playlists::update);
        route.delete("/playlists/{playlist}", playlists::destroy);
        route.post("/playlists/{playlist}/tracks", playlists::add_track);
        route.delete("/playlists/{playlist}/tracks/{track}", playlists::remove_track);
        route.put("/playlists/{playlist}/order", playlists::reorder);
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

    route
        .get("/stream/{track}/master.m3u8", stream::master)
        .middleware(ValidateSignature);
    route
        .get("/stream/{track}/{rendition}/index.m3u8", stream::variant)
        .middleware(ValidateSignature);

}

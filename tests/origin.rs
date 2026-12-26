//! `SameOrigin::install` takes the place of the CSRF token check in the `web` group.
mod common;

use laravel::testing::prelude::*;
use saola_kit::origin::SameOrigin;

#[tokio::test]
async fn it_replaces_the_token_check() {
    let app = common::configure()
        .with_middleware(|middleware, _| SameOrigin::new().trust(["tauri://localhost"]).install(middleware))
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/save", async || "form");
                route.post("/save", async || "saved");
            });
        })
        .create();
    let send = |method: &str, origin: &str| {
        app.request(method.parse().unwrap(), "/save").header("sec-fetch-site", "cross-site").header("origin", origin)
    };

    // neither request carries a token: the framework's own check would refuse both writes
    send("POST", "tauri://localhost").await.assert_ok();
    send("POST", "https://evil.test").await.assert_forbidden();
    send("GET", "https://evil.test").await.assert_ok();
    app.post("/save").await.assert_ok();
}

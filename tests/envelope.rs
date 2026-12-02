#![cfg(feature = "envelope")]

mod common;

use laravel::http::{IntoResponse, Request, StatusCode};
use laravel::testing::prelude::*;
use saola_kit::SaolaServiceProvider;
use saola_kit::envelope::{
    AppBootConfig, ClientAuthProjection, ClientAuthUser, ClientShare, Envelope, HEADER_CLIENT,
    HEADER_ENVELOPE, HEADER_LANGUAGE_REVISION, HEADER_SAO_RESPONSE, HEADER_VIEW_REVISION,
    ViewContextState, render, wants_saola_json,
};
use serde_json::{Value, json};

#[test]
fn client_share_rejects_invalid_keys() {
    let share = ClientShare::new();
    assert!(share.share("1bad", |_| Ok(Some(json!(1)))).is_err());
    assert!(share.share("bad key", |_| Ok(Some(json!(1)))).is_err());
    assert!(share.share("app.version_1-a", |_| Ok(Some(json!("1.0")))).is_ok());
}

#[test]
fn client_auth_projection_matches_js_auth_service_snapshot_contract() {
    let user = ClientAuthUser::new(7)
        .with_field("name", "Alice")
        .with_field("username", "alice");
    let auth = ClientAuthProjection::authenticated("web", user).with_guard("api", None);
    let val = serde_json::to_value(&auth).unwrap();

    // Matches client/src/core/services/AuthService.ts::isSnapshot
    assert_eq!(val["version"], json!(1));
    assert_eq!(val["defaultGuard"], json!("web"));
    assert!(val["guards"].get("web").is_some());
    assert_eq!(
        val,
        json!({
            "version": 1,
            "defaultGuard": "web",
            "guards": {
                "web": { "user": { "id": 7, "name": "Alice", "username": "alice" } },
                "api": { "user": null }
            }
        })
    );
}

#[test]
fn app_boot_config_matches_js_read_boot_config_shape() {
    let mut boot = AppBootConfig::new();
    boot.context = Some("web".to_owned());
    boot.shared.insert("siteName".to_owned(), json!("vn360plus"));
    boot.bundles.push("/assets/web.js".to_owned());
    boot.view = json!({
        "revision": "rev-1",
        "contextViews": "web",
        "systemData": { "__context__": "web", "__layout__": "web.layouts." },
        "sharedData": {},
        "contextEndpoint": "/_saola/context/"
    });
    boot.router = json!({
        "mode": "history",
        "base": "/",
        "context": "web",
        "routes": [{ "name": "web.home", "path": "/", "component": "web.pages.home" }],
        "links": {},
        "contexts": { "web": { "as": "web", "hosts": [] } },
        "primary": "https://vn360plus.com"
    });

    let parsed: Value = serde_json::from_str(&boot.to_json_string().unwrap()).unwrap();
    assert_eq!(parsed["container"], "#app-root");
    assert_eq!(parsed["shared"]["siteName"], "vn360plus");
    assert_eq!(parsed["view"]["systemData"]["__context__"], "web");
    assert_eq!(parsed["router"]["routes"][0]["name"], "web.home");
}

#[tokio::test]
async fn envelope_page_response_view_context_and_share_work_over_http() {
    let provider = SaolaServiceProvider::new()
        .with_share("app.version", |_| Ok(Some(json!("1.0"))))
        .with_share("omitted", |_| Ok(None))
        .with_share("broken", |_| Err(laravel::Error::msg("boom")));

    let app = common::configure()
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/share", async |share: Inject<ClientShare>, request: Request| {
                    Json(share.export(&request))
                });
                route.get("/_saola/context/web", async || {
                    let mut state =
                        ViewContextState::new("web", "rev-2", "web", "https://vn360plus.com");
                    state.system_data.insert(
                        "__site".to_owned(),
                        json!({ "general": { "website_name": "vn360plus" } }),
                    );
                    state
                        .routes
                        .push(json!({ "name": "web.home", "path": "/", "component": "web.pages.home" }));
                    state
                });
                route.get("/envelope", async || {
                    Envelope::created(json!({ "ok": true }))
                        .view("chat.index")
                        .auth(ClientAuthProjection::guest("web"))
                        .view_revision("rev-abc")
                        .language_revision("chat:123;vi=4")
                });
                route.get("/page", async |request: Request| {
                    if wants_saola_json(&request) {
                        render("home.index", json!({ "greeting": "hi" }))
                            .status(StatusCode::OK)
                            .into_response_for(&request)
                    } else {
                        Envelope::ok(json!({ "fallback": true })).into_response()
                    }
                });
            });
        })
        .create();

    app.get("/share")
        .await
        .assert_ok()
        .assert_json(json!({ "app.version": "1.0" }));

    app.get("/_saola/context/web")
        .await
        .assert_ok()
        .assert_header(HEADER_VIEW_REVISION, "rev-2")
        .assert_header("cache-control", "private, no-cache")
        .assert_header("vary", "Cookie, Accept-Language")
        .assert_json(json!({
            "context": "web",
            "revision": "rev-2",
            "views": "web",
            "systemData": {
                "__context__": "web",
                "__site": { "general": { "website_name": "vn360plus" } }
            },
            "sharedData": {},
            "routes": [{ "name": "web.home", "path": "/", "component": "web.pages.home" }],
            "links": {},
            "contexts": {},
            "primary": "https://vn360plus.com"
        }));

    app.get("/envelope")
        .await
        .assert_created()
        .assert_header(HEADER_ENVELOPE, "1")
        .assert_header(HEADER_VIEW_REVISION, "rev-abc")
        .assert_header(HEADER_LANGUAGE_REVISION, "chat:123;vi=4")
        .assert_json(json!({
            "data": { "ok": true },
            "view": "chat.index",
            "auth": {
                "version": 1,
                "defaultGuard": "web",
                "guards": { "web": { "user": null } }
            }
        }));

    app.get("/page")
        .header(HEADER_CLIENT, "2")
        .await
        .assert_ok()
        .assert_header(HEADER_ENVELOPE, "1")
        .assert_json(json!({
            "data": { "greeting": "hi" },
            "view": "home.index"
        }));

    app.get("/page")
        .header(HEADER_SAO_RESPONSE, "JSON")
        .await
        .assert_ok()
        .assert_header(HEADER_ENVELOPE, "1")
        .assert_json(json!({
            "data": { "greeting": "hi" },
            "view": "home.index"
        }));
}

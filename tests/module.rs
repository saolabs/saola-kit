#![cfg(feature = "module")]

mod common;

use laravel::container::Registrar;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use saola_kit::SaolaServiceProvider;
use saola_kit::module::{ModuleRegistry, SaolaModule};

struct ChatModule;

impl SaolaModule for ChatModule {
    fn name(&self) -> &'static str {
        "chat"
    }

    fn priority(&self) -> i32 {
        10
    }

    fn register(&self, app: &mut Registrar) {
        app.instance("chat-ready".to_owned());
    }

    fn web_routes(&self, route: &mut Router) {
        route.get("/tin-nhan", async |msg: Inject<String>| (*msg).clone());
    }

    fn api_routes(&self, route: &mut Router) {
        route.get("/chat/ping", async || "pong");
    }
}

struct AlphaModule;

impl SaolaModule for AlphaModule {
    fn name(&self) -> &'static str {
        "alpha"
    }

    fn context(&self) -> &'static str {
        "admin"
    }

    fn priority(&self) -> i32 {
        1
    }
}

struct BetaModule;

impl SaolaModule for BetaModule {
    fn name(&self) -> &'static str {
        "beta"
    }

    fn priority(&self) -> i32 {
        1
    }
}

#[test]
fn module_registry_sorts_by_priority_desc_then_name() {
    let mut registry = ModuleRegistry::new();
    registry.add(BetaModule).add(AlphaModule).add(ChatModule);

    let names: Vec<&'static str> = registry.metadata().into_iter().map(|m| m.name).collect();
    assert_eq!(names, vec!["chat", "alpha", "beta"]);
}

#[tokio::test]
async fn saola_service_provider_registers_module_services_and_routes() {
    let provider = SaolaServiceProvider::new().with_module(ChatModule);

    let app = common::configure()
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .create();

    app.get("/tin-nhan")
        .await
        .assert_ok()
        .assert_see("chat-ready");

    app.get("/api/chat/ping")
        .await
        .assert_ok()
        .assert_see("pong");
}

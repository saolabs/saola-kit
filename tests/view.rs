#![cfg(feature = "view")]

mod common;

use std::sync::Arc;

use laravel::testing::prelude::*;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, RouteEntry, set_current_context};
use saola_kit::i18n::MemoryLanguageStore;

#[tokio::test]
async fn minijinja_helpers_render_text_trans_and_href() -> laravel::Result<()> {
    let dir = std::env::temp_dir().join(format!("saola_kit_views_{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("greeting.html"),
        "{{ text('greet', 'Fallback') }}|{{ trans('missing', 'Default!') }}|{{ href('home') }}|{{ href('posts.show', {'slug': 'xin-chao'}) }}",
    )?;

    let store = Arc::new(MemoryLanguageStore::new());
    store
        .insert_json("vi", 1, r#"{"greet":"Xin chào"}"#)
        .unwrap();

    let provider = SaolaServiceProvider::new()
        .with_context(ContextSpec::new("web").with_hosts(["app.test"]))
        .with_route(RouteEntry::new("web.home", "/trang-chu"))
        .with_route(RouteEntry::new("web.posts.show", "/blog/{slug}"))
        .with_language_store(store)
        .with_minijinja_helpers();

    let view_dir = dir.clone();
    let app = common::configure()
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_views(move |views, _| {
            views.namespace("test", &view_dir);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/hello", async || {
                    set_current_context("web");
                    view("test::greeting", ())
                });
            });
        })
        .create();

    app.get("/hello")
        .await
        .assert_ok()
        .assert_see("Xin chào|Default!|http://app.test/trang-chu|http://app.test/blog/xin-chao");

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// The framework's mail views call `__("English text", name=…)`, translated in `lang/<locale>.json`.
#[tokio::test]
async fn the_translation_helper_of_the_framework_still_answers() -> laravel::Result<()> {
    let dir = std::env::temp_dir().join(format!("saola_kit_lang_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("lang/vi"))?;
    std::fs::write(dir.join("lang/vi.json"), r#"{"Hello, :name!":"Chào :name!"}"#)?;
    std::fs::write(dir.join("lang/vi/web.json"), r#"{"home":"Trang chủ"}"#)?;
    std::fs::write(
        dir.join("page.html"),
        "{{ __('Hello, :name!', name='An') }}|{{ __('Hello, :name!', {'name': 'An'}) }}|{{ __('web.home') }}|{{ __('No :what', what='text') }}|{{ __('web.none', {}, 'Default') }}",
    )?;

    let view_dir = dir.clone();
    let app = laravel::Application::configure()
        .for_testing(&dir)
        .with_env("APP_LOCALE", "vi")
        .with_providers(|providers| {
            providers.add(SaolaServiceProvider::new().with_minijinja_helpers());
        })
        .with_views(move |views, _| {
            views.namespace("test", &view_dir);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/hello", async || view("test::page", ()));
            });
        })
        .create();

    app.get("/hello").await.assert_ok().assert_see("Chào An!|Chào An!|Trang chủ|No text|Default");

    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

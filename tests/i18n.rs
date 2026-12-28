#![cfg(feature = "i18n")]

use std::collections::BTreeMap;
use std::sync::Arc;

use saola_kit::i18n::{
    ClientCatalogs, I18nError, LanguageJson, LanguageNode, LanguageTree, MemoryLanguageStore,
    ScopeDefinition, TextResolver,
};

#[test]
fn language_tree_flatten_nest_empty_values_and_guards() {
    let mut flat = BTreeMap::new();
    flat.insert("save".to_owned(), "".to_owned());
    flat.insert("auth.failed".to_owned(), "Sai tài khoản".to_owned());
    flat.insert("module-name.deep.label".to_owned(), "Value".to_owned());

    let nested = LanguageTree::nest(&flat).unwrap();
    assert_eq!(LanguageTree::get(&nested, "save"), Some(""));
    assert_eq!(LanguageTree::get(&nested, "auth.failed"), Some("Sai tài khoản"));
    assert_eq!(LanguageTree::flatten(&nested).unwrap(), flat);

    // Prototype pollution guards
    for forbidden in ["__proto__", "constructor", "prototype"] {
        let mut bad = BTreeMap::new();
        bad.insert(format!("a.{forbidden}.b"), "x".to_owned());
        assert!(matches!(
            LanguageTree::nest(&bad),
            Err(I18nError::InvalidSegment(_))
        ));
    }

    // Conflict guard (leaf vs branch)
    let mut conflict = BTreeMap::new();
    conflict.insert("save".to_owned(), "Save".to_owned());
    conflict.insert("save.label".to_owned(), "Conflict".to_owned());
    assert!(matches!(
        LanguageTree::nest(&conflict),
        Err(I18nError::ConflictingPath(_))
    ));

    // Depth limit: 32 levels OK (root depth 0..=32 => 33 segments? Wait: depth 0..=32 is checked > 32)
    let ok_key = (0..=32).map(|i| format!("k{i}")).collect::<Vec<_>>().join(".");
    let mut ok_map = BTreeMap::new();
    ok_map.insert(ok_key, "ok".to_owned());
    assert!(LanguageTree::nest(&ok_map).is_ok());

    let too_deep = (0..=33).map(|i| format!("k{i}")).collect::<Vec<_>>().join(".");
    let mut deep_map = BTreeMap::new();
    deep_map.insert(too_deep, "fail".to_owned());
    assert!(matches!(
        LanguageTree::nest(&deep_map),
        Err(I18nError::MaxDepthExceeded)
    ));

    // 512-byte key limit
    let exact_512 = "a".repeat(512);
    let mut map_512 = BTreeMap::new();
    map_512.insert(exact_512, "ok".to_owned());
    assert!(LanguageTree::nest(&map_512).is_ok());

    let over_512 = "a".repeat(513);
    let mut map_513 = BTreeMap::new();
    map_513.insert(over_512, "fail".to_owned());
    assert!(matches!(
        LanguageTree::nest(&map_513),
        Err(I18nError::KeyTooLong(_))
    ));
}

#[test]
fn language_json_matches_php_language_json_test() {
    // Nested objects, root leaves, unicode, escaped strings
    let tree = LanguageJson::decode_default(
        r#"{"save":"Lưu","module-name":{"label":"Line\n\"quote\""}}"#,
    )
    .unwrap();
    assert_eq!(LanguageTree::get(&tree, "save"), Some("Lưu"));
    assert_eq!(
        LanguageTree::get(&tree, "module-name.label"),
        Some("Line\n\"quote\"")
    );

    // Duplicate keys including equivalent unicode escapes must be rejected
    for json in [
        r#"{"save":"a","save":"b"}"#,
        r#"{"group":{"save":"a","\u0073ave":"b"}}"#,
    ] {
        assert!(
            matches!(LanguageJson::decode_default(json), Err(I18nError::DuplicateJsonKey(_))),
            "expected DuplicateJsonKey for `{json}`"
        );
    }

    // Invalid types, syntax, and forbidden keys rejected
    for json in [
        "[]",
        r#"{"x":null}"#,
        r#"{"x":[]}"#,
        r#"{"x":1}"#,
        r#"{"x":true}"#,
        r#"{"x":"y",}"#,
        r#"{"x":"y"} trailing"#,
        r#"{"__proto__":{"x":"y"}}"#,
    ] {
        assert!(
            LanguageJson::decode_default(json).is_err(),
            "invalid payload must fail: `{json}`"
        );
    }

    // Resource limits enforced
    assert!(matches!(
        LanguageJson::decode(r#"{"a":"a","b":"b"}"#, 2, 100),
        Err(I18nError::JsonTooLarge)
    ));
    assert!(matches!(
        LanguageJson::decode(r#"{"a":"a","b":"b"}"#, 1000, 1),
        Err(I18nError::TooManyKeys)
    ));

    // LanguageNode serializes without enum wrapper tags
    let serialized = serde_json::to_value(LanguageNode::Branch(tree)).unwrap();
    assert_eq!(
        serialized,
        serde_json::json!({
            "save": "Lưu",
            "module-name": { "label": "Line\n\"quote\"" }
        })
    );
}

#[test]
fn text_resolver_replaces_case_variants_preserves_empty_and_falls_back() {
    let store = Arc::new(MemoryLanguageStore::new());
    store
        .insert_json(
            "vi",
            10,
            r#"{"save":"","greet":"Xin chào :Name (:NAME) từ :other","only_vi":"VN"}"#,
        )
        .unwrap();
    store
        .insert_json("en", 5, r#"{"save":"Save","only_en":"English fallback"}"#)
        .unwrap();

    let resolver = TextResolver::new(store, "vi", "en");

    // Empty string leaf in primary locale is preserved (does not fall back to English)
    assert_eq!(resolver.text("save", &[], None, None), "");
    assert_eq!(resolver.text("save", &[], None, Some("en")), "Save");

    // Replacement value containing `:other` must NOT be double-substituted
    let msg = resolver.text("greet", &[("name", "an:other"), ("other", "saola")], None, None);
    assert_eq!(msg, "Xin chào An:other (AN:OTHER) từ saola");

    assert_eq!(
        resolver.text("only_en", &[], None, None),
        "English fallback"
    );
    assert_eq!(
        resolver.text("missing", &[], Some(""), None),
        ""
    );
    assert_eq!(
        resolver.text("missing", &[], Some("Default text"), None),
        "Default text"
    );
    assert_eq!(resolver.text("missing.key", &[], None, None), "missing.key");
}

#[test]
fn client_catalogs_matches_php_scope_hash_and_held_filtering() {
    // Exact PHP oracle: "chat:" . substr(hash("sha256", json_encode(["chat"])), 0, 16)
    assert_eq!(
        ClientCatalogs::scope_id("chat", &["chat".to_owned()]),
        "chat:c687c7d00577fbdc"
    );

    let store = Arc::new(MemoryLanguageStore::new());
    store
        .insert_json(
            "vi",
            12,
            r#"{"chat":{"send":"Gửi","buzz":"BUZZ"},"admin":{"secret":"Ẩn"}}"#,
        )
        .unwrap();
    store
        .insert_json("en", 7, r#"{"chat":{"send":"Send"},"admin":{"secret":"Hidden"}}"#)
        .unwrap();

    let resolver = TextResolver::new(store, "vi", "en");
    let mut scopes = BTreeMap::new();
    scopes.insert("chat".to_owned(), ScopeDefinition::new(["chat"]));
    let catalogs = ClientCatalogs::new(resolver, scopes);

    let full = catalogs.client_config("chat", Some("vi"), None, None).unwrap();
    assert_eq!(full.scope, "chat:c687c7d00577fbdc");
    assert_eq!(full.catalogs.len(), 2);
    assert_eq!(
        LanguageTree::get(&full.catalogs["vi"].messages, "chat.send"),
        Some("Gửi")
    );
    assert_eq!(
        LanguageTree::get(&full.catalogs["vi"].messages, "admin.secret"),
        None
    );

    // Held header matches vi=12 -> only en=7 travels
    let held = format!("{};vi=12", full.scope);
    let partial = catalogs
        .client_config("chat", Some("vi"), Some(&held), None)
        .unwrap();
    assert_eq!(partial.catalogs.len(), 1);
    assert!(partial.catalogs.contains_key("en"));
    assert_eq!(
        ClientCatalogs::language_revision_header(&partial),
        Some("chat:c687c7d00577fbdc;en=7".to_owned())
    );

    // without_held matches PHP ClientCatalogsHeldTest
    let full_again = catalogs.client_config("chat", Some("vi"), None, None).unwrap();
    let stripped_all = ClientCatalogs::without_held(
        full_again.clone(),
        Some("chat:c687c7d00577fbdc;vi=12;en=7"),
    );
    assert!(stripped_all.catalogs.is_empty());
    assert_eq!(stripped_all.locale, "vi");
    assert_eq!(stripped_all.fallback_locale, "en");
    assert_eq!(stripped_all.scope, "chat:c687c7d00577fbdc");

    for garbage in [
        None,
        Some(""),
        Some("chat:oldscope;vi=12;en=7"),
        Some("chat:c687c7d00577fbdc;vi=x;en"),
        Some("nonsense"),
    ] {
        let kept = ClientCatalogs::without_held(full_again.clone(), garbage);
        assert_eq!(kept.catalogs.len(), 2, "failed for {garbage:?}");
    }
}

#[test]
fn context_la_scope_ngam_dinh_khong_can_khai_bao() {
    let store = Arc::new(MemoryLanguageStore::new());
    store
        .insert_json("vi", 1, r#"{"web":{"save":"Lưu"},"admin":{"secret":"Ẩn"}}"#)
        .unwrap();
    let resolver = TextResolver::new(store, "vi", "en");
    let catalogs = ClientCatalogs::new(resolver, BTreeMap::new()).with_contexts(["web"]);

    let cfg = catalogs.client_config("web", Some("vi"), None, None).unwrap();
    assert_eq!(LanguageTree::get(&cfg.catalogs["vi"].messages, "web.save"), Some("Lưu"));
    assert_eq!(LanguageTree::get(&cfg.catalogs["vi"].messages, "admin.secret"), None);
    assert!(catalogs.client_config("admin", Some("vi"), None, None).is_err(), "không phải context đã khai");
}

#[test]
fn file_store_merges_group_files_and_context_scopes_see_only_their_group() {
    use saola_kit::i18n::FileLanguageStore;

    let dir = std::env::temp_dir().join(format!("saola-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("vi")).unwrap();
    std::fs::write(dir.join("vi/admin.json"), r#"{"categories":{"title":"Danh mục"}}"#).unwrap();
    std::fs::write(dir.join("vi/web.json"), r#"{"nav":{"home":"Trang chủ"}}"#).unwrap();
    std::fs::write(dir.join("vi/auth.json"), r#"{"failed":"Sai tài khoản"}"#).unwrap();
    // `lang/<locale>.json` is the framework's: English text to its translation, not a catalog of keys
    std::fs::write(dir.join("vi.json"), r#"{"All rights reserved.":"Giữ mọi quyền."}"#).unwrap();

    let resolver = TextResolver::new(Arc::new(FileLanguageStore::new(&dir)), "vi", "en");
    let catalogs = ClientCatalogs::new(resolver, BTreeMap::new()).with_contexts(["admin", "web", "api"]);

    let admin = catalogs.snapshot("admin", "vi").unwrap().messages;
    assert_eq!(LanguageTree::get(&admin, "admin.categories.title"), Some("Danh mục"));
    assert_eq!(LanguageTree::get(&admin, "web.nav.home"), None);
    assert_eq!(LanguageTree::get(&admin, "auth.failed"), None); // server-only group never reaches a client
    let web = catalogs.snapshot("web", "vi").unwrap().messages;
    assert_eq!(LanguageTree::get(&web, "web.nav.home"), Some("Trang chủ"));
    assert_eq!(LanguageTree::get(&web, "admin.categories.title"), None);
    assert!(catalogs.snapshot("mobile", "vi").is_err()); // undeclared context is not a scope
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(feature = "context")]
#[tokio::test]
async fn provider_makes_every_declared_context_a_language_scope() {
    use saola_kit::SaolaServiceProvider;
    use saola_kit::context::{ContextSpec, ContextTarget};

    let provider = SaolaServiceProvider::new()
        .with_context(ContextSpec::new("admin").with_prefix("/admin").with_target(ContextTarget::WebHydrate))
        .with_context(ContextSpec::new("api").with_prefix("/api").with_target(ContextTarget::Api));
    let app = laravel::Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(move |providers| { providers.add(provider); })
        .create();
    app.scope(async || {
        let catalogs = laravel::resolve::<ClientCatalogs>().await.unwrap();
        assert!(catalogs.definition("admin").is_ok());
        assert!(catalogs.definition("api").is_ok());
        assert!(catalogs.definition("web").is_err()); // not declared here
        Ok::<_, laravel::Error>(())
    }).await.unwrap();
}

#[cfg(feature = "context")]
#[tokio::test]
async fn provider_defaults_to_project_lang_dir() {
    use saola_kit::SaolaServiceProvider;
    use saola_kit::context::{ContextSpec, ContextTarget};

    let base = std::env::temp_dir().join(format!("saola-provider-lang-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("lang/vi")).unwrap();
    std::fs::write(base.join("lang/vi/web.json"), r#"{"nav":{"home":"Trang chủ"}}"#).unwrap();

    let provider = SaolaServiceProvider::new()
        .with_context(ContextSpec::new("web").with_target(ContextTarget::WebHydrate));
    let app = laravel::Application::configure()
        .for_testing(&base)
        .with_providers(move |providers| { providers.add(provider); })
        .create();
    app.scope(async || {
        let resolver = laravel::resolve::<TextResolver>().await.unwrap();
        assert_eq!(resolver.text("web.nav.home", &[], None, Some("vi")), "Trang chủ");
        let catalogs = laravel::resolve::<ClientCatalogs>().await.unwrap();
        let web = catalogs.snapshot("web", "vi").unwrap().messages;
        assert_eq!(LanguageTree::get(&web, "web.nav.home"), Some("Trang chủ"));
        Ok::<_, laravel::Error>(())
    }).await.unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

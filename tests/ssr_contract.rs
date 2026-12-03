//! Hợp đồng helper SSR với `saola-compiler` (`emit_jinja::SSR_HELPERS`, SPEC §17.14–17.15), kiểm bằng MiniJinja trần.
#![cfg(feature = "view")]

use std::sync::Arc;

use laravel::view::minijinja::{Environment, context};
use saola_kit::context::{ContextRegistry, ContextSpec, RouteEntry, SharedRouteIndex};
use saola_kit::i18n::{MemoryLanguageStore, TextResolver};
use saola_kit::view::{SsrSite, register_ssr_helpers};
use std::sync::Mutex;

/// Bản sao `SSR_HELPERS` của compiler: đổi bên đó thì phải đổi ở đây (và đăng ký thêm helper).
const SSR_HELPERS: &[&str] = &[
    "trans", "text", "__", "site_url", "site_app_url", "site_asset", "site_locale", "site_languages", "route",
    "count", "sprintf", "json_encode", "range", "truthy", "empty", "index_of", "auth_user",
];

struct Site;
impl SsrSite for Site {
    fn url(&self, s: &str, l: Option<&str>) -> String { format!("u:{s}:{}", l.unwrap_or("-")) }
    fn app_url(&self, p: &str, _: Option<&str>) -> String { format!("a:{p}") }
    fn asset(&self, p: &str, _: Option<&str>) -> String { format!("s:{p}") }
    fn languages(&self) -> serde_json::Value { serde_json::json!(["vi"]) }
}

fn env() -> Environment<'static> {
    let store = Arc::new(MemoryLanguageStore::new());
    store.insert_json("vi", 1, r#"{"k":"Chào :name, :Name, :NAME"}"#).unwrap();
    let resolver = Arc::new(TextResolver::new(store, "vi", "en"));
    let mut reg = ContextRegistry::default();
    reg.add_context(ContextSpec::new("web").with_hosts(["a.test"]));
    reg.add_route(RouteEntry::new("web.home", "/"));
    let routes = SharedRouteIndex::new(Arc::new(Mutex::new(reg)), "http://a.test".to_owned());
    let mut env = Environment::new();
    env.set_undefined_behavior(laravel::view::minijinja::UndefinedBehavior::SemiStrict);
    register_ssr_helpers(&mut env, resolver, Some(routes), Some(Arc::new(Site)));
    env
}

fn r(src: &str) -> String {
    env().render_str(src, context! { n => 2, s => "x", none_v => (), list => vec![1, 2], empty_l => Vec::<i32>::new() }).map(|o| match o.as_str() { "True" => "true".into(), "False" => "false".into(), _ => o }).unwrap_or_else(|e| format!("ERR {e}"))
}

#[test]
fn moi_helper_trong_hop_dong_deu_duoc_dang_ky() {
    for name in SSR_HELPERS {
        assert_eq!(r(&format!("{{{{ {name} is defined }}}}")), "true", "thiếu helper `{name}`");
    }
}

#[test]
fn truthy_theo_js() {
    // sai: false, none, 0, '', undefined; đúng: '0', [], {}
    let t = |e: &str| r(&format!("{{{{ truthy({e}) }}}}"));
    for f in ["false", "none", "0", "''", "nope"] {
        assert_eq!(t(f), "false", "{f}");
    }
    for v in ["true", "'0'", "[]", "{}", "1", "'a'"] {
        assert_eq!(t(v), "true", "{v}");
    }
}

#[test]
fn empty_nhu_app_helper_cua_client() {
    let e = |x: &str| r(&format!("{{{{ empty({x}) }}}}"));
    for v in ["none", "false", "0", "''", "'0'", "[]", "{}", "nope"] {
        assert_eq!(e(v), "true", "{v}");
    }
    for v in ["1", "'a'", "[0]", "{'a': 1}", "true"] {
        assert_eq!(e(v), "false", "{v}");
    }
}

#[test]
fn index_of_dem_theo_utf16_va_tra_tru_mot() {
    assert_eq!(r("{{ index_of(['a','b','c'], 'b') }}"), "1");
    assert_eq!(r("{{ index_of(['a'], 'z') }}"), "-1");
    assert_eq!(r("{{ index_of('xin chào', 'chào') }}"), "4");
    assert_eq!(r("{{ index_of('😀ab', 'b') }}"), "3"); // emoji = 2 đơn vị UTF-16
    assert_eq!(r("{{ index_of('abc', 'z') }}"), "-1");
}

#[test]
fn text_thay_the_va_mac_dinh() {
    assert_eq!(r("{{ text('k', {'name': 'lan'}) }}"), "Chào lan, Lan, LAN");
    assert_eq!(r("{{ __('k', {'name': 'lan'}) }}"), "Chào lan, Lan, LAN");
    assert_eq!(r("{{ trans('thieu', {}, 'Mặc định') }}"), "Mặc định");
    assert_eq!(r("{{ trans('thieu', 'Cũ') }}"), "Cũ");
    assert_eq!(r("{{ text('thieu') }}"), "thieu");
}

#[test]
fn sprintf_count_json_range() {
    assert_eq!(r("{{ sprintf('%s (%d) %%', 'a', 3) }}"), "a (3) %");
    assert_eq!(r("{{ sprintf('%2$s-%1$s', 'a', 'b') }}"), "b-a");
    assert!(r("{{ sprintf('%s') }}").starts_with("ERR"));
    assert_eq!(r("{{ count(list) }}|{{ count(empty_l) }}|{{ count(none) }}|{{ count('abc') }}"), "2|0|0|0");
    assert_eq!(r("{{ json_encode({'a': [1, 'b']}) }}"), "{\"a\":[1,\"b\"]}");
    assert_eq!(r("{% for i in range(1, 4) %}{{ i }}{% endfor %}"), "123");
}

#[test]
fn site_route_va_auth_user() {
    assert_eq!(r("{{ site_url('about') }}|{{ site_url('x', 'en') }}|{{ site_app_url('/p') }}|{{ site_asset('a.png') }}"), "u:about:-|u:x:en|a:/p|s:a.png");
    assert_eq!(r("{{ site_languages() | join(',') }}"), "vi");
    assert_eq!(r("{{ site_locale() }}"), "vi");
    // route() cần context của request: kiểm ở tests/ssr_page.rs (trang SSR thật)
    // auth_user đọc `__auth_user__` của lần render; vắng → none
    assert_eq!(r("{{ auth_user() is none }}"), "true");
    let e = env();
    let out = e.render_str("{{ auth_user()['name'] }}", context! { __auth_user__ => context! { name => "Lan" } }).unwrap();
    assert_eq!(out, "Lan");
    let out = e.render_str("{{ site_locale() }}", context! { __locale__ => "en" }).unwrap();
    assert_eq!(out, "en");
}

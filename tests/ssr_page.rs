//! SSR trọn vòng: template Jinja do `saola-compiler` sinh (`tests/ssr/*.html`, nguồn `.sao` cạnh đó; sinh lại bằng
//! `rust-saoc view-ssr tests/ssr/X.sao > tests/ssr/X.html`) được `PageResponse::ssr` render trong laravel-rust thật.
#![cfg(feature = "view")]

mod common;

use std::sync::Arc;

use laravel::http::Request;
use laravel::testing::prelude::*;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, RouteEntry, set_current_context};
use saola_kit::envelope::{ClientAuthProjection, ClientAuthUser, render};
use saola_kit::i18n::MemoryLanguageStore;
use saola_kit::view::SsrSite;
use serde_json::json;

struct Site;
impl SsrSite for Site {
    fn url(&self, slug: &str, locale: Option<&str>) -> String {
        format!("https://site.test/{}/{slug}", locale.unwrap_or("-"))
    }
    fn app_url(&self, path: &str, _: Option<&str>) -> String {
        format!("https://app.site.test{path}")
    }
    fn asset(&self, path: &str, _: Option<&str>) -> String {
        format!("https://cdn.site.test/{path}")
    }
    fn languages(&self) -> serde_json::Value {
        json!(["vi", "en"])
    }
}

const MESSAGES: &str = r#"{"nav":{"about":"Giới thiệu"},"landing":{"hello":"Chào :name!","description":"Mô tả :Name"}}"#;

const SHELL: &str = "<html><head><title>{{ saola_ssr_meta_title }}</title><meta name=\"description\" content=\"{{ saola_ssr_meta_description }}\"></head><body><div id=\"app\">{{ saola_ssr_html | safe }}</div><script type=\"application/json\" data-ref=\"saola-ssr\">{{ saola_ssr_boot_json | default('') | safe }}</script></body></html>";

fn page(request: &Request, login: bool) -> laravel::http::Response {
    set_current_context("web");
    let mut page = render(
        "web.landing",
        json!({ "name": "Lan", "n": 7, "rows": [{"l": "A", "c": 1}, {"l": "B", "c": 2}] }),
    )
    .shell("t::shell")
    .locale("vi")
    .ssr("t::landing")
    .ssr_system("__layout__", "t::")
    .ssr_system("__component__", "t::");
    if login {
        page = page.auth(ClientAuthProjection::authenticated(
            "web",
            ClientAuthUser::new(1).with_field("name", "Lan"),
        ));
    }
    page.into_response_for(request)
}

fn app(dir: &std::path::Path) -> laravel::Application {
    let store = Arc::new(MemoryLanguageStore::new());
    store
        .insert_json("vi", 1, MESSAGES)
        .unwrap();
    let provider = SaolaServiceProvider::new()
        .with_context(ContextSpec::new("web").with_hosts(["app.test"]))
        .with_route(RouteEntry::new("web.home", "/trang-chu"))
        .with_language_store(store)
        .with_ssr_site(Arc::new(Site));
    let view_dir = dir.to_path_buf();
    common::configure()
        .with_providers(move |providers| {
            providers.add(provider);
        })
        .with_views(move |views, _| {
            views.namespace("t", &view_dir);
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/landing", async |request: Request| page(&request, false));
                route.get("/landing-in", async |request: Request| page(&request, true));
                route.get("/doc", async |request: Request| {
                    render("web.doc", json!({ "name": "Lan" }))
                        .locale("vi")
                        .title("Mặc định")
                        .ssr_document("t::docpage")
                        .ssr_system("__system__", "t::")
                        .ssr_system("__layout__", "t::")
                        .into_response_for(&request)
                });
            });
        })
        .create()
}

/// Hệ thống (view cha, viết tay): tài liệu HTML đầy đủ, các block meta mặc định, `#app-root` chứa block `page`.
const SYSTEM_APP: &str = "<!DOCTYPE html><html lang=\"{{ saola_locale }}\"><head><title>{% block section__meta_title %}{{ saola_title }}{% endblock %}</title>{% set css %}{% block section__meta_stylesheet %}{% endblock %}{% endset %}{% if css %}<link rel=\"stylesheet\" href=\"{{ css }}\">{% endif %}</head><body><div id=\"app-root\">{% block page %}{% endblock %}</div><script>window.APP_CONFIGS={{ saola_boot_json | safe }};</script><script type=\"application/json\" data-ref=\"saola-ssr\">{{ saola_ssr_boot_json | safe }}</script></body></html>";

fn setup() -> std::path::PathBuf {
    // thư mục riêng cho mỗi test (các test chạy song song và tự xoá thư mục của mình)
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("saola_kit_ssr_{}_{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["layout", "badge", "landing"] {
        let src = std::fs::read_to_string(format!("{}/tests/ssr/{f}.html", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(dir.join(format!("{f}.html")), src).unwrap();
    }
    for f in ["doclayout", "docpage"] {
        let src = std::fs::read_to_string(format!("{}/tests/ssr/{f}.html", env!("CARGO_MANIFEST_DIR"))).unwrap();
        std::fs::write(dir.join(format!("{f}.html")), src).unwrap();
    }
    std::fs::write(dir.join("app.html"), SYSTEM_APP).unwrap();
    std::fs::write(dir.join("shell.html"), SHELL).unwrap();
    dir
}

#[tokio::test]
async fn trang_ssr_co_marker_meta_va_helper() {
    let dir = setup();
    let app = app(&dir);
    let res = app.get("/landing").await;
    dump_for_hydrate_gate(&res.text());
    res.assert_ok()
        // meta lấy từ @section, text() thay :name / :Name
        .assert_see("<title>Trang Lan</title>")
        .assert_see("content=\"Mô tả Lan\"")
        // thân trang + layout, marker có viewId gốc
        .assert_see("Chào Lan!")
        .assert_see("<!--s:v:")
        .assert_see("-block-doc-s-->")
        .assert_see("Giới thiệu")
        // helper site_* của ứng dụng và route() theo context
        .assert_see("https://site.test/vi/about")
        .assert_see("https://app.site.test/agents")
        .assert_see("http://app.test/trang-chu")
        .assert_see("<i class=")
        // sprintf / json_encode / count / include component
        .assert_see("Lan-7")
        .assert_see("[{&quot;l&quot;:&quot;A&quot;")
        .assert_see("sdoc-2o3-s-->2<!--")
        .assert_see("-e1o1-s-->A<!--")
        .assert_see("-e1o2-s-->2<!--")
        .assert_see("<span class=\"")
        // boot script cho client: hydrate thay vì mount
        .assert_see("data-ref=\"saola-ssr\">{\"container\":\"#app-root\",\"view\":\"web.landing\",\"viewId\":\"rfd237d14\"}")
        // khách
        .assert_see("khách")
        .assert_dont_see("xin chào");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn trang_ssr_nhanh_dang_nhap_va_json_khong_render() {
    let dir = setup();
    let app = app(&dir);
    app.get("/landing-in")
        .await
        .assert_ok()
        .assert_see("xin chào Lan")
        .assert_dont_see("khách");
    // yêu cầu SPA vẫn nhận phong bì JSON, không có HTML SSR
    app.get("/landing")
        .header("x-saola-client", "2")
        .await
        .assert_ok()
        .assert_dont_see("<!--s:v:");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Cổng hydrate của saola-compiler (`gates/hydrate.sh`) đặt `SSR_DUMP=<thư mục>`: ghi phần `#app` do KIT render (đúng HTML người dùng nhận)
/// và id gốc, để client thật hydrate lại bằng JS của cùng các tệp `.sao`.
fn dump_for_hydrate_gate(body: &str) {
    let Ok(dir) = std::env::var("SSR_DUMP") else { return };
    let start = body.find("<div id=\"app\">").expect("shell có #app") + "<div id=\"app\">".len();
    let end = body.rfind("</div><script type=").expect("shell đóng #app");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(format!("{dir}/landing.html"), &body[start..end]).unwrap();
    let meta = json!({
        "locale": "vi",
        "messages": serde_json::from_str::<serde_json::Value>(MESSAGES).unwrap(),
        "viewId": saola_kit::envelope::ssr::root_view_id("web.landing"),
        "data": { "name": "Lan", "n": 7, "rows": [{"l": "A", "c": 1}, {"l": "B", "c": 2}] },
    });
    std::fs::write(format!("{dir}/landing.json"), meta.to_string()).unwrap();
}

#[tokio::test]
async fn ssr_document_la_ca_trang_qua_view_he_thong() {
    let dir = setup();
    let app = app(&dir);
    let res = app.get("/doc").await;
    res.assert_ok()
        // @section của trang ghi đè block của view hệ thống (không cần render meta riêng)
        .assert_see("<title>Doc Lan</title>")
        .assert_see("<link rel=\"stylesheet\"") // block meta:stylesheet chỉ có ở chuỗi doc
        .assert_see("<!DOCTYPE html><html lang=\"vi\">")
        // thân layout nằm trong #app-root, marker hydrate nguyên vẹn
        .assert_see("<div id=\"app-root\"><!--s:v:")
        .assert_see("doc-root")
        .assert_see("<h1")
        // boot data do view hệ thống in từ biến kit cấp
        .assert_see("window.APP_CONFIGS=")
        .assert_see("data-ref=\"saola-ssr\">{\"container\":\"#app-root\",\"view\":\"web.doc\"")
        // không qua shell
        .assert_dont_see("saola_ssr_html");
    // yêu cầu SPA vẫn là phong bì JSON
    app.get("/doc").header("x-saola-client", "2").await.assert_ok().assert_dont_see("<!DOCTYPE");
    let _ = std::fs::remove_dir_all(&dir);
}

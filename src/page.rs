//! Saola page response: one handler call answers a full load with an HTML document (server-rendered when the view has a
//! compiled SSR template, otherwise a shell the client fills) and an SPA navigation with a JSON envelope, from the same data.
//!
//! What the client needs to boot (`APP_CONFIGS`) is assembled here, not in each app: the client route table comes from the
//! routes declared with [`ContextRoute::page`](crate::context::ContextRoute::page), the view-name prefixes and `__site` go
//! into `systemData`, the language catalog is the context's scope, and `ssrData` maps every view of the `@extends` chain to
//! the id the server rendered it with. The app supplies only what is its own: data, title, locale, auth projection, `__site`.
use std::collections::BTreeMap;

use laravel::http::{IntoResponse, Request, Response};
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::context::{ClientPage, ContextRegistry, SharedRouteIndex};
use crate::envelope::{AppBootConfig, AuthClientConfig, ClientAuthProjection, ClientShare, Envelope, ViewContextState, render, wants_saola_json};
use crate::i18n::ClientCatalogs;

/// Compiled SSR templates live here (`rust-saoc` output), one file per view key: `web.modules.home.about` →
/// `resources/views/web/modules/home/about.html`.
pub const VIEWS_DIR: &str = "resources/views";
/// View of the HTML document every Saola page ends in (`{% extends __system__ ~ 'app' %}`).
pub const SYSTEM_SHELL: &str = "_system.app";

/// A page answer under construction; finish it with [`SaolaPage::respond`].
pub struct SaolaPage<T> {
    context: String,
    view: String,
    data: T,
    title: String,
    locale: Option<String>,
    auth: Option<ClientAuthProjection>,
    auth_client: Option<AuthClientConfig>,
    site: Value,
    revision: String,
}

impl<T: Serialize> SaolaPage<T> {
    /// `context` is the slug the page belongs to (`web`, `app`, `admin`); `view` the registry key of the page view.
    pub fn new(context: impl Into<String>, view: impl Into<String>, data: T) -> Self {
        Self {
            context: context.into(),
            view: view.into(),
            data,
            title: String::new(),
            locale: None,
            auth: None,
            auth_client: None,
            site: Value::Object(Map::new()),
            revision: String::new(),
        }
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Interface language of this answer; defaults to `SAOLA_DEFAULT_LOCALE`.
    pub fn locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    pub fn auth(mut self, auth: ClientAuthProjection) -> Self {
        self.auth = Some(auth);
        self
    }

    /// Standard Auth API transport for `App.Auth.client` (`APP_CONFIGS.shared.authClient`).
    pub fn auth_client(mut self, config: AuthClientConfig) -> Self {
        self.auth_client = Some(config);
        self
    }

    /// Both halves of the Standard Auth API at once.
    pub fn auth_state(self, state: crate::envelope::AuthState) -> Self {
        self.auth(state.auth).auth_client(state.auth_client)
    }

    /// Public settings of the website, read by views as `__site` on both sides.
    pub fn site(mut self, site: Value) -> Self {
        self.site = site;
        self
    }

    /// Revision of the compiled views; the client reloads when it changes (`X-Saola-View-Revision`).
    pub fn revision(mut self, revision: impl Into<String>) -> Self {
        self.revision = revision.into();
        self
    }

    pub async fn respond(self, request: &Request) -> Response {
        let locale = match self.locale {
            Some(locale) => locale,
            None => laravel::resolve::<crate::i18n::TextResolver>().await.map(|r| r.default_locale().to_owned()).unwrap_or_else(|_| "vi".to_owned()),
        };
        let auth = self.auth.unwrap_or_else(|| ClientAuthProjection::guest("web"));
        if wants_saola_json(request) {
            let envelope = Envelope::new(self.data).view(self.view).auth(auth).view_revision(self.revision).locale(locale);
            let has_site = self.site.as_object().is_some_and(|o| !o.is_empty());
            return if has_site { envelope.site(self.site) } else { envelope }.into_response();
        }

        let template = laravel::view::exists(&self.view).then(|| self.view.clone());
        let data = serde_json::to_value(&self.data).unwrap_or(Value::Null);
        let ssr = template.as_ref().map(|_| (self.view.as_str(), &data));
        let mut boot = boot_config(request, &self.context, &self.revision, &locale, &self.site, ssr).await;
        // The client's `App.Auth` starts from `shared.auth`: without it every visitor is a guest to client middleware.
        if let Ok(snapshot) = serde_json::to_value(&auth) {
            boot.shared.insert("auth".to_owned(), snapshot);
        }
        if let Some(config) = self.auth_client.as_ref().and_then(|c| serde_json::to_value(c).ok()) {
            boot.shared.insert("authClient".to_owned(), config);
        }

        let mut page = render(self.view, data)
            .auth(auth)
            .title(self.title)
            .locale(locale)
            .context(self.context.clone())
            .shell(SYSTEM_SHELL)
            .view_revision(self.revision)
            .boot_config(boot);
        if let Some(template) = template {
            page = page.ssr_document(template).ssr_site(self.site);
            for (name, prefix) in system_prefixes(&self.context) {
                page = page.ssr_system(name, prefix);
            }
        }
        page.into_response_for(request)
    }
}

/// View-name constants of a context (RUNTIME_CONTRACT §10), shared by Jinja and the client registry: a page writes
/// `@extends(__layout__ + 'site')` and both sides resolve `web.layouts.site`.
pub fn system_prefixes(context: &str) -> Vec<(&'static str, String)> {
    let dir = |d: &str| format!("{context}.{d}.");
    vec![
        ("__layout__", dir("layouts")),
        ("__module__", dir("modules")),
        ("__component__", dir("components")),
        ("__partial__", dir("partials")),
        ("__page__", dir("pages")),
        ("__template__", dir("templates")),
        ("__base__", format!("{context}.")),
    ]
}

/// `APP_CONFIGS` of a full page load. `ssr` = (view key, data) when the server rendered the page, so the client hydrates it.
pub async fn boot_config(request: &Request, context: &str, revision: &str, locale: &str, site: &Value, ssr: Option<(&str, &Value)>) -> AppBootConfig {
    let routing = ContextRouting::of(context).await;
    let shared = match laravel::resolve::<ClientShare>().await {
        Ok(share) => share.export(request),
        Err(_) => BTreeMap::new(),
    };

    let mut system = Map::new();
    for (name, prefix) in system_prefixes(context) {
        system.insert(name.to_owned(), Value::String(prefix));
    }
    system.insert("__context__".to_owned(), Value::String(context.to_owned()));
    system.insert("__site".to_owned(), site.clone());

    let mut boot = AppBootConfig::new();
    boot.context = Some(context.to_owned());
    boot.shared = shared.clone();
    boot.view = json!({
        "revision": revision,
        "contextViews": context,
        "contextEndpoint": "/_saola/context/",
        "systemData": system,
        "sharedData": shared,
        "ssrData": ssr.map(|(view, data)| ssr_chain(VIEWS_DIR, view, data)).unwrap_or(Value::Null),
    });
    boot.i18n = client_i18n(context, locale).await;
    boot.router = json!({
        "mode": "history",
        "base": routing.base,
        "context": context,
        "routes": routing.routes,
        "links": routing.links,
        "contexts": routing.contexts,
        "primary": routing.primary,
    });
    boot
}

/// `GET /_saola/context/{context}`: what the client needs to switch into another context without a reload.
pub async fn context_state(request: &Request, context: &str, revision: &str) -> laravel::Result<Response> {
    context_state_with_site(request, context, revision, Value::Null).await
}

/// [`context_state`] carrying the context's public settings as `systemData.__site`: a client that never loads a
/// document (a native app) reads `__site` from here, so pass the same object the pages give `SaolaPage::site`.
pub async fn context_state_with_site(request: &Request, context: &str, revision: &str, site: Value) -> laravel::Result<Response> {
    let registry = laravel::resolve::<ContextRegistry>().await?;
    if !registry.contexts().iter().any(|spec| spec.slug == context) {
        return Err(laravel::abort(404));
    }
    let routing = ContextRouting::of(context).await;
    let mut state = ViewContextState::new(context, revision, context, routing.primary);
    state.routes = routing.routes;
    state.links = routing.links;
    state.contexts = routing.contexts;
    if !site.is_null() {
        state.system_data.insert("__site".to_owned(), site);
    }
    if let Ok(share) = laravel::resolve::<ClientShare>().await {
        state.shared_data = share.export(request).into_iter().collect();
    }
    Ok(state.into_response())
}

/// The context's language scope for the client. `catalogs` serves `text()`; `trans()` of client 1.14 reads Laravel-style
/// `messages`, so the same tree is repeated there with its top-level keys as groups.
// ponytail: tree sent twice; drop `messages` once the client's `trans()` falls back to `catalogs`.
async fn client_i18n(context: &str, locale: &str) -> Option<Value> {
    let catalogs = laravel::resolve::<ClientCatalogs>().await.ok()?;
    let config = catalogs.client_config(context, Some(locale), None, None).ok()?;
    let mut value = serde_json::to_value(&config).ok()?;
    let messages: Map<String, Value> = config
        .catalogs
        .iter()
        .filter_map(|(code, catalog)| Some((code.clone(), json!({ "json": {}, "groups": serde_json::to_value(&catalog.messages).ok()? }))))
        .collect();
    value.as_object_mut()?.insert("messages".to_owned(), Value::Object(messages));
    Some(value)
}

/// The language scope a packaged client carries: the context's own locales listed in `dist.locales` of `sao.config.json`
/// (the first one is the default), so an app with no server to ask still has every text. Unset: the fallback locale only.
async fn dist_i18n(context: &str) -> Option<Value> {
    let config: Value = std::fs::read_to_string("sao.config.json").ok().and_then(|raw| serde_json::from_str(&raw).ok()).unwrap_or_default();
    let locales: Vec<&str> = config["dist"]["locales"].as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let Some((first, rest)) = locales.split_first() else { return client_i18n(context, "").await };
    let mut merged = client_i18n(context, first).await?;
    for locale in rest {
        let extra = client_i18n(context, locale).await?;
        for key in ["catalogs", "messages"] {
            if let (Some(into), Some(from)) = (merged[key].as_object_mut(), extra[key].as_object()) {
                into.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
    }
    Some(merged)
}

/// `ssrData`: for the page and each layout above it, the id the server rendered it with, so the client claims the right DOM
/// instead of guessing from the outermost `s:v:` marker. A compiled template gives its parent the id `__VIEW_ID__ ~ '-<suffix>'`.
pub fn ssr_chain(views_dir: &str, view_key: &str, data: &Value) -> Value {
    fn between<'s>(source: &'s str, open: &str, close: char) -> Option<&'s str> {
        let rest = &source[source.find(open)? + open.len()..];
        Some(&rest[..rest.find(close)?])
    }

    let context = view_key.split('.').next().unwrap_or_default();
    let page_id = crate::envelope::ssr::root_view_id(view_key);
    let mut out = Map::new();
    out.insert(view_key.to_owned(), json!({ "instances": { page_id.clone(): { "viewId": page_id, "data": data } } }));
    let (mut name, mut id) = (view_key.to_owned(), page_id);
    // a layout chain deeper than this is a cycle
    for _ in 0..8 {
        let Ok(source) = std::fs::read_to_string(format!("{views_dir}/{}.html", name.replace('.', "/"))) else { break };
        let (Some(suffix), Some(layout)) = (between(&source, "__VIEW_ID__ ~ '-", '\''), between(&source, "{% extends (__layout__ ~ \"", '"')) else { break };
        let parent = format!("{context}.layouts.{layout}");
        let parent_id = format!("{id}-{suffix}");
        out.insert(parent.clone(), json!({ "instances": { parent_id.clone(): { "viewId": parent_id, "parent": { "id": id } } } }));
        (name, id) = (parent, parent_id);
    }
    Value::Object(out)
}

/// What `saola dist` needs to package a context without a running server, in the shape of the builder's `export-dist.php`:
/// per context the client route table, `href()` links, the language scope and the view-name constants. No request, no
/// controller, no data: only what is declared at boot. `__site` is not known here and is left out.
pub async fn dist_runtime(contexts: &[String]) -> Value {
    let mut out = Map::new();
    for context in contexts {
        let routing = ContextRouting::of(context).await;
        let mut system = Map::new();
        for (name, prefix) in system_prefixes(context) {
            system.insert(name.to_owned(), Value::String(prefix));
        }
        system.insert("__context__".to_owned(), Value::String(context.clone()));
        out.insert(
            context.clone(),
            json!({
                "routes": routing.routes,
                "href": { "context": context, "links": routing.links, "contexts": routing.contexts, "primary": routing.primary },
                "i18n": dist_i18n(context).await,
                "view": { "contextViews": context, "revision": "", "systemData": system },
            }),
        );
    }
    Value::Object(out)
}

/// Write [`dist_runtime`] to a file for `saola dist` (`dist.runtime` in `sao.config.json`), so a client-only build reads the
/// routes from here instead of declaring them a second time.
///
/// `contexts` empty means every context that has a client (not `Api`).
pub(crate) async fn write_dist_runtime(contexts: &[String], out: &str) -> laravel::Result<Vec<String>> {
    let registry = laravel::resolve::<ContextRegistry>().await?;
    let known: Vec<String> = registry.contexts().iter().filter(|s| !matches!(s.target, crate::context::ContextTarget::Api)).map(|s| s.slug.clone()).collect();
    let chosen = if contexts.is_empty() { known.clone() } else { contexts.to_vec() };
    if let Some(unknown) = chosen.iter().find(|c| !known.contains(c)) {
        return Err(laravel::Error::msg(format!("context `{unknown}` has no client (known: {})", known.join(", "))));
    }
    let json = serde_json::to_string_pretty(&dist_runtime(&chosen).await)?;
    if let Some(dir) = std::path::Path::new(out).parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, json)?;
    Ok(chosen)
}

#[laravel::console::command("saola:export-dist")]
pub async fn export_dist(
    /// Contexts to export; default: every context with a client.
    contexts: Vec<String>,
    /// File to write, relative to the project.
    #[arg(long, default_value = "storage/saola/dist-runtime.json")]
    out: String,
    console: &mut laravel::console::Console,
) -> laravel::Result<()> {
    let chosen = write_dist_runtime(&contexts, &out).await?;
    console.success(format!("Exported {} to `{out}`.", chosen.join(", ")));
    Ok(())
}

struct ContextRouting {
    base: String,
    routes: Vec<Value>,
    links: BTreeMap<String, Value>,
    contexts: BTreeMap<String, Value>,
    primary: String,
}

impl ContextRouting {
    async fn of(context: &str) -> Self {
        let base = match laravel::resolve::<ContextRegistry>().await {
            Ok(registry) => registry.contexts().iter().find(|s| s.slug == context).map(|s| s.prefix.trim().to_owned()).filter(|p| !p.is_empty()).unwrap_or_else(|| "/".to_owned()),
            Err(_) => "/".to_owned(),
        };
        let mut out = Self { base, routes: Vec::new(), links: BTreeMap::new(), contexts: BTreeMap::new(), primary: laravel::config().app.url.clone() };
        let Ok(shared) = laravel::resolve::<SharedRouteIndex>().await else { return out };
        out.routes = client_routes(&shared.pages(), context);
        if let Ok(index) = shared.index() {
            let links = index.client_links(context, &[]);
            out.primary = links.primary;
            out.links = links.links.into_iter().filter_map(|(k, v)| Some((k, serde_json::to_value(v).ok()?))).collect();
            let page_names: std::collections::HashSet<&str> = out
                .routes
                .iter()
                .filter_map(|r| r.get("name").and_then(|v| v.as_str()))
                .collect();
            for (name, entry) in index.context_link_entries(context) {
                if !page_names.contains(name.as_str()) && !out.links.contains_key(&name)
                    && let Ok(val) = serde_json::to_value(entry)
                {
                    out.links.insert(name, val);
                }
            }
            out.contexts = links.contexts.into_iter().filter_map(|(k, v)| Some((k, serde_json::to_value(v).ok()?))).collect();
        }
        out
    }
}

/// The client router matches in order: static paths before parameterised ones (`/nhom` must win over `/{username}`),
/// then fewer parameters and longer literal text first.
pub fn client_routes(pages: &[ClientPage], context: &str) -> Vec<Value> {
    let mut pages: Vec<&ClientPage> = pages.iter().filter(|p| p.context == context).collect();
    pages.sort_by_key(|p| {
        let params = p.uri.matches('{').count();
        let literal: usize = p.uri.split('/').filter(|s| !s.starts_with('{')).map(str::len).sum();
        (params, std::cmp::Reverse(literal), p.name.clone())
    });
    pages
        .into_iter()
        .map(|p| {
            let mut route = json!({ "name": p.name, "path": p.uri, "component": p.view });
            if !p.middleware.is_empty() {
                route["meta"] = json!({ "middleware": p.middleware });
            }
            route
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(name: &str, uri: &str) -> ClientPage {
        ClientPage { name: name.into(), context: "web".into(), uri: uri.into(), view: format!("web.{name}"), middleware: Vec::new() }
    }

    #[test]
    fn static_routes_come_before_parameterised_ones() {
        let pages = [page("profile", "/{username}"), page("groups", "/nhom"), page("post", "/{username}/{post}"), page("home", "/")];
        let names: Vec<_> = client_routes(&pages, "web").iter().map(|r| r["name"].as_str().unwrap().to_owned()).collect();
        assert_eq!(names, ["groups", "home", "profile", "post"]);
        assert!(client_routes(&pages, "admin").is_empty());
    }

    #[test]
    fn the_ssr_chain_follows_extends_up_to_the_layout() {
        let dir = std::env::temp_dir().join(format!("saola-kit-ssr-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("web/modules/home")).unwrap();
        std::fs::write(
            dir.join("web/modules/home/about.html"),
            "{% set __VIEW_ID__ = __VIEW_ID__ ~ '-l1' %}{% extends (__layout__ ~ \"site\") %}",
        )
        .unwrap();
        let chain = ssr_chain(dir.to_str().unwrap(), "web.modules.home.about", &json!({"a": 1}));
        let id = crate::envelope::ssr::root_view_id("web.modules.home.about");
        assert_eq!(chain["web.modules.home.about"]["instances"][&id]["data"]["a"], 1);
        assert_eq!(chain["web.layouts.site"]["instances"][format!("{id}-l1")]["parent"]["id"], id);
        std::fs::remove_dir_all(dir).ok();
    }
}

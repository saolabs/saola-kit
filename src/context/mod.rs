pub mod hosts;
pub(crate) mod perm;
pub mod route_index;
pub mod router;

pub use hosts::{ContextError, ContextHosts};
pub use route_index::{
    ClientContextMeta, ClientLinkEntry, ClientLinks, ContextLinksRule, ContextSpec, ContextTarget,
    HrefOptions, RouteEntry, RouteIndex,
};
pub use router::{
    ContextRoute, ContextRoutes, SetCurrentContext, SharedRouteIndex, join_uri,
};

const CONTEXT_KEY: &str = "saola.current_context";
const ORIGIN_KEY: &str = "saola.request_origin";

/// Registry of declared Saola contexts and routes, used to build a [`RouteIndex`].
#[derive(Debug, Clone, Default)]
pub struct ContextRegistry {
    contexts: Vec<ContextSpec>,
    routes: Vec<RouteEntry>,
    pages: Vec<ClientPage>,
    /// Routes registered but not (yet) named: `(id, context, uri)`. Every route outside the `api` context must end up named.
    unnamed: Vec<(u64, String, String)>,
    next_route_id: u64,
    #[cfg(feature = "permission")]
    permissions: saola_permission::RoutePermissionRegistry,
}

/// A named route the client router may render itself: navigating to `uri` shows `view` (SPA) instead of reloading.
/// Declared on the route with [`ContextRoute::page`], so route and page cannot drift apart.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ClientPage {
    pub name: String,
    pub context: String,
    pub uri: String,
    pub view: String,
    /// Client middleware aliases (`auth`, `guest`…) run before the client renders the page.
    pub middleware: Vec<String>,
}

impl ContextRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_context(&mut self, spec: ContextSpec) -> &mut Self {
        self.contexts.push(spec);
        self
    }

    /// Notes a route that has no name yet; [`Self::mark_named`] clears it. Returns the id to pass back.
    pub(crate) fn begin_route(&mut self, context: &str, uri: &str) -> u64 {
        self.next_route_id += 1;
        self.unnamed.push((self.next_route_id, context.to_owned(), uri.to_owned()));
        self.next_route_id
    }

    pub(crate) fn mark_named(&mut self, id: u64) {
        self.unnamed.retain(|(i, _, _)| *i != id);
    }

    pub fn add_route(&mut self, entry: RouteEntry) -> &mut Self {
        self.routes.push(entry);
        self
    }

    /// Permission matrix filled in as routes are named under `permission`-aware scopes; hand it to
    /// `saola_permission::RouteAccess` for `can_route` and the permission catalog.
    #[cfg(feature = "permission")]
    pub fn permissions(&self) -> &saola_permission::RoutePermissionRegistry {
        &self.permissions
    }

    #[cfg(feature = "permission")]
    pub(crate) fn permissions_mut(&mut self) -> &mut saola_permission::RoutePermissionRegistry {
        &mut self.permissions
    }

    pub fn contexts(&self) -> &[ContextSpec] {
        &self.contexts
    }

    pub fn routes(&self) -> &[RouteEntry] {
        &self.routes
    }

    pub fn add_page(&mut self, page: ClientPage) -> &mut Self {
        if let Some(existing) = self.pages.iter_mut().find(|p| p.name == page.name) {
            *existing = page;
        } else {
            self.pages.push(page);
        }
        self
    }

    pub(crate) fn page_mut(&mut self, name: &str) -> Option<&mut ClientPage> {
        self.pages.iter_mut().find(|p| p.name == name)
    }

    pub fn pages(&self) -> &[ClientPage] {
        &self.pages
    }

    pub fn build_index(&self, primary_url: &str) -> Result<RouteIndex, ContextError> {
        // Rule: every route outside the `api` context is named (`ContextRoute::name`), because views reach it only through href().
        let missing: Vec<String> = self.unnamed.iter().filter(|(_, c, _)| c != "api").map(|(_, c, u)| format!("{c}: {u}")).collect();
        if !missing.is_empty() {
            return Err(ContextError::UnnamedRoutes { routes: missing });
        }
        let mut sorted_contexts = self.contexts.clone();
        sorted_contexts.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.slug.cmp(&b.slug)));
        RouteIndex::new(sorted_contexts, self.routes.clone(), primary_url)
    }
}

/// Records the active Saola context slug in the current Laravel request context.
pub fn set_current_context(slug: &str) {
    laravel::context::add_hidden(CONTEXT_KEY, slug);
}

/// Returns the active Saola context slug stored in the current Laravel request context, if any.
pub fn current_context() -> Option<String> {
    laravel::context::get_hidden::<String>(CONTEXT_KEY)
}

/// Records the origin (`scheme://host[:port]`) of the incoming request, so href() outside a handler (SSR) sees it.
pub fn set_request_origin(origin: &str) {
    laravel::context::add_hidden(ORIGIN_KEY, origin);
}

/// href() options for the current request: its context and origin when inside one, otherwise none
/// (no request, e.g. a mail or a job, gives absolute URLs on the primary URL).
pub fn current_href_options() -> HrefOptions {
    let context = current_context();
    match laravel::context::get_hidden::<String>(ORIGIN_KEY) {
        Some(origin) => HrefOptions::from_url(&origin, context.as_deref()),
        None => HrefOptions { context, ..HrefOptions::default() },
    }
}

#[cfg(test)]
mod unnamed_route_rule {
    use super::*;

    #[test]
    fn only_api_may_have_unnamed_routes() {
        let mut registry = ContextRegistry::new();
        registry.begin_route("api", "/api/ping");
        assert!(registry.build_index("http://localhost").is_ok());

        let id = registry.begin_route("web", "/about");
        let message = registry.build_index("http://localhost").err().expect("unnamed web route must fail").to_string();
        assert!(message.contains("web: /about"), "{message}");

        registry.mark_named(id);
        assert!(registry.build_index("http://localhost").is_ok());
    }
}

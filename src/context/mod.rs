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

/// Registry of declared Saola contexts and routes, used to build a [`RouteIndex`].
#[derive(Debug, Clone, Default)]
pub struct ContextRegistry {
    contexts: Vec<ContextSpec>,
    routes: Vec<RouteEntry>,
    pages: Vec<ClientPage>,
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

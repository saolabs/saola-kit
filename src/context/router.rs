use std::future::Future;
use std::sync::{Arc, Mutex, OnceLock};

use laravel::head::Head;
use laravel::http::{IntoMiddleware, Method, Middleware, Next, Request, Response};
use laravel::routing::{Handler, Route, Router};

use super::hosts::ContextError;
use super::perm::{PermScope, RoutePerm};
use super::{ClientPage, ContextRegistry, ContextSpec, HrefOptions, RouteEntry, RouteIndex, set_current_context, set_request_origin};

/// Lazily builds and caches a [`RouteIndex`] from a shared [`ContextRegistry`]
/// once deferred route closures have run.
#[derive(Debug, Clone)]
pub struct SharedRouteIndex {
    registry: Arc<Mutex<ContextRegistry>>,
    primary_url: String,
    built: Arc<OnceLock<Arc<RouteIndex>>>,
}

impl SharedRouteIndex {
    pub fn new(registry: Arc<Mutex<ContextRegistry>>, primary_url: impl Into<String>) -> Self {
        Self {
            registry,
            primary_url: primary_url.into(),
            built: Arc::new(OnceLock::new()),
        }
    }

    /// Snapshot of the permission matrix collected while routes were registered. Pass it to
    /// `saola_permission::RouteAccess::new` (call after the app booted: routes register lazily).
    #[cfg(feature = "permission")]
    pub fn permissions(&self) -> saola_permission::RoutePermissionRegistry {
        self.registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .permissions()
            .clone()
    }

    /// Pages declared with [`ContextRoute::page`] (read after boot: routes register lazily).
    pub fn pages(&self) -> Vec<ClientPage> {
        self.registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner).pages().to_vec()
    }

    pub fn index(&self) -> Result<Arc<RouteIndex>, ContextError> {
        if let Some(index) = self.built.get() {
            return Ok(Arc::clone(index));
        }

        let guard = self
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let built = Arc::new(guard.build_index(&self.primary_url)?);
        let _ = self.built.set(Arc::clone(&built));
        Ok(Arc::clone(self.built.get().unwrap_or(&built)))
    }
}

/// Middleware recording the active Saola context slug for the incoming request.
#[derive(Debug, Clone)]
pub struct SetCurrentContext {
    slug: Arc<str>,
    json_only: bool,
}

impl SetCurrentContext {
    pub fn new(slug: impl AsRef<str>) -> Self {
        Self {
            slug: Arc::from(slug.as_ref()),
            json_only: false,
        }
    }

    /// See [`ContextSpec::json_only`](super::ContextSpec::json_only).
    pub fn json_only(mut self, json_only: bool) -> Self {
        self.json_only = json_only;
        self
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }
}

impl Middleware for SetCurrentContext {
    fn handle(
        &self,
        request: Request,
        next: Next,
    ) -> impl Future<Output = laravel::Result<Response>> + Send {
        let slug = Arc::clone(&self.slug);
        let request = if self.json_only && !request.wants_json() {
            let mut http = request.into_http();
            http.headers_mut().insert(laravel::http::header::ACCEPT, laravel::http::HeaderValue::from_static("application/json"));
            Request::from_http(http)
        } else {
            request
        };
        let from = HrefOptions::from_request(&request);
        let origin = from.request_host.map(|host| {
            let port = from.request_port.map(|p| format!(":{p}")).unwrap_or_default();
            format!("{}://{host}{port}", from.request_scheme.as_deref().unwrap_or("http"))
        });
        async move {
            set_current_context(&slug);
            if let Some(origin) = origin {
                set_request_origin(&origin);
            }
            Ok(next.run(request).await)
        }
    }
}

/// Normalizes and joins a base URI prefix with a child segment.
pub fn join_uri(base: &str, segment: &str) -> String {
    let base_trimmed = base.trim().trim_end_matches('/');
    let seg_trimmed = segment.trim().trim_matches('/');

    match (base_trimmed, seg_trimmed) {
        ("", "") => "/".to_owned(),
        ("", seg) => format!("/{seg}"),
        (b, "") => {
            if b.starts_with('/') {
                b.to_owned()
            } else {
                format!("/{b}")
            }
        }
        (b, seg) => {
            let normalized_base = if b.starts_with('/') {
                b.to_owned()
            } else {
                format!("/{b}")
            };
            format!("{normalized_base}/{seg}")
        }
    }
}

/// Strips a leading `/api` prefix when mounting onto Laravel's `.api(...)` group,
/// which already prepends `/api` automatically.
#[cfg(any(feature = "module", test))]
pub(crate) fn strip_api_prefix(prefix: &str) -> String {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() || trimmed == "api" {
        String::new()
    } else if let Some(rest) = trimmed.strip_prefix("api/") {
        rest.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Context-aware router wrapper passed to `SaolaModule::routes(&self, ctx: &mut ContextRoutes<'_>)`.
///
/// Modules register routes once inside a context: `ContextRoutes` handles module URL prefixing,
/// route name prefixing (`{context}.{module}.{name}`), middleware groups, and automatic
/// registration into [`ContextRegistry`] for `RouteIndex` / `href()`.
pub struct ContextRoutes<'a> {
    router: &'a mut Router,
    spec: ContextSpec,
    uri_prefix: String,
    name_prefix: String,
    registry: Arc<Mutex<ContextRegistry>>,
    perm: PermScope,
}

impl<'a> ContextRoutes<'a> {
    pub fn new(
        router: &'a mut Router,
        spec: ContextSpec,
        uri_prefix: impl Into<String>,
        registry: Arc<Mutex<ContextRegistry>>,
    ) -> Self {
        let name_prefix = spec.as_prefix.trim_matches('.').to_owned();
        Self {
            router,
            spec,
            uri_prefix: join_uri("", &uri_prefix.into()),
            name_prefix,
            registry,
            perm: PermScope::default(),
        }
    }

    pub fn slug(&self) -> &str {
        &self.spec.slug
    }

    pub fn spec(&self) -> &ContextSpec {
        &self.spec
    }

    pub fn is(&self, slug: &str) -> bool {
        self.spec.slug == slug
    }

    pub fn uri_prefix(&self) -> &str {
        &self.uri_prefix
    }

    pub fn name_prefix(&self) -> &str {
        &self.name_prefix
    }

    /// Direct escape hatch to the underlying Laravel [`Router`].
    pub fn router(&mut self) -> &mut Router {
        self.router
    }

    /// Records a route that was mounted on the raw router (e.g. by `saola_admin::resource::mount_routes`)
    /// so `href()` and the client route index know it: `{context}.{module}.{name}` -> `uri` under the current prefix.
    pub fn declare(&mut self, name: &str, uri: &str) {
        let clean = name.trim_matches('.');
        let full_name = if self.name_prefix.is_empty() { clean.to_owned() } else { format!("{}.{clean}", self.name_prefix) };
        let mut guard = self.registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.routes().iter().any(|entry| entry.full_name == full_name) { return; }
        let mut entry = RouteEntry::new(full_name, join_uri(&self.uri_prefix, uri)).with_context(&self.spec.slug);
        if !self.spec.hosts.is_empty() {
            entry = entry.with_hosts(self.spec.hosts.iter().map(String::as_str));
        }
        guard.add_route(entry);
    }

    /// Scopes routes under a module slug (appended to route names) and URL `prefix`.
    pub fn module(
        &mut self,
        slug: &str,
        prefix: &str,
        routes: impl FnOnce(&mut ContextRoutes<'_>),
    ) {
        let perm = self.perm.module(slug.trim_matches('.'));
        self.module_scoped(slug, prefix, perm, routes);
    }

    /// Like [`Self::module`], declaring the operations required on the module itself
    /// (`->permission(...)` on a module in PHP). Routes inherit them; only `Access` reaches nested modules.
    #[cfg(feature = "permission")]
    pub fn module_with(
        &mut self,
        slug: &str,
        prefix: &str,
        permissions: &[saola_permission::Operation],
        routes: impl FnOnce(&mut ContextRoutes<'_>),
    ) {
        let perm = self.perm.module_with(slug.trim_matches('.'), permissions);
        self.module_scoped(slug, prefix, perm, routes);
    }

    /// Operations required by every route registered inside `routes` (a permission group, no
    /// URL or name change), e.g. `ctx.require(&[Operation::Access], |ctx| { .. })`.
    #[cfg(feature = "permission")]
    pub fn require(
        &mut self,
        permissions: &[saola_permission::Operation],
        routes: impl FnOnce(&mut ContextRoutes<'_>),
    ) {
        let mut child = ContextRoutes {
            router: &mut *self.router,
            spec: self.spec.clone(),
            uri_prefix: self.uri_prefix.clone(),
            name_prefix: self.name_prefix.clone(),
            registry: Arc::clone(&self.registry),
            perm: self.perm.group(permissions),
        };
        routes(&mut child);
    }

    /// From here on (this scope and its children), routes carrying permission requirements get a
    /// `RequirePermission<U>` middleware. Without it the declarations are only recorded.
    #[cfg(feature = "permission")]
    pub fn enforce_with<U: laravel::auth::Authenticatable + saola_permission::PermissionSubject>(&mut self) {
        self.perm.enforce_with::<U>();
    }

    fn module_scoped(
        &mut self,
        slug: &str,
        prefix: &str,
        perm: PermScope,
        routes: impl FnOnce(&mut ContextRoutes<'_>),
    ) {
        let next_uri = join_uri(&self.uri_prefix, prefix);
        let slug_clean = slug.trim_matches('.');
        let next_name = match (self.name_prefix.is_empty(), slug_clean.is_empty()) {
            (_, true) => self.name_prefix.clone(),
            (true, false) => slug_clean.to_owned(),
            (false, false) => format!("{}.{slug_clean}", self.name_prefix),
        };
        let spec = self.spec.clone();
        let registry = Arc::clone(&self.registry);

        let clean_prefix = prefix.trim().trim_matches('/');
        if clean_prefix.is_empty() {
            let mut child = ContextRoutes {
                router: self.router,
                spec,
                uri_prefix: next_uri,
                name_prefix: next_name,
                registry,
                perm,
            };
            routes(&mut child);
        } else {
            self.router.prefix(&format!("/{clean_prefix}")).group(move |r| {
                let mut child = ContextRoutes {
                    router: r,
                    spec,
                    uri_prefix: next_uri,
                    name_prefix: next_name,
                    registry,
                    perm,
                };
                routes(&mut child);
            });
        }
    }

    /// Applies middleware to a nested group while preserving the context/module prefix and name scope.
    pub fn group(
        &mut self,
        middleware: impl IntoMiddleware,
        routes: impl FnOnce(&mut ContextRoutes<'_>),
    ) {
        let spec = self.spec.clone();
        let uri_prefix = self.uri_prefix.clone();
        let name_prefix = self.name_prefix.clone();
        let registry = Arc::clone(&self.registry);
        let perm = self.perm.clone();

        self.router.middleware(middleware).group(move |r| {
            let mut child = ContextRoutes {
                router: r,
                spec,
                uri_prefix,
                name_prefix,
                registry,
                perm,
            };
            routes(&mut child);
        });
    }

    #[track_caller]
    pub fn on<H, T>(&mut self, methods: &[Method], uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        let full_uri = join_uri(&self.uri_prefix, uri);
        let name_prefix = self.name_prefix.clone();
        let context_slug = self.spec.slug.clone();
        let hosts = self.spec.hosts.clone();
        let registry = Arc::clone(&self.registry);
        let route = self.router.on(methods, uri, handler);
        let perm = RoutePerm::new(
            &self.perm,
            &context_slug,
            methods.iter().map(|m| m.as_str().to_owned()).collect(),
            route,
        );
        let route_id = registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner).begin_route(&context_slug, &full_uri);
        ContextRoute {
            route,
            full_uri,
            name_prefix,
            context_slug,
            hosts,
            registry,
            perm,
            full_name: None,
            route_id,
        }
    }

    #[track_caller]
    pub fn get<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::GET], uri, handler)
    }

    #[track_caller]
    pub fn post<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::POST], uri, handler)
    }

    #[track_caller]
    pub fn put<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::PUT], uri, handler)
    }

    #[track_caller]
    pub fn patch<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::PATCH], uri, handler)
    }

    #[track_caller]
    pub fn delete<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        self.on(&[Method::DELETE], uri, handler)
    }

    #[track_caller]
    pub fn any<H, T>(&mut self, uri: &str, handler: H) -> ContextRoute<'_>
    where
        H: Handler<T>,
        T: 'static,
    {
        let full_uri = join_uri(&self.uri_prefix, uri);
        let name_prefix = self.name_prefix.clone();
        let context_slug = self.spec.slug.clone();
        let hosts = self.spec.hosts.clone();
        let registry = Arc::clone(&self.registry);
        let route = self.router.any(uri, handler);
        let perm = RoutePerm::new(&self.perm, &context_slug, vec!["ANY".to_owned()], route);
        let route_id = registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner).begin_route(&context_slug, &full_uri);
        ContextRoute {
            route,
            full_uri,
            name_prefix,
            context_slug,
            hosts,
            registry,
            perm,
            full_name: None,
            route_id,
        }
    }
}

/// Handle returned after registering a route on [`ContextRoutes`], supporting fluent chaining.
pub struct ContextRoute<'a> {
    route: &'a mut Route,
    full_uri: String,
    name_prefix: String,
    context_slug: String,
    hosts: Vec<String>,
    registry: Arc<Mutex<ContextRegistry>>,
    perm: RoutePerm,
    full_name: Option<String>,
    route_id: u64,
}

impl<'a> ContextRoute<'a> {
    /// Names the route relative to the active context and module (e.g. `index` -> `api.chat.index`),
    /// recording its [`RouteEntry`] into [`ContextRegistry`].
    pub fn name(mut self, short_name: &str) -> Self {
        let clean = short_name.trim_matches('.');
        let full_name = if self.name_prefix.is_empty() {
            clean.to_owned()
        } else if clean.is_empty() {
            self.name_prefix.clone()
        } else {
            format!("{}.{clean}", self.name_prefix)
        };

        let mut guard = self
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let exists = guard
            .routes()
            .iter()
            .any(|entry| entry.full_name == full_name);
        if !exists {
            let mut entry = RouteEntry::new(full_name.clone(), &self.full_uri).with_context(&self.context_slug);
            if !self.hosts.is_empty() {
                entry = entry.with_hosts(self.hosts.iter().map(String::as_str));
            }
            guard.add_route(entry);
            self.perm.record(&mut guard, &full_name);
        }
        guard.mark_named(self.route_id);
        drop(guard);

        self.full_name = Some(full_name);
        self
    }

    /// Makes this named route a client page: SPA navigation to it renders `view` (`web.modules.home.about`) without a reload.
    /// Call it after [`Self::name`]; an unnamed route has no place in the client route table.
    pub fn page(self, view: &str) -> Self {
        let Some(name) = self.full_name.clone() else {
            panic!("ContextRoute::page(\"{view}\") needs .name(..) first");
        };
        let page = ClientPage { name, context: self.context_slug.clone(), uri: self.full_uri.clone(), view: view.to_owned(), middleware: Vec::new() };
        self.registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner).add_page(page);
        self
    }

    /// Client middleware alias (`auth`, `guest`…) of the page declared with [`Self::page`]; mirror the server guard so a guest
    /// navigating in the SPA is redirected like a full request would be.
    pub fn client_middleware(self, alias: &str) -> Self {
        let name = self.full_name.as_deref().unwrap_or_default();
        match self.registry.lock().unwrap_or_else(std::sync::PoisonError::into_inner).page_mut(name) {
            Some(page) => page.middleware.push(alias.to_owned()),
            None => panic!("ContextRoute::client_middleware(\"{alias}\") needs .page(..) first"),
        }
        self
    }

    /// Operations required on this route, on top of those inherited from its module and groups.
    /// Call it before [`Self::name`]: the permission matrix row is recorded when the route is named.
    #[cfg(feature = "permission")]
    pub fn permission(mut self, operations: &[saola_permission::Operation]) -> Self {
        self.perm.add(self.route, operations);
        self
    }

    pub fn middleware(self, middleware: impl IntoMiddleware) -> Self {
        self.route.middleware(middleware);
        self
    }

    pub fn without_middleware<M: 'static>(self) -> Self {
        self.route.without_middleware::<M>();
        self
    }

    pub fn with_head(self, head: Head) -> Self {
        self.route.with_head(head);
        self
    }

    pub fn scope_bindings(self) -> Self {
        self.route.scope_bindings();
        self
    }

    pub fn without_scoped_bindings(self) -> Self {
        self.route.without_scoped_bindings();
        self
    }

    pub fn route(&mut self) -> &mut Route {
        self.route
    }
}

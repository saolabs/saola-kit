//! Cross-site request protection that works the same for a browser page and an app.
use laravel::http::middleware::PreventRequestForgery;
use laravel::http::{Method, Middleware, MiddlewareConfig, Next, Request, Response};

/// Rejects state-changing requests that another website makes a browser send, with a `403`.
///
/// It replaces the CSRF token of [`PreventRequestForgery`]. Forgery needs a browser that attaches
/// the victim's cookie to someone else's request, and a browser always says where such a request
/// comes from, so nothing has to be handed out, stored or sent back:
///
/// - `GET`, `HEAD` and `OPTIONS` pass.
/// - `Sec-Fetch-Site: same-origin` or `none` passes.
/// - Otherwise `Origin` must be the host the request was made to, or a [trusted](Self::trust) one.
/// - A request with neither header does not come from a browser page (a native app, a webhook, a
///   command-line client): no foreign page can make one, so it passes.
///
/// It is not authentication: the route's guard still decides who may do what.
///
/// ```no_run
/// # use saola_kit::origin::SameOrigin;
/// laravel::Application::configure().with_middleware(|middleware, _| {
///     SameOrigin::new().trust(["https://app.example.com"]).install(middleware);
/// });
/// ```
#[derive(Debug, Clone, Default)]
pub struct SameOrigin {
    trusted: Vec<String>,
}

impl SameOrigin {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Also accept pages of these origins, written as the browser sends them (`https://app.example.com`,
    /// `tauri://localhost`). Each one is trusted as much as the application's own pages.
    #[must_use]
    pub fn trust<I, S>(mut self, origins: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.trusted.extend(origins.into_iter().map(|o| o.into().trim_end_matches('/').to_owned()));
        self
    }

    /// Puts it first in the `web` group, in place of the CSRF token check.
    pub fn install(self, middleware: &mut MiddlewareConfig) {
        middleware.remove::<PreventRequestForgery>();
        middleware.web(|web| {
            web.prepend(self);
        });
    }

    /// The decision for a state-changing request: its `Sec-Fetch-Site` and `Origin` headers against `own`, the
    /// `scheme://host[:port]` it was made to.
    fn allows(&self, site: Option<&str>, origin: Option<&str>, own: &str) -> bool {
        if matches!(site, Some("same-origin" | "none")) {
            return true;
        }
        let Some(origin) = origin else {
            // no browser header at all: not a page. A browser that names the site but no origin is refused.
            return site.is_none();
        };
        if self.trusted.iter().any(|trusted| trusted.eq_ignore_ascii_case(origin)) {
            return true;
        }
        // `Sec-Fetch-Site` is missing on plain HTTP and in old browsers. Hosts are compared without the scheme, which
        // a proxy that ends TLS may hide from the application.
        site.is_none()
            && matches!((authority(origin), authority(own)), (Some(from), Some(own)) if from.eq_ignore_ascii_case(own))
    }
}

/// `host[:port]` of `scheme://host[:port]`; `None` for the opaque origin `null`.
fn authority(origin: &str) -> Option<&str> {
    origin.split_once("://").map(|(_, host)| host)
}

impl Middleware for SameOrigin {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        let reading = matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS);
        if !reading && !self.allows(request.header("sec-fetch-site"), request.header("origin"), &request.origin()) {
            return Err(laravel::abort_with(403, "Cross-site request refused."));
        }
        Ok(next.run(request).await)
    }
}

#[cfg(test)]
mod tests {
    use super::SameOrigin;

    fn allows(site: Option<&str>, origin: Option<&str>) -> bool {
        SameOrigin::new().trust(["https://trusted.test/", "tauri://localhost"]).allows(site, origin, "http://site.test")
    }

    #[test]
    fn own_pages_and_apps_write_without_a_token() {
        assert!(allows(Some("same-origin"), Some("https://site.test")), "own page");
        assert!(allows(None, None), "native app");
        assert!(allows(None, Some("http://site.test")), "plain HTTP or an old browser");
        assert!(allows(None, Some("https://site.test")), "TLS ends at the proxy");
        assert!(allows(Some("cross-site"), Some("tauri://localhost")), "trusted app shell");
        assert!(allows(Some("cross-site"), Some("https://trusted.test")), "trusted site");
    }

    #[test]
    fn another_site_cannot_write() {
        assert!(!allows(Some("cross-site"), Some("https://evil.test")));
        assert!(!allows(Some("same-site"), Some("https://other.site.test")), "sibling subdomain");
        assert!(!allows(None, Some("https://evil.test")), "old browser");
        assert!(!allows(None, Some("https://site.test.evil.test")));
        assert!(!allows(None, Some("http://site.test:8080")), "another port is another origin");
        assert!(!allows(None, Some("null")), "sandboxed frame");
        assert!(!allows(Some("cross-site"), None));
        assert!(!allows(Some("cross-site"), Some("https://site.test")), "the browser's verdict wins");
    }
}

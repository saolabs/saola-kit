# URLs, route names and authentication

Mandatory rules. Full reasoning: `docs/URL_AND_ROUTE_RULES.md` in the Saola ecosystem repository.

## URLs in views

- A `.sao` view never writes an internal path. Links, forms, navigation and API calls all go through `href('<route name>', params)`; in a script use `App.Router.href(...)` or `App.Router.go(...)`.
  - Wrong: `<a href="/todos">`, `<form action="/save">`, `navigate('/home')`, `location.href = '/login'`, `http.get('/api/todos')`, `'/api/todos/' + id`.
  - Right: `<a href="{{ href('todos') }}">`, `App.Router.go('todos')`, `http.get(App.Router.href('api.todos.index'))`, `App.Router.href('api.todos.update', { id })`.
- Why: a prefix, a per-language slug, a domain or the origin of a static/desktop/mobile build is a routing concern. Views must not change when it moves.
- `sao-dist` refuses to build while a view still contains a literal internal path. A single deliberate exception takes the marker `sao-allow-url` on the same line, with the reason in review.

## Route names

- Every route outside the `api` context is named with `.name(..)`, and its name carries the context: `web.todos`, `admin.users.edit`. saola-kit fails with `ContextError::UnnamedRoutes` when one is missing.
- An `api` route may stay unnamed only if no view calls it. To call it from a view, name it (`api.todos.update`) and use `href()`.
- The name is the contract; the URL is not. Change URLs freely, rename routes only with every `href()` caller.
- Pass parameters as `href(name, params)`, never by concatenating strings.

## Static, desktop and mobile builds (`sao-dist`)

- `href()` is relative inside its own context and a full URL for another context or `api`, from `productionUrl` / `apiUrl` in `sao.config.json` or `SAOLA_DIST_*`. Never write an origin in a view.
- The build switches authentication to a bearer access token by itself (`auth.mode: 'bearer'`). Do not set it in views or application code.

## Authentication

- No platform sends a CSRF token. `saola_kit::origin::SameOrigin` (installed in `with_middleware`) refuses writes made by a page of another website, judged from `Sec-Fetch-Site` and `Origin`; a native app sends neither and passes. Never read `meta[name="csrf-token"]`, set `X-CSRF-TOKEN` or add `_token` in a view or service, and never add a path exception for a webhook. A static site or web-view shell on another origin is named in `SameOrigin::new().trust([..])`.
- A server-rendered page (SSR + hydration) uses the cookie session. Never put a token in HTML, `APP_CONFIGS` or storage readable by script.
- A dist/app/mobile build uses a short-lived access token (minutes) plus a refresh token that is spent on every use (`TokenStore::issue_pair`, `rotate`, `revoke_family`). A refresh token never authenticates a request; replaying a spent one revokes that device's login.
- Routes in the `api` group accept bearer tokens only and create no session. A bearer guard is restricted to its own `tokenable_type`.
- Login endpoints are rate limited per account and address, answer identically for an unknown account and a wrong password, and cost one hash check in both cases.
- A cookie page notices a logout in another tab by itself (`AuthTabSync`); do not add per-view workarounds. A 401 while signed in triggers a session check, not a silent failure.
- A browser app on the API's own site can keep the refresh token in an HttpOnly cookie instead (`auth.options.refreshCookie`): the server sets `saola_refresh` (`HttpOnly`, `SameSite=Strict`, `Path=/api/auth`) only when the request carries `x-saola-refresh: cookie`, omits `refresh_token` from the body, and honours the cookie only with that header. Sample: `saola-example/src/modules/auth/handlers.rs`.
- In a Tauri app the tokens live in the OS keychain (`KeychainTokenStorage`, commands `secure_get/secure_set/secure_delete`, crate `saola-native`, wired in `generate_handler!`); never in localStorage, cookies or files.

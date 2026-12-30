# saola-kit

**English** | [Tiếng Việt](README.vi.md)

Core Saola toolkit for **Laravel for Rust** (`laravel-rust`), providing Saola conventions, multi-platform configuration & build tooling, auth tokens, SSR/CSR page contracts, and i18n on top of Laravel's native routing, database, auth, and view primitives.

## Documentation

- **English (Primary)**
  - [Getting Started Without AI Agents](docs/getting-started.md) — End-to-end guide from `laravel new` to signed release installers (`.dmg`, `.msi`, `.exe`, `.deb`, `.AppImage`, `.rpm`, `.apk`, `.ipa`)
  - [CLI & Multi-Platform Reference](docs/cli-and-multi-platform.md) — Every `saola:*` command, flag, preset, environment variable, and `build/` output layout
- **Tiếng Việt**
  - [Hướng dẫn từng bước (không cần AI agent)](docs/vi/getting-started.md) — Quy trình hoàn chỉnh từ lúc khởi tạo dự án đến khi đóng gói bộ cài đa nền tảng
  - [Tham chiếu CLI & cấu hình đa nền tảng](docs/vi/cli-and-multi-platform.md) — Đầy đủ lệnh `saola:*`, cờ, preset, biến môi trường và cấu trúc thư mục `build/`
  - [Đặc tả ngôn ngữ Saola dùng chung](docs/ngon-ngu-saola-dung-chung.md)

## Quick Start (Multi-Platform App)

Build Web, Desktop (Tauri/Electron), and Native Mobile (SwiftUI iOS/macOS & Jetpack Compose Android) using CLI commands alone — no manual `sao.config.json` authoring required:

```sh
# 0. Once per machine: the `saola` command and the compiler (needs the Laravel CLI)
cargo install saola-compiler

# 1. Create a Laravel for Rust project with saola-kit and a first screen
saola new my-app
cd my-app

# 2. Initialize multi-platform config (default | native | unified | split-mobile | per-platform | multi-app)
saola config:init --preset split-mobile \
  --name "My App" --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'

# 3. Install web/desktop packages and scaffold missing platform configs (non-destructive)
saola add web native
saola platform:init

# 4. Build every configured target compatible with the current OS (or pass desktop / ios / android / web)
saola build all --release

# 5. Generate cross-OS GitHub Actions release workflow (macOS, Windows, Linux, Android)
saola ci:init
```

## CLI Commands

Everything is under one command, `saola`, from `cargo install saola-compiler`. Besides the commands below it has `saola check`, `saola compile` and `saola dist`. Without Node.js, `cargo run -- saola:<command>` runs the commands of this table; see the [CLI reference](docs/cli-and-multi-platform.md).

| Command | Purpose |
| --- | --- |
| `saola new <name>` | Create an application: `laravel new --rust`, saola-kit and its provider, then `saola install` |
| `saola install` | Write the contexts, a first screen per context and the HTML shell of a new application |
| `saola agents` | Install coding-agent guides in `.agents/saola/`, skills in `.claude/skills/`, and link them from `AGENTS.md` |
| `saola config:init` | Initialize or reset `sao.config.json` from a preset topology |
| `saola context:add` | Add/update a UI context (`standalone`, `theme`, `admin-theme`) + `--mkdir` |
| `saola app:add` | Add a deliverable app (e.g. `user`, `admin`) with its own bundle ID and targets |
| `saola app:target` | Override context, engine (`tauri`/`electron`/`swiftui`/`compose`/`native`/`ssr`/`spa`), or paths per target |
| `saola config:show` | Print resolved target table (`--json`; `--release` for the server addresses of a release) |
| `saola add` | Install libraries and platform shells for `web`, `electron`, `native`, `ios`, `android` |
| `saola platform:init` | Create missing `platforms/*` configs (`Info.plist`, Gradle, `AndroidManifest.xml`, etc.) without overwriting edits |
| `saola export-dist` | Export compiled routes and links to `storage/saola/dist-runtime.json` |
| `saola build` | Export runtime, compile views, and package bundles/installers (`all`, `desktop`, `ios`, `android`, `web`) |
| `saola ci:init` | Generate `.github/workflows/saola-release.yml` for macOS, Windows, and Linux |

## Install the project guides

After adding this crate and registering `SaolaServiceProvider` as shown under Setup, run this command from the application directory containing its Cargo.toml:

```sh
saola agents
```

The application copies the guides bundled with its resolved saola-kit version into `.agents/saola/` (architecture, project layout, SaolaScript, native apps, URLs and authentication, saola-ui…) and seven skills for Claude Code into `.claude/skills/`. It appends a reading instruction to the project’s `AGENTS.md`, creating the file if needed. Commit both so new contributors and coding agents have the same references. Running the command again leaves identical guides alone. On upgrades, move any differing guide aside, rerun, and compare your copy with the installed version. Keep application-specific decisions in the project’s own documentation.

## Features

| Feature | Default | Description |
| --- | --- | --- |
| `context` | yes | Multi-context host normalization (`ContextHosts`), cross-host `RouteIndex::href()`, and `client_links()` |
| `envelope` | yes | Saola `{ data, view?, auth? }` JSON `Envelope`, `PageResponse` (`saola_kit::envelope::render`), `ClientAuthProjection`, and `ClientShare` |
| `i18n` | yes | Strict `LanguageTree`/`LanguageJson`, `TextResolver` (`:name`/`:Name`/`:NAME`), and scoped `ClientCatalogs` (`X-Saola-Language`) |
| `masks` | yes | `Mask<T>` projection trait and `PiiMask` helpers |
| `module` | yes | Ordered `SaolaModule` & `ModuleRegistry` |
| `tokens` | no | Laravel Sanctum-compatible `personal_access_tokens` store and `SanctumGuard<U>` (`Authenticate::via`) |
| `repository` | no | `PageParams`, `PageResult`, and `CursorParams` pagination helpers |
| `smtp` | no | SMTP delivery through Laravel mail, using STARTTLS or implicit TLS |
| `view` | no | SSR for compiled Saola templates: the full MiniJinja helper contract (`text/trans/__`, `route/href`, `truthy`, `empty`, `index_of`, `count`, `sprintf`, `json_encode`, `auth_user`, optional `site_*` via `SsrSite`) and `PageResponse::ssr` |
| `page` | no | One handler answer for both a full load and an SPA navigation: `SaolaPage::new(context, view, data).respond(&request)` (SSR document or shell + `APP_CONFIGS`, or the JSON envelope); client route table from `ContextRoute::page(view)` |
| `permission` | no | Route-level permission groups on the context router: `ctx.module_with`, `ctx.require`, `ctx.enforce_with::<User>()`, `route.permission(..)` (needs `saola-permission`) |
| `full` | no | Enables all library features above |
| `cli` | yes | The `saola:*` commands (install, add, config, platform:init, build, agents): code generation and swiftc/gradle/npx runs. A server that only serves turns it off with `default-features = false` |

Pass-through database driver features (`database-postgres`, `database-mysql`, `database-sqlite`) are also exposed for standalone builds when needed, without forcing a driver on consuming applications.

## Route permissions (`permission` feature)

Declare permissions where the routes are defined; they are enforced (401/403) and recorded in the permission matrix once:

```rust
ctx.enforce_with::<User>();
ctx.module_with("categories", "categories", &[Operation::Access], |m| {
    m.get("/", index).permission(&[Operation::Read]).name("index"); // call permission() BEFORE name()
});
let matrix = shared_route_index.permissions(); // feed RouteAccess
```

`ctx.require(&[ops], |g| ..)` adds a permission group without changing URLs or names.

## Setup

```rust
use laravel::Application;
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, RouteEntry};

let provider = SaolaServiceProvider::new()
    .with_context(ContextSpec::new("web").with_hosts(["vn360plus.com"]))
    .with_route(RouteEntry::new("web.home", "/"));

Application::configure()
    .with_providers(move |providers| {
        providers.add(provider);
    });
```

## Sanctum-Compatible Bearer Auth (`tokens` feature)

Its `personal_access_tokens` table has other columns than the one of the framework's own `auth.tokens()`: use one of the two in an application.

```rust
use laravel::auth::Authenticate;
use saola_kit::tokens::{SanctumGuard, require_ability};

// In src/app.rs (.with_services):
app.instance(
    SanctumGuard::<User>::new(|id| async move { User::find(id).await })
        .with_tokenable_type("App\\Modules\\User\\Models\\User"),
);

// In src/routes/api.rs:
route.middleware(Authenticate::via::<SanctumGuard<User>>()).group(|route| {
    route.get("/chat/me", chat::me);
});
```

## SMTP mail (`smtp` feature)

Enable `smtp` on the `saola-kit` Cargo dependency and register
`SaolaServiceProvider` as shown above. Select the SMTP mailer in the
application's environment:

```dotenv
MAIL_MAILER=smtp
MAIL_HOST=smtp.example.com
MAIL_SCHEME=smtp
MAIL_PORT=587
MAIL_USERNAME=mailer
MAIL_PASSWORD=replace-with-your-smtp-password
MAIL_FROM_ADDRESS=notifications@example.com
MAIL_FROM_NAME="Example"
```

| `MAIL_SCHEME` | Connection | Default port |
| --- | --- | --- |
| `smtp` or omitted | Requires STARTTLS | 587 |
| `smtps` | TLS from connection start | 465 |
| `none` | Plaintext for loopback relays without credentials | 25 |

Set both credential variables for authenticated servers. Omit both for an
unauthenticated relay. Use Laravel's usual `mail::to(...).send(...)` and
`mail::to(...).queue(...)` APIs. The transport sends Laravel's MIME unchanged,
including attachments, and passes Bcc recipients only in the SMTP envelope.

## Pages (`page` feature)

Declare which named routes the client router may render itself, next to the route, so route and page cannot drift apart:

```rust
ctx.get("/gioi-thieu", about).name("about").page("web.modules.home.about");
ctx.get("/tai-khoan", account).name("account").page("web.modules.account.index").client_middleware("auth");
```

A handler then answers both a full load and an SPA navigation from the same data:

```rust
SaolaPage::new("web", "web.modules.home.about", data)
    .title("Giới thiệu")
    .auth(projection)                 // ClientAuthProjection; guest of `web` when omitted
    .respond(&request)
    .await
```

A full load gets the HTML document: server-rendered when `resources/views/<view>.html` exists (compiled by `rust-saoc`),
otherwise the `_system.app` shell the client fills. `APP_CONFIGS` is assembled here: the client routes of the context
(static paths before parameterised ones), host links, view-name prefixes (`system_prefixes`), the language catalog of the
context and `ssrData` for every view of the `@extends` chain. An SPA request (`wants_saola_json`) gets the JSON envelope.

Translations belong to the project: `lang/<locale>/<context>.json` is the `<context>.*` branch, and each context's client
gets only its own branch. `SaolaServiceProvider` reads `<project>/lang` by default; `with_language_store` replaces it
only for another source (database, memory).
`lang/<locale>.json` is the framework's file (English text to its translation, read by `lang::get!` and its mail views):
never put a catalog there. In a template, `__` looks in the catalog first, then in that file.

`ContextSpec::json_only()` makes every route of a context answer JSON, errors included (a guest gets `401`, not a redirect),
for an API context mounted in the web group to keep the session. `AuthClientConfig` / `AuthState` describe the client's
`authClient` (Standard Auth API v1).

## Server-side rendering (`view` feature)

`saola-compiler` emits a Jinja template per `.sao` view (`rust-saoc view-ssr X.sao`) with the hydration markers the
client expects. Put the compiled templates in a view namespace and render the page on first load:

```rust
render("web.landing", props)
    .shell("web::shell")            // prints {{ saola_ssr_html | safe }}, {{ saola_ssr_meta_title }} …
    .ssr("web::landing")            // compiled template
    .ssr_system("__layout__", "web::layouts.")   // prefixes used by @extends/@include
    .ssr_system("__component__", "web::components.")
    .into_response_for(&request)
```

**System view as the parent layout.** The recommended form is `ssr_document(template)`: the template renders the whole HTML
document. A layout that wraps its body in `@pageStart … @pageEnd` is compiled to `{% extends (__system__ ~ 'app') %}` +
`{% block page %}`, so the chain page → layout → `_system.app` ends in your system view (`resources/views/_system/app.html`),
which declares `{% block page %}` plus overridable blocks such as `section__meta_title` (a page's `@section('meta:title', …)`
overrides it). The system view receives `saola_locale`, `saola_title`, `saola_context`, `saola_boot_json`,
`saola_envelope_json` and `saola_ssr_boot_json`; `__system__` defaults to `_system.`.

SPA/JSON requests keep getting the envelope; an SSR failure is logged and the shell still boots the client.
`@section('meta:title' | 'meta:description' | …)` become `saola_ssr_meta_title`, `saola_ssr_meta_description`, …
Register site helpers with `SaolaServiceProvider::with_ssr_site(Arc<dyn SsrSite>)`. The helper list is a contract with
`saola_compiler::view::SSR_HELPERS`; `tests/ssr_contract.rs` fails when one is missing.

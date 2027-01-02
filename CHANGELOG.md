# Changelog

## Unreleased
- (platform) **Fix:** on Windows `saola build` and `saola add` could not start npm and npx ("program not found"): they are `npm.cmd` and `npx.cmd` there.
- (agents) `urls-and-auth.md`: native iOS and Android apps send the OAuth `state` too (saola-native 0.4.17).
- (agents) `native.md` explains platform blocks (saola-compiler 0.0.28, `@saolabs/builder` 2.2): `<ios> … </ios>`, `@only('ios', 'android') … @endonly`, `<script ios setup>`, `<style ios>`. `script.md` names `<script web setup>` for code that uses the DOM. With builder 2.2 the JS of a Tauri or Electron app is in `platforms/tauri/generated` or `platforms/electron/generated`, and no longer overwrites the website's (`project-layout.md`).

## 0.9.5 - 2026-12-31
- (add) Installs `@saolabs/builder` 2.1.
- (install) Code shared by every context is `resources/saola/_common`, imported as `@common/…`; `@app/…` is the context `app`. New projects get both from `vite.saola.ts` and `resources/js/web.ts`. An existing project keeps its files: rename `_app` to `_common` and change those two files (`@saolabs/builder` 2.1 reads both folder names).
- (agents) `project-layout.md`, `presentation.md`, `planning.md` and `script.md` name `_common` and `@common`.

## 0.9.4 - 2026-12-31
- (agents) `ui.md` explains the `colors` prop of `Theme` (saola-ui 0.3.17): the project's own colors for the page, the side column and the rail.

## 0.9.3 - 2026-12-31
- (platform) `saola add native`, `saola platform:init` and `saola build` list the keys that sign the iOS and Android apps (`SAOLA_APPLE_TEAM_ID`, `SAOLA_ANDROID_*`) in `.env` and `.env.example`, with how to get them. Only keys a file does not mention are added. A line left empty means unsigned; `saola build` no longer hands it to Gradle as a path.
- (install) The document template has a `head_assets` block, so the stylesheets and `<style>` of a layout or page are in the first HTML instead of being added by the browser (`saola-compiler` 0.0.24). An existing project adds `{% block head_assets %}{% endblock %}` before `</head>` in `resources/views/_system/app.html`.

## 0.9.2 - 2026-12-30
- (ci) **Fix:** the workflow of `saola ci:init` could not run. Its expressions came out as `${ matrix.os }`, it did not install `rust-saoc`, and the Android and SwiftUI jobs did not have the sources of saola-native. Run `saola ci:init --force` to write yours again.
- (cli) The `saola` command is a native program from `cargo install saola-compiler` (0.0.23), no longer part of the npm package `@saolabs/builder`. It works from any folder of a project, and `saola new <name>` creates an app with saola-kit registered and installed. `saola:add web` installs it, and `saola:build` and the `vite.saola.ts` of new projects no longer ask npm for it. In a project made by 0.9.0 or 0.9.1, change `npx --no-install saola compile` to `saola compile` in `vite.saola.ts` before moving to builder 2.0.
- (add) Installs `@saolabs/builder` 2.0. A project with 1.18 or newer keeps working as it is.
- (agents) `delivery.md` has a new section, "Work in batches": write a whole feature or all the fixes first, then build and test once, and name the test file (`cargo test --test <file>`) instead of filtering with `cargo test <name>`.
- (cli) Messages, hints and guides name every command as `saola <command>` (`saola dist`, `saola add web native`), no longer `npx sao-dist` or `cargo run -- saola:add`. Nothing else changes: `cargo run -- saola:<command>` and the `sao-*` names still work.
- (agents) The guides and skills use the `saola` command, and `README.md` lists its commands. `native.md` is measured again with compiler 0.0.21: Compose takes the same scripts as SwiftUI. New: sign-in with Google in an app, links from an app to the website, short names `href`, `go`, `text`, `trans`. A project gets them by moving its `.agents/saola` and `.claude/skills/saola-*` aside and running `saola agents`.

## 0.9.1 - 2026-12-29
- (add) New Tauri apps open links to other sites, and sign-in with Google, in the person's browser: `saola:add native` installs `saola-tauri` 0.2, starts `lib.rs` from `saola_tauri::browser(...)`, and registers the app's URL scheme (`plugins.deep-link` in `tauri.conf.json`). Existing apps: see the `saola-tauri` README.
- (add) Installs `@saolabs/builder` 1.18.2, which gives such an app the address of the website's pages.

## 0.9.0 - 2026-12-28
- **Breaking**: requires `laravel-rust` 0.7 and `saola-permission` 0.5. An application coming from 0.4 follows the framework's upgrade guide for 0.5, 0.6 and 0.7.
- **Breaking** (i18n) `FileLanguageStore` reads only `lang/<locale>/<group>.json`. `lang/<locale>.json` now belongs to the framework (English text to its translation), and a nested catalog there stops the application at startup: move each top-level key to `lang/<locale>/<key>.json`.
- (view) `__` in a template looks in `lang/<locale>.json` when the catalog has no such key, so the framework's mail views are translated.
- (platform) SwiftUI and Compose builds take the server address from `apiUrl` in `sao.config.json`, like every other target. They used `APP_URL` before: a build that set only `APP_URL` now sets `SAOLA_DIST_API_URL`, or the address in `apiUrl`.
- (config) `saola:config:init` and `saola:platform:init` create `.env.production` with the `SAOLA_DIST_API_URL` line to fill in. `saola:build --release` reads it for every target; it wins over the local address in `.env`, and the shell wins over both.
- (config) `saola:config:show` has a SERVER column; `--release` shows the addresses a release uses.
- (build) `saola:build --release` stops, and says what to fill in, when an app would call `localhost`.
- (config) `saola:config:init` writes `serverViews` for the server-rendered contexts, and `saola:app:add` keeps it up to date, so `saola compile` writes the templates in `resources/views`. In an existing project, running `saola:config:init` or `saola:add web` adds it: `saola compile` (`sao-compile`) then writes there instead of `platforms/web/generated`.
- (install) New projects bundle the pages of the `web` context with Vite: `saola:install` writes `resources/js/web.ts` and `vite.saola.ts`, adds them to the skeleton's `vite.config.ts` (a config of your own is left alone, with a note), and the shell loads them with `vite()`. Saving a `.sao` file under `npm run dev` now reloads the page. Existing projects keep `public/saola/web`; `.agents/saola/project-layout.md` says how to move.
- (build) `saola:build web` runs `saola compile` and `npm run build` when the context has a `resources/js/<context>.ts` entry and is in `serverViews`; otherwise it still writes `public/saola/<context>`.
- (build) The builder commands `saola:build` runs are never downloaded by `npx`: a project without `@saolabs/builder` gets an error.
- (add) `saola:add web` adds the npm scripts `build:sao` and `dev:sao`, runs `dev:sao` in the skeleton's `npm run dev`, and puts `/storage/saola` in `.gitignore`. Scripts of your own are kept.
- (add) Installs `@saolabs/builder` 1.18.1. A project with an older one first runs `npm install -D @saolabs/builder@^1.18.1`.
- (agents) The guides use `saola check` instead of `rust-saoc lint` and `sao-check`.

## 0.8.3 - 2026-12-26
- (origin) New `saola_kit::origin::SameOrigin`: refuses a state-changing request made by a page of another website, from `Sec-Fetch-Site` and `Origin`, in place of the framework's CSRF token check. Native apps, which send neither header, no longer get `403 CSRF token mismatch`. Existing apps add `.with_middleware(|middleware, _| SameOrigin::new().install(middleware))`.
- (install) `saola:install` wires it into a new app.

## 0.8.2 - 2026-12-24
- (ui) UI libraries may keep their manifest at the crate root (`[package.metadata.saola] resources = "."`), as `saola-ui` 0.3 does.
- (platform) Apple: a UI library built on another one (for example on `saola-ui`) gets that library's Swift module as a target dependency.

## 0.8.1 - 2026-12-22
- (android) The scaffolded manifest sets the Activity to `singleTask` and registers the app scheme (app name lower-cased, letters and digits only) so `App.Auth.oauth` can return from the system browser. Existing projects: add the `launchMode` and the `VIEW`/`BROWSABLE` intent-filter by hand.

## 0.8.0
- **Breaking**: requires `laravel-rust` 0.4 and `saola-permission` 0.4. `SanctumGuard::user` takes `&mut Request`, as the 0.4 `RequestGuard` trait does. See the `laravel-rust` upgrade guide (validation `one_of`/`contains` take arrays, `laravel::str::Ulid` is lowercase).
- (agents) `saola:agents` also installs the `saola-ui` and `saola-native` skills and adds `saola-ui` guidance.

## 0.7.0
- **Breaking** (platform) The Apple project now lives in `platforms/apple` (one Xcode project for iOS and macOS). Move your edits from `platforms/ios`, or set `"platformDir": "platforms/ios"` on the target.
- (platform) Real Xcode and Android Studio projects with their own signing configuration; files you edit are never overwritten.
- (add) Installs `@saolabs/builder` 1.14; native builds need `saola-compiler` 0.0.11 and `saola-native` 0.4.1.


## 0.6.1
- (agents) `.agents/saola/presentation.md`: every `.sao` declaration (`@import`, `@use`, `@props`, `@state`/`@computed`, `@const`/`@let`, `@asset`) goes at the top of the file outside `<script>`; `<script setup>` holds only functions and lifecycle hooks. View inputs use `@props`; `@vars` stays only in older views.

## 0.6.0
- **Breaking** (cli) The `saola:*` commands sit behind the new default feature `cli`; a server built with `default-features = false` leaves out code generation and the swiftc/gradle/npx runners. Apps that turn default features off and use the commands add `"cli"`.
- (add) `saola:add native` adds `saola-tauri` instead of `saola-native` and registers `saola_tauri::{secure_get, secure_set, secure_delete}`.
- **Breaking** (platform) Follows the runtime rename in `saola-native` 0.4 (use `saola-compiler` 0.0.9): `SaolaNative` (Swift), `saolanative` / `dev.saola.saolanative` (Kotlin); desktop shells depend on `saola-native` by its own name.
- (platform) `saola:build` stops on a `rust-saoc` from PATH when the compiler's source sits next to the app, and prints the compiler it uses.

## 0.5.0
- **Breaking**: requires `laravel-rust` 0.3 (`AnyTransaction` is now `Transaction`) and `saola-permission` 0.3.
- (install) New `saola:install`: contexts and a `/` route in `src/saola.rs`, a first screen for web, app and mobile, the `_system.app` HTML shell. Needs a bare `SaolaServiceProvider::new()` in `src/app.rs`; never overwrites a file.
- (platform) The `ssr` web target runs `sao-web` (`@saolabs/builder` 1.13): Jinja templates in `resources/views`, bundles in `public/saola/<context>`. Before, it ran the static dist build.
- (platform) `saola:build` hands the `rust-saoc` it finds to `sao-dist` and `sao-web`: a Rust app needs no PHP compiler.
- (config) `saola:config:init` writes `dist.outDir` and `dist.runtime`, which `sao-dist` reads. An existing `sao.config.json` is completed by running it again or by adding them.
- (add) `@saolabs/builder` and `vite` are installed in two steps, so a project that already has Vite keeps it. The Tauri keychain commands are registered in `lib.rs` unless it has its own `invoke_handler`. An outdated `rust-saoc` no longer counts as installed.

## 0.4.11
- (platform) The `native` desktop shell asks for `saola-native` 0.3.1: views compiled by `saola-compiler` 0.0.8 need it. In an existing `platforms/desktop-native`, run `cargo update -p saola-native`.
- (platform) The SwiftUI shell opens a 1100×760 window on macOS, wide enough for the two-column layout of `@media (min-width: …)`.

## 0.4.10
- (platform) The `native` desktop shell uses the runtime that now ships in `saola-native` 0.3 (feature `desktop`) instead of the separate `saolakit` crate, renamed to `saolakit` in the shell so generated code is unchanged. The login now survives a restart. Linux also needs `libdbus-1-dev` to build. An existing `platforms/desktop-native/Cargo.toml` is left as it is: change its `saolakit` line by hand.

## 0.4.9
- (platform) The `native` desktop shell depends on `saolakit` 0.1 from crates.io, so no `saola-native` checkout is needed. Set `SAOLA_NATIVE_DIR` to scaffold against a local checkout instead. An existing `platforms/desktop-native/Cargo.toml` is left as it is.

## 0.4.8
- (platform) New desktop engine `native` (GTK 4 on Linux, WinUI 3 on Windows, no WebView): set `"engine": "native"` on the `desktop`, `linux`, `windows` or `macos` target. `saola:build` compiles `.sao` and CSS with `rust-saoc --emit=rust` into `platforms/desktop-native/generated`, runs `cargo build` and copies the binary to `build/desktop-native/`. Needs `saola-native/rust` (`SAOLA_NATIVE_DIR`) and `saola-compiler` 0.0.7 or later. Prototype: only a subset of `.sao` compiles, no installers, no cross-compiling.

## 0.4.7
- (platform) `rust-saoc` is also found in a shared `.cargo-target` one or two levels above the project (a parent `.cargo/config.toml` that sets `target-dir`).
- (platform) Default app icons redrawn; the Android adaptive icon background is solid white instead of a blue gradient.

## 0.4.6
- (agents) `presentation.md` documents the Rust compiler's declaration forms: `@use(path as Name)` for child views, `@import({ a } from '…')` for JS/TS imports, optional parentheses on top-level declarations, `@var` as an alias of `@vars`, the advisory `@viewtype page|layout|component` and `@extends` without parentheses. Guides only; no code change. Projects that installed earlier guides must move `.agents/saola` aside and rerun `saola:agents`.

## 0.4.5
- (config) `sao.config.json` gains `apps` with per-platform `targets` on top of `contexts`. New commands write it: `saola:config:init` (five presets), `saola:context:add`, `saola:app:add`, `saola:app:target` and `saola:config:show`, which prints the resolved table. Reference in `docs/cli-and-multi-platform.md` (Vietnamese in `docs/vi/`).
- (platform) `saola:platform:init` scaffolds `platforms/<name>`, `saola:build [app:target] [--release]` builds web, Tauri and native SwiftUI/Compose targets into `build/<name>` (default icons ship with the crate), and `saola:ci:init` writes a GitHub Actions release workflow for macOS, Windows and Linux. `saola:add` accepts `--engine swiftui|compose|tauri`.
- (page) `saola:export-dist` shares its writer with `saola:build`; `RouteIndex::context_link_entries` lists a context's own non-page routes for the client link table.
- (agents) New guide `multi-platform-config.md` and skill `saola-config`; `saola:agents` installs both. Projects that installed earlier guides must move `.agents/saola` aside and rerun.

## 0.4.4
- (context, view) `href()`/`route()` in SSR templates now see the current request, so a route of the same context renders as a path (`/register`), as the client and handlers do; before, SSR only knew the context and gave an absolute URL on the primary URL. `SetCurrentContext` records the request origin; new `current_href_options()` returns href options for the current request (context and origin, or none outside a request, which keeps absolute URLs for mail and jobs).

## 0.4.3
- (add) Platform projects now live in `platforms/`. `saola:add native` runs `npx tauri init --ci` into `platforms/tauri` (app name from `Cargo.toml`, `frontendDist` = `build/tauri/web`), adds `saola-native` there (`--ignore-rust-version`: `tauri init` pins 1.92, the crate needs 1.99) and sets the `tauri` npm script the Xcode phase needs. New targets `ios` and `android` run `tauri ios|android init` (both include `native`). `saola:add electron` writes `platforms/electron/main.mjs` and points `main` in `package.json` at it. It prints reminders that `tauri init` leaves `identifier` as `com.tauri.dev` (permanent once released) and that the keychain commands must be registered in `src/lib.rs`. Projects that kept the Tauri project in `build/app` still work; the command no longer touches `build/app`.
- (agents) New guide `project-layout.md`: the four zones (`src/`, `resources/saola/`, `platforms/`, `build/`), which platform reads which sources, what works today and what is planned. `saola:agents` installs it; projects that installed earlier guides must move `.agents/saola` aside and rerun.

## 0.4.2
- (agents) `urls-and-auth.md` points to the `saola-native` crate instead of a removed sample file. Guides only; no code change. Projects that installed earlier guides must move `.agents/saola` aside and rerun `saola:agents`.

## 0.4.1
- (agents) `saola-plan` now settles the application's name first, and a new skill `saola-name` with the guide `naming.md` proposes name candidates, checks them against crates.io, npm, DNS and GitHub, and records the slug, app identifier, domain and repository in a new section 0 of the design template. `saola:agents` installs both; a project that installed earlier guides must move `.agents/saola` aside and rerun.

## 0.4.0
- (add) `saola:add <web|electron|native>` installs the libraries for a delivery target (`cargo add saola-kit --features page`, `cargo install saola-compiler`, `@saolabs/client`, `@saolabs/builder`, Vite 7; electron adds Electron, electron-builder and `@saolabs/electron`; native adds the Tauri CLI and `saola-native` in `build/app`). `electron` and `native` include `web`; steps already satisfied are skipped; `--dry-run` prints the plan; with no argument it lists the targets. `@saolabs/electron` comes from npm and `saola-native` from crates.io.
- (agents) `saola:agents` also installs `planning.md` (interview, design document, library decision) and `design-template.md` under `.agents/saola/`, and the Claude Code skills `saola-plan` and `saola-urls-and-auth` under `.claude/skills/`. A project that installed earlier guides must move `.agents/saola` aside and rerun.
- (agents) `saola:agents` also installs `urls-and-auth.md`: the mandatory rules for `href()`-only URLs, named routes and cookie vs bearer authentication. Projects that installed the earlier guides must move `.agents/saola` aside and rerun.
- (tokens) Add `TokenStore::issue_pair`, `rotate`, `revoke_family`, `prune_expired`, `TokenPair` and `Rotation`: short-lived access token + refresh token that is spent on every use, with replay detection (a spent token used again after a 10 s race window revokes that device's tokens). Refresh tokens are stored with `tokenable_type` `"<type>:refresh"` so a `SanctumGuard` never accepts them as bearer credentials.
- **Breaking** (context): a route outside the `api` context must be named (`.name(..)`); `ContextRegistry::build_index` (so `href()`, `saola:export-dist`, bootstrap) fails with `ContextError::UnnamedRoutes` otherwise. See docs/URL_AND_ROUTE_RULES.md.
- (page) Add `saola:export-dist` and `page::dist_runtime`: export each context's client routes, `href()` links, language scope and view-name constants as JSON for `sao-dist` (`dist.runtime`), so a client-only build needs neither PHP nor hand-written routes.

## 0.3.1
- Add `saola:agents` to install bundled application design guides and link them from the project’s AGENTS.md.

## 0.3.0
- **Breaking** (context): `ContextSpec` gains the public field `json_only` (struct literals must set it; `ContextSpec::new` defaults it to `false`). `ContextSpec::json_only()` and `SetCurrentContext::json_only(bool)` make a context answer JSON, errors included.
- New feature `page`: `SaolaPage` (one answer for full load and SPA navigation, `APP_CONFIGS` assembled by the kit), `ContextRoute::page(view)` + `client_middleware(alias)`, `ContextRegistry::pages`, `SharedRouteIndex::pages`, `client_routes`, `system_prefixes`, `ssr_chain`. Included in `full`.
- envelope: `AuthClientConfig`, `AuthEndpoints`, `AuthProviderInfo`, `AuthState` (client `authClient`, Standard Auth API v1).

## 0.2.0
- **Breaking** (tokens): `personal_access_tokens.tokenable_id` is a uuid (`uuid_morphs`); `TokenStore::create_token/revoke_by_name/revoke_all` and `SanctumGuard::new` take `Uuid`. The token's own id stays an integer, so `id|secret` bearer tokens are unchanged. Depends on `saola-permission` 0.2.

## 0.1.4
- smtp: runtime mailer `saola` (`use_runtime_mailer`, `set_mail_mode`, `set_mail_mode_provider`, `MailMode`, `SmtpSettings`, `SmtpTls`): SMTP host, port, TLS mode, credentials and sender can come from stored settings and are read on every send; `.env` stays the fallback. `lettre` gains the `builder` feature. `smtp` module is now public.

## 0.1.3
- i18n: `ClientCatalogs` now knows the registered contexts (a client receives only the scope named after its context); `FileLanguageStore` also reads `<dir>/<locale>/<group>.json`.
- Context router: `ContextRoutes::declare(name, uri)` records a named route without adding a handler.

## 0.1.2
- Added feature `permission`: route-level permission groups (`module_with`, `require`, `enforce_with`, `route.permission`) enforced and recorded in the permission matrix.
- `laravel-rust` requirement widened to `>=0.1, <0.3`.

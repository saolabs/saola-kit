# Getting Started With Saola Kit (No AI Agent Required)

**English** | [Tiếng Việt](vi/getting-started.md)

This guide walks through creating, developing, packaging, and releasing a full multi-platform Saola application (Web SSR/SPA, Desktop via Tauri/Electron, and Native Mobile via SwiftUI & Jetpack Compose) using only standard `saola-kit` CLI commands.

---

## Prerequisites

Install these once on your development machine:

- **Core**: Rust toolchain (`rustup`), Node.js 20+, `laravel-cli` (`cargo install laravel-cli`), and `saola-compiler` (`cargo install saola-compiler` for `rust-saoc`).
- **Desktop (Tauri)**: platform WebView prerequisites (Xcode Command Line Tools on macOS; WebKitGTK + build-essential on Linux; WebView2 + MSVC Build Tools on Windows).
- **Apple Native (iOS & macOS SwiftUI)**: macOS with Xcode installed.
- **Android Native (Jetpack Compose)**: JDK 21 and Android SDK (`ANDROID_HOME` set, or installed in `~/Library/Android/sdk` / `~/Android/Sdk`).
- **Local `saola-native` checkout** *(if not yet published to a package registry)*: place `saola-native` next to your project directory (`../saola-native`) or export `SAOLA_NATIVE_DIR=/path/to/saola-native`.

---

## Step 1: Create the Application & Register `SaolaServiceProvider`

```sh
laravel new my-app --rust
cd my-app
cargo add saola-kit --features page,tokens,database-sqlite
```

Register contexts and modules in `src/app.rs`:

```rust
use laravel::{Application, foundation::ApplicationBuilder};
use saola_kit::SaolaServiceProvider;
use saola_kit::context::{ContextSpec, ContextTarget};

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_providers(|providers| {
            providers.add(
                SaolaServiceProvider::new()
                    .with_context(ContextSpec::new("web").with_target(ContextTarget::WebHydrate))
                    .with_context(
                        ContextSpec::new("app")
                            .with_prefix("/app")
                            .with_target(ContextTarget::WebHydrate),
                    )
                    .with_context(
                        ContextSpec::new("mobile")
                            .with_prefix("/mobile")
                            .with_target(ContextTarget::WebHydrate),
                    )
                    .with_context(
                        ContextSpec::new("api")
                            .with_prefix("/api")
                            .with_target(ContextTarget::Api),
                    )
                    .with_module(Auth)
                    .with_module(Todos)
                    .with_minijinja_helpers(),
            );
        })
}
```

> Register every UI context (`web`, `app`, `mobile`, `admin`, …) in `SaolaServiceProvider` so `saola:export-dist` and `saola:build` export their routes and link tables automatically.

---

## Step 2: Initialize Multi-Platform Configuration (`sao.config.json`)

Generate `sao.config.json` with a preset rather than writing JSON by hand:

```sh
# Presets: default | unified | split-mobile | per-platform | multi-app
cargo run -- saola:config:init \
  --preset split-mobile \
  --name "My App" \
  --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'
```

Adjust individual targets if needed (by default both `desktop` and `mobile` use `tauri`):

```sh
# Switch iOS and Android to SwiftUI and Jetpack Compose using the `mobile` context
cargo run -- saola:app:target main ios --context mobile --engine swiftui
cargo run -- saola:app:target main android --context mobile --engine compose

# Optional: add an extra context or a separate deliverable app (e.g. admin)
cargo run -- saola:context:add admin --mode standalone --mkdir
cargo run -- saola:app:add admin --title "My Admin" --id com.example.admin --context admin --guard admin

# Always verify the resolved target table
cargo run -- saola:config:show
```

*(Treat `id` such as `com.example.myapp` as permanent once shipped to app stores or browsers — Bearer token storage and OS app IDs depend on it.)*

---

## Step 3: Canonical Context Folders & Presentation Modes

Every context under `resources/saola/{context}/` follows one canonical layout (see `.agents/saola/presentation.md` for full rules):

- **Direct views (`standalone`)** — default for `mobile`, `app`, `desktop`, `admin`:
  ```text
  resources/saola/{context}/
    app/                  # Client helpers, stores, services
    assets/
      css/app.css         # Auto-discovered by sao-dist and rust-saoc
    views/
      components/
      layouts/
      modules/
        auth/index.sao
        todos/index.sao
  ```
- **System theme (`theme`)** — recommended for multi-skin `web` storefronts:
  ```text
  resources/saola/web/
    app/
    assets/
    themes/{theme}/
      app/
      assets/css/app.css
      views/modules/...
      lang/
  ```
- **Admin-managed theme (`admin-theme`)** — when admins install or switch themes at runtime via `theme.manifest.json`.

Never place loose `.css` files directly under `resources/saola/{context}/` or `themes/{theme}/`; always keep stylesheets inside `assets/css/` so `sao-dist` and `rust-saoc native-build` discover them with zero manual path overrides.

---

## Step 4: Install Dependencies & Auto-Scaffold Platform Projects

```sh
# 1. Install npm packages and Tauri/Web shells (use `electron` instead of `native` for Electron desktop)
cargo run -- saola:add web native

# 2. Scaffold missing platform projects (`Info.plist`, `Info.macos.plist`, `SaolaNativeApp.swift`,
#    Gradle build files, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, context dirs)
cargo run -- saola:platform:init
```

### User-Owned vs Compiler-Generated Files

- **Safe to customize (never overwritten by `saola:platform:init` or `saola:build`)**:
  - `sao.config.json` (except `tauri.conf.json` metadata synced only when `--force` / initial setup)
  - `platforms/ios/Info.plist`, `platforms/ios/Info.macos.plist`, `platforms/ios/SaolaNativeApp.swift`
  - `platforms/android/settings.gradle.kts`, `platforms/android/build.gradle.kts`, `platforms/android/app/build.gradle.kts`, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, `local.properties`
  - `platforms/tauri/src-tauri/` (`tauri.conf.json`, `icons/`, `Cargo.toml`, `src/`)
  - `platforms/electron/main.mjs`
- **Compiler-owned (rebuilt on every build — do not edit by hand)**:
  - `platforms/ios/generated/*.swift`
  - `platforms/android/generated/*.kt`
  - `platforms/web/generated/**`

---

## Step 5: Build Backend Modules & Portable `.sao` Views

1. **Name every route with its context**:
   - Web routes (`web.*`): encrypted session cookie + CSRF.
   - API routes (`api.*`): `Authorization: Bearer` via `SanctumGuard<User>` (`tokens` feature). Never mix cookie auth onto `/api/*` or bearer tokens into SSR HTML.
   - Attach `.page("<ctx>.modules.<module>.<view>")` to every page route:
     ```rust
     ctx.get("/login", handlers::web_page)
         .name("auth.index")
         .page("web.modules.auth.index");
     ctx.get("/", handlers::page)
         .name("todos")
         .page("web.modules.todos.index");
     ```
2. **Keep screens single-responsibility**:
   - Split login/registration (`views/modules/auth/index.sao`) from application screens (`views/modules/todos/index.sao`), switching via `App.Router.go(...)`, `App.Router.replace(...)`, and `App.Router.back()`.
3. **Never hardcode internal URLs in `.sao`**:
   - Always resolve URLs through `App.Router.href('api.todos.index')`, `App.Router.href('web.auth.index')`, or `href('route.name')`. `sao-dist` rejects hardcoded `/...` or `'/api/...'` paths unless annotated with `sao-allow-url`.
4. **Use portable directives when sharing views across Web and Native**:
   - Prefer `@useAuth`, `@state(...)`, `@bind(...)`, `@if`, `#foreach`, `App.API.getHttpService()`, `App.Auth`, and `App.Router`.

---

## Step 6: Local Development Workflow

```sh
# 1. Start the Rust backend (and Web SSR server)
cargo run -- serve

# 2. Run Desktop Tauri with hot reload
cargo run -- saola:build desktop --codegen-only
(cd platforms/tauri && npx tauri dev)

# 3. Build Native apps quickly for local Simulator / Emulator testing
cargo run -- saola:build ios --no-installer
cargo run -- saola:build ios --platform macos --no-installer
cargo run -- saola:build android
```

---

## Step 7: Release Packaging & Cross-OS CI

### Local Release Builds

Set `SAOLA_DIST_API_URL` to your production API origin when packaging standalone desktop/mobile installers:

```sh
# Build every enabled target compatible with the current host OS
SAOLA_DIST_API_URL=https://api.example.com cargo run -- saola:build all --release

# Or build targets individually:
cargo run -- saola:build desktop --release                 # -> build/desktop/ (.dmg/.app, .msi/.exe, .deb/.AppImage/.rpm)
cargo run -- saola:build ios --platform macos --release    # -> build/macos/<App>.app + <App>.dmg
cargo run -- saola:build android --release                 # -> build/android/<App>.apk
cargo run -- saola:build ios --device --release            # -> build/ios/<App>.ipa (requires signing env vars)
```

### Automated Builds for macOS, Windows, and Linux

```sh
cargo run -- saola:ci:init
git add .github/workflows/saola-release.yml && git commit -m "chore: add release workflow"
git tag v1.0.0 && git push --tags
```

`saola:ci:init` scaffolds `.github/workflows/saola-release.yml` (create-if-missing) with jobs across `macos-latest`, `windows-latest`, and `ubuntu-latest` to produce Tauri desktop installers (`.dmg`, `.msi`, `*-setup.exe`, `.deb`, `.AppImage`, `.rpm`), Android `.apk`, and macOS SwiftUI `.dmg`.

### Store Submission Checklist (Manual Steps)

1. **App icons**: replace default icons under `platforms/tauri/src-tauri/icons/`, `platforms/android/app/src/main/res/`, and your Apple `Assets.xcassets` / `Info.plist`.
2. **Code signing & notarization**:
   - **iOS / macOS**: export `SAOLA_SIGN_IDENTITY` and `SAOLA_IOS_PROVISION_PROFILE` before running `saola:build ... --device --release`; notarize `.dmg` with `xcrun notarytool` for distribution outside the Mac App Store.
   - **Android**: configure release `signingConfigs` in `platforms/android/app/build.gradle.kts` (and run `:app:bundleRelease` when uploading `.aab` to Google Play).
   - **Windows**: configure certificate signing in `platforms/tauri/src-tauri/tauri.conf.json`.

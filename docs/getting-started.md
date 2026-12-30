# Getting Started With Saola Kit (No AI Agent Required)

**English** | [Tiếng Việt](vi/getting-started.md)

This guide walks through creating, developing, packaging, and releasing a full multi-platform Saola application (Web SSR/SPA, Desktop via Tauri/Electron, and Native Mobile via SwiftUI & Jetpack Compose) using only standard `saola-kit` CLI commands.

---

## Prerequisites

Install these once on your development machine:

- **Core**: Rust toolchain (`rustup`), Node.js 20+, the Laravel CLI (`curl -fsSL https://laravel.com/install.sh | sh`), and `saola-compiler` (`cargo install saola-compiler` for `saola` and `rust-saoc`).
- **Desktop (Tauri)**: platform WebView prerequisites (Xcode Command Line Tools on macOS; WebKitGTK + build-essential on Linux; WebView2 + MSVC Build Tools on Windows).
- **Apple Native (iOS & macOS SwiftUI)**: macOS with Xcode installed.
- **Android Native (Jetpack Compose)**: JDK 21 and Android SDK (`ANDROID_HOME` set, or installed in `~/Library/Android/sdk` / `~/Android/Sdk`).
- **`saola-native` for iOS/Android**: its Swift and Kotlin sources are not in the crate, so clone it next to your project (`git clone https://github.com/saolabs/saola-native.git ../saola-native`) or export `SAOLA_NATIVE_DIR=/path/to/saola-native`.

---

## Step 1: Create the Application & Its First Screen

Install the `saola` command once per machine (the compiler comes with it), then create the application:

```sh
cargo install saola-compiler
saola new my-app
cd my-app
```

`saola new` runs the steps below. To do them by hand, or in an application that exists already:

```sh
laravel new my-app --rust
cd my-app
cargo add saola-kit --features page,tokens
```

Add a bare provider to `src/app.rs`, right after `Application::configure()`:

```rust
.with_providers(|providers| {
    providers.add(saola_kit::SaolaServiceProvider::new());
})
```

Then `saola install` does the rest:

```sh
saola install
```

It writes `src/saola.rs` (the `web`, `app`, `mobile` and `api` contexts and the `/` route), one `.sao` screen and an `app.css` per context, the HTML shell `resources/views/_system/app.html`, and removes the skeleton's welcome route on `/`. For the pages in the browser it writes the Vite entry `resources/js/web.ts` and `vite.saola.ts` (import names such as `@web/…`), and adds both to the skeleton's `vite.config.ts`; if you changed that file, it prints what to add. Existing files are never overwritten. Web root layouts (`layouts/*`) and standalone pages (`modules/*` without `@extends`) are wrapped inside `resources/views/_system/app.html` automatically during SSR compilation.

The skeleton keeps sessions in the database: start Postgres, set `DATABASE_URL` in `.env` (for example `postgres://postgres:secret@127.0.0.1:5432/laravel?sslmode=disable`), then `cargo run -- migrate`.

---

## Step 2: Initialize Multi-Platform Configuration (`sao.config.json`)

Generate `sao.config.json` with a preset rather than writing JSON by hand:

```sh
# Presets: default | native | unified | split-mobile | per-platform | multi-app
saola config:init \
  --preset split-mobile \
  --name "My App" \
  --id com.example.myapp \
  --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'
```

Adjust individual targets if needed (by default both `desktop` and `mobile` use `tauri`):

```sh
# Switch iOS and Android to SwiftUI and Jetpack Compose using the `mobile` context
saola app:target main ios --context mobile --engine swiftui
saola app:target main android --context mobile --engine compose

# Optional: add an extra context or a separate deliverable app (e.g. admin)
saola context:add admin --mode standalone --mkdir
saola app:add admin --title "My Admin" --id com.example.admin --context admin --guard admin

# Always verify the resolved target table
saola config:show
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
      css/app.css         # Auto-discovered by saola dist and rust-saoc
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
  ```
- **Admin-managed theme (`admin-theme`)** — when admins install or switch themes at runtime via `theme.manifest.json`.

Never place loose `.css` files directly under `resources/saola/{context}/` or `themes/{theme}/`; always keep stylesheets inside `assets/css/` so `saola dist` and `rust-saoc native-build` discover them with zero manual path overrides.

---

## Step 4: Install Dependencies & Auto-Scaffold Platform Projects

```sh
# 1. Install npm packages and Tauri/Web shells (use `electron` instead of `native` for Electron desktop)
saola add web native

# 2. Scaffold missing platform projects (`Info.plist`, `Info.macos.plist`, `SaolaNativeApp.swift`,
#    Gradle build files, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, context dirs)
saola platform:init
```

### User-Owned vs Compiler-Generated Files

- **Safe to customize (never overwritten by `saola platform:init` or `saola build`)**:
  - `sao.config.json` (except `tauri.conf.json` metadata synced only when `--force` / initial setup)
  - `platforms/apple/` (Xcode project, `*.xcconfig`, `Info.plist`, `SaolaNativeApp.swift`)
  - `platforms/android/settings.gradle.kts`, `platforms/android/build.gradle.kts`, `platforms/android/app/build.gradle.kts`, `AndroidManifest.xml`, `SaolaNativeActivity.kt`, `local.properties`
  - `platforms/tauri/src-tauri/` (`tauri.conf.json`, `icons/`, `Cargo.toml`, `src/`)
  - `platforms/electron/` (`package.json`, `main.mjs`)
- **Compiler-owned (rebuilt on every build — do not edit by hand)**:
  - `platforms/apple/generated/*.swift`
  - `platforms/android/generated/*.kt`
  - `platforms/web/generated/**`

---

## Step 5: Build Backend Modules & Portable `.sao` Views

1. **Name every route with its context**:
   - Web routes (`web.*`): encrypted session cookie; writes are checked by `SameOrigin` (no CSRF token).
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
   - Always resolve URLs through `App.Router.href('api.todos.index')`, `App.Router.href('web.auth.index')`, or `href('route.name')`. `saola dist` rejects hardcoded `/...` or `'/api/...'` paths unless annotated with `sao-allow-url`.
4. **Use portable directives when sharing views across Web and Native**:
   - Prefer `@useAuth`, `@state(...)`, `@bind(...)`, `@if`, `#foreach`, `App.API.getHttpService()`, `App.Auth`, and `App.Router`.

---

## Step 6: Local Development Workflow

```sh
# 1. Web: the server, queue, Vite and the .sao compiler
npm run dev

# 2. Run Desktop Tauri with hot reload
saola build desktop --codegen-only
(cd platforms/tauri && npx tauri dev)

# 3. Build Native apps quickly for local Simulator / Emulator testing
saola build ios --no-installer
saola build ios --platform macos --no-installer
saola build android
```

`npm run dev` compiles a `.sao` file when you save it (`npm run build:sao` does it once): templates go to `resources/views/<context>`, client modules to `resources/js/saola/<context>`. Commit both. Vite then reloads the page. For production, `saola build web` compiles the views and runs `npm run build`, which writes `public/build`.

---

## Step 7: Release Packaging & Cross-OS CI

### Local Release Builds

Put the address of your server in `.env.production` (created by `saola config:init` and `saola platform:init`). `--release` builds read it for every target; a build without `--release` keeps the local address. A value set in the shell or CI wins. The file is public configuration: keep secrets out of it, and commit it if CI builds your releases. A release that would call `localhost` stops.

```dotenv
# .env.production
SAOLA_DIST_API_URL=https://api.example.com
```

```sh
# Build every enabled target compatible with the current host OS
saola build all --release

# Or build targets individually:
saola build desktop --release                 # -> build/desktop/ (.dmg/.app, .msi/.exe, .deb/.AppImage/.rpm)
saola build ios --platform macos --release    # -> build/macos/<App>.app + <App>.dmg
saola build android --release                 # -> build/android/<App>.apk
saola build ios --device --release            # -> build/ios/<App>.ipa (a team id is needed for a signed .ipa)
```

### Automated Builds for macOS, Windows, and Linux

```sh
saola ci:init
git add .github/workflows/saola-release.yml && git commit -m "chore: add release workflow"
git tag v1.0.0 && git push --tags
```

`saola ci:init` scaffolds `.github/workflows/saola-release.yml` (create-if-missing) with jobs across `macos-latest`, `windows-latest`, and `ubuntu-latest` to produce Tauri desktop installers (`.dmg`, `.msi`, `*-setup.exe`, `.deb`, `.AppImage`, `.rpm`), Android `.apk`, and macOS SwiftUI `.dmg`.

### Store Submission Checklist (Manual Steps)

1. **App icons**: replace default icons under `platforms/tauri/src-tauri/icons/`, `platforms/android/app/src/main/res/`, and your Apple `Assets.xcassets` / `Info.plist`.
2. **Code signing & notarization**:
   - The signing keys go in `.env`. `saola add native`, `saola platform:init` and `saola build` add the missing lines, with how to get each one. Keep them out of `.env.production`, which is committed.
   - **iOS / macOS**: fill in `SAOLA_APPLE_TEAM_ID`, or copy `platforms/apple/Signing.example.xcconfig` to `Signing.xcconfig` (git-ignored); you can also open the project in Xcode. Notarize the `.dmg` with `xcrun notarytool` for distribution outside the Mac App Store.
   - **Android**: create the key file with `keytool` and fill in the `SAOLA_ANDROID_*` lines, or copy `platforms/android/keystore.properties.example` to `keystore.properties` (git-ignored). `--release` builds the `.apk` and the `.aab` for Google Play.
   - **Windows**: configure certificate signing in `platforms/tauri/src-tauri/tauri.conf.json`.

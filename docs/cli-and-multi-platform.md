# CLI & Multi-Platform Configuration Reference

**English** | [Tiếng Việt](vi/cli-and-multi-platform.md)

Complete command, flag, preset, environment-variable, and build-output reference for `saola-kit`.

---

## CLI Commands Overview

The commands run in any folder of the application.

- Everything is under one command, `saola`. Install it once per machine with `cargo install saola-compiler`; it runs the `@saolabs/builder` the project pins. Do not use `npx saola`: that npm package is not Saola's.
- `saola new <name>` creates an application: `laravel new <name> --rust`, saola-kit with its provider in `src/app.rs`, then `saola install`.
- A command of this page is a console command of your app: `saola build web` is `cargo run -- saola:build web`, which is what to run where `saola` is not installed.
- The builder adds `saola check` (syntax and types of `.sao` and `.ts`), `saola compile` (views, `--watch`, `--check`) and `saola dist` (one static bundle).

### `saola config:init`

Scaffold or reset `apps` and `defaults` in `sao.config.json` from a preset topology.

```sh
saola config:init \
  --preset <default|native|unified|split-mobile|per-platform|multi-app> \
  [--name "App Title"] [--id com.acme.app] [--api-url URL] [--force] [--config sao.config.json]
```

| Preset | Contexts created | Target mapping |
| --- | --- | --- |
| `native` | `web`, `app` | web (SSR), macOS/iOS (SwiftUI), Android (Compose), Windows/Linux (native Rust) |
| `default` | `web` (`theme`), `app` (`standalone`) | `web -> web (ssr)`, `desktop -> app (tauri)`, `mobile -> app (tauri)` |
| `unified` | `web` (`theme`) | `web -> web (ssr)`, `desktop -> web (tauri)`, `mobile -> web (tauri)` |
| `split-mobile` | `web` (`theme`), `app` (`standalone`), `mobile` (`standalone`, extends `app`) | `desktop -> app (tauri)`, `mobile -> mobile (tauri)` |
| `per-platform` | `web`, `desktop`, `ios`, `android` | Each target mapped to its own context |
| `multi-app` | `web`, `app`, `admin`, `admin_mobile` | Two apps: `user` and `admin` with separate bundle IDs and guards |

### `saola context:add`

Add or update a context entry in `sao.config.json`.

```sh
saola context:add <name> \
  [--extends CTX] [--views REL_PATH] \
  [--mode standalone|theme|admin-theme] [--theme NAME] \
  [--router history|hash] [--guard NAME] [--fallback-layout LAYOUT] \
  [--mkdir] [--force] [--config sao.config.json]
```

Pass `--mkdir` to create `resources/saola/<context>/{app,assets/css,views/{components,layouts,modules}}` (or `themes/<theme>/...` when `--theme` / `--mode theme` is used).

### `saola app:add`

Add a deliverable product (`user`, `admin`, `staff`, …) under `apps` in `sao.config.json`.

```sh
saola app:add <name> \
  [--title "Display Name"] [--id com.acme.admin] [--context CTX] [--api-url URL] \
  [--web CTX|false] [--desktop CTX|true|false] [--mobile CTX|true|false] \
  [--ios CTX] [--android CTX] \
  [--desktop-engine tauri|electron] [--mobile-engine tauri|swiftui|compose] \
  [--guard NAME] [--force] [--config sao.config.json]
```

### `saola app:target`

Override one target on an app without touching other targets.

```sh
saola app:target <app> <target> \
  [--context CTX] [--engine ssr|spa|tauri|electron|swiftui|compose|native] \
  [--mode ssr|spa] [--id BUNDLE_ID] [--api-url URL] \
  [--out-dir DIR] [--platform-dir DIR] [--disable] [--config sao.config.json]
```

Valid `<target>` values: `web`, `desktop`, `macos`, `windows`, `linux`, `mobile`, `ios`, `android`.

### `saola config:show`

Print the resolved table (or `--json`) for every enabled app/target, including expanded environment templates.

```sh
saola config:show [app|app:target] [--json] [--release] [--config sao.config.json]
```

### `saola add`

With the `native` preset, `saola add native` scaffolds the configured native platforms. The default preset still uses Tauri.

`web` (included by every other target) also adds `serverViews` to `sao.config.json`, the npm scripts `build:sao` and `dev:sao`, a `sao` process in the skeleton's `dev` script, and `/storage/saola` to `.gitignore`. Scripts and `serverViews` entries of your own are kept.

Install libraries, npm dependencies, and platform shells needed by delivery targets (`web`, `electron`, `native`, `ios`, `android`).

```sh
saola add [targets...] [--engine swiftui|compose|tauri] [--dry-run] [--config sao.config.json]
```

### `saola platform:init`

Create the missing platform projects: an Xcode project, a Gradle project (with wrapper), an Electron npm project, signing examples and context view folders. Existing files are kept unless `--force` is passed. Creates `sao.config.json` using the `default` preset if absent.

```sh
saola platform:init [spec] [--force] [--dry-run] [--config sao.config.json]
```

### `saola export-dist`

Export client routes and cross-context link tables from `SaolaServiceProvider` into JSON.

```sh
saola export-dist [contexts...] [--out storage/saola/dist-runtime.json]
```

### `saola build`

Auto-scaffold missing platform configs, export runtime routes in-process, compile views, and build native bundles / desktop installers / web dist.

```sh
saola build [spec] \
  [--platform ios|macos] [--device] [--no-installer] \
  [--codegen-only] [--skip-export] [--release] [--config sao.config.json]
```

- `spec`: `all` (default), `<app>:all`, `web`, `desktop`, `ios`, `android`, `macos`, `windows`, `linux`, or `<app>:<target>`.
- `--platform ios|macos`: build SwiftUI target for iOS Simulator (`ios`) or native macOS (`macos`).
- `--device`: build for physical hardware with `xcodebuild`; add `--release` to archive. With a team id a signed `.ipa` is exported, otherwise the archive is unsigned and the build warns.
- `--no-installer`: skip `.dmg` / `.ipa` packaging during fast local development.
- `--codegen-only`: export runtime and generate `.swift`/`.kt`/dist files without native binary compilation.
- `--skip-export`: reuse an existing `storage/saola/dist-runtime.json` without exporting routes.
- Host OS gating when running `all`: incompatible targets (such as `swiftui` on Linux/Windows) are skipped with a warning and listed in the summary.

### `saola ci:init`

Generate a GitHub Actions workflow matrix across `macos-latest`, `windows-latest`, and `ubuntu-latest` for every configured `tauri`, `compose`, and `swiftui` target. Never overwrites an existing workflow unless `--force` is given.

```sh
saola ci:init [--out .github/workflows/saola-release.yml] [--force] [--dry-run] [--config sao.config.json]
```

### `saola agents`

Install the bundled guides into `.agents/saola/` and seven skills into `.claude/skills/`, and link them from `AGENTS.md`.

```sh
saola agents
```

It takes no options. A guide or skill you changed stops the command: move it aside and run it again.

---

## Locked Inheritance Rules

- **Context lookup**:
  - `macos` / `windows` / `linux` -> `desktop` -> `app.context` -> (`app` if present, else `web`)
  - `ios` / `android` -> `mobile` -> `app.context` -> (`app` if present, else `web`)
  - `web` -> `web`
- **Engine defaults**: `desktop` and `mobile` default to `tauri`; `web` defaults to `ssr` (or `spa` when `mode: "spa"`).
- **Auth defaults**:
  - `web` (`ssr`): `mode: "cookie"` (encrypted cookie + `SameOrigin` check).
  - `desktop`, `mobile`, `ios`, `android`, `macos`, `windows`, `linux`, and `web` (`spa`): `mode: "bearer"`.

---

## Output Directory Layout (`build/`)

### Single App

| Target / Engine | Output paths |
| --- | --- |
| `web` (`ssr`) | `public/build/` (Vite) + `resources/views/<context>/` (Jinja templates); without a `resources/js/<context>.ts` entry the bundle is `public/saola/<context>/` |
| `web` (`spa`) | `build/web/` (SPA bundle) + `platforms/web/generated/` (JS) |
| `desktop` (`tauri`) | `build/desktop/*.app`, `*.dmg`, `*.msi`, `*-setup.exe`, `*.deb`, `*.AppImage`, `*.rpm` (frontend dist in `build/tauri/<context>/`, its JS in `platforms/tauri/generated/`) |
| `desktop` (`electron`) | `build/electron/<context>/` (entrypoint `platforms/electron/main.mjs`, JS in `platforms/electron/generated/`) |
| `ios` (`swiftui`, simulator) | `build/ios/<ExecName>.app` |
| `ios` (`swiftui --device`) | `build/ios/<ExecName>.app` and `build/ios/<ExecName>.ipa` |
| `macos` / `--platform macos` (`swiftui`) | `build/macos/<ExecName>.app` and `build/macos/<ExecName>.dmg` |
| `android` (`compose`) | `build/android/<ExecName>.apk` |

### Multiple Apps (`apps` has > 1 app, e.g. `user`, `admin`)

- Platform projects live under `platforms/<app>/<engine|target>/`.
- Deliverables live under `build/<app>/<bucket>/` (e.g. `build/admin/desktop/`, `build/user/android/`).
- Swift intermediate archives (`libSaolaNative.a`, `SaolaNative.swiftmodule`) live outside `build/` under `${SAOLA_SWIFT_CACHE:-$TMPDIR/saola-swift-build}` so `build/` only contains deliverables.

---

## Environment Variables

| Variable | Used by | Description |
| --- | --- | --- |
| `SAOLA_DIST_API_URL` | `sao.config.json`, `saola dist` | Overrides the `api` origin baked into standalone desktop/mobile bundles |
| `SAOLA_COMPILER` | `saola build` | Explicit path to `rust-saoc` compiler binary |
| `SAOLA_NATIVE_DIR` | `saola platform:init`, `saola build` | Path to local `saola-native` (`swift/`, `kotlin/saolanative/` and the desktop crate) |
| `SAOLA_SWIFT_CACHE` | `saola build` | Base folder of Xcode DerivedData |
| `SAOLA_APPLE_TEAM_ID` | `saola build` (SwiftUI) | Apple team id, in `.env`; overrides `Signing.xcconfig` |
| `SAOLA_SIGN_IDENTITY` | `saola build` (SwiftUI) | Apple code-signing identity (defaults to ad-hoc `-`) |
| `SAOLA_IOS_PROVISION_PROFILE` | `saola build --device` | Provisioning profile **name** (no longer a file path) |
| `SAOLA_IOS_ENTITLEMENTS` | `saola build` (SwiftUI) | Entitlements file |
| `SAOLA_ANDROID_KEYSTORE`, `SAOLA_ANDROID_STORE_PASSWORD`, `SAOLA_ANDROID_KEY_ALIAS`, `SAOLA_ANDROID_KEY_PASSWORD` | Gradle | Android release signing, in `.env` (or use `keystore.properties`) |
| `SAOLA_GRADLE_BIN` | `saola build` (Compose) | Explicit `gradle` / `gradlew` path |
| `ANDROID_HOME` / `ANDROID_SDK_ROOT` | `saola platform:init`, Gradle | Android SDK root written into `local.properties` |
| `JAVA_HOME` | `saola build` (Compose) | JDK 21/17 home (auto-detected on macOS/Linux if unset) |

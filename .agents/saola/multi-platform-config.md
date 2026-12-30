# Multi-platform and multi-app configuration (`sao.config.json`)

One `sao.config.json` drives every platform and every deliverable app (`main`, `user`, `admin`, …). It separates **contexts** (UI code, views, assets, routes, i18n) from **apps** (bundle identifiers, target-to-context mapping, engine, and output folders).

Full reference: `docs/MULTI_PLATFORM_CONFIG.md` in the Saola ecosystem repository.

## Canonical context folders & modes

Under `resources/saola/{context}/`, every context uses one of 3 canonical layouts (see [presentation.md](presentation.md)):

1. **`standalone` (Direct views)** — default for `mobile`, `ios`, `android`, `app`, `desktop`, `admin`:
   `{context}/app/`, `{context}/assets/css/app.css`, `{context}/views/{components,layouts,modules}/` (+ optional `lang/`).
2. **`theme` (System theme)** — local skins switched via config/env (`SAOLA_<CTX>_THEME`):
   `{context}/{app,assets}/` + `{context}/themes/{theme}/{app,assets/css/app.css,views,lang}/`.
3. **`admin-theme` / `package` (Admin-managed theme)** — runtime-switchable themes with `theme.manifest.json` (in `themes/{theme}/` or packages).

The builds find `{context}/assets/css/app.css` and `{context}/themes/{theme}/assets/css/app.css` by themselves — never put loose CSS outside `assets/` and never add manual `dist.assets`/`dist.styles` overrides for standard CSS.

## Locked defaults & inheritance

- **`desktop` and `mobile` both default to `tauri`** (overridable per app or per target to `electron`, `swiftui`, `compose`).
- **Default app context**: `app` (falling back to `web` only when `contexts.app` does not exist or when explicitly configured as `web`).
- **Target inheritance**:
  - `macos` / `windows` / `linux` → `desktop` → `app.context`
  - `ios` / `android` → `mobile` → `app.context`
  - `web` → `web` (default mode `ssr`; use `{ "context": "admin", "mode": "spa" }` for a static SPA panel)
- **Authentication**:
  - `web` SSR uses cookie session + the `SameOrigin` check (`mode: "cookie"`).
  - Non-SSR targets (`desktop`, `mobile`, `ios`, `android`, `spa`) default to `mode: "bearer"`.
- **Folders**:
  - Single app: `platforms/<engine|target>/` and `build/<bucket>/<context>/`.
  - Multiple apps (`user`, `admin`, …): `platforms/<app>/<engine|target>/` and `build/<app>/<bucket>/<context>/`.

## Mandatory CLI-first workflow for agents

ALWAYS scaffold/update `sao.config.json` through CLI commands first, edit only user-specific values (`name`, `id`, `apiUrl`), and always verify with `show`.

The commands need the colon (`saola config:init`). With a space, `saola config init` is the builder's own tool: it knows neither the `native` preset nor `serverViews` and `.env.production`.

```sh
# 1. Initialize preset (default | unified | split-mobile | per-platform | multi-app | native)
saola config:init --preset default --name "My App" --id com.acme.app --api-url '${SAOLA_DIST_API_URL:-http://127.0.0.1:8000}'

# 2. Add a context in one of the 3 canonical modes (+ --mkdir to scaffold app/, assets/css/, views/)
saola context:add mobile --mode standalone --extends app --fallback-layout _native.shell --mkdir
saola context:add store --mode theme --theme aurora --mkdir
saola context:add portal --mode admin-theme --theme default --mkdir

# 3. Add another deliverable app (e.g. separate admin product)
saola app:add admin --title "Acme Admin" --id com.acme.admin --context admin --web admin --desktop admin --mobile admin_mobile --guard admin

# 4. Override one platform target (e.g. Electron desktop or SwiftUI/Compose mobile)
saola app:target admin desktop --engine electron
saola app:target user ios --context mobile --engine swiftui
saola app:target user android --context mobile --engine compose

# 5. Verify resolved table (mandatory after every config change)
saola config:show
saola config:show --release                 # the server address each release build uses

# 6. Auto-scaffold missing platform config files (Xcode project, Android Gradle project, Electron npm project) & build
saola platform:init
saola build all                  # Build every enabled target compatible with host OS
saola build main:desktop         # Tauri build + collect .dmg/.msi/.exe/.deb/.AppImage/.rpm -> build/desktop/
saola build main:ios             # SwiftUI iOS simulator .app -> build/ios/
saola build main:ios --device    # xcodebuild archive (+ .ipa with a team id) -> build/ios/; signing: native.md
saola build main:ios --platform macos  # SwiftUI macOS .app + .dmg -> build/macos/
saola build main:android         # Compose Android .apk (+ .aab with --release) -> build/android/
saola ci:init                    # Generate .github/workflows/saola-release.yml for macOS/Windows/Linux
```

`saola platform:init` and `saola build` create missing platform configuration files automatically (and initialize `sao.config.json` with the `default` preset if absent) **without ever overwriting** user-edited files such as `platforms/apple/Info.plist`, `platforms/android/app/build.gradle.kts`, or `platforms/tauri/src-tauri/tauri.conf.json`. Only compiler output under `platforms/*/generated/` is overwritten on every build. `--codegen-only` stops after writing the native code. Pass `--no-installer` to skip `.dmg`/`.ipa` packaging during rapid local iteration.

## Choosing the right direction from user requirements

1. **Same UI on web, desktop, and mobile?** Use `--preset unified`, keep desktop/mobile browser-free (`@useAuth`, `@bind`, `App.*`), `tauri` for both.
2. **Desktop & Mobile differ from Web (typical SaaS/product app)?** Use `--preset default` (web SSR with `theme` if styled skins needed; `app` in `standalone` direct views for desktop + mobile).
3. **Mobile needs native SwiftUI/Compose or distinct phone UI?** Use `--preset split-mobile` (with `mobile` in `standalone` direct views), set `ios` → `swiftui`, `android` → `compose`, and keep `desktop` → `app` (`tauri`).
4. **Admin vs End-user separated?** Use `--preset multi-app` (or `saola app:add admin`) with distinct `id`s and guards.
5. **Runtime theme switching requested?** Only then set `--mode admin-theme` (and package themes with `theme.manifest.json`); otherwise stay with `standalone` or `theme`.

## Rules for agents

1. **Always scaffold/update via CLI first**, then adjust only literal values (`name`, `id`, `apiUrl`).
2. **Always run `saola config:show`** after editing `sao.config.json`.
3. **Unique permanent `id` per app** (`user` vs `admin` must never share a bundle ID). Never rename a released `id`.
4. **No hardcoded URLs/paths in `.sao`** (always `href('route.name')`); **no loose CSS outside `assets/`**.
5. **Server address of a release**: `SAOLA_DIST_API_URL=https://…` in `.env.production` (created by `saola config:init`), read by `saola build --release` for every target; the shell wins over it. A release that would call `localhost` stops. Ask the user for the address; never put a secret in that file.
6. **Keep server exports aligned**: register every client context in `src/app.rs` so `saola export-dist` exports them.

Signing keys, release builds and what the static desktop builds need from the server: [native.md](native.md).

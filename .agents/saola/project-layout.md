# Project layout for web, desktop and mobile

One Saola project builds the web app, a desktop app and mobile apps from the same `.sao` views and the same server. This guide says where each kind of file lives, so you put new code in the right place and never edit generated output.

Status labels: **works today** was run; **planned** is the target layout and is not produced by any command yet (see `docs/NATIVE_CODEGEN_PLAN_2026-12-09.md` in the Saola repository for the native compiler).

## The four zones

```
my-app/
├── src/                    SERVER (Rust). One server for every platform.
├── database/  storage/  tests/
├── resources/saola/        WHAT YOU WRITE: views, components, scripts, styles.
├── platforms/              WHAT EACH PLATFORM REQUIRES: one small project per platform. Rarely edited.
└── build/                  WHAT THE MACHINE MAKES: delete it any time. Never commit, never edit.
```

Rule of thumb: you write `resources/saola/`; a platform forces `platforms/`; the toolchain produces `build/`.

### `src/` (works today)
The server: `src/modules/<domain>/`, routes per context, models. It answers every platform with the same JSON envelope (`{data, view?, auth?}`). Never add a second API for mobile; add a context or a DTO instead. See [architecture.md](architecture.md).

### `resources/saola/` (works today for `web`)
One folder per **context** (`web`, `admin`, `desktop`, `mobile`…), declared in `sao.config.json`. Inside a context: `layouts/`, `views/`, `assets/`.

- A view used by several contexts goes in a shared folder (`_views/`, see the shared-views contract) so each context does not copy it. Keep a shared view free of anything that only works in a browser (DOM, `FormData`, `window`); put such a view in `web/`.
- Add a `desktop/` context only when the desktop UI really differs from web. If it is the same, the desktop app reuses the `web` context and only adds a platform project.
- A native mobile context (`mobile/`, **planned**) has its own `layouts/` (a `main.native.sao` overrides the web layout of the same name) and `views/`. A page that `@extends` a layout is resolved at compile time; the compiler falls back to a system layout when no native layout exists. Hand-written native code that a view calls lives next to it as `*.native.swift` / `*.native.kt`.
- Page links and API calls use `href('<route name>')` only. See [urls-and-auth.md](urls-and-auth.md).

### `platforms/` (**works today**, created by `saola:add`)
```
platforms/
├── tauri/          `saola:add native`: src-tauri/ (Cargo.toml, tauri.conf.json, capabilities/, icons/, src/lib.rs).
│                   `saola:add ios|android` add src-tauri/gen/apple and src-tauri/gen/android to the same project.
└── electron/       `saola:add electron`: main.mjs (the entry point, set as `main` in package.json)
```
One Tauri project serves desktop, iOS and Android (WebView). Each platform project holds only what that platform requires to run an app: bundle id, permissions, icons, signing, the entry point. No UI and no business logic. The application identifier is chosen once, in the design, and written to `tauri.conf.json` (`identifier`, which `tauri init` leaves as `com.tauri.dev`): changing it after release signs every user out (see [naming.md](naming.md)). Register the keychain commands of `saola-native` in `src/lib.rs` as `saola:add` prints.

True-native mobile (SwiftUI, Compose; **planned**) will add `platforms/ios/` and `platforms/android/` as separate projects; the compiler writes `Generated/` / `generated/` inside them (gitignored). Until then, mobile apps are the Tauri project.

Hand-written code in a platform project is limited to platform glue.

### `build/` (works today)
The output of `sao-dist`, `tauri build`, `xcodebuild`, `gradlew`. Safe to delete. If a file in `build/` seems to need editing, its source is elsewhere: find it and edit that.

## Which platform uses which sources

| Target | Reads | Produces | Status |
|---|---|---|---|
| Web (SSR) | `resources/saola/web`, `src/` | HTML from the server | works today |
| Web (static SPA) | `resources/saola/<context>` via `sao-dist` | `build/web` (set `outDir` in `sao.config.json`; the default is `dist`) | works today |
| Desktop (WebView) | the same dist, wrapped by `platforms/tauri` or `platforms/electron` | `.app`, `.exe`, `.dmg` | works today (`saola:add native` / `electron`) |
| Mobile (WebView) | the same dist, wrapped by Tauri mobile in `platforms/tauri` | `.ipa`, `.apk` | works today (Android emulator and iOS Simulator run) |
| Mobile (true native UI) | `resources/saola/mobile` + shared | SwiftUI / Compose in `platforms/ios`, `platforms/android` | **planned** |

## Installing a platform

`cargo run -- saola:add <target…>` installs the libraries and creates the platform project a target needs: `web`, `electron`, `native` (Tauri desktop), `ios`, `android`. `ios` and `android` include `native`; everything but `web` includes `web`. Run it with no argument to list the targets and with `--dry-run` to see the steps first; steps already done are skipped, so it is safe to rerun. There is no separate init command: a project starts with `saola-kit`, `saola:agents` installs these guides, and `saola:add` adds what the chosen targets need. Decide the targets while planning (see [planning.md](planning.md)) and record them in the design document before running the command.

## Do and don't

- Do put UI and logic in `resources/saola/`, not in a platform project. If you are writing UI in Swift or Kotlin by hand, check whether a `.sao` view plus a `*.native.*` bridge would do.
- Do add a `.sao` view once and reuse it across contexts when it passes the browser-free rule above.
- Don't edit `build/`, `Generated/` or `generated/`. Don't copy a platform project into `build/`; `build/app` was the old place for the Tauri project.
- Don't hard-code an origin or a path in a view; one set of URLs serves every platform through `href()`.
- Don't add a platform without recording the target, the bundle id and the signing owner in the design document.

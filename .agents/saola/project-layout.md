# Project layout for web, desktop and mobile

One Saola project builds the web app, a desktop app and mobile apps from the same `.sao` views and the same server. This guide says where each kind of file lives, so you put new code in the right place and never edit generated output.

Status labels: **works today** was run; **planned** is the target layout and is not produced by any command yet (see `docs/NATIVE_CODEGEN_PLAN_2026-12-09.md` in the Saola repository for the native compiler).

## Compile, then build

Two steps, two places. Do not mix them.

```
resources/saola/  ──compile──►  platforms/<name>/   ──build──►  build/<name>/
 what you write                  that platform's source           what you ship
                                 (project files + code            (dist, .app, .ipa,
                                  compiled for it)                 .apk, installers)
```

- **Compile** turns `.sao` views and scripts into source code for one platform and writes it into `platforms/<name>/` (under `generated/`, which is gitignored).
- **Build** turns a platform's source into something you can run or ship and writes it into `build/<name>/`. `build/` is safe to delete at any time; nothing in it is source.

```
my-app/
├── src/                    SERVER (Rust). One server for every platform.
├── database/  storage/  tests/
├── resources/saola/        WHAT YOU WRITE: views, components, scripts, styles.
├── resources/views/<context>/  resources/js/saola/<context>/   compiled from it for the server: commit, never edit   (works today)
├── resources/js/web.ts  vite.saola.ts   what Vite bundles for the pages of `web`; output in `public/build/`            (works today)
├── platforms/              PLATFORM SOURCE, one folder per platform.
│   ├── web/                generated/ = compiled code of the static builds (`saola dist`)                 (works today)
│   ├── tauri/              src-tauri/ = Tauri project: desktop + iOS + Android in a WebView; generated/ JS   (works today)
│   ├── electron/           main.mjs = Electron entry point; generated/ JS                      (works today)
│   ├── apple/              Xcode project for iOS and macOS + generated/ Swift                 (works today)
│   └── android/            Gradle project (wrapper included) + generated/ Kotlin              (works today)
└── build/                  BUILD OUTPUT: build/web (the dist), .app, .ipa, .apk, installers. Never commit, never edit.
```

Rule of thumb: you write `resources/saola/`; a platform's source lives in `platforms/`; the toolchain's output goes to `build/`.

### Views the server renders (works today)

The server reads its templates from `resources/views/`, so the views of a server-rendered context are compiled there and committed: the server runs without Node. `serverViews` in `sao.config.json` (written by `saola config:init` and `saola add web`) lists the source folder of each such context.

| Command | Does |
|---|---|
| `npm run build:sao` (`saola compile`) | writes `resources/views/<context>/**.html` and `resources/js/saola/<context>/views/**.ts`; deletes what no longer has a source |
| `npm run dev` | server, queue, Vite and `npm run dev:sao` (`saola compile --watch`): saving a `.sao` file compiles it and the page reloads with the new server HTML and script |
| `npm run build:sao -- --check` | writes nothing, fails when the output is older than its source (for CI) |
| `saola build web` | for production: `saola compile`, then `npm run build`, which writes the script and styles to `public/build/` |

- The browser side of `web` is `resources/js/web.ts`, bundled by Vite with `resources/saola/web/assets/css/app.css`. It takes the compiled views, and `bootstrap.ts` in `resources/saola/_common/` and `resources/saola/web/app/` when they exist. `vite.saola.ts` gives Vite the names `@common/…`, `@web/…`, `@sao/…` and `@saolaui/…`.
- `resources/saola/_common/` holds the code every context shares, imported as `@common/…`. Like `_views` and `_assets`, the underscore says it is not a context. `@app/…` is always the context `app`, never the shared code. A project from before `@saolabs/builder` 2.1 has it in `_app`: rename the folder, its imports, and `paths.sharedApp` in `sao.config.json` when it is set.
- To render another context on the server: add it to `serverViews.contexts`, copy `web.ts` to `resources/js/<context>.ts`, add that and the context's `app.css` to `input` in `vite.config.ts`, and load both for that context in `resources/views/_system/app.html`.
- A project whose shell loads `/saola/web/web.js` (made by an older saola-kit) has no `web.ts`: there `npm run dev` does not refresh the browser code, so run `saola build web` after a change, and reload. To move it to Vite, replace those two tags with `{{ vite(["resources/saola/web/assets/css/app.css", "resources/js/web.ts"]) }}` and run `saola install`.
- One view that fails stops the whole compile and nothing is written: read the `sao` lines. A view that only runs in the browser is listed by its key (`web.modules.map.index`) in `resources/saola/csr-only.txt`.
- `saola add web` leaves a `dev` script you wrote as it is: add `"npm run dev:sao"` to it, or run that next to the server.
- Code for native apps is not written by `saola compile`; it comes from `saola build <target> --codegen-only`.

### `src/` (works today)
The server: `src/modules/<domain>/`, routes per context, models. It answers every platform with the same JSON envelope (`{data, view?, auth?}`). Never add a second API for mobile; add a context or a DTO instead. See [architecture.md](architecture.md).

### `resources/saola/` (works today)
One folder per **context** (`web`, `app`, `mobile`, `admin`…), declared in `sao.config.json`. Never dump loose `.css` files at the root of a context or theme: every context supports **all three** canonical modes:

1. **Direct views (`standalone`)** — default for `mobile`, `ios`, `android`, `app`, `desktop`, `admin`, and single-UI apps:
   ```text
   resources/saola/{context}/
   ├── app/                  # helpers, services, bootstrap.ts
   ├── assets/css/app.css    # assets (css/, js/, images/, fonts/) — auto-discovered by the builds
   ├── views/                # components/, layouts/, modules/
   └── lang/                 # (optional) translations
   ```
2. **System theme (`theme`)** — built-in local skins switched by config/env (`SAOLA_<CTX>_THEME`):
   ```text
   resources/saola/{context}/
   ├── app/                  # shared context scripts
   ├── assets/               # shared system assets
   └── themes/{theme}/       # e.g. default/, paper/
       ├── app/              # theme scripts (optional)
       ├── assets/css/app.css
       ├── views/            # components/, layouts/, modules/
       └── lang/             # (optional) theme translations
   ```
3. **Admin-managed themes (`admin-theme` / `package`)** — themes with `theme.manifest.json` (installed via Composer/npm or `themes/{theme}/`) and switched at runtime in Admin.

- Views shared across contexts live in `_views/` (keep shared and `mobile/` views browser-free: `@useAuth`, `@bind`, `App.*`, no DOM/`FormData`/`window`).
- See [presentation.md](presentation.md) for how agents choose between Direct views, System theme, and Admin-managed themes, and [urls-and-auth.md](urls-and-auth.md) for `href('<route name>')`.

### `platforms/` (the Tauri and Electron folders **work today**, created by `saola add`)
Each folder is the source of one platform: the project files that platform needs (bundle id, permissions, icons, signing, entry point), plus the code compiled for it in `generated/`.

```
platforms/tauri/src-tauri/   `saola add native`: Cargo.toml, tauri.conf.json, capabilities/, icons/, src/lib.rs.
                             `saola add ios|android` add gen/apple and gen/android to the same project.
platforms/electron/          `saola add electron`: its own npm project (package.json with electron-builder, main.mjs).
```

- One Tauri project serves desktop, iOS and Android (WebView), and both `desktop` and `mobile` default to Tauri. By default desktop and mobile share the `app` context (unless configured to reuse `web` or split into `mobile`, `ios`, `android`, etc.). Build the shell dist with `saola dist --app <app>:<target> --mode app` (`saola build` does it for you); Tauri loads `build/tauri/<context>` (or `build/<app>/tauri/<context>` in multi-app projects). `platforms/tauri/generated/` (and `platforms/electron/generated/`) holds the JS that bundle is made from: a packaged app keeps the parts of a view written for its operating system ([platform blocks](native.md#platform-blocks)), so it does not share the website's `platforms/web/generated/`.
- **Multi-app projects (`apps` with 2+ products such as `user` and `admin`)**: each app gets its own `platforms/<app>/<engine|target>/` and `build/<app>/<bucket>/` directories and MUST have a unique bundle identifier (`com.acme.app` vs `com.acme.admin`). See [multi-platform-config.md](multi-platform-config.md).
- The application identifier is chosen once, in the design, and written to `tauri.conf.json` (`identifier`, which `tauri init` leaves as `com.tauri.dev`): changing it after release signs every user out (see [naming.md](naming.md)). `saola add native` writes the `saola-tauri` setup (keychain, links and sign-in in the browser) in `src/lib.rs`; when that file already has its own, follow what the command prints.
- True-native apps (SwiftUI, Compose) live in `platforms/apple/` and `platforms/android/`; the compiler writes only `generated/` in them. Open them with Xcode or Android Studio; signing and release: [native.md](native.md).
- Web: contexts listed in `serverViews` compile to `resources/views` and `resources/js/saola` (see above); a static web build goes to `platforms/web/generated/`, set by `paths` in `sao.config.json`.
- Hand-written code in a platform folder is limited to platform glue. UI and logic stay in `resources/saola/`.
- `generated/` is gitignored and never edited. Tool caches (`target/`, Gradle and Xcode build directories) may stay inside the platform folder and are gitignored too; what you run or ship ends up in `build/`.

### `build/` (works today)
The output of `saola dist`, `tauri build`, `xcodebuild`, `gradlew`. Safe to delete. If a file in `build/` seems to need editing, its source is elsewhere: find it and edit that. The static web SPA lands in `build/web`, the bundle of a shell in `build/tauri/<context>` or `build/electron/<context>`, installers in `build/desktop`.

## Which platform uses which sources

| Target | Compiles from | Platform source | Build output | Status |
|---|---|---|---|---|
| Web (SSR) | `resources/saola/web`, `src/` | `resources/views`, `resources/js/saola` | HTML from the server, script and styles in `public/build` | works today |
| Web (static SPA) | `resources/saola/<context>` via `saola dist` | `platforms/web/generated` | `build/web` | works today |
| Desktop (WebView) | a shell dist (`build/tauri/app`, `build/electron/app`) | `platforms/tauri` or `platforms/electron` | the app in `build/` | works today (Tauri desktop built and started from this layout) |
| Mobile (WebView) | `build/tauri/app` | `platforms/tauri` (Tauri mobile) | `.ipa`, `.apk` (Gradle writes the APK under `platforms/tauri/src-tauri/gen/android/app/build`) | works today (Android APK built from this layout; emulator and iOS Simulator ran earlier) |
| Mobile (true native UI) | `resources/saola/mobile` or `web` | `platforms/apple`, `platforms/android` (`generated/` = Swift, Kotlin) | `.app`, `.ipa`, `.apk`, `.aab` in `build/` | works today |

## Installing a platform

`saola add <target…>` installs the libraries and creates the platform folder a target needs: `web`, `electron`, `native` (Tauri desktop), `ios`, `android`. `ios` and `android` include `native`; everything but `web` includes `web`. Run it with no argument to list the targets and with `--dry-run` to see the steps first; steps already done are skipped, so it is safe to rerun. On a new project `saola-kit` comes first (`cargo add saola-kit`), so its commands run as `cargo run -- saola:<command>` until `add web` has installed the builder: `saola:install` writes the contexts, the first screens and the HTML shell, `saola:agents` installs these guides, `saola:config:init` writes `sao.config.json`, and `saola:add` adds what the chosen targets need. Decide the targets while planning (see [planning.md](planning.md)) and record them in the design document before running the command.

## Do and don't

- Do put UI and logic in `resources/saola/`, not in a platform folder. If you are writing UI in Swift or Kotlin by hand, check whether a `.sao` view plus a `*.native.*` bridge would do.
- Do add a `.sao` view once and reuse it across contexts when it passes the browser-free rule above.
- Don't edit `build/` or any `generated/` folder. Don't keep a platform project or any source in `build/`; `build/app` was the old place for the Tauri project.
- Don't hard-code an origin or a path in a view; one set of URLs serves every platform through `href()`.
- Don't add a platform without recording the target, the bundle id and the signing owner in the design document.

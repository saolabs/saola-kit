# Writing views that compile to native apps

`saola:build <app>:ios|android|macos|linux|windows` with a native engine compiles `.sao` + TS/JS + CSS into SwiftUI, Compose or GTK/WinUI code. There is no WebView on this path. Full reference (Vietnamese): `docs/NATIVE_SAO_STANDARD_2026-12-15.md` in the Saola ecosystem repository.

## Rules

1. Never edit `platforms/*/generated/`. It is rewritten on every build. Fix the compiler (`saola-compiler`), the runtime (`saola-native`) or the source `.sao`/TS/CSS.
2. Nothing may go wrong silently. If the native UI is wrong and the compiler printed no warning, that is a compiler bug: fix the compiler first.
3. Fix the compiler for standard, common web patterns (valid CSS, ordinary HTML). Change the source only for patterns that depend on the DOM or the browser.
4. A source change must not change web behaviour. Use only the native-only hooks below, then rebuild the web target and check the same flow.

## Native-only hooks (the web ignores them)

Prefer them in this order:

1. `data-native-*` attributes. `data-native-model="state"` on a `contenteditable` element makes it a two-way multi-line field bound to `@state state: string`; `data-placeholder` becomes its hint.
2. A `x.native.ts` module beside `x.ts`: native builds resolve imports of `x` to it. Same exports, signatures and data shapes. For services that use the DOM or browser-only npm packages.
3. A `x.native.sao` view beside `x.sao`: native builds use it under the same view name, route and props; the web builder skips it. For whole DOM-driven widgets (rich editors, spreadsheets, PDF viewers, 3D). Extract the widget into a small component first; never duplicate a page.

## Portable authoring

- Icons: one shared `<svg>` sprite of `<symbol id="i-…" viewBox>`; views use `<svg class="i"><use href="#i-…"></use></svg>`. Static inline `<svg viewBox><path d>` also works.
- Inputs: `@bind(state)` or `value="{{ x }}"` + `@input(...)`. Never read values through `document`.
- Forms: `@submit.prevent(save())` reading state, not `new FormData(form)`.
- Menus and toggles: a boolean state + `#if`. No `:hover`/`:focus-within` for anything functional; keyboard and pointer events are ignored on native.
- Classes: `@class({ active: cond })` or `class="{{ cond ? 'a' : 'b' }}"`, not concatenated class names that CSS must match.
- CSS: flex/grid layout; no `position: absolute` coordinates or `flex-wrap` for the main layout; safe areas as `max(Npx, env(safe-area-inset-*))`. Selectors match elements inside the same component.
- Script: top-level typed functions, services through `App.*`. DOM only in a web service with a `.native.ts` pair or a component with a `.native.sao` pair.

## Workflow

- Get warnings without building the app: `rust-saoc native-build <views> --out=/tmp/gen --runtime=storage/saola/dist-runtime.json --context=<ctx> --emit=swiftui --css-dir=<css dir> 2> native.log`, then group them and fix the largest group first.
- A compiler change ships with a unit test next to similar ones and `cargo test --lib` green.
- Verify on a simulator or emulator against the web page at the same width before calling it done.

## Platform projects: edit, sign, release

`saola:platform:init` writes real projects. Saola never overwrites a project file that exists; only `generated/`, `platforms/apple/SaolaPackages/` and `platforms/apple/fonts/` are rewritten.

| Folder | Open with | Signing and keys (git-ignored; examples are committed) |
| --- | --- | --- |
| `platforms/apple` | Xcode (`<Name>.xcodeproj`; iOS and macOS) | `Signing.xcconfig`, copied from `Signing.example.xcconfig`; CI env `SAOLA_APPLE_TEAM_ID`, `SAOLA_SIGN_IDENTITY`, `SAOLA_IOS_PROVISION_PROFILE` (profile name), `SAOLA_IOS_ENTITLEMENTS`. Bundle id and version: `Config.xcconfig` |
| `platforms/android` | Android Studio (Gradle wrapper included) | `keystore.properties`, copied from `keystore.properties.example`; CI env `SAOLA_ANDROID_KEYSTORE`, `SAOLA_ANDROID_STORE_PASSWORD`, `SAOLA_ANDROID_KEY_ALIAS`, `SAOLA_ANDROID_KEY_PASSWORD`. Application id and version: `app/build.gradle.kts` |
| `platforms/tauri` | any editor, `npx tauri` | Tauri's own signing settings and env variables |
| `platforms/electron` | its own npm project (`npm install` there) | electron-builder settings and env (`CSC_LINK`, `APPLE_ID`, ...) |

Never commit a key, keystore or password, and never write one into a tracked file.

- `saola:build main:ios` builds with `xcodebuild`. `--device --release` archives; a signed `.ipa` needs a team id, otherwise the archive is unsigned and the build warns.
- `saola:build main:android --release` produces APK and AAB; without a keystore both are unsigned and the build warns.
- Projects scaffolded by an older kit keep their old Gradle and plist files. To upgrade: move the old file aside, run `saola:platform:init`, then port the manual edits.

## Desktop and WebView builds (Tauri, Electron)

The app is a static build, so it has no server render:

- Page data comes from the web routes of `apiUrl`, cross-origin. `src/config/cors.rs` must allow those paths, not only `api/*`, with `credentials: false` (bearer auth). Origins: `tauri://localhost` (`http://tauri.localhost` on Windows), Electron `app://saola`.
- `__site` is per request and is not in the dist runtime. Declare the default in `sao.config.json` under `contexts.<ctx>.view.systemData.__site`, or `href()` gets `undefined` prefixes.
- A file referenced only from server data (an image URL) is not copied. List it in `dist.assets`.
- Launch the packaged app and look at it: a successful build does not prove the pages load.

The Apple folder is `platforms/apple` (one Xcode project, iOS and macOS). A target with its own `platformDir` in `sao.config.json` keeps it; projects scaffolded earlier into `platforms/ios` move their edits or set `platformDir`.

## Known limits

- `position: sticky` works on iOS/macOS with `top` only; on Android the element scrolls with the page (the build warns).
- GTK/WinUI (`desktop` engine `native`) does not compile saola-ui components yet; it fails with `UNSUPPORTED`. Use `tauri` for desktop.
- Tables: columns size to content and share the width (no `colspan`/`rowspan`); a table wider than the screen wraps inside cells, it does not scroll.
- `overflow: auto|scroll` scrolls sideways only when the content cannot wrap (`white-space: pre|nowrap`).
- Inline tags inside a paragraph keep text styles, not their box (background, padding). On Android a link inside such a paragraph still stacks as blocks.
- After editing a saola-ui component `.css`, run `cargo xtask gen` in saola-ui: browsers load the combined `saola-ui.css`.

# Writing views that compile to native apps

`saola build <app>:ios|android|macos|linux|windows` with a native engine compiles `.sao` + TS/JS + CSS into SwiftUI, Compose or GTK/WinUI code. There is no WebView on this path. Full reference (Vietnamese): `docs/NATIVE_SAO_STANDARD_2026-12-15.md` in the Saola ecosystem repository.

## Rules

1. Never edit `platforms/*/generated/`. It is rewritten on every build. Fix the compiler (`saola-compiler`), the runtime (`saola-native`) or the source `.sao`/TS/CSS.
2. Nothing may go wrong silently. If the native UI is wrong and the compiler printed no warning, that is a compiler bug: fix the compiler first.
3. Fix the compiler for standard, common web patterns (valid CSS, ordinary HTML). Change the source only for patterns that depend on the DOM or the browser.
4. A source change must not change web behaviour. Use only the hooks below, then rebuild the web target and check the same flow.

## Per-platform hooks

Prefer them in this order:

1. `data-native-*` attributes. `data-native-model="state"` on a `contenteditable` element makes it a two-way multi-line field bound to `@state state: string`; `data-placeholder` becomes its hint.
2. [Platform blocks](#platform-blocks) in the view itself, when the platforms differ in a few lines.
3. A `x.native.ts` module beside `x.ts`: native builds resolve imports of `x` to it. Same exports, signatures and data shapes. For services that use the DOM or browser-only npm packages.
4. A `x.native.sao` view beside `x.sao`: native builds use it under the same view name, route and props; the web builder skips it. For whole DOM-driven widgets (rich editors, spreadsheets, PDF viewers, 3D). Extract the widget into a small component first; never duplicate a page.
5. A `x.android.sao` view beside `x.sao`: Compose builds use it instead of both `x.sao` and `x.native.sao`; every other target ignores it. Only when the shared screen cannot reach Android. It is a second screen to maintain: keep the web and iOS one as the reference and list in a comment what the Android one lacks. A component only the replaced screen used still needs an `x.android.sao` if it cannot compile.

### Platform blocks

Needs saola-compiler 0.0.28 and `@saolabs/builder` 2.2. Six names, in any case: `web`, `ios`, `android`, `macos`, `linux`, `windows`. What names no platform is for all of them.

```sao
@only('ios', 'android')
@const columns: number = 1
@endonly

<script setup lang="ts"> … </script>              <!-- every platform -->
<script ios android setup lang="ts"> … </script>  <!-- iOS and Android only -->
<script setup="windows" lang="ts"> … </script>    <!-- the same as <script windows setup> -->

<template>
    @only('ios', 'macos') … @endonly
    @androidonly … @endandroidonly
    <web> … </web>
</template>

<style ios> … </style>
```

- A build has exactly one platform. `web` is a page in a browser, on a phone too. A packaged app is its operating system, whatever the engine: a Tauri app on Windows is `windows`, not `web`. An iPad is `ios`; Android is not `linux`.
- The parts of other platforms are removed before compiling, so two parts may declare the same name. There is no "else": write `@only` with the remaining names.
- Several `<script setup>` of one view are merged. A function the shared part calls must exist on every platform; `saola check` names the ones that lack it.
- `<script web setup>` may use the DOM.
- Never `@only` inside `<script>`: put that part in its own `<script ios setup>`.
- Close with the form that opened: `</ios>`, `@endiosonly`, `@endonly`. A mistake in any platform's part fails every build.
- A component cannot be called `Web`, `Ios`, `Android`, `Macos`, `Linux` or `Windows`: rename it with `as`. `@@only` prints the text.
- Tauri and Electron: `main:desktop` is the system that builds it. `main:mobile` is one bundle for iOS and Android, so a view that differs between them is refused; build `main:ios` and `main:android`.

## Portable authoring

The language rules and checkers are in [SaolaScript](script.md).

- Icons: one shared `<svg>` sprite of `<symbol id="i-…" viewBox>`; views use `<svg class="i"><use href="#i-…"></use></svg>`. Static inline `<svg viewBox><path d>` also works.
- Inputs: `@bind(state)` or `value="{{ x }}"` + `@input(...)`. Never read values through `document`.
- Forms: `@submit.prevent(save())` reading state bound with `@bind`. `new FormData(event.currentTarget)` in the submit handler also works on iOS, macOS and Android for fields with a `name` (compiler 0.0.18, saola-native 0.4.8), but not on the desktop engine.
- Native is a touch device: `@media (hover: none)` / `(pointer: coarse)` apply, `(hover: hover)` does not. Hide hover-only controls with `opacity: 0` on web and reveal them under `(hover: none)`, never rely on `:hover`.
- A route whose screen has no native version needs a `x.native.sao` that sends the user somewhere useful (`App.Router.replace('<route name>')` in `mounted()`), otherwise it shows the missing-screen page.
- Menus and toggles: a boolean state + `#if`. No `:hover`/`:focus-within` for anything functional; keyboard and pointer events are ignored on native.
- Classes: `@class({ active: cond })` or `class="{{ cond ? 'a' : 'b' }}"`, not concatenated class names that CSS must match.
- CSS: flex/grid layout; no `position: absolute` coordinates or `flex-wrap` for the main layout; safe areas as `max(Npx, env(safe-area-inset-*))`. Selectors match elements inside the same component.
- Script: top-level typed functions, services through `App.*`. DOM only in `<script web setup>`, in a web service with a `.native.ts` pair, or in a component with a `.native.sao` pair.

## Script that compiles on every target (measured 29/12/2026)

Measured with saola-compiler 0.0.21 on a project with a `tsconfig.json`: without that file the compiler has no module translation and accepts only the desktop subset. SwiftUI and Compose now accept the same script; the native desktop engine does not. Write for the weakest target the project ships.

| In `<script setup>` | iOS/macOS (SwiftUI), Android (Compose) | Desktop engine `native` (GTK/WinUI) |
| --- | --- | --- |
| `function` declarations, `@state` setters | yes | yes |
| `async` + `App.*` | yes | **no** `App.*`: the view fails |
| `import` of a TS/JS module | yes (translated; `x.native.ts` wins) | **no**: the view fails |
| top-level `let`/`const`, arrow function, `class` | yes | **no**: only `function` |
| `new X()`, regex, `JSON`, `crypto`, `setTimeout`, `requestAnimationFrame`, `localStorage` | yes | **no** |
| `filter`/`map`/`find` with a named function or `Boolean` | yes | **no**: pass an arrow |
| `Intl` | builds with **no warning, fails at runtime**: use `toLocaleString` | **no** |
| `Event`, `File`, `Blob`, `FileReader`, `WebSocket`, `EventSource`, observers | builds, **does nothing at runtime** (logged) | **no** |
| `App.Web.*` (the web SDK, e.g. `createClient`) | **skipped, often with no warning**: whatever it returns is undefined, so every call on it does nothing | **no** |
| `document`, `window` | builds, **does nothing at runtime** (warning) | **no** |
| npm package without a native version | builds, **throws at runtime**, sometimes with no warning | **no** |

So:

1. Keep a view script thin: `@state`, `function`s, calls to `App.*`. Keep per-view values in `@state` or in a service, not in top-level variables: that also compiles for desktop.
2. Logic that needs more lives in a TS module (works on SwiftUI and Compose). A view that must also build for desktop cannot import it yet: that is a missing compiler runtime, not something to work around by copying the logic into the view.
3. DOM work goes in `<script web setup>`, or in a web-only service with an `x.native.ts` pair that exports the same names, never in the shared script of the view. A DOM warning means a feature is silently dead on the device: fix it or record it.
4. A helper called from the template must not depend on the DOM; server rendering cannot call script functions at all (such a view is client-only).

A screen whose data and actions come from `App.Web.*` builds and draws on a phone but is inert. Get data with `@await`, `App.Http` or a TS module, and keep pure UI state (drawer, menus) in the view. `<input type="file">` is dropped on native: pick files with `App.Native.pickFile()` and `App.Http.upload` in the service's `x.native.ts` pair.

Forms: `@bind` every field the handler needs. A `<select>` with neither `@bind` nor `@change` cannot be changed (the build warns). Markdown libraries (`marked`, `dompurify`) do not run: give the module that imports them a `x.native.ts` pair. To show Markdown on iOS/macOS/Android, put `data-native-markdown` on the element wrapping `{!! md(x) !!}`, with `md` returning `x` natively; tables and LaTeX formulas are drawn from saola-native 0.4.13. A `flex: 1` + `overflow-y: auto` box scrolls there too; add `data-native-scroll="bottom"` for a chat log.

## Portable script (compiles for the desktop engine too)

Write a script this way and it needs no JS runtime: it compiles to plain Swift or Kotlin. The desktop engine accepts nothing else, and has no `App.*` either. Outside this subset iOS, macOS and Android run the script on Saola's JS runtime: `fetch`, `FormData` and `URLSearchParams` work there; on Android, streaming bodies, `signal` cancellation, files inside `FormData` (use `App.Http.upload`) and `new URL()` do not.

- No `import` of TS/JS. Call the server with `App.Http.get/post/patch/request(href('api.x'))`. The result is `{ data: <response body> }`, so an API envelope is read as `res['data']['data']`.
- In `catch (e)`: `e.message`, `e.status`, `e.errors`.
- Cookie-session backends sign in with `App.Auth.client.login/logout/refresh`. `App.Auth.signIn` needs a token endpoint.
- Array and string methods are only `filter`, `map`, `find`, `some`, `every`, `includes`, `concat`, `join`, `split` (with a non-empty literal separator), `replaceAll`, `startsWith`, `endsWith`, `trim`, `toLowerCase`, `toUpperCase`; `Math.min/max/floor/ceil/round/abs`. Append with `list = list.concat(x)` (no `push`). Slice with `App.Helper.mb_substr` or `array_slice`.
- Loops: `for…of`, `for (;;)`, `while`, `break`, `continue` (not `continue` inside `for (;;)`; no `switch` or `do…while`; no loops on the desktop engine yet).
- No timers: poll with `await App.Native.sleep(ms)` in an `async` function that calls itself, and stop when the screen's id changes.
- `await` every async function you call. A function cannot be passed as an argument.
- Markdown: `data-native-markdown` around `{!! x !!}` (iOS, macOS, Android).
- `App.Native.info()` is async: `const device = await App.Native.info();` then `device['uuid']` (a new id per call, for `operation_id`/`request_id`), `device['timezone']`, `device['today']`. `App.Native.info()['uuid']` without `await` reads a Promise and sends nothing.
- `App.Http.request(method, url, body)` covers PUT/PATCH/DELETE with a body; `App.Http.upload(url, field, name, fields)` sends a file picked with `App.Native.pickFile()`.
- A page whose server handler returns top-level keys (not `routeData`) needs a matching `@props name: Type = default` for each key it reads; only `routeData` is read nested.
- `<EmptyState>` takes `message`, not `description`; `<Tabs>`/`<TabItem label :selected @click>` switch panels; no `#else` on a component tag (use `@if/@else`).
- `@click(a(), b())` with several calls is rejected by `@include` data parsing in some positions: put the calls in one script function.
- `App.Native.sleep`, `App.Native.info`, `App.Http.upload` (client 1.19) and `App.Auth.oauth` (1.20) are declared by the client: remove your own declarations of them after upgrading. `App.Router.current()` and `App.Router.back()` run, but clients up to 1.22.1 do not declare them, so `saola check` reports them: on those versions, declare them in a `*.d.ts` under the app (`declare module '@saolabs/client' { interface RouterInterface { current(): { name: string; path: string; params: Record<string, any>; query: Record<string, any> } | null; back(): void } }`). The events service is `App.Event` (`on`, `off`, `emit`) on every platform. Up to client 1.22.1 and builder 1.19.0, `saola check` knows it as `App.Events`, which is undefined at runtime: write `App.Event`, with `// @ts-expect-error` on the line above, and remove that comment after upgrading both.
- `href`, `go`, `text` and `trans` without `App.` need releases that are not out yet (versions: [script.md](script.md#rules)). `text` cannot be passed as a value.

## Component libraries (`@use saolaui::…`)

- On a component tag: no `#foreach` together with `#if`, no `#key` without `#foreach`, no `#else`/`#elseif` after it, no `class`. Wrap it in an element, or write the condition with `#if`.
- `<Text>` takes text, `{{ }}`, `<Strong>`, `<Em>`, `<Link>` only; no plain `<a>`.
- A prop the component lacks is a build error. Add the prop to the library (spec, web, Swift, Kotlin), do not style around it.
- Native builds read only the views directory given to them: every `__component__`/`__layout__` a view uses must be inside it.
- `<button>` and `<a>` for anything clickable: desktop rejects `@click` on a `<div>` (Compose accepts it, without button semantics).

## What Compose draws from web markup

`<select>`/`<option>` (menu), `<input>`/`<textarea>` without `@bind` (through `@input`/`@change`), `<svg><use href="#id">` from a `<symbol>` of the project, and `<img src>` with a server path or URL all work. `<dialog>`, `<audio>`, `<datalist>`, `<iframe>`, `@keydown`, `@mousedown` and drag events are skipped with a build warning: read the warnings. A centered `flex-wrap` row starts at the left.

## Workflow

- `saola check` first. `npm run dev` and `saola compile` compile the web views only.
- Get the native warnings without building the app: `saola build main:ios --codegen-only 2> native.log`, and the same for **every** target the project ships (`main:android`, `main:macos`...), not only iOS. Group the warnings, fix the groups together, and rerun once.
- A compiler change ships with a unit test next to similar ones and `cargo test --lib` green. Collect the compiler fixes a set of screens needs and make them in one batch.
- Build the app once per batch, after code generation is clean, and compare every changed screen with the web page at the same width on a simulator or emulator before calling it done. See [Work in batches](delivery.md#work-in-batches).

## Platform projects: edit, sign, release

`saola platform:init` writes real projects. Saola never overwrites a project file that exists; only `generated/`, `platforms/apple/SaolaPackages/` and `platforms/apple/fonts/` are rewritten.

| Folder | Open with | Signing and keys (git-ignored; examples are committed) |
| --- | --- | --- |
| `platforms/apple` | Xcode (`<Name>.xcodeproj`; iOS and macOS) | `Signing.xcconfig`, copied from `Signing.example.xcconfig`; CI env `SAOLA_APPLE_TEAM_ID`, `SAOLA_SIGN_IDENTITY`, `SAOLA_IOS_PROVISION_PROFILE` (profile name), `SAOLA_IOS_ENTITLEMENTS`. Bundle id and version: `Config.xcconfig` |
| `platforms/android` | Android Studio (Gradle wrapper included) | `keystore.properties`, copied from `keystore.properties.example`; CI env `SAOLA_ANDROID_KEYSTORE`, `SAOLA_ANDROID_STORE_PASSWORD`, `SAOLA_ANDROID_KEY_ALIAS`, `SAOLA_ANDROID_KEY_PASSWORD`. Application id and version: `app/build.gradle.kts` |
| `platforms/tauri` | any editor, `npx tauri` | Tauri's own signing settings and env variables |
| `platforms/electron` | its own npm project (`npm install` there) | electron-builder settings and env (`CSC_LINK`, `APPLE_ID`, ...) |

The signing variables go in the project's `.env`: `saola add native`, `platform:init` and `build` add the missing `SAOLA_APPLE_TEAM_ID` and `SAOLA_ANDROID_*` lines there and in `.env.example`, with how to get each one. The person fills in the values. Never commit a key, keystore or password, never write one into a tracked file, and never put one in `.env.production` (it is committed).

- `saola build main:ios` builds with `xcodebuild`. `--device --release` archives; a signed `.ipa` needs a team id, otherwise the archive is unsigned and the build warns.
- `saola build main:android --release` produces APK and AAB; without a keystore both are unsigned and the build warns.
- Projects scaffolded by an older kit keep their old Gradle and plist files. To upgrade: move the old file aside, run `saola platform:init`, then port the manual edits.

## Desktop and WebView builds (Tauri, Electron)

The app is a static build, so it has no server render:

- Page data comes from the web routes of `apiUrl`, cross-origin. `src/config/cors.rs` must allow those paths, not only `api/*`, with `credentials: false` (bearer auth). Origins: `tauri://localhost` (`http://tauri.localhost` on Windows), Electron `app://saola`.
- `__site` is per request and is not in the dist runtime. Declare the default in `sao.config.json` under `contexts.<ctx>.view.systemData.__site`, or `href()` gets `undefined` prefixes.
- A file referenced only from server data (an image URL) is not copied. List it in `dist.assets`.
- Links to another site, and `App.Native.openUrl`, open in the person's browser. A Tauri project needs `saola-tauri` 0.2: `lib.rs` starts from `saola_tauri::browser(tauri::Builder::default())` and registers `secure_get`, `secure_set`, `secure_delete`, `open_url` and `sign_in`; `saola add native` writes this for a new app, and the `saola-tauri` README says how to change an older one. Without it `App.Auth.oauth` cannot sign anyone in.
- Linux, by hand for now: a `productName` with accents breaks the `.deb`, so give an ASCII name in `tauri.linux.conf.json`; an AppImage does not register the app's URL scheme, so Google sign-in does not come back to it. Links and sign-in were run on macOS only.
- Launch the packaged app and look at it: a successful build does not prove the pages load.

The Apple folder is `platforms/apple` (one Xcode project, iOS and macOS). A target with its own `platformDir` in `sao.config.json` keeps it; projects scaffolded earlier into `platforms/ios` move their edits or set `platformDir`.

## Known limits

- Layout CSS (`align-items`, `justify-content`, `flex-direction`, `flex-wrap`) is read from the base rule only. A value that depends on a dynamic class (`class="m {{ u ? 'me' : 'bot' }}"` with `.me .body { align-items: flex-end }`) is dropped and the build warns `… theo điều kiện`: give the variant a static class on its own element (e.g. a wrapper `<div class="user-row">` inside `#if`).

- `position: sticky` works on iOS/macOS with `top` only; on Android the element scrolls with the page (the build warns).
- GTK/WinUI (`desktop` engine `native`) does not compile saola-ui components yet; it fails with `UNSUPPORTED`. Use `tauri` for desktop.
- Tables: columns size to content and share the width (no `colspan`/`rowspan`); a table wider than the screen wraps inside cells, it does not scroll.
- `overflow: auto|scroll` scrolls sideways only when the content cannot wrap (`white-space: pre|nowrap`).
- Inline tags inside a paragraph keep text styles, not their box (background, padding). On Android a link inside such a paragraph still stacks as blocks.
- After editing a saola-ui component `.css`, run `cargo xtask gen` in saola-ui: browsers load the combined `saola-ui.css`.

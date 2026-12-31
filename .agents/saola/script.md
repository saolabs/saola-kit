# SaolaScript: script that compiles for every platform

`.sao` and its TS modules are **Saola's language using TypeScript syntax**, not web code that gets ported. Write against Saola's libraries (`App.*`, view state, components); each target, web included, compiles it. Platform differences belong in libraries.

## Check before you finish

```sh
saola check                 # syntax errors, web-only APIs and strict types (TypeScript without the DOM), file:line:column
saola check <path...>       # only these files or folders
```

`saola` comes with `cargo install saola-compiler`; the type check is the one of the `@saolabs/builder` the project pins. Do not use `npx saola`: that npm package is not Saola's. With no path it lints `resources/saola` and type-checks `resources/saola/app` and `resources/saola/_common`; it prints what it skips. It replaces running `rust-saoc lint` and `sao-check` one after the other.

- Old type errors are listed in `sao-check.baseline.json` and only warn. A new file, or a file with more errors than recorded, fails. Never raise the baseline to get a change through; lower it (`saola check --update-baseline`) after fixing files.
- `saola check --all` lists the old ones too.
- `saola check --strict-portable` turns web API warnings into errors. A line with `sao-allow-web: <reason>` is exempt from the lint.

While `npm run dev` runs, saving a `.sao` file compiles it; the `sao` lines of its output show views that fail. That is not a type check: still run `saola check`. What gets written where: [project-layout.md](project-layout.md#views-the-server-renders-works-today).

## Rules

1. **No DOM or browser globals** in shared code: `document`, `window`, `navigator`, `location`, `history`, `localStorage`, `fetch`, `querySelector`, `addEventListener`, `innerHTML`, `classList`, DOM types. This also holds for code that only runs on the web today.
2. **Declare types** for `@props`, `@state`, `@const`, function parameters and results. What is declared is checked strictly; an untyped parameter is `any`.
3. **Web-only code** goes in `<script web setup>` for one view, or in `x.web.ts`: shared code imports an interface, and each platform provides it (`x.native.ts` for native). `<script ios setup>` and `<script setup="ios,android">` are for other platforms ([rules](native.md#platform-blocks)).
4. **Server calls** go through `App.Http`, URLs through `href()`.
5. **Short names.** `href()`, `go()`, `text()` and `trans()` are built into every `.sao` script and template; do not import them there. A `.ts` file writes `import { href, go, text, trans } from '@saolabs/client'`. They are `App.Router.href/go` and `App.Helper.text/trans`, which stay valid. A name the view declares wins. In a view they can only be called: `rows.map((r) => text(r.key))`, not `rows.map(text)`. Needs saola-compiler 0.0.22, `@saolabs/client` 1.21.0, `@saolabs/builder` 1.19.0 and saola-native 0.4.14; with older ones, write the long form.

| Instead of | Write |
| --- | --- |
| `document.getElementById(...).value` | `@bind(state)` |
| `el.classList.add('open')` | a boolean `@state` and `@class` |
| `addEventListener('click', ...)` | `@click(...)` in the view |
| `localStorage` | `App.Storage` (web: see the gaps below) |
| `fetch` | `App.Http` |
| `window.location` | `App.Router` (`current()` gives `{ name, path, params, query }` from client 1.19; [declare its type](native.md#portable-script-compiles-for-the-desktop-engine-too)) |
| `setTimeout(fn, ms)` | `await App.Native.sleep(ms); fn()` |
| `console.log` | `App.Logger` (native only for now) |
| clipboard, share, open a URL | `App.Native.*` |
| `<input type="file">`, `FileReader` | `App.Native.pickFile()` / `pickImage()` → `{ ok, error, name }` |
| `FormData` to upload a file | `await App.Http.upload(url, field, name, fields)`, with the `name` the picker returned |
| opening Google sign-in yourself | `App.Auth.oauth(start, exchange, scheme)` (see [urls-and-auth.md](urls-and-auth.md#authentication)) |
| Blob download | `App.Native.writeFile()` then `share()` |
| Field errors of a failed call | `error.response.data.errors` (same shape on every platform); show them in the form with `TextField :error`, keep toasts for errors that belong to no field |

`App.Store.get(key)` takes no default: write `App.Store.get(key) ?? 0`.

Gaps on the web up to `@saolabs/client` 1.21.0, fixed in the release after it (look at the installed version first):

- `App.Storage` keeps values in memory, in the same store as `App.Store`: they are gone after a reload. On iOS and Android they last. For a setting that must survive on the web, use `StorageService.instance()` from `@saolabs/client` in the service's `x.ts`, with an `x.native.ts` that calls `App.Storage`. After the upgrade `App.Storage` is that same store: write `App.Storage` and drop the pair.
- `App.Logger` is undefined, although its type exists. Do not call it in code that runs on the web.
- `App.Event` works but its type is missing (`saola check` accepts it in the builder after 1.19.0), and so are the types of `App.Router.current()` and `back()`: see [native.md](native.md#portable-script-compiles-for-the-desktop-engine-too).

No shared service yet for: streamed responses, element focus/scroll, screen size (dialogs: use the saola-ui `Modal`). Until then that code stays in a `x.web.ts` / `.native.ts` pair, and the feature is web-only or written per platform. Do not work around it inside a view.

## Data types

`number` (a double; loop counters that only step by whole numbers become integers on native, with the same results), `string`, `boolean`, objects / interfaces / arrays / `Record` / unions (dynamic values). Do not use `Date`, `Map`, `Set`, `RegExp`, `Function`, `bigint`, `symbol`: keep ISO strings, plain objects, arrays.

## What each target compiles today

The checkers enforce the portable rules; the native compilers still support less than the language. SwiftUI and Compose translate full scripts and imported TS modules; the native desktop engine accepts only a subset. Both lists are in [native.md](native.md#script-that-compiles-on-every-target-measured-29122026). Compile every target you ship before calling work done:

```sh
saola build main:ios --codegen-only       # Swift only, no app; read the warnings
saola build main:android --codegen-only   # Kotlin only
```

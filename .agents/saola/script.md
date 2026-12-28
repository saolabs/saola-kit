# SaolaScript: script that compiles for every platform

`.sao` and its TS modules are **Saola's language using TypeScript syntax**, not web code that gets ported. Write against Saola's libraries (`App.*`, view state, components); each target, web included, compiles it. Platform differences belong in libraries.

## Check before you finish

```sh
saola check                 # syntax errors, web-only APIs and strict types (TypeScript without the DOM), file:line:column
saola check <path...>       # only these files or folders
```

`saola` ships with `@saolabs/builder` (1.17 or newer): run `./node_modules/.bin/saola check`, or install it once for the terminal with `npm install -g @saolabs/builder` (it then runs the version the project pins). Do not use `npx saola`: that npm package is not Saola's. With no path it lints `resources/saola` and type-checks `resources/saola/app` and `resources/saola/_app`; it prints what it skips. It replaces running `rust-saoc lint` and `sao-check` one after the other.

- Old type errors are listed in `sao-check.baseline.json` and only warn. A new file, or a file with more errors than recorded, fails. Never raise the baseline to get a change through; lower it (`saola check --update-baseline`) after fixing files.
- `saola check --all` lists the old ones too.
- `saola check --strict-portable` turns web API warnings into errors. A line with `sao-allow-web: <reason>` is exempt from the lint.

While `npm run dev` runs, saving a `.sao` file compiles it; the `sao` lines of its output show views that fail. That is not a type check: still run `saola check`. What gets written where: [project-layout.md](project-layout.md#views-the-server-renders-works-today).

## Rules

1. **No DOM or browser globals** in shared code: `document`, `window`, `navigator`, `location`, `history`, `localStorage`, `fetch`, `querySelector`, `addEventListener`, `innerHTML`, `classList`, DOM types. This also holds for code that only runs on the web today.
2. **Declare types** for `@props`, `@state`, `@const`, function parameters and results. What is declared is checked strictly; an untyped parameter is `any`.
3. **Web-only code** goes in `x.web.ts`. Shared code imports an interface, and each platform provides it (`x.native.ts` for native).
4. **Server calls** go through `App.Http`, URLs through `href()` / `App.Router.href()`.

| Instead of | Write |
| --- | --- |
| `document.getElementById(...).value` | `@bind(state)` |
| `el.classList.add('open')` | a boolean `@state` and `@class` |
| `addEventListener('click', ...)` | `@click(...)` in the view |
| `localStorage` | `App.Storage` |
| `fetch` | `App.Http` |
| `window.location` | `App.Router` (`current()` gives `{ name, path, params, query }`; client > 1.18.0) |
| `setTimeout(fn, ms)` | `await App.Native.sleep(ms); fn()` |
| `console.log` | `App.Logger` |
| clipboard, share, open a URL | `App.Native.*` |
| `<input type="file">`, `FileReader` | `App.Native.pickFile()` / `pickImage()` → `{ ok, error, name }` |
| `FormData` tải tệp | `await App.Http.upload(url, field, name, fields)` |
| Blob download | `App.Native.writeFile()` then `share()` |
| Field errors of a failed call | `error.response.data.errors` (same shape on every platform); show them in the form with `TextField :error`, keep toasts for errors that belong to no field |

No shared service yet for: uploading a file, streamed responses, element focus/scroll, screen size (dialogs: use the saola-ui `Modal`). Until then that code stays in a `x.web.ts` / `.native.ts` pair, and the feature is web-only or written per platform. Do not work around it inside a view.

## Data types

`number` (a double; loop counters that only step by whole numbers become integers on native, with the same results), `string`, `boolean`, objects / interfaces / arrays / `Record` / unions (dynamic values). Do not use `Date`, `Map`, `Set`, `RegExp`, `Function`, `bigint`, `symbol`: keep ISO strings, plain objects, arrays.

## What each target compiles today

The checkers enforce the portable rules; the native compilers still support less than the language. The desktop engine accepts only the subset in [native.md](native.md#portable-script-compiles-for-the-desktop-engine-too); Android (Compose) also translates imported TS modules and fuller scripts, with the limits listed in [native.md](native.md#portable-script-compiles-for-the-desktop-engine-too). Compile every target you ship before calling work done:

```sh
rust-saoc native-build <views> --out=<dir> --emit=swiftui   # and --emit=compose
```

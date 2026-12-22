# SaolaScript: script that compiles for every platform

`.sao` and its TS modules are **Saola's language using TypeScript syntax**, not web code that gets ported. Write against Saola's libraries (`App.*`, view state, components); each target, web included, compiles it. Platform differences belong in libraries.

## Check before you finish

```sh
rust-saoc lint resources/saola        # fast: syntax errors and web-only APIs, file:line:column
sao-check                             # strict types (TypeScript without the DOM), file:line:column
```

`sao-check` ships with `@saolabs/builder`. With no arguments it checks `resources/saola/app` and `resources/saola/_app`.

- Old violations are listed in `sao-check.baseline.json` and only warn. A new file, or a file with more errors than recorded, fails. Never raise the baseline to get a change through; lower it (`sao-check --update-baseline`) after fixing files.
- `sao-check --all` lists the old ones too.
- `rust-saoc lint --strict-portable` turns web API warnings into errors. A line with `sao-allow-web: <reason>` is exempt from the lint.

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

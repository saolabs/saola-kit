# Pages, contexts, and presentation modes

Declare the context composition in `src/app.rs` and register named routes inside each owning module. With the `page` feature, associate a page route with its view using `.page("<view key>")` and return `SaolaPage` from its handler.

## Canonical context folder structure

Every context under `resources/saola/{context}/` follows one canonical directory contract:

- **Shared context resources** (`app/`, `assets/`, `views/` for direct views):
  - `app/`: scripts — helpers, services, providers, optional `bootstrap.ts`
  - `assets/`: `css/app.css`, `js/`, `images/`, `fonts/` (NO loose `.css` files outside `assets/` and NO manual CSS-copy hacks in `sao.config.json`)
  - `views/`: `.sao` files grouped under `components/`, `layouts/`, `modules/`, `pages/`
- **With themes** (`themes/{theme}/`): each theme keeps the exact same sub-structure (`app/`, `assets/`, `views/`). Shared context logic stays in `{context}/app/` and `{context}/assets/`.

## Translations live in the project's `lang/`

UI translations belong to the project, in the root `lang/` directory: `lang/{locale}/{context}.json`, whose file stem is the top-level key (`lang/vi/web.json` with `{"nav":{"home":"…"}}` is `text('web.nav.home')`). Each context's client gets only its own `{context}.*` branch.

- `SaolaServiceProvider` reads `<project>/lang` by default; do not write an app-side store for it. `with_language_store` is only for another source (database, memory).
- Never put shared keys such as `site.*` at the top level: every key sits under a context.
- `lang/{locale}.json` belongs to the framework (English text to its translation, for `lang::get!` and its mail views). A nested catalog there stops the application at startup.
- Theme translations installed from the admin (`lang/themes/{context}/{slug}/`) are not supported in the Rust kit yet.

## Three presentation modes & how to choose

Saola always supports all three presentation modes. Pick the mode per context based on the product requirement:

| Mode | Layout under `resources/saola/{context}/` | Selected by | Choose when… |
|---|---|---|---|
| **Direct views** (`standalone`) | `app/`, `assets/css/app.css`, `views/{components,layouts,modules}` | Folder layout / `mode: "standalone"` | **Mobile** (`mobile`, `ios`, `android`), **Desktop** (`app`, `desktop`), **Admin** panels, internal tools, or single-design web apps |
| **System theme** (`theme`) | `app/`, `assets/`, `themes/{theme}/{app,assets,views,lang}` | Config/env (`theme` + `SAOLA_<CTX>_THEME`) | Public site (`web`) or storefront shipping 2+ built-in skins switched at deploy/build time |
| **Admin-managed theme** (`admin-theme` / `package`) | `{context}/{app,assets}` + `themes/{theme}/theme.manifest.json` | Runtime setting stored in DB / Admin panel | Multi-tenant, CMS, white-label, or plugin-theme systems where admins install or switch themes at runtime |

### Rules for agents

1. **Default mobile and desktop to Direct views (`standalone`)** unless the user explicitly asks for switchable themes on mobile/desktop.
2. **Never place a loose CSS file at `{context}/foo.css` or `{context}/themes/default/foo.css`.** Always put it in `assets/css/app.css`; `saola dist` and `saola build` discover `{context}/assets/css/app.css` and `{context}/themes/{theme}/assets/css/app.css` automatically without manual `dist.assets` or `dist.styles` entries.
3. **Use relative view variables inside `.sao` (`@extends(__layout__ + 'base')`, `@use(__component__ + 'card' as Card)`)** and shared client helpers under `resources/saola/_common/` (`@common/…`).
4. Keep auth/guest middleware aligned on server routes and client guards, handle loading/empty/error states with `@await`, and source UI copy from locale catalogs.

### Declarations in `.sao` (Rust projects)

- Load child views with `@use(path as Name)`; import JS/TS modules at the top of the file with `@import({ a } from '…')` / `@import(type { T } from '…')`, never with a plain `import` inside `<script setup>`. The old `@import(path as Name)` and `@importView` still work but are deprecated.
- Parentheses are optional for top-level declarations outside `<script>`/`<template>`: `@state n: number = 0`, `@vars { rows: any[] = [] }`, `@props { name: string = 'x' }`, `@use path as Name`, `@const [a, b] = useState(0), c = 1;`. `@var` is an alias of `@vars`. `@extends __layout__ + 'app'` also works without parentheses inside `<template>`.
- Order declarations as: `@use`, then `@import`, then inputs (`@props`), `@state`/`@computed`, `@const`/`@let`/`@asset`, and only then the view-level directives (`@await`, `@useAuth`, `@cache`). Use `name: Type = value`; avoid `any`. Declare a view's inputs with `@props` on every view, components above all; `@vars` compiles to the same output and stays only in older views (switch it to `@props` when you edit one). Every declaration (`@import`, `@use`, `@props`, `@state`/`@computed`, `@const`/`@let`, `@asset`) goes at the top of the file, outside `<script>`; `<script setup>` holds only functions and lifecycle hooks, called from events or lifecycle, never while rendering the template (SSR refuses). Type all declarations when any is typed. Older views that declare inside the script still compile; when you edit one, move the whole block to the top.
- Do not write `@viewtype`: the role is inferred (a view extended by another is a layout, one rendered by a handler is a page, one included by another view is a component) and the directive changes no output. Old views that carry it still compile; drop it when editing them.

Full standard: `docs/SAO_DECLARATION_STANDARD_2026-12-11.md` in the saola-ecosystem repo.

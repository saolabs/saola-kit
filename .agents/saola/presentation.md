# Pages, contexts, and presentation modes

Declare the context composition in `src/app.rs` and register named routes inside each owning module. With the `page` feature, associate a page route with its view using `.page("<view key>")` and return `SaolaPage` from its handler.

## Canonical context folder structure

Every context under `resources/saola/{context}/` follows one canonical directory contract:

- **Shared context resources** (`app/`, `assets/`, `views/` for direct views):
  - `app/`: scripts — helpers, services, providers, optional `bootstrap.ts`
  - `assets/`: `css/app.css`, `js/`, `images/`, `fonts/` (NO loose `.css` files outside `assets/` and NO manual CSS-copy hacks in `sao.config.json`)
  - `views/`: `.sao` files grouped under `components/`, `layouts/`, `modules/`, `pages/`
  - `lang/`: optional context translations
- **With themes** (`themes/{theme}/`): each theme keeps the exact same sub-structure (`app/`, `assets/`, `views/`, optional `lang/`). Shared context logic stays in `{context}/app/` and `{context}/assets/`.

## Three presentation modes & how to choose

Saola always supports all three presentation modes. Pick the mode per context based on the product requirement:

| Mode | Layout under `resources/saola/{context}/` | Selected by | Choose when… |
|---|---|---|---|
| **Direct views** (`standalone`) | `app/`, `assets/css/app.css`, `views/{components,layouts,modules}` | Folder layout / `mode: "standalone"` | **Mobile** (`mobile`, `ios`, `android`), **Desktop** (`app`, `desktop`), **Admin** panels, internal tools, or single-design web apps |
| **System theme** (`theme`) | `app/`, `assets/`, `themes/{theme}/{app,assets,views,lang}` | Config/env (`theme` + `SAOLA_<CTX>_THEME`) | Public site (`web`) or storefront shipping 2+ built-in skins switched at deploy/build time |
| **Admin-managed theme** (`admin-theme` / `package`) | `{context}/{app,assets}` + `themes/{theme}/theme.manifest.json` | Runtime setting stored in DB / Admin panel | Multi-tenant, CMS, white-label, or plugin-theme systems where admins install or switch themes at runtime |

### Rules for agents

1. **Default mobile and desktop to Direct views (`standalone`)** unless the user explicitly asks for switchable themes on mobile/desktop.
2. **Never place a loose CSS file at `{context}/foo.css` or `{context}/themes/default/foo.css`.** Always put it in `assets/css/app.css`; `sao-dist` discovers `{context}/assets/css/app.css` and `{context}/themes/{theme}/assets/css/app.css` automatically without manual `dist.assets` or `dist.styles` entries.
3. **Use relative view variables inside `.sao` (`@extends(__layout__ + 'base')`, `@import(__component__ + 'card')`)** and shared client helpers under `resources/saola/_app/`.
4. Keep auth/guest middleware aligned on server routes and client guards, handle loading/empty/error states with `@await`, and source UI copy from locale catalogs.

# Planning a Saola application

Use this before building or substantially changing an application, and when the user runs `/saola-plan`. Do not write application code or install libraries until the user has approved the design document this guide produces. The document is the contract: the user and every later agent read it, compare against it and change it deliberately.

## 0. Survey (silently)

Read `AGENTS.md`, `Cargo.toml`, `package.json`, `docs/`, `src/modules/`, `resources/saola/` and any `docs/DESIGN_*.md`. If a design document exists, update it (see step 5) instead of starting over. Note what is already installed: `cargo add`/`npm install` state decides which `saola add` targets are still needed.

## 1. Interview

Ask in rounds of at most four questions, one theme per round, each with a proposed default so the user can answer in a word. Use the structured-question tool when the client has one. Settle every theme, or record it as an open question with an owner. Never invent a product rule (who may approve, how long data is kept, what a plan costs): ask, or list it under Open questions.

1. **Name, purpose and users.** First the name: ask what the application is called. If there is none, or the user is unsure, follow [naming.md](naming.md) (the `saola-name` skill) before going on; the name fixes the design file's slug and the app identifier. Then the problem, the actors and their roles, the outcome that means it worked, expected size (users, records, traffic).
2. **Surfaces, presentation mode, and delivery.** Which contexts exist (`web`, `app`, `mobile`, `admin`, `api`). For each context, decide whether it uses **Direct views (`standalone`)** (default for mobile/desktop/admin), **System themes (`theme`)**, or **Admin-managed themes (`admin-theme`)** (see [presentation.md](presentation.md)). Decide engines (`ssr`, `spa`, `tauri`, `electron`, `swiftui`, `compose`), offline needs, and languages.
3. **Domain and data.** Entities and their relations, who owns each record, tenancy, lifecycle states and legal transitions, volumes, retention and deletion, files and media.
4. **Behaviour.** The three to seven main flows end to end, permissions per action, notifications and mail, background jobs, integrations (payment, AI, third-party APIs).
5. **Authentication.** Who signs in and how. Server-rendered pages use a cookie session; static, desktop and mobile builds use a short access token with a rotating refresh token. Social login, roles, device sessions.
6. **Quality.** Security and privacy duties, performance targets, accessibility, translated URL slugs per language, hosting and deployment.

## 2. Read back

Summarise in about ten lines, list the assumptions you made, and get an explicit yes before writing the document.

## 3. Write the design

Create `docs/DESIGN_<slug>_<YYYY-MM-DD>.md` (the slug is the chosen name) from [design-template.md](design-template.md). Fill every section; write "not applicable" rather than deleting one. Follow the platform conventions in the other guides:

- Ids are uuid everywhere; order by `created_at`. One migration file per domain (`create_<domain>_tables`).
- Code is organised by domain: `src/modules/<domain>/` with handlers (parse, authorise, respond) over services (invariants, transactions) over models. Expose explicit DTO projections, never models, to clients.
- Every route outside `api` has a name that carries its context (`web.todos`, `admin.users.edit`). Views link only through `href('<route name>', params)`. Read [urls-and-auth.md](urls-and-auth.md).
- Context sources follow [presentation.md](presentation.md): `resources/saola/<context>/{app,assets,views}` for direct views, or `themes/<theme>/{app,assets,views,lang}` when themed; client code shared by every context in `resources/saola/_common/`, imported as `@common/…` (`@app/…` is the context `app`). Never place loose `.css` files outside `assets/`.
- Server-side authority: ownership, permissions and invariants are checked on the server for every mutation; the client check is a convenience.

## 4. Decide the libraries

Map the delivery targets to what to install, and write the commands into the document's "Delivery and libraries" section:

| Need | Install |
|---|---|
| Pages in a browser, SSR or static SPA | `saola add web` (saola-kit `page`, `rust-saoc`, `@saolabs/client`, `@saolabs/builder` with the `saola` command, Vite) |
| Desktop app in Electron | `saola add electron` (includes web; creates `platforms/electron`) |
| Desktop app in Tauri | `saola add native` (includes web; creates `platforms/tauri` and adds `saola-tauri`) |
| iOS or Android app in Tauri (WebView) | `saola add ios` / `android` (include native; iOS needs Xcode, Android needs JDK, SDK and NDK) |
| Native SwiftUI or Compose app, no WebView | `saola config:init --preset native`, or `saola app:target main ios --engine swiftui` for one target; then `saola add native` / `ios` / `android` creates the platform project. Read [native.md](native.md) first |
| Token API or app login | saola-kit feature `tokens` |
| Roles and permissions | saola-kit feature `permission` |
| Outgoing mail | saola-kit feature `smtp` |
| Database | the matching `database-postgres`, `database-mysql` or `database-sqlite` feature |

`saola add` with no argument lists the targets; `--dry-run` shows the commands first. On a new project, where `@saolabs/builder` is not installed yet, run the same commands as `cargo run -- saola:add …`. Ask before adding a library the design does not need. Where each platform's files live (`src/`, `resources/saola/`, `platforms/`, `build/`) is in [project-layout.md](project-layout.md); record the platforms and the bundle id in the design before running the command.

After choosing contexts and apps, scaffold `sao.config.json` via CLI (`saola config:init --preset default|unified|split-mobile|per-platform|multi-app|native`, plus `saola context:add` / `saola app:add` / `saola app:target`) and verify with `saola config:show` (see [multi-platform-config.md](multi-platform-config.md)). Both `desktop` and `mobile` default to Tauri and default to context `app`.

## 5. Hand off and keep it true

After the user approves the document, propose milestones in order, install what milestone one needs, then implement it following [delivery.md](delivery.md), a milestone or a complete feature as one batch: written whole, then built and tested once. The document stays the source of truth: when the user changes a decision or you discover a constraint, edit the document first, add a line to its Decision log (date, decision, reason), then change the code. Before finishing a milestone, compare the result with the document and update either one so they agree.

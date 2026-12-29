# Building a Saola application

Use these conventions when creating or extending a Laravel for Rust application with Saola Kit. Start with the project's AGENTS.md, Cargo.toml, Cargo.lock and existing modules. Use the Laravel for Rust guides installed in the project for framework APIs and the source of the resolved saola-kit release for feature-specific contracts. Follow the application's documented product rules.

1. Read [Domains and contexts](architecture.md) before adding a feature or deciding which component owns data.
2. Read [Pages and clients](presentation.md) when adding routes, views, themes, a desktop client or translations.
3. Read [Delivering a feature](delivery.md) when changing a workflow, permissions, storage or jobs. Its section [Work in batches](delivery.md#work-in-batches) applies to every task that touches Rust: write a whole feature or all the fixes first, then build and test once.
4. Read [URLs, route names and authentication](urls-and-auth.md) before writing any link, form, navigation, API call, route or login flow. These rules are mandatory.
5. Read [Planning an application](planning.md) before building or redesigning one: it interviews the user, records the design in `docs/DESIGN_*.md` from [design-template.md](design-template.md) and decides which libraries to install (`cargo run -- saola:add web|electron|native|ios|android`).
6. Read [Choosing an application name](naming.md) when the application has no name or the user doubts it: candidates, registry and domain checks, and the app identifier.
7. Read [Project layout for web, desktop and mobile](project-layout.md) before creating a file or folder, adding a platform, or deciding where UI code belongs: `src/` (server), `resources/saola/` (what you write), `platforms/` (per-platform projects), `build/` (generated, never edited), and what `npm run dev` compiles when you save a `.sao` file.
8. Read [Multi-platform and multi-app configuration](multi-platform-config.md) when mapping `web`, `desktop`, `mobile`, `ios`, `android`, or multiple apps (`user`, `admin`) to contexts in `sao.config.json`: scaffold via CLI (`saola:config:init`, `saola:context:add`, `saola:app:add`, `saola:app:target` or `sao-config`) and verify with `saola:config:show`.
9. Read [Writing views that compile to native apps](native.md) before writing or fixing a view, script or stylesheet that ships to a native iOS, Android, macOS, Linux or Windows target, and before touching anything under `platforms/*/generated/`.
10. Read [SaolaScript](script.md) before writing any view script or imported TS module: it must compile for every platform (no DOM, typed declarations, `App.*`), checked by `saola check`.
11. Read [Building UI with saola-ui](ui.md) before building or changing a screen: which component to use and where its props are listed.

A product brief supplies actors, outcomes and constraints. The conventions below supply the default implementation structure. Record unresolved product decisions when they change who may perform an action, what gets stored or what users will experience.

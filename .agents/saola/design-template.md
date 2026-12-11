# Design: <name>

Status: draft | approved on <date> | revised <date>
Owner: <who decides open questions>

## 0. Name and identifiers
| Field | Value |
|---|---|
| Display name | |
| Slug | |
| App identifier | reverse domain, permanent once released |
| Domain | |
| Repository | |

## 1. Summary
What it is, for whom, the outcome that means it worked, expected size.

## 2. Actors and permissions
| Actor | Can | Cannot |
|---|---|---|

## 3. Delivery and libraries
Targets (web SSR, static SPA, Electron, Tauri desktop/mobile, SwiftUI/Compose; where each lives per [project-layout.md](project-layout.md)) and the CLI commands to scaffold & install them (`cargo run -- saola:config:init`, `saola:app:add`, `saola:add …`, saola-kit features, database).

| App | Bundle identifier | Web context (mode) | Desktop context & engine | Mobile context & engine | Guard |
|---|---|---|---|---|---|
| `main` | `com.example.app` | `web` (`ssr`, `standalone`/`theme`) | `app` (`standalone`, `tauri`) | `app` (`standalone`, `tauri`) | `web` |

## 4. Architecture
Contexts and what each serves. One subsection per domain module (`src/modules/<domain>/`): responsibility, the services it owns, what it exposes to others.

## 5. Data model
Per table: columns with types, uuid primary key, foreign keys, unique constraints, indexes, soft delete or retention. Relations in one sentence each. Migrations: one file per domain.

## 6. Workflows and states
Per main flow: steps, who acts, states and legal transitions, what is retried or cancelled, what runs in a queue.

## 7. Routes and APIs
Route name, method, path, context, auth, request, response. Names carry the context (`web.todos.index`). `api` routes a view calls are named too.

## 8. Pages and client
Per page: route name, view key, data (`@await`), loading/empty/error states, links through `href()`. Theme and shared client code.

## 9. Authentication
Cookie session for server-rendered pages; access + refresh token for static/desktop/mobile. Roles, device sessions, social login, logout everywhere.

## 10. Languages and URLs
Locales, default and fallback, translated slugs, how a language switch keeps the page.

## 11. Jobs and integrations
Queues, schedules, mail, payment, AI and third-party calls with failure and retry rules.

## 12. Security and privacy
Data classes, who sees what, encryption, retention and deletion, audit log, rate limits.

## 13. Folder layout
The tree of `src/modules`, `resources/saola`, `database/migrations`, `docs`, and platform projects (`platforms/tauri`, `platforms/electron`).

## 14. Milestones
Ordered, each shippable: scope, libraries needed, how to verify.

## 15. Open questions
| Question | Owner | Needed by |
|---|---|---|

## 16. Decision log
| Date | Decision | Reason |
|---|---|---|

## 17. Verification
HTTP-level tests for permitted and forbidden actors, state transitions, full load and SPA navigation, translated output, the build commands that must pass.

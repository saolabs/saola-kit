---
name: saola-config
description: Use when configuring, adding, or splitting contexts, presentation modes (standalone direct views vs system theme vs admin-managed themes), desktop/mobile targets, or multiple apps (user and admin) in sao.config.json. Scaffolds via saola:config:* / sao-config CLI commands and verifies the resolved build layout.
---

Read `.agents/saola/presentation.md` and `.agents/saola/multi-platform-config.md` first. Choose the right context mode (`standalone` direct views by default for `mobile`/`app`/`admin`; `theme` for local multi-skin sites; `admin-theme` when admins switch themes at runtime), scaffold `sao.config.json` and folders via CLI (`cargo run -- saola:config:init`, `saola:context:add --mode ... --mkdir`, `saola:app:add`, `saola:app:target`, or `npx sao-config ...`), keep all CSS in `assets/css/app.css` (auto-discovered by `sao-dist`), and always verify with `cargo run -- saola:config:show`.

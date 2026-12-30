---
name: saola-config
description: Use when configuring, adding, or splitting contexts, presentation modes (standalone direct views vs system theme vs admin-managed themes), desktop/mobile targets, or multiple apps (user and admin) in sao.config.json. Scaffolds with the `saola` command (config:init, context:add, app:add, app:target) and verifies the resolved build layout.
---

Read `.agents/saola/presentation.md` and `.agents/saola/multi-platform-config.md` first. Choose the right context mode (`standalone` direct views by default for `mobile`/`app`/`admin`; `theme` for local multi-skin sites; `admin-theme` when admins switch themes at runtime), scaffold `sao.config.json` and folders via CLI (`saola config:init`, `saola context:add --mode ... --mkdir`, `saola app:add`, `saola app:target`), keep all CSS in `assets/css/app.css` (the builds discover it), and always verify with `saola config:show`. Write the colon: `saola config init` with a space is another tool that leaves out what a Rust app needs. While `@saolabs/builder` is not installed, the same commands are `cargo run -- saola:config:init` and so on. If `.agents/saola/` is missing, run `saola agents` first.

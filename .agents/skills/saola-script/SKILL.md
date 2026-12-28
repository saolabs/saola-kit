---
name: saola-script
description: Use before writing or reviewing any script in a .sao view or a TS module that views import, and when `saola check` (rust-saoc lint, sao-check) reports errors. Enforces SaolaScript - TypeScript syntax, typed declarations, no DOM, App.* services - so the same code compiles for every platform.
---

Read `.agents/saola/script.md` and follow it. Run `saola check` (`./node_modules/.bin/saola check`) on what you changed, fix every new error at its file:line:column, and never raise `sao-check.baseline.json` to pass. `npm run dev` compiles `.sao` files on save, but it does not check types. If `.agents/saola/` is missing, run `cargo run -- saola:agents` first.

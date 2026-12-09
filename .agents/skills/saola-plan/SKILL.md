---
name: saola-plan
description: Use when the user wants to start, extend or redesign a Saola application, or runs /saola-plan. Interviews them until the idea and requirements are clear, writes the design (data, modules, pages, auth, delivery targets) to docs/DESIGN_*.md, and decides which Saola libraries to install with saola:add.
---

Read `.agents/saola/planning.md` and follow it: survey the project, settle the application's name (run `saola-name` when there is none), interview in rounds, read the requirements back, write `docs/DESIGN_<slug>_<date>.md` from `.agents/saola/design-template.md`, decide the libraries (`cargo run -- saola:add web|electron|native|ios|android`), and only after the user approves start building. Keep the document true as decisions change.

If `.agents/saola/` is missing, run `cargo run -- saola:agents` first.

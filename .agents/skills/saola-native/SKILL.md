---
name: saola-native
description: Use before writing or fixing a view, script or stylesheet that ships to iOS, Android, macOS, Linux or Windows, before editing anything under platforms/, and for app signing or release.
---

Read `.agents/saola/native.md` and follow it. Before writing a `<script setup>` or importing a module, check the table "Script that compiles on every target" against the targets this project ships, and run `saola build <app>:<target> --codegen-only` for each of them before calling the work done. Never edit `platforms/*/generated/`. If `.agents/saola/` is missing, run `saola agents` first.

---
name: saola-name
description: Use when the user has an application idea but no name yet, is unsure about a name, or asks for name suggestions, a brand, a domain or an app identifier. Also runs from /saola-plan when the application is unnamed. Proposes candidates, checks them against the registries and domains, and records the chosen name and its derived identifiers.
---

Read `.agents/saola/naming.md` and follow it: brief the user, propose a spread of candidates, screen them, check availability with real commands before claiming anything, shortlist three to five with a recommendation, and record the decision (name, slug, app identifier, domain, repository) in the design document. A name is the user's choice; never settle it for them.

If `.agents/saola/` is missing, run `cargo run -- saola:agents` first.

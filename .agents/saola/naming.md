# Choosing an application name

Use this when the application has no name yet, when the user doubts the one they have, and from [planning.md](planning.md) before the design document is written. The name decides the document's file name, the package and crate names, the app identifier of a desktop or mobile build and the domain, so settle it before the first release. Never decide it for the user: propose, check, recommend, let them choose.

## 1. Brief (one round, at most four questions, each with a default)

- What it does, in one sentence, and for whom.
- Tone: serious, friendly, playful, technical, premium.
- Language and market: which languages the name must work in (a Vietnamese name should survive without diacritics in a URL and in speech; one for several markets must not mean something bad in any of them).
- Constraints: names they already like or hate, a company or product family it must sit beside, a domain extension they want (`.com`, `.vn`, `.app`, `.ai`), whether the name may be descriptive.

If two answers pull against each other (for example "keep a Vietnamese flavour" and "no constraints"), do not guess silently: treat the narrower one as a preference, say so in one line ("Vietnamese flavour is a preference, not a requirement") and let the user correct it. Offer candidates that satisfy the preference first, then a few that ignore it.

## 2. Candidates

Offer 12 names in four families, three each, each with a one-line reason:

- **Descriptive**: says what it does (`todo-board`). Easy to explain, hard to own.
- **Compound**: two plain words joined (`pinwheel`, `nhatro`). Memorable, usually available as a slug.
- **Metaphor**: an image the product evokes (a bird, a tool, a place).
- **Invented**: a short coined word. Most likely to be free; needs a tagline.

Stay under ten letters where you can. Avoid a trademark of a known product, and avoid names that differ from a famous one by one letter.

## 3. Screen before checking

Drop a name when it is hard to say aloud or spell after hearing it once, reads as something unintended (check the words it contains in the user's languages), collides with a famous brand, or needs a character that cannot be a URL, crate or package name.

## 4. Check availability with real commands

Run the checks; do not say "probably free". For the slug `<slug>` (lowercase, letters, digits, hyphens):

```bash
cargo search <slug> --limit 3        # crates.io
npm view <slug> name                 # npm: an error means the name is free
dig +short NS <slug>.com             # empty usually means unregistered; repeat per extension
gh repo view <owner>/<slug>          # the user's GitHub account or organisation
```

Also run a web search for the name plus the product category to see who already uses it. Report each result as free, taken or unclear, with how you know. Read the results with their limits in mind:

- A user or organisation name taken on GitHub does not block a repository of that name inside the user's own account or organisation; report it as a note, not as "taken".
- A domain with name servers is registered, but may only be parked; no name servers is a strong hint, not proof. Say which you saw.
- A free domain or package is not legal clearance: tell the user a trademark search is theirs to do before launch.

## 5. Shortlist and record

Give three to five names that passed, one line each (meaning, checks, risk) and say which you would pick and why. When the user chooses, write into the design document's "Name and identifiers" section:

| Field | Example |
|---|---|
| Display name | Pinwheel |
| Slug | `pinwheel` (folder, crate/package, design file) |
| App identifier | `vn.example.pinwheel` (reverse domain you own) |
| Domain | `pinwheel.vn` |
| Repository | `github.com/<owner>/pinwheel` |

The app identifier is permanent in practice. Tauri uses it as the OS keychain service for login tokens (`saola-native`) and the OS keys app data and updates by it (Electron `appId` likewise), so changing it after release signs every user out and breaks updates. Ask which domain the user owns before proposing one; if none, use `com.<slug>.app`-style as a placeholder and put "register a domain" under Open questions.

Rename a project that already exists only when the user asks, and list what changes (folder, `Cargo.toml`/`package.json` names, identifier, docs) before editing.

# Building UI with saola-ui

Use saola-ui before writing a control by hand: it is the only UI that renders the same on web, SwiftUI and Compose.

## Find the component

1. Run `saola build web` once, then read `storage/saola/ui-libraries.json`: the `root` of `saolaui` is the installed library.
2. Read `{root}/COMPONENTS.md` for every component with its props, events and slots. Do not guess a prop name.

| Need | Use |
|---|---|
| App shell for every width | `Theme` + one `Scaffold` per context (`topBar`/`bottomBar` under 900px, `header`/`rail` above) |
| Switch views on one page | `Tabs` + `TabItem`; a compact 2–4 way toggle is `Segment` + `SegmentItem` |
| Nothing to show yet | `EmptyState` with the call to action inside |
| A message that stays on the page | `Banner`; a message that goes away is `Toast`; a question before acting is `Alert` |
| Key figures on a dashboard | `Stat` |
| Long lists | `ListItem`, `Pagination` |
| Choosing a date or time | `DatePicker` (`mode`) |
| Language picker | `Menu caret` + `MenuItem href selected`, never a row of buttons or flags |

## Rules

- Import at the top: `@use saolaui::{ Button, Tabs, TabItem }`.
- Events reach the parent with `@name(...)`; the component holds no business state: `<Pagination :page="page" :pages="pages" @change(setPage($event)) />`.
- Pass text from the language files (`text('web.x.y')`), including labels that have a default such as `previousLabel`.
- Color and typography come from `Theme` (`seed`, `mode`, `surface`) and `--sui-*` variables; do not hard-code colors over a component.
- The project's own background colors go in the `colors` prop of `Theme`, the same on web, iOS, macOS and Android: `:colors="{ surface: '#ffffff', sidebar: '#f7f9fc', rail: '#f1f4f9', dark: { sidebar: '#0f172a' } }"`. `surface` is the page, `sidebar` the side column and drawer of `Scaffold`, `rail` the `NavRail`; hex only, and a key left out keeps the default. Write the object in the tag, so that `saola check` reports a misspelled key. Do not change the palette in saola-ui for one project.
- When several screens use `Theme`, wrap it once in a component of the project (`<Theme seed="…" :colors="{ … }">@children</Theme>`), so the colors have one place. Needs saola-ui 0.3.17 and saola-compiler 0.0.26.
- A missing capability is added to saola-ui (all four targets), not patched in the project.
- Not in saola-ui: data tables (write `<table>`, native renders it), file picking and tooltips.

## Check

Build the web and one native target, then look at both at the same width. See [native.md](native.md).

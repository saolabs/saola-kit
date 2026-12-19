# Building UI with saola-ui

Use saola-ui before writing a control by hand: it is the only UI that renders the same on web, SwiftUI and Compose.

## Find the component

1. Run `cargo run -- saola:build web` once, then read `storage/saola/ui-libraries.json`: the `root` of `saolaui` is the installed library.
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
- A missing capability is added to saola-ui (all four targets), not patched in the project.
- Not in saola-ui: data tables (write `<table>`, native renders it), file picking and tooltips.

## Check

Build the web and one native target, then look at both at the same width. See [native.md](native.md).

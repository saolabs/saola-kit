# Delivering a domain feature

1. Identify the actor, resource, allowed operations and observable result. Locate the owning module and a similar feature. Reuse project conventions for IDs, tenancy, locale and error responses. Treat domain-specific choices such as retention periods or approval thresholds as product decisions.
2. Define the states and legal transitions, including who can retry, cancel or undo an operation. Enforce ownership, permissions and invariants on the server. Use a transaction for related writes and a uniqueness constraint for an invariant that must hold across concurrent requests.
3. Implement the smallest complete path through migration/model, service, resource handler, route and view or DTO. Use resource actions; model a distinct operation such as approval as a subresource when appropriate. Make schema changes compatible with existing data.
4. Queue expensive or durable work. Make the enqueue point consistent with the committed domain change. Record external identifiers and distinguish a known failure from an unknown outcome before retrying a side effect.
5. Test the feature through its HTTP entry point with permitted and forbidden actors. Test invalid state transitions and retries where relevant. For a Saola page, cover full load and SPA navigation, route/view agreement and translated output. Write these tests with the feature and run them once, at the end of the batch (below). A project architecture test can enforce that presentation handlers never query the database directly.

## Work in batches

A Rust build costs the same for one changed line as for twenty changed files, so the time a task takes is the number of build and test rounds, not the number of edits. Do not edit one detail, build, test and repeat. Write a whole feature, or every item of the request, and then verify it once.

Measured after a one-line change in a project with 42 test files:

| Command | Time | Use it |
|---|---|---|
| `cargo check` | 1 s | freely, between layers |
| `cargo check --tests` | 7 s | when the batch is written |
| `cargo test --test <file>` | 4 s to build, 43 s the first time | at the end of the batch |
| `cargo test`, `cargo test <name>` | builds and links all 42 files | once, before handing over, when shared code changed |

1. **Plan the batch.** One batch is one complete feature (migration, model, service, handlers, routes, views, texts, tests), one milestone, or all the small fixes of a request together. List the files it touches and read the code and framework guides for all of them before the first edit.
2. **Write all of it, tests included.** Do not build, run the server, run tests or open a browser in between. `cargo check` between layers is the only compile step.
3. **Compile.** `cargo check --tests --message-format=short`: read every error, fix them all, then run it again. Two or three rounds are normal, because rustc reports borrow errors only once names and types are right.
4. **Verify once.** `cargo fmt`, `cargo clippy --all-targets`, `saola check` and `saola compile` when views changed, then the test files of the batch in one command: `cargo test --no-fail-fast --test posts --test comments`. For screens, visit every changed page in one pass, write down all defects, fix them together, then look once more.
5. **Fix failures as a group.** Read all of them, group them by cause, fix every cause, and rerun only the files that failed. If a failure survives two fixes, stop editing: read the source, and print everything you need to know in one run. If it survives a third, report what you know or change the approach.
6. **Run the full suite once**, at the end, when the batch changed something shared: `src/app.rs`, middleware, configuration, a migration, a model used by several modules, or a dependency. Otherwise leave it to the project's CI, when it has one.

Batching moves the checks to the end; it does not drop them. A batch is done when step 4 is green, and the report says what was not checked.

Verify early, before going on, only when:

- the approach depends on something unproven (a framework API, crate or compiler feature you have not used here): try it in one place, then write the rest;
- you are fixing a bug: reproduce it first with a failing test, and take related bugs in the same batch;
- the next step is hard to undo: a migration on real data, a deploy, a release;
- the user asked to see each step.

Traps:

- The costliest habit measured is running the whole suite to check one change: half a minute to two minutes each time, many times a day. Between batches, name the files.
- `cargo test posts` filters **after** building every test file. Name the file: `cargo test --test posts`, one case with `cargo test --test posts creates_a_post`, unit tests with `cargo test --lib <name>`.
- Never rerun a command to read another part of its output. Save it once and search the file: `cargo test --no-fail-fast --test posts > /tmp/posts.log 2>&1; grep -nE '^error|FAILED|panicked' /tmp/posts.log`.
- Do not keep `npm run dev` running while you write Rust: in the Laravel skeleton it runs `cargo run` twice (server and queue) on every saved `.rs` file, and your own commands wait for the build lock. Start it when the batch compiles.
- A `.sao`, TypeScript or CSS change needs no Rust build: `saola check` and `saola compile` are enough.
- Build a native or desktop app once per batch. `saola build <app>:<target> --codegen-only` gives the warnings without building it.

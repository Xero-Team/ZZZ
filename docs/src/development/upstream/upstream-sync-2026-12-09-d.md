---
title: Upstream Sync 2026-12-09 (fourth batch)
description: Selective Zed upstream sync, eleven commits after 8cfe0494c9.
---

# Upstream Sync 2026-12-09 (fourth batch)

## Scope

- Local base: `sync/upstream-2026-12-09`, continued from `9978c6e4d0`, the
  branch's third batch
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `8cfe0494c9c6352eed6865dceb3d6321f5c42ac4`
- Fetched head: `d68056de83980c92283bc9db0479ab0576e06b15`,
  2026-12-09T17:08Z; the range `8cfe0494c9..d68056de83` holds 13 commits, and
  this batch triages the first 11, through `0e7e2d57b3`
- New reviewed baseline: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`
- Remaining after this batch: 2, from `e5d5c7a0643` through `d68056de83`

Three commits needed local work and eight are rejected. The batch is where
upstream moved GPUI out of its own tree: four of the rejections plan, publish
or dry-run GPUI crates from a separate repository, and one deletes the in-tree
implementation outright. This fork keeps GPUI in-tree with its own divergences,
so that whole line stops here. Of the rest, three retarget subsystems this fork
does not carry, and one is a version label.

## Decisions

| Upstream   | Class | Local commit            | Disposition                                                                                                                                                                  |
| ---------- | ----- | ----------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 56a9b85758 | C     | --                      | Opens the legacy rules library only when a migration runs; the migration module it rewires is not present in this tree.                                                      |
| a8c488e54e | B     | ec9bfc38bec             | Returns early from a push with no text instead of splitting the last chunk. Payload below.                                                                                   |
| 6f7e232ea0 | C     | --                      | Adds provider-side tool search for deferred tools; the provider crates that consume it are absent here, so the new request fields would be dead API.                         |
| dae18d9b71 | C     | --                      | Hardens the Linux sandbox broker, supervisor and seccomp filter; the sandbox crate it edits is absent, and nothing here launches a sandboxed process.                        |
| 9c4be0217f | B     | c3182c546e, 5554b1d8139 | Replaces non-object Tailwind settings with an empty object instead of panicking. Payload below.                                                                              |
| c6e642ca02 | B     | f5f6b45d3af             | Honors Fetch timeouts and aborts dropped requests on the web. Payload below.                                                                                                 |
| 5e63e6da9f | C     | --                      | Points the GPUI publication workflow and its planning tasks at the standalone repository; this fork publishes no GPUI crates and carries neither the workflow nor the tasks. |
| 2b464f8cac | C     | --                      | Moves the workspace onto an external GPUI repository and removes the in-tree implementation; this fork maintains a diverged GPUI copy of its own.                            |
| 4541b987df | C     | --                      | Simplifies the GPUI release planner; neither the planner nor its workflow exists here.                                                                                       |
| 58e0af4de4 | C     | --                      | Adds a dry run to the GPUI release workflow, which this fork does not carry.                                                                                                 |
| 0e7e2d57b3 | C     | --                      | Release metadata only: moves the app manifest from 1.33.0 to 1.34.0 with no behavioral change.                                                                               |

## Applied Work

- `ec9bfc38bec` — rope: Skip empty pushes before updating the tree (#68016),
  cherry-picked with `-x -s` (`crates/rope/src/rope.rs`,
  `crates/rope/benches/rope_benchmark.rs`)
- `c3182c546e` — Prevent a panic on non-object Tailwind settings (#68028),
  cherry-picked with `-x -s` (`crates/languages/src/tailwind.rs`)
- `5554b1d8139` — test: build the Tailwind adapter the local way
  (`crates/languages/src/tailwind.rs`)
- `f5f6b45d3af` — sync: honor Fetch timeouts and abort dropped requests from
  c6e642ca02 (`crates/gpui_web/src/http_client.rs`,
  `crates/gpui_web/Cargo.toml`)

`f5f6b45d3af` carries its `Upstream:` trailer with the full upstream SHA and a
`Retained`/`Omitted` paragraph, because the cherry-pick conflicted and the port
is hand-written.

## Per-Commit Narrative

### 56a9b85758 — legacy rules library opened on demand (C)

Rejected: the commit defers opening the legacy rules library until a migration
actually runs, holds the migration lock across the startup path and the manual
rerun action, and drops the obsolete initializer from the app, the headless
tools and the test fixtures. The module it rewrites is not present in this
tree, and neither are the headless tool crates, so the lifecycle it fixes has
no local counterpart.

### a8c488e54e — empty rope push (B)

`Rope::push` returns immediately when the pushed text is empty, so the last
chunk is not rewritten, and a test pins that the chunk stays pointer-equal to
the one in a clone taken before the call. The bench gains the empty-push case.

Omitted: nothing behavioral. The patch applied without conflicts and keeps its
upstream message.

### 6f7e232ea0 — provider tool search for deferred tools (C)

Rejected: the commit gives `LanguageModelRequestTool` a `loading` mode and
`LanguageModelToolResult` a `loaded_tools` list, adds a `supports_tool_search`
model capability, and teaches the Anthropic and OpenAI conversions to defer
tool definitions behind a search tool. None of those provider crates exist
here, the agent's tool module it adapts does not exist here either, and nothing
in this tree constructs a tool request, so the new fields and helpers would be
public API with no local caller.

### dae18d9b71 — Linux sandbox security review (C)

Rejected: the commit hardens the sandbox broker, helper, supervisor, seccomp
filter and protocol against the findings of a security review, adds a seccomp
test module, and documents the design. This fork carries no sandbox crate and
launches no sandboxed process, so there is nothing to harden.

### 9c4be0217f — non-object Tailwind settings (B)

The workspace-configuration handler replaces a Tailwind user-settings value
that is not a JSON object with an empty object before reading and writing
`emmetCompletions` and the server arguments, so a settings file holding a
string, array or null no longer panics on the index assignment. A test drives
the handler with a defaulted workspace configuration.

Omitted: the test constructed the adapter with a managed resource store, which
is upstream's dependency; here the adapter takes a node runtime, so the test
passes the unavailable runtime the other language tests use. That is the
`5554b1d8139` follow-up, because the cherry-pick itself applied cleanly and
only its test failed to compile.

### c6e642ca02 — web Fetch timeouts and cancellation (B)

The web HTTP client attaches an abort signal to every Fetch request, combined
through an abort-signal union with a timeout signal when the request carries a
timeout extension. The signal covers the Fetch call from send to response body.
A guard aborts the controller if the request future is dropped while waiting
for response headers, which previously left the browser-side request running
until the headers arrived. The response body keeps a clone of the request and
its signal, because WebKit stops applying the timeout once either is collected,
and a failed body read re-reads the signal's abort reason so a timeout surfaces
as itself instead of a generic abort error.

Omitted: the commit also adds a browser-side test page and driver to the web
example; this tree's example has no such harness, so the assertions have no
runner here. The cherry-pick conflicted on the import block, on the
request-building sequence and on the response-body reader, because this tree
added a cancellation-aware body pump and its own constructors since the
upstream base; the port keeps those and layers the abort signal on top.

### 5e63e6da9f — GPUI publication after the move (C)

Rejected: the commit rewrites the GPUI publication workflow and the planning
tasks behind it so publication is planned from the standalone repository's own
crate graph. This fork publishes no GPUI crates and the planning tasks do not
exist here.

### 2b464f8cac — GPUI from an external repository (C)

Rejected: the commit deletes the entire in-tree GPUI implementation, its
benchmark crate and its skill, and repoints the workspace at the standalone
repository by git revision. This fork builds a diverged GPUI copy of its own
that carries platform backends upstream's split does not, so following the move
would replace every local divergence at once rather than port one change.

### 4541b987df — simplified GPUI release planning (C)

Rejected: the commit simplifies the GPUI release planner and its workflow.
Neither the planner nor the workflow exists here.

### 58e0af4de4 — GPUI release dry run (C)

Rejected: the commit adds a dry-run input to the GPUI release workflow. This
fork does not carry that workflow.

### 0e7e2d57b3 — app version 1.34.0 (C)

Rejected: release metadata only. The commit moves the app manifest from 1.33.0
to 1.34.0 and touches nothing else, so there is no behavior to absorb.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo test --locked -p rope --lib
test_push_empty_text_keeps_last_chunk_shared` after `ec9bfc38bec` — 1 passed
- FAILED to compile `languages` after `c3182c546e`: the imported test
  constructs the adapter with a managed resource store this tree does not
  depend on, so `5554b1d8139` builds it with the local node runtime instead
- PASS `cargo test --locked -p languages --lib tailwind` after `5554b1d8139` —
  1 passed
- PASS `cargo check --locked -p gpui_web --target wasm32-unknown-unknown
--no-default-features` after `f5f6b45d3af`
- NOT RUN `gpui_web` with its default `multithreaded` feature: that feature
  needs a nightly feature attribute in `wasm_thread`, which fails on the
  pinned stable toolchain before this change, so the default build is
  unbuildable here both before and after the port
- NOT RUN any browser interaction: the abort and timeout paths need a live
  Fetch implementation, so the change was verified by compilation only
- CONFLICT `git cherry-pick -x -s c6e642ca02` in `crates/gpui_web/Cargo.toml`
  and `crates/gpui_web/src/http_client.rs`, plus the example test files the
  commit adds; aborted and hand-ported as B
- PASS `cargo fmt --all -- --check` on the final tree
- NOT RUN any macOS or Windows check: this host is Linux and the batch touches
  no platform-specific code

## Ledgers

Both decision ledgers are regenerated from this report with
`./script/backfill-upstream-ledger`, and `cargo xtask check upstream-ledger`
passes on the result. The three B rows are recorded as `verified`, since each
names its upstream SHA in local history.

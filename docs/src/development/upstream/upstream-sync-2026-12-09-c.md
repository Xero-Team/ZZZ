---
title: Upstream Sync 2026-12-09 (third batch)
description: Selective Zed upstream sync, twenty commits after 67a9611f28.
---

# Upstream Sync 2026-12-09 (third batch)

## Scope

- Local base: `sync/upstream-2026-12-09`, continued from `0ac09face6`, the
  branch's second batch
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `67a9611f289a406fe04d65d9dabfbe71e621c009`
- Fetched head: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`; the range
  `67a9611f28..0e7e2d57b3` holds 31 commits, and this batch triages the
  first 20, through `8cfe0494c9`
- New reviewed baseline: `8cfe0494c9c6352eed6865dceb3d6321f5c42ac4`
- Live head at query time: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`,
  2026-12-09T15:25Z
- Remaining after this batch: 11, from `56a9b85758` through `0e7e2d57b3`

Seven commits needed no code: each moves a dependency to a release or a
repository this tree already builds against, so the local manifest either
vendors the same grammar version or resolves the same crate. Six more needed
a hand port. The other seven are rejected: one is a GPUI glyph-cache rewrite
that spreads a new invalidation contract across four renderer backends, one
replaces the whole Mermaid styling pipeline this tree's markdown preview owns,
one follows a wgpu release line this fork does not build, two are upstream
release and CI tooling, one adds an ignore marker to a file this tree does not
carry, and one is an ACP SDK update against client modules this tree keeps in a
different shape.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                                                                 |
| ---------- | ----- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ad561e3eb4 | A     | --           | Published YAML grammar 0.7.2; local vendors that version under `crates/grammars/vendor/tree-sitter-yaml`, so the manifest is already equivalent.                                            |
| 0b1f17d4ee | A     | --           | Python Environment Tools from the `microsoft` repository; the local manifest already pins that repository, so the source is already equivalent.                                             |
| 5e09df0f8a | A     | --           | Published HEEx grammar 0.8.1; local vendors v0.9.0 under `crates/grammars/vendor/tree-sitter-heex`, which is already equivalent and newer.                                                  |
| d036a8a687 | A     | --           | CPAL 0.18.2 from crates.io; the lockfile already resolves 0.18.2 and the workspace carries no git patch for it, so this is already equivalent.                                              |
| 02ca32e83c | B     | 13d3f99c5f   | Clamps the centered line offset at zero so an overflowing single-line editor scrolls instead of painting left of its origin. Payload below.                                                 |
| a17a89be9d | C     | --           | Drops the scratch-crate patch that the upstream release container carries, with its corgi manifest and nix hooks; this fork carries no such release tooling.                                |
| 0b4d57c2d5 | C     | --           | Ignores a release-mode-flaky terminal test; the app's watcher debug file it edits is not present in this tree.                                                                              |
| 7cf61283a2 | A     | --           | async-task 4.8 from crates.io; the workspace already depends on 4.8.0 with no git patch, so this is already equivalent.                                                                     |
| 5c1065061f | A     | --           | oo7 0.7.3 from crates.io; the lockfile already resolves 0.7.3, so this is already equivalent.                                                                                               |
| ee81223d90 | C     | --           | Rewrites Mermaid rendering around Merman's theme-v2 palette, replacing the per-family CSS and SVG pipeline that this tree's preview and ER diagram build on.                                |
| 1734436932 | C     | --           | Rewrites the text system's caches and every platform atlas behind a per-window glyph cache whose invalidation contract spans all four local backends.                                       |
| 283998a867 | C     | --           | Moves the wgpu backend to the published wgpu and Naga 31.0.1; this tree builds against a patched wgpu 29.0.4 from its own vendor tree, so the API the patch follows diverged from this one. |
| a0ff17c7fc | A     | --           | Makes system Node discovery public; `SystemNode` and `NodeDiscoveryError` are already `pub` in `crates/node_runtime/src/node_runtime.rs`, so this is already equivalent.                    |
| fb4fcc2084 | B     | 8de3a404b0   | Ends macOS IME composition on a mouse down the input method does not consume. Payload below.                                                                                                |
| 278361180c | C     | --           | Plans GPUI crate publication from the standalone repository in the release workflow; this fork publishes no GPUI crates.                                                                    |
| b918b8eb85 | B     | 9907603eed   | Highlights the active IME segment and moves the cursor to it on Wayland. Payload below.                                                                                                     |
| 7db02c06fa | B     | 42a4b18db2   | Folds the file tool intents into `ToolResults` and keeps them as deserialization aliases. Payload below.                                                                                    |
| 7abc5cfe5b | C     | --           | Updates to ACP SDK 5.7.0 and a stable auth status; the file it edits for auth status does not exist here, and this tree keeps one flat ACP connection.                                      |
| bfd215d809 | B     | 9882b34c77   | Removes the extension host hooks for slash commands and extension-provided models, which nothing here calls. Payload below.                                                                 |
| 8cfe0494c9 | B     | ef317c5483   | Bounds local and remote image reads and times out remote downloads. Payload below.                                                                                                          |

## Applied Work

The seven A commits carry no local change. `ad561e3eb4` and `5e09df0f8a` move
the YAML and HEEx grammars to published releases, which this tree already
builds as vendored crates; `d036a8a687`, `7cf61283a2` and `5c1065061f` move
CPAL, async-task and oo7 to crates.io releases the lockfile already resolves;
`0b1f17d4ee` moves Python Environment Tools to the upstream repository the
manifest already pins; `a0ff17c7fc` makes system Node discovery public, which
it already is here.

- `13d3f99c5f` — sync: clamp centered line offsets from 02ca32e83c
  (`crates/editor/src/{element.rs,element/element_tests.rs}`)
- `8de3a404b0` — sync: end IME composition on mouse down from fb4fcc2084
  (`crates/gpui_macos/src/window.rs`)
- `9907603eed` — sync: highlight the active IME segment on Wayland from
  b918b8eb85 (`crates/gpui_linux/src/linux/wayland/{client,window}.rs`)
- `ef317c5483` — sync: bound image reads from files and URLs from 8cfe0494c9
  (`crates/gpui/src/elements/img.rs`)
- `42a4b18db2` — sync: fold the file tool intents into tool results from
  7db02c06fa (`crates/language_model_core/src/request.rs`)
- `9882b34c77` — sync: drop the unused AI extension host hooks from
  bfd215d809 (`crates/extension/src/{extension,extension_host_proxy,types}.rs`,
  `crates/extension/src/types/slash_command.rs` removed,
  `crates/extension_host/src/wasm_host.rs`,
  `crates/extension_host/src/wasm_host/wit{,.rs}`,
  `crates/extension_host/src/wasm_host/wit/since_v0_8_0.rs`,
  `crates/extension_cli/src/main.rs`)

Each B carries its `Upstream:` trailer with the full upstream SHA and a
`Retained`/`Omitted` paragraph.

## Per-Commit Narrative

### ad561e3eb4 — published YAML grammar (A, already equivalent)

The manifest moves `tree-sitter-yaml` from a `zed-industries` fork pin to the
published 0.7.2 crate. This tree already builds the same version as a vendored
crate at `crates/grammars/vendor/tree-sitter-yaml`, so there is no manifest or
lockfile change to make.

### 0b1f17d4ee — Python Environment Tools upstream (A, already equivalent)

The manifest repoints `pet`, `pet-conda` and `pet-core` at
`microsoft/python-environment-tools` instead of the `zed-industries` fork.
This tree's manifest already pins that repository, at its own revision, so the
commit's only change is one the tree already made.

### 5e09df0f8a — published HEEx grammar (A, already equivalent)

`tree-sitter-heex` moves to the published 0.8.1 crate. This tree vendors v0.9.0
at `crates/grammars/vendor/tree-sitter-heex`, so it is both published and
newer.

### d036a8a687 — CPAL from crates.io (A, already equivalent)

`cpal` moves to the 0.18.2 release and the `[patch.crates-io]` entry that
pointed at a git revision is dropped. This tree already depends on `cpal`
0.18 without a patch, and the lockfile resolves 0.18.2.

### 02ca32e83c — centered number field overflow (B)

`LineWithInvisibles::alignment_offset` clamps the centered offset at zero, so
a centered editor whose text is wider than its viewport starts at the left edge
and scrolls normally. Before, painting honored a negative offset while
horizontal autoscroll assumed the content began at zero, which hid the trailing
digits of a long value.

Omitted: nothing behavioral. Upstream's change is that single line plus two
tests; the tests moved from upstream's inline `mod tests` into this tree's
`element/element_tests.rs` sibling, which is the module the file-size gate
expects, and their `LineWithInvisibles` literals drop
`diagnostic_underline_severity_ranges` and `point_diagnostics`, two fields this
tree's struct does not carry.

### a17a89be9d — scratch crate patch removal (C)

Rejected: the commit deletes the patch for a local scratch crate that upstream's
containerized release build applies, along with the corgi manifest entries and
the nix hooks that installed it. This fork does not use that release
container, so neither the patch tree nor its configuration exists here and the
commit has nothing local to change.

### 0b4d57c2d5 — release-mode test ignore (C)

Rejected: adds a `not(debug_assertions)` ignore attribute to
`tabs_separate_rows_and_keep_footer_visible`. That test lives in the app's
watcher debug panel, and neither the file nor a local copy of the test exists
in this tree, so the attribute would attach to nothing.

### 7cf61283a2 — async-task 4.8 (A, already equivalent)

The workspace moves `async-task` to the 4.8 release and drops the git patch
that carried an unreleased waker-identity fix. This tree already depends on
`async-task` 4.8 with no patch, so the released fix is what it builds.

### 5c1065061f — oo7 0.7 (A, already equivalent)

`oo7`, the Linux credential store binding, moves to the published 0.7.3
release. The lockfile here already resolves 0.7.3.

### ee81223d90 — Mermaid theme v2 (C)

Rejected: the commit replaces this tree's Mermaid styling wholesale. It deletes
the postprocess pipeline — per-family accent classes, CSS injection, element
fixup and the raster-safe foreign-object stripping — and rewrites
`MermaidTheme` down to ten palette roles that Merman's theme-v2 compiler
expands, then reworks the markdown preview's theme mapping, the ER diagram
caller that shares it, and the rendering tests around it. Retaining the invariant
means moving both local callers onto the new palette and dropping the diagram
blocklist the local preview deliberately keeps, which is a rewrite of the
subsystem rather than a port.

### 1734436932 — per-window glyph cache (C)

Rejected: the commit adds per-window font-id and glyph caches ahead of the
shared text system's locks and makes every platform atlas track tile removal so
the new caches can be evicted. Its invalidation contract is spread across the
`PlatformAtlas` trait and each backend's atlas, and this tree carries four
backends — Metal, the vendored wgpu 29.0.4 one, and both Direct3D backends the
patch does not touch — with a `WindowTextSystem` whose font-metrics and glyph
rasterization entry points already differ. Landing the fast path without every
backend's eviction hook would serve stale glyphs, and the patch conflicts in
thirty-two hunks across the text system, the window, and those atlases.

### 283998a867 — wgpu and Naga 31.0.1 (C)

Rejected: the workspace moves `gpui_wgpu` to the published wgpu and Naga
31.0.1 and adapts the renderer to that API. This tree builds the wgpu backend
against a patched 29.0.4 from its own vendor tree, so the API the patch
follows diverged from this one.

### a0ff17c7fc — public system Node discovery (A, already equivalent)

The commit makes `SystemNode` and `NodeDiscoveryError` public so callers outside
`node_runtime` can report what discovery found. Both are already `pub` in
`crates/node_runtime/src/node_runtime.rs`.

### fb4fcc2084 — IME composition ends on mouse down (B)

A left mouse down that the input method does not consume now discards the
marked text and clears the platform-side composition when one is in progress, so
the next keystroke inserts at the click instead of re-inserting the whole
composition at its stale origin. The input method is told first, so anything it
commits in response still replaces the marked range.

Omitted: nothing behavioral. The local branch sent the message inside one
`unsafe` block and ignored the handler's return; the port keeps this tree's
habit of a narrow `unsafe` per send and binds the `Bool` result so it can be
tested.

### 278361180c — GPUI release planning (C)

Rejected: rewrites the GPUI release planner and its workflow so publication is
planned from the standalone GPUI repository's crate graph. This fork publishes
no GPUI crates and the planner's task tree does not exist here.

### b918b8eb85 — Wayland IME segment highlight (B)

The Wayland client tracks the IME preedit byte range, converts it to UTF-16
with `utf8_byte_range_to_utf16_range`, reports it as the marked range, and asks
the window to select it, so the active segment is highlighted and the cursor
follows it. The range is cleared when the preedit empties or the input method is
disabled.

Omitted: nothing behavioral. The local `wl_seat_version` and
`wl_output_version` clamp instead of returning `Result`, so the imported test
that asserts version errors is replaced by one that asserts the local
clamping, and the upstream import of `FromRawFd`, `RawFd` and `UnixStream` is
dropped because nothing in the file uses them.

### 7db02c06fa — file tool intents folded into tool results (B)

`CompletionIntent` no longer has `CreateFile` and `EditFile`, and `ToolResults`
claims both names as deserialization aliases, so a request serialized by an
older peer still loads and re-serializes as `tool_results`. A test pins that
round trip for requests.

Omitted: the rest of the commit deletes helpers from `crates/open_ai`,
`crates/copilot_chat` and `crates/language_model` that this tree never carried,
and adapts the agent crate's tests, which is also absent here.

### 7abc5cfe5b — ACP SDK 5.7.0 (C)

Rejected: the SDK bump lands on per-version client modules and a reworked
conversation view that reports provider auth status. The file it edits for auth
status does not exist here, and this tree's agent server client keeps one flat
ACP connection with its own capability negotiation, so the patch's versioned
dispatch and config-option surfaces have no counterpart.

### bfd215d809 — unused AI extension host hooks (B)

`extension::Extension` no longer declares `complete_slash_command_argument` and
`run_slash_command`, the wasm host stops dispatching them to any API version,
and the host proxy loses its extension-language-model-provider hook. Nothing in
this tree calls either, so they were dead plumbing between the extension host
and the agent panel. The guest ABI keeps its method defaults, so a published
extension that exports the hooks still loads and simply never sees the call.

Omitted: the commit also deletes from the onboarding, language-model,
language-model-selector and settings-UI crates, none of which this tree
carries. Its edits to the extension store tests and the git panel describe
upstream's remote-client suite and a model-registry subscription this tree does
not have, so both keep their local shape, and the opt-in-language test it adds
duplicates one that already exists here.

### 8cfe0494c9 — image read limits and timeout (B)

Local image files must be regular files and are read with a 128 MiB cap.
Remote images are fetched through `fetch_remote_image`, which rejects a declared
`Content-Length` over 32 MiB, stops reading one byte past the limit, applies a
60 second timeout to the whole download, and reads only the first 1 KiB of a
failing response for the error message.

Omitted: nothing behavioral. The cherry-pick conflicted on the import block and
on the remote branch, which this tree wrote inline; both sides' imports are
kept, and the branch now calls the shared helper. The timeout is not applied on
web, matching the commit's own note about the web client.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo test --locked -p editor --lib test_centered_` after
  `13d3f99c5f` — 2 passed
- PASS `cargo test --locked -p gpui_linux --lib client::tests` after
  `9907603eed` — 29 passed
- PASS `cargo check --locked -p gpui --all-targets` and
  `cargo test --locked -p gpui --lib img` after `ef317c5483` — 14 passed
- PASS `cargo test --locked -p language_model_core --lib
legacy_file_tool_intents` after `42a4b18db2` — 1 passed
- PASS `cargo check --locked -p extension -p extension_host -p extension_cli
--all-targets` after `9882b34c77`
- PASS `cargo check --locked -p git_ui -p agent -p agent_ui --all-targets` and
  `cargo check --locked -p zzz --all-targets` after `9882b34c77`
- FAILED to compile `extension_cli` after the first resolution of
  `bfd215d809`: the upstream side of the conflict adds
  `test_validate_manifest_opt_in_languages`, which this tree already has, so the
  duplicate was removed and the crate compiled
- FAILED to compile `extension_host` after taking upstream's import deletions
  wholesale, which dropped `CapabilityGranter` from the v0.8.0 WIT module and
  the two API-version section names the local wasm host still reads; both
  imports were restored and the crate compiled
- PASS `rustfmt --edition 2024 --check crates/gpui_macos/src/window.rs` after
  `8de3a404b0`; `gpui_macos` itself does not build on this host
- NOT RUN any macOS or Windows runtime check: this host is Linux, so the IME
  composition change and the DirectWrite paths were verified by parsing and by
  the checks listed above only
- NOT RUN any Wayland compositor interaction: the IME segment highlight needs a
  live text-input-v3 client, so only its range conversion tests were run
- CONFLICT `git cherry-pick -x -s 02ca32e83c` at the test module boundary;
  resolved by taking the local file and applying the one-line change plus the
  tests
- CONFLICT `git cherry-pick -x -s fb4fcc2084` in
  `crates/gpui_macos/src/window.rs`; resolved as B
- CONFLICT `git cherry-pick -x -s b918b8eb85` in
  `crates/gpui_linux/src/linux/wayland/client.rs`; resolved as B
- CONFLICT `git cherry-pick -x -s 8cfe0494c9` in
  `crates/gpui/src/elements/img.rs`; resolved as B
- CONFLICT `git cherry-pick -x -s bfd215d809` in ten files; resolved as B after
  the two compile failures above
- CONFLICT `git cherry-pick -x -s ee81223d90` in the Mermaid crate and both of
  its callers; aborted and rejected as C
- CONFLICT `git cherry-pick -x -s 1734436932` in thirty-two hunks across the text
  system, the window and three atlas backends; aborted and rejected as C

## Ledgers

Both decision ledgers are regenerated from this report with
`./script/backfill-upstream-ledger`, and `cargo xtask check upstream-ledger`
passes on the result. The seven A rows are recorded as `equivalent`, since the
tree already matched upstream and no local commit carries a trailer.

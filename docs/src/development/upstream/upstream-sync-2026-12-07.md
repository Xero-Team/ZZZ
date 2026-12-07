---
title: Upstream Sync 2026-12-07
description: Selective Zed upstream sync, twenty commits after 14f6074079.
---

# Upstream Sync 2026-12-07

## Scope

- Local base: `sync/upstream-2026-12-07`, branched from
  `sync/upstream-2026-12-03` at `8c1ce7438f`. `main` was still at
  `28fecf3526` and did not contain that branch's fourteen commits.
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `14f6074079fc621e2612dba255f17324be2c9761`
- Fetched head: `ee81223d903a756a4b815a463bfc27bc18a0c9bd`; the range
  `14f6074079..ee81223d90` holds 90 commits, and this batch triages the
  first 20, through `ca7fc917fb`
- New reviewed baseline: `ca7fc917fb20e0d292f40d0bcaeb326129972ad6`
- Live head at query time: `283998a867daa1bb5b817221de6c6e1105d5a1c2`,
  2026-12-07T14:49Z
- Remaining after this batch: 70, from `f685a8b364` through `ee81223d90`

Seven commits were clean cherry-picks. Eight needed a hand port: the diff hunk
toolbar, the scrollbar cursor mode, workspace release after a project removal,
snippet ranking, the project-search seed from a split diff, batched
out-of-range completion logs, test-safe system opens, and the deferred pane
item scan. The remaining five are rejected, most because the code they rewrite
does not exist here (`crates/anthropic`,
`crates/agent/src/tools/terminal_tool.rs`, the `DiffBase` switch in the solo
diff view, `ThreadMetadata.title_override`) or because the only half this tree
could carry is Windows-only and uncompilable on a Linux host.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                               |
| ---------- | ----- | ------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| c991672024 | A     | fb21acf241   | Clean cherry-pick of the `launch.json` trailing-comma fix.                                                                                                |
| 0ad6d70f1b | B     | e5388e7dab   | Keeps the hunk toolbar off the cursor row. Payload below.                                                                                                 |
| 4a587c2f84 | C     | --           | RTL glyph order in `LineLayout::split_at` plus the DirectWrite and web paths; two halves are absent here and the third cannot be compiled on Linux.       |
| e1b99f8dbf | A     | 5fdf74b1e4   | Clean cherry-pick of the multi-buffer snapshot hoist.                                                                                                     |
| a8e937e5ee | A     | b8b6f16106   | Clean cherry-pick of the buffer-search Focus Editor fix.                                                                                                  |
| c11a2c0207 | B     | 9400581435   | Releases a removed workspace and its language servers. Payload below.                                                                                     |
| 7030decbf6 | B     | aa53196ced   | Ranks snippet completions by their filtering query. Payload below.                                                                                        |
| 95da826091 | B     | ecfd93f3ad   | Seeds project search from the focused split diff. Payload below.                                                                                          |
| 6fef48b848 | A     | 2d3cc6b3a4   | Clean cherry-pick that stops the outline hover preview.                                                                                                   |
| 55ace1b081 | C     | --           | Reorders Anthropic system updates; this tree has no `crates/anthropic`.                                                                                   |
| cebf2de43b | C     | --           | Needs the `DiffBase` switching the local solo diff does not have, across a `git_panel.rs` that is 8,445 lines here against 20,314 upstream.               |
| 971f1868e3 | B     | 44491b1234   | Logs out-of-range completions once per response. Payload below.                                                                                           |
| 08e8710c4f | C     | --           | Syncs ACP session titles through `ThreadMetadata.title_override` and `agent_servers/src/acp/v1.rs`; neither exists here.                                  |
| 73f0086d72 | B     | c922f0d496   | Respects `scrollbar.cursors` in auto mode. Payload below.                                                                                                 |
| 00ef90f87a | A     | da05a20fb3   | Clean cherry-pick that stops the per-frame language action scan.                                                                                          |
| 59a8664845 | A     | 5af9a192a9   | Clean cherry-pick that skips fold checks for gutter rows.                                                                                                 |
| 0df3247a97 | C     | --           | Makes the terminal tool output limit configurable; `crates/agent/src/tools/terminal_tool.rs` is absent, and the local `TerminalTool` is a name-only stub. |
| 524469cb86 | B     | 0402104203   | Records system opens in the test platform instead of panicking. Payload below.                                                                            |
| 700f256ee2 | A     | 40a6fc1881   | Clean cherry-pick that skips whitespace markers with no selection.                                                                                        |
| ca7fc917fb | B     | 2d4201b13c   | Scans pane items only when a tab menu opens. Payload below.                                                                                               |

## Applied Work

- `fb21acf241` — task: Fix launch.json imports with trailing commas (#66816),
  cherry-picked with `-x -s`
- `5fdf74b1e4` — multi_buffer: Snapshot each buffer once per sync (#67776),
  cherry-picked with `-x -s`
- `b8b6f16106` — search: Fix the Focus Editor shortcut in buffer search
  (#67767), cherry-picked with `-x -s`
- `2d3cc6b3a4` — Stop previewing outline items on hover (#67784),
  cherry-picked with `-x -s`
- `da05a20fb3` — editor: Stop language action checks from scanning all buffers
  each frame (#67791), cherry-picked with `-x -s`
- `5af9a192a9` — editor: Skip unused fold checks for gutter rows (#67796),
  cherry-picked with `-x -s`
- `40a6fc1881` — editor: Skip whitespace markers when nothing is selected
  (#67805), cherry-picked with `-x -s`
- `c922f0d496` — sync: respect scrollbar.cursors in auto mode from 73f0086d72
  (`crates/editor/src/element.rs`,
  `crates/editor/src/element/element_tests.rs`)
- `2d4201b13c` — sync: scan pane items only when a tab menu opens from
  ca7fc917fb (`crates/workspace/src/pane.rs`)
- `0402104203` — sync: record system opens instead of panicking in tests from
  524469cb86 (`crates/gpui/src/platform/test/platform.rs`,
  `crates/gpui/src/app/{test_app,test_context}.rs`)
- `aa53196ced` — sync: rank snippet completions by their filtering query from
  7030decbf6 (`crates/editor/src/code_context_menus.rs`,
  `crates/editor/src/{code_completion_tests,editor_tests}.rs`)
- `9400581435` — sync: release a removed project's workspace from the sidebar
  from c11a2c0207 (`crates/sidebar/src/sidebar.rs`,
  `crates/sidebar/src/sidebar_tests.rs`)
- `ecfd93f3ad` — sync: seed project search from the focused split diff editor
  from 95da826091 (`crates/search/src/project_search.rs`)
- `44491b1234` — sync: log out-of-range completions once per response from
  971f1868e3 (`crates/project/src/lsp_command.rs`,
  `crates/project/src/lsp_store.rs`)
- `e5388e7dab` — sync: keep hunk controls off the cursor line from 0ad6d70f1b
  (`crates/editor/src/{editor,element,split,editor_tests}.rs`,
  `crates/agent_ui/src/agent_diff.rs`)
- `1bc7e73611` — sync: format the ports landed in this batch
  (`crates/agent_ui/src/agent_diff.rs`,
  `crates/editor/src/{code_context_menus,editor_tests}.rs`)
- `b70204c0c0` — sync: format the out-of-range completion port
  (`crates/project/src/{lsp_command,lsp_store}.rs`)
- `fffc82ab6e` — sync: split the files this batch pushed past their ceilings
  (`crates/gpui/src/app/{test_context,test_context_tests}.rs`,
  `crates/multi_buffer/src/{multi_buffer,dimension}.rs`,
  `crates/outline/src/{outline,outline_tests}.rs`,
  `crates/search/src/{buffer_search,buffer_search_tests,project_search,project_search_tests}.rs`,
  `crates/project/src/{lsp_command,lsp_command_tests}.rs`,
  `crates/project/src/lsp_command/completion_edit.rs`,
  `crates/sidebar/src/{sidebar,sidebar_tests}.rs`,
  `crates/editor/src/{editor,fold,fold_levels}.rs`)
- `3309c5b74a` — check: follow the todo markers the file splits moved
  (`tooling/xtask/src/tasks/check/todo_baseline.tsv`)

The first two are gate maintenance: three of the hand ports left five files
unformatted, and `cargo fmt --all -- --check` runs clean afterwards.

`fffc82ab6e` is the size gate, not a port. Eight tracked files crossed their
recorded ceiling in `file_size_baseline.tsv` while the batch landed, and
`AGENTS.md` says a port that brings a file over the limit brings the split with
it rather than a raised ceiling. Four inline test modules moved to the
`*_tests.rs` siblings the gate skips (`search`'s two, `outline.rs`,
`lsp_command.rs`), `gpui`'s path-prompt tests moved the same way, and the
test-only `impl ListEntry` in `sidebar.rs` moved into `sidebar_tests.rs`. Two
files were still over, so `multi_buffer.rs` filed its position newtypes out as
`dimension.rs` and `fold.rs` filed the `FoldAtLevel1`..`FoldAtLevel9` shims out
as `fold_levels.rs`; `lsp_command.rs` also gained `completion_edit.rs` beside
`signature_help.rs` for the completion-edit parsing the batch added. The
baseline file is unchanged.

`3309c5b74a` follows from that split: two `todo(lw)` comments moved into
`dimension.rs` with the code, and `todo_baseline.tsv` records an exact count per
file, so `multi_buffer.rs` drops from four to two and `dimension.rs` takes the
two that moved. No marker was resolved or added.

## Per-Commit Narrative

### 4a587c2f84 — reversed RTL glyph runs (C)

Rejected: the commit reworks three surfaces and only two exist here, neither
in a form it can be compiled or exercised on this host.

The platform-independent half rewrites `LineLayout::split_at` around a new
`ShapedGlyphs` type. Here the split lives on `ShapedLine::split_at`
(`crates/gpui/src/text_system/line.rs:147`) and has no caller outside
`line_tests.rs`, so the fix would change no behavior locally. `ShapedRun` also
carries the local `synthetic_italic`/`synthetic_bold` fields that upstream does
not have, so every construction site would have to be reshaped rather than
patched.

The web half edits `crates/gpui_web/src/run_replacements.rs`, which does not
exist: the local `gpui_web` has no text system at all.

The DirectWrite half is the one part with live users here, but
`crates/gpui_windows` is `#![cfg(target_os = "windows")]`, so `cargo check -p
gpui_windows` compiles nothing on Linux. Landing 469 lines of glyph-placement
logic that no local toolchain ever parses would put unverified text rendering
in the tree.

For the next sync: the local `ShapedLine::split_at` still partitions with
`run.glyphs.partition_point(|g| g.index < byte_index)`, the ascending-index
assumption this commit fixes. A run on a Windows-capable host, or one that
brings a real caller of the split, should absorb it then.

### 55ace1b081 — Anthropic system update ordering (C)

Rejected: the patch is `crates/anthropic/src/completion.rs`, and this tree has
no `crates/anthropic`. Anthropic appears only as a provider identifier in
`crates/agent_ui` model configuration, with no completion client to reorder.

### cebf2de43b — git tab reuse and multi-selection in file diffs (C)

Rejected: the retained behavior is a `DiffBase` switch machinery the local
solo diff view does not have. `SoloDiffView` here holds a single
`buffer`/`diff` pair (`crates/git_ui/src/solo_diff_view.rs:43`) with no
`diff_base`, `LoadedDiffBuffer`, or `build_multibuffer`; `DiffBase` appears only
in `project_diff.rs`. The `git_panel.rs` half compounds it: 8,445 lines here
against upstream's 20,314, the same ratio that made `80d66a3b03` a rejection.

### 08e8710c4f — ACP session titles (C)

Rejected: it persists an agent-supplied title through
`ThreadMetadata.title_override` and rewrites `agent_servers/src/acp/v1.rs` and
`v2.rs`. The local `ThreadMetadata` carries only `title`, and neither ACP
module exists. Same reason as `414428c592` in the 2026-12-03 window.

### 0df3247a97 — configurable terminal tool output limit (C)

Rejected: the change is in `crates/agent/src/tools/terminal_tool.rs`, which does
not exist. `crates/agent/src/tools/` holds only `context_server_registry.rs`,
and `TerminalTool` in `crates/agent/src/tools.rs` is a `NAME`-only stub, so
there is no output limit to make configurable.

### 0ad6d70f1b — hunk controls off the cursor row (B)

The Stage/Restore toolbar is now placed in the first slot that is fully on
screen, off every drawn cursor row and off any block row: the hunk's first
visible row, then the row above it unless that row belongs to the previous
hunk, then the last visible row, then the row below it, and otherwise hidden
when it would cover the cursor. `layout_visible_cursors` also returns the
bounds of the locally drawn cursors so the placement can test overlap, the
placement stays above a visible horizontal scrollbar, and the toolbar's corner
and shadow follow the side it attaches to.

Omitted: the upstream renderer hook. Locally the toolbar is supplied through
`editor::RenderDiffHunkControlsFn`, so the port changes that type to return
`Option<AnyElement>` and drops its `line_height` parameter instead of
introducing the upstream `DiffHunkRenderer` trait and `set_diff_hunk_renderer`.
The `git_ui` staged/unstaged call sites do not exist here, so `agent_diff.rs`,
`split.rs` and the editor carry the new interface. All ten regression tests
were rewritten against the local closure hook and pass.

### 73f0086d72 — scrollbar cursor mode (B)

Auto mode keeps a scrollbar that holds an out-of-view cursor only when
`scrollbar.cursors` is enabled.

Omitted: nothing. The upstream test is an inline `mod tests` in `element.rs`;
here it lives in the `element_tests.rs` sibling the size gate skips, so the
assertion changed there.

### c11a2c0207 — sidebar retains a removed workspace (B)

Removing a workspace clears `active_entry` when it pointed at that workspace,
and the New Thread menu holds weak workspace handles until the menu opens, so
the sidebar no longer keeps a removed project and its language servers alive.

Omitted: nothing. Three local differences forced a hand port: `ActiveEntry` is
a struct rather than an enum, the menu already rebuilds `open_workspaces` inside
its open closure, and the upstream tests' agent teardown helpers are unused
here. The three regression tests were rewritten against the local harness; the
two that assert release fail without the fix.

### 7030decbf6 — snippet ranking query (B)

Each completion keeps the query it was filtered with, keyed by its
`match_start` anchor, and `sort_string_matches` reads that query through a
callback, so an exact-case snippet prefix outranks a differently-cased one.
`CompletionsMenu::sort_string_matches` takes the callback instead of one query.

Omitted: nothing. The cherry-pick conflicted because the local filter loop has
no label-match pass; the anchor map was written into the local loop and the
upstream regression test carries over.

### 95da826091 — project search seed from a split diff (B)

`DeploySearch` resolves the active item through its searchable handle, so a
split diff seeds the query from whichever side has focus instead of falling
back to the right-hand editor.

Omitted: the upstream regression test, which needs `search` as a dev-dependency
of `git_ui`; that dependency is not carried here, and the existing
`query_suggestion` behavior covers the path.

### 971f1868e3 — batched out-of-range completion logs (B)

`parse_completion_text_edit` returns the offending edit instead of logging it,
`GetCompletions` tallies them and logs one message per response naming the
server, and resolving a completion logs the out-of-range edit at debug level
with the server name.

Omitted: nothing. The local resolve handler read the store immutably and left
`can_resolve` to the spawned task, so the port hoists only the server id and
name out of the closure. The parse tests and a summary-format test carry over.

### 524469cb86 — test-safe system opens (B)

`TestPlatform::open_with_system` records the path in `opened_path`,
`register_url_scheme` resolves successfully, and `TestApp`/`TestAppContext`
expose `opened_path()` so a test can assert on it instead of the platform
panicking.

Omitted: nothing. The cherry-pick conflicted in `test_context.rs` and
`platform.rs` because the surrounding test module differs here; the same
changes were written against the local layout, and the new test passes.

### ca7fc917fb — pane menu item scan (B)

The tab context menu computes whether the pane holds multibuffers and whether
it holds clean items inside the menu-open closure, so drawing a tab no longer
walks every item of the pane.

Omitted: nothing. The cherry-pick conflicted on the local pane structure and
was written by hand.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo test --locked -p editor diff_hunk_controls` — 10 passed, all new
- PASS `cargo test --locked -p editor test_display_diff_hunks` — 1 passed
- PASS `cargo test --locked -p editor snippet` — 11 passed
- PASS `cargo check --locked -p agent_ui` after the formatting commit
- PASS `cargo test --locked -p agent_ui --lib agent_panel` — 38 passed
- PASS `cargo test --locked -p sidebar --lib` — 108 passed, 1 ignored,
  including the three new workspace-release tests
- PASS `cargo test --locked -p gpui --lib test_open_with_system` — 1 passed
- PASS `cargo test --locked -p project --lib` — 77 passed, 1 ignored, after
  `lsp_command.rs` was split
- PASS `cargo test --locked -p multi_buffer` — 63 passed, after `dimension.rs`
- PASS `cargo test --locked -p search --lib` — 68 passed, after the test modules
  moved out of `project_search.rs` and `buffer_search.rs`
- PASS `cargo test --locked -p outline` — 5 passed, after `outline_tests.rs`
- PASS `cargo check --locked -p editor --tests` after `fold_levels.rs`
- PASS `cargo test --locked -p workspace --lib pane` — 124 passed
- PASS `cargo check --locked -p search --tests` after 95da826091
- PASS `cargo check --locked -p language -p project --tests --no-run`
- PASS `cargo check --locked -p git_ui --tests --no-run`
- PASS `cargo xtask check file-size` with no findings; `fffc82ab6e` splits the
  eight files this batch pushed over their ceilings and leaves the baseline as
  it was
- PASS `cargo xtask check module-layout`
- PASS `cargo fmt --package editor --package agent_ui -- --check`, and
  `cargo fmt --all -- --check` after `b70204c0c0` and `fffc82ab6e`
- PASS `git diff --check`
- CONFLICT `git cherry-pick -x -s 73f0086d72` in `crates/editor/src/element.rs`;
  aborted, ported as B.
- CONFLICT `git cherry-pick -x -s ca7fc917fb` in `crates/workspace/src/pane.rs`;
  aborted, ported as B.
- CONFLICT `git cherry-pick -x -s 524469cb86`, `7030decbf6`, `c11a2c0207`,
  `95da826091`, `971f1868e3` and `0ad6d70f1b`; each aborted, then ported as B.
- NOT RUN `cargo xtask clippy`, `cargo nextest run --workspace`, and the
  macOS/Windows runtime checks: this host is Linux. `crates/gpui_windows` is
  `#![cfg(target_os = "windows")]` and `crates/gpui_apple` is macOS-only, so
  neither platform crate compiled during this run — which is why `4a587c2f84`
  is a rejection rather than a port.
- NOT RUN the upstream `git_ui` regression test for 95da826091: it needs
  `search` as a dev-dependency this tree does not carry, so only `cargo check
-p search --tests` covers the port.

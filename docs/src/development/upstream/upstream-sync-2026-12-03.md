---
title: Upstream Sync 2026-12-03
description: Selective Zed upstream sync, twenty commits after 5a182ce1a0.
---

# Upstream Sync 2026-12-03

## Scope

- Local base: `sync/upstream-2026-12-03` from `main` at `28fecf3526`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `5a182ce1a0a028381019250001fa11f9131d9f1b`
- Reviewed range: `5a182ce1a0..0df3247a97`, 37 commits, oldest first; this
  batch triages the first 20, through `14f6074079`
- New reviewed baseline: `14f6074079fc621e2612dba255f17324be2c9761`
- Live head at query time: `0df3247a974614936f54feb8eab682ba61ced894`
- Remaining after this batch: 17 — `c991672024`, `0ad6d70f1b`, `4a587c2f84`,
  `e1b99f8dbf`, `a8e937e5ee`, `c11a2c0207`, `7030decbf6`, `95da826091`,
  `6fef48b848`, `55ace1b081`, `cebf2de43b`, `971f1868e3`, `08e8710c4f`,
  `73f0086d72`, `00ef90f87a`, `59a8664845`, `0df3247a97`

Two commits were clean cherry-picks and two more are already equivalent here.
Ten needed a hand port: selection-aware go-to-definition, absolute-path
detection for file-finder queries, the Windows pop-up border, agent completion
search over project-external files, language-server reopen after a worktree
root moves, the version bump, removal docs for external agents, the sized
`CTFont` cache, the git graph's ref chips, and the remote server version reply.
The remaining six are rejected, most because they build on surfaces this tree
does not carry (`collab`, `file_content`, the Windows system-notification API,
the ChatGPT subscription provider) or because they rewrite a file that has
diverged past
the point where the patch still applies.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                                                                |
| ---------- | ----- | ------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| bd9596a682 | C     | --           | Wraps language-server updates in a project transaction; this tree has no `crates/collab`.                                                                                                  |
| 383727c80a | B     | 7d9253f328   | Queries go-to-definition at the selection start. Payload below.                                                                                                                            |
| 2a1fed50ce | A     | 75c7c37e4b   | Clean cherry-pick of the Windows time-formatting rewrite.                                                                                                                                  |
| f0c12aa2b0 | C     | --           | Posts toast notifications outside the caller's app update; the local `Platform` has no system-notification methods and there is no `gpui_windows/src/system_notifications.rs`.             |
| 1e928b8fb7 | B     | 627607f15a   | Detects absolute file-finder queries with the project path style. Payload below.                                                                                                           |
| ce4f619654 | B     | 1b761165e1   | Hides the Windows system border around pop-up windows. Payload below.                                                                                                                      |
| a0fa6e1d38 | B     | ab03526efc   | Searches project-external files in agent completions. Payload below.                                                                                                                       |
| 990565e563 | A     | --           | Detects color glyphs from font tables; already equivalent here — `is_color_capable_font` checks COLR, CBDT, sbix and SVG in `crates/gpui_wgpu/src/cosmic_text_system.rs`.                  |
| 1a3f9de444 | B     | 07161038b0   | Reopens buffers in their language servers when a worktree root moves. Payload below.                                                                                                       |
| f5644237bc | B     | 0996e78da5   | Bumps the app to 1.33.0. Payload below.                                                                                                                                                    |
| c7f714d9e4 | B     | 7bdba549e3   | Documents how to remove an external agent. Payload below.                                                                                                                                  |
| 1b4de943e0 | A     | d6c34167b4   | Clean cherry-pick excluding Pyrefly from the `...` language-server wildcard.                                                                                                               |
| ac5625d581 | C     | --           | Adds native macOS Quick Look to the project panel; it needs a new platform preview API and a 310-line `objc2` file this tree does not carry, and a Linux host cannot exercise it.          |
| 1dc3387568 | C     | --           | Fixes blame for non-UTF-8 files; it depends on `decode_text` in `crates/file_content`, which is absent, and the local `language/src/file_content.rs` has no equivalent.                    |
| a95b361b22 | C     | --           | Retries ChatGPT Subscription model discovery; the subscription provider surface is removed from this tree.                                                                                 |
| aa63306ff9 | A     | --           | Fixes open-in-active-pane deduplication; already equivalent here, because the local `Item::project_path` returns `None` unless `buffer_kind` is `ItemBufferKind::Singleton`.               |
| 27c23f82ff | B     | d0fa999768   | Shows additional git graph references when space permits. Payload below.                                                                                                                   |
| 80d66a3b03 | C     | --           | Isolates git panel list keybindings from picker input; the patch is a 1,714-line rewrite of a `git_panel.rs` that is 8,445 lines here against upstream's 20,432, so it cannot be isolated. |
| 0c0ff09881 | B     | 37f0c01774   | Reuses sized `CTFont`s across `layout_line` calls. Payload below.                                                                                                                          |
| 14f6074079 | B     | 92a3d9d6c1   | Detects a missing server binary when SSH reports exit status 0. Payload below.                                                                                                             |

## Applied Work

- `75c7c37e4b` — Optimize Windows time formatting (#67733), cherry-picked with
  `-x -s`
- `d6c34167b4` — languages: Exclude Pyrefly from the "..." language server
  wildcard (#67748), cherry-picked with `-x -s`
- `37f0c01774` — sync: reuse sized CTFonts across layout_line calls from
  0c0ff09881 (`crates/gpui_apple/src/text_system.rs`)
- `1b761165e1` — sync: hide the Windows system border around pop-up windows
  from ce4f619654 (`crates/gpui_windows/src/platform.rs`, `window.rs`,
  `util.rs`)
- `7d9253f328` — sync: query go to definition at the selection start from
  383727c80a (`crates/editor/src/editor.rs`, `editor_tests.rs`)
- `627607f15a` — sync: detect absolute file-finder queries with the project
  path style from 1e928b8fb7 (`crates/file_finder/src/file_finder.rs`)
- `ab03526efc` — sync: search project-external files in agent completions from
  a0fa6e1d38 (`crates/agent_ui/src/completion_provider.rs`)
- `07161038b0` — sync: reopen buffers in their language servers when a worktree
  root moves from 1a3f9de444 (`crates/worktree/src/worktree.rs`,
  `crates/project/src/{lsp_store,manifest_tree,worktree_store}.rs`,
  `crates/project/tests/integration/project_tests.rs`)
- `acf030d811` — sync: keep six absorbed files under their size ceilings
  (`crates/agent_ui/src/completion_provider.rs`,
  `crates/gpui_apple/src/text_system.rs`, `crates/gpui_windows/src/{platform,window}.rs`,
  `crates/languages/src/python.rs`, `crates/time_format/src/time_format.rs`,
  `crates/file_finder/src/file_finder.rs` and their new `*_tests.rs` siblings)
- `0996e78da5` — sync: bump the app to 1.33.0 from f5644237bc
  (`crates/zzz/Cargo.toml`, `Cargo.lock`)
- `7bdba549e3` — sync: document removing an external agent from c7f714d9e4
  (`docs/src/ai/external-agents.md`)
- `92a3d9d6c1` — sync: reject an empty remote server version reply from
  14f6074079 (`crates/remote/src/transport/ssh.rs`)
- `d0fa999768` — sync: show as many ref chips as the graph gutter fits from
  27c23f82ff (`crates/git_graph/src/git_graph.rs`)

`acf030d811` is gate maintenance the ports made necessary: `check file-size`
counts an inline `#[cfg(test)] mod tests` against the file, and six touched
files were already sitting at their recorded ceiling, so each test module moved
into the `*_tests.rs` sibling the gate skips. Two more ports brought their own
split with them — `lsp_store.rs`/`worktree.rs` with `07161038b0`,
`ssh.rs` with `92a3d9d6c1`, and `git_graph.rs` with `d0fa999768`. Per
`AGENTS.md`, a port that brings a file over the limit brings the split with it
rather than raising the ceiling.

## Per-Commit Narrative

### bd9596a682 — collab project transaction for language servers (C)

Rejected: the patch is in `crates/collab`, which this tree does not carry.

### 383727c80a — go-to-definition queries the selection start (B)

Ported `Editor::definition_query_offset`: an empty or reversed selection keeps
the cursor, and a forward selection steps back over the last selected
character, so selecting a word and asking for its definition no longer queries
the token after it. `go_to_definition_of_kind` uses it, and
`test_goto_definition_queries_symbol_under_selection` asserts the position sent
for five selection shapes.

Omitted: the picker half. Upstream routes `definition_locations_of_kind`
through the same helper, but this tree has no such function, so there is no
second caller to update.

### f0c12aa2b0 — toast notifications outside the app update (C)

Rejected: the commit adds `show_system_notification` and
`dismiss_system_notification` to `gpui::Platform` and implements them in a new
`gpui_windows/src/system_notifications.rs`. Neither the trait methods nor the
module exist here, and reinstating the whole surface to absorb one call-site
change is not an isolatable port.

### 1e928b8fb7 — absolute file-finder paths on Windows clients (B)

Ported the query half: the picker resolves the project's `PathStyle` before
spawning the search and asks it whether the parsed query is absolute, so a
Windows client connected to a Unix remote looks up `/tmp/example.log` as an
absolute path instead of falling back to the project index.

Omitted: the two upstream tests, which need `remote` and `headless`
dev-dependencies this crate does not carry; the Windows-local and
Windows-client-on-Unix-remote cases are recorded as NOT RUN. The local
`PathStyle::is_absolute` takes a `&str`, so the query path is converted lossily,
and the absolute-path check folds into the `did_resolve_abs_path` initializer to
keep the file inside its ceiling.

### ce4f619654 — no Windows system border around pop-ups (B)

The cherry-pick conflicted in `gpui_windows/src/{platform,window}.rs`, because
this tree moved `draw` into an `impl PlatformRenderTarget` block, so the change
was written against the local layout. `WindowsPlatform` now queries the OS build
number once through `util::windows_build_number` and threads it into every
window, a `WindowKind::PopUp` window clears `DWMWA_BORDER_COLOR` right after its
DWM dark mode is configured, and the two composition-attribute helpers gate on
the cached build number instead of calling `RtlGetVersion` per call.

Omitted: nothing.

### a0fa6e1d38 — project-external files in agent completions (B)

Ported the search half: `search_files` builds its candidate sets from
`visible_worktrees_and_single_files`, so a file opened from outside the project
now appears in `@file` results and not only in the recent section, and
`include_root_name` uses the same list.

Omitted: the upstream regression test, which needs `workspace` and
`theme_settings` dev-dependencies this crate does not carry; `file_finder`
already builds the same candidate set from the same accessor.

### 990565e563 — color glyphs from font tables (A)

Already equivalent: `crates/gpui_wgpu/src/cosmic_text_system.rs` has
`is_color_capable_font`, which reads the COLR, CBDT, sbix and SVG tables and is
consulted before a font is treated as monochrome. No local commit.

### 1a3f9de444 — reopen buffers when a worktree root moves (B)

`Worktree::update_abs_path_and_refresh` keeps the old root and emits
`Event::UpdatedRootAbsPath` when the absolute path actually changed. `LspStore`
subscribes to it and, for every open buffer in that worktree that is still
registered, sends `didClose` for the URI built from the old root and `didOpen`
for the current one, so a server no longer answers `UnknownDocument` after the
root is moved outside the editor. The two upstream integration tests carry over
and both fail without the event.

Omitted: nothing. Three local differences forced a hand port: `SanitizedPath`
naming, `LanguageServerStartMode::Automatic` in place of the upstream start-mode
argument, and a worktree-id filter through the `File` trait because this tree
has no `File::worktree` field. `worktree_store.rs` merges its two do-nothing
event arms to stay inside its budget.

### f5644237bc — bump to v1.33.0 (B)

`crates/zzz/Cargo.toml` moves to 1.33.0 and `Cargo.lock` follows, so this tree's
version tracks the upstream release it has absorbed up to. Only the version line
changes.

Omitted: nothing. Upstream edits `crates/zed/Cargo.toml`, which this tree does
not carry.

### c7f714d9e4 — removing an external agent (B)

Added a "Remove an External Agent" section between the custom-agent
instructions and the debugging section, naming both trash-icon tooltips the
settings UI shows (`Remove Registry Agent`, `Remove Custom Agent`) and stating
that removal deletes the `agent_servers` entry without uninstalling the agent's
tools or signing the user out.

Omitted: nothing. Upstream places the section before `## Common Agents`, which
this tree does not have, so it follows `### Custom Agents` instead.

### 1b4de943e0 — Pyrefly out of the `...` wildcard (A)

Clean cherry-pick. `PyreflyLspAdapter` now overrides `is_opt_in_for`, so the
`"..."` wildcard no longer starts it; the trait default already exists here.

### ac5625d581 — macOS Quick Look in the project panel (C)

Rejected: the commit adds a Quick Look preview surface to the macOS platform
layer plus a 310-line `objc2` implementation behind it. This tree has no such
API, and a Linux host cannot compile or exercise the result, so the port could
not be verified even if the API were reconstructed.

### 1dc3387568 — git blame for non-UTF-8 files (C)

Rejected: the fix calls `decode_text` from `crates/file_content`, which is
absent here, and the local `language/src/file_content.rs` has no equivalent
decoder to route blame text through.

### a95b361b22 — ChatGPT Subscription model discovery retry (C)

Rejected: the retry wrapper lives in the ChatGPT subscription provider, a
commercial surface this tree removes.

### aa63306ff9 — open-in-active-pane with a multibuffer open (A)

Already equivalent: the upstream bug is that `ItemHandle::project_path` returns
the file under a multibuffer's cursor, so `update_all_pane_matches`
deduplicates the multibuffer away. The local `Item::project_path` default
returns `None` unless `buffer_kind` is `ItemBufferKind::Singleton`, and
`single_file_project_path` narrows the same way, so the dedup already skips
multibuffers. A trial port of the upstream test failed on its
`project_path` equality assertion for exactly that reason (`None` against
`Some(ProjectPath { .. })`), and the trial was reverted; nothing from this
commit remains in the tree.

### 27c23f82ff — ref chips that fit the gutter (B)

`fitting_ref_count` decides how many ref chips a row can show from measured
device-pixel widths, `prioritize_head_ref` moves the checked-out branch first,
and `render_fitting_ref_chips` runs inside a `container_query` so a row
re-renders its chips against the gutter width it actually got, ending with the
`+N` badge for whatever did not fit. The unit tests for the fitting loop and the
head-ref ordering carry over.

Omitted: the drawing test. It measures chips through `debug_selector` ids the
local chip elements do not emit and asserts widths in a replaced window root;
the arithmetic it would cover is what the ported unit tests check. The port also
drops upstream's `show_connector` flag, because this graph always draws the
connector after the chips.

### 80d66a3b03 — git panel list keybindings (C)

Rejected: the patch moves the git panel's list key handling behind a new
interaction-state type, touching 1,714 lines of a file that is 8,445 lines here
against upstream's 20,432. The surrounding structure has diverged too far for
the change to be lifted out on its own.

### 0c0ff09881 — sized `CTFont` reuse (B)

The clean pick conflicted on the state struct, so it was written against the
local layout. `AppleTextSystemState` keeps the sized `CTFont` for each
`(FontId, size)` pair in `sized_fonts`, so `layout_line` stops rebuilding a
CoreText font — and its glyph advance cache — for every run of every line. The
cache clears once it reaches `MAX_SIZED_FONTS`, because a font size can animate,
and the two upstream tests carry over.

Omitted: nothing. Two local differences forced the hand port: this tree's
`AppleTextSystemState` uses `HashMap` where upstream has `FxHashMap`, and
`FontRun` here carries `font_style` and `font_weight`, so the tests build full
literals. macOS-only: inspected, never executed on this Linux host.

### 14f6074079 — missing server binary behind exit status 0 (B)

`server_binary_responded` treats a zero exit status with empty output as a
missing binary, because some SSH servers report success for every command
(Tailscale SSH on macOS), and `ensure_server_binary` now runs the version query
through it before trusting the reported version. Its unit test carries over.

Omitted: nothing. This tree already asks the binary for its version once and
compares it rather than only testing the exit status, so the helper takes a
`&Result<String>` and the borrow threads into that comparison.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo check --locked -p editor --tests`, after `383727c80a`
- PASS `cargo test --locked -p editor --lib
test_goto_definition_queries_symbol_under_selection` — 1 passed
- PASS `cargo check --locked -p file_finder --tests`, after `1e928b8fb7`
- PASS `cargo test --locked -p file_finder --lib absolute` — 1 passed
- PASS `cargo check --locked -p file_finder --tests` and `cargo test --locked
-p file_finder --lib` — 84 passed, after the ceiling trim
- PASS `cargo check --locked -p agent_ui`, after `a0fa6e1d38`
- PASS `cargo test --locked -p agent_ui --lib completion_provider` — 8 passed,
  after its test module moved out
- PASS `cargo check --locked -p project --tests`, after `1a3f9de444`
- PASS `cargo test --locked -p project --test integration test_moving_` — 2
  passed, both new worktree-root tests
- PASS `cargo test --locked -p project --lib` — 75 passed, 1 ignored, after its
  test module moved out
- PASS `cargo test --locked -p worktree --lib` — 9 passed
- PASS `cargo test --locked -p time_format --lib` — 27 passed
- PASS `cargo test --locked -p languages --lib python` — 18 passed
- PASS `cargo test --locked -p remote --lib ssh` — 22 passed, including
  `test_server_binary_must_print_its_version`
- PASS `cargo test --locked -p git_graph --lib` — 29 passed, including
  `test_ref_prefix_fitting` and `test_ref_primary_preserves_remaining_order`
- PASS `cargo check --locked -p editor -p file_finder -p agent_ui -p project
-p remote -p git_graph -p worktree -p time_format -p languages --tests`, after
  all ports and splits
- PASS `cargo metadata --locked --offline` after the version bump
- PASS `cargo xtask check file-size` — it failed on every touched file that sat
  at its ceiling before the splits and passes after them
- PASS `cargo fmt --all -- --check`
- PASS `git diff --check`
- CONFLICT `git cherry-pick -x -s ce4f619654` in
  `crates/gpui_windows/src/{platform,window}.rs`; aborted, ported as B.
- CONFLICT `git cherry-pick -x -s 0c0ff09881` in
  `crates/gpui_apple/src/text_system.rs`; aborted, ported as B.
- CONFLICT `git cherry-pick -x -s aa63306ff9` in
  `crates/tab_switcher/src/tab_switcher.rs`; aborted, and the trial port was
  reverted after `cargo test --locked -p tab_switcher --lib
test_open_in_active_pane_lists_multibuffer_and_its_files` showed the local tree
  already behaves correctly.
- NOT RUN for this batch `cargo xtask clippy`, `cargo nextest run --workspace`,
  and the macOS/Windows runtime checks. The lint gate is not host-bound; it was
  run at the 2026-12-07 branch tip and passes there, and the two lints it
  caught in this batch's ports are fixed in that tip. `gpui_apple` and
  `gpui_windows` were never compiled, and the pop-up border, Quick Look path,
  Windows absolute-path query and Tailscale SSH behaviour were inspected rather
  than executed.

---
title: Upstream Sync 2026-12-01
description: Selective Zed upstream sync, thirty-one commits after 8819060897.
---

# Upstream Sync 2026-12-01

## Scope

- Local base: `sync/upstream-2026-12-01` from `main` at `a23384f812`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `88190608971aeb627a0e573b05bc503b4c0cb30c`
- Reviewed range: `8819060897..b9424ad2ec`, 31 commits, oldest first
- New reviewed baseline: `b9424ad2ec1bb7d4935d2a167312b91fdd17ab82`
- Live head at query time: `b9424ad2ec1bb7d4935d2a167312b91fdd17ab82`
- Remaining after this batch: 0

The window is gpui text and window plumbing, the settings-profile picker,
database migration handling, and a tail of commercial-surface commits. Ten
commits needed a port because this tree had already diverged: `gpui` splits
`window.rs` into `window/methods.rs`, the editor never absorbed the
runnable-task-status map, and `BookmarkStore` lives in `crates/project`.
Sixteen are rejected, most because they build on surfaces this tree removed
(Zed Cloud plans, hosted-model pricing, LLM tokens, `sandbox_linux`) or on
files that were never absorbed (`native_view.rs`, `diff_buffer_list.rs`).

Five unrelated commits on this branch —
`2d79f1360e`, `8399e30698`, `b69bbd908e`, `1885a22aa1` and `127917f8c2` —
are local shader-backend work committed concurrently by another session, not
part of this batch and not described here.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                            |
| ---------- | ----- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------- |
| 88e9dce0e4 | A     | 368622c1f8   | Prevents terminal text jitter while the panel resizes. Clean pick.                                                                     |
| 9c31b31d66 | B     | 178f68ba16   | Previews the original theme while alt is held in both theme selectors. Payload below.                                                  |
| 42c776f3be | C     | --           | Adds a name to the community-champion list in `.github/workflows/pr_issue_labeler.yml`; this tree has no such workflow.                |
| a6e2476913 | C     | --           | Keeps terminal permission actions visible for long commands; this tree's `thread_view` was rewritten and has no tool header.           |
| 9f2b32cf31 | B     | b476c30ed3   | Preserves grapheme clusters when truncating a line. Payload below.                                                                     |
| a733bee245 | B     | 33d86c784f   | Attributes borrow-diagnostic panics to the update caller. Payload below.                                                               |
| e442ac5b7d | C     | --           | Needs wgpu 30.0.2 for transparent WebGPU surfaces; this tree vendors wgpu 29.0.4, which advertises only opaque alpha modes.            |
| 60de3892e8 | C     | --           | Native notifications for agent and terminal threads; the notification surfaces and their UI do not exist here.                         |
| 66f903806b | C     | --           | Adds negation patterns to `crates/sandbox_linux`; the crate is not in this tree.                                                       |
| 1dcf2e7fab | C     | --           | Stops reporting every git failure as dubious ownership; the trait change spans three backends and four diverged `git_ui` files.        |
| 5e0441335b | B     | f4eea00d4e   | Falls back to memory when a newer release migrated the database. Payload below.                                                        |
| 579a992fa0 | C     | --           | Reduces `gpui`'s workspace dependencies for extraction as a standalone crate; 14 of 71 files are absent, including the module it adds. |
| 7c1eaaa367 | C     | --           | Uses four-space tab intervals in the Apple and Windows text systems; both files diverged past the patch and neither compiles here.     |
| 90044a9685 | C     | --           | Adds the Delta plans to the Zed Cloud plan enum, which this tree removes.                                                              |
| cbe7f44373 | B     | 8cf6ad2f89   | Applies settings profiles only on confirmation. Payload below.                                                                         |
| 7bd9ab53a1 | A     | 1d5b9d1cc2   | Fixes a panic when surface configuration runs out of memory. Clean pick.                                                               |
| 7ac54b3549 | C     | --           | Shows staged or unstaged diffs in the solo diff view; needs `diff_buffer_list.rs` and a `git_panel` this tree rewrote.                 |
| 3ee90a2278 | A     | 0153f93502   | Keeps Chrome open when debug targets exit. Clean pick.                                                                                 |
| b2b7331710 | C     | --           | Reprices Gemini 4 Argon in the hosted-model table; this tree has no hosted-model documentation.                                        |
| eadffde6e9 | C     | --           | Deletes dead code, orphaned files and unused config across 58 paths; 17 do not exist here and the rest conflict file by file.          |
| 356a43efb8 | B     | 35ae5ebed3   | Adds `App::set_restart_arguments`. Payload below.                                                                                      |
| 6a55b1cc65 | B     | f94803971d   | Shares one display snapshot with gutter breakpoint and bookmark rendering. Payload below.                                              |
| 9a1128236c | C     | --           | Skips the LLM token on the Zed Free plan; `llm_token.rs` and the cloud provider do not exist here.                                     |
| 48293a780e | C     | --           | Routes mouse presses over native views by hitbox rules; this tree has no `native_view.rs`.                                             |
| 55fd8046c7 | C     | --           | Removes orphaned prompt templates and stale config across 39 paths; 14 do not exist here and the rest conflict file by file.           |
| 60852b679a | B     | d63da2b7dd   | Syncs system window tab groups when a window becomes active. Payload below.                                                            |
| 824b0f1825 | B     | eadbb46370   | Uses MSIX PowerShell execution aliases for shell discovery. Payload below.                                                             |
| 9375f21c2d | A     | 4a6f39479a   | Documents that `diagnostics` is user-settings only. Clean pick.                                                                        |
| 65ca41bc48 | A     | d165fa6d55   | Fixes `key_path` shadowing for deeply nested short keys. Clean pick.                                                                   |
| bedb37f6da | C     | --           | Fixes GPU sprite atlas leaks for images and animations; a 2,304-line rework across the window API and all three GPU backends.          |
| b9424ad2ec | B     | 3a3dfb5967   | Places each glyph from an anchor when painting a line. Payload below.                                                                  |

Totals: five `A` landed, ten `B`, sixteen `C`.

## Applied Work

- `88e9dce0e4`, `7bd9ab53a1`, `3ee90a2278`, `9375f21c2d` and `65ca41bc48` used
  `git cherry-pick -x -s` and kept the upstream patches intact.
- `9c31b31d66`, `9f2b32cf31`, `a733bee245`, `5e0441335b`, `cbe7f44373`,
  `356a43efb8`, `6a55b1cc65`, `60852b679a`, `824b0f1825` and `b9424ad2ec` are
  ports with the payload below. Each began as a dry-run pick and every one of
  them conflicted; three also referenced code this tree does not carry.
- The sixteen `C` commits changed no local file.
- Eighteen files the ports pushed past their `file-size` ceiling were split
  instead of re-baselined: thirteen moved their inline `#[cfg(test)] mod tests`
  block into the sibling `*_tests.rs` the gate skips, and five had a module
  filed out of them. No number in
  `tooling/xtask/src/tasks/check/file_size_baseline.tsv` moved.
- `cargo xtask check gpui-api --bless` recorded the four snapshot changes the
  picks and ports made to `gpui`'s exported surface.
- No named upstream remote was created and no pull request was opened; the
  branch landed on `main` as a fast-forward push.

## Per-Commit Narrative

### 9c31b31d66 — alt preview in the theme selectors (B)

Retained: holding alt renders the original theme in the icon-theme and theme
selectors and releasing it restores the highlighted one, driven by the new
`ThemeSelector::toggle_preview` and `IconThemeSelector::toggle_preview`
listeners on `picker::TogglePreview`.

Omitted: nothing. The port keeps this tree's `i18n::tr` fallbacks, drops the
`cx` parameter upstream passes into `render_compare_button` (this tree's
version reads it from the delegate), uses `upgrade()` where upstream calls
`log_err`, and sets `vim_mode: false` in the ported test fixtures.

### 9f2b32cf31 — grapheme-safe truncation (B)

Retained: `LineWrapper::truncate` computes a `truncation_range` that ends on a
grapheme boundary and `truncate_runs` clips each run to it, so a truncated line
never splits a cluster.

Omitted: nothing; the conflict was the local helper layout, not behaviour.

### a733bee245 — borrow diagnostics attribution (B)

Retained: `#[track_caller]` on the entity-update entry points, so a borrow
diagnostic panic reports the update caller instead of the internals of
`EntityMap`.

Omitted: nothing; the conflict was the surrounding local comments.

### 5e0441335b — database migrated by a newer release (B)

Retained: `Connection::migrate` raises `UnknownMigrationsError` when a domain
has completed migrations this binary does not know and at least one of them is
not additive, `open_db` records `FileDbFailure::NewerVersion` instead of
silently reusing the file, and the workspace notification tells the user to
update before anything is saved. Additive migrations still let an older binary
keep writing.

Omitted: `workspace_error`/`WorkspaceError` and the `auto_update::Check` action
move do not exist in this tree, so both notifications stay on
`MessageNotification` with `i18n::tr` fallbacks added to `en.json` and
`zh-CN.json`, and "Check for Updates" is not offered; the "File an Issue"
button is kept for both failures. `crates/db/src/db.rs` also keeps the local
migration-order tests that upstream's hunk context would have dropped, and
`crates/sqlez/Cargo.toml` gains `thiserror`, which the new error type needs.

### cbe7f44373 — settings profiles only on confirmation (B)

Retained: moving through the settings profile picker previews each profile in
memory and only writes `settings.json` on confirm, `toggle_preview` serves the
explicit `picker::TogglePreview` action, and dismissal rolls the previewed
profile back. The keymaps move `TogglePreview` into the
`(Picker && with_preview) > Editor` context. `SettingsProfile` replaces the
local `Option<String>` list.

Omitted: nothing; the conflicts were the local `i18n::tr` import and the local
`w(rems(22.))` on the selector's root, both kept.

### 356a43efb8 — restart arguments at runtime (B)

Retained: `App::set_restart_arguments` replaces the arguments collected by
`Application::with_restart_arguments` before the next `restart()`, and
`test_restart_arguments_can_be_set_after_launch` overrides a launch argument
and asserts the override reaches the platform restart.

Omitted: nothing. The conflict was the tail of the test module: this tree has
no `missing_glyph` helper, so only the new test is taken, with the local
`zzz://` scheme and `log_err` on `restart()` to match the neighbouring test.

### 6a55b1cc65 — one display snapshot for gutter decorations (B)

Retained: `active_run_indicators` and `active_breakpoints` take an
already-computed `Range<Point>` instead of converting `DisplayRow`s to points
themselves, `active_bookmarks` and `gutter_context_menu` take the caller's
`&EditorSnapshot`, and both breakpoint and bookmark lookups return early when
their store is empty. `BreakpointStore::is_empty` and a matching
`BookmarkStore::is_empty` (added to `crates/project/src/bookmark_store.rs`,
where this tree keeps that type) back those fast paths.
`set_gutter_context_menu` builds the snapshot once with
`self.snapshot(window, cx)` and passes it to the menu.

Omitted: the runnable-task-status pieces. Local `RunnableData` has no
`task_status` map, no `RunnableTaskStatus` and no
`runnable_task_key_for_display_row` — those came from a commit outside this
range — so the `clear_runnable_task_status` block and the `display_row`
parameter that existed only to feed it are dropped, and
`crates/editor/src/runnables.rs` is left untouched.

Correction: the first version of this port resolved the upstream conflict
markers inside the conflict-view fixture of
`test_row_highlights_for_empty_conflict_side_after_edit` as well as around it,
which turned the fixture into bare text and failed the test. The fixture keeps
its `<<<<<<<`/`=======`/`>>>>>>>` lines; the port carries no resolved-marker
text.

### 60852b679a — system window tab groups (B)

Retained: `SystemWindowTabController::sync_tab_group` replaces the recorded
group containing the platform's tabs, preserving both `last_active_at` and the
user's drag order among tabs that were already grouped, and it runs when a
window becomes active and `tabbed_windows()` reports a group.
`next_tab_group_id` replaces `tab_groups.len()` and the duplicated
`keys().max()` so a group removed from the middle of the map cannot have its id
reused. The three upstream tests cover merging, splitting, drag order, and
adding a tab after a sync.

Omitted: nothing. The activation handler lives in
`crates/gpui/src/window/methods.rs` here rather than in `window.rs`, so the
call site sits in the local `on_active_status_change` closure.

### 824b0f1825 — `pwsh-preview` shell kind (B)

Retained: `ShellKind::new` maps `pwsh-preview` to `ShellKind::Pwsh` when the
host is Windows, so a PowerShell Preview MSIX install is quoted and labelled
like stable PowerShell, and on Unix the same name stays `Posix`. Tests cover
the case-insensitive Windows match, the WindowsApps alias path, the Unix
negative case, and argument quoting parity with `pwsh.exe`.

Omitted: the `gpui_util` half of the commit. This tree has no
`gpui_util::get_powershell`; shell discovery still lives in
`crates/util/src/shell.rs`, which already resolves the MSIX alias.

### b9424ad2ec — anchor glyph painting (B)

Retained: `paint_line` and `paint_line_background` place each glyph at
`anchor_x + (glyph.position.x - anchor_position)` and re-anchor after a wrap, so
a line of thousands of glyphs no longer drifts in f32.

Omitted: the added `test_underline_stays_on_its_glyph_on_long_lines` test and
the `underline_test_line`/`with_glyph_advance` helpers it uses. This tree has
no `with_glyph_advance` glyph-advance override, so the test-only half cannot
compile here.

### 42c776f3be — community champion list (C)

Rejected: the commit adds one handle to the `champions` array in
`.github/workflows/pr_issue_labeler.yml`. That workflow is not in this tree, so
there is no list to update.

### a6e2476913 — terminal permission actions for long commands (C)

Rejected: the change pins `TerminalToolHeader`'s permission buttons while a
long command streams. This tree rewrote
`crates/agent_ui/src/conversation_view/thread_view.rs` (10,380 lines here
against 16,245 upstream) and carries no `TerminalToolHeader` or `conversation_view.rs`
split, so the changed code has no counterpart to change.

### e442ac5b7d — transparent WebGPU window backgrounds (C)

Rejected: honouring a transparent window background needs wgpu's
`CompositeAlphaMode::PreMultiplied` on the WebGPU surface, which arrived in
wgpu 30.0.2 (wgpu#10507). This tree vendors wgpu 29.0.4 under `vendor/wgpu`,
and `vendor/wgpu/wgpu/src/backend/webgpu.rs` advertises only
`CompositeAlphaMode::Opaque`, so the behaviour cannot be kept. Bumping the
vendored revision is a separate decision that also carries the Vulkan
surface-drop and WebGL resize fixes upstream keeps pinned.

### 60de3892e8 — native notifications for agent and terminal threads (C)

Rejected: the commit adds `crates/agent_ui/src/system_notifications.rs` and
`crates/agent_ui/src/ui/agent_notification.rs` and wires them through
`agent_panel`, `conversation_view` and a new `agent` settings section. None of
those files exist here, and `conversation_view` itself was rewritten.

### 66f903806b — sandbox negation patterns (C)

Rejected: `crates/sandbox_linux` is not in this tree, so there is no policy
type to extend with negated-suffix patterns.

### 1dcf2e7fab — dubious-ownership reporting (C)

Rejected: the commit changes `GitRepository::check_access` from
`Result<()>` to `Result<GitAccess>` and threads the new enum through
`RealGitRepository`, `fake_git_repo`, `git_store`, `git_panel` and
`branch_picker`. This tree has a third implementation, the local-only
`FossilRepository` in `crates/git/src/fossil.rs`, and the two large consumers
have diverged by whole rewrites — `crates/git_ui/src/git_panel.rs` is 11,831
lines here against 18,890 upstream,
`crates/project/src/git_store.rs` 11,217 against
14,313 — so the signature change cannot be isolated from the surrounding
rewrite.

### 579a992fa0 — reduce `gpui`'s workspace dependencies (C)

Rejected: the commit exists to let `gpui` be extracted as a standalone crate.
It creates `gpui_util::collections` and rewrites imports across 71 files, and
14 of those files are absent here, including `crates/gpui/src/window/native_view.rs`,
`path_winding.rs`, `window/a11y.rs` and the Apple, Windows and web
`system_notifications` modules. This tree builds the whole workspace, so the
decoupling has no consumer, and applying the surviving 57 import rewrites
without the missing modules would leave `gpui` in a mixed state that no compile
here would catch.

### 7c1eaaa367 — four-space tab intervals on Apple and Windows (B/C split: rejected) (C)

Rejected: the commit expresses native tab stops as four space widths in
`crates/gpui_apple/src/text_system.rs` and
`crates/gpui_windows/src/direct_write.rs` and caches the interval per font and
size. Both files have diverged far past the patch — the Apple file differs from
the commit's parent by 507 insertions and 234 deletions, the Windows file by
1,382 and 342 — and neither backend can be compiled on this Linux host for
either the parent or the port. A rewrite of both shaping paths could not be
verified at all, so this stays unabsorbed rather than landing as guesswork.

### 7ac54b3549 — staged or unstaged diffs in the solo diff view (C)

Rejected: the commit threads a new `DiffBase` through
`SoloDiffView::open_or_focus` and reworks the toolbar, the hunk renderer and the
display buffer selection. It relies on
`crates/project/src/git_store/diff_buffer_list.rs`, which this tree does not
carry, and `crates/git_ui/src/git_panel.rs` here is 11,831 lines against
upstream's 19,089 at that commit, so the 199 lines of panel changes have no
context to land in.

### b2b7331710 — Gemini 4 Argon pricing (C)

Rejected: the commit edits the hosted-model price table in
`docs/src/account/zed-hosted-models.md`. This tree has no `docs/src/account`
directory; the hosted-model surface is one of the commercial surfaces
`script/check-philosophy` keeps out.

### eadffde6e9 — dead code and orphaned files (C)

Rejected: the commit deletes unused code, files and config entries across 58
paths. Seventeen of those paths do not exist here, and the remainder conflict
because the local files diverged, so the sweep cannot be applied as a unit.
Applying only the hunks that still apply would delete live local code in some
files while leaving the sweep half-finished in others.

### 9a1128236c — LLM token on the Zed Free plan (C)

Rejected: the change lives in `crates/client/src/llm_token.rs` and
`crates/language_models/src/provider/cloud.rs` and gates on
`UserStore::is_on_free_plan`. Neither file exists here, and the plan gate is
part of the commercial surface this tree removes.

### 48293a780e — mouse presses over native views (C)

Rejected: the commit routes presses through the hitbox rules inside
`crates/gpui/src/window/native_view.rs` and its macOS counterpart. Both files
are absent from this tree, which never absorbed the native-view layer.

### 55fd8046c7 — orphaned templates and stale config (C)

Rejected: the commit deletes prompt templates, config entries and unused
helpers across 39 paths. Fourteen do not exist here, and the surviving hunks
conflict file by file for the same reason as `eadffde6e9`: the deletions are
keyed to upstream's file contents, not to this tree's.

### bedb37f6da — GPU sprite atlas memory leaks (C)

Rejected: the commit reworks the atlas API end to end — 763 changed lines in
`crates/gpui/src/window.rs`, 101 in `platform.rs`, 580 in
`gpui_wgpu/src/wgpu_atlas.rs`, 445 in `gpui_apple/src/metal_atlas.rs`, 154 in
`gpui_windows/src/directx_atlas.rs` and 426 in `image_viewer.rs`. The dry-run
pick conflicted 13 times in the wgpu atlas, 9 times in the Metal atlas and 7
times in the DirectX atlas, and the Metal and DirectX backends cannot be
compiled on this host, so no partial port could be verified. The leak stays
unabsorbed.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo check --locked -p sqlez -p db -p workspace`, after `5e0441335b`
- PASS `cargo check --locked -p gpui_wgpu`, after `7bd9ab53a1`
- PASS `cargo check --locked -p settings_profile_selector`, after `cbe7f44373`
- PASS `cargo check --locked -p dap -p dap_adapters -p debugger_ui`, after `3ee90a2278`
- PASS `cargo check --locked -p editor`, after `6a55b1cc65`
- PASS `cargo test --locked -p gpui --lib` — 309 passed
- PASS `cargo test --locked -p gpui text_system` — 45 passed
- PASS `cargo test --locked -p gpui restart` — 2 passed
- PASS `cargo test --locked -p gpui sync_tab_group` and
  `cargo test --locked -p gpui test_add_tab_after_sync` — 3 passed
- PASS `cargo test --locked -p sqlez` — 26 passed
- PASS `cargo test --locked -p db` — 12 passed, including
  `test_db_migrated_by_newer_version`
- PASS `cargo test --locked -p settings_profile_selector` — 7 passed
- PASS `cargo test --locked -p debugger_ui test_parent_session_can_survive_last_child_terminating`
- PASS `cargo test --locked -p util shell` — all shell tests passed, including
  the new `test_pwsh_preview_windows_argument_quoting`
- PASS `cargo test --locked -p editor bookmark` — 17 passed
- PASS `cargo test --locked -p editor breakpoint` — 4 passed
- PASS `cargo test --locked -p project bookmark` — 19 passed
- PASS `cargo check --locked -p zzz`
- PASS `cargo test --locked -p <crate> --lib` for `util` (140 passed),
  `settings_json` (11), `theme_selector` (9), `settings_profile_selector` (7),
  `debugger_ui` (74), `terminal_view` (75), `project` (75), `gpui` (309) and
  `workspace` (263) after the file splits
- PASS `cargo test --locked -p editor --lib` after the splits — 968 passed,
  including `test_row_highlights_for_empty_conflict_side_after_edit` with its
  fixture restored
- PASS `cargo xtask clippy` over the thirteen touched crates, including the
  workspace `typos` and `cargo-machete` passes
- PASS `cargo xtask check all` (29 of 29 checks)
- PASS `cargo xtask check file-size` and `cargo xtask check todos` after
  splitting the eighteen files the ports grew past, with no ceiling in the size
  baseline moved; `todos` moved one marker row to `gutter_decorations.rs` and
  one to `breakpoints_in_file.rs`
- PASS `cargo xtask check locale-keys` and `cargo xtask check locale-fallbacks`
- NOT RUN macOS and Windows runtime behaviour: this host is Linux, so the
  window tab-group sync against a real macOS tab strip, the Apple and Windows
  text backends, and the Windows PowerShell discovery path were inspected but
  not executed.

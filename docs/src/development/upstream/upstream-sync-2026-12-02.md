---
title: Upstream Sync 2026-12-02
description: Selective Zed upstream sync, twenty commits after b9424ad2ec.
---

# Upstream Sync 2026-12-02

## Scope

- Local base: `sync/upstream-2026-12-02` from `main` at `7f0f21abfc`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `b9424ad2ec1bb7d4935d2a167312b91fdd17ab82`
- Reviewed range: `b9424ad2ec..1a3f9de444`, 29 commits, oldest first; this
  batch triages the first 20, through `5a182ce1a0`
- New reviewed baseline: `5a182ce1a0a028381019250001fa11f9131d9f1b`
- Live head at query time: `1a3f9de444956e28a311aba3ed87ccc0086626eb`
- Remaining after this batch: 9 — `bd9596a682`, `383727c80a`, `2a1fed50ce`,
  `f0c12aa2b0`, `1e928b8fb7`, `ce4f619654`, `a0fa6e1d38`, `990565e563`,
  `1a3f9de444`

Five commits needed a port: a GPUI tooltip that outlived its element, a commit
editor layout that could be both expanded and collapsed, vtsls indentation for
import organization, an audio output stream that never closed, and
show-document scrolling that recentered the view for an on-screen target. One
commit is already equivalent here — `async-tar` is at 0.7 with `async-std`
gone from the workspace. The other fourteen are rejected, most because they
build on surfaces this tree does not carry (`google_ai`, `call_hierarchy`,
`sandbox`, `sandbox_linux`, Zed Cloud plan fields) or on upstream's own
crates.io publishing tooling, which this tree replaces with its own xtask
task.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                                                                          |
| ---------- | ----- | ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 68f99572b0 | C     | --           | Deserializes a Google AI response whose role is missing; this tree has no `crates/google_ai` provider.                                                                                               |
| 6e4a512d3c | C     | --           | Fixes an empty icon in the outline panel's directory row; the local panel has no folder indicator setting and no two-slot chevron layout.                                                            |
| 73cbec34cb | C     | --           | Rewrites `BoundsTree` as a self-balancing SIMD structure; the local `crates/gpui/src/bounds_tree.rs` is a 469-line local-original type, so the rewrite cannot be isolated.                           |
| 95d025b54f | C     | --           | Measures auto-height editors only when their rows change; needs `Window::request_keyed_measured_layout`, which this tree lacks with `79af38b26c`.                                                    |
| b4f9ffe2bd | C     | --           | Removes a started-at field from `PlanInfo`; the plan module and that field are absent here.                                                                                                          |
| 0f03b8cc58 | C     | --           | Cross-compiles Windows release builds against precompiled shaders; `GPUI_SHADERS_BYTES` has no caller here because `tooling/xtask/src/tasks/build/msvc.rs` builds Windows natively.                  |
| 4310129d93 | C     | --           | Adds a GPUI release plan to upstream's xtask; this tree keeps its own release tooling in `tooling/xtask/src/tasks/publish_gpui.rs`.                                                                  |
| 577a26b78a | C     | --           | Adds a GPUI xtask subcommand that edits crate manifests for release; same reason as `4310129d93`.                                                                                                    |
| 4a7dfe08d4 | C     | --           | Adds the GPUI publishing workflow to upstream CI; same reason as `4310129d93`.                                                                                                                       |
| 9393b686a1 | B     | a82ac2d0d4   | Keeps a tooltip anchored to its element across scrolls. Payload below.                                                                                                                               |
| cdabdc5985 | B     | 326f3a465b   | Tracks the commit editor layout as one state. Payload below.                                                                                                                                         |
| 1b88c16c8d | C     | --           | Marks buffers invalid after a server restart, but the refresh it plugs into diverged: upstream re-queries on every server registration, while this tree returns a conditional reason (`da3887d10e`). |
| 88ee8d15a1 | C     | --           | Stops endless `call_hierarchy` prepare requests; this tree has no `crates/call_hierarchy`.                                                                                                           |
| 788005751b | B     | 6890f0ace3   | Gives vtsls the workspace indentation settings. Payload below.                                                                                                                                       |
| a446e3572e | C     | --           | Generates synthetic IPv6 addresses in the Linux sandbox; this tree has no `crates/sandbox_linux`.                                                                                                    |
| c7bb7fe2f8 | B     | ba346e422f   | Closes the audio output stream after an idle timeout. Payload below.                                                                                                                                 |
| 6803760876 | A     | --           | Updates `async-tar` to 0.7; already equivalent here at 0.7 with no `async-std` dependency.                                                                                                           |
| c016feb790 | B     | c0e62a59b4   | Restores right-biased cursor movement for on-type formatting. Payload below.                                                                                                                         |
| e09d1f018f | C     | --           | Fixes the community PR board for popular PRs; this tree has no `script/github-community-pr-board.py`.                                                                                                |
| 5a182ce1a0 | C     | --           | Skips PSEC-unsupported fixed drives on Windows; this tree has no `crates/sandbox`.                                                                                                                   |

## Applied Work

- `a82ac2d0d4` — sync: keep tooltips anchored to their element across scrolls
  from 9393b686 (`crates/gpui/src/elements/div.rs`)
- `326f3a465b` — sync: track the commit editor layout as one state from
  cdabdc59 (`crates/git_ui/src/git_panel.rs`)
- `6890f0ace3` — sync: give vtsls the workspace indentation settings from
  788005751b (`crates/languages/src/vtsls.rs`, `crates/languages/Cargo.toml`)
- `ba346e422f` — sync: close the audio output stream after it goes idle from
  c7bb7fe2f8 (`crates/audio/src/audio_pipeline.rs`, `crates/audio/Cargo.toml`)
- `c0e62a59b4` — sync: keep show-document scrolling minimal when the target is
  visible from c016feb790 (`crates/editor/src/items.rs`,
  `crates/editor/src/editor_tests.rs`)
- `79ffcc847f` — sync: keep four absorbed files under their size ceilings
  (`crates/gpui/src/elements/div.rs`, `crates/editor/src/items.rs`,
  `crates/git_ui/src/git_panel.rs`, `crates/audio/src/audio_pipeline.rs` and
  their new `*_tests.rs` siblings)

The five ports are the substance of the batch. The sixth commit is gate
maintenance they made necessary: `check file-size` counts an inline
`#[cfg(test)] mod tests` against the file, and four of the touched files were
already sitting at their recorded ceiling, so each test module moved into the
`*_tests.rs` sibling the gate skips. Per `AGENTS.md`, a port that brings a file
over the limit brings the split with it rather than raising the ceiling.

## Per-Commit Narrative

### 68f99572b0 — Google AI response without a role (C)

Rejected: the patch lives in `crates/google_ai`, which does not exist in this
tree. There is no Google AI adapter to fix.

### 6e4a512d3c — outline panel folder chevron (C)

Rejected: the commit adds a folder indicator setting and a two-slot
chevron-plus-icon row to the outline panel. The local
`crates/outline_panel` is 8,285 lines to upstream's 13,625 and exposes only
`file_icons` and `folder_icons`; there is no indicator setting, and the row it
patches is not the row this tree renders.

### 73cbec34cb — self-balancing `BoundsTree` (C)

Rejected: the commit replaces the structure wholesale — 1,212 upstream lines
grow to 1,577 with SIMD node splitting. The local
`crates/gpui/src/bounds_tree.rs` is a 469-line local-original type with a
different shape, so the new invariants cannot be grafted on incrementally and
the rewrite would have to be absorbed as a whole.

### 95d025b54f — measured layout for auto-height editors (C)

Rejected: the patch calls `Window::request_keyed_measured_layout`, which
arrives with `79af38b26c`. That commit is already in the rejection ledger
under `absent-api` from the 2026-11-27 batch, so the API this commit builds on
is not available.

### b4f9ffe2bd — `PlanInfo` trial field (C)

Rejected: `crates/cloud_api_types` here contains only `cloud_api_types.rs`,
`extension.rs` and `known_or_unknown.rs`. There is no `plan.rs` and no
`delta_trial_started_at` or `trial_started_at` surface anywhere in the tree.

### 0f03b8cc58 — precompiled shaders for Windows cross-builds (C)

Rejected: the commit threads `GPUI_SHADERS_BYTES` through the Windows GPUI
backend so a release build can embed shaders built on another host. Nothing in
this tree references that symbol: ZZZ builds Windows releases natively through
`tooling/xtask/src/tasks/build/msvc.rs`, so the cross-compile path it enables
does not exist.

### 4310129d93, 577a26b78a, 4a7dfe08d4 — GPUI crates.io publishing (C)

Rejected: the three commits add upstream's publishing plan, a manifest
rewriter and the CI workflow that cuts GPUI to crates.io. ZZZ keeps its own
`tooling/xtask/src/tasks/publish_gpui.rs` instead, the same call recorded for
`fcee4a5a` under `upstream-infra`.

### 9393b686a1 — tooltip anchored to its element (B)

Ported: `prepaint` records the hitbox bounds, clipped by the content mask, on
`InteractiveElementState`, and the hover check inside the tooltip listener
reads that recorded bound instead of the bounds captured when the tooltip was
scheduled. A scroll now drops a tooltip that is still waiting to show, and a
scheduled tooltip is discarded if the pointer is no longer inside the element
at prepaint. Three tests come with it: the scroll cancel, a parent that clips
the pointer, and a hoverable tooltip whose target moves.

The upstream patch conflicted on the hitbox and scroll-handler layout, so the
port is written against this tree's `ScrollWheelEvent` and test helpers, with
`TooltipOwner` extended by the target offset, clip height and hoverable flag
the new tests need.

### cdabdc5985 — one commit editor layout (B)

Ported: `CommitEditorLayout` — `Embedded`, `Expanded`, `Collapsed` — replaces
the `commit_editor_expanded` and `commit_editor_collapsed` booleans, so filling
the panel and hiding the editor cannot both hold. Toggling fill from collapsed
now pins the panel as toggled and serializes it, so a filled editor persists as
visible, and `activation_focus_handle` derives its decision from the same enum.
The three upstream tests carried over, with a new one for the
fill-from-collapsed persistence.

The cherry-pick conflicted in seven places on this tree's git panel layout, so
the patch was ported onto the local render code and its `assert_matches!` test
style.

### 1b88c16c8d — inlay hints after a server restart (C)

Rejected: the one-line fix marks every buffer for invalidation after a
full-hint clear so the first fetch that lands replaces stale hints instead of
being appended to them. Its regression test depends on something this tree
does not have: upstream refreshes hints on every registration through
`LanguageServerRegistered`, which skips the debounce and re-queries regardless
of fetched chunks. Here `refresh_reason_for_server_registration` returns
`ServerRegistered` only when a second server joins chunks that were already
fetched and `NewLinesShown` otherwise (`da3887d10e`, asserted by
`server_registration_refreshes_only_when_a_new_server_joins_fetched_chunks`).

A trial port confirmed the gap: with or without the marking, the refresh after
a restart finds no applicable chunks, the pending invalidation fetch is dropped
by the buffer-version check, and the stale hint survives the debounce, so the
upstream assertions cannot hold. The marking on its own is inert here, so the
commit stays unabsorbed rather than landing unverified.

### 88ee8d15a1 — `call_hierarchy` request loop (C)

Rejected: the fix is in `crates/call_hierarchy`, which does not exist here, and
it coordinates with the `collab` surface this tree does not carry.

### 788005751b — vtsls workspace indentation (B)

Ported: `workspace_configuration` resolves the TypeScript and JavaScript
language settings at the worktree root and hands their `tab_size` and
`hard_tabs` to vtsls as `vtsls.typescript.format` and
`vtsls.javascript.format`, so organizing imports keeps the configured
indentation. Explicit `lsp.vtsls` settings still win. Two tests cover workspace
settings and `.editorconfig`, which needs the synthetic `file.ts`/`file.js`
paths because `.editorconfig` sections match paths and vtsls keeps one value
per language.

`RelPath::from_unix_str` does not exist here, so the port uses the local
`RelPath::unix` and pairs the path with `SettingsLocation::vfs_path: None`. The
crate gained a `project` dev-dependency for the tests.

### a446e3572e — synthetic IPv6 in the Linux sandbox (C)

Rejected: the commit adds address synthesis to `crates/sandbox_linux`, which
this tree does not carry.

### c7bb7fe2f8 — audio output idle timeout (B)

Ported: `Audio::play_sound` reads the sound's duration before handing it to the
mixer and schedules `end_call` for the end of playback plus a two-second idle
timeout, so the output device is released instead of staying open. A new sound
extends the deadline, a shorter overlapping sound leaves the later deadline in
place, and `end_call` cancels the pending close with the rest of the output
state.

This tree's output sink, preview playback and `invalidate_output_state` are
local, so the timer state is cleared there rather than in upstream's `end_call`
body; a source without a duration falls back to five seconds, matching
upstream. Because `play_sound` and the media previews share one output, the
timer re-arms while a preview or player is running instead of taking the
output, which would stop it. Three tests cover the deadline, the overlap and
the cancel, and a fourth covers the preview deferral. The crate gained a
`gpui` dev-dependency for `gpui::test`.

### 6803760876 — `async-tar` 0.7 (A)

Already equivalent: `Cargo.toml` pins `async-tar = "0.7.0"`, the lockfile
resolves 0.7.0 from the registry, and no workspace manifest depends on
`async-std`. The change arrived with `6218d185f4`, so there is no local commit
to write.

### c016feb790 — on-type formatting cursor movement (B)

Ported the editor half: `handle_lsp_show_document` compares the requested range
against the active editor's scroll window and scrolls with `Autoscroll::fit()`
when both ends are on screen, falling back to `Autoscroll::center()`, so a jump
to a nearby symbol no longer recenters the view. The display snapshot resolves
the range rows, and the `active_editor_id` lookup restricts the on-screen check
to the editor the user is already looking at. The upstream
`test_lsp_show_document_in_active_editor_scrolling` covers both branches.

Omitted: the `trigger_on_type_formatting` revert and its tests in
`crates/editor/src/input.rs`, which does not exist here, and
`crates/editor/src/completions.rs`, which this tree does not carry. The local
`trigger_on_type_formatting` in `editor.rs` never acquired the left-biased
cursor pinning the upstream commit reverts, so there is nothing to restore.

### e09d1f018f — community PR board for popular PRs (C)

Rejected: the fix is in `script/github-community-pr-board.py`, which this tree
does not have.

### 5a182ce1a0 — PSEC-unsupported fixed drives (C)

Rejected: the fix is in `crates/sandbox`, which this tree does not carry.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo check --locked -p gpui --tests`, after `9393b686a1`
- PASS `cargo test --locked -p gpui --lib tooltip` — 7 passed, including the
  three ported tooltip tests
- PASS `cargo check --locked -p git_ui --tests`, after `cdabdc5985`
- PASS `cargo test --locked -p git_ui --lib` — 134 passed
- PASS `cargo check --locked -p languages --tests`, after `788005751b`
- PASS `cargo test --locked -p languages --lib vtsls` — 3 passed, including
  `test_workspace_indentation_for_vtsls` and
  `test_editorconfig_indentation_for_vtsls`
- PASS `cargo check --locked -p audio --tests`
- PASS `cargo test --locked -p audio --lib` — 26 passed, including the three
  output-close scheduling tests and the preview deferral
- PASS `cargo check --locked -p editor --tests`, after `c016feb790`
- PASS `cargo test --locked -p editor --lib` — 969 passed, 1 ignored, including
  `test_lsp_show_document_in_active_editor_scrolling`
- PASS `cargo test --locked -p editor --lib inlay_hints` on the trial port of
  `1b88c16c8d`, which is how the rejection above was established; the trial was
  reverted and nothing from that commit remains in the tree
- PASS `cargo xtask check file-size` before and after `79ffcc847f`: it failed on
  the four ported files, which is what the split fixes
- PASS `cargo xtask check module-layout`, `test-markers`, `todos`,
  `locale-keys` and `upstream-ledger` after the split
- PASS `cargo fmt --all -- --check`
- NOT RUN `cargo xtask clippy`, `cargo nextest run --workspace` and the
  macOS/Windows runtime checks: this host is Linux, so the workspace-wide lint
  pass, the other crates' suites, tooltip placement against a native window,
  the Windows audio backend and the PowerShell and sandbox paths were inspected
  but not executed. The `gpui` test build reports one pre-existing
  `dead_code` warning for `TestWindow::simulate_presented_frame_request`, whose
  callers sit behind the `frame-diagnostics` feature.

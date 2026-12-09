---
title: Upstream Sync 2026-12-09 (second batch)
description: Selective Zed upstream sync, twenty commits after 1cb7fa6780.
---

# Upstream Sync 2026-12-09 (second batch)

## Scope

- Local base: `sync/upstream-2026-12-09`, continued from `222a599b00`, the
  branch's first batch
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `1cb7fa678005406068c89fec64bece391960b15b`
- Fetched head: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`; the range
  `1cb7fa6780..0e7e2d57b3` holds 51 commits, and this batch triages the
  first 20, through `67a9611f28`
- New reviewed baseline: `67a9611f289a406fe04d65d9dabfbe71e621c009`
- Live head at query time: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`,
  2026-12-09T15:25Z
- Remaining after this batch: 31, from `ad561e3eb4` through `0e7e2d57b3`

Seven commits are clean cherry-picks. Six more needed a hand port. The other
seven are rejected: one is benchmark-harness plumbing for a GPUI bench tree
this fork does not carry, one is agent-sandbox machinery whose only consumer
is absent, one would remove the only way a Linux host can cross-check the
Windows renderer, one rewrites the completion match pipeline this tree keeps
in a different shape, one is markdown and thread-search work on top of two
renderers that diverged here, one is `Option<Renderer>` Wayland work this
tree's window does not have, and one is a dependency bump with no local
behavior (`nvim-rs`, whose local copy is vendored).

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                                |
| ---------- | ----- | ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 58980fdf5e | A     | bd145f35b7   | Clean cherry-pick of the Rust doc test runnable query fix and its test.                                                                                    |
| 7c643f4538 | B     | eb959d62dd   | Builds the terminal selection text on demand. Payload below.                                                                                               |
| ce8287d2db | C     | --           | Adds GPU measurement to the GPUI benchmark harness; `crates/gpui` carries no `bench-support` feature and no benchmark caller here.                         |
| b21f7e9d67 | C     | --           | Picks Git Bash as the agent sandbox's shell; `crates/agent/src/sandboxing.rs` is absent and nothing local reads the Git for Windows version it adds.       |
| a89384d877 | A     | 183c791b17   | Clean cherry-pick of the locator fix that keeps fragment ids from growing on backward edits.                                                               |
| 2a9371cbfc | A     | f467c1630b   | Clean cherry-pick that skips the block map sync when a buffer is not folded.                                                                               |
| 4934a63c0a | A     | 006a342f32   | Clean cherry-pick of the anchored-element origin fix.                                                                                                      |
| f721a93a71 | B     | 173ea1a1c5   | Anchors the quick action bar's code actions menu to its button. Payload below.                                                                             |
| 288137fe58 | C     | --           | Compiles shaders for every profile; this host has no `fxc.exe`, so the local `cargo check --target x86_64-pc-windows-msvc` cross-check would stop working. |
| a8167781ba | B     | 2bd2e34ebc   | Applies Windows mouse wheel setting changes without a restart. Payload below.                                                                              |
| 344bcda06a | B     | 56433f91d4   | Sends `notifications/cancelled` when a context server request times out. Payload below.                                                                    |
| b21a937696 | B     | 6575576770   | Keeps the cursor line's indentation when on-type formatting strips it. Payload below.                                                                      |
| f75f0d5f50 | C     | --           | Preselected LSP completions, built on a `CompletionMatchResults` pipeline and a recovered-candidate path this tree's completion matcher does not have.     |
| 91d08a079b | A     | 76529d83dd   | Clean cherry-pick that resets a `sqlez` statement even when the row callback panics.                                                                       |
| dd6fe73c18 | A     | d8a26964ac   | Clean cherry-pick that fixes block auto-indent when a pasted block starts with a blank line.                                                               |
| 7b60a6b30f | C     | --           | Skips hidden link destinations in thread search through `non_rendered_ranges` and `collect_markdowns` call sites that this tree keeps in different shapes. |
| 16e3b7d3fe | A     | 0e98a1565a   | Clean cherry-pick that points the GLSL extension at the canonical grammar repository.                                                                      |
| 20c548677b | C     | --           | Fixes layer-shell sizes the compositor chooses on top of an `Option<Renderer>` this tree's Wayland window does not have; it stores a `WgpuRenderer`.       |
| fdba18ab53 | B     | 4a38dcbdad   | Records the current Arabic combining mark offset in a DirectWrite test. Payload below.                                                                     |
| 67a9611f28 | C     | --           | Dependency and lockfile bump to the published `nvim-rs` 0.9.2; this tree vendors its own patched copy at `vendor/nvim-rs`.                                 |

## Applied Work

- `bd145f35b7` — rust: Fix doc test runnables matching unrelated items
  (#67882), cherry-picked with `-x -s`
  (`crates/grammars/src/rust/runnables.scm`, `crates/languages/src/rust.rs`)
- `183c791b17` — text: Fix fragment IDs growing with every backward edit
  (#67907), cherry-picked with `-x -s` (`crates/text/src/locator.rs`)
- `f467c1630b` — editor: Skip the block map sync when unfolding buffers that
  aren't folded (#67908), cherry-picked with `-x -s`
  (`crates/editor/src/display_map/block_map.rs`)
- `006a342f32` — gpui: Fix local anchored elements jumping when switching
  anchors (#67866), cherry-picked with `-x -s`
  (`crates/gpui/src/elements/anchored.rs`)
- `76529d83dd` — sqlez: Reset `Statement` even if callback panics (#67364),
  cherry-picked with `-x -s` (`crates/sqlez/src/statement.rs`)
- `d8a26964ac` — language: Fix block auto-indent when the pasted block starts
  with a blank line (#61894), cherry-picked with `-x -s`
  (`crates/language/src/{buffer,buffer_tests}.rs`,
  `crates/vim/src/normal/paste.rs`)
- `0e98a1565a` — Use the canonical GLSL grammar repository (#67957),
  cherry-picked with `-x -s` (`extensions/glsl/extension.toml`)
- `eb959d62dd` — sync: build the terminal selection text on demand from
  7c643f4538 (`crates/terminal/src/terminal.rs`,
  `crates/terminal_view/src/{terminal_view,terminal_panel,terminal_view_tests}.rs`,
  `crates/agent_ui/src/completion_provider.rs`)
- `173ea1a1c5` — sync: attach the quick action bar's code actions menu to its
  button from f721a93a71 (`crates/zzz/src/zzz/quick_action_bar.rs`)
- `2bd2e34ebc` — sync: apply Windows mouse wheel settings without a restart
  from a8167781ba (`crates/gpui_windows/src/system_settings.rs`)
- `56433f91d4` — sync: cancel timed-out context server requests from
  344bcda06a (`crates/context_server/src/client.rs`)
- `6575576770` — sync: keep the cursor line's indentation under on-type
  formatting from b21a937696 (`crates/project/src/{lsp_store,lsp_command}.rs`,
  `crates/project/tests/integration/project_tests.rs`,
  `crates/editor/src/editor_tests.rs`)
- `4a38dcbdad` — sync: record the Arabic combining mark offset from
  fdba18ab53 (`crates/gpui_windows/src/direct_write.rs`)
- `8a3f958f82` — chore: drop an imported test for a scheduling gate this tree
  lacks (`crates/editor/src/editor_tests.rs`)
- `6dafa8f403` — fix tests imported with b21a937696 and fdba18ab53 to local
  APIs (`crates/project/tests/integration/project_tests.rs`,
  `crates/gpui_windows/src/direct_write.rs`)
- `3e53bdf222` — fix the anchored test imported with 006a342f32 to the local
  frame path (`crates/gpui/src/elements/anchored.rs`)
- `3defc97eb1`, `30112ee3c8` — `cargo fmt` on the ported on-type formatting
  call and on the anchored test's frame lookup

The seven A commits keep their upstream patch intact. Each B carries its
`Upstream:` trailer with the full upstream SHA and a `Retained`/`Omitted`
paragraph.

Three follow-ups carry the test adaptations the platform checks found.
`b21a937696` brought
`test_on_type_formatting_not_scheduled_without_server_support`, which asserts
that `trigger_on_type_formatting` returns `None` when no server advertises
`documentOnTypeFormatting`. This tree's editor gates on
`LanguageSettings::use_on_type_format` instead, so the same call schedules a
request; the assertion describes upstream's gate and failed here, and the
imported behavior the batch keeps is covered by the other tests that came
with the commit, so `8a3f958f82` drops it. `6dafa8f403` adapts the on-type
formatting integration test to the local signature, which has no capability
`Option` to unwrap and resolves a case whose edits net out to no change to
`None`, and the DirectWrite test to the local `&DirectXDevices` constructor and
four-field `FontRun`. `3e53bdf222` reads the anchored test's frame through
`window.interaction.rendered_frame`, where this tree keeps it. `3defc97eb1`
and `30112ee3c8` are `cargo fmt` on the two call sites those fixes touched.

## Per-Commit Narrative

### 58980fdf5e — Rust doc test runnables (A)

The doc test pattern now matches what follows a code block as one anchored
sequence of line comments, block comments and attributes instead of two
unanchored repetitions, and the macro branch drops its own optional
attribute, so a later item in the same parent no longer matches and the
query stops holding every candidate open until its parent ends. The
committed test loads a buffer with the three shapes and asserts the doc
test rows and names.

### 7c643f4538 — terminal selection text on demand (B)

`TerminalContent` no longer copies the selected text on every `sync`, which
the terminal element runs once per painted frame with the terminal lock
held. The field holds an empty cell and `Terminal::selection_text()` fills it
from the live terminal on the first read after that sync, so the context
menu, search seeding, agent `@` context and Open Selection in Editor pay for
the copy only when they ask, and a second read before the next sync reuses
it.

Omitted: upstream's `selection_text` free function in the consolidated
alacritty module, which this tree does not keep as a separate file; the
method calls `selection_to_string` on the term lock instead. The comma-joined
call sites were rewritten to the accessor, the `TerminalContent` field became
private, and the test lives in `terminal_view_tests.rs` because the local
`sync` needs a window: it asserts that unsynced output leaves the cached
text alone and that the next sync refreshes it.

### ce8287d2db — GPU measurements for benchmarks (C)

Rejected: `PlatformHeadlessRenderer::take_gpu_stats`, the `GpuStats` and
`GpuStatsUnsupported` types, and a `bench-support` feature gate, plus Metal
and wgpu renderer instrumentation that only the GPUI benchmark harness reads.
The local `crates/gpui` declares no `bench-support` feature, and the fork
measures GPUI through `cargo perf-test` and the `crates/*/benches` it
carries, so every added API would be dead and the renderer changes would be
unused. The previous batch rejected `1ea0c46595`, the harness this feeds, for
the same reason.

### b21f7e9d67 — Git Bash for the agent sandbox (C)

Rejected: the change teaches `util::shell::get_windows_bash` to report the
Git for Windows file version, reworks `crates/zed/build.rs` to look for it,
and uses the version in `crates/agent/src/sandboxing.rs` to decide whether
the sandbox can use Git Bash. The sandbox module and `crates/zed` are absent
here, `get_windows_bash` has no local caller outside `crates/util`, and the
only part that could land is a signature change returning a version nothing
reads.

### 288137fe58 — shaders compiled for every profile (C)

Rejected: the commit drops the `debug_assertions` gate so the HLSL modules
compile at build time in every profile, then deletes the runtime
`D3DCompileFromFile` path, and reworks the SDK search around
`find-msvc-tools` with a `GPUI_SHADERS_DIR` escape hatch. In this tree that
gate is what lets a host without an HLSL compiler cross-check the Windows
renderer: `cargo check --locked --target x86_64-pc-windows-msvc -p
gpui_d3d11` skips shader compilation in the dev profile. Porting the gate
removal from this Linux host fails in the build script (`Failed to find
fxc.exe`, no `MSVC_ROOT` and no `fxc.exe` on `PATH`), and upstream's escape
hatch expects the `.cso` layout of the build script this tree does not
share. The attempt was reverted completely.

### f721a93a71 — quick action bar menu anchoring (B)

The code actions menu is wrapped in a zero-sized, absolutely positioned
child pinned to the button's bottom-right, so `Anchored` derives its origin
from that corner instead of a hardcoded local offset, and it snaps to the
window with an 8px margin. Nothing is omitted: the widget is the same file
here, only at `crates/zzz` rather than `crates/zed`, so the cherry-pick
conflicted on the path alone.

### a8167781ba — Windows mouse wheel settings (B)

`WindowsSystemSettings::update` matches the `SPI_SET*` actions that
`WM_SETTINGCHANGE` reports instead of the `SPI_GET*` ones, so changing the
wheel scroll amount in Mouse Properties refreshes the cached values without
a restart. The cherry-pick conflicted only on the import list, where this
tree also imports `SPI_GETCLIENTAREAANIMATION` for its reduced-motion
check; both sets are kept.

### 344bcda06a — context server cancellation (B)

A request that times out now removes its handler, sends
`notifications/cancelled` with the request id and the elapsed timeout, and
logs it; the initialization request is exempt. Omitted: the explicit
`response_handlers` removal, which this tree already performs through the
`defer` guard installed when the request is sent, and upstream's
`timeout.unwrap()`, since the local branch keeps the `Option<Duration>` and
its existing log wording. The commit's two tests were imported unchanged
and pass.

### b21a937696 — on-type formatting indentation (B)

An on-type formatting reply triggered by "\n" now reaches
`deserialize_text_edits` with the request position, and `cursor_line_edits`
converts replies whose cursor line is whitespace-only: the indentation the
server strips is kept, a non-empty indentation it sets wins with the cursor
on that line, and line breaks between separate server edits are never
rewritten. A reply is dropped when the buffer changes while it is converted,
so neither text typed meanwhile nor an earlier reply is overwritten.

Omitted: nothing behavioral. The version capture upstream folds into
`this.update` is kept, but the local `Entity::update` returns the edits task
and the version together, so the call awaits `update` and then the task. The
tests were adapted to local signatures: `trigger_on_type_formatting` takes a
window, `LanguageMatcher::path_suffixes` holds `String` and `LanguageConfig`
takes the matcher by value, and the request-position helper the new tests
call is added beside them. The upstream test that asserts a server-support
gate this tree does not have is dropped in `8a3f958f82`.

### f75f0d5f50 — preselected LSP completions (C)

Rejected: the feature adds a `preselectSupport` capability, a
`preselected_candidates` set threaded through `CompletionsMenu`, and a
`CompletionMatchResults` struct that carries matches, an anchor query and
recovered candidates out of `completions_matching_query`, then selects the
first preselect among the best matches and keeps it through resolve. This
tree's matcher returns a `Vec<StringMatch>` and writes `entries` directly,
so the cherry-pick conflicts in thirteen hunks across that pipeline;
landing it would mean rewriting the local completion matcher, not adding
preselection to it.

### 7b60a6b30f — hidden link destinations in thread search (C)

Rejected: thread search asks the markdown element for `non_rendered_ranges`
and skips those ranges when it builds each result snippet. That needs
`collect_markdowns` to take upstream's `EntryViewState` — here it takes the
`ThreadView` — and the markdown half threads the ranges through a parse and
clipboard model this tree keeps in a different shape (the local
`rendered_clipboard_item_for_document`, and tests in the `markdown_tests.rs`
sibling rather than the inline module the patch edits). The cherry-pick
conflicts in nine hunks across four files with no isolatable half.

### 20c548677b — Wayland layer-shell sizes (C)

Rejected: preserving a zero requested size and waiting for the compositor's
configure before updating the drawable size is written against a window whose
`renderer` field is an `Option` that is `None` until the first configure.
This tree's Wayland window owns a `WgpuRenderer` outright, so the patch
conflicts on the field initializer and on the layer-shell arm of
`set_geometry`, and porting it means changing the local window's renderer
lifetime first.

### fdba18ab53 — Arabic combining mark offset (B)

A DirectWrite test shapes a hamza with and without its combining mark,
asserts the runs keep the base glyph plus one mark, and records the current
4.375 DIP offset so a fix has a number to move. The patch is test-only, but
its upstream anchor is the `rtl_runs_are_laid_out_in_visual_order` test,
which this tree's `direct_write` tests do not have, so it is placed after the
color emoji rasterization test.

### 67a9611f28 — nvim-rs from crates.io (C)

Rejected: a dependency bump, replacing the git dependency with the published
`nvim-rs` 0.9.2. This tree vendors its own patched copy at `vendor/nvim-rs`
and depends on it by path, so the change would drop that patch and the
workspace member with it. Dependency churn alone is rejected regardless.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo check --locked -p terminal -p terminal_view -p agent_ui
--all-targets` after `eb959d62dd`
- PASS `cargo test --locked -p terminal_view --lib
selection_text_is_built_on_demand` — 1 passed
- PASS `cargo check --locked -p zzz --all-targets` after `173ea1a1c5`
- PASS `cargo check --locked -p context_server --all-targets` and
  `cargo test --locked -p context_server --lib cancelled_notification` —
  2 passed
- PASS `cargo check --locked -p project -p editor --all-targets` after
  `6575576770`
- FAILED `cargo test --locked -p editor --lib test_on_type_formatting` after
  `6575576770` — 11 passed, 1 failed
  (`test_on_type_formatting_not_scheduled_without_server_support`); the test
  was dropped in `8a3f958f82` and the suite then passed 11 of 11
- FAILED `cargo test --locked -p project --test integration on_type` after
  `6575576770` — `test_on_type_format_newline_preserves_blank_line_indent`
  panicked on the imported `Option` unwrap for the case whose edits net out
  to no change; fixed in `6dafa8f403`, then 2 passed
- PASS `cargo test --locked -p sqlez --lib statement` after `76529d83dd` — 6
  passed
- PASS `cargo test --locked -p language --lib autoindent` after
  `d8a26964ac` — 21 passed
- FAILED `cargo check --locked --target x86_64-pc-windows-msvc -p gpui_windows
--all-targets --features test-support` on the imported DirectWrite test, which
  called `DirectWriteTextSystem::new()` with no devices and built a two-field
  `FontRun`; fixed in `6dafa8f403`, then PASS for the mouse wheel and
  DirectWrite changes
- PASS `cargo test --locked -p text --lib
test_sequential_backward_edits_stay_at_depth_2` after `183c791b17` — 1 passed
- FAILED to compile `cargo test --locked -p gpui --lib
test_anchored_local_position_switches_anchor_in_place` after `006a342f32`: the
  imported assertion read `window.rendered_frame`, and this tree keeps the last
  frame behind `window.interaction.rendered_frame`; fixed in `3e53bdf222`, then
  1 passed
- PASS `cargo test --locked -p languages --lib test_rust_doc_test_runnables`
  after `bd145f35b7` — 1 passed
- PASS `cargo test --locked -p vim --lib test_paste_auto_indent_blank_first_line`
  after `d8a26964ac` — 1 passed
- NOT RUN `test_paste_auto_indent_blank_first_line` and the sqlez panic test
  on Windows or macOS: this host is Linux, and both are platform-independent
  Cargo tests that were run on Linux instead.
- NOT RUN any Direct3D rendering or Wayland compositor interaction: the
  rejected commits are the ones that touch those paths.
- CONFLICT `git cherry-pick -x -s f721a93a71` on the file path
  (`crates/zed` versus `crates/zzz`); aborted, ported as B.
- CONFLICT `git cherry-pick -x -s a8167781ba` in
  `crates/gpui_windows/src/system_settings.rs`; resolved as B.
- CONFLICT `git cherry-pick -x -s 344bcda06a` in
  `crates/context_server/src/client.rs`; resolved as B.
- CONFLICT `git cherry-pick -x -s b21a937696` in
  `crates/project/src/lsp_store.rs`,
  `crates/project/tests/integration/project_tests.rs` and
  `crates/editor/src/editor_tests.rs`; resolved as B.
- CONFLICT `git cherry-pick -x -s fdba18ab53` in
  `crates/gpui_windows/src/direct_write.rs`; resolved as B.
- CONFLICT `git cherry-pick -x -s 288137fe58` in
  `crates/gpui_d3d11/build.rs`; the port failed `cargo check --target
x86_64-pc-windows-msvc` in the build script, so both files were reverted
  and the commit was reclassified C.
- CONFLICT `git cherry-pick -x -s f75f0d5f50` in
  `crates/editor/src/code_context_menus.rs` (thirteen hunks); aborted and
  rejected as C.
- CONFLICT `git cherry-pick -x -s 7b60a6b30f` in
  `crates/agent_ui/src/conversation_view.rs`,
  `crates/agent_ui/src/conversation_view/thread_search_bar.rs`,
  `crates/markdown/src/markdown.rs` and
  `crates/markdown_preview/src/markdown_preview_view.rs`; aborted and
  rejected as C.
- CONFLICT `git cherry-pick -x -s 20c548677b` in
  `crates/gpui_linux/src/linux/wayland/window.rs`; aborted and rejected as
  C.
- PASS `cargo fmt --all -- --check` and `git diff --check`
- NOT RUN `cargo xtask clippy` and `cargo nextest run --workspace`: not
  requested for this batch.

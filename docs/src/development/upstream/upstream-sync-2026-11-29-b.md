---
title: Upstream Sync 2026-11-29 (second batch)
description: Selective Zed upstream sync, thirty-one commits after dc1a4bfd05.
---

# Upstream Sync 2026-11-29 (second batch)

## Scope

- Local base: `sync/upstream-2026-11-29` from `main` at `5611d9e2bf`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `dc1a4bfd0582ff16f8d45ea405185dec5ef3a751`
- Reviewed range: `dc1a4bfd05..9fa23a0cf0`, 31 commits, oldest first
- New reviewed baseline: `9fa23a0cf0d173f29afc19998b029855ba298326`
- Live head at query time: `9fa23a0cf0d173f29afc19998b029855ba298326`
- Remaining after this batch: 0

This batch closes the window opened by batch I. Most of it is editor and
dev-container work. Five commits are rejected: the agent subagent card, TCP
debugging for dev containers, the livekit pixel pool, the text highlight
cache cycle, and the hosted Claude model docs. Each needs either a crate
this tree does not carry (`livekit_client`), a prerequisite refactor it does
not carry (`RemoteCommand`/`build_stdio_command`, `resolved_settings` in
`language::Buffer`), or a surface the philosophy removes (hosted models).
The macOS display-link rewrite was first rejected as unverifiable on a Linux
host and is absorbed as a port once checked against the macOS target.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                     |
| ---------- | ----- | ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| 6ba65ce3be | A     | --           | Already equivalent: `Cargo.lock` already resolves `crash-handler` 0.8.1.                                                                        |
| 8aeb64f744 | B     | 498e2a079e   | Reads `readonly` mounts from `devcontainer.json`. Payload below.                                                                                |
| a3ce8d5e88 | A     | 2fb872aae9   | Replaces from the editor while buffer search is open. Test uses `Deploy::find`.                                                                 |
| fd0b7732b8 | B     | fa6a6392ae   | Aligns the project search query text with its filter inputs. Payload below.                                                                     |
| e4fa164225 | B     | a152ab78c4   | Keeps FIFOs from stalling the scanner and git jobs. Payload below.                                                                              |
| 8202394e98 | A     | 2aaa50a040   | Finds the first differing byte in `RelPath::cmp` with XOR. Clean pick.                                                                          |
| bbde02be43 | A     | 4058c22d75   | Selects one line on triple-click in markdown code blocks. Clean pick.                                                                           |
| 9727b5a7f6 | A     | 231854be06   | Chowns only the user when uploading the dev container server. Clean pick.                                                                       |
| 03a874000c | B     | 40c5f2d1f5   | Falls back to the process environment for `localEnv`. Payload below.                                                                            |
| be8084623b | B     | b8ce49840b   | Supports array and numeric dev container feature options. Payload below.                                                                        |
| a0e666ae93 | A     | a47c1d65b9   | Shows the yank highlight in characterwise visual mode. Clean pick.                                                                              |
| 961ac220b8 | B     | 67864bb56f   | Applies the default outline depth to outlines loaded later. Payload below.                                                                      |
| 150c2aaeca | B     | 6abe1a7acb   | Resolves scrollbar cursors only when they are needed. Payload below.                                                                            |
| 46375fbf64 | A     | 5a30034182   | Scales X11 file drop positions to logical pixels. Clean pick.                                                                                   |
| b47d928833 | C     | --           | Fixes the agent_ui subagent card; `conversation_view/subagent_card.rs` and the subagent outcome plumbing are absent.                            |
| ae31872139 | B     | e25ff4db19   | Stops tracking one proxy pid per dev container connection. Payload below.                                                                       |
| ed8dc1b6ca | C     | --           | Fixes TCP-based debugging in dev containers; needs `RemoteCommand` and `RemoteConnection::build_stdio_command`, which this tree does not carry. |
| da3a274033 | B     | 3fdab8b937   | Replaces `CAMetalDisplayLink` with `CADisplayLink` on macOS. Payload below.                                                                     |
| e5f67788a8 | B     | c3e12455c3   | Uploads dev container files as the remote user. Payload below.                                                                                  |
| 72bad71c41 | A     | c1b800d8ee   | Builds one multibuffer snapshot per multi-cursor edit. Clean pick.                                                                              |
| 11e4141daa | B     | 7fdccea194   | Stops asking every cursor about wrap-in-tag and range formatting. Payload below.                                                                |
| 8795f8f3b0 | A     | 4ea926037c   | Refreshes the Pyrefly guide. Clean pick.                                                                                                        |
| d1db0e7288 | A     | e93c3c492d   | Computes sort-lines keys once per line. Clean pick.                                                                                             |
| 82f4d197c8 | B     | 6bd432b986   | Removes the unused `PathEntry::is_ignored`. Manual edit; the pick was unmergeable.                                                              |
| b0aa2a9a41 | B     | bd2d5470e1   | Syncs git blame once per buffer in `blame_for_rows`. Payload below.                                                                             |
| 0f009536a0 | C     | --           | Breaks the reference cycle in the text highlight cache; `highlight_cache.rs` and `HighlightCache`/`resolved` plumbing are absent.               |
| ec7624f165 | B     | f569507470   | Tracks jsx auto close per buffer instead of rescanning. Payload below.                                                                          |
| f99301cdff | C     | --           | Reuses the livekit pixel buffer pool; `crates/livekit_client` is absent.                                                                        |
| cd848a6671 | C     | --           | Updates hosted Claude model references; `docs/src/account/` is absent and hosted models are a removed surface.                                  |
| 1ee5d079e0 | B     | 2c1bf87fb4   | Stops panicking when removing the first settings array element. Payload below.                                                                  |
| 9fa23a0cf0 | B     | bbd2e9073f   | Maps column-zero points and empty ranges directly. Payload below.                                                                               |

Totals: nine `A` landed, one `A` already equivalent, sixteen `B`, five `C`.

## Applied Work

- `6ba65ce3be` needed no change; the lockfile already resolves the bumped
  `crash-handler`.
- `a3ce8d5e88`, `8202394e98`, `bbde02be43`, `9727b5a7f6`, `a0e666ae93`,
  `46375fbf64`, `72bad71c41`, `8795f8f3b0` and `d1db0e7288` used
  `git cherry-pick -x -s` and kept the upstream patches intact.
- `8aeb64f744`, `fd0b7732b8`, `e4fa164225`, `03a874000c`, `be8084623b`,
  `961ac220b8`, `150c2aaeca`, `ae31872139`, `e5f67788a8`, `11e4141daa`,
  `b0aa2a9a41`, `ec7624f165`, `1ee5d079e0` and `9fa23a0cf0` are ports with
  the payload below.
- `82f4d197c8` is a manual port: `git cherry-pick -n` produced two conflict
  regions, one of them a spurious several-hundred-line overlap in the test
  module, so the tree was restored and the field removal applied by hand
  instead.
- `b47d928833`, `ed8dc1b6ca`, `0f009536a0`, `f99301cdff` and `cd848a6671`
  changed no product code. `ed8dc1b6ca` was tried with `git cherry-pick -n`
  first and reverted when the conflicts showed the absent prerequisites; the
  others are missing files or missing crates.
- `da3a274033` is a hand port against the macOS target: the dry-run pick
  produced fifteen conflict regions because this tree has no
  `gpui_macos/src/display_link.rs` and no `MetalFrames`/`WindowFrameSource`
  registry, so the `CADisplayLink` wrapper was taken from upstream and the
  window plumbing rewritten against this tree's single-field `MacWindow`.
- Two macOS-only defects that blocked checking that port were repaired in
  their own commit: stale `FontRun` initializers in `gpui_apple`'s
  `font-kit` tests, and a `clippy::single_match_else` match in
  `gpui_macos`'s test pasteboard.
- Three lints in freshly absorbed test and config code were fixed inside the
  commits that introduced them, as `--fixup` commits squashed before the
  report: `Duration::from_mins(10)` for `EXIT_AFTER_UPLOAD_TIMEOUT`, `String::new()`
  for the empty dev container package list, and a dropped `LanguageMatcher::into()`
  in `syntax_map_tests`, which is a no-op conversion in this tree.
- No named upstream remote, push, or pull request was created.

## Per-Commit Narrative

### 6ba65ce3be — `crash-handler` 0.8.1 (A, already equivalent)

The commit bumps `crash-handler` from 0.8.0 to 0.8.1. The local lockfile
already resolves 0.8.1 through the workspace dependency, so no change was
needed.

### 8aeb64f744 — readonly dev container mounts (B)

Retained: `MountDefinition` gains `read_only` and `options`, parses `type`,
`source`, `target`, `readonly`/`readOnly` and container `options` from
`devcontainer.json`, and emits `--mount` with the `readonly` flag when the
mode is `ro`. Compose mounts go through `additional_mounts.clone()` so a
second workspace does not consume the list.

Omitted: nothing. `cargo test -p dev_container` covers the new parsing.

### a3ce8d5e88 — replace from the editor while buffer search is open (A)

The pick was clean apart from the test helper name; the ported test uses
`search::buffer_search::Deploy::find()`.

### fd0b7732b8 — search query text alignment (B)

Retained: both sides of the project search query row call
`editor.set_offset_content(false, cx)` so the text starts at the same
offset as the filter inputs.

Omitted: nothing; `app_i18n::tr` placeholders were left as they were.

### e4fa164225 — FIFOs do not stall the scanner or git jobs (B)

Retained: `is_file` guards in the worktree scanner, project settings
loading, git repository refresh and `git_store`, so a named pipe is not
opened as a regular file. The git store permalink fallback reads through
`native_execution_context.file_system()` instead of `std::fs`.

Omitted: the `agent.rs` hunk, which targets the native-agent tool tree this
repository does not carry. Two FIFO integration tests were added:
`test_real_fs_scan_does_not_block_on_special_git_files` and
`test_fifo_settings_file_does_not_block_other_settings_files`.

### 8202394e98 — `RelPath::cmp` first differing byte (A)

Retained: `cmp` now compares `u128`-sized chunks with XOR and falls back to
a `last_chunk` comparison, so the first differing byte is found without a
byte-wise loop. Three paths were added to the existing test.

### bbde02be43 — triple-click in markdown code blocks (A)

Retained: `surrounding_line_range` walks forward past the containing
newline and back to the previous one with `floor_char_boundary`, so a
triple-click inside a fenced block selects that line only.

### 9727b5a7f6 — chown only the user (A)

Retained: the upload `chown` runs under `docker exec -u 0` and passes only
the user part of `remote_user`, splitting on `:` so the group is not
duplicated.

### 03a874000c — `localEnv` falls back to the process environment (B)

Retained: `environment()` layers the process environment under the
resolved `localEnv` values, so a feature that references a host variable
still resolves when `devcontainer.json` does not define it.

Omitted: nothing.

### be8084623b — array and numeric feature options (B)

Retained: `FeatureOptions::Options(HashMap<String, Value>)` accepts object
options, and the new `option_value_to_env` renders booleans, numbers and
strings; arrays are joined by an empty path separator.

Omitted: nothing.

### a0e666ae93 — yank highlight in characterwise visual mode (A)

Retained: the `self.mode == Mode::Visual` early return is gone, so a yank
in characterwise visual mode leaves the highlight. `test_visual_yank_highlight`
covers it.

### 961ac220b8 — default depth for outlines loaded later (B)

Retained: a fetch that produces no entries no longer consumes
`pending_default_expansion_depth`, so the depth still applies when the
outline arrives after the request. `test_default_depth_applies_to_outlines_loaded_later`
fails without the guard and passes with it.

Omitted: upstream's `default_depth_applied_buffers` set and the two tests
that depend on it; this tree applies the depth per request instead.

### 150c2aaeca — scrollbar cursors resolved on demand (B)

Retained: `EditorElement::collect_scrollbar_cursors` and `ScrollbarCursors`
replace the per-frame `EditorLayout.cursors` collection.
`EditorScrollbars.cursor_markers` is filled from the shared, lazily built
markers, and `paint_scrollbars` takes them with `mem::take` so a second
paint does not clone them.

Omitted: upstream's `frozen_scroll_state` interaction, which this tree does
not have; `visible_row_range` comes from `start_row..end_row` directly. Two
tests cover the marker limit and the enabled path.

### 46375fbf64 — X11 drop position scaling (A)

Retained: `pos.win_x / state.scale_factor` before building the drop event,
so the position is in logical pixels.

### b47d928833 — subagent card retry state (C)

The only file is `crates/agent_ui/src/conversation_view/subagent_card.rs`.
This tree has no such file and no `subagent_outcomes` or
`record_subagent_outcome` state to reset.

### ae31872139 — one proxy per dev container connection (B)

Retained: `DockerExecConnection` no longer keeps a `proxy_process` pid.
Every workspace opened in the same dev container shares one connection, so
a single pid made two workspaces kill each other's proxy: opening a
worktree killed the first workspace's proxy in `start_proxy`, the first
reconnected, and its `kill()` then stopped the second with
"Remote server exited with status 15". `kill()` now returns `Ok(())` and
`has_been_killed()` returns `false`, as the WSL transport already does.
Each `docker exec` proxy is spawned with `kill_on_drop(true)` and owned by
its IO task, so `reconnect` still stops the old proxy when the multiplex
task drops.

Omitted: an upstream `download_binary_on_server` helper that the conflict
region also carried; this tree does not have it.

### ed8dc1b6ca — TCP debugging in dev containers (C)

The commit adds a TCP proxy path to `dap`, `remote`, `remote_server` and
`proto`, built on `RemoteCommand` and `RemoteConnection::build_stdio_command`.
Neither exists here, `crates/remote_server/src/tcp.rs` would be new code
rather than a port, and the commit also edits `crates/collab` and
`crates/remote_server/tests/command.rs`, neither of which exists. A
dry-run pick left five conflicted files and one file recreated from
upstream; it was reverted.

### da3a274033 — `CADisplayLink` on macOS (B)

Retained: macOS 14+ windows were paced by a `CAMetalDisplayLink` on the
layer, which schedules drawables several refreshes ahead, has to be torn
down and rebuilt on every synchronous draw and display change, and leaves
the window frozen when the system misses a display change (the external
monitor unplugged across sleep case). Frames are now paced by the view's
`CADisplayLink`: `gpui_apple`'s `MetalFrameSource` becomes `DisplayLink`, a
`CADisplayLink` wrapper, plus `DisplayLinkFrames`, which pauses the link
after a tick that neither presented nor asked for another frame.
`MacWindow` answers `frame_waker` so a frame request resumes a paused link
without the window lock, `draw` records the present, and
`handleKeyEquivalent:`/`keyDown:` call `draw_after_input` so a keypress does
not wait up to a refresh when GPUI has asked for a frame and has not
presented since the previous tick. The renderer loses `DisplayLinkMode`,
`set_frame_drawable`, `set_display_link_attached` and
`is_display_link_attached`, the layer no longer disables the next-drawable
timeout, and `windowDidChangeScreen:` no longer rebuilds the link, because
`CADisplayLink` tracks the display itself.

Omitted: upstream's `MetalFrames` wrapper and the `CVDisplayLink` fallback
registry, since this tree has neither the `gpui_macos/src/display_link.rs`
module nor a pre-14 path; the link is created once in `MacWindow::open` for
macOS 14+ instead of through `Rc::new_cyclic`, because the state here is an
`Arc<Mutex<_>>` whose callback re-enters through the view pointer. This
tree also has no `PlatformFrameSignal`/`FrameRequestSource` plumbing nor
`native_views::check_pointer_after_frame`, so frame requests pass
`RequestFrameOptions::default()` and skip the pointer check, and there is no
debug-JSON `frame_source` block to extend.

### e5f67788a8 — uploads as the remote user (B)

Retained: uploads no longer use `docker cp` plus a root `chown`. Each file
is streamed into `docker exec -i -u <remote user> ... sh -c 'umask 077 &&
mkdir -p "${1%/*}" && cat > "$1"'`, so nothing runs as root unless the
remote user is root, no upload needs `CAP_CHOWN`, and every file lands
owned by the remote user with mode 600. `umask 077` matters because
OrbStack runs `docker exec` with umask `0000`. An empty file skips `-i`,
because an empty `-i` stream hung on OrbStack; a directory uploads at most
four files at a time, because Podman's `--remote` client opens one SSH
connection per call and parallel calls reach sshd's `MaxStartups`; and an
upload whose `docker exec` does not exit within
`EXIT_AFTER_UPLOAD_TIMEOUT` after its input closes is reported as an error
instead of hanging the job.

Omitted: the TCP proxy and stdio command tests in the same conflict
region belong to `ed8dc1b6ca`, which is not absorbed.

### 72bad71c41 — one snapshot per multi-cursor edit (A)

Retained: `construct_initial_buffer_versions_map` takes the multibuffer
snapshot before the loop instead of once per edit, and returns early on an
empty edit list.

### 11e4141daa — fewer per-cursor availability checks (B)

Retained: `enable_wrap_selections_in_tag` asks the syntax map first.
`SyntaxSnapshot::contains_wrap_characters` folds a `contains_wrap_characters`
flag into `SyntaxLayerSummary`, so a singleton buffer whose own language
and diff base text both lack wrap characters returns false without looking
at an anchor. `can_format_selections` asks once per buffer that holds a
cursor, using a `previous_buffer_id` guard rather than
`Itertools::dedup`, which would read a whole run before yielding.

Omitted: nothing. The tests were adapted to this tree:
`test_wrap_in_tag_availability_in_deleted_hunk` sets the base text language
through `language_changed` because local `BufferDiff::new` takes no
language, and `Anchor` here has no `buffer_id`, so selection ends go
through `anchor_to_buffer_anchor`.

### 8795f8f3b0 — Pyrefly guide (A)

Retained: the section points at `pyrefly-org/pyrefly`, documents
`pyrefly.toml`/`[tool.pyrefly]`, explains the mypy/Pyright fallback and the
`basic` preset, and moves the Zed-side knob to `lsp.pyrefly.settings` with
`typeCheckingMode`.

### d1db0e7288 — sort-lines keys computed once (A)

Retained: `sort_by_cached_key` in both sort-lines actions, so characters
are counted and text lowercased once per line instead of once per
comparison.

### 82f4d197c8 — unused `PathEntry::is_ignored` (B)

Retained: the field copied `Entry::is_ignored` on every insert and refresh
but nothing read it. The field and its assignments are gone;
`Entry::is_ignored` remains the single source of truth.

Omitted: the test assertion upstream deletes alongside the field does not
exist here. The pick was abandoned because the test-module hunk merged as a
spurious several-hundred-line conflict; the edit was applied by hand.

### b0aa2a9a41 — one blame sync per buffer (B)

Retained: `GitBlame::blame_for_rows` called `sync` for every row. Rows
arrive grouped by buffer, so a `last_synced_buffer_id` guard skips the
repeats.

Omitted: nothing.

### 0f009536a0 — text highlight cache cycle (C)

The commit stores weak grammar references in `TextHighlightEntry` inside
`crates/language_core/src/highlight_cache.rs`, which this tree does not
have. There is no `TextHighlightCache`, no `ResolvedHighlights` and no
`Buffer::highlight_text_resolved`, so there is nothing to break the cycle
in.

### ec7624f165 — jsx auto close tracked per buffer (B)

Retained: `jsx_tag_auto_close_enabled_in_any_buffer` was rebuilt by walking
every buffer of the multibuffer on each reparse, language change and buffer
removal, so a project search holding thousands of buffers paid a growing
full scan on every edit. `Editor` now keeps
`jsx_tag_auto_close_enabled_buffers: HashSet<BufferId>` filled by
`refresh_enabled_for_buffer` from one buffer's syntax layers. A buffer is
inserted or removed when its ranges are first shown, on its reparse and on
its language change; a removed buffer drops its entry; a global settings
change still runs the full scan. Both read sites short-circuit on
`is_empty()`.

Omitted: the per-buffer `SettingsChanged(BufferId)` event the commit also
consumes, because this tree's `language::Buffer` has no `resolved_settings`
observer to emit it; `settings_changed` covers the global case. Upstream's
injected-language settings-on-file-move test is omitted for the same
reason, and the multibuffer-changes test is kept with this tree's
`remove_excerpts(path, cx)`.

### f99301cdff — livekit pixel buffer pool (C)

The only file is `crates/livekit_client/src/livekit_client/playback.rs`.
The crate is absent.

### cd848a6671 — hosted Claude model references (C)

The commit edits `docs/src/account/zed-hosted-models.md`, which does not
exist, and the hosted-model surface is removed here by policy.

### 1ee5d079e0 — removing the first settings array element (B)

Retained: removing index `0` in
`replace_top_level_array_value_in_json_text` sliced
`text[remove_range.end + 1..remove_range.end + next_newline]`, which
panicked when a newline immediately followed the removed element (CRLF
files, deleting the only keybinding in the first section of the Keymap
Editor, or a single-element trailing comma parsed as `ERROR`), could split
a non-ASCII codepoint, and dropped a byte on compact arrays. The comma
check now also accepts an `ERROR` node wrapping one, and the trailing
whitespace is scanned as ASCII bytes from `remove_range.end`, rewriting the
line start instead of guessing an index. `is_error_of_kind` moved to module
scope so the append and remove paths share it.

Omitted: the `#[cfg(feature = "editing")]` gate; this crate has no such
feature.

### 9fa23a0cf0 — column-zero mapping and empty ranges (B)

Retained: `TabSnapshot::tab_point_to_fold_point` built the fold-snapshot
chunks and a tab cursor even at column zero, where nothing can precede the
point, and `text_summary_for_range` char-counted the first line of an empty
range and the last line of a range ending at column zero. Column-zero
mapping now returns `(FoldPoint::new(row, 0), 0, 0)` directly, an empty
range reports zero `first_line_chars`, and a range ending at column zero
reports zero `last_line_chars`. No behavior change;
`test_zero_column_mapping_and_empty_summaries` checks both fast paths
against the slow path.

Omitted: nothing.

## Verification

| Check                                                                                                                    | Result  | Notes                                                                                                                                 |
| ------------------------------------------------------------------------------------------------------------------------ | ------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo check --locked -p remote --tests`                                                                                 | PASS    | After the `ae31872139` and `e5f67788a8` ports.                                                                                        |
| `cargo test --locked -p remote`                                                                                          | PASS    | 41 passed, including `uploads_as_the_remote_user`.                                                                                    |
| `cargo test --locked -p dev_container`                                                                                   | PASS    | 128 passed, covering the `8aeb64f744`, `03a874000c` and `be8084623b` ports.                                                           |
| `cargo test --locked -p worktree`                                                                                        | PASS    | 106 passed, including the two FIFO tests and the `82f4d197c8` field removal.                                                          |
| `cargo test --locked -p util rel_path`                                                                                   | PASS    | 29 passed, from the `8202394e98` pick.                                                                                                |
| `cargo test --locked -p markdown --lib`                                                                                  | PASS    | 238 passed, from the `bbde02be43` pick.                                                                                               |
| `cargo test --locked -p vim`                                                                                             | PASS    | 589 passed, including `test_visual_yank_highlight`.                                                                                   |
| `cargo test --locked -p outline_panel`                                                                                   | PASS    | 13 passed, including `test_default_depth_applies_to_outlines_loaded_later`.                                                           |
| `cargo test --locked -p editor element::`                                                                                | PASS    | 32 passed, from the `150c2aaeca` port.                                                                                                |
| `cargo test --locked -p editor wrap_in_tag`                                                                              | PASS    | 7 passed, from the `11e4141daa` port.                                                                                                 |
| `cargo test --locked -p editor format_selections`                                                                        | PASS    | 5 passed, including `test_format_selections_action_follows_selected_buffer_in_multibuffer`.                                           |
| `cargo test --locked -p editor jsx`                                                                                      | PASS    | 22 passed, including `test_enabled_buffers_follow_multibuffer_changes`.                                                               |
| `cargo test --locked -p editor tab_map`                                                                                  | PASS    | 19 passed, including `test_zero_column_mapping_and_empty_summaries`.                                                                  |
| `cargo test --locked -p editor blame`                                                                                    | PASS    | 7 passed, from the `b0aa2a9a41` port.                                                                                                 |
| `cargo test --locked -p language syntax_map`                                                                             | PASS    | 36 passed, including `test_contains_wrap_characters`.                                                                                 |
| `cargo test --locked -p settings_json`                                                                                   | PASS    | 10 passed, including `array_remove_first_element`.                                                                                    |
| `cargo check --locked -p gpui_linux`                                                                                     | PASS    | After the `46375fbf64` pick.                                                                                                          |
| `cargo fmt --all -- --check`                                                                                             | PASS    |                                                                                                                                       |
| `cargo xtask clippy`                                                                                                     | PASS    | Workspace and manifest passes, plus `future_not_send`, `typos`, `cargo-machete` and `buf`.                                            |
| `cargo xtask check all`                                                                                                  | PASS    | 26 repository checks passed, including `file-size`, `locale-keys`, `gpui-api` and `upstream-ledger`.                                  |
| `git diff --check main..HEAD`                                                                                            | PASS    |                                                                                                                                       |
| `cargo check --target aarch64-apple-darwin -p gpui`                                                                      | PASS    | Type-checks the `da3a274033` port through the `gpui` facade.                                                                          |
| `cargo check --target aarch64-apple-darwin -p gpui_apple -p gpui_macos --tests`                                          | PASS    | Includes the new `FrameDemand` tests in `gpui_apple/src/display_link.rs`.                                                             |
| `cargo check --target aarch64-apple-ios -p gpui_apple`                                                                   | PASS    | The `CADisplayLink` wrapper also builds for iOS.                                                                                      |
| `cargo clippy --target aarch64-apple-darwin -p gpui_apple -p gpui_macos --all-features --all-targets -- --deny warnings` | PASS    | After the macOS-only test repairs recorded above.                                                                                     |
| `cargo check --locked -p gpui`                                                                                           | PASS    | Host build, so the dependency and feature changes do not affect Linux.                                                                |
| macOS, Windows and livekit runtime behavior                                                                              | NOT RUN | This host is Linux. The `da3a274033` port was type-checked and linted, never executed on Apple hardware; `f99301cdff` stays rejected. |

---
title: Upstream Sync 2026-11-29
description: Selective Zed upstream sync, twenty commits after aa06397a1d.
---

# Upstream Sync 2026-11-29

## Scope

- Local base: `sync/upstream-2026-11-29` from `main` at `5611d9e2bf`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `aa06397a1d88189b779b3c781c3e6835aa0cb888`
- Reviewed range: `aa06397a1d..dc1a4bfd05`, 20 commits, oldest first
- New reviewed baseline: `dc1a4bfd0582ff16f8d45ea405185dec5ef3a751`
- Live head at query time: `9fa23a0cf0d173f29afc19998b029855ba298326`
- Remaining after this batch: 31

Batch I is the first window that carries an upstream release bump
(`552644414c`, Zed 1.32.0) alongside product work, so the version bump is
part of the batch rather than a separate run. The rest is ordinary editor
work with a wider tail of rejections than batch H: the sandbox, the
native-agent edit-session matcher, the redesigned `BoundsTree`, the
`bedrock` provider rework, the hosted-model docs and the `google_ai`
citation default all need crates or APIs this tree does not carry, and two
performance rewrites (the fs watcher ancestor walk and the Windows
trusted-path casing fix) sit on structures that have already diverged.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                  |
| ---------- | ----- | ------------ | -------------------------------------------------------------------------------------------------------------------------------------------- |
| f614e6ed9a | A     | e63cb1e71a   | Clean cherry-pick; an edit that fills an empty `SumTree` builds it with `from_iter` in one pass.                                             |
| c016f436e6 | B     | 8e1702f4d8   | Skips the window-wide refresh after a markdown parse once the element is painted. Payload below.                                             |
| 0be6d5990f | B     | 550b568cc6   | Drops the deprecated `package.authors` key. Payload below.                                                                                   |
| 335d29c6d9 | C     | --           | Names the Windows sandbox launcher; `crates/sandbox` is absent.                                                                              |
| f98c2c100d | B     | 82e92aa6fe   | Highlights terminal links on hover in mouse mode. Payload below.                                                                             |
| 2664a0aa1e | C     | --           | Speeds up `edit_session/streaming_fuzzy_matcher.rs`; the whole edit-session tool tree is absent.                                             |
| fa6e2e98c7 | A     | 3bd86af61b   | Replaces the per-borrow `unwrap` with `DropGuard`. Conflict was local `.expect` wording; resolved to the upstream shape.                     |
| 77228009dd | C     | --           | Adds a `BoundsTree` test suite against the `NodeBounds`/`Key` redesign, which this tree does not carry.                                      |
| ced6b5e2cd | C     | --           | Reworks the `bedrock` provider; `crates/bedrock` and `crates/language_models` are absent.                                                    |
| f38d614b4b | A     | 720a2e7116   | Clean cherry-pick; new Docker file icon.                                                                                                     |
| e84c6c61ad | C     | --           | Hosted Gemini 4 and GPT-6.2 docs; `docs/src/account/` does not exist.                                                                        |
| cd585371e8 | A     | --           | Already equivalent: local pins `resvg`, `usvg` 0.50.0 and `tiny-skia-path` 0.12.0, past the 0.49 bump this commit lands.                     |
| 552644414c | B     | d880b51f55   | Bumps the app to 1.32.0. Payload below.                                                                                                      |
| 65bbc884e9 | A     | 7449674f1f   | Searches full lines in Vim visual line selections. Conflict was an unrelated import line.                                                    |
| 4c29482f0a | C     | --           | Defaults `citation_sources` when Gemini omits it; `crates/google_ai` is absent.                                                              |
| a6ade22288 | B     | 03ca515ae7   | Skips the active file when a directory match leads to it. Payload below.                                                                     |
| 32062546d5 | B     | f9dc6778b0   | Drops per-buffer LSP data when a buffer is released. Payload below.                                                                          |
| 89722948b8 | B     | 421d1dd8ac   | Draws terminal tab cells as spaces. Payload below.                                                                                           |
| aeabc0823d | C     | --           | Rewrites the fs watcher ancestor walk around a depth-indexed `WatchPaths`; local `fs_watcher.rs` already carries a different covering check. |
| dc1a4bfd05 | C     | --           | Fixes Windows trusted-path casing on plain `PathBuf`; local stores `TrustedPath` and every upstream test is `#[cfg(windows)]`.               |

Totals: four `A` landed, one `A` already equivalent, seven `B`, eight `C`.

## Applied Work

- `f614e6ed9a`, `fa6e2e98c7`, `f38d614b4b` and `65bbc884e9` used
  `git cherry-pick -x -s` and kept the upstream messages. `fa6e2e98c7` and
  `65bbc884e9` paused on a conflict and continued with the upstream patch
  intact.
- `c016f436e6`, `0be6d5990f`, `f98c2c100d`, `552644414c`, `a6ade22288`,
  `32062546d5` and `89722948b8` are ports with the payload below.
- `335d29c6d9`, `77228009dd`, `ced6b5e2cd`, `e84c6c61ad`, `4c29482f0a`,
  `aeabc0823d` and `dc1a4bfd05` changed no product code. Each of the two
  large ones was checked with a dry-run cherry-pick before rejection; the
  others are absent files or absent crates.
- `2664a0aa1e` changed no product code: its only file is absent here.
- `cd585371e8` needed no change; the local dependency pins already exceed
  the version it moves to.
- Two housekeeping commits ride along: the `gpui` public API snapshot gained
  `App::is_read_without_view` and was blessed into the `fa6e2e98c7` pick, and
  the file-size baseline was raised in its own commit for the nine files the
  batch grew.

No named upstream remote, push, or pull request was created.

## Per-Commit Narrative

### f614e6ed9a — empty tree built in one pass (A)

`SumTree::edit` now short-circuits when the tree is empty and rebuilds it
with `from_iter`, skipping the in-place path. The pick was clean; the test
changes came with it.

### c016f436e6 — markdown parse refresh (B)

Retained: `Markdown` calls a new `notify_parsed` helper that notifies and
refreshes every window only when a window's last frame read the entity
without drawing it as a view. `App::is_read_without_view` is the new
check, so agent text streaming no longer rebuilds the workspace every
frame. Two GPUI tests cover the painted and the parse-gated cases.

Omitted: the upstream test helper `CapturingMarkdownElement` does not
exist here, so the ported tests use the local
`MarkdownElement::on_render` callback. Local `gpui` has
`window.interaction.rendered_frame` instead of `window.rendered_frame`,
and `Entity::cached` is only on `AnyView`, so the tests spell
`AnyView::from(entity).cached(..)`.

### 0be6d5990f — deprecated `package.authors` (B)

Retained: no manifest warns about the deprecated key.

Omitted: upstream edits `crates/collab` and `crates/zed`; this tree has
neither, so the key left `crates/gpui/Cargo.toml` and
`crates/zzz/Cargo.toml` instead.

### 335d29c6d9 — Windows sandbox launcher name (C)

Both files are `crates/sandbox/src/sandbox.rs` and
`crates/sandbox/src/windows_psec.rs`. The crate is absent; the native
agent sandbox is a rejected surface here.

### f98c2c100d — link highlight on hover in mouse mode (B)

Retained: `Terminal::mouse_move` now schedules the hyperlink lookup after
forwarding motion to the application, a shared `can_open_links` gate
applies to every hover lookup, `clear_hyperlink` drops a stale highlight,
and a drag that did not start on a link no longer opens one on release.
`test_ctrl_hover_in_mouse_mode` asserts both the enabled and the disabled
setting.

Omitted: `MouseInputMode` no longer exists in this tree, so the port keeps
the local `mouse_mode(shift)` predicate rather than threading a mode
argument through `sync`, `try_modifiers_change`, `mouse_move` and
`process_terminal_event`. The upstream `hyperlink_visual_tests` harness is
absent, so the test drives `mouse_move` directly and asserts on the queued
`InternalEvent::FindHyperlink`.

### 2664a0aa1e — faster old-text search (C)

The only file is
`crates/agent/src/tools/edit_session/streaming_fuzzy_matcher.rs`.
`crates/agent/src/tools/` holds `context_server_registry.rs` alone, and
nothing in the crate mentions `edit_session`, so there is no matcher to
speed up: the native edit-session tool tree is not carried here.

### fa6e2e98c7 — no `unwrap` per entity borrow (A)

`GpuiBorrow` keeps its lease in a `std::mem::DropGuard` instead of an
`Option` plus a manual `Drop`. The pick conflicted only because local had
rewritten the `.unwrap()` calls as `.expect(..)`; the resolution keeps the
upstream shape, which removes those accesses entirely.

### 77228009dd — `BoundsTree` test suite (C)

The tests are written against upstream's redesigned tree: `NodeBounds<U>`,
`Key`, `PrimitiveKind`, `insert(bounds, kind, max_shared_kind)`. Local
`crates/gpui/src/bounds_tree.rs` still holds the older shape —
`bounds: Bounds<U>`, `max_order: u32`, `find_max_ordering`, and
`insert(bounds)` returning `u32`. The dry-run conflicted in six hunks and
wanted to replace that design; porting the tests alone is not possible.

### ced6b5e2cd — `bedrock` model discovery (C)

Upstream rewrites `crates/bedrock` and
`crates/language_models/src/provider/bedrock.rs` around a run-time model
catalog and a capability catalog, and edits
`crates/language_models/src/provider/opencode.rs` and
`docs/src/ai/use-a-gateway.md`. None of `crates/bedrock`,
`crates/language_models` or that docs page exists here; ZZZ reaches
models over ACP.

### f38d614b4b — Docker icon (A)

Single-file asset replacement; the pick was clean.

### e84c6c61ad — hosted Gemini 4 and GPT-6.2 (C)

The only file is `docs/src/account/zed-hosted-models.md`, and
`docs/src/account/` does not exist. Hosted models are part of the removed
commercial surface.

### cd585371e8 — `resvg`/`usvg` 0.49 (A, already equivalent)

The crash fix ships in `resvg` 0.49; this tree already pins
`resvg = "0.50.0"`, `usvg = "0.50.0"` and `tiny-skia-path = "0.12"` in
`Cargo.toml` and `crates/gpui/Cargo.toml`, and the lockfile resolves both
crates at 0.50.0. The commit's only source change is test-only, and the
gzip test it adds needs the `svgz` feature this tree does not enable, so
no code was taken.

### 552644414c — app version 1.32.0 (B)

Retained: the app version follows upstream. The local app crate is
`crates/zzz`, so `crates/zzz/Cargo.toml` and the `zzz` entry in
`Cargo.lock` carry the bump; `cargo xtask check release` passes with the
manifest, lockfile and changelog in agreement.

Omitted: `crates/zed/Cargo.toml`, which does not exist here.

### 65bbc884e9 — full-line search in visual line mode (A)

`SearchableItem for Editor` coalesces line-mode selections and expands
them to whole lines before setting the search-within ranges, with a
`buffer_search` test. The pick conflicted only on the neighbouring import
lines, where local has `use i18n::tr;` and the patch adds
`use itertools::Itertools as _;`; both are kept.

### 4c29482f0a — Gemini `citation_sources` default (C)

The only file is `crates/google_ai/src/google_ai.rs`, and
`crates/google_ai` does not exist.

### a6ade22288 — active file matched by its directory (B)

Retained: `calculate_selected_index` skips the topmost match when it
resolves to the already-open file, including a plain search match whose
query only hit its directory.

Omitted: local `Match` has no `Absolute` or `Channel` variants, so the
fallback arm lists `CreateNew` only. The upstream test helper
`simulate_input(cx, ..)` is absent, so the test calls
`cx.simulate_input(..)` like its neighbours.

### 32062546d5 — per-buffer LSP data on release (B)

Retained: `LspStore` clears a buffer's LSP data and reload task when the
buffer store reports `BufferDropped`, through a shared
`cleanup_buffer_lsp_data` helper that the local release path now reuses
too. `test_remote_lsp_data_dropped_with_buffer` covers it.

Omitted: `test_remote_local_settings_survive_new_worktree` sits in the
upstream pre-image at the conflict and is not absorbed here, so the
resolution kept only the new test. The local `as_local_mut` call keeps its
`expect` message.

### 89722948b8 — tab cells drawn as spaces (B)

Retained: `layout_grid` maps a tab cell to a space before batching text and
`is_blank` treats tabs as blank, so a tab no longer renders as a missing
glyph or shifts the run.

Omitted: local `IndexedCell` has no `character()` accessor, so the port
reads `cell.c`; `layout_grid` returns two values and takes
`Iterator<Item = IndexedCell>`, and `add_display_only_terminal` takes four
arguments, so the test adapts to those. `init_test_with_window` and
`add_display_only_terminal` in `crates/terminal_view/src/terminal_view.rs`
became `pub(super)` so the element test can call them.

### aeabc0823d — fs watcher ancestor walk (C)

The commit replaces `WatchPaths` with a struct holding three maps
(`entries`, `exact_depths`, `folded_depths`), adds the `Coverage` enum and
`covering_ancestor`, and rewrites `watcher_ids_covering` around them.
Local `crates/fs/src/fs_watcher.rs` already carries a different covering
path check (`covered_by_recursive_ancestor`, keyed off `WatcherMode` and
`cfg!(windows | macos)`), and the dry-run conflicted in five hunks of up
to 200 lines each. Landing it means adopting the upstream rewrite of the
whole structure, not porting a fix.

### dc1a4bfd05 — trusted path casing on Windows (C)

The new `resolve_trusted_path_casing` compares persisted trusted paths to
a worktree path with `starts_with`, then re-spells them through the file
system. Upstream `db_trusted_paths` holds plain `PathBuf`; here it holds
`TrustedPath`, a `display_path` plus `NativePath` pair with its own
`starts_with` and no `AsRef<Path>`, so the function needs a rewrite
against that type. Every upstream test is `#[cfg(windows)]`, so this Linux
host could not verify the rewrite; the port was abandoned rather than
landed unverified.

## Verification

| Check                                                                             | Result  | Notes                                                                                                                   |
| --------------------------------------------------------------------------------- | ------- | ----------------------------------------------------------------------------------------------------------------------- |
| `git diff --check main..HEAD`                                                     | PASS    | The batch's own commits; the pre-existing vendor whitespace is not in scope.                                            |
| `cargo fmt --all -- --check`                                                      | PASS    |                                                                                                                         |
| `cargo check --locked -p markdown -p gpui`                                        | PASS    | After the `c016f436e6` port.                                                                                            |
| `cargo check --locked -p terminal -p terminal_view`                               | PASS    | After the `f98c2c100d` and `89722948b8` ports.                                                                          |
| `cargo check --locked -p editor -p search`                                        | PASS    | After the `65bbc884e9` pick.                                                                                            |
| `cargo check --locked -p file_finder --tests`                                     | PASS    | After the `a6ade22288` port.                                                                                            |
| `cargo check --locked -p project -p remote_server --tests`                        | PASS    | After the `32062546d5` port.                                                                                            |
| `cargo xtask check release`                                                       | PASS    | Manifest, lockfile and changelog agree on 1.32.0.                                                                       |
| `cargo test --locked -p markdown test_parsing`                                    | PASS    | 2 passed, both from the `c016f436e6` port.                                                                              |
| `cargo test --locked -p terminal hyperlink`                                       | PASS    | 48 passed, including `test_ctrl_hover_in_mouse_mode`.                                                                   |
| `cargo test --locked -p search test_find_matches_in_line_mode_selections`         | PASS    | 1 passed, from the `65bbc884e9` pick.                                                                                   |
| `cargo test --locked -p file_finder test_skip_active_file_matched_by_directory`   | PASS    | 1 passed, from the `a6ade22288` port.                                                                                   |
| `cargo test --locked -p remote_server test_remote_lsp_data_dropped_with_buffer`   | PASS    | 1 passed, from the `32062546d5` port.                                                                                   |
| `cargo test --locked -p terminal_view test_layout_grid_draws_tab_cells_as_spaces` | PASS    | 1 passed, from the `89722948b8` port.                                                                                   |
| `./script/backfill-upstream-ledger` and `cargo xtask check upstream-ledger`       | PASS    | Both ledgers regenerated from this report's decision table.                                                             |
| Prettier over this report                                                         | PASS    | `3.9.10`, the version pinned by `script/prettier`.                                                                      |
| `cargo xtask check gpui-api --bless`                                              | PASS    | The snapshot gained `App::is_read_without_view` from the `c016f436e6` port.                                             |
| `cargo xtask check file-size`                                                     | PASS    | Nine ceilings raised in their own commit; see the housekeeping note below.                                              |
| `cargo xtask check all`                                                           | PASS    | All repository checks.                                                                                                  |
| `cargo xtask clippy`                                                              | PASS    | Workspace, manifest and `future_not_send` passes, then `cargo-machete` and `typos`.                                     |
| macOS, Windows and sandbox runtime behavior                                       | NOT RUN | This host is Linux. The rejected `dc1a4bfd05` and `335d29c6d9` hunks are Windows-only and were inspected, not executed. |

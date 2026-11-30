---
title: Upstream Sync 2026-11-30
description: Selective Zed upstream sync, thirteen commits after 9fa23a0cf0.
---

# Upstream Sync 2026-11-30

## Scope

- Local base: `sync/upstream-2026-11-30` from `main` at `08556cfdee`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `9fa23a0cf0d173f29afc19998b029855ba298326`
- Reviewed range: `9fa23a0cf0..8819060897`, 13 commits, oldest first
- New reviewed baseline: `88190608971aeb627a0e573b05bc503b4c0cb30c`
- Live head at query time: `88190608971aeb627a0e573b05bc503b4c0cb30c`
- Remaining after this batch: 0

The window is editor, workspace, dev container, and git-provider work. Eight
commits needed a port because this tree had already diverged: the editor keeps
sticky headers inside `element.rs`, `dev_container` never took upstream's
post-start marker script, and `settings_content` carries no language-model
schema. Two commits are rejected, both for absent local surfaces. Three landed
as clean picks.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                      |
| ---------- | ----- | ------------ | -------------------------------------------------------------------------------------------------------------------------------- |
| fff0e178b4 | B     | 93fa5946c1   | Shares one display snapshot across editor prepaint. Payload below.                                                               |
| 06e8349f72 | B     | fbe820b473   | Closes the git and debug panels with `shift-escape` in the JetBrains keymaps. Payload below.                                     |
| f83299f6a2 | C     | --           | Quotes the post-start marker script; this tree has no marker script and no joined `sh -c` exec path.                             |
| a36d4850f3 | A     | db9a98be30   | Relabels `/tmp` feature mounts for podman with SELinux. Clean pick.                                                              |
| 7f4c39105c | B     | 73d13bdfb5   | Defaults an empty image user to `root`. Payload below.                                                                           |
| 008f850512 | B     | a8b30a3034   | Resolves the Linux resize cursor from per-region hitboxes. Payload below.                                                        |
| f62708284d | B     | 714cce478b   | Masks half-scrolled sticky headers. Payload below.                                                                               |
| eadc1a4897 | C     | --           | Renames the OpenRouter `data_collection` variant; `settings_content` has no language-model schema and the gateway doc is absent. |
| b2cff463b0 | A     | 008a155e67   | Always renders the git panel tab bar. Clean pick.                                                                                |
| b1139a1fd7 | B     | 0b800c6fba   | Matches GitLab squash references on the subject line only. Payload below.                                                        |
| 0087d6bdcd | B     | bce3e0f95e   | Slices the command prefix by char indices. Payload below.                                                                        |
| eb18cb1e2e | A     | 63367d32c2   | Injects SQL into the first statement of a Python block. Clean pick.                                                              |
| 8819060897 | B     | 72dde8ec61   | Skips buffers without remote cursors in `selections_in_range`. Payload below.                                                    |

Totals: three `A` landed, eight `B`, two `C`.

## Applied Work

- `a36d4850f3`, `b2cff463b0` and `eb18cb1e2e` used `git cherry-pick -x -s` and
  kept the upstream patches intact.
- `fff0e178b4`, `06e8349f72`, `7f4c39105c`, `008f850512`, `f62708284d`,
  `b1139a1fd7`, `0087d6bdcd` and `8819060897` are ports with the payload
  below. Each began as a dry-run pick; five conflicted and three referenced
  files this tree does not carry.
- `f83299f6a2` and `eadc1a4897` changed no product code.
- Two `cargo fmt` fixups, in `crates/zzz/src/zzz.rs` and
  `crates/workspace/src/workspace.rs`, were squashed into the commits that
  introduced them before this report was written.
- Two `cargo xtask clippy` fixes were squashed the same way: the shared
  display snapshot port keeps this tree's loop-over-reference form of
  `all_adjusted` (`explicit_iter_loop`), and the empty-image-user port
  collapses its nested `if` (`collapsible_if`).
- No named upstream remote, push, or pull request was created.

## Per-Commit Narrative

### fff0e178b4 — shared display snapshots (B)

Retained: `EditorElement::prepaint` builds one display snapshot and passes it
to `Editor::active_run_indicators` and `Editor::active_breakpoints`, which now
take `&EditorSnapshot` and `&App` instead of rendering their own. `grow_selections`,
`insert_line_above`, `insert_line_below`, `transpose_selections`,
`surround_with_tag`, `insert_paragraph` and `replace` derive the multibuffer
snapshot from the display snapshot they already have instead of taking a second
one.

Omitted: nothing. Three local shapes were kept where upstream rewrote them: the
`current_selection_head` helper in `prepaint`, the `let Some(newest_selection)
= ... else` guard in `selection_replacement_ranges`, which this tree added to
avoid an `unwrap` panic when a selection disappears mid-IME, and the
loop-over-reference form in `wrap_selections_in_tag`, because this tree's lint
gate denies `explicit_iter_loop`.

### 06e8349f72 — `shift-escape` in the JetBrains keymaps (B)

Retained: both JetBrains keymaps bind `shift-escape` to
`workspace::CloseActiveDock` in a contextless block, which outranks the
contextless `"shift-escape": null` above it, so the shortcut works while a
child of a dock has focus. The keymap test helper became
`base_keymap_bindings_for(default_keymap, base_keymap, keystroke, context_stack)`
and builds its `KeyContext` list from a `>`-separated stack.

Omitted: nothing. The helper keeps this tree's `Keystroke::parse`, because
`gpui` here has no `parse_with_os`; both macOS and Linux keymaps are loaded by
the ported test on this host.

### f83299f6a2 — post-start marker script quoting (C)

Rejected: the commit fixes `command_to_shell_string` inside
`post_start_marker_script`, and that function does not exist in this tree.
Upstream builds a marker script that embeds `postStartCommand` into a shell
string run through `sh -c`; this tree runs each lifecycle command directly
through `run_docker_exec`, which passes the program and its arguments to
`docker exec` as separate argv entries. There is no joined shell string, so
there is no re-parsing bug to fix. Porting the commit would mean importing the
marker script, which arrived with upstream `6aed696155` and was never absorbed.

### 7f4c39105c — empty image user (B)

Retained: `get_container_user_from_config` treats an empty `Config.User` from
`docker inspect` as absent and falls through to `root`, so feature installation
does not receive an empty container user.

Omitted: nothing. The test import list keeps this tree's `contains_run_argument`
and drops upstream's `escape_compose_interpolation`, which this tree does not
carry. The emptiness check is a let-chain, because this tree's lint gate denies
`collapsible_if`.

### 008f850512 — Linux resize cursor (B)

Retained: `resize_edge_regions` yields one bounds-and-edge pair per enabled
region, prepaint inserts one hitbox per region and paint assigns each its
cursor, so GPUI resolves the resize cursor from the current pointer on every
mouse move rather than from the position captured at paint time. Corners are
registered after edges, matching the `rfind` order in `resize_edge`. The
`GlobalResizeEdge` global and the paint-time `cx.notify` are gone.

Omitted: nothing. The conflict was in the test module only: this tree's
`matches_remote_location_uses_persistence_identity` test was kept in place, and
upstream's unrelated `test_render_window_title_format_omits_empty_segments`,
which this tree never carried, was not brought in.

### f62708284d — half-scrolled sticky headers (B)

Retained: `StickyHeaders::paint` clips each header with `with_content_mask` to
the band above the next painted header, so a partially scrolled header no
longer paints over the full headers below it in transparent themes.

Omitted: nothing. This tree folds upstream's `element/header.rs` into
`element.rs`, so the patch was applied there, and `paint_layer` is called with
its explicit bounds, which upstream had already dropped. The mask wraps that
call.

### eadc1a4897 — OpenRouter `data_collection` (C)

Rejected: the commit renames `DataCollection::Disallow` to `Deny` in
`crates/settings_content/src/language_model.rs` and documents it in
`docs/src/ai/use-a-gateway.md`. Neither exists here: `settings_content` has no
language-model schema module, and this tree carries no gateway docs page. There
is also no `OpenRouter` provider settings surface to reject requests in the
first place.

### b1139a1fd7 — GitLab merge request link (B)

Retained: `extract_pull_request` splits the squash `(!N)` pattern from the
`See merge request` trailer. The trailer is still searched across the whole
message and still wins, while `(!N)` is read only from the subject line so a
commit body that mentions another merge request cannot override it.

Omitted: nothing. The regex helpers keep this tree's
`.expect("invariant: the regex literal is valid")` in place of `unwrap`.

### 0087d6bdcd — command prefix display (B)

Retained: `slice_by_char_indices` converts the char bounds reported by
`brush-parser` into UTF-8 byte offsets before slicing, so a command containing
CJK, accented, or emoji characters keeps its whole prefix in
`TerminalCommandPrefix::display` instead of being truncated or dropped.

Omitted: nothing. The call site keeps this tree's `.to_owned()`.

### 8819060897 — `selections_in_range` (B)

Retained: `BufferStateSnapshots` keeps a `paths_with_remote_selections` set,
maintained by `insert`, `remove` and `MultiBuffer::check_invariants`;
`MultiBufferSnapshot::selections_in_range` jumps to the next path in that set
when `include_local` is false instead of walking every excerpt.
`BufferSnapshot::has_remote_selections` and a shared `selection_sets` filter
back the set.

Omitted: nothing. The dry-run pick conflicted across a 700-line region because
this tree's `multi_buffer_tests.rs` never took several upstream test cases, so
the coverage was applied by hand: the two new tests, the
`SELECTIONS_IN_RANGE_STEPS` counter, and the `76..=85` agent-cursor arm plus the
result assertion in `test_random_multibuffer`.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo check --locked -p editor`
- PASS `cargo test --locked -p zzz --bin zzz test_jetbrains_shift_escape_closes_active_dock`
- PASS `cargo test --locked -p dev_container --lib test_spawns_devcontainer_with_dockerfile_features_and_podman`
- PASS `cargo test --locked -p dev_container --lib should_default_empty_image_container_user_to_root`
- PASS `cargo test --locked -p workspace --lib test_resize_edge`
- PASS `cargo test --locked -p git_hosting_providers --lib gitlab`
- PASS `cargo test --locked -p shell_command_parser`
- PASS `cargo test --locked -p language --lib test_injection_grouped_by_host`
- PASS `cargo test --locked -p multi_buffer --lib test_remote_selections_in_range`
- PASS `cargo test --locked -p multi_buffer --lib test_random_multibuffer`
- PASS `cargo check --locked -p git_ui -p git_hosting_providers -p shell_command_parser -p dev_container -p editor -p workspace -p language -p multi_buffer -p zzz`
- PASS `cargo fmt --all -- --check`
- PASS `cargo xtask clippy` over the nine touched packages; the first pass
  caught `explicit_iter_loop` in `crates/editor/src/editor.rs` and
  `collapsible_if` in `crates/dev_container/src/devcontainer_manifest.rs`, both
  fixed and rechecked
- NOT RUN macOS and Windows runtime behavior: this host is Linux, so the
  macOS keymap path and the Windows-only test exclusions were inspected but not
  executed.

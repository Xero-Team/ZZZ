---
title: Upstream Sync 2026-12-09
description: Selective Zed upstream sync, twenty commits after 2ef6b6b415.
---

# Upstream Sync 2026-12-09

## Scope

- Local base: `sync/upstream-2026-12-09`, branched from `main` at
  `c253fd0c51`, which already holds the 2026-12-07 second batch through
  `b927c18227`
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `2ef6b6b415f0c2c76484b4b08fd54501533432e0`
- Fetched head: `c6e642ca02a6442954dfb352d7b23ea243aa257b`; the range
  `2ef6b6b415..c6e642ca02` holds 66 commits, and this batch triages the
  first 20, through `1cb7fa6780`
- New reviewed baseline: `1cb7fa678005406068c89fec64bece391960b15b`
- Live head at query time: `c6e642ca02a6442954dfb352d7b23ea243aa257b`,
  2026-12-09T07:58Z
- Remaining after this batch: 46, from `58980fdf5e` through `c6e642ca02`

Four commits are clean cherry-picks, seven needed a hand port (six from this
batch plus the `582e6a5789` query model it depends on), and the other ten are
rejected: three rewrite a crate or API this tree does not carry
(`crates/sandbox`, `crates/agent_ui/src/inline_assistant.rs`,
`tooling/xtask/src/tasks/gpui/`), two are dead on arrival
against the local code (`gpui_windows` has no `set_app_id`, `crates/rpc` has no
`rsa`), three cannot be isolated from a local rewrite (`crates/zed`'s resource
manager, async window creation across 80 files, the GPUI image asset
pipeline), one is benchmark-only harness this tree does not have, and one is a
macOS render path that diverges here.

`f6b2faf8e9` was rejected on the first pass because it compiles queries
through a `QueryFile` model this tree did not have. Re-absorbing it under that
instruction meant absorbing the model first, so the prerequisite
`582e6a5789` from the 2026-08-27 batch is re-opened here and lands as its own
commit ahead of the compiler change. Neither commit is a clean cherry-pick:
both touch files that diverged locally.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                                                                          |
| ---------- | ----- | ------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 22b21bde6b | C     | --           | Adds last-rule-wins ordering to the Mac seatbelt sandbox; `crates/sandbox` is absent here.                                                                                                           |
| 3cf88a828b | C     | --           | Downloads binaries on the user's behalf behind a permissions and onboarding system across 108 files, including `crates/zed`; this fork carries no such surface.                                      |
| fff0cda0b9 | B     | c04ec1d3be   | Stops a single oversized buffer from streaming past the search limit. Payload below.                                                                                                                 |
| 582e6a5789 | B     | d0c75033a3   | Models the supported query files as an enum and loads each supported query from exactly one file; supersedes the 2026-08-27 rejection. Payload below.                                                |
| f6b2faf8e9 | B     | 0e467dbfd1   | Compiles those queries in parallel on the executor instead of one after another. Payload below.                                                                                                      |
| b072420167 | C     | --           | Sets a Windows-only app user model id on `app_id` so pinned shortcuts group in the taskbar; this tree's channel crate has no Windows branch and no installer ids to match.                           |
| bbe809954b | A     | c3dfd52e50   | Clean cherry-pick that skips unneeded pre-paint work in the editor layout.                                                                                                                           |
| d5223e3f34 | A     | cdb286a09d   | Clean cherry-pick of the Taffy 0.16 row-fill fix.                                                                                                                                                    |
| b4711d491e | C     | --           | Rebuilds the deleted-line block cache in `crates/agent_ui/src/inline_assistant.rs`, which is absent here.                                                                                            |
| 2593960ff0 | C     | --           | Makes window creation asynchronous across 80 files and every window-opening caller; no part of it can be isolated from the rest.                                                                     |
| d21ee128d0 | B     | 1c36e8026e   | Resolves only the runnables in view for run indicators. Payload below.                                                                                                                               |
| 1a851b9fd3 | C     | --           | Claims and releases image assets through new gpui hooks, rewriting a decode and asset-cache pipeline that conflicts in 18 hunks across `crates/gpui`, `crates/acp_thread` and `crates/image_viewer`. |
| b4936249a8 | C     | --           | Publishing metadata that resolves git dependencies against existing `gpui` forks in `tooling/xtask/src/tasks/gpui/`, which is absent here.                                                           |
| 76de8c1660 | C     | --           | Makes mermaid code selectable through an upstream render path that diverges here: the local `crates/markdown/src/mermaid.rs` draws code with `render_mermaid_code_view` and `StyledText`.            |
| 1ea0c46595 | C     | --           | Adds two benchmark binaries and a comparison script for the GPUI platform bench harness; this tree carries no such harness.                                                                          |
| c486b4eb19 | C     | --           | Bumps `rsa` to 0.10 and rewrites the RPC handshake's asymmetric encryption for the new API; the local `crates/rpc` has no `auth.rs` and no `rsa` dependency.                                         |
| 0b8d056a5f | B     | 155616050c   | Rebuilds the macOS view display link when a window becomes visible. Payload below.                                                                                                                   |
| 36c5ebed81 | A     | a29680edf1   | Clean cherry-pick that skips fragments before the range in ranged edit queries.                                                                                                                      |
| 56c528cfb6 | A     | c8989c03e0   | Clean cherry-pick that lists tasks once per buffer and language.                                                                                                                                     |
| 9ad6cc90cd | B     | 1051fe7f4d   | Moves the D3D11 renderer into `crates/gpui_d3d11`, which then gains a Direct3D 12 backend. Payload below.                                                                                            |
| 1cb7fa6780 | B     | 3e6d0bc9da   | Opens terminal output or the current selection in an editor. Payload below.                                                                                                                          |

## Applied Work

- `c3dfd52e50` — editor: Skip unneeded per-frame work in layout (#67815),
  cherry-picked with `-x -s` (`crates/editor/src/element.rs`)
- `cdb286a09d` — Fix elements that stopped filling their row after Taffy 0.16
  (#67865), cherry-picked with `-x -s`
  (`crates/keymap_editor/src/ui_components/keystroke_input.rs`,
  `crates/repl/src/notebook/cell.rs`,
  `crates/settings_ui/src/components/number_field.rs`)
- `a29680edf1` — text: Skip fragments before the range in ranged edit queries
  (#67876), cherry-picked with `-x -s` (`crates/text/src/text.rs`)
- `c8989c03e0` — editor: List tasks once per buffer and language when
  refreshing runnables (#67877), cherry-picked with `-x -s`
  (`crates/editor/src/runnables.rs`)
- `c04ec1d3be` — sync: cap project-search matches per buffer from fff0cda0b9
  (`crates/project/src/{project_search,search}.rs`,
  `crates/project/tests/integration/{project_tests,search}.rs`)
- `1c36e8026e` — sync: resolve only visible runnables for run indicators from
  d21ee128d0 (`crates/editor/src/runnables.rs`,
  `crates/editor/src/gutter_decorations.rs`,
  `crates/editor/src/editor_tests.rs`)
- `155616050c` — sync: rebuild the macOS view display link when a window
  becomes visible from 0b8d056a5f (`crates/gpui_apple/src/display_link.rs`,
  `crates/gpui_macos/src/window.rs`)
- `3e6d0bc9da` — sync: open terminal output in an editor from 1cb7fa6780
  (`crates/terminal_view/src/terminal_view.rs`,
  `assets/locales/{en,zh-CN}.json`, `docs/src/terminal.md`)
- `d0c75033a3` — sync: model supported queries as an enum from 582e6a5789
  (`crates/language_core/src/{queries,language_core}.rs`,
  `crates/language_core/Cargo.toml`, `crates/grammars/src/grammars.rs`,
  `crates/extension_host/src/extension_host.rs`,
  `crates/language/src/{language,language_registry}.rs`)
- `0e467dbfd1` — sync: compile tree-sitter queries in parallel from
  f6b2faf8e9 (`crates/language_core/src/{grammar,queries,language_core}.rs`,
  `crates/language/src/{language,language_registry}.rs`,
  `crates/editor/src/editor_tests.rs`)
- `1051fe7f4d` — sync: move the Windows D3D11 renderer into its own crate from
  9ad6cc90cd (`crates/gpui_d3d11/src/`, `crates/gpui_windows/src/{graphics,platform,window}.rs`,
  `crates/gpui_windows/Cargo.toml`, `crates/gpui_platform/Cargo.toml`,
  `Cargo.toml`)
- `f2b22acbf6` — sync: share the Direct3D shader plumbing between backends
  (`crates/gpui_d3d11/build.rs`, `src/{shaders.rs,device_lost.rs}`,
  `src/d3d11/directx_renderer.rs`)
- `5c7f838c1a` — sync: share the DirectX pieces both Windows backends need
  (`crates/gpui_d3d11/src/{composition,dxgi,instances}.rs`,
  `src/d3d11/{directx_devices,directx_renderer}.rs`,
  `tooling/xtask/src/tasks/check/unsafe_crates.tsv`)
- `468f4826f1` — sync: add a Direct3D 12 backend behind a runtime switch
  (`crates/gpui_d3d11/src/{gpui_d3d11.rs,descriptors.rs,d3d12.rs}`,
  `src/d3d12/*`, `tooling/xtask/src/tasks/check/unsafe_safety_baseline.tsv`)
- `91eee22deb` — sync: document the unsafe blocks the Direct3D 12 backend adds
  (`crates/gpui_d3d11/src/d3d12/*`, `src/{descriptors,dxgi}.rs`)
- `ed985c5ac3` — chore: state the invariants behind the remaining gate
  suppressions (`crates/gpui_macos/src/window.rs`,
  `crates/gpui_windows/src/{graphics,platform}.rs`)
- `bb11eb7a8c` — chore: split the sources the sync pushed past their file-size
  ceilings (`crates/editor/src/{runnables,runnables_tests}.rs`,
  `crates/gpui_macos/src/{window,window_tests}.rs`,
  `crates/keymap_editor/src/ui_components/keystroke_input{,_tests}.rs`,
  `crates/project/src/{project_search,project_search_tests,search,search_tests}.rs`,
  `crates/terminal_view/src/{terminal_view,terminal_view_tests}.rs`,
  `tooling/xtask/src/tasks/check/file_size_baseline.tsv`)

The four A commits keep their upstream patch intact. Each B carries its
`Upstream:` trailer with the full upstream SHA and a `Retained`/`Omitted`
paragraph. `1051fe7f4d` carries the trailer for `9ad6cc90cd`; the commits that
follow it inside the new crate — the shared shader plumbing, the shared DirectX
pieces, and the Direct3D 12 backend — are the local extension that trailer's
`Retained` paragraph describes, and they carry no upstream SHA of their own.

`bb11eb7a8c` is the size gate, not a port. Six tracked files crossed their
recorded ceiling in `file_size_baseline.tsv` while the batch landed, and
`AGENTS.md` says a port that brings a file over the limit brings the split
with it rather than a raised ceiling. Each moved its inline test module into
the `*_tests.rs` sibling the gate skips, so no behavior changed and no ceiling
was raised; `runnables.rs` (728 lines) and `keystroke_input.rs` (695) fell
under the 800-line soft limit and lost their rows, while `window.rs` (3,737),
`project_search.rs` (1,186), `search.rs` (809) and `terminal_view.rs` (2,330)
record the smaller counts.

## Per-Commit Narrative

### 22b21bde6b — Mac seatbelt rule ordering (C)

Rejected: the change is `crates/sandbox/src/macos_seatbelt.rs` and
`crates/sandbox/src/sandbox.rs`. The `sandbox` crate is absent here, the same
reason `0b7235f50f` was rejected in the 2026-12-07 batch.

### 3cf88a828b — resource manager (C)

Rejected: it introduces machinery for binaries the editor downloads on the
user's behalf, gates them behind a permissions model stored in settings, and
plans the rollout through onboarding. That is the hosted-download surface this
fork deliberately does not carry, and the 108-file diff also lands in
`crates/zed`, `crates/copilot` and `crates/collab`, none of which exist here.

### 582e6a5789 — supported queries as an enum (B)

`QueryFile` names the query files a language may ship, `QueryFiles` bundles
them as bitflags, `QueryFileContents` pairs a file with its source, and
`LanguageQueries::from_files` builds the per-query struct from those pairs.
The prefix-to-field table is gone, so the bundled grammar loader and the
extension loader both parse a file name into a `QueryFile` and skip anything
that is not one of the supported names, and a language no longer concatenates
`highlights.scm` with `highlights_extra.scm`.

Omitted: the async `LanguageLoader` this commit shipped with. `AvailableLanguage`,
`ExtensionLanguageProxy`, the extension host and the headless host keep the
closure that returns `LoadedLanguage`, and query files are still read
synchronously, so no RPC surface changed and the parallel file reads did not
come across. This row supersedes the `unisolatable` rejection recorded in
`upstream-sync-2026-08-27.md`; the query model was what later commits needed,
the loader rewrite was not.

### f6b2faf8e9 — parallel tree-sitter query compilation (B)

`Language::with_queries_in_background` compiles every query a language ships
through the pooled executor and hands the compiled results to
`Grammar::with_pending_queries`, so a language no longer compiles its queries
one after another on the loading task. `Grammar`'s per-query loaders take an
already compiled `Query` and are private, and `LanguageRegistry` awaits the
background compile where it builds a `Language` from a loaded language. The
test-only `Language` helpers still accept string literals and now build a
single-file `LanguageQueries`, so existing fixtures compile unchanged.

Omitted: nothing. Upstream resolves the thread-local grammar through
`Grammar::parseable_language`; this tree keeps it in `Grammar::ts_language`,
so that call became a clone of the field, and the test-support helpers are
gated on `any(test, feature = "test-support")` because the editor and debugger
suites reach them through the `language/test-support` dev-dependency.

### b072420167 — Windows taskbar grouping (C)

Rejected: the commit changes one function, `app_id()` in
`crates/release_channel/src/lib.rs`, so that Windows gets
`ZedIndustries.Zed*` values while other platforms keep `dev.zed.Zed*`. Windows
decides taskbar grouping from the process's app user model id and the
shortcut's, and this tree supplies neither: locally `app_id()` returns
`dev.zzz.ZZZ*` with no `target_os` branch, `crates/zzz/src/zzz.rs` hands that
string to the window as an app id, and `crates/gpui_windows` never reads it —
no `AppUserModelID` appears anywhere in the workspace, and no installer stamps
shortcut ids. Porting the values alone would change a string the local Windows
platform ignores.

### b4711d491e — deleted-line block cache (C)

Rejected: the only file is `crates/agent_ui/src/inline_assistant.rs`. The local
agent UI has no inline assistant and no deleted-line block renderer, the same
absence that made `777e652d95` a rejection in the previous batch.

### 2593960ff0 — asynchronous window creation (C)

Rejected: the commit converts `Window::new` and its callers to an async
lifecycle across 80 files, including `crates/zed/src/visual_test_runner.rs`,
`crates/workspace/src/workspace.rs` and every recent-projects and settings
window opener. The local tree has no `crates/zed`, its test runner and
workspace window helpers are already rewritten relative to upstream, and the
change has no self-contained half: adopting it means adopting the whole
lifecycle at once, with no test that could prove one piece of it.

### 1a851b9fd3 — image assets in agent threads (C)

Rejected: the fix is a claim/release protocol for decoded images. It adds
`ImageAssetClaims`, `claim_asset`/`release_asset`, a `Global` for the claims,
and new `decode_static_image`/`decode_gif_image` entry points in
`crates/gpui/src/platform.rs`, then rewrites `crates/image_viewer` and
`crates/acp_thread` on top of them. Locally `Image` exposes only `remove_asset`
and decoding is an `Asset` implementation inside
`crates/gpui/src/elements/img.rs`, not the `platform.rs` functions the commit
hooks into, so a three-way apply conflicts in 18 hunks across three crates and
the result would be a new asset pipeline rather than the leak fix.

### b4936249a8 — publishing against existing forks (C)

Rejected: it adds `tooling/xtask/src/tasks/gpui/forks.rs` and rewrites the
publish plan and its workflow so a release resolves git dependencies against
forks that already exist. The local `tooling/xtask/src/tasks/` has no `gpui`
subdirectory at all; the GPUI publication path this tree does not use is not a
missing feature to restore.

### 76de8c1660 — selectable mermaid code (C)

Rejected: making the diagram source selectable is a change to how the markdown
renderer draws a code block. Upstream routes it through a `code_view()` element
and reworks `MarkdownTag::Image` handling in `markdown.rs`; here
`crates/markdown/src/mermaid.rs` already draws the source through
`render_mermaid_code_view` with a `StyledText` and its own highlight pass, and
`markdown.rs` dispatches images through `push_markdown_image_block`. The
cherry-pick conflicts in five hunks in `markdown.rs` and four in `mermaid.rs`,
and the local renderer already keeps the source out of the copied text.

### 1ea0c46595 — GPUI benchmark binaries (C)

Rejected: it adds 2,250 lines of benchmark code under
`crates/gpui_platform/benches/` plus `script/gpui-bench-compare` and the
`BenchContext` surface they drive. The local `crates/gpui_platform` has no
`benches` directory and the repository measures GPUI through `cargo perf-test`
and its own harnesses, so the change would install a second benchmark
infrastructure with nothing to compare against.

### c486b4eb19 — rsa 0.10 (C)

Rejected: a dependency bump. It moves `rsa` to 0.10, replaces the
`RsaRngCompat` shim with `rsa::PrivateKey`/`PublicKey` and `getrandom`'s
`SysRng`, and drops the direct `sha2` dependency in
`crates/rpc/src/auth.rs`. The local `crates/rpc` has no `auth.rs` at all and
its manifest carries neither `rsa` nor `getrandom`, so the lockfile churn and
the rewrite both have no target. Dependency churn alone would be rejected
regardless.

### d21ee128d0 — visible runnables for run indicators (B)

`active_run_indicators` now asks `RunnableData::runnables_in_rows` for the rows
of the buffers in view instead of scanning every runnable, and falls back to a
full scan of a buffer whose stored rows predate the current version.
`insert_runnables` takes the snapshot a row was computed against so a stale row
is dropped rather than reused, and `runnable_rows` keys its cache by
`(BufferId, BufferRow)` so two buffers with the same row no longer share an
entry.

Omitted: nothing. The upstream hunk lands in `crates/editor/src/editor.rs`,
where upstream keeps `active_run_indicators`; this tree keeps it in
`crates/editor/src/gutter_decorations.rs`, so the resolution is written against
the local location and the regression test goes beside the existing gutter
tests.

### 0b8d056a5f — macOS display link rebuild (B)

A window that becomes visible replaces its `CADisplayLink`, so a display that
sleeps and wakes under the same `CGDirectDisplayID` no longer leaves the link
bound to a discarded display object that reports itself unpaused but never
fires. `DisplayLinkFrames` keeps its link in a `RefCell` and exposes `rebuild`,
and `DisplayLink` gains `attach`/`recreate` so the target and paused state
survive the replacement.

Omitted: nothing. The occlusion handler is adapted to this tree's optional
`Rc<DisplayLinkFrames>` frame source and its `native_window` accessor instead
of the upstream `FrameSource` enum.

### 9ad6cc90cd — the Windows renderer in its own crate (B)

Upstream moves the Direct3D 11 renderer, its atlas, its device factory, the
HLSL sources, the fxc build script, and the DirectWrite text system out of
`crates/gpui_windows` into `crates/gpui_d3d11`, and splits the platform's
`DirectXRenderer` into a `Session` that owns the device set and the text system
and a per-window `Renderer`. The split is ported: `Session` creates the devices
and the text system, hands each window a `Renderer`, reports whether a window
needs a DirectComposition target, and keeps device-lost detection on the frame
thread, so `gpui_windows` only talks to `graphics` and no longer holds a single
D3D object. The `d3d11` feature gates the dependency, and a build without it
gets a `graphics` module whose types are uninhabited, which fails at platform
creation rather than at link time.

Retained: the crate boundary and the session/renderer split, including the
clone-and-compare session snapshot device recovery installs, and
`GPUI_DISABLE_DIRECT_COMPOSITION` read by the crate that owns presentation.
The shader build is shared instead of duplicated: `build.rs` compiles each
module twice, Shader Model 4.1 for Direct3D 11 and 5.1 for Direct3D 12, and
`src/shaders.rs` hands the corresponding bytes to whichever renderer asks.

Omitted: upstream's `Renderer::new` and `handle_device_lost` signatures, which
changed because the local renderer keeps the MSAA path pipelines
(`path_rasterization_pipeline`, `path_sprite_pipeline`) instead of upstream's
`PathTile` path targets, and the local DirectWrite, which keeps rasterizing
color glyph layers on the GPU through `color_text_raster.hlsl` rather than
upstream's CPU `IDWriteGlyphAlphaTexture`. The build script stays the local one,
which finds `fxc` through Wine as well as the Windows SDK.

The crate then gains a Direct3D 12 backend, which upstream has no counterpart
for: `ZZZ_D3D_BACKEND` picks between the two at session start, both draw the
same scene through the same textures and the same blend states, and a lost
device rebuilds both device sets so a driver fault on one API still lets the
window open on the other. `src/d3d12/` holds the device set and fence, the
three frame slots, the swap chain and path targets, the root signature and
pipeline states, the staging-buffer atlas, and a readback path for the headless
`render_to_image` used by the Windows platform tests.

### 1cb7fa6780 — terminal output in an editor (B)

The terminal context menu gains **Open Output in Editor**, which copies the
whole buffer including scrollback into a new untitled buffer, and **Open
Selection in Editor**, which appears only with a selection and copies that
text. Both create the buffer through the workspace project and open it in an
editor, so ordinary keybindings and vi mode apply to the result, and
`docs/src/terminal.md` documents the keymap entry a user can bind.

Omitted: the upstream literal menu labels, routed through `i18n::tr` with new
`terminal_view.context_menu.open_output_in_editor` and
`terminal_view.context_menu.open_selection_in_editor` keys in both catalogs.
The tests are rewritten against this tree's `sync` signature and
`add_display_only_terminal` helper.

## Verification

Narrowest checks, run on this Linux host:

- PASS `cargo test --locked -p editor test_run_indicators_after_edit_before_runnables_refresh`
  — 1 passed
- PASS `cargo test --locked -p editor --lib runnables::tests` — 5 passed, after
  the module moved to `runnables_tests.rs`
- PASS `cargo test --locked -p project --lib 'search::tests'` — 5 passed, and
  `project_search::tests` — 1 passed, after both moved to their `*_tests.rs`
  siblings
- PASS `cargo test --locked -p keymap_editor --lib keystroke_input::tests` — 41
  passed, after the module moved to `keystroke_input_tests.rs`
- PASS `cargo test --locked -p terminal_view --lib tests::` — 77 passed,
  including the two new open-in-editor tests, after the module moved to
  `terminal_view_tests.rs`
- PASS `cargo check --locked -p text -p keymap_editor -p repl -p settings_ui`
- PASS `cargo check --locked -p gpui_apple` for the display-link changes
- NOT RUN typechecking of `crates/gpui_macos`: the crate is
  `#![cfg(target_os = "macos")]`, so on this host Cargo builds an empty
  library. The occlusion handler was reviewed against the local `MacWindowState`
  fields and `cargo fmt` parses the file, but no local toolchain compiles it.
- PASS `cargo xtask check locale-keys` — 4,186 keys match
- PASS `cargo xtask check locale-placeholders`, `locale-fallbacks`,
  `locale-catalog`
- PASS `cargo xtask check file-size` after `bb11eb7a8c`
- PASS `cargo check --locked -p language_core -p grammars` after
  `d0c75033a3`
- PASS `cargo check --locked -p editor -p debugger_ui -p languages -p
language_extension -p extension_host --all-targets` after `0e467dbfd1`
- PASS `cargo test --locked -p language_core -p language --lib` — 9 and 155
  passed, including `test_queries_compiled_in_background`
- PASS `cargo test --locked -p grammars --lib` — 68 passed, including the test
  that compiles every bundled query through the new loader
- PASS `cargo test --locked -p editor --lib` — 985 passed, 1 ignored
- FAIL `cargo test --locked -p editor --lib` once, on
  `editor_tests::test_row_highlights_for_empty_conflict_side_after_edit`,
  because resolving the `f6b2faf8e9` conflict in `editor_tests.rs` stripped
  the conflict markers out of that test's own fixture; the fixture was
  restored and the full suite passed.
- PASS `cargo fmt --all -- --check` after `0e467dbfd1`
- PASS `cargo check --locked --target x86_64-pc-windows-msvc -p gpui_d3d11
--all-targets --features test-support` — the whole renderer crate, Direct3D 11
  and 12 paths, cross-checked from this Linux host
- PASS `cargo check --locked --target x86_64-pc-windows-msvc -p gpui_windows
--all-targets --features test-support` — the platform and its Windows tests,
  including `render_to_image`
- PASS `cargo check --locked --target x86_64-pc-windows-msvc -p gpui_windows
--no-default-features --features accessibility` — the build without a renderer
- PASS `cargo xtask check unsafe-safety`, `unsafe-surface`, `file-size`,
  `module-layout`, `todos`, `licenses`, `lint-suppressions` after the Direct3D
  12 commits
- NOT RUN Direct3D 11 or 12 rendering on hardware: this host is Linux, so the
  shaders compile, the pipeline descriptions type-check against the `windows`
  crate, and the frame logic was read against the Direct3D 11 renderer it
  mirrors, but no swap chain has presented and no frame has been read back.

- PASS `git diff --check`
- CONFLICT `git cherry-pick -x -s d21ee128d0` in
  `crates/editor/src/editor.rs`; aborted, ported as B against
  `gutter_decorations.rs`.
- CONFLICT `git cherry-pick -x -s 1a851b9fd3` in
  `crates/acp_thread/src/acp_thread.rs`, `crates/gpui/src/platform.rs` and
  `crates/image_viewer/src/image_viewer.rs`; aborted and rejected as C.
- CONFLICT `git cherry-pick -x -s 76de8c1660` in
  `crates/markdown/src/markdown.rs` and `crates/markdown/src/mermaid.rs`;
  aborted and rejected as C.
- CONFLICT `git cherry-pick -x -s 0b8d056a5f` in
  `crates/gpui_macos/src/window.rs`; aborted, ported as B.
- Not attempted as a cherry-pick: `1cb7fa6780` hardcodes its two menu labels,
  which this tree routes through `i18n::tr`, so the port was written against
  the local catalogues and classified B before any apply.
- NOT RUN `cargo xtask clippy`, `cargo nextest run --workspace`, and every
  macOS and Windows runtime check: this host is Linux, so the display-link
  rebuild is reviewed rather than exercised.
- NOT RUN the `realistic_ui` and `dashboard_table` benchmarks that `1ea0c46595`
  adds: the harness they drive is not carried here.

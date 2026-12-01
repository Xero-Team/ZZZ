---
title: Upstream Sync 2026-12-01 GPUI Gap
description: Re-review of the crates/gpui file set upstream has and this tree does not.
---

# Upstream Sync 2026-12-01 GPUI Gap

## Scope

- Local base: `main` at `91f8c8e949`; the two ports below land on top of it.
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Reviewed baseline: `b9424ad2ec1bb7d4935d2a167312b91fdd17ab82`, the baseline the
  2026-12-01 batch already reviewed
- Live head at query time: `4a7dfe08d41f348bf56edca7a4671011101f35c2`;
  `b9424ad2ec..4a7dfe08d4` changes no file under `crates/gpui/src`, so the file set
  below is the live one
- Purpose: classify the nineteen files under `crates/gpui/src` that upstream has and
  this tree does not, and repair the decision index for the GPUI-targeted review in
  [Upstream Sync 2026-10-03 GPUI Refactor](./upstream-sync-2026-10-03-gpui.md)
- This targeted review does not advance the general upstream baseline

## Why a file-set review was needed

`script/backfill-upstream-ledger` required a bare SHA in the first table cell, and
the GPUI-targeted report wrote its twelve rows as inline code spans
(``| `a9e7b7767207` | A |``). Every one of those rows was discarded on the way to
the ledgers, so a decision could be recorded in a report and still be invisible to
the dedup index. AccessKit was the damaging case: `1d029c5ff5` was ported as a `B`
onto `83fe764989`, `03342d511d`, `cbdad449a5`, `dd9a27221d`, `db6cb81aeb` and
`4c00dbf000`, and no ledger row named it.

Commit-range review cannot close a gap of this shape either. A file that upstream
adds and this tree never had is invisible to a `git commit`-by-commit review of
files both trees share, which is how the remaining unclassified GPUI commits below
survived several batches.

## File set

`crates/gpui/src` holds 93 `.rs` files here and 98 upstream; the nineteen below are
upstream-only. The fourteen local-only files are this tree's own layout — `window.rs`
split into `window/methods*.rs`, the `frame`/`interaction`/`text-input`/`render`
owner boundaries, and files upstream moved into the backend crates — and are not
missing upstream work.

| Upstream path                 | Introduced by | Ledger before this review | Disposition                                |
| ----------------------------- | ------------- | ------------------------- | ------------------------------------------ |
| `window/a11y.rs`              | `1d029c5ff5`  | absent                    | `B`, already absorbed                      |
| `window/a11y/debug.rs`        | `2268045a11`  | absent                    | `C`                                        |
| `_accessibility.rs`           | `1d029c5ff5`  | absent                    | doc-only upstream; `accessibility.rs` here |
| `platform/popup.rs`           | `546a16d64f`  | absent                    | `C`                                        |
| `elements/container_query.rs` | `49ad06c1b4`  | absent                    | `B`, element added in `5fc28e441e`         |
| `gestures.rs`                 | `9c3273201c`  | absent                    | `C`                                        |
| `profiler/actions.rs`         | `39f7849a0f`  | absent                    | `C`, one line carried separately           |
| `spring.rs`                   | `8b1497dbd2`  | `C`, 2026-08-18           | unchanged                                  |
| `debug_overlay.rs`            | `07a0bd1220`  | `C`, 2026-08-18           | unchanged                                  |
| `profiler/hang.rs`            | `1861e58f98`  | `C`, 2026-08-27           | unchanged                                  |
| `profiler/journal.rs`         | `1861e58f98`  | `C`, 2026-08-27           | unchanged                                  |
| `profiler/hang/monitor.rs`    | `0f9c923e67`  | `C`, 2026-09-30           | unchanged                                  |
| `seeds.rs`                    | `2440236055`  | `C`, 2026-09-30           | unchanged                                  |
| `randomized_element_tree.rs`  | `3135cdf8dc`  | `C`, 2026-09-30           | unchanged                                  |
| `hot_reload.rs`               | `670a779a5e`  | `C`, 2026-10-17           | unchanged                                  |
| `bench.rs`                    | `dde76a1dca`  | `C`, 2026-10-27           | unchanged                                  |
| `path_winding.rs`             | `ffe0fa29e4`  | `C`, 2026-11-12           | unchanged                                  |
| `window/native_view.rs`       | `f4fe0be1f8`  | `C`, 2026-11-22           | unchanged                                  |
| `elements/mod.rs`             | `3b5ee59273`  | n/a                       | module-file naming: `elements.rs` here     |

The container query element is the one entry in this table that is no longer
upstream-only. `_accessibility.rs` and `elements/mod.rs` were never missing work:
one is a doc-only file this tree spells `accessibility.rs`, the other a module-file
naming difference. The settings-page caller of the element is
`46b11cc550d`, which edits `crates/settings_ui` rather than `crates/gpui`.

The `bench.rs`, `seeds.rs` and `randomized_element_tree.rs` rejections rest on this
tree owning a different benchmark path (`crates/bench_metrics`, `#[perf]` tests,
criterion benches) rather than on philosophy, and they stay rejected.

## Decisions

| Upstream    | Class | Local commit                                                           | Disposition                                                                                                                                                                                                               |
| ----------- | ----- | ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1d029c5ff5  | B     | 83fe764989, 03342d511d, cbdad449a5, dd9a27221d, db6cb81aeb, 4c00dbf000 | AccessKit support, ported onto this tree's semantic builder and platform adapters. The row was missing from both ledgers because the report it came from used code spans.                                                 |
| 46b11cc550d | B     | fa4e4f8a8b                                                             | The settings sidebar follows the content scroll position, and the list carries a trailing spacer so the final short sections reach the top of the viewport. This is the caller that makes the element below worth having. |
| 49ad06c1b4  | B     | 5fc28e441e                                                             | Container query element. `12403b2fd4` ported it alone on 2026-07-26 and `fa3815b573` reverted it the same day; this port lands it with the caller it exists for.                                                          |
| 39f7849a0f  | C     | --                                                                     | Hang logging, per-task statistics and their telemetry migration are rejected. The `SHUTDOWN_TIMEOUT` raise to 200 ms is the separable line and it is in the tree through `8298b6c26e`, which names no upstream SHA.       |
| 546a16d64f  | C     | --                                                                     | Parent-anchored native popup windows. No caller outside `gpui` upstream, and this tree has no popup platform implementation behind `layer_shell`.                                                                         |
| 9c3273201c  | C     | --                                                                     | Mobile and touch gesture API surface. Its callers are `gpui_ios` and the Wayland client, and this tree ships neither.                                                                                                     |
| 2268045a11  | C     | --                                                                     | Accessibility tree debug tooling for the upstream inspector. No caller exists here, and the accessibility bridge has its own local diagnostics.                                                                           |
| de827bce2f  | C     | --                                                                     | System notification platform APIs and their portal and AppKit implementations. Philosophy-neutral, but no caller uses them here, where notifications stay in-app.                                                         |

## Applied work

- `script/backfill-upstream-ledger` now strips optional backticks from the SHA cell,
  so a batch that renders SHAs as inline code cannot be silently dropped again.
- `crates/gpui/src/elements/container_query.rs` adds the element and its
  `elements.rs` export; `crates/gpui/api-snapshot.txt` is blessed for the new public
  surface.
- `crates/settings_ui/src/settings_ui.rs` wraps the page list in that element, tracks
  a `bottom_spacer_height`, and selects the sidebar entry from the scroll position
  during prepaint.
- `crates/gpui/src/app.rs`: `SHUTDOWN_TIMEOUT` moves from 100 ms to 200 ms, and the
  `shutdown` documentation refers to the constant instead of the literal. The edit
  was in the working tree while `8298b6c26e` landed; that commit carries it without an
  `Upstream: 39f7849a0f` trailer, which is why the row above stays `C`.
- `settings_ui.rs` was at its 6,221-line ceiling before this port, so the two inline
  test modules moved to `settings_ui_tests.rs` and `project_settings_update_tests.rs`,
  which the file-size gate skips, and the ceiling stays where it was.
- Regenerating the ledgers after the parser fix re-reads the GPUI-targeted report:
  four rows enter the ledgers (`1d029c5ff5`, `7b030b5008`, `8886dcb0d4`,
  `a9e7b7767207`), `8886dcb0d4` moves from the rejection ledger to the absorbed one
  where it belongs, and eleven rows take the newest report's disposition and source.

## Verification

| Check                                               | Result | Notes                                                                   |
| --------------------------------------------------- | ------ | ----------------------------------------------------------------------- |
| `./script/check-upstream-ledger`                    | `PASS` | 965 absorbed rows, 29 verified, 958 rejection rows; byte-for-byte match |
| `cargo xtask check upstream-ledger`                 | `PASS` | same figures through the gate                                           |
| `cargo check --locked -p gpui`                      | `PASS` | dev profile                                                             |
| `cargo test --locked -p gpui --lib`                 | `PASS` | 309 passed                                                              |
| `cargo test --locked -p gpui --doc container_query` | `PASS` | new doctest                                                             |
| `cargo test --locked -p settings_ui`                | `PASS` | 23 passed, including the two ported regression tests                    |
| `cargo xtask clippy -p gpui -p settings_ui`         | `PASS` | includes `typos` and `cargo-machete`                                    |
| `cargo xtask check file-size`                       | `PASS` | `settings_ui.rs` is 4,873 lines against its 6,221 ceiling               |
| `cargo xtask check gpui-api`                        | `PASS` | snapshot blessed for the new element                                    |
| `cargo xtask check docs`                            | `PASS` | Prettier green over `docs/` and the settings asset                      |

The verified count moves because this batch enters the newest three absorbing
batches and the batch it displaces becomes `unknown`; no row lost its local
evidence.

## Hard stops

- `39f7849a0f` stays `C` even though its timeout line is in the tree, because the
  commit that carries the line (`8298b6c26e`) names no upstream SHA and a `B` row
  without local evidence fails the gate. Rewriting that commit would rewrite history
  another session owns, so the row records the gap instead of hiding it.
- `546a16d64f`, `9c3273201c`, `2268045a11` and `de827bce2f` stay `C` on the same
  ground each time: the API is separable but nothing in this tree would call it, so
  porting it would add unused public surface. `spring.rs`, `seeds.rs` and the
  benchmark, profiler and hot-reload elements were rejected that way already.
- The `bench.rs`, `seeds.rs` and `randomized_element_tree.rs` rejections are about
  this tree owning a different benchmark path (`crates/bench_metrics`,
  `#[perf]` tests, criterion benches), not about the code being unwanted.

## Open question

The sidebar-follows-scrolling behaviour has regression tests, but it has not been
exercised by hand in a running window. The geometry assertions cover the spacer and
the selection mapping; what they cannot cover is whether following the scroll feels
right in use, which needs a `cargo run` session in Settings.

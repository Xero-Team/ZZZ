---
title: GPUI Divergence 2026-12-10
description: First reconciliation of zed-industries/gpui against this tree's GPUI fork; nothing ported.
---

# GPUI Divergence 2026-12-10

## Scope

- Local base: `main` at `4ef819a59508b76a877024193e958f4e8c19790f` (2026-12-09); this run was made on
  `sync/upstream-2026-12-10` at `7c91ff17338a56eb724b8e475a71c317277cca33`, whose only difference is the
  2026-12-10 upstream record.
- Upstream: `https://github.com/zed-industries/gpui.git` `refs/heads/main`
- Reconciliation head and live head: `a55e0b3cd20187632ed5da6f0bcc558eb2245e45`, queried 2026-12-10.
- Previous reviewed baseline: none. This is the first reconciliation, so there
  is no `GPUI_LAST_REVIEWED_UPSTREAM` value to check against.
- New reviewed baseline: `a55e0b3cd20187632ed5da6f0bcc558eb2245e45`.
- Applied: nothing. A first run reconciles and stops.

## Why this is a separate ledger

Zed removed its in-tree GPUI copy and now consumes the framework through a
pinned `rev` of `zed-industries/gpui`, so the two upstreams do not share commit
SHAs. The decisions recorded in `upstream-ledger.tsv` and
`upstream-rejected.tsv` name Zed SHAs and cannot be replayed against this
repository. This page records what the trees differ by; the SHAs in it are the
first ones that belong to the standalone repository.

## How rows are classified

- `structural` — the path differs because this tree's layout differs: a file
  split for `check file-size`, a crate or module rename, a module-file naming
  difference (`elements.rs` against `elements/mod.rs`), content that lives in
  another local crate, or a test/example/asset harness.
- `policy` — the file is absent because of a gate, a licence decision, or a
  packaging rule. Upstream's per-crate `README.md` and Apache-2.0 text are
  never imported, and every local crate is AGPL-3.0-or-later.
- `functional` — the trees differ in behaviour. The disposition says which
  way: an upstream behaviour this tree deliberately does not carry (with the
  recorded decision where one exists), or local behaviour upstream has no
  counterpart for.

Only `policy` and `functional` rows are candidates for a later window.

## Crates

Every upstream crate maps to a local crate. No upstream crate lacks a local
home, so the first table is empty by construction and the mapping is recorded
here instead.

| Upstream crate          | Local crate          | Class      | Note                                                                                                        |
| ----------------------- | -------------------- | ---------- | ----------------------------------------------------------------------------------------------------------- |
| `gpui`                  | `gpui`               | structural | Same name; local description differs.                                                                       |
| `gpui_macros`           | `gpui_macros`        | structural | Same name.                                                                                                  |
| `gpui_platform`         | `gpui_platform`      | structural | Same name.                                                                                                  |
| `gpui_platform_apple`   | `gpui_apple`         | structural | Renamed; `gpui_platform_*` had no local home.                                                               |
| `gpui_platform_ios`     | `gpui_ios`           | structural | Renamed.                                                                                                    |
| `gpui_platform_linux`   | `gpui_linux`         | structural | Renamed.                                                                                                    |
| `gpui_platform_macos`   | `gpui_macos`         | structural | Renamed.                                                                                                    |
| `gpui_platform_web`     | `gpui_web`           | structural | Renamed.                                                                                                    |
| `gpui_platform_windows` | `gpui_windows`       | structural | Renamed.                                                                                                    |
| `gpui_renderer_wgpu`    | `gpui_wgpu`          | structural | Renamed.                                                                                                    |
| `gpui_renderer_d3d11`   | `gpui_d3d`           | structural | Renamed, and the local crate also carries a D3D12 backend.                                                  |
| `gpui_scheduler`        | `scheduler`          | structural | Renamed; the local name predates upstream's crates.io rename.                                               |
| `gpui_shared_string`    | `gpui_shared_string` | structural | Same name.                                                                                                  |
| `gpui_util`             | `gpui_util`          | structural | Same name; local `util_macros` and `collections` are separate crates.                                       |
| `sum_tree`              | `sum_tree`           | structural | Same name.                                                                                                  |
| `refineable`            | `refineable`         | structural | Same name.                                                                                                  |
| `http_client`           | `http_client`        | structural | Same name; local `http_client_tls` is a separate crate.                                                     |
| `bench_metrics`         | `bench_metrics`      | structural | Same name.                                                                                                  |
| none                    | `gpui_tokio`         | functional | Local crate with no upstream counterpart; the tokio executor stays in Zed, not in the framework repository. |
| none                    | `collections`        | structural | Zed-only crate. Local `gpui` depends on it at 43 call sites; upstream `gpui` does not.                      |

## Files upstream has and this tree does not

Grouped by crate, in the order of the table above. `shared` counts files that
exist at the same relative path on both sides.

### `gpui` (`gpui`)

| Upstream path                                    | Class      | Disposition                                                                                                                              |
| ------------------------------------------------ | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                                 | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                  |
| `examples/a11y.rs`                               | functional | Exercises the accessibility-tree debug surface, rejected 2026-12-01; no inspector drives it here.                                        |
| `examples/example_support/fonts.rs`              | structural | Example-support harness; local examples load fonts through `crates/assets` (`load_test_fonts`).                                          |
| `examples/example_support/image_http.rs`         | structural | Example-support harness; no local counterpart, and no framework behaviour behind it.                                                     |
| `examples/image/color.svg.LICENSE`               | policy     | Third-party asset licence; not imported.                                                                                                 |
| `examples/image/exif-orientation-rotate-180.jpg` | structural | Asset for the `examples/image` example.                                                                                                  |
| `examples/native_view.rs`                        | functional | Exercises `src/window/native_view.rs`, rejected 2026-11-22.                                                                              |
| `examples/native_view_appkit_field.rs`           | functional | Same native-view surface, rejected 2026-11-22.                                                                                           |
| `examples/svg_animation.rs`                      | structural | Example only; the local `examples/svg` and `examples/animation` cover the same surface.                                                  |
| `examples/system_notifications.rs`               | functional | Exercises the platform notification API, rejected 2026-12-01; notifications stay in-app.                                                 |
| `examples/toggle_headless.rs`                    | structural | Example only; headless rendering is exercised by `crates/gpui_wgpu/tests/headless_renderer.rs` here.                                     |
| `examples/view_example/example_editor.rs`        | structural | View-composition example; no local counterpart and no framework behaviour behind it.                                                     |
| `examples/view_example/example_input.rs`         | structural | View-composition example; no local counterpart and no framework behaviour behind it.                                                     |
| `examples/view_example/example_tests.rs`         | structural | View-composition example; no local counterpart and no framework behaviour behind it.                                                     |
| `examples/view_example/example_text_area.rs`     | structural | View-composition example; no local counterpart and no framework behaviour behind it.                                                     |
| `examples/view_example/view_example_main.rs`     | structural | View-composition example; no local counterpart and no framework behaviour behind it.                                                     |
| `src/bench.rs`                                   | functional | Upstream's in-crate bench harness. This tree benches through `crates/bench_metrics` and `#[perf]` tests; rejected 2026-10-27.            |
| `src/debug_overlay.rs`                           | functional | Rejected 2026-08-18; no debug overlay here.                                                                                              |
| `src/elements/mod.rs`                            | structural | Module-file naming: this tree spells it `src/elements.rs`; `check module-layout` rejects `mod.rs`.                                       |
| `src/gestures.rs`                                | functional | Mobile and touch gesture surface. Its callers are the iOS and Wayland-client backends, and this tree ships neither; rejected 2026-12-01. |
| `src/hot_reload.rs`                              | functional | Rejected 2026-10-17.                                                                                                                     |
| `src/path_winding.rs`                            | functional | Rejected 2026-11-12.                                                                                                                     |
| `src/platform/popup.rs`                          | functional | Parent-anchored popup windows. This tree has no popup implementation behind `platform/layer_shell.rs`; rejected 2026-12-01.              |
| `src/profiler/actions.rs`                        | functional | Hang logging, per-task statistics and their telemetry migration; rejected 2026-09-30.                                                    |
| `src/profiler/hang.rs`                           | functional | Rejected 2026-08-27.                                                                                                                     |
| `src/profiler/hang/monitor.rs`                   | functional | Rejected 2026-09-30.                                                                                                                     |
| `src/profiler/journal.rs`                        | functional | Rejected 2026-08-27.                                                                                                                     |
| `src/randomized_element_tree.rs`                 | functional | Randomized element-tree harness for upstream's bench path; rejected 2026-09-30.                                                          |
| `src/seeds.rs`                                   | functional | Rejected 2026-09-30.                                                                                                                     |
| `src/spring.rs`                                  | functional | Rejected 2026-08-18.                                                                                                                     |
| `src/window/a11y.rs`                             | structural | AccessKit behaviour is carried in `src/accessibility.rs` plus `src/platform/accessibility.rs` here, not in a `window/a11y` subtree.      |
| `src/window/a11y/debug.rs`                       | functional | Accessibility debug tooling for the upstream inspector; rejected 2026-12-01.                                                             |
| `src/window/native_view.rs`                      | functional | Rejected 2026-11-22.                                                                                                                     |
| `test_fonts/GpuiTestColor.ttf`                   | structural | Test fixture; this tree loads test fonts from `crates/assets`.                                                                           |
| `test_fonts/make_test_color_font.py`             | structural | Generator for the fixture above.                                                                                                         |

### `gpui_platform` (`gpui_platform`)

| Upstream path                        | Class      | Disposition                                                                                                                              |
| ------------------------------------ | ---------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                     | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                  |
| `README.md`                          | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                                    |
| `benches/atlas_upload.rs`            | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/dashboard_table.rs`         | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/focus_cleanup.rs`           | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/inspector_render.rs`        | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/primitives.rs`              | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/randomized_element_tree.rs` | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `benches/realistic_ui.rs`            | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches. |
| `examples/platform_smoke.rs`         | structural | Example harness; no local counterpart and no framework behaviour behind it.                                                              |

### `gpui_apple` (`gpui_platform_apple`)

| Upstream path                | Class      | Disposition                                                                                                             |
| ---------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`             | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                  | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/gpui_platform_apple.rs` | structural | Crate root naming: `src/gpui_apple.rs` here.                                                                            |
| `src/keychain.rs`            | structural | Keychain access lives in `crates/credentials_provider` and `crates/askpass` here, not in the platform crate.            |
| `src/process_info.rs`        | structural | Process information lives in `crates/system_specs` here.                                                                |

### `gpui_ios` (`gpui_platform_ios`)

| Upstream path                     | Class      | Disposition                                                                                                             |
| --------------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                  | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                       | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `examples/ios/app/Info.plist`     | structural | Example app manifest; the local examples tree carries its own.                                                          |
| `examples/ios/build-simulator.sh` | structural | Example build script; not carried here.                                                                                 |
| `src/gpui_platform_ios.rs`        | structural | Crate root naming: `src/gpui_ios.rs` here.                                                                              |

### `gpui_linux` (`gpui_platform_linux`)

| Upstream path                       | Class      | Disposition                                                                                                                                                                       |
| ----------------------------------- | ---------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                    | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                                                           |
| `README.md`                         | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                                                                             |
| `src/gpui_platform_linux.rs`        | structural | Crate root naming: `src/gpui_linux.rs` here.                                                                                                                                      |
| `src/linux/display_connection.rs`   | functional | Upstream's per-backend display-connection matrix. Locally each backend answers those questions in its own `display.rs`/`client.rs`. No local counterpart: candidate for a window. |
| `src/linux/power.rs`                | structural | Same behaviour as `src/linux/system_power.rs` here.                                                                                                                               |
| `src/linux/system_notifications.rs` | functional | Rejected 2026-12-01, with the other platform notification backends.                                                                                                               |
| `src/linux/wayland/popup.rs`        | functional | Popup layer-shell support; rejected with `platform/popup.rs`.                                                                                                                     |

### `gpui_macos` (`gpui_platform_macos`)

| Upstream path                 | Class      | Disposition                                                                                                             |
| ----------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`              | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                   | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/display_link.rs`         | structural | Same module at `src/window/display_link.rs` here.                                                                       |
| `src/gpui_platform_macos.rs`  | structural | Crate root naming: `src/gpui_macos.rs` here.                                                                            |
| `src/quick_look.rs`           | functional | Quick Look bridge; no caller here.                                                                                      |
| `src/system_notifications.rs` | functional | Rejected 2026-12-01.                                                                                                    |
| `src/window/native_views.rs`  | functional | Native view host; rejected with `window/native_view.rs`.                                                                |

### `gpui_web` (`gpui_platform_web`)

| Upstream path                                 | Class      | Disposition                                                                                                                                                                                                                                                               |
| --------------------------------------------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                              | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                                                                                                                                                   |
| `README.md`                                   | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                                                                                                                                                                     |
| `examples/hello_web/Cargo.lock`               | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/LICENSE-APACHE`           | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                                                                                                                                                   |
| `examples/hello_web/Trunk.toml`               | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/dynamic_fonts.rs`         | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/font_fallback_test.rs`    | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/gallery.js`               | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/http_client_test.rs`      | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/queue_test.rs`            | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/test_canvas_fallback.mjs` | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/test_http_client.mjs`     | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `examples/hello_web/test_queue.mjs`           | structural | Web example harness; the local `examples/hello_web` carries its own `trunk.toml`.                                                                                                                                                                                         |
| `src/canvas_fallback.rs`                      | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/canvas_text.rs`                          | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/glyph_cache.rs`                          | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/gpui_platform_web.rs`                    | structural | Crate root naming: `src/gpui_web.rs` here.                                                                                                                                                                                                                                |
| `src/ime_mirror.rs`                           | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/run_replacements.rs`                     | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/text_system.rs`                          | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |
| `src/viewport.rs`                             | functional | The local web platform delegates text and glyph work to `gpui_wgpu::CosmicTextSystem` (`crates/gpui_web/src/platform.rs:75`) and has no per-crate text system, glyph cache, IME mirror, canvas fallback or viewport module. No local counterpart: candidate for a window. |

### `gpui_windows` (`gpui_platform_windows`)

| Upstream path                  | Class      | Disposition                                                                                                             |
| ------------------------------ | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`               | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                    | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/direct_write.rs`          | structural | Moved into the renderer crate: `crates/gpui_d3d/src/direct_write.rs` here.                                              |
| `src/gpui_platform_windows.rs` | structural | Crate root naming: `src/gpui_windows.rs` here.                                                                          |
| `src/system_notifications.rs`  | functional | Rejected 2026-12-01.                                                                                                    |

### `gpui_d3d` (`gpui_renderer_d3d11`)

| Upstream path                | Class      | Disposition                                                                                                             |
| ---------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`             | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                  | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/directx_atlas.rs`       | structural | Same module under the local `src/d3d11/` directory.                                                                     |
| `src/directx_devices.rs`     | structural | Same module under the local `src/d3d11/` directory.                                                                     |
| `src/directx_renderer.rs`    | structural | Same module under the local `src/d3d11/` directory.                                                                     |
| `src/gpui_renderer_d3d11.rs` | structural | Crate root naming: `src/gpui_d3d.rs` here.                                                                              |
| `src/headless.rs`            | functional | No local headless D3D path; the local renderer crate is a D3D11/D3D12 split with no headless surface.                   |

### `gpui_wgpu` (`gpui_renderer_wgpu`)

| Upstream path               | Class      | Disposition                                                                                                                                             |
| --------------------------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`            | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.                                 |
| `README.md`                 | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                                                   |
| `benches/layout_line.rs`    | functional | Criterion bench for upstream's harness. This tree benches through `crates/bench_metrics`, `#[perf]` tests and its own criterion benches.                |
| `src/gpui_renderer_wgpu.rs` | structural | Crate root naming: `src/gpui_wgpu.rs` here.                                                                                                             |
| `src/shaders_storage.wgsl`  | functional | Local `src/shaders.wgsl` and `src/shaders_subpixel.wgsl` only; the storage-buffer and WebGL variants have no local counterpart. Candidate for a window. |
| `src/shaders_webgl.wgsl`    | functional | Local `src/shaders.wgsl` and `src/shaders_subpixel.wgsl` only; the storage-buffer and WebGL variants have no local counterpart. Candidate for a window. |

### `gpui_macros` (`gpui_macros`)

| Upstream path    | Class  | Disposition                                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

### `gpui_shared_string` (`gpui_shared_string`)

| Upstream path    | Class  | Disposition                                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

### `gpui_util` (`gpui_util`)

| Upstream path        | Class      | Disposition                                                                                                             |
| -------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`     | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`          | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/collections.rs` | structural | Split into its own crate: `crates/collections` here.                                                                    |

### `scheduler` (`gpui_scheduler`)

| Upstream path           | Class      | Disposition                                                                                                             |
| ----------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`        | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`             | policy     | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `src/gpui_scheduler.rs` | structural | Crate root naming: `src/scheduler.rs` here.                                                                             |

### `sum_tree` (`sum_tree`)

| Upstream path    | Class  | Disposition                                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

### `refineable` (`refineable`)

| Upstream path                      | Class  | Disposition                                                                                                             |
| ---------------------------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE`                   | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`                        | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |
| `derive_refineable/LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `derive_refineable/README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

### `bench_metrics` (`bench_metrics`)

| Upstream path    | Class  | Disposition                                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

### `http_client` (`http_client`)

| Upstream path    | Class  | Disposition                                                                                                             |
| ---------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-APACHE` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `README.md`      | policy | Per-crate README is upstream packaging; this tree does not carry one.                                                   |

## Files this tree has and upstream does not

### `gpui` (`gpui`)

| Local path                                           | Class      | Disposition                                                                                                                          |
| ---------------------------------------------------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| `LICENSE-AGPL`                                       | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported.              |
| `api-snapshot.txt`                                   | policy     | Artefact of the local `check gpui-api` gate.                                                                                         |
| `docs/accessibility.md`                              | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/async.md`                                      | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/element.md`                                    | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/entity.md`                                     | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/focus.md`                                      | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/live_regions.md`                               | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/motion.md`                                     | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/platform.md`                                   | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/render.md`                                     | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `docs/test.md`                                       | structural | Local design documentation; upstream keeps this in a separate docs tree.                                                             |
| `src/_ownership_and_data_flow.rs`                    | structural | Local design note kept next to the code it describes.                                                                                |
| `src/accessibility.rs`                               | structural | Local home of upstream's `src/window/a11y.rs` (AccessKit window model).                                                              |
| `src/app/app_tests.rs`                               | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/app/application.rs`                             | structural | Split out of upstream `src/app.rs` (4,375 lines upstream, 2,412 here plus the `src/app/` siblings).                                  |
| `src/app/borrow.rs`                                  | structural | Split out of upstream `src/app.rs`.                                                                                                  |
| `src/app/entity_map/entity_map_tests.rs`             | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/app/motion.rs`                                  | structural | Split out of upstream `src/app.rs`.                                                                                                  |
| `src/app/platform_callbacks.rs`                      | structural | Split out of upstream `src/app.rs`.                                                                                                  |
| `src/app/test_context_tests.rs`                      | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/atlas.rs`                                       | structural | Split out of upstream `src/window.rs`, which holds `Atlas` today.                                                                    |
| `src/elements.rs`                                    | structural | Module-file naming: upstream `src/elements/mod.rs`; `check module-layout` rejects `mod.rs`.                                          |
| `src/elements/div/scroll.rs`                         | structural | Scroll handle split out of `src/elements/div.rs` for `check file-size`.                                                              |
| `src/elements/div_tests.rs`                          | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/elements/img_tests.rs`                          | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/focus_trap_tests.rs`                            | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/frame.rs`                                       | structural | Local owner boundary: `FrameBuilder`, `DrawPhase` and `ElementIdStack`, all in upstream `src/window.rs`.                             |
| `src/geometry/scalars.rs`                            | structural | Split out of `src/geometry.rs` for `check file-size`.                                                                                |
| `src/interaction.rs`                                 | structural | Local owner boundary for input modality and the focus/dispatch tree; upstream keeps it in `src/window.rs` and `src/elements/div.rs`. |
| `src/interaction/focus_traversal.rs`                 | structural | Part of the local interaction owner.                                                                                                 |
| `src/key_dispatch_tests.rs`                          | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/platform/accessibility.rs`                      | structural | Local home of the platform half of upstream's `src/window/a11y.rs`.                                                                  |
| `src/render_api.rs`                                  | structural | Local renderer seam (`RenderScene`, `Renderer`); upstream calls its renderer without this indirection.                               |
| `src/text_input.rs`                                  | structural | Local owner boundary over the text-input state that upstream keeps in `src/input.rs` and `src/window.rs`.                            |
| `src/text_system/line/line_tests.rs`                 | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/text_system/line_wrapper/line_wrapper_tests.rs` | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `src/window/action_availability.rs`                  | structural | Split out of `src/window/methods.rs` for `check file-size`.                                                                          |
| `src/window/content_mask.rs`                         | structural | Split out of upstream `src/window.rs`.                                                                                               |
| `src/window/element_id.rs`                           | structural | Split out of upstream `src/app.rs`/`src/element.rs`.                                                                                 |
| `src/window/handles.rs`                              | structural | Split out of upstream `src/window.rs`.                                                                                               |
| `src/window/methods.rs`                              | structural | Split of upstream `src/window.rs` (12,433 lines there).                                                                              |
| `src/window/methods/focus.rs`                        | structural | Split of upstream `src/window.rs`.                                                                                                   |
| `src/window/methods_input.rs`                        | structural | Split of upstream `src/window.rs`.                                                                                                   |
| `src/window/methods_paint.rs`                        | structural | Split of upstream `src/window.rs`.                                                                                                   |
| `src/window/methods_paint/glyph.rs`                  | structural | Split of upstream `src/window.rs`.                                                                                                   |
| `src/window/paint_quad.rs`                           | structural | Split out of upstream `src/window.rs`.                                                                                               |
| `src/window_tests.rs`                                | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                                           |
| `tests/frame_allocations.rs`                         | structural | Local allocation harness; no upstream counterpart.                                                                                   |

### `gpui_platform` (`gpui_platform`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `gpui_apple` (`gpui_platform_apple`)

| Local path                 | Class      | Disposition                                                                                                             |
| -------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`             | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/gpui_apple.rs`        | structural | Crate root naming: upstream spells it `src/gpui_platform_apple.rs`.                                                     |
| `src/text_system_tests.rs` | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |

### `gpui_ios` (`gpui_platform_ios`)

| Local path                | Class      | Disposition                                                                                                             |
| ------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`            | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/gpui_ios.rs`         | structural | Crate root naming: upstream spells it `src/gpui_platform_ios.rs`.                                                       |
| `src/ios/keychain.rs`     | structural | Local iOS keychain support; upstream keeps the Apple keychain in `gpui_platform_apple`.                                 |
| `src/ios/process_info.rs` | structural | Local iOS process information; upstream keeps it in `gpui_platform_apple`.                                              |

### `gpui_linux` (`gpui_platform_linux`)

| Local path                                       | Class      | Disposition                                                                                                             |
| ------------------------------------------------ | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                                   | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/gpui_linux.rs`                              | structural | Local split of the Linux backend for `check file-size`.                                                                 |
| `src/linux/capabilities.rs`                      | functional | Local `PlatformCapabilities` matrix; upstream has no such surface.                                                      |
| `src/linux/headless/client.rs`                   | structural | Split of the local headless backend.                                                                                    |
| `src/linux/system_power.rs`                      | structural | Local name for upstream `src/linux/power.rs`.                                                                           |
| `src/linux/wayland/client_tests.rs`              | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `src/linux/wayland/window/capability_tests.rs`   | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `src/linux/wayland/window/rounded_rect_tests.rs` | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `src/linux/wayland/xdp_events.rs`                | structural | Split of `src/linux/xdg_desktop_portal.rs` for the Wayland backend.                                                     |
| `src/linux/x11/xdp_events.rs`                    | structural | Split of `src/linux/xdg_desktop_portal.rs` for the X11 backend.                                                         |

### `gpui_macos` (`gpui_platform_macos`)

| Local path                      | Class      | Disposition                                                                                                             |
| ------------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                  | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/accessibility_settings.rs` | functional | Local support for the platform's accessibility settings.                                                                |
| `src/capabilities.rs`           | functional | Local `PlatformCapabilities` matrix; upstream has no such surface.                                                      |
| `src/gpui_macos.rs`             | structural | Local split of the macOS backend for `check file-size`.                                                                 |
| `src/platform_support.rs`       | structural | Helpers the local `impl Platform` block is kept clear of.                                                               |
| `src/window/display_link.rs`    | structural | Local path for upstream `src/display_link.rs`.                                                                          |
| `src/window_tests.rs`           | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |

### `gpui_web` (`gpui_platform_web`)

| Local path                        | Class      | Disposition                                                                                                             |
| --------------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                    | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `examples/hello_web/LICENSE-AGPL` | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `examples/hello_web/trunk.toml`   | structural | Same file as upstream `Trunk.toml`; filename case differs.                                                              |
| `src/capabilities.rs`             | functional | Local `PlatformCapabilities` matrix; upstream has no such surface.                                                      |
| `src/gpui_web.rs`                 | structural | Crate root naming: upstream spells it `src/gpui_platform_web.rs`.                                                       |

### `gpui_windows` (`gpui_platform_windows`)

| Local path              | Class      | Disposition                                                                                                             |
| ----------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`          | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/gpui_windows.rs`   | structural | Local split of the Windows backend for `check file-size`.                                                               |
| `src/ime.rs`            | structural | Local IME owner module.                                                                                                 |
| `src/platform_tests.rs` | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `src/window_tests.rs`   | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |

### `gpui_d3d` (`gpui_renderer_d3d11`)

| Local path                      | Class      | Disposition                                                                                                             |
| ------------------------------- | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                  | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/alpha_correction.hlsl`     | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/color_text_raster.hlsl`    | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/composition.rs`            | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d11.rs`                  | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d11/directx_atlas.rs`    | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d11/directx_devices.rs`  | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d11/directx_renderer.rs` | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d12.rs`                  | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/d3d12/atlas.rs`            | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/device.rs`           | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/frame.rs`            | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/frame_context.rs`    | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/pipelines.rs`        | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/readback.rs`         | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/renderer.rs`         | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/resources.rs`        | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/upload.rs`           | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/d3d12/views.rs`            | functional | Local D3D12 backend; upstream ships a D3D11-only renderer.                                                              |
| `src/descriptors.rs`            | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/device_lost.rs`            | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/direct_write.rs`           | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/direct_write_tests.rs`     | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `src/dxgi.rs`                   | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/gpui_d3d.rs`               | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/instances.rs`              | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |
| `src/shaders.rs`                | structural | Local rendering split: vendor modules, the D3D11 subtree, and the HLSL shader pair.                                     |

### `gpui_wgpu` (`gpui_renderer_wgpu`)

| Local path                           | Class      | Disposition                                                                                                             |
| ------------------------------------ | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `.rules`                             | structural | Crate-local rules file for the local renderer seam.                                                                     |
| `LICENSE-AGPL`                       | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/gpui_wgpu.rs`                   | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/drawing.rs`       | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/frame.rs`         | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/headless.rs`      | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/pipelines.rs`     | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/resources.rs`     | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/surface.rs`       | structural | Local renderer split: `src/wgpu_renderer/` siblings and the crate root rename.                                          |
| `src/wgpu_renderer/surface_tests.rs` | structural | Test module split out to keep its owner under `check file-size`; upstream keeps it inline.                              |
| `tests/headless_renderer.rs`         | structural | Local headless renderer test; upstream has no headless wgpu path here.                                                  |

### `gpui_macros` (`gpui_macros`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `gpui_shared_string` (`gpui_shared_string`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `gpui_util` (`gpui_util`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `scheduler` (`gpui_scheduler`)

| Local path                     | Class      | Disposition                                                                                                             |
| ------------------------------ | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                 | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/scheduler.rs`             | structural | Crate root naming: upstream spells it `src/gpui_scheduler.rs`.                                                          |
| `src/test_scheduler_config.rs` | structural | Local test-scheduler configuration split.                                                                               |

### `sum_tree` (`sum_tree`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `refineable` (`refineable`)

| Local path                       | Class  | Disposition                                                                                                             |
| -------------------------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`                   | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `derive_refineable/LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `bench_metrics` (`bench_metrics`)

| Local path     | Class  | Disposition                                                                                                             |
| -------------- | ------ | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL` | policy | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |

### `http_client` (`http_client`)

| Local path               | Class      | Disposition                                                                                                             |
| ------------------------ | ---------- | ----------------------------------------------------------------------------------------------------------------------- |
| `LICENSE-AGPL`           | policy     | This tree licenses every crate `AGPL-3.0-or-later` (`crates/*/Cargo.toml`); upstream's Apache-2.0 text is not imported. |
| `src/github.rs`          | functional | Local GitHub client; no upstream counterpart in this crate.                                                             |
| `src/github_download.rs` | functional | Local GitHub download helper; same.                                                                                     |

## Tally

| Crate                | Shared files | Upstream-only (structural/policy/functional) | Local-only (structural/policy/functional) |
| -------------------- | ------------ | -------------------------------------------- | ----------------------------------------- |
| `gpui`               | 134          | 14/2/19                                      | 47/2/0                                    |
| `gpui_platform`      | 2            | 1/2/7                                        | 0/1/0                                     |
| `gpui_apple`         | 9            | 3/2/0                                        | 2/1/0                                     |
| `gpui_ios`           | 10           | 3/2/0                                        | 3/1/0                                     |
| `gpui_linux`         | 24           | 2/2/3                                        | 8/1/1                                     |
| `gpui_macos`         | 9            | 2/2/3                                        | 4/1/2                                     |
| `gpui_web`           | 15           | 11/3/7                                       | 2/2/1                                     |
| `gpui_windows`       | 16           | 2/2/1                                        | 4/1/0                                     |
| `gpui_d3d`           | 3            | 4/2/1                                        | 16/1/10                                   |
| `gpui_wgpu`          | 7            | 1/2/3                                        | 10/1/0                                    |
| `gpui_macros`        | 16           | 0/2/0                                        | 0/1/0                                     |
| `gpui_shared_string` | 2            | 0/2/0                                        | 0/1/0                                     |
| `gpui_util`          | 3            | 1/2/0                                        | 0/1/0                                     |
| `scheduler`          | 5            | 1/2/0                                        | 2/1/0                                     |
| `sum_tree`           | 5            | 0/2/0                                        | 0/1/0                                     |
| `refineable`         | 4            | 0/4/0                                        | 0/2/0                                     |
| `bench_metrics`      | 2            | 0/2/0                                        | 0/1/0                                     |
| `http_client`        | 3            | 0/2/0                                        | 0/1/2                                     |
| **total**            | **269**      | **128**                                      | **135**                                   |

Upstream-only: 45 structural, 39 policy, 44 functional. Local-only: 98
structural, 21 policy, 16 functional.

143 of the 263 divergent paths are structural, and 98 of those are on the
local side. Of the remaining 120, 60 are policy and 60 behaviour.

## Findings

1. **No upstream crate is unmapped.** All 18 crates in the standalone
   repository have a local home, including the six platform crates upstream
   renamed. No crate-level work is waiting.
2. **Structural divergence is 143 files, not a handful.** The skill calls more
   than thirty structural rows a finding rather than a task, and this
   reconciliation finds 45 upstream-side and 98 local-side. The cause is
   uniform: `check file-size` splits (`src/window/methods*.rs` against upstream's
   12,433-line `src/window.rs`, the `*_tests.rs` splits), the `gpui_platform_*`
   to `gpui_*` renames, and `elements.rs` against `elements/mod.rs`. Reconciling
   the layout with upstream would mean dropping the file-size gate and the
   `mod.rs` rule, so the answer this run recommends is to keep the layout and
   review by behaviour, as the procedure already assumes.
3. **10 functional rows are real candidates and were never decided here.**
   `gpui_linux/src/linux/display_connection.rs`, the seven missing `gpui_web`
   modules (`canvas_fallback`, `canvas_text`, `glyph_cache`, `ime_mirror`,
   `run_replacements`, `text_system`, `viewport`), and the two missing wgpu
   shader variants (`shaders_storage.wgsl`, `shaders_webgl.wgsl`). None has a
   local counterpart and none carries a recorded rejection; the local web
   platform instead reaches into `gpui_wgpu::CosmicTextSystem`. Whether these
   postdate this tree's last web and wgpu work is the first window's question.
4. **Two more functional rows have no caller on either side.** `gpui_macos`'s
   `src/quick_look.rs` and the missing `src/headless.rs` in the D3D renderer are
   unported either because nothing here would call them or because the platform
   cannot be exercised on this host. They stay `functional` with that stated
   reason instead of being quietly reclassified.
5. **The other 32 functional upstream rows carry the decision that rejected
   them.** 24 are the profiler, accessibility-debug, native-view, gesture,
   popup, notification, seed, spring, debug-overlay and hot-reload surfaces
   already recorded as `C` in the Zed-side reports; 8 are benchmark harnesses,
   which this tree replaces wholesale with `crates/bench_metrics`, `#[perf]`
   tests and criterion benches.
6. **Local behaviour upstream has no counterpart for is small but load-bearing.**
   `PlatformCapabilities` (`gpui_linux`, `gpui_macos`, `gpui_web`), the D3D12
   backend in `gpui_d3d`, `gpui_tokio`, `http_client`'s GitHub client,
   the local `Renderer`/`RenderScene` seam, and
   `interaction/focus_traversal.rs`. These are the places an absorbed upstream
   change is most likely to collide, so a window should read them before
   porting into them.
7. **Licensing is uniform and does not need attention.** Every crate is
   `AGPL-3.0-or-later` and carries only `LICENSE-AGPL`; upstream's per-crate
   `LICENSE-APACHE` and `README.md` are the 39 policy rows and are never
   imported.

## Gates

Nothing was built, so no compiler gate applies to this run. The page is the
deliverable, and the docs formatting gate is what it has to pass.

| Check                    | Result | Notes                                                   |
| ------------------------ | ------ | ------------------------------------------------------- |
| `script/prettier`        | `PASS` | `docs/` and the settings asset, pinned Prettier 3.10.1. |
| `cargo xtask check docs` | `PASS` | No code touched.                                        |

## Next window

`GPUI_LAST_REVIEWED_UPSTREAM` moved to `fff4fc1a98860f7ad9df3b543baec3b7f0c19743` with the second
window of 2026-12-10, so the next run walks commits after it, twenty at a time,
oldest first. Read in this order:

1. `crates/gpui/src` commits that touch `src/window.rs`, `src/app.rs`,
   `src/elements/div.rs` or `src/platform.rs`, because those files are split
   locally and the port lands in the sibling modules.
2. `gpui_platform_web` and `gpui_renderer_wgpu` commits, which decide finding 3.
3. Everything else through the `Prefilter`, which drops most packaging and site
   commits without a diff read.

The first window needs a full fetch, not the depth-1 fetch this reconciliation
used: `git fetch --no-tags` without `--depth`, so ancestry from
`a55e0b3cd20187632ed5da6f0bcc558eb2245e45` is walkable.

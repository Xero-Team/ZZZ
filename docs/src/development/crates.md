---
title: Crate Map
description: "How the crates are classified, where per-crate rules live, and why there is no CODEOWNERS file."
---

# Crate Map

The workspace has 216 crate directories under `crates/`, plus `vendor/`,
`extensions/`, and the tooling crates. They are not one kind of code, and
the rules that apply to them differ. This page says which kind a crate is
and where a rule about it belongs.

## Categories

| Category          | Examples                                              | What it means                                                                                                    |
| ----------------- | ----------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------- |
| Upstream-shadowed | `gpui`, `editor`, `project`, `workspace`, `ui`, `vim` | Mirrors a crate of the same name in Zed. Absorbed commits land here, so local edits conflict with the next sync. |
| Local-original    | `telegram`, `telegram_ui`                             | Written here. No upstream counterpart, so the sync never touches it.                                             |
| Vendored          | `vendor/`, `crates/grammars/vendor/`                  | Third-party snapshots. Excluded from most gates; see each gate's pathspecs.                                      |
| Extension surface | `extension_api`                                       | The wasm ABI extensions compile against. A change here breaks published extensions.                              |
| Tooling           | `tooling/xtask`, `tooling/compliance`                 | Build and release automation. Not shipped in the app.                                                            |

To classify a crate, check whether Zed has `crates/<name>` upstream. If it
does, treat a local change as a divergence the next sync will fight over,
and record it in the sync report.

## Versions

| Version  | Crates                                            |
| -------- | ------------------------------------------------- |
| `0.1.0`  | Every workspace member without a reason to differ |
| `0.2.2`  | `gpui`                                            |
| `0.8.0`  | `extension_api`                                   |
| `1.29.0` | `zzz`                                             |

`crates/zzz` is the only version that follows upstream Zed, because it is
the package the release tag is derived from; see
[Releasing ZZZ](./releasing.md). The crate versions exist to satisfy cargo,
not to promise a compatibility window: every workspace member sets
`publish = false`.

## Per-crate rules

`.rules` says a rule that applies to a single crate belongs in that crate's
own `.rules` file, which agents read alongside the root one. Today that is
`docs/.rules`, `docs/AGENTS.md` for the documentation toolchain, and
`crates/gpui_wgpu/.rules` for the three hand-written shader backends.

The empty slot is deliberate. `.rules` has a high bar — non-obvious,
repeatedly encountered, and specific enough to act on — and a crate-level
file that restates the root rules or describes the module layout goes stale
faster than the code it describes. Add one when a crate has a trap that
reviewers keep explaining:

```text
crates/<crate>/.rules
```

Write the trap, not the map: what goes wrong, and what to do instead.

## Rules a gate enforces

A rule a command can check does not belong in a crate-level `.rules` file.
The failed command already says what went wrong, and a prose copy goes stale.
Three rules work this way. The first two cover every first-party source tree —
`crates/`, `tooling/`, and `extensions/`; the third covers the `gpui` public
surface only:

| Rule                                                                | Check                               |
| ------------------------------------------------------------------- | ----------------------------------- |
| No `unwrap()`, `expect()` or panicking macro on a production path   | `cargo xtask check panicking-calls` |
| No discarded fallible result (`let _ =`, `.ok();`) without a reason | `cargo xtask check silent-discards` |
| No public API change without a refreshed snapshot                   | `cargo xtask check gpui-api`        |

The panic baseline is shrink-only. When you replace a panic with an error
path, lower the recorded count in the same change. Raising it means arguing
that the panic is the right answer, which is a design discussion, not a
baseline edit.

## How a backend answers "can I do this?"

There are two kinds of answer, and their defaults are opposite.

`PlatformCapabilities` declares the subsystems that are either wired up at
startup or not: text input, IME candidate positioning, accessibility, the
headless renderer, frame callbacks, the system bell, native prompts, clipboard
directions, and window-host services. Every flag defaults to `false`, so a
backend that forgets to declare one is treated as not having it.

`PlatformWindow::window_controls()` is a runtime query, because the answer
depends on the compositor or window manager in front of the window. Its
`Default` reports `true` for everything, so a backend that forgets to
implement it claims it can move, resize, maximize, minimize, show a window
menu, request attention, and go fullscreen.

The window-control matrix lives only in that query; `PlatformCapabilities` has
no window-control field. It used to have one, and the two answers drifted: the
title bar read the live query while `Window` gated on the declared copy, so a
backend could offer a resize in its chrome that its own matrix refused to
perform. When a backend cannot perform an operation, say so in its own
`window_controls()` and assert it in a test. The trait default means forgetting
is a silent lie, not a compile error.

## Why there is no CODEOWNERS

Review routing by path assumes reviewers per path. This repository's history
is authored overwhelmingly by one maintainer, so a `CODEOWNERS` file would
assign nearly every path to the same person and reduce to a notification
duplicate. Revisit this if ownership spreads; the classification above is
what a CODEOWNERS file would be built from.

## Related

- [Coding Standards](./coding-standards.md)
- [Glossary](./glossary.md)
- [Upstream Cherry-Pick](./upstream-cherrypick.md)

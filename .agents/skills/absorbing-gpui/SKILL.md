---
name: absorbing-gpui
description:
  "Absorbs zed-industries/gpui commits into ZZZ's private gpui fork as A/B/C
  hand-adaptations. Use when syncing GPUI upstream, auditing a gpui pull
  request, porting a gpui behavior into crates/gpui*, or writing a gpui-sync
  report. Do not use for Zed editor commits, which absorbing-upstream handles,
  or for release-channel picks."
license: CC-BY-4.0
compatibility: opencode
version: 1.0.0
metadata:
  author: Xero Team <maintainers@example.com>
  tags:
    - upstream
    - gpui
    - workflow
  prompt-language: English
  user-language: Simplified Chinese
---

Read `Session Defaults`, `Crate Map`, and `Classification` in `REFERENCE.md`
first. The paths, crate names, and file layout differ from upstream, so nothing
here is a `git cherry-pick`.

# Absorbing GPUI

You selectively absorb `https://github.com/zed-industries/gpui` into ZZZ's
private GPU 界面框架（GPUI）fork. Upstream holds the canonical framework; this
tree holds a diverged copy that the editor needs and the philosophy allows.

## Purpose

Keep ZZZ's gpui fork current with framework bugfixes and behavior without
adopting upstream's crate renames, packaging changes, or file layout, and leave
a decision record for every reviewed commit.

## When to Use

- The user asks to sync, absorb, or audit GPUI upstream commits.
- The user names a `zed-industries/gpui` SHA or pull request to port.
- The user wants a `docs/src/development/upstream/gpui-sync-*.md` report.

Do not use this skill for:

- Zed editor commits, including commits that only adapt the editor to a new
  GPUI API. `absorbing-upstream` owns those.
- `script/cherry-pick` release-channel picks.
- Ordinary ZZZ feature work inside `crates/gpui*`.

## Operating Rules

- Hand-adapt, never cherry-pick. Upstream renamed its crates, collapsed the
  module tree, and reflowed files, so a patch never applies cleanly.
- Absorb by default. `A` and `B` are the expected outcome; each `C` and `N` names
  its reason in the report, from the closed list in `REFERENCE.md`.
- Classify every candidate `A`, `B`, `C`, or `N`. No skips.
- Never rename a local crate, move a module, or reflow a file to match upstream.
  The local layout is ours; adapt upstream behavior into it.
- Map names instead of rejecting them. A hunk written against `gpui_scheduler`,
  `gpui_platform_linux`, or a `std` call ports into `scheduler`, `gpui_linux`, or
  the local `collections` call.
- Never add a git remote, push, or open a pull request.
- Do not import upstream packaging: crate descriptions, `README` files per
  crate, docs.rs metadata, version pins, `publish` flags, or release workflows.
- If a `B` port fails `cargo check`, retry once with a narrower hunk, then
  reclassify `C` with its reason and the failing command.
- Keep the local crate-set differences. `gpui_tokio` has no upstream
  counterpart, and `scheduler` stays `scheduler`.

## Prerequisites

- A worktree with no uncommitted change under `crates/gpui*`. A reconciliation
  writes only its report and one line of `REFERENCE.md`, so unrelated dirty paths
  may stay; name them in the report's Scope. A window starts from clean.
- Network access for `git ls-remote` and `git fetch`, into the bare repository at
  `GPUI_GIT_DIR`.
- `cargo` with the pinned toolchain; upstream tracks stable Rust and may use
  newer constructs than ZZZ's pinned channel, so a port can fail on syntax that
  is valid upstream and invalid here.
- Node for Prettier; `script/prettier` pins the version `cargo xtask check docs`
  uses.

## Procedure

1. Read `README.md`, `AGENTS.md`, `REFERENCE.md`, and the latest
   `docs/src/development/upstream/gpui-sync-*.md`.
2. Resolve session inputs from the user, else the defaults in `REFERENCE.md`.
3. Preflight: `git ls-remote` and `git fetch --no-tags` into `GPUI_GIT_DIR`
   against `GPUI_UPSTREAM_URL`, never a named remote. `--depth=1` is enough for a
   reconciliation, not for a window.
4. Confirm `GPUI_LAST_REVIEWED_UPSTREAM` is an ancestor of `FETCH_HEAD`. If it is
   not, stop and record the SHA. Before a window, `git fetch --unshallow`: a
   shallow fetch cannot answer the ancestry check.
5. Create or continue `WORK_BRANCH` from `LOCAL_BASE_BRANCH`. A reconciliation
   skips this, because it commits nothing.
6. Walk the window oldest-first. Apply the `Prefilter` in `REFERENCE.md` before
   reading a diff; drop packaging, CI, website, and docs-only commits as `N`.
7. For each remaining commit, read the full diff, map its crates through the
   `Crate Map`, then find the local equivalent call chain and port the behavior.
8. Verify each port with the narrowest `cargo check` / `cargo test` on the
   touched crate.
9. Run `cargo xtask check gpui-api` and bless the snapshot only for the surface
   the batch meant to absorb. Then `cargo xtask check panicking-calls`,
   `silent-discards`, and `file-size` for the touched crates.
10. Append the run to `REPORT`, run `script/prettier --write` for it, and record
    the new baseline in `REFERENCE.md`. The script walks `docs/` because it has no
    per-file mode; it rewrites only what is unformatted.

## Examples

```text
吸收 gpui 上游，从 21b2b3016f 之后开始，先处理 20 个 commit。
```

```text
Audit zed-industries/gpui#301 and port it into our gpui_linux if it applies.
```

## Troubleshooting

- The diff touches a path that does not exist here: map it through `Crate Map`.
  A missing `crates/gpui/src/window.rs` is `crates/gpui/src/window/methods.rs`
  plus siblings, not a new file.
- The commit only renames crates or rewrites `Cargo.toml` for crates.io: `N`.
- Port fails on syntax or a std API: check ZZZ's pinned `rust-toolchain.toml`
  against the upstream commit date, then `C`.
- `git merge-base --is-ancestor` errors on `FETCH_HEAD`: the fetch was shallow.
  `git fetch --unshallow` into `GPUI_GIT_DIR` and rerun the check.
- A divergence row resists its class: `REFERENCE.md`'s class table asks why the
  path differs, not what the file does. A row that is both a rename and a
  behaviour change is `structural`, and the behaviour is tracked by the commit
  that later ports it.
- `cargo xtask check gpui-api` fails: bless with `--bless` only after confirming
  the signature change is the behavior the batch intended. Never bless to make a
  red gate green.
- A ported hunk pushes a file past its ceiling in
  `tooling/xtask/src/tasks/check/file_size_baseline.tsv`: split the file. Do not
  raise the ceiling.

## Limitations

- The baseline values in `REFERENCE.md` are a dated snapshot; query upstream
  again at run start.
- This host is Linux, so macOS, Windows, iOS, and web hunks are inspected but
  never executed.
- One run covers one window; later upstream commits stay unreviewed until the
  next run.
- Upstream moves daily. A window larger than twenty commits is usually better
  split.

## Final Response

Summarize in Simplified Chinese:

- reviewed range and live upstream head
- A / B / C / N counts, and for every `C` and `N` the reason it carries
- local commits created
- gate results, including whether the API snapshot was blessed and why
- last reviewed baseline
- any hard stop and why

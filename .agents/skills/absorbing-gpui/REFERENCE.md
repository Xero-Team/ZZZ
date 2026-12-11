# Absorbing GPUI Reference

Normative rules for the `absorbing-gpui` skill.

## Contents

Read `Session Defaults`, `Crate Map`, and `Classification` first; every window
needs them. Then read only the sections the current step needs.

| If you are                        | Read                                    |
| --------------------------------- | --------------------------------------- |
| running the skill for the first time | `First Run`                          |
| classifying a commit              | `Prefilter`, `Classification`           |
| porting a hunk                    | `Crate Map`, `Layout Map`, `Adaptation` |
| checking the result               | `Verification`                          |
| writing the report                | `Report`                                |
| about to change a crate name      | `Hard Stops`                            |
| looking for a precedent           | `Worked Patterns`                       |

## Session Defaults

Override only when the user supplies a value.

```text
GPUI_LAST_REVIEWED_UPSTREAM=fff4fc1a98860f7ad9df3b543baec3b7f0c19743  # 22-commit window, 2026-12-10
GPUI_UPSTREAM_URL=https://github.com/zed-industries/gpui.git
GPUI_UPSTREAM_REF=refs/heads/main
GPUI_GIT_DIR=${TMPDIR:-/tmp}/gpui-upstream.git
LOCAL_BASE_BRANCH=main
WORK_BRANCH=sync/gpui-YYYY-MM-DD
BATCH=first 20 commits
REPORT=docs/src/development/upstream/gpui-sync-YYYY-MM-DD.md
CREATE_REMOTE=no
CREATE_PR=no
PUSH=no
```

Query `git ls-remote https://github.com/zed-industries/gpui.git refs/heads/main`
at run start. Never trust a value written in this file as the live head.

`GPUI_GIT_DIR` is a bare repository this skill owns and this tree never reads
from: `git init --bare` it once, fetch into it, and inspect upstream through
`git --git-dir="$GPUI_GIT_DIR"`. Keeping it out of the worktree is what lets a
reconciliation run without a work branch.

This is a second upstream. `absorbing-upstream` still reads
`https://github.com/zed-industries/zed.git`, and Zed-side commits that merely
adapt the editor to a new GPUI API belong to that skill, not this one.

## First Run

The two repositories do not share commit SHAs. Zed removed its in-tree copy in
`2b464f8cac` and now consumes GPUI through a pinned `rev`; the standalone
repository carries equivalent history under different SHAs. So no recorded
`LAST_REVIEWED_UPSTREAM` from the Zed ledger is usable here.

The first run is a reconciliation, not a window:

1. Create or reuse `GPUI_GIT_DIR` and fetch into it:

   ```sh
   git init --bare "$GPUI_GIT_DIR"                                    # once
   git --git-dir="$GPUI_GIT_DIR" fetch --no-tags --depth=1 \
     "$GPUI_UPSTREAM_URL" "$GPUI_UPSTREAM_REF"
   git --git-dir="$GPUI_GIT_DIR" rev-parse FETCH_HEAD
   ```

   That last SHA is `RECONCILIATION_HEAD`. `--depth=1` is allowed here and only
   here: a reconciliation reads a tree, while a window needs real ancestry.

2. Diff the trees crate by crate, over the rows of `Crate Map`:

   ```sh
   git --git-dir="$GPUI_GIT_DIR" ls-tree -r --name-only FETCH_HEAD:crates/<upstream-crate>
   ```

   Paths come back relative to that crate, so compare them against
   `crates/<local-crate>` with no prefix stripping.

3. Write `docs/src/development/upstream/gpui-divergence-YYYY-MM-DD.md` in the
   `Divergence report` shape: the crate mapping, then files upstream has and this
   tree does not, then files this tree has and upstream does not, with every row
   classified by the table below.

4. Set `GPUI_LAST_REVIEWED_UPSTREAM` to `RECONCILIATION_HEAD` and write the value
   into `Session Defaults` with the date.

5. Apply nothing, run no compiler gate, and stop. The page is the deliverable;
   `script/prettier --write` and `cargo xtask check docs` are the only gates.

A divergence row is classified by why the path differs, not by what the file
does:

| Class      | Why the path differs                                                                                                                                                     |
| ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| structural | layout: a split for `check file-size`, a crate or module rename, `elements.rs` against `elements/mod.rs`, content filed in another local crate, a test/example/asset harness |
| policy     | a gate, a licence, or a packaging rule. Per-crate `README.md` and `LICENSE-APACHE` are always `policy`                                                                   |
| functional | the trees differ in behaviour: an upstream behaviour this tree does not carry, or local behaviour upstream lacks                                                           |

Only `policy` and `functional` rows become candidates for a later window. A local
crate upstream does not have (`gpui_tokio`, `collections`) is a row of the crate
table, never a file row.

A reconciliation that finds more than thirty files of `structural` divergence is
a finding, not a task: say so, name the gate that causes it and what reconciling
would cost, and let the user decide before any further window is reviewed.

## Crate Map

Local names are stable. Never rename one to match upstream.

| ZZZ crate               | Upstream crate           | Note                                        |
| ----------------------- | ------------------------ | ------------------------------------------- |
| `gpui`                  | `gpui`                   | Local description differs                  |
| `gpui_macros`           | `gpui_macros`            |                                             |
| `gpui_platform`         | `gpui_platform`          |                                             |
| `gpui_apple`            | `gpui_platform_apple`    | Upstream renamed in #284                    |
| `gpui_ios`              | `gpui_platform_ios`      |                                             |
| `gpui_linux`            | `gpui_platform_linux`    |                                             |
| `gpui_macos`            | `gpui_platform_macos`    |                                             |
| `gpui_web`              | `gpui_platform_web`      |                                             |
| `gpui_windows`          | `gpui_platform_windows`  |                                             |
| `gpui_wgpu`             | `gpui_renderer_wgpu`     |                                             |
| `gpui_d3d`              | `gpui_renderer_d3d11`    | Masked locally; `ls-tree` prints the real name |
| `gpui_shared_string`    | `gpui_shared_string`     |                                             |
| `gpui_util`             | `gpui_util`              |                                             |
| `scheduler`             | `gpui_scheduler`         | Upstream renamed for crates.io              |
| `sum_tree`              | `sum_tree`               |                                             |
| `refineable`            | `refineable`             |                                             |
| `http_client`           | `http_client`            |                                             |
| `bench_metrics`         | `bench_metrics`          |                                             |
| `gpui_tokio`            | none                     | Stays in Zed, not part of the GPUI repo     |
| `collections`           | none                     | Zed-only; local `gpui` still depends on it  |

Verify the two ambiguous rows before a port that touches them. The first command
lists the local package names; the second lists the upstream crate directory, and
it is also what resolves the masked D3D row, because the mask is local to this
tree:

```sh
cargo metadata --no-deps --format-version 1 \
  | jq -r '.packages[] | select(.name|test("^(gpui|scheduler|sum_tree|refineable)")) | .name'
git --git-dir="$GPUI_GIT_DIR" ls-tree --name-only FETCH_HEAD:crates
```

`crates/gpui` here depends on `collections` (43 call sites), `util_macros`, and
`scheduler`. Upstream `gpui` depends on `gpui_scheduler` and has none of the
first two.

A name difference is a mapping, not a rejection. Port the hunk against the local
name: `gpui_scheduler::` is written `scheduler::`, and a call upstream routes
through `std` stays a `collections` call here when the local value already has a
`collections` type. The same holds for a module the two trees spell differently.
`unexpressible` applies only when the behavior needs a crate this workspace does
not have and cannot gain without a workspace-wide change, and that case names the
crate in the report.

## Layout Map

Upstream keeps large single files. ZZZ split them to satisfy `check file-size`.
A path absent here is usually a moved module, not a deletion.

| Upstream path                  | Local equivalent                                        |
| ------------------------------ | ------------------------------------------------------- |
| `src/window.rs`                | `src/window/methods.rs`, `methods_input.rs`, `methods_paint.rs`, `src/window/*` |
| `src/app.rs`                   | `src/app.rs`, `src/app/application.rs`, `src/app/borrow.rs`, `src/app/motion.rs` |
| `src/geometry.rs`              | `src/geometry.rs`, `src/geometry/scalars.rs`            |
| `src/platform.rs`              | `src/platform.rs`, `src/platform/*`                     |
| `src/elements/div.rs`          | `src/elements/div.rs` plus the split-out scroll handle   |
| `src/elements/list.rs`         | `src/elements/list.rs` plus siblings                    |
| `src/debug_overlay.rs`         | absent locally                                          |
| `src/gestures.rs`              | absent locally                                          |

Do not extend this table from memory. When a path is missing on both sides,
list it and resolve it in the report.

## Prefilter

`N` needs both conditions: the commit touches no `crates/*/src` path, and it falls
in one of these rows. A commit that changes runtime code is never `N`, whatever
else it also carries.

- crate rename, `Cargo.toml` version pin, `publish` flag, crate description
- per-crate `README.md`, `docs.rs` target, doc-link rewrite
- `website/`, `gpui.rs` site content, showcase entries
- CI and `script/` plumbing
- `Cargo.lock` churn with no manifest change
- agent-skill or `.claude/` / `.agents/` content
- a benchmark or example file with no `crates/*/src` hunk behind it

`N` is not a rejection of code. It means the commit has no counterpart in this
tree, so nothing is ported and nothing is recorded in the rejection ledger.

## Classification

Absorption is the default answer. `A` and `B` are the expected outcome of a
reviewed commit; `C` and `N` are exceptions, and each one owes a reason that the
report displays.

| Class | Meaning                                                            | Local commit |
| ----- | ------------------------------------------------------------------ | ------------ |
| A     | Behavior already present locally; name the local equivalent.        | No.          |
| B     | Behavior ported by hand onto current local APIs.                    | Yes.         |
| C     | Rejected, with one of the four reasons below.                       | No.          |
| N     | Not applicable, with a `Prefilter` row and no `crates/*/src` path.  | No.          |

- `A` and `B` require a local call chain, not just a matching diff hunk.
- Split a large commit when its parts classify differently. A ported bugfix plus
  an unportable refactor is `B` for the first half and `C` for the second, and
  the report carries both rows.
- Reach for `B` before `C`: retry a failing port once with a narrower hunk, and
  a mapping difference (renamed crate, renamed module, `scheduler` for
  `gpui_scheduler`) is never a reason to reject.
- `C` accepts exactly four reasons:

  | Reason               | What it covers                                                                    |
  | -------------------- | --------------------------------------------------------------------------------- |
  | `philosophy`         | a hosted default, a sign-in path, a proprietary endpoint, or telemetry            |
  | `platform-absent`    | a backend this tree does not ship (iOS gestures, Wayland popups, macOS Quick Look) |
  | `unexpressible`      | the behavior needs a crate or module this workspace refuses to gain               |
  | `waiting-dependency` | the behavior needs a dependency version this workspace has not moved to           |

- `N` is not a rejection of code. It means the commit has no counterpart here, so
  nothing is ported and nothing is recorded in the rejection ledger.
- A commit you did not read is neither `A` nor `B` nor `C` nor `N`. It stays out
  of the report and out of the baseline; it is not evidence of a decision.

## Adaptation

Port the behavior, then make the local tree pass its own rules.

- Philosophy: GPUI carries no account, telemetry, or cloud surface, so the usual
  rejects rarely appear here. Still drop a commit that adds a hosted default, a
  sign-in path, or a proprietary model endpoint.
- Panic policy: upstream may add `unwrap()` or `expect()` on a path ZZZ treats as
  production. Express the same behavior with a returned error, then lower the
  recorded count in `tooling/xtask/src/tasks/check/panicking_calls_baseline.tsv`.
- Silent discards: a ported `.ok();` or `let _ =` needs a stated reason or an
  explicit error path. `check silent-discards` enforces the baseline.
- File size: an absorbed hunk that pushes a file past its ceiling means split
  the file, never raise `file_size_baseline.tsv`.
- `mod.rs`: never introduced by a port; `check module-layout` rejects it.
- Toolchain: upstream tracks latest stable and states no MSRV. Check ZZZ's
  `rust-toolchain.toml` channel against constructs the commit introduces.

## Verification

```sh
cargo check -p gpui
cargo check -p <touched platform crate>
cargo test -p gpui <test_name>
cargo xtask check gpui-api
cargo xtask check panicking-calls
cargo xtask check silent-discards
cargo xtask check file-size
cargo xtask check module-layout
script/prettier --write docs/src/development/upstream/gpui-sync-YYYY-MM-DD.md
```

`gpui-api` blesses with `--bless`. Bless only when the changed signature is the
behavior the batch set out to absorb; a blessed snapshot records intent, so
blessing a surprise disables the gate for the next window.

## Report

One file per run, same shape as the Zed sync reports so the ledgers stay readable
side by side. A window writes the shape below; `First Run` writes a divergence
report, which has its own shape further down.

```md
---
title: GPUI Sync YYYY-MM-DD
description: Selective zed-industries/gpui sync, <n> commits after <sha>.
---

# GPUI Sync YYYY-MM-DD

## Scope

- Local base: `main` at `<sha>`
- Upstream: `https://github.com/zed-industries/gpui.git` `refs/heads/main`
- Previous reviewed baseline: `<sha>`
- Live head: `<sha>`, queried `<timestamp>`
- New reviewed baseline: `<sha>`

## Decisions

| Upstream | Class | Local commit | Disposition |
| -------- | ----- | ------------ | ----------- |

Every `C` row names its reason from the four in `Classification` and says what
the behavior needed. Every `N` row names the `Prefilter` row it matched. "Not
ported", "out of scope", or an empty disposition means the commit is unfinished
and belongs to the next window, not to this table's `C` and `N` counts.

## Applied Work

<per-commit paragraph: what changed, where it landed locally, what was omitted>

## Gates

<command and result, including whether the API snapshot was blessed>
```

The divergence report has a different shape, because it records a comparison
rather than decisions:

```md
---
title: GPUI Divergence YYYY-MM-DD
description: First reconciliation of zed-industries/gpui against this tree's GPUI fork; nothing ported.
---

# GPUI Divergence YYYY-MM-DD

## Scope

- Local base: `main` at `<sha>`
- Upstream: `https://github.com/zed-industries/gpui.git` `refs/heads/main`
- Reconciliation head: `<sha>`, queried `<timestamp>`
- Previous reviewed baseline: none; this is the first reconciliation
- New reviewed baseline: `<sha>`
- Applied: nothing
- Worktree state: <dirty paths outside `crates/gpui*`, or clean>

## How rows are classified

<the three classes from `First Run`, restated for this report, because
`structural` and `functional` are the two that get applied inconsistently>

## Crates

| Upstream crate | Local crate | Class | Note |

## Files upstream has and this tree does not

<one table per crate: path, class, disposition>

## Files this tree has and upstream does not

<one table per crate: path, class, disposition>

## Tally

<per crate: shared, upstream-only and local-only counts, then the class totals>

## Findings

<numbered. Lead with the structural total measured against the thirty-file
threshold and the gate that causes it; then the rows that are candidates; then
the rows that carry a recorded rejection; then local behaviour upstream lacks,
because that is where a port will collide>

## Gates

<`script/prettier` and `cargo xtask check docs`; no compiler gate applies>

## Next window

<the new baseline, the batch size, and which crates to read first>
```

## Hard Stops

Stop and report instead of working around:

- A port that needs `crates/gpui*` renamed, merged, or re-laid-out.
- A port that needs a local dependency dropped rather than mapped. Map first;
  stop only when the behavior genuinely cannot be expressed on the local type.
- A port that needs a `file_size_baseline.tsv` ceiling raised.
- `GPUI_LAST_REVIEWED_UPSTREAM` not an ancestor of `FETCH_HEAD`. A shallow fetch
  cannot answer this; `git fetch --unshallow` first, then decide.
- The same `B` port has failed `cargo check` twice, after one narrower retry.

## Worked Patterns

**Platform fix in a renamed crate.** A commit touching
`crates/gpui_platform_linux` maps to `crates/gpui_linux`. Read the upstream hunk,
find the same function locally, port the logic, keep the local module path.

**Behavior in a split file.** A commit changing `src/window.rs` maps to
`src/window/methods.rs` and its siblings. Locate the function by name rather than
by diff offset, because the local file is a different slice of the same code.

**Packaging sweep.** A commit that only adds `README.md` per crate, descriptions,
or `publish` flags is `N`. Record it in the report's Decisions table with `N` so
the count reconciles, but do not touch the tree.

**Dependency modernization.** A commit that removes `smol`, bumps `taffy`, or
adopts a new `wgpu` release is usually `B`: port the call-site change and keep the
local version until the workspace `deps:` commit moves. It is `C` with
`waiting-dependency` only when the behavior itself needs the new API, so no
subset of the commit applies here. Name the version gap in the report so the next
`deps:` window picks it up.

**Renamed crate.** A commit touching `gpui_scheduler` is ported into
`crates/scheduler`, a commit touching `gpui_platform_*` into `crates/gpui_*`. The
rename is a `Crate Map` lookup, never a reason to skip the commit.

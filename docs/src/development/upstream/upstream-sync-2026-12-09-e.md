---
title: Upstream Sync 2026-12-09 (fifth batch)
description: Selective Zed upstream sync, two commits after 0e7e2d57b3.
---

# Upstream Sync 2026-12-09 (fifth batch)

## Scope

- Local base: `sync/upstream-2026-12-09`, continued from `90ad768710`, the
  branch's fourth batch
- Upstream: `https://github.com/zed-industries/zed.git` `refs/heads/main`
- Previous reviewed baseline: `0e7e2d57b34ec0c743f2badf7b095dbf5727ecc0`
- Fetched head: `d68056de83980c92283bc9db0479ab0576e06b15`,
  2026-12-09T17:08Z
- New reviewed baseline: `d68056de83980c92283bc9db0479ab0576e06b15`
- Remaining after this batch: none as of the fetched head

Both commits are rejected and neither needs a local change. One repairs a
publication step in the GPUI release workflow the previous batch already
rejected the planning for, and one deletes the inline assistant, a surface this
tree never carried.

## Decisions

| Upstream   | Class | Local commit | Disposition                                                                                                                                     |
| ---------- | ----- | ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------- |
| e5d5c7a064 | C     | --           | Repairs a crate's publication step in the GPUI release workflow; this fork publishes no GPUI crates and carries no such workflow.               |
| d68056de83 | C     | --           | Removes the inline assistant, its codegen helpers and their settings; the module it deletes from is absent, so the surface does not exist here. |

## Per-Commit Narrative

### e5d5c7a064 — GPUI publication fix (C)

Rejected: the commit corrects how one GPUI crate is published in the release
workflow and in the planner it calls. This fork publishes no GPUI crates and
carries neither the workflow nor the planner, so there is nothing to fix.

### d68056de83 — inline assistant removal (C)

Rejected: the commit deletes the inline assistant widget, its terminal and
buffer codegen helpers, the prompt editor they shared, the prompt assets they
loaded, their keybindings and settings, and the hooks the agent panel, the
editor, the diagnostics toolbar and the split view kept for them. Those modules
are absent here, and the locally present files it edits carry no inline
assistant call site, so the removal has no target. The two surviving local
traces — the action namespace the app keeps in its AI allow-list and the two
setting names the settings migration has to read from old configuration — are
not what this commit changes.

## Verification

No code changed, so no build was run. The batch was verified by reading the
commit's file list against the tree: every module it deletes or rewires is
absent, and a search of the locally present files for the inline assistant
naming finds only unrelated inline diagnostics, blame and comment code.

- NOT RUN any build or test: this batch carries no local change
- PASS `cargo xtask check upstream-ledger` and `cargo xtask check docs` after
  the ledgers were regenerated

## Ledgers

Both decision ledgers are regenerated from this report with
`./script/backfill-upstream-ledger`, and `cargo xtask check upstream-ledger`
passes on the result.

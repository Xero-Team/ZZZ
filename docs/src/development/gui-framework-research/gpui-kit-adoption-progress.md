---
title: GPUI Kit Alignment — Progress Ledger
description: Phase-by-phase execution evidence for adopting gpui-kit behaviour mechanisms into ZZZ's gpui and ui crates.
---

# GPUI 借鉴 gpui-kit — 执行账本 {#progress}

本账本记录 [gpui-kit-adoption-plan.md](./gpui-kit-adoption-plan.md) 的逐阶段
执行证据。所有命令在本 Linux 主机（`rust-toolchain.toml` 固定 `1.100.1`）
实跑；原始日志在 `.tmp/gpui-kit-adoption/`，不 tracked（`.gitignore:71` 忽略
`/.tmp/`）。

**提交状态**：基线 HEAD 为 `b35a1b866a`，与计划基线一致。执行前工作树已有
两处改动——本计划文件本身与 `docs/src/SUMMARY.md` 的计划登记行——按用户要求
保留，随阶段 0 提交一并落地，未回滚也未"清理"。

## 环境 {#environment}

| 项       | 值                                                                              |
| -------- | ------------------------------------------------------------------------------- |
| 采集时间 | 2026-12-08 18:03 +01:00                                                         |
| Rust     | `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1 (3acc79c0c 2026-11-05)` |
| Host     | `Linux 7.4.0-0.rc5.261201g19cc08c1a6a6.41.fc46.x86_64 x86_64`                   |
| OS       | Fedora Linux 46（Workstation Edition Prerelease）                               |
| 会话     | `XDG_SESSION_TYPE=wayland`、`WAYLAND_DISPLAY=wayland-0`、`DISPLAY=:0`           |
| GPU      | AMD Strix Halo（Radeon 8050S/8060S Graphics），无独立显卡                       |
| 字体     | 2164 个 family；`fc-match monospace` = `Noto Sans Mono`                         |

原始输出：`.tmp/gpui-kit-adoption/phase0/environment.log`。

## 阶段记录 {#phases}

| 阶段         | 状态       | 关键命令                                                                             | 结果                                                       | 证据                             |
| ------------ | ---------- | ------------------------------------------------------------------------------------ | ---------------------------------------------------------- | -------------------------------- |
| 0 冻结基线   | `COMPLETE` | §2 证据复跑、`cargo test -p gpui --lib`、`cargo test -p ui --features accessibility` | §2 全部可复现；`316 passed` / `82+5+41 passed`，无既有失败 | `.tmp/gpui-kit-adoption/phase0/` |
| 1.1 吸收上游 | `PENDING`  | —                                                                                    | —                                                          | —                                |
| 1.2 平台读取 | `PENDING`  | —                                                                                    | —                                                          | —                                |
| 2 实时区域   | `PENDING`  | —                                                                                    | —                                                          | —                                |
| 3 焦点陷阱   | `PENDING`  | —                                                                                    | —                                                          | —                                |
| 4 度量与移交 | `PENDING`  | —                                                                                    | —                                                          | —                                |

## 阶段 0：冻结基线与空缺证明 {#phase-0}

### HEAD 与基线核对 {#phase-0-head}

`git rev-parse HEAD` = `b35a1b866a6ffab106d76bdd52043820455cf607`
（2026-12-08 17:20:39 +0100，`Keep thread_suspend on the crash path`），与计划
基线逐字一致，不需要记录差异。

计划 §6 提到的 `f75a3e1e34..b35a1b866a` 核对在本次复跑中同样成立：
`git diff --stat f75a3e1e34..b35a1b866a -- crates/gpui crates/ui` 为空，§2 的
行号因此仍然有效。

证据：`.tmp/gpui-kit-adoption/phase0/head-and-worktree.log`。

### 参考源码 {#phase-0-refs}

| 参考                 | 位置 / 版本                                                                                                                                                                                                     |
| -------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| gpui-kit             | 重新克隆到 `.tmp/gpui-kit-adoption/ref/gpui-kit`，`git rev-parse HEAD` = `704b5b85a1536385296a4ec264bd9444251c61ef`（2026-12-08 22:55 +0700）                                                                   |
| gpui-pre 0.3.16 源码 | `https://static.crates.io/crates/gpui-pre/gpui-pre-0.3.16.crate` 解包到 `.tmp/gpui-kit-adoption/ref/gpui-pre-0.3.16/gpui-pre-0.3.16`，sha256 `1187be100b89c72fde97a3cff45523ea097e8bce74e798d9395f96fdda0ff01c` |

gpui-pre 是阶段 1.1 定位上游提交的对照面；它只是 `absorbing-upstream` 的
参照源码，不进入 ZZZ 的依赖。

证据：`.tmp/gpui-kit-adoption/phase0/ref-sources.log`。

### §2 证据复跑 {#phase-0-evidence}

每行一个日志文件，命令与输出都在文件里。所有输出在本次执行中重新生成，
没有沿用计划里的转述。

| §2 观察                    | 复跑命令（摘）                                                          | 结果                                                                                     | 证据                               |
| -------------------------- | ----------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ---------------------------------- |
| 动画原语无减弱动效分支     | `grep -n "is_software_rendering\|oneshot\|synced" .../animation.rs`     | 字段仍只有 `duration/oneshot/synced/easing`；短路只在 `animation.rs:179`                 | `s2-01-animation-primitive.log`    |
| 本地无 reduce motion 读取  | `grep -ril reduce_motion crates/gpui crates/gpui_*/src crates/ui`       | 0 命中（exit 1）                                                                         | `s2-02-no-reduce-motion.log`       |
| 上游快照已有该能力         | `grep -n reduce_motion` 于 gpui-pre 0.3.16 四个文件                     | `app.rs:1060,1179,1518,1524`、`animation.rs:326,433`、`svg.rs:162`、`img.rs:317,381`     | `s2-03-upstream-gpui-pre.log`      |
| 本地无弹簧动画             | `grep -ril spring crates/gpui/src`                                      | 0 命中（exit 1）                                                                         | `s2-04-no-spring.log`              |
| `ui` 过渡走同一动画入口    | `grep -n with_animation` 于 `animation_ext.rs`、`styles/animation.rs`   | 两处都在调 `with_animation`                                                              | `s2-05-ui-animation-entry.log`     |
| `ui` 动画调用点 7 个文件   | `grep -rl with_animation crates/ui/src`                                 | 7 个文件，与计划一致                                                                     | `s2-06-ui-animation-callsites.log` |
| 平台外观已有查询与变更回调 | `grep -n "window_appearance\|on_appearance_changed" platform.rs`        | `platform.rs:342`、`platform.rs:1111`                                                    | `s2-07-platform-appearance.log`    |
| 变更回调已下达到窗口       | `grep -n "appearance_changed" app.rs`                                   | `app.rs:698` 是开窗时的首个 `window.defer(...)`，见下方更正                              | `s2-08-app-defer-appearance.log`   |
| 该回调有 8 个实现          | `grep -rn "fn on_appearance_changed" crates/`                           | 9 行 = 1 个 trait 声明 + 8 个实现                                                        | `s2-09-appearance-impls.log`       |
| 新能力开关默认全 false     | `grep -n -A40 "pub struct PlatformCapabilities" platform.rs`            | `#[non_exhaustive]`，`Default` 全 false，断言测试在 `platform.rs:3204`，失败位在 `:3208` | `s2-10-platform-capabilities.log`  |
| Linux 已有 portal 客户端   | `grep -n ashpd Cargo.toml crates/gpui_linux/Cargo.toml`                 | 工作区依赖在 `Cargo.toml:508`，`settings` 特性在 `:513`；`gpui_linux` 为可选依赖         | `s2-11-ashpd.log`                  |
| Web 已读系统偏好           | `grep -n -A14 prefers-color-scheme crates/gpui_web/src/platform.rs`     | `match_media` 写法在 `platform.rs:188-199`                                               | `s2-12-web-matchmedia.log`         |
| accessibility 族无 live 项 | `grep -n "fn aria_"` + `grep -c aria_live` 于 `div.rs`                  | 11 个 `aria_*`，`aria_live` 0 命中                                                       | `s2-13-div-aria-family.log`        |
| accesskit 提供 `Live`      | `grep -n "enum Live\|set_live\|clear_live" .../accesskit-0.25.2`        | `Off/Polite/Assertive` 与 `set_live`/`clear_live` 都在                                   | `s2-14-accesskit-live.log`         |
| headless 能断言语义节点    | `grep -n accessibility_snapshot_for_test`                               | `window/methods.rs:785`；`ui/tests/accessibility.rs` 已在用                              | `s2-15-headless-snapshot.log`      |
| 祖先焦点已可达             | `grep -n focus_next\|focus_prev` + `grep -n tab_stops interaction.rs`   | `focus.rs:39,44`；`interaction.rs:150,165`                                               | `s2-16-focus-primitives.log`       |
| 没有全局 Tab 绑定          | `grep -rn 'KeyBinding::new("tab"'` + `grep -rn '"tab"' assets/keymaps`  | 只有测试/示例与按 context 的绑定，无 `tab` → `focus_next`                                | `s2-17-tab-bindings.log`           |
| 没有焦点陷阱               | `grep -ril "focus_trap\|focus trap" crates/gpui/src crates/ui/src`      | 0 命中（exit 1）                                                                         | `s2-18-no-focus-trap.log`          |
| `ui::Modal` 不参与焦点管理 | `wc -l` + `grep -n "FocusHandle\|focus\|Tab\|Escape"` modal.rs          | 495 行，0 命中                                                                           | `s2-19-modal-no-focus.log`         |
| `ui` 没有 `init()`         | `grep -rn "fn init("` / `grep -rn "fn bind_keys"` 于 `crates/ui/src`    | 两者都 0 命中                                                                            | `s2-20-ui-no-init.log`             |
| tab 顺序可分组不可枚举子树 | `grep -n begin_group\|end_group crates/gpui/src/tab_stop.rs`            | 只有 `begin_group`/`end_group`，`TabStopMap` 无子树查询                                  | `s2-21-tab-stop-groups.log`        |
| 焦点保持已有机制           | `grep -n retained_focus_handle\|retains_focus retained_focus.rs`        | 两者都在 `utils/retained_focus.rs`                                                       | `s2-22-retained-focus.log`         |
| 无障碍角色已在 `ui` 落地   | `grep -n "Role::"` 四个组件文件                                         | 4 个文件都命中                                                                           | `s2-23-ui-a11y-roles.log`          |
| 内核有无障碍树与动作路由   | `grep -n "SemanticSnapshot\|SemanticTreeBuilder\|SemanticActionRouter"` | 三者都在 `accessibility.rs`                                                              | `s2-24-kernel-a11y.log`            |
| 文件体积余量               | `wc -l` + baseline tsv                                                  | `div.rs` 3790/4472、`window/methods.rs` 2267/2278、`interaction.rs` 752/800              | `s2-25-file-size.log`              |

### 复跑发现的两处指认偏差 {#phase-0-corrections}

两条都不改变计划的结论与范围，只是把证据指到正确的行，供后续阶段直接引用：

1. **§2「变更回调已下达到窗口」指向 `app.rs:698`**：该行是 `open_window` 里
   的首次 `window.defer(cx, |window, cx| window.appearance_changed(cx))`，
   真正的注册点是 `crates/gpui/src/window/methods.rs:358` 的
   `platform_window.on_appearance_changed(Box::new({ … }))`，回调内同样经
   `foreground_executor.spawn` 再 update。阶段 1.2 要照抄的形状在
   `methods.rs:358-370`，不是 `app.rs:698`。
2. **§15 说 `ashpd` 在 `Cargo.toml:513`、§2 说 `:508`**：两者都对——`508`
   是多行依赖条目的起始行，`513` 是其中的 `"settings"` 特性行。

### 基线测试 {#phase-0-baseline-tests}

| 命令                                        | 结果                                                                                           | 证据                            |
| ------------------------------------------- | ---------------------------------------------------------------------------------------------- | ------------------------------- |
| `cargo test -p gpui --lib`                  | `PASS`——`316 passed; 0 failed`                                                                 | `baseline-gpui-lib.log`         |
| `cargo test -p ui --features accessibility` | `PASS`——单元 `82 passed`、`tests/accessibility.rs` `5 passed`、doctest `41 passed`；`0 failed` | `baseline-ui-accessibility.log` |

基线干净，没有需要登记的既有失败。后续阶段若出现失败，一律视为本轮引入。

### 退出条件与回退 {#phase-0-exit}

空缺证明全部可复现，两份基线测试结果落盘，账本建立。本阶段是只读的：除了
`.tmp/gpui-kit-adoption/`（不 tracked）与三份文档，没有改动任何代码，回退即
撤销本阶段的提交。

## 平台欠账 `NOT RUN` {#platform-not-run}

阶段 0 不涉及平台读取，暂无条目。阶段 1.2 起逐项登记，并沿用上一轮账本的
runbook 字段（观察步骤、期望、由谁在哪台机器验证）。

## Next actions {#next}

1. 阶段 1.1：在 zed 仓库用 `git log -S reduce_motion -- crates/gpui` 定位真实
   上游提交，按 `absorbing-upstream` 记账后再动手。
2. 阶段 1.2 的形状参照 `window/methods.rs:358-370` 的外观回调，不是
   `app.rs:698`。

## Suggested .rules additions {#rules}

本阶段没有发现可复用规则；只有一条记录性建议：计划里的行号引用应在执行时
复跑，本次就发现两处指认偏差（`app.rs:698` 与 `Cargo.toml:508/513`），
两者都属于"指针位置写错、结论不变"的情况，尚不够格进入 `.rules`。

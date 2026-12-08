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

| 阶段          | 状态       | 关键命令                                                                             | 结果                                                                                          | 证据                                        |
| ------------- | ---------- | ------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------- | ------------------------------------------- |
| 0 冻结基线    | `COMPLETE` | §2 证据复跑、`cargo test -p gpui --lib`、`cargo test -p ui --features accessibility` | §2 全部可复现；`316 passed` / `82+5+41 passed`，无既有失败                                    | `.tmp/gpui-kit-adoption/phase0/`            |
| 1.1 吸收上游  | `COMPLETE` | `git log -S reduce_motion`、`cargo xtask check gpui-api --bless`                     | 上游 `d06ebb7c03` 按 B 移植；`318 passed`；快照 +2 条                                         | `.tmp/gpui-kit-adoption/phase1/`            |
| 1.2 平台读取  | `COMPLETE` | 五个后端实现、`check gpui-api --bless`、`check file-size`、`cargo xtask clippy`      | 平台值写入既有 `set_reduce_motion`；`320 passed`；快照 +5 条；Windows 目标真编译              | `.tmp/gpui-kit-adoption/phase1/`            |
| 2 实时区域    | `COMPLETE` | `aria_live` 写入端、toast/对话框各一处、`check gpui-api --bless`                     | 快照 +1 条；live 与 label 同节点断言；三个 locale 门禁回归通过                                | `.tmp/gpui-kit-adoption/phase2/`            |
| 3 焦点陷阱    | `COMPLETE` | `Div::focus_trap`、节点标记 + 上溯、`check gpui-api --bless`、`check file-size`      | `328 passed` / `79+4+2+41 passed`；快照 +3 条；三处体积超限已拆分并降基线                     | `.tmp/gpui-kit-adoption/phase3/`            |
| 4 度量与移交  | `COMPLETE` | `check all` 首次暴露的四处基线欠账、两份内核文档、四平台 runbook、账本补行           | `3 passed`（motion）；`check all` / `clippy` / Prettier 全绿；账本 `1014` 行                  | `.tmp/gpui-kit-adoption/phase4/`            |
| 后续 陷阱接线 | `COMPLETE` | 七个 `Modal::new` 接 `.focus_trap`、三处补容器句柄、`check file-size`                | `340 passed` / `82+5+5+2+41 passed`；`check all` 31 项；工作区 `clippy` 待 `settings_ui` 修好 | `.tmp/gpui-kit-adoption/focus-trap-wiring/` |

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

## 阶段 1.1：吸收上游减弱动效 {#phase-1-1}

### 上游定位 {#phase-1-1-locate}

按 `absorbing-upstream` 执行，不使用印象里的 SHA。上游是
`https://github.com/zed-industries/zed.git`，查询时 live head 为
`6f7e232ea02dc46923c552e28fabb6b896bba0ad`。

本克隆是 shallow（graft 在 `d1db0e7288`，2026-11-28），直接跑
`git log -S reduce_motion` 只会返回 graft 提交，先
`git fetch --deepen=6000` 把 `crates/gpui/src/app.rs` 的历史扩展到 2026-02-12，
再用 `git log -S reduce_motion FETCH_HEAD -- crates/gpui` 取全量命中，共三个：

| 上游提交     | 日期       | 主题                                                         | 与 `reduce_motion` 的关系                                            |
| ------------ | ---------- | ------------------------------------------------------------ | -------------------------------------------------------------------- |
| `d06ebb7c03` | 2026-07-14 | Disable all spinners in Zed (#60614)                         | **引入**：`App` 字段与访问器、`AnimationElement` 短路、动画 img 闸门 |
| `8b1497dbd2` | 2026-08-17 | gpui: Add spring animations; examples (#62778)               | 弹簧动画内部读同一 flag；该提交在账本已判 `C`                        |
| `aff99ecc32` | 2026-11-13 | gpui: Animate SVG transformations without re-rendering views | 给新引入的定时 SVG 变换加闸门                                        |

引入点用文件历史二分核对过：`crates/gpui/src/app.rs` 的 92 个提交里，
`74798c68d5`（2026-07-08）不含该字符串，紧跟的 `d06ebb7c03` 含，中间没有别的
提交。

原始输出：`.tmp/gpui-kit-adoption/phase1/upstream-location.log`。

### 分类与取舍 {#phase-1-1-classes}

| 上游提交     | 分类 | 处理                                                                                                               |
| ------------ | ---- | ------------------------------------------------------------------------------------------------------------------ |
| `d06ebb7c03` | `B`  | 移植三个 gpui hunk；设置项、`ui/scrollbar`、`workspace/notifications`、`zed` 接线一律省略                          |
| `8b1497dbd2` | `C`  | 维持 `docs/src/development/upstream-rejected.tsv:560` 的既有判定，本地无弹簧，不做任何改动                         |
| `aff99ecc32` | `C`  | 本地 `Svg` 没有 `TimedTransformation`/`is_animated`，闸门没有调用点；图标动画走 `with_animation`，已被内核短路覆盖 |

`d06ebb7c03` 为什么是 `B` 而不是 `A`：ZZZ 的 `crates/gpui/src/elements/animation.rs`
是 354 行的本地形状（无 `max_fps`、无 `steps`、无弹簧），上游同文件此时已是
1185 行；直接 `cherry-pick` 会把被拒的弹簧与未采纳的 steps 一并带进来。冲突点
恰好是计划 §7 预告的那处——本地 `animation.rs:179` 的
`is_software_rendering()` 短路与 `synced` 相位计算。

**保留**：

- `App::reduce_motion` / `App::set_reduce_motion`（后者变更时 `refresh_windows()`）。
- `AnimationElement::request_layout` 的短路：置位后 one-shot 取 `1.0`、repeat 取
  `0.0`，取链尾动画的 index，并且不请求下一帧。软件渲染短路原样留在 else 分支。
- 动画 `img` 的两处闸门：帧推进与 `request_animation_frame`。
- `Window::request_animation_frame` 的文档补充：装饰性动画应走
  `with_animation`，直接调用时先看 `App::reduce_motion()`。
- 内核测试两条：`test_repeating_animation_schedules_animation_frames`、
  `test_reduce_motion_renders_single_static_frame`（上游同名断言的后继）。

**省略**（每条都有本地理由，不是"看起来不相关"）：

- `assets/settings/default.json`、`settings_content`、`settings_ui`、
  `settings/src/vscode_import`、`workspace/notifications`、`zed/zed.rs`：这套是
  "用户在 settings.json 里选 `reduce_motion"` 的写入面。计划 §7 1.2 明确只补
  "从平台读进已有 flag"，不建第二条写入 API，所以整段写入面不进 ZZZ。
- `crates/ui/src/components/scrollbar.rs`：上游给滚动条加了独立的
  `reduce_motion` 判断。本地滚动条不经过该路径，且计划把 `ui` 的过渡留给
  内核短路统一处理。
- `crates/gpui/src/window.rs` 的 `simulate_next_frame`：那是一个
  `test-support` 公开方法。ZZZ 已有 `TestWindow::simulate_frame_request`
  （`platform/test/window.rs:178`），不需要新增第二套测试帧驱动 API，因此内核
  测试改用后者；`require_presentation: true` 是必需的，测试窗口自报 inactive，
  普通请求会被节流推迟。
- `Svg` 闸门（`aff99ecc32` 的一部分）：本地 `crates/gpui/src/elements/svg.rs`
  278 行，没有定时变换，没有 `is_animated`，没有 sprite 动画，闸门无处可挂。

**文件体积**：`app.rs` 原本会涨到 2466 行越过 2453 的基线，按 AGENTS 的要求
拆文件而不是抬基线——两个访问器放进新文件 `crates/gpui/src/app/motion.rs`
（`mod motion;` 挂在 `app.rs` 的模块表里），`app.rs` 因此是 2452 行。
`img.rs` 的闸门改成先算 `should_animate`，保持在 1021 行的基线上。

### 已知的本地前史 {#phase-1-1-history}

这不是本地从未有过的能力。同步账本记着 ZZZ 早先**删除过**该 API：
`upstream-sync-2026-08-27.md:975` 写"`cargo check` failed because ZZZ removed
`reduce_motion` and `telemetry` fields"，`upstream-sync-2026-09-06.md:65` 写
"`reduce_motion` gating was omitted because ZZZ removed that API"。所以阶段 1.1
是**重新吸收一条此前被删掉的公开 flag**，阶段 1.2 才给它第一个真实调用方。
这条要进同步报告的 divergence 清单。

（本克隆的 `git log -S -- <path>` 在 ZZZ 自己的历史上不可用：带 pathspec 时
返回空、不带时正常，疑似 partial-clone 与 shallow 组合的简化问题。上文的删除
判断因此以同步账本的文字记录为证据，而不是用 pickaxe 反推。）

### 验证 {#phase-1-1-verification}

| 检查                                        | 结果                                                                |
| ------------------------------------------- | ------------------------------------------------------------------- |
| `cargo test -p gpui --lib`                  | `PASS`——`318 passed; 0 failed`（基线 316 + 2 条新测试）             |
| `cargo test -p ui`                          | `PASS`——`79 + 2 + 41 passed`，含新测试目标 `reduce_motion`          |
| `cargo test -p ui --features accessibility` | `PASS`——`82 + 5 + 2 + 41 passed`                                    |
| `cargo xtask check gpui-api --bless`        | 只新增 `App::reduce_motion`、`App::set_reduce_motion` 两条，2831 条 |
| `cargo xtask check file-size`               | `PASS`（`app.rs` 2452/2453、`img.rs` 1021/1021）                    |
| `cargo xtask clippy`                        | `PASS`                                                              |
| `script/prettier`                           | `PASS`                                                              |

`gpui_macos`、`gpui_windows` 不涉及本阶段改动（没有后端代码），因此本阶段没有
新的 `NOT RUN` 平台项。

### 回退 {#phase-1-1-rollback}

撤销本阶段提交即恢复；`gpui-api` 快照随 `--bless` 回退两条。`ui` 的两条新测试
与被测代码同在一个提交里，一起撤销。上游三条提交没有在本地落地任何
`cherry-pick`，所以不涉及吸收账本的撤销。

阶段 0 不涉及平台读取，暂无条目。阶段 1.2 起逐项登记，并沿用上一轮账本的
runbook 字段（观察步骤、期望、由谁在哪台机器验证）。

## 阶段 1.2：平台读取接入 {#phase-1-2}

### 形状 {#phase-1-2-shape}

计划 §7 1.2 点名三处公开面，落地后与计划逐字一致：

| 面                                             | 位置                                        | 形状                                                                    |
| ---------------------------------------------- | ------------------------------------------- | ----------------------------------------------------------------------- |
| `AccessibilitySettings`                        | `crates/gpui/src/platform/accessibility.rs` | `{ reduce_motion: bool }`，`Debug, Clone, Copy, Default, PartialEq, Eq` |
| `Platform::accessibility_settings()`           | `platform.rs:1187` 一带                     | 默认实现返回 `Default`                                                  |
| `Platform::on_accessibility_settings_changed`  | 同上                                        | 默认空实现，形状照 `on_appearance_changed`                              |
| `PlatformCapabilities::accessibility_settings` | `platform.rs:721` 的结构                    | 字段默认 `false`，默认值语义"忘记声明即不支持"                          |

`AccessibilitySettings`、`AccessibilityUpdate`、`AccessibilityCallbacks` 与
`AccessibilityBridge` 一起搬进了新文件 `platform/accessibility.rs`：`platform.rs`
本阶段会涨过 3430 行的基线，按 AGENTS 的要求拆文件而不是抬基线。`platform.rs`
重导出了这三个类型（`AccessibilityCallbacks` 仍在 `#[cfg(feature =
"accessibility")]` 下），因此 `gpui::AccessibilityUpdate` 一类公开路径没有变化。
`crates/gpui/api-snapshot.txt` 确实多出 4 条 `use accessibility::...` 重导出行，
与新公开面一起构成本阶段快照的净变化。

### App 侧：缓存 + 单一写入面 {#phase-1-2-app}

`App::new` 构造时读一次 `platform.accessibility_settings()`，把结果放进新字段
`App::accessibility_settings`，并用同一个值初始化 `reduce_motion`——后端在启动
时报告"减弱动效"，第一批窗口就不用等一次通知。平台回调
（`crates/gpui/src/app/platform_callbacks.rs`）重新读平台值、更新缓存，然后调用
吸收来的 `App::set_reduce_motion(settings.reduce_motion)`。

这一层没有新增写入 API：`set_reduce_motion` 仍是唯一的写入口，`accessibility_settings()`
是只读访问器。计划 §8 记录的权衡"保留上游公开 setter、不自建第二条写入面"因此
成立。

`app.rs` 里原有的四条 `Platform::on_*` 注册（键盘布局、热状态、系统唤醒、退出）
连同新增的第五条一起搬进了 `crates/gpui/src/app/platform_callbacks.rs`：`app.rs`
同样会越过 2453 行的基线。闭包语义一字未改。

### 平台后端 {#phase-1-2-backends}

| 后端          | 读取                                                                                    | 变更通知                                                                                                | 能力位  |
| ------------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | ------- |
| X11 / Wayland | XDG portal `org.freedesktop.appearance` 的 `reduced-motion`；启动时读一次，之后订阅信号 | portal 的 `SettingChanged`，转成 `Event::ReducedMotion(bool)` 进 `XDPEventSource`                       | `true`  |
| Web           | `matchMedia("(prefers-reduced-motion: reduce)")`                                        | `MediaQueryList` 的 `onchange`                                                                          | `true`  |
| Windows       | `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`，取反                               | `WM_SETTINGCHANGE` 的 `wparam == SPI_SETCLIENTAREAANIMATION` → `WM_GPUI_ACCESSIBILITY_SETTINGS_CHANGED` | `true`  |
| macOS         | `NSWorkspace.accessibilityDisplayShouldReduceMotion`                                    | `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`（注册在 workspace 自己的通知中心）        | `true`  |
| iOS           | 不覆写，继承默认                                                                        | 继承默认空实现                                                                                          | `false` |
| headless      | 不覆写，返回 `Default`                                                                  | 空实现                                                                                                  | `false` |
| test          | `TestPlatform` 里可设的 `Cell<AccessibilitySettings>`                                   | 存下回调，`set_accessibility_settings` 时触发                                                           | `false` |

Linux 两条实现的重点是 `RefCell` 重入：回调会经 `with_common` 回读新值，所以
必须先把回调从 borrow 里取出来再调用。`LinuxClient::set_accessibility_settings`
（`platform.rs:63`）把这段写成 trait 默认方法，X11 直接复用。Wayland 不能这么做
——那里唯一的句柄是弱指针，包成 `WaylandClient` 会触发它清空窗口的 `Drop`——
所以 Wayland 侧在 `wayland/xdp_events.rs` 里走同一套"取出、调用、放回"。

Web 的坑是 `web_sys` 没有把 `MediaQueryList` 暴露成 `EventTarget`，现有的
`EventListenerHandle` 用不上；换用 `set_onchange`，闭包存在 platform 的字段里
保活，否则 DOM 会持有已释放的函数。

### 跨平台验证 {#phase-1-2-verify}

| 命令                                                                                         | 结果                                      |
| -------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `cargo test -p gpui --lib`                                                                   | `PASS`——`320 passed; 0 failed`            |
| `cargo test -p gpui --lib --features accessibility`                                          | `PASS`——`332 passed; 0 failed; 1 ignored` |
| `cargo test -p ui`                                                                           | `PASS`——`79 + 2 + 41 passed`              |
| `cargo test -p ui --features accessibility`                                                  | `PASS`——`82 + 5 + 2 + 41 passed`          |
| `cargo check -p gpui_linux --features x11,wayland`                                           | `PASS`                                    |
| `RUSTC_BOOTSTRAP=1 cargo check --locked -p gpui_web --tests --target wasm32-unknown-unknown` | `PASS`                                    |
| `cargo check -p gpui_windows --target x86_64-pc-windows-msvc`                                | `PASS`——本阶段唯一一次真编译 Windows 后端 |
| `cargo xtask check gpui-api`                                                                 | `PASS`——快照 `2840` 条                    |
| `cargo xtask check file-size`                                                                | `PASS`（拆分后）                          |
| `cargo xtask clippy`                                                                         | `PASS`                                    |
| `script/prettier`                                                                            | `PASS`                                    |

Windows 目标是被真正编译过的，不是"写完就算"：`crates/gpui_windows` 里
`BOOL` 的路径（`windows::core::BOOL`，不是 `Win32::Foundation::BOOL`）就是这样
才被编译器纠正的。计划 §7 留的待确认项"`gpui_windows` 是否已启用
`Win32_UI_WindowsAndMessaging`"由此确认：`SPI_GETCLIENTAREAANIMATION` 与
`SPI_SETCLIENTAREAANIMATION` 都从该特性来，编译通过即已启用。

macOS 没有对应目标（`rustup target list --installed` 里没有 Apple 目标，
Linux 主机也不能交叉编译 AppKit），因此只有 macOS 是 `NOT RUN`。

### 测试 {#phase-1-2-tests}

`crates/gpui/src/app/motion.rs` 新增两条 App 级测试，覆盖计划 §7 要求的
true/false 两种取值：

| 测试                                        | 断言                                                                                      |
| ------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `platform_preferences_seed_the_app`         | 默认平台 → `reduce_motion == false`；`reduce_motion: true` 启动 → 缓存与 flag 同时为真    |
| `platform_preference_changes_reach_the_app` | `false → true → false` 两次通知后，`accessibility_settings()` 与 `reduce_motion()` 都跟随 |

为此 `TestPlatform` 记住最后报告的值与回调，新增
`set_accessibility_settings`（在 `App::new` 之前调用时等价于"启动时就是这个值"），
`TestApp` 新增 `with_accessibility_settings`。`TestApp::platform()` 只在
`#[cfg(test)]` 下可见——它只在测试里用得到。

### 为体积基线做的拆分 {#phase-1-2-splits}

本阶段六个文件会越过各自的基线，全部拆文件，没有一处抬基线：

| 文件                                                    | 新家                                                           | 理由                                                |
| ------------------------------------------------------- | -------------------------------------------------------------- | --------------------------------------------------- |
| `gpui/src/platform.rs`                                  | `platform/accessibility.rs`                                    | 无障碍四类型整组搬走，公开路径靠重导出保持          |
| `gpui/src/app.rs`                                       | `app/platform_callbacks.rs`                                    | 五条 OS 通知注册集中一处，`app.rs` 回到构造本身     |
| `gpui_linux/src/linux/platform.rs`                      | `linux/system_power.rs`                                        | sysfs 电源探测与平台实现无关                        |
| `gpui_linux/src/linux/{x11,wayland}/{client,window}.rs` | `linux/capabilities.rs`、`linux/{x11,wayland}/xdp_events.rs`   | 三家后端的能力矩阵并列可比；portal 事件分发自成一体 |
| `gpui_macos/src/platform.rs`                            | `macos/accessibility_settings.rs`、`macos/platform_support.rs` | 系统偏好读取独立；`msg_send!` 小工具移出平台实现    |
| `gpui_macos/src/window.rs`、`gpui_web/src/window.rs`    | `macos/capabilities.rs`、`web/capabilities.rs`                 | 能力矩阵与控件矩阵一处对照                          |

拆分后 10 个文件的基线按"只降不升"同步下调（`app.rs` 2453→2412、
`platform.rs` 3430→3384、`gpui_linux/platform.rs` 1289→1268、
`wayland/client.rs` 3094→3059、`wayland/window.rs` 2082→2064、
`x11/client.rs` 3176→3157、`x11/window.rs` 2123→2106、
`gpui_macos/platform.rs` 1817→1807、`gpui_macos/window.rs` 3772→3746、
`gpui_web/window.rs` 903→879）。

### 光标闪烁的判定 {#phase-1-2-blink}

计划 §7 指到 `crates/editor/src/cursor_animation.rs`，实际理由写在
`crates/editor/src/blink_manager.rs`：闪烁由 `BlinkManager` 驱动，而
`cursor_animation.rs` 管的是光标移动的弹簧动画——后者**正好**受
`reduce_motion` 影响，不该被写成例外。`BlinkManager` 的字段注释写明它忽略
`reduce_motion` 的两条理由：它不是用户在等待的过渡动画，而是插入符本身；它
已经有 `cursor_blink` 这个用户开关，再叠一层会改变文本编辑的读法而不是动效。

### NOT RUN {#phase-1-2-not-run}

| 项                 | 原因                              | runbook                                                                                                                                              |
| ------------------ | --------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- |
| macOS 读取与通知   | 无 Apple 目标，Linux 不能交叉编译 | 在 macOS 上 `cargo run`，系统设置 → 辅助功能 → 显示 → 打开"减弱动态效果"，期望 `Spinner` 类动画立即静止；关掉后恢复。验证者：持有 macOS 主机的维护者 |
| iOS                | 同上，且不是本轮范围              | 后续若 iOS 需要，实现 `IosPlatform::accessibility_settings()` 覆写；当前继承默认即"不支持"                                                           |
| Windows 运行时观察 | 无 Windows 主机                   | 编译已过；在有 Windows 的机器上切换"设置 → 辅助功能 → 视觉效果 → 动画效果"，期望 `WM_SETTINGCHANGE` 进来后动画停止                                   |

### 回退 {#phase-1-2-rollback}

撤销本阶段提交即恢复：`Platform` 两个默认方法、`PlatformCapabilities` 一个字段
回到不存在，六个拆分文件合回原处，`gpui-api` 快照随 `--bless` 回退 5 条公开面。
Linux/Wayland/X11、Web、Windows、macOS 的后端实现全部与被测代码同在一个提交里。

## 阶段 2：实时区域 {#phase-2}

### 形状 {#phase-2-shape}

计划 §8 的三处公开面逐字落地：

| 面                                            | 位置                                 | 形状                                                                                            |
| --------------------------------------------- | ------------------------------------ | ----------------------------------------------------------------------------------------------- |
| `Interactivity::accessibility_live`           | `div.rs:1951`                        | `Option<accesskit::Live>`，与其余 `accessibility_*` 同处 `#[cfg(feature = "accessibility")]` 块 |
| `StatefulInteractiveElement::aria_live(Live)` | 紧随 `aria_toggled`（`div.rs:1253`） | 签名与既有 `aria_*` 一致：`fn aria_live(mut self, live: accesskit::Live) -> Self`               |
| `Div::write_a11y_info`                        | `div.rs:1644`                        | `node.set_live(live)`，写在与 `set_toggled` 相邻处                                              |

写入端在**元素自己的** `write_a11y_info` 里（读 `self.interactivity`），不是
`Stateful<Div>` 的转发壳；组件侧只负责喂属性。节点 ID 仍由元素全局 ID 派生，
没有为了播报而每帧换 ID——换 ID 等于每帧新建节点，读屏会把整段重念一遍。

### `ui` 侧的两个调用点 {#phase-2-ui}

| 组件                | 角色                | live 值     | 理由                                     |
| ------------------- | ------------------- | ----------- | ---------------------------------------- |
| `AnnouncementToast` | `Role::Status`      | `Polite`    | 公告不打断当前朗读，等读屏把手上这句念完 |
| `AlertModal`        | `Role::AlertDialog` | `Assertive` | 需要用户立刻决定的对话框，必须插队       |

两个组件都只加一行，没有动它们的结构、标签来源或 dismiss 逻辑。其余组件按
计划「不在本阶段批量铺开」保持原样。

`AlertModal` 的 `live` 写在 `if let Some(label) = accessibility_label` 分支里：
没有 label 就没有可播报的文本，只写 live 反而会让 macOS/UIA 静默（见下）。
由于该分支的 `accessibility_label` 已经 `or_else(|| self.title.clone())`，
带标题的对话框一定进得去。

### 文本属性：为什么 label 与 live 必须一起出现 {#phase-2-text}

gpui-kit 的 `LiveRegion` 文档记 macOS 读 `value`、UIA 与 AT-SPI 读 `name`。
核对本仓库实际使用的 accesskit 适配器，结论比文档更具体：

| 适配器                     | 触发条件                                                                 | 播报文本              |
| -------------------------- | ------------------------------------------------------------------------ | --------------------- |
| `accesskit_macos 0.27.3`   | `event.rs:237`——`node.live() != Live::Off && label().is_some()`          | `label()`             |
| `accesskit_windows 0.35.3` | `adapter.rs:256`——`wrapper.name().is_some() && node.live() != Live::Off` | 节点 name（即 label） |
| `accesskit_unix 0.24.2`    | 源码里**没有** `Live` 的任何引用                                         | 不发事件              |

即：macOS 与 Windows 都要求「live + label」同时成立才发事件，只写 live、不
给文本属性的节点在两边都被静默丢弃。`Div::write_a11y_info` 本来就写 label，
方向一致，本阶段因此不需要再补 `value`。

AT-SPI 那条是本阶段唯一的缺口：属性会经由 `accesskit_unix` 同步到节点
（`Live` 已在节点上），但 unix 适配器不监听它，所以 Linux 读屏收不到播报。
这属于上游适配器行为，不在本仓库可改范围，标 `NOT RUN` 并写进 runbook。

### 验证 {#phase-2-verify}

| 命令                                                         | 结果                                          |
| ------------------------------------------------------------ | --------------------------------------------- |
| `cargo test -p gpui --lib`                                   | `PASS`——`320 passed; 0 failed`                |
| `cargo test -p gpui --lib --features accessibility`          | `PASS`——`332 passed; 0 failed; 1 ignored`     |
| `cargo test -p ui`                                           | `PASS`——`79 + 2 + 41 passed`                  |
| `cargo test -p ui --features accessibility`                  | `PASS`——`82 + 5 + 2 + 41 passed`              |
| `cargo xtask check locale-keys`                              | `PASS`——`4137 keys`（无新增文案）             |
| `cargo xtask check locale-placeholders` / `locale-fallbacks` | `PASS`                                        |
| `cargo xtask check gpui-api`（`--bless` 后复跑）             | `PASS`——快照 `2841` 条，只多 `aria_live` 一条 |
| `cargo xtask check file-size`                                | `PASS`——`div.rs` 3808/4472                    |
| `cargo xtask clippy`                                         | `PASS`                                        |
| `script/prettier`                                            | `PASS`                                        |

本阶段没有新增用户可见文案：播报内容由调用方传入（toast 的 heading 与
description、对话框的 title），内核里没有字符串，三个 locale 门禁因此只是
回归确认，不需要改 `assets/locales/*.json`。

快照的唯一新增是
`StatefulInteractiveElement::aria_live trait-method mut self , live : accesskit :: Live
-> Self`；`Interactivity` 的字段是 `pub(crate)`，不进快照。

### 测试 {#phase-2-tests}

计划要求「`ui` 侧节点带预期 live 值」，落在既有的
`crates/ui/tests/accessibility.rs::components_emit_roles_labels_and_state`——它
已经用 `Window::accessibility_snapshot_for_test()` 取语义树并逐节点断言，
本阶段在那两个节点上各加一条：

| 断言                                           | 覆盖                                  |
| ---------------------------------------------- | ------------------------------------- |
| `alert_dialog.live() == Some(Live::Assertive)` | 对话框的紧急级别映射对了              |
| `status.live() == Some(Live::Polite)`          | toast 的非打断级别映射对了            |
| 两条都先断言 `label()`，再断言 `live()`        | 「live 与文本同时存在」这条适配器前提 |

断言 `live()` 而不是「快照里有 `Live` 字段」是刻意的：`Option` 让「没设置」
与「设成 `Off`」可区分，测试因此能抓住「设了属性但值不对」和「压根没设」两种
退化。

### NOT RUN {#phase-2-not-run}

| 项                       | 原因                           | runbook                                                                                                                                                      |
| ------------------------ | ------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| macOS VoiceOver 实际播报 | 无 Apple 目标                  | 在 macOS 上开 VoiceOver，让 toast 的标题发生变化，期望自动念出「Update available」；`AlertModal` 期望抢在正在朗读的内容之前。验证者：持有 macOS 主机的维护者 |
| Windows 讲述人实际播报   | 无 Windows 主机                | 开讲述人 + `UIA_LiveRegionChangedEventId` 监听，同一场景复跑                                                                                                 |
| Linux AT-SPI 实际播报    | `accesskit_unix` 不处理 `Live` | 用 `accerciser` 观察 `live` 属性已同步但无 announce 事件；要补播报需要等上游适配器支持，或在应用层自己做 AT-SPI 调用                                         |

### 回退 {#phase-2-rollback}

属性写入是纯增量：删掉两个组件的 `.aria_live(...)` 即恢复原状，节点其余属性
不受影响；`Interactivity` 字段与 trait 方法的改动一起撤销，`gpui-api` 快照随
`--bless` 回退一条。

## 阶段 3：焦点陷阱 {#phase-3}

### 形状 {#phase-3-shape}

计划 §9 的公开面落地为**一个** builder，而不是三个方法：

| 面                                | 位置                    | 形状                                                              |
| --------------------------------- | ----------------------- | ----------------------------------------------------------------- |
| `Div::focus_trap(&FocusHandle)`   | `div.rs:1542`           | 置位 `Interactivity::focus_trap`、挂 Tab 监听、末尾 `track_focus` |
| `Interactivity::focus_trap`       | `div.rs:1951`           | `bool`，prepaint 时一次性读（`div.rs:2151`）                      |
| `DispatchNode::is_focus_trap`     | `key_dispatch.rs:92`    | `bool`，由 `move_node` 一并搬运（`key_dispatch.rs:297`）          |
| `DispatchTree::set_focus_trap`    | `key_dispatch.rs:235`   | 标记当前活动节点                                                  |
| `DispatchTree::active_focus_trap` | `key_dispatch.rs:243`   | 从焦点节点沿 `parent` 上溯，返回最近陷阱的 `focus_id`             |
| `Window::set_focus_trap`          | `methods_paint.rs:1066` | `pub(crate)`，紧跟 `set_focus_handle` 调用（`div.rs:2149`）       |

`set_focus_handle` 的签名没动——它是 `pub`，外部元素实现方也在用。标记必须
写在同一节点上，因此只能在它之后追加一个 `pub(crate)` 方法。

### 陷阱感知的焦点推进 {#phase-3-traversal}

`InteractionOwner::focus_next` / `focus_prev` 移进
`crates/gpui/src/interaction/focus_traversal.rs`（`interaction.rs` 到 800 行
默认上限，新增的遍历逻辑把它推过线）。语义按 §9 的算法：

```text
trap = tree.active_focus_trap(focused)
first = tab_stops.next/prev(focused)          // 无陷阱时到此为止
若 trap 为空 → 聚焦 first，返回
candidate = first
loop:
    trap.contains(candidate) → 聚焦 candidate，返回   // 包含判定先做
    next = tab_stops.next/prev(candidate)
    next 回到 first → 跳出                            // 一个完整循环
    candidate = next
一圈无候选 → 聚焦 trap 容器本身
```

包含判定先于终止判定是刻意的：陷阱里只有一个 Tab 站时 `next` 返回的还是
它自己，先判终止会把焦点推给容器，用户看到一次可见跳动。这条由
`trap_with_a_single_tab_stop_does_not_move_focus` 锁住。

### 绑定让位 {#phase-3-binding}

`on_key_down` **不是**「没有绑定命中时才跑」：`dispatch_key_event` 执行完命中
绑定后，只要事件仍在传播就继续走 `finish_dispatch_key_event` 再到
`dispatch_key_down_up_event`。因此 `dispatch_key_event` 在派发监听器前把
「本次按键有命中绑定」记进 `InteractionOwner::key_event_had_binding`
（`interaction.rs:46`，写入点 `:475`），陷阱监听器据此让位。

这样 `editor::Tab`（插入缩进、不停止传播）不受影响是机制保证，不是靠上下文
优先级推断。监听器在真正推进后调 `cx.stop_propagation()`，避免外层陷阱对同
一次按键再推一格。

### `ui` 侧接线 {#phase-3-ui}

| 组件               | 改动                                                                    | 理由                                                                                          |
| ------------------ | ----------------------------------------------------------------------- | --------------------------------------------------------------------------------------------- |
| `ui::Modal`        | 新增 `.focus_trap(&FocusHandle)`（`modal.rs:42`，作用在内层 container） | `Modal` 是 `RenderOnce`、每帧重建，句柄必须由持有打开状态的视图在外层建一次，否则 ID 每帧都变 |
| `ui::AlertModal`   | `track_focus` 更名 `focus_trap`（`alert_modal.rs:104`），行为不变       | 名字原来只说「追踪焦点」，现在它确实约束 Tab；参数形状不变，省得一个组件里两个近义名          |
| `workspace` 调用点 | `security_modal.rs:133` 跟随更名                                        | 唯一调用点                                                                                    |

焦点进入与归还都归调用方：本阶段不替调用方 `focus()`，也不改关闭路径。计划
§9 里 38 处 `Modal::new` 调用点按期留到阶段 4 收尾。

### 验证 {#phase-3-verify}

| 命令                                                                                             | 结果                                                         |
| ------------------------------------------------------------------------------------------------ | ------------------------------------------------------------ |
| `cargo test -p gpui --lib`                                                                       | `PASS`——`328 passed; 0 failed`（新增 8 条内核用例）          |
| `cargo test -p gpui --lib --features accessibility`                                              | `PASS`——`340 passed; 0 failed; 1 ignored`                    |
| `cargo test -p ui`                                                                               | `PASS`——`79 + 4 + 2 + 41 passed`（新增 `focus_trap` 4 条）   |
| `cargo test -p ui --features accessibility`                                                      | `PASS`——`82 + 5 + 4 + 2 + 41 passed`                         |
| `cargo check -p gpui_linux` / `-p gpui_windows --target x86_64-pc-windows-msvc` / `-p workspace` | `PASS`——三处均真编译通过                                     |
| `cargo xtask check gpui-api`（`--bless` 后复跑）                                                 | `PASS`——快照 `2844` 条，新增 3 条，无意外条目                |
| `cargo xtask check file-size`                                                                    | `PASS`——三处超限已拆分，基线同步下调                         |
| `cargo xtask clippy`                                                                             | `PASS`                                                       |
| `script/prettier` / `cargo xtask check docs`                                                     | `PASS`                                                       |
| `cargo perf-test -p gpui`                                                                        | `NOT RUN`——本机 `hyperfine 2.0.0` 移除了 `--time-unit`，见下 |

快照新增三条，全部是预期内的：

```text
DispatchTree::active_focus_trap method & self , focused : FocusId -> Option < FocusId >
DispatchTree::set_focus_trap method & mut self
Div::focus_trap method mut self , container : & FocusHandle -> Self
```

`Interactivity::focus_trap` 与 `Window::set_focus_trap` 是 `pub(crate)`，不进
快照。

### 测试 {#phase-3-tests}

计划 §9 的 8 条内核用例逐条落地，文件名与计划一致
（`crates/gpui/src/focus_trap_tests.rs`，在 `gpui.rs:36` 声明）：

| #   | 计划用例                  | 测试                                              | 断言要点                                            |
| --- | ------------------------- | ------------------------------------------------- | --------------------------------------------------- |
| 1   | 三个子项 + 一个外部项回卷 | `trap_wraps_at_its_own_edges`                     | 末项 Tab 回首项；首项 Shift-Tab 回末项              |
| 2   | 嵌套陷阱只前进一格        | `nested_trap_advances_once_and_stays_inside`      | 停在内层，不回卷到外层                              |
| 3   | 零个 Tab 站的陷阱         | `trap_without_tab_stops_focuses_the_container`    | 聚焦容器本身，不空转                                |
| 4   | 陷阱内只有一个 Tab 站     | `trap_with_a_single_tab_stop_does_not_move_focus` | 焦点不动（锁住「包含判定先于终止判定」）            |
| 5   | 容器隐藏                  | `hidden_trap_is_not_registered`                   | 不渲染即不登记，Tab 行为回到整窗                    |
| 6   | 陷阱外行为逐字不变        | `focus_next_outside_a_trap_is_unchanged`          | 无陷阱时一次 `next`/`prev`，回卷到整窗末项          |
| 7   | 绑定优先                  | `binding_wins_over_the_trap`                      | 动作执行了，且焦点没动                              |
| 8   | 缓存子树里陷阱仍生效      | `trap_survives_subtree_reuse`                     | 仅 notify 宿主触发 `reuse_subtree` 后陷阱仍拦住 Tab |

用例 6 不能按 Tab 键断言：没有陷阱就没有监听器，而窗口没有全局 Tab 绑定，
按键根本不会移动焦点。它直接调 `window.focus_next` / `focus_prev`——也就是
监听器会调的那个 API，测的是「无陷阱时的推进逻辑没变」。

用例 8 的关键是第二次 `draw` 只由宿主 `cx.notify()` 驱动，子视图不重新
prepaint，因而走 `DispatchTree::reuse_subtree` → `move_node`。`move_node` 漏搬
`is_focus_trap` 时这条会红。

`crates/ui/tests/focus_trap.rs`（`ui/Cargo.toml` 注册为 `[[test]]`）覆盖组件
层，两种 feature 配置都跑：

| 测试                                               | 覆盖                                                     |
| -------------------------------------------------- | -------------------------------------------------------- |
| `modal_focus_trap_keeps_tab_inside`                | `ui::Modal` 接上句柄后 Tab 在模态内回卷                  |
| `alert_modal_focus_trap_keeps_tab_inside`          | `AlertModal` 更名后行为不变                              |
| `modal_without_a_trap_does_not_constrain_tab`      | 不传句柄时焦点按整窗顺序离开模态（新 API 是可选增量）    |
| `entering_and_leaving_the_trap_is_the_callers_job` | 陷阱不抢焦点；焦点在外时 Tab 不动，`focus_next` 才进模态 |

`FocusHandle` 的 `id` 是 `pub(crate)`，集成测试读不到，因此断言写成
`handle.contains_focused(window, cx)` 而不是比较 ID。

### 为体积基线做的三处拆分 {#phase-3-splits}

`check file-size` 报了三个文件，全部按 AGENTS.md 拆分而不是抬基线：

| 文件                              | 改动                                                                                                         | 结果                             |
| --------------------------------- | ------------------------------------------------------------------------------------------------------------ | -------------------------------- |
| `interaction.rs`（817，无基线）   | 焦点遍历整块移到 `interaction/focus_traversal.rs`（88 行），`impl InteractionOwner` 继续                     | 734 行，回到 800 以内            |
| `key_dispatch.rs`（1317 → 1344）  | 内联 `#[cfg(test)] mod tests` 移到 `key_dispatch_tests.rs`（684 行，门禁跳过 `_tests.rs`）                   | 659 行；跌破 800，基线行**删除** |
| `methods_paint.rs`（1304 → 1321） | 字形绘制（`paint_glyph` / `paint_emoji*` / `paint_rasterized_glyph`）移到 `methods_paint/glyph.rs`（201 行） | 1125 行；基线 `1304 → 1125`      |

新文件都是 `src/some_module.rs` 形状，没有 `mod.rs`；`key_dispatch_tests.rs`
里唯一的 `super::DispatchNodeId` 改成 `crate::DispatchNodeId`，因为它现在
不在 `key_dispatch` 模块里了。

### NOT RUN {#phase-3-not-run}

| 项                           | 原因                                                                                                                                                 | runbook                                                                                                                                                                                                |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `cargo perf-test -p gpui`    | 本机 `hyperfine 2.0.0` 删掉了 `--time-unit`，`tooling/perf` 的 `hyp_profile` 因此拿不到结果（三条 `style::tests::*` 都是 `errored while profiling`） | 装回 `hyperfine 1.x` 后复跑 `cargo perf-test -p gpui`；期望「无可测变化」——上溯只在 Tab 判定的那次按键里发生，不在热路径                                                                               |
| macOS / Windows 焦点行为     | 无 Apple/Windows 主机                                                                                                                                | 在 macOS 打开任一接了 `focus_trap` 的模态，按住 Tab 走一圈，期望焦点在模态内回卷且不逃出；Windows 同样。验证者：持有对应主机的维护者                                                                   |
| 真实窗口里的键盘走查         | `ModalLayer` 托管的 `RemoteServerProjects` 已用 `TestAppContext` 走查过（见「接线验证」里的走查一节），其余六处仍只有模拟窗口经验                    | 跑 `cargo run`，打开 `security-modal`，Tab/Shift-Tab 各走一圈；对任一接了陷阱的模态同样走一圈，期望焦点在模态内回卷且不逃出；再打开一个**没**传句柄的 `Modal`，确认焦点能离开（证明新 API 是可选增量） |
| `editor::Tab` 的实际叠加效应 | 内核用例用 `TrapTestAction` 模拟，不是真编辑器                                                                                                       | 在接了陷阱且内嵌编辑器的浮层里按 Tab，期望插入缩进、焦点不动；这条同时验证 `key_event_had_binding` 在真实 keymap 下被正确置位                                                                          |

### 回退 {#phase-3-rollback}

内核新增是一个 builder、一个 `DispatchNode` 字段、一个上溯函数和一个
`pub(crate)` 置位方法；回退即撤销该提交并 `--bless` 复原快照三条。
`ui::Modal` / `AlertModal` 的 `.focus_trap` 是可选 builder，调用点不传就保持
今天的焦点行为，不需要改回。`AlertModal::focus_trap` 更名需连带
`security_modal.rs` 一行。

## 阶段 4：度量、文档与跨平台移交 {#phase-4}

本阶段没有新的运行时代码，改动集中在文档、runbook、差异清单与吸收账本；唯一
触碰 Rust 的地方是 `check all` 报出的四处既有债（见「门禁欠账」），它们都是阶段
1.2 / 3 拆分文件时带出来的基线问题。

### 度量 {#phase-4-metrics}

| 命令                              | 结果      | 说明                                                                                                                                                           |
| --------------------------------- | --------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `cargo test -p gpui --lib motion` | `PASS`    | `3 passed`——`app/motion.rs` 两条 + `animation.rs:424` 的静态帧与「不再请求帧」断言                                                                             |
| `cargo perf-test -p gpui`         | `NOT RUN` | 本机 `hyperfine 2.0.0` 移除了 `--time-unit`，`tooling/perf/src/main.rs` 的 `hyp_profile` 解析不到结果行，三条 `style::tests::*` 全是 `errored while profiling` |
| `cargo bench -p editor`           | `NOT RUN` | 计划把它限定在「动画路径有可测变化时」；本轮没有这样的变化（理由见下），因此不跑，也不声称跑过                                                                 |

为什么没有可测变化：三个阶段落在每帧路径上的新增成本是——`AnimationElement::request_layout`
多一次 bool 读（`crates/gpui/src/elements/animation.rs:178`），动画图片多两次
（`crates/gpui/src/elements/img.rs:320`、`:392`），`Div::write_a11y_info` 多读一个
`Option<Live>`，`DispatchNode` 多一个 `bool` 字段；焦点陷阱的上溯只在 Tab 那次按键
的监听器里跑，不在帧路径上。这几项都不是能在这台机器上稳定测出来的量级，用一个
`NOT RUN` 加理由比一个没有噪声底的数字诚实。`perf-test` 的 runbook 与阶段 3 相同：
装回 `hyperfine 1.x` 后复跑，期望「无可测变化」。

### 文档 {#phase-4-docs}

| 文件                                | 类型 | 内容                                                                                                                                                                                                   |
| ----------------------------------- | ---- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `crates/gpui/docs/motion.md`        | 新增 | 读取通道（`App::accessibility_settings` / `reduce_motion` / `set_reduce_motion`）、四个后端的开关来源、`AnimationExt` 与 `request_animation_frame` 的用法、与 `is_software_rendering` 的关系、测试命令 |
| `crates/gpui/docs/live_regions.md`  | 新增 | `Live` 三档与角色的搭配、三个适配器的触发条件（含 `accesskit_unix` 根本没有 `Live`）、放置规则、`ui` 的两个现成调用点、测试                                                                            |
| `crates/gpui/docs/accessibility.md` | 修改 | 新增「Live regions」小节，指向 `./live_regions.md`                                                                                                                                                     |

符号核验（计划 §10 要求）：`.tmp/gpui-kit-adoption/phase4/docs-symbols.log` 用 `rg`
逐条命中页面引用的每个符号——`App::reduce_motion`（`app/motion.rs:15`）、
`set_reduce_motion`（`:21`）、`accessibility_settings`（`:9`）、
`AccessibilitySettings`（`platform/accessibility.rs:21`）、
`PlatformCapabilities::accessibility_settings`（`platform.rs:730`）、
`with_animation`（`elements/animation.rs:69`）、`request_animation_frame`
（`window/methods.rs:985`）、`aria_live`（`elements/div.rs:1253`）、
`Role::Status`（`announcement_toast.rs:165`）、`Role::AlertDialog`
（`alert_modal.rs:136`）、`Live::Polite` / `Live::Assertive`。页面里的行号在同一次
核验中对齐，两处最初写错（`app/motion.rs:17`、`:22`）已改正。

页面里可执行的部分也核过：`cargo build -p gpui --example animation` 通过，
`cargo test -p gpui --lib motion` 的结果与页面写的一致。

`crates/gpui/docs/` 不在 `script/prettier` 的范围内（它只进根 `docs/`），因此这两页
单独跑 `pnpm dlx prettier@3.10.1 --check "docs/*.md"`，结果 `PASS`。

### 跨平台 runbook {#phase-4-runbook}

新文件 `docs/src/development/gui-framework-research/reduce-motion-validation-runbook.md`，
在 `docs/src/SUMMARY.md` 登记（紧随 IME runbook 之后）。固定观察对象是
`cargo run -p gpui --example animation`——一个以 2 秒周期旋转的 SVG：关闭动效应停在
起始相位、不再请求帧；恢复后 2 秒内应重新旋转。四个平台各写开关位置、期望观察，以及
「切换后没反应」时先查哪一段代码。

| 平台            | 状态                                | 证据                                                                                                                                                                                               |
| --------------- | ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Linux（portal） | 读取通道 `PASS`；视觉走查 `NOT RUN` | `gdbus ... org.freedesktop.portal.Settings.Read org.freedesktop.appearance reduced-motion` 返回 `(<<uint32 0>>,)`，与 `gsettings get org.gnome.desktop.interface enable-animations` 的 `true` 一致 |
| macOS           | `NOT RUN`                           | 无 Apple 主机；runbook 写明由持有 macOS 的维护者执行，并指出该通知走 workspace 自己的通知中心                                                                                                      |
| Windows         | `NOT RUN`                           | 无 Windows 主机；本轮只核验 `cargo check -p gpui_windows --target x86_64-pc-windows-msvc` 通过                                                                                                     |
| Web             | `NOT RUN`                           | 未构建 wasm；runbook 写明用 DevTools 的 `prefers-reduced-motion` 仿真，且本轮 wasm 构建需要 `RUSTC_BOOTSTRAP=1`                                                                                    |

## 与上游的差异 {#phase-4-divergences}

计划 §10 要求"更新同步报告的 divergence 清单"。本仓库的同步报告没有独立的
divergence 小节，历史记法是 `gpui-refactor-progress.md` 里的 `Upstream: divergence`，
即"本地新增、上游没有对应改动"。改写历史同步报告会让那些批次的范围声明失真，因此
清单落在本账本，作为本轮执行的差异记录：

| 面                                                                                  | 位置                                                       | 与上游的关系                                                                                                                             |
| ----------------------------------------------------------------------------------- | ---------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `Div::focus_trap(&FocusHandle)`                                                     | `crates/gpui/src/elements/div.rs:1542`                     | 本仓库新增；吸收账本与计划里都没有对应的上游提交                                                                                         |
| `Interactivity::focus_trap` / `DispatchNode::is_focus_trap`                         | `div.rs:1951` / `key_dispatch.rs:92`                       | 同上，是上一条的配套字段                                                                                                                 |
| `DispatchTree::set_focus_trap` / `active_focus_trap`                                | `key_dispatch.rs:235` / `:243`                             | 同上                                                                                                                                     |
| `Window::set_focus_trap`（`pub(crate)`）                                            | `window/methods_paint.rs:1066`                             | 同上                                                                                                                                     |
| `InteractionOwner::key_event_had_binding`                                           | `crates/gpui/src/interaction.rs:46`，写入点 `:475`         | 本仓库新增；用于让焦点陷阱在「本次按键已命中绑定」时让位                                                                                 |
| `ui::Modal::focus_trap`                                                             | `crates/ui/src/components/modal.rs:42`                     | 上游 `Modal` 不持有焦点句柄；本地是**可选** builder，现有调用点不传即保持原行为                                                          |
| `AlertModal::focus_trap`（原 `track_focus`）                                        | `crates/ui/src/components/notification/alert_modal.rs:104` | 更名 + 让它真的约束 Tab；参数形状不变                                                                                                    |
| `Platform::accessibility_settings` / `on_accessibility_settings_changed` 默认方法对 | `crates/gpui/src/platform.rs:358` / `:368`                 | 阶段 1.2 本地新增的读取层；阶段 1.1 只吸收了 `reduce_motion` 标志本身                                                                    |
| `PlatformCapabilities::accessibility_settings` 位                                   | `crates/gpui/src/platform.rs:730`                          | 同上：让"读不到"与"用户要动画"可区分                                                                                                     |
| `Interactivity::accessibility_live` / `StatefulInteractiveElement::aria_live`       | `div.rs:2010` / `:1253`                                    | 计划 §8 新增；参照面是 gpui-kit 的 `LiveRegion`，吸收账本里没有对应上游提交                                                              |
| `App::reduce_motion` / `set_reduce_motion`                                          | `crates/gpui/src/app/motion.rs:15` / `:21`                 | 上游有（`d06ebb7c03`），本地曾整体删除、本轮按 `B` 重新吸收；名称与语义与上游一致，差异只在本地动画元素体量（没有 spring/steps/max_fps） |

十一条里只有最后一条是"重新吸收上游"，其余都是本地新增。回退单位见文末。

## 其余 `Modal::new` 调用点的句柄清单 {#phase-4-modal-sites}

计划 §10 要求"补完其余 `Modal::new` 调用点的句柄清单"，并给了 38 这个数。实测与它
不符，按实测记录：

- `ui::Modal::new(`：**9** 处（7 处生产代码 + 2 处 `crates/ui/tests`）
- 所有 `*Modal::new(`（`AlertModal`、`AttachModal`、`TasksModal`、`CommitModal` 等自定义模态视图也算）：**31** 处

只有 `ui::Modal` 的点位需要这个 builder，其余自定义模态视图自己管焦点，不在本
计划范围：

| 位置                                                                                  | 组件                               | 现成容器句柄                                                                                        | 建议                                         |
| ------------------------------------------------------------------------------------- | ---------------------------------- | --------------------------------------------------------------------------------------------------- | -------------------------------------------- |
| `crates/agent_ui/src/agent_configuration/configure_context_server_modal.rs:1519`      | `ConfigureContextServerModal`      | 无——`focus_handle()`（`:1036`）取的是编辑器句柄                                                     | 先在 `new` 里 `cx.focus_handle()` 建容器句柄 |
| `crates/agent_ui/src/agent_configuration/configure_context_server_tools_modal.rs:164` | `ConfigureContextServerToolsModal` | 有——字段 `:14`，已 `.track_focus`（`:162`）                                                         | 直接 `.focus_trap(&self.focus_handle)`       |
| `crates/agent_ui/src/thread_import.rs:410`                                            | `ThreadImportModal`                | 有——字段 `:92`，已 `.track_focus`（`:400`）                                                         | 直接接                                       |
| `crates/database_ui/src/connection_dialog.rs:654`                                     | `ConnectionDialog`                 | 无——`focus_handle()`（`:499`）取 `name_editor` 的句柄                                               | 先建容器句柄                                 |
| `crates/keymap_editor/src/keymap_editor.rs:3207`                                      | `KeybindingEditorModal`            | 无——`focus_handle()` 取 `action_editor` / `keybind_editor` 的句柄；`:435` 与 `:2032` 属于另一个视图 | 先建容器句柄                                 |
| `crates/recent_projects/src/disconnected_overlay.rs:207`                              | `DisconnectedOverlay`              | 有——字段 `:21`，已 `.track_focus`（`:200`）                                                         | 直接接                                       |
| `crates/recent_projects/src/remote_servers.rs:3480`                                   | `RemoteServerProjects`             | 有——字段 `:66`                                                                                      | 直接接                                       |

本阶段只补清单，不改这 7 处的焦点行为：接线等于替调用方决定「打开即聚焦、关闭即
归还」，那是持有打开状态的视图的状态机。四个已有容器句柄的点位可以直接接，三个没有
的点位必须先有容器句柄——它们现在的 `focus_handle()` 返回的是子编辑器的句柄，拿来
当陷阱容器会让陷阱跟着当前编辑器漂移。

## 吸收账本补阶段 1.1 {#phase-4-ledger}

阶段 1.1 吸收了上游 `d06ebb7c03`，但它从来没进过决策账本：`2026-07-03` 报告的
审阅止于 `bb48a42983`（2026-07-02），`2026-08-07` 报告的范围起于
`7b030b5008`（2026-07-27），这个提交落在两段之间的空档里，两轮都没为它写过行。

按 `2026-08-07` 报告里已有的 `7b030b5008` 修正先例，在该报告补一条
`2026-12-08` 修正段与一行 `B`（本地提交 `3d7d6cb673`），然后重新生成账本：

```sh
./script/backfill-upstream-ledger
./script/check-upstream-ledger
```

`upstream-ledger.tsv` 只多一行
`d06ebb7c03	B	unknown	upstream-sync-2026-08-07.md`——`unknown` 是对的，该批次不在最近
三个「有吸收」的报告窗口内。门禁输出：`upstream ledger check passed (1014 absorbed
rows, 45 verified; 990 rejection rows)`。

`8b1497db` 维持 `C`：弹簧动画要重开是单独的账本修订，不在本计划内。

## 门禁欠账 {#phase-4-gate-debt}

`cargo xtask check all` 第一次跑出四个失败，全部来自阶段 1.2 / 3 的拆分，与阶段 4 的
docs 改动无关。按"修代码、不放松门禁"处理：

| 门禁                | 报错                                                                                                     | 处理                                                                                                                             |
| ------------------- | -------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `unsafe-safety`     | `gpui_macos/src/platform_support.rs` 5 处无 `// SAFETY:`，无基线行；`platform.rs` 基线 77 但实际 73      | 给 `platform_support.rs` 的 5 处补 `# Safety` / `// SAFETY:`，`platform.rs` 行 `77 → 73`                                         |
| `unsafe-safety`     | `gpui_windows/src/events.rs` 49 vs 基线 48；`system_settings.rs` 3 vs 2                                  | 两处都是阶段 1.2 新写的 `unsafe`，补 `// SAFETY:`                                                                                |
| `panicking-calls`   | `methods_paint.rs` 6 vs 基线 7；`methods_paint/glyph.rs` 1 处无理由                                      | 基线 `7 → 6`；把链式 `expect` 拆成两句并在句前写 `// reason:`（链式语句的注释走不到 second line，见 `reasons::statement_start`） |
| `lint-suppressions` | `gpui/src/platform.rs` 16 vs 基线 17；`platform/accessibility.rs:84` 的 `#[expect(missing_docs)]` 无理由 | 给该 `#[expect]` 补 `reason = "..."`，`platform.rs` 行 `17 → 16`                                                                 |
| `docs`              | 新 runbook 与改过的同步报告未过 Prettier                                                                 | `script/prettier --write`                                                                                                        |

没有上调任何基线：三处都是拆分把代码搬走后的**下调**，`unsafe` 那两处是补注释而不是
加额度。

## 验证 {#phase-4-verify}

| 命令                                                                         | 结果                                                                             |
| ---------------------------------------------------------------------------- | -------------------------------------------------------------------------------- |
| `cargo test -p gpui --lib motion`                                            | `PASS`——`3 passed`                                                               |
| `cargo test -p gpui --lib`                                                   | `PASS`——`328 passed; 0 failed`                                                   |
| `cargo test -p gpui --lib --features accessibility`                          | `PASS`——`340 passed; 0 failed; 1 ignored`                                        |
| `cargo test -p ui`                                                           | `PASS`——`79 + 4 + 2 + 41 passed`                                                 |
| `cargo test -p ui --features accessibility`                                  | `PASS`——`82 + 5 + 4 + 2 + 41 passed`                                             |
| `cargo check -p gpui_windows --target x86_64-pc-windows-msvc`                | `PASS`——补完 `unsafe` 注释后仍真编译通过（`util` 有 1 条既有 warning）           |
| `cargo check -p gpui_linux`                                                  | `PASS`                                                                           |
| `cargo check -p gpui_macos`                                                  | `NOT RUN`——无 Apple 目标；`platform_support.rs` 的改动只是注释，但未经编译器核验 |
| `cargo xtask check all`                                                      | `PASS`——`all 31 repository checks passed`                                        |
| `cargo xtask clippy`                                                         | `PASS`                                                                           |
| `script/prettier` / `pnpm dlx prettier@3.10.1 --check crates/gpui/docs/*.md` | `PASS`                                                                           |
| `./script/check-upstream-ledger`                                             | `PASS`——`1014 absorbed rows, 45 verified; 990 rejection rows`                    |
| `cargo perf-test -p gpui` / `cargo bench -p editor`                          | `NOT RUN`——见「度量」                                                            |

`check all` 第一次是 `EXIT:1`，只有上述四处失败；修完后复跑 `EXIT:0`。两次日志都在
`.tmp/gpui-kit-adoption/phase4/check-all.log`（覆盖写，现为通过版），失败明细抄在
「门禁欠账」表里。

## 回退 {#phase-4-rollback}

- 文档与 runbook：删两个页面、还原 `accessibility.md` 的小节与 `SUMMARY.md` 一行。
- 差异清单与清单表：只在本账本，随本文件回退。
- 吸收账本：删掉 `2026-08-07` 报告里的修正段与那一行，然后重跑
  `./script/backfill-upstream-ledger`；`check upstream-ledger` 会确认两边的账重新对齐。
- 门禁欠账：`// SAFETY:` / `// reason:` / `reason = "..."` 都是注释，回退即还原那三行
  基线数字，并把链式 `expect` 写回一行。

## 后续：七个 `Modal::new` 点位的焦点陷阱接线 {#modal-focus-trap-wiring}

阶段 4 只补清单；这一段把清单落成代码，七个点位全部接上。

接线一律落在**视图自己的 render 根节点**，没有用 `ui::Modal::focus_trap`：后者只标
记模态的 body 容器（`crates/ui/src/components/modal.rs:94`），会把 header 和 footer
里的 Tab 停靠点留在陷阱外。新增用例
`trapping_the_render_root_keeps_the_modal_header_reachable`
（`crates/ui/tests/focus_trap.rs:306`）把这个差别钉住：同一条 Tab 序列下，body 陷阱
在最后一个 body 停靠点上绕回第一个，根节点陷阱则走到 header 的停靠点。为此
`Modal::focus_trap` 的文档补了一句「只覆盖 body，footer 有停靠点的视图请陷阱自己的
render 根」。

| 组件                               | 容器句柄                                         | 接线位置                                                  |
| ---------------------------------- | ------------------------------------------------ | --------------------------------------------------------- |
| `ConfigureContextServerToolsModal` | 既有字段（`:14`）                                | 根 `div()` 的 `.track_focus` 换成 `.focus_trap`（`:162`） |
| `ThreadImportModal`                | 既有字段（`:92`）                                | 根 `v_flex()` 同上（`:395`，放在 `.id(...)` 之前）        |
| `DisconnectedOverlay`              | 既有字段（`:21`）                                | 根 `div()` 同上（`:200`）                                 |
| `RemoteServerProjects`             | 既有字段（`:66`）                                | 根 `div()` 新增（`:3618`）；`Mode` 各分支都在这个根下     |
| `KeybindingEditorModal`            | 新字段（`keybinding_editor_modal.rs:24`）        | 根 `v_flex()`（`:652`）                                   |
| `ConfigureContextServerModal`      | 新字段（`configure_context_server_modal.rs:69`） | 根 `div()`（`:996`）                                      |
| `ConnectionDialog`                 | 新字段（`connection_dialog.rs:49`）              | 根 `div()`（`:653`）                                      |

三个新字段都用 `cx.focus_handle()`（构造处各有一次），因为这三个视图的
`Focusable::focus_handle()` 返回的是内部编辑器的句柄：拿它当陷阱容器，`contains`
就只认那个编辑器的子树，陷阱会跟着当前焦点漂移。打开与关闭时的焦点进入/归还仍由
`ModalLayer::show_modal` 和视图自己负责，本次没有改动。

### 清单的一处更正 {#modal-focus-trap-wiring-correction}

阶段 4 的清单把 `keymap_editor.rs:3207` 记成「`KeymapEditor`，已有字段 `:435`、
`.track_focus` 在 `:2032`」。实测那是 `KeymapEditor` 这个表格视图的句柄与渲染根，
不是 `KeybindingEditorModal` 的——后者没有任何容器句柄，`:3207` 的 `Modal` 是嵌在它
的无 `track_focus` 的根 `v_flex()` 里。所以缺容器句柄的是**三个**组件而不是两个，
上表与阶段 4 的清单都已按实测改正。

### 被 `check file-size` 逼出来的三次拆分 {#modal-focus-trap-wiring-splits}

接线本身在三个文件里各多出几行，三个文件的基线正好卡在原长度上，因此按仓库规则
拆文件、并把基线随之下调（`file_size_baseline.tsv`）：

| 文件                                                    | 改动前 → 后 | 新模块                                                          | 内容                                                         |
| ------------------------------------------------------- | ----------- | --------------------------------------------------------------- | ------------------------------------------------------------ |
| `crates/keymap_editor/src/keymap_editor.rs`             | 4663 → 3797 | `keybinding_editor_modal.rs`（877）                             | `KeybindingEditorModal` 与 `KeybindingEditorModalFocusState` |
| `crates/agent_ui/.../configure_context_server_modal.rs` | 1761 → 1253 | `configure_context_server_modal/configuration_source.rs`（527） | `ConfigurationSource` / `ConfigurationTarget` 与四条输入解析 |
| `crates/recent_projects/src/remote_servers.rs`          | 3952 → 3885 | `remote_servers/ssh_config_watch.rs`（76）                      | SSH 配置文件的监视循环                                       |

三个新模块都是 `use super::*;` 的子模块，父模块的私有项对子模块可见，因此只需要给
父模块要用的项加 `pub(super)`，没有改变任何对外路径。搬移把两个门禁的按文件计数也
搬动了，`silent_discards_baseline.tsv`（`keymap_editor.rs` 4 → 2，新增 `2`）与
`panicking_calls_baseline.tsv`（7 → 3，新增 `4`）各按实测下调/新增一行，都不是上调
额度。

## 验证（接线） {#modal-focus-trap-wiring-verify}

| 命令                                                                                     | 结果                                                |
| ---------------------------------------------------------------------------------------- | --------------------------------------------------- |
| `cargo test -p ui --test focus_trap`                                                     | `PASS`——`5 passed`（含新增的根节点用例）            |
| `cargo test -p ui`                                                                       | `PASS`——`79 + 5 + 2 + 41 passed`                    |
| `cargo test -p agent_ui -p keymap_editor -p recent_projects -p database_ui`              | `PASS`——`326 / 47 / 39 / 33 passed`                 |
| `cargo test -p gpui --lib --features accessibility`                                      | `PASS`——`340 passed, 1 ignored`                     |
| `cargo test -p ui --features accessibility`                                              | `PASS`——`82 + 5 + 5 + 2 + 41 passed`                |
| `cargo fmt -p agent_ui -p keymap_editor -p recent_projects -p database_ui -p ui --check` | `PASS`                                              |
| `cargo xtask check all`                                                                  | `PASS`——`all 31 repository checks passed`           |
| `cargo test -p settings_ui`                                                              | `PASS`——`24 passed`                                 |
| `cargo clippy --all-targets`（本次触碰的五个 crate）                                     | `PASS`——仅 `gpui_linux` 一条既有告警                |
| `cargo xtask clippy`（工作区）                                                           | `PASS`                                              |
| `cargo test -p gpui --lib`                                                               | `PASS`——`332 passed`                                |
| `cargo test -p recent_projects --lib`                                                    | `PASS`——`40 passed`（含走查用例）                   |
| `cargo xtask check gpui-api`                                                             | `PASS`——新增的 `active_focus_trap` 一行已 `--bless` |

工作区级 `cargo xtask clippy` 在接线提交时没有跑通，原因是同一棵工作树里的
`crates/settings_ui` 正被另一处改动修改、编译不过；那些文件不属于本次工作。该改动后来
以 `d470808191` 落地、工作树变干净后复跑，clippy 只剩本次自己引入的一条
`useless conversion to the same type: gpui::AnyWindowHandle`（`editor_tests.rs` 里新建
测试的 `let window: AnyWindowHandle = (*host).into()`），改成 `*host` 后通过。

`cargo xtask check all` 曾在 `d470808191` 落地后红在三处，全部指向
`crates/settings_ui/src/renderers.rs`：一个 unfinished-work 标记、834 行超过 800 行的
默认上限、以及一处没有 `// reason:` 的 panic 调用。三处都已修掉（见下），现在是
`all 31 repository checks passed`。

### `settings_ui` 的三处门禁欠账 {#settings-ui-gate-debts}

| 门禁               | 欠账                                               | 处理                                                                                                                       |
| ------------------ | -------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| `source file size` | `renderers.rs` 834 行，无基线，超过 800 行默认上限 | 列表编辑器整块（`EditableList` 及其实现、`render_list`、`edit_commit`，204 行）移到 `renderers/list.rs`，父文件降到 638 行 |
| `panicking calls`  | `from_entries` 里 `expect("checked the length")`   | 改成 `formatters.pop().map(Self::Single)`：`len() == 1` 这个分支本来就不需要 panic                                         |
| `unfinished-work`  | `// todo(settings_ui) don't log err`               | 换成写明失败去向的注释（见下），删掉标记                                                                                   |

拆分方式与之前的拆分一致：`renderers.rs` 保留为父模块，`mod list;` 加
`pub(crate) use list::render_list;`，所以 `settings_ui.rs` 里的
`renderers::render_list` 六处注册点一行都没改。

那个 todo 说的是「不要只记日志」，但写设置失败的原因只有三种，且都发生在写入之前：
项目文件对应的 worktree 已不存在时 `update_project_setting_file` 在入队前 `bail`、用户
文件那条路径恒返回 `Ok`、服务器文件根本不会被渲染。因此失败时设置存储没有被改动，而
每一行都在渲染时重新读存储（`current_value`），所以行上显示的仍是存储里的值；这个窗口
也没有错误提示通道。注释按这三条事实写，`log_err()` 保留为唯一记录处。

同一个标记在 `settings_ui.rs` 还有两处（`4601`、`4636`），属于该文件的既有基线额度，
本次没有一并处理。

证据在 `.tmp/gpui-kit-adoption/focus-trap-wiring/`。七个点位里已经有一处有了端到端走查
（见下），其余六处仍只有逐点位的结构核对。

### 走查：`RemoteServerProjects` {#modal-focus-trap-walkthrough}

`FocusHandle::contains_focused` 在这个视图上给过假的答案：经 `ModalLayer` 打开之后
`window.focused(cx)` 确实是它内部的过滤器编辑器（`is_focused` 为真），但容器句柄的
`contains_focused` 返回假。先补了四条断言，把「陷阱根节点包含焦点」这条语义在四种
结构上分别钉住，全部通过：

| 结构                                                                   | 用例                                                                                 | 结果 |
| ---------------------------------------------------------------------- | ------------------------------------------------------------------------------------ | ---- |
| 纯 `trap` 树                                                           | `focus_trap_tests::the_trap_container_contains_its_stops`（`gpui`）                  | 通过 |
| 挂在另一个 `Entity` 视图里                                             | `focus_trap_tests::a_trap_root_in_a_nested_view_contains_its_stops`（`gpui`）        | 通过 |
| 仿 `ModalLayer` 托管（`absolute` 层 + `track_focus` 容器 + `occlude`） | `focus_trap_tests::a_trap_root_hosted_in_a_modal_layer_contains_its_stops`（`gpui`） | 通过 |
| 焦点落在 `Editor` 里                                                   | `editor_tests::test_focus_trap_root_contains_a_focused_editor`（`editor`）           | 通过 |

四种都成立，说明问题不在「容器句柄能否成为祖先」这个通用机制上，也不在编辑器注册焦点
节点的方式上。`contains_focused` 为什么偏偏在这个视图上返回假，本次没有定位到。

走查不需要回答那个问题：`dispatch_tree.active_focus_trap` 存的正是「焦点所在的最内层
陷阱」，于是为它加了一个测试可见的只读出口——`Window::active_focus_trap(cx) ->
Option<FocusHandle>`（`crates/gpui/src/window/methods/focus.rs`，门控在
`#[cfg(any(test, feature = "test-support"))]`；`crates/gpui/api-snapshot.txt` 因此多一行，
已按流程 `--bless`）。内核侧配了 `focus_trap_tests::the_active_trap_is_the_one_that_holds_focus`：
焦点落在三个停靠点之一时报该陷阱，移出陷阱后报 `None`。

走查用例是 `crates/recent_projects/src/remote_servers/focus_trap_tests.rs` 的
`tab_and_shift_tab_leave_the_modal_as_the_active_trap`。它用仓库里现成的夹具
（`MultiWorkspace::test_new` + `workspace.toggle_modal`）把一个真的 `RemoteServerProjects`
经 `ModalLayer` 打开，先断言开局的活动陷阱就是它自己的容器，然后 Tab 与 Shift-Tab 各按
8 次，每次按键前后都断言活动陷阱仍是该容器。

两条让它不至于空过的检查：

- 反向对照：把 `.focus_trap(&self.focus_handle)` 去掉后，用例在开局那条断言上失败，
  说明它抓得住「没接陷阱」。
- 这个模态在默认模式下只有一个 Tab 停靠点（过滤器编辑器），按住 Tab 会回卷到它自己；
  所以用例不假设焦点会移动，改为断言焦点从不落在陷阱根节点上——否则「焦点停在容器
  自己身上」会被误读成「陷阱生效」。

其余六处（`KeybindingEditorModal`、`ConfigureContextServerModal`、
`ConfigureContextServerToolsModal`、`ConnectionDialog`、thread import、disconnected
overlay）没有同样的走查：有的要先造出各自的依赖实体，有的要先有 keymap 状态。查询接口
与用例形状都已现成，缺的是每个视图各自的开场步骤。

`remote_servers.rs` 因为多了一行模块声明顶过了 3885 行天花板，所以把内联的
`create_host_tests` 移到 `remote_servers/create_host_tests.rs`（183 行），生产文件降到
3709 行，`file_size_baseline.tsv` 的对应行同步下调到 3709。

### 回退（接线） {#modal-focus-trap-wiring-rollback}

把七处 `.focus_trap(...)` 换回原样（三处换回 `.track_focus`，四处删掉），删掉三个
新字段与其初始化，`modal.rs` 的文档句一并删掉；三次拆分则按文件还原，并恢复
`file_size_baseline.tsv` / `silent_discards_baseline.tsv` /
`panicking_calls_baseline.tsv` 里对应的行。

走查那部分单独回退：删掉 `Window::active_focus_trap`（`crates/gpui/src/window/methods/focus.rs`）
与 `focus_trap_tests::the_active_trap_is_the_one_that_holds_focus`，跑一次
`cargo xtask check gpui-api --bless` 把快照复原成少一行；再删
`crates/recent_projects/src/remote_servers/focus_trap_tests.rs` 及其 `mod` 声明，把
`create_host_tests.rs` 并回 `remote_servers.rs`、基线行恢复成 3885。生产代码不受影响。

## Next actions {#next}

计划的四个阶段与后续的七个 `Modal::new` 接线都已完成。剩余的都是只能在真机上做的
项，写在 runbook 里等有对应主机的维护者执行：macOS / Windows / Web 的减弱动效走查，
以及阶段 3 与本次接线的键盘走查（真实窗口的 Tab 回路、`editor::Tab` 与陷阱的叠加、
七个模态里仍有六处的焦点进入与归还）。`RemoteServerProjects` 那一处已由
`crates/recent_projects/src/remote_servers/focus_trap_tests.rs` 自动走查，其余六处用同一
问法（`Window::active_focus_trap`）补上各自的开场步骤即可。

## Suggested .rules additions {#rules}

本阶段没有发现可复用规则；只有一条记录性建议：计划里的行号引用应在执行时
复跑，本次就发现两处指认偏差（`app.rs:698` 与 `Cargo.toml:508/513`），
两者都属于"指针位置写错、结论不变"的情况，尚不够格进入 `.rules`。

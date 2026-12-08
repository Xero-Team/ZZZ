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

| 阶段         | 状态       | 关键命令                                                                             | 结果                                                                             | 证据                             |
| ------------ | ---------- | ------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------- | -------------------------------- |
| 0 冻结基线   | `COMPLETE` | §2 证据复跑、`cargo test -p gpui --lib`、`cargo test -p ui --features accessibility` | §2 全部可复现；`316 passed` / `82+5+41 passed`，无既有失败                       | `.tmp/gpui-kit-adoption/phase0/` |
| 1.1 吸收上游 | `COMPLETE` | `git log -S reduce_motion`、`cargo xtask check gpui-api --bless`                     | 上游 `d06ebb7c03` 按 B 移植；`318 passed`；快照 +2 条                            | `.tmp/gpui-kit-adoption/phase1/` |
| 1.2 平台读取 | `COMPLETE` | 五个后端实现、`check gpui-api --bless`、`check file-size`、`cargo xtask clippy`      | 平台值写入既有 `set_reduce_motion`；`320 passed`；快照 +5 条；Windows 目标真编译 | `.tmp/gpui-kit-adoption/phase1/` |
| 2 实时区域   | `COMPLETE` | `aria_live` 写入端、toast/对话框各一处、`check gpui-api --bless`                     | 快照 +1 条；live 与 label 同节点断言；三个 locale 门禁回归通过                   | `.tmp/gpui-kit-adoption/phase2/` |
| 3 焦点陷阱   | `PENDING`  | —                                                                                    | —                                                                                | —                                |
| 4 度量与移交 | `PENDING`  | —                                                                                    | —                                                                                | —                                |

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

## Next actions {#next}

1. 阶段 2（实时区域）：在 Android/TalkBack 与 macOS/VoiceOver 上先复现
   "内容变化不播报"，再决定 `aria_live` 的形状。
2. 阶段 3（焦点陷阱）：`Div::focus_trap(&FocusHandle)` 的 8 个用例按计划 §9
   逐条落成测试，包括"缓存子树里仍然生效"和"陷阱内只有一个 Tab 停靠点"。
3. 阶段 4（度量与移交）：把本轮 divergence 清单并进同步报告，并补 macOS 的
   runbook 结果。

## Suggested .rules additions {#rules}

本阶段没有发现可复用规则；只有一条记录性建议：计划里的行号引用应在执行时
复跑，本次就发现两处指认偏差（`app.rs:698` 与 `Cargo.toml:508/513`），
两者都属于"指针位置写错、结论不变"的情况，尚不够格进入 `.rules`。

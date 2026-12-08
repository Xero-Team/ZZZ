---
title: GPUI Kit Alignment Plan
description: A scoped plan for adopting the mechanisms gpui-kit proves out — reduced motion, live regions, focus trapping — into ZZZ's gpui and ui crates.
---

# GPUI 借鉴 gpui-kit 范围计划 {#gpui-kit-adoption-plan}

本计划是 [GPUI 可维护性闭环执行计划](./maintainability-plan.md) 之后的
第二轮 gpui-kit 借鉴。上一轮取的是分层、命名、文档、演进保护四类，阶段
0–7 已全部完成；报告 [`report.md` §8](./report.md#rejected-designs) 明确
拒绝照搬 gpui-kit 的 crate 划分。这一轮只取 gpui-kit 已验证、ZZZ 仍然缺
失的**行为机制**，不重做已完成的决策。

- 计划基线：ZZZ `b35a1b866a`（2026-12-08 17:20 +0100）。初稿写于
  `f75a3e1e34`，本次审核在该基线上复核了全部引用行号，并在
  `b35a1b866a` 上重新拉取参考仓库；两者只差一个提交，§2 的证据未移动。
- 参考仓库：gpui-kit `704b5b85a1536385296a4ec264bd9444251c61ef`
  （`main`，2026-12-08 23:55 +0800）。本次审核已重新克隆到
  `.tmp/ui_ref/gpui-kit` 并 `git rev-parse HEAD` 核对；执行前仍需按阶段 0
  重拉，副本不是证据的一部分。
- 参考侧许可：gpui-kit 为 Apache-2.0，ZZZ 为 AGPL-3.0-or-later。只借鉴
  设计、API 形状与验收方式，**不搬运实现**；每个阶段的重写性由评审检查，
  不以行数相似为据。
- 上游原则：`gpui`、`ui` 是上游影子 crate（[Crate Map](../crates.md#categories)），
  落地改动要按 divergence 记入同步报告。
- 上游已有能力优先吸收：gpui-kit 的 `App::reduce_motion` 不是它自己的，
  而是它固定的 `gpui-pre 0.3.16` 提供的（`Cargo.toml:69`
  `gpui = { package = "gpui-pre", version = "=0.3.16" }`）。ZZZ 的 `crates/gpui`
  没有这套 API，属于**同步滞后**而不是设计空白。凡属此类一律走
  `absorbing-upstream`，本计划只补吸收后仍缺的那一层。
- 执行状态：未开始。执行时按上一轮惯例新增
  `gpui-kit-adoption-progress.md` 作为账本，本文只冻结范围。

## 1. 目标与完成定义 {#goal-and-done}

本计划完成时满足：

1. **减弱动效**：操作系统「减弱动效」设置经 `Platform` 到达 `App`，
   `Animation` 与 `ui` 过渡在开启时直接落到上游定义的静止态，不逐帧推进；
   测试可在无 OS 的情况下覆盖两种取值。
2. **实时区域**：`aria_live` 能被标注到元素的 accessibility 节点上，提示、
   弹窗一类状态变化可被读屏软件播报，headless 快照能断言该属性。
3. **焦点陷阱**：模态容器打开时接住焦点，容器内的 Tab / Shift-Tab 循环不
   逃逸到容器外，关闭后焦点归还；输入控件内原有的 Tab 语义（例如编辑器
   插入缩进）不被劫持。
4. 每一阶段都有命令、阈值、证据路径、提交 SHA 与回退方式；本机无法验证的
   平台项标记 `NOT RUN` 并附 runbook，不冒充已验证。
5. 门禁通过或只剩复现过的 baseline failure：`cargo test -p gpui --lib`、
   `cargo test -p gpui --lib --features accessibility`、
   `cargo test -p ui --features accessibility`、`cargo xtask check gpui-api`、
   `cargo xtask clippy`、`cargo xtask check all`，以及文档的
   `script/prettier`。

不在本范围：更换框架、引入第二套 runtime / 属性系统、重写 `crates/ui`
主题系统、滚动回弹、`state_style`、弹簧动画（见 §4 的判定与去向）、已
具备的变高虚拟列表，以及任何商业、账号、遥测、协作表面。

## 2. 现状基线（静态证据） {#baseline}

以下事实来自 `b35a1b866a` 的源码读取与命令输出；本次审核没有运行
build/test，也没有运行任何动画或 UI。

| 观察                                     | 证据                                                                                                                                                                                                                                                                                                 |
| ---------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 动画原语没有减弱动效分支                 | `crates/gpui/src/elements/animation.rs:14` 的 `Animation` 只有 `duration/oneshot/synced/easing`；短路分支目前只有软件渲染一项，`animation.rs:179` 的 `oneshot && cx.is_software_rendering()`                                                                                                         |
| 本地 `gpui`/`ui` 没有 reduce motion 读取 | `grep -ril reduce_motion crates/gpui crates/gpui_*/src crates/ui` 为 0                                                                                                                                                                                                                               |
| 上游快照已有该能力                       | `gpui-pre 0.3.16` 的 `src/app.rs:1518,1524`（`reduce_motion`/`set_reduce_motion`）、`src/elements/animation.rs:326,433`（短路与终态）、`src/elements/svg.rs:162`、`src/elements/img.rs:317,381`（动画图元同样遵守）                                                                                  |
| 本地内核没有弹簧动画                     | `grep -ril spring crates/gpui/src` 为 0；上游 `spring.rs` 的提交 `8b1497db` 在账本里已判 `C`（`docs/src/development/upstream-rejected.tsv:560`）                                                                                                                                                     |
| `ui` 的过渡都走同一个动画入口            | `crates/ui/src/traits/animation_ext.rs:36`、`crates/ui/src/styles/animation.rs:54`                                                                                                                                                                                                                   |
| `ui` 动画调用点共 7 个文件               | `with_animation` 命中 7 个：`styles/animation.rs`、`traits/animation_ext.rs`、`ai/ai_setting_item.rs`、`ai/parallel_agents_illustration.rs`、`ai/thread_item.rs`、`label/loading_label.rs`、`label/spinner_label.rs`                                                                                 |
| 平台外观已有查询与变更回调               | `crates/gpui/src/platform.rs:342` `window_appearance`、`platform.rs:1111` `on_appearance_changed`                                                                                                                                                                                                    |
| 变更回调已下达到窗口                     | `crates/gpui/src/app.rs:698` 在回调里 `window.defer(... window.appearance_changed)`                                                                                                                                                                                                                  |
| 该回调有 8 个实现                        | 上面 7 个后端加测试平台：`gpui_macos/src/window.rs:1779`、`gpui_windows/src/window.rs:1010`、`gpui_linux/.../wayland/window.rs:1514`、`x11/window.rs:1743`、`headless/window.rs:227`、`gpui_web/src/window.rs:768`、`gpui_ios/src/ios/window.rs:1014`、`crates/gpui/src/platform/test/window.rs:409` |
| 新能力开关有既定默认值规则               | `PlatformCapabilities` 是 `#[non_exhaustive]`，默认全 `false`（`platform.rs:696`），并有断言测试 `platform.rs:3208`，新增字段必须同时改这个测试                                                                                                                                                      |
| Linux 已有 portal 客户端依赖             | `Cargo.toml:508` 的 `ashpd 0.14` 工作区依赖已启用 `settings` 特性；`crates/gpui_linux` 以可选依赖引入（`gpui_linux/Cargo.toml:82`），现有用途只有 `WindowIdentifier`、文件选择器与通知                                                                                                               |
| Web 已用 `match_media` 读系统偏好        | `crates/gpui_web/src/platform.rs:188-199`（`prefers-color-scheme`）                                                                                                                                                                                                                                  |
| accessibility 属性族没有 live 项         | `crates/gpui/src/elements/div.rs:1196` 的 `StatefulInteractiveElement` 提供 `role`/`aria_label`:1206/`aria_disabled`:1220/`aria_selected`/`aria_expanded`/`aria_toggled`/`aria_value`:1248/数值与方向，无 `aria_live`                                                                                |
| accesskit 0.25.2 提供 `Live`             | `~/.cargo/registry/.../accesskit-0.25.2/src/lib.rs:584`（`Off/Polite/Assertive`），写入口 `set_live`/`clear_live`                                                                                                                                                                                    |
| headless 能断言语义节点                  | `crates/gpui/src/window/methods.rs:785` `accessibility_snapshot_for_test()`；`crates/ui/tests/accessibility.rs:306` 已用它断言 role/label/description/action，是最接近的现成 harness                                                                                                                 |
| 祖先焦点已可达                           | `crates/gpui/src/window/methods/focus.rs:39,44` `focus_next`/`focus_prev`；`interaction.rs:150,165` 读取 `rendered_frame.tab_stops`                                                                                                                                                                  |
| **没有**全局 Tab 绑定                    | `grep` 全仓库只有测试与示例注册 `KeyBinding::new("tab", ...)`；默认键位表按 context 绑定（`assets/keymaps/default-linux.json:12` `menu::SelectNext`、`:65` `editor::Tab`），没有任何 `tab` 指向 `focus_next`                                                                                         |
| 没有焦点陷阱                             | `grep -ril "focus_trap\|focus trap" crates/gpui/src crates/ui/src` 为 0                                                                                                                                                                                                                              |
| `ui::Modal` 不参与焦点管理               | `crates/ui/src/components/modal.rs`（495 行）没有 `FocusHandle`、没有 Tab / Escape 处理                                                                                                                                                                                                              |
| `ui` 没有 `init()`                       | `bind_keys` 为 0；`pub fn init` 只匹配到 `initial_width(s)` 这类名字，没有注册键位或全局初始化的入口                                                                                                                                                                                                 |
| tab 顺序可分组但不可枚举子树             | `crates/gpui/src/tab_stop.rs:85,91` 的 `begin_group`/`end_group` 只影响排序；`TabStopMap` 不提供「某容器子树内的 tab stop」查询                                                                                                                                                                      |
| 焦点保持（focus follows mouse）已有机制  | `crates/ui/src/utils/retained_focus.rs` 的 `retained_focus_handle`/`retains_focus`，可作为「关闭后归还焦点」的现成写法                                                                                                                                                                               |
| 无障碍角色已在 `ui` 落地                 | `components/button/button_like.rs:544`、`components/list/list.rs:151`、`components/notification/alert_modal.rs:132`、`components/notification/announcement_toast.rs:165`                                                                                                                             |
| 内核有无障碍树与动作路由                 | `crates/gpui/src/accessibility.rs:27-284` `SemanticSnapshot`/`SemanticTreeBuilder`/`SemanticActionRouter`                                                                                                                                                                                            |
| 文件体积余量                             | `div.rs` 当前 3790 行，基线 4472；`window/methods.rs` 当前 2267，基线 2278；`interaction.rs` 752 行，默认上限 800                                                                                                                                                                                    |

## 3. gpui-kit 侧证据（固定 revision） {#kit-evidence}

行数为 `wc -l` 在 `704b5b85a1` 的实测值（初稿多记 1 行，本次已按实测改正）。

| 文件                                   | 规模    | 证明的事实                                                                                                                                                                                                                                                            |
| -------------------------------------- | ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `crates/base/src/reduce_motion.rs`     | 425 行  | 读平台设置并写进 **GPUI 自己的** `App::set_reduce_motion`：macOS `NSWorkspace.accessibilityDisplayShouldReduceMotion`、Windows `SPI_GETCLIENTAREAANIMATION`、Linux XDG portal `org.freedesktop.appearance` 的 `reduced-motion`，并跟随变化；wasm/测试调度器不查询平台 |
| `crates/base/src/motion.rs`            | 2377 行 | 弹簧、序列、交错、出现/揭示、关键帧、时间轴，全部先查 `App::reduce_motion`；弹簧类型来自 GPUI 快照（`SpringConfig`/`SpringState`）                                                                                                                                    |
| `crates/base/src/a11y_disabled.rs`     | 305 行  | 不新增布局节点/焦点站的前提下，只给 accessibility 节点写 disabled                                                                                                                                                                                                     |
| `crates/base/src/focus_trap.rs`        | 278 行  | `focus_trap()` 扩展 + 全局陷阱表；判定「当前焦点在哪个陷阱内」用容器的 `contains_focused`（`:82-108`），容器本身用 `track_focus` 接管（`:139`）                                                                                                                       |
| `crates/base/src/root.rs`              | —       | 真正的 Tab 拦截点：`Root` context 注册 `tab`/`shift-tab`（`:42-45`），`advance_focus` 反复推进直到回到陷阱内（`:18-40`）                                                                                                                                              |
| `crates/shell/src/root.rs`             | —       | 第二处同样的回卷循环 `cycle_focus`（`:1243-1274`），带步数上限与「绕回起点」退出条件                                                                                                                                                                                  |
| `crates/base/src/scroll_bounce.rs`     | 1684 行 | 边界位移式回弹，依赖 overscroll 与触控相位                                                                                                                                                                                                                            |
| `crates/base/src/state_style.rs`       | 103 行  | 固定的样式分层：实例样式 → 值状态 → disabled 最后                                                                                                                                                                                                                     |
| `crates/component/src/live_region.rs`  | 171 行  | 专用元素写 `live` 属性，并说明适配器差异：macOS 读 `value`，Windows（UIA）与 Linux（AT-SPI）读 `name`，所以文本要同时写两处；同一 ID 换文本才会播报                                                                                                                   |
| `crates/component/src/theme/motion.rs` | —       | 组件层把主题的 motion token 投影给 base；本计划不涉及主题系统                                                                                                                                                                                                         |

## 4. 采纳判定 {#decision-matrix}

| 机制                       | gpui-kit 证据                         | ZZZ 现状                                                               | 判定                   | 理由                                                                                                |
| -------------------------- | ------------------------------------- | ---------------------------------------------------------------------- | ---------------------- | --------------------------------------------------------------------------------------------------- |
| 减弱动效（内核部分）       | 来自 `gpui-pre 0.3.16`                | 本地 `crates/gpui` 缺                                                  | **吸收上游，阶段 1.1** | `App::reduce_motion`、`Animation` 短路、动画 svg/img 都是上游公开 API；本地另写一份必与下次同步冲突 |
| 减弱动效（平台读取）       | `reduce_motion.rs`                    | 完全没有                                                               | **采纳，阶段 1.2**     | 上游故意把「读 OS」留在应用侧；ZZZ 的等价位置是 `Platform`，因为读 NSWorkspace/SPI 只能在后端 crate |
| 实时区域播报               | `component/src/live_region.rs`        | `aria_*` 族齐备但缺 live                                               | **采纳，阶段 2**       | 属性是现成的，缺的是一条能断言的工作路径；改动集中在 `div.rs` 写入端                                |
| 焦点陷阱                   | `focus_trap.rs` + 两处 Root 拦截      | 无；`ui::Modal` 不接焦点，也没有全局 Tab 绑定                          | **采纳，阶段 3**       | 真实缺陷是「模态不接焦点」；拦截点放容器、只在其生效，避免与 `editor::Tab` 叠加                     |
| 无障碍 disabled 写入       | `a11y_disabled.rs` 305 行             | `aria_disabled` 已在 `div.rs:1220`                                     | 本轮不采纳             | gpui-kit 是给没有该 API 的 GPUI 补位；ZZZ 已有同义能力                                              |
| 滚动回弹                   | `scroll_bounce.rs` 1684 行            | 无                                                                     | 本轮不采纳             | 成本集中在触控相位与滚动内核；先做「用户可感知差异」实验再排期                                      |
| 交互状态样式 `state_style` | `state_style.rs` 103 行               | `div.rs:778` `hover`、`:1332` `active`、`:1184` `focus_visible` 已分层 | 本轮不采纳             | ZZZ 的样式修饰符已按同一顺序叠加，再加一层是同义抽象                                                |
| 弹簧动画                   | `motion.rs` 依赖 `gpui::SpringConfig` | 内核无弹簧                                                             | **不改判定：留 `C`**   | `8b1497db` 已在账本判 `C`（"Unused spring animation API"）；本计划不重开该判定                      |
| 变高虚拟列表               | `base/src/virtual_list.rs`            | `elements/list.rs:8` 的 `List` 已按条目测量                            | 已具备                 | README 的卖点在这里已经成立，不做                                                                   |

弹簧一行初稿写「转上游吸收」，与账本冲突：`8b1497db` 是
`upstream-rejected.tsv:560` 的 `C`，`upstream-sync-2026-12-01-gpui-gap.md:54`
也写明「unchanged」。要改这个判定就必须改账本并在同步报告里说明，不能靠
一份新计划顺手翻转。

## 5. 排序原则与依赖 {#ordering}

```text
阶段 0 冻结基线 + 空缺证明
  ↓
阶段 1.1 吸收上游减弱动效（flag + Animation 短路 + 动画图元）
  ↓
阶段 1.2 平台读取接入（Platform → App，沿用外观通道）
  ↓
阶段 2 实时区域（属性 → 写入端 → toast/对话框）
  ↓
阶段 3 焦点陷阱（内核原语 + 自动收集 + ui 浮层接入）
  ↓
阶段 4 度量、文档与跨平台移交
```

1.1 必须先做：ZZZ 一旦自己定义 `App::reduce_motion` 或另立
`AnimationElement` 分支，下次同步就会与上游同义 API 相撞，`check gpui-api`
的快照也要重 bless 两次。吸收完只剩「从平台读进已存在的 flag」这一层，
才是 ZZZ 自己的设计空间。

阶段 2 与阶段 3 都只需要这条通道的一半（属性写入和键盘拦截），反过来做会
各自发明一套。阶段 3 排在最后，因为它是唯一可能触及键位分发语义的改动，
需要前两个阶段的测试基建。

## 6. 阶段 0：冻结基线与空缺证明 {#phase-0}

### 工作 {#phase-0-work}

- 确认 HEAD 与计划基线一致；不一致时先把差异记入账本再继续。当前差异是
  `f75a3e1e34..b35a1b866a` 的一个提交（`Keep thread_suspend on the crash
path`），`git diff --stat f75a3e1e34..b35a1b866a -- crates/gpui crates/ui`
  为空，§2 的行号因此仍然成立。
- 重新拉取 gpui-kit 到 §头部固定 revision，记录 `git rev-parse HEAD`。
- 复跑 §2 的每条 `grep` 与 `wc -l`，把输出存到
  `.tmp/gpui-kit-adoption/phase0/`。
- 记录上游对照用的 `gpui-pre 0.3.16` 源码位置（crates.io 包或本地解包），
  因为阶段 1.1 要按它定位上游提交。
- 记录环境：Rust、host、display、GPU、字体，沿用上一轮账本的表格字段。
- 跑一次 `cargo test -p gpui --lib` 与 `cargo test -p ui --features
accessibility` 建立基线，记录既有失败（若有）。

### 退出条件 {#phase-0-exit}

空缺证明全部可复现；两份基线测试结果落盘；账本建立。

### 回退 {#phase-0-rollback}

只读，无代码改动，无需回退。

## 7. 阶段 1：减弱动效 {#phase-1}

### 问题 {#phase-1-problem}

`crates/gpui/src/elements/animation.rs` 的 `AnimationElement` 无条件逐帧推进
（唯一的例外是 `:179` 的软件渲染短路）。系统关闭动画效果的用户仍然会看到
过渡，这与 macOS「减弱动态效果」、Windows「动画效果」、GNOME/KDE 的对应
开关直接冲突。`ui` 的 7 个调用点全部继承这个问题，因为都走同一个
`with_animation`。

同时这是**同步缺口**：上游已经有 `App::reduce_motion`/`set_reduce_motion`
（`gpui-pre 0.3.16` `src/app.rs:1518,1524`）和 `AnimationElement` 的短路
（`src/elements/animation.rs:326,433`），本地影子 crate 落后于它。

### 决策 {#phase-1-decision}

分两段，顺序不可交换。

**1.1 吸收上游**（走 `absorbing-upstream`，不在此重新发明）：

- 定位并分类上游提交：`App` 的 `reduce_motion` 字段与访问器、
  `AnimationElement` 的短路、动画 svg/img 的 `cx.reduce_motion()` 检查。
  若上游把它们放在同一个提交里，按一个 `A`/`B` 记录；若分散，逐条记录。
- 冲突点只有一处已知：本地 `animation.rs:179` 的
  `is_software_rendering()` 短路是本地分支，`synced` 相位计算也是本地
  形状。取舍按上游语义：`reduce_motion` 时 one-shot 取 `1.0`、repeat 取
  `0.0`，都不请求下一帧；软件渲染短路可与之并列保留，判定顺序不影响结果。
- 验收以吸收后的状态为准：`cargo test -p gpui --lib` 应包含上游的
  `test_reduce_motion_renders_single_static_frame` 一类断言；`check
gpui-api` 的 diff 只应出现上游这批新增。

**1.2 平台读取接入**（ZZZ 自有部分）：

1. `crates/gpui/src/platform.rs`：
   - 新增 `AccessibilitySettings { reduce_motion: bool }`（`Debug, Clone,
Copy, Default, PartialEq`）；
   - `Platform::accessibility_settings() -> AccessibilitySettings`，默认
     `Default`；
   - `Platform::on_accessibility_settings_changed(Box<dyn FnMut()>)`，默认
     空实现，形状照抄 `platform.rs:1111` 的 `on_appearance_changed`；
   - `PlatformCapabilities` 增加 `accessibility_settings: bool`，默认
     `false`，并同步改 `platform.rs:3208` 的默认值断言。默认值语义沿用
     [Crate Map](../crates.md#how-a-backend-answers-can-i-do-this)：
     忘记声明的后端被视为「不支持」，而不是静默声称「未开启」。
2. `crates/gpui/src/app.rs`：缓存平台设置，公开 `App::accessibility_settings()`；
   **不新增** `reduce_motion` 的读取或写入面，而是把读到的值交给吸收来的
   `App::set_reduce_motion`，让所有已遵守该 flag 的渲染路径自动生效。平台
   回调里 `cx.defer` 到窗口并刷新，与 `app.rs:698` 的外观路径一致。上游的
   `set_reduce_motion` 本身就是公开 API，吸收时保留它的可见性——那是导入，
   不是我们新开一条没有调用方的写入入口；`test-support` 下不需要再加
   setter，测试直接用上游那一个。
3. `crates/editor/src/cursor_animation.rs`：光标闪烁**不受**该标志影响，
   按「非过渡类、由用户显式关闭」处理，代码里写清理由。这是本阶段唯一
   需要逐个判断的调用点。

### 平台后端 {#phase-1-backends}

| 后端                 | 读取方式                                                                                                                             | 变更通知                                             |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------- |
| macOS / iOS          | `NSWorkspace.accessibilityDisplayShouldReduceMotion`，按现有外观读取的同一层封装                                                     | 通知中心观察者，照现有外观回调写法                   |
| Windows              | `SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION)`，false 即请求减弱                                                                | 处理 `WM_SETTINGCHANGE`，与现有外观消息处理并列      |
| Linux（Wayland/X11） | XDG desktop portal `org.freedesktop.appearance` 的 `reduced-motion`，走已有的可选 `ashpd`；portal 结果异步返回，晚到后必须再通知一次 | portal `SettingChanged` 信号                         |
| Web                  | `matchMedia("(prefers-reduced-motion: reduce)")`，照 `gpui_web/src/platform.rs:188` 的写法                                           | `addEventListener("change")`                         |
| headless / test      | 返回 `Default`，`PlatformCapabilities.accessibility_settings = false`                                                                | 空实现；`platform/test/window.rs` 与 headless 各一处 |

依赖已确认，不必留到执行时再问：`ashpd 0.14` 的 `settings` 特性已在工作区
依赖里启用（`Cargo.toml:508`）。仍需确认的是 `gpui_windows` 现有 `windows`
依赖是否已启用 `Win32_UI_WindowsAndMessaging` 特性。

### 验证 {#phase-1-validation}

| 检查                                                | 期望                                               |
| --------------------------------------------------- | -------------------------------------------------- |
| `cargo test -p gpui --lib`                          | 通过；含上游静态度断言与新增 true/false 两种取值   |
| `cargo test -p gpui --lib --features accessibility` | 通过                                               |
| `cargo test -p ui --features accessibility`         | 通过；断言过渡在减弱时直接是终态                   |
| `cargo check -p gpui_linux -p gpui_web`             | 通过（本机可编的后端）                             |
| `cargo xtask check gpui-api`                        | 只出现预期的公开新增，`--bless` 后快照提交         |
| `cargo perf-test -p gpui`                           | 相对噪声底无可测变化（新增为每次布局一次布尔读取） |
| `cargo xtask clippy`、`cargo xtask check all`       | 通过                                               |

`gpui_macos` 与 `gpui_windows` 不能在本机验证：两者都是
`#![cfg(target_os = ...)]`（`gpui_macos/src/gpui_macos.rs:1`），在 Linux 上
`cargo check -p gpui_macos` 会「通过」但一行平台代码都没编译。因此这两项
标 `NOT RUN`，交给对应平台的 CI job，并在 runbook 里写清：打开/关闭系统
开关后，同一动画在开启时应立即到终态。

### 回退 {#phase-1-rollback}

1.1 是上游提交，回退按吸收账本撤销对应 `cherry-pick`；1.2 的改动集中在新
类型、新 trait 方法默认实现和一个 `App` 字段，回退即撤销该提交，公开 API
快照随 `--bless` 复原。`ui` 与 `editor` 不需要改回，因为调用点没有变。

## 8. 阶段 2：实时区域 {#phase-2}

### 问题 {#phase-2-problem}

`crates/gpui/src/elements/div.rs:1196` 的 accessibility 属性族覆盖了
label、description、disabled、selected、expanded、toggled、value、数值范围
和方向，但没有 live。accesskit 0.25.2 已提供 `Live`（`lib.rs:584`），所以
缺的是 ZZZ 侧的一条写入路径。没有它，`ui` 里已经带 `Role::Status`
（`announcement_toast.rs:165`）和 `Role::AlertDialog`
（`alert_modal.rs:132`）的节点在内容变化时不会被读屏播报。

适配器差异需要写进决策：gpui-kit 的 `LiveRegion` 文档记录了 macOS 读
`value`、Windows（UIA）与 Linux（AT-SPI）读 `name`，只写 live 而不给文本
属性会让部分平台静默。ZZZ 的 `write_a11y_info` 已经写 label，方向一致，
但验证要覆盖「label 与 value 都在」这一点。

### 决策 {#phase-2-decision}

1. `Interactivity` 增加 `accessibility_live: Option<accesskit::Live>`，与
   现有字段同处 `#[cfg(feature = "accessibility")]` 块（`div.rs:1920` 附近）。
2. `StatefulInteractiveElement` 增加 `aria_live(Live)`，紧邻 `aria_toggled`
   放置，签名与现有 `aria_*` 一致。
3. `Div::write_a11y_info`（`div.rs:1613`）写入 `node.set_live(...)`。节点 ID
   由元素全局 ID 派生，不能为了播报而每帧换 ID，否则读屏会重复播报。
4. `ui` 侧：`announcement_toast` 标 `Polite`，`alert_modal` 标 `Assertive`；
   其余组件按需，不在本阶段批量铺开。
5. 播报文本仍由调用方提供，新增文案进 `assets/locales/en.json` 与
   `zh-CN.json`，遵守 locale 三个门禁；不在内核里写任何用户可见字符串。

### 验证 {#phase-2-validation}

| 检查                                                                 | 期望                                 |
| -------------------------------------------------------------------- | ------------------------------------ |
| `cargo test -p gpui --lib --features accessibility`                  | 通过；快照断言 live 属性             |
| `cargo test -p ui --features accessibility`                          | 通过；toast/对话框节点带预期 live 值 |
| `cargo xtask check locale-keys locale-placeholders locale-fallbacks` | 通过（若有新文案）                   |
| `cargo xtask check gpui-api`                                         | 只出现 `aria_live` 相关新增          |

断言路径已经存在，不需要降级：`crates/ui/tests/accessibility.rs:306` 用
`Window::accessibility_snapshot_for_test()` 取语义树并逐节点断言
role/label/description/action，扩展它即可断言 live。注意 `ui` 的
`accessibility` 是 opt-in 特性（`crates/ui/Cargo.toml:51-53`），
`cargo test -p ui` 不会编译这个测试目标，必须带 `--features
accessibility`。端到端「读屏真的播报」仍标 `NOT RUN`。

### 回退 {#phase-2-rollback}

属性写入是纯增量：撤销 `aria_live` 调用点即恢复原状，节点其余属性不受影响。

## 9. 阶段 3：焦点陷阱 {#phase-3}

### 问题 {#phase-3-problem}

先把事实摆正：`Tab` / `Shift-Tab` 目前**没有任何全局绑定**，`tab` 只绑在
具体 context（`assets/keymaps/default-linux.json:12` `menu::SelectNext`、`:65`
`editor::Tab`、`:1233` `picker::ConfirmCompletion`……），`Window::focus_next` /
`focus_prev`（`window/methods/focus.rs:39,44`）无人调用就不会移动焦点。因此
现状不是「按 Tab 会逃出模态」，而是：

1. `ui::Modal`（`modal.rs` 495 行）不持有 `FocusHandle`，打开时焦点留在
   触发它的控件上，键盘用户无法进入模态；
2. 焦点在模态外的控件上，`Tab` 触发的是那个 context 自己的绑定，或者什么
   都不做；
3. 关闭模态没有归还焦点的约定。

对纯键盘用户这仍是可复现缺陷，只是复现步骤是「打开模态后无法用键盘到达
其中控件」，而不是「Tab 逃出去」。

### 决策 {#phase-3-decision}

内核原语 + 自动收集 + 浮层接入。调用方只给容器一个 `FocusHandle`，不登记
任何子控件。

**不采用 gpui-kit 的窗口根绑定**，理由可核验：`bindings_for_input` 按 context
深度排序返回**全部**命中绑定（`keymap.rs:192-267`），`dispatch_key_event`
逐个执行，只有动作里调用 `cx.stop_propagation()` 才停
（`interaction.rs:556-576`）。`editor::Tab`（`editor.rs:7589`）插入缩进后不
停止传播，所以任何窗口级 Tab 绑定都会与它一起触发：一次 Tab 既缩进又移动
焦点。绑定之间没有深度互斥，gpui-kit 能这么做是因为它自己的应用里没有这种
组合。

同时纠正一个流传的错误前提：`on_key_down` **不是**「没有绑定命中时才跑」。
`dispatch_key_event` 执行完命中绑定后，只要事件仍在传播，就会继续走到
`finish_dispatch_key_event`（`interaction.rs:576-590`）再进
`dispatch_key_down_up_event`（`:621-655`）。容器上的监听器因此会和绑定叠加
触发，必须在监听器里判断「这个 Tab 是否已被绑定消费」：`dispatch_key_event`
在派发监听器前把「本次按键有命中绑定」记进 `Window` 的一个 `bool`，陷阱
监听器据此让位。这样 `editor::Tab` 不受影响是机制保证，不是靠上下文优先级
推断。

### 数据与算法 {#phase-3-data}

登记在渲染帧的 dispatch 树上，不另建全局表，也不新增元素类型：容器本身就是
一个 `Div`，`focus_trap` 是它的 builder 方法，内部复用 `track_focus`
（`div.rs:724-728`）与每个渲染帧都会执行的 `tab_stops.insert`
（`div.rs:2275-2277`）。这样不引入额外的布局节点（`Modal` 的内容本来就是
`v_flex`，外面再包一层 `div` 会改变布局），也没有 gpui-kit 全局
`HashMap<GlobalElementId, WeakFocusHandle>` 的陈旧条目与手工 `cleanup()`。

```rust
// crates/gpui/src/elements/div.rs，紧邻 track_focus
impl Div {
    /// Track `container` and keep Tab / Shift-Tab inside it.
    pub fn focus_trap(mut self, container: &FocusHandle) -> Self { /* … */ }
}
```

- 标记写在 `DispatchNode`（`key_dispatch.rs:83-91`）上：增加
  `is_focus_trap: bool`。`Window::set_focus_handle`
  （`window/methods_paint.rs:1242-1250`）是把节点与 `FocusId` 绑定的地方，
  在它之后追加一个 `pub(crate)` 的置位方法即可；不要改 `set_focus_handle`
  的签名，它是 `pub`、外部元素实现方也在用。
- `DispatchTree` 增加 `active_focus_trap(focused: FocusId) -> Option<FocusId>`：
  从 `focusable_node_id(focused)` 沿 `node.parent` 上溯，取最近的
  `is_focus_trap` 节点并返回它的 `focus_id`。
- `InteractionOwner::focus_next` / `focus_prev`（`interaction.rs:150-181`）
  改成陷阱感知：

```text
trap = tree.active_focus_trap(focused)
first = tab_stops.next(focused)      // 无陷阱：行为与今天逐字相同
若 trap 为空 → 聚焦 first，返回
candidate = first
loop:
    trap.contains(candidate)  → 聚焦 candidate，返回   // 包含判定必须先做
    candidate = tab_stops.next(candidate)
    candidate 回到 first      → 跳出                      // 一个完整循环
一圈都没有候选落在陷阱内 → 聚焦 trap 容器本身
```

终止条件必须是「回到首个候选」，不能写成「任何重复即停」：陷阱里只有一个
Tab 站、焦点恰好就在它上面时，`next` 会立刻返回同一个句柄，按「重复即停」
会在包含判定之前跳出，把焦点甩到容器上——那是一次可见的焦点漂移。

`TabStopMap::next` / `prev` 是 `&mut self`（内部 `ensure_sorted`，
`tab_stop.rs:104-127`），所以循环不能长期持有 `rendered_frame.tab_stops` 的
可变借用，只能每一步重新借一次，再在两次推进之间调
`trap.contains(&candidate, window)`。它们**不能**枚举「某容器子树内的 tab
stop」（`begin_group` / `end_group` 只影响排序，`:85-94`），这就是必须用
「反复推进 + 包含判定」而不是「取候选子集」的原因。

缓存复用是这套做法的唯一陷阱：`DispatchTree::reuse_subtree` 走
`move_node`（`key_dispatch.rs:255-269`），它按字段逐个搬运
（`context`/`focus_id`/`view_id` 和三类监听器），新字段不写进去就会在缓存
子树里静默丢失。`tab_stops` 用 `insertion_history` 单独 replay
（`window/methods.rs:2248`），dispatch 树则是靠 `move_node` 覆盖，
两者只是入口不同。

### 不变量 {#phase-3-invariants}

1. **容器必须在渲染树里**：`focus_contains` 从 `focusable_node_ids` 找父
   节点（`key_dispatch.rs:354-369`），父节点没被 `track_focus` 时永远返回
   false。`focus_trap` 内部调 `track_focus`，调用方不需要再调。
2. **容器不是 Tab 站**：`FocusHandle::new` 默认 `tab_stop: false`
   （`window.rs:320-324`），`tab_stops.insert` 仍然收录它
   （`div.rs:2275-2277`），而 `next` / `prev` 只挑 `tab_stop: true` 的节点
   （`tab_stop.rs:112,125`）。所以容器可被聚焦，但不会成为 Tab 目标——
   `tab_stop` 的文档（`div.rs:730-734`）已经是这个用法。
3. **最内层优先**：上溯取最近的陷阱节点，外层不会越过内层。
4. **一次按键只推进一次**：内层陷阱处理完必须 `cx.stop_propagation()`
   （`app.rs:1712`），否则会冒泡到外层再推一格。
5. **有绑定就不接管**：见上文的让位 `bool`，`editor::Tab` 一类绑定保持原
   语义。
6. **终止以完整循环为准**：包含判定先于终止判定，终止条件是回到首个候选，
   不是「任何重复即停」。
7. **陷阱外行为逐字不变**：没有活动陷阱时 `focus_next` / `focus_prev` 仍是
   一次 `tab_stops.next` / `prev`。
8. **缓存子树里的陷阱必须存活**：`move_node` 要一并搬运
   `is_focus_trap`，并有测试覆盖「陷阱在复用子树内」。

### 公开面与接线 {#phase-3-api}

- 新增公开 builder `Div::focus_trap(&FocusHandle)`。不新增元素类型：只有
  `Div` 渲染可聚焦子树（`InteractiveElement` 的另外三个实现
  `Svg`/`Img`/`UniformList` 不装焦点站），放在 `Div` 上就能避免为一个不
  存在的场景加抽象。`FocusHandle::contains` 已是公开方法（`window.rs:398`），
  不改可见性；`FocusId::contains` 保持 `pub(crate)`，只在核内使用。
- 契约（`focus_trap` 内部一次做完）：`track_focus`（否则 `contains` 恒假）
  - 置位节点标记 + 挂 `on_key_down` 监听 Tab。调用方漏掉任何一项都会得到
    一个静默不生效的陷阱，所以不给三个独立方法。
- `Window::focus_next` / `focus_prev` 签名不变，语义变成「有活动陷阱时只在
  陷阱内移动」。现有调用点共三处：`agent_ui/src/conversation_view/
elicitation.rs:1982`、`debugger_ui/src/new_process_modal.rs:999`、
  `git_graph/src/git_graph.rs:2475`；前两处在浮层里，一旦该浮层接上陷阱就
  自动获得约束，`git_graph` 没有陷阱，行为不变。语义变更写进文档与 release
  note。
- `ui::Modal` 增加 `.focus_trap(&FocusHandle)`：`Modal` 是 `RenderOnce`、每帧
  重建，句柄必须由拥有打开状态的视图持有并在 `render` 外用
  `cx.focus_handle()` 建一次；在 `render` 里新建会每帧换 ID，焦点随即丢失。
  实现上就是给它已有的 `v_flex().id(container_id)`（`modal.rs:80`）加一个
  builder 调用。
- `ui::AlertModal` 已经有 `.track_focus(&FocusHandle)`
  （`alert_modal.rs:100-101,120-121`），改成 `focus_trap` 即可，调用点的
  参数形状不变。
- 焦点进入与归还都由持有状态的调用方做：打开时 `window.focus(&handle, cx)`，
  关闭时聚焦打开前记录的句柄。`ui` 的 `RetainedFocusExt`
  （`utils/retained_focus.rs:12-26`）是现成写法；
  `focus_lost_restore_target`（`window/methods/focus.rs:12`）只在焦点丢失
  监听期间有效，不能当通用恢复接口。
- 落地范围：内核 builder + `ui::Modal` 接入点 + `AlertModal` 端到端走通。
  其余 38 处 `Modal::new` 调用点（29 个文件）按需传句柄，清单留到阶段 4
  收尾，不在本阶段强行全改。
- Escape 关闭仍由调用方决定，本阶段不新增全局 Escape 语义。

### 验证 {#phase-3-validation}

| 检查                                                            | 期望                                                                               |
| --------------------------------------------------------------- | ---------------------------------------------------------------------------------- |
| 新增 `crates/gpui/src/focus_trap_tests.rs`                      | 见下面 8 条用例                                                                    |
| `cargo test -p gpui --lib`、`--features accessibility`          | 通过                                                                               |
| `cargo test -p ui`、`cargo test -p ui --features accessibility` | 新增 `crates/ui/tests/focus_trap.rs`，两种配置都要跑（该测试不依赖 accessibility） |
| `cargo xtask check gpui-api`                                    | 只出现 `Div::focus_trap` 与语义变更带来的预期条目，`--bless` 后快照随提交          |
| `cargo xtask check file-size`                                   | 新文件低于 800 行默认上限；`interaction.rs` 只加委托，不增长                       |
| `cargo perf-test -p gpui`                                       | 无可测变化（上溯只在 Tab 判定的那次按键里发生）                                    |

内核用例，缺一条都算没做完：

1. 三个子项 + 一个外部项：Tab 从末项回卷首项，Shift-Tab 反向回卷。
2. 嵌套陷阱：一次按键只前进一格，停在内层。
3. 零个 Tab 站的陷阱：聚焦容器本身，不空转。
4. 陷阱内只有一个 Tab 站且焦点在其上：Tab 后焦点不动，进程不挂死（这条
   专门锁住「包含判定先于终止判定」）。
5. 容器隐藏：不渲染即不登记，Tab 行为回到整窗。
6. 陷阱外：`focus_next` 与改动前逐字一致。
7. 绑定优先：注册一个不停止传播的 Tab 绑定（模拟 `editor::Tab`），断言动作
   执行且焦点不动。
8. 缓存子树：用 `reuse_subtree` 复用一个含陷阱的子树，断言陷阱仍然生效
   （`move_node` 漏搬字段时这条会红）。

### 回退 {#phase-3-rollback}

内核新增是一个 builder、一个 `DispatchNode` 字段和一个上溯函数；回退即撤销
该提交并 `--bless` 复原快照。`Modal` 的 `.focus_trap` 是可选项，调用点不传
就保持今天的焦点行为，不需要改回。

## 10. 阶段 4：度量、文档与跨平台移交 {#phase-4}

### 工作 {#phase-4-work}

- 用 `cargo perf-test -p gpui` 与 `cargo bench -p editor`（仅在动画路径有
  可测变化时）给出前后对比；`cargo perf-compare` 需要 `hyperfine`，CI 不跑，
  所以结论写进账本并标明「本机单次测量」。
- `crates/gpui/docs/` 补两页：减弱动效的设置通道、live 区域的标注方式；
  在 `accessibility.md` 里指向后者。
- 跨平台 runbook：macOS、Windows、Linux(portal)、Web 四个开关的验证步骤与
  期望观察，标 `NOT RUN` 的项写清由谁、在哪台机器验证。
- 更新同步报告的 divergence 清单（`ui::Modal` 的焦点行为、`gpui` 的
  `Div::focus_trap` 与 `DispatchNode` 字段），并补完其余 `Modal::new` 调用点的
  句柄清单。
- 吸收账本补阶段 1.1 的上游 SHA；若有人要为弹簧重开 `8b1497db`，那是单独
  的账本修订，不在本计划内。

### 验证 {#phase-4-validation}

`cargo xtask check all`、`cargo xtask clippy`、`script/prettier` 全部通过；
`crates/gpui/docs/` 新增页面的符号经 `rg` 核验存在。

## 11. 风险与停止条件 {#risks}

| 风险                                | 控制                                                                                                                |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| 把上游已有的能力在本地重写          | 阶段 1.1 先行吸收；`check gpui-api` 里出现同义 API 的两套签名即视为失败                                             |
| 平台开关读取无法在本机验证          | 标 `NOT RUN` + runbook；不把「代码写了」写成「已验证」                                                              |
| 跨平台 `cargo check` 假通过         | macOS/Windows crate 是 `#![cfg(target_os = ...)]`，本机 check 不编译其代码，只能交给 CI                             |
| Linux portal 异步晚到导致首帧无设置 | 允许初始为 false，到达后通知并刷新；测试覆盖「晚到」路径                                                            |
| 陷阱与 `editor::Tab` 叠加           | 容器监听器先看「本次按键有绑定命中」的让位标志；用不停止传播的真实绑定做回归测试                                    |
| 陷阱没有可聚焦子项时空转            | 回卷循环按「候选重复」停止，一圈无候选则聚焦容器本身                                                                |
| `Modal` 句柄每帧重建导致焦点丢失    | 句柄由拥有打开状态的视图持有；`Modal` 只接收引用，`render` 内不新建                                                 |
| `gpui`/`ui` 改动被下次同步覆盖      | 记 divergence；内核改动集中在新增文件、`DispatchNode` 新字段与 `Modal` 的 builder                                   |
| 动画短路改变既有视觉预期            | 短路只在 OS 明确要求时生效，默认路径行为不变；repeat 取上游的起始值语义                                             |
| 文件体积超基线                      | `div.rs` 余量 682 行；`interaction.rs` 只剩 48 行余量，陷阱逻辑放新模块，这里只加委托；`ui` 新代码不塞进 `modal.rs` |

停止条件：同一平台后端连续两次尝试仍无法读到设置，或 `check gpui-api`
出现无法解释的快照 diff 时，停止该阶段并上报，不通过放宽门禁绕过。

## 12. 与既有决策的关系 {#relation}

| 既有决策                                             | 本计划态度                                                                                                  |
| ---------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| 不照搬 gpui-base / gpui-component 分层（report §8）  | 继承；只取机制，不引入新 crate 层                                                                           |
| `gpui` 是公开 façade，`check gpui-api` 守门          | 继承；新增 API 走 `--bless` 并在提交里说明                                                                  |
| `window.rs` 已分区、状态已下沉                       | 继承；阶段 1.2 的设置缓存放 `App`，不塞回 `Window`                                                          |
| Web unsupported 语义已收口（maintainability 阶段 5） | 继承；新增后端能力一律走 `PlatformCapabilities`                                                             |
| 平台能力默认 false（crates.md）                      | 继承；`accessibility_settings` 同规则，并改 `platform.rs:3208` 的断言测试                                   |
| 上游 `spring.rs` 判 `C`（`8b1497db`）                | 继承；本计划不吸收、不重开，弹簧不因这份计划改变判定                                                        |
| 用户优先正确性、允许改公开接口                       | 已确认：阶段 3 用内核 builder（`Div::focus_trap` + `DispatchNode` 字段），公开面变更走 `--bless` 与同步报告 |
| 不弱化 philosophy / locale / 门禁                    | 遵守；无新增网络或账号表面（portal 读取是本地 IPC）                                                         |

## 13. 最小证伪实验 {#falsification}

| 建议                        | 能推翻它的实验                                                                                                      |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------- |
| 减弱动效内核部分该吸收上游  | 若上游那批提交与本地 `animation.rs` 的 `synced`/软件渲染分支冲突到无法收敛，则改用本地最小短路，并记一次 divergence |
| 平台读取值得单独建通道      | 若在真实桌面上开关系统设置后读到的值不变，Linux 路径结论为 `INCONCLUSIVE`，不做假装                                 |
| live 属性可被 headless 断言 | 若语义树不携带 live，则只能测构造层，端到端播报留 `NOT RUN`                                                         |
| 模态当前不接焦点            | 跑一次真实窗口：打开 `ui::Modal`，按 Tab，焦点是否仍停在其后方控件上                                                |
| 容器监听器能安全接管 Tab    | 注册一个不停止传播的 Tab 绑定（模拟 `editor::Tab`），若监听器无法判断绑定已消费，则方案不成立                       |
| 动画短路的开销可忽略        | 若 `perf-test` 超过噪声底，则改为在登记动画状态前判断是否登记                                                       |

失败的实验保留在账本，不用更干净的 rerun 替换。

## 14. 执行状态 {#execution-status}

| 阶段      | 状态       | 结果                                                                                                                                                                                                        |
| --------- | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0         | `COMPLETE` | §2 证据全部复现；基线 `316 passed` / `82+5+41 passed`                                                                                                                                                       |
| 1.1       | `COMPLETE` | 上游 `d06ebb7c03` 按 B 移植（gpui 三处）；`8b1497db` 维持 `C`；svg 无本地调用点                                                                                                                             |
| 1.2       | `COMPLETE` | 五个后端实现平台读取，值写入既有 `set_reduce_motion`；`320 passed`；快照 +5 条                                                                                                                              |
| 2         | `COMPLETE` | `aria_live` 属性 + 写入端；toast `Polite`、对话框 `Assertive`；快照 +1 条                                                                                                                                   |
| 3         | `COMPLETE` | `Div::focus_trap` + 节点标记上溯；8 条内核用例 + 4 条 `ui` 用例；快照 +3 条；`perf-test` 因本机 hyperfine 2.0 未跑                                                                                          |
| 4         | `COMPLETE` | 两份内核文档 + 四平台 runbook；差异清单与 7 处 `Modal::new` 清单；账本补 `d06ebb7c03`；`check all` 修掉四处基线欠账                                                                                         |
| 后续      | `COMPLETE` | 七处 `Modal::new` 全部接上容器级 `focus_trap`，三处补容器句柄；`check file-size` 逼出三次拆分并下调基线；`340 passed`                                                                                       |
| 后续·走查 | `COMPLETE` | `Window::active_focus_trap`（test-support 门控，快照 +1 条）+ `RemoteServerProjects` 端到端 Tab 走查（Tab/Shift-Tab 各 8 次）；其余六处仍手工；`332 passed` / `40 passed`                                   |
| 后续·门禁 | `COMPLETE` | `settings_ui/src/renderers.rs` 的三处欠账：列表编辑器拆到 `renderers/list.rs`（834 → 638）、`expect` 换成 `pop().map(..)`、todo 标记换成写明失败去向的注释；`check all` → `all 31 repository checks passed` |

执行开始后，本表与 `gpui-kit-adoption-progress.md` 同步更新；每条记录附
命令、结果、证据路径与提交 SHA。

## 15. 本次审核修订 {#audit-revisions}

审核范围：在 `b35a1b866a` 上复核 §2 的每条引用，把 gpui-kit 重新拉到
`704b5b85a1` 复核 §3，并把 `gpui-pre 0.3.16` 从 crates.io 解包核对 §7 1.1。
结论是范围成立、机制选择成立，但初稿有多处事实与三处判定错误，已在上文
改正：

| 项                     | 初稿                                                                                         | 事实                                                                                                                                      | 落点           |
| ---------------------- | -------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- | -------------- |
| 内核减弱动效的来源     | 当作 ZZZ 自创能力，计划里新增 `AnimationElement` 分支                                        | 上游 `gpui-pre 0.3.16` 已有 `App::reduce_motion` 与短路；本地是同步滞后                                                                   | §2、§4、§7 1.1 |
| 短路位置与 repeat 语义 | 「在 prepaint 判定」「重复动画停在终值」                                                     | 上游在 `request_layout` 判定；one-shot 取 `1.0`，repeat 取 `0.0`                                                                          | §7 1.1         |
| 焦点陷阱的缺陷前提     | 「按 Tab 会把焦点移到浮层后面」                                                              | 全仓库没有 `tab` → `focus_next` 绑定；`ui::Modal` 根本不接焦点                                                                            | §2、§4、§9     |
| 焦点陷阱的拦截层       | 第二版改成「`ui` 层 + 窗口根 Tab 绑定」                                                      | 命中绑定按深度排序后**全部**执行，`editor::Tab` 不停止传播，窗口级绑定会与它叠加                                                          | §9             |
| `on_key_down` 触发条件 | 「只有没有任何绑定命中时才执行」                                                             | 绑定执行后事件仍传播就会走到 `dispatch_key_down_up_event`（`interaction.rs:576-590`、`:621-655`）                                         | §9             |
| 焦点陷阱的实现方式     | 「持有容器内可聚焦 `FocusHandle` 列表」「结果落在集合外则回卷」                              | `TabStopMap` 不能枚举子树；gpui-kit 用容器 `FocusHandle` + `contains_focused` + 反复推进                                                  | §3、§9         |
| 陷阱状态的存放位置     | 「App 级全局表」或「`Frame` 新字段 + 单独 replay」                                           | dispatch 树节点随缓存整段迁移（`ReusedSubtree::refresh_node_id`），标记放节点上即可                                                       | §9             |
| 弹簧动画去向           | 「转上游吸收」                                                                               | `8b1497db` 已在账本判 `C`（`upstream-rejected.tsv:560`）                                                                                  | §4、§12        |
| 减弱动效的写入面       | 第二版给出公开 setter                                                                        | 上游吸收来的 `set_reduce_motion` 本身就是公开 API；保留它的可见性，不自建第二条写入面                                                     | §7 1.2         |
| 两个「待确认」的平台项 | 「`ashpd` 特性、`Win32_UI_WindowsAndMessaging` 待执行时确认」                                | 两者均已启用（`Cargo.toml:513`、`:1063`）；`gpui_windows/src/system_settings.rs:38-43` 已有 `WM_SETTINGCHANGE` 入口                       | §7             |
| 跨平台验证命令         | `cargo check -p gpui_macos -p gpui_windows -p gpui_linux -p gpui_web`                        | macOS/Windows crate 整文件 `#![cfg(target_os = ...)]`，Linux 上 check 通过但不编译代码                                                    | §7、§11        |
| `ui` 动画调用点文件数  | 7                                                                                            | 7，核对无误                                                                                                                               | §2             |
| gpui-kit 文件行数      | 426/2378/306/279/1685/104                                                                    | `wc -l` 为 425/2377/305/278/1684/103                                                                                                      | §3             |
| `ui` 组件路径与行号    | `components/alert_modal.rs`、`components/announcement_toast.rs`、`components/button_like.rs` | 均在子目录下：`components/notification/...`、`components/button/...`；`list.rs:151` 实为 `list/list.rs:151`                               | §2             |
| 测试命令               | `cargo test -p ui`                                                                           | `ui` 的 `accessibility` 是 opt-in，语义断言需 `--features accessibility`                                                                  | §1、§7、§8     |
| 焦点陷阱的终止条件     | 「候选重复即停」                                                                             | 陷阱内只有一个 Tab 站时 `next` 立刻返回同一句柄，按「重复即停」会在包含判定之前跳出、把焦点甩到容器上；必须「先判包含，回到首个候选才停」 | §9             |
| 缓存子树里的陷阱       | 「dispatch 树整节点迁移，标记天然一致」                                                      | `reuse_subtree` 走 `move_node`（`key_dispatch.rs:255-269`）按字段搬运，新字段不写进去就会在缓存子树里丢失                                 | §9             |
| 陷阱的公开形状         | 「新增 `FocusTrap<E>` 元素」                                                                 | 包一层 `div` 会多一个布局节点，`Modal` 内容本来就是 `v_flex`；改成 `Div::focus_trap`，复用 `div.rs:2275-2277` 的 `tab_stops.insert`       | §9             |
| 焦点恢复助手           | 「关闭后用 `focus_lost_restore_target` 还焦点」                                              | 该助手只在焦点丢失监听期间有效（`window/methods.rs:1585-1590` 设置/清空），普通关闭返回 `None`                                            | §9             |

未改动：阶段划分、`Platform` 通道的形状、实时区域的属性设计、文件体积约束。
这四项在审核后仍成立。

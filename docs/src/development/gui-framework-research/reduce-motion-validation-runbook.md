---
title: Reduced Motion Validation Runbook
description: Repeatable platform steps for the accessibility motion preference.
---

# 减弱动效验证 runbook

三个阶段里唯一需要真机验证的开关是系统级的「减弱动效」。四个桌面/网页后端读取
同一个偏好，写进 `AccessibilitySettings::reduce_motion`
（`crates/gpui/src/platform/accessibility.rs:27`），再由
`App::set_reduce_motion`（`crates/gpui/src/app/motion.rs:21`）刷新窗口。验证的
对象是「系统改动被读到、并且真的改变了动画行为」，不是「平台 API 返回了某个
值」。

固定观察对象：`cargo run -p gpui --example animation`
（`crates/gpui/examples/animation.rs`），一个以 2 秒周期循环旋转的 SVG。关闭动效
时应停在起始相位（`delta = 0.0`）、不再请求新帧，窗口空闲 CPU 回落到 0 附近；
恢复动效后 2 秒内应重新旋转。

自动化可以覆盖的部分（任何主机都能跑）：

```sh
cargo test --locked -p gpui --lib reduce_motion
cargo test --locked -p gpui_linux
```

`crates/gpui/src/elements/animation.rs:424` 断言静态帧与「不再请求帧」两件事；
`crates/gpui_linux/src/linux/wayland/window.rs:1755` 与
`crates/gpui_linux/src/linux/x11/window.rs:2088` 断言两个 Linux 后端都声明
`accessibility_settings` 能力。能力位只说明后端「会读」，不说明读到了什么。

## Linux Wayland / X11（XDG portal）

状态：`PASS`（读取通道在本机核验；视觉行为未走查，见文末「未执行」）。

两个后端共用同一个 portal 客户端
（`crates/gpui_linux/src/linux/xdg_desktop_portal.rs:127`），所以步骤相同；差别只在
事件如何送到窗口（`linux/wayland/xdp_events.rs`、`linux/x11/xdp_events.rs`）。

1. 读当前值：

   ```sh
   gdbus call --session --dest org.freedesktop.portal.Desktop \
     --object-path /org/freedesktop/portal/desktop \
     --method org.freedesktop.portal.Settings.Read \
     org.freedesktop.appearance reduced-motion
   ```

   本机 2026-12-08 输出 `(<<uint32 0>>,)`，即「不减弱」，与
   `gsettings get org.gnome.desktop.interface enable-animations` 的 `true` 一致。

2. 打开减弱动效（GNOME 把 `enable-animations` 反向映射到该 portal 键）：

   ```sh
   gsettings set org.gnome.desktop.interface enable-animations false
   ```

   重跑第 1 步应得到 `(<<uint32 1>>,)`。若会话没有 portal（无 D-Bus、非桌面会话），
   后端收不到任何值，`App::reduce_motion()` 保持 `false`——能力位为真只表示
   「实现了读取路径」。

3. 启动观察对象并确认旋转的箭头停住：

   ```sh
   cargo run -p gpui --example animation
   ```

4. 保持窗口打开，把第 2 步改回 `true`。期望旋转在 2 秒内恢复：portal 的
   `SettingsChanged` → `App::set_reduce_motion` → `refresh_windows`。

5. 恢复原值（`true`），不要留在关闭状态。

## macOS

状态：`NOT RUN`（本机不是 macOS）。验证者：持有 macOS 主机的维护者。

1. System Settings → Accessibility → Display → 勾选 **Reduce motion**。
2. 运行 `cargo run -p gpui --example animation`，期望箭头停在起始相位、窗口不再
   持续重绘。
3. 保持窗口打开取消勾选，期望 2 秒内恢复旋转。后端注册的是
   `NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`
   （`crates/gpui_macos/src/accessibility_settings.rs:39`），该通知在 workspace 自己
   的通知中心上，不在默认中心，因此「切换后没反应」先查通知注册而不是读取函数。
4. 记录 `NSWorkspace.accessibilityDisplayShouldReduceMotion` 的实际返回值
   （`crates/gpui_macos/src/accessibility_settings.rs:21`）。

## Windows

状态：`NOT RUN`（无 Windows 主机；本轮只核验了
`cargo check -p gpui_windows --target x86_64-pc-windows-msvc` 通过）。验证者：持有
Windows 主机的维护者。

1. Settings → Accessibility → Visual effects → 关闭 **Animation effects**。
2. 运行 `cargo run -p gpui --example animation`，期望箭头停住。
3. 保持窗口打开重新打开该开关，期望 2 秒内恢复旋转。窗口过程收到设置变更后走
   `WM_GPUI_ACCESSIBILITY_SETTINGS_CHANGED`
   （`crates/gpui_windows/src/platform.rs:979`），重新读
   `SPI_GETCLIENTAREAANIMATION`（`crates/gpui_windows/src/system_settings.rs:17`）。
4. 顺手确认「读取失败时按有动画处理」：该函数在 `SystemParametersInfoW` 失败时返回
   `true`，即 `reduce_motion = false`，不会把读不到当成用户要求减弱。

## Web

状态：`NOT RUN`（本轮未构建 wasm）。验证者：维护 Web 目标的人。

1. 构建 wasm 示例，注意本仓库的 wasm 构建需要 `RUSTC_BOOTSTRAP=1`。
2. DevTools → Rendering → **Emulate CSS media feature
   `prefers-reduced-motion`** 选 `reduce`。
3. 期望箭头停住；切回 `no-preference` 后期望恢复。后端在
   `match_media("(prefers-reduced-motion: reduce)")` 上挂 `onchange`
   （`crates/gpui_web/src/platform.rs:221`），`MediaQueryList` 不是 `EventTarget`，
   因此用的是 `onchange` 槽位而不是 `addEventListener`。
4. Web 的 `capabilities.accessibility` 仍是 `false`
   （`crates/gpui_web/src/capabilities.rs:25`）；本 runbook 验的是动效读取，与语义树
   可用性无关。

## 记录

| 平台            | 开关位置                                           | 期望观察                 | 状态                        |
| --------------- | -------------------------------------------------- | ------------------------ | --------------------------- |
| Linux（portal） | `org.freedesktop.appearance` `reduced-motion`      | 静止 → 切回后 2 秒内恢复 | 读取 `PASS`；走查 `NOT RUN` |
| macOS           | Accessibility → Display → Reduce motion            | 同上                     | `NOT RUN`                   |
| Windows         | Accessibility → Visual effects → Animation effects | 同上                     | `NOT RUN`                   |
| Web             | DevTools `prefers-reduced-motion` 仿真             | 同上                     | `NOT RUN`                   |

未执行项的填法：把「状态」改成 `PASS`/`FAIL`，附上平台版本、切换前后的 portal 值
（Linux）或系统设置截图路径，并写明在哪台机器、由谁执行。不要因为「代码写了」或
「单元测试绿了」把真机项标成通过。

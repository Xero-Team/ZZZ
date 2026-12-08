# Reduced motion

Some animation exists to make the interface feel alive rather than to tell the
user anything: spinner rotation, pulsing skeletons, decorative fades. When the
operating system reports that the user asked for less motion, GPUI renders those
animations in a static state and stops asking for frames.

## Reading the preference

[`AccessibilitySettings`] carries what the platform last reported. The `App`
caches it and re-reads on every platform notification, so reading it during
layout is safe and cheap.

| API                             | Location                           | Behaviour                                  |
| ------------------------------- | ---------------------------------- | ------------------------------------------ |
| `App::accessibility_settings()` | `crates/gpui/src/app/motion.rs:9`  | The whole preference set                   |
| `App::reduce_motion()`          | `crates/gpui/src/app/motion.rs:15` | Cached motion flag                         |
| `App::set_reduce_motion(bool)`  | `crates/gpui/src/app/motion.rs:21` | Stores the value and refreshes the windows |

The flag is seeded when the application starts (`crates/gpui/src/app.rs:269`)
and written again from the platform callback
(`crates/gpui/src/app/platform_callbacks.rs:73`). A component never polls the
platform itself.

## Where the value comes from

| Platform | User-facing switch                                             | Backend                                                                                                                                   |
| -------- | -------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| macOS    | System Settings → Accessibility → Display → Reduce motion      | `NSWorkspace.accessibilityDisplayShouldReduceMotion` (`crates/gpui_macos/src/accessibility_settings.rs:21`)                               |
| Windows  | Settings → Accessibility → Visual effects → Animation effects  | `SPI_GETCLIENTAREAANIMATION` (`crates/gpui_windows/src/system_settings.rs:17`)                                                            |
| Linux    | Desktop-specific reduce-motion switch, read through the portal | `org.freedesktop.appearance` `reduced-motion` (`crates/gpui_linux/src/linux/xdg_desktop_portal.rs:127`); Wayland and X11 share the client |
| Web      | OS-level reduce motion, surfaced as a media query              | `prefers-reduced-motion: reduce` (`crates/gpui_web/src/platform.rs:209`), with an `onchange` listener                                     |

A backend that cannot read the preference reports the default (`false`) and
leaves [`PlatformCapabilities::accessibility_settings`] unset. "Cannot read" and
"the user wants motion" are therefore distinct: check the capability bit before
treating `false` as evidence the user asked for animation.

## Using it

Prefer [`AnimationExt::with_animation`] and `with_animations`. They consult the
flag themselves: `AnimationElement::request_layout`
(`crates/gpui/src/elements/animation.rs:178`) settles the chain immediately, a
one-shot animation at its end state (`1.0`) and a repeating one at its start
state (`0.0`), and neither requests another frame.

```rust
use std::time::Duration;
use gpui::{Animation, AnimationExt as _, Transformation, div, percentage};

div().id("spinner").with_animation(
    "spinner-spin",
    Animation::new(Duration::from_secs(2)).repeat_synced(),
    |this, delta| this.transform(Transformation::rotate(percentage(delta))),
);
```

`repeat_synced` derives the phase from a clock shared by the whole app, so
several spinners on screen stay in step; `repeat` measures from the instant the
element's animation state was created and would drift apart.

Animated images follow the same rule: they stop advancing frames
(`crates/gpui/src/elements/img.rs:320`) and stop requesting them
(`crates/gpui/src/elements/img.rs:392`).

Code that drives frames by hand owns the check. [`Window::request_animation_frame`]
cannot tell decoration from content, so a decorative caller gates itself:

```rust
if !cx.reduce_motion() {
    window.request_animation_frame();
}
```

The flag does not replace the software-rendering shortcut next to it in
`request_layout`: that one drops one-shot transitions on a CPU adapter because
they cost frames the finished state does not need. Both branches are
independent, and a build can take either or both.

## Limits

- The flag is app-wide. There is no per-element or per-view override, so a
  reduced-motion build renders every `AnimationElement` and animated image in
  its static state.
- Reduced motion is not a quality setting. It does not disable the semantic
  tree, and it does not change how a finished frame is rasterized.

## Testing

`App::set_reduce_motion` works under `TestApp`, so an animation can be pinned
without a platform:

```sh
cargo test --locked -p gpui --lib motion
```

That runs the two `app/motion.rs` tests and
`test_reduce_motion_renders_single_static_frame`
(`crates/gpui/src/elements/animation.rs:424`), which asserts both halves of the
contract — a single rendered delta, and no further frame request.

[`AccessibilitySettings`]: ../src/platform.rs
[`AnimationExt::with_animation`]: ../src/elements/animation.rs
[`PlatformCapabilities::accessibility_settings`]: ../src/platform.rs
[`Window::request_animation_frame`]: ../src/window.rs

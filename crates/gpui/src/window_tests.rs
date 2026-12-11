use std::assert_matches;

#[cfg(feature = "accessibility")]
use crate::AccessibilityUpdate;
#[cfg(feature = "frame-diagnostics")]
use crate::RenderImage;
#[cfg(feature = "accessibility")]
use crate::StatefulInteractiveElement as _;
#[cfg(feature = "accessibility")]
use crate::util::FluentBuilder as _;
#[cfg(feature = "frame-diagnostics")]
use crate::{
    AnyView, App, Entity, FrameDirtyReason, FrameEvent, FrameInputProvenance,
    FrameInvalidationPhase, FramePhase, FrameTimingCollector, InputHandler, KeyDownEvent,
    Keystroke, PlatformInput, Point, StyleRefinement, TextInputClient, UTF16Selection,
};
use crate::{
    AnyWindowHandle, AppContext as _, Bounds, Context, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, Render, RequestFrameOptions, Size, Styled as _,
    TestAppContext, Window, WindowAppearance, WindowBounds, WindowOptions, canvas, div, point, px,
    size,
};
#[cfg(feature = "frame-diagnostics")]
use scheduler::Instant;
#[cfg(feature = "frame-diagnostics")]
use std::ops::Range;
#[cfg(feature = "frame-diagnostics")]
use std::sync::Arc;
use std::{cell::Cell, rc::Rc};

struct RootView {
    explicit_size: bool,
    child_bounds: Rc<Cell<Bounds<Pixels>>>,
}

struct EmptyView;

struct CountingView {
    render_count: Rc<Cell<usize>>,
}

impl Render for CountingView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.render_count.set(self.render_count.get() + 1);
        div()
    }
}

#[gpui::test]
fn test_maximized_window_opens_when_backend_cannot_zoom(cx: &mut TestAppContext) {
    // The test platform inherits WindowHost's "zoom unsupported" default.
    // A maximized window must still open: its bounds are already applied
    // through WindowParams, so requesting the maximized state is only a
    // best-effort decoration, not a prerequisite for creating the window.
    let result = cx.update(|cx| {
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Maximized(Bounds::maximized(None, cx))),
                ..Default::default()
            },
            |_, cx| cx.new(|_| EmptyView),
        )
    });
    if let Err(error) = result {
        panic!("a maximized window must open even when the backend cannot zoom: {error:#}");
    }
}

#[gpui::test]
async fn test_focus_handle_release(cx: &mut TestAppContext) {
    let (handle, survivor) = cx.update(|cx| (cx.focus_handle(), cx.focus_handle()));
    let handle_id = handle.id;
    let weak_handle = handle.downgrade();
    let retained = handle.clone();
    drop(handle);

    cx.update(|_| {});
    cx.read(|cx| {
        let handles = cx.focus_handles.read();
        assert_eq!(handles.handles.len(), 2);
        assert!(handles.dropped_handles.is_empty());
    });
    assert_eq!(weak_handle.upgrade().as_ref(), Some(&retained));

    cx.background_spawn(async move { drop(retained) }).await;
    assert_eq!(weak_handle.upgrade(), None);
    cx.read(|cx| {
        assert_eq!(cx.focus_handles.read().dropped_handles, [handle_id]);
    });
    cx.update(|_| {});
    cx.read(|cx| {
        let handles = cx.focus_handles.read();
        assert_eq!(handles.handles.keys().collect::<Vec<_>>(), [survivor.id]);
        assert!(handles.dropped_handles.is_empty());
    });

    let replacements = cx.update(|cx| [cx.focus_handle(), cx.focus_handle()]);
    assert_eq!(weak_handle.upgrade(), None);
    cx.update(|cx| {
        drop(replacements);
        cx.defer(move |_| drop(survivor));
    });
    cx.read(|cx| {
        let handles = cx.focus_handles.read();
        assert_eq!(handles.handles.len(), 0);
        assert!(handles.dropped_handles.is_empty());
    });
}

#[gpui::test]
fn test_dropped_focus_handle_blurs_only_its_windows(cx: &mut TestAppContext) {
    let windows = [
        cx.add_window(|_, _| EmptyView),
        cx.add_window(|_, _| EmptyView),
        cx.add_window(|_, _| EmptyView),
        cx.add_window(|_, _| EmptyView),
        cx.add_window(|_, _| EmptyView),
    ];
    let (handle, other_handle, survivor) =
        cx.update(|cx| (cx.focus_handle(), cx.focus_handle(), cx.focus_handle()));
    for window in &windows[..2] {
        window
            .update(cx, |_, window, cx| window.focus(&handle, cx))
            .expect("window exists");
    }
    windows[2]
        .update(cx, |_, window, cx| window.focus(&other_handle, cx))
        .expect("window exists");
    windows[3]
        .update(cx, |_, window, cx| window.focus(&survivor, cx))
        .expect("window exists");

    cx.update(|cx| {
        for _ in 0..1_000 {
            drop(cx.focus_handle());
        }
        drop((handle, other_handle));
    });
    for window in &windows[..3] {
        window
            .update(cx, |_, window, _| {
                assert_eq!(window.interaction.focus, None)
            })
            .expect("window exists");
    }
    windows[3]
        .update(cx, |_, window, cx| {
            assert_eq!(window.focused(cx).as_ref(), Some(&survivor));
        })
        .expect("window exists");
    windows[4]
        .update(cx, |_, window, _| {
            assert_eq!(window.interaction.focus, None);
        })
        .expect("window exists");
}

#[gpui::test]
fn test_empty_content_masks_remain_empty_when_snapped(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    for scale_factor in [1.0, 1.25, 2.0] {
        cx.simulate_window_scale_factor_change(window.into(), scale_factor);
        window
            .update(cx, |_, window, _| {
                let bounds = Bounds::new(point(px(10.3), px(20.7)), size(px(0.), px(0.)));
                let snapped = window.cover_bounds(bounds);
                assert_eq!(snapped.size, Size::default(), "scale factor {scale_factor}");
            })
            .expect("window exists");
    }
}

#[gpui::test]
fn test_nonempty_content_masks_keep_covering_fractional_edges(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    for scale_factor in [1.0, 1.25, 2.0] {
        cx.simulate_window_scale_factor_change(window.into(), scale_factor);
        window
            .update(cx, |_, window, _| {
                let bounds = Bounds::new(point(px(10.3), px(20.7)), size(px(5.1), px(3.9)));
                let snapped = window.cover_bounds(bounds);
                assert!(
                    snapped.origin.x.0 <= 10.3 * scale_factor,
                    "left edge not covered at {scale_factor}"
                );
                assert!(
                    snapped.origin.y.0 <= 20.7 * scale_factor,
                    "top edge not covered at {scale_factor}"
                );
                assert!(
                    snapped.origin.x.0 + snapped.size.width.0 >= 15.4 * scale_factor,
                    "right edge not covered at {scale_factor}"
                );
                assert!(
                    snapped.origin.y.0 + snapped.size.height.0 >= 24.6 * scale_factor,
                    "bottom edge not covered at {scale_factor}"
                );
            })
            .expect("window exists");
    }
}

fn reconstructed_coordinate(
    coordinate: super::QuantizedGlyphCoordinate,
    subpixel_variants: u8,
) -> f32 {
    coordinate.integer as f32 + f32::from(coordinate.variant) / f32::from(subpixel_variants)
}

#[test]
fn glyph_coordinate_quantization_uses_euclidean_subpixel_ticks() {
    for tick in -8..=8 {
        let device_coordinate = tick as f32 / f32::from(crate::SUBPIXEL_VARIANTS_X);
        let quantized =
            super::quantize_glyph_coordinate(device_coordinate, crate::SUBPIXEL_VARIANTS_X);
        assert_eq!(
            reconstructed_coordinate(quantized, crate::SUBPIXEL_VARIANTS_X),
            device_coordinate
        );
        assert!(quantized.variant < crate::SUBPIXEL_VARIANTS_X);
    }

    assert_eq!(
        super::quantize_glyph_coordinate(-0.25, crate::SUBPIXEL_VARIANTS_X),
        super::QuantizedGlyphCoordinate {
            integer: -1,
            variant: 3,
        }
    );
    assert_eq!(
        super::quantize_glyph_coordinate(0.75, crate::SUBPIXEL_VARIANTS_X),
        super::QuantizedGlyphCoordinate {
            integer: 0,
            variant: 3,
        }
    );
}

#[test]
fn glyph_coordinate_quantization_preserves_ties_scale_and_integer_alignment() {
    for (device_coordinate, expected) in [
        (
            -0.1251,
            super::QuantizedGlyphCoordinate {
                integer: -1,
                variant: 3,
            },
        ),
        (
            -0.125,
            super::QuantizedGlyphCoordinate {
                integer: 0,
                variant: 0,
            },
        ),
        (
            -0.1249,
            super::QuantizedGlyphCoordinate {
                integer: 0,
                variant: 0,
            },
        ),
        (
            0.1249,
            super::QuantizedGlyphCoordinate {
                integer: 0,
                variant: 0,
            },
        ),
        (
            0.125,
            super::QuantizedGlyphCoordinate {
                integer: 0,
                variant: 0,
            },
        ),
        (
            0.1251,
            super::QuantizedGlyphCoordinate {
                integer: 0,
                variant: 1,
            },
        ),
    ] {
        assert_eq!(
            super::quantize_glyph_coordinate(device_coordinate, crate::SUBPIXEL_VARIANTS_X,),
            expected
        );
    }

    for integer in -16..=16 {
        assert_eq!(
            super::quantize_glyph_coordinate(integer as f32, crate::SUBPIXEL_VARIANTS_X),
            super::QuantizedGlyphCoordinate {
                integer,
                variant: 0,
            }
        );
        assert_eq!(
            super::quantize_glyph_coordinate(integer as f32, crate::SUBPIXEL_VARIANTS_Y),
            super::QuantizedGlyphCoordinate {
                integer,
                variant: 0,
            }
        );
    }

    for scale_factor in [1.0, 1.25, 2.0] {
        for logical_coordinate in [-2.0, -0.2, -0.125, 0.0, 0.125, 0.2, 2.0] {
            let device_coordinate = logical_coordinate * scale_factor;
            let quantized =
                super::quantize_glyph_coordinate(device_coordinate, crate::SUBPIXEL_VARIANTS_X);
            let expected = crate::util::round_half_toward_zero(
                device_coordinate * f32::from(crate::SUBPIXEL_VARIANTS_X),
            ) / f32::from(crate::SUBPIXEL_VARIANTS_X);
            assert_eq!(
                reconstructed_coordinate(quantized, crate::SUBPIXEL_VARIANTS_X),
                expected
            );
        }
    }
}

impl Render for EmptyView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[cfg(feature = "accessibility")]
struct AccessibilityView {
    action_count: Rc<Cell<usize>>,
}

#[cfg(feature = "accessibility")]
impl Render for AccessibilityView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let action_count = self.action_count.clone();
        div()
            .id("accessibility-group")
            .role(accesskit::Role::Group)
            .child(
                div()
                    .id("accessibility-button")
                    .role(accesskit::Role::Button)
                    .aria_label("Activate")
                    .aria_description("Runs the configured action")
                    .aria_disabled(true)
                    .aria_selected(true)
                    .aria_expanded(false)
                    .aria_toggled(accesskit::Toggled::True)
                    .aria_value("ready")
                    .on_a11y_action(accesskit::Action::Click, move |_, _, _| {
                        action_count.set(action_count.get() + 1);
                    }),
            )
    }
}

#[cfg(feature = "accessibility")]
struct DuplicateAccessibilityIdsView;

#[cfg(feature = "accessibility")]
impl Render for DuplicateAccessibilityIdsView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .child(
                div()
                    .id("duplicate-accessibility-id")
                    .role(accesskit::Role::Group)
                    .aria_label("First group")
                    .child(
                        div()
                            .id("first-child")
                            .role(accesskit::Role::Button)
                            .aria_label("First child"),
                    ),
            )
            .child(
                div()
                    .id("duplicate-accessibility-id")
                    .role(accesskit::Role::Group)
                    .aria_label("Duplicate group")
                    .child(
                        div()
                            .id("suppressed-child")
                            .role(accesskit::Role::Button)
                            .aria_label("Suppressed child"),
                    ),
            )
            .child(
                div()
                    .id("sibling")
                    .role(accesskit::Role::Button)
                    .aria_label("Sibling"),
            )
    }
}

#[cfg(feature = "accessibility")]
struct RemovableAccessibilityView {
    action_count: Rc<Cell<usize>>,
    show_button: bool,
}

#[cfg(feature = "accessibility")]
impl Render for RemovableAccessibilityView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().when(self.show_button, |this| {
            let action_count = self.action_count.clone();
            this.child(
                div()
                    .id("removable-accessibility-button")
                    .role(accesskit::Role::Button)
                    .aria_label("Removable action")
                    .on_a11y_action(accesskit::Action::Click, move |_, _, _| {
                        action_count.set(action_count.get() + 1);
                    }),
            )
        })
    }
}

#[cfg(feature = "frame-diagnostics")]
struct DiagnosticsPanel;

#[cfg(feature = "frame-diagnostics")]
struct AtlasCachedPanel {
    image: Arc<RenderImage>,
    render_count: Rc<Cell<usize>>,
}

#[cfg(feature = "frame-diagnostics")]
struct AtlasCachedRoot {
    panel: Entity<AtlasCachedPanel>,
}

#[cfg(feature = "frame-diagnostics")]
struct DropImageDuringPaintView {
    image: Arc<RenderImage>,
    render_count: Rc<Cell<usize>>,
    drop_on_paint: Rc<Cell<bool>>,
}

#[cfg(feature = "frame-diagnostics")]
impl Render for DiagnosticsPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("cached panel")
    }
}

#[cfg(feature = "frame-diagnostics")]
impl Render for AtlasCachedPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.render_count.set(self.render_count.get() + 1);
        let image = self.image.clone();
        canvas(
            |bounds, _, _| bounds,
            move |bounds, image_bounds, window, _| {
                window
                    .paint_image(bounds, image_bounds, Default::default(), image, 0, false)
                    .expect("test image should paint");
            },
        )
        .size_full()
    }
}

#[cfg(feature = "frame-diagnostics")]
impl Render for AtlasCachedRoot {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(AnyView::from(self.panel.clone()).cached(StyleRefinement::default()))
    }
}

#[cfg(feature = "frame-diagnostics")]
impl Render for DropImageDuringPaintView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.render_count.set(self.render_count.get() + 1);
        let image = self.image.clone();
        let drop_on_paint = self.drop_on_paint.clone();
        canvas(
            |bounds, _, _| bounds,
            move |bounds, image_bounds, window, _| {
                window
                    .paint_image(
                        bounds,
                        image_bounds,
                        Default::default(),
                        image.clone(),
                        0,
                        false,
                    )
                    .expect("test image should paint");
                if drop_on_paint.replace(false) {
                    window
                        .drop_image(image)
                        .expect("image removal should queue during paint");
                }
            },
        )
        .size_full()
    }
}

#[cfg(feature = "frame-diagnostics")]
struct DiagnosticsInputView {
    focus: FocusHandle,
    panel: Entity<DiagnosticsPanel>,
}

#[cfg(feature = "frame-diagnostics")]
impl Render for DiagnosticsInputView {
    fn render(&mut self, _: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(|_, window, _| window.refresh())
            .child(AnyView::from(self.panel.clone()).cached(StyleRefinement::default()))
            .into_any_element()
    }
}

#[cfg(feature = "frame-diagnostics")]
struct RefreshingTextInput;

#[cfg(feature = "frame-diagnostics")]
impl InputHandler for RefreshingTextInput {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut App,
    ) -> Option<UTF16Selection> {
        None
    }

    fn marked_text_range(&mut self, _: &mut Window, _: &mut App) -> Option<Range<usize>> {
        None
    }

    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<String> {
        None
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        window: &mut Window,
        _: &mut App,
    ) {
        window.refresh();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        _: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        _: &mut App,
    ) {
        window.refresh();
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut App) {}

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<Bounds<Pixels>> {
        None
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<usize> {
        None
    }
}

#[test]
fn frame_throttle_tracks_display_refreshes() {
    let start = super::Instant::now();
    for (elapsed, interval) in [
        (
            std::time::Duration::from_micros(16_666),
            std::time::Duration::from_micros(16_667),
        ),
        (
            std::time::Duration::from_micros(33_332),
            std::time::Duration::from_micros(33_333),
        ),
    ] {
        let mut pacer = super::FramePacer::default();
        assert!(!pacer.should_defer(start, Some(interval)));
        assert!(pacer.should_defer(start + elapsed / 2, Some(interval)));
        assert!(!pacer.should_defer(start + elapsed, Some(interval)));
    }
}

#[test]
fn frame_throttle_preserves_cadence_without_catching_up_after_stalls() {
    let start = super::Instant::now();
    let interval = std::time::Duration::from_micros(33_333);
    let mut pacer = super::FramePacer::default();
    assert!(!pacer.should_defer(start, Some(interval)));
    let delayed_frame = start + interval + std::time::Duration::from_millis(5);
    assert!(!pacer.should_defer(delayed_frame, Some(interval)));
    assert!(pacer.should_defer(start + interval + interval / 2, Some(interval)));
    assert!(!pacer.should_defer(start + interval * 2, Some(interval)));

    // Even a stall just short of another full interval must not cause a burst.
    let after_stall =
        start + interval * 3 + interval.saturating_sub(std::time::Duration::from_millis(1));
    assert!(!pacer.should_defer(after_stall, Some(interval)));
    assert!(pacer.should_defer(after_stall + interval / 2, Some(interval)));
    assert!(!pacer.should_defer(after_stall + interval, Some(interval)));
    // Mandatory presentation bypasses the limit and establishes a fresh cadence.
    let mandatory_frame = after_stall + interval + std::time::Duration::from_millis(2);
    assert!(!pacer.should_defer(mandatory_frame, None));
    assert!(pacer.should_defer(mandatory_frame + interval / 2, Some(interval)));
}

#[test]
fn power_modes_preserve_frame_limits() {
    let options = crate::WindowOptions::default();
    for (power_mode, active_interval, thermal_interval) in [
        (
            crate::PowerMode::LowPower,
            Some(std::time::Duration::from_micros(33_333)),
            std::time::Duration::from_micros(33_333),
        ),
        (
            crate::PowerMode::Unknown,
            None,
            std::time::Duration::from_micros(16_667),
        ),
        (
            crate::PowerMode::Balanced,
            None,
            std::time::Duration::from_micros(16_667),
        ),
        (
            crate::PowerMode::HighPower,
            None,
            std::time::Duration::from_micros(16_667),
        ),
    ] {
        assert_eq!(
            super::minimum_frame_interval(
                true,
                false,
                options.inactive_frame_interval,
                options.low_power_frame_interval,
                options.thermal_frame_interval,
                crate::ThermalState::Nominal,
                power_mode,
            ),
            active_interval,
        );
        assert_eq!(
            super::minimum_frame_interval(
                true,
                false,
                options.inactive_frame_interval,
                options.low_power_frame_interval,
                options.thermal_frame_interval,
                crate::ThermalState::Serious,
                power_mode,
            ),
            Some(thermal_interval),
        );
    }
}

#[test]
fn frame_limits_combine_enabled_intervals() {
    let short = Some(std::time::Duration::from_millis(10));
    let long = Some(std::time::Duration::from_millis(100));
    for (inactive, low_power, thermal, expected) in [
        (long, short, short, long),
        (short, long, short, long),
        (short, short, long, long),
        (long, None, None, long),
        (None, long, None, long),
        (None, None, long, long),
        (None, None, None, None),
    ] {
        assert_eq!(
            super::minimum_frame_interval(
                true,
                true,
                inactive,
                low_power,
                thermal,
                crate::ThermalState::Critical,
                crate::PowerMode::LowPower,
            ),
            expected,
        );
    }
    assert_eq!(
        super::minimum_frame_interval(
            false,
            true,
            long,
            long,
            long,
            crate::ThermalState::Critical,
            crate::PowerMode::LowPower,
        ),
        None,
    );
}

#[gpui::test]
fn test_window_opened_from_bounds_observer_uses_new_bounds(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    use crate::{Empty, Subscription};

    struct BoundsObserver {
        _subscription: Subscription,
    }

    impl Render for BoundsObserver {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }

    let opened_window = Rc::new(Cell::new(None));
    let window = cx.add_window({
        let opened_window = opened_window.clone();
        move |window, cx| BoundsObserver {
            _subscription: cx.observe_window_bounds(window, move |_, _, cx| {
                let handle = cx
                    .open_window(WindowOptions::default(), |_, cx| cx.new(|_| EmptyView))
                    .unwrap();
                opened_window.set(Some(AnyWindowHandle::from(handle)));
            }),
        }
    });
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();

    let new_size = size(px(400.), px(300.));
    cx.simulate_window_resize(window.into(), new_size);

    let opened_window = opened_window
        .take()
        .expect("bounds observer should have opened a window");
    let opened_size = opened_window
        .update(cx, |_, window, _| window.bounds().size)
        .unwrap();
    assert_eq!(opened_size, new_size);
}

#[test]
fn test_scale_factor_change_preserves_bounds_and_survives_resize() {
    let mut cx = TestAppContext::single();
    let window = cx.add_window(|_, _| EmptyView);
    let handle: AnyWindowHandle = window.into();
    let window_state = |cx: &mut TestAppContext| {
        cx.update_window(handle, |_, window, _| {
            (
                window.scale_factor(),
                window.bounds(),
                window.viewport_size(),
            )
        })
        .unwrap()
    };

    let (scale_factor, mut expected_bounds, _) = window_state(&mut cx);
    assert_eq!(scale_factor, 2.0);

    for (scale_factor, resized_size) in [
        (1.0, size(px(800.), px(600.))),
        (1.25, size(px(640.), px(480.))),
        (2.0, size(px(1024.), px(768.))),
    ] {
        cx.simulate_window_scale_factor_change(handle, scale_factor);
        assert_eq!(
            window_state(&mut cx),
            (scale_factor, expected_bounds, expected_bounds.size)
        );

        cx.simulate_window_resize(handle, resized_size);
        expected_bounds.size = resized_size;
        assert_eq!(
            window_state(&mut cx),
            (scale_factor, expected_bounds, resized_size)
        );
    }
}

#[gpui::test]
fn test_native_close_defers_app_access(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let platform_window = cx.test_window(window.into());
    let app = cx.app.borrow_mut();
    platform_window.simulate_close();
    assert!(app.windows.contains_key(window.window_id()));
    drop(app);
    cx.run_until_parked();
    assert!(!cx.app.borrow().windows.contains_key(window.window_id()));
}

#[gpui::test]
fn test_frame_waker_fires_on_frame_demand(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let test_window = cx.test_window(window.into());

    // This test exercises idle wakeups, not the inactive-window frame limit.
    test_window.simulate_active_status_change(true);

    assert!(
        test_window.frame_wake_count() >= 1,
        "opening a window must wake the frame source for the initial frame"
    );

    test_window.simulate_frame_request(RequestFrameOptions::default());

    let baseline = test_window.frame_wake_count();
    test_window.simulate_frame_request(RequestFrameOptions::default());
    window.update(cx, |_, _, _| {}).unwrap();
    assert_eq!(
        test_window.frame_wake_count(),
        baseline,
        "clean frames and non-notifying updates must not wake the frame source"
    );

    window.update(cx, |_, _, cx| cx.notify()).unwrap();
    assert!(
        test_window.frame_wake_count() > baseline,
        "notifying a view in an idle window must wake the frame source"
    );

    test_window.simulate_frame_request(RequestFrameOptions::default());
    let baseline = test_window.frame_wake_count();
    test_window.simulate_frame_request(RequestFrameOptions::default());
    assert_eq!(
        test_window.frame_wake_count(),
        baseline,
        "serving demand must return the window to idle"
    );

    window
        .update(cx, |_, window, _| window.on_next_frame(|_, _| {}))
        .unwrap();
    assert!(
        test_window.frame_wake_count() > baseline,
        "scheduling a next-frame callback in an idle window must wake the frame source"
    );
}

#[gpui::test]
fn test_platform_capability_matrix(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    window
        .update(cx, |_, window, _| {
            let capabilities = window.platform_capabilities();
            assert!(capabilities.text_input);
            assert!(!capabilities.ime_candidate_position);
            assert!(capabilities.frame_callbacks);
            assert!(capabilities.native_prompt);
            assert_eq!(capabilities.accessibility, cfg!(feature = "accessibility"));
            assert_eq!(
                capabilities.clipboard,
                crate::ClipboardCapabilities::READ_WRITE
            );
            assert!(window.window_controls().fullscreen);
            assert!(window.window_controls().move_window);
            assert!(!window.window_controls().resize_window);
            assert!(!window.window_controls().maximize);
            assert!(!window.window_controls().minimize);
            assert!(!window.window_controls().window_menu);
            assert_eq!(
                capabilities.window_services,
                crate::WindowServiceCapabilities {
                    document_metadata: true,
                    ..Default::default()
                }
            );
        })
        .expect("test window should remain open");
}

#[gpui::test]
fn test_throttled_forced_render_is_not_lost(cx: &mut TestAppContext) {
    let render_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let render_count = render_count.clone();
        move |_, _| CountingView { render_count }
    });
    let test_window = cx.test_window(window.into());

    // Serve a frame so the inactive-window throttle has a reference time.
    test_window.simulate_frame_request(RequestFrameOptions::default());
    assert_eq!(render_count.get(), 1);

    // Test windows report themselves inactive, so a forced render arriving
    // inside the configured inactive interval is deferred instead of drawn.
    test_window.simulate_frame_request(RequestFrameOptions {
        require_presentation: false,
        force_render: true,
    });
    assert_eq!(
        render_count.get(),
        1,
        "a throttled forced render must not draw before the interval elapses"
    );

    // Wait out the interval, then send an ordinary request. It carries no
    // force flag of its own, so only the deferred forced render can make it draw.
    std::thread::sleep(std::time::Duration::from_millis(50));
    test_window.simulate_frame_request(RequestFrameOptions::default());
    assert_eq!(
        render_count.get(),
        2,
        "the deferred forced render must be served on the next frame"
    );
}

#[gpui::test]
fn test_pending_next_frame_callbacks_are_not_stranded(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let test_window = cx.test_window(window.into());
    test_window.simulate_frame_request(RequestFrameOptions::default());

    let callback_ran = Rc::new(Cell::new(false));
    window
        .update(cx, {
            let callback_ran = callback_ran.clone();
            move |_, window, _| {
                window.on_next_frame(move |_, _| callback_ran.set(true));
            }
        })
        .unwrap();

    let baseline = test_window.frame_wake_count();
    test_window.simulate_frame_request(RequestFrameOptions::default());
    assert!(
        test_window.frame_wake_count() > baseline || callback_ran.get(),
        "a frame request with pending next-frame callbacks must either run them or re-arm the frame source"
    );
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn printable_text_input_is_linked_to_presented_frame(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let handle: AnyWindowHandle = window.into();
    cx.update_window(handle, |_, window, cx| {
        window.draw_and_present_for_test(cx);
        let input = TextInputClient::new(window.to_async(cx), Box::new(RefreshingTextInput));
        window.platform_window.set_input_handler(input);
    })
    .expect("diagnostics window should remain open");

    let mut collector = cx
        .update_window(handle, |_, window, _| {
            FrameTimingCollector::for_window(window)
        })
        .expect("diagnostics window should remain open");
    cx.dispatch_keystroke(handle, Keystroke::parse("a").expect("valid keystroke"));
    cx.update_window(handle, |_, window, _| window.present_for_test())
        .expect("diagnostics window should remain open");

    assert!(collector.snapshot().events.iter().any(|event| matches!(
        event,
        FrameEvent::Presented(timing)
            if timing.input == Some(FrameInputProvenance::Keyboard)
                && timing.input_to_present.is_some()
    )));
}

#[gpui::test]
fn built_frame_projects_only_completed_read_only_state(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let handle: AnyWindowHandle = window.into();

    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear();

        let expected_scene = &window.interaction.rendered_frame.scene;
        let expected_atlas_epoch = window.interaction.rendered_frame.atlas_epoch;
        let expected_hitbox_count = window.interaction.rendered_frame.hitboxes.len();
        let expected_dispatch_node_count = window.interaction.rendered_frame.dispatch_tree.len();
        let expected_mouse_hitbox_count = window.interaction.mouse_hit_test.ids.len();
        let expected_captured_hitbox = window.interaction.captured_hitbox;
        let expected_focus = window.interaction.focus;
        let expected_window_active = window.interaction.rendered_frame.window_active;
        let expected_handler_count = window.text_input.rendered_handlers.len();
        let expected_active_handler = window
            .text_input
            .rendered_handlers
            .iter()
            .rposition(Option::is_some);

        let built_frame = window.interaction.built_frame(&window.text_input);
        assert!(std::ptr::eq(built_frame.scene, expected_scene));
        assert_eq!(built_frame.atlas_epoch, expected_atlas_epoch);
        assert_eq!(
            built_frame.interaction.hitboxes.len(),
            expected_hitbox_count
        );
        assert_eq!(
            built_frame.interaction.dispatch_tree.len(),
            expected_dispatch_node_count
        );
        assert_eq!(
            built_frame.interaction.mouse_hit_test.ids.len(),
            expected_mouse_hitbox_count
        );
        assert_eq!(
            built_frame.interaction.captured_hitbox,
            expected_captured_hitbox
        );
        assert_eq!(built_frame.interaction.focus, expected_focus);
        assert_eq!(
            built_frame.interaction.window_active,
            expected_window_active
        );
        assert_eq!(
            built_frame.text_input.handler_slot_count,
            expected_handler_count
        );
        assert_eq!(
            built_frame.text_input.active_handler_index,
            expected_active_handler
        );
    })
    .expect("built-frame window should remain open");
}

#[cfg(feature = "accessibility")]
#[gpui::test]
fn built_frame_carries_accessibility_update(cx: &mut TestAppContext) {
    let action_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let action_count = action_count.clone();
        move |_, _| AccessibilityView { action_count }
    });
    let handle: AnyWindowHandle = window.into();
    cx.update_window(handle, |_, window, cx| {
        window.refresh();
        window.draw(cx).clear();
        assert_eq!(
            window
                .interaction
                .rendered_frame
                .accessibility_builder
                .node_count(),
            3
        );
        let built_frame = window.interaction.built_frame(&window.text_input);
        let snapshot = built_frame
            .accessibility
            .semantic_snapshot()
            .expect("built frame should contain a semantic snapshot");
        let (group_id, group) = snapshot
            .update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == accesskit::Role::Group)
            .expect("semantic group should be present");
        let (button_id, button) = snapshot
            .update
            .nodes
            .iter()
            .find(|(_, node)| node.role() == accesskit::Role::Button)
            .expect("semantic button should be present");
        assert_eq!(group.children(), &[*button_id]);
        assert_eq!(button.label(), Some("Activate"));
        assert_eq!(button.description(), Some("Runs the configured action"));
        assert!(button.is_disabled());
        assert_eq!(button.is_selected(), Some(true));
        assert_eq!(button.is_expanded(), Some(false));
        assert_eq!(button.toggled(), Some(accesskit::Toggled::True));
        assert_eq!(button.value(), Some("ready"));
        assert!(button.supports_action(accesskit::Action::Click));
        assert!(snapshot.update.nodes[0].1.children().contains(group_id));
        let button_id = *button_id;

        assert!(window.dispatch_accessibility_action(
            button_id,
            accesskit::Action::Click,
            None,
            cx,
        ));
        assert_eq!(action_count.get(), 1);
        assert!(!window.dispatch_accessibility_action(
            button_id,
            accesskit::Action::Focus,
            None,
            cx,
        ));
        assert_eq!(action_count.get(), 1);

        window.draw(cx).clear();
        let cached_frame = window.interaction.built_frame(&window.text_input);
        let cached_snapshot = cached_frame
            .accessibility
            .semantic_snapshot()
            .expect("accessibility frames should rebuild complete semantic trees");
        assert_eq!(cached_snapshot.update.nodes.len(), 3);
    })
    .expect("accessibility window should remain open");
}

#[cfg(feature = "accessibility")]
#[gpui::test]
fn duplicate_semantic_element_ids_do_not_attach_descendants_to_prior_siblings(
    cx: &mut TestAppContext,
) {
    let window = cx.add_window(|_, _| DuplicateAccessibilityIdsView);
    let handle: AnyWindowHandle = window.into();
    let snapshot = cx
        .update_window(handle, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear();
            window
                .accessibility_snapshot_for_test()
                .expect("completed frame should contain a semantic snapshot")
        })
        .expect("semantic test window should remain open");

    let mut labels = snapshot
        .update
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .collect::<Vec<_>>();
    labels.sort_unstable();
    assert_eq!(labels, ["First child", "First group", "Sibling"]);

    let (first_group_id, first_group) = snapshot
        .update
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("First group"))
        .expect("first group should be present");
    let (first_child_id, _) = snapshot
        .update
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("First child"))
        .expect("first child should be present");
    let (sibling_id, _) = snapshot
        .update
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("Sibling"))
        .expect("sibling should be present");
    let root = snapshot
        .update
        .nodes
        .iter()
        .find(|(node_id, _)| *node_id == crate::ROOT_NODE_ID)
        .expect("root should be present");

    assert_eq!(first_group.children(), &[*first_child_id]);
    assert_eq!(root.1.children(), &[*first_group_id, *sibling_id]);
}

#[cfg(feature = "accessibility")]
#[gpui::test]
fn removed_semantic_nodes_drop_stale_actions(cx: &mut TestAppContext) {
    let action_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let action_count = action_count.clone();
        move |_, _| RemovableAccessibilityView {
            action_count,
            show_button: true,
        }
    });
    let handle: AnyWindowHandle = window.into();
    let button_id = cx
        .update_window(handle, |_, window, cx| {
            window.refresh();
            window.draw(cx).clear();
            window
                .accessibility_snapshot_for_test()
                .expect("completed frame should contain a semantic snapshot")
                .update
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some("Removable action"))
                .map(|(node_id, _)| *node_id)
                .expect("removable semantic button should be present")
        })
        .expect("semantic test window should remain open");

    window
        .update(cx, |view, _, cx| {
            view.show_button = false;
            cx.notify();
        })
        .expect("semantic test window should remain open");
    cx.update_window(handle, |_, window, cx| {
        window.draw(cx).clear();
        let snapshot = window
            .accessibility_snapshot_for_test()
            .expect("completed frame should contain a semantic snapshot");
        assert!(
            snapshot
                .update
                .nodes
                .iter()
                .all(|(_, node)| node.label() != Some("Removable action"))
        );
        assert!(!window.dispatch_accessibility_action(
            button_id,
            accesskit::Action::Click,
            None,
            cx,
        ));
    })
    .expect("semantic test window should remain open");
    assert_eq!(action_count.get(), 0);
}

#[cfg(feature = "accessibility")]
#[gpui::test]
fn platform_accessibility_callbacks_route_one_action(cx: &mut TestAppContext) {
    let action_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let action_count = action_count.clone();
        move |_, _| AccessibilityView { action_count }
    });
    let handle: AnyWindowHandle = window.into();
    let test_window = cx.test_window(handle);

    let initial_tree = test_window
        .simulate_accessibility_activation()
        .expect("test adapter should provide an initial tree");
    assert_eq!(initial_tree.nodes.len(), 1);
    cx.run_until_parked();
    test_window.simulate_frame_request(RequestFrameOptions::default());

    let update = test_window
        .accessibility_update()
        .and_then(AccessibilityUpdate::into_semantic_snapshot)
        .expect("completed frame should reach the platform bridge");
    let button_id = update
        .update
        .nodes
        .iter()
        .find_map(|(node_id, node)| (node.role() == accesskit::Role::Button).then_some(*node_id))
        .expect("semantic button should be present");

    test_window.simulate_accessibility_action(accesskit::ActionRequest {
        action: accesskit::Action::Click,
        target_tree: accesskit::TreeId::ROOT,
        target_node: button_id,
        data: None,
    });
    cx.run_until_parked();
    assert_eq!(action_count.get(), 1);
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn test_frame_diagnostics_follow_build_through_present(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let handle: AnyWindowHandle = window.into();
    let window_id = handle.window_id();
    let test_window = cx.test_window(handle);
    let mut collector = cx
        .update_window(handle, |_, window, _| {
            FrameTimingCollector::for_window(window)
        })
        .expect("diagnostics window should remain open");

    test_window.simulate_presented_frame_request();
    let initial = collector.snapshot();
    assert_eq!(initial.dropped_events, 0);
    let completed_build_id = cx
        .update_window(handle, |_, window, _| {
            window
                .interaction
                .built_frame(&window.text_input)
                .diagnostics
                .build_id
        })
        .expect("diagnostics window should remain open")
        .expect("completed frame should carry a build ID");
    let initial_build_id = initial
        .events
        .iter()
        .find_map(|event| match event {
            FrameEvent::Presented(timing)
                if timing.window_id == window_id
                    && timing.build_id.as_u64() == completed_build_id =>
            {
                Some(timing.build_id)
            }
            _ => None,
        })
        .expect("initial frame should be presented");
    assert!(initial.events.iter().any(|event| matches!(
        event,
        FrameEvent::Invalidated(invalidation)
            if invalidation.window_id == window_id
                && invalidation.reason.earliest_phase() == FrameInvalidationPhase::Layout
    )));
    assert!(initial.events.iter().any(|event| matches!(
        event,
        FrameEvent::Invalidated(invalidation)
            if invalidation.window_id == window_id
                && invalidation.build_id == initial_build_id
    )));
    assert!(initial.events.iter().any(|event| matches!(
        event,
        FrameEvent::DrawStarted { build_id, window_id: event_window_id, .. }
            if *event_window_id == window_id && *build_id == initial_build_id
    )));
    assert!(initial.events.iter().any(|event| matches!(
        event,
        FrameEvent::DrawFinished(timing)
            if timing.window_id == window_id && timing.build_id == initial_build_id
    )));
    for phase in [
        FramePhase::RequestLayout,
        FramePhase::Prepaint,
        FramePhase::Paint,
    ] {
        assert!(initial.events.iter().any(|event| matches!(
            event,
            FrameEvent::Phase(timing)
                if timing.window_id == window_id
                    && timing.build_id == initial_build_id
                    && timing.phase == phase
        )));
    }

    cx.update_window(handle, |_, window, _| {
        window.refresh();
        window.refresh();
    })
    .expect("window should remain open");
    test_window.simulate_presented_frame_request();
    let coalesced = collector.snapshot();
    assert!(coalesced.events.iter().any(|event| matches!(
        event,
        FrameEvent::Invalidated(invalidation)
            if invalidation.window_id == window_id && invalidation.coalesced
    )));
    assert!(coalesced.events.iter().any(|event| matches!(
        event,
        FrameEvent::Invalidated(invalidation)
            if matches!(
                invalidation.reason,
                FrameDirtyReason::WindowRefresh {
                    earliest_phase: FrameInvalidationPhase::Layout
                }
            )
    )));

    cx.update_window(handle, |_, window, cx| {
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse("a").expect("valid keystroke"),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
    })
    .expect("window should remain open");
    test_window.simulate_presented_frame_request();
    let input = collector.snapshot();
    assert!(input.events.iter().any(|event| matches!(
        event,
        FrameEvent::Invalidated(invalidation)
            if invalidation.window_id == window_id
                && invalidation.input == Some(FrameInputProvenance::Keyboard)
    )));
    assert!(input.events.iter().any(|event| matches!(
        event,
        FrameEvent::Presented(timing)
            if timing.window_id == window_id
                && timing.input == Some(FrameInputProvenance::Keyboard)
                && timing.input_to_present.is_some()
    )));
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn atlas_epoch_change_bypasses_cached_paint_replay(cx: &mut TestAppContext) {
    let frame = image::Frame::new(image::ImageBuffer::from_pixel(
        1,
        1,
        image::Rgba([0, 0, 255, 255]),
    ));
    let image = Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(frame, 1)));
    let render_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let image = image.clone();
        let render_count = render_count.clone();
        move |_, cx| {
            let panel = cx.new(|_| AtlasCachedPanel {
                image,
                render_count,
            });
            AtlasCachedRoot { panel }
        }
    });
    let handle: AnyWindowHandle = window.into();
    cx.update_window(handle, |_, window, cx| {
        window.draw_and_present_for_test(cx);
    })
    .expect("atlas cache window should remain open");
    assert_eq!(render_count.get(), 1);
    let test_window = cx.test_window(handle);

    let mut collector = cx
        .update_window(handle, |_, window, _| {
            FrameTimingCollector::for_window(window)
        })
        .expect("atlas cache window should remain open");
    collector.snapshot();

    window
        .update(cx, |_, _, cx| cx.notify())
        .expect("atlas cache root should remain alive");
    test_window.simulate_frame_request(RequestFrameOptions::default());
    assert_eq!(render_count.get(), 1);
    assert!(collector.snapshot().events.iter().any(|event| matches!(
        event,
        FrameEvent::Phase(timing) if timing.phase == FramePhase::PaintCacheReplay
    )));

    cx.update_window(handle, move |_, window, _| window.drop_image(image))
        .expect("atlas cache window should remain open")
        .expect("image removal should succeed");
    collector.snapshot();
    test_window.simulate_frame_request(RequestFrameOptions::default());
    cx.update_window(handle, |_, window, _| {
        assert_eq!(
            window.interaction.rendered_frame.atlas_epoch,
            window.sprite_atlas.current_epoch()
        );
    })
    .expect("atlas cache window should remain open");

    assert_eq!(render_count.get(), 2);
    let final_snapshot = collector.snapshot();
    assert!(!final_snapshot.events.iter().any(|event| matches!(
        event,
        FrameEvent::Phase(timing) if timing.phase == FramePhase::PaintCacheReplay
    )));
    cx.update_window(handle, |_, window, _| {
        let epoch = window.interaction.rendered_frame.atlas_epoch;
        window.present_for_test();
        assert_eq!(window.interaction.rendered_frame.atlas_epoch, epoch);
    })
    .expect("atlas cache window should remain open");
    assert_eq!(render_count.get(), 2);
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn dropping_an_image_refreshes_each_window_at_its_own_epoch(cx: &mut TestAppContext) {
    let frame = image::Frame::new(image::ImageBuffer::from_pixel(
        1,
        1,
        image::Rgba([0, 255, 0, 255]),
    ));
    let image = Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(frame, 1)));
    let first_render_count = Rc::new(Cell::new(0));
    let second_render_count = Rc::new(Cell::new(0));

    let first_window = cx.add_window({
        let image = image.clone();
        let render_count = first_render_count.clone();
        move |_, cx| {
            let panel = cx.new(|_| AtlasCachedPanel {
                image,
                render_count,
            });
            AtlasCachedRoot { panel }
        }
    });
    let second_window = cx.add_window({
        let image = image.clone();
        let render_count = second_render_count.clone();
        move |_, cx| {
            let panel = cx.new(|_| AtlasCachedPanel {
                image,
                render_count,
            });
            AtlasCachedRoot { panel }
        }
    });
    let first_handle: AnyWindowHandle = first_window.into();
    let second_handle: AnyWindowHandle = second_window.into();
    for handle in [first_handle, second_handle] {
        cx.update_window(handle, |_, window, cx| {
            window.draw_and_present_for_test(cx);
        })
        .expect("atlas cache window should remain open");
    }
    assert_eq!(first_render_count.get(), 1);
    assert_eq!(second_render_count.get(), 1);
    for handle in [first_handle, second_handle] {
        cx.update_window(handle, |_, window, _| {
            let key = crate::RenderImageParams {
                image_id: image.id,
                frame_index: 0,
            };
            window
                .sprite_atlas
                .get_or_insert_with(key.into(), &mut || {
                    Ok(Some((
                        crate::size(crate::DevicePixels(1), crate::DevicePixels(1)),
                        std::borrow::Cow::Borrowed(&[0, 255, 0, 255]),
                    )))
                })
                .expect("test image should enter each atlas")
                .expect("test image builder should return a tile");
            assert_eq!(window.sprite_atlas.snapshot().entry_count, 1);
        })
        .expect("atlas cache window should remain open");
    }

    let first_test_window = cx.test_window(first_handle);
    let second_test_window = cx.test_window(second_handle);
    let first_wake_count = first_test_window.frame_wake_count();
    let second_wake_count = second_test_window.frame_wake_count();
    cx.update(|cx| cx.drop_image(image, None));
    assert!(first_test_window.frame_wake_count() > first_wake_count);
    assert!(second_test_window.frame_wake_count() > second_wake_count);

    first_test_window.simulate_frame_request(RequestFrameOptions::default());
    second_test_window.simulate_frame_request(RequestFrameOptions::default());
    assert_eq!(first_render_count.get(), 2);
    assert_eq!(second_render_count.get(), 2);
    for handle in [first_handle, second_handle] {
        cx.update_window(handle, |_, window, _| {
            assert_ne!(
                window.interaction.rendered_frame.atlas_epoch,
                crate::AtlasEpoch::default()
            );
            assert_eq!(
                window.interaction.rendered_frame.atlas_epoch,
                window.sprite_atlas.current_epoch()
            );
        })
        .expect("atlas cache window should remain open");
    }
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn image_removal_during_paint_schedules_the_retirement_frame(cx: &mut TestAppContext) {
    let frame = image::Frame::new(image::ImageBuffer::from_pixel(
        1,
        1,
        image::Rgba([255, 0, 0, 255]),
    ));
    let image = Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(frame, 1)));
    let render_count = Rc::new(Cell::new(0));
    let drop_on_paint = Rc::new(Cell::new(true));
    let window = cx.add_window({
        let render_count = render_count.clone();
        let drop_on_paint = drop_on_paint.clone();
        move |_, _| DropImageDuringPaintView {
            image,
            render_count,
            drop_on_paint,
        }
    });
    let handle: AnyWindowHandle = window.into();
    cx.update_window(handle, |_, window, cx| {
        window.draw_and_present_for_test(cx);
    })
    .expect("atlas retirement window should remain open");
    assert!(!drop_on_paint.get());
    assert!(render_count.get() >= 2);
    cx.update_window(handle, |_, window, _| {
        assert_ne!(
            window.interaction.rendered_frame.atlas_epoch,
            crate::AtlasEpoch::default()
        );
        assert_eq!(window.sprite_atlas.snapshot().entry_count, 1);
    })
    .expect("atlas retirement window should remain open");
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn frame_diagnostics_record_skipped_submission(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let handle: AnyWindowHandle = window.into();
    let window_id = handle.window_id();
    let test_window = cx.test_window(handle);
    let mut collector = cx
        .update_window(handle, |_, window, _| {
            FrameTimingCollector::for_window(window)
        })
        .expect("diagnostics window should remain open");
    collector.snapshot();

    test_window.set_draw_result(false);
    window
        .update(cx, |_, window, _| window.refresh())
        .expect("diagnostics window should remain open");
    test_window.simulate_frame_request(RequestFrameOptions::default());

    let snapshot = collector.snapshot();
    let skipped_build_id = snapshot.events.iter().find_map(|event| match event {
        FrameEvent::SubmissionSkipped {
            build_id,
            window_id: event_window_id,
            ..
        } if *event_window_id == window_id => Some(*build_id),
        _ => None,
    });
    assert!(skipped_build_id.is_some());
    assert!(!snapshot.events.iter().any(|event| matches!(
        event,
        FrameEvent::Presented(timing)
            if timing.window_id == window_id
                && Some(timing.build_id) == skipped_build_id
    )));
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
fn frame_diagnostics_runner(cx: &mut TestAppContext) {
    const ITERATIONS: usize = 100;
    let panel = cx.new(|_| DiagnosticsPanel);
    let window = cx.add_window({
        let panel = panel.clone();
        move |_, cx| DiagnosticsInputView {
            focus: cx.focus_handle(),
            panel,
        }
    });
    let handle: AnyWindowHandle = window.into();
    let test_window = cx.test_window(handle);
    let mut collector = cx
        .update_window(handle, |_, window, _| {
            FrameTimingCollector::for_window(window)
        })
        .expect("diagnostics window should remain open");

    window
        .update(cx, |view, window, cx| view.focus.focus(window, cx))
        .expect("diagnostics window should remain open");
    test_window.simulate_presented_frame_request();
    collector.snapshot();

    let dirty_started_at = Instant::now();
    for _ in 0..ITERATIONS {
        window
            .update(cx, |_, _, cx| cx.notify())
            .expect("diagnostics window should remain open");
        test_window.simulate_presented_frame_request();
    }
    for _ in 0..ITERATIONS {
        panel.update(cx, |_, cx| cx.notify());
        test_window.simulate_presented_frame_request();
    }
    for _ in 0..ITERATIONS {
        cx.simulate_keystrokes(handle, "a");
        test_window.simulate_presented_frame_request();
    }
    let elapsed = dirty_started_at.elapsed();
    let snapshot = collector.snapshot();

    let mut draw_durations = Vec::new();
    let mut input_latencies = Vec::new();
    let mut phase_durations = [0u128; 5];
    let mut prepaint_replays = 0usize;
    let mut paint_replays = 0usize;
    let mut presented = 0usize;
    let mut submissions_skipped = 0usize;
    for event in snapshot.events {
        match event {
            FrameEvent::DrawFinished(timing) => {
                draw_durations.push(timing.draw_duration().as_nanos());
            }
            FrameEvent::Presented(timing) => {
                presented += 1;
                if let Some(latency) = timing.input_to_present {
                    input_latencies.push(latency.as_nanos());
                }
            }
            FrameEvent::Phase(timing) => {
                let index = match timing.phase {
                    FramePhase::RequestLayout => 0,
                    FramePhase::Prepaint => 1,
                    FramePhase::Paint => 2,
                    FramePhase::PrepaintCacheReplay => 3,
                    FramePhase::PaintCacheReplay => 4,
                };
                phase_durations[index] += timing.duration.as_nanos();
                if timing.phase == FramePhase::PrepaintCacheReplay {
                    prepaint_replays += 1;
                }
                if timing.phase == FramePhase::PaintCacheReplay {
                    paint_replays += 1;
                }
            }
            FrameEvent::SubmissionSkipped { .. } => submissions_skipped += 1,
            FrameEvent::Invalidated(_) | FrameEvent::DrawStarted { .. } => {}
        }
    }

    fn percentile(samples: &mut [u128], numerator: usize, denominator: usize) -> u128 {
        samples.sort_unstable();
        let index = samples
            .len()
            .saturating_mul(numerator)
            .div_ceil(denominator)
            .saturating_sub(1);
        samples.get(index).copied().unwrap_or_default()
    }

    assert!(presented >= ITERATIONS * 2);
    assert_eq!(submissions_skipped, 0);
    assert!(!draw_durations.is_empty());
    assert!(!input_latencies.is_empty());
    println!(
        "GPUI_FRAME_DIAGNOSTICS iterations={ITERATIONS} elapsed_ns={} dropped_events={} draws={} draw_p50_ns={} draw_p95_ns={} draw_p99_ns={} input_p50_ns={} input_p95_ns={} input_p99_ns={} prepaint_replays={} paint_replays={} phase_request_layout_ns={} phase_prepaint_ns={} phase_paint_ns={} phase_prepaint_replay_ns={} phase_paint_replay_ns={}",
        elapsed.as_nanos(),
        snapshot.dropped_events,
        draw_durations.len(),
        percentile(&mut draw_durations, 50, 100),
        percentile(&mut draw_durations, 95, 100),
        percentile(&mut draw_durations, 99, 100),
        percentile(&mut input_latencies, 50, 100),
        percentile(&mut input_latencies, 95, 100),
        percentile(&mut input_latencies, 99, 100),
        prepaint_replays,
        paint_replays,
        phase_durations[0],
        phase_durations[1],
        phase_durations[2],
        phase_durations[3],
        phase_durations[4],
    );
}

#[gpui::test]
fn test_window_reports_no_raw_handle_instead_of_panicking(cx: &mut TestAppContext) {
    use raw_window_handle::{HandleError, HasDisplayHandle as _, HasWindowHandle as _};

    let window = cx.add_window(|_, _| EmptyView);
    window
        .update(cx, |_, window, _| {
            assert_matches!(window.window_handle(), Err(HandleError::NotSupported));
            assert_matches!(window.display_handle(), Err(HandleError::NotSupported));
        })
        .unwrap();
}

#[gpui::test]
fn test_appearance_change_runs_after_app_update(cx: &mut TestAppContext) {
    let window = cx.add_window(|_, _| EmptyView);
    let observed_appearance = Rc::new(Cell::new(None));
    let _subscription = window
        .update(cx, {
            let observed_appearance = observed_appearance.clone();
            move |_, window, _| {
                window.observe_window_appearance(move |window, _| {
                    observed_appearance.set(Some(window.appearance()));
                })
            }
        })
        .unwrap();
    let test_window = cx.test_window(window.into());

    cx.update(|_| {
        test_window.simulate_appearance_change(WindowAppearance::Dark);
        assert_eq!(observed_appearance.get(), None);
    });
    cx.run_until_parked();

    assert_eq!(observed_appearance.get(), Some(WindowAppearance::Dark));
}

impl Render for RootView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let child_bounds = self.child_bounds.clone();
        let root = div().flex().flex_col().child(
            canvas(
                move |bounds, _, _| child_bounds.set(bounds),
                |_, _, _, _| {},
            )
            .size_full(),
        );
        if self.explicit_size {
            root.w(px(300.)).h(px(200.))
        } else {
            root
        }
    }
}

#[test]
fn auto_sized_window_root_fills_the_window() {
    let mut cx = TestAppContext::single();
    let child_bounds = Rc::new(Cell::new(Bounds::default()));
    let window = cx.add_window({
        let child_bounds = child_bounds.clone();
        move |_, _| RootView {
            explicit_size: false,
            child_bounds,
        }
    });

    let viewport_size = cx
        .update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear();
            window.viewport_size()
        })
        .expect("window should remain available while drawing the root");

    assert_eq!(child_bounds.get().size, viewport_size);
}

#[test]
fn explicitly_sized_window_root_keeps_its_size() {
    let mut cx = TestAppContext::single();
    let child_bounds = Rc::new(Cell::new(Bounds::default()));
    let window = cx.add_window({
        let child_bounds = child_bounds.clone();
        move |_, _| RootView {
            explicit_size: true,
            child_bounds,
        }
    });

    cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear();
    })
    .expect("window should remain available while drawing the root");

    assert_eq!(child_bounds.get().size, size(px(300.), px(200.)));
}

struct FocusForwarder {
    a: FocusHandle,
    b: FocusHandle,
}

impl Render for FocusForwarder {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(div().w(px(50.)).h(px(50.)).track_focus(&self.a))
            .child(div().w(px(50.)).h(px(50.)).track_focus(&self.b))
    }
}

#[gpui::test]
fn test_focus_moved_by_focus_listener_is_dispatched(cx: &mut TestAppContext) {
    let b_focus_count = Rc::new(Cell::new(0));
    let window = cx.add_window({
        let b_focus_count = b_focus_count.clone();
        move |window, cx| {
            let a = cx.focus_handle();
            let b = cx.focus_handle();
            cx.on_focus(&a, window, |this: &mut FocusForwarder, window, cx| {
                let b = this.b.clone();
                window.focus(&b, cx);
            })
            .detach();
            cx.on_focus(&b, window, move |_, _, _| {
                b_focus_count.set(b_focus_count.get() + 1);
            })
            .detach();
            FocusForwarder { a, b }
        }
    });

    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.executor().run_until_parked();

    window
        .update(cx, |this, window, cx| {
            let a = this.a.clone();
            window.focus(&a, cx);
        })
        .unwrap();
    cx.executor().run_until_parked();

    window
        .update(cx, |this, window, _| {
            assert!(this.b.is_focused(window));
        })
        .unwrap();
    assert_eq!(b_focus_count.get(), 1);
}

#[gpui::test]
fn cached_view_follows_inherited_opacity(cx: &mut TestAppContext) {
    struct Child {
        renders: usize,
    }

    impl Render for Child {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.renders += 1;
            div().size_full().bg(crate::rgb(0xff0000))
        }
    }

    struct Root {
        opacity: f32,
        width: Pixels,
        child: crate::Entity<Child>,
    }

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("opacity-root")
                .w(self.width)
                .h(px(200.))
                .opacity(self.opacity)
                .hover(|style| style.opacity(1.))
                .child(
                    crate::AnyView::from(self.child.clone())
                        .cached(crate::StyleRefinement::default().size(px(100.))),
                )
        }
    }

    /// Updates the root, draws a few frames, and returns the child's final painted
    /// alpha and how many times it has rendered.
    fn update_and_draw(
        window: crate::WindowHandle<Root>,
        child: &crate::Entity<Child>,
        cx: &mut TestAppContext,
        update: impl FnOnce(&mut Root, &mut Window, &mut Context<Root>),
    ) -> (f32, usize) {
        window
            .update(cx, |root, window, cx| {
                update(root, window, cx);
                cx.notify();
            })
            .expect("update root");
        let mut result = (0., 0);
        // Cached output replayed under a different opacity only redraws on the next
        // frame, so draw enough frames for the view to settle.
        for _ in 0..3 {
            result = cx
                .update_window(window.into(), |_, window, cx| {
                    window.draw(cx).clear();
                    let quads = &window.interaction.rendered_frame.scene.quads;
                    assert_eq!(quads.len(), 1);
                    let alpha = quads.first().expect("child quad").background.solid.a;
                    (alpha, child.read(cx).renders)
                })
                .expect("draw window");
        }
        result
    }

    let child = cx.new(|_| Child { renders: 0 });
    let window = cx.add_window(|_, _| Root {
        opacity: 1.,
        width: px(200.),
        child: child.clone(),
    });
    let outside = crate::point(px(500.), px(500.));
    let inside = crate::point(px(50.), px(50.));
    let beside = crate::point(px(250.), px(50.));

    // Changing the wrapper's opacity redraws the child; unchanged opacity reuses it.
    let move_outside = |_: &mut Root, window: &mut Window, cx: &mut Context<Root>| {
        window.simulate_mouse_move(outside, cx)
    };
    // Caching is disabled when the `accessibility` feature is enabled, so the
    // child is re-rendered on every frame in that configuration. The opacity
    // assertions still apply to both configurations.
    fn assert_draw_state(actual: (f32, usize), expected_alpha: f32, expected_renders: usize) {
        assert_eq!(actual.0, expected_alpha);
        if !cfg!(feature = "accessibility") {
            assert_eq!(actual.1, expected_renders);
        }
    }
    assert_draw_state(update_and_draw(window, &child, cx, move_outside), 1., 1);
    assert_draw_state(update_and_draw(window, &child, cx, |_, _, _| {}), 1., 1);
    let fade = |root: &mut Root, _: &mut Window, _: &mut Context<Root>| root.opacity = 0.5;
    assert_draw_state(update_and_draw(window, &child, cx, fade), 0.5, 2);
    assert_draw_state(update_and_draw(window, &child, cx, |_, _, _| {}), 0.5, 2);

    // Hover opacity applies when the mouse enters and leaves.
    let move_inside = |_: &mut Root, window: &mut Window, cx: &mut Context<Root>| {
        window.simulate_mouse_move(inside, cx)
    };
    assert_eq!(update_and_draw(window, &child, cx, move_inside).0, 1.);
    let move_beside = |_: &mut Root, window: &mut Window, cx: &mut Context<Root>| {
        window.simulate_mouse_move(beside, cx)
    };
    assert_eq!(update_and_draw(window, &child, cx, move_beside).0, 0.5);
}

#[gpui::test]
fn test_drag_cursor_applies_before_next_paint(cx: &mut TestAppContext) {
    use crate::{
        CursorStyle, Empty, InputEvent as _, MouseButton, MouseDownEvent, MouseMoveEvent,
        MouseUpEvent, StatefulInteractiveElement as _, point,
    };

    struct ResizeHandle;

    impl Render for ResizeHandle {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().cursor_text().child(
                div()
                    .id("resize-handle")
                    .w(px(4.))
                    .h_full()
                    .cursor_col_resize()
                    .on_drag((), |_, _, _, cx| cx.new(|_| Empty)),
            )
        }
    }

    let window = cx.add_window(|_, _| ResizeHandle);
    let handle_position = point(px(1.), px(10.));
    let drag_position = point(px(20.), px(10.));
    let cursor_observer = cx.clone();

    let update_result = cx.update_window(window.into(), |_, window, cx| {
        window.hovered.set(true);
        window.active.set(true);
        window.draw(cx).clear();
        window.dispatch_event(
            MouseMoveEvent {
                position: handle_position,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseDownEvent {
                position: handle_position,
                button: MouseButton::Left,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseMoveEvent {
                position: drag_position,
                pressed_button: Some(MouseButton::Left),
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        assert!(cx.has_active_drag());
        // Asserted here because leaving this update flushes effects, which paints a frame.
        assert_eq!(
            cursor_observer.test_platform().cursor_style(),
            CursorStyle::ResizeColumn
        );

        window.draw(cx).clear();
        window.dispatch_event(
            MouseUpEvent {
                position: drag_position,
                button: MouseButton::Left,
                ..Default::default()
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear();
    });
    assert!(
        update_result.is_ok(),
        "failed to run drag: {update_result:?}"
    );
    assert_eq!(
        cursor_observer.test_platform().cursor_style(),
        CursorStyle::IBeam
    );
}

#[gpui::test]
fn test_external_file_drop_after_key_down(cx: &mut TestAppContext) {
    use crate::{
        ExternalPaths, FileDropEvent, InputEvent as _, InteractiveElement as _, KeyDownEvent,
        Keystroke,
    };
    use std::cell::RefCell;
    use std::path::PathBuf;

    struct FileDropView(Rc<RefCell<Vec<PathBuf>>>);

    impl Render for FileDropView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let observed_drops = self.0.clone();
            div()
                .size_full()
                .on_drop(move |paths: &ExternalPaths, _, _| {
                    observed_drops
                        .borrow_mut()
                        .extend(paths.paths().iter().cloned())
                })
        }
    }

    let observed_drops = Rc::new(RefCell::new(Vec::new()));
    let window: AnyWindowHandle = cx
        .add_window({
            let observed_drops = observed_drops.clone();
            move |_, _| FileDropView(observed_drops)
        })
        .into();
    let dropped_path = PathBuf::from("/tmp/dropped-after-key-down");
    let position = point(px(30.), px(30.));

    let update_result = cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear();
        window.dispatch_event(
            PlatformInput::KeyDown(KeyDownEvent {
                keystroke: Keystroke::parse("down").expect("valid keystroke"),
                is_held: false,
                prefer_character_input: false,
            }),
            cx,
        );
        assert!(window.last_input_was_keyboard());

        window.dispatch_event(
            FileDropEvent::Entered {
                position,
                paths: ExternalPaths([dropped_path.clone()].into_iter().collect()),
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(FileDropEvent::Pending { position }.to_platform_input(), cx);
        window.dispatch_event(FileDropEvent::Submit { position }.to_platform_input(), cx);
    });
    assert!(
        update_result.is_ok(),
        "failed to drop files: {update_result:?}"
    );
    assert_eq!(observed_drops.borrow().as_slice(), [dropped_path]);
}

#[gpui::test]
fn cached_view_follows_rem_size(cx: &mut TestAppContext) {
    use crate::{Entity, StyleRefinement, rems, rgb};

    struct Child;

    impl Render for Child {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(rems(2.)).h(px(10.)).bg(rgb(0xff0000))
        }
    }

    struct Root {
        child: Entity<Child>,
    }

    impl Render for Root {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(200.)).child(
                crate::AnyView::from(self.child.clone())
                    .cached(StyleRefinement::default().size(px(100.))),
            )
        }
    }

    fn child_width(
        window: crate::WindowHandle<Root>,
        cx: &mut TestAppContext,
        update: impl FnOnce(&mut Window),
    ) -> Pixels {
        window
            .update(cx, |_, window, cx| {
                update(window);
                cx.notify();
            })
            .expect("update root");
        cx.update_window(window.into(), |_, window, cx| {
            window.draw(cx).clear();
            let quads = &window.interaction.rendered_frame.scene.quads;
            assert_eq!(quads.len(), 1);
            px(quads.first().expect("child quad").bounds.size.width.0 / window.scale_factor())
        })
        .expect("draw window")
    }

    let child = cx.new(|_| Child);
    let window = cx.add_window(|_, _| Root { child });

    assert_eq!(
        child_width(window, cx, |window| window.set_rem_size(px(16.))),
        px(32.)
    );
    // Only the root is notified, so the cached child is redrawn only if the rem
    // size is part of its reuse key.
    assert_eq!(
        child_width(window, cx, |window| window.set_rem_size(px(20.))),
        px(40.)
    );
}

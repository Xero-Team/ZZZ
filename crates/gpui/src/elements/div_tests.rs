//! Tests for div.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;
use crate::{
    AnyWindowHandle, AppContext as _, Context, InputEvent, Keystroke, MouseMoveEvent, ScrollDelta,
    TestAppContext, util::FluentBuilder as _,
};
use std::rc::Weak;

#[gpui::test]
fn test_fractional_padding_does_not_make_a_fitting_container_scrollable(cx: &mut TestAppContext) {
    struct PaddedContainer {
        scroll_handle: ScrollHandle,
    }

    impl Render for PaddedContainer {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            // 4.25px of padding snaps to 4px in layout, so a 42px child
            // fits the 50px box exactly.
            div().size_full().child(
                div()
                    .id("container")
                    .h(px(50.))
                    .w(px(100.))
                    .py(px(4.25))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .child(div().w_full().h(px(42.))),
            )
        }
    }

    let scroll_handle = ScrollHandle::new();
    let window: AnyWindowHandle = cx
        .add_window({
            let scroll_handle = scroll_handle.clone();
            move |_, _| PaddedContainer { scroll_handle }
        })
        .into();
    cx.update_window(window, |_, window, cx| window.draw(cx).clear())
        .unwrap();

    assert_eq!(scroll_handle.max_offset().y, px(0.));
}

struct HoverListenerLayoutTestView {
    target_left: Pixels,
    hover_transitions: Rc<RefCell<Vec<bool>>>,
}

impl Render for HoverListenerLayoutTestView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let hover_transitions = self.hover_transitions.clone();
        div().relative().size_full().child(
            div()
                .id("hover-target")
                .absolute()
                .left(self.target_left)
                .top_0()
                .size(px(20.))
                .on_click(|_, _, _| {})
                .on_hover(move |is_hovered, _, _| {
                    hover_transitions.borrow_mut().push(*is_hovered);
                }),
        )
    }
}

#[gpui::test]
fn hover_listeners_update_when_layout_changes_under_stationary_mouse(cx: &mut TestAppContext) {
    let hover_transitions = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let hover_transitions = hover_transitions.clone();
        move |_, _| HoverListenerLayoutTestView {
            target_left: px(40.),
            hover_transitions,
        }
    });
    let any_window = AnyWindowHandle::from(window);

    cx.update_window(any_window, |_, window, cx| {
        window.draw(cx).clear();
        window.simulate_mouse_move(point(px(10.), px(10.)), cx);
    })
    .unwrap();
    assert!(hover_transitions.borrow().is_empty());

    window
        .update(cx, |view, _, cx| {
            view.target_left = px(0.);
            cx.notify();
        })
        .unwrap();
    cx.update_window(any_window, |_, window, cx| window.draw(cx).clear())
        .unwrap();
    assert_eq!(*hover_transitions.borrow(), [true]);

    window
        .update(cx, |view, _, cx| {
            view.target_left = px(40.);
            cx.notify();
        })
        .unwrap();
    cx.update_window(any_window, |_, window, cx| window.draw(cx).clear())
        .unwrap();
    assert_eq!(*hover_transitions.borrow(), [true, false]);
}

#[gpui::test]
fn hover_listeners_remain_hovered_during_stationary_mouse_press(cx: &mut TestAppContext) {
    let hover_transitions = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let hover_transitions = hover_transitions.clone();
        move |_, _| HoverListenerLayoutTestView {
            target_left: px(0.),
            hover_transitions,
        }
    });
    let any_window = AnyWindowHandle::from(window);
    let mouse_position = point(px(10.), px(10.));

    cx.update_window(any_window, |_, window, cx| {
        window.draw(cx).clear();
        window.simulate_mouse_move(mouse_position, cx);
    })
    .unwrap();
    assert_eq!(*hover_transitions.borrow(), [true]);

    cx.update_window(any_window, |_, window, cx| {
        window.dispatch_event(
            MouseDownEvent {
                position: mouse_position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear();
    })
    .unwrap();
    assert_eq!(*hover_transitions.borrow(), [true]);

    cx.update_window(any_window, |_, window, cx| {
        window.dispatch_event(
            MouseUpEvent {
                position: mouse_position,
                button: MouseButton::Left,
                modifiers: Default::default(),
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.draw(cx).clear();
    })
    .unwrap();
    assert_eq!(*hover_transitions.borrow(), [true]);
}

struct TestTooltipView;

impl Render for TestTooltipView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().w(px(20.)).h(px(20.)).child("tooltip")
    }
}

type CapturedActiveTooltip = Rc<RefCell<Option<Weak<RefCell<Option<ActiveTooltip>>>>>>;

struct TooltipCaptureElement {
    child: AnyElement,
    captured_active_tooltip: CapturedActiveTooltip,
}

impl IntoElement for TooltipCaptureElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for TooltipCaptureElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.child.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        window.with_global_id("target".into(), |global_id, window| {
            window.with_element_state::<InteractiveElementState, _>(global_id, |state, _window| {
                let state = state.unwrap();
                *self.captured_active_tooltip.borrow_mut() =
                    state.active_tooltip.as_ref().map(Rc::downgrade);
                ((), state)
            })
        });
    }
}

struct TooltipOwner {
    captured_active_tooltip: CapturedActiveTooltip,
    show_delay_override: Option<Duration>,
    target_top: Pixels,
    clip_height: Option<Pixels>,
    hoverable: bool,
}

impl Render for TooltipOwner {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let build = |_: &mut Window, cx: &mut App| cx.new(|_| TestTooltipView).into();
        let target = div().id("target").mt(self.target_top).w(px(50.)).h(px(50.));
        let target = if self.hoverable {
            target.hoverable_tooltip(build)
        } else {
            target.tooltip(build)
        };
        TooltipCaptureElement {
            child: div()
                .size_full()
                .when_some(self.clip_height, |parent, height| {
                    parent.h(height).overflow_hidden()
                })
                .child(target.when_some(self.show_delay_override, |this, delay| {
                    this.tooltip_show_delay(delay)
                }))
                .into_any_element(),
            captured_active_tooltip: self.captured_active_tooltip.clone(),
        }
    }
}

#[test]
fn scroll_handle_aligns_wide_children_to_left_edge() {
    let handle = ScrollHandle::new();
    {
        let mut state = handle.0.borrow_mut();
        state.bounds = Bounds::new(point(px(0.), px(0.)), size(px(80.), px(20.)));
        state.child_bounds = vec![Bounds::new(point(px(25.), px(0.)), size(px(200.), px(20.)))];
        state.overflow.x = Overflow::Scroll;
        state.active_item = Some(ScrollActiveItem {
            index: 0,
            strategy: ScrollStrategy::default(),
        });
    }

    handle.scroll_to_active_item();

    assert_eq!(handle.offset().x, px(-25.));
}

#[test]
fn scroll_handle_aligns_tall_children_to_top_edge() {
    let handle = ScrollHandle::new();
    {
        let mut state = handle.0.borrow_mut();
        state.bounds = Bounds::new(point(px(0.), px(0.)), size(px(20.), px(80.)));
        state.child_bounds = vec![Bounds::new(point(px(0.), px(25.)), size(px(20.), px(200.)))];
        state.overflow.y = Overflow::Scroll;
        state.active_item = Some(ScrollActiveItem {
            index: 0,
            strategy: ScrollStrategy::default(),
        });
    }

    handle.scroll_to_active_item();

    assert_eq!(handle.offset().y, px(-25.));
}

fn setup_tooltip_owner_test(
    show_delay_override: Option<Duration>,
) -> (
    TestAppContext,
    crate::AnyWindowHandle,
    CapturedActiveTooltip,
) {
    let (mut test_app, any_window, captured_active_tooltip) =
        create_tooltip_owner_test(show_delay_override);

    test_app
        .update_window(any_window, |_, window, cx| {
            window.dispatch_event(
                MouseMoveEvent {
                    position: point(px(10.), px(10.)),
                    modifiers: Default::default(),
                    pressed_button: None,
                }
                .to_platform_input(),
                cx,
            );
        })
        .unwrap();

    test_app
        .update_window(any_window, |_, window, cx| {
            window.draw(cx).clear();
        })
        .unwrap();

    (test_app, any_window, captured_active_tooltip)
}

fn create_tooltip_owner_test(
    show_delay_override: Option<Duration>,
) -> (
    TestAppContext,
    crate::AnyWindowHandle,
    CapturedActiveTooltip,
) {
    let mut test_app = TestAppContext::single();
    let captured_active_tooltip: CapturedActiveTooltip = Rc::new(RefCell::new(None));
    let window = test_app.add_window({
        let captured_active_tooltip = captured_active_tooltip.clone();
        move |_, _| TooltipOwner {
            captured_active_tooltip,
            show_delay_override,
            target_top: px(0.),
            clip_height: None,
            hoverable: false,
        }
    });
    let any_window = window.into();

    test_app
        .update_window(any_window, |_, window, cx| {
            window.draw(cx).clear();
        })
        .unwrap();

    (test_app, any_window, captured_active_tooltip)
}

#[test]
fn tooltip_waiting_for_show_is_released_when_its_owner_disappears() {
    let (mut test_app, any_window, captured_active_tooltip) = setup_tooltip_owner_test(None);

    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();
    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::WaitingForShow { .. })
    ));

    test_app
        .update_window(any_window, |_, window, _| {
            window.remove_window();
        })
        .unwrap();
    test_app.run_until_parked();
    drop(active_tooltip);

    assert!(weak_active_tooltip.upgrade().is_none());
}

#[test]
fn tooltip_respects_custom_show_delay() {
    let extra_delay = Duration::from_secs(1);
    let show_delay_override = DEFAULT_TOOLTIP_SHOW_DELAY + extra_delay;
    let (mut test_app, _any_window, captured_active_tooltip) =
        setup_tooltip_owner_test(Some(show_delay_override));

    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();

    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();

    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::WaitingForShow { .. })
    ));

    test_app.dispatcher.advance_clock(extra_delay);
    test_app.run_until_parked();

    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::Visible { .. })
    ));
}

#[test]
fn tooltip_is_released_when_its_owner_disappears() {
    let (mut test_app, any_window, captured_active_tooltip) = setup_tooltip_owner_test(None);

    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();

    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();

    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::Visible { .. })
    ));

    test_app
        .update_window(any_window, |_, window, _| {
            window.remove_window();
        })
        .unwrap();
    test_app.run_until_parked();
    drop(active_tooltip);

    assert!(weak_active_tooltip.upgrade().is_none());
}

#[test]
fn tooltip_hides_after_mouse_leaves_origin() {
    let (mut test_app, any_window, captured_active_tooltip) = setup_tooltip_owner_test(None);

    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();

    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();

    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::Visible { .. })
    ));

    test_app
        .update_window(any_window, |_, window, cx| {
            window.dispatch_event(
                MouseMoveEvent {
                    position: point(px(75.), px(75.)),
                    modifiers: Default::default(),
                    pressed_button: None,
                }
                .to_platform_input(),
                cx,
            );
        })
        .unwrap();

    assert!(active_tooltip.borrow().is_none());
}

#[test]
fn tooltip_waiting_for_show_is_cancelled_by_scroll() {
    let (mut test_app, any_window, captured_active_tooltip) = setup_tooltip_owner_test(None);

    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();
    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::WaitingForShow { .. })
    ));

    test_app
        .update_window(any_window, |_, window, cx| {
            window.dispatch_event(
                ScrollWheelEvent {
                    position: point(px(10.), px(10.)),
                    delta: ScrollDelta::Lines(point(0., -1.)),
                    ..Default::default()
                }
                .to_platform_input(),
                cx,
            );
        })
        .unwrap();

    assert!(active_tooltip.borrow().is_none());

    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();

    assert!(active_tooltip.borrow().is_none());
}

#[test]
fn tooltip_hides_when_parent_clips_the_pointer() {
    let (mut test_app, any_window, captured_active_tooltip) = setup_tooltip_owner_test(None);
    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();

    let active_tooltip = captured_active_tooltip
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::Visible { .. })
    ));

    test_app
        .update_window(any_window, |root_view, window, cx| {
            root_view
                .downcast::<TooltipOwner>()
                .unwrap()
                .update(cx, |owner, _| owner.clip_height = Some(px(5.)));
            window.draw(cx).clear();
        })
        .unwrap();
    assert!(active_tooltip.borrow().is_none());
}

#[test]
fn pending_hoverable_tooltip_does_not_show_after_target_moves() {
    let (mut test_app, any_window, captured_active_tooltip) = create_tooltip_owner_test(None);
    test_app
        .update_window(any_window, |root_view, window, cx| {
            root_view
                .downcast::<TooltipOwner>()
                .unwrap()
                .update(cx, |owner, _| owner.hoverable = true);
            window.draw(cx).clear();
            window.simulate_mouse_move(point(px(10.), px(10.)), cx);
        })
        .unwrap();
    let weak_active_tooltip = captured_active_tooltip.borrow().clone().unwrap();
    let active_tooltip = weak_active_tooltip.upgrade().unwrap();
    assert!(matches!(
        active_tooltip.borrow().as_ref(),
        Some(ActiveTooltip::WaitingForShow { .. })
    ));

    test_app
        .update_window(any_window, |root_view, window, cx| {
            root_view
                .downcast::<TooltipOwner>()
                .unwrap()
                .update(cx, |owner, _| owner.target_top = px(100.));
            window.draw(cx).clear();
        })
        .unwrap();
    test_app
        .dispatcher
        .advance_clock(DEFAULT_TOOLTIP_SHOW_DELAY);
    test_app.run_until_parked();
    test_app
        .update_window(any_window, |_, window, cx| window.draw(cx).clear())
        .unwrap();
    assert!(active_tooltip.borrow().is_none());
}

struct MouseDownOutOwner {
    mouse_down_out_count: Rc<RefCell<usize>>,
}

impl Render for MouseDownOutOwner {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let mouse_down_out_count = self.mouse_down_out_count.clone();
        div()
            .size_full()
            .child(
                div()
                    .id("target")
                    .w(px(50.))
                    .h(px(50.))
                    .on_mouse_down_out(move |_, _, _| {
                        *mouse_down_out_count.borrow_mut() += 1;
                    }),
            )
    }
}

#[test]
fn mouse_down_out_is_suppressed_while_window_prompt_is_active() {
    let mut test_app = TestAppContext::single();
    let mouse_down_out_count = Rc::new(RefCell::new(0));
    let window = test_app.add_window({
        let mouse_down_out_count = mouse_down_out_count.clone();
        move |_, _| MouseDownOutOwner {
            mouse_down_out_count,
        }
    });
    let any_window: AnyWindowHandle = window.into();

    fn dispatch_mouse_down_outside_target(
        test_app: &mut TestAppContext,
        any_window: AnyWindowHandle,
    ) {
        test_app
            .update_window(any_window, |_, window, cx| {
                window.dispatch_event(
                    MouseDownEvent {
                        position: point(px(75.), px(75.)),
                        button: MouseButton::Left,
                        modifiers: Default::default(),
                        click_count: 1,
                        first_mouse: false,
                    }
                    .to_platform_input(),
                    cx,
                );
            })
            .unwrap();
    }

    test_app
        .update_window(any_window, |_, window, cx| {
            window.draw(cx).clear();
        })
        .unwrap();

    dispatch_mouse_down_outside_target(&mut test_app, any_window);
    assert_eq!(
        *mouse_down_out_count.borrow(),
        1,
        "mouse down outside the element should fire mouse-down-out listeners"
    );

    test_app
        .update_window(any_window, |_, window, cx| {
            cx.set_prompt_builder(crate::fallback_prompt_renderer);
            let _receiver =
                window.prompt(crate::PromptLevel::Warning, "message", None, &["Ok"], cx);
            assert!(window.has_active_prompt());
            window.draw(cx).clear();
        })
        .unwrap();

    dispatch_mouse_down_outside_target(&mut test_app, any_window);
    assert_eq!(
        *mouse_down_out_count.borrow(),
        1,
        "mouse down over an active prompt should not fire mouse-down-out listeners"
    );
}

/// Two focusable, clickable elements ("a" and "b") used to exercise the
/// Enter/Space -> synthesized click press/release pairing.
struct KeyboardActivationTest {
    focus_a: FocusHandle,
    focus_b: FocusHandle,
    clicks: Rc<RefCell<Vec<&'static str>>>,
}

impl Render for KeyboardActivationTest {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let clicks_a = self.clicks.clone();
        let clicks_b = self.clicks.clone();
        div()
            .size_full()
            .child(
                div()
                    .id("a")
                    .w(px(50.))
                    .h(px(50.))
                    .track_focus(&self.focus_a)
                    .on_click(move |_, _, _| clicks_a.borrow_mut().push("a")),
            )
            .child(
                div()
                    .id("b")
                    .w(px(50.))
                    .h(px(50.))
                    .track_focus(&self.focus_b)
                    .on_click(move |_, _, _| clicks_b.borrow_mut().push("b")),
            )
    }
}

fn setup_keyboard_activation_test() -> (
    TestAppContext,
    AnyWindowHandle,
    Rc<RefCell<Vec<&'static str>>>,
    FocusHandle,
    FocusHandle,
) {
    let mut cx = TestAppContext::single();
    let (focus_a, focus_b) = cx.update(|cx| (cx.focus_handle(), cx.focus_handle()));
    let clicks: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));
    let window = cx.add_window({
        let focus_a = focus_a.clone();
        let focus_b = focus_b.clone();
        let clicks = clicks.clone();
        move |_, _| KeyboardActivationTest {
            focus_a,
            focus_b,
            clicks,
        }
    });
    (cx, window.into(), clicks, focus_a, focus_b)
}

fn focus_and_draw(cx: &mut TestAppContext, window: AnyWindowHandle, handle: &FocusHandle) {
    cx.update_window(window, |_, window, cx| window.focus(handle, cx))
        .unwrap();
    cx.run_until_parked();
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear();
    })
    .unwrap();
}

fn key_down(cx: &mut TestAppContext, window: AnyWindowHandle, key: &str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(
            KeyDownEvent {
                keystroke,
                is_held: false,
                prefer_character_input: false,
            }
            .to_platform_input(),
            cx,
        );
    })
    .unwrap();
}

fn key_up(cx: &mut TestAppContext, window: AnyWindowHandle, key: &str) {
    let keystroke = Keystroke::parse(key).unwrap();
    cx.update_window(window, |_, window, cx| {
        window.dispatch_event(KeyUpEvent { keystroke }.to_platform_input(), cx);
    })
    .unwrap();
}

#[test]
fn keyboard_activation_fires_click_on_same_element() {
    let (mut cx, window, clicks, focus_a, _focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "enter");
    key_up(&mut cx, window, "enter");

    assert_eq!(*clicks.borrow(), vec!["a"]);
}

#[test]
fn keyboard_activation_does_not_leak_across_focus_change() {
    let (mut cx, window, clicks, focus_a, focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "enter");
    focus_and_draw(&mut cx, window, &focus_b);
    key_up(&mut cx, window, "enter");

    assert!(clicks.borrow().is_empty(), "clicks: {:?}", clicks.borrow());
}

#[test]
fn keyboard_activation_does_not_leak_when_focus_returns() {
    let (mut cx, window, clicks, focus_a, focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "enter");
    focus_and_draw(&mut cx, window, &focus_b);
    focus_and_draw(&mut cx, window, &focus_a);
    key_up(&mut cx, window, "enter");

    assert!(clicks.borrow().is_empty(), "clicks: {:?}", clicks.borrow());
}

#[test]
fn keyboard_activation_cleared_by_intervening_keydown() {
    let (mut cx, window, clicks, focus_a, _focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "enter");
    key_down(&mut cx, window, "a");
    key_up(&mut cx, window, "enter");

    assert!(clicks.borrow().is_empty(), "clicks: {:?}", clicks.borrow());
}

#[test]
fn keyboard_activation_cleared_by_intervening_key_release() {
    let (mut cx, window, clicks, focus_a, _focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "escape");
    key_down(&mut cx, window, "space");
    key_up(&mut cx, window, "escape");
    key_up(&mut cx, window, "space");

    assert!(clicks.borrow().is_empty(), "clicks: {:?}", clicks.borrow());
}

#[test]
fn keyboard_activation_ignores_modified_keys() {
    let (mut cx, window, clicks, focus_a, _focus_b) = setup_keyboard_activation_test();

    focus_and_draw(&mut cx, window, &focus_a);
    key_down(&mut cx, window, "cmd-enter");
    key_up(&mut cx, window, "cmd-enter");

    assert!(clicks.borrow().is_empty(), "clicks: {:?}", clicks.borrow());
}

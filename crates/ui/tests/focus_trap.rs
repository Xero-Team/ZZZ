//! Tab and Shift-Tab stay inside a modal that opts into a focus trap.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`, does not
//! count it against the crate.

use gpui::{
    AnyWindowHandle, AppContext as _, Context, FocusHandle, InputEvent, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Render, Styled as _, TestAppContext,
    Window, div, px,
};
use ui::{AlertModal, Modal, ModalHeader};

struct TrapModalView {
    alert: bool,
    trap: bool,
    modal_focus: FocusHandle,
    first: FocusHandle,
    second: FocusHandle,
    outside: FocusHandle,
}

impl Render for TrapModalView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let first = div()
            .track_focus(&self.first)
            .id("first")
            .size(px(20.))
            .into_any_element();
        let second = div()
            .track_focus(&self.second)
            .id("second")
            .size(px(20.))
            .into_any_element();

        let modal = if self.alert {
            let modal = AlertModal::new("trap-alert").child(first).child(second);
            let modal = if self.trap {
                modal.focus_trap(&self.modal_focus)
            } else {
                modal
            };
            modal.into_any_element()
        } else {
            let modal = Modal::new("trap-modal", None).child(first).child(second);
            let modal = if self.trap {
                modal.focus_trap(&self.modal_focus)
            } else {
                modal
            };
            modal.into_any_element()
        };

        div()
            .size_full()
            .flex()
            .child(modal)
            .child(div().track_focus(&self.outside).id("outside").size(px(20.)))
    }
}

fn init(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let settings = settings::SettingsStore::test(cx);
        cx.set_global(settings);
        i18n::init(cx);
        theme_settings::init(theme::LoadThemes::JustBase, cx);
    });
}

fn open(alert: bool, trap: bool) -> (TestAppContext, AnyWindowHandle, TrapModalView) {
    let mut cx = TestAppContext::single();
    init(&mut cx);
    let modal_focus = cx.update(|cx| cx.focus_handle().tab_stop(false));
    let first = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let second = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let outside = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let window: AnyWindowHandle = cx
        .add_window({
            let modal_focus = modal_focus.clone();
            let first = first.clone();
            let second = second.clone();
            let outside = outside.clone();
            move |_, _| TrapModalView {
                alert,
                trap,
                modal_focus,
                first,
                second,
                outside,
            }
        })
        .into();
    let view = TrapModalView {
        alert,
        trap,
        modal_focus,
        first,
        second,
        outside,
    };
    (cx, window, view)
}

fn focus_and_draw(cx: &mut TestAppContext, window: AnyWindowHandle, handle: &FocusHandle) {
    cx.update_window(window, |_, window, cx| window.focus(handle, cx))
        .unwrap();
    cx.run_until_parked();
    draw(cx, window);
}

fn draw(cx: &mut TestAppContext, window: AnyWindowHandle) {
    cx.update_window(window, |_, window, cx| {
        window.draw(cx).clear();
    })
    .unwrap();
}

fn move_focus(cx: &mut TestAppContext, window: AnyWindowHandle, backwards: bool) {
    cx.update_window(window, |_, window, cx| {
        if backwards {
            window.focus_prev(cx)
        } else {
            window.focus_next(cx)
        }
    })
    .unwrap();
    cx.run_until_parked();
}

fn press_tab(cx: &mut TestAppContext, window: AnyWindowHandle, backwards: bool) {
    let keystroke = Keystroke::parse(if backwards { "shift-tab" } else { "tab" }).unwrap();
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

fn is_focused(cx: &mut TestAppContext, window: AnyWindowHandle, handle: &FocusHandle) -> bool {
    cx.update_window(window, |_, window, cx| handle.contains_focused(window, cx))
        .unwrap()
}

#[track_caller]
fn assert_focused(cx: &mut TestAppContext, window: AnyWindowHandle, handle: &FocusHandle) {
    assert!(
        is_focused(cx, window, handle),
        "expected {:?} to be focused",
        handle
    );
}

fn assert_trap_wraps(alert: bool) {
    let (mut cx, window, view) = open(alert, true);

    focus_and_draw(&mut cx, window, &view.modal_focus);

    press_tab(&mut cx, window, false);
    assert_focused(&mut cx, window, &view.first);

    press_tab(&mut cx, window, false);
    assert_focused(&mut cx, window, &view.second);

    press_tab(&mut cx, window, false);
    assert!(
        is_focused(&mut cx, window, &view.first),
        "Tab from the last stop should wrap to the first, not leave the modal"
    );

    press_tab(&mut cx, window, true);
    assert!(
        is_focused(&mut cx, window, &view.second),
        "Shift-Tab from the first stop should wrap to the last"
    );
}

#[test]
fn modal_focus_trap_keeps_tab_inside() {
    assert_trap_wraps(false);
}

#[test]
fn alert_modal_focus_trap_keeps_tab_inside() {
    assert_trap_wraps(true);
}

#[test]
fn modal_without_a_trap_does_not_constrain_tab() {
    let (mut cx, window, view) = open(false, false);

    // No trap means no Tab listener, so this goes through the API the listener
    // would call; the point is that the order is the window's, not the modal's.
    focus_and_draw(&mut cx, window, &view.first);
    move_focus(&mut cx, window, false);
    assert_focused(&mut cx, window, &view.second);
    move_focus(&mut cx, window, false);
    assert!(
        is_focused(&mut cx, window, &view.outside),
        "without a trap, focus should leave the modal body"
    );
}

#[test]
fn entering_and_leaving_the_trap_is_the_callers_job() {
    let (mut cx, window, view) = open(false, true);

    focus_and_draw(&mut cx, window, &view.outside);
    assert!(
        is_focused(&mut cx, window, &view.outside),
        "an open modal should not steal focus from where the caller put it"
    );
    press_tab(&mut cx, window, false);
    assert!(
        is_focused(&mut cx, window, &view.outside),
        "the trap only intercepts keys while focus is inside it"
    );
    move_focus(&mut cx, window, false);
    assert!(
        is_focused(&mut cx, window, &view.first),
        "moving focus from outside follows the window order, unconstrained"
    );

    focus_and_draw(&mut cx, window, &view.modal_focus);
    press_tab(&mut cx, window, false);
    assert_focused(&mut cx, window, &view.first);
}

/// The shape real views use: the trap sits on the view's render root, so the
/// tab stops in the modal header and footer stay inside it. `Modal::focus_trap`
/// alone marks only the body container, leaving the header's stops unreachable.
struct WrappedModalView {
    focus: FocusHandle,
    header: FocusHandle,
    first: FocusHandle,
    second: FocusHandle,
}

impl Render for WrappedModalView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let header_stop = div()
            .track_focus(&self.header)
            .id("wrapped-header")
            .size(px(20.))
            .into_any_element();
        let first = div()
            .track_focus(&self.first)
            .id("wrapped-first")
            .size(px(20.))
            .into_any_element();
        let second = div()
            .track_focus(&self.second)
            .id("wrapped-second")
            .size(px(20.))
            .into_any_element();

        div()
            .focus_trap(&self.focus)
            .child(
                Modal::new("wrapped-modal", None)
                    .header(ModalHeader::new().child(header_stop))
                    .child(first)
                    .child(second),
            )
            .into_any_element()
    }
}

fn open_wrapped() -> (TestAppContext, AnyWindowHandle, WrappedModalView) {
    let mut cx = TestAppContext::single();
    init(&mut cx);
    let focus = cx.update(|cx| cx.focus_handle().tab_stop(false));
    let header = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let first = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let second = cx.update(|cx| cx.focus_handle().tab_stop(true));
    let window: AnyWindowHandle = cx
        .add_window({
            let focus = focus.clone();
            let header = header.clone();
            let first = first.clone();
            let second = second.clone();
            move |_, _| WrappedModalView {
                focus,
                header,
                first,
                second,
            }
        })
        .into();
    let view = WrappedModalView {
        focus,
        header,
        first,
        second,
    };
    (cx, window, view)
}

#[test]
fn trapping_the_render_root_keeps_the_modal_header_reachable() {
    let (mut cx, window, view) = open_wrapped();

    focus_and_draw(&mut cx, window, &view.first);
    assert!(
        is_focused(&mut cx, window, &view.focus),
        "the trap root should contain the stop that holds focus",
    );
    press_tab(&mut cx, window, false);
    assert_focused(&mut cx, window, &view.second);
    press_tab(&mut cx, window, false);
    assert!(
        is_focused(&mut cx, window, &view.header),
        "a trap on the render root should reach the header stop, which a body-only trap skips"
    );
}

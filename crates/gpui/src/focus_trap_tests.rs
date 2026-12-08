//! Tests for `Div::focus_trap` and the trap-aware focus movement it drives.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`, does not
//! count it against `gpui.rs`.

use crate::{
    AnyElement, AnyWindowHandle, AppContext as _, Context, Entity, FocusHandle, FocusId,
    InputEvent, InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, Keystroke,
    ParentElement as _, Render, Styled as _, TestAppContext, Window, div, px,
};
use std::{cell::Cell, rc::Rc};

actions!(focus_trap_test_only, [TrapTestAction]);

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// Three tab stops inside the trap, one outside it.
    ThreeStops,
    /// An outer trap whose body holds another trap.
    Nested,
    /// A trap whose body has no focusable child at all.
    NoStops,
    /// A trap with exactly one tab stop, plus one outside.
    OneStop,
    /// A trap that is not painted.
    Hidden,
    /// A trap with a key binding that matches Tab.
    Binding,
    /// No trap at all.
    NoTrap,
}

#[derive(Clone)]
struct TrapHandles {
    container: FocusHandle,
    inner: FocusHandle,
    items: [FocusHandle; 3],
    outside: FocusHandle,
}

struct TrapView {
    shape: Shape,
    handles: TrapHandles,
    actions: Rc<Cell<usize>>,
}

impl TrapView {
    fn new(shape: Shape, handles: TrapHandles) -> Self {
        Self {
            shape,
            handles,
            actions: Rc::new(Cell::new(0)),
        }
    }

    fn stop(&self, id: &'static str, index: usize) -> AnyElement {
        stop(id, &self.handles.items[index])
    }

    fn trap_body(&self) -> AnyElement {
        match self.shape {
            Shape::ThreeStops => div()
                .children([self.stop("a", 0), self.stop("b", 1), self.stop("c", 2)])
                .into_any_element(),
            Shape::Nested => div()
                .child(self.stop("outer-first", 0))
                .child(
                    div()
                        .focus_trap(&self.handles.inner)
                        .id("inner")
                        .child(self.stop("inner-first", 1))
                        .child(self.stop("inner-second", 2)),
                )
                .into_any_element(),
            Shape::NoStops => div().child("nothing focusable here").into_any_element(),
            Shape::OneStop => div().child(self.stop("a", 0)).into_any_element(),
            Shape::Binding => div()
                .children([self.stop("a", 0), self.stop("b", 1)])
                .into_any_element(),
            Shape::Hidden => div()
                .children([self.stop("hidden-a", 0), self.stop("hidden-b", 1)])
                .into_any_element(),
            Shape::NoTrap => div()
                .children([self.stop("a", 0), self.stop("b", 1), self.stop("c", 2)])
                .into_any_element(),
        }
    }
}

impl Render for TrapView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.shape == Shape::NoTrap {
            div().id("trap").child(self.trap_body())
        } else {
            div()
                .focus_trap(&self.handles.container)
                .id("trap")
                .child(self.trap_body())
        };
        let body = match self.shape {
            Shape::Hidden => body.invisible(),
            Shape::Binding => body.key_context("Trap").on_action({
                let actions = self.actions.clone();
                move |_: &TrapTestAction, _, _| actions.set(actions.get() + 1)
            }),
            _ => body,
        };

        let mut view = div().size_full().flex().child(body);
        if self.shape != Shape::Nested {
            view = view.child(stop("outside", &self.handles.outside));
        }
        view
    }
}

/// The parent of a cached child, so a redraw can reuse the child's subtree
/// without rebuilding it.
struct CachedTrapHost {
    child: Entity<TrapView>,
}

impl Render for CachedTrapHost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.child.clone())
    }
}

fn new_handle(cx: &mut TestAppContext, tab_stop: bool) -> FocusHandle {
    cx.update(|cx| cx.focus_handle().tab_stop(tab_stop))
}

fn new_handles(cx: &mut TestAppContext) -> TrapHandles {
    TrapHandles {
        container: new_handle(cx, false),
        inner: new_handle(cx, false),
        items: [
            new_handle(cx, true),
            new_handle(cx, true),
            new_handle(cx, true),
        ],
        outside: new_handle(cx, true),
    }
}

fn stop(id: &'static str, handle: &FocusHandle) -> AnyElement {
    div()
        .track_focus(handle)
        .id(id)
        .size(px(20.))
        .into_any_element()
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

fn focused(cx: &mut TestAppContext, window: AnyWindowHandle) -> Option<FocusId> {
    cx.update_window(window, |_, window, cx| {
        window.focused(cx).map(|handle| handle.id)
    })
    .unwrap()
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

fn open(
    shape: Shape,
) -> (
    TestAppContext,
    AnyWindowHandle,
    TrapHandles,
    Rc<Cell<usize>>,
) {
    let mut cx = TestAppContext::single();
    let handles = new_handles(&mut cx);
    let actions = Rc::new(Cell::new(0));
    let window: AnyWindowHandle = cx
        .add_window({
            let handles = handles.clone();
            let actions = actions.clone();
            move |_, _| TrapView {
                actions,
                ..TrapView::new(shape, handles)
            }
        })
        .into();
    (cx, window, handles, actions)
}

#[test]
fn the_active_trap_is_the_one_that_holds_focus() {
    let (mut cx, window, handles, _actions) = open(Shape::ThreeStops);

    focus_and_draw(&mut cx, window, &handles.items[1]);
    let inside = cx
        .update_window(window, |_, window, cx| window.active_focus_trap(cx))
        .unwrap();
    assert_eq!(inside, Some(handles.container.clone()));

    focus_and_draw(&mut cx, window, &handles.outside);
    let outside = cx
        .update_window(window, |_, window, cx| window.active_focus_trap(cx))
        .unwrap();
    assert_eq!(
        outside, None,
        "focus outside every trap should report no active trap",
    );
}

#[test]
fn the_trap_container_contains_its_stops() {
    let (mut cx, window, handles, _actions) = open(Shape::ThreeStops);

    focus_and_draw(&mut cx, window, &handles.items[0]);

    let container_contains = cx
        .update_window(window, |_, window, cx| {
            handles.container.contains_focused(window, cx)
        })
        .unwrap();
    assert!(
        container_contains,
        "the trap container should contain the stop that holds focus",
    );
}

#[test]
fn trap_wraps_at_its_own_edges() {
    let (mut cx, window, handles, _actions) = open(Shape::ThreeStops);

    focus_and_draw(&mut cx, window, &handles.items[2]);
    press_tab(&mut cx, window, false);
    assert_eq!(focused(&mut cx, window), Some(handles.items[0].id));

    press_tab(&mut cx, window, true);
    assert_eq!(focused(&mut cx, window), Some(handles.items[2].id));
}

#[test]
fn nested_trap_advances_once_and_stays_inside() {
    let (mut cx, window, handles, _actions) = open(Shape::Nested);

    focus_and_draw(&mut cx, window, &handles.items[2]);
    press_tab(&mut cx, window, false);
    assert_eq!(
        focused(&mut cx, window),
        Some(handles.items[1].id),
        "one keystroke should move one stop, and the inner trap should win"
    );
}

#[test]
fn trap_without_tab_stops_focuses_the_container() {
    let (mut cx, window, handles, _actions) = open(Shape::NoStops);

    focus_and_draw(&mut cx, window, &handles.container);
    press_tab(&mut cx, window, false);
    assert_eq!(focused(&mut cx, window), Some(handles.container.id));
}

#[test]
fn trap_with_a_single_tab_stop_does_not_move_focus() {
    let (mut cx, window, handles, _actions) = open(Shape::OneStop);

    focus_and_draw(&mut cx, window, &handles.items[0]);
    press_tab(&mut cx, window, false);
    assert_eq!(
        focused(&mut cx, window),
        Some(handles.items[0].id),
        "a trap holding one tab stop should not fall through to its container"
    );
}

#[test]
fn hidden_trap_is_not_registered() {
    let (mut cx, window, handles, _actions) = open(Shape::Hidden);

    focus_and_draw(&mut cx, window, &handles.outside);
    press_tab(&mut cx, window, false);
    assert_eq!(
        focused(&mut cx, window),
        Some(handles.outside.id),
        "with the trap unpainted, Tab should stay window-wide"
    );
}

#[test]
fn focus_next_outside_a_trap_is_unchanged() {
    let (mut cx, window, handles, _actions) = open(Shape::NoTrap);

    // Without a trap there is no Tab listener, and the window has no global Tab
    // binding, so this has to go through the API that listener would call.
    focus_and_draw(&mut cx, window, &handles.items[0]);
    move_focus(&mut cx, window, false);
    assert_eq!(focused(&mut cx, window), Some(handles.items[1].id));

    move_focus(&mut cx, window, true);
    assert_eq!(focused(&mut cx, window), Some(handles.items[0].id));

    move_focus(&mut cx, window, true);
    assert_eq!(
        focused(&mut cx, window),
        Some(handles.outside.id),
        "Shift-Tab from the first stop still wraps to the last one in the window"
    );
}

#[test]
fn binding_wins_over_the_trap() {
    let (mut cx, window, handles, actions) = open(Shape::Binding);
    cx.update(|cx| cx.bind_keys(vec![KeyBinding::new("tab", TrapTestAction, Some("Trap"))]));

    focus_and_draw(&mut cx, window, &handles.items[0]);
    press_tab(&mut cx, window, false);

    assert_eq!(actions.get(), 1, "the binding should have run");
    assert_eq!(
        focused(&mut cx, window),
        Some(handles.items[0].id),
        "a handled keystroke should not also move focus"
    );
}

/// Mirrors how `ModalLayer` hosts a modal: an absolutely positioned layer, a
/// container that tracks its own handle, and an occluding row around the view.
struct LayerHost {
    layer: FocusHandle,
    child: Entity<TrapView>,
}

impl Render for LayerHost {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().absolute().size_full().inset_0().occlude().child(
            div()
                .h(px(0.0))
                .items_center()
                .track_focus(&self.layer)
                .child(div().occlude().child(self.child.clone())),
        )
    }
}

#[test]
fn a_trap_root_hosted_in_a_modal_layer_contains_its_stops() {
    let mut cx = TestAppContext::single();
    let handles = new_handles(&mut cx);
    let layer = new_handle(&mut cx, false);
    let host = cx.add_window({
        let handles = handles.clone();
        let layer = layer.clone();
        move |_, cx| LayerHost {
            layer,
            child: cx.new(|_| TrapView::new(Shape::ThreeStops, handles)),
        }
    });
    let window: AnyWindowHandle = *host;

    focus_and_draw(&mut cx, window, &handles.items[0]);

    let (container_contains, layer_contains) = cx
        .update_window(window, |_, window, cx| {
            (
                handles.container.contains_focused(window, cx),
                layer.contains_focused(window, cx),
            )
        })
        .unwrap();
    assert!(
        container_contains,
        "the trap root inside a modal layer should contain its stops (layer contains: {layer_contains})",
    );
}

#[test]
fn a_trap_root_in_a_nested_view_contains_its_stops() {
    let mut cx = TestAppContext::single();
    let handles = new_handles(&mut cx);
    let host = cx.add_window({
        let handles = handles.clone();
        move |_, cx| CachedTrapHost {
            child: cx.new(|_| TrapView::new(Shape::ThreeStops, handles)),
        }
    });
    let window: AnyWindowHandle = *host;

    focus_and_draw(&mut cx, window, &handles.items[0]);

    let container_contains = cx
        .update_window(window, |_, window, cx| {
            handles.container.contains_focused(window, cx)
        })
        .unwrap();
    assert!(
        container_contains,
        "a trap root that belongs to a nested view should still contain its stops",
    );
}

#[test]
fn trap_survives_subtree_reuse() {
    let mut cx = TestAppContext::single();
    let handles = new_handles(&mut cx);
    let host = cx.add_window({
        let handles = handles.clone();
        move |_, cx| CachedTrapHost {
            child: cx.new(|_| TrapView::new(Shape::ThreeStops, handles)),
        }
    });
    let window: AnyWindowHandle = *host;

    // First frame builds the subtree; the second one, driven by a notify on the
    // host only, reuses the child's prepaint through `DispatchTree::reuse_subtree`.
    draw(&mut cx, window);
    focus_and_draw(&mut cx, window, &handles.items[0]);
    let _ = host.update(&mut cx, |_, _, cx| cx.notify());
    draw(&mut cx, window);

    let reused_trap = cx
        .update_window(window, |_, window, _| {
            window
                .interaction
                .rendered_frame
                .dispatch_tree
                .active_focus_trap(handles.items[0].id)
        })
        .unwrap();
    assert_eq!(
        reused_trap,
        Some(handles.container.id),
        "the reused subtree should still report the trap"
    );

    press_tab(&mut cx, window, false);
    assert_eq!(focused(&mut cx, window), Some(handles.items[1].id));
}

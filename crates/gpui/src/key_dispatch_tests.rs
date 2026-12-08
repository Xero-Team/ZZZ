//! Tests for the dispatch tree; the module lives here so `key_dispatch.rs`
//! stays one idea, and so the file-size gate does not count fixtures.

use crate::{
    self as gpui, AppContext, DispatchResult, Element, ElementId, GlobalElementId,
    InspectorElementId, Keystroke, LayoutId, Style,
};
use core::panic;
use smallvec::SmallVec;
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use crate::{
    ActionRegistry, App, Bounds, Context, DispatchPhase, DispatchTree, FocusHandle, InputHandler,
    IntoElement, KeyBinding, KeyContext, Keymap, Pixels, Point, Render, Subscription,
    TestAppContext, TextInputBridge as _, UTF16Selection, Unbind, VisualContext, VisualTestContext,
    Window,
};

actions!(dispatch_test, [TestAction, SecondaryTestAction]);

fn test_dispatch_tree(bindings: Vec<KeyBinding>) -> DispatchTree {
    let registry = ActionRegistry::default();

    DispatchTree::new(
        Rc::new(RefCell::new(Keymap::new(bindings))),
        Rc::new(registry),
    )
}

#[test]
fn test_keybinding_for_action_bounds() {
    let tree = test_dispatch_tree(vec![KeyBinding::new(
        "cmd-n",
        TestAction,
        Some("ProjectPanel"),
    )]);

    let contexts = vec![
        KeyContext::parse("Workspace").unwrap(),
        KeyContext::parse("ProjectPanel").unwrap(),
    ];

    let keybinding = tree.bindings_for_action(&TestAction, &contexts);

    assert!(keybinding[0].action.partial_eq(&TestAction))
}

#[test]
fn test_bindings_for_action_hides_targeted_unbind_in_active_context() {
    let tree = test_dispatch_tree(vec![
        KeyBinding::new("tab", TestAction, Some("Editor")),
        KeyBinding::new(
            "tab",
            Unbind("dispatch_test::TestAction".into()),
            Some("Editor && edit_prediction"),
        ),
        KeyBinding::new(
            "tab",
            SecondaryTestAction,
            Some("Editor && showing_completions"),
        ),
    ]);

    let contexts = vec![
        KeyContext::parse("Workspace").unwrap(),
        KeyContext::parse("Editor showing_completions edit_prediction").unwrap(),
    ];

    let bindings = tree.bindings_for_action(&TestAction, &contexts);
    assert!(bindings.is_empty());

    let highest = tree.highest_precedence_binding_for_action(&TestAction, &contexts);
    assert!(highest.is_none());

    let fallback_bindings = tree.bindings_for_action(&SecondaryTestAction, &contexts);
    assert_eq!(fallback_bindings.len(), 1);
    assert!(fallback_bindings[0].action.partial_eq(&SecondaryTestAction));
}

#[test]
fn test_bindings_for_action_keeps_targeted_binding_outside_unbind_context() {
    let tree = test_dispatch_tree(vec![
        KeyBinding::new("tab", TestAction, Some("Editor")),
        KeyBinding::new(
            "tab",
            Unbind("dispatch_test::TestAction".into()),
            Some("Editor && edit_prediction"),
        ),
        KeyBinding::new(
            "tab",
            SecondaryTestAction,
            Some("Editor && showing_completions"),
        ),
    ]);

    let contexts = vec![
        KeyContext::parse("Workspace").unwrap(),
        KeyContext::parse("Editor").unwrap(),
    ];

    let bindings = tree.bindings_for_action(&TestAction, &contexts);
    assert_eq!(bindings.len(), 1);
    assert!(bindings[0].action.partial_eq(&TestAction));

    let highest = tree.highest_precedence_binding_for_action(&TestAction, &contexts);
    assert!(highest.is_some_and(|binding| binding.action.partial_eq(&TestAction)));
}

#[test]
fn test_pending_has_binding_state() {
    let bindings = vec![
        KeyBinding::new("ctrl-b h", TestAction, None),
        KeyBinding::new("space", TestAction, Some("ContextA")),
        KeyBinding::new("space f g", TestAction, Some("ContextB")),
    ];
    let mut tree = test_dispatch_tree(bindings);

    type DispatchPath = SmallVec<[crate::DispatchNodeId; 32]>;
    fn dispatch(
        tree: &mut DispatchTree,
        pending: SmallVec<[Keystroke; 1]>,
        key: &str,
        path: &DispatchPath,
    ) -> DispatchResult {
        tree.dispatch_key(pending, Keystroke::parse(key).unwrap(), path)
    }

    let dispatch_path: DispatchPath = SmallVec::new();
    let result = dispatch(&mut tree, SmallVec::new(), "ctrl-b", &dispatch_path);
    assert_eq!(result.pending.len(), 1);
    assert!(!result.pending_has_binding);

    let result = dispatch(&mut tree, result.pending, "h", &dispatch_path);
    assert_eq!(result.pending.len(), 0);
    assert_eq!(result.bindings.len(), 1);
    assert!(!result.pending_has_binding);

    let node_id = tree.push_node();
    tree.set_key_context(KeyContext::parse("ContextB").unwrap());
    tree.pop_node();

    let dispatch_path = tree.dispatch_path(node_id);
    let result = dispatch(&mut tree, SmallVec::new(), "space", &dispatch_path);

    assert_eq!(result.pending.len(), 1);
    assert!(!result.pending_has_binding);
}

#[crate::test]
fn test_pending_input_observers_notified_on_focus_change(cx: &mut TestAppContext) {
    #[derive(Clone)]
    struct CustomElement {
        focus_handle: FocusHandle,
        text: Rc<RefCell<String>>,
    }

    impl CustomElement {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                focus_handle: cx.focus_handle(),
                text: Rc::default(),
            }
        }
    }

    impl Element for CustomElement {
        type RequestLayoutState = ();

        type PrepaintState = ();

        fn id(&self) -> Option<ElementId> {
            Some("custom".into())
        }

        fn source_location(&self) -> Option<&'static panic::Location<'static>> {
            None
        }

        fn request_layout(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            window: &mut Window,
            cx: &mut App,
        ) -> (LayoutId, Self::RequestLayoutState) {
            (window.request_layout(Style::default(), [], cx), ())
        }

        fn prepaint(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            _: Bounds<Pixels>,
            _: &mut Self::RequestLayoutState,
            window: &mut Window,
            cx: &mut App,
        ) -> Self::PrepaintState {
            window.set_focus_handle(&self.focus_handle, cx);
        }

        fn paint(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            _: Bounds<Pixels>,
            _: &mut Self::RequestLayoutState,
            _: &mut Self::PrepaintState,
            window: &mut Window,
            cx: &mut App,
        ) {
            let mut key_context = KeyContext::default();
            key_context.add("Terminal");
            window.set_key_context(key_context);
            window.handle_input(&self.focus_handle, self.clone(), cx);
            window.on_action(std::any::TypeId::of::<TestAction>(), |_, _, _, _| {});
        }
    }

    impl IntoElement for CustomElement {
        type Element = Self;

        fn into_element(self) -> Self::Element {
            self
        }
    }

    impl InputHandler for CustomElement {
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
            replacement_range: Option<Range<usize>>,
            text: &str,
            _: &mut Window,
            _: &mut App,
        ) {
            if replacement_range.is_some() {
                unimplemented!()
            }
            self.text.borrow_mut().push_str(text)
        }

        fn replace_and_mark_text_in_range(
            &mut self,
            replacement_range: Option<Range<usize>>,
            new_text: &str,
            _: Option<Range<usize>>,
            _: &mut Window,
            _: &mut App,
        ) {
            if replacement_range.is_some() {
                unimplemented!()
            }
            self.text.borrow_mut().push_str(new_text)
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

    impl Render for CustomElement {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.clone()
        }
    }

    cx.update(|cx| {
        cx.bind_keys([KeyBinding::new("ctrl-b", TestAction, Some("Terminal"))]);
        cx.bind_keys([KeyBinding::new("ctrl-b h", TestAction, Some("Terminal"))]);
    });

    let (test, cx) = cx.add_window_view(|_, cx| CustomElement::new(cx));
    let focus_handle = test.update(cx, |test, _| test.focus_handle.clone());

    let pending_input_changed_count = Rc::new(RefCell::new(0usize));
    let pending_input_changed_count_for_observer = pending_input_changed_count.clone();

    struct PendingInputObserver {
        _subscription: Subscription,
    }

    let _observer = cx.update(|window, cx| {
        cx.new(|cx| PendingInputObserver {
            _subscription: cx.observe_pending_input(window, move |_, _, _| {
                *pending_input_changed_count_for_observer.borrow_mut() += 1;
            }),
        })
    });

    cx.update(|window, cx| {
        window.focus(&focus_handle, cx);
        window.activate_window();
    });

    cx.simulate_keystrokes("ctrl-b");

    let count_after_pending = Rc::new(RefCell::new(0usize));
    let count_after_pending_for_assertion = count_after_pending.clone();

    cx.update(|window, cx| {
        assert!(window.has_pending_keystrokes());
        *count_after_pending.borrow_mut() = *pending_input_changed_count.borrow();
        assert!(*count_after_pending.borrow() > 0);

        window.focus(&cx.focus_handle(), cx);

        assert!(!window.has_pending_keystrokes());
    });

    // Focus-triggered pending-input notifications are deferred to the end of the current
    // effect cycle, so the observer callback should run after the focus update completes.
    cx.update(|_, _| {
        let count_after_focus_change = *pending_input_changed_count.borrow();
        assert!(count_after_focus_change > *count_after_pending_for_assertion.borrow());
    });
}

#[crate::test]
fn test_input_handler_pending(cx: &mut TestAppContext) {
    #[derive(Clone)]
    struct CustomElement {
        focus_handle: FocusHandle,
        text: Rc<RefCell<String>>,
        action_count: Rc<Cell<usize>>,
    }
    impl CustomElement {
        fn new(cx: &mut Context<Self>) -> Self {
            Self {
                focus_handle: cx.focus_handle(),
                text: Rc::default(),
                action_count: Rc::default(),
            }
        }
    }
    impl Element for CustomElement {
        type RequestLayoutState = ();

        type PrepaintState = ();

        fn id(&self) -> Option<ElementId> {
            Some("custom".into())
        }
        fn source_location(&self) -> Option<&'static panic::Location<'static>> {
            None
        }
        fn request_layout(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            window: &mut Window,
            cx: &mut App,
        ) -> (LayoutId, Self::RequestLayoutState) {
            (window.request_layout(Style::default(), [], cx), ())
        }
        fn prepaint(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            _: Bounds<Pixels>,
            _: &mut Self::RequestLayoutState,
            window: &mut Window,
            cx: &mut App,
        ) -> Self::PrepaintState {
            window.set_focus_handle(&self.focus_handle, cx);
        }
        fn paint(
            &mut self,
            _: Option<&GlobalElementId>,
            _: Option<&InspectorElementId>,
            _: Bounds<Pixels>,
            _: &mut Self::RequestLayoutState,
            _: &mut Self::PrepaintState,
            window: &mut Window,
            cx: &mut App,
        ) {
            let mut key_context = KeyContext::default();
            key_context.add("Terminal");
            window.set_key_context(key_context);
            window.handle_input(&self.focus_handle, self.clone(), cx);
            let action_count = self.action_count.clone();
            window.on_action(
                std::any::TypeId::of::<TestAction>(),
                move |_, phase, _, _| {
                    if phase == DispatchPhase::Bubble {
                        action_count.set(action_count.get() + 1);
                    }
                },
            );
        }
    }
    impl IntoElement for CustomElement {
        type Element = Self;

        fn into_element(self) -> Self::Element {
            self
        }
    }

    impl InputHandler for CustomElement {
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
            replacement_range: Option<Range<usize>>,
            text: &str,
            _: &mut Window,
            _: &mut App,
        ) {
            if replacement_range.is_some() {
                unimplemented!()
            }
            self.text.borrow_mut().push_str(text)
        }

        fn replace_and_mark_text_in_range(
            &mut self,
            replacement_range: Option<Range<usize>>,
            new_text: &str,
            _: Option<Range<usize>>,
            _: &mut Window,
            _: &mut App,
        ) {
            if replacement_range.is_some() {
                unimplemented!()
            }
            self.text.borrow_mut().push_str(new_text)
        }

        fn unmark_text(&mut self, _: &mut Window, _: &mut App) {}

        fn prefers_ime_for_printable_keys(&mut self, _: &mut Window, _: &mut App) -> bool {
            true
        }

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
    impl Render for CustomElement {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.clone()
        }
    }

    cx.update(|cx| {
        cx.bind_keys([KeyBinding::new("ctrl-b", TestAction, Some("Terminal"))]);
        cx.bind_keys([KeyBinding::new("ctrl-b h", TestAction, Some("Terminal"))]);
        cx.bind_keys([KeyBinding::new("ctrl-x k", TestAction, Some("Terminal"))]);
    });
    let (test, cx) = cx.add_window_view(|_, cx| CustomElement::new(cx));
    let focus_handle = test.update(cx, |test, _| test.focus_handle.clone());
    cx.update(|window, cx| {
        window.focus(&focus_handle, cx);
        window.activate_window();
    });

    let query_prefers_ime_for_printable_keys = |cx: &mut VisualTestContext| {
        let mut platform_window = cx.test_window(cx.window_handle());
        let mut input_handler = platform_window.take_input_handler()?;
        let prefers_ime = input_handler.query_prefers_ime_for_printable_keys();
        platform_window.set_input_handler(input_handler);
        Some(prefers_ime)
    };

    assert_eq!(query_prefers_ime_for_printable_keys(cx), Some(true));
    cx.simulate_keystrokes("ctrl-x");
    cx.update(|window, _| assert!(window.has_pending_keystrokes()));
    assert_eq!(query_prefers_ime_for_printable_keys(cx), Some(false));

    let prefers_ime_after_blur = {
        let mut platform_window = cx.test_window(cx.window_handle());
        let mut input_handler = platform_window.take_input_handler();
        cx.update(|window, cx| {
            window.blur(cx);
            assert!(!window.has_pending_keystrokes());
            assert!(window.pending_input_keystrokes().is_none());
        });
        let prefers_ime = input_handler
            .as_mut()
            .map(|input_handler| input_handler.query_prefers_ime_for_printable_keys());
        if let Some(input_handler) = input_handler {
            platform_window.set_input_handler(input_handler);
        }
        prefers_ime
    };
    assert_eq!(prefers_ime_after_blur, Some(true));
    cx.update(|window, cx| window.focus(&focus_handle, cx));

    cx.simulate_keystrokes("ctrl-x");
    assert_eq!(query_prefers_ime_for_printable_keys(cx), Some(false));
    cx.simulate_keystrokes("k");
    cx.update(|window, _| assert!(!window.has_pending_keystrokes()));
    assert_eq!(query_prefers_ime_for_printable_keys(cx), Some(true));
    test.update(cx, |test, _| {
        assert_eq!(test.action_count.get(), 1);
        assert_eq!(test.text.borrow().as_str(), "");
    });

    cx.simulate_keystrokes("ctrl-b [");
    test.update(cx, |test, _| assert_eq!(test.text.borrow().as_str(), "["))
}
actions!(window_test, [StandaloneModifierAction]);

struct StandaloneModifierView {
    focus_handle: FocusHandle,
    action_count: usize,
}

impl Render for StandaloneModifierView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::InteractiveElement as _;

        crate::div()
            .key_context("StandaloneModifier")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &StandaloneModifierAction, _, _| {
                this.action_count += 1;
            }))
    }
}

#[gpui::test]
fn test_standalone_modifier_sequence_timeout_and_recovery(cx: &mut TestAppContext) {
    use crate::Modifiers;
    use std::time::Duration;

    cx.update(|cx| {
        cx.bind_keys([KeyBinding::new(
            "shift shift",
            StandaloneModifierAction,
            Some("StandaloneModifier"),
        )]);
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        StandaloneModifierView {
            focus_handle,
            action_count: 0,
        }
    });
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_modifiers_change(shift);
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, _| {
        assert_eq!(
            window.pending_input_keystrokes(),
            Some([Keystroke::parse("shift").expect("valid keystroke")].as_slice())
        );
    });
    cx.background_executor.advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    cx.update(|window, cx| {
        assert!(!window.has_pending_keystrokes());
        assert_eq!(view.read(cx).action_count, 0);
    });

    cx.simulate_modifiers_change(shift);
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| {
        assert!(window.has_pending_keystrokes());
        assert_eq!(view.read(cx).action_count, 0);
    });

    cx.simulate_modifiers_change(shift);
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| {
        assert!(!window.has_pending_keystrokes());
        assert_eq!(view.read(cx).action_count, 1);
    });
}

#[gpui::test]
fn test_standalone_modifier_sequence_dispatches_before_timeout(cx: &mut TestAppContext) {
    use crate::Modifiers;

    cx.update(|cx| {
        cx.bind_keys([KeyBinding::new(
            "shift shift",
            StandaloneModifierAction,
            Some("StandaloneModifier"),
        )]);
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        StandaloneModifierView {
            focus_handle,
            action_count: 0,
        }
    });
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_modifiers_change(shift);
    cx.simulate_modifiers_change(Modifiers::default());
    cx.simulate_modifiers_change(shift);
    cx.simulate_modifiers_change(Modifiers::default());
    cx.update(|window, cx| {
        assert!(!window.has_pending_keystrokes());
        assert_eq!(view.read(cx).action_count, 1);
    });
}

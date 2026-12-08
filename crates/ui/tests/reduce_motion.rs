//! The shared animation entry point that every `ui` transition goes through
//! must land on its terminal frame when the app asks for reduced motion.
//!
//! Frame scheduling for the same flag is covered by the kernel test
//! `elements::animation::tests::test_reduce_motion_renders_single_static_frame`;
//! these tests cover the `ui` side, which is the delta the animator receives.

use std::{cell::RefCell, rc::Rc};

use gpui::{
    Animation, AnimationExt, Context, IntoElement, Render, TestAppContext, Window, WindowHandle,
    div, ease_out_quint, prelude::*,
};
use ui::prelude::*;

struct RecordedTransition {
    deltas: Rc<RefCell<Vec<f32>>>,
}

impl Render for RecordedTransition {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let deltas = self.deltas.clone();
        div().size_full().child(div().with_animation(
            "ui-transition",
            Animation::new(AnimationDuration::Fast.duration()).with_easing(ease_out_quint()),
            move |this, delta| {
                deltas.borrow_mut().push(delta);
                this
            },
        ))
    }
}

fn open(
    cx: &mut TestAppContext,
    deltas: Rc<RefCell<Vec<f32>>>,
) -> WindowHandle<RecordedTransition> {
    let window = cx.add_window(|_, _| RecordedTransition { deltas });
    cx.run_until_parked();
    window
}

#[gpui::test]
fn reduced_motion_lands_transitions_on_the_terminal_frame(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_reduce_motion(true));

    let deltas = Rc::new(RefCell::new(Vec::new()));
    let _window = open(cx, deltas.clone());

    assert_eq!(
        *deltas.borrow(),
        vec![1.0],
        "a one-shot transition must render its end state once"
    );
}

#[gpui::test]
fn transitions_animate_when_reduced_motion_is_off(cx: &mut TestAppContext) {
    let deltas = Rc::new(RefCell::new(Vec::new()));
    let _window = open(cx, deltas.clone());

    assert_eq!(deltas.borrow().len(), 1);
    assert!(
        deltas.borrow()[0] < 1.0,
        "the first frame of a live transition is not its end state"
    );
}

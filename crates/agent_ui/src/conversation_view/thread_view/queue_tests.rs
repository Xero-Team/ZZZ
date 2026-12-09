//! What the composer does with a message typed while a turn is running.

use crate::conversation_view::tests::{
    StubAgentServer, active_thread, init_test, message_editor, setup_conversation_view,
};
use acp_thread::{StubAgentConnection, ThreadStatus};
use gpui::TestAppContext;

/// Enter holds the message until the running turn ends, even for an agent that
/// would take it into the turn in progress. Steering is an explicit action, so
/// typing ahead never lands mid-turn by accident.
#[gpui::test]
async fn test_enter_queues_while_generating_even_when_the_agent_can_steer(cx: &mut TestAppContext) {
    init_test(cx);

    let connection = StubAgentConnection::new().with_supports_steering();
    let (conversation_view, cx) =
        setup_conversation_view(StubAgentServer::new(connection.clone()), cx).await;

    let message_editor = message_editor(&conversation_view, cx);
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_text("first", window, cx);
    });

    let thread_view = active_thread(&conversation_view, cx);
    thread_view.update_in(cx, |view, window, cx| view.send(window, cx));
    cx.run_until_parked();

    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_text("second", window, cx);
    });
    thread_view.update_in(cx, |view, window, cx| view.send(window, cx));
    cx.run_until_parked();

    assert_eq!(
        connection.steer_count(),
        0,
        "Sending while a turn runs must hold the message, not steer it into the turn"
    );
    thread_view.read_with(cx, |view, cx| {
        assert_eq!(view.thread.read(cx).status(), ThreadStatus::Generating);
        assert_eq!(view.local_queued_messages.len(), 1);
    });
    assert!(message_editor.read_with(cx, |editor, cx| editor.is_empty(cx)));
}

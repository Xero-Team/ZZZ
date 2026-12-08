//! Whether a tool call's card is open, and what opens or closes it.

use super::tests::{
    StubAgentServer, active_thread, init_test, message_editor, setup_conversation_view,
};
use super::*;
use acp_thread::StubAgentConnection;
use gpui::TestAppContext;
use settings::ToolCallDisplay;

/// ACP servers such as opencode report a shell command's output as text
/// content instead of creating a terminal, so the card itself is the only
/// place that output can appear. While the command runs, that card is open.
#[gpui::test]
async fn test_running_tool_call_text_output_is_visible_by_default(cx: &mut TestAppContext) {
    init_test(cx);

    let shell_tool_call_id = acp::ToolCallId::new("shell-1");
    let shell_tool_call = acp::ToolCall::new(shell_tool_call_id.clone(), "Run `ls`")
        .kind(acp::ToolKind::Execute)
        .status(acp::ToolCallStatus::InProgress)
        .content(vec!["file.txt".into()]);

    let connection = StubAgentConnection::new();
    connection.set_next_prompt_updates(vec![acp::SessionUpdate::ToolCall(shell_tool_call)]);

    let (conversation_view, cx) =
        setup_conversation_view(StubAgentServer::new(connection), cx).await;

    let message_editor = message_editor(&conversation_view, cx);
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_text("List the files", window, cx);
    });

    active_thread(&conversation_view, cx).update_in(cx, |view, window, cx| view.send(window, cx));
    cx.run_until_parked();

    active_thread(&conversation_view, cx).read_with(cx, |view, cx| {
        let shell_tool_call = view
            .thread
            .read(cx)
            .entries()
            .iter()
            .find_map(|entry| match entry {
                AgentThreadEntry::ToolCall(tool_call) if tool_call.id == shell_tool_call_id => {
                    Some(tool_call)
                }
                _ => None,
            })
            .expect("expected the execute tool call");
        assert!(
            view.is_tool_call_output_visible(shell_tool_call, cx),
            "a running command's text output should be expanded"
        );
    });
}

/// The card folds away once the command finishes, and a click on it wins over
/// that default from then on.
#[gpui::test]
async fn test_finished_tool_call_output_folds_away_until_the_user_opens_it(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let shell_tool_call_id = acp::ToolCallId::new("shell-1");
    let shell_tool_call = acp::ToolCall::new(shell_tool_call_id.clone(), "Run `ls`")
        .kind(acp::ToolKind::Execute)
        .status(acp::ToolCallStatus::Completed)
        .content(vec!["file.txt".into()]);

    let connection = StubAgentConnection::new();
    connection.set_next_prompt_updates(vec![acp::SessionUpdate::ToolCall(shell_tool_call)]);

    let (conversation_view, cx) =
        setup_conversation_view(StubAgentServer::new(connection), cx).await;

    let message_editor = message_editor(&conversation_view, cx);
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_text("List the files", window, cx);
    });

    active_thread(&conversation_view, cx).update_in(cx, |view, window, cx| view.send(window, cx));
    cx.run_until_parked();

    let is_visible = |cx: &mut TestAppContext| {
        active_thread(&conversation_view, cx).read_with(cx, |view, cx| {
            let tool_call = view
                .thread
                .read(cx)
                .entries()
                .iter()
                .find_map(|entry| match entry {
                    AgentThreadEntry::ToolCall(tool_call) if tool_call.id == shell_tool_call_id => {
                        Some(tool_call)
                    }
                    _ => None,
                })
                .expect("expected the execute tool call");
            view.is_tool_call_output_visible(tool_call, cx)
        })
    };

    assert!(
        !is_visible(cx),
        "a finished command's output should be folded away"
    );

    conversation_view.update(cx, |view, cx| {
        view.expand_tool_call(shell_tool_call_id.clone(), cx)
    });
    assert!(
        is_visible(cx),
        "opening a finished command's card should show its output"
    );
}

/// `tool_call_display: always_expanded` keeps finished output on screen, which
/// is what `expand_terminal_card: true` used to mean.
#[gpui::test]
async fn test_always_expanded_keeps_finished_tool_call_output_visible(cx: &mut TestAppContext) {
    init_test(cx);

    let shell_tool_call_id = acp::ToolCallId::new("shell-1");
    let shell_tool_call = acp::ToolCall::new(shell_tool_call_id.clone(), "Run `ls`")
        .kind(acp::ToolKind::Execute)
        .status(acp::ToolCallStatus::Completed)
        .content(vec!["file.txt".into()]);

    let connection = StubAgentConnection::new();
    connection.set_next_prompt_updates(vec![acp::SessionUpdate::ToolCall(shell_tool_call)]);

    let (conversation_view, cx) =
        setup_conversation_view(StubAgentServer::new(connection), cx).await;

    cx.update(|_window, cx| {
        AgentSettings::override_global(
            AgentSettings {
                tool_call_display: ToolCallDisplay::AlwaysExpanded,
                ..AgentSettings::get_global(cx).clone()
            },
            cx,
        );
    });

    let message_editor = message_editor(&conversation_view, cx);
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_text("List the files", window, cx);
    });

    active_thread(&conversation_view, cx).update_in(cx, |view, window, cx| view.send(window, cx));
    cx.run_until_parked();

    active_thread(&conversation_view, cx).read_with(cx, |view, cx| {
        let shell_tool_call = view
            .thread
            .read(cx)
            .entries()
            .iter()
            .find_map(|entry| match entry {
                AgentThreadEntry::ToolCall(tool_call) if tool_call.id == shell_tool_call_id => {
                    Some(tool_call)
                }
                _ => None,
            })
            .expect("expected the execute tool call");
        assert!(
            view.is_tool_call_output_visible(shell_tool_call, cx),
            "always_expanded should keep a finished command's output visible"
        );
    });
}

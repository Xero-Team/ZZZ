//! Tests for how a tool call's text output is fenced and cleaned up.

use super::acp_thread_tests::init_test;
use super::tool_output::strip_escape_sequences;
use super::*;
use gpui::TestAppContext;
use std::sync::Arc;

#[test]
fn strips_terminal_escape_sequences() {
    assert_eq!(strip_escape_sequences("plain"), "plain");
    assert_eq!(strip_escape_sequences("\u{1b}[31mred\u{1b}[0m"), "red");
    assert_eq!(strip_escape_sequences("\u{1b}[2Krewritten"), "rewritten");
    assert_eq!(
        strip_escape_sequences("\u{1b}]8;;https://example.com\u{1b}\\link\u{1b}]8;;\u{1b}\\"),
        "link"
    );
    assert_eq!(strip_escape_sequences("\u{1b}]0;title\u{7}after"), "after");
}

#[gpui::test]
async fn test_execute_tool_call_output_is_fenced_as_shell(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("exec-1", "ls -la")
                .kind(acp::ToolKind::Execute)
                .status(acp::ToolCallStatus::Completed)
                .content(vec!["# heading-shaped\n* bullet-shaped\n".into()]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("execute tool call should build");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```bash\n# heading-shaped\n* bullet-shaped\n\n```\n"
        );
    });
}

#[gpui::test]
async fn test_execute_tool_call_output_drops_terminal_escape_sequences(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("exec-1", "cargo build")
                .kind(acp::ToolKind::Execute)
                .status(acp::ToolCallStatus::Completed)
                .content(vec![
                    "\u{1b}[32m   Compiling\u{1b}[0m zzz v0.1.0\n\u{1b}[1;31merror\u{1b}[0m: oh no\n"
                        .into(),
                ]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("execute tool call should build");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```bash\n   Compiling zzz v0.1.0\nerror: oh no\n\n```\n"
        );
    });
}

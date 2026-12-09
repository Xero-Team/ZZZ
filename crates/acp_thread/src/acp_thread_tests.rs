use std::assert_matches;

use super::*;
use anyhow::anyhow;
use futures::stream::StreamExt as _;
use futures::{channel::mpsc, future::LocalBoxFuture, select};
use gpui::{App, AsyncApp, TestAppContext, WeakEntity};
use indoc::indoc;
use project::{AgentId, FakeFs, Fs, RemoveOptions};
use rand::{distr, prelude::*};
use serde_json::json;
use settings::SettingsStore;
use std::{
    any::Any,
    cell::RefCell,
    path::Path,
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    time::Duration,
};
use util::{path, path_list::PathList};

#[test]
fn sandbox_authorization_details_round_trip_through_meta() {
    let details = SandboxAuthorizationDetails {
        network: true,
        allow_fs_write_all: false,
        unsandboxed: false,
        write_paths: vec![PathBuf::from("/tmp/build"), PathBuf::from("/tmp/cache")],
    };

    let meta = Some(meta_with_sandbox_authorization(details.clone()));

    assert_eq!(
        sandbox_authorization_details_from_meta(&meta),
        Some(details)
    );
}

#[test]
fn sandbox_permission_ids_round_trip() {
    for permission in [
        SandboxPermission::AllowOnce,
        SandboxPermission::AllowThread,
        SandboxPermission::AllowAlways,
        SandboxPermission::Deny,
    ] {
        assert_eq!(
            SandboxPermission::from_id(permission.as_id()),
            Some(permission)
        );
    }
}

pub(super) fn init_test(cx: &mut TestAppContext) {
    env_logger::try_init().ok();
    cx.update(|cx| {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
    });
}

#[gpui::test]
async fn test_terminal_output_buffered_before_created_renders(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(
                project,
                PathList::new(&[std::path::Path::new(path!("/test"))]),
                cx,
            )
        })
        .await
        .unwrap();

    let terminal_id = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());

    // Send Output BEFORE Created - should be buffered by acp_thread
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id.clone(),
                data: b"hello buffered".to_vec(),
            },
            cx,
        );
    });

    // Create a display-only terminal and then send Created
    let lower = cx.new(|cx| {
        let builder = ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap();
        builder.subscribe(cx)
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id.clone(),
                label: "Buffered Test".to_string(),
                cwd: None,
                output_byte_limit: None,
                terminal: lower.clone(),
            },
            cx,
        );
    });

    // After Created, buffered Output should have been flushed into the renderer
    let content = thread.read_with(cx, |thread, cx| {
        let term = thread.terminal(terminal_id.clone()).unwrap();
        term.read_with(cx, |t, cx| t.inner().read(cx).get_content())
    });

    assert!(
        content.contains("hello buffered"),
        "expected buffered output to render, got: {content}"
    );
}

#[gpui::test]
async fn test_terminal_exit_preserves_visible_scrollback(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(
                project,
                PathList::new(&[std::path::Path::new(path!("/test"))]),
                cx,
            )
        })
        .await
        .unwrap();

    let terminal_id = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());
    let lower = cx.new(|cx| {
        ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap()
        .subscribe(cx)
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id.clone(),
                label: "Buffered Test".to_string(),
                cwd: None,
                output_byte_limit: None,
                terminal: lower.clone(),
            },
            cx,
        );
    });

    let mut output = String::new();
    for line in 0..15_000 {
        output.push_str(&format!("line {line}\n"));
    }

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id.clone(),
                data: output.into_bytes(),
            },
            cx,
        );
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Exit {
                terminal_id: terminal_id.clone(),
                status: acp::TerminalExitStatus::new().exit_code(0),
            },
            cx,
        );
    });

    let content = thread.read_with(cx, |thread, cx| {
        let term = thread.terminal(terminal_id).unwrap();
        term.read_with(cx, |term, cx| term.inner().read(cx).get_content())
    });

    assert!(
        content.contains("line 14999"),
        "expected output to remain visible after terminal exit, got: {content}"
    );
}

#[gpui::test]
async fn test_terminal_output_and_exit_buffered_before_created(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(
                project,
                PathList::new(&[std::path::Path::new(path!("/test"))]),
                cx,
            )
        })
        .await
        .unwrap();

    let terminal_id = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());

    // Send Output BEFORE Created
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id.clone(),
                data: b"pre-exit data".to_vec(),
            },
            cx,
        );
    });

    // Send Exit BEFORE Created
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Exit {
                terminal_id: terminal_id.clone(),
                status: acp::TerminalExitStatus::new().exit_code(0),
            },
            cx,
        );
    });

    // Now create a display-only lower-level terminal and send Created
    let lower = cx.new(|cx| {
        let builder = ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap();
        builder.subscribe(cx)
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id.clone(),
                label: "Buffered Exit Test".to_string(),
                cwd: None,
                output_byte_limit: None,
                terminal: lower.clone(),
            },
            cx,
        );
    });

    // Output should be present after Created (flushed from buffer)
    let content = thread.read_with(cx, |thread, cx| {
        let term = thread.terminal(terminal_id.clone()).unwrap();
        term.read_with(cx, |t, cx| t.inner().read(cx).get_content())
    });

    assert!(
        content.contains("pre-exit data"),
        "expected pre-exit data to render, got: {content}"
    );
}

/// Test that killing a terminal via Terminal::kill properly:
/// 1. Causes wait_for_exit to complete (doesn't hang forever)
/// 2. The underlying terminal still has the output that was written before the kill
///
/// This test verifies that the fix to kill_active_task (which now also kills
/// the shell process in addition to the foreground process) properly allows
/// wait_for_exit to complete instead of hanging indefinitely.
#[cfg(unix)]
#[gpui::test]
async fn test_terminal_kill_allows_wait_for_exit_to_complete(cx: &mut gpui::TestAppContext) {
    use std::collections::HashMap;
    use task::Shell;
    use util::shell_builder::ShellBuilder;

    init_test(cx);
    cx.executor().allow_parking();

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(
                project.clone(),
                PathList::new(&[Path::new(path!("/test"))]),
                cx,
            )
        })
        .await
        .unwrap();

    let terminal_id = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());

    // Create a real PTY terminal with a running task so kill_active_task exercises
    // the process termination and completion paths.
    let (completion_tx, completion_rx) = async_channel::bounded(1);
    let task_state = ::terminal::TaskState {
        status: ::terminal::TaskStatus::Running,
        completion_rx,
        spawned_task: task::SpawnInTerminal::default(),
    };
    let (program, args) = ShellBuilder::new(&Shell::Program("/bin/sh".to_owned()), false)
        .non_interactive()
        .build(Some("sleep 60".to_owned()), &[]);

    let builder = cx
        .update(|cx| {
            ::terminal::TerminalBuilder::new(
                None,
                Some(task_state),
                task::Shell::WithArguments {
                    program,
                    args,
                    title_override: None,
                },
                HashMap::default(),
                ::terminal::terminal_settings::CursorShape::default(),
                ::terminal::terminal_settings::AlternateScroll::On,
                None,
                vec![],
                Duration::ZERO,
                false,
                0,
                Some(completion_tx),
                cx,
                vec![],
                PathStyle::local(),
            )
        })
        .await
        .unwrap();

    let lower_terminal = cx.new(|cx| builder.subscribe(cx));

    // Seed the terminal buffer directly so this test does not depend on a PTY
    // reader thread being scheduled before the timeout.
    lower_terminal.update(cx, |terminal, cx| {
        terminal.write_output(b"output_before_kill\r\n", cx);
    });

    // Create the acp_thread Terminal wrapper
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id.clone(),
                label: "sleep 60".to_string(),
                cwd: None,
                output_byte_limit: None,
                terminal: lower_terminal.clone(),
            },
            cx,
        );
    });

    // Get the acp_thread Terminal and kill it
    let wait_for_exit = thread.update(cx, |thread, cx| {
        let term = thread.terminals.get(&terminal_id).unwrap();
        let wait_for_exit = term.read(cx).wait_for_exit();
        term.update(cx, |term, cx| {
            term.kill(cx);
        });
        wait_for_exit
    });

    // KEY ASSERTION: wait_for_exit should complete within a reasonable time (not hang).
    // Before the fix to kill_active_task, this would hang forever because
    // only the foreground process was killed, not the shell, so the PTY
    // child never exited and wait_for_completed_task never completed.
    let exit_result = futures::select! {
        result = futures::FutureExt::fuse(wait_for_exit) => Some(result),
        _ = futures::FutureExt::fuse(cx.background_executor.timer(Duration::from_secs(5))) => None,
    };

    assert!(
        exit_result.is_some(),
        "wait_for_exit should complete after kill, but it timed out. \
            This indicates kill_active_task is not properly killing the shell process."
    );

    // Give the system a chance to process any pending updates
    cx.run_until_parked();

    // Verify that the underlying terminal still has the output that was
    // written before the kill. This verifies that killing doesn't lose output.
    let inner_content = thread.read_with(cx, |thread, cx| {
        let term = thread.terminals.get(&terminal_id).unwrap();
        term.read(cx).inner().read(cx).get_content()
    });

    assert!(
        inner_content.contains("output_before_kill"),
        "Underlying terminal should contain output from before kill, got: {}",
        inner_content
    );
}

#[gpui::test]
async fn test_push_user_content_block(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Test creating a new user message
    thread.update(cx, |thread, cx| {
        thread.push_user_content_block(None, "Hello, ".into(), cx);
    });

    thread.update(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 1);
        if let AgentThreadEntry::UserMessage(user_msg) = &thread.entries[0] {
            assert_eq!(user_msg.id, None);
            assert_eq!(user_msg.protocol_id, None);
            assert!(!user_msg.is_optimistic);
            assert_eq!(user_msg.content.to_markdown(cx), "Hello, ");
        } else {
            panic!("Expected UserMessage");
        }
    });

    // Test appending to existing user message
    let message_1_id = UserMessageId::new();
    thread.update(cx, |thread, cx| {
        thread.push_user_content_block(Some(message_1_id.clone()), "world!".into(), cx);
    });

    thread.update(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 1);
        if let AgentThreadEntry::UserMessage(user_msg) = &thread.entries[0] {
            assert_eq!(user_msg.id, Some(message_1_id));
            assert_eq!(user_msg.protocol_id, None);
            assert!(user_msg.is_optimistic);
            assert_eq!(user_msg.content.to_markdown(cx), "Hello, world!");
        } else {
            panic!("Expected UserMessage");
        }
    });

    // Test creating new user message after assistant message
    thread.update(cx, |thread, cx| {
        thread.push_assistant_content_block("Assistant response".into(), false, cx);
    });

    let message_2_id = UserMessageId::new();
    thread.update(cx, |thread, cx| {
        thread.push_user_content_block(Some(message_2_id.clone()), "New user message".into(), cx);
    });

    thread.update(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 3);
        if let AgentThreadEntry::UserMessage(user_msg) = &thread.entries[2] {
            assert_eq!(user_msg.id, Some(message_2_id));
            assert_eq!(user_msg.protocol_id, None);
            assert!(user_msg.is_optimistic);
            assert_eq!(user_msg.content.to_markdown(cx), "New user message");
        } else {
            panic!("Expected UserMessage at index 2");
        }
    });
}

#[gpui::test]
async fn test_user_message_chunks_use_protocol_message_id_boundaries(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("First ".into()).message_id("msg_user_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("message".into()).message_id("msg_user_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("Second message".into()).message_id("msg_user_2"),
                ),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 2);

        let AgentThreadEntry::UserMessage(first_message) = &thread.entries[0] else {
            panic!("expected first entry to be a user message");
        };
        assert_eq!(first_message.id, None);
        assert_eq!(first_message.protocol_id.as_deref(), Some("msg_user_1"));
        assert!(!first_message.is_optimistic);
        assert_eq!(first_message.content.to_markdown(cx), "First message");

        let AgentThreadEntry::UserMessage(second_message) = &thread.entries[1] else {
            panic!("expected second entry to be a user message");
        };
        assert_eq!(second_message.id, None);
        assert_eq!(second_message.protocol_id.as_deref(), Some("msg_user_2"));
        assert!(!second_message.is_optimistic);
        assert_eq!(second_message.content.to_markdown(cx), "Second message");
    });
}

#[gpui::test]
async fn test_echoed_user_chunk_does_not_duplicate_optimistic_message(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread.push_user_content_block_with_protocol_id(None, true, None, "Echo".into(), false, cx);
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("Echo".into()).message_id("msg_user_3"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("Echo".into()).message_id("msg_user_3"),
                ),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 1);
        let AgentThreadEntry::UserMessage(message) = &thread.entries[0] else {
            panic!("expected first entry to be a user message");
        };
        assert_eq!(message.id, None);
        assert_eq!(message.protocol_id.as_deref(), Some("msg_user_3"));
        assert!(message.is_optimistic);
        assert_eq!(message.content.to_markdown(cx), "Echo");
        assert_eq!(message.chunks, vec![acp::ContentBlock::from("Echo")]);
    });
}

#[gpui::test]
async fn test_protocol_user_chunk_does_not_merge_into_optimistic_prompt(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread.push_user_content_block_with_protocol_id(
            None,
            true,
            None,
            "Typed prompt".into(),
            false,
            cx,
        );
        thread
            .handle_session_update(
                acp::SessionUpdate::UserMessageChunk(
                    acp::ContentChunk::new("Agent user chunk".into())
                        .message_id("agent_user_chunk"),
                ),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 2);

        let AgentThreadEntry::UserMessage(optimistic_message) = &thread.entries[0] else {
            panic!("expected first entry to be optimistic user message");
        };
        assert!(optimistic_message.is_optimistic);
        assert_eq!(optimistic_message.protocol_id, None);
        assert_eq!(optimistic_message.content.to_markdown(cx), "Typed prompt");

        let AgentThreadEntry::UserMessage(agent_message) = &thread.entries[1] else {
            panic!("expected second entry to be protocol user chunk");
        };
        assert!(!agent_message.is_optimistic);
        assert_eq!(
            agent_message.protocol_id.as_deref(),
            Some("agent_user_chunk")
        );
        assert_eq!(agent_message.content.to_markdown(cx), "Agent user chunk");
    });
}

#[gpui::test]
async fn test_assistant_chunks_use_protocol_message_id_boundaries(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentThoughtChunk(
                    acp::ContentChunk::new("Thinking ".into()).message_id("msg_thought_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentThoughtChunk(
                    acp::ContentChunk::new("hard".into()).message_id("msg_thought_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentThoughtChunk(
                    acp::ContentChunk::new("A separate thought".into()).message_id("msg_thought_2"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentMessageChunk(
                    acp::ContentChunk::new("Answer ".into()).message_id("msg_agent_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentMessageChunk(
                    acp::ContentChunk::new("done".into()).message_id("msg_agent_1"),
                ),
                cx,
            )
            .unwrap();
        thread
            .handle_session_update(
                acp::SessionUpdate::AgentMessageChunk(
                    acp::ContentChunk::new("Follow-up".into()).message_id("msg_agent_2"),
                ),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, cx| {
        assert_eq!(thread.entries.len(), 1);

        let AgentThreadEntry::AssistantMessage(message) = &thread.entries[0] else {
            panic!("expected assistant entry");
        };
        assert_eq!(message.chunks.len(), 4);

        let AssistantMessageChunk::Thought { id, block } = &message.chunks[0] else {
            panic!("expected first chunk to be a thought");
        };
        assert_eq!(block.to_markdown(cx), "Thinking hard");
        assert_eq!(id.as_deref(), Some("msg_thought_1"));

        let AssistantMessageChunk::Thought { id, block } = &message.chunks[1] else {
            panic!("expected second chunk to be a thought");
        };
        assert_eq!(block.to_markdown(cx), "A separate thought");
        assert_eq!(id.as_deref(), Some("msg_thought_2"));

        let AssistantMessageChunk::Message { id, block } = &message.chunks[2] else {
            panic!("expected third chunk to be a message");
        };
        assert_eq!(block.to_markdown(cx), "Answer done");
        assert_eq!(id.as_deref(), Some("msg_agent_1"));

        let AssistantMessageChunk::Message { id, block } = &message.chunks[3] else {
            panic!("expected fourth chunk to be a message");
        };
        assert_eq!(block.to_markdown(cx), "Follow-up");
        assert_eq!(id.as_deref(), Some("msg_agent_2"));
    });
}

#[gpui::test]
async fn test_thinking_concatenation(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(
        FakeAgentConnection::new().on_user_message(|_, thread, mut cx| {
            async move {
                thread.update(&mut cx, |thread, cx| {
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::AgentThoughtChunk(acp::ContentChunk::new(
                                "Thinking ".into(),
                            )),
                            cx,
                        )
                        .unwrap();
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::AgentThoughtChunk(acp::ContentChunk::new(
                                "hard!".into(),
                            )),
                            cx,
                        )
                        .unwrap();
                })?;
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }),
    );

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread
        .update(cx, |thread, cx| thread.send_raw("Hello from ZZZ!", cx))
        .await
        .unwrap();

    let output = thread.read_with(cx, |thread, cx| thread.to_markdown(cx));
    assert_eq!(
        output,
        indoc! {r#"
            ## User

            Hello from ZZZ!

            ## Assistant

            <thinking>
            Thinking hard!
            </thinking>

            "#}
    );
}

#[gpui::test]
async fn test_ignore_echoed_user_message_chunks_during_active_turn(cx: &mut gpui::TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new().on_user_message(
        |request, thread, mut cx| {
            async move {
                let prompt = request.prompt.first().cloned().unwrap_or_else(|| "".into());

                thread.update(&mut cx, |thread, cx| {
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::UserMessageChunk(acp::ContentChunk::new(prompt)),
                            cx,
                        )
                        .unwrap();
                })?;

                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        },
    ));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread
        .update(cx, |thread, cx| thread.send_raw("Hello from ZZZ!", cx))
        .await
        .unwrap();

    let output = thread.read_with(cx, |thread, cx| thread.to_markdown(cx));
    assert_eq!(output.matches("Hello from ZZZ!").count(), 1);
}

#[gpui::test]
async fn test_edits_concurrently_to_user(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/tmp"), json!({"foo": "one\ntwo\nthree\n"}))
        .await;
    let project = Project::test(fs.clone(), [], cx).await;
    let (read_file_tx, read_file_rx) = oneshot::channel::<()>();
    let read_file_tx = Rc::new(RefCell::new(Some(read_file_tx)));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message(
        move |_, thread, mut cx| {
            let read_file_tx = read_file_tx.clone();
            async move {
                let content = thread
                    .update(&mut cx, |thread, cx| {
                        thread.read_text_file(path!("/tmp/foo").into(), None, None, false, cx)
                    })
                    .unwrap()
                    .await
                    .unwrap();
                assert_eq!(content, "one\ntwo\nthree\n");
                read_file_tx.take().unwrap().send(()).unwrap();
                thread
                    .update(&mut cx, |thread, cx| {
                        thread.write_text_file(
                            path!("/tmp/foo").into(),
                            "one\ntwo\nthree\nfour\nfive\n".to_string(),
                            cx,
                        )
                    })
                    .unwrap()
                    .await
                    .unwrap();
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        },
    ));

    let (worktree, pathbuf) = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/tmp/foo"), true, cx)
        })
        .await
        .unwrap();
    let buffer = project
        .update(cx, |project, cx| {
            project.open_buffer((worktree.read(cx).id(), pathbuf), cx)
        })
        .await
        .unwrap();

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/tmp"))]), cx)
        })
        .await
        .unwrap();

    let request = thread.update(cx, |thread, cx| {
        thread.send_raw("Extend the count in /tmp/foo", cx)
    });
    read_file_rx.await.ok();
    buffer.update(cx, |buffer, cx| {
        buffer.edit([(0..0, "zero\n".to_string())], None, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        buffer.read_with(cx, |buffer, _| buffer.text()),
        "zero\none\ntwo\nthree\nfour\nfive\n"
    );
    assert_eq!(
        String::from_utf8(fs.read_file_sync(path!("/tmp/foo")).unwrap()).unwrap(),
        "zero\none\ntwo\nthree\nfour\nfive\n"
    );
    request.await.unwrap();
}

#[gpui::test]
async fn test_reading_from_line(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/tmp"), json!({"foo": "one\ntwo\nthree\nfour\n"}))
        .await;
    let project = Project::test(fs.clone(), [], cx).await;
    project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/tmp/foo"), true, cx)
        })
        .await
        .unwrap();

    let connection = Rc::new(FakeAgentConnection::new());

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/tmp"))]), cx)
        })
        .await
        .unwrap();

    // Whole file
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), None, None, false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "one\ntwo\nthree\nfour\n");

    // Only start line
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(3), None, false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "three\nfour\n");

    // Only limit
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), None, Some(2), false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "one\ntwo\n");

    // Range
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(2), Some(2), false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "two\nthree\n");

    // Invalid
    let err = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(6), Some(2), false, cx)
        })
        .await
        .unwrap_err();

    assert_eq!(
        err.to_string(),
        "Invalid params: \"Attempting to read beyond the end of the file, line 5:0\""
    );
}

#[gpui::test]
async fn test_reading_empty_file(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/tmp"), json!({"foo": ""})).await;
    let project = Project::test(fs.clone(), [], cx).await;
    project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/tmp/foo"), true, cx)
        })
        .await
        .unwrap();

    let connection = Rc::new(FakeAgentConnection::new());

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/tmp"))]), cx)
        })
        .await
        .unwrap();

    // Whole file
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), None, None, false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "");

    // Only start line
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(1), None, false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "");

    // Only limit
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), None, Some(2), false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "");

    // Range
    let content = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(1), Some(1), false, cx)
        })
        .await
        .unwrap();

    assert_eq!(content, "");

    // Invalid
    let err = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/tmp/foo").into(), Some(5), Some(2), false, cx)
        })
        .await
        .unwrap_err();

    assert_eq!(
        err.to_string(),
        "Invalid params: \"Attempting to read beyond the end of the file, line 1:0\""
    );
}
#[gpui::test]
async fn test_reading_non_existing_file(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/tmp"), json!({})).await;
    let project = Project::test(fs.clone(), [], cx).await;
    project
        .update(cx, |project, cx| {
            project.find_or_create_worktree(path!("/tmp"), true, cx)
        })
        .await
        .unwrap();

    let connection = Rc::new(FakeAgentConnection::new());

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/tmp"))]), cx)
        })
        .await
        .unwrap();

    // Out of project file
    let err = thread
        .update(cx, |thread, cx| {
            thread.read_text_file(path!("/foo").into(), None, None, false, cx)
        })
        .await
        .unwrap_err();

    assert_eq!(err.code, acp::ErrorCode::ResourceNotFound);
}

#[gpui::test]
async fn test_succeeding_canceled_toolcall(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let id = acp::ToolCallId::new("test");

    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let id = id.clone();
        move |_, thread, mut cx| {
            let id = id.clone();
            async move {
                thread
                    .update(&mut cx, |thread, cx| {
                        thread.handle_session_update(
                            acp::SessionUpdate::ToolCall(
                                acp::ToolCall::new(id.clone(), "Label")
                                    .kind(acp::ToolKind::Fetch)
                                    .status(acp::ToolCallStatus::InProgress),
                            ),
                            cx,
                        )
                    })
                    .unwrap()
                    .unwrap();
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let request = thread.update(cx, |thread, cx| {
        thread.send_raw("Fetch https://example.com", cx)
    });

    run_until_first_tool_call(&thread, cx).await;

    thread.read_with(cx, |thread, _| {
        assert_matches!(
            thread.entries[1],
            AgentThreadEntry::ToolCall(ToolCall {
                status: ToolCallStatus::InProgress,
                ..
            })
        );
    });

    thread.update(cx, |thread, cx| thread.cancel(cx)).await;

    thread.read_with(cx, |thread, _| {
        assert_matches!(
            &thread.entries[1],
            AgentThreadEntry::ToolCall(ToolCall {
                status: ToolCallStatus::Canceled,
                ..
            })
        );
    });

    thread
        .update(cx, |thread, cx| {
            thread.handle_session_update(
                acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
                    id,
                    acp::ToolCallUpdateFields::new().status(acp::ToolCallStatus::Completed),
                )),
                cx,
            )
        })
        .unwrap();

    request.await.unwrap();

    thread.read_with(cx, |thread, _| {
        assert_matches!(
            thread.entries[1],
            AgentThreadEntry::ToolCall(ToolCall {
                status: ToolCallStatus::Completed,
                ..
            })
        );
    });
}

#[test]
fn text_resource_markdown_uses_mime_type_for_code_blocks() {
    let shell = acp::TextResourceContents::new("echo 'hello from exec test'", "tool://preview")
        .mime_type("text/x-shellscript".to_string());
    assert_eq!(
        ContentBlock::text_resource_markdown(&shell),
        "```sh\necho 'hello from exec test'\n```"
    );

    let markdown = acp::TextResourceContents::new("**approval** requested", "tool://preview")
        .mime_type("text/markdown".to_string());
    assert_eq!(
        ContentBlock::text_resource_markdown(&markdown),
        "**approval** requested"
    );

    let plain = acp::TextResourceContents::new("plain preview", "tool://preview")
        .mime_type("text/plain".to_string());
    assert_eq!(
        ContentBlock::text_resource_markdown(&plain),
        "```\nplain preview\n```"
    );

    let cpp = acp::TextResourceContents::new("int main() {}", "tool://preview")
        .mime_type("text/x-c++; charset=utf-8".to_string());
    assert_eq!(
        ContentBlock::text_resource_markdown(&cpp),
        "```cpp\nint main() {}\n```"
    );

    let untyped = acp::TextResourceContents::new("# plain preview", "tool://preview");
    assert_eq!(
        ContentBlock::text_resource_markdown(&untyped),
        "```\n# plain preview\n```"
    );
}

#[gpui::test]
async fn test_tool_call_content_preserves_embedded_text_resource(cx: &mut gpui::TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let content = acp::ContentBlock::Resource(acp::EmbeddedResource::new(
            acp::EmbeddedResourceResource::TextResourceContents(
                acp::TextResourceContents::new("echo 'hello from exec test'", "tool://preview")
                    .mime_type("text/x-shellscript".to_string()),
            ),
        ));

        let block = ContentBlock::new_tool_call_content(
            content,
            &language_registry,
            PathStyle::local(),
            cx,
        );

        let ContentBlock::EmbeddedResource { resource, markdown } = &block else {
            panic!("expected embedded resource block, got {block:?}");
        };
        match &resource.resource {
            acp::EmbeddedResourceResource::TextResourceContents(text) => {
                assert_eq!(text.text, "echo 'hello from exec test'");
                assert_eq!(text.uri, "tool://preview");
                assert_eq!(text.mime_type.as_deref(), Some("text/x-shellscript"));
            }
            other => panic!("expected text resource contents, got {other:?}"),
        }

        let markdown = markdown
            .as_ref()
            .expect("text resources should have renderable markdown")
            .read(cx)
            .source()
            .to_string();
        assert_eq!(markdown, "```sh\necho 'hello from exec test'\n```");
        assert_eq!(
            block.to_markdown(cx),
            "```sh\necho 'hello from exec test'\n```"
        );
        assert_eq!(block.text_content(cx), Some("echo 'hello from exec test'"));

        let untyped = ContentBlock::new_tool_call_content(
            acp::ContentBlock::Resource(acp::EmbeddedResource::new(
                acp::EmbeddedResourceResource::TextResourceContents(
                    acp::TextResourceContents::new("# plain preview", "tool://preview"),
                ),
            )),
            &language_registry,
            PathStyle::local(),
            cx,
        );
        assert_eq!(untyped.to_markdown(cx), "```\n# plain preview\n```");
        assert_eq!(untyped.text_content(cx), Some("# plain preview"));
    });
}

#[gpui::test]
async fn test_read_tool_call_output_is_fenced_with_file_path(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("read-1", "Read file README.md")
                .kind(acp::ToolKind::Read)
                .status(acp::ToolCallStatus::Completed)
                .content(vec!["     1\t# Title\n     2\tbody\n".into()])
                .locations(vec![acp::ToolCallLocation::new("/test/README.md")]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("read tool call should build");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```/test/README.md\n     1\t# Title\n     2\tbody\n\n```\n"
        );
    });
}

#[gpui::test]
async fn test_read_tool_call_output_falls_back_to_raw_input_path(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("read-1", "Read file")
                .kind(acp::ToolKind::Read)
                .status(acp::ToolCallStatus::Completed)
                .raw_input(json!({"path": "src/main.rs"}))
                .content(vec!["fn main() {}".into()]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("read tool call should build");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```src/main.rs\nfn main() {}\n```\n"
        );
    });
}

#[gpui::test]
async fn test_non_read_tool_call_output_is_not_fenced(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("fetch-1", "Fetch https://example.com")
                .kind(acp::ToolKind::Fetch)
                .status(acp::ToolCallStatus::Completed)
                .content(vec!["inappropriate content".into()])
                .locations(vec![acp::ToolCallLocation::new("/test/page.html")]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("fetch tool call should build");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "inappropriate content"
        );
    });
}

#[gpui::test]
async fn test_read_tool_call_output_keeps_its_own_code_fence(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("read-1", "Read file script.sh")
                .kind(acp::ToolKind::Read)
                .status(acp::ToolCallStatus::Completed)
                .content(vec!["```sh\nls\n```\n".into()])
                .locations(vec![acp::ToolCallLocation::new("/test/script.sh")]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("read tool call should build");

        assert_eq!(tool_call.content[0].to_markdown(cx), "```sh\nls\n```\n");
    });
}

#[gpui::test]
async fn test_read_tool_call_output_without_a_path_is_not_fenced(cx: &mut TestAppContext) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let tool_call = ToolCall::from_acp(
            acp::ToolCall::new("read-1", "Read file README.md")
                    .kind(acp::ToolKind::Read)
                    .status(acp::ToolCallStatus::Completed)
                    .content(vec!["# Title\n".into()])
                    // A bare file name carries no language for a fenced block to
                    // resolve, so the fence would only mislead.
                    .locations(vec![acp::ToolCallLocation::new("README.md")]),
            ToolCallStatus::Completed,
            language_registry,
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("read tool call should build");

        assert_eq!(tool_call.content[0].to_markdown(cx), "# Title\n");
    });
}

#[gpui::test]
async fn test_read_tool_call_update_fences_output_with_locations_from_the_same_update(
    cx: &mut TestAppContext,
) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let mut tool_call = ToolCall::from_acp(
            acp::ToolCall::new("read-1", "Read file main.rs")
                .kind(acp::ToolKind::Read)
                .status(acp::ToolCallStatus::Pending),
            ToolCallStatus::Pending,
            language_registry.clone(),
            PathStyle::local(),
            &HashMap::default(),
            cx,
        )
        .expect("read tool call should build");

        tool_call
            .update_fields(
                acp::ToolCallUpdateFields::new()
                    .content(vec!["     1\tfn main() {}\n".into()])
                    .locations(vec![acp::ToolCallLocation::new("/test/src/main.rs")]),
                None,
                language_registry,
                PathStyle::local(),
                &HashMap::default(),
                cx,
            )
            .expect("content update should apply");

        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```/test/src/main.rs\n     1\tfn main() {}\n\n```\n"
        );
    });
}

#[gpui::test]
async fn test_tool_call_content_renders_embedded_image_blob_resource(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
            let image_blob = acp::ContentBlock::Resource(acp::EmbeddedResource::new(
                acp::EmbeddedResourceResource::BlobResourceContents(
                    acp::BlobResourceContents::new(
                        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==",
                        "tool://preview.png",
                    )
                    .mime_type("image/png".to_string()),
                ),
            ));

            let block = ContentBlock::new_tool_call_content(
                image_blob,
                &language_registry,
                PathStyle::local(),
                cx,
            );

            let ContentBlock::Image { image, dimensions } = &block else {
                panic!("expected image block, got {block:?}");
            };
            assert_eq!(image.format(), gpui::ImageFormat::Png);
            assert_eq!(
                dimensions.as_ref().map(|size| (size.width, size.height)),
                Some((1, 1))
            );
            assert_eq!(block.to_markdown(cx), "`Image`");
            assert_eq!(block.text_content(cx), None);
        });
}

#[gpui::test]
async fn test_tool_call_content_falls_back_for_non_image_blob_resource(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx);
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));

    cx.update(|cx| {
        let archive_blob = acp::ContentBlock::Resource(acp::EmbeddedResource::new(
            acp::EmbeddedResourceResource::BlobResourceContents(
                acp::BlobResourceContents::new("not an image", "tool://archive.bin")
                    .mime_type("application/octet-stream".to_string()),
            ),
        ));

        let block = ContentBlock::new_tool_call_content(
            archive_blob,
            &language_registry,
            PathStyle::local(),
            cx,
        );

        let ContentBlock::EmbeddedResource { resource, markdown } = &block else {
            panic!("expected embedded resource block, got {block:?}");
        };
        assert!(markdown.is_none());
        match &resource.resource {
            acp::EmbeddedResourceResource::BlobResourceContents(blob) => {
                assert_eq!(blob.uri, "tool://archive.bin");
                assert_eq!(blob.mime_type.as_deref(), Some("application/octet-stream"));
            }
            other => panic!("expected blob resource contents, got {other:?}"),
        }
        assert_eq!(block.to_markdown(cx), "tool://archive.bin");
        assert_eq!(block.text_content(cx), None);

        let invalid_image_blob = acp::ContentBlock::Resource(acp::EmbeddedResource::new(
            acp::EmbeddedResourceResource::BlobResourceContents(
                acp::BlobResourceContents::new("not-base64", "tool://preview.png")
                    .mime_type("image/png".to_string()),
            ),
        ));
        let invalid = ContentBlock::new_tool_call_content(
            invalid_image_blob,
            &language_registry,
            PathStyle::local(),
            cx,
        );
        let ContentBlock::EmbeddedResource { resource, markdown } = &invalid else {
            panic!("expected embedded resource block, got {invalid:?}");
        };
        assert!(markdown.is_none());
        assert_eq!(
            ContentBlock::embedded_resource_label(resource),
            "tool://preview.png"
        );
        assert_eq!(invalid.to_markdown(cx), "tool://preview.png");
    });
}

#[gpui::test]
async fn test_no_pending_edits_if_tool_calls_are_completed(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(path!("/test"), json!({})).await;
    let project = Project::test(fs, [path!("/test").as_ref()], cx).await;

    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        move |_, thread, mut cx| {
            async move {
                thread
                    .update(&mut cx, |thread, cx| {
                        thread.handle_session_update(
                            acp::SessionUpdate::ToolCall(
                                acp::ToolCall::new("test", "Label")
                                    .kind(acp::ToolKind::Edit)
                                    .status(acp::ToolCallStatus::Completed)
                                    .content(vec![acp::ToolCallContent::Diff(acp::Diff::new(
                                        "/test/test.txt",
                                        "foo",
                                    ))]),
                            ),
                            cx,
                        )
                    })
                    .unwrap()
                    .unwrap();
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["Hi".into()], cx)))
        .await
        .unwrap();

    assert!(cx.read(|cx| !thread.read(cx).has_pending_edit_tool_calls()));
}

#[gpui::test]
async fn test_tool_call_location_resolves_external_file(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/tmp/skills/test-skill"),
        json!({ "SKILL.md": "skill body\nsecond line" }),
    )
    .await;
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/project"))]), cx)
        })
        .await
        .unwrap();

    let skill_path = std::path::PathBuf::from(path!("/tmp/skills/test-skill/SKILL.md"));
    thread
        .update(cx, |thread, cx| {
            thread.handle_session_update(
                acp::SessionUpdate::ToolCall(
                    acp::ToolCall::new("write_file", "Write SKILL.md")
                        .kind(acp::ToolKind::Edit)
                        .status(acp::ToolCallStatus::Completed)
                        .locations(vec![acp::ToolCallLocation::new(skill_path.clone()).line(2)]),
                ),
                cx,
            )
        })
        .unwrap();

    cx.run_until_parked();

    thread.read_with(cx, |thread, cx| {
        let (tool_call_location, agent_location) = thread.entries[0]
            .location(0)
            .expect("external tool-call location");
        assert_eq!(tool_call_location.path, skill_path);

        let agent_location = agent_location.expect("external tool-call location should resolve");
        let buffer = agent_location
            .buffer
            .upgrade()
            .expect("resolved location should keep an open buffer");
        assert_eq!(buffer.read(cx).text(), "skill body\nsecond line");
        // ACP numbers lines from 1, so line 2 is the buffer's second row.
        assert_eq!(
            agent_location
                .position
                .to_point(&buffer.read(cx).snapshot())
                .row,
            1
        );
    });
}

#[gpui::test]
async fn test_tool_call_location_ignores_directories_and_missing_files(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/tmp/skills/test-skill"),
        json!({ "SKILL.md": "skill body" }),
    )
    .await;
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(
                project.clone(),
                PathList::new(&[Path::new(path!("/project"))]),
                cx,
            )
        })
        .await
        .unwrap();

    let initial_worktree_count = project.read_with(cx, |project, cx| project.worktrees(cx).count());

    // A directory and a path that no longer exists must not be turned into
    // single-file worktrees: the host cannot read a directory as a file, and
    // a vanished root leaves behind a worktree without an exact VFS root.
    for path in [
        path!("/tmp/skills/test-skill"),
        path!("/tmp/skills/test-skill/deleted.out"),
    ] {
        thread
            .update(cx, |thread, cx| {
                thread.handle_session_update(
                    acp::SessionUpdate::ToolCall(
                        acp::ToolCall::new("read", "Read")
                            .kind(acp::ToolKind::Read)
                            .status(acp::ToolCallStatus::Completed)
                            .locations(vec![acp::ToolCallLocation::new(PathBuf::from(path))]),
                    ),
                    cx,
                )
            })
            .unwrap();
    }

    cx.run_until_parked();

    thread.read_with(cx, |thread, _| {
        for entry in &thread.entries {
            if let AgentThreadEntry::ToolCall(tool_call) = entry {
                assert!(
                    tool_call.resolved_locations.iter().all(|l| l.is_none()),
                    "non-file locations must not resolve to buffers"
                );
            }
        }
    });
    assert_eq!(
        project.read_with(cx, |project, cx| project.worktrees(cx).count()),
        initial_worktree_count,
        "non-file locations must not create worktrees"
    );
}

#[gpui::test(iterations = 10)]
async fn test_checkpoints(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/test"),
        json!({
            ".git": {}
        }),
    )
    .await;
    let project = Project::test(fs.clone(), [path!("/test").as_ref()], cx).await;

    let simulate_changes = Arc::new(AtomicBool::new(true));
    let next_filename = Arc::new(AtomicUsize::new(0));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let simulate_changes = simulate_changes.clone();
        let next_filename = next_filename.clone();
        let fs = fs.clone();
        move |request, thread, mut cx| {
            let fs = fs.clone();
            let simulate_changes = simulate_changes.clone();
            let next_filename = next_filename.clone();
            async move {
                if simulate_changes.load(SeqCst) {
                    let filename = format!("/test/file-{}", next_filename.fetch_add(1, SeqCst));
                    fs.write(Path::new(&filename), b"").await?;
                }

                let acp::ContentBlock::Text(content) = &request.prompt[0] else {
                    panic!("expected text content block");
                };
                thread.update(&mut cx, |thread, cx| {
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::AgentMessageChunk(acp::ContentChunk::new(
                                content.text.to_uppercase().into(),
                            )),
                            cx,
                        )
                        .unwrap();
                })?;
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["Lorem".into()], cx)))
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User (checkpoint)

                    Lorem

                    ## Assistant

                    LOREM

                "}
        );
    });
    assert_eq!(fs.files(), vec![Path::new(path!("/test/file-0"))]);

    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["ipsum".into()], cx)))
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User (checkpoint)

                    Lorem

                    ## Assistant

                    LOREM

                    ## User (checkpoint)

                    ipsum

                    ## Assistant

                    IPSUM

                "}
        );
    });
    assert_eq!(
        fs.files(),
        vec![
            Path::new(path!("/test/file-0")),
            Path::new(path!("/test/file-1"))
        ]
    );

    // Checkpoint isn't stored when there are no changes.
    simulate_changes.store(false, SeqCst);
    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["dolor".into()], cx)))
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User (checkpoint)

                    Lorem

                    ## Assistant

                    LOREM

                    ## User (checkpoint)

                    ipsum

                    ## Assistant

                    IPSUM

                    ## User

                    dolor

                    ## Assistant

                    DOLOR

                "}
        );
    });
    assert_eq!(
        fs.files(),
        vec![
            Path::new(path!("/test/file-0")),
            Path::new(path!("/test/file-1"))
        ]
    );

    // Rewinding the conversation truncates the history and restores the checkpoint.
    thread
        .update(cx, |thread, cx| {
            let AgentThreadEntry::UserMessage(message) = &thread.entries[2] else {
                panic!("unexpected entries {:?}", thread.entries)
            };
            thread.restore_checkpoint(message.id.clone().unwrap(), cx)
        })
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User (checkpoint)

                    Lorem

                    ## Assistant

                    LOREM

                "}
        );
    });
    assert_eq!(fs.files(), vec![Path::new(path!("/test/file-0"))]);
}

#[gpui::test(iterations = 10)]
async fn test_checkpoint_shows_when_file_changes_during_pending_message(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/test"),
        json!({
            ".git": {}
        }),
    )
    .await;
    let project = Project::test(fs, [path!("/test").as_ref()], cx).await;

    let (request_started_tx, request_started_rx) = oneshot::channel::<()>();
    let request_started_tx = Rc::new(RefCell::new(Some(request_started_tx)));
    let (write_file_tx, write_file_rx) = oneshot::channel::<()>();
    let write_file_rx = Rc::new(RefCell::new(Some(write_file_rx)));
    let (file_written_tx, file_written_rx) = oneshot::channel::<()>();
    let file_written_tx = Rc::new(RefCell::new(Some(file_written_tx)));
    let (finish_response_tx, finish_response_rx) = oneshot::channel::<()>();
    let finish_response_tx = Rc::new(RefCell::new(Some(finish_response_tx)));
    let finish_response_rx = Rc::new(RefCell::new(Some(finish_response_rx)));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let request_started_tx = request_started_tx.clone();
        let write_file_rx = write_file_rx.clone();
        let file_written_tx = file_written_tx.clone();
        let finish_response_rx = finish_response_rx.clone();
        move |_request, thread, mut cx| {
            let write_file_rx = write_file_rx.borrow_mut().take();
            let finish_response_rx = finish_response_rx.borrow_mut().take();
            let request_started_tx = request_started_tx.borrow_mut().take();
            let file_written_tx = file_written_tx.borrow_mut().take();
            async move {
                if let Some(request_started_tx) = request_started_tx {
                    request_started_tx.send(()).ok();
                }
                if let Some(write_file_rx) = write_file_rx {
                    write_file_rx.await.ok();
                }

                thread
                    .update(&mut cx, |thread, cx| {
                        thread.write_text_file(
                            PathBuf::from(path!("/test/file")),
                            String::new(),
                            cx,
                        )
                    })?
                    .await?;

                if let Some(file_written_tx) = file_written_tx {
                    file_written_tx.send(()).ok();
                }
                if let Some(finish_response_rx) = finish_response_rx {
                    finish_response_rx.await.ok();
                }

                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let send = thread.update(cx, |thread, cx| thread.send(vec!["hello".into()], cx));
    let send_task = cx.background_executor.spawn(send);
    request_started_rx.await.unwrap();
    cx.run_until_parked();

    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User

                    hello

                "}
        );
    });

    write_file_tx.send(()).ok();
    file_written_rx.await.unwrap();
    cx.run_until_parked();

    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User (checkpoint)

                    hello

                "}
        );
    });

    finish_response_tx
        .borrow_mut()
        .take()
        .unwrap()
        .send(())
        .ok();
    send_task.await.unwrap();
}

#[gpui::test]
async fn test_tool_result_refusal(cx: &mut TestAppContext) {
    use std::sync::atomic::AtomicUsize;
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, None, cx).await;

    // Create a connection that simulates refusal after tool result
    let prompt_count = Arc::new(AtomicUsize::new(0));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let prompt_count = prompt_count.clone();
        move |_request, thread, mut cx| {
            let count = prompt_count.fetch_add(1, SeqCst);
            async move {
                if count == 0 {
                    // First prompt: Generate a tool call with result
                    thread.update(&mut cx, |thread, cx| {
                        thread
                            .handle_session_update(
                                acp::SessionUpdate::ToolCall(
                                    acp::ToolCall::new("tool1", "Test Tool")
                                        .kind(acp::ToolKind::Fetch)
                                        .status(acp::ToolCallStatus::Completed)
                                        .raw_input(serde_json::json!({"query": "test"}))
                                        .raw_output(
                                            serde_json::json!({"result": "inappropriate content"}),
                                        ),
                                ),
                                cx,
                            )
                            .unwrap();
                    })?;

                    // Now return refusal because of the tool result
                    Ok(acp::PromptResponse::new(acp::StopReason::Refusal))
                } else {
                    Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
                }
            }
            .boxed_local()
        }
    }));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Track if we see a Refusal event
    let saw_refusal_event = Arc::new(std::sync::Mutex::new(false));
    let saw_refusal_event_captured = saw_refusal_event.clone();
    thread.update(cx, |_thread, cx| {
        cx.subscribe(
            &thread,
            move |_thread, _event_thread, event: &AcpThreadEvent, _cx| {
                if matches!(event, AcpThreadEvent::Refusal) {
                    *saw_refusal_event_captured.lock().unwrap() = true;
                }
            },
        )
        .detach();
    });

    // Send a user message - this will trigger tool call and then refusal
    let send_task = thread.update(cx, |thread, cx| thread.send(vec!["Hello".into()], cx));
    cx.background_executor.spawn(send_task).detach();
    cx.run_until_parked();

    // Verify that:
    // 1. A Refusal event WAS emitted (because it's a tool result refusal, not user prompt)
    // 2. The user message was NOT truncated
    assert!(
        *saw_refusal_event.lock().unwrap(),
        "Refusal event should be emitted for tool result refusals"
    );

    thread.read_with(cx, |thread, _| {
        let entries = thread.entries();
        assert!(entries.len() >= 2, "Should have user message and tool call");

        // Verify user message is still there
        assert_matches!(
            entries[0],
            AgentThreadEntry::UserMessage(_),
            "User message should not be truncated"
        );

        // Verify tool call is there with result
        if let AgentThreadEntry::ToolCall(tool_call) = &entries[1] {
            assert!(
                tool_call.raw_output.is_some(),
                "Tool call should have output"
            );
        } else {
            panic!("Expected tool call at index 1");
        }
    });
}

#[gpui::test]
async fn test_user_prompt_refusal_emits_event(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, None, cx).await;

    let refuse_next = Arc::new(AtomicBool::new(false));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let refuse_next = refuse_next.clone();
        move |_request, _thread, _cx| {
            if refuse_next.load(SeqCst) {
                async move { Ok(acp::PromptResponse::new(acp::StopReason::Refusal)) }.boxed_local()
            } else {
                async move { Ok(acp::PromptResponse::new(acp::StopReason::EndTurn)) }.boxed_local()
            }
        }
    }));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Track if we see a Refusal event
    let saw_refusal_event = Arc::new(std::sync::Mutex::new(false));
    let saw_refusal_event_captured = saw_refusal_event.clone();
    thread.update(cx, |_thread, cx| {
        cx.subscribe(
            &thread,
            move |_thread, _event_thread, event: &AcpThreadEvent, _cx| {
                if matches!(event, AcpThreadEvent::Refusal) {
                    *saw_refusal_event_captured.lock().unwrap() = true;
                }
            },
        )
        .detach();
    });

    // Send a message that will be refused
    refuse_next.store(true, SeqCst);
    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["hello".into()], cx)))
        .await
        .unwrap();

    // Verify that a Refusal event WAS emitted for user prompt refusal
    assert!(
        *saw_refusal_event.lock().unwrap(),
        "Refusal event should be emitted for user prompt refusals"
    );

    // Verify the message was truncated (user prompt refusal)
    thread.read_with(cx, |thread, cx| {
        assert_eq!(thread.to_markdown(cx), "");
    });
}

#[gpui::test]
async fn test_refusal(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(path!("/"), json!({})).await;
    let project = Project::test(fs.clone(), [path!("/").as_ref()], cx).await;

    let refuse_next = Arc::new(AtomicBool::new(false));
    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        let refuse_next = refuse_next.clone();
        move |request, thread, mut cx| {
            let refuse_next = refuse_next.clone();
            async move {
                if refuse_next.load(SeqCst) {
                    return Ok(acp::PromptResponse::new(acp::StopReason::Refusal));
                }

                let acp::ContentBlock::Text(content) = &request.prompt[0] else {
                    panic!("expected text content block");
                };
                thread.update(&mut cx, |thread, cx| {
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::AgentMessageChunk(acp::ContentChunk::new(
                                content.text.to_uppercase().into(),
                            )),
                            cx,
                        )
                        .unwrap();
                })?;
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["hello".into()], cx)))
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User

                    hello

                    ## Assistant

                    HELLO

                "}
        );
    });

    // Simulate refusing the second message. The message should be truncated
    // when a user prompt is refused.
    refuse_next.store(true, SeqCst);
    cx.update(|cx| thread.update(cx, |thread, cx| thread.send(vec!["world".into()], cx)))
        .await
        .unwrap();
    thread.read_with(cx, |thread, cx| {
        assert_eq!(
            thread.to_markdown(cx),
            indoc! {"
                    ## User

                    hello

                    ## Assistant

                    HELLO

                "}
        );
    });
}

async fn run_until_first_tool_call(thread: &Entity<AcpThread>, cx: &mut TestAppContext) -> usize {
    let (mut tx, mut rx) = mpsc::channel::<usize>(1);

    let subscription = cx.update(|cx| {
        cx.subscribe(thread, move |thread, _, cx| {
            for (ix, entry) in thread.read(cx).entries.iter().enumerate() {
                if matches!(entry, AgentThreadEntry::ToolCall(_)) {
                    return tx.try_send(ix).unwrap();
                }
            }
        })
    });

    select! {
        _ = futures::FutureExt::fuse(cx.background_executor.timer(Duration::from_secs(10))) => {
            panic!("Timeout waiting for tool call")
        }
        ix = rx.next().fuse() => {
            drop(subscription);
            ix.unwrap()
        }
    }
}

#[derive(Clone, Default)]
struct FakeAgentConnection {
    auth_methods: Vec<acp::AuthMethod>,
    supports_truncate: bool,
    sessions: Arc<parking_lot::Mutex<HashMap<acp::SessionId, WeakEntity<AcpThread>>>>,
    set_title_calls: Rc<RefCell<Vec<SharedString>>>,
    on_user_message: Option<
        Rc<
            dyn Fn(
                    acp::PromptRequest,
                    WeakEntity<AcpThread>,
                    AsyncApp,
                ) -> LocalBoxFuture<'static, Result<acp::PromptResponse>>
                + 'static,
        >,
    >,
}

impl FakeAgentConnection {
    fn new() -> Self {
        Self {
            auth_methods: Vec::new(),
            supports_truncate: true,
            on_user_message: None,
            sessions: Arc::default(),
            set_title_calls: Default::default(),
        }
    }

    fn without_truncate_support(mut self) -> Self {
        self.supports_truncate = false;
        self
    }

    #[expect(unused)]
    fn with_auth_methods(mut self, auth_methods: Vec<acp::AuthMethod>) -> Self {
        self.auth_methods = auth_methods;
        self
    }

    fn on_user_message(
        mut self,
        handler: impl Fn(
            acp::PromptRequest,
            WeakEntity<AcpThread>,
            AsyncApp,
        ) -> LocalBoxFuture<'static, Result<acp::PromptResponse>>
        + 'static,
    ) -> Self {
        self.on_user_message.replace(Rc::new(handler));
        self
    }
}

impl AgentConnection for FakeAgentConnection {
    fn agent_id(&self) -> AgentId {
        AgentId::new("fake")
    }

    fn telemetry_id(&self) -> SharedString {
        "fake".into()
    }

    fn auth_methods(&self) -> &[acp::AuthMethod] {
        &self.auth_methods
    }

    fn new_session(
        self: Rc<Self>,
        project: Entity<Project>,
        work_dirs: PathList,
        cx: &mut App,
    ) -> Task<gpui::Result<Entity<AcpThread>>> {
        let session_id = acp::SessionId::new(
            rand::rng()
                .sample_iter(&distr::Alphanumeric)
                .take(7)
                .map(char::from)
                .collect::<String>(),
        );
        let action_log = cx.new(|_| ActionLog::new(project.clone()));
        let thread = cx.new(|cx| {
            AcpThread::new(
                None,
                None,
                Some(work_dirs),
                self.clone(),
                project,
                action_log,
                session_id.clone(),
                watch::Receiver::constant(
                    acp::PromptCapabilities::new()
                        .image(true)
                        .audio(true)
                        .embedded_context(true),
                ),
                cx,
            )
        });
        self.sessions.lock().insert(session_id, thread.downgrade());
        Task::ready(Ok(thread))
    }

    fn authenticate(&self, method: acp::AuthMethodId, _cx: &mut App) -> Task<gpui::Result<()>> {
        if self.auth_methods().iter().any(|m| m.id() == &method) {
            Task::ready(Ok(()))
        } else {
            Task::ready(Err(anyhow!("Invalid Auth Method")))
        }
    }

    fn prompt(
        &self,
        _id: UserMessageId,
        params: acp::PromptRequest,
        cx: &mut App,
    ) -> Task<gpui::Result<acp::PromptResponse>> {
        let sessions = self.sessions.lock();
        let thread = sessions.get(&params.session_id).unwrap();
        if let Some(handler) = &self.on_user_message {
            let handler = handler.clone();
            let thread = thread.clone();
            cx.spawn(async move |cx| handler(params, thread, cx.clone()).await)
        } else {
            Task::ready(Ok(acp::PromptResponse::new(acp::StopReason::EndTurn)))
        }
    }

    fn cancel(&self, _session_id: &acp::SessionId, _cx: &mut App) {}

    fn truncate(
        &self,
        session_id: &acp::SessionId,
        _cx: &App,
    ) -> Option<Rc<dyn AgentSessionTruncate>> {
        self.supports_truncate.then(|| {
            Rc::new(FakeAgentSessionEditor {
                _session_id: session_id.clone(),
            }) as Rc<dyn AgentSessionTruncate>
        })
    }

    fn set_title(
        &self,
        _session_id: &acp::SessionId,
        _cx: &App,
    ) -> Option<Rc<dyn AgentSessionSetTitle>> {
        Some(Rc::new(FakeAgentSessionSetTitle {
            calls: self.set_title_calls.clone(),
        }))
    }

    fn into_any(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

struct FakeAgentSessionSetTitle {
    calls: Rc<RefCell<Vec<SharedString>>>,
}

impl AgentSessionSetTitle for FakeAgentSessionSetTitle {
    fn run(&self, title: SharedString, _cx: &mut App) -> Task<Result<()>> {
        self.calls.borrow_mut().push(title);
        Task::ready(Ok(()))
    }
}

struct FakeAgentSessionEditor {
    _session_id: acp::SessionId,
}

impl AgentSessionTruncate for FakeAgentSessionEditor {
    fn run(&self, _message_id: UserMessageId, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Ok(()))
    }
}

#[gpui::test]
async fn test_tool_call_not_found_creates_failed_entry(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Try to update a tool call that doesn't exist
    let nonexistent_id = acp::ToolCallId::new("nonexistent-tool-call");
    thread.update(cx, |thread, cx| {
        let result = thread.handle_session_update(
            acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
                nonexistent_id.clone(),
                acp::ToolCallUpdateFields::new().status(acp::ToolCallStatus::Completed),
            )),
            cx,
        );

        // The update should succeed (not return an error)
        assert!(result.is_ok());

        // There should now be exactly one entry in the thread
        assert_eq!(thread.entries.len(), 1);

        // The entry should be a failed tool call
        if let AgentThreadEntry::ToolCall(tool_call) = &thread.entries[0] {
            assert_eq!(tool_call.id, nonexistent_id);
            assert_matches!(tool_call.status, ToolCallStatus::Failed);
            assert_eq!(tool_call.kind, acp::ToolKind::Fetch);

            // Check that the content contains the error message
            assert_eq!(tool_call.content.len(), 1);
            if let ToolCallContent::ContentBlock(content_block) = &tool_call.content[0] {
                match content_block {
                    ContentBlock::Markdown { markdown } => {
                        let markdown_text = markdown.read(cx).source();
                        assert!(markdown_text.contains("Tool call not found"));
                    }
                    ContentBlock::EmbeddedResource { .. } => {
                        panic!("Expected markdown content, got embedded resource")
                    }
                    ContentBlock::Empty => panic!("Expected markdown content, got empty"),
                    ContentBlock::ResourceLink { .. } => {
                        panic!("Expected markdown content, got resource link")
                    }
                    ContentBlock::Image { .. } => {
                        panic!("Expected markdown content, got image")
                    }
                    ContentBlock::Audio { .. } => {
                        panic!("Expected markdown content, got audio")
                    }
                }
            } else {
                panic!("Expected ContentBlock, got: {:?}", tool_call.content[0]);
            }
        } else {
            panic!("Expected ToolCall entry, got: {:?}", thread.entries[0]);
        }
    });
}

#[gpui::test]
async fn test_duplicate_tool_call_update_preserves_open_permission_request_until_authorized(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let tool_call_id = acp::ToolCallId::new("toolu_01duplicate");
    let allow_option_id = acp::PermissionOptionId::new("allow");
    let permission_task = thread
        .update(cx, |thread, cx| {
            thread.request_tool_call_authorization(
                acp::ToolCall::new(tool_call_id.clone(), "Original title")
                    .kind(acp::ToolKind::Execute)
                    .status(acp::ToolCallStatus::Pending)
                    .content(vec!["original content".into()])
                    .into(),
                PermissionOptions::Flat(vec![acp::PermissionOption::new(
                    allow_option_id.clone(),
                    "Allow",
                    acp::PermissionOptionKind::AllowOnce,
                )]),
                cx,
            )
        })
        .unwrap();

    thread
        .update(cx, |thread, cx| {
            thread.handle_session_update(
                acp::SessionUpdate::ToolCall(
                    acp::ToolCall::new(tool_call_id.clone(), "Updated title")
                        .kind(acp::ToolKind::Execute)
                        .status(acp::ToolCallStatus::Pending)
                        .content(vec!["updated content".into()]),
                ),
                cx,
            )
        })
        .unwrap();

    thread.read_with(cx, |thread, cx| {
        let (_, tool_call) = thread
            .tool_call(&tool_call_id)
            .expect("tool call should exist");
        assert_eq!(tool_call.label.read(cx).source(), "Updated title");
        assert_matches!(
            tool_call.status,
            ToolCallStatus::WaitingForConfirmation { .. }
        );
        assert_eq!(tool_call.content.len(), 1);
        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```bash\nupdated content\n```\n"
        );
    });

    thread
        .update(cx, |thread, cx| {
            thread.handle_session_update(
                acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
                    tool_call_id.clone(),
                    acp::ToolCallUpdateFields::new()
                        .status(acp::ToolCallStatus::InProgress)
                        .title("Updated again")
                        .content(vec!["updated again".into()]),
                )),
                cx,
            )
        })
        .unwrap();

    thread.read_with(cx, |thread, cx| {
        let (_, tool_call) = thread
            .tool_call(&tool_call_id)
            .expect("tool call should exist");
        assert_eq!(tool_call.label.read(cx).source(), "Updated again");
        assert_matches!(
            tool_call.status,
            ToolCallStatus::WaitingForConfirmation { .. }
        );
        assert_eq!(tool_call.content.len(), 1);
        assert_eq!(
            tool_call.content[0].to_markdown(cx),
            "```bash\nupdated again\n```\n"
        );
    });

    thread.update(cx, |thread, cx| {
        thread.authorize_tool_call(
            tool_call_id.clone(),
            SelectedPermissionOutcome::new(
                allow_option_id.clone(),
                acp::PermissionOptionKind::AllowOnce,
            ),
            cx,
        );
    });

    thread.read_with(cx, |thread, _cx| {
        let (_, tool_call) = thread
            .tool_call(&tool_call_id)
            .expect("tool call should exist");
        assert_matches!(tool_call.status, ToolCallStatus::InProgress);
    });

    match permission_task.await {
        RequestPermissionOutcome::Selected(outcome) => {
            assert_eq!(outcome.option_id, allow_option_id);
            assert_eq!(outcome.option_kind, acp::PermissionOptionKind::AllowOnce);
        }
        RequestPermissionOutcome::Cancelled => {
            panic!("permission request should remain open after duplicate update")
        }
    }
}

#[gpui::test]
async fn test_canceling_superseded_permission_request_keeps_successor(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let tool_call_id = acp::ToolCallId::new("reused-tool-call");
    let request = |option_id: &str| {
        (
            acp::ToolCall::new(tool_call_id.clone(), "Run command")
                .kind(acp::ToolKind::Execute)
                .status(acp::ToolCallStatus::Pending)
                .into(),
            PermissionOptions::Flat(vec![acp::PermissionOption::new(
                option_id.to_owned(),
                "Allow once",
                acp::PermissionOptionKind::AllowOnce,
            )]),
        )
    };

    let (old_id, old_task) = thread
        .update(cx, |thread, cx| {
            let (tool_call, options) = request("allow-old");
            thread.request_tool_call_authorization_with_id(tool_call, options, cx)
        })
        .unwrap();
    let (successor_id, successor_task) = thread
        .update(cx, |thread, cx| {
            let (tool_call, options) = request("allow-successor");
            thread.request_tool_call_authorization_with_id(tool_call, options, cx)
        })
        .unwrap();

    assert_matches!(old_task.await, RequestPermissionOutcome::Cancelled);

    thread.update(cx, |thread, cx| {
        thread.cancel_permission_request(old_id, cx);
    });
    thread.read_with(cx, |thread, _| {
        let request = thread
            .permission_request_for_tool(&tool_call_id)
            .expect("successor permission request should remain active");
        assert_eq!(request.id, successor_id);
    });

    thread.update(cx, |thread, cx| {
        thread.authorize_permission_request(
            successor_id,
            SelectedPermissionOutcome::new(
                acp::PermissionOptionId::new("allow-successor"),
                acp::PermissionOptionKind::RejectAlways,
            ),
            cx,
        );
    });

    match successor_task.await {
        RequestPermissionOutcome::Selected(outcome) => {
            assert_eq!(
                outcome.option_id,
                acp::PermissionOptionId::new("allow-successor")
            );
            assert_eq!(outcome.option_kind, acp::PermissionOptionKind::AllowOnce);
        }
        RequestPermissionOutcome::Cancelled => {
            panic!("successor permission request should not be canceled")
        }
    }
}

#[gpui::test]
async fn test_permission_request_tracks_agent_status_until_resolved(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let tool_call_id = acp::ToolCallId::new("toolu_01auto_resolve");
    let permission_task = thread
        .update(cx, |thread, cx| {
            thread.request_tool_call_authorization(
                acp::ToolCall::new(tool_call_id.clone(), "Original title")
                    .kind(acp::ToolKind::Execute)
                    .status(acp::ToolCallStatus::Pending)
                    .into(),
                PermissionOptions::Flat(vec![acp::PermissionOption::new(
                    acp::PermissionOptionId::new("allow"),
                    "Allow",
                    acp::PermissionOptionKind::AllowOnce,
                )]),
                cx,
            )
        })
        .unwrap();

    thread
        .update(cx, |thread, cx| {
            thread.handle_session_update(
                acp::SessionUpdate::ToolCallUpdate(acp::ToolCallUpdate::new(
                    tool_call_id.clone(),
                    acp::ToolCallUpdateFields::new().status(acp::ToolCallStatus::InProgress),
                )),
                cx,
            )
        })
        .unwrap();

    thread.read_with(cx, |thread, _cx| {
        let (_, tool_call) = thread
            .tool_call(&tool_call_id)
            .expect("tool call should exist");
        assert_matches!(
            tool_call.status,
            ToolCallStatus::WaitingForConfirmation {
                current_status: acp::ToolCallStatus::InProgress,
                ..
            }
        );
    });

    thread.update(cx, |thread, cx| {
        thread.authorize_tool_call(
            tool_call_id.clone(),
            SelectedPermissionOutcome::new(
                acp::PermissionOptionId::new("allow"),
                acp::PermissionOptionKind::AllowOnce,
            ),
            cx,
        );
    });

    thread.read_with(cx, |thread, _cx| {
        let (_, tool_call) = thread
            .tool_call(&tool_call_id)
            .expect("tool call should exist");
        assert_matches!(tool_call.status, ToolCallStatus::InProgress);
    });

    match permission_task.await {
        RequestPermissionOutcome::Selected(outcome) => {
            assert_eq!(outcome.option_id, acp::PermissionOptionId::new("allow"));
            assert_eq!(outcome.option_kind, acp::PermissionOptionKind::AllowOnce);
        }
        RequestPermissionOutcome::Cancelled => {
            panic!("resolved permission request should select an outcome")
        }
    }
}

/// Tests that restoring a checkpoint properly cleans up terminals that were
/// created after that checkpoint, and cancels any in-progress generation.
///
/// Reproduces issue #35142: When a checkpoint is restored, any terminal processes
/// that were started after that checkpoint should be terminated, and any in-progress
/// AI generation should be canceled.
#[gpui::test]
async fn test_restore_checkpoint_kills_terminal(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Send first user message to create a checkpoint
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.send(vec!["first message".into()], cx)
        })
    })
    .await
    .unwrap();

    // Send second message (creates another checkpoint) - we'll restore to this one
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.send(vec!["second message".into()], cx)
        })
    })
    .await
    .unwrap();

    // Create 2 terminals BEFORE the checkpoint that have completed running
    let terminal_id_1 = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());
    let mock_terminal_1 = cx.new(|cx| {
        let builder = ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap();
        builder.subscribe(cx)
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id_1.clone(),
                label: "echo 'first'".to_string(),
                cwd: Some(PathBuf::from("/test")),
                output_byte_limit: None,
                terminal: mock_terminal_1.clone(),
            },
            cx,
        );
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id_1.clone(),
                data: b"first\n".to_vec(),
            },
            cx,
        );
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Exit {
                terminal_id: terminal_id_1.clone(),
                status: acp::TerminalExitStatus::new().exit_code(0),
            },
            cx,
        );
    });

    let terminal_id_2 = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());
    let mock_terminal_2 = cx.new(|cx| {
        let builder = ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap();
        builder.subscribe(cx)
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id_2.clone(),
                label: "echo 'second'".to_string(),
                cwd: Some(PathBuf::from("/test")),
                output_byte_limit: None,
                terminal: mock_terminal_2.clone(),
            },
            cx,
        );
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id_2.clone(),
                data: b"second\n".to_vec(),
            },
            cx,
        );
    });

    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Exit {
                terminal_id: terminal_id_2.clone(),
                status: acp::TerminalExitStatus::new().exit_code(0),
            },
            cx,
        );
    });

    // Get the second message ID to restore to
    let second_message_id = thread.read_with(cx, |thread, _| {
        // At this point we have:
        // - Index 0: First user message (with checkpoint)
        // - Index 1: Second user message (with checkpoint)
        // No assistant responses because FakeAgentConnection just returns EndTurn
        let AgentThreadEntry::UserMessage(message) = &thread.entries[1] else {
            panic!("expected user message at index 1");
        };
        message.id.clone().unwrap()
    });

    // Create a terminal AFTER the checkpoint we'll restore to.
    // This simulates the AI agent starting a long-running terminal command.
    let terminal_id = acp::TerminalId::new(uuid::Uuid::new_v4().to_string());
    let mock_terminal = cx.new(|cx| {
        let builder = ::terminal::TerminalBuilder::new_display_only(
            ::terminal::terminal_settings::CursorShape::default(),
            ::terminal::terminal_settings::AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            PathStyle::local(),
        )
        .unwrap();
        builder.subscribe(cx)
    });

    // Register the terminal as created
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Created {
                terminal_id: terminal_id.clone(),
                label: "sleep 1000".to_string(),
                cwd: Some(PathBuf::from("/test")),
                output_byte_limit: None,
                terminal: mock_terminal.clone(),
            },
            cx,
        );
    });

    // Simulate the terminal producing output (still running)
    thread.update(cx, |thread, cx| {
        thread.on_terminal_provider_event(
            TerminalProviderEvent::Output {
                terminal_id: terminal_id.clone(),
                data: b"terminal is running...\n".to_vec(),
            },
            cx,
        );
    });

    // Create a tool call entry that references this terminal
    // This represents the agent requesting a terminal command
    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::ToolCall(
                    acp::ToolCall::new("terminal-tool-1", "Running command")
                        .kind(acp::ToolKind::Execute)
                        .status(acp::ToolCallStatus::InProgress)
                        .content(vec![acp::ToolCallContent::Terminal(acp::Terminal::new(
                            terminal_id.clone(),
                        ))])
                        .raw_input(serde_json::json!({"command": "sleep 1000", "cd": "/test"})),
                ),
                cx,
            )
            .unwrap();
    });

    // Verify terminal exists and is in the thread
    let terminal_exists_before =
        thread.read_with(cx, |thread, _| thread.terminals.contains_key(&terminal_id));
    assert!(
        terminal_exists_before,
        "Terminal should exist before checkpoint restore"
    );

    // Verify the terminal's underlying task is still running (not completed)
    let terminal_running_before = thread.read_with(cx, |thread, _cx| {
        let terminal_entity = thread.terminals.get(&terminal_id).unwrap();
        terminal_entity.read_with(cx, |term, _cx| {
            term.output().is_none() // output is None means it's still running
        })
    });
    assert!(
        terminal_running_before,
        "Terminal should be running before checkpoint restore"
    );

    // Verify we have the expected entries before restore
    let entry_count_before = thread.read_with(cx, |thread, _| thread.entries.len());
    assert!(
        entry_count_before > 1,
        "Should have multiple entries before restore"
    );

    // Restore the checkpoint to the second message.
    // This should:
    // 1. Cancel any in-progress generation (via the cancel() call)
    // 2. Remove the terminal that was created after that point
    thread
        .update(cx, |thread, cx| {
            thread.restore_checkpoint(second_message_id, cx)
        })
        .await
        .unwrap();

    // Verify that no send_task is in progress after restore
    // (cancel() clears the send_task)
    let has_send_task_after = thread.read_with(cx, |thread, _| thread.running_turn.is_some());
    assert!(
        !has_send_task_after,
        "Should not have a send_task after restore (cancel should have cleared it)"
    );

    // Verify the entries were truncated (restoring to index 1 truncates at 1, keeping only index 0)
    let entry_count = thread.read_with(cx, |thread, _| thread.entries.len());
    assert_eq!(
        entry_count, 1,
        "Should have 1 entry after restore (only the first user message)"
    );

    // Verify the 2 completed terminals from before the checkpoint still exist
    let terminal_1_exists = thread.read_with(cx, |thread, _| {
        thread.terminals.contains_key(&terminal_id_1)
    });
    assert!(
        terminal_1_exists,
        "Terminal 1 (from before checkpoint) should still exist"
    );

    let terminal_2_exists = thread.read_with(cx, |thread, _| {
        thread.terminals.contains_key(&terminal_id_2)
    });
    assert!(
        terminal_2_exists,
        "Terminal 2 (from before checkpoint) should still exist"
    );

    // Verify they're still in completed state
    let terminal_1_completed = thread.read_with(cx, |thread, _cx| {
        let terminal_entity = thread.terminals.get(&terminal_id_1).unwrap();
        terminal_entity.read_with(cx, |term, _cx| term.output().is_some())
    });
    assert!(terminal_1_completed, "Terminal 1 should still be completed");

    let terminal_2_completed = thread.read_with(cx, |thread, _cx| {
        let terminal_entity = thread.terminals.get(&terminal_id_2).unwrap();
        terminal_entity.read_with(cx, |term, _cx| term.output().is_some())
    });
    assert!(terminal_2_completed, "Terminal 2 should still be completed");

    // Verify the running terminal (created after checkpoint) was removed
    let terminal_3_exists =
        thread.read_with(cx, |thread, _| thread.terminals.contains_key(&terminal_id));
    assert!(
        !terminal_3_exists,
        "Terminal 3 (created after checkpoint) should have been removed"
    );

    // Verify total count is 2 (the two from before the checkpoint)
    let terminal_count = thread.read_with(cx, |thread, _| thread.terminals.len());
    assert_eq!(
        terminal_count, 2,
        "Should have exactly 2 terminals (the completed ones from before checkpoint)"
    );
}

/// Tests that update_last_checkpoint correctly updates the original message's checkpoint
/// even when a new user message is added while the async checkpoint comparison is in progress.
///
/// This is a regression test for a bug where update_last_checkpoint would fail with
/// "no checkpoint" if a new user message (without a checkpoint) was added between when
/// update_last_checkpoint started and when its async closure ran.
#[gpui::test]
async fn test_update_last_checkpoint_with_new_message_added(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/test"), json!({".git": {}, "file.txt": "content"}))
        .await;
    let project = Project::test(fs.clone(), [Path::new(path!("/test"))], cx).await;

    let handler_done = Arc::new(AtomicBool::new(false));
    let handler_done_clone = handler_done.clone();
    let connection = Rc::new(
        FakeAgentConnection::new().on_user_message(move |_, _thread, _cx| {
            handler_done_clone.store(true, SeqCst);
            async move { Ok(acp::PromptResponse::new(acp::StopReason::EndTurn)) }.boxed_local()
        }),
    );

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let send_future = thread.update(cx, |thread, cx| thread.send_raw("First message", cx));
    let send_task = cx.background_executor.spawn(send_future);

    // Tick until handler completes, then a few more to let update_last_checkpoint start
    while !handler_done.load(SeqCst) {
        cx.executor().tick();
    }
    for _ in 0..5 {
        cx.executor().tick();
    }

    thread.update(cx, |thread, cx| {
        thread.push_entry(
            AgentThreadEntry::UserMessage(UserMessage {
                id: Some(UserMessageId::new()),
                protocol_id: None,
                is_optimistic: false,
                content: ContentBlock::Empty,
                chunks: vec!["Injected message (no checkpoint)".into()],
                checkpoint: None,
                indented: false,
            }),
            cx,
        );
    });

    cx.run_until_parked();
    let result = send_task.await;

    assert!(
        result.is_ok(),
        "send should succeed even when new message added during update_last_checkpoint: {:?}",
        result.err()
    );
}

/// Regression test for a checkpoint comparison failure at the end of a turn.
/// An already-visible restore control must stay visible instead of being
/// silently hidden when the repository was recreated while the turn ran.
#[gpui::test]
async fn test_update_last_checkpoint_compare_error_keeps_checkpoint_visible(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/test"), json!({".git": {}, "file.txt": "content"}))
        .await;
    let project = Project::test(fs.clone(), [Path::new(path!("/test"))], cx).await;

    let (complete_tx, complete_rx) = futures::channel::oneshot::channel::<()>();
    let complete_rx = RefCell::new(Some(complete_rx));
    let connection = Rc::new(
        FakeAgentConnection::new().on_user_message(move |_, _thread, _cx| {
            let complete_rx = complete_rx.borrow_mut().take();
            async move {
                if let Some(rx) = complete_rx {
                    rx.await
                        .expect("test prompt completion sender should remain available");
                }
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }),
    );

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .expect("fake ACP session should start");

    let send_future = thread.update(cx, |thread, cx| thread.send_raw("message", cx));
    let send_task = cx.background_executor.spawn(send_future);
    cx.run_until_parked();

    thread.update(cx, |thread, _| {
        let (_, message) = thread
            .last_user_message()
            .expect("prompt should create a user message");
        message
            .checkpoint
            .as_mut()
            .expect("prompt should create a checkpoint")
            .show = true;
    });

    fs.remove_dir(
        Path::new(path!("/test/.git")),
        RemoveOptions {
            recursive: true,
            ignore_if_not_exists: false,
        },
    )
    .await
    .expect("test repository should contain .git");
    cx.run_until_parked();
    fs.create_dir(Path::new(path!("/test/.git")))
        .await
        .expect("test repository .git directory should be recreated");
    cx.run_until_parked();

    complete_tx
        .send(())
        .expect("test prompt completion receiver should be waiting");
    send_task
        .await
        .expect("prompt should finish after the completion signal");
    cx.run_until_parked();

    thread.update(cx, |thread, _| {
        let (_, message) = thread
            .last_user_message()
            .expect("prompt user message should remain available");
        assert!(
            message
                .checkpoint
                .as_ref()
                .expect("checkpoint should remain available")
                .show,
            "a checkpoint comparison failure must not hide the restore checkpoint control"
        );
    });
}

/// Tests that when a follow-up message is sent during generation,
/// the first turn completing does NOT clear `running_turn` because
/// it now belongs to the second turn.
#[gpui::test]
async fn test_follow_up_message_during_generation_does_not_clear_turn(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;

    // First handler waits for this signal before completing
    let (first_complete_tx, first_complete_rx) = futures::channel::oneshot::channel::<()>();
    let first_complete_rx = RefCell::new(Some(first_complete_rx));

    let connection = Rc::new(FakeAgentConnection::new().on_user_message({
        move |params, _thread, _cx| {
            let first_complete_rx = first_complete_rx.borrow_mut().take();
            let is_first = params
                .prompt
                .iter()
                .any(|c| matches!(c, acp::ContentBlock::Text(t) if t.text.contains("first")));

            async move {
                if is_first {
                    // First handler waits until signaled
                    if let Some(rx) = first_complete_rx {
                        rx.await.ok();
                    }
                }
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn))
            }
            .boxed_local()
        }
    }));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Send first message (turn_id=1) - handler will block
    let first_request = thread.update(cx, |thread, cx| thread.send_raw("first", cx));
    assert_eq!(thread.read_with(cx, |t, _| t.turn_id), 1);

    // Send second message (turn_id=2) while first is still blocked
    // This calls cancel() which takes turn 1's running_turn and sets turn 2's
    let second_request = thread.update(cx, |thread, cx| thread.send_raw("second", cx));
    assert_eq!(thread.read_with(cx, |t, _| t.turn_id), 2);

    let running_turn_after_second_send =
        thread.read_with(cx, |thread, _| thread.running_turn.as_ref().map(|t| t.id));
    assert_eq!(
        running_turn_after_second_send,
        Some(2),
        "running_turn should be set to turn 2 after sending second message"
    );

    // Now signal first handler to complete
    first_complete_tx.send(()).ok();

    // First request completes - should NOT clear running_turn
    // because running_turn now belongs to turn 2
    first_request.await.unwrap();

    let running_turn_after_first =
        thread.read_with(cx, |thread, _| thread.running_turn.as_ref().map(|t| t.id));
    assert_eq!(
        running_turn_after_first,
        Some(2),
        "first turn completing should not clear running_turn (belongs to turn 2)"
    );

    // Second request completes - SHOULD clear running_turn
    second_request.await.unwrap();

    let running_turn_after_second = thread.read_with(cx, |thread, _| thread.running_turn.is_some());
    assert!(
        !running_turn_after_second,
        "second turn completing should clear running_turn"
    );
}

#[gpui::test]
async fn test_send_assigns_message_id_without_truncate_support(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;

    let connection = Rc::new(FakeAgentConnection::new().without_truncate_support());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let response = thread
        .update(cx, |thread, cx| thread.send_raw("test message", cx))
        .await;

    assert!(response.is_ok(), "send should not fail: {response:?}");
    thread.read_with(cx, |thread, _| {
        let AgentThreadEntry::UserMessage(message) = &thread.entries[0] else {
            panic!("expected first entry to be a user message")
        };
        assert!(
            message.id.is_some(),
            "user message should always have an id"
        );
    });
}

#[gpui::test]
async fn test_send_returns_cancelled_response_and_marks_tools_as_cancelled(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;

    let connection = Rc::new(FakeAgentConnection::new().on_user_message(
        move |_params, thread, mut cx| {
            async move {
                thread
                    .update(&mut cx, |thread, cx| {
                        thread.handle_session_update(
                            acp::SessionUpdate::ToolCall(
                                acp::ToolCall::new(acp::ToolCallId::new("test-tool"), "Test Tool")
                                    .kind(acp::ToolKind::Fetch)
                                    .status(acp::ToolCallStatus::InProgress),
                            ),
                            cx,
                        )
                    })
                    .unwrap()
                    .unwrap();

                Ok(acp::PromptResponse::new(acp::StopReason::Cancelled))
            }
            .boxed_local()
        },
    ));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let response = thread
        .update(cx, |thread, cx| thread.send_raw("test message", cx))
        .await;

    let response = response
        .expect("send should succeed")
        .expect("should have response");
    assert_eq!(
        response.stop_reason,
        acp::StopReason::Cancelled,
        "response should have Cancelled stop_reason"
    );

    thread.read_with(cx, |thread, _| {
        let tool_entry = thread
            .entries
            .iter()
            .find_map(|e| {
                if let AgentThreadEntry::ToolCall(call) = e {
                    Some(call)
                } else {
                    None
                }
            })
            .expect("should have tool call entry");

        assert_matches!(
            tool_entry.status,
            ToolCallStatus::Canceled,
            "tool should be marked as Canceled when response is Cancelled, got {:?}",
            tool_entry.status
        );
    });
}

#[gpui::test]
async fn test_provisional_title_replaced_by_real_title(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let set_title_calls = connection.set_title_calls.clone();

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    // Initial title is the default.
    thread.read_with(cx, |thread, _| {
        assert_eq!(thread.title(), None);
    });

    // Setting a provisional title updates the display title.
    thread.update(cx, |thread, cx| {
        thread.set_provisional_title("Hello, can you help...".into(), cx);
    });
    thread.read_with(cx, |thread, _| {
        assert_eq!(
            thread.title().as_ref().map(|s| s.as_str()),
            Some("Hello, can you help...")
        );
    });

    // The provisional title should NOT have propagated to the connection.
    assert_eq!(
        set_title_calls.borrow().len(),
        0,
        "provisional title should not propagate to the connection"
    );

    // When the real title arrives via set_title, it replaces the
    // provisional title and propagates to the connection.
    let task = thread.update(cx, |thread, cx| {
        thread.set_title("Helping with Rust question".into(), cx)
    });
    task.await.expect("set_title should succeed");
    thread.read_with(cx, |thread, _| {
        assert_eq!(
            thread.title().as_ref().map(|s| s.as_str()),
            Some("Helping with Rust question")
        );
    });
    assert_eq!(
        set_title_calls.borrow().as_slice(),
        &[SharedString::from("Helping with Rust question")],
        "real title should propagate to the connection"
    );
}

#[gpui::test]
async fn test_session_info_update_replaces_provisional_title_and_emits_event(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());

    let thread = cx
        .update(|cx| {
            connection
                .clone()
                .new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let title_updated_events = Rc::new(RefCell::new(0usize));
    let title_updated_events_for_subscription = title_updated_events.clone();
    thread.update(cx, |_thread, cx| {
        cx.subscribe(
            &thread,
            move |_thread, _event_thread, event: &AcpThreadEvent, _cx| {
                if matches!(event, AcpThreadEvent::TitleUpdated) {
                    *title_updated_events_for_subscription.borrow_mut() += 1;
                }
            },
        )
        .detach();
    });

    thread.update(cx, |thread, cx| {
        thread.set_provisional_title("Hello, can you help...".into(), cx);
    });
    assert_eq!(
        *title_updated_events.borrow(),
        1,
        "setting a provisional title should emit TitleUpdated"
    );

    let result = thread.update(cx, |thread, cx| {
        thread.handle_session_update(
            acp::SessionUpdate::SessionInfoUpdate(
                acp::SessionInfoUpdate::new().title("Helping with Rust question"),
            ),
            cx,
        )
    });
    result.expect("session info update should succeed");

    thread.read_with(cx, |thread, _| {
        assert_eq!(
            thread.title().as_ref().map(|s| s.as_str()),
            Some("Helping with Rust question")
        );
        assert!(
            !thread.has_provisional_title(),
            "session info title update should clear provisional title"
        );
    });

    assert_eq!(
        *title_updated_events.borrow(),
        2,
        "session info title update should emit TitleUpdated"
    );
    assert!(
        connection.set_title_calls.borrow().is_empty(),
        "session info title update should not propagate back to the connection"
    );
}

#[gpui::test]
async fn test_usage_update_populates_token_usage_and_cost(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::UsageUpdate(
                    acp::UsageUpdate::new(5000, 10000).cost(acp::Cost::new(0.42, "USD")),
                ),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, _| {
        let usage = thread.token_usage().expect("token_usage should be set");
        assert_eq!(usage.max_tokens, 10000);
        assert_eq!(usage.used_tokens, 5000);

        let cost = thread.cost().expect("cost should be set");
        assert!((cost.amount - 0.42).abs() < f64::EPSILON);
        assert_eq!(cost.currency.as_ref(), "USD");
    });
}

#[gpui::test]
async fn test_usage_update_without_cost_preserves_existing_cost(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::UsageUpdate(
                    acp::UsageUpdate::new(1000, 10000).cost(acp::Cost::new(0.10, "USD")),
                ),
                cx,
            )
            .unwrap();

        thread
            .handle_session_update(
                acp::SessionUpdate::UsageUpdate(acp::UsageUpdate::new(2000, 10000)),
                cx,
            )
            .unwrap();
    });

    thread.read_with(cx, |thread, _| {
        let usage = thread.token_usage().expect("token_usage should be set");
        assert_eq!(usage.used_tokens, 2000);

        let cost = thread.cost().expect("cost should be preserved");
        assert!((cost.amount - 0.10).abs() < f64::EPSILON);
    });
}

#[gpui::test]
async fn test_response_usage_does_not_clobber_session_usage(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new().on_user_message(
        move |_, thread, mut cx| {
            async move {
                thread.update(&mut cx, |thread, cx| {
                    thread
                        .handle_session_update(
                            acp::SessionUpdate::UsageUpdate(
                                acp::UsageUpdate::new(3000, 10000)
                                    .cost(acp::Cost::new(0.05, "EUR")),
                            ),
                            cx,
                        )
                        .unwrap();
                })?;
                Ok(acp::PromptResponse::new(acp::StopReason::EndTurn)
                    .usage(acp::Usage::new(500, 200, 300)))
            }
            .boxed_local()
        },
    ));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread
        .update(cx, |thread, cx| thread.send_raw("hello", cx))
        .await
        .unwrap();

    thread.read_with(cx, |thread, _| {
        let usage = thread.token_usage().expect("token_usage should be set");
        assert_eq!(usage.max_tokens, 10000, "max_tokens from UsageUpdate");
        assert_eq!(usage.used_tokens, 3000, "used_tokens from UsageUpdate");
        assert_eq!(usage.input_tokens, 200, "input_tokens from response usage");
        assert_eq!(
            usage.output_tokens, 300,
            "output_tokens from response usage"
        );

        let cost = thread.cost().expect("cost should be set");
        assert!((cost.amount - 0.05).abs() < f64::EPSILON);
        assert_eq!(cost.currency.as_ref(), "EUR");
    });
}

#[gpui::test]
async fn test_clearing_token_usage_also_clears_cost(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;
    let connection = Rc::new(FakeAgentConnection::new());
    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    thread.update(cx, |thread, cx| {
        thread
            .handle_session_update(
                acp::SessionUpdate::UsageUpdate(
                    acp::UsageUpdate::new(1000, 10000).cost(acp::Cost::new(0.25, "USD")),
                ),
                cx,
            )
            .unwrap();

        assert!(thread.token_usage().is_some());
        assert!(thread.cost().is_some());

        thread.update_token_usage(None, cx);

        assert!(thread.token_usage().is_none());
        assert!(
            thread.cost().is_none(),
            "cost should be cleared when token usage is cleared"
        );
    });
}

/// Regression test: if the inner send_task is cancelled before it can
/// fire `tx.send(...)` (e.g. because the underlying future was dropped),
/// the outer task observes `rx.await` returning `Err(Cancelled)` and
/// must still clear `running_turn` so the panel transitions out of
/// `Generating`. Without this, the agent thread is wedged in the
/// loading state until ZZZ restarts.
#[gpui::test]
async fn test_running_turn_cleared_when_send_task_dropped(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    let project = Project::test(fs, [], cx).await;

    // Handler hangs forever so the spawn at run_turn is parked inside
    // `f(this, cx).await` with `tx` still alive but unsent.
    let connection = Rc::new(FakeAgentConnection::new().on_user_message(
        |_params, _thread, _cx| {
            async move { futures::future::pending::<Result<acp::PromptResponse>>().await }
                .boxed_local()
        },
    ));

    let thread = cx
        .update(|cx| {
            connection.new_session(project, PathList::new(&[Path::new(path!("/test"))]), cx)
        })
        .await
        .unwrap();

    let request = thread.update(cx, |thread, cx| thread.send_raw("hello", cx));
    cx.run_until_parked();

    assert_eq!(
        thread.read_with(cx, |t, _| t.status()),
        ThreadStatus::Generating,
        "thread should be generating while the handler is parked"
    );

    // Replace the in-flight send_task with a no-op. Dropping the original
    // Task cancels its inner future, which drops `tx` without ever calling
    // `tx.send(...)`. This mirrors the production scenario where the
    // send_task future is cancelled before completion.
    thread.update(cx, |thread, _| {
        thread.running_turn.as_mut().unwrap().send_task = Task::ready(());
    });

    let result = request.await;
    assert_matches!(
        result,
        Ok(None),
        "outer task should resolve to Ok(None) on dropped tx, got {result:?}"
    );

    assert_eq!(
        thread.read_with(cx, |t, _| t.status()),
        ThreadStatus::Idle,
        "running_turn must be cleared even when tx was dropped without send"
    );
}

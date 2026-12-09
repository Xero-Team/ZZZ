use std::assert_matches;

use std::{ops::Range, path::Path, path::PathBuf, sync::Arc};

use acp_thread::MentionUri;
use agent::{ThreadStore, outline};
use agent_client_protocol::v1::schema as acp;
use base64::Engine as _;
use editor::{
    AnchorRangeExt as _, Editor, EditorMode, MultiBufferOffset, SelectionEffects,
    actions::{Cut, Paste},
};

use fs::FakeFs;
use futures::{FutureExt as _, StreamExt as _};
use gpui::{
    AppContext, ClipboardEntry, ClipboardItem, Entity, EventEmitter, ExternalPaths, FocusHandle,
    Focusable, Task, TestAppContext, VisualTestContext,
};
use lsp::{CompletionContext, CompletionTriggerKind};
use parking_lot::RwLock;
use project::{CompletionIntent, Project, ProjectPath};
use serde_json::{Value, json};

use text::Point;
use ui::{App, Context, IntoElement, Render, SharedString, Window};
use util::{path, paths::PathStyle, rel_path::rel_path};
use workspace::{AppState, Item, MultiWorkspace};

use crate::completion_provider::{AgentContextSelection, PromptContextType};
use crate::{
    conversation_view::tests::init_test,
    mention_set::insert_crease_for_mention,
    message_editor::{Mention, MessageEditor, SessionCapabilities, parse_mention_links},
};

#[test]
fn test_parse_mention_links() {
    // Single file mention
    let text = "[@bundle-mac](file:///Users/test/zzz/script/bundle-mac)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].0, 0..text.len());
    assert_matches!(mentions[0].1, MentionUri::File { .. });

    // Multiple mentions
    let text = "Check [@file1](file:///path/to/file1) and [@file2](file:///path/to/file2)!";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 2);

    // Text without mentions
    let text = "Just some regular text without mentions";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 0);

    // Malformed mentions (should be skipped)
    let text = "[@incomplete](invalid://uri) and [@missing](";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 0);

    // Mixed content with valid mention
    let text = "Before [@valid](file:///path/to/file) after";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].0.start, 7);

    // HTTP URL mention (Fetch)
    let text = "Check out [@docs](https://example.com/docs) for more info";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    assert_matches!(mentions[0].1, MentionUri::Fetch { .. });

    // Directory mention (trailing slash)
    let text = "[@src](file:///path/to/src/)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    assert_matches!(mentions[0].1, MentionUri::Directory { .. });

    // Multiple different mention types
    let text = "File [@f](file:///a) and URL [@u](https://b.com) and dir [@d](file:///c/)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 3);
    assert_matches!(mentions[0].1, MentionUri::File { .. });
    assert_matches!(mentions[1].1, MentionUri::Fetch { .. });
    assert_matches!(mentions[2].1, MentionUri::Directory { .. });

    // Adjacent mentions without separator
    let text = "[@a](file:///a)[@b](file:///b)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 2);

    // Regular markdown link (not a mention) should be ignored
    let text = "[regular link](https://example.com)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 0);

    // Incomplete mention link patterns
    let text = "[@name] without url and [@name( malformed";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 0);

    // Nested brackets in name portion
    let text = "[@name [with brackets]](file:///path/to/file)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].0, 0..text.len());

    // Deeply nested brackets
    let text = "[@outer [inner [deep]]](file:///path)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);

    // Unbalanced brackets should fail gracefully
    let text = "[@unbalanced [bracket](file:///path)";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 0);

    // Nested parentheses in URI (common in URLs with query params)
    let text = "[@wiki](https://en.wikipedia.org/wiki/Rust_(programming_language))";
    let mentions = parse_mention_links(text, PathStyle::local());
    assert_eq!(mentions.len(), 1);
    if let MentionUri::Fetch { url } = &mentions[0].1 {
        assert!(url.as_str().contains("Rust_(programming_language)"));
    } else {
        panic!("Expected Fetch URI");
    }
}

#[gpui::test]
async fn test_at_mention_removal(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = None;

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });
    let editor = message_editor.update(cx, |message_editor, _| message_editor.editor.clone());

    cx.run_until_parked();

    let completions = editor.update_in(cx, |editor, window, cx| {
        editor.set_text("Hello @file ", window, cx);
        let buffer = editor.buffer().read(cx).as_singleton().unwrap();
        let completion_provider = editor.completion_provider().unwrap();
        completion_provider.completions(
            &buffer,
            text::Anchor::max_for_buffer(buffer.read(cx).remote_id()),
            CompletionContext {
                trigger_kind: CompletionTriggerKind::TRIGGER_CHARACTER,
                trigger_character: Some("@".into()),
            },
            window,
            cx,
        )
    });
    let [_, completion]: [_; 2] = completions
        .await
        .unwrap()
        .into_iter()
        .flat_map(|response| response.completions)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();

    editor.update_in(cx, |editor, window, cx| {
        let snapshot = editor.buffer().read(cx).snapshot(cx);
        let range = snapshot
            .buffer_anchor_range_to_anchor_range(completion.replace_range)
            .unwrap();
        editor.edit([(range, completion.new_text)], cx);
        (completion.confirm.unwrap())(CompletionIntent::Complete, window, cx);
    });

    cx.run_until_parked();

    // Backspace over the inserted crease (and the following space).
    editor.update_in(cx, |editor, window, cx| {
        editor.backspace(&Default::default(), window, cx);
        editor.backspace(&Default::default(), window, cx);
    });

    let (content, _) = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await
        .unwrap();

    // We don't send a resource link for the deleted crease.
    pretty_assertions::assert_matches!(content.as_slice(), [acp::ContentBlock::Text { .. }]);
}

#[gpui::test]
async fn test_slash_command_validation(cx: &mut gpui::TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        "/test",
        json!({
            ".zzz": {
                "tasks.json": r#"[{"label": "test", "command": "echo"}]"#
            },
            "src": {
                "main.rs": "fn main() {}",
            },
        }),
    )
    .await;

    let project = Project::test(fs.clone(), ["/test".as_ref()], cx).await;
    let thread_store = None;
    let session_capabilities = Arc::new(RwLock::new(SessionCapabilities::new(
        acp::PromptCapabilities::default(),
        vec![],
    )));

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
    let workspace_handle = workspace.downgrade();
    let message_editor = workspace.update_in(cx, |_, window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace_handle.clone(),
                project.downgrade(),
                thread_store.clone(),
                None,
                session_capabilities.clone(),
                "Claude Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });
    let editor = message_editor.update(cx, |message_editor, _| message_editor.editor.clone());

    // Test that slash commands fail when no available_commands are set (empty list means no commands supported)
    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("/file test.txt", window, cx);
    });

    let contents_result = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await;

    // Should fail because available_commands is empty (no commands supported)
    assert!(contents_result.is_err());
    let error_message = contents_result.unwrap_err().to_string();
    assert!(error_message.contains("not supported by Claude Agent"));
    assert!(error_message.contains("Available commands: none"));

    // Now simulate Claude providing its list of available commands (which doesn't include file)
    session_capabilities
        .write()
        .set_available_commands(vec![acp::AvailableCommand::new("help", "Get help")]);

    // Test that unsupported slash commands trigger an error when we have a list of available commands
    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("/file test.txt", window, cx);
    });

    let contents_result = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await;

    assert!(contents_result.is_err());
    let error_message = contents_result.unwrap_err().to_string();
    assert!(error_message.contains("not supported by Claude Agent"));
    assert!(error_message.contains("/file"));
    assert!(error_message.contains("Available commands: /help"));

    // Test that supported commands work fine
    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("/help", window, cx);
    });

    let contents_result = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await;

    // Should succeed because /help is in available_commands
    assert!(contents_result.is_ok());

    // Test that regular text works fine
    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("Hello Claude!", window, cx);
    });

    let (content, _) = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await
        .unwrap();

    assert_eq!(content.len(), 1);
    if let acp::ContentBlock::Text(text) = &content[0] {
        assert_eq!(text.text, "Hello Claude!");
    } else {
        panic!("Expected ContentBlock::Text");
    }

    // Test that @ mentions still work
    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("Check this @", window, cx);
    });

    // The @ mention functionality should not be affected
    let (content, _) = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await
        .unwrap();

    assert_eq!(content.len(), 1);
    if let acp::ContentBlock::Text(text) = &content[0] {
        assert_eq!(text.text, "Check this @");
    } else {
        panic!("Expected ContentBlock::Text");
    }
}

struct MessageEditorItem(Entity<MessageEditor>);

impl Item for MessageEditorItem {
    type Event = ();

    fn include_in_nav_history() -> bool {
        false
    }

    fn tab_content_text(&self, _detail: usize, _cx: &App) -> SharedString {
        "Test".into()
    }
}

impl EventEmitter<()> for MessageEditorItem {}

impl Focusable for MessageEditorItem {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.0.read(cx).focus_handle(cx)
    }
}

impl Render for MessageEditorItem {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.0.clone().into_any_element()
    }
}

#[gpui::test]
async fn test_completion_provider_commands(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    let project = Project::test(app_state.fs.clone(), [path!("/dir").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let thread_store = None;
    let session_capabilities = Arc::new(RwLock::new(SessionCapabilities::new(
        acp::PromptCapabilities::default(),
        vec![
            acp::AvailableCommand::new("quick-math", "2 + 2 = 4 - 1 = 3"),
            acp::AvailableCommand::new("say-hello", "Say hello to whoever you want").input(
                acp::AvailableCommandInput::Unstructured(acp::UnstructuredCommandInput::new(
                    "<name>",
                )),
            ),
        ],
    )));

    let editor = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                thread_store.clone(),
                None,
                session_capabilities.clone(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        message_editor.read(cx).editor().clone()
    });

    cx.simulate_input("/");

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.text(cx), "/");
        assert!(editor.has_visible_completions_menu());

        assert_eq!(
            current_completion_labels_with_documentation(editor),
            &[
                ("quick-math".into(), "2 + 2 = 4 - 1 = 3".into()),
                ("say-hello".into(), "Say hello to whoever you want".into())
            ]
        );
        editor.set_text("", window, cx);
    });

    cx.simulate_input("/qui");

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.text(cx), "/qui");
        assert!(editor.has_visible_completions_menu());

        assert_eq!(
            current_completion_labels_with_documentation(editor),
            &[("quick-math".into(), "2 + 2 = 4 - 1 = 3".into())]
        );
        editor.set_text("", window, cx);
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        assert!(editor.has_visible_completions_menu());
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.display_text(cx), "/quick-math ");
        assert!(!editor.has_visible_completions_menu());
        editor.set_text("", window, cx);
    });

    cx.simulate_input("/say");

    editor.update_in(&mut cx, |editor, _window, cx| {
        assert_eq!(editor.display_text(cx), "/say");
        assert!(editor.has_visible_completions_menu());

        assert_eq!(
            current_completion_labels_with_documentation(editor),
            &[("say-hello".into(), "Say hello to whoever you want".into())]
        );
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        assert!(editor.has_visible_completions_menu());
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, _window, cx| {
        assert_eq!(editor.text(cx), "/say-hello ");
        assert_eq!(editor.display_text(cx), "/say-hello <name>");
        assert!(!editor.has_visible_completions_menu());
    });

    cx.simulate_input("GPT5");

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.text(cx), "/say-hello GPT5");
        assert_eq!(editor.display_text(cx), "/say-hello GPT5");
        assert!(!editor.has_visible_completions_menu());

        // Delete argument
        for _ in 0..5 {
            editor.backspace(&editor::actions::Backspace, window, cx);
        }
    });

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.text(cx), "/say-hello");
        // Hint is visible because argument was deleted
        assert_eq!(editor.display_text(cx), "/say-hello <name>");

        // Delete last command letter
        editor.backspace(&editor::actions::Backspace, window, cx);
    });

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, _window, cx| {
        // Hint goes away once command no longer matches an available one
        assert_eq!(editor.text(cx), "/say-hell");
        assert_eq!(editor.display_text(cx), "/say-hell");
        assert!(!editor.has_visible_completions_menu());
    });
}

#[gpui::test]
async fn test_context_completion_provider_mentions(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(
            path!("/dir"),
            json!({
                "editor": "",
                "a": {
                    "one.txt": "1",
                    "two.txt": "2",
                    "three.txt": "3",
                    "four.txt": "4"
                },
                "b": {
                    "five.txt": "5",
                    "six.txt": "6",
                    "seven.txt": "7",
                    "eight.txt": "8",
                },
                "x.png": "",
            }),
        )
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/dir").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let worktree = project.update(cx, |project, cx| {
        let mut worktrees = project.worktrees(cx).collect::<Vec<_>>();
        assert_eq!(worktrees.len(), 1);
        worktrees.pop().unwrap()
    });
    let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let paths = vec![
        rel_path("a/one.txt"),
        rel_path("a/two.txt"),
        rel_path("a/three.txt"),
        rel_path("a/four.txt"),
        rel_path("b/five.txt"),
        rel_path("b/six.txt"),
        rel_path("b/seven.txt"),
        rel_path("b/eight.txt"),
    ];

    let slash = PathStyle::local().primary_separator();

    let mut opened_editors = Vec::new();
    for path in paths {
        let buffer = workspace
            .update_in(&mut cx, |workspace, window, cx| {
                workspace.open_path(
                    ProjectPath {
                        worktree_id,
                        path: path.into(),
                    },
                    None,
                    false,
                    window,
                    cx,
                )
            })
            .await
            .unwrap();
        opened_editors.push(buffer);
    }

    let thread_store = cx.new(|cx| ThreadStore::new(cx));
    let session_capabilities = Arc::new(RwLock::new(SessionCapabilities::new(
        acp::PromptCapabilities::default(),
        vec![],
    )));

    let (message_editor, editor) = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store),
                None,
                session_capabilities.clone(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    cx.simulate_input("Lorem @");

    editor.update_in(&mut cx, |editor, window, cx| {
        assert_eq!(editor.text(cx), "Lorem @");
        assert!(editor.has_visible_completions_menu());

        assert_eq!(
            current_completion_labels(editor),
            &[
                format!("eight.txt b{slash}"),
                format!("seven.txt b{slash}"),
                format!("six.txt b{slash}"),
                format!("five.txt b{slash}"),
                "Files & Directories".into(),
                "Symbols".into()
            ]
        );
        editor.set_text("", window, cx);
    });

    message_editor.update(&mut cx, |editor, _cx| {
        editor.session_capabilities.write().set_prompt_capabilities(
            acp::PromptCapabilities::new()
                .image(true)
                .audio(true)
                .embedded_context(true),
        );
    });

    cx.simulate_input("Lorem ");

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "Lorem ");
        assert!(!editor.has_visible_completions_menu());
    });

    cx.simulate_input("@");

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "Lorem @");
        assert!(editor.has_visible_completions_menu());
        assert_eq!(
            current_completion_labels(editor),
            &[
                format!("eight.txt b{slash}"),
                format!("seven.txt b{slash}"),
                format!("six.txt b{slash}"),
                format!("five.txt b{slash}"),
                "Files & Directories".into(),
                "Symbols".into(),
                "Threads".into(),
                "Fetch".into()
            ]
        );
    });

    // Select and confirm "File"
    editor.update_in(&mut cx, |editor, window, cx| {
        assert!(editor.has_visible_completions_menu());
        editor.context_menu_next(&editor::actions::ContextMenuNext, window, cx);
        editor.context_menu_next(&editor::actions::ContextMenuNext, window, cx);
        editor.context_menu_next(&editor::actions::ContextMenuNext, window, cx);
        editor.context_menu_next(&editor::actions::ContextMenuNext, window, cx);
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    cx.run_until_parked();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "Lorem @file ");
        assert!(editor.has_visible_completions_menu());
    });

    cx.simulate_input("one");

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "Lorem @file one");
        assert!(editor.has_visible_completions_menu());
        assert_eq!(
            current_completion_labels(editor),
            vec![format!("one.txt a{slash}")]
        );
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        assert!(editor.has_visible_completions_menu());
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    let url_one = MentionUri::File {
        abs_path: path!("/dir/a/one.txt").into(),
    }
    .to_uri()
    .to_string();
    editor.update(&mut cx, |editor, cx| {
        let text = editor.text(cx);
        assert_eq!(text, format!("Lorem [@one.txt]({url_one}) "));
        assert!(!editor.has_visible_completions_menu());
        assert_eq!(fold_ranges(editor, cx).len(), 1);
    });

    let contents = message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .unwrap()
        .into_values()
        .collect::<Vec<_>>();

    {
        let [(uri, Mention::Text { content, .. })] = contents.as_slice() else {
            panic!("Unexpected mentions");
        };
        pretty_assertions::assert_eq!(content, "1");
        pretty_assertions::assert_eq!(
            uri,
            &MentionUri::parse(&url_one, PathStyle::local()).unwrap()
        );
    }

    cx.simulate_input(" ");

    editor.update(&mut cx, |editor, cx| {
        let text = editor.text(cx);
        assert_eq!(text, format!("Lorem [@one.txt]({url_one})  "));
        assert!(!editor.has_visible_completions_menu());
        assert_eq!(fold_ranges(editor, cx).len(), 1);
    });

    cx.simulate_input("Ipsum ");

    editor.update(&mut cx, |editor, cx| {
        let text = editor.text(cx);
        assert_eq!(text, format!("Lorem [@one.txt]({url_one})  Ipsum "),);
        assert!(!editor.has_visible_completions_menu());
        assert_eq!(fold_ranges(editor, cx).len(), 1);
    });

    cx.simulate_input("@file ");

    editor.update(&mut cx, |editor, cx| {
        let text = editor.text(cx);
        assert_eq!(text, format!("Lorem [@one.txt]({url_one})  Ipsum @file "),);
        assert!(editor.has_visible_completions_menu());
        assert_eq!(fold_ranges(editor, cx).len(), 1);
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    cx.run_until_parked();

    let contents = message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .unwrap()
        .into_values()
        .collect::<Vec<_>>();

    let url_eight = MentionUri::File {
        abs_path: path!("/dir/b/eight.txt").into(),
    }
    .to_uri()
    .to_string();

    {
        let [_, (uri, Mention::Text { content, .. })] = contents.as_slice() else {
            panic!("Unexpected mentions");
        };
        pretty_assertions::assert_eq!(content, "8");
        pretty_assertions::assert_eq!(
            uri,
            &MentionUri::parse(&url_eight, PathStyle::local()).unwrap()
        );
    }

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) ")
        );
        assert!(!editor.has_visible_completions_menu());
        assert_eq!(fold_ranges(editor, cx).len(), 2);
    });

    let plain_text_language = Arc::new(language::Language::new(
        language::LanguageConfig {
            name: "Plain Text".into(),
            matcher: language::LanguageMatcher {
                path_suffixes: vec!["txt".to_string()],
                ..Default::default()
            },
            ..Default::default()
        },
        None,
    ));

    // Register the language and fake LSP
    let language_registry = project.read_with(&cx, |project, _| project.languages().clone());
    language_registry.add(plain_text_language);

    let mut fake_language_servers = language_registry.register_fake_lsp(
        "Plain Text",
        language::FakeLspAdapter {
            capabilities: lsp::ServerCapabilities {
                workspace_symbol_provider: Some(lsp::OneOf::Left(true)),
                ..Default::default()
            },
            ..Default::default()
        },
    );

    // Open the buffer to trigger LSP initialization
    let buffer = project
        .update(&mut cx, |project, cx| {
            project.open_local_buffer(path!("/dir/a/one.txt"), cx)
        })
        .await
        .unwrap();

    // Register the buffer with language servers
    let _handle = project.update(&mut cx, |project, cx| {
        project.register_buffer_with_language_servers(&buffer, cx)
    });

    cx.run_until_parked();

    let fake_language_server = fake_language_servers.next().await.unwrap();
    fake_language_server.set_request_handler::<lsp::WorkspaceSymbolRequest, _, _>(
            move |_, _| async move {
                Ok(Some(lsp::WorkspaceSymbolResponse::Flat(vec![
                    #[expect(deprecated, reason = "the LSP type is deprecated upstream but is still what the protocol carries")]
                    lsp::SymbolInformation {
                        name: "MySymbol".into(),
                        location: lsp::Location {
                            uri: lsp::Uri::from_file_path(path!("/dir/a/one.txt")).unwrap(),
                            range: lsp::Range::new(
                                lsp::Position::new(0, 0),
                                lsp::Position::new(0, 1),
                            ),
                        },
                        kind: lsp::SymbolKind::CONSTANT,
                        tags: None,
                        container_name: None,
                        deprecated: None,
                    },
                ])))
            },
        );

    cx.simulate_input("@symbol ");

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) @symbol ")
        );
        assert!(editor.has_visible_completions_menu());
        assert_eq!(current_completion_labels(editor), &["MySymbol one.txt L1"]);
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    let symbol = MentionUri::Symbol {
        abs_path: path!("/dir/a/one.txt").into(),
        name: "MySymbol".into(),
        line_range: 0..=0,
    };

    let contents = message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .unwrap()
        .into_values()
        .collect::<Vec<_>>();

    {
        let [_, _, (uri, Mention::Text { content, .. })] = contents.as_slice() else {
            panic!("Unexpected mentions");
        };
        pretty_assertions::assert_eq!(content, "1");
        pretty_assertions::assert_eq!(uri, &symbol);
    }

    cx.run_until_parked();

    editor.read_with(&cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!(
                "Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) [@MySymbol]({}) ",
                symbol.to_uri(),
            )
        );
    });

    // Try to mention an "image" file that will fail to load
    cx.simulate_input("@file x.png");

    editor.update(&mut cx, |editor, cx| {
            assert_eq!(
                editor.text(cx),
                format!("Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) [@MySymbol]({}) @file x.png", symbol.to_uri())
            );
            assert!(editor.has_visible_completions_menu());
            assert_eq!(current_completion_labels(editor), &["x.png "]);
        });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    // Getting the message contents fails
    message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .expect_err("Should fail to load x.png");

    cx.run_until_parked();

    // Mention was removed
    editor.read_with(&cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!(
                "Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) [@MySymbol]({}) ",
                symbol.to_uri()
            )
        );
    });

    // Once more
    cx.simulate_input("@file x.png");

    editor.update(&mut cx, |editor, cx| {
                    assert_eq!(
                        editor.text(cx),
                        format!("Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) [@MySymbol]({}) @file x.png", symbol.to_uri())
                    );
                    assert!(editor.has_visible_completions_menu());
                    assert_eq!(current_completion_labels(editor), &["x.png "]);
                });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    // This time don't immediately get the contents, just let the confirmed completion settle
    cx.run_until_parked();

    // Mention was removed
    editor.read_with(&cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!(
                "Lorem [@one.txt]({url_one})  Ipsum [@eight.txt]({url_eight}) [@MySymbol]({}) ",
                symbol.to_uri()
            )
        );
    });

    // Now getting the contents succeeds, because the invalid mention was removed
    let contents = message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .unwrap();
    assert_eq!(contents.len(), 3);
}

fn fold_ranges(editor: &Editor, cx: &mut App) -> Vec<Range<Point>> {
    let snapshot = editor.buffer().read(cx).snapshot(cx);
    editor.display_map.update(cx, |display_map, cx| {
        display_map
            .snapshot(cx)
            .folds_in_range(MultiBufferOffset(0)..snapshot.len())
            .map(|fold| fold.range.to_point(&snapshot))
            .collect()
    })
}

fn current_completion_labels(editor: &Editor) -> Vec<String> {
    let completions = editor.current_completions().expect("Missing completions");
    completions
        .into_iter()
        .map(|completion| completion.label.text)
        .collect::<Vec<_>>()
}

fn current_completion_labels_with_documentation(editor: &Editor) -> Vec<(String, String)> {
    let completions = editor.current_completions().expect("Missing completions");
    completions
        .into_iter()
        .map(|completion| {
            (
                completion.label.text,
                completion
                    .documentation
                    .map_or_default(|d| d.text().to_string()),
            )
        })
        .collect::<Vec<_>>()
}

#[gpui::test]
async fn test_large_file_mention_fallback(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());

    // Create a large file that exceeds AUTO_OUTLINE_SIZE
    // Using plain text without a configured language, so no outline is available
    const LINE: &str = "This is a line of text in the file\n";
    let large_content = LINE.repeat(2 * (outline::AUTO_OUTLINE_SIZE / LINE.len()));
    assert!(large_content.len() > outline::AUTO_OUTLINE_SIZE);

    // Create a small file that doesn't exceed AUTO_OUTLINE_SIZE
    let small_content = "fn small_function() { /* small */ }\n";
    assert!(small_content.len() < outline::AUTO_OUTLINE_SIZE);

    fs.insert_tree(
        "/project",
        json!({
            "large_file.txt": large_content.clone(),
            "small_file.txt": small_content,
        }),
    )
    .await;

    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            let editor = MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            );
            // Enable embedded context so files are actually included
            editor
                .session_capabilities
                .write()
                .set_prompt_capabilities(acp::PromptCapabilities::new().embedded_context(true));
            editor
        })
    });

    // Test large file mention
    // Get the absolute path using the project's worktree
    let large_file_abs_path = project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().unwrap();
        let worktree_root = worktree.read(cx).abs_path();
        worktree_root.join("large_file.txt")
    });
    let large_file_task = message_editor.update(cx, |editor, cx| {
        editor.mention_set().update(cx, |set, cx| {
            set.confirm_mention_for_file(large_file_abs_path, true, cx)
        })
    });

    let large_file_mention = large_file_task.await.unwrap();
    match large_file_mention {
        Mention::Text { content, .. } => {
            // Should contain some of the content but not all of it
            assert!(
                content.contains(LINE),
                "Should contain some of the file content"
            );
            assert!(
                !content.contains(&LINE.repeat(100)),
                "Should not contain the full file"
            );
            // Should be much smaller than original
            assert!(
                content.len() < large_content.len() / 10,
                "Should be significantly truncated"
            );
        }
        _ => panic!("Expected Text mention for large file"),
    }

    // Test small file mention
    // Get the absolute path using the project's worktree
    let small_file_abs_path = project.read_with(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().unwrap();
        let worktree_root = worktree.read(cx).abs_path();
        worktree_root.join("small_file.txt")
    });
    let small_file_task = message_editor.update(cx, |editor, cx| {
        editor.mention_set().update(cx, |set, cx| {
            set.confirm_mention_for_file(small_file_abs_path, true, cx)
        })
    });

    let small_file_mention = small_file_task.await.unwrap();
    match small_file_mention {
        Mention::Text { content, .. } => {
            // Should contain the full actual content
            assert_eq!(content, small_content);
        }
        _ => panic!("Expected Text mention for small file"),
    }
}

#[gpui::test]
async fn test_insert_thread_summary(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    let session_id = acp::SessionId::new("thread-123");
    let title = Some("Previous Conversation".into());

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            let mut editor = MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            );
            editor.insert_thread_summary(session_id.clone(), title.clone(), window, cx);
            editor
        })
    });

    // Construct expected values for verification
    let expected_uri = MentionUri::Thread {
        id: session_id.clone(),
        name: title.as_ref().unwrap().to_string(),
    };
    let expected_title = title.as_ref().unwrap();
    let expected_link = format!("[@{}]({})", expected_title, expected_uri.to_uri());

    message_editor.read_with(cx, |editor, cx| {
            let text = editor.text(cx);

            assert!(
                text.contains(&expected_link),
                "Expected editor text to contain thread mention link.\nExpected substring: {}\nActual text: {}",
                expected_link,
                text
            );

            let mentions = editor.mention_set().read(cx).mentions();
            assert_eq!(
                mentions.len(),
                1,
                "Expected exactly one mention after inserting thread summary"
            );

            assert!(
                mentions.contains(&expected_uri),
                "Expected mentions to contain the thread URI"
            );
        });
}

#[gpui::test]
async fn test_insert_thread_summary_skipped_for_external_agents(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = None;

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            let mut editor = MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            );
            editor.insert_thread_summary(
                acp::SessionId::new("thread-123"),
                Some("Previous Conversation".into()),
                window,
                cx,
            );
            editor
        })
    });

    message_editor.read_with(cx, |editor, cx| {
        assert!(
            editor.text(cx).is_empty(),
            "Expected thread summary to be skipped for external agents"
        );
        assert!(
            editor.mention_set().read(cx).mentions().is_empty(),
            "Expected no mentions when thread summary is skipped"
        );
    });
}

#[gpui::test]
async fn test_thread_mode_hidden_when_disabled(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = None;

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });

    message_editor.update(cx, |editor, _cx| {
        editor
            .session_capabilities
            .write()
            .set_prompt_capabilities(acp::PromptCapabilities::new().embedded_context(true));
    });

    let supported_modes = {
        let app = cx.app.borrow();
        let _ = &app;
        message_editor
            .read(&app)
            .session_capabilities
            .read()
            .supported_modes(false)
    };

    assert!(
        !supported_modes.contains(&PromptContextType::Thread),
        "Expected thread mode to be hidden when thread mentions are disabled"
    );
}

#[gpui::test]
async fn test_thread_mode_visible_when_enabled(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });

    message_editor.update(cx, |editor, _cx| {
        editor
            .session_capabilities
            .write()
            .set_prompt_capabilities(acp::PromptCapabilities::new().embedded_context(true));
    });

    let supported_modes = {
        let app = cx.app.borrow();
        let _ = &app;
        message_editor
            .read(&app)
            .session_capabilities
            .read()
            .supported_modes(true)
    };

    assert!(
        supported_modes.contains(&PromptContextType::Thread),
        "Expected thread mode to be visible when enabled"
    );
}

#[gpui::test]
async fn test_whitespace_trimming(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file.rs": "fn main() {}"}))
        .await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });
    let editor = message_editor.update(cx, |message_editor, _| message_editor.editor.clone());

    cx.run_until_parked();

    editor.update_in(cx, |editor, window, cx| {
        editor.set_text("  \u{A0}してhello world  ", window, cx);
    });

    let (content, _) = message_editor
        .update(cx, |message_editor, cx| message_editor.contents(false, cx))
        .await
        .unwrap();

    assert_eq!(content, vec!["してhello world".into()]);
}

#[gpui::test]
async fn test_editor_respects_embedded_context_capability(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());

    let file_content = "fn main() { println!(\"Hello, world!\"); }\n";

    fs.insert_tree(
        "/project",
        json!({
            "src": {
                "main.rs": file_content,
            }
        }),
    )
    .await;

    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    let (message_editor, editor) = workspace.update_in(cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    cx.simulate_input("What is in @file main");

    editor.update_in(cx, |editor, window, cx| {
        assert!(editor.has_visible_completions_menu());
        assert_eq!(editor.text(cx), "What is in @file main");
        editor.confirm_completion(&editor::actions::ConfirmCompletion::default(), window, cx);
    });

    let content = message_editor
        .update(cx, |editor, cx| editor.contents(false, cx))
        .await
        .unwrap()
        .0;

    let main_rs_uri = if cfg!(windows) {
        "file:///C:/project/src/main.rs"
    } else {
        "file:///project/src/main.rs"
    };

    // When embedded context is `false` we should get a resource link
    pretty_assertions::assert_eq!(
        content,
        vec![
            "What is in ".into(),
            acp::ContentBlock::ResourceLink(acp::ResourceLink::new("main.rs", main_rs_uri))
        ]
    );

    message_editor.update(cx, |editor, _cx| {
        editor
            .session_capabilities
            .write()
            .set_prompt_capabilities(acp::PromptCapabilities::new().embedded_context(true))
    });

    let content = message_editor
        .update(cx, |editor, cx| editor.contents(false, cx))
        .await
        .unwrap()
        .0;

    // When embedded context is `true` we should get a resource
    pretty_assertions::assert_eq!(
        content,
        vec![
            "What is in ".into(),
            acp::ContentBlock::Resource(acp::EmbeddedResource::new(
                acp::EmbeddedResourceResource::TextResourceContents(
                    acp::TextResourceContents::new(file_content, main_rs_uri)
                )
            ))
        ]
    );
}

#[gpui::test]
async fn test_autoscroll_after_insert_selections(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(
            path!("/dir"),
            json!({
                "test.txt": "line1\nline2\nline3\nline4\nline5\n",
            }),
        )
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/dir").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let worktree = project.update(cx, |project, cx| {
        let mut worktrees = project.worktrees(cx).collect::<Vec<_>>();
        assert_eq!(worktrees.len(), 1);
        worktrees.pop().unwrap()
    });
    let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    // Open a regular editor with the created file, and select a portion of
    // the text that will be used for the selections that are meant to be
    // inserted in the agent panel.
    let editor = workspace
        .update_in(&mut cx, |workspace, window, cx| {
            workspace.open_path(
                ProjectPath {
                    worktree_id,
                    path: rel_path("test.txt").into(),
                },
                None,
                false,
                window,
                cx,
            )
        })
        .await
        .unwrap()
        .downcast::<Editor>()
        .unwrap();

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.change_selections(Default::default(), window, cx, |selections| {
            selections.select_ranges([Point::new(0, 0)..Point::new(0, 5)]);
        });
    });

    let thread_store = Some(cx.new(|cx| ThreadStore::new(cx)));

    // Create a new `MessageEditor`. The `EditorMode::full()` has to be used
    // to ensure we have a fixed viewport, so we can eventually actually
    // place the cursor outside of the visible area.
    let message_editor = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                thread_store.clone(),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::full(),
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });

        message_editor
    });

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.editor.update(cx, |editor, cx| {
            // Update the Agent Panel's Message Editor text to have 100
            // lines, ensuring that the cursor is set at line 90 and that we
            // then scroll all the way to the top, so the cursor's position
            // remains off screen.
            let mut lines = String::new();
            for _ in 1..=100 {
                lines.push_str(&"Another line in the agent panel's message editor\n");
            }
            editor.set_text(lines.as_str(), window, cx);
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([Point::new(90, 0)..Point::new(90, 0)]);
            });
            editor.set_scroll_position(gpui::Point::new(0., 0.), window, cx);
        });
    });

    cx.run_until_parked();

    // Before proceeding, let's assert that the cursor is indeed off screen,
    // otherwise the rest of the test doesn't make sense.
    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.editor.update(cx, |editor, cx| {
            let snapshot = editor.snapshot(window, cx);
            let cursor_row = editor.selections.newest::<Point>(&snapshot).head().row;
            let scroll_top = snapshot.scroll_position().y as u32;
            let visible_lines = editor.visible_line_count().unwrap() as u32;
            let visible_range = scroll_top..(scroll_top + visible_lines);

            assert!(!visible_range.contains(&cursor_row));
        })
    });

    let text_editor_selection = editor.update(&mut cx, |editor, cx| {
        let multibuffer = editor.buffer().read(cx);
        let buffer = multibuffer.as_singleton().unwrap();
        let buffer_snapshot = buffer.read(cx).snapshot();
        let start = buffer_snapshot.anchor_before(0);
        let end = buffer_snapshot.anchor_after(5);
        AgentContextSelection::Editor(vec![(buffer, start..end)])
    });

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.insert_selections(text_editor_selection, window, cx);
    });

    cx.run_until_parked();

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.editor.update(cx, |editor, cx| {
            let snapshot = editor.snapshot(window, cx);
            let cursor_row = editor.selections.newest::<Point>(&snapshot).head().row;
            let scroll_top = snapshot.scroll_position().y as u32;
            let visible_lines = editor.visible_line_count().unwrap() as u32;
            let visible_range = scroll_top..(scroll_top + visible_lines);

            assert!(visible_range.contains(&cursor_row));
        })
    });
}

#[gpui::test]
async fn test_insert_context_with_multibyte_characters(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(path!("/dir"), json!({}))
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/dir").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let thread_store = cx.new(|cx| ThreadStore::new(cx));

    let (message_editor, editor) = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store.clone()),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.set_text("😄😄", window, cx);
    });

    cx.run_until_parked();

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.insert_context_type("file", window, cx);
    });

    cx.run_until_parked();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "😄😄@file");
    });
}

#[gpui::test]
async fn test_paste_mention_link_with_multiple_selections(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(path!("/project"), json!({"file.txt": "content"}))
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/project").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let thread_store = cx.new(|cx| ThreadStore::new(cx));

    let (message_editor, editor) = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.set_text(
            "AAAAAAAAAAAAAAAAAAAAAAAAA     AAAAAAAAAAAAAAAAAAAAAAAAA",
            window,
            cx,
        );
    });

    cx.run_until_parked();

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.change_selections(SelectionEffects::no_scroll(), window, cx, |s| {
            s.select_ranges([
                MultiBufferOffset(0)..MultiBufferOffset(25), // First selection (large)
                MultiBufferOffset(30)..MultiBufferOffset(55), // Second selection (newest)
            ]);
        });
    });

    let mention_link = "[@f](file:///test.txt)";
    cx.write_to_clipboard(ClipboardItem::new_string(mention_link.into()));

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.paste(&Paste, window, cx);
    });

    let text = editor.update(&mut cx, |editor, cx| editor.text(cx));
    assert!(
        text.contains("[@f](file:///test.txt)"),
        "Expected mention link to be pasted, got: {}",
        text
    );
}

#[gpui::test]
async fn test_paste_text_with_unparseable_mention_link_pastes_once(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.txt": "content"}), cx).await;

    // A bracketed `@name` with no target parses as no mention at all, so the
    // text has to stay on the plain-paste path.
    let pasted_text = "ping [@someone] about the report";
    cx.write_to_clipboard(ClipboardItem::new_string(pasted_text.into()));

    message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.paste(&Paste, window, cx);
    });

    let text = editor.update(&mut cx, |editor, cx| editor.text(cx));
    assert_eq!(text, pasted_text, "text must be pasted exactly once");
}

#[gpui::test]
async fn test_copy_with_selection_mentions_serializes_links(cx: &mut TestAppContext) {
    init_test(cx);

    let (source_message_editor, _source_editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.rs": "line 1\nline 2\nline 3\nline 4\n"}), cx)
            .await;

    let workspace = source_message_editor.read_with(&cx, |message_editor, _| {
        message_editor.workspace.upgrade().expect("workspace")
    });
    let project = workspace.read_with(&cx, |workspace, _| workspace.project().clone());

    let source_text = "selection needs work\nselection looks fine";
    let first_range = 0..9;
    let second_start = "selection needs work\n".len();
    let second_range = second_start..(second_start + "selection".len());
    let first_uri = MentionUri::Selection {
        abs_path: Some(path!("/project/file.rs").into()),
        line_range: 0..=1,
        column: None,
    };
    let second_uri = MentionUri::Selection {
        abs_path: Some(path!("/project/file.rs").into()),
        line_range: 2..=3,
        column: None,
    };

    source_message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.set_text(source_text, window, cx);

        let snapshot = message_editor
            .editor
            .read(cx)
            .buffer()
            .read(cx)
            .snapshot(cx);
        for (range, uri, content) in [
            (
                first_range.clone(),
                first_uri.clone(),
                "line 1\nline 2\n".to_string(),
            ),
            (
                second_range.clone(),
                second_uri.clone(),
                "line 3\nline 4\n".to_string(),
            ),
        ] {
            let Some((crease_id, tx)) = insert_crease_for_mention(
                snapshot
                    .anchor_to_buffer_anchor(snapshot.anchor_before(MultiBufferOffset(range.start)))
                    .expect("selection mention anchor should map to a buffer")
                    .0,
                range.len(),
                uri.name().into(),
                uri.icon_path(cx),
                uri.tooltip_text(),
                Some(uri.clone()),
                Some(message_editor.workspace.clone()),
                None,
                message_editor.editor.clone(),
                window,
                cx,
            ) else {
                panic!("expected mention crease insertion");
            };
            drop(tx);

            message_editor.mention_set.update(cx, |mention_set, _cx| {
                mention_set.insert_mention(
                    crease_id,
                    uri,
                    Task::ready(Ok(Mention::Text {
                        content,
                        tracked_buffers: Vec::new(),
                    }))
                    .shared(),
                );
            });
        }

        let buffer_len = snapshot.len();
        message_editor.editor.update(cx, |editor, cx| {
            editor.change_selections(Default::default(), window, cx, |selections| {
                selections.select_ranges([MultiBufferOffset(0)..buffer_len]);
            });
        });
    });

    let copied_text = source_message_editor.update(&mut cx, |message_editor, cx| {
        message_editor
            .serialize_selection_with_mentions(false, cx)
            .map(|(text, _)| text)
            .expect("selection mentions should serialize")
    });
    let expected_text = format!(
        "{} needs work\n{} looks fine",
        first_uri.as_link(),
        second_uri.as_link()
    );
    assert_eq!(copied_text, expected_text);

    let target_message_editor = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let thread_store = cx.new(|cx| ThreadStore::new(cx));
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        message_editor
    });

    cx.write_to_clipboard(ClipboardItem::new_string(copied_text));
    target_message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.paste(&Paste, window, cx);
    });
    cx.run_until_parked();

    let target_text = target_message_editor.read_with(&cx, |message_editor, cx| {
        message_editor.editor.read(cx).text(cx)
    });
    assert_eq!(target_text, expected_text);

    let contents = mention_contents(&target_message_editor, &mut cx).await;
    assert_eq!(contents.len(), 2);
    assert!(contents.iter().any(|(uri, _)| uri == &first_uri));
    assert!(contents.iter().any(|(uri, _)| uri == &second_uri));
}

struct SelectionMentionFixture {
    message_editor: Entity<MessageEditor>,
    first_uri: MentionUri,
    first_range: Range<usize>,
    second_uri: MentionUri,
    second_range: Range<usize>,
    buffer_len: MultiBufferOffset,
}

async fn setup_selection_mention_fixture(
    cx: &mut TestAppContext,
) -> (SelectionMentionFixture, VisualTestContext) {
    let (message_editor, _source_editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.rs": "line 1\nline 2\nline 3\nline 4\n"}), cx)
            .await;

    let source_text = "selection needs work\nselection looks fine";
    let first_range = 0..9;
    let second_start = "selection needs work\n".len();
    let second_range = second_start..(second_start + "selection".len());
    let first_uri = MentionUri::Selection {
        abs_path: Some(path!("/project/file.rs").into()),
        line_range: 0..=1,
        column: None,
    };
    let second_uri = MentionUri::Selection {
        abs_path: Some(path!("/project/file.rs").into()),
        line_range: 2..=3,
        column: None,
    };

    let buffer_len = message_editor.update_in(&mut cx, |message_editor, window, cx| {
        message_editor.set_text(source_text, window, cx);

        let snapshot = message_editor
            .editor
            .read(cx)
            .buffer()
            .read(cx)
            .snapshot(cx);
        for (range, uri, content) in [
            (
                first_range.clone(),
                first_uri.clone(),
                "line 1\nline 2\n".to_string(),
            ),
            (
                second_range.clone(),
                second_uri.clone(),
                "line 3\nline 4\n".to_string(),
            ),
        ] {
            let Some((crease_id, tx)) = insert_crease_for_mention(
                snapshot
                    .anchor_to_buffer_anchor(snapshot.anchor_before(MultiBufferOffset(range.start)))
                    .expect("selection mention anchor should map to a buffer")
                    .0,
                range.len(),
                uri.name().into(),
                uri.icon_path(cx),
                uri.tooltip_text(),
                Some(uri.clone()),
                Some(message_editor.workspace.clone()),
                None,
                message_editor.editor.clone(),
                window,
                cx,
            ) else {
                panic!("expected mention crease insertion");
            };
            drop(tx);

            message_editor.mention_set.update(cx, |mention_set, _cx| {
                mention_set.insert_mention(
                    crease_id,
                    uri,
                    Task::ready(Ok(Mention::Text {
                        content,
                        tracked_buffers: Vec::new(),
                    }))
                    .shared(),
                );
            });
        }

        snapshot.len()
    });

    (
        SelectionMentionFixture {
            message_editor,
            first_uri,
            first_range,
            second_uri,
            second_range,
            buffer_len,
        },
        cx,
    )
}

#[gpui::test]
async fn test_serialized_copy_text_selection_covers_only_mention(cx: &mut TestAppContext) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    fixture
        .message_editor
        .update_in(&mut cx, |message_editor, window, cx| {
            let range = fixture.first_range.clone();
            message_editor.editor.update(cx, |editor, cx| {
                editor.change_selections(Default::default(), window, cx, |selections| {
                    selections.select_ranges([
                        MultiBufferOffset(range.start)..MultiBufferOffset(range.end)
                    ]);
                });
            });
        });

    let copied = fixture
        .message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .serialize_selection_with_mentions(false, cx)
                .map(|(text, _)| text)
        });

    assert_eq!(copied, Some(fixture.first_uri.as_link().to_string()));
}

#[gpui::test]
async fn test_serialized_copy_text_returns_none_when_mentions_outside_selection(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    let between_start = fixture.first_range.end;
    let between_end = fixture.second_range.start - 1;

    fixture
        .message_editor
        .update_in(&mut cx, |message_editor, window, cx| {
            message_editor.editor.update(cx, |editor, cx| {
                editor.change_selections(Default::default(), window, cx, |selections| {
                    selections.select_ranges([
                        MultiBufferOffset(between_start)..MultiBufferOffset(between_end)
                    ]);
                });
            });
        });

    let copied = fixture
        .message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor
                .serialize_selection_with_mentions(false, cx)
                .map(|(text, _)| text)
        });

    assert_eq!(copied, None);
}

#[gpui::test]
async fn test_draft_content_blocks_snapshot_preserves_selection_mentions(cx: &mut TestAppContext) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    let blocks = fixture.message_editor.update(&mut cx, |editor, cx| {
        editor
            .session_capabilities
            .write()
            .set_prompt_capabilities(acp::PromptCapabilities::new().embedded_context(true));
        editor.draft_content_blocks_snapshot(cx)
    });

    // Each selection mention must round-trip as a `Resource` block carrying
    // its URI and content, not as a `Text` block containing the fold
    // placeholder string.
    let resource_uris: Vec<&str> = blocks
        .iter()
        .filter_map(|block| match block {
            acp::ContentBlock::Resource(acp::EmbeddedResource {
                resource:
                    acp::EmbeddedResourceResource::TextResourceContents(acp::TextResourceContents {
                        uri,
                        ..
                    }),
                ..
            }) => Some(uri.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        resource_uris.len(),
        2,
        "snapshot should emit one Resource block per selection mention; got {blocks:#?}"
    );
    assert!(resource_uris.contains(&fixture.first_uri.to_uri().to_string().as_str()));
    for block in &blocks {
        if let acp::ContentBlock::Text(text) = block {
            assert!(
                !text.text.split_whitespace().any(|word| word == "selection"),
                "text block must not contain bare fold placeholder: {:?}",
                text.text
            );
        }
    }
}

#[gpui::test]
async fn test_cut_with_selection_mentions_serializes_and_removes(cx: &mut TestAppContext) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    let buffer_len = fixture.buffer_len;
    fixture
        .message_editor
        .update_in(&mut cx, |message_editor, window, cx| {
            message_editor.editor.update(cx, |editor, cx| {
                editor.change_selections(Default::default(), window, cx, |selections| {
                    selections.select_ranges([MultiBufferOffset(0)..buffer_len]);
                });
            });
            message_editor.cut(&Cut, window, cx);
        });

    let expected_text = format!(
        "{} needs work\n{} looks fine",
        fixture.first_uri.as_link(),
        fixture.second_uri.as_link()
    );

    let clipboard_text = cx
        .read_from_clipboard()
        .and_then(|item| match item.entries().first().cloned() {
            Some(ClipboardEntry::String(entry)) => Some(entry.text().clone()),
            _ => None,
        })
        .expect("cut should write serialized text to clipboard");
    assert_eq!(clipboard_text, expected_text);

    let remaining_text = fixture.message_editor.read_with(&cx, |message_editor, cx| {
        message_editor.editor.read(cx).text(cx)
    });
    assert_eq!(remaining_text, "");
}

#[gpui::test]
async fn test_cut_with_empty_cursor_on_mention_line_removes_whole_line(cx: &mut TestAppContext) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    let cursor_offset = MultiBufferOffset(fixture.first_range.end + 4);
    fixture
        .message_editor
        .update_in(&mut cx, |message_editor, window, cx| {
            message_editor.editor.update(cx, |editor, cx| {
                editor.change_selections(Default::default(), window, cx, |selections| {
                    selections.select_ranges([cursor_offset..cursor_offset]);
                });
            });
            message_editor.cut(&Cut, window, cx);
        });

    let clipboard_text = cx
        .read_from_clipboard()
        .and_then(|item| match item.entries().first().cloned() {
            Some(ClipboardEntry::String(entry)) => Some(entry.text().clone()),
            _ => None,
        })
        .expect("cut should write serialized text to clipboard");
    assert_eq!(
        clipboard_text,
        format!("{} needs work\n", fixture.first_uri.as_link())
    );

    let remaining_text = fixture.message_editor.read_with(&cx, |message_editor, cx| {
        message_editor.editor.read(cx).text(cx)
    });
    assert_eq!(remaining_text, "selection looks fine");
}

#[gpui::test]
async fn test_serialized_cut_text_returns_none_when_mentions_outside_selection(
    cx: &mut TestAppContext,
) {
    init_test(cx);

    let (fixture, mut cx) = setup_selection_mention_fixture(cx).await;

    let between_start = fixture.first_range.end;
    let between_end = fixture.second_range.start - 1;
    fixture
        .message_editor
        .update_in(&mut cx, |message_editor, window, cx| {
            message_editor.editor.update(cx, |editor, cx| {
                editor.change_selections(Default::default(), window, cx, |selections| {
                    selections.select_ranges([
                        MultiBufferOffset(between_start)..MultiBufferOffset(between_end)
                    ]);
                });
            });
        });

    let result = fixture
        .message_editor
        .update(&mut cx, |message_editor, cx| {
            message_editor.serialize_selection_with_mentions(true, cx)
        });

    assert!(
        result.is_none(),
        "serialize_selection_with_mentions should return None so the default editor cut runs"
    );
}

#[gpui::test]
async fn test_paste_mention_link_with_completion_trigger_does_not_panic(cx: &mut TestAppContext) {
    init_test(cx);

    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(path!("/project"), json!({"file.txt": "content"}))
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/project").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let thread_store = cx.new(|cx| ThreadStore::new(cx));

    let (_message_editor, editor) = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    cx.simulate_input("@");

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), "@");
        assert!(editor.has_visible_completions_menu());
    });

    cx.write_to_clipboard(ClipboardItem::new_string("[@f](file:///test.txt) @".into()));
    cx.dispatch_action(Paste);

    editor.update(&mut cx, |editor, cx| {
        assert!(editor.text(cx).contains("[@f](file:///test.txt)"));
    });
}

#[gpui::test]
async fn test_paste_external_file_path_inserts_file_mention(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.txt": "content"}), cx).await;
    paste_external_paths(
        &message_editor,
        vec![PathBuf::from(path!("/project/file.txt"))],
        &mut cx,
    );

    let expected_uri = MentionUri::File {
        abs_path: path!("/project/file.txt").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), format!("[@file.txt]({expected_uri}) "));
    });

    let contents = mention_contents(&message_editor, &mut cx).await;

    let [(uri, Mention::Text { content, .. })] = contents.as_slice() else {
        panic!("Unexpected mentions");
    };
    assert_eq!(content, "content");
    assert_eq!(
        uri,
        &MentionUri::File {
            abs_path: path!("/project/file.txt").into(),
        }
    );
}

#[gpui::test]
async fn test_paste_external_file_path_with_line_breaks_in_name(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"a\r\nb.txt": "content"}), cx).await;
    paste_external_paths(
        &message_editor,
        vec![PathBuf::from(path!("/project/a\r\nb.txt"))],
        &mut cx,
    );

    let expected_uri = MentionUri::File {
        abs_path: path!("/project/a\r\nb.txt").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), format!("[@a\nb.txt]({expected_uri}) "));
    });

    let contents = mention_contents(&message_editor, &mut cx).await;
    let [(uri, Mention::Text { content, .. })] = contents.as_slice() else {
        panic!("Unexpected mentions");
    };
    assert_eq!(content, "content");
    assert_eq!(
        uri,
        &MentionUri::File {
            abs_path: path!("/project/a\r\nb.txt").into(),
        }
    );
}

#[gpui::test]
async fn test_paste_external_directory_path_inserts_directory_mention(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) = setup_paste_test_message_editor(
        json!({
            "src": {
                "main.rs": "fn main() {}\n",
            }
        }),
        cx,
    )
    .await;
    paste_external_paths(
        &message_editor,
        vec![PathBuf::from(path!("/project/src"))],
        &mut cx,
    );

    let expected_uri = MentionUri::Directory {
        abs_path: path!("/project/src").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(editor.text(cx), format!("[@src]({expected_uri}) "));
    });

    let contents = mention_contents(&message_editor, &mut cx).await;

    let [(uri, Mention::Link)] = contents.as_slice() else {
        panic!("Unexpected mentions");
    };
    assert_eq!(
        uri,
        &MentionUri::Directory {
            abs_path: path!("/project/src").into(),
        }
    );
}

#[gpui::test]
async fn test_paste_external_file_path_inserts_at_cursor(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.txt": "content"}), cx).await;

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.set_text("Hello world", window, cx);
        editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
            selections.select_ranges([MultiBufferOffset(6)..MultiBufferOffset(6)]);
        });
    });

    paste_external_paths(
        &message_editor,
        vec![PathBuf::from(path!("/project/file.txt"))],
        &mut cx,
    );

    let expected_uri = MentionUri::File {
        abs_path: path!("/project/file.txt").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("Hello [@file.txt]({expected_uri}) world")
        );
    });
}

#[gpui::test]
async fn test_paste_mixed_external_image_without_extension_and_file_path(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.txt": "content"}), cx).await;

    message_editor.update(&mut cx, |message_editor, _cx| {
        message_editor
            .session_capabilities
            .write()
            .set_prompt_capabilities(acp::PromptCapabilities::new().image(true));
    });

    let temporary_image_path = write_test_png_file(None);
    paste_external_paths(
        &message_editor,
        vec![
            temporary_image_path.clone(),
            PathBuf::from(path!("/project/file.txt")),
        ],
        &mut cx,
    );

    let image_name = temporary_image_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Image")
        .to_string();
    std::fs::remove_file(&temporary_image_path).expect("remove temp png");

    let expected_file_uri = MentionUri::File {
        abs_path: path!("/project/file.txt").into(),
    }
    .to_uri()
    .to_string();
    let expected_image_uri = MentionUri::PastedImage {
        name: image_name.clone(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("[@{image_name}]({expected_image_uri}) [@file.txt]({expected_file_uri}) ")
        );
    });

    let contents = mention_contents(&message_editor, &mut cx).await;

    assert_eq!(contents.len(), 2);
    assert!(contents.iter().any(|(uri, mention)| {
        matches!(uri, MentionUri::PastedImage { .. }) && matches!(mention, Mention::Image(_))
    }));
    assert!(contents.iter().any(|(uri, mention)| {
        *uri == MentionUri::File {
            abs_path: path!("/project/file.txt").into(),
        } && matches!(
            mention,
            Mention::Text {
                content,
                tracked_buffers: _,
            } if content == "content"
        )
    }));
}

#[gpui::test]
async fn test_dragged_file_path_inserts_at_cursor(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) =
        setup_paste_test_message_editor(json!({"file.txt": "content"}), cx).await;

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.set_text("Hello world", window, cx);
        editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
            selections.select_ranges([MultiBufferOffset(6)..MultiBufferOffset(6)]);
        });
    });

    insert_dragged_project_paths(&message_editor, vec!["file.txt"], &mut cx);

    let expected_uri = MentionUri::File {
        abs_path: path!("/project/file.txt").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("Hello [@file.txt]({expected_uri}) world")
        );
    });
}

#[gpui::test]
async fn test_dragged_file_paths_insert_in_order_at_cursor(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, editor, mut cx) = setup_paste_test_message_editor(
        json!({
            "one.txt": "one",
            "two.txt": "two",
        }),
        cx,
    )
    .await;

    editor.update_in(&mut cx, |editor, window, cx| {
        editor.set_text("Hello world", window, cx);
        editor.change_selections(SelectionEffects::no_scroll(), window, cx, |selections| {
            selections.select_ranges([MultiBufferOffset(6)..MultiBufferOffset(6)]);
        });
    });

    insert_dragged_project_paths(&message_editor, vec!["one.txt", "two.txt"], &mut cx);

    let first_uri = MentionUri::File {
        abs_path: path!("/project/one.txt").into(),
    }
    .to_uri()
    .to_string();
    let second_uri = MentionUri::File {
        abs_path: path!("/project/two.txt").into(),
    }
    .to_uri()
    .to_string();

    editor.update(&mut cx, |editor, cx| {
        assert_eq!(
            editor.text(cx),
            format!("Hello [@one.txt]({first_uri}) [@two.txt]({second_uri}) world")
        );
    });
}

async fn setup_paste_test_message_editor(
    project_tree: Value,
    cx: &mut TestAppContext,
) -> (Entity<MessageEditor>, Entity<Editor>, VisualTestContext) {
    let app_state = cx.update(AppState::test);

    cx.update(|cx| {
        editor::init(cx);
        workspace::init(app_state.clone(), cx);
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(path!("/project"), project_tree)
        .await;

    let project = Project::test(app_state.fs.clone(), [path!("/project").as_ref()], cx).await;
    let window = cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();

    let mut cx = VisualTestContext::from_window(window.into(), cx);

    let thread_store = cx.new(|cx| ThreadStore::new(cx));

    let (message_editor, editor) = workspace.update_in(&mut cx, |workspace, window, cx| {
        let workspace_handle = cx.weak_entity();
        let message_editor = cx.new(|cx| {
            MessageEditor::new(
                workspace_handle,
                project.downgrade(),
                Some(thread_store),
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    max_lines: None,
                    min_lines: 1,
                },
                window,
                cx,
            )
        });
        workspace.active_pane().update(cx, |pane, cx| {
            pane.add_item(
                Box::new(cx.new(|_| MessageEditorItem(message_editor.clone()))),
                true,
                true,
                None,
                window,
                cx,
            );
        });
        message_editor.read(cx).focus_handle(cx).focus(window, cx);
        let editor = message_editor.read(cx).editor().clone();
        (message_editor, editor)
    });

    (message_editor, editor, cx)
}

fn paste_external_paths(
    message_editor: &Entity<MessageEditor>,
    paths: Vec<PathBuf>,
    cx: &mut VisualTestContext,
) {
    cx.write_to_clipboard(ClipboardItem {
        entries: vec![ClipboardEntry::ExternalPaths(ExternalPaths(paths.into()))],
    });

    message_editor.update_in(cx, |message_editor, window, cx| {
        message_editor.paste(&Paste, window, cx);
    });
    cx.run_until_parked();
}

fn insert_dragged_project_paths(
    message_editor: &Entity<MessageEditor>,
    paths: Vec<&str>,
    cx: &mut VisualTestContext,
) {
    message_editor.update_in(cx, |message_editor, window, cx| {
        let workspace = message_editor
            .workspace
            .upgrade()
            .expect("workspace should be available");
        let project = workspace.read(cx).project().clone();
        let paths = paths
            .into_iter()
            .map(|path| {
                project
                    .read(cx)
                    .find_project_path(PathBuf::from(path!("/project")).join(path), cx)
                    .expect("project path should resolve")
            })
            .collect();

        message_editor.insert_dragged_files(paths, vec![], window, cx);
    });
    cx.run_until_parked();
}

async fn mention_contents(
    message_editor: &Entity<MessageEditor>,
    cx: &mut VisualTestContext,
) -> Vec<(MentionUri, Mention)> {
    message_editor
        .update(cx, |message_editor, cx| {
            message_editor
                .mention_set()
                .update(cx, |mention_set, cx| mention_set.contents(false, cx))
        })
        .await
        .unwrap()
        .into_values()
        .collect::<Vec<_>>()
}

fn write_test_png_file(extension: Option<&str>) -> PathBuf {
    let bytes = base64::prelude::BASE64_STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")
            .expect("decode png");
    let file_name = match extension {
        Some(extension) => format!("zzz-agent-ui-test-{}.{}", uuid::Uuid::new_v4(), extension),
        None => format!("zzz-agent-ui-test-{}", uuid::Uuid::new_v4()),
    };
    let path = std::env::temp_dir().join(file_name);
    std::fs::write(&path, bytes).expect("write temp png");
    path
}

// Helper that creates a minimal MessageEditor inside a window, returning both
// the entity and the underlying VisualTestContext so callers can drive updates.
async fn setup_message_editor(
    cx: &mut TestAppContext,
) -> (Entity<MessageEditor>, &mut VisualTestContext) {
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file.txt": ""})).await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                None,
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });

    cx.run_until_parked();
    (message_editor, cx)
}

#[gpui::test]
async fn test_set_message_plain_text(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, cx) = setup_message_editor(cx).await;

    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "hello world".to_string(),
            ))],
            window,
            cx,
        );
    });

    let text = message_editor.update(cx, |editor, cx| editor.text(cx));
    assert_eq!(text, "hello world");
    assert!(!message_editor.update(cx, |editor, cx| editor.is_empty(cx)));
}

#[gpui::test]
async fn test_set_message_replaces_existing_content(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, cx) = setup_message_editor(cx).await;

    // Set initial content.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "old content".to_string(),
            ))],
            window,
            cx,
        );
    });

    // Replace with new content.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "new content".to_string(),
            ))],
            window,
            cx,
        );
    });

    let text = message_editor.update(cx, |editor, cx| editor.text(cx));
    assert_eq!(
        text, "new content",
        "set_message should replace old content"
    );
}

#[gpui::test]
async fn test_append_message_to_empty_editor(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, cx) = setup_message_editor(cx).await;

    message_editor.update_in(cx, |editor, window, cx| {
        editor.append_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "appended".to_string(),
            ))],
            Some("\n\n"),
            window,
            cx,
        );
    });

    let text = message_editor.update(cx, |editor, cx| editor.text(cx));
    assert_eq!(
        text, "appended",
        "No separator should be inserted when the editor is empty"
    );
}

#[gpui::test]
async fn test_append_message_to_non_empty_editor(cx: &mut TestAppContext) {
    init_test(cx);
    let (message_editor, cx) = setup_message_editor(cx).await;

    // Seed initial content.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "initial".to_string(),
            ))],
            window,
            cx,
        );
    });

    // Append with separator.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.append_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "appended".to_string(),
            ))],
            Some("\n\n"),
            window,
            cx,
        );
    });

    let text = message_editor.update(cx, |editor, cx| editor.text(cx));
    assert_eq!(
        text, "initial\n\nappended",
        "Separator should appear between existing and appended content"
    );
}

#[gpui::test]
async fn test_append_message_preserves_mention_offset(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree("/project", json!({"file.txt": "content"}))
        .await;
    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;

    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());

    let message_editor = cx.update(|window, cx| {
        cx.new(|cx| {
            MessageEditor::new(
                workspace.downgrade(),
                project.downgrade(),
                None,
                None,
                Default::default(),
                "Test Agent".into(),
                "Test",
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                window,
                cx,
            )
        })
    });

    cx.run_until_parked();

    // Seed plain-text prefix so the editor is non-empty before appending.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.set_message(
            vec![acp::ContentBlock::Text(acp::TextContent::new(
                "prefix text".to_string(),
            ))],
            window,
            cx,
        );
    });

    // Append a message that contains a ResourceLink mention.
    message_editor.update_in(cx, |editor, window, cx| {
        editor.append_message(
            vec![acp::ContentBlock::ResourceLink(acp::ResourceLink::new(
                "file.txt",
                "file:///project/file.txt",
            ))],
            Some("\n\n"),
            window,
            cx,
        );
    });

    cx.run_until_parked();

    // The mention should be registered in the mention_set so that contents()
    // will emit it as a structured block rather than plain text.
    let mention_uris =
        message_editor.update(cx, |editor, cx| editor.mention_set.read(cx).mentions());
    assert_eq!(
        mention_uris.len(),
        1,
        "Expected exactly one mention in the mention_set after append, got: {mention_uris:?}"
    );

    // The editor text should start with the prefix, then the separator, then
    // the mention placeholder — confirming the offset was computed correctly.
    let text = message_editor.update(cx, |editor, cx| editor.text(cx));
    assert!(
        text.starts_with("prefix text\n\n"),
        "Expected text to start with 'prefix text\\n\\n', got: {text:?}"
    );
}

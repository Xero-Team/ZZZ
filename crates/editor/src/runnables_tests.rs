//! Tests for runnables.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::{sync::Arc, time::Duration};

use futures::StreamExt as _;
use gpui::{AppContext as _, Entity, Task, TestAppContext};
use indoc::indoc;
use language::{ContextProvider, FakeLspAdapter, markdown_lang};
use languages::rust_lang;
use lsp::LanguageServerName;
use multi_buffer::{MultiBuffer, PathKey};
use project::{
    FakeFs, Project, ProjectPath,
    lsp_store::lsp_ext_command::{CargoRunnableArgs, Runnable, RunnableArgs, ShellRunnableArgs},
};
use serde_json::json;
use task::{TaskTemplate, TaskTemplates};
use text::Point;
use util::path;
use util::rel_path::rel_path;

use crate::{
    Editor, UPDATE_DEBOUNCE, editor_tests::init_test, scroll::scroll_amount::ScrollAmount,
    test::build_editor_with_project,
};

const FAKE_LSP_NAME: &str = "the-fake-language-server";

struct TestRustContextProvider;

impl ContextProvider for TestRustContextProvider {
    fn associated_tasks(
        &self,
        _: Option<Entity<language::Buffer>>,
        _: &gpui::App,
    ) -> Task<Option<TaskTemplates>> {
        Task::ready(Some(TaskTemplates(vec![
            TaskTemplate {
                label: "Run main".into(),
                command: "cargo".into(),
                args: vec!["run".into()],
                tags: vec!["rust-main".into()],
                ..TaskTemplate::default()
            },
            TaskTemplate {
                label: "Run test".into(),
                command: "cargo".into(),
                args: vec!["test".into()],
                tags: vec!["rust-test".into()],
                ..TaskTemplate::default()
            },
        ])))
    }
}

struct TestRustContextProviderWithLsp;

impl ContextProvider for TestRustContextProviderWithLsp {
    fn associated_tasks(
        &self,
        _: Option<Entity<language::Buffer>>,
        _: &gpui::App,
    ) -> Task<Option<TaskTemplates>> {
        Task::ready(Some(TaskTemplates(vec![TaskTemplate {
            label: "Run test".into(),
            command: "cargo".into(),
            args: vec!["test".into()],
            tags: vec!["rust-test".into()],
            ..TaskTemplate::default()
        }])))
    }

    fn lsp_task_source(&self) -> Option<LanguageServerName> {
        Some(LanguageServerName::new_static(FAKE_LSP_NAME))
    }
}

struct PerFileContextProvider(&'static [&'static str], Arc<AtomicUsize>);

impl ContextProvider for PerFileContextProvider {
    fn associated_tasks(
        &self,
        buffer: Option<Entity<language::Buffer>>,
        cx: &gpui::App,
    ) -> Task<Option<TaskTemplates>> {
        self.1.fetch_add(1, Ordering::Relaxed);
        let file = buffer.unwrap().read(cx).file().unwrap().file_name(cx);
        let templates = self.0.iter().map(|tag| TaskTemplate {
            label: format!("{tag} {file}"),
            command: "run".into(),
            tags: vec![tag.to_string()],
            ..TaskTemplate::default()
        });
        Task::ready(Some(TaskTemplates(templates.collect())))
    }
}

fn rust_lang_with_task_context() -> Arc<language::Language> {
    Arc::new(
        Arc::try_unwrap(rust_lang())
            .unwrap()
            .with_context_provider(Some(Arc::new(TestRustContextProvider))),
    )
}

fn rust_lang_with_lsp_task_context() -> Arc<language::Language> {
    Arc::new(
        Arc::try_unwrap(rust_lang())
            .unwrap()
            .with_context_provider(Some(Arc::new(TestRustContextProviderWithLsp))),
    )
}

fn collect_runnable_labels(
    editor: &Editor,
) -> Vec<(text::BufferId, language::BufferRow, Vec<String>)> {
    let mut result = editor
        .runnables
        .runnables
        .iter()
        .flat_map(|(buffer_id, (_, tasks))| {
            tasks.iter().map(move |(row, runnable_tasks)| {
                let mut labels: Vec<String> = runnable_tasks
                    .templates
                    .iter()
                    .map(|(_, template)| template.label.clone())
                    .collect();
                labels.sort();
                (*buffer_id, *row, labels)
            })
        })
        .collect::<Vec<_>>();
    result.sort_by_key(|(id, row, _)| (*id, *row));
    result
}

#[gpui::test]
async fn test_multi_buffer_runnables_on_scroll(cx: &mut TestAppContext) {
    init_test(cx, |_| {});

    let padding_lines = 50;
    let mut first_rs = String::from("fn main() {\n    println!(\"hello\");\n}\n");
    for _ in 0..padding_lines {
        first_rs.push_str("//\n");
    }
    let test_one_row = 3 + padding_lines as u32 + 1;
    first_rs.push_str("#[test]\nfn test_one() {\n    assert!(true);\n}\n");

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/project"),
        json!({
            "first.rs": first_rs,
            "second.rs": indoc! {"
                #[test]
                fn test_two() {
                    assert!(true);
                }

                #[test]
                fn test_three() {
                    assert!(true);
                }
            "},
        }),
    )
    .await;

    let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
    let language_registry = project.read_with(cx, |project, _| project.languages().clone());
    language_registry.add(rust_lang_with_task_context());

    let buffer_1 = project
        .update(cx, |project, cx| {
            project.open_local_buffer(path!("/project/first.rs"), cx)
        })
        .await
        .unwrap();
    let buffer_2 = project
        .update(cx, |project, cx| {
            project.open_local_buffer(path!("/project/second.rs"), cx)
        })
        .await
        .unwrap();

    let buffer_1_id = buffer_1.read_with(cx, |buffer, _| buffer.remote_id());
    let buffer_2_id = buffer_2.read_with(cx, |buffer, _| buffer.remote_id());

    let multi_buffer = cx.new(|cx| {
        let mut multi_buffer = MultiBuffer::new(language::Capability::ReadWrite);
        let end = buffer_1.read(cx).max_point();
        multi_buffer.set_excerpts_for_path(
            PathKey::sorted(0),
            buffer_1.clone(),
            [Point::new(0, 0)..end],
            0,
            cx,
        );
        multi_buffer.set_excerpts_for_path(
            PathKey::sorted(1),
            buffer_2.clone(),
            [Point::new(0, 0)..Point::new(8, 1)],
            0,
            cx,
        );
        multi_buffer
    });

    let editor = cx.add_window(|window, cx| {
        Editor::for_multibuffer(multi_buffer, Some(project.clone()), window, cx)
    });
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.executor().run_until_parked();

    // Clear stale data from startup events, then refresh.
    // first.rs is long enough that second.rs is below the ~47-line viewport.
    editor
        .update(cx, |editor, window, cx| {
            editor.clear_runnables(None);
            editor.refresh_runnables(None, window, cx);
        })
        .unwrap();
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();
    assert_eq!(
        editor
            .update(cx, |editor, _, _| collect_runnable_labels(editor))
            .unwrap(),
        vec![(buffer_1_id, 0, vec!["Run main".to_string()])],
        "Only fn main from first.rs should be visible before scrolling"
    );

    // Scroll down to bring second.rs excerpts into view.
    editor
        .update(cx, |editor, window, cx| {
            editor.scroll_screen(&ScrollAmount::Page(1.0), window, cx);
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.executor().run_until_parked();

    let after_scroll = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .unwrap();
    assert_eq!(
        after_scroll,
        vec![
            (buffer_1_id, 0, vec!["Run main".to_string()]),
            (buffer_1_id, test_one_row, vec!["Run test".to_string()]),
            (buffer_2_id, 1, vec!["Run test".to_string()]),
            (buffer_2_id, 6, vec!["Run test".to_string()]),
        ],
        "Tree-sitter should detect both #[test] fns in second.rs after scroll"
    );

    // Edit second.rs to invalidate its cache; first.rs data should persist.
    buffer_2.update(cx, |buffer, cx| {
        buffer.edit([(0..0, "// added comment\n")], None, cx);
    });
    editor
        .update(cx, |editor, window, cx| {
            editor.scroll_screen(&ScrollAmount::Page(-1.0), window, cx);
        })
        .unwrap();
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.executor().run_until_parked();

    assert_eq!(
        editor
            .update(cx, |editor, _, _| collect_runnable_labels(editor))
            .unwrap(),
        vec![
            (buffer_1_id, 0, vec!["Run main".to_string()]),
            (buffer_1_id, test_one_row, vec!["Run test".to_string()]),
        ],
        "first.rs runnables should survive an edit to second.rs"
    );
}

#[gpui::test]
async fn test_runnables_use_tasks_of_their_buffer_and_language(cx: &mut TestAppContext) {
    init_test(cx, |_| {});

    let text = "# Heading\n\n```rust\nfn main() {}\n#[test]\nfn test_one() {}\n```\n";
    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), json!({ "a.md": text, "b.md": text }))
        .await;

    let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
    let language_registry = project.read_with(cx, |project, _| project.languages().clone());
    let listings = Arc::new(AtomicUsize::new(0));
    let rust_tasks = PerFileContextProvider(&["rust-main", "rust-test"], listings.clone());
    language_registry.add(Arc::new(
        Arc::try_unwrap(rust_lang())
            .unwrap()
            .with_context_provider(Some(Arc::new(rust_tasks))),
    ));
    let markdown_tasks = PerFileContextProvider(&["md-heading"], listings.clone());
    language_registry.add(Arc::new(
        Arc::try_unwrap(markdown_lang())
            .unwrap()
            .with_runnable_query("((atx_heading) @run (#set! tag md-heading))")
            .unwrap()
            .with_context_provider(Some(Arc::new(markdown_tasks))),
    ));

    let multi_buffer = cx.new(|_| MultiBuffer::new(language::Capability::ReadWrite));
    let mut expected = Vec::new();
    for (index, file) in ["a.md", "b.md"].into_iter().enumerate() {
        let path = format!("{}/{file}", path!("/project"));
        let buffer = project
            .update(cx, |project, cx| project.open_local_buffer(path, cx))
            .await
            .unwrap();
        let id = buffer.read_with(cx, |buffer, _| buffer.remote_id());
        expected.extend([
            (id, 0, vec![format!("md-heading {file}")]),
            (id, 3, vec![format!("rust-main {file}")]),
            (id, 5, vec![format!("rust-test {file}")]),
        ]);
        multi_buffer.update(cx, |multi_buffer, cx| {
            let range = Point::new(0, 0)..buffer.read(cx).max_point();
            let key = PathKey::sorted(index as u64);
            multi_buffer.set_excerpts_for_path(key, buffer, [range], 0, cx);
        });
    }

    let editor = cx.add_window(|window, cx| {
        Editor::for_multibuffer(multi_buffer, Some(project.clone()), window, cx)
    });
    cx.executor().advance_clock(Duration::from_millis(500));
    cx.executor().run_until_parked();

    let labels = editor.update(cx, |editor, _, _| collect_runnable_labels(editor));
    assert_eq!(labels.unwrap(), expected);

    listings.store(0, Ordering::Relaxed);
    editor
        .update(cx, |editor, window, cx| {
            editor.refresh_runnables(None, window, cx)
        })
        .unwrap();
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();
    assert_eq!(
        listings.load(Ordering::Relaxed),
        4,
        "tasks should be listed once per buffer and language"
    );
}

#[gpui::test]
async fn test_lsp_runnables_removed_after_edit(cx: &mut TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/project"),
        json!({
            "main.rs": indoc! {"
                #[test]
                fn test_one() {
                    assert!(true);
                }

                fn helper() {}
            "},
        }),
    )
    .await;

    let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
    let language_registry = project.read_with(cx, |project, _| project.languages().clone());
    language_registry.add(rust_lang_with_lsp_task_context());

    let mut fake_servers = language_registry.register_fake_lsp(
        "Rust",
        FakeLspAdapter {
            name: FAKE_LSP_NAME,
            ..FakeLspAdapter::default()
        },
    );

    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer(path!("/project/main.rs"), cx)
        })
        .await
        .unwrap();

    let buffer_id = buffer.read_with(cx, |buffer, _| buffer.remote_id());

    let multi_buffer = cx.new(|cx| MultiBuffer::singleton(buffer.clone(), cx));
    let editor = cx.add_window(|window, cx| {
        build_editor_with_project(project.clone(), multi_buffer, window, cx)
    });

    let fake_server = fake_servers.next().await.expect("fake LSP server");

    use project::lsp_store::lsp_ext_command::Runnables;
    fake_server.set_request_handler::<Runnables, _, _>(move |params, _| async move {
        let text = params.text_document.uri.path().to_string();
        if text.contains("main.rs") {
            let uri = lsp::Uri::from_file_path(path!("/project/main.rs")).expect("valid uri");
            Ok(vec![Runnable {
                label: "LSP test_one".into(),
                location: Some(lsp::LocationLink {
                    origin_selection_range: None,
                    target_uri: uri,
                    target_range: lsp::Range::new(
                        lsp::Position::new(0, 0),
                        lsp::Position::new(3, 1),
                    ),
                    target_selection_range: lsp::Range::new(
                        lsp::Position::new(0, 0),
                        lsp::Position::new(3, 1),
                    ),
                }),
                args: RunnableArgs::Cargo(CargoRunnableArgs {
                    environment: Default::default(),
                    cwd: path!("/project").into(),
                    override_cargo: None,
                    workspace_root: None,
                    cargo_args: vec!["test".into(), "test_one".into()],
                    executable_args: Vec::new(),
                }),
            }])
        } else {
            Ok(Vec::new())
        }
    });

    // Trigger a refresh to pick up both tree-sitter and LSP runnables.
    editor
        .update(cx, |editor, window, cx| {
            editor.refresh_runnables(None, window, cx);
        })
        .expect("editor update");
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();

    let labels = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .expect("editor update");
    assert_eq!(
        labels,
        vec![(buffer_id, 0, vec!["LSP test_one".to_string()]),],
        "LSP runnables should appear for #[test] fn"
    );

    // Remove `#[test]` attribute so the function is no longer a test.
    buffer.update(cx, |buffer, cx| {
        let test_attr_end = buffer.text().find("\nfn test_one").expect("find fn");
        buffer.edit([(0..test_attr_end, "")], None, cx);
    });

    // Also update the LSP handler to return no runnables.
    fake_server.set_request_handler::<Runnables, _, _>(move |_, _| async move { Ok(Vec::new()) });

    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();

    let labels = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .expect("editor update");
    assert_eq!(
        labels,
        Vec::<(text::BufferId, language::BufferRow, Vec<String>)>::new(),
        "Runnables should be removed after #[test] is deleted and LSP returns empty"
    );
}

#[gpui::test]
async fn test_no_runnables_for_unsaved_buffer(cx: &mut TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/project"), json!({})).await;

    let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
    let language_registry = project.read_with(cx, |project, _| project.languages().clone());
    language_registry.add(rust_lang_with_task_context());

    let rust_language = language_registry.language_for_name("Rust").await.unwrap();
    let buffer = cx.new(|cx| {
        let mut buffer = language::Buffer::local(
            indoc! {"
                fn main() {
                    println!(\"hello\");
                }

                #[test]
                fn test_one() {
                    assert!(true);
                }
            "},
            cx,
        );
        buffer.set_language(Some(rust_language), cx);
        buffer
    });

    let multi_buffer = cx.new(|cx| MultiBuffer::singleton(buffer.clone(), cx));
    let editor = cx.add_window(|window, cx| {
        build_editor_with_project(project.clone(), multi_buffer, window, cx)
    });

    editor
        .update(cx, |editor, window, cx| {
            editor.refresh_runnables(None, window, cx);
        })
        .expect("editor update");
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();

    let labels = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .expect("editor update");
    assert_eq!(
        labels,
        Vec::<(text::BufferId, language::BufferRow, Vec<String>)>::new(),
        "No runnables should appear for an unsaved buffer without a file on disk"
    );

    let worktree_id = project.update(cx, |project, cx| {
        project
            .worktrees(cx)
            .next()
            .expect("worktree")
            .read(cx)
            .id()
    });
    project
        .update(cx, |project, cx| {
            project.save_buffer_as(
                buffer.clone(),
                ProjectPath {
                    worktree_id,
                    path: rel_path("main.rs").into(),
                },
                cx,
            )
        })
        .await
        .expect("save buffer as");

    editor
        .update(cx, |editor, window, cx| {
            editor.refresh_runnables(None, window, cx);
        })
        .expect("editor update");
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();

    let labels = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .expect("editor update");
    assert!(
        !labels.is_empty(),
        "Runnables should appear after the buffer is saved to disk"
    );
}

// Verifies that a shell runnable from rust-analyzer produces
// a task template that uses the shell program and args.
#[gpui::test]
async fn test_shell_runnable_produces_correct_task_template(cx: &mut TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/project"),
        json!({
            "main.rs": indoc! {"
                #[test]
                fn test_one() {
                    assert!(true);
                }
            "},
        }),
    )
    .await;

    let project = Project::test(fs, [path!("/project").as_ref()], cx).await;
    let language_registry = project.read_with(cx, |project, _| project.languages().clone());
    language_registry.add(rust_lang_with_lsp_task_context());

    let mut fake_servers = language_registry.register_fake_lsp(
        "Rust",
        FakeLspAdapter {
            name: FAKE_LSP_NAME,
            ..FakeLspAdapter::default()
        },
    );

    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer(path!("/project/main.rs"), cx)
        })
        .await
        .unwrap();

    let buffer_id = buffer.read_with(cx, |buffer, _| buffer.remote_id());

    let multi_buffer = cx.new(|cx| MultiBuffer::singleton(buffer.clone(), cx));
    let editor = cx.add_window(|window, cx| {
        build_editor_with_project(project.clone(), multi_buffer, window, cx)
    });

    let fake_server = fake_servers.next().await.expect("fake LSP server");

    use project::lsp_store::lsp_ext_command::Runnables;
    fake_server.set_request_handler::<Runnables, _, _>(move |params, _| async move {
        let text = params.text_document.uri.path().to_string();
        if text.contains("main.rs") {
            let uri = lsp::Uri::from_file_path(path!("/project/main.rs")).expect("valid uri");
            Ok(vec![Runnable {
                label: "nextest test_one".into(),
                location: Some(lsp::LocationLink {
                    origin_selection_range: None,
                    target_uri: uri,
                    target_range: lsp::Range::new(
                        lsp::Position::new(0, 0),
                        lsp::Position::new(3, 1),
                    ),
                    target_selection_range: lsp::Range::new(
                        lsp::Position::new(0, 0),
                        lsp::Position::new(3, 1),
                    ),
                }),
                args: RunnableArgs::Shell(ShellRunnableArgs {
                    environment: Default::default(),
                    cwd: path!("/project").into(),
                    program: "cargo".into(),
                    args: vec![
                        "nextest".into(),
                        "run".into(),
                        "--package".into(),
                        "my-crate".into(),
                        "--lib".into(),
                        "--".into(),
                        "test_one".into(),
                        "--exact".into(),
                    ],
                }),
            }])
        } else {
            Ok(Vec::new())
        }
    });

    editor
        .update(cx, |editor, window, cx| {
            editor.refresh_runnables(None, window, cx);
        })
        .expect("editor update");
    cx.executor().advance_clock(UPDATE_DEBOUNCE);
    cx.executor().run_until_parked();

    let labels = editor
        .update(cx, |editor, _, _| collect_runnable_labels(editor))
        .expect("editor update");
    assert_eq!(
        labels,
        vec![(buffer_id, 0, vec!["nextest test_one".to_string()])],
        "shell runnable should appear for #[test] fn"
    );

    let templates = editor
        .update(cx, |editor, _, _| {
            editor
                .runnables
                .runnables
                .iter()
                .flat_map(|(_, (_, tasks))| {
                    tasks.values().flat_map(|runnable_tasks| {
                        runnable_tasks
                            .templates
                            .iter()
                            .map(|(_, template)| {
                                (
                                    template.label.clone(),
                                    template.command.clone(),
                                    template.args.clone(),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>()
        })
        .expect("editor update");

    let (label, command, args) = templates
        .iter()
        .find(|(label, _, _)| label == "nextest test_one")
        .expect("shell runnable task template should exist");
    assert_eq!(label, "nextest test_one");
    assert_eq!(command, "cargo");
    assert_eq!(
        args,
        &[
            "nextest",
            "run",
            "--package",
            "my-crate",
            "--lib",
            "--",
            "test_one",
            "--exact",
        ],
        "shell runnable should preserve program args"
    );
}

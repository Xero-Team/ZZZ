//! Tests for git_panel.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::assert_matches;

use git::{
    repository::repo_path,
    status::{FileStatus, StatusCode, UnmergedStatus, UnmergedStatusCode},
};
use gpui::{TestAppContext, UpdateGlobal, VisualTestContext, px};
use project::FakeFs;
use serde_json::{Map, json};
use settings::SettingsStore;
use theme::LoadThemes;
use util::path;
use util::rel_path::{RelPath, rel_path};

use workspace::{ActivatePaneLeft, ActivatePaneRight, MultiWorkspace, item::test::TestItem};

use super::*;

fn register_git_commit_language(project: &Entity<Project>, cx: &mut VisualTestContext) {
    project.read_with(cx, |project, _| {
        project.languages().add(Arc::new(language::Language::new(
            language::LanguageConfig {
                name: "Git Commit".into(),
                ..Default::default()
            },
            None,
        )));
    });
}

fn init_test(cx: &mut gpui::TestAppContext) {
    zlog::init_test();

    cx.update(|cx| {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
        cx.update_global::<SettingsStore, _>(|store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.workspace.display_language = Some(settings::DisplayLanguage::En);
            });
        });
        i18n::init(cx);
        theme_settings::init(LoadThemes::JustBase, cx);
        editor::init(cx);
        crate::init(cx);
    });
}

fn entry_index_for_repo_path(panel: &GitPanel, repo_path: &RepoPath) -> Option<usize> {
    panel.entries.iter().position(|entry| {
        entry
            .status_entry()
            .is_some_and(|entry| &entry.repo_path == repo_path)
    })
}

async fn await_git_panel_entries(panel: &Entity<GitPanel>, cx: &mut VisualTestContext) {
    let handle = cx.update_window_entity(panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;
}

fn assert_editor_opened_with_path(
    workspace: &Entity<Workspace>,
    expected_path: &Path,
    cx: &mut VisualTestContext,
) {
    workspace.update_in(cx, |workspace, _window, cx| {
        let editor = workspace
            .item_of_type::<editor::Editor>(cx)
            .expect("Editor should exist after View File");
        let file_path = editor
            .read(cx)
            .active_buffer(cx)
            .expect("Buffer should have an active buffer")
            .read(cx)
            .file()
            .cloned()
            .expect("Buffer should have a file");
        assert_eq!(file_path.path().as_ref().as_std_path(), expected_path);
    });
}

async fn setup_git_panel_with_changes(
    cx: &mut TestAppContext,
    tree: serde_json::Value,
    status_entries: &[(&str, git::status::StatusCode)],
) -> (
    Entity<Project>,
    Entity<Workspace>,
    Entity<GitPanel>,
    VisualTestContext,
) {
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(path!("/project"), tree).await;

    if !status_entries.is_empty() {
        fs.set_status_for_repo(
            path!("/project/.git").as_ref(),
            &status_entries
                .iter()
                .map(|(path, status)| (*path, status.worktree()))
                .collect::<Vec<_>>(),
        );
    }

    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let mut cx = VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(&mut cx, GitPanel::new);
    await_git_panel_entries(&panel, &mut cx).await;

    (project, workspace, panel, cx)
}

#[gpui::test]
async fn test_view_file_tracked(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let mut cx = VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    let panel = workspace.update_in(&mut cx, GitPanel::new);
    await_git_panel_entries(&panel, &mut cx).await;

    let entry_index = panel
        .read_with(&cx, |panel, _| {
            entry_index_for_repo_path(panel, &repo_path("tracked"))
        })
        .expect("tracked file should exist in the changes list");

    panel.update_in(&mut cx, |panel, window, cx| {
        panel.selected_entry = Some(entry_index);
        panel.view_file(&ViewFile, window, cx);
    });
    cx.run_until_parked();

    assert_editor_opened_with_path(&workspace, Path::new("tracked"), &mut cx);
}

#[gpui::test]
async fn test_view_file_untracked(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
            "untracked": "\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs, [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let mut cx = VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().sort_by_path = Some(true);
            })
        });
    });

    let panel = workspace.update_in(&mut cx, GitPanel::new);
    await_git_panel_entries(&panel, &mut cx).await;

    let entry_index = panel
        .read_with(&cx, |panel, _| {
            entry_index_for_repo_path(panel, &repo_path("untracked"))
        })
        .expect("untracked file should exist in the changes list");

    panel.update_in(&mut cx, |panel, window, cx| {
        panel.selected_entry = Some(entry_index);
        panel.view_file(&ViewFile, window, cx);
    });
    cx.run_until_parked();

    assert_editor_opened_with_path(&workspace, Path::new("untracked"), &mut cx);
}

#[gpui::test]
async fn test_view_file_tree_view(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({
            ".git": {},
            "src": {
                "a": {
                    "foo.rs": "fn foo() {}",
                },
            },
        }),
        &[("src/a/foo.rs", StatusCode::Modified)],
    )
    .await;

    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().tree_view = Some(true);
            })
        });
    });
    await_git_panel_entries(&panel, &mut cx).await;

    let entry_index = panel
        .read_with(&cx, |panel, _| {
            entry_index_for_repo_path(panel, &repo_path("src/a/foo.rs"))
        })
        .expect("foo.rs should exist in the tree view changes list");

    panel.update_in(&mut cx, |panel, window, cx| {
        panel.selected_entry = Some(entry_index);
        panel.view_file(&ViewFile, window, cx);
    });
    cx.run_until_parked();

    assert_editor_opened_with_path(&workspace, Path::new("src/a/foo.rs"), &mut cx);
}

#[gpui::test]
async fn test_dragged_selection_carries_marked_rows(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, _workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({
            ".git": {},
            "a.txt": "a\n",
            "b.txt": "b\n",
            "c.txt": "c\n",
        }),
        &[
            ("a.txt", StatusCode::Modified),
            ("b.txt", StatusCode::Modified),
            ("c.txt", StatusCode::Modified),
        ],
    )
    .await;

    fn dragged_paths(panel: &GitPanel, path: &str, cx: &App) -> HashSet<RepoPath> {
        let index = entry_index_for_repo_path(panel, &repo_path(path)).unwrap();
        let entry = panel.entries[index].status_entry().unwrap();
        let repo = panel.active_repository.as_ref().unwrap().read(cx);
        let selection = panel.dragged_selection(index, entry, repo, cx).unwrap();
        let project = panel.project.read(cx);
        selection
            .items()
            .map(|item| project.path_for_entry(item.entry_id, cx).unwrap())
            .map(|project_path| repo.project_path_to_repo_path(&project_path, cx).unwrap())
            .collect()
    }

    panel.update_in(&mut cx, |panel, _window, cx| {
        let first = entry_index_for_repo_path(panel, &repo_path("a.txt")).unwrap();
        let second = entry_index_for_repo_path(panel, &repo_path("b.txt")).unwrap();
        panel.marked_entries = vec![first, second];

        assert_eq!(
            dragged_paths(panel, "a.txt", cx),
            HashSet::from_iter([repo_path("a.txt"), repo_path("b.txt")]),
            "dragging a marked row should carry every marked row",
        );
        assert_eq!(
            dragged_paths(panel, "c.txt", cx),
            HashSet::from_iter([repo_path("c.txt")]),
            "dragging an unmarked row should carry only that row",
        );
    });
}

#[gpui::test]
async fn test_copy_paths(cx: &mut TestAppContext) {
    init_test(cx);
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().tree_view = Some(true);
            })
        });
    });

    let (_, workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({
            ".git": {},
            "src": {
                "main.rs": "fn main() {}",
            },
        }),
        &[("src/main.rs", StatusCode::Modified)],
    )
    .await;

    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.add_panel(panel.clone(), window, cx);
        workspace.open_panel::<GitPanel>(window, cx);
    });
    panel.update_in(&mut cx, |panel, window, cx| {
        let entry_index = entry_index_for_repo_path(panel, &repo_path("src/main.rs"))
            .expect("main.rs should exist in the changes list");
        panel.selected_entry = Some(entry_index);
        panel.focus_handle.focus(window, cx);
    });
    cx.update(|window, cx| window.draw(cx).clear());

    cx.dispatch_action(CopyRelativePath);
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(path!("src/main.rs").to_owned())
    );

    cx.dispatch_action(CopyPath);
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(path!("/project/src/main.rs").to_owned())
    );

    panel.update(&mut cx, |panel, _| {
        let entry_index = panel
            .entries
            .iter()
            .position(|entry| {
                matches!(entry, GitListEntry::Directory(dir) if dir.key.path == repo_path("src"))
            })
            .expect("src directory should exist in the changes list");
        panel.selected_entry = Some(entry_index);
    });

    cx.dispatch_action(CopyRelativePath);
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(path!("src").to_owned())
    );

    cx.dispatch_action(CopyPath);
    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(path!("/project/src").to_owned())
    );
}

struct HistoryPanelTest {
    workspace: Entity<Workspace>,
    panel: Entity<GitPanel>,
    cx: VisualTestContext,
}

async fn history_panel_for_project(fs: Arc<FakeFs>, cx: &mut TestAppContext) -> HistoryPanelTest {
    let project = Project::test(fs, [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let mut cx = VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;
    cx.executor().run_until_parked();

    let panel = workspace.update_in(&mut cx, GitPanel::new);
    panel.update_in(&mut cx, |panel, window, cx| {
        panel.activate_history_tab(&ActivateHistoryTab, window, cx);
    });
    cx.run_until_parked();
    HistoryPanelTest {
        workspace,
        panel,
        cx,
    }
}

async fn wait_for_commit_history_to_settle(panel: &Entity<GitPanel>, cx: &mut TestAppContext) {
    cx.condition(panel, |panel, _| {
        !matches!(panel.commit_history, CommitHistory::Loading)
    })
    .await;
}

#[test]
fn test_is_non_fast_forward_error_standard_format() {
    let error = "error: failed to push some refs to 'origin'\n\
                 To https://github.com/user/repo.git\n\
                 ! [rejected]        main -> main (non-fast-forward)";
    assert!(is_non_fast_forward_error(error));
}

#[test]
fn test_is_non_fast_forward_error_behind_variant() {
    let error = "Updates were rejected because the tip of your current branch is behind\n\
                 its remote counterpart.";
    assert!(is_non_fast_forward_error(error));
}

#[test]
fn test_is_non_fast_forward_error_remote_variant() {
    let error = "Updates were rejected because the remote contains work that you do\n\
                 not have locally.";
    assert!(is_non_fast_forward_error(error));
}

#[test]
fn test_is_non_fast_forward_error_combined_patterns() {
    let error = "! [rejected]        main -> main (non-fast-forward)\n\
                 error: failed to push some refs to 'https://github.com/user/repo.git'\n\
                 hint: Updates were rejected because the remote contains work that you do\n\
                 hint: not have locally.";
    assert!(is_non_fast_forward_error(error));
}

#[test]
fn test_is_non_fast_forward_error_false_positives() {
    assert!(!is_non_fast_forward_error("error: failed to push"));

    assert!(!is_non_fast_forward_error("fatal: Authentication failed"));

    assert!(!is_non_fast_forward_error(
        "error: RPC failed; curl 56 OpenSSL"
    ));

    assert!(!is_non_fast_forward_error("[rejected]"));
    assert!(!is_non_fast_forward_error("Updates were rejected"));
    assert!(!is_non_fast_forward_error("(non-fast-forward)"));

    assert!(!is_non_fast_forward_error("fatal: could not read Username"));
}

#[test]
fn test_is_non_fast_forward_error_edge_cases() {
    assert!(!is_non_fast_forward_error(""));

    assert!(!is_non_fast_forward_error("   "));
    assert!(!is_non_fast_forward_error("\n\n"));

    assert!(!is_non_fast_forward_error("random error message"));

    assert!(!is_non_fast_forward_error(
        "! [REJECTED] main -> main (NON-FAST-FORWARD)"
    ));
}

#[test]
fn test_is_non_fast_forward_error_multiline_real_world() {
    let error = "
        To https://github.com/user/repo.git
         ! [rejected]        feature-branch -> feature-branch (non-fast-forward)
        error: failed to push some refs to 'https://github.com/user/repo.git'
        hint: Updates were rejected because the remote contains work that you do
        hint: not have locally. This is usually caused by another repository pushing
        hint: to the same ref. You may want to first integrate the remote changes
        hint: (e.g., 'git pull ...') before pushing again.
        hint: See the 'Note about fast-forwards' in 'git push --help' for details.
    ";
    assert!(is_non_fast_forward_error(error));
}

#[test]
fn test_format_git_error_toast_message_prefers_raw_rpc_message() {
    let rpc_error = RpcError::from_proto(
        &proto::Error {
            message: "Your local changes to the following files would be overwritten by merge\n"
                .to_string(),
            code: proto::ErrorCode::Internal as i32,
            tags: Default::default(),
        },
        "Pull",
    );

    let message = format_git_error_toast_message(&rpc_error);
    assert_eq!(
        message,
        "Your local changes to the following files would be overwritten by merge"
    );
}

#[test]
fn test_format_git_error_toast_message_prefers_raw_rpc_message_when_wrapped() {
    let rpc_error = RpcError::from_proto(
        &proto::Error {
            message: "Your local changes to the following files would be overwritten by merge\n"
                .to_string(),
            code: proto::ErrorCode::Internal as i32,
            tags: Default::default(),
        },
        "Pull",
    );
    let wrapped = rpc_error.context("sending pull request");

    let message = format_git_error_toast_message(&wrapped);
    assert_eq!(
        message,
        "Your local changes to the following files would be overwritten by merge"
    );
}

#[gpui::test]
async fn test_history_tab_stops_loading_for_unborn_branch(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree("/root", json!({ "project": { ".git": {} } }))
        .await;

    let dot_git = Path::new(path!("/root/project/.git"));
    fs.set_branch_name(dot_git, Some("main"));
    fs.with_git_state(dot_git, false, |state| {
        state.refs.remove("HEAD");
    })
    .unwrap();

    let panel = history_panel_for_project(fs.clone(), cx).await.panel;

    wait_for_commit_history_to_settle(&panel, cx).await;
    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.commit_history, CommitHistory::Loaded(Rc::from([])));
    });
}

#[gpui::test]
async fn test_history_tab_loads_detached_head(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree("/root", json!({ "project": { ".git": {} } }))
        .await;

    let dot_git = Path::new(path!("/root/project/.git"));
    let sha: Oid = "0123456789012345678901234567890123456789".parse().unwrap();
    fs.with_git_state(dot_git, false, |state| {
        state.current_branch_name = None;
        state.refs.insert("HEAD".into(), sha.to_string());
        state.graph_commits = vec![Arc::new(git::repository::InitialGraphCommitData {
            sha,
            parents: SmallVec::new(),
            ref_names: Vec::new(),
        })];
    })
    .unwrap();

    let panel = history_panel_for_project(fs.clone(), cx).await.panel;

    wait_for_commit_history_to_settle(&panel, cx).await;
    panel.read_with(cx, |panel, _| {
        assert_eq!(
            panel.commit_history,
            CommitHistory::Loaded(Rc::from([CommitHistoryEntry {
                sha,
                tag_names: Vec::new(),
                branch_names: Vec::new(),
            }]))
        );
    });
}

#[gpui::test]
async fn test_history_tab_surfaces_load_error(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree("/root", json!({ "project": { ".git": {} } }))
        .await;

    let dot_git = Path::new(path!("/root/project/.git"));
    let sha: Oid = "0123456789012345678901234567890123456789".parse().unwrap();
    fs.with_git_state(dot_git, false, |state| {
        state.current_branch_name = None;
        state.refs.insert("HEAD".into(), sha.to_string());
        state.graph_commits = vec![Arc::new(git::repository::InitialGraphCommitData {
            sha,
            parents: SmallVec::new(),
            ref_names: Vec::new(),
        })];
    })
    .unwrap();
    fs.set_graph_error(dot_git, Some("simulated git log failure".into()));

    let panel = history_panel_for_project(fs.clone(), cx).await.panel;

    wait_for_commit_history_to_settle(&panel, cx).await;
    panel.read_with(cx, |panel, _| {
        assert_matches!(panel.commit_history, CommitHistory::Error(_));
    });
}

#[gpui::test]
async fn test_history_tab_without_repository(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree("/root", json!({ "project": {} })).await;

    let panel = history_panel_for_project(fs.clone(), cx).await.panel;

    panel.read_with(cx, |panel, _| {
        assert_eq!(panel.commit_history, CommitHistory::Loading);
    });
}

#[gpui::test]
async fn test_toggle_without_repository(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, workspace, panel, mut cx) =
        setup_git_panel_with_changes(cx, json!({ "file": "" }), &[]).await;
    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.add_panel(panel.clone(), window, cx);
    });

    cx.dispatch_action(Toggle);
    cx.run_until_parked();
    panel.update_in(&mut cx, |panel, window, cx| {
        assert!(panel.active_repository.is_none());
        assert!(panel.focus_handle.is_focused(window));
        panel.focus_editor(&FocusEditor, window, cx);
        assert!(panel.focus_handle.is_focused(window));
    });
    let right_dock = workspace.read_with(&cx, |workspace, _| workspace.right_dock().clone());
    assert!(right_dock.read_with(&cx, |dock, _| dock.is_open()));

    cx.dispatch_action(Toggle);
    cx.run_until_parked();
    assert!(!right_dock.read_with(&cx, |dock, _| dock.is_open()));
}

#[gpui::test]
async fn test_git_init_ignores_single_file_worktrees(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(path!("/demo"), json!({ "plain.txt": "hello" }))
        .await;

    let project = Project::test(fs.clone(), [Path::new(path!("/demo/plain.txt"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone())
        .expect("workspace window should be available");
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    cx.run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);
    panel.update_in(cx, |panel, window, cx| panel.git_init(window, cx));
    cx.run_until_parked();

    assert!(
        cx.has_pending_prompt(),
        "git init should ask for a directory instead of running in a single-file worktree"
    );
    assert!(
        !fs.is_dir(Path::new(path!("/demo/plain.txt/.git"))).await,
        "git init should not run inside a single-file worktree"
    );
}

/// Opens a History tab over three commits, returned newest first.
async fn history_panel_with_commits(cx: &mut TestAppContext) -> (HistoryPanelTest, [Oid; 3]) {
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree("/root", json!({ "project": { ".git": {} } }))
        .await;

    let dot_git = Path::new(path!("/root/project/.git"));
    let shas = [3, 2, 1].map(|byte| Oid::from_bytes(&[byte; 20]).unwrap());
    fs.with_git_state(dot_git, false, |state| {
        state.refs.insert("HEAD".into(), shas[0].to_string());
        state.graph_commits = shas
            .into_iter()
            .map(|sha| {
                Arc::new(git::repository::InitialGraphCommitData {
                    sha,
                    parents: smallvec::SmallVec::new(),
                    ref_names: Vec::new(),
                })
            })
            .collect();
    })
    .unwrap();

    let mut test = history_panel_for_project(fs, cx).await;
    wait_for_commit_history_to_settle(&test.panel, &mut test.cx).await;

    (test, shas)
}

impl HistoryPanelTest {
    fn history_state(&self) -> (Option<Oid>, Option<usize>) {
        self.panel.read_with(&self.cx, |panel, _| {
            (panel.active_history_sha, panel.focused_history_entry)
        })
    }

    fn open_commit(&mut self, sha: Oid) {
        let repository = self.panel.read_with(&self.cx, |panel, _| {
            panel.active_repository.clone().unwrap()
        });
        let workspace = self.workspace.downgrade();
        self.cx.update(|window, cx| {
            CommitView::open(
                sha.to_string(),
                repository.downgrade(),
                workspace,
                None,
                None,
                window,
                cx,
            );
        });
        self.cx.run_until_parked();
    }
}

#[gpui::test]
async fn test_history_tab_highlights_opened_commit_view(cx: &mut TestAppContext) {
    init_test(cx);

    let (mut test, [_, middle_sha, _]) = history_panel_with_commits(cx).await;

    assert_eq!(
        test.history_state(),
        (None, None),
        "no commit should be highlighted or focused before one is opened"
    );

    test.open_commit(middle_sha);
    assert_eq!(test.history_state(), (Some(middle_sha), Some(1)));
}

#[gpui::test]
async fn test_history_tab_clears_highlight_for_non_commit_tab(cx: &mut TestAppContext) {
    init_test(cx);

    let (mut test, [_, middle_sha, _]) = history_panel_with_commits(cx).await;
    test.open_commit(middle_sha);
    let commit_view = test
        .workspace
        .read_with(&test.cx, |workspace, cx| {
            workspace.active_item_as::<CommitView>(cx)
        })
        .unwrap();

    test.workspace
        .update_in(&mut test.cx, |workspace, window, cx| {
            let test_item = cx.new(TestItem::new);
            workspace.add_item_to_active_pane(Box::new(test_item), None, true, window, cx);
        });
    test.cx.run_until_parked();
    assert_eq!(
        test.history_state(),
        (None, Some(1)),
        "switching to a non-commit tab should clear the highlight but keep the cursor"
    );

    test.workspace
        .update_in(&mut test.cx, |workspace, window, cx| {
            workspace.active_pane().update(cx, |pane, cx| {
                let index = pane.index_for_item(&commit_view).unwrap();
                pane.activate_item(index, true, true, window, cx);
            });
        });
    test.cx.run_until_parked();
    assert_eq!(test.history_state(), (Some(middle_sha), Some(1)));
}

#[gpui::test]
async fn test_history_tab_focuses_active_commit_after_reload(cx: &mut TestAppContext) {
    init_test(cx);

    let (mut test, [_, _, oldest_sha]) = history_panel_with_commits(cx).await;
    test.open_commit(oldest_sha);

    test.panel.update_in(&mut test.cx, |panel, window, cx| {
        panel.activate_changes_tab(&ActivateChangesTab, window, cx);
    });
    assert_eq!(test.history_state(), (Some(oldest_sha), None));

    test.panel.update_in(&mut test.cx, |panel, window, cx| {
        panel.activate_history_tab(&ActivateHistoryTab, window, cx);
    });
    wait_for_commit_history_to_settle(&test.panel, &mut test.cx).await;
    assert_eq!(
        test.history_state(),
        (Some(oldest_sha), Some(2)),
        "reloading the history should place the cursor on the active commit"
    );
}

#[gpui::test]
async fn test_history_tab_highlights_next_commit_view_after_close(cx: &mut TestAppContext) {
    init_test(cx);

    let (mut test, [_, middle_sha, oldest_sha]) = history_panel_with_commits(cx).await;
    test.open_commit(middle_sha);
    test.open_commit(oldest_sha);
    assert_eq!(test.history_state(), (Some(oldest_sha), Some(2)));

    test.workspace
        .update_in(&mut test.cx, |workspace, window, cx| {
            workspace.active_pane().update(cx, |pane, cx| {
                let item_id = pane.active_item().unwrap().item_id();
                pane.close_item_by_id(item_id, workspace::SaveIntent::Skip, window, cx)
            })
        })
        .await
        .unwrap();
    test.cx.run_until_parked();
    assert_eq!(
        test.history_state(),
        (Some(middle_sha), Some(1)),
        "closing the active commit view should highlight the commit view activated next"
    );
}

#[gpui::test]
async fn test_history_tab_focus_border_only_for_keyboard_focus(cx: &mut TestAppContext) {
    init_test(cx);

    let (mut test, [_, middle_sha, _]) = history_panel_with_commits(cx).await;
    test.workspace
        .update_in(&mut test.cx, |workspace, window, cx| {
            workspace.add_panel(test.panel.clone(), window, cx);
            workspace.open_panel::<GitPanel>(window, cx);
        });
    test.open_commit(middle_sha);
    let commit_view = test
        .workspace
        .read_with(&test.cx, |workspace, cx| {
            workspace.active_item_as::<CommitView>(cx)
        })
        .unwrap();
    let focus_panel = |cx: &mut VisualTestContext| {
        test.panel
            .update_in(cx, |panel, window, cx| panel.focus_handle.focus(window, cx));
        cx.run_until_parked();
    };
    let focus_commit_view = |cx: &mut VisualTestContext| {
        commit_view.update_in(cx, |commit_view, window, cx| {
            commit_view.focus_handle(cx).focus(window, cx)
        });
        cx.run_until_parked();
    };

    focus_commit_view(&mut test.cx);
    test.cx
        .simulate_mouse_move(gpui::point(px(1.), px(1.)), None, gpui::Modifiers::none());
    focus_panel(&mut test.cx);
    assert!(
        !test
            .panel
            .read_with(&test.cx, |panel, _| panel.history_keyboard_nav),
        "focusing the panel after mouse input shouldn't show the focus border"
    );

    focus_commit_view(&mut test.cx);
    test.cx.simulate_keystrokes("f19");
    focus_panel(&mut test.cx);
    assert!(
        test.panel
            .read_with(&test.cx, |panel, _| panel.history_keyboard_nav),
        "focusing the panel after keyboard input should show the focus border"
    );
}

#[test]
fn test_commit_history_from_response() {
    let sha: Oid = "0123456789012345678901234567890123456789".parse().unwrap();
    let error = SharedString::from("git log failed");
    let entries: Rc<[CommitHistoryEntry]> = Rc::from([CommitHistoryEntry {
        sha,
        tag_names: Vec::new(),
        branch_names: Vec::new(),
    }]);
    let no_entries: Rc<[CommitHistoryEntry]> = Rc::from([]);

    // Commits win even while the fetch task still reports `is_loading`.
    assert_eq!(
        commit_history_from_response(entries.clone(), true, None),
        CommitHistory::Loaded(entries.clone())
    );
    assert_eq!(
        commit_history_from_response(entries.clone(), false, None),
        CommitHistory::Loaded(entries.clone())
    );
    // Commits also take precedence over a concurrently reported error.
    assert_eq!(
        commit_history_from_response(entries.clone(), true, Some(error.clone())),
        CommitHistory::Loaded(entries)
    );

    // With no commits a terminal error beats the loading state.
    assert_eq!(
        commit_history_from_response(no_entries.clone(), true, Some(error.clone())),
        CommitHistory::Error(error.clone())
    );
    assert_eq!(
        commit_history_from_response(no_entries.clone(), false, Some(error.clone())),
        CommitHistory::Error(error)
    );

    // When no commits and no error, loading vs. finished-empty hinges on `is_loading`.
    assert_eq!(
        commit_history_from_response(no_entries.clone(), true, None),
        CommitHistory::Loading
    );
    assert_eq!(
        commit_history_from_response(no_entries.clone(), false, None),
        CommitHistory::Loaded(no_entries)
    );
}

#[gpui::test]
async fn test_entry_worktree_paths(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "zzz": {
                ".git": {},
                "crates": {
                    "gpui": {
                        "gpui.rs": "fn main() {}"
                    },
                    "util": {
                        "util.rs": "fn do_it() {}"
                    }
                }
            },
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/zzz/.git")),
        &[
            ("crates/gpui/gpui.rs", StatusCode::Modified.worktree()),
            ("crates/util/util.rs", StatusCode::Modified.worktree()),
        ],
    );

    let project = Project::test(fs.clone(), [path!("/root/zzz/crates/gpui").as_ref()], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    pretty_assertions::assert_eq!(
        entries,
        [
            GitListEntry::Header(GitHeaderEntry {
                header: Section::Tracked
            }),
            GitListEntry::Status(GitStatusEntry {
                repo_path: repo_path("crates/gpui/gpui.rs"),
                status: StatusCode::Modified.worktree(),
                staging: StageStatus::Unstaged,
                diff_stat: Some(DiffStat {
                    added: 1,
                    deleted: 1,
                }),
            }),
            GitListEntry::Status(GitStatusEntry {
                repo_path: repo_path("crates/util/util.rs"),
                status: StatusCode::Modified.worktree(),
                staging: StageStatus::Unstaged,
                diff_stat: Some(DiffStat {
                    added: 1,
                    deleted: 1,
                }),
            },),
        ],
    );

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;
    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    pretty_assertions::assert_eq!(
        entries,
        [
            GitListEntry::Header(GitHeaderEntry {
                header: Section::Tracked
            }),
            GitListEntry::Status(GitStatusEntry {
                repo_path: repo_path("crates/gpui/gpui.rs"),
                status: StatusCode::Modified.worktree(),
                staging: StageStatus::Unstaged,
                diff_stat: Some(DiffStat {
                    added: 1,
                    deleted: 1,
                }),
            }),
            GitListEntry::Status(GitStatusEntry {
                repo_path: repo_path("crates/util/util.rs"),
                status: StatusCode::Modified.worktree(),
                staging: StageStatus::Unstaged,
                diff_stat: Some(DiffStat {
                    added: 1,
                    deleted: 1,
                }),
            },),
        ],
    );
}

#[gpui::test]
async fn test_discard_prompt_escapes_markdown_in_file_name(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "__somefile__": "modified\n",
            },
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[("__somefile__", StatusCode::Modified.worktree())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(1);
        panel.revert_selected(&git::RestoreFile::default(), window, cx);
    });

    let (message, _detail) = cx
        .pending_prompt()
        .expect("discard should show a confirmation prompt");

    assert_eq!(
        message,
        "Are you sure you want to discard changes to `__somefile__`?"
    );
}

#[gpui::test]
async fn test_bulk_staging(cx: &mut TestAppContext) {
    use crate::changes_list::ListEntry::*;

    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}",
                    "lib.rs": "pub fn hello() {}",
                    "utils.rs": "pub fn util() {}"
                },
                "tests": {
                    "test.rs": "fn test() {}"
                },
                "new_file.txt": "new content",
                "another_new.rs": "// new file",
                "conflict.txt": "conflicted content"
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[
            ("src/main.rs", StatusCode::Modified.worktree()),
            ("src/lib.rs", StatusCode::Modified.worktree()),
            ("tests/test.rs", StatusCode::Modified.worktree()),
            ("new_file.txt", FileStatus::Untracked),
            ("another_new.rs", FileStatus::Untracked),
            ("src/utils.rs", FileStatus::Untracked),
            (
                "conflict.txt",
                UnmergedStatus {
                    first_head: UnmergedStatusCode::Updated,
                    second_head: UnmergedStatusCode::Updated,
                }
                .into(),
            ),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Header(GitHeaderEntry { header: Section::Conflict }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::Tracked }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::New }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
        ],
    );

    let second_status_entry = entries[3].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&second_status_entry, window, cx);
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(7);
        panel.stage_range(&git::StageRange, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Header(GitHeaderEntry { header: Section::Conflict }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::Tracked }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Header(GitHeaderEntry { header: Section::New }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
        ],
    );

    let third_status_entry = entries[4].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&third_status_entry, window, cx);
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(9);
        panel.stage_range(&git::StageRange, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Header(GitHeaderEntry { header: Section::Conflict }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::Tracked }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Header(GitHeaderEntry { header: Section::New }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Staged, .. }),
        ],
    );
}

#[gpui::test]
async fn test_bulk_staging_with_sort_by_paths(cx: &mut TestAppContext) {
    use crate::changes_list::ListEntry::*;

    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}",
                    "lib.rs": "pub fn hello() {}",
                    "utils.rs": "pub fn util() {}"
                },
                "tests": {
                    "test.rs": "fn test() {}"
                },
                "new_file.txt": "new content",
                "another_new.rs": "// new file",
                "conflict.txt": "conflicted content"
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[
            ("src/main.rs", StatusCode::Modified.worktree()),
            ("src/lib.rs", StatusCode::Modified.worktree()),
            ("tests/test.rs", StatusCode::Modified.worktree()),
            ("new_file.txt", FileStatus::Untracked),
            ("another_new.rs", FileStatus::Untracked),
            ("src/utils.rs", FileStatus::Untracked),
            (
                "conflict.txt",
                UnmergedStatus {
                    first_head: UnmergedStatusCode::Updated,
                    second_head: UnmergedStatusCode::Updated,
                }
                .into(),
            ),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Header(GitHeaderEntry { header: Section::Conflict }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::Tracked }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Header(GitHeaderEntry { header: Section::New }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { staging: StageStatus::Unstaged, .. }),
        ],
    );

    assert_entry_paths(
        &entries,
        &[
            None,
            Some("conflict.txt"),
            None,
            Some("src/lib.rs"),
            Some("src/main.rs"),
            Some("tests/test.rs"),
            None,
            Some("another_new.rs"),
            Some("new_file.txt"),
            Some("src/utils.rs"),
        ],
    );

    let second_status_entry = entries[3].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&second_status_entry, window, cx);
    });

    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().sort_by_path = Some(true);
            })
        });
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(7);
        panel.stage_range(&git::StageRange, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Unmerged(..), staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Unstaged, .. }),
        ],
    );

    assert_entry_paths(
        &entries,
        &[
            Some("another_new.rs"),
            Some("conflict.txt"),
            Some("new_file.txt"),
            Some("src/lib.rs"),
            Some("src/main.rs"),
            Some("src/utils.rs"),
            Some("tests/test.rs"),
        ],
    );

    let third_status_entry = entries[4].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&third_status_entry, window, cx);
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(9);
        panel.stage_range(&git::StageRange, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());
    #[rustfmt::skip]
    pretty_assertions::assert_matches!(
        entries.as_slice(),
        &[
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Unmerged(..), staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Staged, .. }),
            Status(GitStatusEntry { status: FileStatus::Untracked, staging: StageStatus::Unstaged, .. }),
            Status(GitStatusEntry { status: FileStatus::Tracked(..), staging: StageStatus::Unstaged, .. }),
        ],
    );

    assert_entry_paths(
        &entries,
        &[
            Some("another_new.rs"),
            Some("conflict.txt"),
            Some("new_file.txt"),
            Some("src/lib.rs"),
            Some("src/main.rs"),
            Some("src/utils.rs"),
            Some("tests/test.rs"),
        ],
    );
}

#[gpui::test]
async fn test_commit_message_restored_after_reconnect(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project-a": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            },
            "project-b": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project-a/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );
    fs.set_status_for_repo(
        Path::new(path!("/root/project-b/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );

    let project = Project::test(
        fs.clone(),
        [
            Path::new(path!("/root/project-a")),
            Path::new(path!("/root/project-b")),
        ],
        cx,
    )
    .await;
    let (repository_a, repository_b) = project.read_with(cx, |project, cx| {
        let git_store = project.git_store().clone();
        let mut repository_a = None;
        let mut repository_b = None;
        for repository in git_store.read(cx).repositories().values() {
            let work_directory_abs_path = &repository.read(cx).work_directory_abs_path;
            if work_directory_abs_path.as_ref() == Path::new(path!("/root/project-a")) {
                repository_a = Some(repository.clone());
            } else if work_directory_abs_path.as_ref() == Path::new(path!("/root/project-b")) {
                repository_b = Some(repository.clone());
            }
        }
        (
            repository_a.expect("should have repository for project-a"),
            repository_b.expect("should have repository for project-b"),
        )
    });
    repository_a.update(cx, |repository, cx| repository.set_as_active_repository(cx));

    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    register_git_commit_language(&project, cx);
    let panel = workspace.update_in(cx, GitPanel::new);
    cx.run_until_parked();

    let message_a = "Restore repository A message";
    panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, message_a)], None, cx);
        });
    });

    repository_b.update(cx, |repository, cx| repository.set_as_active_repository(cx));
    cx.run_until_parked();

    let message_b = "Restore repository B message";
    let serialized_panel = panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, message_b)], None, cx);
        });

        SerializedGitPanel {
            signoff_enabled: false,
            commit_messages: panel.serialized_commit_messages(cx),
            commit_editor_collapsed: None,
        }
    });

    for repository in [&repository_a, &repository_b] {
        let buffer = repository.read_with(cx, |repository, _| {
            repository
                .commit_message_buffer()
                .expect("repository commit message buffer should be open")
                .clone()
        });
        buffer.update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "")], None, cx);
        });
    }

    let restored_panel = workspace.update_in(cx, |workspace, window, cx| {
        GitPanel::new_with_serialized_panel(workspace, Some(serialized_panel), window, cx)
    });
    cx.run_until_parked();

    restored_panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.commit_message_buffer(cx).read(cx).text(), message_b);
    });

    repository_a.update(cx, |repository, cx| repository.set_as_active_repository(cx));
    cx.run_until_parked();

    restored_panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.commit_message_buffer(cx).read(cx).text(), message_a);
    });

    restored_panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "")], None, cx);
        });
    });

    let mismatched_serialized_panel = SerializedGitPanel {
        signoff_enabled: false,
        commit_editor_collapsed: None,
        commit_messages: BTreeMap::from_iter([(
            path!("/root/other-project").to_string(),
            SerializedCommitMessage {
                message: Some(message_a.to_string()),
                original_message: None,
                ..Default::default()
            },
        )]),
    };
    let mismatched_panel = workspace.update_in(cx, |workspace, window, cx| {
        GitPanel::new_with_serialized_panel(
            workspace,
            Some(mismatched_serialized_panel),
            window,
            cx,
        )
    });
    cx.run_until_parked();

    mismatched_panel.read_with(cx, |panel, cx| {
        assert_eq!(panel.commit_message_buffer(cx).read(cx).text(), "");
    });
}

#[gpui::test]
async fn test_amend_state_is_per_repository(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project-a": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            },
            "project-b": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project-a/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );
    fs.set_status_for_repo(
        Path::new(path!("/root/project-b/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );

    let project = Project::test(
        fs.clone(),
        [
            Path::new(path!("/root/project-a")),
            Path::new(path!("/root/project-b")),
        ],
        cx,
    )
    .await;
    let (repository_a, repository_b) = project.read_with(cx, |project, cx| {
        let git_store = project.git_store().clone();
        let mut repository_a = None;
        let mut repository_b = None;
        for repository in git_store.read(cx).repositories().values() {
            let work_directory_abs_path = &repository.read(cx).work_directory_abs_path;
            if work_directory_abs_path.as_ref() == Path::new(path!("/root/project-a")) {
                repository_a = Some(repository.clone());
            } else if work_directory_abs_path.as_ref() == Path::new(path!("/root/project-b")) {
                repository_b = Some(repository.clone());
            }
        }
        (
            repository_a.expect("should have repository for project-a"),
            repository_b.expect("should have repository for project-b"),
        )
    });
    repository_a.update(cx, |repository, cx| repository.set_as_active_repository(cx));

    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    register_git_commit_language(&project, cx);
    let panel = workspace.update_in(cx, GitPanel::new);
    cx.run_until_parked();

    panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "Draft for A")], None, cx);
        });
        panel.set_amend_pending(true, cx);
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "Amended message")], None, cx);
        });
        assert!(panel.amend_pending());
    });

    repository_b.update(cx, |repository, cx| repository.set_as_active_repository(cx));
    cx.run_until_parked();

    panel.update(cx, |panel, cx| {
        assert!(!panel.amend_pending());
        let serialized = panel.serialized_commit_messages(cx);
        assert!(serialized.values().all(|message| !message.amend_pending));
    });

    let buffer_a = repository_a.read_with(cx, |repository, _| {
        repository
            .commit_message_buffer()
            .expect("repository commit message buffer should be open")
            .clone()
    });
    buffer_a.read_with(cx, |buffer, _| {
        assert_eq!(buffer.text(), "Draft for A");
    });
}

#[gpui::test]
async fn test_amend_commit_message_handling(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    let panel = workspace.update_in(cx, GitPanel::new);

    // Test: User has commit message, enables amend (saves message), then disables (restores message)
    panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "Initial commit message")], None, cx);
        });

        panel.set_amend_pending(true, cx);
        assert!(panel.original_commit_message.is_some());

        panel.set_amend_pending(false, cx);
        let current_message = panel.commit_message_buffer(cx).read(cx).text();
        assert_eq!(current_message, "Initial commit message");
        assert!(panel.original_commit_message.is_none());
    });

    // Test: User has empty commit message, enables amend, then disables (clears message)
    panel.update(cx, |panel, cx| {
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "")], None, cx);
        });

        panel.set_amend_pending(true, cx);
        assert!(panel.original_commit_message.is_none());

        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            let start = buffer.anchor_before(0);
            let end = buffer.anchor_after(buffer.len());
            buffer.edit([(start..end, "Previous commit message")], None, cx);
        });

        panel.set_amend_pending(false, cx);
        let current_message = panel.commit_message_buffer(cx).read(cx).text();
        assert_eq!(current_message, "");
    });
}

#[gpui::test]
async fn test_amend(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "src": {
                    "main.rs": "fn main() {}"
                }
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[("src/main.rs", StatusCode::Modified.worktree())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    // Wait for the project scanning to finish so that `head_commit(cx)` is
    // actually set, otherwise no head commit would be available from which
    // to fetch the latest commit message from.
    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);
    panel.read_with(cx, |panel, cx| {
        assert!(panel.active_repository.is_some());
        assert!(panel.head_commit(cx).is_some());
    });

    panel.update_in(cx, |panel, window, cx| {
        // Update the commit editor's message to ensure that its contents
        // are later restored, after amending is finished.
        panel.commit_message_buffer(cx).update(cx, |buffer, cx| {
            buffer.set_text("refactor: update main.rs", cx);
        });

        // Start amending the previous commit.
        panel.focus_editor(&Default::default(), window, cx);
        panel.on_amend(&Amend, window, cx);
    });

    // Since `GitPanel.amend` attempts to fetch the latest commit message in
    // a background task, we need to wait for it to complete before being
    // able to assert that the commit message editor's state has been
    // updated.
    cx.run_until_parked();

    panel.update_in(cx, |panel, window, cx| {
        assert_eq!(
            panel.commit_message_buffer(cx).read(cx).text(),
            "initial commit"
        );
        assert_eq!(
            panel.original_commit_message,
            Some("refactor: update main.rs".to_string())
        );

        // Finish amending the previous commit.
        panel.focus_editor(&Default::default(), window, cx);
        panel.on_amend(&Amend, window, cx);
    });

    // Since the actual commit logic is run in a background task, we need to
    // await its completion to actually ensure that the commit message
    // editor's contents are set to the original message and haven't been
    // cleared.
    cx.run_until_parked();

    panel.update_in(cx, |panel, _window, cx| {
        // After amending, the commit editor's message should be restored to
        // the original message.
        assert_eq!(
            panel.commit_message_buffer(cx).read(cx).text(),
            "refactor: update main.rs"
        );
        assert!(panel.original_commit_message.is_none());
    });
}

#[gpui::test]
async fn test_open_diff(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
            "untracked": "\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    let panel = workspace.update_in(cx, GitPanel::new);

    // Enable the `sort_by_path` setting and wait for entries to be updated,
    // as there should no longer be separators between Tracked and Untracked
    // files.
    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().sort_by_path = Some(true);
            })
        });
    });

    cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    })
    .await;

    // Confirm that `Open Diff` still works for the untracked file, updating
    // the Project Diff's active path.
    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(1);
        panel.open_diff(&menu::Confirm, window, cx);
    });
    cx.run_until_parked();

    workspace.update_in(cx, |workspace, _window, cx| {
        let active_path = workspace
            .item_of_type::<ProjectDiff>(cx)
            .expect("ProjectDiff should exist")
            .read(cx)
            .active_path(cx)
            .expect("active_path should exist");

        assert_eq!(active_path.path, rel_path("untracked").into_arc());
    });
}

#[gpui::test]
async fn test_large_project_diff_opens_selected_file_diff(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    let mut tree = Map::new();
    tree.insert(".git".to_owned(), json!({}));
    for index in 0..=crate::project_diff::MAX_PROJECT_DIFF_FILES {
        tree.insert(format!("file-{index:04}.txt"), json!("changed\n"));
    }
    fs.insert_tree(path!("/project"), serde_json::Value::Object(tree))
        .await;

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    let panel = workspace.update_in(cx, GitPanel::new);
    await_git_panel_entries(&panel, cx).await;

    let selected_entry = panel.read_with(cx, |panel, _| {
        panel
            .entries
            .iter()
            .find_map(GitListEntry::status_entry)
            .cloned()
            .expect("large diff should have a selected file")
    });
    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = entry_index_for_repo_path(panel, &selected_entry.repo_path);
        panel.open_diff(&menu::Confirm, window, cx);
    });
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        assert!(workspace.item_of_type::<SoloDiffView>(cx).is_some());
        assert!(workspace.item_of_type::<ProjectDiff>(cx).is_none());
    });
}

#[gpui::test]
async fn test_solo_diff_exposes_editor_to_buffer_search(cx: &mut TestAppContext) {
    use editor::SplittableEditor;
    use std::any::TypeId;
    use workspace::item::Item as _;

    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    let panel = workspace.update_in(cx, GitPanel::new);
    await_git_panel_entries(&panel, cx).await;

    let entry_index = panel.read_with(cx, |panel, _| {
        panel
            .entries
            .iter()
            .position(|entry| entry.status_entry().is_some())
            .expect("the git panel should list the tracked file")
    });
    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(entry_index);
        panel.open_solo_diff(&menu::SecondaryConfirm, window, cx);
    });
    cx.run_until_parked();

    workspace.read_with(cx, |workspace, cx| {
        let solo_diff = workspace
            .items_of_type::<SoloDiffView>(cx)
            .next()
            .expect("the solo diff should be open");

        let searchable = solo_diff
            .read(cx)
            .as_searchable(&solo_diff, cx)
            .expect("SoloDiffView should expose its editor to buffer search");
        assert!(
            searchable
                .act_as_type(TypeId::of::<SplittableEditor>(), cx)
                .is_some(),
            "the searchable item should be the solo diff's split editor"
        );
    });
}

#[gpui::test]
async fn test_tree_view_reveals_collapsed_parent_on_select_entry_by_path(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "src": {
                "a": {
                    "foo.rs": "fn foo() {}",
                },
                "b": {
                    "bar.rs": "fn bar() {}",
                },
            },
        }),
    )
    .await;

    fs.set_status_for_repo(
        path!("/project/.git").as_ref(),
        &[
            ("src/a/foo.rs", StatusCode::Modified.worktree()),
            ("src/b/bar.rs", StatusCode::Modified.worktree()),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().tree_view = Some(true);
            })
        });
    });

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let src_key = panel.read_with(cx, |panel, _| {
        panel
            .entries
            .iter()
            .find_map(|entry| match entry {
                GitListEntry::Directory(dir) if dir.key.path == repo_path("src") => {
                    Some(dir.key.clone())
                }
                _ => None,
            })
            .expect("src directory should exist in tree view")
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_directory(&src_key, window, cx);
    });

    panel.read_with(cx, |panel, _| {
        let state = panel
            .view_mode
            .tree_state()
            .expect("tree view state should exist");
        assert_eq!(state.expanded_dirs.get(&src_key).copied(), Some(false));
    });

    let worktree_id = cx.read(|cx| project.read(cx).worktrees(cx).next().unwrap().read(cx).id());
    let project_path = ProjectPath {
        worktree_id,
        path: RelPath::unix("src/a/foo.rs").unwrap().into_arc(),
    };

    panel.update_in(cx, |panel, window, cx| {
        panel.select_entry_by_path(project_path, window, cx);
    });

    panel.read_with(cx, |panel, _| {
        let state = panel
            .view_mode
            .tree_state()
            .expect("tree view state should exist");
        assert_eq!(state.expanded_dirs.get(&src_key).copied(), Some(true));

        let selected_ix = panel.selected_entry.expect("selection should be set");
        assert!(state.logical_indices.contains(&selected_ix));

        let selected_entry = panel
            .entries
            .get(selected_ix)
            .and_then(|entry| entry.status_entry())
            .expect("selected entry should be a status entry");
        assert_eq!(selected_entry.repo_path, repo_path("src/a/foo.rs"));
    });
}

#[gpui::test]
async fn test_tree_view_select_next_at_last_visible_collapsed_directory(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "bar": {
                "bar1.py": "print('bar1')",
                "bar2.py": "print('bar2')",
            },
            "foo": {
                "foo1.py": "print('foo1')",
                "foo2.py": "print('foo2')",
            },
            "foobar.py": "print('foobar')",
        }),
    )
    .await;

    fs.set_status_for_repo(
        path!("/project/.git").as_ref(),
        &[
            ("bar/bar1.py", StatusCode::Modified.worktree()),
            ("bar/bar2.py", StatusCode::Modified.worktree()),
            ("foo/foo1.py", StatusCode::Modified.worktree()),
            ("foo/foo2.py", StatusCode::Modified.worktree()),
            ("foobar.py", FileStatus::Untracked),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();
    cx.update(|_window, cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.git_panel.get_or_insert_default().tree_view = Some(true);
            })
        });
    });

    let panel = workspace.update_in(cx, GitPanel::new);
    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });

    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let foo_key = panel.read_with(cx, |panel, _| {
        panel
            .entries
            .iter()
            .find_map(|entry| match entry {
                GitListEntry::Directory(dir) if dir.key.path == repo_path("foo") => {
                    Some(dir.key.clone())
                }
                _ => None,
            })
            .expect("foo directory should exist in tree view")
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_directory(&foo_key, window, cx);
    });

    let foo_idx = panel.read_with(cx, |panel, _| {
        let state = panel
            .view_mode
            .tree_state()
            .expect("tree view state should exist");
        assert_eq!(state.expanded_dirs.get(&foo_key).copied(), Some(false));

        let foo_idx = panel
            .entries
            .iter()
            .enumerate()
            .find_map(|(index, entry)| match entry {
                GitListEntry::Directory(dir) if dir.key.path == repo_path("foo") => Some(index),
                _ => None,
            })
            .expect("foo directory should exist in tree view");

        let foo_logical_idx = state
            .logical_indices
            .iter()
            .position(|&index| index == foo_idx)
            .expect("foo directory should be visible");
        let next_logical_idx = state.logical_indices[foo_logical_idx + 1];
        assert_matches!(
            panel.entries.get(next_logical_idx),
            Some(GitListEntry::Header(GitHeaderEntry {
                header: Section::New
            }))
        );

        foo_idx
    });

    panel.update_in(cx, |panel, window, cx| {
        panel.selected_entry = Some(foo_idx);
        panel.select_next(&menu::SelectNext, window, cx);
    });

    panel.read_with(cx, |panel, _| {
        let selected_idx = panel.selected_entry.expect("selection should be set");
        let selected_entry = panel
            .entries
            .get(selected_idx)
            .and_then(|entry| entry.status_entry())
            .expect("selected entry should be a status entry");
        assert_eq!(selected_entry.repo_path, repo_path("foobar.py"));
    });
}

fn assert_entry_paths(entries: &[GitListEntry], expected_paths: &[Option<&str>]) {
    assert_eq!(entries.len(), expected_paths.len());
    for (entry, expected_path) in entries.iter().zip(expected_paths) {
        assert_eq!(
            entry.status_entry().map(|status| status
                .repo_path
                .as_ref()
                .as_std_path()
                .to_string_lossy()
                .to_string()),
            expected_path.map(|s| s.to_string())
        );
    }
}

#[gpui::test]
async fn test_suggest_commit_message(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
            "untracked": "\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    let entries = panel.read_with(cx, |panel, _| panel.entries.clone());

    // GitPanel
    // - Tracked:
    // - [] tracked
    // - Untracked
    // - [] untracked
    //
    // The commit message should now read:
    // "Update tracked"
    let message = panel.update(cx, |panel, cx| panel.suggest_commit_message(cx));
    assert_eq!(message, Some("Update tracked".to_string()));

    let first_status_entry = entries[1].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&first_status_entry, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    // GitPanel
    // - Tracked:
    // - [x] tracked
    // - Untracked
    // - [] untracked
    //
    // The commit message should still read:
    // "Update tracked"
    let message = panel.update(cx, |panel, cx| panel.suggest_commit_message(cx));
    assert_eq!(message, Some("Update tracked".to_string()));

    let second_status_entry = entries[3].clone();
    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&second_status_entry, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    // GitPanel
    // - Tracked:
    // - [x] tracked
    // - Untracked
    // - [x] untracked
    //
    // The commit message should now read:
    // "Enter commit message"
    // (which means we should see None returned).
    let message = panel.update(cx, |panel, cx| panel.suggest_commit_message(cx));
    assert!(message.is_none());

    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&first_status_entry, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    // GitPanel
    // - Tracked:
    // - [] tracked
    // - Untracked
    // - [x] untracked
    //
    // The commit message should now read:
    // "Update untracked"
    let message = panel.update(cx, |panel, cx| panel.suggest_commit_message(cx));
    assert_eq!(message, Some("Create untracked".to_string()));

    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_staged_for_entry(&second_status_entry, window, cx);
    });

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    // GitPanel
    // - Tracked:
    // - [] tracked
    // - Untracked
    // - [] untracked
    //
    // The commit message should now read:
    // "Update tracked"
    let message = panel.update(cx, |panel, cx| panel.suggest_commit_message(cx));
    assert_eq!(message, Some("Update tracked".to_string()));
}

#[test]
fn test_git_output_handler_strips_ansi_codes() {
    use alacritty_terminal::vte::ansi;

    let cases = [
        ("no escape codes here\n", "no escape codes here\n"),
        ("\x1b[31mhello\x1b[0m", "hello"),
        ("\x1b[1;32mfoo\x1b[0m bar", "foo bar"),
        ("progress 10%\rprogress 100%\n", "progress 100%\n"),
    ];

    for (input, expected) in cases {
        let mut handler = GitOutputHandler::default();
        let mut processor = ansi::Processor::<ansi::StdSyncHandler>::default();
        processor.advance(&mut handler, input.as_bytes());
        assert_eq!(handler.output, expected);
    }
}

#[test]
fn test_commit_title_exceeds_limit() {
    // ASCII only
    let within_ascii = "abcde";
    let exceeds_ascii = "abcdef";
    assert!(!commit_title_exceeds_limit(within_ascii, 5));
    assert!(commit_title_exceeds_limit(exceeds_ascii, 5));

    // Multi-byte characters are counted as grapheme clusters
    let within_japanese = "あいうえお"; // 5 chars, 15 bytes
    let exceeds_japanese = "あいうえおか"; // 6 chars, 18 bytes
    assert!(!commit_title_exceeds_limit(within_japanese, 5));
    assert!(commit_title_exceeds_limit(exceeds_japanese, 5));

    // Mixed ASCII + multi-byte
    let within_mixed = "abcあ";
    let exceeds_mixed = "abcああ";
    assert!(!commit_title_exceeds_limit(within_mixed, 4));
    assert!(commit_title_exceeds_limit(exceeds_mixed, 4));

    // Emoji counts as one character each
    let within_emoji = "🚀";
    let exceeds_emoji = "🚀🚀";
    assert!(!commit_title_exceeds_limit(within_emoji, 1));
    assert!(commit_title_exceeds_limit(exceeds_emoji, 1));

    // A max_length of 0 disables the limit check
    assert!(!commit_title_exceeds_limit(
        "anything goes when disabled",
        0
    ));
    assert!(!commit_title_exceeds_limit("", 0));

    // Empty title never exceeds a positive limit
    assert!(!commit_title_exceeds_limit("", 72));
}

#[gpui::test]
async fn test_dispatch_context_with_focus_states(cx: &mut TestAppContext) {
    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        path!("/project"),
        json!({
            ".git": {},
            "tracked": "tracked\n",
        }),
    )
    .await;

    fs.set_head_and_index_for_repo(
        path!("/project/.git").as_ref(),
        &[("tracked", "old tracked\n".into())],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;

    // Case 1: Focus the commit editor — should have "CommitEditor" but NOT "menu"/"ChangesList"
    panel.update_in(cx, |panel, window, cx| {
        panel.focus_editor(&FocusEditor, window, cx);
        let editor_is_focused = panel.commit_editor.read(cx).is_focused(window);
        assert!(
            editor_is_focused,
            "commit editor should be focused after focus_editor action"
        );
        let context = panel.dispatch_context(window, cx);
        assert!(
            context.contains("GitPanel"),
            "should always have GitPanel context"
        );
        assert!(
            context.contains("CommitEditor"),
            "should have CommitEditor context when commit editor is focused"
        );
        assert!(
            !context.contains("menu"),
            "should not have menu context when commit editor is focused"
        );
        assert!(
            !context.contains("ChangesList"),
            "should not have ChangesList context when commit editor is focused"
        );
        assert!(
            !context.contains("HistoryList"),
            "should not have HistoryList context when commit editor is focused"
        );
    });

    // Case 2: Focus the panel's focus handle directly — should have "menu" and "ChangesList".
    // We force a draw via simulate_resize to ensure the dispatch tree is populated,
    // since contains_focused() depends on the rendered dispatch tree.
    panel.update_in(cx, |panel, window, cx| {
        panel.focus_handle.focus(window, cx);
    });
    cx.simulate_resize(gpui::size(px(800.), px(600.)));

    panel.update_in(cx, |panel, window, cx| {
        let context = panel.dispatch_context(window, cx);
        assert!(
            context.contains("GitPanel"),
            "should always have GitPanel context"
        );
        assert!(
            context.contains("menu"),
            "should have menu context when changes list is focused"
        );
        assert!(
            context.contains("ChangesList"),
            "should have ChangesList context when changes list is focused"
        );
        assert!(
            !context.contains("HistoryList"),
            "should not have HistoryList context when changes list is focused"
        );
        assert!(
            !context.contains("CommitEditor"),
            "should not have CommitEditor context when changes list is focused"
        );
    });

    // Case 3: Switch to the History tab and verify its list context.
    panel.update_in(cx, |panel, window, cx| {
        panel.active_tab = GitPanelTab::History;
        let context = panel.dispatch_context(window, cx);
        assert!(
            context.contains("menu"),
            "should have menu context when history list is focused"
        );
        assert!(
            context.contains("HistoryList"),
            "should have HistoryList context when history list is focused"
        );
        assert!(
            !context.contains("ChangesList"),
            "should not have ChangesList context when history list is focused"
        );
        panel.active_tab = GitPanelTab::Changes;
    });

    // Case 4: Switch back to commit editor and verify context switches correctly
    panel.update_in(cx, |panel, window, cx| {
        panel.focus_editor(&FocusEditor, window, cx);
    });

    panel.update_in(cx, |panel, window, cx| {
        let context = panel.dispatch_context(window, cx);
        assert!(
            context.contains("CommitEditor"),
            "should have CommitEditor after switching focus back to editor"
        );
        assert!(
            !context.contains("menu"),
            "should not have menu after switching focus back to editor"
        );
    });

    // Case 5: Re-focus changes list and verify it transitions back correctly
    panel.update_in(cx, |panel, window, cx| {
        panel.focus_handle.focus(window, cx);
    });
    cx.simulate_resize(gpui::size(px(800.), px(600.)));

    panel.update_in(cx, |panel, window, cx| {
        assert!(
            panel.focus_handle.contains_focused(window, cx),
            "panel focus handle should report contains_focused when directly focused"
        );
        let context = panel.dispatch_context(window, cx);
        assert!(
            context.contains("menu"),
            "should have menu context after re-focusing changes list"
        );
        assert!(
            context.contains("ChangesList"),
            "should have ChangesList context after re-focusing changes list"
        );
    });

    // Case 5: Focus a newly opened context menu before it appears in the
    // rendered dispatch tree. It should preserve the "menu" and
    // "ChangesList" contexts so the resolved bindings do not flicker.
    panel.update_in(cx, |panel, window, cx| {
        panel.focus_editor(&FocusEditor, window, cx);
    });
    cx.simulate_resize(gpui::size(px(800.), px(600.)));

    panel.update_in(cx, |panel, window, cx| {
        assert!(panel.commit_editor.read(cx).is_focused(window));

        let context_menu = ContextMenu::build(window, cx, |menu, _, _| {
            menu.context(panel.focus_handle.clone())
                .action("Stage All", StageAll.boxed_clone())
        });

        panel.set_context_menu(
            context_menu.clone(),
            gpui::point(px(0.), px(0.)),
            window,
            cx,
        );

        let context_menu_focus_handle = context_menu.focus_handle(cx);
        context_menu_focus_handle.focus(window, cx);

        // The menu was focused without rendering another frame, so the
        // previous dispatch tree does not yet recognize it as a descendant
        // of `GitPanel`.
        assert!(context_menu_focus_handle.is_focused(window));
        assert!(!panel.focus_handle.contains_focused(window, cx));

        // Ensure that, even if the panel doesn't contain the focused
        // handle, we still have the `menu` and `ChangesList` contexts
        // present if the context menu is opened.
        let context = panel.dispatch_context(window, cx);
        assert!(context.contains("GitPanel"));
        assert!(context.contains("ChangesList"));
        assert!(context.contains("menu"));
        assert!(!context.contains("CommitEditor"));
    })
}

#[gpui::test]
async fn test_fill_commit_editor_toggle(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({ "project": { ".git": {}, "src": { "main.rs": "fn main() {}" } } }),
    )
    .await;

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    panel.update_in(cx, |panel, window, cx| {
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);
        assert_matches!(
            panel.commit_editor.read(cx).mode().clone(),
            EditorMode::AutoHeight { .. }
        );

        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Expanded);
        assert_matches!(
            panel.commit_editor.read(cx).mode().clone(),
            EditorMode::Full { .. }
        );

        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);
        assert_matches!(
            panel.commit_editor.read(cx).mode().clone(),
            EditorMode::AutoHeight { .. }
        );
    });
}

#[gpui::test]
async fn test_toggle_commit_editor_collapsed(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({ "project": { ".git": {}, "src": { "main.rs": "fn main() {}" } } }),
    )
    .await;

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    panel.update_in(cx, |panel, window, cx| {
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);

        panel.toggle_commit_editor(&ToggleCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Collapsed);

        panel.toggle_commit_editor(&ToggleCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);

        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Expanded);

        panel.toggle_commit_editor(&ToggleCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Collapsed);
        assert_matches!(
            panel.commit_editor.read(cx).mode().clone(),
            EditorMode::AutoHeight { .. }
        );

        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Expanded);
        assert_matches!(
            panel.commit_editor.read(cx).mode().clone(),
            EditorMode::Full { .. }
        );
    });
}

#[gpui::test]
async fn test_toggle_fill_commit_editor_from_collapsed_persists_visibility(
    cx: &mut TestAppContext,
) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({ "project": { ".git": {}, "src": { "main.rs": "fn main() {}" } } }),
    )
    .await;

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    workspace.update(cx, |workspace, _cx| {
        workspace.set_random_database_id();
    });
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);
    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    panel.update_in(cx, |panel, window, cx| {
        panel.toggle_commit_editor(&ToggleCommitEditor, window, cx);
        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        panel.focus_editor(&FocusEditor, window, cx);
    });
    cx.executor().advance_clock(SERIALIZATION_THROTTLE_TIME);
    cx.run_until_parked();

    let async_cx = cx.update(|window, cx| window.to_async(cx));
    let restored_panel = GitPanel::load(workspace.downgrade(), async_cx)
        .await
        .expect("panel load should succeed");
    cx.run_until_parked();

    restored_panel.read_with(cx, |panel, _| {
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);
    });
}

#[gpui::test]
async fn test_focus_handle(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({
            ".git": {},
            "tracked": "tracked\n",
        }),
        &[("tracked", StatusCode::Modified)],
    )
    .await;

    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.add_panel(panel.clone(), window, cx);
    });

    // With changes present and the editor not expanded, the panel's own
    // focus handle should be returned, in order for
    // `git_panel::ToggleFocus` to focus on the panel itself.
    panel.update_in(&mut cx, |panel, _window, cx| {
        assert!(!panel.entries.is_empty());
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Embedded);
        assert_eq!(panel.focus_handle(cx), panel.focus_handle.clone());
    });

    // Expand the editor so we can later confirm that toggling focus
    // actually focuses on the commit editor, seeing as it has been
    // expanded.
    panel.update_in(&mut cx, |panel, window, cx| {
        panel.toggle_fill_commit_editor(&ToggleFillCommitEditor, window, cx);
        assert_eq!(panel.commit_editor_layout, CommitEditorLayout::Expanded);
    });

    cx.dispatch_action(super::ToggleFocus);
    panel.update_in(&mut cx, |panel, window, cx| {
        assert!(panel.commit_editor.focus_handle(cx).is_focused(window));
    });
}
#[gpui::test]
async fn test_remote_operations_are_serialized(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, _workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({
            ".git": {},
            "tracked": "tracked\n",
        }),
        &[("tracked", StatusCode::Modified)],
    )
    .await;

    panel.update_in(&mut cx, |panel, _window, cx| {
        assert!(panel.start_remote_operation(RemoteOperationKind::Fetch, cx));
        assert_eq!(
            panel.pending_remote_operation,
            Some(RemoteOperationKind::Fetch)
        );

        assert!(!panel.start_remote_operation(RemoteOperationKind::Push, cx));

        panel.clear_remote_operation(cx);
        assert!(panel.pending_remote_operation.is_none());
        assert!(panel.start_remote_operation(RemoteOperationKind::Pull, cx));
    });
}

#[gpui::test]
async fn test_history_tab_pane_navigation_focuses_rendered_panel(cx: &mut TestAppContext) {
    init_test(cx);

    let (_project, workspace, panel, mut cx) =
        setup_git_panel_with_changes(cx, json!({ ".git": {} }), &[]).await;

    let center_item = workspace.update_in(&mut cx, |workspace, window, cx| {
        let center_item = cx.new(TestItem::new);
        workspace.add_item_to_active_pane(Box::new(center_item.clone()), None, true, window, cx);
        workspace.add_panel(panel.clone(), window, cx);
        workspace.open_panel::<GitPanel>(window, cx);
        center_item
    });
    panel.update_in(&mut cx, |panel, window, cx| {
        assert!(panel.entries.is_empty());
        panel.activate_history_tab(&ActivateHistoryTab, window, cx);
    });
    center_item.update_in(&mut cx, |center_item, window, cx| {
        center_item.focus_handle(cx).focus(window, cx);
    });
    cx.run_until_parked();

    cx.dispatch_action(ActivatePaneRight);
    cx.run_until_parked();

    let history_panel_was_focused = panel.update_in(&mut cx, |panel, window, cx| {
        panel.focus_handle.contains_focused(window, cx)
    });

    cx.dispatch_action(ActivatePaneLeft);
    cx.run_until_parked();

    let center_item_is_focused = center_item.update_in(&mut cx, |center_item, window, cx| {
        center_item.focus_handle(cx).is_focused(window)
    });
    assert!(
        history_panel_was_focused && center_item_is_focused,
        "pane navigation should focus the History panel after moving right and restore the center item after moving left; History panel focused after moving right: {history_panel_was_focused}, center item focused after moving left: {center_item_is_focused}"
    );
}

#[gpui::test]
async fn test_discard_tracked_changes_respects_staging(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "project": {
                ".git": {},
                "staged_a.rs": "staged a content\n",
                "staged_b.rs": "staged b content\n",
                "unstaged.rs": "unstaged content\n",
            }
        }),
    )
    .await;

    fs.set_status_for_repo(
        Path::new(path!("/root/project/.git")),
        &[
            ("staged_a.rs", FileStatus::index(StatusCode::Modified)),
            ("staged_b.rs", FileStatus::index(StatusCode::Modified)),
            ("unstaged.rs", StatusCode::Modified.worktree()),
        ],
    );

    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let window_handle =
        cx.add_window(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = window_handle
        .read_with(cx, |mw, _| mw.workspace().clone())
        .unwrap();
    let cx = &mut VisualTestContext::from_window(window_handle.into(), cx);

    cx.read(|cx| {
        project
            .read(cx)
            .worktrees(cx)
            .next()
            .unwrap()
            .read(cx)
            .as_local()
            .unwrap()
            .scan_complete()
    })
    .await;

    cx.executor().run_until_parked();

    let panel = workspace.update_in(cx, GitPanel::new);

    let handle = cx.update_window_entity(&panel, |panel, _, _| {
        std::mem::replace(&mut panel.update_visible_entries_task, Task::ready(()))
    });
    cx.executor().advance_clock(2 * UPDATE_DEBOUNCE);
    handle.await;
    cx.executor().run_until_parked();

    panel.update_in(cx, |panel, window, cx| {
        panel.restore_tracked_files(&RestoreTrackedFiles, window, cx);
    });

    let (message, detail) = cx
        .pending_prompt()
        .expect("discard tracked should show a confirmation prompt");
    assert_eq!(message, "Discard changes to these files?");
    assert!(
        detail.contains("staged_a.rs"),
        "prompt should list staged_a.rs, got: {detail}"
    );
    assert!(
        detail.contains("staged_b.rs"),
        "prompt should list staged_b.rs, got: {detail}"
    );
    assert!(
        !detail.contains("unstaged.rs"),
        "prompt should NOT list unstaged.rs, got: {detail}"
    );
}

#[gpui::test]
async fn test_auto_fetch(cx: &mut TestAppContext) {
    use collections::HashSet;
    use project::trusted_worktrees::{DbTrustedPaths, PathTrust, TrustedWorktrees};

    init_test(cx);

    let fs = FakeFs::new(cx.background_executor.clone());
    fs.insert_tree(
        "/root",
        json!({
            "repo": {
                ".git": {},
                "file.rs": "fn main() {}"
            }
        }),
    )
    .await;
    fs.set_status_for_repo(
        Path::new(path!("/root/repo/.git")),
        &[("file.rs", StatusCode::Modified.worktree())],
    );
    fs.insert_branches(Path::new(path!("/root/repo/.git")), &["origin/main"]);
    fs.set_remote_for_repo(
        Path::new(path!("/root/repo/.git")),
        "origin",
        "https://example.com/repo.git",
    );

    // Use 20s interval (above the 15s minimum clamp)
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store
                .set_user_settings(
                    r#"{"git": {"auto_fetch": {"enabled": true, "interval_secs": 20}}}"#,
                    cx,
                )
                .unwrap();
        });
        project::trusted_worktrees::init(DbTrustedPaths::default(), cx);
    });

    let project =
        Project::test_with_worktree_trust(fs.clone(), [path!("/root/repo").as_ref()], cx).await;

    cx.run_until_parked();

    let repo = project
        .update(cx, |project, cx| project.active_repository(cx))
        .expect("should have an active repository");
    repo.read_with(cx, |repo, _| {
        assert!(!repo.is_trusted(), "repository should start untrusted");
    });

    let fetch_count = |fs: &FakeFs| {
        fs.with_git_state(Path::new(path!("/root/repo/.git")), false, |state| {
            state.fetches.lock().len()
        })
        .unwrap()
    };

    assert_eq!(fetch_count(&fs), 0, "no fetch before timer fires");

    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(40));
    cx.run_until_parked();
    assert_eq!(
        fetch_count(&fs),
        0,
        "untrusted repository should never be auto-fetched"
    );

    let worktree_store = project.read_with(cx, |project, _| project.worktree_store());
    let worktree_id = worktree_store.read_with(cx, |store, cx| {
        store.worktrees().next().unwrap().read(cx).id()
    });
    let trusted_worktrees =
        cx.update(|cx| TrustedWorktrees::try_get_global(cx).expect("trust global should be set"));
    trusted_worktrees.update(cx, |store, cx| {
        store.trust(
            &worktree_store,
            HashSet::from_iter([PathTrust::Worktree(worktree_id)]),
            cx,
        );
    });
    cx.run_until_parked();
    repo.read_with(cx, |repo, _| {
        assert!(
            repo.is_trusted(),
            "repository should be trusted after trusting its worktree"
        );
    });

    // Change an unrelated setting mid-wait — should not reset the timer
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(fetch_count(&fs), 0, "no fetch at 10s");

    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store
                .set_user_settings(
                    r#"{"git": {"auto_fetch": {"enabled": true, "interval_secs": 20}, "inline_blame": {"enabled": false}}}"#,
                    cx,
                )
                .unwrap();
        });
    });

    // Advance the remaining 10s — fetch should fire on the original schedule
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();

    assert!(
        fetch_count(&fs) >= 1,
        "unrelated settings change should not reset auto-fetch timer"
    );

    // Second fetch fires on schedule
    let count_after_first = fetch_count(&fs);
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(20));
    cx.run_until_parked();

    assert!(
        fetch_count(&fs) > count_after_first,
        "auto-fetch should trigger again on next interval"
    );

    // Disable auto-fetch via settings change
    let count_before_disable = fetch_count(&fs);
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store
                .set_user_settings(
                    r#"{"git": {"auto_fetch": {"enabled": false, "interval_secs": 20}}}"#,
                    cx,
                )
                .unwrap();
        });
    });
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(30));
    cx.run_until_parked();

    assert_eq!(
        fetch_count(&fs),
        count_before_disable,
        "no fetches should occur after disabling auto-fetch"
    );

    // Re-enable with a longer interval
    cx.update(|cx| {
        SettingsStore::update_global(cx, |store, cx| {
            store
                .set_user_settings(
                    r#"{"git": {"auto_fetch": {"enabled": true, "interval_secs": 30}}}"#,
                    cx,
                )
                .unwrap();
        });
    });
    let count_before_re_enable = fetch_count(&fs);

    // Advance less than the new interval — should not fetch
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(20));
    cx.run_until_parked();

    assert_eq!(
        fetch_count(&fs),
        count_before_re_enable,
        "should not fetch before new interval elapses"
    );

    // Advance past the new interval — should fetch
    cx.background_executor
        .advance_clock(std::time::Duration::from_secs(10));
    cx.run_until_parked();

    assert!(
        fetch_count(&fs) > count_before_re_enable,
        "should fetch after new interval elapses"
    );
}

#[gpui::test]
async fn test_closing_window_with_commit_menu_releases_project(cx: &mut TestAppContext) {
    init_test(cx);

    let (project, workspace, panel, mut cx) = setup_git_panel_with_changes(
        cx,
        json!({".git": {}, "first": "modified\n"}),
        &[("first", StatusCode::Modified)],
    )
    .await;

    workspace.update_in(&mut cx, |workspace, window, cx| {
        workspace.add_panel(panel.clone(), window, cx);
        workspace.open_panel::<GitPanel>(window, cx);
    });
    // Rendering the panel builds the commit split-button menu, which must not
    // keep the panel alive once the window closes.
    cx.update(|window, cx| window.draw(cx).clear());

    let weak_project = project.downgrade();
    drop((project, workspace, panel));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();

    assert!(weak_project.upgrade().is_none());
}

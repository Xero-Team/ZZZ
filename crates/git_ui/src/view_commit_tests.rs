use super::*;
use gpui::{TestAppContext, VisualTestContext, WindowHandle};
use language::language_settings::AllLanguageSettings;
use project::project_settings::ProjectSettings;
use project::{FakeFs, Project, WorktreeSettings};
use serde_json::json;
use settings::{Settings as _, SettingsStore};
use std::path::Path;
use std::sync::Arc;
use theme::LoadThemes;
use util::path;
use workspace::WorkspaceSettings;

fn init_test(cx: &mut TestAppContext) {
    zlog::init_test();
    cx.update(|cx| {
        let settings_store = SettingsStore::test(cx);
        cx.set_global(settings_store);
        i18n::init(cx);
        theme_settings::init(LoadThemes::JustBase, cx);
        AllLanguageSettings::register(cx);
        editor::init(cx);
        ProjectSettings::register(cx);
        WorktreeSettings::register(cx);
        WorkspaceSettings::register(cx);
    });
}

async fn setup_git_repo(cx: &mut TestAppContext) -> Arc<FakeFs> {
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
    fs
}

async fn create_test_workspace(
    fs: Arc<FakeFs>,
    cx: &mut TestAppContext,
) -> (Entity<Project>, WindowHandle<Workspace>) {
    let project = Project::test(fs.clone(), [Path::new(path!("/root/project"))], cx).await;
    let workspace = cx.add_window(|window, cx| Workspace::test_new(project.clone(), window, cx));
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
    (project, workspace)
}

#[gpui::test]
async fn test_show_ref_picker_with_repository(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = setup_git_repo(cx).await;

    fs.set_status_for_repo(
        Path::new("/root/project/.git"),
        &[("src/main.rs", git::status::StatusCode::Modified.worktree())],
    );

    let (_project, workspace) = create_test_workspace(fs, cx).await;
    let cx = &mut VisualTestContext::from_window(*workspace, cx);

    let initial_modal_state = workspace
        .read_with(cx, |workspace, cx| {
            workspace.active_modal::<RefPickerModal>(cx).is_some()
        })
        .expect("workspace window should remain open");

    workspace
        .update(cx, |workspace, window, cx| {
            show_ref_picker(workspace, &git::ViewCommit, window, cx);
        })
        .expect("workspace window should remain open");

    let final_modal_state = workspace
        .read_with(cx, |workspace, cx| {
            workspace.active_modal::<RefPickerModal>(cx).is_some()
        })
        .expect("workspace window should remain open");

    assert!(!initial_modal_state);
    assert!(final_modal_state);
}

#[gpui::test]
async fn test_closing_window_with_ref_picker_releases_project(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = setup_git_repo(cx).await;
    fs.set_status_for_repo(
        Path::new("/root/project/.git"),
        &[("src/main.rs", git::status::StatusCode::Modified.worktree())],
    );
    let (project, workspace) = create_test_workspace(fs, cx).await;
    let cx = &mut VisualTestContext::from_window(*workspace, cx);
    let weak_project = project.downgrade();
    drop(project);

    workspace
        .update(cx, |workspace, window, cx| {
            show_ref_picker(workspace, &git::ViewCommit, window, cx);
            assert!(workspace.active_modal::<RefPickerModal>(cx).is_some());
            window.remove_window();
        })
        .unwrap();
    cx.run_until_parked();

    assert!(weak_project.upgrade().is_none());
}

#[gpui::test]
async fn test_create_tag_at_head(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = setup_git_repo(cx).await;
    let commit = Oid::try_from("abcdef1234567890abcdef1234567890abcdef12")
        .expect("commit SHA should be valid");
    fs.set_head_for_repo(Path::new("/root/project/.git"), &[], commit.to_string());
    let (_project, workspace) = create_test_workspace(fs.clone(), cx).await;
    let cx = &mut VisualTestContext::from_window(*workspace, cx);
    cx.executor().run_until_parked();

    workspace
        .update(cx, |workspace, window, cx| {
            create_tag_at_head(workspace, window, cx);
        })
        .expect("workspace should exist");

    let modal = workspace
        .update(cx, |workspace, _, cx| {
            workspace.active_modal::<CreateTagModal>(cx)
        })
        .expect("workspace should exist")
        .expect("create tag modal should be open");
    assert_eq!(modal.read_with(cx, |modal, _| modal.commit), commit);

    modal.update_in(cx, |modal, window, cx| {
        modal.editor.update(cx, |editor, cx| {
            editor.set_text("v1.0.0", window, cx);
        });
        modal.confirm(&Confirm, window, cx);
    });
    cx.run_until_parked();

    let tagged_commit = fs
        .with_git_state(Path::new("/root/project/.git"), false, |state| {
            state.refs.get("refs/tags/v1.0.0").cloned()
        })
        .expect("fake git state should exist");
    assert_eq!(tagged_commit, Some(commit.to_string()));
}

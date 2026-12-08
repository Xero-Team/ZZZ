use super::*;
#[cfg(feature = "frame-diagnostics")]
use gpui::profiler::{FrameDiagnosticsSnapshot, FrameEvent, FramePhase, FrameTimingCollector};
use gpui::{SharedString, TestAppContext, VisualTestContext};

impl SettingsWindow {
    fn navbar_entry(&self) -> usize {
        self.navbar_entry
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn test(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search_bar = cx.new(|cx| Editor::single_line(window, cx));
        let dummy_page = SettingsPage {
            title: "Test".into(),
            items: Box::new([]),
        };
        Self {
            title_bar: None,
            original_window: None,
            worktree_root_dirs: HashMap::default(),
            files: Vec::default(),
            current_file: SettingsUiFile::User,
            project_setting_file_buffers: HashMap::default(),
            pages: vec![dummy_page],
            search_bar,
            navbar_entry: 0,
            navbar_entries: Vec::default(),
            navbar_scroll_handle: UniformListScrollHandle::default(),
            navbar_focus_subscriptions: Vec::default(),
            filter_table: Vec::default(),
            has_query: false,
            content_handles: Vec::default(),
            search_task: None,
            sub_page_stack: Vec::default(),
            opening_link: false,
            focus_handle: cx.focus_handle(),
            navbar_focus_handle: NonFocusableHandle::new(
                NAVBAR_CONTAINER_TAB_INDEX,
                false,
                window,
                cx,
            ),
            content_focus_handle: NonFocusableHandle::new(
                CONTENT_CONTAINER_TAB_INDEX,
                false,
                window,
                cx,
            ),
            files_focus_handle: cx.focus_handle(),
            search_index: None,
            list_state: ListState::new(0, gpui::ListAlignment::Top, px(0.0)),
            bottom_spacer_height: px(0.),
            shown_errors: HashSet::default(),
            regex_validation_error: None,
            last_copied_link_path: None,
        }
    }
}

impl PartialEq for NavBarEntry {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.is_root == other.is_root
            && self.expanded == other.expanded
            && self.page_index == other.page_index
            && self.item_index == other.item_index
        // ignoring focus_handle
    }
}

pub fn register_settings(cx: &mut App) {
    settings::init(cx);
    i18n::init(cx);
    theme_settings::init(theme::LoadThemes::JustBase, cx);
    editor::init(cx);
    menu::init();
}

#[cfg(feature = "frame-diagnostics")]
fn summarize_frame_diagnostics(
    snapshot: FrameDiagnosticsSnapshot,
) -> (usize, [u128; 5], [u64; 5], [u64; 5], u128) {
    let mut frame_durations = std::collections::HashMap::new();
    let mut presented = 0;
    let mut durations = [0; 5];
    let mut operations = [0; 5];
    let mut cache_hits = [0; 5];
    for event in snapshot.events {
        match event {
            FrameEvent::Presented(_) => presented += 1,
            FrameEvent::Phase(timing) => {
                let index = match timing.phase {
                    FramePhase::RequestLayout => 0,
                    FramePhase::Prepaint => 1,
                    FramePhase::Paint => 2,
                    FramePhase::PrepaintCacheReplay => 3,
                    FramePhase::PaintCacheReplay => 4,
                };
                durations[index] += timing.duration.as_nanos();
                operations[index] += timing.operations;
                cache_hits[index] += timing.cache_hits;
                *frame_durations.entry(timing.build_id).or_insert(0) += timing.duration.as_nanos();
            }
            FrameEvent::Invalidated(_)
            | FrameEvent::DrawStarted { .. }
            | FrameEvent::DrawFinished(_)
            | FrameEvent::SubmissionSkipped { .. } => {}
        }
    }
    let mut frame_durations = frame_durations.into_values().collect::<Vec<_>>();
    frame_durations.sort_unstable();
    let p95_index = frame_durations
        .len()
        .saturating_mul(95)
        .div_ceil(100)
        .saturating_sub(1);
    let p95_total = frame_durations.get(p95_index).copied().unwrap_or_default();
    (presented, durations, operations, cache_hits, p95_total)
}

#[cfg(feature = "frame-diagnostics")]
#[gpui::test]
async fn test_settings_window_frame_diagnostics(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        register_settings(cx);
        let app_state = AppState::test(cx);
        AppState::set_global(app_state, cx);
    });

    let (settings_window, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(None, window, cx));
    cx.run_until_parked();
    cx.update(|window, app| window.draw_and_present_for_test(app));

    let mut collector = cx.update(|window, _| FrameTimingCollector::for_window(window));
    for _ in 0..5 {
        cx.update(|window, app| window.draw_and_present_for_test(app));
    }
    let cached = summarize_frame_diagnostics(collector.snapshot());

    for query in ["f", "fo", "font", "theme", "terminal"] {
        settings_window.update_in(cx, |settings_window, window, cx| {
            settings_window.search_bar.update(cx, |search_bar, cx| {
                search_bar.set_text(query, window, cx);
            });
        });
        cx.run_until_parked();
        cx.update(|window, app| window.draw_and_present_for_test(app));
    }
    let dirty = summarize_frame_diagnostics(collector.snapshot());

    assert_eq!(cached.0, 5);
    assert_eq!(dirty.0, 5);
    println!(
        "SETTINGS_FRAME_DIAGNOSTICS cached_presented={} cached_duration_ns={:?} cached_operations={:?} cached_hits={:?} cached_p95_total_ns={} dirty_presented={} dirty_duration_ns={:?} dirty_operations={:?} dirty_hits={:?} dirty_p95_total_ns={}",
        cached.0,
        cached.1,
        cached.2,
        cached.3,
        cached.4,
        dirty.0,
        dirty.1,
        dirty.2,
        dirty.3,
        dirty.4
    );
}

fn parse(input: &'static str, window: &mut Window, cx: &mut App) -> SettingsWindow {
    struct PageBuilder {
        title: &'static str,
        items: Vec<SettingsPageItem>,
    }
    let mut page_builders: Vec<PageBuilder> = Vec::new();
    let mut expanded_pages = Vec::new();
    let mut selected_idx = None;
    let mut index = 0;
    let mut in_expanded_section = false;

    for mut line in input
        .lines()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
    {
        if let Some(pre) = line.strip_suffix('*') {
            assert!(selected_idx.is_none(), "Only one selected entry allowed");
            selected_idx = Some(index);
            line = pre;
        }
        let (kind, title) = line.split_once(' ').unwrap();
        assert_eq!(kind.len(), 1);
        let kind = kind.chars().next().unwrap();
        if kind == 'v' {
            let page_idx = page_builders.len();
            expanded_pages.push(page_idx);
            page_builders.push(PageBuilder {
                title,
                items: vec![],
            });
            index += 1;
            in_expanded_section = true;
        } else if kind == '>' {
            page_builders.push(PageBuilder {
                title,
                items: vec![],
            });
            index += 1;
            in_expanded_section = false;
        } else if kind == '-' {
            page_builders
                .last_mut()
                .unwrap()
                .items
                .push(SettingsPageItem::SectionHeader(title.into()));
            assert!(
                selected_idx != Some(index) || in_expanded_section,
                "Items in unexpanded sections cannot be selected"
            );
            index += 1;
        } else {
            panic!(
                "Entries must start with one of 'v', '>', or '-'\n line: {}",
                line
            );
        }
    }

    let pages: Vec<SettingsPage> = page_builders
        .into_iter()
        .map(|builder| SettingsPage {
            title: builder.title.into(),
            items: builder.items.into_boxed_slice(),
        })
        .collect();

    let mut settings_window = SettingsWindow {
        title_bar: None,
        original_window: None,
        worktree_root_dirs: HashMap::default(),
        files: Vec::default(),
        current_file: crate::SettingsUiFile::User,
        project_setting_file_buffers: HashMap::default(),
        pages,
        search_bar: cx.new(|cx| Editor::single_line(window, cx)),
        navbar_entry: selected_idx.expect("Must have a selected navbar entry"),
        navbar_entries: Vec::default(),
        navbar_scroll_handle: UniformListScrollHandle::default(),
        navbar_focus_subscriptions: vec![],
        filter_table: vec![],
        sub_page_stack: vec![],
        opening_link: false,
        has_query: false,
        content_handles: vec![],
        search_task: None,
        focus_handle: cx.focus_handle(),
        navbar_focus_handle: NonFocusableHandle::new(NAVBAR_CONTAINER_TAB_INDEX, false, window, cx),
        content_focus_handle: NonFocusableHandle::new(
            CONTENT_CONTAINER_TAB_INDEX,
            false,
            window,
            cx,
        ),
        files_focus_handle: cx.focus_handle(),
        search_index: None,
        list_state: ListState::new(0, gpui::ListAlignment::Top, px(0.0)),
        bottom_spacer_height: px(0.),
        shown_errors: HashSet::default(),
        regex_validation_error: None,
        last_copied_link_path: None,
    };

    settings_window.build_filter_table();
    settings_window.build_navbar(cx);
    for expanded_page_index in expanded_pages {
        for entry in &mut settings_window.navbar_entries {
            if entry.page_index == expanded_page_index && entry.is_root {
                entry.expanded = true;
            }
        }
    }
    settings_window
}

#[track_caller]
fn check_navbar_toggle(
    before: &'static str,
    toggle_page: &'static str,
    after: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    let mut settings_window = parse(before, window, cx);
    let toggle_page_idx = settings_window
        .pages
        .iter()
        .position(|page| page.title.fallback() == toggle_page)
        .expect("page not found");
    let toggle_idx = settings_window
        .navbar_entries
        .iter()
        .position(|entry| entry.page_index == toggle_page_idx)
        .expect("page not found");
    settings_window.toggle_navbar_entry(toggle_idx);

    let expected_settings_window = parse(after, window, cx);

    pretty_assertions::assert_eq!(
        settings_window
            .visible_navbar_entries()
            .map(|(_, entry)| entry)
            .collect::<Vec<_>>(),
        expected_settings_window
            .visible_navbar_entries()
            .map(|(_, entry)| entry)
            .collect::<Vec<_>>(),
    );
    pretty_assertions::assert_eq!(
        settings_window.navbar_entries[settings_window.navbar_entry()],
        expected_settings_window.navbar_entries[expected_settings_window.navbar_entry()],
    );
}

macro_rules! check_navbar_toggle {
    ($name:ident, before: $before:expr, toggle_page: $toggle_page:expr, after: $after:expr) => {
        #[gpui::test]
        fn $name(cx: &mut gpui::TestAppContext) {
            let window = cx.add_empty_window();
            window.update(|window, cx| {
                register_settings(cx);
                check_navbar_toggle($before, $toggle_page, $after, window, cx);
            });
        }
    };
}

check_navbar_toggle!(
    navbar_basic_open,
    before: r"
    v General
    - General
    - Privacy*
    v Project
    - Project Settings
    ",
    toggle_page: "General",
    after: r"
    > General*
    v Project
    - Project Settings
    "
);

check_navbar_toggle!(
    navbar_basic_close,
    before: r"
    > General*
    - General
    - Privacy
    v Project
    - Project Settings
    ",
    toggle_page: "General",
    after: r"
    v General*
    - General
    - Privacy
    v Project
    - Project Settings
    "
);

check_navbar_toggle!(
    navbar_basic_second_root_entry_close,
    before: r"
    > General
    - General
    - Privacy
    v Project
    - Project Settings*
    ",
    toggle_page: "Project",
    after: r"
    > General
    > Project*
    "
);

check_navbar_toggle!(
    navbar_toggle_subroot,
    before: r"
    v General Page
    - General
    - Privacy
    v Project
    - Worktree Settings Content*
    v AI
    - General
    > Appearance & Behavior
    ",
    toggle_page: "Project",
    after: r"
    v General Page
    - General
    - Privacy
    > Project*
    v AI
    - General
    > Appearance & Behavior
    "
);

check_navbar_toggle!(
    navbar_toggle_close_propagates_selected_index,
    before: r"
    v General Page
    - General
    - Privacy
    v Project
    - Worktree Settings Content
    v AI
    - General*
    > Appearance & Behavior
    ",
    toggle_page: "General Page",
    after: r"
    > General Page*
    v Project
    - Worktree Settings Content
    v AI
    - General
    > Appearance & Behavior
    "
);

check_navbar_toggle!(
    navbar_toggle_expand_propagates_selected_index,
    before: r"
    > General Page
    - General
    - Privacy
    v Project
    - Worktree Settings Content
    v AI
    - General*
    > Appearance & Behavior
    ",
    toggle_page: "General Page",
    after: r"
    v General Page*
    - General
    - Privacy
    v Project
    - Worktree Settings Content
    v AI
    - General
    > Appearance & Behavior
    "
);

#[gpui::test]
fn navbar_double_click_toggle(cx: &mut gpui::TestAppContext) {
    let (settings_window, cx) = cx.add_window_view(|window, cx| {
        register_settings(cx);
        let mut settings_window = parse(
            r"
            > General*
            - General
            - Privacy
            v Project
            - Project Settings
            ",
            window,
            cx,
        );
        settings_window.build_content_handles(window, cx);
        settings_window
    });

    settings_window.update_in(cx, |settings_window, window, cx| {
        let general_idx = settings_window
            .navbar_entries
            .iter()
            .position(|entry| entry.title == "General" && entry.is_root)
            .expect("General root entry should exist");
        let privacy_idx = settings_window
            .navbar_entries
            .iter()
            .position(|entry| entry.title == "Privacy" && !entry.is_root)
            .expect("Privacy nested entry should exist");

        let click_event = |click_count| {
            gpui::ClickEvent::Mouse(gpui::MouseClickEvent {
                down: gpui::MouseDownEvent {
                    button: gpui::MouseButton::Left,
                    click_count,
                    ..Default::default()
                },
                up: gpui::MouseUpEvent {
                    button: gpui::MouseButton::Left,
                    click_count,
                    ..Default::default()
                },
            })
        };

        assert!(
            !settings_window.toggle_navbar_entry_on_double_click(
                general_idx,
                &click_event(1),
                window,
                cx,
            ),
            "single-clicks should use the normal navigation path"
        );
        assert!(!settings_window.navbar_entries[general_idx].expanded);

        assert!(settings_window.toggle_navbar_entry_on_double_click(
            general_idx,
            &click_event(2),
            window,
            cx,
        ));
        assert!(settings_window.navbar_entries[general_idx].expanded);

        assert!(
            !settings_window.toggle_navbar_entry_on_double_click(
                general_idx,
                &click_event(3),
                window,
                cx,
            ),
            "triple-clicks should not toggle the entry again"
        );
        assert!(settings_window.navbar_entries[general_idx].expanded);

        assert!(!settings_window.toggle_navbar_entry_on_double_click(
            privacy_idx,
            &click_event(2),
            window,
            cx,
        ));
    });
}

#[gpui::test]
async fn test_settings_window_shows_worktrees_from_multiple_workspaces(
    cx: &mut gpui::TestAppContext,
) {
    use project::Project;
    use serde_json::json;

    cx.update(|cx| {
        register_settings(cx);
    });

    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        AppState::set_global(app_state.clone(), cx);
        app_state
    });

    let fake_fs = app_state.fs.as_fake();

    fake_fs
        .insert_tree(
            "/workspace1",
            json!({
                "worktree_a": {
                    "file1.rs": "fn main() {}"
                },
                "worktree_b": {
                    "file2.rs": "fn test() {}"
                }
            }),
        )
        .await;

    fake_fs
        .insert_tree(
            "/workspace2",
            json!({
                "worktree_c": {
                    "file3.rs": "fn foo() {}"
                }
            }),
        )
        .await;

    let project1 = cx.update(|cx| {
        Project::local(
            app_state.client.clone(),
            app_state.node_runtime.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags::default(),
            cx,
        )
    });

    project1
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/workspace1/worktree_a", true, cx)
        })
        .await
        .expect("Failed to create worktree_a");
    project1
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/workspace1/worktree_b", true, cx)
        })
        .await
        .expect("Failed to create worktree_b");

    let project2 = cx.update(|cx| {
        Project::local(
            app_state.client.clone(),
            app_state.node_runtime.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags::default(),
            cx,
        )
    });

    project2
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/workspace2/worktree_c", true, cx)
        })
        .await
        .expect("Failed to create worktree_c");

    let (_multi_workspace1, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::new(
                Default::default(),
                project1.clone(),
                app_state.clone(),
                window,
                cx,
            )
        });
        MultiWorkspace::new(workspace, window, cx)
    });

    let (_multi_workspace2, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::new(
                Default::default(),
                project2.clone(),
                app_state.clone(),
                window,
                cx,
            )
        });
        MultiWorkspace::new(workspace, window, cx)
    });

    let workspace2_handle = cx.window_handle().downcast::<MultiWorkspace>().unwrap();

    cx.run_until_parked();

    let (settings_window, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(Some(workspace2_handle), window, cx));

    cx.run_until_parked();

    settings_window.read_with(cx, |settings_window, _| {
        let worktree_names: Vec<_> = settings_window
            .worktree_root_dirs
            .values()
            .cloned()
            .collect();

        assert!(
            worktree_names.iter().any(|name| name == "worktree_a"),
            "Should contain worktree_a from workspace1, but found: {:?}",
            worktree_names
        );
        assert!(
            worktree_names.iter().any(|name| name == "worktree_b"),
            "Should contain worktree_b from workspace1, but found: {:?}",
            worktree_names
        );
        assert!(
            worktree_names.iter().any(|name| name == "worktree_c"),
            "Should contain worktree_c from workspace2, but found: {:?}",
            worktree_names
        );

        assert_eq!(
            worktree_names.len(),
            3,
            "Should have exactly 3 worktrees from both workspaces, but found: {:?}",
            worktree_names
        );

        let project_files: Vec<_> = settings_window
            .files
            .iter()
            .filter_map(|(f, _)| match f {
                SettingsUiFile::Project((worktree_id, _)) => Some(*worktree_id),
                _ => None,
            })
            .collect();

        let unique_project_files: std::collections::HashSet<_> = project_files.iter().collect();
        assert_eq!(
            project_files.len(),
            unique_project_files.len(),
            "Should have no duplicate project files, but found duplicates. All files: {:?}",
            project_files
        );
    });
}

#[gpui::test]
async fn test_sub_page_scope_switch_preserves_supported_sub_page_and_clears_search(
    cx: &mut gpui::TestAppContext,
) {
    use project::Project;
    use serde_json::json;

    cx.update(|cx| {
        register_settings(cx);
    });

    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        AppState::set_global(app_state.clone(), cx);
        app_state
    });

    app_state
        .fs
        .as_fake()
        .insert_tree(
            "/workspace1",
            json!({
                "worktree_a": {
                    "main.rs": "fn main() {}"
                }
            }),
        )
        .await;

    let project = cx.update(|cx| {
        Project::local(
            app_state.client.clone(),
            app_state.node_runtime.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags::default(),
            cx,
        )
    });

    let (worktree, _) = project
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/workspace1/worktree_a", true, cx)
        })
        .await
        .expect("Failed to create worktree_a");
    let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());

    let (_multi_workspace, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::new(
                Default::default(),
                project.clone(),
                app_state.clone(),
                window,
                cx,
            )
        });
        MultiWorkspace::new(workspace, window, cx)
    });
    let workspace_handle = cx.window_handle().downcast::<MultiWorkspace>().unwrap();

    cx.run_until_parked();

    let (settings_window, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(Some(workspace_handle), window, cx));

    cx.run_until_parked();

    settings_window.update_in(cx, |settings_window, window, cx| {
        let sub_page = settings_window
            .pages
            .iter()
            .flat_map(|page| page.items.iter())
            .find_map(|item| match item {
                SettingsPageItem::SubPageLink(link) if link.files == (USER | PROJECT) => {
                    Some(link.clone())
                }
                _ => None,
            })
            .expect("expected a USER|PROJECT sub-page");

        settings_window.search_bar.update(cx, |editor, cx| {
            editor.set_text("shell", window, cx);
        });
        assert_eq!(settings_window.search_bar.read(cx).text(cx), "shell");

        let sub_page_path = sub_page
            .json_path
            .expect("test sub-page should have a json_path");
        assert!(
            settings_window.navigate_to_sub_page(sub_page_path, window, cx),
            "sub-page should be navigable"
        );
        assert!(
            settings_window.search_bar.read(cx).text(cx).is_empty(),
            "entering a sub-page should clear the search bar"
        );
        assert_eq!(settings_window.sub_page_stack.len(), 1);
        assert_eq!(settings_window.sub_page_stack[0].link.title, sub_page.title);

        let project_file_index = settings_window
            .files
            .iter()
            .position(|(file, _)| file.worktree_id() == Some(worktree_id))
            .expect("project settings file should be listed");
        settings_window.change_file_in_sub_page(project_file_index, window, cx);

        assert_eq!(
            settings_window.current_file.worktree_id(),
            Some(worktree_id)
        );
        assert_eq!(
            settings_window.sub_page_stack.len(),
            1,
            "supported sub-page should stay open across scope switch"
        );
        assert_eq!(settings_window.sub_page_stack[0].link.title, sub_page.title);

        let user_file_index = settings_window
            .files
            .iter()
            .position(|(file, _)| file == &SettingsUiFile::User)
            .expect("user settings file should be listed");
        settings_window.change_file_in_sub_page(user_file_index, window, cx);

        assert_eq!(settings_window.current_file, SettingsUiFile::User);
        assert_eq!(settings_window.sub_page_stack.len(), 1);
        assert_eq!(settings_window.sub_page_stack[0].link.title, sub_page.title);
    });
}

#[gpui::test]
async fn test_sub_page_search_aliases_are_indexed(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        register_settings(cx);
    });

    let (settings_window, cx) = cx.add_window_view(SettingsWindow::test);

    cx.update_window_entity(&settings_window, |settings_window, _window, cx| {
        settings_window.pages = vec![SettingsPage {
            title: "Agent".into(),
            items: Box::new([
                SettingsPageItem::SectionHeader("Configuration".into()),
                SettingsPageItem::SubPageLink(SubPageLink {
                    title: UiText::from("Configure Providers"),
                    r#type: SubPageType::default(),
                    description: None,
                    search_aliases: &["openai", "ollama"],
                    json_path: Some("language_models"),
                    in_json: false,
                    files: USER,
                    render: |_this, _scroll_handle, _window, _cx| div().into_any_element(),
                }),
                SettingsPageItem::SubPageLink(SubPageLink {
                    title: UiText::from("Tool Permissions"),
                    r#type: SubPageType::default(),
                    description: None,
                    search_aliases: &[],
                    json_path: Some("agent.tool_permissions"),
                    in_json: true,
                    files: USER,
                    render: |_this, _scroll_handle, _window, _cx| div().into_any_element(),
                }),
            ]),
        }];
        settings_window.build_filter_table();
        settings_window.build_search_index(cx);
    });

    cx.update_window_entity(&settings_window, |settings_window, _window, _cx| {
        let search_index = settings_window
            .search_index
            .as_ref()
            .expect("search index should be built");
        assert!(
            search_index.documents[1]
                .words
                .iter()
                .any(|word| word == "openai"),
            "sub-page search aliases should be indexed as document words"
        );
        assert!(
            search_index
                .fuzzy_match_candidates
                .iter()
                .any(|candidate| candidate.string == "openai"),
            "sub-page search aliases should be indexed as fuzzy-match candidates"
        );
        assert!(
            !search_index.documents[2]
                .words
                .iter()
                .any(|word| word == "openai"),
            "unrelated sub-pages should not receive aliases they do not declare"
        );
    });
}

#[gpui::test]
async fn test_settings_window_updates_when_new_workspace_created(cx: &mut gpui::TestAppContext) {
    use project::Project;
    use serde_json::json;

    cx.update(|cx| {
        register_settings(cx);
    });

    let app_state = cx.update(|cx| {
        let app_state = AppState::test(cx);
        AppState::set_global(app_state.clone(), cx);
        app_state
    });

    let fake_fs = app_state.fs.as_fake();

    fake_fs
        .insert_tree(
            "/workspace1",
            json!({
                "worktree_a": {
                    "file1.rs": "fn main() {}"
                }
            }),
        )
        .await;

    fake_fs
        .insert_tree(
            "/workspace2",
            json!({
                "worktree_b": {
                    "file2.rs": "fn test() {}"
                }
            }),
        )
        .await;

    let project1 = cx.update(|cx| {
        Project::local(
            app_state.client.clone(),
            app_state.node_runtime.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags::default(),
            cx,
        )
    });

    project1
        .update(cx, |project, cx| {
            project.find_or_create_worktree("/workspace1/worktree_a", true, cx)
        })
        .await
        .expect("Failed to create worktree_a");

    let (_multi_workspace1, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::new(
                Default::default(),
                project1.clone(),
                app_state.clone(),
                window,
                cx,
            )
        });
        MultiWorkspace::new(workspace, window, cx)
    });

    let workspace1_handle = cx.window_handle().downcast::<MultiWorkspace>().unwrap();

    cx.run_until_parked();

    let (settings_window, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(Some(workspace1_handle), window, cx));

    cx.run_until_parked();

    settings_window.read_with(cx, |settings_window, _| {
        assert_eq!(
            settings_window.worktree_root_dirs.len(),
            1,
            "Should have 1 worktree initially"
        );
    });

    let project2 = cx.update(|_, cx| {
        Project::local(
            app_state.client.clone(),
            app_state.node_runtime.clone(),
            app_state.user_store.clone(),
            app_state.languages.clone(),
            app_state.fs.clone(),
            None,
            project::LocalProjectFlags::default(),
            cx,
        )
    });

    project2
        .update(&mut cx.cx, |project, cx| {
            project.find_or_create_worktree("/workspace2/worktree_b", true, cx)
        })
        .await
        .expect("Failed to create worktree_b");

    let (_multi_workspace2, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| {
            Workspace::new(
                Default::default(),
                project2.clone(),
                app_state.clone(),
                window,
                cx,
            )
        });
        MultiWorkspace::new(workspace, window, cx)
    });

    cx.run_until_parked();

    settings_window.read_with(cx, |settings_window, _| {
        let worktree_names: Vec<_> = settings_window
            .worktree_root_dirs
            .values()
            .cloned()
            .collect();

        assert!(
            worktree_names.iter().any(|name| name == "worktree_a"),
            "Should contain worktree_a, but found: {:?}",
            worktree_names
        );
        assert!(
            worktree_names.iter().any(|name| name == "worktree_b"),
            "Should contain worktree_b from newly created workspace, but found: {:?}",
            worktree_names
        );

        assert_eq!(
            worktree_names.len(),
            2,
            "Should have 2 worktrees after new workspace created, but found: {:?}",
            worktree_names
        );

        let project_files: Vec<_> = settings_window
            .files
            .iter()
            .filter_map(|(f, _)| match f {
                SettingsUiFile::Project((worktree_id, _)) => Some(*worktree_id),
                _ => None,
            })
            .collect();

        let unique_project_files: std::collections::HashSet<_> = project_files.iter().collect();
        assert_eq!(
            project_files.len(),
            unique_project_files.len(),
            "Should have no duplicate project files, but found duplicates. All files: {:?}",
            project_files
        );
    });
}

fn test_action_link(title: &'static str, description: Option<String>) -> SettingsPageItem {
    SettingsPageItem::ActionLink(ActionLink {
        title: title.into(),
        description: description.map(|description| SharedString::from(description).into()),
        button_text: "Change".into(),
        on_click: Arc::new(|_, _, _| {}),
        files: USER,
    })
}

fn settings_window_with_items(
    items: Vec<SettingsPageItem>,
    window: &mut Window,
    cx: &mut Context<SettingsWindow>,
) -> SettingsWindow {
    let mut settings_window = SettingsWindow::test(window, cx);
    settings_window.pages[0].items = items.into_boxed_slice();
    settings_window.build_filter_table();
    settings_window.build_navbar(cx);
    settings_window.navbar_entries[0].expanded = true;
    settings_window.build_content_handles(window, cx);
    settings_window.list_state = ListState::new(0, gpui::ListAlignment::Top, px(0.)).measure_all();
    settings_window.reset_list_state();
    settings_window
}

fn draw_settings_page(
    view: &Entity<TestSettingsPage>,
    width: Pixels,
    content_height: Pixels,
    cx: &mut VisualTestContext,
) {
    cx.draw(
        point(px(0.), px(0.)),
        gpui::size(width, content_height + px(40.)),
        |_, _| view.clone().into_any_element(),
    );
}

struct TestSettingsPage(Entity<SettingsWindow>);

impl Render for TestSettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .child(div().h(px(40.)).flex_shrink_0())
            .child(div().flex_1().min_h_0().size_full().child(self.0.update(
                cx,
                |settings_window, cx| {
                    settings_window
                        .render_current_page_items(window, cx)
                        .into_any_element()
                },
            )))
    }
}

#[gpui::test]
fn navbar_selection_follows_content_scroll(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();
    window.update(|window, cx| {
        register_settings(cx);
        let mut settings_window = parse(
            r"
            > General
            - General
            v Window & Layout*
            - Status Bar
            - Title Bar
            - Tab Bar
            ",
            window,
            cx,
        );
        let setting = || test_action_link("Setting", None);
        settings_window.pages[1].items = vec![
            SettingsPageItem::SectionHeader("Status Bar".into()),
            setting(),
            SettingsPageItem::SectionHeader("Title Bar".into()),
            setting(),
            SettingsPageItem::SectionHeader("Tab Bar".into()),
            setting(),
        ]
        .into_boxed_slice();
        settings_window.build_filter_table();
        settings_window.build_navbar(cx);
        settings_window.navbar_entries[2].expanded = true;
        settings_window.reset_list_state();

        for (list_index, expected_entry) in [(0, 3), (2, 3), (3, 4), (4, 4), (6, 5), (1, 3)] {
            settings_window.list_state.scroll_to(gpui::ListOffset {
                item_ix: list_index,
                offset_in_item: px(0.),
            });
            settings_window.update_navbar_entry_from_scroll_position(window);
            assert_eq!(settings_window.navbar_entry, expected_entry);
        }

        settings_window.filter_table[1][..2].fill(false);
        settings_window.reset_list_state();
        settings_window.update_navbar_entry_from_scroll_position(window);
        assert_eq!(settings_window.navbar_entry, 4);

        settings_window.navbar_entries[2].expanded = false;
        settings_window.update_navbar_entry_from_scroll_position(window);
        assert_eq!(settings_window.navbar_entry, 2);

        settings_window.has_query = true;
        settings_window.update_navbar_entry_from_scroll_position(window);
        assert_eq!(settings_window.navbar_entry, 4);

        settings_window.sub_page_stack.push(SubPage::new(
            SubPageLink {
                title: "Details".into(),
                r#type: SubPageType::Other,
                description: None,
                search_aliases: &[],
                json_path: None,
                in_json: false,
                files: USER,
                render: |_, _, _, _| gpui::Empty.into_any_element(),
            },
            "Title Bar".into(),
        ));
        settings_window.list_state.scroll_to(gpui::ListOffset {
            item_ix: 3,
            offset_in_item: px(0.),
        });
        settings_window.update_navbar_entry_from_scroll_position(window);
        assert_eq!(settings_window.navbar_entry, 4);
        settings_window.sub_page_stack.clear();

        settings_window.filter_table[1].fill(false);
        settings_window.reset_list_state();
        settings_window.update_navbar_entry_from_scroll_position(window);
        assert_eq!(settings_window.navbar_entry, 2);
    });
}

#[gpui::test]
fn settings_content_keeps_a_visible_viewport(cx: &mut TestAppContext) {
    let cx = cx.add_empty_window();
    let settings_window = cx.update(|window, cx| {
        register_settings(cx);
        cx.new(|cx| {
            settings_window_with_items(
                vec![
                    SettingsPageItem::SectionHeader("First".into()),
                    SettingsPageItem::SectionHeader("Last".into()),
                    test_action_link(
                        "Last setting",
                        Some(
                            "A long setting description that wraps as the window narrows. "
                                .repeat(8),
                        ),
                    ),
                ],
                window,
                cx,
            )
        })
    });
    let list_state =
        settings_window.read_with(cx, |settings_window, _| settings_window.list_state.clone());
    let view = cx.update(|_, cx| cx.new(|_| TestSettingsPage(settings_window.clone())));
    draw_settings_page(&view, px(400.), px(700.), cx);
    let last_height = list_state.bounds_for_item(3).unwrap().size.height;
    draw_settings_page(&view, px(400.), px(600.) + last_height * 2., cx);
    list_state.scroll_to(gpui::ListOffset {
        item_ix: 3,
        offset_in_item: px(0.),
    });
    draw_settings_page(&view, px(400.), px(600.) + last_height * 2., cx);
    draw_settings_page(&view, px(400.), px(600.) + last_height, cx);
    cx.simulate_event(gpui::ScrollWheelEvent {
        position: point(px(200.), px(100.)),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), -last_height)),
        ..gpui::ScrollWheelEvent::default()
    });
    draw_settings_page(&view, px(400.), px(600.), cx);
    let viewport = list_state.viewport_bounds();
    let last_item = list_state.bounds_for_item(3).unwrap();
    assert_eq!(last_item.top(), viewport.top());
    assert_eq!(last_item.size.height, last_height);
    assert_eq!(
        list_state.bounds_for_item(4).unwrap().bottom(),
        viewport.bottom()
    );
    list_state.scroll_to(gpui::ListOffset::default());

    for (width, height) in [
        (px(400.), px(400.)),
        (px(400.), px(250.)),
        (px(400.), px(600.)),
        (px(200.), px(250.)),
        (px(900.), px(600.)),
    ] {
        draw_settings_page(&view, width, height, cx);
        let viewport = list_state.viewport_bounds();
        assert_eq!(viewport.top(), px(40.));
        assert_eq!(viewport.size.height, height);
        let count = list_state.item_count();
        let last_item = list_state.bounds_for_item(count - 2).unwrap();
        let spacer = list_state.bounds_for_item(count - 1).unwrap();
        assert_eq!(
            spacer.size.height,
            (viewport.size.height - last_item.size.height).max(px(0.))
        );
        if width == px(200.) {
            assert_eq!(spacer.size.height, px(0.));
        } else if width == px(900.) {
            assert!(spacer.size.height > px(0.));
        }
        list_state.scroll_to(gpui::ListOffset {
            item_ix: count - 1,
            offset_in_item: px(0.),
        });
        draw_settings_page(&view, width, height, cx);
        assert_eq!(
            list_state.bounds_for_item(count - 2).unwrap().bottom() + spacer.size.height,
            viewport.bottom(),
        );
        list_state.scroll_to(gpui::ListOffset::default());
    }

    draw_settings_page(&view, px(400.), px(1.), cx);
    let last_item = list_state.bounds_for_item(3).unwrap();
    assert!(last_item.top() > list_state.viewport_bounds().bottom());
    settings_window.update(cx, |settings_window, _| {
        settings_window.pages[0].items[2] = test_action_link(
            "Last setting",
            Some("A long setting description that wraps as the window narrows. ".repeat(16)),
        );
    });
    draw_settings_page(&view, px(400.), px(1.), cx);
    assert!(list_state.bounds_for_item(3).unwrap().size.height > last_item.size.height);
}

/// Every row the settings pages render needs a renderer for its field type,
/// otherwise the row shows a warning instead of a control.
///
/// Walking the page data instead of drawing the window reports the field's type
/// name when a renderer is missing, rather than leaving it to a screenshot to
/// notice. Language rows are built lazily for their sub-pages, so their data is
/// collected separately.
#[gpui::test]
async fn test_every_setting_field_has_a_renderer(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        register_settings(cx);
        let app_state = AppState::test(cx);
        AppState::set_global(app_state, cx);
        init_renderers(cx);

        let mut fields = Vec::new();
        for page in page_data::settings_data(cx) {
            collect_setting_fields(&page.items, &mut fields);
        }
        collect_setting_fields(&page_data::language_settings_data(), &mut fields);
        collect_setting_fields(&page_data::non_editor_language_settings_data(), &mut fields);

        let renderer = cx.default_global::<SettingFieldRenderer>().clone();
        let renderers = renderer.renderers.borrow();

        let missing = fields
            .iter()
            .filter(|(type_id, _)| !renderers.contains_key(type_id))
            .map(|(_, type_name)| *type_name)
            .collect::<Vec<_>>();

        assert!(
            fields.len() > 350,
            "expected to walk every settings row, found only {}",
            fields.len()
        );
        assert!(
            missing.is_empty(),
            "no field renderer registered for: {missing:?}"
        );
    });
}

fn push_setting_field(field: &dyn AnySettingField, fields: &mut Vec<(TypeId, &'static str)>) {
    // Qualified on purpose: `Box<dyn AnySettingField>` is itself `Any`, and its
    // inherent `type_id` would report the box's type instead of the field's.
    fields.push((AnySettingField::type_id(field), field.type_name()));
}

fn collect_setting_fields(items: &[SettingsPageItem], fields: &mut Vec<(TypeId, &'static str)>) {
    for item in items {
        match item {
            SettingsPageItem::SettingItem(setting_item) => {
                push_setting_field(setting_item.field.as_ref(), fields)
            }
            SettingsPageItem::DynamicItem(dynamic_item) => {
                push_setting_field(dynamic_item.discriminant.field.as_ref(), fields);
                for variant in &dynamic_item.fields {
                    for setting_item in variant {
                        push_setting_field(setting_item.field.as_ref(), fields);
                    }
                }
            }
            SettingsPageItem::SectionHeader(_)
            | SettingsPageItem::SubPageLink(_)
            | SettingsPageItem::ActionLink(_) => {}
        }
    }
}

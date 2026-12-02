//! Tests for items.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use crate::editor_tests::init_test;
use fs::Fs;
use workspace::MultiWorkspace;

use super::*;
use fs::MTime;
use gpui::{App, VisualTestContext};
use language::TestFile;
use project::FakeFs;
use serde_json::json;
use std::path::{Path, PathBuf};
use util::{path, rel_path::RelPath};

#[test]
fn external_show_document_only_opens_web_urls() {
    for uri in ["https://example.test/docs", "http://example.test/docs"] {
        assert!(
            may_open_externally(&uri.parse().expect("valid uri")),
            "{uri} should be opened externally"
        );
    }

    for uri in [
        "file:///home/user/.ssh/id_ed25519",
        "smb://example.test/share",
        "ftp://example.test/file",
        "zzz://ssh://user@host",
    ] {
        assert!(
            !may_open_externally(&uri.parse().expect("valid uri")),
            "{uri} must not be opened externally"
        );
    }
}

#[gpui::test]
fn test_read_only_toggle_requires_singleton_buffer(cx: &mut gpui::TestAppContext) {
    use workspace::item::ItemHandle as _;

    init_test(cx, |_| {});

    let buffer = cx.new(|cx| Buffer::local("text", cx));
    let (singleton_editor, cx) = cx.add_window_view({
        let buffer = buffer.clone();
        |window, cx| Editor::for_buffer(buffer, None, window, cx)
    });
    let multibuffer = cx.new(|_| MultiBuffer::new(Capability::ReadWrite));
    let multibuffer_editor = cx.new_window_entity(|window, cx| {
        Editor::for_multibuffer(multibuffer.clone(), None, window, cx)
    });

    cx.update(|window, cx| {
        assert_eq!(
            singleton_editor.read_only_toggle_buffer(cx).as_ref(),
            Some(&buffer)
        );
        singleton_editor.toggle_read_only(window, cx);
        assert_eq!(buffer.read(cx).capability(), Capability::Read);
        singleton_editor.toggle_read_only(window, cx);
        assert_eq!(buffer.read(cx).capability(), Capability::ReadWrite);

        assert_eq!(multibuffer_editor.read_only_toggle_buffer(cx), None);
        multibuffer_editor.toggle_read_only(window, cx);
        assert_eq!(multibuffer.read(cx).capability(), Capability::ReadWrite);
    });
}

#[gpui::test]
fn test_path_for_file(cx: &mut App) {
    let file: Arc<dyn language::File> = Arc::new(TestFile {
        path: RelPath::empty_arc(),
        root_name: String::new(),
        local_root: None,
    });
    assert_eq!(path_for_file(&file, 0, false, cx), None);
}

#[test]
fn path_key_proto_requires_exact_provider_path() {
    let path_key = PathKey::with_sort_prefix(
        7,
        RelPath::unix("src/main.rs")
            .expect("path key fixture should be valid")
            .into_arc(),
    );
    let serialized = serialize_path_key(&path_key).expect("path key should serialize");
    assert!(serialized.path_v2.is_some());
    assert_eq!(deserialize_path_key(serialized), Some(path_key));
    assert_eq!(
        deserialize_path_key(proto::PathKey {
            sort_prefix: None,
            path_v2: None,
        }),
        None
    );
}

#[gpui::test]
async fn test_suggested_filename_uses_language_extension_for_untitled_buffer(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx, |_| {});

    let buffer = cx
        .update(|cx| cx.new(|cx| Buffer::local("", cx).with_language(languages::rust_lang(), cx)));
    let (editor, cx) =
        cx.add_window_view(|window, cx| Editor::for_buffer(buffer, None, window, cx));

    editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.suggested_filename(cx).as_ref(), "untitled.rs");
    });
}

#[gpui::test]
async fn test_suggested_filename_appends_extension_to_content_title(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let buffer = cx.update(|cx| {
        cx.new(|cx| {
            Buffer::local("sadsdsads\nmore text", cx).with_language(languages::rust_lang(), cx)
        })
    });
    let (editor, cx) =
        cx.add_window_view(|window, cx| Editor::for_buffer(buffer, None, window, cx));

    editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.tab_content_text(0, cx).as_ref(), "sadsdsads");
        assert_eq!(editor.suggested_filename(cx).as_ref(), "sadsdsads.rs");
    });
}

#[gpui::test]
async fn test_suggested_filename_does_not_duplicate_extension(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let buffer = cx.update(|cx| {
        cx.new(|cx| {
            Buffer::local("main.rs\nfn main() {}", cx).with_language(languages::rust_lang(), cx)
        })
    });
    let (editor, cx) =
        cx.add_window_view(|window, cx| Editor::for_buffer(buffer, None, window, cx));

    editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.suggested_filename(cx).as_ref(), "main.rs");
    });
}

#[gpui::test]
async fn test_suggested_filename_keeps_content_title_for_plain_text(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let buffer = cx.update(|cx| {
        cx.new(|cx| {
            Buffer::local("shopping list\nmilk", cx).with_language(language::PLAIN_TEXT.clone(), cx)
        })
    });
    let (editor, cx) =
        cx.add_window_view(|window, cx| Editor::for_buffer(buffer, None, window, cx));

    editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.suggested_filename(cx).as_ref(), "shopping list");
    });
}

#[gpui::test]
async fn test_suggested_filename_keeps_content_title_without_language(
    cx: &mut gpui::TestAppContext,
) {
    init_test(cx, |_| {});

    let buffer = cx.update(|cx| cx.new(|cx| Buffer::local("shopping list\nmilk", cx)));
    let (editor, cx) =
        cx.add_window_view(|window, cx| Editor::for_buffer(buffer, None, window, cx));

    editor.read_with(cx, |editor, cx| {
        assert_eq!(editor.suggested_filename(cx).as_ref(), "shopping list");
    });
}

#[gpui::test]
fn test_chunk_search_range_multi_line(cx: &mut App) {
    let text = "line one\nline two\nline three\nline four\nline five\nline six\n";
    let buffer = cx.new(|cx| Buffer::local(text, cx));
    let snapshot = buffer.read(cx).snapshot();

    let chunks = chunk_search_range_for_test(&snapshot, "line", 4, 0..text.len());

    assert_chunks_are_contiguous(&chunks, 0..text.len());
    assert!(
        chunks.len() <= 4,
        "got {} chunks, expected <= num_cpus (4)",
        chunks.len()
    );
    for chunk in &chunks {
        let end = chunk.end;
        assert!(
            end == text.len() || text.as_bytes()[end - 1] == b'\n',
            "chunk ending at {end} is not a line boundary",
        );
    }
}

#[gpui::test]
fn test_chunk_search_range_single_line(cx: &mut App) {
    let text = "hello world hello again";
    let buffer = cx.new(|cx| Buffer::local(text, cx));
    let snapshot = buffer.read(cx).snapshot();

    let chunks = chunk_search_range_for_test(&snapshot, "hello", 4, 0..text.len());
    assert_chunks_are_contiguous(&chunks, 0..text.len());
}

#[gpui::test]
fn test_chunk_search_range_empty_range(cx: &mut App) {
    let buffer = cx.new(|cx| Buffer::local("hello world", cx));
    let snapshot = buffer.read(cx).snapshot();

    let chunks = chunk_search_range_for_test(&snapshot, "hello", 4, 5..5);
    assert!(chunks.is_empty());
}

#[gpui::test]
fn test_chunk_search_range_does_not_start_at_zero(cx: &mut App) {
    let line = "abcdefghij\n";
    let text = line.repeat(20);
    let buffer = cx.new(|cx| Buffer::local(text.clone(), cx));
    let snapshot = buffer.read(cx).snapshot();

    let start = line.len() * 7;
    let end = line.len() * 14;
    let chunks = chunk_search_range_for_test(&snapshot, "abc", 4, start..end);

    assert_chunks_are_contiguous(&chunks, start..end);
}

fn chunk_search_range_for_test(
    snapshot: &language::BufferSnapshot,
    query: &str,
    num_cpus: u32,
    range: Range<usize>,
) -> Vec<Range<usize>> {
    let query = SearchQuery::text(
        query,
        false,
        false,
        false,
        Default::default(),
        Default::default(),
        false,
        None,
    )
    .unwrap();
    chunk_search_range(
        snapshot.text.clone(),
        &query,
        num_cpus,
        BufferOffset(range.start)..BufferOffset(range.end),
    )
    .collect()
}

#[track_caller]
fn assert_chunks_are_contiguous(chunks: &[Range<usize>], expected: Range<usize>) {
    assert!(!chunks.is_empty(), "expected at least one chunk");
    assert_eq!(
        chunks.first().unwrap().start,
        expected.start,
        "first chunk does not start at {}",
        expected.start
    );
    assert_eq!(
        chunks.last().unwrap().end,
        expected.end,
        "last chunk does not end at {}",
        expected.end
    );
    for chunk in chunks {
        assert!(chunk.start < chunk.end, "empty chunk: {:?}", chunk);
    }
    for window in chunks.windows(2) {
        assert_eq!(
            window[0].end, window[1].start,
            "gap or overlap between chunks {:?} and {:?}",
            window[0], window[1],
        );
    }
}

async fn deserialize_editor(
    item_id: ItemId,
    workspace_id: WorkspaceId,
    workspace: Entity<Workspace>,
    project: Entity<Project>,
    cx: &mut VisualTestContext,
) -> Entity<Editor> {
    workspace
        .update_in(cx, |workspace, window, cx| {
            let pane = workspace.active_pane();
            pane.update(cx, |_, cx| {
                Editor::deserialize(
                    project.clone(),
                    workspace.weak_handle(),
                    workspace_id,
                    item_id,
                    window,
                    cx,
                )
            })
        })
        .await
        .unwrap()
}

#[gpui::test]
async fn test_deserialize(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_file(path!("/file.rs"), Default::default()).await;

    // Test case 1: Deserialize with path and contents
    {
        let project = Project::test(fs.clone(), [path!("/file.rs").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let workspace_id = db.next_id().await.unwrap();
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));
        let item_id = 1234 as ItemId;
        let mtime = fs
            .metadata(Path::new(path!("/file.rs")))
            .await
            .unwrap()
            .unwrap()
            .mtime;

        let serialized_editor = SerializedEditor {
            native_file_path: Some(PathBuf::from(path!("/file.rs"))),
            vfs_path: None,
            contents: Some("fn main() {}".to_string()),
            language: Some("Rust".to_string()),
            mtime: Some(mtime),
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor.clone())
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            assert_eq!(editor.text(cx), "fn main() {}");
            assert!(editor.is_dirty(cx));
            assert!(!editor.has_conflict(cx));
            let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
            assert!(buffer.file().is_some());
        });
    }

    // Test case 2: Deserialize with only path
    {
        let project = Project::test(fs.clone(), [path!("/file.rs").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));

        let workspace_id = db.next_id().await.unwrap();

        let item_id = 5678 as ItemId;
        let serialized_editor = SerializedEditor {
            native_file_path: Some(PathBuf::from(path!("/file.rs"))),
            vfs_path: None,
            contents: None,
            language: None,
            mtime: None,
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor)
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            assert_eq!(editor.text(cx), ""); // The file should be empty as per our initial setup
            assert!(!editor.is_dirty(cx));
            assert!(!editor.has_conflict(cx));

            let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
            assert!(buffer.file().is_some());
        });
        assert!(
            editor_db
                .get_serialized_editor(item_id, workspace_id)
                .unwrap()
                .unwrap()
                .vfs_path
                .is_some()
        );
    }

    // Test case 3: Deserialize with no path (untitled buffer, with content and language)
    {
        let project = Project::test(fs.clone(), [path!("/file.rs").as_ref()], cx).await;
        // Add Rust to the language, so that we can restore the language of the buffer
        project.read_with(cx, |project, _| {
            project.languages().add(languages::rust_lang())
        });

        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));

        let workspace_id = db.next_id().await.unwrap();

        let item_id = 9012 as ItemId;
        let serialized_editor = SerializedEditor {
            native_file_path: None,
            vfs_path: None,
            contents: Some("hello".to_string()),
            language: Some("Rust".to_string()),
            mtime: None,
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor)
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            assert_eq!(editor.text(cx), "hello");
            assert!(editor.is_dirty(cx)); // The editor should be dirty for an untitled buffer

            let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
            assert_eq!(
                buffer.language().map(|lang| lang.name()),
                Some("Rust".into())
            ); // Language should be set to Rust
            assert!(!buffer.content_language_detection_enabled());
            assert!(buffer.file().is_none()); // The buffer should not have an associated file
        });
    }

    // Test case 4: Deserialize with path, content, and old mtime
    {
        let project = Project::test(fs.clone(), [path!("/file.rs").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));

        let workspace_id = db.next_id().await.unwrap();

        let item_id = 9345 as ItemId;
        let old_mtime = MTime::from_seconds_and_nanos(0, 50);
        let serialized_editor = SerializedEditor {
            native_file_path: Some(PathBuf::from(path!("/file.rs"))),
            vfs_path: None,
            contents: Some("fn main() {}".to_string()),
            language: Some("Rust".to_string()),
            mtime: Some(old_mtime),
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor)
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            assert_eq!(editor.text(cx), "fn main() {}");
            assert!(editor.has_conflict(cx)); // The editor should have a conflict
        });
    }

    // Test case 5: Deserialize with no path, no content, no language, and no old mtime (new, empty, unsaved buffer)
    {
        let project = Project::test(fs.clone(), [path!("/file.rs").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));

        let workspace_id = db.next_id().await.unwrap();

        let item_id = 10000 as ItemId;
        let serialized_editor = SerializedEditor {
            native_file_path: None,
            vfs_path: None,
            contents: None,
            language: None,
            mtime: None,
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor)
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            assert_eq!(editor.text(cx), "");
            assert!(!editor.is_dirty(cx));
            assert!(!editor.has_conflict(cx));

            let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
            assert!(buffer.file().is_none());
            assert!(buffer.content_language_detection_enabled());
        });
    }

    // Test case 6: Deserialize with path and contents in an empty workspace (no worktree)
    // This tests the hot-exit scenario where a file is opened in an empty workspace
    // and has unsaved changes that should be restored.
    {
        let fs = FakeFs::new(cx.executor());
        fs.insert_file(path!("/standalone.rs"), "original content".into())
            .await;

        // Create an empty project with no worktrees
        let project = Project::test(fs.clone(), [], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
        let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
        let editor_db = cx.update(|_, cx| EditorDb::global(cx));

        let workspace_id = db.next_id().await.unwrap();
        let item_id = 11000 as ItemId;

        let mtime = fs
            .metadata(Path::new(path!("/standalone.rs")))
            .await
            .unwrap()
            .unwrap()
            .mtime;

        // Simulate serialized state: file with unsaved changes
        let serialized_editor = SerializedEditor {
            native_file_path: Some(PathBuf::from(path!("/standalone.rs"))),
            vfs_path: None,
            contents: Some("modified content".to_string()),
            language: Some("Rust".to_string()),
            mtime: Some(mtime),
        };

        editor_db
            .save_serialized_editor(item_id, workspace_id, serialized_editor)
            .await
            .unwrap();

        let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

        deserialized.update(cx, |editor, cx| {
            // The editor should have the serialized contents, not the disk contents
            assert_eq!(editor.text(cx), "modified content");
            assert!(editor.is_dirty(cx));
            assert!(!editor.has_conflict(cx));

            let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
            assert!(buffer.file().is_some());
        });
    }
}

#[gpui::test]
async fn test_deserialize_prefers_exact_vfs_path(cx: &mut gpui::TestAppContext) {
    use util::rel_path::rel_path;

    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(
        path!("/root"),
        json!({
            "legacy.rs": "legacy content",
            "exact.rs": "exact content",
        }),
    )
    .await;

    let project = Project::test(fs, [path!("/root").as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |workspace, _| workspace.workspace().clone());
    let workspace_id = cx
        .update(|_, cx| workspace::WorkspaceDb::global(cx))
        .next_id()
        .await
        .unwrap();
    let editor_db = cx.update(|_, cx| EditorDb::global(cx));
    let serialized_provider_path = project.read_with(cx, |project, cx| {
        let worktree_id = project.worktrees(cx).next().unwrap().read(cx).id();
        let project_path = ProjectPath {
            worktree_id,
            path: rel_path("exact.rs").into(),
        };
        let (_, exact_vfs_path) = project.vfs_identity_for_project_path(&project_path, cx);
        proto::ProviderPathV2::from_provider_path(exact_vfs_path.unwrap().provider_path())
            .encode_to_vec()
    });
    let item_id = 12345 as ItemId;

    editor_db
        .save_serialized_editor(
            item_id,
            workspace_id,
            SerializedEditor {
                native_file_path: Some(PathBuf::from(path!("/root/legacy.rs"))),
                vfs_path: Some(serialized_provider_path),
                contents: None,
                language: None,
                mtime: None,
            },
        )
        .await
        .unwrap();

    let deserialized = deserialize_editor(item_id, workspace_id, workspace, project, cx).await;

    deserialized.read_with(cx, |editor, cx| {
        assert_eq!(editor.text(cx), "exact content");
        let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
        assert_eq!(buffer.file().unwrap().path().as_ref(), rel_path("exact.rs"));
    });
}

#[gpui::test]
async fn test_deserialize_rejects_malformed_exact_vfs_path(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/root"), json!({ "file.rs": "content" }))
        .await;
    let project = Project::test(fs, [path!("/root").as_ref()], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |workspace, _| workspace.workspace().clone());
    let workspace_id = cx
        .update(|_, cx| workspace::WorkspaceDb::global(cx))
        .next_id()
        .await
        .unwrap();
    let editor_db = cx.update(|_, cx| EditorDb::global(cx));
    let item_id = 12346 as ItemId;

    editor_db
        .save_serialized_editor(
            item_id,
            workspace_id,
            SerializedEditor {
                native_file_path: Some(PathBuf::from(path!("/root/file.rs"))),
                vfs_path: Some(b"invalid".to_vec()),
                contents: None,
                language: None,
                mtime: None,
            },
        )
        .await
        .unwrap();

    let deserialized = workspace
        .update_in(cx, |workspace, window, cx| {
            let pane = workspace.active_pane();
            pane.update(cx, |_, cx| {
                Editor::deserialize(
                    project.clone(),
                    workspace.weak_handle(),
                    workspace_id,
                    item_id,
                    window,
                    cx,
                )
            })
        })
        .await;
    assert!(deserialized.is_err());
}

// Verify that renaming an open file emits EditorEvent::FileHandleChanged so that
// the workspace re-serializes the editor with the updated path.
#[gpui::test]
async fn test_file_handle_changed_on_rename(cx: &mut gpui::TestAppContext) {
    use serde_json::json;
    use std::cell::RefCell;
    use std::rc::Rc;
    use util::rel_path::rel_path;

    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/root"), json!({ "file.rs": "fn main() {}" }))
        .await;

    let project = Project::test(fs.clone(), [path!("/root").as_ref()], cx).await;

    let buffer = project
        .update(cx, |project, cx| {
            project.open_local_buffer(path!("/root/file.rs"), cx)
        })
        .await
        .unwrap();

    let received_file_handle_changed = Rc::new(RefCell::new(false));
    let (editor, cx) = cx.add_window_view({
        let project = project.clone();
        let received_file_handle_changed = received_file_handle_changed.clone();
        move |window, cx| {
            let mut editor = Editor::for_buffer(buffer, Some(project), window, cx);
            editor.set_should_serialize(true, cx);
            let entity = cx.entity();
            cx.subscribe_in(&entity, window, move |_, _, event: &EditorEvent, _, _| {
                if matches!(event, EditorEvent::FileHandleChanged) {
                    *received_file_handle_changed.borrow_mut() = true;
                }
            })
            .detach();
            editor
        }
    });

    cx.run_until_parked();

    let (entry_id, worktree_id) = project.update(cx, |project, cx| {
        let worktree = project.worktrees(cx).next().unwrap();
        let worktree = worktree.read(cx);
        let entry = worktree.entry_for_path(rel_path("file.rs")).unwrap();
        (entry.id, worktree.id())
    });

    project
        .update(cx, |project, cx| {
            project.rename_entry(entry_id, (worktree_id, rel_path("renamed.rs")).into(), cx)
        })
        .await
        .unwrap();

    cx.run_until_parked();

    assert!(
        *received_file_handle_changed.borrow(),
        "EditorEvent::FileHandleChanged must be emitted when the open file is renamed"
    );

    editor.update(cx, |editor, cx| {
        let buffer = editor.buffer().read(cx).as_singleton().unwrap();
        let path = buffer.read(cx).file().unwrap().path();
        assert!(
            path.as_std_path().ends_with("renamed.rs"),
            "buffer path must reflect the renamed file, got {path:?}"
        );
    });
}

// Regression test for https://github.com/zed-industries/zed/issues/35947
// Verifies that deserializing a non-worktree editor does not add the item
// to any pane as a side effect.
#[gpui::test]
async fn test_deserialize_non_worktree_file_does_not_add_to_pane(cx: &mut gpui::TestAppContext) {
    init_test(cx, |_| {});

    let fs = FakeFs::new(cx.executor());
    fs.insert_tree(path!("/outside"), json!({ "settings.json": "{}" }))
        .await;

    // Project with a different root — settings.json is NOT in any worktree
    let project = Project::test(fs.clone(), [], cx).await;
    let (multi_workspace, cx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
    let workspace = multi_workspace.read_with(cx, |mw, _| mw.workspace().clone());
    let db = cx.update(|_, cx| workspace::WorkspaceDb::global(cx));
    let editor_db = cx.update(|_, cx| EditorDb::global(cx));

    let workspace_id = db.next_id().await.unwrap();
    let item_id = 99999 as ItemId;

    let serialized_editor = SerializedEditor {
        native_file_path: Some(PathBuf::from(path!("/outside/settings.json"))),
        vfs_path: None,
        contents: None,
        language: None,
        mtime: None,
    };

    editor_db
        .save_serialized_editor(item_id, workspace_id, serialized_editor)
        .await
        .unwrap();

    // Count items in all panes before deserialization
    let pane_items_before = workspace.read_with(cx, |workspace, cx| {
        workspace
            .panes()
            .iter()
            .map(|pane| pane.read(cx).items_len())
            .sum::<usize>()
    });

    let deserialized =
        deserialize_editor(item_id, workspace_id, workspace.clone(), project, cx).await;

    cx.run_until_parked();

    // The editor should exist and have the file
    deserialized.update(cx, |editor, cx| {
        let buffer = editor.buffer().read(cx).as_singleton().unwrap().read(cx);
        assert!(buffer.file().is_some());
    });

    // No items should have been added to any pane as a side effect
    let pane_items_after = workspace.read_with(cx, |workspace, cx| {
        workspace
            .panes()
            .iter()
            .map(|pane| pane.read(cx).items_len())
            .sum::<usize>()
    });

    assert_eq!(
        pane_items_before, pane_items_after,
        "Editor::deserialize should not add items to panes as a side effect"
    );
}

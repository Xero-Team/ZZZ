use super::*;

fn lsp_range(start_line: u32, end_line: u32) -> lsp::Range {
    lsp::Range::new(
        lsp::Position::new(start_line, 0),
        lsp::Position::new(end_line, 0),
    )
}

#[gpui::test]
async fn test_fetch_inlay_hints_after_buffer_edit(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let settings_store = settings::SettingsStore::test(cx);
        cx.set_global(settings_store);
        release_channel::init(semver::Version::new(0, 0, 0), cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(
        util::path!("/the-root"),
        serde_json::json!({ "main.rs": "fn main() {}" }),
    )
    .await;
    let project = crate::Project::test(fs, [util::path!("/the-root").as_ref()], cx).await;
    let languages = project.read_with(cx, |project, _| project.languages().clone());
    languages.add(language::rust_lang());
    let mut fake_servers = languages.register_fake_lsp(
        "Rust",
        language::FakeLspAdapter {
            capabilities: lsp::ServerCapabilities {
                inlay_hint_provider: Some(lsp::OneOf::Left(true)),
                ..Default::default()
            },
            ..Default::default()
        },
    );
    let (buffer, _lsp_handle) = project
        .update(cx, |project, cx| {
            project.open_local_buffer_with_lsp(util::path!("/the-root/main.rs"), cx)
        })
        .await
        .expect("open buffer");
    let fake_server = fake_servers.next().await.expect("start language server");
    let server_id = fake_server.server.server_id();
    cx.run_until_parked();

    let (request_sender, request_receiver) = smol::channel::bounded(1);
    let (response_sender, response_receiver) = smol::channel::bounded(1);
    fake_server.set_request_handler::<lsp::request::InlayHintRequest, _, _>(move |_, _| {
        let request_sender = request_sender.clone();
        let response_receiver = response_receiver.clone();
        async move {
            request_sender.send(()).await?;
            response_receiver.recv().await?;
            Ok(Some(vec![lsp::InlayHint {
                position: lsp::Position::new(0, 1),
                label: lsp::InlayHintLabel::String("hint".to_string()),
                kind: Some(lsp::InlayHintKind::TYPE),
                text_edits: None,
                tooltip: None,
                padding_left: None,
                padding_right: None,
                data: None,
            }]))
        }
    });
    let lsp_store = project.read_with(cx, |project, _| project.lsp_store());
    let hints_task = lsp_store.update(cx, |lsp_store, cx| {
        let snapshot = buffer.read(cx).snapshot();
        lsp_store.fetch_inlay_hints(
            None,
            &buffer,
            snapshot.anchor_before(0)..snapshot.anchor_after(snapshot.len()),
            cx,
        )
    });
    request_receiver.recv().await.expect("receive request");
    buffer.update(cx, |buffer, cx| {
        buffer.edit([(0..0, "// edited\n")], None, cx);
    });
    response_sender.send(()).await.expect("release response");

    let hints_by_server = hints_task.await.expect("fetch hints");
    let hints = hints_by_server.get(&server_id).expect("server hints");
    assert_eq!(hints.len(), 1);
    buffer.read_with(cx, |buffer, _| {
        let hint = hints.first().expect("hint in inserted text");
        assert_eq!(hint.position.to_offset(buffer), 1);
    });
}

#[gpui::test]
async fn test_workspace_symbols_keep_single_file_worktree_symbols(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let settings_store = settings::SettingsStore::test(cx);
        cx.set_global(settings_store);
        release_channel::init(semver::Version::new(0, 0, 0), cx);
    });
    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree(
        util::path!("/the-root"),
        serde_json::json!({ "main.rs": "fn main() {}" }),
    )
    .await;
    let project = crate::Project::test(fs, [util::path!("/the-root").as_ref()], cx).await;
    let worktree_id = project.read_with(cx, |project, cx| {
        project.worktrees(cx).next().unwrap().read(cx).id()
    });

    // A single-file worktree has an empty project path, so the symbol has no
    // file name to detect a language from. It must still show up in the
    // results instead of being dropped.
    let symbol = CoreSymbol {
        language_server_name: LanguageServerName("Rust".into()),
        source_worktree_id: worktree_id,
        source_language_server_id: LanguageServerId::from_proto(1),
        path: SymbolLocation::InProject {
            project_path: ProjectPath {
                worktree_id,
                path: RelPath::empty_arc(),
            },
            vfs_path: vfs::VfsPath::new(
                vfs::MountId::new(1),
                vfs::ProviderPath::from_byte_components(
                    vfs::PathEncoding::UnixBytes,
                    std::iter::empty::<&[u8]>(),
                )
                .expect("valid provider path"),
            ),
        },
        name: "main".to_string(),
        kind: lsp::SymbolKind::FUNCTION,
        range: Range {
            start: Unclipped(PointUtf16 { row: 0, column: 0 }),
            end: Unclipped(PointUtf16 { row: 0, column: 2 }),
        },
        container_name: None,
    };

    let mut output = Vec::new();
    let languages = project.read_with(cx, |project, _| project.languages().clone());
    populate_labels_for_symbols(vec![symbol], &languages, None, &mut output).await;

    assert_eq!(output.len(), 1);
    assert_eq!(output[0].name, "main");
}

#[test]
fn range_formatting_conflicts_preserve_lsp_insert_boundaries() {
    assert!(lsp_ranges_conflict(&lsp_range(1, 3), &lsp_range(2, 4),));
    assert!(!lsp_ranges_conflict(&lsp_range(1, 2), &lsp_range(2, 3),));
    assert!(lsp_ranges_conflict(&lsp_range(2, 2), &lsp_range(2, 3),));
    assert!(lsp_ranges_conflict(&lsp_range(2, 2), &lsp_range(2, 2),));
}

#[test]
fn should_log_lsp_request_failure_suppresses_known_noise() {
    let content_modified = "Get diagnostics via rust-analyzer failed: content modified";
    let cancelled = "Get diagnostics via rust-analyzer failed: server cancelled the request";
    assert!(is_transient_lsp_request_failure(content_modified));
    assert!(is_transient_lsp_request_failure(cancelled));
    assert!(!should_log_lsp_request_failure(content_modified));
    assert!(!should_log_lsp_request_failure(cancelled));

    assert!(should_log_lsp_request_failure(
        "Get diagnostics via rust-analyzer failed: server shut down"
    ));
    assert!(should_log_lsp_request_failure(
        "Get diagnostics via rust-analyzer failed: Server reset the connection"
    ));
    assert!(should_log_lsp_request_failure("something else entirely"));
}

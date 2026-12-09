use std::sync::atomic::{AtomicUsize, Ordering};

use feature_flags::FeatureFlag as _;
use gpui::UpdateGlobal;

use super::*;
use crate::CURSOR_ID;
use crate::agent_profile::PARAMETERIZED_MODEL_PICKER_META_KEY;
use acp_thread::AgentSessionListRequest;

#[test]
fn cursor_client_capabilities_include_parameterized_model_picker_meta() {
    let capabilities = client_capabilities_for_agent(&AgentId::new(CURSOR_ID));
    let meta = capabilities
        .meta
        .expect("expected client capabilities meta");

    assert_eq!(
        meta.get(PARAMETERIZED_MODEL_PICKER_META_KEY),
        Some(&serde_json::json!(true))
    );
    assert_eq!(meta.get("terminal_output"), Some(&serde_json::json!(true)));
    assert_eq!(meta.get("terminal-auth"), Some(&serde_json::json!(true)));
}

#[test]
fn non_cursor_client_capabilities_do_not_include_parameterized_model_picker_meta() {
    let capabilities = client_capabilities_for_agent(&AgentId::new("codex-acp"));
    let meta = capabilities
        .meta
        .expect("expected client capabilities meta");

    assert!(!meta.contains_key(PARAMETERIZED_MODEL_PICKER_META_KEY));
}

#[test]
fn terminal_auth_task_builds_spawn_from_prebuilt_command() {
    let command = AgentServerCommand {
        path: "/path/to/agent".into(),
        args: vec!["--acp".into(), "--verbose".into(), "/auth".into()],
        env: Some(HashMap::from_iter([
            ("BASE".into(), "1".into()),
            ("SHARED".into(), "override".into()),
            ("EXTRA".into(), "2".into()),
        ])),
    };
    let method = acp::AuthMethodTerminal::new("login", "Login");

    let task = terminal_auth_task(&command, &AgentId::new("test-agent"), &method);

    assert_eq!(task.command.as_deref(), Some("/path/to/agent"));
    assert_eq!(task.args, vec!["--acp", "--verbose", "/auth"]);
    assert_eq!(
        task.env,
        HashMap::from_iter([
            ("BASE".into(), "1".into()),
            ("SHARED".into(), "override".into()),
            ("EXTRA".into(), "2".into()),
        ])
    );
    assert_eq!(task.label, "Login");
    assert_eq!(task.command_label, "Login");
}

#[test]
fn legacy_terminal_auth_task_parses_meta_and_retries_session() {
    let method_id = acp::AuthMethodId::new("legacy-login");
    let method = acp::AuthMethod::Agent(
        acp::AuthMethodAgent::new(method_id.clone(), "Login").meta(acp::Meta::from_iter([(
            "terminal-auth".to_string(),
            serde_json::json!({
                "label": "legacy /auth",
                "command": "legacy-agent",
                "args": ["auth", "--interactive"],
                "env": {
                    "AUTH_MODE": "interactive",
                },
            }),
        )])),
    );

    let task = meta_terminal_auth_task(&AgentId::new("test-agent"), &method_id, &method)
        .expect("expected legacy terminal auth task");

    assert_eq!(task.id.0, "external-agent-test-agent-legacy-login-login");
    assert_eq!(task.command.as_deref(), Some("legacy-agent"));
    assert_eq!(task.args, vec!["auth", "--interactive"]);
    assert_eq!(
        task.env,
        HashMap::from_iter([("AUTH_MODE".into(), "interactive".into())])
    );
    assert_eq!(task.label, "legacy /auth");
}

#[test]
fn legacy_terminal_auth_task_returns_none_for_invalid_meta() {
    let method_id = acp::AuthMethodId::new("legacy-login");
    let method = acp::AuthMethod::Agent(
        acp::AuthMethodAgent::new(method_id.clone(), "Login").meta(acp::Meta::from_iter([(
            "terminal-auth".to_string(),
            serde_json::json!({
                "label": "legacy /auth",
            }),
        )])),
    );

    assert!(meta_terminal_auth_task(&AgentId::new("test-agent"), &method_id, &method).is_none());
}

#[test]
fn first_class_terminal_auth_takes_precedence_over_legacy_meta() {
    let method_id = acp::AuthMethodId::new("login");
    let method = acp::AuthMethod::Terminal(
        acp::AuthMethodTerminal::new(method_id, "Login")
            .args(vec!["/auth".into()])
            .env(std::collections::HashMap::from_iter([(
                "AUTH_MODE".into(),
                "first-class".into(),
            )]))
            .meta(acp::Meta::from_iter([(
                "terminal-auth".to_string(),
                serde_json::json!({
                    "label": "legacy /auth",
                    "command": "legacy-agent",
                    "args": ["legacy-auth"],
                    "env": {
                        "AUTH_MODE": "legacy",
                    },
                }),
            )])),
    );

    let command = AgentServerCommand {
        path: "/path/to/agent".into(),
        args: vec!["--acp".into(), "/auth".into()],
        env: Some(HashMap::from_iter([
            ("BASE".into(), "1".into()),
            ("AUTH_MODE".into(), "first-class".into()),
        ])),
    };

    let task = match &method {
        acp::AuthMethod::Terminal(terminal) => {
            terminal_auth_task(&command, &AgentId::new("test-agent"), terminal)
        }
        _ => unreachable!(),
    };

    assert_eq!(task.command.as_deref(), Some("/path/to/agent"));
    assert_eq!(task.args, vec!["--acp", "/auth"]);
    assert_eq!(
        task.env,
        HashMap::from_iter([
            ("BASE".into(), "1".into()),
            ("AUTH_MODE".into(), "first-class".into()),
        ])
    );
    assert_eq!(task.label, "Login");
}

#[test]
fn trailing_stderr_only_uses_final_stderr_block() {
    let debug_log = AcpDebugLog::default();
    debug_log.record_line(AcpDebugMessageDirection::Stderr, "stale stderr");
    debug_log.record_line(
        AcpDebugMessageDirection::Incoming,
        r#"{"method":"initialized"}"#,
    );

    assert_eq!(debug_log.trailing_stderr(), None);

    debug_log.record_line(AcpDebugMessageDirection::Stderr, "recent stderr");
    assert_eq!(
        debug_log.trailing_stderr().as_deref(),
        Some("recent stderr")
    );
}

#[test]
fn auth_status_debug_messages_preserve_the_wire_payload() {
    use AcpDebugMessageDirection::{Incoming, Outgoing};
    use serde_json::json;

    let snapshot = json!({
        "state": "authenticated",
        "accounts": [{"label": "Work", "email": "user@example.test", "active": true}],
        "_meta": {"source": "test"}
    });
    let legacy = json!({"authStatus": {"kind": "account", "label": "Work"}});
    let log = AcpDebugLog::default();
    let (_, live) = log.subscribe();
    log.record_line(
        Outgoing,
        r#"{"jsonrpc":"2.0","id":1,"method":"auth/status","params":{}}"#,
    );
    for message in [
        json!({"jsonrpc":"2.0", "id":1, "result":snapshot}),
        json!({"jsonrpc":"2.0", "method":"auth/status_update", "params":snapshot}),
        json!({"jsonrpc":"2.0", "method":"_auth/status_update", "params":legacy}),
    ] {
        log.record_line(Incoming, &message.to_string());
    }
    for messages in [
        log.subscribe().0,
        std::iter::from_fn(|| live.try_recv().ok()).collect(),
    ] {
        let payloads = messages
            .iter()
            .filter_map(|entry| match &entry.message {
                AcpDebugMessageContent::Response {
                    result: Ok(value), ..
                } => value.as_ref(),
                AcpDebugMessageContent::Notification { params, .. } => params.as_ref(),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(payloads, [&snapshot, &snapshot, &legacy]);
    }
}

#[test]
fn session_directories_use_ordered_paths_when_supported() {
    let work_dirs = PathList::new(&[
        std::path::PathBuf::from("/workspace-b"),
        std::path::PathBuf::from("/workspace-a"),
        std::path::PathBuf::from("/workspace-c"),
    ]);

    let directories =
        session_directories_from_work_dirs(&work_dirs, true).expect("work dirs should convert");

    assert_eq!(
        directories,
        SessionDirectories {
            cwd: std::path::PathBuf::from("/workspace-b"),
            additional_directories: vec![
                std::path::PathBuf::from("/workspace-a"),
                std::path::PathBuf::from("/workspace-c")
            ],
        }
    );

    let session_id = acp::SessionId::new("session-1");
    let new_session_request = directories
        .clone()
        .into_new_session_request(Vec::new(), None);
    let load_session_request =
        directories
            .clone()
            .into_load_session_request(session_id.clone(), Vec::new(), None);
    let resume_session_request =
        directories.into_resume_session_request(session_id, Vec::new(), None);

    assert_eq!(
        new_session_request.cwd,
        std::path::PathBuf::from("/workspace-b")
    );
    assert_eq!(
        new_session_request.additional_directories,
        vec![
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c")
        ]
    );
    assert_eq!(
        load_session_request.additional_directories,
        new_session_request.additional_directories
    );
    assert_eq!(
        resume_session_request.additional_directories,
        new_session_request.additional_directories
    );
}

#[test]
fn session_requests_carry_an_append_system_prompt() {
    let directories = SessionDirectories {
        cwd: std::path::PathBuf::from("/workspace"),
        additional_directories: Vec::new(),
    };
    let prompt = acp::SystemPrompt::new(vec![acp::ContentBlock::Text(acp::TextContent::new(
        "Prefer tabs.",
    ))]);

    let request = directories
        .clone()
        .into_new_session_request(Vec::new(), Some(prompt));
    let prompt_wire = serde_json::to_value(request.system_prompt.expect("prompt is set"))
        .expect("system prompt serializes");
    assert_eq!(prompt_wire["mode"], serde_json::json!("append"));
    assert_eq!(
        prompt_wire["content"][0]["text"],
        serde_json::json!("Prefer tabs.")
    );

    let request = directories.into_new_session_request(Vec::new(), None);
    assert!(request.system_prompt.is_none());
}

#[test]
fn session_directories_drop_additional_paths_when_unsupported() {
    let work_dirs = PathList::new(&[
        std::path::PathBuf::from("/workspace-b"),
        std::path::PathBuf::from("/workspace-a"),
    ]);

    let directories =
        session_directories_from_work_dirs(&work_dirs, false).expect("work dirs should convert");

    assert_eq!(
        directories,
        SessionDirectories {
            cwd: std::path::PathBuf::from("/workspace-b"),
            additional_directories: Vec::new(),
        }
    );
}

#[test]
fn session_info_work_dirs_preserve_cwd_then_additional_directories() {
    let work_dirs = work_dirs_from_session_info(
        std::path::PathBuf::from("/workspace-b"),
        vec![
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c"),
        ],
    );

    assert_eq!(
        work_dirs.ordered_paths().cloned().collect::<Vec<_>>(),
        vec![
            std::path::PathBuf::from("/workspace-b"),
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c"),
        ]
    );
}

#[test]
fn session_info_work_dirs_deduplicate_cwd_and_additional_directories() {
    let work_dirs = work_dirs_from_session_info(
        std::path::PathBuf::from("/workspace-b"),
        vec![
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-b"),
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c"),
        ],
    );

    assert_eq!(
        work_dirs.ordered_paths().cloned().collect::<Vec<_>>(),
        vec![
            std::path::PathBuf::from("/workspace-b"),
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c"),
        ]
    );
}

#[gpui::test]
async fn session_list_includes_additional_directories_in_work_dirs(cx: &mut gpui::TestAppContext) {
    let connection = connect_session_list_test_agent(
        vec![
            acp::SessionInfo::new("session-1", "/workspace-b").additional_directories(vec![
                std::path::PathBuf::from("/workspace-a"),
                std::path::PathBuf::from("/workspace-b"),
                std::path::PathBuf::from("/workspace-a"),
                std::path::PathBuf::from("/workspace-c"),
            ]),
        ],
        cx,
    )
    .await;
    let session_list = AcpSessionList::new(connection, SessionListSupport::default());

    let response = cx
        .update(|cx| session_list.list_sessions(AgentSessionListRequest::default(), cx))
        .await
        .expect("session list should load");
    let session = response
        .sessions
        .first()
        .expect("session list should include the returned session");
    let work_dirs = session
        .work_dirs
        .as_ref()
        .expect("session should include work dirs");

    assert_eq!(
        work_dirs.ordered_paths().cloned().collect::<Vec<_>>(),
        vec![
            std::path::PathBuf::from("/workspace-b"),
            std::path::PathBuf::from("/workspace-a"),
            std::path::PathBuf::from("/workspace-c"),
        ]
    );
}

fn set_acp_beta_override(cx: &mut App, value: &str) {
    let store = settings::SettingsStore::test(cx);
    cx.set_global(store);
    settings::SettingsStore::update_global(cx, |store, _| {
        store.register_setting::<feature_flags::FeatureFlagsSettings>();
    });
    feature_flags::FeatureFlagStore::init(cx);

    let value = value.to_string();
    settings::SettingsStore::update_global(cx, |store, cx| {
        store.update_user_settings(cx, |content| {
            content
                .feature_flags
                .get_or_insert_default()
                .insert(AcpBetaFeatureFlag::NAME.to_string(), value);
        });
    });
}

async fn connect_session_list_test_agent(
    sessions: Vec<acp::SessionInfo>,
    cx: &mut gpui::TestAppContext,
) -> ConnectionTo<Agent> {
    let (client_transport, agent_transport) = agent_client_protocol::Channel::duplex();
    let sessions = Arc::new(sessions);

    cx.background_spawn(
        Agent
            .v1()
            .name("list-test-agent")
            .on_receive_request(
                {
                    let sessions = sessions.clone();
                    async move |_request: acp::ListSessionsRequest, responder, _cx| {
                        responder.respond(acp::ListSessionsResponse::new((*sessions).clone()))
                    }
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(agent_transport),
    )
    .detach();

    let (connection_tx, connection_rx) = futures::channel::oneshot::channel();
    cx.background_spawn(Client.v1().name("list-test-client").connect_with(
        client_transport,
        move |connection: ConnectionTo<Agent>| async move {
            connection_tx.send(connection).ok();
            futures::future::pending::<Result<(), AcpError>>().await
        },
    ))
    .detach();

    connection_rx
        .await
        .expect("failed to receive ACP connection")
}

#[gpui::test]
async fn additional_directories_support_respects_agent_capability(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        let store = settings::SettingsStore::test(cx);
        cx.set_global(store);
    });

    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree("/", serde_json::json!({ "a": {}, "b": {} }))
        .await;
    let project = project::Project::test(fs, [std::path::Path::new("/a")], cx).await;
    let mut harness = test_support::connect_fake_acp_connection(project, cx).await;

    let work_dirs = PathList::new(&[
        std::path::PathBuf::from("/workspace-b"),
        std::path::PathBuf::from("/workspace-a"),
    ]);

    let missing_capability = harness
        .connection
        .session_directories_from_work_dirs(&work_dirs)
        .expect("work dirs should convert");
    assert!(missing_capability.additional_directories.is_empty());

    Rc::get_mut(&mut harness.connection)
        .expect("test harness should own the only ACP connection handle")
        .set_agent_capabilities_for_test(
            acp::AgentCapabilities::new().session_capabilities(
                acp::SessionCapabilities::new()
                    .additional_directories(acp::SessionAdditionalDirectoriesCapabilities::new()),
            ),
        );

    let supported = harness
        .connection
        .session_directories_from_work_dirs(&work_dirs)
        .expect("work dirs should convert");
    assert_eq!(
        supported,
        SessionDirectories {
            cwd: std::path::PathBuf::from("/workspace-b"),
            additional_directories: vec![std::path::PathBuf::from("/workspace-a")],
        }
    );
}
#[gpui::test]
async fn session_delete_support_requires_agent_capability(cx: &mut gpui::TestAppContext) {
    let deleted_sessions = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_delete_test_agent(deleted_sessions, cx).await;
    let session_list = AcpSessionList::new(
        connection.clone(),
        SessionListSupport {
            delete: true,
            ..Default::default()
        },
    );
    let missing_capability = AcpSessionList::new(connection, SessionListSupport::default());

    assert!(cx.update(|_| session_list.supports_delete()));
    assert!(!cx.update(|_| missing_capability.supports_delete()));
}

async fn connect_session_delete_test_agent(
    deleted_sessions: Arc<std::sync::Mutex<Vec<acp::SessionId>>>,
    cx: &mut gpui::TestAppContext,
) -> ConnectionTo<Agent> {
    let (client_transport, agent_transport) = agent_client_protocol::Channel::duplex();

    cx.background_spawn(
        Agent
            .v1()
            .name("delete-test-agent")
            .on_receive_request(
                {
                    let deleted_sessions = deleted_sessions.clone();
                    async move |request: acp::DeleteSessionRequest, responder, _cx| {
                        deleted_sessions
                            .lock()
                            .expect("deleted sessions lock should not be poisoned")
                            .push(request.session_id);
                        responder.respond(acp::DeleteSessionResponse::default())
                    }
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(agent_transport),
    )
    .detach();

    let (connection_tx, connection_rx) = futures::channel::oneshot::channel();
    cx.background_spawn(Client.v1().name("delete-test-client").connect_with(
        client_transport,
        move |connection: ConnectionTo<Agent>| async move {
            connection_tx.send(connection).ok();
            futures::future::pending::<Result<(), AcpError>>().await
        },
    ))
    .detach();

    connection_rx
        .await
        .expect("failed to receive ACP connection")
}

#[gpui::test]
async fn session_list_delete_sends_session_delete_when_supported(cx: &mut gpui::TestAppContext) {
    let deleted_sessions = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_delete_test_agent(deleted_sessions.clone(), cx).await;
    let session_list = AcpSessionList::new(
        connection,
        SessionListSupport {
            delete: true,
            ..Default::default()
        },
    );
    let session_id = acp::SessionId::new("session-to-delete");

    cx.update(|cx| session_list.delete_session(&session_id, cx))
        .await
        .expect("delete_session failed");

    assert_eq!(
        *deleted_sessions
            .lock()
            .expect("deleted sessions lock should not be poisoned"),
        vec![session_id]
    );
}

#[gpui::test]
async fn session_list_delete_does_not_send_when_unsupported(cx: &mut gpui::TestAppContext) {
    let deleted_sessions = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_delete_test_agent(deleted_sessions.clone(), cx).await;
    let session_list = AcpSessionList::new(connection, SessionListSupport::default());
    let session_id = acp::SessionId::new("session-to-delete");

    let error = cx
        .update(|cx| session_list.delete_session(&session_id, cx))
        .await
        .expect_err("delete_session should fail when unsupported");

    assert!(
        error.to_string().contains("delete_session not supported"),
        "unexpected error: {error}"
    );
    assert!(
        deleted_sessions
            .lock()
            .expect("deleted sessions lock should not be poisoned")
            .is_empty()
    );
}

#[gpui::test]
async fn session_archive_support_requires_agent_capability(cx: &mut gpui::TestAppContext) {
    let archives = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_archive_test_agent(archives, cx).await;
    let session_list = AcpSessionList::new(
        connection.clone(),
        SessionListSupport {
            archive: true,
            ..Default::default()
        },
    );
    let missing_capability = AcpSessionList::new(connection, SessionListSupport::default());

    assert!(cx.update(|_| session_list.supports_archive()));
    assert!(!cx.update(|_| missing_capability.supports_archive()));
}

#[gpui::test]
async fn session_list_archive_sends_archive_and_unarchive_when_supported(
    cx: &mut gpui::TestAppContext,
) {
    let archives = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_archive_test_agent(archives.clone(), cx).await;
    let session_list = AcpSessionList::new(
        connection,
        SessionListSupport {
            archive: true,
            ..Default::default()
        },
    );
    let session_id = acp::SessionId::new("session-to-archive");

    cx.update(|cx| session_list.archive_session(&session_id, cx))
        .await
        .expect("archive_session failed");
    cx.update(|cx| session_list.unarchive_session(&session_id, cx))
        .await
        .expect("unarchive_session failed");

    assert_eq!(
        *archives
            .lock()
            .expect("archive requests lock should not be poisoned"),
        vec![(true, session_id.clone()), (false, session_id)]
    );
}

#[gpui::test]
async fn session_list_archive_does_not_send_when_unsupported(cx: &mut gpui::TestAppContext) {
    let archives = Arc::new(std::sync::Mutex::new(Vec::new()));
    let connection = connect_session_archive_test_agent(archives.clone(), cx).await;
    let session_list = AcpSessionList::new(connection, SessionListSupport::default());
    let session_id = acp::SessionId::new("session-to-archive");

    let error = cx
        .update(|cx| session_list.archive_session(&session_id, cx))
        .await
        .expect_err("archive_session should fail when unsupported");

    assert!(
        error.to_string().contains("archive_session not supported"),
        "unexpected error: {error}"
    );
    assert!(
        archives
            .lock()
            .expect("archive requests lock should not be poisoned")
            .is_empty()
    );
}

type ArchiveRequests = Arc<std::sync::Mutex<Vec<(bool, acp::SessionId)>>>;

async fn connect_session_archive_test_agent(
    archives: ArchiveRequests,
    cx: &mut gpui::TestAppContext,
) -> ConnectionTo<Agent> {
    let (client_transport, agent_transport) = agent_client_protocol::Channel::duplex();

    cx.background_spawn(
        Agent
            .v1()
            .name("archive-test-agent")
            .on_receive_request(
                {
                    let archives = archives.clone();
                    async move |request: acp::ArchiveSessionRequest, responder, _cx| {
                        archives
                            .lock()
                            .expect("archive requests lock should not be poisoned")
                            .push((true, request.session_id));
                        responder.respond(acp::ArchiveSessionResponse::default())
                    }
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                {
                    let archives = archives.clone();
                    async move |request: acp::UnarchiveSessionRequest, responder, _cx| {
                        archives
                            .lock()
                            .expect("archive requests lock should not be poisoned")
                            .push((false, request.session_id));
                        responder.respond(acp::UnarchiveSessionResponse::default())
                    }
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_to(agent_transport),
    )
    .detach();

    let (connection_tx, connection_rx) = futures::channel::oneshot::channel();
    cx.background_spawn(Client.v1().name("archive-test-client").connect_with(
        client_transport,
        move |connection: ConnectionTo<Agent>| async move {
            connection_tx.send(connection).ok();
            futures::future::pending::<Result<(), AcpError>>().await
        },
    ))
    .detach();

    connection_rx
        .await
        .expect("failed to receive ACP connection")
}

#[gpui::test]
async fn logout_support_requires_agent_capability(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| set_acp_beta_override(cx, "off"));
    assert!(!cx.update(|cx| cx.has_flag::<AcpBetaFeatureFlag>()));

    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree("/", serde_json::json!({ "a": {} })).await;
    let project = project::Project::test(fs, [std::path::Path::new("/a")], cx).await;
    let mut harness = test_support::connect_fake_acp_connection(project, cx).await;

    assert!(!harness.connection.supports_logout());
    let unsupported_logout = cx.update(|cx| harness.connection.logout(cx));
    let error = unsupported_logout
        .await
        .expect_err("logout should be rejected when the agent does not advertise support");
    assert_eq!(error.to_string(), "Logout is not supported by this agent.");
    assert_eq!(harness.logout_count.load(Ordering::SeqCst), 0);

    Rc::get_mut(&mut harness.connection)
        .expect("test harness should own the only ACP connection handle")
        .set_agent_capabilities_for_test(
            acp::AgentCapabilities::new()
                .auth(acp::AgentAuthCapabilities::new().logout(acp::LogoutCapabilities::new())),
        );

    assert!(harness.connection.supports_logout());
    cx.update(|cx| harness.connection.logout(cx))
        .await
        .expect("logout should be sent when the agent advertises support");
    assert_eq!(harness.logout_count.load(Ordering::SeqCst), 1);
}
#[cfg(not(windows))]
#[gpui::test]
async fn startup_returns_error_when_agent_exits_before_initialization(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(|cx| {
        let store = settings::SettingsStore::test(cx);
        cx.set_global(store);
    });
    cx.executor().allow_parking();

    let temp_dir = tempfile::tempdir().unwrap();
    let project = project::Project::example([temp_dir.path()], &mut cx.to_async()).await;
    let agent_server_store =
        project.read_with(cx, |project, _| project.agent_server_store().downgrade());
    let command = AgentServerCommand {
        path: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r#"printf '%s\n' 'npm error code ETARGET' 'npm error notarget No matching version found for @agentclientprotocol/claude-agent-acp@0.32.0 with a date before 4/28/2026, 12:11:38 PM.' >&2; exit 1"#.into(),
        ],
        env: None,
    };

    let mut async_cx = cx.to_async();
    let startup = AcpConnection::stdio(
        AgentId::new("test-agent"),
        project,
        command,
        agent_server_store,
        None,
        HashMap::default(),
        &mut async_cx,
    )
    .fuse();
    let timeout = cx
        .background_executor
        .timer(std::time::Duration::from_secs(5))
        .fuse();
    futures::pin_mut!(startup, timeout);

    let result = futures::select! {
        result = startup => result,
        _ = timeout => panic!("timed out waiting for failed ACP startup"),
    };

    let Err(error) = result else {
        panic!("expected ACP startup to fail");
    };
    let load_error = error
        .downcast::<LoadError>()
        .expect("startup failure should preserve the typed load error");
    match load_error {
        LoadError::Exited { status, stderr } => {
            assert!(!status.success(), "expected non-zero exit status");
            assert_eq!(
                stderr.as_deref(),
                Some(
                    "npm error code ETARGET\nnpm error notarget No matching version found for @agentclientprotocol/claude-agent-acp@0.32.0 with a date before 4/28/2026, 12:11:38 PM."
                ),
                "startup failure should retain the agent's final stderr"
            );
        }
        error => panic!("expected exited load error, got: {error:?}"),
    }
}

async fn connect_fake_agent(
    cx: &mut gpui::TestAppContext,
) -> (
    Rc<AcpConnection>,
    Entity<project::Project>,
    Arc<AtomicUsize>,
    Arc<AtomicUsize>,
    Arc<std::sync::Mutex<Vec<acp::SessionUpdate>>>,
    Arc<std::sync::Mutex<Option<async_channel::Receiver<()>>>>,
    Task<anyhow::Result<()>>,
) {
    cx.update(|cx| {
        let store = settings::SettingsStore::test(cx);
        cx.set_global(store);
    });

    let fs = fs::FakeFs::new(cx.executor());
    fs.insert_tree("/", serde_json::json!({ "a": {} })).await;
    let project = project::Project::test(fs, [std::path::Path::new("/a")], cx).await;

    let load_count = Arc::new(AtomicUsize::new(0));
    let close_count = Arc::new(AtomicUsize::new(0));
    let load_session_updates: Arc<std::sync::Mutex<Vec<acp::SessionUpdate>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let load_session_gate: Arc<std::sync::Mutex<Option<async_channel::Receiver<()>>>> =
        Arc::new(std::sync::Mutex::new(None));

    let (client_transport, agent_transport) = agent_client_protocol::Channel::duplex();

    let sessions: Rc<RefCell<HashMap<acp::SessionId, AcpSession>>> =
        Rc::new(RefCell::new(HashMap::default()));
    let pending_sessions: Rc<RefCell<HashMap<acp::SessionId, PendingAcpSession>>> =
        Rc::new(RefCell::new(HashMap::default()));
    let client_session_list: Rc<RefCell<Option<Rc<AcpSessionList>>>> = Rc::new(RefCell::new(None));

    // Build the fake agent side. It handles the requests issued by
    // `AcpConnection` during the test and tracks load/close counts.
    let agent_future = Agent
        .v1()
        .name("fake-agent")
        .on_receive_request(
            async move |req: acp::InitializeRequest, responder, _cx| {
                responder.respond(
                    acp::InitializeResponse::new(req.protocol_version).agent_capabilities(
                        acp::AgentCapabilities::default()
                            .load_session(true)
                            .session_capabilities(
                                acp::SessionCapabilities::default()
                                    .close(acp::SessionCloseCapabilities::new()),
                            ),
                    ),
                )
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_req: acp::AuthenticateRequest, responder, _cx| {
                responder.respond(Default::default())
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_req: acp::NewSessionRequest, responder, _cx| {
                responder.respond(acp::NewSessionResponse::new(acp::SessionId::new("unused")))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            async move |_req: acp::PromptRequest, responder, _cx| {
                responder.respond(acp::PromptResponse::new(acp::StopReason::EndTurn))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            {
                let load_count = load_count.clone();
                let load_session_updates = load_session_updates.clone();
                let load_session_gate = load_session_gate.clone();
                async move |req: acp::LoadSessionRequest, responder, cx| {
                    load_count.fetch_add(1, Ordering::SeqCst);

                    // Simulate spec-compliant history replay: send
                    // notifications to the client before responding to the
                    // load request.
                    let updates = std::mem::take(
                        &mut *load_session_updates
                            .lock()
                            .expect("load_session_updates mutex poisoned"),
                    );
                    for update in updates {
                        cx.send_notification(acp::SessionNotification::new(
                            req.session_id.clone(),
                            update,
                        ))?;
                    }

                    // If a gate was installed, park on it before responding
                    // so tests can interleave other work (e.g.
                    // `close_session`) with an in-flight load.
                    let gate = load_session_gate
                        .lock()
                        .expect("load_session_gate mutex poisoned")
                        .take();
                    if let Some(gate) = gate {
                        gate.recv().await.ok();
                    }

                    responder.respond(acp::LoadSessionResponse::new())
                }
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_request(
            {
                let close_count = close_count.clone();
                async move |_req: acp::CloseSessionRequest, responder, _cx| {
                    close_count.fetch_add(1, Ordering::SeqCst);
                    responder.respond(acp::CloseSessionResponse::new())
                }
            },
            agent_client_protocol::on_receive_request!(),
        )
        .on_receive_notification(
            async move |_notif: acp::CancelNotification, _cx| Ok(()),
            agent_client_protocol::on_receive_notification!(),
        )
        .connect_to(agent_transport);

    let agent_io_task = cx.background_spawn(agent_future);

    // Wire the production handler set into the fake client so inbound
    // requests/notifications from the fake agent reach the same
    // dispatcher that the real `stdio` path uses.
    let (dispatch_tx, dispatch_rx) = mpsc::unbounded::<ForegroundWork>();

    let (connection_tx, connection_rx) = futures::channel::oneshot::channel();
    let client_future = connect_client_future(
        "zzz-test",
        client_transport,
        dispatch_tx.clone(),
        connection_tx,
    );
    let client_io_task = cx.background_executor.spawn_dedicated(async move {
        client_future.await.ok();
    });

    let client_conn: ConnectionTo<Agent> = connection_rx
        .await
        .expect("failed to receive ACP connection handle");

    let response = into_foreground_future(
        client_conn.send_request(acp::InitializeRequest::new(ProtocolVersion::V1)),
    )
    .await
    .expect("failed to initialize ACP connection");

    let agent_capabilities = response.agent_capabilities;

    let request_elicitations = cx.new(|_| ElicitationStore::default());
    let dispatch_context = ClientContext {
        auth_status: Default::default(),
        sessions: sessions.clone(),
        pending_sessions: pending_sessions.clone(),
        session_list: client_session_list.clone(),
        request_elicitations: request_elicitations.clone(),
    };
    // `TestAppContext::spawn` hands out an `AsyncApp` by value, whereas the
    // production path uses `Context::spawn` which hands out `&mut AsyncApp`.
    // Bind the value-form to a local and take `&mut` of it to reuse the
    // same dispatch loop shape.
    let dispatch_task = cx.spawn({
        let mut dispatch_rx = dispatch_rx;
        move |cx| async move {
            let mut cx = cx;
            while let Some(work) = dispatch_rx.next().await {
                work.run(&mut cx, &dispatch_context);
            }
        }
    });

    let agent_server_store =
        project.read_with(cx, |project, _| project.agent_server_store().downgrade());

    let connection = cx.update(|cx| {
        AcpConnection::new_for_test(
            client_conn,
            sessions,
            pending_sessions,
            agent_capabilities,
            request_elicitations,
            agent_server_store,
            client_io_task,
            dispatch_task,
            cx,
        )
    });

    let keep_agent_alive = cx.background_spawn(async move {
        agent_io_task.await.ok();
        anyhow::Ok(())
    });

    (
        Rc::new(connection),
        project,
        load_count,
        close_count,
        load_session_updates,
        load_session_gate,
        keep_agent_alive,
    )
}

#[gpui::test]
async fn test_loaded_sessions_keep_state_until_last_close(cx: &mut gpui::TestAppContext) {
    let (
        connection,
        project,
        load_count,
        close_count,
        _load_session_updates,
        _load_session_gate,
        _keep_agent_alive,
    ) = connect_fake_agent(cx).await;

    let session_id = acp::SessionId::new("session-1");
    let work_dirs = util::path_list::PathList::new(&[std::path::Path::new("/a")]);

    // Load the same session twice concurrently — the second call should join
    // the pending task rather than issuing a second ACP load_session RPC.
    let first_load = cx.update(|cx| {
        connection.clone().load_session(
            session_id.clone(),
            project.clone(),
            work_dirs.clone(),
            None,
            cx,
        )
    });
    let second_load = cx.update(|cx| {
        connection.clone().load_session(
            session_id.clone(),
            project.clone(),
            work_dirs.clone(),
            None,
            cx,
        )
    });

    let first_thread = first_load.await.expect("first load failed");
    let second_thread = second_load.await.expect("second load failed");
    cx.run_until_parked();

    assert_eq!(
        first_thread.entity_id(),
        second_thread.entity_id(),
        "concurrent loads for the same session should share one AcpThread"
    );
    assert_eq!(
        load_count.load(Ordering::SeqCst),
        1,
        "underlying ACP load_session should be called exactly once for concurrent loads"
    );

    // The session has ref_count 2. The first close should not send the ACP
    // close_session RPC — the session is still referenced.
    cx.update(|cx| connection.clone().close_session(&session_id, cx))
        .await
        .expect("first close failed");

    assert_eq!(
        close_count.load(Ordering::SeqCst),
        0,
        "ACP close_session should not be sent while ref_count > 0"
    );
    assert!(
        connection.sessions.borrow().contains_key(&session_id),
        "session should still be tracked after first close"
    );

    // The second close drops ref_count to 0 — now the ACP RPC must be sent.
    cx.update(|cx| connection.clone().close_session(&session_id, cx))
        .await
        .expect("second close failed");
    cx.run_until_parked();

    assert_eq!(
        close_count.load(Ordering::SeqCst),
        1,
        "ACP close_session should be sent exactly once when ref_count reaches 0"
    );
    assert!(
        !connection.sessions.borrow().contains_key(&session_id),
        "session should be removed after final close"
    );
}

// Regression test: per the ACP spec, an agent replays the entire conversation
// history as `session/update` notifications *before* responding to the
// `session/load` request. These notifications must be applied to the
// reconstructed thread, not dropped because the session hasn't been
// registered yet.
#[gpui::test]
async fn test_load_session_replays_notifications_sent_before_response(
    cx: &mut gpui::TestAppContext,
) {
    let (
        connection,
        project,
        _load_count,
        _close_count,
        load_session_updates,
        _load_session_gate,
        _keep_agent_alive,
    ) = connect_fake_agent(cx).await;

    // Queue up some history updates that the fake agent will stream to
    // the client during the `load_session` call, before responding.
    *load_session_updates
        .lock()
        .expect("load_session_updates mutex poisoned") = vec![
        acp::SessionUpdate::UserMessageChunk(acp::ContentChunk::new(acp::ContentBlock::Text(
            acp::TextContent::new(String::from("hello agent")),
        ))),
        acp::SessionUpdate::AgentMessageChunk(acp::ContentChunk::new(acp::ContentBlock::Text(
            acp::TextContent::new(String::from("hi user")),
        ))),
    ];

    let session_id = acp::SessionId::new("session-replay");
    let work_dirs = util::path_list::PathList::new(&[std::path::Path::new("/a")]);

    let thread = cx
        .update(|cx| {
            connection.clone().load_session(
                session_id.clone(),
                project.clone(),
                work_dirs,
                None,
                cx,
            )
        })
        .await
        .expect("load_session failed");
    cx.run_until_parked();

    let entries = thread.read_with(cx, |thread, _| {
        thread
            .entries()
            .iter()
            .map(|entry| match entry {
                acp_thread::AgentThreadEntry::UserMessage(_) => "user",
                acp_thread::AgentThreadEntry::AssistantMessage(_) => "assistant",
                acp_thread::AgentThreadEntry::ToolCall(_) => "tool_call",
                acp_thread::AgentThreadEntry::CompletedPlan(_) => "plan",
                acp_thread::AgentThreadEntry::Elicitation(_) => "elicitation",
            })
            .collect::<Vec<_>>()
    });

    assert_eq!(
        entries,
        vec!["user", "assistant"],
        "replayed notifications should be applied to the thread"
    );
}

// Regression test: if `close_session` is issued while a `load_session`
// RPC is still in flight, the close must take effect cleanly — the load
// must fail with a recognizable error (not return an orphaned thread),
// no entry must remain in `sessions` or `pending_sessions`, and the ACP
// `close_session` RPC must be dispatched.
#[gpui::test]
async fn test_close_session_during_in_flight_load(cx: &mut gpui::TestAppContext) {
    let (
        connection,
        project,
        load_count,
        close_count,
        _load_session_updates,
        load_session_gate,
        _keep_agent_alive,
    ) = connect_fake_agent(cx).await;

    // Install a gate so the fake agent's `load_session` handler parks
    // before sending its response. We'll close the session while the
    // load is parked.
    let (gate_tx, gate_rx) = async_channel::bounded::<()>(1);
    *load_session_gate
        .lock()
        .expect("load_session_gate mutex poisoned") = Some(gate_rx);

    let session_id = acp::SessionId::new("session-close-during-load");
    let work_dirs = util::path_list::PathList::new(&[std::path::Path::new("/a")]);

    let load_task = cx.update(|cx| {
        connection
            .clone()
            .load_session(session_id.clone(), project.clone(), work_dirs, None, cx)
    });

    // Let the load RPC reach the agent and park on the gate.
    cx.run_until_parked();
    assert_eq!(
        load_count.load(Ordering::SeqCst),
        1,
        "load_session RPC should have been dispatched"
    );
    assert!(
        connection
            .pending_sessions
            .borrow()
            .contains_key(&session_id),
        "pending_sessions entry should exist while load is in flight"
    );
    assert!(
        connection.sessions.borrow().contains_key(&session_id),
        "sessions entry should be pre-registered to receive replay notifications"
    );

    // Close the session while the load is still parked. This should take
    // the pending path and dispatch the ACP close RPC.
    let close_task = cx.update(|cx| connection.clone().close_session(&session_id, cx));

    // Release the gate so the load RPC can finally respond.
    gate_tx.send(()).await.expect("gate send failed");
    drop(gate_tx);

    let load_result = load_task.await;
    close_task.await.expect("close failed");
    cx.run_until_parked();

    let err = load_result.expect_err("load should fail after close-during-load");
    assert!(
        err.to_string()
            .contains("session was closed before load completed"),
        "expected close-during-load error, got: {err}"
    );

    assert_eq!(
        close_count.load(Ordering::SeqCst),
        1,
        "ACP close_session should be sent exactly once"
    );
    assert!(
        !connection.sessions.borrow().contains_key(&session_id),
        "sessions entry should be removed after close-during-load"
    );
    assert!(
        !connection
            .pending_sessions
            .borrow()
            .contains_key(&session_id),
        "pending_sessions entry should be removed after close-during-load"
    );
}

// Regression test: when two concurrent `load_session` calls share a pending
// task and one of them issues `close_session` before the load RPC
// resolves, the remaining load must still succeed and the session must
// stay live. If `close_session` incorrectly short-circuits via the
// `sessions` path (removing the entry while a load is still in flight),
// the pending task will fail and both concurrent loaders will lose
// their handle.
#[gpui::test]
async fn test_close_during_load_preserves_other_concurrent_loader(cx: &mut gpui::TestAppContext) {
    let (
        connection,
        project,
        load_count,
        close_count,
        _load_session_updates,
        load_session_gate,
        _keep_agent_alive,
    ) = connect_fake_agent(cx).await;

    let (gate_tx, gate_rx) = async_channel::bounded::<()>(1);
    *load_session_gate
        .lock()
        .expect("load_session_gate mutex poisoned") = Some(gate_rx);

    let session_id = acp::SessionId::new("session-concurrent-close");
    let work_dirs = util::path_list::PathList::new(&[std::path::Path::new("/a")]);

    // Kick off two concurrent loads; the second must join the first's pending
    // task rather than issuing a second RPC.
    let first_load = cx.update(|cx| {
        connection.clone().load_session(
            session_id.clone(),
            project.clone(),
            work_dirs.clone(),
            None,
            cx,
        )
    });
    let second_load = cx.update(|cx| {
        connection.clone().load_session(
            session_id.clone(),
            project.clone(),
            work_dirs.clone(),
            None,
            cx,
        )
    });

    cx.run_until_parked();
    assert_eq!(
        load_count.load(Ordering::SeqCst),
        1,
        "load_session RPC should only be dispatched once for concurrent loads"
    );

    // Close one of the two handles while the shared load is still parked.
    // Because a second loader still holds a pending ref, this should be a
    // no-op on the wire.
    cx.update(|cx| connection.clone().close_session(&session_id, cx))
        .await
        .expect("close during load failed");
    assert_eq!(
        close_count.load(Ordering::SeqCst),
        0,
        "close_session RPC must not be dispatched while another load handle remains"
    );

    // Release the gate so the load RPC can finally respond.
    gate_tx.send(()).await.expect("gate send failed");
    drop(gate_tx);

    let first_thread = first_load.await.expect("first load should still succeed");
    let second_thread = second_load.await.expect("second load should still succeed");
    cx.run_until_parked();

    assert_eq!(
        first_thread.entity_id(),
        second_thread.entity_id(),
        "concurrent loads should share one AcpThread"
    );
    assert!(
        connection.sessions.borrow().contains_key(&session_id),
        "session must remain tracked while a load handle is still outstanding"
    );
    assert!(
        !connection
            .pending_sessions
            .borrow()
            .contains_key(&session_id),
        "pending_sessions entry should be cleared once the load resolves"
    );

    // Final close drops ref_count to 0 and dispatches the ACP close RPC.
    cx.update(|cx| connection.clone().close_session(&session_id, cx))
        .await
        .expect("final close failed");
    cx.run_until_parked();
    assert_eq!(
        close_count.load(Ordering::SeqCst),
        1,
        "close_session RPC should fire exactly once when the last handle is released"
    );
    assert!(
        !connection.sessions.borrow().contains_key(&session_id),
        "session should be removed after final close"
    );
}

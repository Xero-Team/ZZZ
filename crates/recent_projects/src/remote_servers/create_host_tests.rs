//! Tests for creating a host entry from an SSH config.
//!
//! Filed out of [`super`] so the modal's production code keeps its line budget;
//! `check file-size` skips `*_tests.rs`.

use super::*;
use gpui::TestAppContext;

fn init_test(cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| {
        let state = AppState::test(cx);
        i18n::init(cx);
        crate::init(cx);
        editor::init(cx);
        state
    })
}

#[gpui::test]
async fn test_create_host_from_ssh_config_returns_new_connection_index(cx: &mut TestAppContext) {
    let app_state = init_test(cx);
    let fs: Arc<dyn Fs> = app_state.fs.clone();

    cx.update(|cx| {
        update_settings_file(fs.clone(), cx, |settings, _| {
            settings.remote.ssh_connections = Some(vec![SshConnection {
                host: "host-a.example".to_string(),
                projects: BTreeSet::from_iter([RemoteProject {
                    paths: vec!["/path/to/project-a".to_string()],
                }]),
                ..Default::default()
            }]);
        });
    });
    cx.run_until_parked();

    let project = Project::test(fs.clone(), [], cx).await;
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));

    let modal = workspace.update_in(cx, |_workspace, window, cx| {
        let weak = cx.weak_entity();
        cx.new(|cx| RemoteServerProjects::new(false, fs.clone(), window, weak, cx))
    });

    let host_b = SharedString::from("host-b.example");
    let new_index = modal.update(cx, |modal, cx| {
        modal.create_host_from_ssh_config(&host_b, cx)
    });
    cx.run_until_parked();

    let connections = cx.update(|_, cx| {
        RemoteSettings::get_global(cx)
            .ssh_connections()
            .collect::<Vec<_>>()
    });

    assert_eq!(connections.len(), 2);
    assert_eq!(connections[0].host, "host-a.example");
    assert_eq!(connections[1].host, "host-b.example");
    assert_eq!(
        connections[new_index.0].host, "host-b.example",
        "returned index should point at the newly created host"
    );

    assert_eq!(connections[0].projects.len(), 1);
    assert!(connections[new_index.0].projects.is_empty());
}

#[gpui::test]
async fn test_ssh_config_refresh_rebuilds_default_server_list(cx: &mut TestAppContext) {
    let app_state = init_test(cx);
    let fs: Arc<dyn Fs> = app_state.fs.clone();
    let project = Project::test(fs.clone(), [], cx).await;
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
    let modal = workspace.update_in(cx, |_workspace, window, cx| {
        let weak = cx.weak_entity();
        cx.new(|cx| RemoteServerProjects::new(false, fs, window, weak, cx))
    });

    let hosts = modal.update(cx, |modal, cx| {
        modal.ssh_config_servers = BTreeSet::from([SharedString::from("alpha")]);
        modal.refresh_default_mode(cx);
        let Mode::Default(state) = &modal.mode else {
            panic!("remote projects should remain in default mode");
        };
        state
            .visible_servers()
            .into_iter()
            .filter_map(|entry| match entry.server {
                RemoteEntry::SshConfig { host, .. } => Some(host.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    });

    assert_eq!(hosts, [SharedString::from("alpha")]);
}

// Regression test for the modal body collapsing to zero height when the
// remote projects modal is rendered through `ModalLayer`. The layer gives
// the modal an auto height, so the canvas that hosts the server list must
// declare its own minimum height instead of relying on `height: 100%`
// resolving against an indefinite parent.
#[gpui::test]
async fn test_remote_projects_modal_renders_server_list(cx: &mut TestAppContext) {
    let app_state = init_test(cx);
    let fs: Arc<dyn Fs> = app_state.fs.clone();

    let ssh_config_path = paths::user_ssh_config_file();
    let ssh_config = indoc::indoc! {"
        Host example-host
          HostName 192.168.1.10
          User someone

        Host another-host
          HostName 192.168.1.11
          User someone
    "};
    fs.create_dir(ssh_config_path.parent().unwrap())
        .await
        .unwrap();
    fs.create_file(&ssh_config_path, Default::default())
        .await
        .unwrap();
    fs.atomic_write(ssh_config_path, ssh_config.to_owned())
        .await
        .unwrap();

    let project = Project::test(fs.clone(), [], cx).await;
    let (multi_workspace, mcx) =
        cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));

    multi_workspace.update_in(mcx, |multi_workspace, window, cx| {
        let workspace = multi_workspace.workspace().clone();
        let weak = workspace.downgrade();
        workspace.update(cx, |workspace, cx| {
            workspace.toggle_modal(window, cx, |window, cx| {
                RemoteServerProjects::new(false, fs.clone(), window, weak, cx)
            });
        });
    });

    mcx.run_until_parked();
    mcx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    mcx.run_until_parked();
    mcx.update(|window, cx| {
        window.refresh();
        let _ = window.draw(cx);
    });
    mcx.run_until_parked();

    let modal = multi_workspace
        .read_with(mcx, |multi_workspace, cx| {
            multi_workspace.active_modal::<RemoteServerProjects>(cx)
        })
        .expect("modal should be active");
    let hosts = modal.read_with(mcx, |modal, _| modal.ssh_config_servers.clone());
    assert_eq!(
        hosts.len(),
        2,
        "the ssh config hosts should be imported, got {hosts:?}"
    );

    let list_bounds = mcx
        .debug_bounds("ssh-server-list")
        .expect("the server list should have been laid out");
    assert!(
        list_bounds.size.height > px(0.0),
        "the server list collapsed to zero height: {list_bounds:?}"
    );
    let connect_bounds = mcx
        .debug_bounds("ssh-connect-button")
        .expect("the connect button should have been laid out");
    assert!(
        connect_bounds.size.height > px(0.0),
        "the connect button collapsed to zero height: {connect_bounds:?}"
    );
}

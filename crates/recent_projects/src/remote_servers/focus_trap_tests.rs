//! Tab stays inside the modal that ships, not only inside a synthetic one.
//!
//! `crates/ui/tests/focus_trap.rs` pins the semantics of a trap on a hand-built
//! view. This file covers the other half: `RemoteServerProjects`, opened
//! through `ModalLayer` in a real workspace, where the workspace behind the
//! modal has tab stops of its own to escape to.
//!
//! `check file-size` skips `*_tests.rs`, and the module declaration in
//! [`super`] is `#[cfg(test)]`.

use super::*;
use gpui::{TestAppContext, VisualTestContext};
use std::time::Duration;

fn init_test(cx: &mut TestAppContext) -> Arc<AppState> {
    cx.update(|cx| {
        let state = AppState::test(cx);
        i18n::init(cx);
        crate::init(cx);
        editor::init(cx);
        state
    })
}

/// Draws once so tab stops and the trap map reflect the current frame.
fn refresh(mcx: &mut VisualTestContext) {
    mcx.update(|window, cx| {
        window.refresh();
        let _ = window.draw(cx);
    });
    mcx.run_until_parked();
}

#[gpui::test]
async fn tab_and_shift_tab_leave_the_modal_as_the_active_trap(cx: &mut TestAppContext) {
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
    mcx.executor().advance_clock(Duration::from_secs(2));
    mcx.run_until_parked();
    refresh(&mut *mcx);

    let modal = multi_workspace
        .read_with(mcx, |multi_workspace, cx| {
            multi_workspace.active_modal::<RemoteServerProjects>(cx)
        })
        .expect("the remote server modal should be open");
    let container = modal.read_with(mcx, |modal, _| modal.focus_handle.clone());

    // The layer focuses the modal's own handle on open, so the trap is already
    // the active one before any key is pressed.
    let entry_trap = mcx.update(|window, cx| window.active_focus_trap(cx));
    assert_eq!(
        entry_trap,
        Some(container.clone()),
        "the open modal should be the active trap",
    );

    // In its default mode this modal offers a single tab stop, the filter
    // editor, so a held Tab wraps to itself. That makes it the sharpest case
    // for the trap: without one, either direction walks straight out into the
    // workspace's tab stops.
    let mut stops = Vec::new();
    for (direction, keystroke) in [("Tab", "tab"), ("Shift-Tab", "shift-tab")] {
        for step in 0..8 {
            let trap = mcx.update(|window, cx| window.active_focus_trap(cx));
            assert_eq!(
                trap,
                Some(container.clone()),
                "{direction} step {step} left the modal",
            );

            let focused = mcx
                .update(|window, cx| window.focused(cx))
                .unwrap_or_else(|| panic!("{direction} step {step} left nothing focused"));
            if !stops.contains(&focused) {
                stops.push(focused);
            }

            mcx.simulate_keystrokes(keystroke);
            mcx.run_until_parked();
            refresh(&mut *mcx);
        }
    }

    assert!(
        stops.iter().all(|stop| stop != &container),
        "the trap only held because focus sat on its own root: {stops:?}",
    );
}

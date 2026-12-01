    use std::{
        cell::{Cell, RefCell},
        ffi::OsString,
        path::PathBuf,
        rc::Rc,
        sync::Arc,
    };

    #[cfg(unix)]
    use std::os::unix::ffi::OsStringExt;

    use crate::{
        AppContext, BackgroundExecutor, Empty, ForegroundExecutor, GpuSpecs, Priority,
        SystemWindowTab, SystemWindowTabController, TestAppContext, TestDispatcher, TestPlatform,
        WindowId,
    };
    use gpui_util::ResultExt as _;

    #[gpui::test]
    fn test_sync_tab_group_follows_platform_grouping(cx: &mut TestAppContext) {
        let first_window = cx.add_window(|_, _| Empty);
        let second_window = cx.add_window(|_, _| Empty);
        let first_id = first_window.window_id();
        let second_id = second_window.window_id();
        let first_tab = SystemWindowTab::new("first".into(), first_window.into());
        let second_tab = SystemWindowTab::new("second".into(), second_window.into());

        cx.update(|cx| {
            SystemWindowTabController::add_tab(cx, first_id, vec![first_tab.clone()]);
            SystemWindowTabController::add_tab(cx, second_id, vec![second_tab.clone()]);
            assert_eq!(
                cx.global::<SystemWindowTabController>().tab_groups().len(),
                2
            );

            SystemWindowTabController::sync_tab_group(
                cx,
                vec![first_tab.clone(), second_tab.clone()],
            );
            let controller = cx.global::<SystemWindowTabController>();
            assert_eq!(controller.tab_groups().len(), 1);
            let tab_ids: Vec<_> = controller
                .tabs(first_id)
                .expect("first window should be in a tab group")
                .iter()
                .map(|tab| tab.id)
                .collect();
            assert_eq!(tab_ids, vec![first_id, second_id]);

            SystemWindowTabController::sync_tab_group(
                cx,
                vec![first_tab.clone(), second_tab.clone()],
            );
            assert_eq!(
                cx.global::<SystemWindowTabController>().tab_groups().len(),
                1
            );

            SystemWindowTabController::sync_tab_group(cx, vec![second_tab.clone()]);
            let controller = cx.global::<SystemWindowTabController>();
            assert_eq!(controller.tab_groups().len(), 2);
            assert_eq!(controller.tabs(first_id).map(|tabs| tabs.len()), Some(1));
            assert_eq!(controller.tabs(second_id).map(|tabs| tabs.len()), Some(1));
        });
    }

    fn tab_ids(controller: &SystemWindowTabController, id: WindowId) -> Vec<WindowId> {
        controller
            .tabs(id)
            .expect("window should be in a tab group")
            .iter()
            .map(|tab| tab.id)
            .collect()
    }

    #[gpui::test]
    fn test_sync_tab_group_keeps_dragged_order(cx: &mut TestAppContext) {
        let first_window = cx.add_window(|_, _| Empty);
        let second_window = cx.add_window(|_, _| Empty);
        let third_window = cx.add_window(|_, _| Empty);
        let first_id = first_window.window_id();
        let second_id = second_window.window_id();
        let third_id = third_window.window_id();
        let first_tab = SystemWindowTab::new("first".into(), first_window.into());
        let second_tab = SystemWindowTab::new("second".into(), second_window.into());
        let third_tab = SystemWindowTab::new("third".into(), third_window.into());

        cx.update(|cx| {
            SystemWindowTabController::add_tab(cx, first_id, vec![first_tab.clone()]);
            SystemWindowTabController::add_tab(
                cx,
                second_id,
                vec![first_tab.clone(), second_tab.clone()],
            );
            SystemWindowTabController::update_tab_position(cx, second_id, 0);
            assert_eq!(
                tab_ids(cx.global::<SystemWindowTabController>(), first_id),
                vec![second_id, first_id]
            );

            // Dragging does not reorder the platform's tabs, so activation reports the old order.
            SystemWindowTabController::sync_tab_group(
                cx,
                vec![first_tab.clone(), second_tab.clone()],
            );
            assert_eq!(
                tab_ids(cx.global::<SystemWindowTabController>(), first_id),
                vec![second_id, first_id]
            );

            SystemWindowTabController::add_tab(cx, third_id, vec![third_tab.clone()]);
            SystemWindowTabController::sync_tab_group(
                cx,
                vec![first_tab.clone(), third_tab.clone(), second_tab.clone()],
            );
            let controller = cx.global::<SystemWindowTabController>();
            assert_eq!(controller.tab_groups().len(), 1);
            assert_eq!(
                tab_ids(controller, first_id),
                vec![second_id, third_id, first_id]
            );
        });
    }

    #[gpui::test]
    fn test_add_tab_after_sync_keeps_existing_groups(cx: &mut TestAppContext) {
        let windows: Vec<_> = (0..4).map(|_| cx.add_window(|_, _| Empty)).collect();
        let ids: Vec<_> = windows.iter().map(|window| window.window_id()).collect();
        let tabs: Vec<_> = windows
            .iter()
            .enumerate()
            .map(|(ix, window)| SystemWindowTab::new(format!("tab {ix}").into(), (*window).into()))
            .collect();

        cx.update(|cx| {
            for (id, tab) in ids.iter().zip(&tabs).take(3) {
                SystemWindowTabController::add_tab(cx, *id, vec![tab.clone()]);
            }
            SystemWindowTabController::sync_tab_group(cx, vec![tabs[0].clone(), tabs[1].clone()]);
            SystemWindowTabController::add_tab(cx, ids[3], vec![tabs[3].clone()]);

            let controller = cx.global::<SystemWindowTabController>();
            assert_eq!(controller.tab_groups().len(), 3);
            assert_eq!(tab_ids(controller, ids[0]), vec![ids[0], ids[1]]);
            assert_eq!(tab_ids(controller, ids[2]), vec![ids[2]]);
            assert_eq!(tab_ids(controller, ids[3]), vec![ids[3]]);
        });
    }

    #[gpui::test]
    fn software_rendering_follows_the_reported_gpu_specs(cx: &mut TestAppContext) {
        cx.update(|cx| assert!(!cx.is_software_rendering()));

        cx.update(|cx| {
            cx.set_gpu_specs(GpuSpecs {
                is_software_emulated: true,
                device_name: "llvmpipe".into(),
                ..Default::default()
            })
        });
        cx.update(|cx| assert!(cx.is_software_rendering()));

        cx.update(|cx| {
            cx.set_gpu_specs(GpuSpecs {
                device_name: "hardware".into(),
                ..Default::default()
            })
        });
        cx.update(|cx| assert!(!cx.is_software_rendering()));
    }

    #[gpui::test]
    fn app_borrow_diagnostics(cx: &mut TestAppContext) {
        use std::panic::{AssertUnwindSafe, catch_unwind};

        let app = cx.app.clone();
        let first_line = line!() + 1;
        let first = app.borrow();
        let second = app.borrow();
        drop(first);
        assert!(app.try_borrow_mut().is_err());
        let attempted_line = line!() + 1;
        let panic = catch_unwind(AssertUnwindSafe(|| drop(app.borrow_mut())));
        let message = *panic
            .expect_err("conflicting borrow")
            .downcast::<String>()
            .unwrap();
        assert!(message.contains(&format!(
            "mutable App borrow at {}:{attempted_line}:",
            file!()
        )));
        assert!(message.contains(&format!(
            "shared borrow group began at {}:{first_line}:",
            file!()
        )));
        drop(second);

        let origin_line = line!() + 2;
        let panic = catch_unwind(AssertUnwindSafe(|| {
            let _borrow = app.try_borrow_mut().expect("initial borrow");
            drop(app.borrow());
        }));
        let message = *panic
            .expect_err("conflicting borrow")
            .downcast::<String>()
            .unwrap();
        assert!(message.contains("attempted shared App borrow"));
        assert!(message.contains(&format!(
            "mutable borrow group began at {}:{origin_line}:",
            file!()
        )));

        let next_line = line!() + 1;
        let _borrow = app.borrow();
        assert_eq!(
            app.borrow_origin.get().expect("new origin").0.line(),
            next_line
        );
    }

    #[test]
    fn run_embedded_preserves_external_event_loop_ownership() {
        let dispatcher = Arc::new(TestDispatcher::new(0));
        let platform = TestPlatform::new(
            BackgroundExecutor::new(dispatcher.clone()),
            ForegroundExecutor::new(dispatcher),
        );
        let launch_count = Rc::new(Cell::new(0));

        let application = super::Application::with_platform(platform);
        assert!(application.lifecycle_capabilities().external_event_loop);
        let handle = application.run_embedded({
            let launch_count = launch_count.clone();
            move |_| launch_count.set(launch_count.get() + 1)
        });

        assert_eq!(launch_count.get(), 1);
        assert_eq!(handle.update(|_| 42), 42);
        assert!(handle.update(|cx| cx.lifecycle_capabilities().external_event_loop));
        assert_eq!(
            handle.update(|cx| cx.clipboard_capabilities()),
            crate::ClipboardCapabilities::READ_WRITE
        );

        let app = Rc::downgrade(&handle.app);
        assert!(app.upgrade().is_some());
        drop(handle);
        assert!(app.upgrade().is_none());
    }

    #[test]
    fn test_gpui_borrow() {
        let cx = TestAppContext::single();
        let observation_count = Rc::new(RefCell::new(0));

        let state = cx.update(|cx| {
            let state = cx.new(|_| false);
            cx.observe(&state, {
                let observation_count = observation_count.clone();
                move |_, _| {
                    let mut count = observation_count.borrow_mut();
                    *count += 1;
                }
            })
            .detach();

            state
        });

        cx.update(|cx| {
            // Calling this like this so that we don't clobber the borrow_mut above
            *std::borrow::BorrowMut::borrow_mut(&mut state.as_mut(cx)) = true;
        });

        cx.update(|cx| {
            state.write(cx, false);
        });

        assert_eq!(*observation_count.borrow(), 2);
    }

    #[gpui::test]
    async fn test_restart_preserves_path_and_arguments(cx: &mut TestAppContext) {
        #[cfg(unix)]
        let user_data_dir = OsString::from_vec(b"/tmp/zzz data/\xff".to_vec());
        #[cfg(not(unix))]
        let user_data_dir = OsString::from("C:\\zzz data");
        let arguments = vec![OsString::from("--user-data-dir"), user_data_dir];
        let restart_path = PathBuf::from("updated-zzz");
        let _application =
            super::Application(cx.app.clone()).with_restart_arguments(arguments.clone());
        let restart = cx.expect_restart();

        cx.update(|cx| {
            cx.set_restart_path(restart_path.clone());
            cx.restart().log_err();
        });

        let (path, restart_arguments) = restart.await.expect("restart was not requested");
        assert_eq!(path, Some(restart_path));
        assert_eq!(restart_arguments, arguments);
    }

    #[gpui::test]
    async fn test_restart_arguments_can_be_set_after_launch(cx: &mut TestAppContext) {
        let _application = super::Application(cx.app.clone())
            .with_restart_arguments(vec![OsString::from("--launch-argument")]);
        let arguments = vec![OsString::from("zzz://open-after-restart")];
        let restart = cx.expect_restart();

        cx.update(|cx| {
            cx.set_restart_arguments(arguments.clone());
            cx.restart().log_err();
        });

        let (_, restart_arguments) = restart.await.expect("restart was not requested");
        assert_eq!(restart_arguments, arguments);
    }

    #[gpui::test]
    async fn spawn_after_quit_returns_a_cancelled_task(cx: &mut TestAppContext) {
        let ran = Rc::new(Cell::new(false));
        let task = cx.update(|cx| {
            cx.quitting = true;
            let task = cx.spawn({
                let ran = ran.clone();
                async move |_| ran.set(true)
            });
            cx.quitting = false;
            task
        });

        assert!(
            task.is_ready(),
            "a task spawned after on_app_quit started never runs"
        );
        assert!(task.fallible().await.is_none());
        assert!(!ran.get(), "the spawned closure must not run");
    }

    #[gpui::test]
    async fn spawn_with_priority_after_quit_returns_a_cancelled_task(cx: &mut TestAppContext) {
        let ran = Rc::new(Cell::new(false));
        let task = cx.update(|cx| {
            cx.quitting = true;
            let task = cx.spawn_with_priority(Priority::High, {
                let ran = ran.clone();
                async move |_| ran.set(true)
            });
            cx.quitting = false;
            task
        });

        assert!(
            task.is_ready(),
            "a task spawned after on_app_quit started never runs"
        );
        assert!(task.fallible().await.is_none());
        assert!(!ran.get(), "the spawned closure must not run");
    }

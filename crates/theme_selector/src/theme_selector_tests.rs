    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use project::Project;
    use serde_json::json;
    use settings::FontSize;
    use theme::{Appearance, ThemeFamily, ThemeRegistry, default_color_scales};
    use util::path;
    use workspace::{MultiWorkspace, Workspace};

    fn init_test(cx: &mut TestAppContext) -> Arc<workspace::AppState> {
        cx.update(|cx| {
            let app_state = workspace::AppState::test(cx);
            i18n::init(cx);
            settings::init(cx);
            theme::init(theme::LoadThemes::JustBase, cx);
            editor::init(cx);
            super::init(cx);
            app_state
        })
    }

    fn register_test_themes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let registry = ThemeRegistry::global(cx);
            let base_theme = registry.get("One Dark").unwrap();

            let mut test_light = (*base_theme).clone();
            test_light.id = "test-light".to_string();
            test_light.name = "Test Light".into();
            test_light.appearance = Appearance::Light;

            let mut test_dark_a = (*base_theme).clone();
            test_dark_a.id = "test-dark-a".to_string();
            test_dark_a.name = "Test Dark A".into();

            let mut test_dark_b = (*base_theme).clone();
            test_dark_b.id = "test-dark-b".to_string();
            test_dark_b.name = "Test Dark B".into();

            registry.register_test_themes([ThemeFamily {
                id: "test-family".to_string(),
                name: "Test Family".into(),
                author: "test".into(),
                themes: vec![test_light, test_dark_a, test_dark_b],
                scales: default_color_scales(),
            }]);
        });
    }

    async fn setup_workspace(
        cx: &mut TestAppContext,
    ) -> (Entity<Workspace>, &mut VisualTestContext) {
        let app_state = init_test(cx);
        register_test_themes(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/test"), json!({}))
            .await;

        let project = Project::test(app_state.fs.clone(), [path!("/test").as_ref()], cx).await;
        let (multi_workspace, cx) =
            cx.add_window_view(|window, cx| MultiWorkspace::test_new(project.clone(), window, cx));
        let workspace =
            multi_workspace.read_with(cx, |multi_workspace, _| multi_workspace.workspace().clone());

        (workspace, cx)
    }

    fn open_theme_selector(
        workspace: &Entity<workspace::Workspace>,
        cx: &mut VisualTestContext,
    ) -> Entity<Picker<ThemeSelectorDelegate>> {
        cx.dispatch_action(zzz_actions::theme_selector::Toggle {
            themes_filter: None,
        });
        cx.run_until_parked();
        workspace.update(cx, |workspace, cx| {
            workspace
                .active_modal::<ThemeSelector>(cx)
                .expect("theme selector should be open")
                .read(cx)
                .picker
                .clone()
        })
    }

    fn selected_theme_name(
        picker: &Entity<Picker<ThemeSelectorDelegate>>,
        cx: &mut VisualTestContext,
    ) -> String {
        picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .get(picker.delegate.selected_index)
                .expect("selected index should point to a match")
                .string
                .clone()
        })
    }

    fn previewed_theme_name(
        picker: &Entity<Picker<ThemeSelectorDelegate>>,
        cx: &mut VisualTestContext,
    ) -> String {
        picker.read_with(cx, |picker, _| picker.delegate.new_theme.name.to_string())
    }

    fn shown_theme_name(cx: &mut VisualTestContext) -> String {
        cx.read(|cx| {
            ThemeSettings::get_global(cx)
                .theme
                .name(SystemAppearance::global(cx).0)
                .0
                .to_string()
        })
    }

    fn select_theme(
        picker: &Entity<Picker<ThemeSelectorDelegate>>,
        theme_name: &str,
        cx: &mut VisualTestContext,
    ) {
        let target_index = picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .iter()
                .position(|theme_match| theme_match.string == theme_name)
                .expect("theme should be in the list of matches")
        });
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(target_index, None, true, window, cx);
        });
        cx.run_until_parked();
    }

    #[gpui::test]
    async fn test_theme_selector_shows_original_while_alt_is_held(cx: &mut TestAppContext) {
        let (workspace, cx) = setup_workspace(cx).await;
        let original_theme_name = shown_theme_name(cx);
        let picker = open_theme_selector(&workspace, cx);

        select_theme(&picker, "Test Light", cx);
        assert_eq!(shown_theme_name(cx), "Test Light");

        cx.simulate_modifiers_change(Modifiers::alt());
        assert_eq!(
            shown_theme_name(cx),
            original_theme_name,
            "original theme should be shown while alt is held"
        );

        select_theme(&picker, "Test Dark A", cx);
        assert_eq!(
            shown_theme_name(cx),
            original_theme_name,
            "changing the selection while alt is held should keep showing the original theme"
        );
        assert_eq!(previewed_theme_name(&picker, cx), "Test Dark A");

        cx.simulate_modifiers_change(Modifiers::none());
        assert_eq!(
            shown_theme_name(cx),
            "Test Dark A",
            "selected theme should be shown again once alt is released"
        );
    }

    #[gpui::test]
    async fn shows_selected_theme_when_binding_starts_with_alt(cx: &mut TestAppContext) {
        let (workspace, cx) = setup_workspace(cx).await;
        let original_theme_name = shown_theme_name(cx);

        // With a binding that starts with a lone `alt`, releasing `alt` is
        // handled as the first keystroke of that binding, so the modifiers
        // changed event for the release never reaches the theme selector.
        cx.update(|_, cx| cx.bind_keys([gpui::KeyBinding::new("alt x", Reload, None)]));
        let picker = open_theme_selector(&workspace, cx);

        select_theme(&picker, "Test Light", cx);
        assert_ne!(shown_theme_name(cx), original_theme_name);
        assert_eq!(shown_theme_name(cx), "Test Light");

        cx.simulate_modifiers_change(Modifiers::alt());
        assert_eq!(
            shown_theme_name(cx),
            original_theme_name,
            "original theme should be shown while alt is held"
        );

        cx.simulate_modifiers_change(Modifiers::none());
        assert_eq!(
            shown_theme_name(cx),
            "Test Light",
            "selected theme should be shown again once alt is released"
        );
    }

    #[gpui::test]
    async fn test_theme_selector_shows_original_while_button_is_held(cx: &mut TestAppContext) {
        let (workspace, cx) = setup_workspace(cx).await;
        let original_theme_name = shown_theme_name(cx);
        let picker = open_theme_selector(&workspace, cx);

        select_theme(&picker, "Test Light", cx);
        assert_eq!(shown_theme_name(cx), "Test Light");
        assert_ne!(shown_theme_name(cx), original_theme_name);

        let button_center = cx
            .debug_bounds("compare-theme-button")
            .expect("should be able to find button's bounds")
            .center();

        cx.simulate_mouse_down(button_center, MouseButton::Left, Modifiers::none());
        assert_eq!(shown_theme_name(cx), original_theme_name);

        // Simulate pressing and then releasing `alt` to ensure it doesn't
        // affect the theme comparison, as the mouse button is still held.
        cx.simulate_modifiers_change(Modifiers::alt());
        assert_eq!(shown_theme_name(cx), original_theme_name);
        cx.simulate_modifiers_change(Modifiers::none());
        assert_eq!(shown_theme_name(cx), original_theme_name);

        cx.simulate_mouse_up(button_center, MouseButton::Left, Modifiers::none());
        assert_eq!(shown_theme_name(cx), "Test Light");
        assert_ne!(shown_theme_name(cx), original_theme_name);
    }

    #[gpui::test]
    async fn test_theme_selector_preserves_selection_on_empty_filter(cx: &mut TestAppContext) {
        let (workspace, cx) = setup_workspace(cx).await;
        let picker = open_theme_selector(&workspace, cx);

        let target_index = picker.read_with(cx, |picker, _| {
            picker
                .delegate
                .matches
                .iter()
                .position(|m| m.string == "Test Light")
                .unwrap()
        });
        picker.update_in(cx, |picker, window, cx| {
            picker.set_selected_index(target_index, None, true, window, cx);
        });
        cx.run_until_parked();

        assert_eq!(previewed_theme_name(&picker, cx), "Test Light");

        picker.update_in(cx, |picker, window, cx| {
            picker.update_matches("zzz".to_string(), window, cx);
        });
        cx.run_until_parked();

        picker.update_in(cx, |picker, window, cx| {
            picker.update_matches(String::new(), window, cx);
        });
        cx.run_until_parked();

        assert_eq!(
            selected_theme_name(&picker, cx),
            "Test Light",
            "selected theme should be preserved after clearing an empty filter"
        );
        assert_eq!(
            previewed_theme_name(&picker, cx),
            "Test Light",
            "previewed theme should be preserved after clearing an empty filter"
        );
    }

    #[gpui::test]
    async fn does_not_revert_ui_font_size_setting(cx: &mut TestAppContext) {
        let (workspace, cx) = setup_workspace(cx).await;
        let original_theme_name = shown_theme_name(cx);
        let picker = open_theme_selector(&workspace, cx);

        select_theme(&picker, "Test Light", cx);
        assert_eq!(shown_theme_name(cx), "Test Light");
        assert_ne!(shown_theme_name(cx), original_theme_name);

        let ui_font_size = |cx: &mut VisualTestContext| {
            cx.read(|cx| ThemeSettings::get_global(cx).ui_font_size_settings())
        };

        // Update the `ui_font_size` setting to a different value to verify that
        // holding `alt` only restores `ThemeSettings::theme` and not the other
        // fields.
        assert_ne!(ui_font_size(cx), px(18.0));
        cx.update(|_window, cx| {
            SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.theme.ui_font_size = Some(FontSize(18.0))
                });
            });
        });
        assert_eq!(ui_font_size(cx), px(18.0));

        cx.simulate_modifiers_change(Modifiers::alt());
        assert_eq!(shown_theme_name(cx), original_theme_name);
        assert_eq!(ui_font_size(cx), px(18.0));

        cx.simulate_modifiers_change(Modifiers::none());
        assert_eq!(shown_theme_name(cx), "Test Light");
        assert_eq!(ui_font_size(cx), px(18.0));
    }

use super::*;
use gpui::TestAppContext;

#[test]
fn accessibility_step_stays_within_max_offset() {
    assert_eq!(accessibility_step(px(10.), px(0.5)), px(0.5));
    assert_eq!(accessibility_step(px(10.), px(100.)), px(10.));
    assert_eq!(accessibility_step(px(0.1), px(100.)), px(1.));
}

#[test]
fn scroll_offsets_must_be_positive_and_finite() {
    assert!(is_positive_finite(px(0.5)));
    assert!(!is_positive_finite(px(0.)));
    assert!(!is_positive_finite(px(-1.)));
    assert!(!is_positive_finite(px(f32::NAN)));
    assert!(!is_positive_finite(px(f32::INFINITY)));
}

#[gpui::test]
fn test_custom_theme_applies_to_track_border(cx: &mut TestAppContext) {
    let custom_border_variant = gpui::red();
    let custom_theme = cx.update(|cx| {
        let settings_store = settings::SettingsStore::test(cx);
        cx.set_global(settings_store);
        theme_settings::init(theme::LoadThemes::JustBase, cx);

        let mut custom_theme = cx.theme().as_ref().clone();
        assert_ne!(custom_theme.colors().border_variant, custom_border_variant);
        custom_theme.styles.colors.border_variant = custom_border_variant;
        Arc::new(custom_theme)
    });

    struct BorderedScrollbarView {
        scroll_handle: ScrollHandle,
        theme: Arc<Theme>,
    }

    impl Render for BorderedScrollbarView {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let track_bg = self.theme.colors().editor_background;
            gpui::div()
                .flex()
                .flex_col()
                .size(px(100.))
                .custom_scrollbars(
                    Scrollbars::always_visible(ScrollAxes::Vertical)
                        .tracked_scroll_handle(&self.scroll_handle)
                        .theme(self.theme.clone())
                        .with_stable_track_along(ScrollAxes::Vertical, track_bg),
                    window,
                    cx,
                )
                .child(
                    gpui::div()
                        .id("scroll-body")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll_handle)
                        .child(gpui::div().h(px(400.)).w_full()),
                )
        }
    }

    let (view, cx) = cx.add_window_view(|_, _| BorderedScrollbarView {
        scroll_handle: ScrollHandle::new(),
        theme: custom_theme,
    });
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();

    cx.update(|window, _| {
        let border_colors = window
            .painted_quads()
            .into_iter()
            .filter(|quad| !quad.border_color.is_transparent())
            .map(|quad| quad.border_color)
            .collect::<Vec<_>>();
        assert!(
            !border_colors.is_empty(),
            "the scrollbar should paint its track border"
        );
        assert!(
            border_colors
                .iter()
                .all(|color| *color == custom_border_variant.opacity(0.6)),
            "every painted track border should use the supplied theme, got {border_colors:?}"
        );
    });
}

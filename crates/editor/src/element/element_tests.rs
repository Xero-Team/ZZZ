    use super::*;
    use crate::{
        Editor, FoldPlaceholder, HighlightKey, Inlay, MultiBuffer, NavigationOverlayKey,
        NavigationOverlayLabel, NavigationTargetOverlay, SelectionEffects,
        display_map::{BlockPlacement, BlockProperties, DisplayMap},
        editor_tests::{init_test, update_test_language_settings},
    };
    use gpui::{EntityInputHandler, TestAppContext, VisualTestContext, font};
    use language::{Buffer, SelectionGoal, language_settings, tree_sitter_python};
    use log::info;
    use rand::{Rng, rngs::StdRng};
    use std::num::NonZeroU32;
    use util::test::sample_text;

    // Regression test for https://github.com/zed-industries/zed/issues/65453.
    #[gpui::test]
    fn test_highlight_underlines_are_only_hidden_in_minimap(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        fn has_highlight_underline(editor: &Editor, style: &EditorStyle, cx: &mut App) -> bool {
            editor
                .display_snapshot(cx)
                .highlighted_chunks(
                    DisplayRow(0)..DisplayRow(1),
                    LanguageAwareStyling {
                        tree_sitter: false,
                        diagnostics: false,
                    },
                    style,
                )
                .any(|chunk| chunk.style.is_some_and(|style| style.underline.is_some()))
        }

        let single_line = cx.add_window(|window, cx| Editor::single_line(window, cx));
        single_line
            .update(cx, |editor, window, cx| {
                editor.replace_and_mark_text_in_range(None, "ni", None, window, cx);
                let style = editor.create_style(cx);
                assert!(has_highlight_underline(editor, &style, cx));
            })
            .expect("checked single line editor");

        let full = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple("", cx);
            let mut editor = Editor::new(EditorMode::full(), buffer, None, window, cx);
            editor.disable_diagnostics(cx);
            editor
        });
        full.update(cx, |editor, window, cx| {
            editor.replace_and_mark_text_in_range(None, "ni", None, window, cx);
            let style = editor.create_style(cx);
            assert!(has_highlight_underline(editor, &style, cx));

            let minimap =
                editor.initialize_new_minimap(EditorSettings::get_global(cx).minimap, window, cx);
            let minimap_style = minimap.read(cx).create_style(cx);
            assert!(!has_highlight_underline(editor, &minimap_style, cx));
        })
        .expect("checked full editor and minimap");
    }

    struct MinimapGeometry {
        document_lines: f64,
        visible_editor_lines: f64,
        minimap_line_height: Pixels,
        minimap_height: Pixels,
    }

    impl MinimapGeometry {
        fn visible_minimap_lines(&self) -> f64 {
            (self.minimap_height / self.minimap_line_height) as f64
        }

        fn thumb_layout(&self, scroll_position: f64) -> ScrollbarLayout {
            let bounds = Bounds::new(point(px(0.), px(0.)), size(px(100.), self.minimap_height));
            let hitbox = Hitbox {
                id: gpui::HitboxId::placeholder(),
                bounds,
                content_mask: gpui::ContentMask { bounds },
                behavior: HitboxBehavior::Normal,
            };
            let minimap_scroll_top = MinimapLayout::calculate_minimap_top_offset(
                self.document_lines,
                self.visible_editor_lines,
                self.visible_minimap_lines(),
                scroll_position,
            );
            ScrollbarLayout::for_minimap(
                hitbox,
                self.visible_editor_lines,
                self.document_lines,
                self.minimap_line_height,
                scroll_position,
                minimap_scroll_top,
                true,
            )
        }

        fn thumb_movement_for_drag(&self, scroll_position: f64, mouse_delta: Pixels) -> Pixels {
            let layout = self.thumb_layout(scroll_position);
            let pixels_per_line = self
                .thumb_pixels_per_editor_line(&layout)
                .expect("thumb should be draggable");

            let new_scroll_position =
                scroll_position + ScrollPixelOffset::from(mouse_delta / pixels_per_line);

            let old_top = layout.thumb_bounds.expect("thumb should be shown").origin.y;
            let new_top = self
                .thumb_layout(new_scroll_position)
                .thumb_bounds
                .expect("thumb should be shown")
                .origin
                .y;
            new_top - old_top
        }

        fn thumb_pixels_per_editor_line(&self, layout: &ScrollbarLayout) -> Option<Pixels> {
            MinimapLayout::thumb_pixels_per_editor_line(
                layout,
                self.document_lines,
                self.minimap_line_height,
            )
        }

        #[track_caller]
        fn assert_thumb_follows_drag(&self, scroll_position: f64) {
            let mouse_delta = px(10.);
            let movement = self.thumb_movement_for_drag(scroll_position, mouse_delta);
            assert!(
                (movement - mouse_delta).abs() < px(0.01),
                "dragging by {mouse_delta:?} from scroll position {scroll_position} moved the thumb by {movement:?}",
            );
        }
    }

    #[test]
    fn test_minimap_thumb_follows_drag_in_short_document() {
        let geometry = MinimapGeometry {
            document_lines: 100.,
            visible_editor_lines: 40.,
            minimap_line_height: px(2.),
            minimap_height: px(800.),
        };
        geometry.assert_thumb_follows_drag(0.);
        geometry.assert_thumb_follows_drag(30.);
    }

    #[test]
    fn test_minimap_thumb_follows_drag_in_long_document() {
        let geometry = MinimapGeometry {
            document_lines: 2000.,
            visible_editor_lines: 40.,
            minimap_line_height: px(2.),
            minimap_height: px(800.),
        };
        geometry.assert_thumb_follows_drag(0.);
        geometry.assert_thumb_follows_drag(500.);
    }

    #[test]
    fn test_minimap_thumb_follows_drag_with_minimum_thumb_size() {
        // 10 lines at 2px each would only be a 20px thumb, so this gets bumped up to
        // `ScrollbarLayout::MIN_THUMB_SIZE`
        let short_document = MinimapGeometry {
            document_lines: 80.,
            visible_editor_lines: 10.,
            minimap_line_height: px(2.),
            minimap_height: px(200.),
        };
        short_document.assert_thumb_follows_drag(0.);
        short_document.assert_thumb_follows_drag(30.);

        let long_document = MinimapGeometry {
            document_lines: 2000.,
            ..short_document
        };
        long_document.assert_thumb_follows_drag(0.);
        long_document.assert_thumb_follows_drag(500.);
    }

    #[test]
    fn test_minimap_thumb_not_draggable_without_room_to_move() {
        let fits_in_editor = MinimapGeometry {
            document_lines: 30.,
            visible_editor_lines: 40.,
            minimap_line_height: px(2.),
            minimap_height: px(800.),
        };
        assert_eq!(
            fits_in_editor.thumb_pixels_per_editor_line(&fits_in_editor.thumb_layout(0.)),
            None
        );

        // 10 lines at 2px each is a 20px track, so the thumb (at least 25px) already covers all of it
        let thumb_fills_track = MinimapGeometry {
            document_lines: 10.,
            visible_editor_lines: 5.,
            minimap_line_height: px(2.),
            minimap_height: px(800.),
        };
        assert_eq!(
            thumb_fills_track.thumb_pixels_per_editor_line(&thumb_fills_track.thumb_layout(0.)),
            None
        );
    }

    #[expect(
        clippy::empty_enums,
        reason = "uninhabited marker; the overlay key must stay distinct"
    )]
    enum PrimaryNavigationOverlay {}

    const PRIMARY_NAVIGATION_OVERLAY_KEY: NavigationOverlayKey =
        NavigationOverlayKey::unique::<PrimaryNavigationOverlay>();

    fn navigation_overlay(
        label_text: &'static str,
        target_range: Range<Anchor>,
        covered_text_range: Option<Range<Anchor>>,
    ) -> NavigationTargetOverlay {
        NavigationTargetOverlay {
            target_range,
            label: NavigationOverlayLabel {
                text: SharedString::from(label_text),
                text_color: Hsla::black(),
                x_offset: Pixels::ZERO,
                scale_factor: 1.0,
            },
            covered_text_range,
        }
    }

    fn navigation_label_layouts(state: &EditorLayout) -> Vec<&NavigationLabelLayout> {
        state
            .navigation_overlay_paint_commands
            .iter()
            .map(|command| match command {
                NavigationOverlayPaintCommand::Label(label) => label,
            })
            .collect()
    }

    const fn placeholder_hitbox() -> Hitbox {
        use gpui::HitboxId;
        let zero_bounds = Bounds {
            origin: point(Pixels::ZERO, Pixels::ZERO),
            size: Size {
                width: Pixels::ZERO,
                height: Pixels::ZERO,
            },
        };

        Hitbox {
            id: HitboxId::placeholder(),
            bounds: zero_bounds,
            content_mask: ContentMask {
                bounds: zero_bounds,
            },
            behavior: HitboxBehavior::Normal,
        }
    }

    fn test_gutter(line_height: Pixels, snapshot: &EditorSnapshot) -> Gutter<'_> {
        const DIMENSIONS: GutterDimensions = GutterDimensions {
            left_padding: Pixels::ZERO,
            right_padding: Pixels::ZERO,
            width: px(30.0),
            margin: Pixels::ZERO,
            git_blame_entries_width: None,
        };
        const EMPTY_ROW_INFO: RowInfo = RowInfo {
            buffer_id: None,
            buffer_row: None,
            multibuffer_row: None,
            diff_status: None,
            expand_info: None,
            wrapped_buffer_row: None,
        };

        const fn row_info(row: u32) -> RowInfo {
            RowInfo {
                buffer_row: Some(row),
                ..EMPTY_ROW_INFO
            }
        }

        const ROW_INFOS: [RowInfo; 6] = [
            row_info(0),
            row_info(1),
            row_info(2),
            row_info(3),
            row_info(4),
            row_info(5),
        ];

        const HITBOX: Hitbox = placeholder_hitbox();
        Gutter {
            line_height,
            range: DisplayRow(0)..DisplayRow(6),
            scroll_position: gpui::Point::default(),
            dimensions: &DIMENSIONS,
            hitbox: &HITBOX,
            snapshot,
            row_infos: &ROW_INFOS,
        }
    }

    // Regression test for https://github.com/zed-industries/zed/issues/48141.
    #[gpui::test]
    fn test_selection_layout_around_inlay(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let snapshot = cx.update(|cx| {
            let buffer = MultiBuffer::build_simple("abcd", cx);
            let buffer_snapshot = buffer.read(cx).snapshot(cx);
            let display_map = cx.new(|cx| {
                DisplayMap::new(
                    buffer,
                    font("Helvetica"),
                    px(14.0),
                    None,
                    1,
                    1,
                    FoldPlaceholder::test(),
                    project::project_settings::DiagnosticSeverity::Warning,
                    cx,
                )
            });
            display_map.update(cx, |display_map, cx| {
                display_map.splice_inlays(
                    &[],
                    vec![
                        Inlay::mock_hint(
                            0,
                            buffer_snapshot.anchor_before(MultiBufferOffset(1)),
                            "hint ",
                        ),
                        Inlay::mock_hint(
                            1,
                            buffer_snapshot.anchor_after(MultiBufferOffset(3)),
                            "!!",
                        ),
                    ],
                    cx,
                );
                display_map.snapshot(cx)
            })
        });

        let layout = |range: Range<MultiBufferOffset>, reversed, cursor_offset| {
            SelectionLayout::new(
                Selection {
                    id: 0,
                    start: range.start,
                    end: range.end,
                    reversed,
                    goal: SelectionGoal::None,
                },
                false,
                cursor_offset,
                CursorShape::Bar,
                &snapshot,
                true,
                true,
                None,
            )
        };
        let display_point = |column| DisplayPoint::new(DisplayRow(0), column);

        let ending_at_inlay = layout(MultiBufferOffset(0)..MultiBufferOffset(1), false, false);
        assert_eq!(ending_at_inlay.range, display_point(0)..display_point(1));
        assert_eq!(ending_at_inlay.head, display_point(1));

        let starting_at_inlay = layout(MultiBufferOffset(1)..MultiBufferOffset(2), false, false);
        assert_eq!(starting_at_inlay.range, display_point(6)..display_point(7));
        assert_eq!(starting_at_inlay.head, display_point(7));

        let spanning_inlay = layout(MultiBufferOffset(0)..MultiBufferOffset(2), false, false);
        assert_eq!(spanning_inlay.range, display_point(0)..display_point(7));
        assert_eq!(spanning_inlay.head, display_point(7));

        let reversed = layout(MultiBufferOffset(0)..MultiBufferOffset(2), true, false);
        assert_eq!(reversed.range, display_point(0)..display_point(7));
        assert_eq!(reversed.head, display_point(0));

        // A reversed selection starting at a right-anchored hint: the
        // anchor-bias cursor position would sit before the hint, detached from
        // the highlight, so the head snaps to the highlight boundary instead.
        let reversed_at_right_anchored_inlay =
            layout(MultiBufferOffset(3)..MultiBufferOffset(4), true, false);
        assert_eq!(
            reversed_at_right_anchored_inlay.range,
            display_point(10)..display_point(11)
        );
        assert_eq!(reversed_at_right_anchored_inlay.head, display_point(10));

        // An empty selection is a typing position, so it keeps the anchor-bias
        // display position rather than snapping around boundary inlays.
        let empty = layout(MultiBufferOffset(1)..MultiBufferOffset(1), false, false);
        assert!(empty.range.is_empty());
        assert_eq!(empty.head, display_point(6));

        let vim_ending_at_inlay = layout(MultiBufferOffset(0)..MultiBufferOffset(1), false, true);
        assert_eq!(
            vim_ending_at_inlay.range,
            display_point(0)..display_point(1)
        );
        assert_eq!(vim_ending_at_inlay.head, display_point(0));

        let vim_spanning_inlay = layout(MultiBufferOffset(0)..MultiBufferOffset(2), false, true);
        assert_eq!(vim_spanning_inlay.range, display_point(0)..display_point(7));
        assert_eq!(vim_spanning_inlay.head, display_point(6));

        let vim_reversed_at_right_anchored_inlay =
            layout(MultiBufferOffset(3)..MultiBufferOffset(4), true, true);
        assert_eq!(
            vim_reversed_at_right_anchored_inlay.range,
            display_point(10)..display_point(11)
        );
        assert_eq!(vim_reversed_at_right_anchored_inlay.head, display_point(10));
    }

    #[gpui::test]
    async fn test_soft_wrap_editor_width_auto_height_editor(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&"a ".to_string().repeat(100), cx);
            let mut editor = Editor::new(
                EditorMode::AutoHeight {
                    min_lines: 1,
                    max_lines: None,
                },
                buffer,
                None,
                window,
                cx,
            );
            editor.set_soft_wrap_mode(language_settings::SoftWrap::EditorWidth, cx);
            editor
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));

        for x in 1..=100 {
            let (_, state) = cx.draw(
                Default::default(),
                size(px(200. + 0.13 * x as f32), px(500.)),
                |_, _| EditorElement::new(&editor, style.clone()),
            );

            assert!(
                state.position_map.scroll_max.x == 0.,
                "Soft wrapped editor should have no horizontal scrolling!"
            );
        }
    }

    #[gpui::test]
    async fn test_soft_wrap_editor_width_full_editor(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&"a ".to_string().repeat(100), cx);
            let mut editor = Editor::new(EditorMode::full(), buffer, None, window, cx);
            editor.set_soft_wrap_mode(language_settings::SoftWrap::EditorWidth, cx);
            editor
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));

        for x in 1..=100 {
            let (_, state) = cx.draw(
                Default::default(),
                size(px(200. + 0.13 * x as f32), px(500.)),
                |_, _| EditorElement::new(&editor, style.clone()),
            );

            assert!(
                state.position_map.scroll_max.x == 0.,
                "Soft wrapped editor should have no horizontal scrolling!"
            );
        }
    }

    #[gpui::test]
    async fn test_point_for_position_clipped_rows(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let text = "aaa\nbbb";
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(text, cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });

        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        let line_height = window
            .update(cx, |_, window, _| {
                style.text.line_height_in_pixels(window.rem_size())
            })
            .unwrap();

        // the first line is clipped
        let (_, state) = cx.draw(
            point(Pixels::ZERO, Pixels::ZERO - line_height * 1.5),
            size(px(500.), px(500.)),
            |_, _| EditorElement::new(&editor, style),
        );

        // click at the end of the second line
        let target_point = DisplayPoint::new(DisplayRow(1), 3);
        let click_x = state.content_origin.x
            + editor.update_in(cx, |editor, window, cx| {
                editor
                    .snapshot(window, cx)
                    .x_for_display_point(target_point, &editor.text_layout_details(window, cx))
            });

        let point = state
            .position_map
            .point_for_position(point(click_x, px(0.)));
        assert_eq!(point.nearest_valid, target_point);
    }

    #[gpui::test]
    fn test_navigation_overlay_covered_text_highlights_are_replaced(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple("overlay replacement", cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let editor = window.root(cx).unwrap();

        editor.update(cx, |editor, cx| {
            let buffer_snapshot = editor.buffer().read(cx).snapshot(cx);
            let target_start = buffer_snapshot.anchor_after(Point::new(0, 0));
            let target_end = buffer_snapshot.anchor_after(Point::new(0, 7));
            let covered_text_end = buffer_snapshot.anchor_after(Point::new(0, 2));

            editor.set_navigation_overlays(
                PRIMARY_NAVIGATION_OVERLAY_KEY,
                vec![navigation_overlay(
                    "ov",
                    target_start..target_end,
                    Some(target_start..covered_text_end),
                )],
                cx,
            );
            assert!(
                editor
                    .text_highlights(
                        HighlightKey::NavigationOverlay(PRIMARY_NAVIGATION_OVERLAY_KEY),
                        cx,
                    )
                    .is_some()
            );

            editor.set_navigation_overlays(
                PRIMARY_NAVIGATION_OVERLAY_KEY,
                vec![navigation_overlay("ov", target_start..target_end, None)],
                cx,
            );
            assert!(
                editor
                    .text_highlights(
                        HighlightKey::NavigationOverlay(PRIMARY_NAVIGATION_OVERLAY_KEY),
                        cx,
                    )
                    .is_none()
            );
        });
    }

    #[gpui::test]
    async fn test_navigation_overlay_repositions_when_editor_width_changes(
        cx: &mut TestAppContext,
    ) {
        init_test(cx, |_| {});
        let text = "jump target overlay ".repeat(16);
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&text, cx);
            let mut editor = Editor::new(EditorMode::full(), buffer, None, window, cx);
            editor.set_soft_wrap_mode(language_settings::SoftWrap::EditorWidth, cx);
            editor
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();

        editor.update(cx, |editor, cx| {
            let buffer_snapshot = editor.buffer().read(cx).snapshot(cx);
            let target_start = buffer_snapshot.anchor_after(Point::new(0, 30));
            let target_end = buffer_snapshot.anchor_after(Point::new(0, 40));

            editor.set_navigation_overlays(
                PRIMARY_NAVIGATION_OVERLAY_KEY,
                vec![navigation_overlay("jj", target_start..target_end, None)],
                cx,
            );
        });

        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));
        let (_, wide_state) = cx.draw(Default::default(), size(px(520.), px(260.)), |_, _| {
            EditorElement::new(&editor, style.clone())
        });
        let (_, narrow_state) = cx.draw(Default::default(), size(px(140.), px(260.)), |_, _| {
            EditorElement::new(&editor, style.clone())
        });

        let wide_label_layouts = navigation_label_layouts(&wide_state);
        let narrow_label_layouts = navigation_label_layouts(&narrow_state);

        assert_eq!(wide_label_layouts.len(), 1);
        assert_eq!(narrow_label_layouts.len(), 1);

        let wide_label_origin = wide_label_layouts[0].origin;
        let narrow_label_origin = narrow_label_layouts[0].origin;

        assert!(
            narrow_label_origin.y > wide_label_origin.y,
            "expected inline label to move to a later wrapped row when the editor narrows"
        );
        assert!(
            narrow_label_origin.x < wide_label_origin.x,
            "expected inline label to recompute its horizontal position for the wrapped row"
        );
    }

    #[gpui::test]
    fn test_layout_line_numbers(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&sample_text(6, 6, 'a'), cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });

        let editor = window.root(cx).unwrap();
        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        let line_height = window
            .update(cx, |_, window, _| {
                style.text.line_height_in_pixels(window.rem_size())
            })
            .unwrap();
        let element = EditorElement::new(&editor, style);
        let snapshot = window
            .update(cx, |editor, window, cx| editor.snapshot(window, cx))
            .unwrap();

        let layouts = cx
            .update_window(*window, |_, window, cx| {
                element.layout_line_numbers(
                    &test_gutter(line_height, &snapshot),
                    &BTreeMap::default(),
                    Some(DisplayRow(0)),
                    window,
                    cx,
                )
            })
            .unwrap();
        assert_eq!(layouts.len(), 6);

        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(0)..DisplayRow(6)),
                    DisplayRow(3),
                    false,
                )
            })
            .unwrap();
        assert_eq!(relative_rows[&DisplayRow(0)], 3);
        assert_eq!(relative_rows[&DisplayRow(1)], 2);
        assert_eq!(relative_rows[&DisplayRow(2)], 1);
        // current line has no relative number
        assert!(!relative_rows.contains_key(&DisplayRow(3)));
        assert_eq!(relative_rows[&DisplayRow(4)], 1);
        assert_eq!(relative_rows[&DisplayRow(5)], 2);

        // works if cursor is before screen
        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(3)..DisplayRow(6)),
                    DisplayRow(1),
                    false,
                )
            })
            .unwrap();
        assert_eq!(relative_rows.len(), 3);
        assert_eq!(relative_rows[&DisplayRow(3)], 2);
        assert_eq!(relative_rows[&DisplayRow(4)], 3);
        assert_eq!(relative_rows[&DisplayRow(5)], 4);

        // works if cursor is after screen
        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(0)..DisplayRow(3)),
                    DisplayRow(6),
                    false,
                )
            })
            .unwrap();
        assert_eq!(relative_rows.len(), 3);
        assert_eq!(relative_rows[&DisplayRow(0)], 5);
        assert_eq!(relative_rows[&DisplayRow(1)], 4);
        assert_eq!(relative_rows[&DisplayRow(2)], 3);

        let gutter = Gutter {
            row_infos: &(0..6)
                .map(|row| RowInfo {
                    buffer_row: Some(row),
                    diff_status: (row == DELETED_LINE).then(|| {
                        DiffHunkStatus::deleted(
                            buffer_diff::DiffHunkSecondaryStatus::NoSecondaryHunk,
                        )
                    }),
                    ..Default::default()
                })
                .collect::<Vec<_>>(),
            ..test_gutter(line_height, &snapshot)
        };

        const DELETED_LINE: u32 = 3;
        let layouts = cx
            .update_window(*window, |_, window, cx| {
                element.layout_line_numbers(
                    &gutter,
                    &BTreeMap::default(),
                    Some(DisplayRow(0)),
                    window,
                    cx,
                )
            })
            .unwrap();
        assert_eq!(layouts.len(), 5,);
        assert!(
            layouts.get(&MultiBufferRow(DELETED_LINE)).is_none(),
            "Deleted line should not have a line number"
        );
    }

    #[gpui::test]
    async fn test_layout_line_numbers_with_folded_lines(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let python_lang = languages::language("python", tree_sitter_python::LANGUAGE.into());

        let window = cx.add_window(|window, cx| {
            let buffer = cx.new(|cx| {
                Buffer::local(
                    indoc::indoc! {"
                        fn test() -> int {
                            return 2;
                        }

                        fn another_test() -> int {
                            # This is a very peculiar method that is hard to grasp.
                            return 4;
                        }
                    "},
                    cx,
                )
                .with_language(python_lang, cx)
            });

            let buffer = MultiBuffer::build_from_buffer(buffer, cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });

        let editor = window.root(cx).unwrap();
        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        let line_height = window
            .update(cx, |_, window, _| {
                style.text.line_height_in_pixels(window.rem_size())
            })
            .unwrap();
        let element = EditorElement::new(&editor, style);
        let snapshot = window
            .update(cx, |editor, window, cx| {
                editor.fold_at(MultiBufferRow(0), window, cx);
                editor.snapshot(window, cx)
            })
            .unwrap();

        let layouts = cx
            .update_window(*window, |_, window, cx| {
                element.layout_line_numbers(
                    &test_gutter(line_height, &snapshot),
                    &BTreeMap::default(),
                    Some(DisplayRow(3)),
                    window,
                    cx,
                )
            })
            .unwrap();
        assert_eq!(layouts.len(), 6);

        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(0)..DisplayRow(6)),
                    DisplayRow(3),
                    false,
                )
            })
            .unwrap();
        assert_eq!(relative_rows[&DisplayRow(0)], 3);
        assert_eq!(relative_rows[&DisplayRow(1)], 2);
        assert_eq!(relative_rows[&DisplayRow(2)], 1);
        // current line has no relative number
        assert!(!relative_rows.contains_key(&DisplayRow(3)));
        assert_eq!(relative_rows[&DisplayRow(4)], 1);
        assert_eq!(relative_rows[&DisplayRow(5)], 2);
    }

    #[gpui::test]
    fn test_layout_line_numbers_wrapping(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&sample_text(6, 6, 'a'), cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });

        update_test_language_settings(cx, &|s| {
            s.defaults.preferred_line_length = Some(5_u32);
            s.defaults.soft_wrap = Some(language_settings::SoftWrap::Bounded);
        });

        let editor = window.root(cx).unwrap();
        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        let line_height = window
            .update(cx, |_, window, _| {
                style.text.line_height_in_pixels(window.rem_size())
            })
            .unwrap();
        let element = EditorElement::new(&editor, style);
        let snapshot = window
            .update(cx, |editor, window, cx| editor.snapshot(window, cx))
            .unwrap();

        let layouts = cx
            .update_window(*window, |_, window, cx| {
                element.layout_line_numbers(
                    &test_gutter(line_height, &snapshot),
                    &BTreeMap::default(),
                    Some(DisplayRow(0)),
                    window,
                    cx,
                )
            })
            .unwrap();
        assert_eq!(layouts.len(), 3);

        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(0)..DisplayRow(6)),
                    DisplayRow(3),
                    true,
                )
            })
            .unwrap();

        assert_eq!(relative_rows[&DisplayRow(0)], 3);
        assert_eq!(relative_rows[&DisplayRow(1)], 2);
        assert_eq!(relative_rows[&DisplayRow(2)], 1);
        // current line has no relative number
        assert!(!relative_rows.contains_key(&DisplayRow(3)));
        assert_eq!(relative_rows[&DisplayRow(4)], 1);
        assert_eq!(relative_rows[&DisplayRow(5)], 2);

        let layouts = cx
            .update_window(*window, |_, window, cx| {
                element.layout_line_numbers(
                    &Gutter {
                        row_infos: &(0..6)
                            .map(|row| RowInfo {
                                buffer_row: Some(row),
                                diff_status: Some(DiffHunkStatus::deleted(
                                    buffer_diff::DiffHunkSecondaryStatus::NoSecondaryHunk,
                                )),
                                ..Default::default()
                            })
                            .collect::<Vec<_>>(),
                        ..test_gutter(line_height, &snapshot)
                    },
                    &BTreeMap::from_iter([(DisplayRow(0), LineHighlightSpec::default())]),
                    Some(DisplayRow(0)),
                    window,
                    cx,
                )
            })
            .unwrap();
        assert!(
            layouts.is_empty(),
            "Deleted lines should have no line number"
        );

        let relative_rows = window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);
                snapshot.calculate_relative_line_numbers(
                    &(DisplayRow(0)..DisplayRow(6)),
                    DisplayRow(3),
                    true,
                )
            })
            .unwrap();

        // Deleted lines should still have relative numbers
        assert_eq!(relative_rows[&DisplayRow(0)], 3);
        assert_eq!(relative_rows[&DisplayRow(1)], 2);
        assert_eq!(relative_rows[&DisplayRow(2)], 1);
        // current line, even if deleted, has no relative number
        assert!(!relative_rows.contains_key(&DisplayRow(3)));
        assert_eq!(relative_rows[&DisplayRow(4)], 1);
        assert_eq!(relative_rows[&DisplayRow(5)], 2);
    }

    #[gpui::test]
    async fn test_relative_line_numbers_after_scrolling_wrapped_line(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple("", cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });

        update_test_language_settings(
            cx,
            &|settings: &mut settings::AllLanguageSettingsContent| {
                settings.defaults.soft_wrap = Some(language_settings::SoftWrap::Bounded);
                settings.defaults.preferred_line_length = Some(10);
            },
        );

        window
            .update(cx, |editor, _window, cx| {
                let text = format!("{}\nshort line", "a".repeat(100));
                editor.buffer.update(cx, |buffer, cx| {
                    buffer.edit([(Point::default()..Point::default(), text)], None, cx);
                });
            })
            .unwrap();
        cx.run_until_parked();

        window
            .update(cx, |editor, window, cx| {
                let snapshot = editor.snapshot(window, cx);

                let line_1_display_row = Point::new(1, 0).to_display_point(&snapshot).row();
                assert!(
                    line_1_display_row.0 > 1,
                    "Line 0 should wrap into multiple rows"
                );

                let start_row = DisplayRow(1);
                let relative_rows = snapshot.calculate_relative_line_numbers(
                    &(start_row..line_1_display_row.next_row()),
                    line_1_display_row,
                    false,
                );

                // If the bug exists, line_1_display_row would have a non-zero relative number
                // and would be included in the map. It should be 0 (and thus omitted).
                assert!(!relative_rows.contains_key(&line_1_display_row));
            })
            .unwrap();
    }

    #[gpui::test]
    fn test_scrollbar_cursors_past_marker_limit(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&"a\n".repeat(200), cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let editor = window.root(cx).unwrap();
        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        let element = EditorElement::new(&editor, style);

        let mut scrollbar_cursors = |cursor_count: u32, visible_rows: Range<u32>| {
            let snapshot = window
                .update(cx, |editor, window, cx| {
                    editor.change_selections(SelectionEffects::no_scroll(), window, cx, |s| {
                        s.select_ranges(
                            (0..cursor_count).map(|row| Point::new(row, 0)..Point::new(row, 0)),
                        );
                    });
                    editor.snapshot(window, cx)
                })
                .unwrap();
            let visible_rows = DisplayRow(visible_rows.start)..DisplayRow(visible_rows.end);
            cx.update(|cx| element.collect_scrollbar_cursors(&snapshot, &visible_rows, cx))
        };

        let cursors = scrollbar_cursors(100, 0..10);
        assert_eq!(cursors.markers.len(), 100);
        assert!(cursors.any_non_visible);
        assert!(!scrollbar_cursors(100, 0..200).any_non_visible);

        let cursors = scrollbar_cursors(101, 0..10);
        assert_eq!(cursors.markers.len(), 0);
        assert!(cursors.any_non_visible);
        assert!(!scrollbar_cursors(101, 0..200).any_non_visible);
    }

    #[gpui::test]
    fn test_scrollbar_cursor_markers(cx: &mut TestAppContext) {
        init_test(cx, |_| {});
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&"a\n".repeat(200), cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));
        let element = EditorElement::new(&editor, style);

        // Let the scrollbar auto-hide, so that only a cursor out of sight keeps it shown.
        cx.set_global(ui::scrollbars::ScrollbarAutoHide(true));
        editor.update_in(cx, |editor, window, cx| {
            editor.scroll_manager.show_scrollbars(window, cx)
        });
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();

        let layout_scrollbars = |cursor_row: u32, cx: &mut VisualTestContext| {
            let snapshot = editor.update_in(cx, |editor, window, cx| {
                editor.change_selections(SelectionEffects::no_scroll(), window, cx, |s| {
                    s.select_ranges([Point::new(cursor_row, 0)..Point::new(cursor_row, 0)]);
                });
                editor.snapshot(window, cx)
            });
            let editor_bounds = Bounds::new(point(px(0.), px(0.)), size(px(500.), px(500.)));
            let layout_information = ScrollbarLayoutInformation {
                editor_bounds,
                scroll_range: size(px(500.), px(4000.)),
                glyph_grid_cell: size(px(10.), px(20.)),
            };
            let mut scrollbars = None;
            // Laying out scrollbars inserts hitboxes, which is only allowed while drawing.
            cx.draw(editor_bounds.origin, editor_bounds.size, |window, cx| {
                scrollbars = element.layout_scrollbars(
                    &snapshot,
                    &layout_information,
                    gpui::Point::default(),
                    gpui::Point::default(),
                    &(DisplayRow(0)..DisplayRow(10)),
                    px(0.),
                    editor_bounds.size.width,
                    window,
                    cx,
                );
                gpui::Empty
            });
            scrollbars.unwrap()
        };

        let scrollbars = layout_scrollbars(0, cx);
        assert!(!scrollbars.visible);
        assert!(scrollbars.cursor_markers.is_empty());

        let scrollbars = layout_scrollbars(150, cx);
        assert!(scrollbars.visible);
        assert_eq!(
            scrollbars
                .cursor_markers
                .iter()
                .map(|(position, _)| position.row())
                .collect::<Vec<_>>(),
            [DisplayRow(150)]
        );

        use gpui::UpdateGlobal as _;

        cx.update(|_, cx| {
            settings::SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    settings.editor.scrollbar.get_or_insert_default().cursors = Some(false);
                });
            });
        });
        let scrollbars = layout_scrollbars(150, cx);
        assert!(scrollbars.visible);
        assert!(scrollbars.cursor_markers.is_empty());

        cx.update(|_, cx| {
            settings::SettingsStore::update_global(cx, |store, cx| {
                store.update_user_settings(cx, |settings| {
                    let scrollbar = settings.editor.scrollbar.get_or_insert_default();
                    scrollbar.cursors = Some(true);
                    scrollbar.show = Some(settings::ShowScrollbar::Always);
                });
            });
        });
        let scrollbars = layout_scrollbars(0, cx);
        assert!(scrollbars.visible);
        assert_eq!(
            scrollbars
                .cursor_markers
                .iter()
                .map(|(position, _)| position.row())
                .collect::<Vec<_>>(),
            [DisplayRow(0)]
        );
    }

    #[gpui::test]
    async fn test_vim_visual_selections(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(&(sample_text(6, 6, 'a') + "\n"), cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));

        window
            .update(cx, |editor, window, cx| {
                editor.cursor_offset_on_selection = true;
                editor.change_selections(SelectionEffects::no_scroll(), window, cx, |s| {
                    s.select_ranges([
                        Point::new(0, 0)..Point::new(1, 0),
                        Point::new(3, 2)..Point::new(3, 3),
                        Point::new(5, 6)..Point::new(6, 0),
                    ]);
                });
            })
            .unwrap();

        let (_, state) = cx.draw(
            point(px(500.), px(500.)),
            size(px(500.), px(500.)),
            |_, _| EditorElement::new(&editor, style),
        );

        assert_eq!(state.selections.len(), 1);
        let local_selections = &state.selections[0].1;
        assert_eq!(local_selections.len(), 3);
        // moves cursor back one line
        assert_eq!(
            local_selections[0].head,
            DisplayPoint::new(DisplayRow(0), 6)
        );
        assert_eq!(
            local_selections[0].range,
            DisplayPoint::new(DisplayRow(0), 0)..DisplayPoint::new(DisplayRow(1), 0)
        );

        // moves cursor back one column
        assert_eq!(
            local_selections[1].range,
            DisplayPoint::new(DisplayRow(3), 2)..DisplayPoint::new(DisplayRow(3), 3)
        );
        assert_eq!(
            local_selections[1].head,
            DisplayPoint::new(DisplayRow(3), 2)
        );

        // displays the trailing newline cursor on the preceding row
        assert_eq!(
            local_selections[2].range,
            DisplayPoint::new(DisplayRow(5), 6)..DisplayPoint::new(DisplayRow(6), 0)
        );
        assert_eq!(
            local_selections[2].head,
            DisplayPoint::new(DisplayRow(5), 6)
        );

        // active lines does not include 1 (even though the range of the selection does)
        assert_eq!(
            state.active_rows.keys().cloned().collect::<Vec<_>>(),
            vec![DisplayRow(0), DisplayRow(3), DisplayRow(5)]
        );
    }

    #[gpui::test]
    fn test_layout_with_placeholder_text_and_blocks(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple("", cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));
        window
            .update(cx, |editor, window, cx| {
                editor.set_placeholder_text("hello", window, cx);
                editor.insert_blocks(
                    [BlockProperties {
                        style: BlockStyle::Fixed,
                        placement: BlockPlacement::Above(Anchor::Min),
                        height: Some(3),
                        render: Arc::new(|cx| div().h(3. * cx.window.line_height()).into_any()),
                        priority: 0,
                    }],
                    None,
                    cx,
                );

                // Blur the editor so that it displays placeholder text.
                window.blur(cx);
            })
            .unwrap();

        let (_, state) = cx.draw(
            point(px(500.), px(500.)),
            size(px(500.), px(500.)),
            |_, _| EditorElement::new(&editor, style),
        );
        assert_eq!(state.position_map.line_layouts.len(), 4);
        assert_eq!(state.line_numbers.len(), 1);
        assert_eq!(
            state
                .line_numbers
                .get(&MultiBufferRow(0))
                .map(|line_number| line_number
                    .segments
                    .first()
                    .unwrap()
                    .shaped_line
                    .text
                    .as_ref()),
            Some("1")
        );
    }

    #[gpui::test]
    fn test_all_invisibles_drawing(cx: &mut TestAppContext) {
        const TAB_SIZE: u32 = 4;

        let input_text = "\t \t|\t| a b";
        let expected_invisibles = vec![
            Invisible::Tab {
                line_start_offset: 0,
                line_end_offset: TAB_SIZE as usize,
            },
            Invisible::Whitespace {
                line_start_offset: TAB_SIZE as usize,
                line_end_offset: TAB_SIZE as usize + 1,
            },
            Invisible::Tab {
                line_start_offset: TAB_SIZE as usize + 1,
                line_end_offset: TAB_SIZE as usize * 2,
            },
            Invisible::Tab {
                line_start_offset: TAB_SIZE as usize * 2 + 1,
                line_end_offset: TAB_SIZE as usize * 3,
            },
            Invisible::Whitespace {
                line_start_offset: TAB_SIZE as usize * 3 + 1,
                line_end_offset: TAB_SIZE as usize * 3 + 2,
            },
            Invisible::Whitespace {
                line_start_offset: TAB_SIZE as usize * 3 + 3,
                line_end_offset: TAB_SIZE as usize * 3 + 4,
            },
        ];
        assert_eq!(
            expected_invisibles.len(),
            input_text
                .chars()
                .filter(|initial_char| initial_char.is_whitespace())
                .count(),
            "Hardcoded expected invisibles differ from the actual ones in '{input_text}'"
        );

        for show_line_numbers in [true, false] {
            init_test(cx, |s| {
                s.defaults.show_whitespaces = Some(ShowWhitespaceSetting::All);
                s.defaults.tab_size = NonZeroU32::new(TAB_SIZE);
            });

            let actual_invisibles = collect_invisibles_from_new_editor(
                cx,
                EditorMode::full(),
                input_text,
                px(500.0),
                show_line_numbers,
            );

            assert_eq!(expected_invisibles, actual_invisibles);
        }
    }

    #[gpui::test]
    fn test_multibyte_whitespace_uses_utf8_byte_offsets(cx: &mut TestAppContext) {
        init_test(cx, |s| {
            s.defaults.show_whitespaces = Some(ShowWhitespaceSetting::All);
        });

        // Regression test for #49186. NBSP (U+00A0) is rendered via the invisible
        // character `replacement` pipeline, which flushes the internal `line`
        // scratch buffer mid-line. Any whitespace invisible that follows must use
        // the absolute byte offset within the logical line (here: byte 4 for the
        // trailing ASCII space), not an offset relative to the post-flush buffer.
        let actual_invisibles = collect_invisibles_from_new_editor(
            cx,
            EditorMode::full(),
            "a\u{00A0}b ",
            px(500.0),
            false,
        );

        assert_eq!(
            actual_invisibles,
            vec![Invisible::Whitespace {
                line_start_offset: 4,
                line_end_offset: 5,
            }]
        );
    }

    #[gpui::test]
    fn test_replacement_chunks_are_clipped_to_max_line_len(cx: &mut TestAppContext) {
        init_test(cx, |_| {});

        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple("", cx);
            Editor::new(EditorMode::full(), buffer, None, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();
        let style = cx.update(|_, cx| editor.update(cx, |editor, cx| editor.style(cx).clone()));
        let editor_mode = EditorMode::full();
        let max_line_len = "\u{00a0}abcdef".len();

        window
            .update(cx, |_, window, cx| {
                let chunks = std::iter::once(HighlightedChunk {
                    text: "\u{00a0}",
                    style: None,
                    is_tab: false,
                    is_inlay: false,
                    replacement: Some(ChunkReplacement::Str("\u{2007}".into())),
                })
                .chain(std::iter::once(HighlightedChunk {
                    text: "abcdefghi",
                    style: None,
                    is_tab: false,
                    is_inlay: false,
                    replacement: None,
                }))
                .chain(
                    std::iter::repeat_with(|| HighlightedChunk {
                        text: "\u{00a0}",
                        style: None,
                        is_tab: false,
                        is_inlay: false,
                        replacement: Some(ChunkReplacement::Str("\u{2007}".into())),
                    })
                    .take(8),
                );

                let layouts = LineWithInvisibles::from_chunks(
                    chunks,
                    &style,
                    max_line_len,
                    1,
                    &editor_mode,
                    px(500.),
                    |_| false,
                    &[],
                    window,
                    cx,
                );

                assert_eq!(layouts.len(), 1);
                assert_eq!(layouts[0].len, max_line_len);
                assert!(layouts[0].fragments.len() <= max_line_len);
            })
            .unwrap();
    }

    #[gpui::test]
    fn test_invisibles_dont_appear_in_certain_editors(cx: &mut TestAppContext) {
        init_test(cx, |s| {
            s.defaults.show_whitespaces = Some(ShowWhitespaceSetting::All);
            s.defaults.tab_size = NonZeroU32::new(4);
        });

        for editor_mode_without_invisibles in [
            EditorMode::SingleLine,
            EditorMode::AutoHeight {
                min_lines: 1,
                max_lines: Some(100),
            },
        ] {
            for show_line_numbers in [true, false] {
                let invisibles = collect_invisibles_from_new_editor(
                    cx,
                    editor_mode_without_invisibles.clone(),
                    "\t\t\t| | a b",
                    px(500.0),
                    show_line_numbers,
                );
                assert!(
                    invisibles.is_empty(),
                    "For editor mode {editor_mode_without_invisibles:?} no invisibles was expected but got {invisibles:?}"
                );
            }
        }
    }

    #[gpui::test]
    #[allow(
        clippy::while_float,
        reason = "the test advances by a fixed step, so the loop terminates"
    )]
    fn test_wrapped_invisibles_drawing(cx: &mut TestAppContext) {
        let tab_size = 4;
        let input_text = "a\tbcd     ".repeat(9);
        let repeated_invisibles = [
            Invisible::Tab {
                line_start_offset: 1,
                line_end_offset: tab_size as usize,
            },
            Invisible::Whitespace {
                line_start_offset: tab_size as usize + 3,
                line_end_offset: tab_size as usize + 4,
            },
            Invisible::Whitespace {
                line_start_offset: tab_size as usize + 4,
                line_end_offset: tab_size as usize + 5,
            },
            Invisible::Whitespace {
                line_start_offset: tab_size as usize + 5,
                line_end_offset: tab_size as usize + 6,
            },
            Invisible::Whitespace {
                line_start_offset: tab_size as usize + 6,
                line_end_offset: tab_size as usize + 7,
            },
            Invisible::Whitespace {
                line_start_offset: tab_size as usize + 7,
                line_end_offset: tab_size as usize + 8,
            },
        ];
        let expected_invisibles = std::iter::once(repeated_invisibles)
            .cycle()
            .take(9)
            .flatten()
            .collect::<Vec<_>>();
        assert_eq!(
            expected_invisibles.len(),
            input_text
                .chars()
                .filter(|initial_char| initial_char.is_whitespace())
                .count(),
            "Hardcoded expected invisibles differ from the actual ones in '{input_text}'"
        );
        info!("Expected invisibles: {expected_invisibles:?}");

        init_test(cx, |_| {});

        // Put the same string with repeating whitespace pattern into editors of various size,
        // take deliberately small steps during resizing, to put all whitespace kinds near the wrap point.
        let resize_step = 10.0;
        let mut editor_width = 200.0;
        while editor_width <= 1000.0 {
            for show_line_numbers in [true, false] {
                update_test_language_settings(cx, &|s| {
                    s.defaults.tab_size = NonZeroU32::new(tab_size);
                    s.defaults.show_whitespaces = Some(ShowWhitespaceSetting::All);
                    s.defaults.preferred_line_length = Some(editor_width as u32);
                    s.defaults.soft_wrap = Some(language_settings::SoftWrap::Bounded);
                });

                let actual_invisibles = collect_invisibles_from_new_editor(
                    cx,
                    EditorMode::full(),
                    &input_text,
                    px(editor_width),
                    show_line_numbers,
                );

                // Whatever the editor size is, ensure it has the same invisible kinds in the same order
                // (no good guarantees about the offsets: wrapping could trigger padding and its tests should check the offsets).
                let mut i = 0;
                for (actual_index, actual_invisible) in actual_invisibles.iter().enumerate() {
                    i = actual_index;
                    match expected_invisibles.get(i) {
                        Some(expected_invisible) => match (expected_invisible, actual_invisible) {
                            (Invisible::Whitespace { .. }, Invisible::Whitespace { .. })
                            | (Invisible::Tab { .. }, Invisible::Tab { .. }) => {}
                            _ => {
                                panic!(
                                    "At index {i}, expected invisible {expected_invisible:?} does not match actual {actual_invisible:?} by kind. Actual invisibles: {actual_invisibles:?}"
                                )
                            }
                        },
                        None => {
                            panic!("Unexpected extra invisible {actual_invisible:?} at index {i}")
                        }
                    }
                }
                let missing_expected_invisibles = &expected_invisibles[i + 1..];
                assert!(
                    missing_expected_invisibles.is_empty(),
                    "Missing expected invisibles after index {i}: {missing_expected_invisibles:?}"
                );

                editor_width += resize_step;
            }
        }
    }

    fn collect_invisibles_from_new_editor(
        cx: &mut TestAppContext,
        editor_mode: EditorMode,
        input_text: &str,
        editor_width: Pixels,
        show_line_numbers: bool,
    ) -> Vec<Invisible> {
        info!(
            "Creating editor with mode {editor_mode:?}, width {}px and text '{input_text}'",
            f32::from(editor_width)
        );
        let window = cx.add_window(|window, cx| {
            let buffer = MultiBuffer::build_simple(input_text, cx);
            Editor::new(editor_mode, buffer, None, window, cx)
        });
        let cx = &mut VisualTestContext::from_window(*window, cx);
        let editor = window.root(cx).unwrap();

        let style = editor.update(cx, |editor, cx| editor.style(cx).clone());
        window
            .update(cx, |editor, _, cx| {
                editor.set_soft_wrap_mode(language_settings::SoftWrap::EditorWidth, cx);
                editor.set_wrap_width(Some(editor_width), cx);
                editor.set_show_line_numbers(show_line_numbers, cx);
            })
            .unwrap();
        let (_, state) = cx.draw(
            point(px(500.), px(500.)),
            size(px(500.), px(500.)),
            |_, _| EditorElement::new(&editor, style),
        );
        state
            .position_map
            .line_layouts
            .iter()
            .flat_map(|line_with_invisibles| &line_with_invisibles.invisibles)
            .cloned()
            .collect()
    }

    #[gpui::test]
    fn test_merge_overlapping_ranges() {
        let base_bg = Hsla::white();
        let color1 = Hsla {
            h: 0.0,
            s: 0.5,
            l: 0.5,
            a: 0.5,
        };
        let color2 = Hsla {
            h: 120.0,
            s: 0.5,
            l: 0.5,
            a: 0.5,
        };

        let display_point = |col| DisplayPoint::new(DisplayRow(0), col);
        let cols = |v: &Vec<(Range<DisplayPoint>, Hsla)>| -> Vec<(u32, u32)> {
            v.iter()
                .map(|(r, _)| (r.start.column(), r.end.column()))
                .collect()
        };

        // Test overlapping ranges blend colors
        let overlapping = vec![
            (display_point(5)..display_point(15), color1),
            (display_point(10)..display_point(20), color2),
        ];
        let result = EditorElement::merge_overlapping_ranges(overlapping, base_bg);
        assert_eq!(cols(&result), vec![(5, 10), (10, 15), (15, 20)]);

        // Test middle segment should have blended color
        let blended = Hsla::blend(Hsla::blend(base_bg, color1), color2);
        assert_eq!(result[1].1, blended);

        // Test adjacent same-color ranges merge
        let adjacent_same = vec![
            (display_point(5)..display_point(10), color1),
            (display_point(10)..display_point(15), color1),
        ];
        let result = EditorElement::merge_overlapping_ranges(adjacent_same, base_bg);
        assert_eq!(cols(&result), vec![(5, 15)]);

        // Test contained range splits
        let contained = vec![
            (display_point(5)..display_point(20), color1),
            (display_point(10)..display_point(15), color2),
        ];
        let result = EditorElement::merge_overlapping_ranges(contained, base_bg);
        assert_eq!(cols(&result), vec![(5, 10), (10, 15), (15, 20)]);

        // Test multiple overlaps split at every boundary
        let color3 = Hsla {
            h: 240.0,
            s: 0.5,
            l: 0.5,
            a: 0.5,
        };
        let complex = vec![
            (display_point(5)..display_point(12), color1),
            (display_point(8)..display_point(16), color2),
            (display_point(10)..display_point(14), color3),
        ];
        let result = EditorElement::merge_overlapping_ranges(complex, base_bg);
        assert_eq!(
            cols(&result),
            vec![(5, 8), (8, 10), (10, 12), (12, 14), (14, 16)]
        );
    }

    #[gpui::test]
    fn test_bg_segments_per_row() {
        let base_bg = Hsla::white();

        // Case A: selection spans three display rows: row 1 [5, end), full row 2, row 3 [0, 7)
        {
            let selection_color = Hsla {
                h: 200.0,
                s: 0.5,
                l: 0.5,
                a: 0.5,
            };
            let player_color = PlayerColor {
                cursor: selection_color,
                background: selection_color,
                selection: selection_color,
            };

            let spanning_selection = SelectionLayout {
                id: 0,
                head: DisplayPoint::new(DisplayRow(3), 7),
                cursor_shape: CursorShape::Bar,
                is_newest: true,
                is_local: true,
                range: DisplayPoint::new(DisplayRow(1), 5)..DisplayPoint::new(DisplayRow(3), 7),
                active_rows: DisplayRow(1)..DisplayRow(4),
                user_name: None,
            };

            let selections = vec![(player_color, vec![spanning_selection])];
            let result = EditorElement::bg_segments_per_row(
                DisplayRow(0)..DisplayRow(5),
                &selections,
                [].into_iter(),
                base_bg,
            );

            assert_eq!(result.len(), 5);
            assert!(result[0].is_empty());
            assert_eq!(result[1].len(), 1);
            assert_eq!(result[2].len(), 1);
            assert_eq!(result[3].len(), 1);
            assert!(result[4].is_empty());

            assert_eq!(result[1][0].0.start, DisplayPoint::new(DisplayRow(1), 5));
            assert_eq!(result[1][0].0.end.row(), DisplayRow(1));
            assert_eq!(result[1][0].0.end.column(), u32::MAX);
            assert_eq!(result[2][0].0.start, DisplayPoint::new(DisplayRow(2), 0));
            assert_eq!(result[2][0].0.end.row(), DisplayRow(2));
            assert_eq!(result[2][0].0.end.column(), u32::MAX);
            assert_eq!(result[3][0].0.start, DisplayPoint::new(DisplayRow(3), 0));
            assert_eq!(result[3][0].0.end, DisplayPoint::new(DisplayRow(3), 7));
        }

        // Case B: selection ends exactly at the start of row 3, excluding row 3
        {
            let selection_color = Hsla {
                h: 120.0,
                s: 0.5,
                l: 0.5,
                a: 0.5,
            };
            let player_color = PlayerColor {
                cursor: selection_color,
                background: selection_color,
                selection: selection_color,
            };

            let selection = SelectionLayout {
                id: 0,
                head: DisplayPoint::new(DisplayRow(2), 0),
                cursor_shape: CursorShape::Bar,
                is_newest: true,
                is_local: true,
                range: DisplayPoint::new(DisplayRow(1), 5)..DisplayPoint::new(DisplayRow(3), 0),
                active_rows: DisplayRow(1)..DisplayRow(3),
                user_name: None,
            };

            let selections = vec![(player_color, vec![selection])];
            let result = EditorElement::bg_segments_per_row(
                DisplayRow(0)..DisplayRow(4),
                &selections,
                [].into_iter(),
                base_bg,
            );

            assert_eq!(result.len(), 4);
            assert!(result[0].is_empty());
            assert_eq!(result[1].len(), 1);
            assert_eq!(result[2].len(), 1);
            assert!(result[3].is_empty());

            assert_eq!(result[1][0].0.start, DisplayPoint::new(DisplayRow(1), 5));
            assert_eq!(result[1][0].0.end.row(), DisplayRow(1));
            assert_eq!(result[1][0].0.end.column(), u32::MAX);
            assert_eq!(result[2][0].0.start, DisplayPoint::new(DisplayRow(2), 0));
            assert_eq!(result[2][0].0.end.row(), DisplayRow(2));
            assert_eq!(result[2][0].0.end.column(), u32::MAX);
        }
    }

    #[cfg(test)]
    fn generate_test_run(len: usize, color: Hsla) -> TextRun {
        TextRun {
            len,
            color,
            ..Default::default()
        }
    }

    #[gpui::test]
    fn test_split_runs_by_bg_segments(cx: &mut gpui::TestAppContext) {
        init_test(cx, |_| {});

        let dx = |start: u32, end: u32| {
            DisplayPoint::new(DisplayRow(0), start)..DisplayPoint::new(DisplayRow(0), end)
        };

        let text_color = Hsla {
            h: 210.0,
            s: 0.1,
            l: 0.4,
            a: 1.0,
        };
        let bg_1 = Hsla {
            h: 30.0,
            s: 0.6,
            l: 0.8,
            a: 1.0,
        };
        let bg_2 = Hsla {
            h: 200.0,
            s: 0.6,
            l: 0.2,
            a: 1.0,
        };
        let min_contrast = 45.0;
        let adjusted_bg1 = ensure_minimum_contrast(text_color, bg_1, min_contrast);
        let adjusted_bg2 = ensure_minimum_contrast(text_color, bg_2, min_contrast);

        // Case A: single run; disjoint segments inside the run
        {
            let runs = vec![generate_test_run(20, text_color)];
            let segs = vec![(dx(5, 10), bg_1), (dx(12, 16), bg_2)];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 0);
            // Expected slices: [0,5) [5,10) [10,12) [12,16) [16,20)
            assert_eq!(
                out.iter().map(|r| r.len).collect::<Vec<_>>(),
                vec![5, 5, 2, 4, 4]
            );
            assert_eq!(out[0].color, text_color);
            assert_eq!(out[1].color, adjusted_bg1);
            assert_eq!(out[2].color, text_color);
            assert_eq!(out[3].color, adjusted_bg2);
            assert_eq!(out[4].color, text_color);
        }

        // Case B: multiple runs; segment extends to end of line (u32::MAX)
        {
            let runs = vec![
                generate_test_run(8, text_color),
                generate_test_run(7, text_color),
            ];
            let segs = vec![(dx(6, u32::MAX), bg_1)];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 0);
            // Expected slices across runs: [0,6) [6,8) | [0,7)
            assert_eq!(out.iter().map(|r| r.len).collect::<Vec<_>>(), vec![6, 2, 7]);
            assert_eq!(out[0].color, text_color);
            assert_eq!(out[1].color, adjusted_bg1);
            assert_eq!(out[2].color, adjusted_bg1);
        }

        // Case C: multi-byte characters
        {
            // for text: "Hello 🌍 世界!"
            let runs = vec![
                generate_test_run(5, text_color), // "Hello"
                generate_test_run(6, text_color), // " 🌍 "
                generate_test_run(6, text_color), // "世界"
                generate_test_run(1, text_color), // "!"
            ];
            // selecting "🌍 世"
            let segs = vec![(dx(6, 14), bg_1)];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 0);
            // "Hello" | " " | "🌍 " | "世" | "界" | "!"
            assert_eq!(
                out.iter().map(|r| r.len).collect::<Vec<_>>(),
                vec![5, 1, 5, 3, 3, 1]
            );
            assert_eq!(out[0].color, text_color); // "Hello"
            assert_eq!(out[2].color, adjusted_bg1); // "🌍 "
            assert_eq!(out[3].color, adjusted_bg1); // "世"
            assert_eq!(out[4].color, text_color); // "界"
            assert_eq!(out[5].color, text_color); // "!"
        }

        // Case D: split multiple consecutive text runs with segments
        {
            let segs = vec![
                (dx(2, 4), bg_1),   // selecting "cd"
                (dx(4, 8), bg_2),   // selecting "efgh"
                (dx(9, 11), bg_1),  // selecting "jk"
                (dx(12, 16), bg_2), // selecting "mnop"
                (dx(18, 19), bg_1), // selecting "s"
            ];

            // for text: "abcdef"
            let runs = vec![
                generate_test_run(2, text_color), // ab
                generate_test_run(4, text_color), // cdef
            ];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 0);
            // new splits "ab", "cd", "ef"
            assert_eq!(out.iter().map(|r| r.len).collect::<Vec<_>>(), vec![2, 2, 2]);
            assert_eq!(out[0].color, text_color);
            assert_eq!(out[1].color, adjusted_bg1);
            assert_eq!(out[2].color, adjusted_bg2);

            // for text: "ghijklmn"
            let runs = vec![
                generate_test_run(3, text_color), // ghi
                generate_test_run(2, text_color), // jk
                generate_test_run(3, text_color), // lmn
            ];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 6); // 2 + 4 from first run
            // new splits "gh", "i", "jk", "l", "mn"
            assert_eq!(
                out.iter().map(|r| r.len).collect::<Vec<_>>(),
                vec![2, 1, 2, 1, 2]
            );
            assert_eq!(out[0].color, adjusted_bg2);
            assert_eq!(out[1].color, text_color);
            assert_eq!(out[2].color, adjusted_bg1);
            assert_eq!(out[3].color, text_color);
            assert_eq!(out[4].color, adjusted_bg2);

            // for text: "opqrs"
            let runs = vec![
                generate_test_run(1, text_color), // o
                generate_test_run(4, text_color), // pqrs
            ];
            let out = LineWithInvisibles::split_runs_by_bg_segments(&runs, &segs, min_contrast, 14); // 6 + 3 + 2 + 3 from first two runs
            // new splits "o", "p", "qr", "s"
            assert_eq!(
                out.iter().map(|r| r.len).collect::<Vec<_>>(),
                vec![1, 1, 2, 1]
            );
            assert_eq!(out[0].color, adjusted_bg2);
            assert_eq!(out[1].color, adjusted_bg2);
            assert_eq!(out[2].color, text_color);
            assert_eq!(out[3].color, adjusted_bg1);
        }
    }

    #[test]
    fn test_spacer_pattern_period() {
        // line height is smaller than target height, so we just return half the line height
        assert_eq!(EditorElement::spacer_pattern_period(10.0, 20.0), 5.0);

        // line height is exactly half the target height, perfect match
        assert_eq!(EditorElement::spacer_pattern_period(20.0, 10.0), 10.0);

        // line height is close to half the target height
        assert_eq!(EditorElement::spacer_pattern_period(20.0, 9.0), 10.0);

        // line height is close to 1/4 the target height
        assert_eq!(EditorElement::spacer_pattern_period(20.0, 4.8), 5.0);
    }

    #[test]
    fn cursor_animation_supports_bar_and_block_shapes() {
        assert!(cursor_shape_supports_cursor_animation(CursorShape::Bar));
        assert!(cursor_shape_supports_cursor_animation(CursorShape::Block));
        assert!(!cursor_shape_supports_cursor_animation(
            CursorShape::Underline
        ));
        assert!(!cursor_shape_supports_cursor_animation(CursorShape::Hollow));
    }

    #[test]
    fn test_deleted_marker_base_width() {
        assert_eq!(
            EditorElement::deleted_marker_base_width(None, px(22.0)),
            px(7.0),
        );

        let boosted = EditorElement::deleted_marker_base_width(Some(6.0), px(22.0));
        assert!(
            boosted > px(6.0),
            "boosted={boosted:?} must exceed the raw custom width so the deleted pill stays visible"
        );

        assert_eq!(
            EditorElement::deleted_marker_base_width(Some(0.0), px(22.0)),
            px(0.0),
        );

        for line_height in [22.0, 40.0] {
            let widths = [1.0, 2.0, 3.0, 6.0].map(|width| {
                EditorElement::deleted_marker_base_width(Some(width), px(line_height))
            });
            assert!(
                widths.windows(2).all(|pair| pair[0] < pair[1]),
                "widths={widths:?} must grow with the custom setting"
            );
            assert!(
                widths[0] > px(line_height / 8.0),
                "widths={widths:?} must stay above the vanishing width for line_height={line_height}"
            );
        }

        assert_eq!(
            EditorElement::deleted_marker_base_width(Some(0.275 * 40.0), px(40.0)),
            px(14.0),
        );
    }

    #[gpui::test(iterations = 100)]
    fn test_random_spacer_pattern_period(mut rng: StdRng) {
        let line_height = rng.next_u32() as f32;
        let target_height = rng.next_u32() as f32;

        let result = EditorElement::spacer_pattern_period(line_height, target_height);

        let k = line_height / result;
        assert!(k - k.round() < 0.0000001); // approximately integer
        assert!((k.round() as u32).is_multiple_of(2));
    }

    #[test]
    fn test_calculate_wrap_width() {
        let editor_width = px(800.0);
        let em_width = px(8.0);

        assert_eq!(
            calculate_wrap_width(SoftWrap::GitDiff, editor_width, em_width),
            None,
        );

        assert_eq!(
            calculate_wrap_width(SoftWrap::None, editor_width, em_width),
            Some(px((MAX_LINE_LEN as f32 / 2.0 * 8.0).ceil())),
        );

        assert_eq!(
            calculate_wrap_width(SoftWrap::EditorWidth, editor_width, em_width),
            Some(px(800.0)),
        );

        assert_eq!(
            calculate_wrap_width(SoftWrap::Bounded(72), editor_width, em_width),
            Some(px((72.0 * 8.0_f32).ceil())),
        );
        assert_eq!(
            calculate_wrap_width(SoftWrap::Bounded(200), px(400.0), em_width),
            Some(px(400.0)),
        );
    }

use super::*;

impl Editor {
    pub(crate) fn active_run_indicators(
        &self,
        range: Range<Point>,
        snapshot: &EditorSnapshot,
        cx: &App,
    ) -> HashSet<DisplayRow> {
        let mut scanned_buffers = HashSet::default();
        snapshot
            .buffer_snapshot()
            .range_to_buffer_ranges(range.start..range.end)
            .into_iter()
            .flat_map(|(buffer, buffer_range, _)| {
                let rows = buffer.offset_to_point(buffer_range.start.0).row
                    ..=buffer.offset_to_point(buffer_range.end.0).row;
                self.runnables
                    .runnables_in_rows(buffer, rows, &mut scanned_buffers)
            })
            .filter_map(|tasks| {
                let multibuffer_point = tasks.offset.to_point(&snapshot.buffer_snapshot());
                if multibuffer_point < range.start || multibuffer_point > range.end {
                    return None;
                }
                let multibuffer_row = MultiBufferRow(multibuffer_point.row);
                let buffer_folded = snapshot
                    .buffer_snapshot()
                    .buffer_line_for_row(multibuffer_row)
                    .map(|(buffer_snapshot, _)| buffer_snapshot.remote_id())
                    .is_some_and(|buffer_id| self.is_buffer_folded(buffer_id, cx));
                if buffer_folded {
                    return None;
                }

                if snapshot.is_line_folded(multibuffer_row) {
                    // Skip folded indicators, unless it's the starting line of a fold.
                    if multibuffer_row
                        .0
                        .checked_sub(1)
                        .is_some_and(|previous_row| {
                            snapshot.is_line_folded(MultiBufferRow(previous_row))
                        })
                    {
                        return None;
                    }
                }

                let display_row = multibuffer_point.to_display_point(&snapshot).row();
                Some(display_row)
            })
            .collect()
    }

    pub(crate) fn active_bookmarks(
        &self,
        range: Range<DisplayRow>,
        snapshot: &EditorSnapshot,
        cx: &mut Context<Self>,
    ) -> HashSet<DisplayRow> {
        let mut bookmark_display_points = HashSet::default();

        let Some(bookmark_store) = self.bookmark_store.clone() else {
            return bookmark_display_points;
        };

        if bookmark_store.read(cx).is_empty() {
            return bookmark_display_points;
        }

        let multi_buffer_snapshot = snapshot.buffer_snapshot();
        let Some(project) = self.project() else {
            return bookmark_display_points;
        };

        let range = snapshot.display_point_to_point(DisplayPoint::new(range.start, 0), Bias::Left)
            ..snapshot.display_point_to_point(DisplayPoint::new(range.end, 0), Bias::Right);

        for (buffer_snapshot, range, _excerpt_range) in
            multi_buffer_snapshot.range_to_buffer_ranges(range.start..range.end)
        {
            let Some(buffer) = project
                .read(cx)
                .buffer_for_id(buffer_snapshot.remote_id(), cx)
            else {
                continue;
            };
            let bookmarks = bookmark_store.update(cx, |store, cx| {
                store.bookmarks_for_buffer(
                    buffer,
                    buffer_snapshot.anchor_before(range.start)
                        ..buffer_snapshot.anchor_after(range.end),
                    &buffer_snapshot,
                    cx,
                )
            });
            for bookmark in bookmarks {
                let Some(multi_buffer_anchor) =
                    multi_buffer_snapshot.anchor_in_buffer(bookmark.anchor)
                else {
                    continue;
                };
                let position = multi_buffer_anchor
                    .to_point(&multi_buffer_snapshot)
                    .to_display_point(&snapshot);

                bookmark_display_points.insert(position.row());
            }
        }

        bookmark_display_points
    }

    pub(crate) fn render_bookmark(&self, row: DisplayRow, cx: &mut Context<Self>) -> IconButton {
        let focus_handle = self.focus_handle.clone();
        IconButton::new(("bookmark indicator", row.0 as usize), IconName::Bookmark)
            .icon_size(IconSize::XSmall)
            .size(ui::ButtonSize::None)
            .icon_color(Color::Info)
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener(move |editor, _, _window, cx| {
                editor.toggle_bookmark_at_row(row, cx);
            }))
            .on_right_click(cx.listener(move |editor, event: &ClickEvent, window, cx| {
                editor.set_gutter_context_menu(row, None, event.position(), window, cx);
            }))
            .tooltip(move |_window, cx| {
                Tooltip::with_meta_in(
                    tr(cx, "editor.bookmark.remove", "Remove Bookmark"),
                    Some(&ToggleBookmark),
                    tr(
                        cx,
                        "editor.gutter.right_click_for_more_options",
                        "Right-click for more options",
                    ),
                    &focus_handle,
                    cx,
                )
            })
    }

    /// Get all display points of breakpoints that will be rendered within editor
    ///
    /// This function is used to handle overlaps between breakpoints and Code action/runner symbol.
    /// It's also used to set the color of line numbers with breakpoints to the breakpoint color.
    /// TODO debugger: Use this function to color toggle symbols that house nested breakpoints
    pub(crate) fn active_breakpoints(
        &self,
        range: Range<Point>,
        snapshot: &EditorSnapshot,
        cx: &App,
    ) -> HashMap<DisplayRow, (Anchor, Breakpoint, Option<BreakpointSessionState>)> {
        let mut breakpoint_display_points = HashMap::default();

        let Some(breakpoint_store) = &self.breakpoint_store else {
            return breakpoint_display_points;
        };

        if breakpoint_store.read(cx).is_empty() {
            return breakpoint_display_points;
        }

        let multi_buffer_snapshot = snapshot.buffer_snapshot();

        for (buffer_snapshot, range, _) in snapshot
            .buffer
            .range_to_buffer_ranges(range.start..range.end)
        {
            let Some(buffer) = self.buffer().read(cx).buffer(buffer_snapshot.remote_id()) else {
                continue;
            };

            let breakpoints = breakpoint_store.read(cx).breakpoints(
                &buffer,
                Some(
                    buffer_snapshot.anchor_before(range.start)
                        ..buffer_snapshot.anchor_after(range.end),
                ),
                &buffer_snapshot,
                cx,
            );
            for (breakpoint, state) in breakpoints {
                let Some(multi_buffer_anchor) =
                    multi_buffer_snapshot.anchor_in_excerpt(breakpoint.position)
                else {
                    continue;
                };
                let position = multi_buffer_anchor
                    .to_point(&multi_buffer_snapshot)
                    .to_display_point(&snapshot);

                breakpoint_display_points.insert(
                    position.row(),
                    (multi_buffer_anchor, breakpoint.bp.clone(), state),
                );
            }
        }

        breakpoint_display_points
    }

    pub(crate) fn gutter_context_menu(
        &self,
        anchor: Anchor,
        snapshot: &EditorSnapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ContextMenu> {
        let weak_editor = cx.weak_entity();
        let focus_handle = self.focus_handle(cx);

        let row = snapshot.buffer.summary_for_anchor::<Point>(&anchor).row;

        let breakpoint = self
            .breakpoint_at_row(row, &snapshot, cx)
            .map(|(anchor, bp)| (anchor, Arc::from(bp)));

        let log_breakpoint_msg = if breakpoint.as_ref().is_some_and(|bp| bp.1.message.is_some()) {
            tr(
                cx,
                "editor.breakpoint.edit_log_breakpoint",
                "Edit Log Breakpoint",
            )
        } else {
            tr(
                cx,
                "editor.breakpoint.set_log_breakpoint",
                "Set Log Breakpoint",
            )
        };

        let condition_breakpoint_msg = if breakpoint
            .as_ref()
            .is_some_and(|bp| bp.1.condition.is_some())
        {
            tr(
                cx,
                "editor.breakpoint.edit_condition_breakpoint",
                "Edit Condition Breakpoint",
            )
        } else {
            tr(
                cx,
                "editor.breakpoint.set_condition_breakpoint",
                "Set Condition Breakpoint",
            )
        };

        let hit_condition_breakpoint_msg = if breakpoint
            .as_ref()
            .is_some_and(|bp| bp.1.hit_condition.is_some())
        {
            tr(
                cx,
                "editor.breakpoint.edit_hit_condition_breakpoint",
                "Edit Hit Condition Breakpoint",
            )
        } else {
            tr(
                cx,
                "editor.breakpoint.set_hit_condition_breakpoint",
                "Set Hit Condition Breakpoint",
            )
        };

        let set_breakpoint_msg = if breakpoint.as_ref().is_some() {
            tr(cx, "editor.breakpoint.unset", "Unset Breakpoint")
        } else {
            tr(cx, "editor.breakpoint.set", "Set Breakpoint")
        };

        let git_blame_msg = if self.show_git_blame_gutter {
            tr(cx, "editor.git_blame.close", "Close Git Blame")
        } else {
            tr(cx, "editor.git_blame.open", "Open Git Blame")
        };

        let bookmark = self.bookmark_at_row(row, &snapshot, cx);

        let set_bookmark_msg = if bookmark.as_ref().is_some() {
            tr(cx, "editor.bookmark.remove", "Remove Bookmark")
        } else {
            tr(cx, "editor.bookmark.add", "Add Bookmark")
        };
        let has_bookmark = bookmark.as_ref().is_some();

        let run_to_cursor = window.is_action_available(&RunToCursor, cx);
        let run_to_cursor_label = tr(cx, "editor.context_menu.run_to_cursor", "Run to Cursor");

        let toggle_state_entry: Option<(String, Box<dyn Action>)> =
            breakpoint.as_ref().map(|bp| match bp.1.state {
                BreakpointState::Enabled => (
                    tr(cx, "editor.breakpoint.disable", "Disable"),
                    crate::actions::DisableBreakpoint.boxed_clone(),
                ),
                BreakpointState::Disabled => (
                    tr(cx, "editor.breakpoint.enable", "Enable"),
                    crate::actions::EnableBreakpoint.boxed_clone(),
                ),
            });

        let (anchor, breakpoint) =
            breakpoint.unwrap_or_else(|| (anchor, Arc::new(Breakpoint::new_standard())));

        ContextMenu::build(window, cx, |menu, _, _cx| {
            menu.on_blur_subscription(Subscription::new(|| {}))
                .context(focus_handle)
                .when(run_to_cursor, |this| {
                    let weak_editor = weak_editor.clone();
                    this.entry(
                        run_to_cursor_label.clone(),
                        Some(RunToCursor.boxed_clone()),
                        move |window, cx| {
                            let Some(editor) = weak_editor.upgrade() else {
                                return;
                            };
                            editor.update(cx, |editor, cx| {
                                editor.change_selections(
                                    SelectionEffects::no_scroll(),
                                    window,
                                    cx,
                                    |selections| {
                                        selections
                                            .select_ranges([Point::new(row, 0)..Point::new(row, 0)])
                                    },
                                );
                            });

                            window.dispatch_action(Box::new(RunToCursor), cx);
                        },
                    )
                    .separator()
                })
                .when_some(toggle_state_entry, |this, (msg, action)| {
                    this.entry(msg, Some(action), {
                        let weak_editor = weak_editor.clone();
                        let breakpoint = breakpoint.clone();
                        move |_window, cx| {
                            weak_editor
                                .update(cx, |this, cx| {
                                    this.edit_breakpoint_at_anchor(
                                        anchor,
                                        breakpoint.as_ref().clone(),
                                        BreakpointEditAction::InvertState,
                                        cx,
                                    );
                                })
                                .log_err();
                        }
                    })
                })
                .entry(
                    set_breakpoint_msg,
                    Some(crate::actions::ToggleBreakpoint.boxed_clone()),
                    {
                        let weak_editor = weak_editor.clone();
                        let breakpoint = breakpoint.clone();
                        move |_window, cx| {
                            weak_editor
                                .update(cx, |this, cx| {
                                    this.edit_breakpoint_at_anchor(
                                        anchor,
                                        breakpoint.as_ref().clone(),
                                        BreakpointEditAction::Toggle,
                                        cx,
                                    );
                                })
                                .log_err();
                        }
                    },
                )
                .entry(
                    log_breakpoint_msg,
                    Some(crate::actions::EditLogBreakpoint.boxed_clone()),
                    {
                        let breakpoint = breakpoint.clone();
                        let weak_editor = weak_editor.clone();
                        move |window, cx| {
                            weak_editor
                                .update(cx, |this, cx| {
                                    this.add_edit_breakpoint_block(
                                        anchor,
                                        breakpoint.as_ref(),
                                        BreakpointPromptEditAction::Log,
                                        window,
                                        cx,
                                    );
                                })
                                .log_err();
                        }
                    },
                )
                .entry(condition_breakpoint_msg, None, {
                    let breakpoint = breakpoint.clone();
                    let weak_editor = weak_editor.clone();
                    move |window, cx| {
                        weak_editor
                            .update(cx, |this, cx| {
                                this.add_edit_breakpoint_block(
                                    anchor,
                                    breakpoint.as_ref(),
                                    BreakpointPromptEditAction::Condition,
                                    window,
                                    cx,
                                );
                            })
                            .log_err();
                    }
                })
                .entry(hit_condition_breakpoint_msg, None, {
                    let breakpoint = breakpoint.clone();
                    let weak_editor = weak_editor.clone();
                    move |window, cx| {
                        weak_editor
                            .update(cx, |this, cx| {
                                this.add_edit_breakpoint_block(
                                    anchor,
                                    breakpoint.as_ref(),
                                    BreakpointPromptEditAction::HitCondition,
                                    window,
                                    cx,
                                );
                            })
                            .log_err();
                    }
                })
                .separator()
                .entry(git_blame_msg, Some(Blame.boxed_clone()), {
                    let weak_editor = weak_editor.clone();
                    move |window, cx| {
                        weak_editor
                            .update(cx, |this, cx| {
                                this.toggle_git_blame(&Blame, window, cx);
                            })
                            .log_err();
                    }
                })
                .separator()
                .entry(set_bookmark_msg, Some(ToggleBookmark.boxed_clone()), {
                    let weak_editor = weak_editor.clone();
                    move |_window, cx| {
                        weak_editor
                            .update(cx, |this, cx| {
                                this.toggle_bookmark_at_anchor(anchor, cx);
                            })
                            .log_err();
                    }
                })
                .when(has_bookmark, |this| {
                    this.entry(
                        "Edit Bookmark",
                        Some(EditBookmark.boxed_clone()),
                        move |window, cx| {
                            weak_editor
                                .update(cx, |this, cx| {
                                    this.edit_bookmark_at_anchor(anchor, window, cx);
                                })
                                .log_err();
                        },
                    )
                })
        })
    }

    pub(crate) fn render_breakpoint(
        &self,
        position: Anchor,
        row: DisplayRow,
        breakpoint: &Breakpoint,
        state: Option<BreakpointSessionState>,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let is_rejected = state.is_some_and(|s| !s.verified);

        let (color, icon) = {
            let icon = match (&breakpoint.message.is_some(), breakpoint.is_disabled()) {
                (false, false) => ui::IconName::DebugBreakpoint,
                (true, false) => ui::IconName::DebugLogBreakpoint,
                (false, true) => ui::IconName::DebugDisabledBreakpoint,
                (true, true) => ui::IconName::DebugDisabledLogBreakpoint,
            };

            let color = if is_rejected {
                Color::Disabled
            } else {
                Color::Debugger
            };

            (color, icon)
        };

        let breakpoint = Arc::from(breakpoint.clone());

        let alt_as_text = gpui::Keystroke {
            modifiers: Modifiers::secondary_key(),
            ..Default::default()
        }
        .to_string();
        let primary_action_text = tr(cx, "editor.breakpoint.unset", "Unset Breakpoint");
        let focus_handle = self.focus_handle.clone();
        let has_context_menu = self.has_mouse_context_menu();

        let meta: SharedString = if is_rejected {
            tr(
                cx,
                "editor.breakpoint.no_executable_code",
                "No executable code is associated with this line.",
            )
            .into()
        } else if !breakpoint.is_disabled() {
            tr(
                cx,
                "editor.breakpoint.alt_click_disable_with_options",
                "{}-click to disable\nRight-click for more options",
            )
            .replace("{}", &alt_as_text)
            .into()
        } else {
            tr(
                cx,
                "editor.gutter.right_click_for_more_options",
                "Right-click for more options",
            )
            .into()
        };
        IconButton::new(("breakpoint_indicator", row.0 as usize), icon)
            .icon_size(IconSize::XSmall)
            .size(ui::ButtonSize::None)
            .when(is_rejected, |this| {
                this.indicator(Indicator::icon(Icon::new(IconName::Warning)).color(Color::Warning))
            })
            .icon_color(color)
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener({
                move |editor, event: &ClickEvent, window, cx| {
                    let edit_action = if event.modifiers().platform || breakpoint.is_disabled() {
                        BreakpointEditAction::InvertState
                    } else {
                        BreakpointEditAction::Toggle
                    };

                    window.focus(&editor.focus_handle(cx), cx);
                    editor.edit_breakpoint_at_anchor(
                        position,
                        breakpoint.as_ref().clone(),
                        edit_action,
                        cx,
                    );
                }
            }))
            .on_right_click(cx.listener(move |editor, event: &ClickEvent, window, cx| {
                editor.set_gutter_context_menu(row, Some(position), event.position(), window, cx);
            }))
            .when(!has_context_menu, |button| {
                button.tooltip(move |_window, cx| {
                    Tooltip::with_meta_in(
                        primary_action_text.clone(),
                        Some(&ToggleBreakpoint),
                        meta.clone(),
                        &focus_handle,
                        cx,
                    )
                })
            })
    }

    pub(crate) fn render_gutter_hover_button(
        &self,
        position: Anchor,
        row: DisplayRow,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let gutter_settings = EditorSettings::get_global(cx).gutter;
        let show_bookmarks = self.show_bookmarks.unwrap_or(gutter_settings.bookmarks);
        let show_breakpoints = self.show_breakpoints.unwrap_or(gutter_settings.breakpoints);

        let [primary, secondary] = match [show_breakpoints, show_bookmarks] {
            [true, true] => [
                GutterButtonIntent::SetBreakpoint,
                GutterButtonIntent::SetBookmark,
            ],
            [true, false] => [GutterButtonIntent::SetBreakpoint; 2],
            [false, true] => [GutterButtonIntent::SetBookmark; 2],
            [false, false] => {
                log::error!("Trying to place gutter_hover without anything enabled!!");
                [GutterButtonIntent::SetBookmark; 2]
            }
        };

        let intent = if window.modifiers().secondary() {
            secondary
        } else {
            primary
        };

        let focus_handle = self.focus_handle.clone();
        let has_context_menu = self.has_mouse_context_menu();
        IconButton::new(("add_breakpoint_button", row.0 as usize), intent.icon())
            .icon_size(IconSize::XSmall)
            .size(ui::ButtonSize::None)
            .icon_color(intent.color())
            .style(ButtonStyle::Transparent)
            .on_click(cx.listener({
                move |editor, _: &ClickEvent, window, cx| {
                    window.focus(&editor.focus_handle(cx), cx);
                    let intent = if window.modifiers().secondary() {
                        secondary
                    } else {
                        primary
                    };

                    match intent {
                        GutterButtonIntent::SetBookmark => editor.toggle_bookmark_at_row(row, cx),
                        GutterButtonIntent::SetBreakpoint => editor.edit_breakpoint_at_anchor(
                            position,
                            Breakpoint::new_standard(),
                            BreakpointEditAction::Toggle,
                            cx,
                        ),
                    }
                }
            }))
            .on_right_click(cx.listener(move |editor, event: &ClickEvent, window, cx| {
                editor.set_gutter_context_menu(row, Some(position), event.position(), window, cx);
            }))
            .when(!has_context_menu, |button| {
                button.tooltip(move |_window, cx| {
                    cx.new(|_| GutterButtonTooltip {
                        primary,
                        secondary,
                        focus_handle: focus_handle.clone(),
                        #[cfg(test)]
                        on_render: None,
                    })
                    .into()
                })
            })
    }
}

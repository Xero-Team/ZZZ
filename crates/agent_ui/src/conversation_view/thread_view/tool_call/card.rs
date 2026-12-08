//! The generic tool-call card: a header row above the content the tool returned.

use super::*;

impl ThreadView {
    pub(super) fn render_tool_call(
        &self,
        active_session_id: &acp::SessionId,
        entry_ix: usize,
        tool_call: &ToolCall,
        focus_handle: &FocusHandle,
        is_subagent: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let has_location = tool_call.locations.len() == 1;
        let card_header_id = SharedString::from("inner-tool-call-header");

        let failed_or_canceled = match &tool_call.status {
            ToolCallStatus::Rejected | ToolCallStatus::Canceled | ToolCallStatus::Failed => true,
            _ => false,
        };

        let needs_confirmation = matches!(
            tool_call.status,
            ToolCallStatus::WaitingForConfirmation { .. }
        );
        let is_terminal_tool = matches!(tool_call.kind, acp::ToolKind::Execute);

        let is_edit = is_edit_card(tool_call);

        let is_cancelled_edit = is_edit && matches!(tool_call.status, ToolCallStatus::Canceled);
        let (has_revealed_diff, tool_call_output_focus, tool_call_output_focus_handle) = tool_call
            .diffs()
            .next()
            .and_then(|diff| {
                let editor = self
                    .entry_view_state
                    .read(cx)
                    .entry(entry_ix)
                    .and_then(|entry| entry.editor_for_diff(diff))?;
                let has_revealed_diff = diff.read(cx).has_revealed_range(cx);
                let has_focus = editor.read(cx).is_focused(window);
                let focus_handle = editor.focus_handle(cx);
                Some((has_revealed_diff, has_focus, focus_handle))
            })
            .unwrap_or_else(|| (false, false, focus_handle.clone()));

        let use_card_layout = needs_confirmation || is_edit || is_terminal_tool;

        let has_image_content = tool_call.content.iter().any(|c| c.image().is_some());

        let should_show_raw_input = !is_terminal_tool && !is_edit && !has_image_content;

        let has_content = !tool_call.content.is_empty()
            || (should_show_raw_input && tool_call.raw_input.is_some());

        let is_collapsible = has_content && !needs_confirmation;
        let is_open = self.is_tool_call_output_visible(tool_call, cx);

        let input_output_header = |label: SharedString| {
            Label::new(label)
                .size(LabelSize::XSmall)
                .color(Color::Muted)
                .buffer_font(cx)
        };

        // Command output reported as text content has no terminal behind it, so
        // this is the only text the card can offer for copying.
        let text_output = is_terminal_tool
            .then(|| {
                tool_call
                    .content
                    .iter()
                    .map(|content| content.to_markdown(cx))
                    .filter(|text| !text.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n")
            })
            .filter(|text| !text.is_empty());

        let tool_output_display = if is_open {
            match &tool_call.status {
                ToolCallStatus::WaitingForConfirmation {
                    request_id,
                    options,
                    ..
                } => v_flex()
                    .w_full()
                    .children(
                        tool_call
                            .content
                            .iter()
                            .enumerate()
                            .map(|(content_ix, content)| {
                                div()
                                    .child(self.render_tool_call_content(
                                        active_session_id,
                                        entry_ix,
                                        content,
                                        content_ix,
                                        tool_call,
                                        use_card_layout,
                                        failed_or_canceled,
                                        focus_handle,
                                        window,
                                        cx,
                                    ))
                                    .into_any_element()
                            }),
                    )
                    .when(should_show_raw_input, |this| {
                        let is_raw_input_expanded =
                            self.expanded_tool_call_raw_inputs.contains(&tool_call.id);

                        let input_header = if is_raw_input_expanded {
                            tr(cx, "agent_ui.thread_view.raw_input", "Raw Input:")
                        } else {
                            tr(cx, "agent_ui.thread_view.view_raw_input", "View Raw Input")
                        };

                        this.child(
                            v_flex()
                                .p_2()
                                .gap_1()
                                .border_t_1()
                                .border_color(self.tool_card_border_color(cx))
                                .child(
                                    h_flex()
                                        .id("disclosure_container")
                                        .pl_0p5()
                                        .gap_1()
                                        .justify_between()
                                        .rounded_xs()
                                        .hover(|s| s.bg(cx.theme().colors().element_hover))
                                        .child(input_output_header(input_header))
                                        .child(
                                            Disclosure::new(
                                                ("raw-input-disclosure", entry_ix),
                                                is_raw_input_expanded,
                                            )
                                            .opened_icon(IconName::ChevronUp)
                                            .closed_icon(IconName::ChevronDown),
                                        )
                                        .on_click(cx.listener({
                                            let id = tool_call.id.clone();

                                            move |this: &mut Self, _, _, cx| {
                                                if this.expanded_tool_call_raw_inputs.contains(&id)
                                                {
                                                    this.expanded_tool_call_raw_inputs.remove(&id);
                                                } else {
                                                    this.expanded_tool_call_raw_inputs
                                                        .insert(id.clone());
                                                }
                                                cx.notify();
                                            }
                                        })),
                                )
                                .when(is_raw_input_expanded, |this| {
                                    this.children(tool_call.raw_input_markdown.clone().map(
                                        |input| {
                                            self.render_markdown(
                                                input,
                                                MarkdownStyle::themed(
                                                    MarkdownFont::Agent,
                                                    window,
                                                    cx,
                                                ),
                                                cx,
                                            )
                                        },
                                    ))
                                }),
                        )
                    })
                    .child(self.render_permission_buttons(
                        self.thread.read(cx).session_id().clone(),
                        self.is_first_tool_call(active_session_id, &tool_call.id, cx),
                        *request_id,
                        options,
                        entry_ix,
                        focus_handle,
                        cx,
                    ))
                    .into_any(),
                ToolCallStatus::Pending | ToolCallStatus::InProgress
                    if is_edit && tool_call.content.is_empty() =>
                {
                    self.render_diff_loading(cx)
                }
                ToolCallStatus::Pending
                | ToolCallStatus::InProgress
                | ToolCallStatus::Completed
                | ToolCallStatus::Failed
                | ToolCallStatus::Canceled => v_flex()
                    .when(should_show_raw_input, |this| {
                        this.mt_1p5().w_full().child(
                            v_flex()
                                .ml(rems(0.4))
                                .px_3p5()
                                .pb_1()
                                .gap_1()
                                .border_l_1()
                                .border_color(self.tool_card_border_color(cx))
                                .child(input_output_header(tr(
                                    cx,
                                    "agent_ui.thread_view.raw_input",
                                    "Raw Input:",
                                )))
                                .children(tool_call.raw_input_markdown.clone().map(|input| {
                                    div().id(("tool-call-raw-input-markdown", entry_ix)).child(
                                        self.render_markdown(
                                            input,
                                            MarkdownStyle::themed(MarkdownFont::Agent, window, cx),
                                            cx,
                                        ),
                                    )
                                }))
                                .child(input_output_header(tr(
                                    cx,
                                    "agent_ui.thread_view.output",
                                    "Output:",
                                ))),
                        )
                    })
                    .children(
                        tool_call
                            .content
                            .iter()
                            .enumerate()
                            .map(|(content_ix, content)| {
                                let output_id = SharedString::from(format!(
                                    "tool-call-output-{entry_ix}-{content_ix}"
                                ));
                                div().id(output_id).child(self.render_tool_call_content(
                                    active_session_id,
                                    entry_ix,
                                    content,
                                    content_ix,
                                    tool_call,
                                    use_card_layout,
                                    failed_or_canceled,
                                    focus_handle,
                                    window,
                                    cx,
                                ))
                            }),
                    )
                    .into_any(),
                ToolCallStatus::Rejected => Empty.into_any(),
            }
            .into()
        } else {
            None
        };

        v_flex()
            .map(|this| {
                if is_subagent {
                    this
                } else if use_card_layout {
                    this.my_1p5()
                        .rounded_md()
                        .border_1()
                        .when(failed_or_canceled, |this| this.border_dashed())
                        .border_color(self.tool_card_border_color(cx))
                        .bg(cx.theme().colors().editor_background)
                        .overflow_hidden()
                } else {
                    this.my_1()
                }
            })
            .when(!is_subagent, |this| {
                this.map(|this| {
                    if has_location && !use_card_layout {
                        this.ml_4()
                    } else {
                        this.ml_5()
                    }
                })
                .mr_5()
            })
            .map(|this| {
                if is_terminal_tool {
                    let command = self
                        .render_collapsible_command(
                            card_header_id.clone(),
                            needs_confirmation,
                            tool_call.label.clone(),
                            window,
                            cx,
                        )
                        .bg(self.tool_card_header_bg(cx));

                    if is_collapsible || failed_or_canceled {
                        // An ACP agent may report a command's output as text content
                        // instead of a terminal, in which case this card is the only
                        // place the output can appear.
                        this.child(
                            h_flex()
                                .group(&card_header_id)
                                .items_start()
                                .gap_1()
                                .child(div().min_w_0().flex_1().child(command))
                                .when(failed_or_canceled, |this| {
                                    this.child(
                                        div().p_1p5().child(
                                            Icon::new(IconName::Close)
                                                .color(Color::Error)
                                                .size(IconSize::Small),
                                        ),
                                    )
                                })
                                .when(is_collapsible, |this| {
                                    this.child(
                                        div().p_1p5().child(
                                            Disclosure::new(
                                                ("expand-execute-output", entry_ix),
                                                is_open,
                                            )
                                            .opened_icon(IconName::ChevronUp)
                                            .closed_icon(IconName::ChevronDown)
                                            .visible_on_hover(&card_header_id)
                                            .on_click(cx.listener({
                                                let id = tool_call.id.clone();
                                                move |this: &mut Self, _, _, cx| {
                                                    this.set_tool_call_open(id.clone(), !is_open);
                                                    cx.notify();
                                                }
                                            })),
                                        ),
                                    )
                                }),
                        )
                    } else {
                        this.child(command)
                    }
                } else {
                    this.child(
                        h_flex()
                            .group(&card_header_id)
                            .relative()
                            .w_full()
                            .justify_between()
                            .when(use_card_layout, |this| {
                                this.p_0p5()
                                    .rounded_t(rems_from_px(5.))
                                    .bg(self.tool_card_header_bg(cx))
                            })
                            .child(self.render_tool_call_label(
                                entry_ix,
                                tool_call,
                                is_edit,
                                is_cancelled_edit,
                                has_revealed_diff,
                                use_card_layout,
                                window,
                                cx,
                            ))
                            .child(
                                h_flex()
                                    .when(is_collapsible || failed_or_canceled, |this| {
                                        let diff_for_discard = if has_revealed_diff
                                            && is_cancelled_edit
                                        {
                                            tool_call.diffs().next().cloned()
                                        } else {
                                            None
                                        };

                                        this.child(
                                            h_flex()
                                                .pr_0p5()
                                                .gap_1()
                                                .when(is_collapsible, |this| {
                                                    this.child(
                                                        Disclosure::new(
                                                            ("expand-output", entry_ix),
                                                            is_open,
                                                        )
                                                        .opened_icon(IconName::ChevronUp)
                                                        .closed_icon(IconName::ChevronDown)
                                                        .visible_on_hover(&card_header_id)
                                                        .on_click(cx.listener({
                                                            let id = tool_call.id.clone();
                                                            move |this: &mut Self,
                                                                  _,
                                                                  _,
                                                                  cx: &mut Context<Self>| {
                                                                this.set_tool_call_open(
                                                                    id.clone(),
                                                                    !is_open,
                                                                );
                                                                cx.notify();
                                                            }
                                                        })),
                                                    )
                                                })
                                                .when(failed_or_canceled, |this| {
                                                    if is_cancelled_edit && !has_revealed_diff {
                                                        this.child(
                                                            div()
                                                                .id(entry_ix)
                                                                .tooltip(Tooltip::text(
                                                                    tr(
                                                                        cx,
                                                                        "agent_ui.thread_view.interrupted_edit",
                                                                        "Interrupted Edit",
                                                                    ),
                                                                ))
                                                                .child(
                                                                    Icon::new(IconName::XCircle)
                                                                        .color(Color::Muted)
                                                                        .size(IconSize::Small),
                                                                ),
                                                        )
                                                    } else if is_cancelled_edit {
                                                        this
                                                    } else {
                                                        this.child(
                                                            Icon::new(IconName::Close)
                                                                .color(Color::Error)
                                                                .size(IconSize::Small),
                                                        )
                                                    }
                                                })
                                                .when_some(diff_for_discard, |this, diff| {
                                                    let tool_call_id = tool_call.id.clone();
                                                    let is_discarded = self
                                                        .discarded_partial_edits
                                                        .contains(&tool_call_id);

                                                    this.when(!is_discarded, |this| {
                                                        this.child(
                                                            IconButton::new(
                                                                ("discard-partial-edit", entry_ix),
                                                                IconName::Undo,
                                                            )
                                                            .icon_size(IconSize::Small)
                                                            .tooltip(move |_, cx| {
                                                                Tooltip::with_meta(
                                                                    tr(
                                                                        cx,
                                                                        "agent_ui.thread_view.discard_interrupted_edit",
                                                                        "Discard Interrupted Edit",
                                                                    ),
                                                                    None,
                                                                    tr(
                                                                        cx,
                                                                        "agent_ui.thread_view.discard_interrupted_edit_meta",
                                                                        "You can discard this interrupted partial edit and restore the original file content.",
                                                                    ),
                                                                    cx,
                                                                )
                                                            })
                                                            .on_click(cx.listener({
                                                                let tool_call_id =
                                                                    tool_call_id.clone();
                                                                move |this, _, _window, cx| {
                                                                    let diff_data = diff.read(cx);
                                                                    let base_text = diff_data
                                                                        .base_text()
                                                                        .clone();
                                                                    let buffer =
                                                                        diff_data.buffer().clone();
                                                                    buffer.update(
                                                                        cx,
                                                                        |buffer, cx| {
                                                                            buffer.set_text(
                                                                                base_text.as_ref(),
                                                                                cx,
                                                                            );
                                                                        },
                                                                    );
                                                                    this.discarded_partial_edits
                                                                        .insert(
                                                                            tool_call_id.clone(),
                                                                        );
                                                                    cx.notify();
                                                                }
                                                            })),
                                                        )
                                                    })
                                                }),
                                        )
                                    })
                                    .when(tool_call_output_focus, |this| {
                                        this.child(
                                            Button::new(
                                                "open-file-button",
                                                tr(
                                                    cx,
                                                    "agent_ui.thread_view.open_file",
                                                    "Open File",
                                                ),
                                            )
                                                .style(ButtonStyle::Outlined)
                                                .label_size(LabelSize::Small)
                                                .key_binding(
                                                    crate::footer_key_binding(
                                                        &OpenExcerpts,
                                                        &tool_call_output_focus_handle,
                                                        cx,
                                                    ),
                                                )
                                                .on_click(|_, window, cx| {
                                                    window.dispatch_action(
                                                        Box::new(OpenExcerpts),
                                                        cx,
                                                    )
                                                }),
                                        )
                                    }),
                            )

                    )
                }
            })
            .when(
                is_terminal_tool
                    && is_open
                    && has_content
                    && !needs_confirmation
                    && !matches!(tool_call.status, ToolCallStatus::Rejected),
                |this| {
                    this.child(
                        h_flex()
                            .justify_between()
                            .gap_2()
                            .px_2()
                            .pt_2()
                            .child(input_output_header(tr(
                                cx,
                                "agent_ui.thread_view.output",
                                "Output:",
                            )))
                            .when_some(text_output, |this, text| {
                                this.child(
                                    CopyButton::new(("copy-tool-output", entry_ix), text)
                                        .tooltip_label(&app_i18n::tr(
                                            cx,
                                            "agent_ui.thread_view.copy_output",
                                            "Copy Output",
                                        ))
                                        .visible_on_hover(&card_header_id),
                                )
                            }),
                    )
                },
            )
            .children(tool_output_display.map(|output| {
                if is_terminal_tool {
                    div()
                        .id(("tool-call-output-scroll", entry_ix))
                        .max_h(rems(MAX_TEXT_OUTPUT_HEIGHT_REMS))
                        .overflow_y_scroll()
                        .child(output)
                        .into_any_element()
                } else {
                    output
                }
            }))
    }
}

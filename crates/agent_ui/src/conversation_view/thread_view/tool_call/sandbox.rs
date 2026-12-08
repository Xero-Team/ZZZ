//! The sandbox-authorization prompt a tool call can carry alongside its content.

use super::*;

impl ThreadView {
    pub(super) fn render_sandbox_authorization_details(
        &self,
        entry_ix: usize,
        tool_call_id: &acp::ToolCallId,
        details: &SandboxAuthorizationDetails,
        cx: &Context<Self>,
    ) -> AnyElement {
        if details.write_paths.is_empty() {
            return Empty.into_any_element();
        }

        let is_open = !self
            .collapsed_sandbox_authorization_details
            .contains(tool_call_id);
        let paths = details
            .write_paths
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>();

        v_flex()
            .p_2()
            .gap_1()
            .border_t_1()
            .border_color(self.tool_card_border_color(cx))
            .child(
                h_flex()
                    .id(("sandbox-authorization-details-header", entry_ix))
                    .gap_1()
                    .pl_0p5()
                    .rounded_xs()
                    .hover(|style| style.bg(cx.theme().colors().element_hover))
                    .child(
                        Disclosure::new(("sandbox-authorization-details", entry_ix), is_open)
                            .opened_icon(IconName::ChevronUp)
                            .closed_icon(IconName::ChevronDown),
                    )
                    .child(
                        Label::new(tr(cx, "agent_ui.thread_view.paths", "Paths"))
                            .size(LabelSize::XSmall)
                            .color(Color::Muted)
                            .buffer_font(cx),
                    )
                    .on_click(cx.listener({
                        let tool_call_id = tool_call_id.clone();
                        move |this, _event, _window, cx| {
                            if this
                                .collapsed_sandbox_authorization_details
                                .remove(&tool_call_id)
                            {
                                cx.notify();
                                return;
                            }

                            this.collapsed_sandbox_authorization_details
                                .insert(tool_call_id.clone());
                            cx.notify();
                        }
                    })),
            )
            .when(is_open, |this| {
                this.child(
                    v_flex()
                        .gap_0p5()
                        .pl_5()
                        .children(paths.into_iter().enumerate().map(|(path_ix, path)| {
                            h_flex()
                                .gap_1()
                                .child(Label::new("•").size(LabelSize::Small).color(Color::Muted))
                                .child(
                                    div()
                                        .id(format!(
                                            "sandbox-authorization-path-{entry_ix}-{path_ix}"
                                        ))
                                        .w_full()
                                        .max_w_full()
                                        .overflow_x_scroll()
                                        .child(
                                            Label::new(path).buffer_font(cx).size(LabelSize::Small),
                                        ),
                                )
                        })),
                )
            })
            .into_any_element()
    }
}

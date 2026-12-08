//! The tool-call card: header, chrome, and the dispatch to a content renderer.

use super::*;

mod card;
mod diff;
mod header;
mod numbered_code;
mod output;
mod sandbox;
mod subagent;
mod terminal;

#[cfg(test)]
mod numbered_code_tests;

/// How tall a command's text output may grow before it scrolls inside the card.
///
/// Agents that report output as text content instead of a terminal can send an
/// entire build log, which would otherwise push the rest of the transcript out
/// of view once the card auto-expands.
const MAX_TEXT_OUTPUT_HEIGHT_REMS: f32 = 20.;

/// Whether the card for `tool_call` shows the diff it produced.
fn is_edit_card(tool_call: &ToolCall) -> bool {
    matches!(tool_call.kind, acp::ToolKind::Edit) || tool_call.diffs().next().is_some()
}

/// Whether `tool_call`'s card is open when the user has not clicked it.
///
/// A running call is open because what it prints is the progress report the
/// user is watching; a finished one is closed because that log has been read
/// and the transcript below it is what comes next. A call that failed or was
/// canceled stays open: its output is the reason to look at the card at all.
fn tool_call_open_by_default(tool_call: &ToolCall, cx: &App) -> bool {
    match tool_call.status {
        ToolCallStatus::WaitingForConfirmation { .. }
        | ToolCallStatus::Failed
        | ToolCallStatus::Canceled => return true,
        ToolCallStatus::Rejected => return false,
        ToolCallStatus::Pending | ToolCallStatus::InProgress | ToolCallStatus::Completed => {}
    }

    let settings = AgentSettings::get_global(cx);
    let display = if is_edit_card(tool_call) {
        settings.edit_card_display
    } else {
        settings.tool_call_display
    };

    match display {
        ToolCallDisplay::AlwaysExpanded => true,
        ToolCallDisplay::AlwaysCollapsed => false,
        ToolCallDisplay::Auto => !matches!(tool_call.status, ToolCallStatus::Completed),
    }
}

impl ThreadView {
    /// Whether `tool_call`'s content is on screen, either because the user
    /// opened it or because it is open by default.
    pub(crate) fn is_tool_call_output_visible(&self, tool_call: &ToolCall, cx: &App) -> bool {
        self.tool_call_display_overrides
            .get(&tool_call.id)
            .copied()
            .unwrap_or_else(|| tool_call_open_by_default(tool_call, cx))
    }

    /// Records the state the user clicked the card into, so that the call
    /// finishing no longer decides for them.
    pub(super) fn set_tool_call_open(&mut self, id: acp::ToolCallId, is_open: bool) {
        self.tool_call_display_overrides.insert(id, is_open);
    }

    pub(super) fn is_first_tool_call(
        &self,
        active_session_id: &acp::SessionId,
        tool_call_id: &acp::ToolCallId,
        cx: &App,
    ) -> bool {
        self.conversation
            .read(cx)
            .pending_tool_call(active_session_id, cx)
            .is_some_and(|(pending_session_id, pending_tool_call_id, _)| {
                self.thread.read(cx).session_id() == &pending_session_id
                    && tool_call_id == &pending_tool_call_id
            })
    }

    pub(super) fn render_any_tool_call(
        &self,
        active_session_id: &acp::SessionId,
        entry_ix: usize,
        tool_call: &ToolCall,
        focus_handle: &FocusHandle,
        is_subagent: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let has_terminals = tool_call.terminals().next().is_some();

        div().w_full().map(|this| {
            if tool_call.is_subagent() {
                this.child(
                    self.render_subagent_tool_call(
                        active_session_id,
                        entry_ix,
                        tool_call,
                        tool_call
                            .subagent_session_info
                            .as_ref()
                            .map(|i| i.session_id.clone()),
                        focus_handle,
                        window,
                        cx,
                    ),
                )
            } else if has_terminals {
                this.children(tool_call.terminals().map(|terminal| {
                    self.render_terminal_tool_call(
                        active_session_id,
                        entry_ix,
                        terminal,
                        tool_call,
                        focus_handle,
                        is_subagent,
                        window,
                        cx,
                    )
                }))
            } else {
                this.child(self.render_tool_call(
                    active_session_id,
                    entry_ix,
                    tool_call,
                    focus_handle,
                    is_subagent,
                    window,
                    cx,
                ))
            }
        })
    }

    pub(super) fn render_tool_call_content(
        &self,
        session_id: &acp::SessionId,
        entry_ix: usize,
        content: &ToolCallContent,
        context_ix: usize,
        tool_call: &ToolCall,
        card_layout: bool,
        has_failed: bool,
        focus_handle: &FocusHandle,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        match content {
            ToolCallContent::ContentBlock(content) => {
                if let Some((resource, markdown)) = content.embedded_resource() {
                    self.render_embedded_resource_output(
                        resource,
                        markdown.cloned(),
                        entry_ix,
                        context_ix,
                        card_layout,
                        window,
                        cx,
                    )
                } else if let Some(resource_link) = content.resource_link() {
                    self.render_resource_link(resource_link, cx)
                } else if let Some(markdown) = content.markdown() {
                    self.render_markdown_output(
                        markdown.clone(),
                        entry_ix,
                        context_ix,
                        card_layout,
                        window,
                        cx,
                    )
                } else if let Some((image, dimensions)) = content.image() {
                    let location = tool_call.locations.first().cloned();
                    self.render_image_output(
                        entry_ix,
                        image.clone(),
                        dimensions,
                        location,
                        card_layout,
                        cx,
                    )
                } else {
                    Empty.into_any_element()
                }
            }
            ToolCallContent::Diff(diff) => {
                self.render_diff_editor(entry_ix, diff, tool_call, has_failed, cx)
            }
            ToolCallContent::Terminal(terminal) => self.render_terminal_tool_call(
                session_id,
                entry_ix,
                terminal,
                tool_call,
                focus_handle,
                false,
                window,
                cx,
            ),
        }
    }

    pub(super) fn tool_card_header_bg(&self, cx: &Context<Self>) -> Hsla {
        cx.theme()
            .colors()
            .element_background
            .blend(cx.theme().colors().editor_foreground.opacity(0.025))
    }

    pub(super) fn tool_card_border_color(&self, cx: &Context<Self>) -> Hsla {
        cx.theme().colors().border.opacity(0.8)
    }

    pub(super) fn tool_name_font_size(&self) -> Rems {
        rems_from_px(13.)
    }
}

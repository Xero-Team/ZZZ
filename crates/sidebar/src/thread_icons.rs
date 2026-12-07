//! Icon helpers for sidebar rows.

use agent_ui::Agent;
use gpui::{App, Entity, SharedString};
use project::{AgentId, AgentServerStore};
use ui::IconName;

/// If the title begins with a non-letter, non-whitespace character, split that
/// character out so it can be displayed in place of the default terminal icon.
pub(crate) fn split_leading_icon_char(
    title: &SharedString,
    highlight_positions: &[usize],
) -> Option<(SharedString, SharedString, Vec<usize>)> {
    let first_char = title.chars().next()?;
    if first_char.is_alphabetic() || first_char.is_whitespace() {
        return None;
    }

    let trimmed_title = title[first_char.len_utf8()..].trim_start();
    if trimmed_title.is_empty() {
        return None;
    }

    let stripped_len = title.len() - trimmed_title.len();
    let adjusted_positions = highlight_positions
        .iter()
        .filter(|&&position| position >= stripped_len)
        .map(|&position| position - stripped_len)
        .collect();

    Some((
        first_char.to_string().into(),
        trimmed_title.to_owned().into(),
        adjusted_positions,
    ))
}

pub(crate) fn resolve_agent_icon(
    agent_id: &AgentId,
    agent_server_store: Option<&Entity<AgentServerStore>>,
    cx: &App,
) -> (IconName, Option<SharedString>) {
    let agent = Agent::from(agent_id.clone());
    let icon = match agent {
        Agent::Absent => IconName::Sparkle,
        Agent::Custom { .. } => IconName::Terminal,
        _ => IconName::Sparkle,
    };
    let icon_from_external_svg =
        agent_server_store.and_then(|store| store.read(cx).agent_icon(agent_id));
    (icon, icon_from_external_svg)
}

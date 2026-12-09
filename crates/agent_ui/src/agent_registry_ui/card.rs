//! The card a single registry agent renders as, and the notice explaining why
//! an entry cannot be installed on this host.

use gpui::{AnyElement, App, ParentElement, RenderOnce, Window, div};
use project::RegistryAvailability;
use ui::prelude::*;

use crate::tr;

pub(super) fn availability_notice(
    availability: &RegistryAvailability,
    cx: &mut App,
) -> Option<Label> {
    let text = match availability {
        RegistryAvailability::Runnable => return None,
        RegistryAvailability::UnsupportedPlatform { supported } => {
            if supported.is_empty() {
                tr(
                    cx,
                    "agent_ui.registry.not_supported_on_platform",
                    "Not supported on this platform",
                )
                .to_string()
            } else {
                tr(
                    cx,
                    "agent_ui.registry.not_supported_on_platform_with_targets",
                    "Not supported on this platform (available for {})",
                )
                .replacen("{}", &supported.join(", "), 1)
            }
        }
        RegistryAvailability::UnsupportedDistribution { kind } => tr(
            cx,
            "agent_ui.registry.unsupported_distribution",
            "Only distributed through {} — not supported yet",
        )
        .replacen("{}", kind.as_ref(), 1),
    };

    Some(
        Label::new(text)
            .size(LabelSize::Small)
            .color(Color::Warning),
    )
}

#[derive(IntoElement)]
pub(super) struct AgentRegistryCard {
    children: Vec<AnyElement>,
}

impl AgentRegistryCard {
    pub(super) fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }
}

impl ParentElement for AgentRegistryCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements)
    }
}

impl RenderOnce for AgentRegistryCard {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        div().w_full().child(
            v_flex()
                .p_3()
                .mt_4()
                .w_full()
                .min_h(rems_from_px(86.))
                .gap_2()
                .bg(cx.theme().colors().elevated_surface_background.opacity(0.5))
                .border_1()
                .border_color(cx.theme().colors().border_variant)
                .rounded_md()
                .children(self.children),
        )
    }
}

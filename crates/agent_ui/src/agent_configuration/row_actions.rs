//! The icon actions on an agent's row in the configuration page.
//!
//! An action appears only when the connected agent reports something to act on:
//! a provider list this client may edit, or a compatibility note from
//! `initialize` that changed what the connection runs with.

use acp_thread::AgentConnection as _;
use agent_servers::CapabilityWarning;
use gpui::{AnyElement, Entity, SharedString, prelude::*};
use ui::{Color, IconButton, IconName, IconSize, Tooltip, prelude::*};

use super::providers::ConfigureProvidersModal;
use crate::agent_configuration::AgentConfiguration;
use crate::{Agent, tr};

impl AgentConfiguration {
    /// The actions on an agent's row, or nothing when the agent reports neither
    /// a configurable provider list nor a compatibility note.
    pub(in crate::agent_configuration) fn render_row_actions(
        &self,
        agent: &Agent,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (warnings, supports_providers) = {
            let store = self.agent_connection_store.read(cx);
            let active = store
                .active_acp_connections(cx)
                .into_iter()
                .find(|active| active.agent_id == agent.id())?;
            (
                active.connection.capability_warnings(),
                active.connection.providers().is_some(),
            )
        };

        if warnings.is_empty() && !supports_providers {
            return None;
        }

        let mut actions = h_flex().gap_1();
        if !warnings.is_empty() {
            actions = actions.child(Self::render_capability_warning(&warnings, agent, cx));
        }
        if supports_providers {
            actions = actions.child(Self::render_providers_button(
                self.agent_connection_store.clone(),
                agent,
                cx,
            ));
        }

        Some(actions.into_any_element())
    }

    /// A warning icon whose tooltip lists what the agent asked for and what the
    /// connection settled on.
    fn render_capability_warning(
        warnings: &[CapabilityWarning],
        agent: &Agent,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut message = tr(
            cx,
            "agent_ui.agent_configuration.capability_warning_title",
            "Compatibility Notice",
        )
        .to_string();

        for warning in warnings {
            message.push('\n');
            match warning {
                CapabilityWarning::ProtocolVersionAhead {
                    reported,
                    negotiated,
                } => message.push_str(
                    &tr(
                        cx,
                        "agent_ui.agent_configuration.protocol_version_ahead",
                        "This agent speaks ACP version {reported}; ZZZ is connected as version {negotiated}.",
                    )
                    .replace("{reported}", &reported.to_string())
                    .replace("{negotiated}", &negotiated.to_string()),
                ),
            }
        }

        IconButton::new(
            SharedString::from(format!("capability-warning-{}", agent.id())),
            IconName::Warning,
        )
        .icon_color(Color::Warning)
        .icon_size(IconSize::Small)
        .tooltip(Tooltip::text(SharedString::from(message)))
        .into_any_element()
    }

    /// The button that opens the provider editor.
    fn render_providers_button(
        connection_store: Entity<crate::AgentConnectionStore>,
        agent: &Agent,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let agent = agent.clone();
        IconButton::new(
            SharedString::from(format!("providers-{}", agent.id())),
            IconName::Sliders,
        )
        .icon_color(Color::Muted)
        .icon_size(IconSize::Small)
        .tooltip(Tooltip::text(tr(
            cx,
            "agent_ui.providers.configure_providers",
            "Configure Providers",
        )))
        .on_click(cx.listener(move |_, _, window, cx| {
            let Some(workspace) = workspace::Workspace::for_window(window, cx) else {
                return;
            };
            workspace.update(cx, |workspace, cx| {
                ConfigureProvidersModal::toggle(
                    agent.clone(),
                    connection_store.clone(),
                    workspace,
                    window,
                    cx,
                );
            });
        }))
        .into_any_element()
    }
}

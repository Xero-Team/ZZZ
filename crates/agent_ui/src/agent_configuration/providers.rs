//! The provider configuration surface for agents that route model calls themselves.
//!
//! An agent that advertises the `providers` capability keeps its own routing
//! config: which protocol to speak, which base URL to reach, and which headers
//! to send. This modal edits that config through `providers/*`.
//!
//! The secret half never round-trips through settings or through the transcript.
//! A header value is written to the credentials provider and read back from
//! there, so the keychain is the only place a credential is persisted.

use std::rc::Rc;

mod credentials;

use acp_thread::{
    AgentConnection as _, AgentProviders, default_protocol, protocol_label,
    provider_is_configurable, provider_is_enabled,
};
use agent_client_protocol::v1::schema as acp;
use agent_servers::CustomAgentServer;
use credentials::{
    DEFAULT_HEADER_NAME, credential_is_stored, credential_url, delete_credential, read_credential,
    resolved_header, write_credential,
};
use gpui::{
    App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle,
    SharedString, Window, prelude::*,
};
use ui::{
    Button, ButtonStyle, Callout, Divider, DividerColor, IconButton, IconName, IconSize, Label,
    LabelSize, Modal, ModalFooter, ModalHeader, Severity, Tooltip, WithScrollbar, prelude::*,
};
use ui_input::InputField;
use util::ResultExt as _;
use workspace::{ModalView, Workspace};

use crate::{Agent, AgentConnectionStore, tr};

/// The protocols offered when a provider lists none, which means it accepts any.
const ANY_PROTOCOL: &[acp::LlmProtocol] = &[
    acp::LlmProtocol::Anthropic,
    acp::LlmProtocol::OpenAi,
    acp::LlmProtocol::Azure,
    acp::LlmProtocol::Vertex,
    acp::LlmProtocol::Bedrock,
];

/// What the modal has to show for one connection's provider list.
enum LoadState {
    Loading,
    Unsupported,
    Failed(SharedString),
    Loaded(Vec<acp::ProviderInfo>),
}

/// The provider being edited, with one editable field per request parameter.
struct ProviderDraft {
    provider_id: acp::ProviderId,
    api_type: acp::LlmProtocol,
    supported: Vec<acp::LlmProtocol>,
    base_url: Entity<InputField>,
    header_name: Entity<InputField>,
    header_secret: Entity<InputField>,
    /// The header name of the credential already stored for this provider.
    ///
    /// Only the name is read back: the secret stays in the credentials provider
    /// until a save has to send it.
    stored_header: Option<SharedString>,
}

/// What one save has to send, read out of the form before any borrowing gets in
/// the way of updating the modal.
struct DraftFields {
    provider_id: acp::ProviderId,
    api_type: acp::LlmProtocol,
    base_url: String,
    header_name: String,
    header_secret: String,
}

pub struct ConfigureProvidersModal {
    agent: Agent,
    connection_store: Entity<AgentConnectionStore>,
    providers: Option<Rc<dyn AgentProviders>>,
    state: LoadState,
    draft: Option<ProviderDraft>,
    needs_reconnect: bool,
    error: Option<SharedString>,
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
}

impl ConfigureProvidersModal {
    fn new(
        agent: Agent,
        connection_store: Entity<AgentConnectionStore>,
        cx: &mut Context<Self>,
    ) -> Self {
        let providers = connection_store
            .read(cx)
            .active_acp_connections(cx)
            .into_iter()
            .find(|active| active.agent_id == agent.id())
            .and_then(|active| active.connection.providers());

        let state = if providers.is_some() {
            LoadState::Loading
        } else {
            LoadState::Unsupported
        };

        Self {
            agent,
            connection_store,
            providers,
            state,
            draft: None,
            needs_reconnect: false,
            error: None,
            focus_handle: cx.focus_handle(),
            scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn toggle(
        agent: Agent,
        connection_store: Entity<AgentConnectionStore>,
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        workspace.toggle_modal(window, cx, |_window, cx| {
            let mut modal = Self::new(agent, connection_store, cx);
            modal.reload(cx);
            modal
        });
    }

    /// Re-reads the provider list from the agent.
    ///
    /// Nothing is cached across calls: the agent owns this configuration and
    /// another client may have changed it.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(providers) = self.providers.clone() else {
            self.state = LoadState::Unsupported;
            return;
        };

        let task = providers.list_providers(cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.state = match result {
                    Ok(providers) => LoadState::Loaded(providers),
                    Err(error) => {
                        log::error!("failed to list agent providers: {error:#}");
                        LoadState::Failed(tr(
                            cx,
                            "agent_ui.providers.load_failed",
                            "Could not read the providers this agent offers.",
                        ))
                    }
                };
                cx.notify();
            })
            .log_err();
        })
        .detach();
    }

    /// Opens the editor for one provider, with its non-secret config prefilled.
    fn begin_edit(
        &mut self,
        provider: &acp::ProviderInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let api_type = default_protocol(provider).unwrap_or(acp::LlmProtocol::Anthropic);
        let base_url = provider
            .current
            .as_ref()
            .map_or(String::new(), |current| current.base_url.clone());
        let provider_id = provider.provider_id.clone();

        self.draft = Some(ProviderDraft {
            provider_id: provider_id.clone(),
            api_type,
            supported: provider.supported.clone(),
            base_url: Self::input_field(&base_url, "https://api.example.com", window, cx),
            header_name: Self::input_field("", DEFAULT_HEADER_NAME, window, cx),
            header_secret: Self::input_field("", DEFAULT_HEADER_NAME, window, cx),
            stored_header: None,
        });
        self.error = None;
        if let Some(draft) = self.draft.as_ref() {
            draft
                .header_secret
                .update(cx, |field, cx| field.set_masked(true, window, cx));
        }

        // The stored header name is the one piece of an existing credential the
        // form can show; the value never leaves the credentials provider.
        let credentials = zzz_credentials_provider::global(cx);
        let url = credential_url(&self.agent.id(), &provider_id);
        cx.spawn(async move |this, cx| {
            let stored_name = read_credential(&url, credentials.as_ref(), cx)
                .await
                .map(|(name, _secret)| SharedString::from(name));
            this.update(cx, |this, cx| {
                let Some(draft) = this.draft.as_mut() else {
                    return;
                };
                if draft.provider_id != provider_id {
                    return;
                }
                draft.stored_header = stored_name;
                cx.notify();
            })
            .log_err();
        })
        .detach();
    }

    fn input_field(
        text: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputField> {
        let placeholder = placeholder.to_owned();
        let field = cx.new(|cx| InputField::new(window, cx, &placeholder));
        if !text.is_empty() {
            field.update(cx, |field, cx| field.set_text(text, window, cx));
        }
        field
    }

    /// Takes the form's contents, so the save can hold them while the modal is
    /// updated around it.
    fn take_fields(&self, cx: &App) -> Option<DraftFields> {
        let draft = self.draft.as_ref()?;
        Some(DraftFields {
            provider_id: draft.provider_id.clone(),
            api_type: draft.api_type.clone(),
            base_url: draft.base_url.read(cx).text(cx).trim().to_owned(),
            header_name: draft.header_name.read(cx).text(cx).trim().to_owned(),
            header_secret: draft.header_secret.read(cx).text(cx).trim().to_owned(),
        })
    }

    /// Writes the draft to the agent, storing the secret first so a failed save
    /// never leaves the two sides disagreeing about what the credential is.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(fields) = self.take_fields(cx) else {
            return;
        };
        if fields.base_url.is_empty() {
            self.error = Some(tr(
                cx,
                "agent_ui.providers.base_url_required",
                "Enter the base URL this provider should use.",
            ));
            cx.notify();
            return;
        }

        self.error = None;
        let credentials = zzz_credentials_provider::global(cx);
        let url = credential_url(&self.agent.id(), &fields.provider_id);
        cx.spawn(async move |this, cx| {
            let stored = read_credential(&url, credentials.as_ref(), cx).await;
            let header =
                resolved_header(&fields.header_name, &fields.header_secret, stored.clone());

            if !credential_is_stored(&header, stored.as_ref()) {
                let saved = match &header {
                    Some((name, secret)) => {
                        write_credential(&url, name, secret, credentials.as_ref(), cx).await
                    }
                    None => delete_credential(&url, credentials.as_ref(), cx).await,
                };
                if let Err(error) = saved {
                    this.update(cx, |this, cx| {
                        this.report_failure(
                            tr(
                                cx,
                                "agent_ui.providers.credential_failed",
                                "Could not save the provider credential to the system keychain.",
                            ),
                            error,
                            cx,
                        );
                    })
                    .log_err();
                    return;
                }
            }

            let mut request = acp::SetProviderRequest::new(
                fields.provider_id.clone(),
                fields.api_type.clone(),
                fields.base_url.clone(),
            );
            if let Some((name, secret)) = header {
                request.headers.insert(name, secret);
            }

            let task = match this.update(cx, |this, cx| {
                this.providers
                    .clone()
                    .map(|providers| providers.set_provider(request, cx))
            }) {
                Ok(Some(task)) => task,
                Ok(None) => return,
                Err(error) => {
                    log::warn!("provider modal closed before the save: {error}");
                    return;
                }
            };

            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.draft = None;
                    this.needs_reconnect = true;
                    this.reload(cx);
                }
                Err(error) => {
                    this.report_failure(
                        tr(
                            cx,
                            "agent_ui.providers.save_failed",
                            "Could not save the provider.",
                        ),
                        error,
                        cx,
                    );
                }
            })
            .log_err();
        })
        .detach();
    }

    /// Turns a provider off, then drops the credential that went with it.
    ///
    /// The credential is deleted only after the agent confirms the disable, so a
    /// failed request cannot leave an enabled provider without its secret.
    fn disable(&mut self, provider_id: acp::ProviderId, cx: &mut Context<Self>) {
        let Some(providers) = self.providers.clone() else {
            return;
        };
        let credentials = zzz_credentials_provider::global(cx);
        let url = credential_url(&self.agent.id(), &provider_id);
        let disabled_id = provider_id.clone();
        let task = providers.disable_provider(provider_id, cx);

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let disabled = result.is_ok();
            if disabled && let Err(error) = delete_credential(&url, credentials.as_ref(), cx).await
            {
                log::error!("failed to delete a provider credential: {error:#}");
            }

            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    if this
                        .draft
                        .as_ref()
                        .is_some_and(|draft| draft.provider_id == disabled_id)
                    {
                        this.draft = None;
                    }
                    this.needs_reconnect = true;
                    this.reload(cx);
                }
                Err(error) => {
                    this.report_failure(
                        tr(
                            cx,
                            "agent_ui.providers.disable_failed",
                            "Could not disable the provider.",
                        ),
                        error,
                        cx,
                    );
                }
            })
            .log_err();
        })
        .detach();
    }

    fn report_failure(
        &mut self,
        message: SharedString,
        error: anyhow::Error,
        cx: &mut Context<Self>,
    ) {
        log::error!("{message}: {error:#}");
        self.error = Some(message);
        cx.notify();
    }

    /// Restarts the agent so it re-reads its provider config.
    ///
    /// The modal closes first: the provider list it is showing belongs to the
    /// connection that is being torn down, and that handle cannot answer again.
    fn reconnect(&mut self, cx: &mut Context<Self>) {
        let agent = self.agent.clone();
        let server: Rc<dyn agent_servers::AgentServer> =
            Rc::new(CustomAgentServer::new(agent.id()));
        self.connection_store.update(cx, |store, cx| {
            store.restart_connection(agent, server, cx);
        });
        self.needs_reconnect = false;
        self.draft = None;
        cx.emit(DismissEvent);
    }

    fn cancel(&mut self, _: &menu::Cancel, _: &mut Window, cx: &mut Context<Self>) {
        cx.emit(DismissEvent);
    }

    fn render_providers(&self, cx: &mut Context<Self>) -> AnyElement {
        let providers = match &self.state {
            LoadState::Loaded(providers) => providers.clone(),
            LoadState::Loading => {
                return Label::new(tr(cx, "agent_ui.providers.loading", "Loading providers…"))
                    .color(Color::Muted)
                    .into_any_element();
            }
            LoadState::Unsupported => {
                return Callout::new()
                    .severity(Severity::Info)
                    .title(tr(
                        cx,
                        "agent_ui.providers.unsupported_title",
                        "Not Configurable",
                    ))
                    .description(tr(
                        cx,
                        "agent_ui.providers.unsupported",
                        "This agent does not let ZZZ configure how it reaches model providers.",
                    ))
                    .into_any_element();
            }
            LoadState::Failed(message) => {
                return Callout::new()
                    .severity(Severity::Error)
                    .title(tr(
                        cx,
                        "agent_ui.providers.load_failed",
                        "Could not read the providers this agent offers.",
                    ))
                    .description(message.clone())
                    .into_any_element();
            }
        };

        if providers.is_empty() {
            return Label::new(tr(
                cx,
                "agent_ui.providers.empty",
                "This agent reports no configurable providers.",
            ))
            .color(Color::Muted)
            .into_any_element();
        }

        v_flex()
            .gap_1()
            .children(
                providers
                    .iter()
                    .map(|provider| self.render_provider(provider, cx))
                    .collect::<Vec<_>>(),
            )
            .into_any_element()
    }

    fn render_provider(&self, provider: &acp::ProviderInfo, cx: &mut Context<Self>) -> AnyElement {
        let provider_id = provider.provider_id.clone();
        let enabled = provider_is_enabled(provider);
        let editing = self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.provider_id == provider_id);

        let status = match (&provider.current, provider.required) {
            (Some(current), true) => format!(
                "{} · {} · {}",
                tr(cx, "agent_ui.providers.required", "Required"),
                protocol_label(&current.api_type),
                current.base_url
            ),
            (Some(current), false) => format!(
                "{} · {}",
                protocol_label(&current.api_type),
                current.base_url
            ),
            (None, true) => tr(cx, "agent_ui.providers.required", "Required").to_string(),
            (None, false) => tr(cx, "agent_ui.providers.disabled", "Disabled").to_string(),
        };

        v_flex()
            .gap_2()
            .pb_2()
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(Label::new(provider_id.to_string()))
                            .child(
                                Label::new(status)
                                    .color(Color::Muted)
                                    .size(LabelSize::Small),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_1()
                            .when(!editing, |this| {
                                this.child(
                                    Button::new(
                                        format!("configure-provider-{}", provider_id),
                                        tr(cx, "agent_ui.providers.configure", "Configure"),
                                    )
                                    .style(ButtonStyle::Outlined)
                                    .on_click(cx.listener({
                                        let provider = provider.clone();
                                        move |this, _, window, cx| {
                                            this.begin_edit(&provider, window, cx);
                                            cx.notify();
                                        }
                                    })),
                                )
                            })
                            .when(enabled && provider_is_configurable(provider), |this| {
                                this.child(
                                    IconButton::new(
                                        format!("disable-provider-{}", provider_id),
                                        IconName::XCircle,
                                    )
                                    .icon_color(Color::Muted)
                                    .icon_size(IconSize::Small)
                                    .tooltip(Tooltip::text(tr(
                                        cx,
                                        "agent_ui.providers.disable",
                                        "Disable",
                                    )))
                                    .on_click(cx.listener({
                                        let provider_id = provider_id.clone();
                                        move |this, _, _, cx| {
                                            this.disable(provider_id.clone(), cx);
                                        }
                                    })),
                                )
                            }),
                    ),
            )
            .when(editing, |this| this.child(self.render_draft(cx)))
            .child(Divider::horizontal().color(DividerColor::BorderVariant))
            .into_any_element()
    }

    fn render_draft(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(draft) = self.draft.as_ref() else {
            return gpui::Empty.into_any_element();
        };

        let protocols: Vec<acp::LlmProtocol> = if draft.supported.is_empty() {
            ANY_PROTOCOL.to_vec()
        } else {
            draft.supported.clone()
        };

        v_flex()
            .gap_2()
            .p_2()
            .rounded_md()
            .bg(cx.theme().colors().element_background)
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Label::new(tr(cx, "agent_ui.providers.api_type", "API Protocol"))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    )
                    .child(h_flex().gap_1().flex_wrap().children(protocols.into_iter().map(
                        |api_type| {
                            let selected = api_type == draft.api_type;
                            let provider_id = draft.provider_id.clone();
                            Button::new(
                                format!("provider-protocol-{}", protocol_label(&api_type)),
                                protocol_label(&api_type).to_owned(),
                            )
                            .style(if selected {
                                ButtonStyle::Filled
                            } else {
                                ButtonStyle::Outlined
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = this.draft.as_mut()
                                    && draft.provider_id == provider_id
                                {
                                    draft.api_type = api_type.clone();
                                    cx.notify();
                                }
                            }))
                        },
                    ))),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Label::new(tr(cx, "agent_ui.providers.base_url", "Base URL"))
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                    )
                    .child(draft.base_url.clone()),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        Label::new(tr(
                            cx,
                            "agent_ui.providers.header_name",
                            "Credential Header",
                        ))
                        .size(LabelSize::Small)
                        .color(Color::Muted),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().flex_1().child(draft.header_name.clone()))
                            .child(div().flex_1().child(draft.header_secret.clone())),
                    )
                    .when_some(draft.stored_header.clone(), |this, header| {
                        this.child(
                            Label::new(
                                tr(
                                    cx,
                                    "agent_ui.providers.stored_credential",
                                    "A credential for this provider is stored in the system keychain as {}.",
                                )
                                .replacen("{}", &header, 1),
                            )
                            .size(LabelSize::Small)
                            .color(Color::Muted),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap_1()
                    .justify_end()
                    .child(
                        Button::new("cancel-provider", tr(cx, "agent_ui.providers.cancel", "Cancel"))
                            .style(ButtonStyle::Outlined)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.draft = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("save-provider", tr(cx, "agent_ui.providers.save", "Save"))
                            .style(ButtonStyle::Filled)
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
            .into_any_element()
    }
}

impl ModalView for ConfigureProvidersModal {}

impl Focusable for ConfigureProvidersModal {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<DismissEvent> for ConfigureProvidersModal {}

impl Render for ConfigureProvidersModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("ConfigureProvidersModal")
            .occlude()
            .elevation_3(cx)
            .w(rems(40.))
            .on_action(cx.listener(Self::cancel))
            .focus_trap(&self.focus_handle)
            .child(
                Modal::new("configure-providers", None::<ScrollHandle>)
                    .header(
                        ModalHeader::new()
                            .headline(tr(cx, "agent_ui.providers.title", "Providers"))
                            .description(tr(
                                cx,
                                "agent_ui.providers.description",
                                "Choose where this agent sends model requests. Credentials are stored in the system keychain, never in settings.",
                            ))
                            .show_dismiss_button(true),
                    )
                    .child(
                        v_flex()
                            .id("providers-content")
                            .p_2()
                            .gap_3()
                            .max_h_128()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .when(self.needs_reconnect, |this| {
                                this.child(
                                    Callout::new()
                                        .severity(Severity::Warning)
                                        .icon(IconName::Warning)
                                        .title(tr(
                                            cx,
                                            "agent_ui.providers.reconnect_required_title",
                                            "Reconnect to Apply",
                                        ))
                                        .description(tr(
                                            cx,
                                            "agent_ui.providers.reconnect_required_description",
                                            "The agent reads provider settings when it connects. Reconnect it to use the new configuration.",
                                        ))
                                        .actions_slot(
                                            Button::new(
                                                "reconnect-agent",
                                                tr(
                                                    cx,
                                                    "agent_ui.providers.reconnect",
                                                    "Reconnect Agent",
                                                ),
                                            )
                                            .style(ButtonStyle::Filled)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.reconnect(cx);
                                            })),
                                        ),
                                )
                            })
                            .when_some(self.error.clone(), |this, error| {
                                this.child(
                                    Callout::new()
                                        .severity(Severity::Error)
                                        .icon(IconName::XCircle)
                                        .title(tr(
                                            cx,
                                            "agent_ui.providers.error_title",
                                            "Provider Not Updated",
                                        ))
                                        .description(error),
                                )
                            })
                            .child(self.render_providers(cx)),
                    )
                    .footer(
                        ModalFooter::new().end_slot(
                            Button::new("close-providers", tr(cx, "agent_ui.providers.close", "Close"))
                                .style(ButtonStyle::Outlined)
                                .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                        ),
                    )
                    .show_dismiss(true),
            )
            .vertical_scrollbar_for(&self.scroll_handle, window, cx)
    }
}

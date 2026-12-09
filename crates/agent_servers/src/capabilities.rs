//! One place that turns an agent's `initialize` response into capability flags.
//!
//! Agents declare capabilities unevenly: some omit whole objects, some send keys
//! the schema does not know about, and some report a protocol version ahead of
//! this build. Reading those declarations where they are consumed turns every
//! quirk into a scattered `is_some()` check, so consumers go through
//! [`NegotiatedCapabilities`] instead of touching `acp::AgentCapabilities`.

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema as acp;

/// The protocol version this build negotiates when it speaks to an agent.
///
/// A newer version is downgraded to this one rather than refused: capability
/// flags, not the version number, are what gate optional behavior.
pub const NEGOTIATED_PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::V1;

/// The oldest protocol version whose framing this build understands.
pub const MINIMUM_PROTOCOL_VERSION: ProtocolVersion = ProtocolVersion::V1;

/// A session lifecycle feature an agent may advertise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionFeature {
    /// `session/load`
    Load,
    /// `session/list`
    List,
    /// `session/delete`
    Delete,
    /// `session/fork`
    Fork,
    /// `session/archive` and `session/unarchive`
    Archive,
    /// `session/resume`
    Resume,
    /// `session/close`
    Close,
    /// `additionalDirectories` on session lifecycle requests
    AdditionalDirectories,
    /// `systemPrompt` on session lifecycle requests
    SystemPrompt,
}

/// Something unexpected in an agent's `initialize` response.
///
/// A diagnostic is informational: the connection stays usable, and the message
/// is surfaced through the ACP debug log so a surprising behavior has a reason
/// attached to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapabilityDiagnostic {
    /// The agent reported a protocol version newer than this build speaks.
    ProtocolVersionAhead {
        reported: ProtocolVersion,
        negotiated: ProtocolVersion,
    },
}

impl std::fmt::Display for CapabilityDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CapabilityDiagnostic::ProtocolVersionAhead {
                reported,
                negotiated,
            } => write!(
                f,
                "agent reported protocol version {reported}, downgrading to {negotiated}"
            ),
        }
    }
}

/// A diagnostic reduced to the values the UI has to phrase for the user.
///
/// The variants stay structured rather than pre-formatted so the presentation
/// layer can localize them; the log keeps the [`CapabilityDiagnostic`] form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapabilityWarning {
    /// The agent speaks a newer protocol version than this build negotiates.
    ProtocolVersionAhead { reported: u16, negotiated: u16 },
}

/// What an agent's `initialize` response allows this client to use.
#[derive(Clone, Debug)]
pub struct NegotiatedCapabilities {
    session_load: bool,
    providers: bool,
    prompt: acp::PromptCapabilities,
    session: acp::SessionCapabilities,
    auth: acp::AgentAuthCapabilities,
    diagnostics: Vec<CapabilityDiagnostic>,
}

impl NegotiatedCapabilities {
    /// Reads an `initialize` response, absorbing declarations this build cannot
    /// use instead of failing the connection.
    pub fn from_initialize(response: &acp::InitializeResponse) -> Self {
        let mut diagnostics = Vec::new();
        if response.protocol_version > NEGOTIATED_PROTOCOL_VERSION {
            diagnostics.push(CapabilityDiagnostic::ProtocolVersionAhead {
                reported: response.protocol_version,
                negotiated: NEGOTIATED_PROTOCOL_VERSION,
            });
        }

        Self::from_parts(&response.agent_capabilities, diagnostics)
    }

    /// Builds a capability view from the capabilities object alone.
    ///
    /// Test harnesses construct a connection without an `initialize` exchange,
    /// so they hand over the capabilities they want and get the same read path
    /// the real connection uses.
    #[cfg(any(test, feature = "test-support"))]
    pub fn from_agent_capabilities(capabilities: acp::AgentCapabilities) -> Self {
        Self::from_parts(&capabilities, Vec::new())
    }

    fn from_parts(
        capabilities: &acp::AgentCapabilities,
        diagnostics: Vec<CapabilityDiagnostic>,
    ) -> Self {
        Self {
            session_load: capabilities.load_session,
            providers: capabilities.providers.is_some(),
            prompt: capabilities.prompt_capabilities.clone(),
            session: capabilities.session_capabilities.clone(),
            auth: capabilities.auth.clone(),
            diagnostics,
        }
    }

    /// Whether this build can speak the version an agent reported at all.
    pub fn accepts_protocol_version(version: ProtocolVersion) -> bool {
        version >= MINIMUM_PROTOCOL_VERSION
    }

    pub fn prompt(&self) -> &acp::PromptCapabilities {
        &self.prompt
    }

    pub fn auth(&self) -> &acp::AgentAuthCapabilities {
        &self.auth
    }

    pub fn diagnostics(&self) -> &[CapabilityDiagnostic] {
        &self.diagnostics
    }

    /// The diagnostics as values the UI can phrase itself.
    pub fn warnings(&self) -> Vec<CapabilityWarning> {
        self.diagnostics
            .iter()
            .map(|diagnostic| match diagnostic {
                CapabilityDiagnostic::ProtocolVersionAhead {
                    reported,
                    negotiated,
                } => CapabilityWarning::ProtocolVersionAhead {
                    reported: reported.as_u16(),
                    negotiated: negotiated.as_u16(),
                },
            })
            .collect()
    }

    /// Whether the agent lets the client configure how model calls are routed.
    pub fn supports_providers(&self) -> bool {
        self.providers
    }

    pub fn supports_session(&self, feature: SessionFeature) -> bool {
        match feature {
            SessionFeature::Load => self.session_load,
            SessionFeature::List => self.session.list.is_some(),
            SessionFeature::Delete => self.session.delete.is_some(),
            SessionFeature::Fork => self.session.fork.is_some(),
            SessionFeature::Archive => self.session.archive.is_some(),
            SessionFeature::Resume => self.session.resume.is_some(),
            SessionFeature::Close => self.session.close.is_some(),
            SessionFeature::AdditionalDirectories => self.session.additional_directories.is_some(),
            SessionFeature::SystemPrompt => self.session.system_prompt.is_some(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initialize_response(version: ProtocolVersion) -> acp::InitializeResponse {
        acp::InitializeResponse::new(version)
    }

    #[test]
    fn version_one_is_accepted() {
        let capabilities =
            NegotiatedCapabilities::from_initialize(&initialize_response(ProtocolVersion::V1));
        assert!(capabilities.diagnostics().is_empty());
    }

    #[test]
    fn a_newer_protocol_version_is_downgraded_with_a_diagnostic() {
        let capabilities = NegotiatedCapabilities::from_initialize(&initialize_response(
            ProtocolVersion::from(99u16),
        ));
        assert_eq!(
            capabilities.diagnostics(),
            [CapabilityDiagnostic::ProtocolVersionAhead {
                reported: ProtocolVersion::from(99u16),
                negotiated: ProtocolVersion::V1,
            }]
        );
    }

    #[test]
    fn a_diagnostic_becomes_a_warning_the_ui_can_phrase() {
        let capabilities = NegotiatedCapabilities::from_initialize(&initialize_response(
            ProtocolVersion::from(99u16),
        ));
        assert_eq!(
            capabilities.warnings(),
            [CapabilityWarning::ProtocolVersionAhead {
                reported: 99,
                negotiated: 1,
            }]
        );

        let negotiated =
            NegotiatedCapabilities::from_initialize(&initialize_response(ProtocolVersion::V1));
        assert!(negotiated.warnings().is_empty());
    }

    #[test]
    fn an_agent_that_declares_nothing_supports_nothing_optional() {
        let capabilities =
            NegotiatedCapabilities::from_initialize(&initialize_response(ProtocolVersion::V1));
        for feature in [
            SessionFeature::Load,
            SessionFeature::List,
            SessionFeature::Delete,
            SessionFeature::Fork,
            SessionFeature::Archive,
            SessionFeature::Resume,
            SessionFeature::Close,
            SessionFeature::AdditionalDirectories,
            SessionFeature::SystemPrompt,
        ] {
            assert!(
                !capabilities.supports_session(feature),
                "{feature:?} should be unsupported when the agent declares nothing"
            );
        }
        assert!(!capabilities.prompt().image);
        assert!(!capabilities.prompt().audio);
        assert!(!capabilities.prompt().embedded_context);
    }

    #[test]
    fn declarations_map_to_the_matching_feature() {
        let mut session_capabilities = acp::SessionCapabilities::new();
        session_capabilities.list = Some(acp::SessionListCapabilities::new());
        session_capabilities.resume = Some(acp::SessionResumeCapabilities::new());
        session_capabilities.close = Some(acp::SessionCloseCapabilities::new());
        session_capabilities.system_prompt = Some(acp::SessionSystemPromptCapabilities::new());
        session_capabilities.archive = Some(acp::SessionArchiveCapabilities::new());

        let response = initialize_response(ProtocolVersion::V1).agent_capabilities(
            acp::AgentCapabilities::new()
                .load_session(true)
                .session_capabilities(session_capabilities),
        );
        let capabilities = NegotiatedCapabilities::from_initialize(&response);

        for feature in [
            SessionFeature::Load,
            SessionFeature::List,
            SessionFeature::Resume,
            SessionFeature::Close,
            SessionFeature::SystemPrompt,
            SessionFeature::Archive,
        ] {
            assert!(
                capabilities.supports_session(feature),
                "{feature:?} should be supported"
            );
        }
        for feature in [
            SessionFeature::Delete,
            SessionFeature::Fork,
            SessionFeature::AdditionalDirectories,
        ] {
            assert!(
                !capabilities.supports_session(feature),
                "{feature:?} should not be supported"
            );
        }
    }

    #[test]
    fn provider_configuration_follows_the_declaration() {
        let without =
            NegotiatedCapabilities::from_initialize(&initialize_response(ProtocolVersion::V1));
        assert!(!without.supports_providers());

        let response = initialize_response(ProtocolVersion::V1).agent_capabilities(
            acp::AgentCapabilities::new().providers(acp::ProvidersCapabilities::new()),
        );
        assert!(NegotiatedCapabilities::from_initialize(&response).supports_providers());
    }

    #[test]
    fn a_pre_release_protocol_version_is_rejected() {
        assert!(!NegotiatedCapabilities::accepts_protocol_version(
            ProtocolVersion::V0
        ));
        assert!(NegotiatedCapabilities::accepts_protocol_version(
            ProtocolVersion::V1
        ));
    }
}

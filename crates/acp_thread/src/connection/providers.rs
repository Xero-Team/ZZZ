//! The `providers/list`, `providers/set` and `providers/disable` surface.
//!
//! A provider is how an agent routes a model call to a protocol, an endpoint,
//! and a set of request headers. The agent keeps the configuration; this side
//! only edits it, and never reads a credential back out, because
//! `providers/list` reports the non-secret routing config alone.

use agent_client_protocol::v1::schema as acp;
use anyhow::Result;
use gpui::{App, Task};
use std::rc::Rc;

/// A provider configuration surface an agent may advertise.
pub trait AgentProviders {
    /// The providers this agent can route through, enabled or not.
    fn list_providers(&self, cx: &mut App) -> Task<Result<Vec<acp::ProviderInfo>>>;

    /// Replaces the full configuration for one provider.
    fn set_provider(&self, request: acp::SetProviderRequest, cx: &mut App) -> Task<Result<()>>;

    /// Turns a provider off.
    fn disable_provider(&self, provider_id: acp::ProviderId, cx: &mut App) -> Task<Result<()>>;
}

/// Whether a provider currently has a configuration, which a disabled one does not.
pub fn provider_is_enabled(provider: &acp::ProviderInfo) -> bool {
    provider.current.is_some()
}

/// The providers a client may offer to configure, which excludes the ones the
/// agent requires: those are always on and `providers/disable` must not touch
/// them.
pub fn provider_is_configurable(provider: &acp::ProviderInfo) -> bool {
    !provider.required
}

/// Whether `api_type` is one of the protocols the provider accepts.
pub fn provider_accepts_protocol(
    provider: &acp::ProviderInfo,
    api_type: &acp::LlmProtocol,
) -> bool {
    provider.supported.is_empty() || provider.supported.contains(api_type)
}

/// The protocol to start a new configuration with: the one already in use, then
/// the first one the provider accepts.
pub fn default_protocol(provider: &acp::ProviderInfo) -> Option<acp::LlmProtocol> {
    provider
        .current
        .as_ref()
        .map(|current| current.api_type.clone())
        .or_else(|| provider.supported.first().cloned())
}

/// A name for a protocol, for a picker that has no other label to show.
pub fn protocol_label(api_type: &acp::LlmProtocol) -> &str {
    match api_type {
        acp::LlmProtocol::Anthropic => "Anthropic",
        acp::LlmProtocol::OpenAi => "OpenAI",
        acp::LlmProtocol::Azure => "Azure OpenAI",
        acp::LlmProtocol::Vertex => "Google Vertex AI",
        acp::LlmProtocol::Bedrock => "AWS Bedrock",
        acp::LlmProtocol::Other(other) => other.as_str(),
        _ => "Unknown",
    }
}

/// The type-erased handle [`crate::AgentConnection::providers`] returns.
pub type ProviderHandle = Rc<dyn AgentProviders>;

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(
        supported: Vec<acp::LlmProtocol>,
        required: bool,
        current: Option<acp::ProviderCurrentConfig>,
    ) -> acp::ProviderInfo {
        acp::ProviderInfo::new("main", supported, required, current)
    }

    #[test]
    fn a_configured_provider_reports_that_it_is_enabled() {
        let configured = provider(
            vec![acp::LlmProtocol::Anthropic],
            false,
            Some(acp::ProviderCurrentConfig::new(
                acp::LlmProtocol::Anthropic,
                "https://api.anthropic.com",
            )),
        );
        let disabled = provider(vec![acp::LlmProtocol::Anthropic], false, None);

        assert!(provider_is_enabled(&configured));
        assert!(!provider_is_enabled(&disabled));
    }

    #[test]
    fn a_required_provider_is_not_offered_for_configuration() {
        assert!(!provider_is_configurable(&provider(
            vec![acp::LlmProtocol::OpenAi],
            true,
            None
        )));
        assert!(provider_is_configurable(&provider(
            vec![acp::LlmProtocol::OpenAi],
            false,
            None
        )));
    }

    #[test]
    fn a_provider_accepts_a_listed_protocol_and_any_protocol_when_it_lists_none() {
        let listed = provider(vec![acp::LlmProtocol::OpenAi], false, None);
        assert!(provider_accepts_protocol(
            &listed,
            &acp::LlmProtocol::OpenAi
        ));
        assert!(!provider_accepts_protocol(
            &listed,
            &acp::LlmProtocol::Anthropic
        ));

        let unlisted = provider(Vec::new(), false, None);
        assert!(provider_accepts_protocol(
            &unlisted,
            &acp::LlmProtocol::Bedrock
        ));
    }

    #[test]
    fn a_new_configuration_starts_from_the_protocol_in_use() {
        let configured = provider(
            vec![acp::LlmProtocol::OpenAi, acp::LlmProtocol::Azure],
            false,
            Some(acp::ProviderCurrentConfig::new(
                acp::LlmProtocol::Azure,
                "https://example.azure.com",
            )),
        );
        assert_eq!(default_protocol(&configured), Some(acp::LlmProtocol::Azure));

        let unconfigured = provider(vec![acp::LlmProtocol::OpenAi], false, None);
        assert_eq!(
            default_protocol(&unconfigured),
            Some(acp::LlmProtocol::OpenAi)
        );
        assert_eq!(default_protocol(&provider(Vec::new(), false, None)), None);
    }

    #[test]
    fn a_protocol_reads_as_a_label_and_an_unknown_one_keeps_its_name() {
        assert_eq!(protocol_label(&acp::LlmProtocol::OpenAi), "OpenAI");
        assert_eq!(
            protocol_label(&acp::LlmProtocol::Other("_custom".into())),
            "_custom"
        );
    }

    #[test]
    fn headers_survive_a_round_trip_through_the_request() {
        let request: acp::SetProviderRequest = serde_json::from_value(serde_json::json!({
            "providerId": "main",
            "apiType": "anthropic",
            "baseUrl": "https://api.anthropic.com",
            "headers": { "x-api-key": "secret" },
        }))
        .expect("the request is well formed");

        assert_eq!(request.provider_id, acp::ProviderId::new("main"));
        assert_eq!(request.headers["x-api-key"], "secret");
    }
}

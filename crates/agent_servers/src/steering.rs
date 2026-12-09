//! Mid-turn prompt delivery over ACP.
//!
//! ACP only carries whole turns: `session/prompt` resolves when a turn ends, so a
//! client that wants to correct an agent while it works has to wait. Agents that
//! can take a prompt into the turn in progress advertise the `steering` extension
//! in the `_meta` of their `initialize` response, and accept it as an extension
//! request. This module holds the wire types for that request; `AcpConnection`
//! sends it.
//!
//! The shapes below follow OpenCode's ACP agent (`_session/steering` with
//! `{ sessionId, prompt }`, answered with an `outcome`). An agent that does not
//! advertise the extension never sees them, so a client that gates on the
//! capability stays within ACP.

use agent_client_protocol::v1::schema as acp;
use agent_client_protocol::{JsonRpcRequest, JsonRpcResponse};
use serde::{Deserialize, Serialize};

/// Whether `meta` advertises the `steering` extension.
///
/// The capability is read from whichever `_meta` the agent put it in: ACP reserves
/// `_meta` on both the initialize response and its capabilities object, and an agent
/// may populate either.
pub(crate) fn supports_steering(
    meta: Option<&acp::Meta>,
    capabilities_meta: Option<&acp::Meta>,
) -> bool {
    let advertised = |meta: &acp::Meta| {
        meta.get(STEERING_META_KEY)
            .and_then(|steering| steering.get("supported"))
            .and_then(|supported| supported.as_bool())
            .unwrap_or(false)
    };
    meta.is_some_and(advertised) || capabilities_meta.is_some_and(advertised)
}

/// The `_meta` key an agent sets to `{"supported": true}` when it accepts
/// [`SteeringRequest`].
pub const STEERING_META_KEY: &str = "steering";

/// Hands `prompt` to the session's running turn.
#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcRequest)]
#[request(method = "_session/steering", response = SteeringResponse)]
#[serde(rename_all = "camelCase")]
pub struct SteeringRequest {
    pub session_id: acp::SessionId,
    pub prompt: Vec<acp::ContentBlock>,
}

impl SteeringRequest {
    pub fn new(session_id: acp::SessionId, prompt: Vec<acp::ContentBlock>) -> Self {
        Self { session_id, prompt }
    }
}

/// What the agent did with a [`SteeringRequest`].
#[derive(Debug, Clone, Serialize, Deserialize, JsonRpcResponse)]
pub struct SteeringResponse {
    /// `injected` when the running turn took the prompt; `promptRequired` when no
    /// turn was running and the prompt has to be sent as a whole turn.
    pub outcome: String,
    /// The agent's explanation for `promptRequired`, when it gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl SteeringResponse {
    /// Reads the outcome, keeping an unrecognized one as injected: the request was
    /// accepted, and resending the prompt would duplicate it.
    pub fn outcome(&self) -> acp_thread::SteerOutcome {
        match self.outcome.as_str() {
            "promptRequired" => acp_thread::SteerOutcome::PromptRequired {
                reason: self.reason.clone(),
            },
            other => {
                if other != "injected" {
                    log::warn!("Unknown steering outcome {other:?}; treating it as injected");
                }
                acp_thread::SteerOutcome::Injected
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injected_outcome() {
        let response = SteeringResponse {
            outcome: "injected".to_string(),
            reason: None,
        };
        assert_eq!(response.outcome(), acp_thread::SteerOutcome::Injected);
    }

    #[test]
    fn prompt_required_keeps_the_reason() {
        let response = SteeringResponse {
            outcome: "promptRequired".to_string(),
            reason: Some("noRunningTurn".to_string()),
        };
        assert_eq!(
            response.outcome(),
            acp_thread::SteerOutcome::PromptRequired {
                reason: Some("noRunningTurn".to_string())
            }
        );
    }

    #[test]
    fn unknown_outcome_is_injected() {
        let response = SteeringResponse {
            outcome: "somethingNew".to_string(),
            reason: None,
        };
        assert_eq!(response.outcome(), acp_thread::SteerOutcome::Injected);
    }

    #[test]
    fn request_serializes_the_opencode_shape() {
        let request = SteeringRequest::new(acp::SessionId::new("ses_1"), Vec::new());
        let value = serde_json::to_value(&request).unwrap();
        assert_eq!(value["sessionId"], "ses_1");
        assert_eq!(value["prompt"], serde_json::json!([]));
        assert!(value.get("session_id").is_none());
    }
}

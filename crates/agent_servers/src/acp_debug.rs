//! The JSON-RPC transcript the agent tools and the diagnostics page read.
//!
//! Payloads and credentials are stripped when a message is parsed, so a
//! recording sent in a prompt or an API key configured for a provider cannot
//! reach the transcript at all.

use agent_client_protocol::Error as AcpError;
use agent_client_protocol::v1::schema as acp;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use util::ResultExt as _;

/// How many messages the transcript keeps before it starts dropping the oldest.
pub(super) const MAX_DEBUG_BACKLOG_MESSAGES: usize = 2000;

/// What one stripped payload leaves behind.
const REDACTED_VALUE: &str = "<redacted>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcpDebugMessageDirection {
    Incoming,
    Outgoing,
    Stderr,
}

#[derive(Clone)]
pub enum AcpDebugMessageContent {
    Request {
        id: acp::RequestId,
        method: Arc<str>,
        params: Option<serde_json::Value>,
    },
    Response {
        id: acp::RequestId,
        result: Result<Option<serde_json::Value>, AcpError>,
    },
    Notification {
        method: Arc<str>,
        params: Option<serde_json::Value>,
    },
    Stderr {
        line: Arc<str>,
    },
}

#[derive(Clone)]
pub struct AcpDebugMessage {
    pub direction: AcpDebugMessageDirection,
    pub message: AcpDebugMessageContent,
}

impl AcpDebugMessage {
    fn parse(direction: AcpDebugMessageDirection, line: &str) -> Option<Self> {
        if direction == AcpDebugMessageDirection::Stderr {
            return Some(Self {
                direction,
                message: AcpDebugMessageContent::Stderr {
                    line: Arc::from(line),
                },
            });
        }

        let mut value: serde_json::Value = serde_json::from_str(line).ok()?;
        redact_payloads(&mut value);
        let object = value.as_object()?;

        let parsed_id = object
            .get("id")
            .map(|raw| serde_json::from_value::<acp::RequestId>(raw.clone()));

        let message = if let Some(method) = object.get("method").and_then(|method| method.as_str())
        {
            match parsed_id {
                Some(Ok(id)) => AcpDebugMessageContent::Request {
                    id,
                    method: method.into(),
                    params: object.get("params").cloned(),
                },
                Some(Err(err)) => {
                    log::warn!("Skipping JSON-RPC message with unparsable id: {err}");
                    return None;
                }
                None => AcpDebugMessageContent::Notification {
                    method: method.into(),
                    params: object.get("params").cloned(),
                },
            }
        } else if let Some(parsed_id) = parsed_id {
            let id = match parsed_id {
                Ok(id) => id,
                Err(err) => {
                    log::warn!("Skipping JSON-RPC response with unparsable id: {err}");
                    return None;
                }
            };

            if let Some(error) = object.get("error") {
                let acp_error =
                    serde_json::from_value::<AcpError>(error.clone()).unwrap_or_else(|err| {
                        log::warn!("Failed to deserialize ACP error: {err}");
                        AcpError::internal_error().data(error.to_string())
                    });

                AcpDebugMessageContent::Response {
                    id,
                    result: Err(acp_error),
                }
            } else {
                AcpDebugMessageContent::Response {
                    id,
                    result: Ok(object.get("result").cloned()),
                }
            }
        } else {
            return None;
        };

        Some(Self { direction, message })
    }
}

/// Replaces the parts of a message that must not outlive the transport.
///
/// Content blocks carry their bytes inline, so a recorded prompt would otherwise
/// sit in the transcript base64-encoded, and a provider's headers carry whatever
/// credential it authenticates with.
fn redact_payloads(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            let media_block = matches!(
                object.get("type").and_then(|kind| kind.as_str()),
                Some("audio" | "image")
            );
            for (key, value) in object.iter_mut() {
                if media_block && key == "data" {
                    *value = serde_json::Value::String(REDACTED_VALUE.to_owned());
                } else if key == "headers" {
                    redact_values(value);
                } else {
                    redact_payloads(value);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_payloads(item);
            }
        }
        _ => {}
    }
}

/// Strips every value reachable through `value`, keeping only its shape.
fn redact_values(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(object) => {
            for value in object.values_mut() {
                redact_values(value);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                redact_values(item);
            }
        }
        _ => *value = serde_json::Value::String(REDACTED_VALUE.to_owned()),
    }
}

#[derive(Default)]
struct AcpDebugLogState {
    messages: VecDeque<AcpDebugMessage>,
    subscribers: Vec<async_channel::Sender<AcpDebugMessage>>,
}

#[derive(Clone, Default)]
pub(super) struct AcpDebugLog {
    state: Arc<Mutex<AcpDebugLogState>>,
}

impl AcpDebugLog {
    pub(super) fn subscribe(
        &self,
    ) -> (
        Vec<AcpDebugMessage>,
        async_channel::Receiver<AcpDebugMessage>,
    ) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let backlog = state.messages.iter().cloned().collect();
        let (sender, receiver) = async_channel::unbounded();
        state.subscribers.push(sender);
        (backlog, receiver)
    }

    pub(super) fn record_line(&self, direction: AcpDebugMessageDirection, line: &str) {
        let Some(message) = AcpDebugMessage::parse(direction, line) else {
            return;
        };
        self.record_message(message);
    }

    fn record_message(&self, message: AcpDebugMessage) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if state.messages.len() == MAX_DEBUG_BACKLOG_MESSAGES {
            state.messages.pop_front();
        }
        state.messages.push_back(message.clone());

        state.subscribers.retain(|sender| !sender.is_closed());
        for sender in &state.subscribers {
            sender.try_send(message.clone()).log_err();
        }
    }

    pub(super) fn trailing_stderr(&self) -> Option<String> {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut lines = state
            .messages
            .iter()
            .rev()
            .take_while(|message| matches!(&message.message, AcpDebugMessageContent::Stderr { .. }))
            .filter_map(|message| match &message.message {
                AcpDebugMessageContent::Stderr { line } if !line.is_empty() => Some(line.as_ref()),
                _ => None,
            })
            .collect::<Vec<_>>();

        if lines.is_empty() {
            return None;
        }

        lines.reverse();
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_params(line: &str) -> serde_json::Value {
        let message = AcpDebugMessage::parse(AcpDebugMessageDirection::Outgoing, line)
            .expect("the line is a request");
        let AcpDebugMessageContent::Request {
            params: Some(params),
            ..
        } = message.message
        else {
            panic!("expected request params");
        };
        params
    }

    #[test]
    fn a_prompt_recording_keeps_its_type_but_not_its_bytes() {
        let params = request_params(
            r#"{"jsonrpc":"2.0","id":1,"method":"session/prompt","params":{"prompt":[{"type":"audio","data":"QUJD","mimeType":"audio/wav"}]}}"#,
        );

        assert_eq!(params["prompt"][0]["data"], REDACTED_VALUE);
        assert_eq!(params["prompt"][0]["mimeType"], "audio/wav");
    }

    #[test]
    fn a_prompt_image_is_stripped_the_same_way() {
        let params = request_params(
            r#"{"jsonrpc":"2.0","id":1,"method":"session/prompt","params":{"prompt":[{"type":"image","data":"QUJD","mimeType":"image/png"},{"type":"text","text":"explain this"}]}}"#,
        );

        assert_eq!(params["prompt"][0]["data"], REDACTED_VALUE);
        assert_eq!(params["prompt"][1]["text"], "explain this");
    }

    #[test]
    fn provider_headers_lose_their_values_and_keep_their_names() {
        let params = request_params(
            r#"{"jsonrpc":"2.0","id":2,"method":"providers/set","params":{"providerId":"anthropic","headers":{"x-api-key":"secret"}}}"#,
        );

        assert_eq!(params["providerId"], "anthropic");
        assert_eq!(params["headers"]["x-api-key"], REDACTED_VALUE);
    }

    #[test]
    fn a_data_field_that_is_not_media_is_left_alone() {
        let params = request_params(
            r#"{"jsonrpc":"2.0","id":3,"method":"session/prompt","params":{"prompt":"why","data":"keep me"}}"#,
        );

        assert_eq!(params["data"], "keep me");
    }
}

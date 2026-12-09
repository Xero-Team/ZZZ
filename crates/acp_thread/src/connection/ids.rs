//! The identifiers a connection hands out that are local to this client.
//!
//! Neither is a protocol type: an agent is free to name its own models, and a
//! user message is numbered here so a prompt can be followed across retries.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use std::{fmt, sync::Arc};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct UserMessageId(Arc<str>);

impl UserMessageId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string().into())
    }
}

/// Identifier for a language model exposed by an ACP agent.
///
/// This is a local newtype rather than a protocol type because agents are free
/// to use their own model identifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct AgentModelId(SharedString);

impl AgentModelId {
    pub fn new(id: impl Into<Self>) -> Self {
        id.into()
    }

    pub fn as_str(&self) -> &str {
        self.0.as_ref()
    }
}

impl AsRef<str> for AgentModelId {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for AgentModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<SharedString> for AgentModelId {
    fn from(id: SharedString) -> Self {
        Self(id)
    }
}

impl From<String> for AgentModelId {
    fn from(id: String) -> Self {
        Self(SharedString::from(id))
    }
}

impl From<&str> for AgentModelId {
    fn from(id: &str) -> Self {
        Self(SharedString::from(id.to_owned()))
    }
}

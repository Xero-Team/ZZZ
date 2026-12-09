//! The `providers/*` surface an ACP connection exposes to the configuration UI.
//!
//! The agent owns its provider configuration, so every method is one request and
//! nothing is cached here: another client of the same agent may change it, and
//! `providers/list` is the only source of truth about what is in effect.

use acp_thread::AgentProviders;
use agent_client_protocol::Agent;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema as acp;
use anyhow::Result;
use gpui::{App, Task};

use crate::acp::{into_foreground_future, map_acp_error};

/// One connection's provider configuration surface.
pub struct AcpProviders {
    connection: ConnectionTo<Agent>,
}

impl AcpProviders {
    pub(super) fn new(connection: ConnectionTo<Agent>) -> Self {
        Self { connection }
    }
}

impl AgentProviders for AcpProviders {
    fn list_providers(&self, cx: &mut App) -> Task<Result<Vec<acp::ProviderInfo>>> {
        let connection = self.connection.clone();
        cx.foreground_executor().spawn(async move {
            let response =
                into_foreground_future(connection.send_request(acp::ListProvidersRequest::new()))
                    .await
                    .map_err(map_acp_error)?;
            Ok(response.providers)
        })
    }

    fn set_provider(&self, request: acp::SetProviderRequest, cx: &mut App) -> Task<Result<()>> {
        let connection = self.connection.clone();
        cx.foreground_executor().spawn(async move {
            into_foreground_future(connection.send_request(request))
                .await
                .map_err(map_acp_error)?;
            Ok(())
        })
    }

    fn disable_provider(&self, provider_id: acp::ProviderId, cx: &mut App) -> Task<Result<()>> {
        let connection = self.connection.clone();
        cx.foreground_executor().spawn(async move {
            into_foreground_future(
                connection.send_request(acp::DisableProviderRequest::new(provider_id)),
            )
            .await
            .map_err(map_acp_error)?;
            Ok(())
        })
    }
}

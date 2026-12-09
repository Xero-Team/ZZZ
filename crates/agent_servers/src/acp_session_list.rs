//! The `session/list` surface an ACP connection exposes to the UI.
//!
//! Kept apart from `acp.rs`: the list holds a `ConnectionTo<Agent>` and one
//! method per lifecycle capability an agent may advertise, which is a unit of
//! its own next to the connection state machine.

use acp_thread::{
    AgentSessionInfo, AgentSessionList, AgentSessionListRequest, AgentSessionListResponse,
};
use agent_client_protocol::Agent;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema as acp;
use anyhow::Result;
use gpui::{App, Task};
use std::any::Any;
use std::path::PathBuf;
use std::rc::Rc;
use util::ResultExt as _;

use crate::acp::{into_foreground_future, map_acp_error, work_dirs_from_session_info};
use crate::capabilities::{NegotiatedCapabilities, SessionFeature};

/// The `session/list` sub-capabilities an agent advertised at `initialize`.
///
/// Passing them as one value keeps the constructor from growing a positional
/// boolean per lifecycle method ACP adds.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SessionListSupport {
    pub(super) delete: bool,
    pub(super) fork: bool,
    pub(super) archive: bool,
}

impl SessionListSupport {
    pub(super) fn from_capabilities(capabilities: &NegotiatedCapabilities) -> Self {
        Self {
            delete: capabilities.supports_session(SessionFeature::Delete),
            fork: capabilities.supports_session(SessionFeature::Fork),
            archive: capabilities.supports_session(SessionFeature::Archive),
        }
    }
}

pub struct AcpSessionList {
    connection: ConnectionTo<Agent>,
    support: SessionListSupport,
    updates_tx: async_channel::Sender<acp_thread::SessionListUpdate>,
    updates_rx: async_channel::Receiver<acp_thread::SessionListUpdate>,
}

impl AcpSessionList {
    pub(super) fn new(connection: ConnectionTo<Agent>, support: SessionListSupport) -> Self {
        let (tx, rx) = async_channel::unbounded();
        Self {
            connection,
            support,
            updates_tx: tx,
            updates_rx: rx,
        }
    }

    fn notify_update(&self) {
        self.updates_tx
            .try_send(acp_thread::SessionListUpdate::Refresh)
            .log_err();
    }

    pub(super) fn send_info_update(
        &self,
        session_id: acp::SessionId,
        update: acp::SessionInfoUpdate,
    ) {
        self.updates_tx
            .try_send(acp_thread::SessionListUpdate::SessionInfo { session_id, update })
            .log_err();
    }
}

impl AgentSessionList for AcpSessionList {
    fn list_sessions(
        &self,
        request: AgentSessionListRequest,
        cx: &mut App,
    ) -> Task<Result<AgentSessionListResponse>> {
        let conn = self.connection.clone();
        cx.foreground_executor().spawn(async move {
            let acp_request = acp::ListSessionsRequest::new()
                .cwd(request.cwd)
                .cursor(request.cursor)
                .archived(request.archived);
            let response = into_foreground_future(conn.send_request(acp_request))
                .await
                .map_err(map_acp_error)?;
            Ok(AgentSessionListResponse {
                sessions: response
                    .sessions
                    .into_iter()
                    .map(|s| AgentSessionInfo {
                        session_id: s.session_id,
                        work_dirs: Some(work_dirs_from_session_info(
                            s.cwd,
                            s.additional_directories,
                        )),

                        title: s.title.map(Into::into),
                        updated_at: s.updated_at.and_then(|date_str| date_str.parse().log_err()),
                        created_at: None,
                        archived: s.archived,
                        meta: s.meta,
                    })
                    .collect(),
                next_cursor: response.next_cursor,
                meta: response.meta,
            })
        })
    }

    fn supports_delete(&self) -> bool {
        self.support.delete
    }

    fn delete_session(&self, session_id: &acp::SessionId, cx: &mut App) -> Task<Result<()>> {
        if !self.supports_delete() {
            return Task::ready(Err(anyhow::anyhow!("delete_session not supported")));
        }

        let conn = self.connection.clone();
        let updates_tx = self.updates_tx.clone();
        let session_id = session_id.clone();
        cx.foreground_executor().spawn(async move {
            into_foreground_future(conn.send_request(acp::DeleteSessionRequest::new(session_id)))
                .await
                .map_err(map_acp_error)?;
            updates_tx
                .try_send(acp_thread::SessionListUpdate::Refresh)
                .log_err();
            Ok(())
        })
    }

    fn watch(
        &self,
        _cx: &mut App,
    ) -> Option<async_channel::Receiver<acp_thread::SessionListUpdate>> {
        Some(self.updates_rx.clone())
    }

    fn notify_refresh(&self) {
        self.notify_update();
    }

    fn supports_fork(&self) -> bool {
        self.support.fork
    }

    fn fork_session(
        &self,
        session_id: &acp::SessionId,
        cwd: PathBuf,
        additional_directories: Vec<PathBuf>,
        cx: &mut App,
    ) -> Task<Result<acp::SessionId>> {
        if !self.supports_fork() {
            return Task::ready(Err(anyhow::anyhow!("fork_session not supported")));
        }

        let conn = self.connection.clone();
        let updates_tx = self.updates_tx.clone();
        let request = acp::ForkSessionRequest::new(session_id.clone(), cwd)
            .additional_directories(additional_directories);
        cx.foreground_executor().spawn(async move {
            let response = into_foreground_future(conn.send_request(request))
                .await
                .map_err(map_acp_error)?;
            // The list the user picks from is stale until the new session is in it.
            updates_tx
                .try_send(acp_thread::SessionListUpdate::Refresh)
                .log_err();
            Ok(response.session_id)
        })
    }

    fn supports_archive(&self) -> bool {
        self.support.archive
    }

    fn archive_session(&self, session_id: &acp::SessionId, cx: &mut App) -> Task<Result<()>> {
        if !self.supports_archive() {
            return Task::ready(Err(anyhow::anyhow!("archive_session not supported")));
        }

        let conn = self.connection.clone();
        let updates_tx = self.updates_tx.clone();
        let request = acp::ArchiveSessionRequest::new(session_id.clone());
        cx.foreground_executor().spawn(async move {
            into_foreground_future(conn.send_request(request))
                .await
                .map_err(map_acp_error)?;
            updates_tx
                .try_send(acp_thread::SessionListUpdate::Refresh)
                .log_err();
            Ok(())
        })
    }

    fn unarchive_session(&self, session_id: &acp::SessionId, cx: &mut App) -> Task<Result<()>> {
        if !self.supports_archive() {
            return Task::ready(Err(anyhow::anyhow!("unarchive_session not supported")));
        }

        let conn = self.connection.clone();
        let updates_tx = self.updates_tx.clone();
        let request = acp::UnarchiveSessionRequest::new(session_id.clone());
        cx.foreground_executor().spawn(async move {
            into_foreground_future(conn.send_request(request))
                .await
                .map_err(map_acp_error)?;
            updates_tx
                .try_send(acp_thread::SessionListUpdate::Refresh)
                .log_err();
            Ok(())
        })
    }

    fn into_any(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

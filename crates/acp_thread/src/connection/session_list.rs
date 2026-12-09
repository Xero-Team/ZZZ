//! The session list an agent exposes through `session/list`.
//!
//! These types grow with every ACP lifecycle capability an agent may advertise
//! (delete, fork, archive), so they live apart from the connection traits that
//! consume them.

use agent_client_protocol::v1::schema as acp;
use anyhow::Result;
use gpui::{App, SharedString, Task};
use jiff::Timestamp;
use std::{any::Any, path::PathBuf, rc::Rc};
use util::path_list::PathList;

#[derive(Debug, Clone, Default)]
pub struct AgentSessionListRequest {
    pub cwd: Option<PathBuf>,
    pub cursor: Option<String>,
    /// Which archive states to return.
    ///
    /// `None` leaves the filter to the agent, which defaults to unarchived
    /// sessions only, so a caller that does not care about archives asks for
    /// nothing extra.
    pub archived: Option<acp::SessionArchiveFilter>,
    pub meta: Option<acp::Meta>,
}

#[derive(Debug, Clone)]
pub struct AgentSessionListResponse {
    pub sessions: Vec<AgentSessionInfo>,
    pub next_cursor: Option<String>,
    pub meta: Option<acp::Meta>,
}

impl AgentSessionListResponse {
    pub fn new(sessions: Vec<AgentSessionInfo>) -> Self {
        Self {
            sessions,
            next_cursor: None,
            meta: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AgentSessionInfo {
    pub session_id: acp::SessionId,
    pub work_dirs: Option<PathList>,
    pub title: Option<SharedString>,
    pub updated_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    /// The agent's own archive state for the session.
    ///
    /// `None` means the agent did not report it, which is the case for every
    /// agent without the archive capability and for sessions reconstructed from
    /// local metadata alone.
    pub archived: Option<bool>,
    pub meta: Option<acp::Meta>,
}

impl AgentSessionInfo {
    pub fn new(session_id: impl Into<acp::SessionId>) -> Self {
        Self {
            session_id: session_id.into(),
            work_dirs: None,
            title: None,
            updated_at: None,
            created_at: None,
            archived: None,
            meta: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum SessionListUpdate {
    Refresh,
    SessionInfo {
        session_id: acp::SessionId,
        update: acp::SessionInfoUpdate,
    },
}

pub trait AgentSessionList {
    fn list_sessions(
        &self,
        request: AgentSessionListRequest,
        cx: &mut App,
    ) -> Task<Result<AgentSessionListResponse>>;

    fn supports_delete(&self) -> bool {
        false
    }

    fn delete_session(&self, _session_id: &acp::SessionId, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Err(anyhow::anyhow!("delete_session not supported")))
    }

    fn delete_sessions(&self, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Err(anyhow::anyhow!("delete_sessions not supported")))
    }

    /// Whether the agent can copy a session's history into a new one.
    fn supports_fork(&self) -> bool {
        false
    }

    /// Copies `session_id` into a new session and returns the new session's id.
    ///
    /// The fork inherits the source session's history; `cwd` and
    /// `additional_directories` set the working roots of the copy.
    fn fork_session(
        &self,
        _session_id: &acp::SessionId,
        _cwd: PathBuf,
        _additional_directories: Vec<PathBuf>,
        _cx: &mut App,
    ) -> Task<Result<acp::SessionId>> {
        Task::ready(Err(anyhow::anyhow!("fork_session not supported")))
    }

    /// Whether the agent can move a session between its archived and active
    /// lists.
    fn supports_archive(&self) -> bool {
        false
    }

    /// Hides `session_id` from the agent's default `session/list` results.
    ///
    /// The local metadata store remains the source of truth for the sidebar;
    /// this keeps the agent's own list in step so an import or a fork does not
    /// resurrect a session the user archived here.
    fn archive_session(&self, _session_id: &acp::SessionId, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Err(anyhow::anyhow!("archive_session not supported")))
    }

    /// Returns `session_id` to the agent's default `session/list` results.
    fn unarchive_session(&self, _session_id: &acp::SessionId, _cx: &mut App) -> Task<Result<()>> {
        Task::ready(Err(anyhow::anyhow!("unarchive_session not supported")))
    }

    fn watch(&self, _cx: &mut App) -> Option<async_channel::Receiver<SessionListUpdate>> {
        None
    }

    fn notify_refresh(&self) {}

    fn into_any(self: Rc<Self>) -> Rc<dyn Any>;
}

impl dyn AgentSessionList {
    pub fn downcast<T: 'static + AgentSessionList + Sized>(self: Rc<Self>) -> Option<Rc<T>> {
        self.into_any().downcast().ok()
    }
}

//! Where a session runs: its working directory and the extra directories it may
//! read.
//!
//! Kept apart from `acp.rs` because the three request builders are pure
//! translation between [`PathList`] and the protocol's request types.

use agent_client_protocol::v1::schema as acp;
use anyhow::{Result, anyhow};
use std::path::PathBuf;
use util::path_list::PathList;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SessionDirectories {
    pub(super) cwd: PathBuf,
    pub(super) additional_directories: Vec<PathBuf>,
}

impl SessionDirectories {
    pub(super) fn into_new_session_request(
        self,
        mcp_servers: Vec<acp::McpServer>,
        system_prompt: Option<acp::SystemPrompt>,
    ) -> acp::NewSessionRequest {
        acp::NewSessionRequest::new(self.cwd)
            .additional_directories(self.additional_directories)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt)
    }

    pub(super) fn into_load_session_request(
        self,
        session_id: acp::SessionId,
        mcp_servers: Vec<acp::McpServer>,
        system_prompt: Option<acp::SystemPrompt>,
    ) -> acp::LoadSessionRequest {
        acp::LoadSessionRequest::new(session_id, self.cwd)
            .additional_directories(self.additional_directories)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt)
    }

    pub(super) fn into_resume_session_request(
        self,
        session_id: acp::SessionId,
        mcp_servers: Vec<acp::McpServer>,
        system_prompt: Option<acp::SystemPrompt>,
    ) -> acp::ResumeSessionRequest {
        acp::ResumeSessionRequest::new(session_id, self.cwd)
            .additional_directories(self.additional_directories)
            .mcp_servers(mcp_servers)
            .system_prompt(system_prompt)
    }
}

pub(super) fn session_directories_from_work_dirs(
    work_dirs: &PathList,
    supports_additional_directories: bool,
) -> Result<SessionDirectories> {
    let mut ordered_paths = work_dirs.ordered_paths();
    let cwd = ordered_paths
        .next()
        .cloned()
        .ok_or_else(|| anyhow!("Working directory cannot be empty"))?;
    let additional_directories = if supports_additional_directories {
        ordered_paths.cloned().collect()
    } else {
        Vec::new()
    };

    Ok(SessionDirectories {
        cwd,
        additional_directories,
    })
}

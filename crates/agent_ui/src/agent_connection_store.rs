use std::rc::Rc;

use acp_thread::{AgentConnection, LoadError};
use agent_servers::AcpConnection;
use agent_servers::{AgentServer, AgentServerDelegate};
use anyhow::Result;
use collections::HashMap;
use futures::{FutureExt, future::Shared};
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, SharedString, Subscription, Task, WeakEntity,
};

use project::{AgentServerStore, AgentServersUpdated, Project};
use watch::Receiver;

use crate::Agent;

pub enum AgentConnectionEntry {
    Connecting {
        connect_task: Shared<Task<Result<AgentConnectedState, LoadError>>>,
    },
    Connected(AgentConnectedState),
    Error {
        error: LoadError,
    },
}

#[derive(Clone)]
pub struct AgentConnectedState {
    pub connection: Rc<dyn AgentConnection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgentConnectionStatus {
    Disconnected,
    Connecting,
    Connected,
}

impl AgentConnectionEntry {
    pub fn wait_for_connection(&self) -> Shared<Task<Result<AgentConnectedState, LoadError>>> {
        match self {
            AgentConnectionEntry::Connecting { connect_task } => connect_task.clone(),
            AgentConnectionEntry::Connected(state) => Task::ready(Ok(state.clone())).shared(),
            AgentConnectionEntry::Error { error } => Task::ready(Err(error.clone())).shared(),
        }
    }

    pub fn status(&self) -> AgentConnectionStatus {
        match self {
            AgentConnectionEntry::Connecting { .. } => AgentConnectionStatus::Connecting,
            AgentConnectionEntry::Connected(_) => AgentConnectionStatus::Connected,
            AgentConnectionEntry::Error { .. } => AgentConnectionStatus::Disconnected,
        }
    }
}

pub enum AgentConnectionEntryEvent {
    NewVersionAvailable(SharedString),
}

impl EventEmitter<AgentConnectionEntryEvent> for AgentConnectionEntry {}

#[derive(Clone)]
pub struct ActiveAcpConnection {
    pub agent_id: project::AgentId,
    pub connection: Rc<AcpConnection>,
}

pub struct AgentConnectionStore {
    project: Entity<Project>,
    entries: HashMap<Agent, Entity<AgentConnectionEntry>>,
    _subscriptions: Vec<Subscription>,
}

impl AgentConnectionStore {
    pub fn new(project: Entity<Project>, cx: &mut Context<Self>) -> Self {
        let agent_server_store = project.read(cx).agent_server_store().clone();
        let subscription = cx.subscribe(&agent_server_store, Self::handle_agent_servers_updated);
        Self {
            project,
            entries: HashMap::default(),
            _subscriptions: vec![subscription],
        }
    }

    pub fn project(&self) -> &Entity<Project> {
        &self.project
    }

    pub fn entry(&self, key: &Agent) -> Option<&Entity<AgentConnectionEntry>> {
        self.entries.get(key)
    }

    pub fn connection_status(&self, key: &Agent, cx: &App) -> AgentConnectionStatus {
        self.entries
            .get(key)
            .map_or(AgentConnectionStatus::Disconnected, |entry| {
                entry.read(cx).status()
            })
    }

    pub fn agent_version(&self, key: &Agent, cx: &App) -> Option<SharedString> {
        match self.entries.get(key)?.read(cx) {
            AgentConnectionEntry::Connected(state) => state.connection.agent_version(),
            AgentConnectionEntry::Connecting { .. } | AgentConnectionEntry::Error { .. } => None,
        }
    }

    pub fn active_acp_connections(&self, cx: &App) -> Vec<ActiveAcpConnection> {
        self.entries
            .values()
            .filter_map(|entry| match entry.read(cx) {
                AgentConnectionEntry::Connected(state) => state
                    .connection
                    .clone()
                    .downcast::<AcpConnection>()
                    .map(|connection| ActiveAcpConnection {
                        agent_id: state.connection.agent_id(),
                        connection,
                    }),
                AgentConnectionEntry::Connecting { .. } | AgentConnectionEntry::Error { .. } => {
                    None
                }
            })
            .collect()
    }

    pub fn restart_connection(
        &mut self,
        key: Agent,
        server: Rc<dyn AgentServer>,
        cx: &mut Context<Self>,
    ) -> Entity<AgentConnectionEntry> {
        if let Some(entry) = self.entries.get(&key)
            && matches!(entry.read(cx), AgentConnectionEntry::Connecting { .. })
        {
            return entry.clone();
        }

        self.entries.remove(&key);
        self.request_connection(key, server, cx)
    }

    pub fn request_connection(
        &mut self,
        key: Agent,
        server: Rc<dyn AgentServer>,
        cx: &mut Context<Self>,
    ) -> Entity<AgentConnectionEntry> {
        if let Some(entry) = self.entries.get(&key) {
            return entry.clone();
        }

        let (mut new_version_rx, connect_task) = self.start_connection(server, cx);
        let connect_task = connect_task.shared();

        let entry = cx.new(|_cx| AgentConnectionEntry::Connecting {
            connect_task: connect_task.clone(),
        });

        self.entries.insert(key.clone(), entry.clone());
        cx.notify();

        cx.spawn({
            let key = key.clone();
            let entry = entry.downgrade();
            async move |this, cx| {
                let connect_result = connect_task.await;
                let Some(this) = this.upgrade() else {
                    return;
                };
                let Some(entry) = entry.upgrade() else {
                    return;
                };

                this.update(cx, move |this, cx| {
                    if this.entries.get(&key) != Some(&entry) {
                        return;
                    }

                    match connect_result {
                        Ok(connected_state) => {
                            entry.update(cx, move |entry, cx| {
                                if let AgentConnectionEntry::Connecting { .. } = entry {
                                    *entry = AgentConnectionEntry::Connected(connected_state);
                                    cx.notify();
                                }
                            });
                        }
                        Err(error) => {
                            entry.update(cx, move |entry, cx| {
                                if let AgentConnectionEntry::Connecting { .. } = entry {
                                    *entry = AgentConnectionEntry::Error { error };
                                    cx.notify();
                                }
                            });
                            this.entries.remove(&key);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();

        cx.spawn({
            let entry = entry.downgrade();
            async move |this, cx| {
                while let Ok(version) = new_version_rx.recv().await {
                    let Some(version) = version else {
                        continue;
                    };
                    let Some(this) = this.upgrade() else {
                        return;
                    };
                    let Some(entry) = entry.upgrade() else {
                        return;
                    };

                    this.update(cx, move |this, cx| {
                        if this.entries.get(&key) != Some(&entry) {
                            return;
                        }

                        entry.update(cx, move |_entry, cx| {
                            cx.emit(AgentConnectionEntryEvent::NewVersionAvailable(
                                version.into(),
                            ));
                        });
                        this.entries.remove(&key);
                        cx.notify();
                    });
                    break;
                }
            }
        })
        .detach();

        entry
    }

    fn handle_agent_servers_updated(
        &mut self,
        store: Entity<AgentServerStore>,
        _: &AgentServersUpdated,
        cx: &mut Context<Self>,
    ) {
        let store = store.read(cx);
        self.entries.retain(|key, _| match key {
            Agent::Absent => false,
            Agent::Custom { id } => store.external_agents.contains_key(id),
            #[cfg(any(test, feature = "test-support"))]
            Agent::Stub => true,
        });
        cx.notify();
    }

    fn start_connection(
        &self,
        server: Rc<dyn AgentServer>,
        cx: &mut Context<Self>,
    ) -> (
        Receiver<Option<String>>,
        Task<Result<AgentConnectedState, LoadError>>,
    ) {
        let (new_version_tx, new_version_rx) = watch::channel::<Option<String>>(None);

        let agent_server_store = self.project.read(cx).agent_server_store().clone();
        let delegate = AgentServerDelegate::new(agent_server_store, Some(new_version_tx));

        let connect_task = server.connect(delegate, self.project.clone(), cx);
        let connect_task = cx.spawn(async move |_this, _cx| match connect_task.await {
            Ok(connection) => Ok(AgentConnectedState { connection }),
            Err(err) => match err.downcast::<LoadError>() {
                Ok(load_error) => Err(load_error),
                Err(err) => Err(LoadError::Other(SharedString::from(err.to_string()))),
            },
        });
        (new_version_rx, connect_task)
    }
}

/// Any open workspace's connection store.
///
/// Connections are per panel, but an agent's archive state belongs to the agent,
/// so the store that happens to be open speaks for all of them. Only used where
/// the caller has no panel of its own, such as the sidebar archiving a thread it
/// did not open.
pub fn any_connection_store(
    multi_workspace: &Entity<workspace::MultiWorkspace>,
    cx: &App,
) -> Option<WeakEntity<AgentConnectionStore>> {
    multi_workspace
        .read(cx)
        .workspaces()
        .find_map(|workspace| workspace.read(cx).panel::<crate::AgentPanel>(cx))
        .map(|panel| panel.read(cx).connection_store().downgrade())
}

/// Moves a thread's session into or out of the agent's archived list.
///
/// The local metadata store stays authoritative for the sidebar, and the agent
/// keeps a list of its own: `session/list` hides archived sessions from every
/// client by default, so an archive done here has to reach the agent or the
/// session comes back on the next import. The reverse direction matters too,
/// because ACP asks a client to unarchive a session before loading it.
///
/// The local flag is written first and stays written: archiving may schedule the
/// thread's worktree for deletion, so undoing it here would leave the thread
/// pointing at a worktree that is already gone. A failure is left to the caller
/// to log, and the next `session/list` import reconciles the two sides.
pub fn sync_archived_state(
    connection_store: Option<WeakEntity<AgentConnectionStore>>,
    thread_id: crate::thread_metadata_store::ThreadId,
    archived: bool,
    cx: &mut App,
) -> Task<Result<()>> {
    let Some(metadata) = crate::thread_metadata_store::ThreadMetadataStore::global(cx)
        .read(cx)
        .entry(thread_id)
        .cloned()
    else {
        return Task::ready(Ok(()));
    };
    let Some(session_id) = metadata.session_id.clone() else {
        return Task::ready(Ok(()));
    };
    let Some(connection_store) = connection_store.and_then(|store| store.upgrade()) else {
        return Task::ready(Ok(()));
    };

    let agent = Agent::from(metadata.agent_id);
    let fs = <dyn fs::Fs>::global(cx);
    let Some(server) = agent.server(fs, agent::ThreadStore::global(cx)) else {
        return Task::ready(Ok(()));
    };

    let connected = connection_store.update(cx, |store, cx| {
        store
            .request_connection(agent, server, cx)
            .read(cx)
            .wait_for_connection()
    });

    cx.spawn(async move |cx| {
        let state = connected.await?;
        let request = cx.update(|cx| {
            let Some(list) = state
                .connection
                .session_list(cx)
                .filter(|list| list.supports_archive())
            else {
                // The agent keeps no archive state of its own, so the local
                // flag is the only one there is.
                return Task::ready(Ok(()));
            };
            if archived {
                list.archive_session(&session_id, cx)
            } else {
                list.unarchive_session(&session_id, cx)
            }
        });
        request.await
    })
}

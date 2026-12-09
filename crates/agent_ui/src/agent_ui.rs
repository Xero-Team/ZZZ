mod agent_configuration;
pub mod agent_connection_store;
mod agent_diff;
mod agent_panel;
mod agent_registry_ui;
pub mod ai_onboarding;
mod completion_provider;
mod config_options;
mod context_server_configuration;
pub(crate) mod conversation_view;
mod diagnostics;
mod entry_view_state;
mod external_source_prompt;
mod mention_set;
mod message_editor;
mod mode_selector;
mod model_search;
mod model_selector;
mod model_selector_popover;
mod profile_selector;
pub mod terminal_thread_metadata_store;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod thread_import;
pub mod thread_metadata_store;
pub mod thread_worktree_archive;
mod unicode_confusables;

pub mod threads_archive_view;
mod ui;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use ::ui::{IconName, KeyBinding, rems_from_px};
use agent_client_protocol::v1::schema as acp;
use agent_settings::{AgentProfileId, AgentSettings};
use command_palette_hooks::CommandPaletteFilter;
use editor::{Editor, SelectionEffects, scroll::Autoscroll};
use feature_flags::FeatureFlagAppExt as _;
use fs::Fs;
use gpui::{
    Action, App, Context, Entity, FocusHandle, ImageSource, Resource, SharedString, SharedUri,
    Window, actions,
};
use i18n as app_i18n;
use language::LanguageRegistry;
use project::{AgentId, DisableAiSettings, Project, image_store};
use rope::Point;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use settings::{Settings as _, SettingsStore};
use util::ResultExt as _;
use workspace::{OpenOptions, Workspace};

use crate::agent_configuration::{ConfigureContextServerModal, ManageProfilesModal};
pub use crate::agent_connection_store::{ActiveAcpConnection, AgentConnectionStore};
pub use crate::agent_panel::{
    AgentPanel, AgentPanelEvent, AgentPanelTerminalInfo, MaxIdleRetainedThreads, TerminalId,
};
use crate::agent_registry_ui::AgentRegistryPage;
pub use crate::thread_metadata_store::ThreadId;
pub use agent_diff::{AgentDiffPane, AgentDiffToolbar};
pub use conversation_view::ConversationView;
pub use external_source_prompt::ExternalSourcePrompt;
pub(crate) use mode_selector::ModeSelector;
pub(crate) use model_selector::ModelSelector;
pub(crate) use model_selector_popover::ModelSelectorPopover;
pub use thread_import::{
    AcpThreadImportOnboarding, CrossChannelImportOnboarding, ThreadImportModal,
    channels_with_threads, import_threads_from_other_channels,
};
use zzz_actions;
pub use zzz_actions::{CreateWorktree, NewWorktreeBranchTarget, SwitchWorktree};

/// A key binding sized to match the small labels used on toolbar and footer
/// buttons.
pub(crate) fn footer_key_binding(
    action: &dyn Action,
    focus_handle: &FocusHandle,
    cx: &App,
) -> KeyBinding {
    let key_binding = KeyBinding::for_action_in(action, focus_handle, cx);
    key_binding.size(rems_from_px(12.))
}

/// [`i18n::tr`] returning a [`SharedString`], which is what GPUI renders take.
pub(crate) fn tr(cx: &App, key: &'static str, fallback: &'static str) -> SharedString {
    app_i18n::tr(cx, key, fallback).into()
}

pub(crate) fn resolve_agent_image(
    dest_url: &str,
    project: Option<&Entity<Project>>,
    worktree_roots: &[PathBuf],
    cx: &App,
) -> Option<ImageSource> {
    if dest_url.starts_with("data:") {
        return None;
    }

    if dest_url.starts_with("http://") || dest_url.starts_with("https://") {
        return Some(ImageSource::Resource(Resource::Uri(SharedUri::from(
            dest_url.to_owned(),
        ))));
    }

    let decoded = urlencoding::decode(dest_url)
        .map_or_else(|_| dest_url.to_owned(), |decoded| decoded.into_owned());

    if let Some(project) = project {
        // Try the destination as written, then as relative to every worktree
        // root. `find_project_path` works in remote workspaces too, since it
        // matches against the worktree's own (remote) absolute path.
        let mut candidate_paths = vec![PathBuf::from(decoded.as_str())];
        candidate_paths.extend(worktree_roots.iter().map(|root| root.join(&decoded)));

        for candidate in &candidate_paths {
            let project_path = project.read(cx).find_project_path(candidate, cx);
            let Some(project_path) = project_path else {
                continue;
            };
            let is_remote = project
                .read(cx)
                .worktree_for_id(project_path.worktree_id, cx)
                .is_some_and(|worktree| !worktree.read(cx).is_local());
            if is_remote {
                return Some(image_store::project_image_source(
                    project.downgrade(),
                    project_path,
                ));
            }
            if let Some(path) = project.read(cx).absolute_path(&project_path, cx)
                && path.exists()
            {
                return Some(ImageSource::Resource(Resource::Path(Arc::from(
                    path.as_path(),
                ))));
            }
        }
    }

    // Local fallback when there is no project context or the destination is
    // not part of any worktree.
    let path = Path::new(&decoded);
    if path.is_absolute() && path.exists() {
        return Some(ImageSource::Resource(Resource::Path(Arc::from(path))));
    }

    for root in worktree_roots {
        let absolute_path = root.join(&decoded);
        if absolute_path.exists() {
            return Some(ImageSource::Resource(Resource::Path(Arc::from(
                absolute_path.as_path(),
            ))));
        }
    }

    None
}

pub(crate) fn open_abs_path_at_point(
    workspace: &mut Workspace,
    abs_path: PathBuf,
    point: Option<Point>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let project_path = workspace
        .project()
        .update(cx, |project, cx| project.find_project_path(&abs_path, cx));
    let fs = workspace.project().read(cx).fs().clone();
    let workspace = cx.weak_entity();
    window
        .spawn(cx, async move |cx| {
            let item = if let Some(project_path) = project_path {
                workspace
                    .update_in(cx, |workspace, window, cx| {
                        workspace.open_path(project_path, None, true, window, cx)
                    })?
                    .await?
            } else {
                let metadata = fs.metadata(&abs_path).await?;
                anyhow::ensure!(
                    metadata.is_some_and(|metadata| !metadata.is_dir),
                    "no file found at path {abs_path:?}"
                );
                workspace
                    .update_in(cx, |workspace, window, cx| {
                        workspace.open_abs_path(
                            abs_path,
                            OpenOptions {
                                focus: Some(true),
                                ..Default::default()
                            },
                            window,
                            cx,
                        )
                    })?
                    .await?
            };
            let Some(point) = point else {
                return Ok(());
            };
            let Some(editor) = item.downcast::<Editor>() else {
                return Ok(());
            };
            editor.update_in(cx, |editor, window, cx| {
                editor.change_selections(
                    SelectionEffects::scroll(Autoscroll::center()),
                    window,
                    cx,
                    |selections| selections.select_ranges([point..point]),
                );
            })?;
            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
}
pub const DEFAULT_THREAD_TITLE: &str = "New Agent Thread";

pub(crate) fn default_thread_title(cx: &App) -> SharedString {
    tr(cx, "agent_ui.default_thread_title", DEFAULT_THREAD_TITLE)
}

/// Maximum number of characters kept when deriving a thread title from a user prompt.
/// Kept short so the title stays readable in the panel toolbar and sidebar.
pub(crate) const PROVISIONAL_TITLE_MAX_CHARS: usize = 60;

/// Derives a readable single-line title from a user prompt.
///
/// Prompts are frequently multi-line or contain markdown and code, which makes poor titles.
/// This picks the first line with visible content, strips a leading markdown marker, collapses
/// runs of whitespace, and truncates the result. Returns `None` when nothing usable remains.
pub(crate) fn thread_title_from_prompt(text: &str) -> Option<SharedString> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !is_code_fence(line))?;

    let mut normalized = String::with_capacity(line.len());
    let mut previous_was_space = false;
    for character in strip_leading_markdown_marker(line).chars() {
        if character.is_whitespace() {
            if !previous_was_space && !normalized.is_empty() {
                normalized.push(' ');
            }
            previous_was_space = true;
        } else {
            normalized.push(character);
            previous_was_space = false;
        }
    }

    let normalized = normalized.trim();
    if normalized.is_empty() {
        return None;
    }

    Some(util::truncate_and_trailoff(normalized, PROVISIONAL_TITLE_MAX_CHARS).into())
}

/// Returns whether `line` is a markdown code fence delimiter (``` or ~~~).
fn is_code_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

/// Removes a leading markdown heading, block quote, or list marker so titles read naturally.
fn strip_leading_markdown_marker(line: &str) -> &str {
    let trimmed = line.trim_start();

    if let Some(rest) = trimmed.strip_prefix('#') {
        return rest.trim_start_matches('#').trim_start();
    }
    if let Some(rest) = trimmed.strip_prefix('>') {
        return rest.trim_start();
    }
    for marker in ['-', '*', '+'] {
        if let Some(rest) = trimmed.strip_prefix(marker)
            && rest.starts_with(char::is_whitespace)
        {
            return rest.trim_start();
        }
    }

    trimmed
}

const PARALLEL_AGENT_LAYOUT_BACKFILL_KEY: &str = "parallel_agent_layout_backfilled";
actions!(
    agent,
    [
        /// Toggles the menu to create new agent threads.
        ToggleNewThreadMenu,
        /// Toggles the options menu for agent settings and preferences.
        ToggleOptionsMenu,
        /// Toggles the profile or mode selector for switching between agent profiles.
        ToggleProfileSelector,
        /// Cycles through available session modes.
        CycleModeSelector,
        /// Cycles through favorited models in the ACP model selector.
        CycleFavoriteModels,
        /// Expands the message editor to full size.
        ExpandMessageEditor,
        /// Archives the currently selected thread.
        ArchiveSelectedThread,
        /// Removes the currently selected thread.
        RemoveSelectedThread,
        /// Starts a chat conversation with follow-up enabled.
        ChatWithFollow,
        /// Opens the active thread as a markdown file.
        OpenActiveThreadAsMarkdown,
        /// Opens the agent diff view to review changes.
        OpenAgentDiff,
        /// Toggles in-thread search for the active thread.
        ToggleSearch,
        /// Copies the current thread to the clipboard as JSON for debugging.
        CopyThreadToClipboard,
        /// Loads a thread from the clipboard JSON for debugging.
        LoadThreadFromClipboard,
        /// Keeps the current suggestion or change.
        Keep,
        /// Rejects the current suggestion or change.
        Reject,
        /// Rejects all suggestions or changes.
        RejectAll,
        /// Undoes the most recent reject operation, restoring the rejected changes.
        UndoLastReject,
        /// Keeps all suggestions or changes.
        KeepAll,
        /// Allow this operation only this time.
        AllowOnce,
        /// Allow this operation and remember the choice.
        AllowAlways,
        /// Reject this operation only this time.
        RejectOnce,
        /// Follows the agent's suggestions.
        Follow,
        /// Resets the trial upsell notification.
        ResetTrialUpsell,
        /// Resets the trial end upsell notification.
        ResetTrialEndUpsell,
        /// Opens the "Add Context" menu in the message editor.
        OpenAddContextMenu,
        /// Continues the current thread.
        ContinueThread,
        /// Interrupts the current generation and sends the message immediately.
        SendImmediately,
        /// Hands the message to the running turn instead of holding it until the turn ends.
        SteerMessage,
        /// Sends the next queued message immediately.
        SendNextQueuedMessage,
        /// Removes the first message from the queue (the next one to be sent).
        RemoveFirstQueuedMessage,
        /// Edits the first message in the queue (the next one to be sent).
        EditFirstQueuedMessage,
        /// Clears all messages from the queue.
        ClearMessageQueue,
        /// Opens the permission granularity dropdown for the current tool call.
        OpenPermissionDropdown,
        /// Toggles thinking mode for models that support extended thinking.
        ToggleThinkingMode,
        /// Cycles through available thinking effort levels for the current model.
        CycleThinkingEffort,
        /// Toggles the thinking effort selector menu open or closed.
        ToggleThinkingEffortMenu,
        /// Toggles fast mode for models that support it.
        ToggleFastMode,
        /// Scroll the output by one page up.
        ScrollOutputPageUp,
        /// Scroll the output by one page down.
        ScrollOutputPageDown,
        /// Scroll the output up by three lines.
        ScrollOutputLineUp,
        /// Scroll the output down by three lines.
        ScrollOutputLineDown,
        /// Scroll the output to the top.
        ScrollOutputToTop,
        /// Scroll the output to the bottom.
        ScrollOutputToBottom,
        /// Scroll the output to the previous user message.
        ScrollOutputToPreviousMessage,
        /// Scroll the output to the next user message.
        ScrollOutputToNextMessage,
        /// Import agent threads from other ZZZ release channels (e.g. Preview, Nightly).
        ImportThreadsFromOtherChannels,
    ]
);

actions!(
    dev,
    [
        /// Shows metadata for the currently active thread.
        ShowThreadMetadata,
        /// Shows metadata for all threads in the sidebar.
        ShowAllSidebarThreadMetadata,
    ]
);

/// Action to authorize a tool call with a specific permission option.
/// This is used by the permission granularity dropdown to authorize tool calls.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct AuthorizeToolCall {
    /// The tool call ID to authorize.
    pub tool_call_id: String,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The permission option ID to use.
    pub option_id: String,
    /// The kind of permission option (serialized as string).
    pub option_kind: String,
}

/// Action to select a permission granularity option from the dropdown.
/// This updates the selected granularity without triggering authorization.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct SelectPermissionGranularity {
    /// The tool call ID for which to select the granularity.
    pub tool_call_id: String,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The index of the selected granularity option.
    pub index: usize,
}

/// Action to toggle a command pattern checkbox in the permission dropdown.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct ToggleCommandPattern {
    /// The tool call ID for which to toggle the pattern.
    pub tool_call_id: String,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    /// The index of the command pattern to toggle.
    pub pattern_index: usize,
}

/// Creates a new conversation thread, optionally based on an existing thread.
#[derive(Default, Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct NewThread;

/// Opens a new terminal inside the agent panel.
#[derive(Default, Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct NewTerminalThread;

/// The kind of context server to configure when adding a new one.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContextServerType {
    /// A context server that runs locally via stdin/stdout.
    #[default]
    Local,
    /// A context server that is connected to over HTTP.
    Remote,
}

/// Adds a context server to the configuration.
#[derive(Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct AddContextServer {
    /// The kind of context server to add.
    #[serde(default)]
    pub context_server_type: ContextServerType,
}

impl Default for AddContextServer {
    fn default() -> Self {
        Self::local()
    }
}

impl AddContextServer {
    /// Returns an action that adds a local (stdin/stdout) context server.
    pub fn local() -> Self {
        Self {
            context_server_type: ContextServerType::Local,
        }
    }

    /// Returns an action that adds a remote (HTTP) context server.
    pub fn remote() -> Self {
        Self {
            context_server_type: ContextServerType::Remote,
        }
    }
}

/// Creates a new external agent conversation thread.
#[derive(Default, Clone, PartialEq, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct NewExternalAgentThread {
    /// Which agent to use for the conversation.
    agent: Option<Agent>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum Agent {
    #[default]
    #[serde(alias = "NativeAgent", alias = "TextThread", alias = "native_agent")]
    Absent,
    #[serde(alias = "Custom")]
    Custom {
        #[serde(rename = "name")]
        id: AgentId,
    },
    #[cfg(any(test, feature = "test-support"))]
    Stub,
}

impl From<AgentId> for Agent {
    fn from(id: AgentId) -> Self {
        if id.as_ref() == agent::ZZZ_AGENT_ID.as_ref() {
            Self::Absent
        } else {
            Self::Custom { id }
        }
    }
}

impl Agent {
    pub fn id(&self) -> AgentId {
        match self {
            Self::Absent => agent::ZZZ_AGENT_ID.clone(),
            Self::Custom { id } => id.clone(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Stub => "stub".into(),
        }
    }

    /// Returns `true` if this is the legacy `NativeAgent` variant.
    ///
    /// The built-in ZZZ Agent runtime has been removed. This method exists only to detect stale
    /// serialized data that still references the old agent so it can be handled safely.
    pub fn is_native(&self) -> bool {
        matches!(self, Self::Absent)
    }

    pub fn label(&self) -> SharedString {
        match self {
            Self::Absent => SharedString::default(),
            Self::Custom { id, .. } => id.0.clone(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Stub => "Stub Agent".into(),
        }
    }

    /// Only the test-only `Stub` variant is localized, so `cx` goes unread in a
    /// build without `test-support`.
    #[cfg_attr(
        not(any(test, feature = "test-support")),
        allow(
            unused_variables,
            reason = "only the test-support build reads these parameters"
        )
    )]
    pub fn localized_label(&self, cx: &App) -> SharedString {
        match self {
            Self::Absent => SharedString::default(),
            Self::Custom { id, .. } => id.0.clone(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Stub => tr(cx, "agent_ui.agent.stub", "Stub Agent"),
        }
    }

    pub fn icon(&self) -> Option<IconName> {
        match self {
            Self::Absent => None,
            Self::Custom { .. } => Some(IconName::Sparkle),
            #[cfg(any(test, feature = "test-support"))]
            Self::Stub => None,
        }
    }

    pub fn server(
        &self,
        _fs: Arc<dyn fs::Fs>,
        _thread_store: Entity<agent::ThreadStore>,
    ) -> Option<Rc<dyn agent_servers::AgentServer>> {
        match self {
            Self::Absent => None,
            Self::Custom { id: name } => {
                Some(Rc::new(agent_servers::CustomAgentServer::new(name.clone())))
            }
            #[cfg(any(test, feature = "test-support"))]
            Self::Stub => Some(Rc::new(
                crate::test_support::StubAgentServer::default_response(),
            )),
        }
    }
}

/// Content to initialize new external agent with.
pub enum AgentInitialContent {
    ThreadSummary {
        session_id: acp::SessionId,
        title: Option<SharedString>,
    },
    ContentBlock {
        blocks: Vec<acp::ContentBlock>,
        auto_submit: bool,
    },
    FromExternalSource(ExternalSourcePrompt),
}

impl From<ExternalSourcePrompt> for AgentInitialContent {
    fn from(prompt: ExternalSourcePrompt) -> Self {
        Self::FromExternalSource(prompt)
    }
}

/// Opens the profile management interface for configuring agent tools and settings.
#[derive(PartialEq, Clone, Default, Debug, Deserialize, JsonSchema, Action)]
#[action(namespace = agent)]
#[serde(deny_unknown_fields)]
pub struct ManageProfiles {
    #[serde(default)]
    pub customize_tools: Option<AgentProfileId>,
}

impl ManageProfiles {
    pub fn customize_tools(profile_id: AgentProfileId) -> Self {
        Self {
            customize_tools: Some(profile_id),
        }
    }
}

pub(crate) fn humanize_token_count(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1000..=9999 => {
            let thousands = count / 1000;
            let hundreds = (count % 1000 + 50) / 100;
            if hundreds == 0 {
                format!("{}k", thousands)
            } else if hundreds == 10 {
                format!("{}k", thousands + 1)
            } else {
                format!("{}.{}k", thousands, hundreds)
            }
        }
        10_000..=999_999 => format!("{}k", (count + 500) / 1000),
        1_000_000..=9_999_999 => {
            let millions = count / 1_000_000;
            let hundred_thousands = (count % 1_000_000 + 50_000) / 100_000;
            if hundred_thousands == 0 {
                format!("{}M", millions)
            } else if hundred_thousands == 10 {
                format!("{}M", millions + 1)
            } else {
                format!("{}.{}M", millions, hundred_thousands)
            }
        }
        10_000_000.. => format!("{}M", (count + 500_000) / 1_000_000),
    }
}

/// Initializes the `agent_ui` crate.
pub fn init(
    fs: Arc<dyn Fs>,
    language_registry: Arc<LanguageRegistry>,
    is_new_install: bool,
    cx: &mut App,
) {
    agent::ThreadStore::init_global(cx);
    rules_library::init(cx);
    agent_panel::init(cx);
    context_server_configuration::init(language_registry.clone(), fs.clone(), cx);
    thread_metadata_store::init(cx);
    terminal_thread_metadata_store::init(cx);

    cx.observe_new(move |workspace, window, cx| {
        ConfigureContextServerModal::register(workspace, language_registry.clone(), window, cx)
    })
    .detach();
    cx.observe_new(|workspace: &mut Workspace, _window, _cx| {
        workspace.register_action(
            move |workspace: &mut Workspace,
                  _: &zzz_actions::AcpRegistry,
                  window: &mut Window,
                  cx: &mut Context<Workspace>| {
                let existing = workspace
                    .active_pane()
                    .read(cx)
                    .items()
                    .find_map(|item| item.downcast::<AgentRegistryPage>());

                if let Some(existing) = existing {
                    existing.update(cx, |_, cx| {
                        project::AgentRegistryStore::global(cx)
                            .update(cx, |store, cx| store.refresh(cx));
                    });
                    workspace.activate_item(&existing, true, true, window, cx);
                } else {
                    let registry_page = AgentRegistryPage::new(window, cx);
                    workspace.add_item_to_active_pane(
                        Box::new(registry_page),
                        None,
                        true,
                        window,
                        cx,
                    );
                }
            },
        );
    })
    .detach();
    cx.observe_new(ManageProfilesModal::register).detach();
    cx.observe_new(|workspace: &mut Workspace, _window, _cx| {
        workspace.register_action(
            |workspace: &mut Workspace,
             _: &ImportThreadsFromOtherChannels,
             _window: &mut Window,
             cx: &mut Context<Workspace>| {
                import_threads_from_other_channels(workspace, cx);
            },
        );
    })
    .detach();

    // Update command palette filter based on AI settings
    update_command_palette_filter(cx);

    // Watch for settings changes
    cx.observe_global::<SettingsStore>(|app_cx| {
        // When settings change, update the command palette filter
        update_command_palette_filter(app_cx);
    })
    .detach();

    cx.on_flags_ready(|_, cx| {
        update_command_palette_filter(cx);
    })
    .detach();

    maybe_backfill_editor_layout(fs, is_new_install, cx);
}

fn maybe_backfill_editor_layout(fs: Arc<dyn Fs>, is_new_install: bool, cx: &mut App) {
    let kvp = db::kvp::KeyValueStore::global(cx);
    let already_backfilled = kvp
        .read_kvp(PARALLEL_AGENT_LAYOUT_BACKFILL_KEY)
        .log_err()
        .flatten()
        .is_some();
    if already_backfilled {
        return;
    }

    if !is_new_install {
        AgentSettings::backfill_editor_layout(fs, cx);
    }

    db::write_and_log(cx, move || async move {
        kvp.write_kvp(
            PARALLEL_AGENT_LAYOUT_BACKFILL_KEY.to_owned(),
            "1".to_owned(),
        )
        .await
    });
}

/// Command palette namespaces that are only reachable while the agent is enabled.
const AGENT_NAMESPACES: [&str; 3] = ["agent", "agents", "assistant"];

fn update_command_palette_filter(cx: &mut App) {
    let disable_ai = DisableAiSettings::get_global(cx).disable_ai;
    let agent_enabled = AgentSettings::get_global(cx).enabled;

    CommandPaletteFilter::update_global(cx, |filter, _| {
        if disable_ai {
            for namespace in AGENT_NAMESPACES.into_iter().chain(["copilot"]) {
                filter.hide_namespace(namespace);
            }
        } else {
            for namespace in AGENT_NAMESPACES {
                if agent_enabled {
                    filter.show_namespace(namespace);
                } else {
                    filter.hide_namespace(namespace);
                }
            }

            filter.show_namespace("multi_workspace");
        }
    });
}

#[cfg(test)]
mod tests {

    use super::*;
    use agent_settings::{AgentProfileId, AgentSettings};
    use command_palette_hooks::CommandPaletteFilter;
    use db::kvp::KeyValueStore;
    use gpui::{TestAppContext, px};
    use language::language_settings::AllLanguageSettings;
    use project::DisableAiSettings;
    use settings::{
        DockPosition, NotifyWhenAgentWaiting, PlaySoundWhenAgentDone, Settings, SettingsStore,
    };

    #[gpui::test]
    fn test_agent_command_palette_visibility(cx: &mut TestAppContext) {
        // Init settings
        cx.update(|cx| {
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            command_palette_hooks::init(cx);
            AgentSettings::register(cx);
            DisableAiSettings::register(cx);
            AllLanguageSettings::register(cx);
        });

        let agent_settings = AgentSettings {
            enabled: true,
            button: true,
            dock: DockPosition::Right,
            flexible: true,
            default_width: px(300.),
            default_height: px(600.),
            max_content_width: Some(px(850.)),
            default_profile: AgentProfileId::default(),
            profiles: Default::default(),
            notify_when_agent_waiting: NotifyWhenAgentWaiting::default(),
            play_sound_when_agent_done: PlaySoundWhenAgentDone::Never,
            single_file_review: false,
            edit_card_display: settings::ToolCallDisplay::AlwaysExpanded,
            tool_call_display: settings::ToolCallDisplay::Auto,
            terminal_init_command: None,
            cancel_generation_on_terminal_stop: true,
            use_modifier_to_send: true,
            message_editor_min_lines: 1,
            tool_permissions: Default::default(),
            show_turn_stats: false,
            show_merge_conflict_indicator: true,
            sidebar_side: Default::default(),
            thinking_display: Default::default(),
        };

        cx.update(|cx| {
            AgentSettings::override_global(agent_settings.clone(), cx);
            DisableAiSettings::override_global(DisableAiSettings { disable_ai: false }, cx);

            // Initial update
            update_command_palette_filter(cx);
        });

        // Assert visible
        cx.update(|cx| {
            let filter = CommandPaletteFilter::try_global(cx).unwrap();
            assert!(
                !filter.is_hidden(&NewThread),
                "NewThread should be visible by default"
            );
        });

        // Disable agent
        cx.update(|cx| {
            let mut new_settings = agent_settings.clone();
            new_settings.enabled = false;
            AgentSettings::override_global(new_settings, cx);

            // Trigger update
            update_command_palette_filter(cx);
        });

        // Assert hidden
        cx.update(|cx| {
            let filter = CommandPaletteFilter::try_global(cx).unwrap();
            assert!(
                filter.is_hidden(&NewThread),
                "NewThread should be hidden when agent is disabled"
            );
        });
    }

    async fn setup_backfill_test(cx: &mut TestAppContext) -> Arc<dyn Fs> {
        let fs = fs::FakeFs::new(cx.background_executor.clone());
        fs.save(
            paths::settings_file().as_path(),
            &"{}".into(),
            Default::default(),
        )
        .await
        .unwrap();

        cx.update(|cx| {
            cx.set_global(db::AppDatabase::test_new());
            let store = SettingsStore::test(cx);
            cx.set_global(store);
            AgentSettings::register(cx);
            DisableAiSettings::register(cx);
            cx.set_staff(true);
        });

        fs
    }

    #[gpui::test]
    async fn test_backfill_sets_kvp_flag(cx: &mut TestAppContext) {
        let fs = setup_backfill_test(cx).await;

        cx.update(|cx| {
            let kvp = KeyValueStore::global(cx);
            assert!(
                kvp.read_kvp(PARALLEL_AGENT_LAYOUT_BACKFILL_KEY)
                    .unwrap()
                    .is_none()
            );

            maybe_backfill_editor_layout(fs.clone(), false, cx);
        });

        cx.run_until_parked();

        let kvp = cx.update(|cx| KeyValueStore::global(cx));
        assert!(
            kvp.read_kvp(PARALLEL_AGENT_LAYOUT_BACKFILL_KEY)
                .unwrap()
                .is_some(),
            "flag should be set after backfill"
        );
    }

    #[gpui::test]
    async fn test_backfill_new_install_sets_flag_without_writing_settings(cx: &mut TestAppContext) {
        let fs = setup_backfill_test(cx).await;

        cx.update(|cx| {
            maybe_backfill_editor_layout(fs.clone(), true, cx);
        });

        cx.run_until_parked();

        let kvp = cx.update(|cx| KeyValueStore::global(cx));
        assert!(
            kvp.read_kvp(PARALLEL_AGENT_LAYOUT_BACKFILL_KEY)
                .unwrap()
                .is_some(),
            "flag should be set even for new installs"
        );

        let written = fs.load(paths::settings_file().as_path()).await.unwrap();
        assert_eq!(written.trim(), "{}", "settings file should be unchanged");
    }

    #[gpui::test]
    async fn test_backfill_is_idempotent(cx: &mut TestAppContext) {
        let fs = setup_backfill_test(cx).await;

        cx.update(|cx| {
            maybe_backfill_editor_layout(fs.clone(), false, cx);
        });

        cx.run_until_parked();

        let after_first = fs.load(paths::settings_file().as_path()).await.unwrap();

        cx.update(|cx| {
            maybe_backfill_editor_layout(fs.clone(), false, cx);
        });

        cx.run_until_parked();

        let after_second = fs.load(paths::settings_file().as_path()).await.unwrap();
        assert_eq!(
            after_first, after_second,
            "second call should not change settings"
        );
    }

    #[test]
    fn test_deserialize_external_agent_variants() {
        assert_eq!(
            serde_json::from_str::<Agent>(r#""NativeAgent""#).unwrap(),
            Agent::Absent,
        );
        assert_eq!(
            serde_json::from_str::<Agent>(r#"{"Custom":{"name":"my-agent"}}"#).unwrap(),
            Agent::Custom {
                id: "my-agent".into(),
            },
        );
    }

    #[gpui::test]
    async fn resolve_agent_image_loads_remote_images_through_project(cx: &mut TestAppContext) {
        use project::Project;

        let fs = fs::FakeFs::new(cx.executor());
        cx.update(|cx| {
            let settings_store = settings::SettingsStore::test(cx);
            cx.set_global(settings_store);
            <dyn Fs>::set_global(fs.clone(), cx);
        });
        let project = Project::test(fs, [], cx).await;
        project.update(cx, |project, cx| {
            project.add_test_remote_worktree("/remote/project", cx);
        });
        let worktree_roots = vec![PathBuf::from("/remote/project")];

        cx.update(|cx| {
            // A worktree-root-relative image resolves through the project image
            // store instead of the client filesystem, which has no such path.
            assert!(matches!(
                resolve_agent_image("assets/pic.png", Some(&project), &worktree_roots, cx),
                Some(ImageSource::Custom(_))
            ));

            // Web URLs remain plain URIs.
            assert!(matches!(
                resolve_agent_image(
                    "https://example.com/pic.png",
                    Some(&project),
                    &worktree_roots,
                    cx,
                ),
                Some(ImageSource::Resource(Resource::Uri(_)))
            ));
        });
    }
}

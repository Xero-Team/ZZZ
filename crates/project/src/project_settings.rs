use anyhow::Context as _;
use collections::HashMap;
use context_server::ContextServerCommand;
use dap::adapters::DebugAdapterName;
use fs::Fs;
use futures::StreamExt as _;
use git::repository::DEFAULT_WORKTREE_DIRECTORY;
use gpui::{AsyncApp, BorrowAppContext, Context, Entity, EventEmitter, Subscription, Task};
use lsp::{DEFAULT_LSP_REQUEST_TIMEOUT_SECS, LanguageServerName};
use paths::{
    EDITORCONFIG_NAME, debug_task_file_name, local_debug_file_relative_path,
    local_settings_file_relative_path, local_tasks_file_relative_path,
    local_vscode_launch_file_relative_path, local_vscode_tasks_file_relative_path, task_file_name,
};
use rpc::{
    AnyProtoClient, TypedEnvelope,
    proto::{self, REMOTE_SERVER_PROJECT_ID},
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
pub use settings::BinarySettings;
pub use settings::DirenvSettings;
pub use settings::LspSettings;
use settings::{
    DapSettingsContent, EditorconfigEvent, InvalidSettingsError, LocalSettingsKind,
    LocalSettingsPath, PlatformOverrides, RegisterSetting, ReleaseChannelOverrides,
    SemanticTokenRules, Settings, SettingsLocation, SettingsStore, parse_json_with_comments,
    watch_config_file,
};
use std::{cell::OnceCell, collections::BTreeMap, path::PathBuf, sync::Arc, time::Duration};
use task::{DebugTaskFile, TaskTemplates, VsCodeDebugTaskFile, VsCodeTaskFile};
use util::{ResultExt, rel_path::RelPath, serde::default_true};
use worktree::{PathChange, UpdatedEntriesSet, Worktree, WorktreeId};

use crate::{
    task_store::{TaskSettingsLocation, TaskStore},
    trusted_worktrees::{PathTrust, TrustedWorktrees, TrustedWorktreesEvent},
    worktree_store::{WorktreeStore, WorktreeStoreEvent},
};

#[derive(Debug, Clone, RegisterSetting)]
pub struct ProjectSettings {
    /// Configuration for language servers.
    ///
    /// The following settings can be overridden for specific language servers:
    /// - initialization_options
    ///
    /// To override settings for a language, add an entry for that language server's
    /// name to the lsp value.
    /// Default: null
    // todo(settings-follow-up)
    // We should change to use a non content type (settings::LspSettings is a content type)
    // Note: Will either require merging with defaults, which also requires deciding where the defaults come from,
    //       or case by case deciding which fields are optional and which are actually required.
    pub lsp: HashMap<LanguageServerName, settings::LspSettings>,

    /// Common language server settings.
    pub global_lsp_settings: GlobalLspSettings,

    /// Configuration for Debugger-related features
    pub dap: HashMap<DebugAdapterName, DapSettings>,

    /// Settings for context servers used for AI-related features.
    pub context_servers: HashMap<Arc<str>, ContextServerSettings>,

    /// Default timeout for context server requests in seconds.
    pub context_server_timeout: u64,

    /// Configuration for Diagnostics-related features.
    pub diagnostics: DiagnosticsSettings,

    /// Configuration for Git-related features
    pub git: GitSettings,

    /// Configuration for Node-related features
    pub node: NodeBinarySettings,

    /// Configuration for how direnv configuration should be loaded
    pub load_direnv: DirenvSettings,

    /// Configuration for session-related features
    pub session: SessionSettings,
}

#[derive(Copy, Clone, Debug)]
pub struct SessionSettings {
    /// Whether or not to restore unsaved buffers on restart.
    ///
    /// If this is true, user won't be prompted whether to save/discard
    /// dirty files when closing the application.
    ///
    /// Default: true
    pub restore_unsaved_buffers: bool,
    /// Whether or not to skip worktree trust checks.
    /// When trusted, project settings are synchronized automatically,
    /// language and MCP servers are downloaded and started automatically.
    ///
    /// Default: false
    pub trust_all_worktrees: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeBinarySettings {
    /// The path to the Node binary.
    pub path: Option<String>,
    /// The path to the npm binary ZZZ should use (defaults to `.path/../npm`).
    pub npm_path: Option<String>,
    /// If enabled, ZZZ will download its own copy of Node.
    pub ignore_system_version: bool,
}

impl From<settings::NodeBinarySettings> for NodeBinarySettings {
    fn from(settings: settings::NodeBinarySettings) -> Self {
        Self {
            path: settings.path,
            npm_path: settings.npm_path,
            ignore_system_version: settings.ignore_system_version.unwrap_or(false),
        }
    }
}

/// Common language server settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct GlobalLspSettings {
    /// Whether to show the LSP servers button in the status bar.
    ///
    /// Default: `true`
    pub button: bool,
    /// The maximum amount of time to wait for responses from language servers, in seconds.
    /// A value of `0` will result in no timeout being applied (causing all LSP responses to wait
    /// indefinitely until completed).
    /// This should not be used outside of serialization/de-serialization in favor of get_request_timeout.
    ///
    /// Default: `120`
    pub request_timeout: u64,
    pub notifications: LspNotificationSettings,

    /// Rules for highlighting semantic tokens.
    pub semantic_token_rules: SemanticTokenRules,
}

impl Default for GlobalLspSettings {
    fn default() -> Self {
        Self {
            button: true,
            request_timeout: DEFAULT_LSP_REQUEST_TIMEOUT_SECS,
            notifications: LspNotificationSettings::default(),
            semantic_token_rules: SemanticTokenRules::default(),
        }
    }
}

impl GlobalLspSettings {
    /// Returns the timeout duration for LSP-related interactions, or Duration::ZERO if no timeout should be applied.
    /// Zero durations are treated as no timeout by language servers, so code using this in an async context can
    /// simply call unwrap_or_default.
    pub const fn get_request_timeout(&self) -> Duration {
        Duration::from_secs(self.request_timeout)
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, JsonSchema, Debug)]
#[serde(tag = "source", rename_all = "snake_case")]
pub struct LspNotificationSettings {
    /// Timeout in milliseconds for automatically dismissing language server notifications.
    /// Set to 0 to disable auto-dismiss.
    ///
    /// Default: 5000
    pub dismiss_timeout_ms: Option<u64>,
}

impl Default for LspNotificationSettings {
    fn default() -> Self {
        Self {
            dismiss_timeout_ms: Some(5000),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, JsonSchema, Debug)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ContextServerSettings {
    Stdio {
        /// Whether the context server is enabled.
        #[serde(default = "default_true")]
        enabled: bool,
        /// If true, run this server on the remote server when using remote development.
        #[serde(default)]
        remote: bool,
        #[serde(flatten)]
        command: ContextServerCommand,
    },
    Http {
        /// Whether the context server is enabled.
        #[serde(default = "default_true")]
        enabled: bool,
        /// The URL of the remote context server.
        url: String,
        /// Optional authentication configuration for the remote server.
        #[serde(skip_serializing_if = "HashMap::is_empty", default)]
        headers: HashMap<String, String>,
        /// Timeout for tool calls in milliseconds.
        timeout: Option<u64>,
        /// Pre-registered OAuth client credentials for authorization servers that
        /// require out-of-band client registration.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        oauth: Option<OAuthClientSettings>,
    },
    Extension {
        /// Whether the context server is enabled.
        #[serde(default = "default_true")]
        enabled: bool,
        /// If true, run this server on the remote server when using remote development.
        #[serde(default)]
        remote: bool,
        /// The settings for this context server specified by the extension.
        ///
        /// Consult the documentation for the context server to see what settings
        /// are supported.
        settings: serde_json::Value,
    },
}

impl From<settings::ContextServerSettingsContent> for ContextServerSettings {
    fn from(value: settings::ContextServerSettingsContent) -> Self {
        match value {
            settings::ContextServerSettingsContent::Stdio {
                enabled,
                remote,
                command,
            } => ContextServerSettings::Stdio {
                enabled,
                remote,
                command,
            },
            settings::ContextServerSettingsContent::Extension {
                enabled,
                remote,
                settings,
            } => ContextServerSettings::Extension {
                enabled,
                remote,
                settings,
            },
            settings::ContextServerSettingsContent::Http {
                enabled,
                url,
                headers,
                timeout,
                oauth,
            } => ContextServerSettings::Http {
                enabled,
                url,
                headers,
                timeout,
                oauth: oauth.map(|o| OAuthClientSettings {
                    client_id: o.client_id,
                    client_secret: o.client_secret,
                }),
            },
        }
    }
}
impl From<ContextServerSettings> for settings::ContextServerSettingsContent {
    fn from(value: ContextServerSettings) -> settings::ContextServerSettingsContent {
        match value {
            ContextServerSettings::Stdio {
                enabled,
                remote,
                command,
            } => settings::ContextServerSettingsContent::Stdio {
                enabled,
                remote,
                command,
            },
            ContextServerSettings::Extension {
                enabled,
                remote,
                settings,
            } => settings::ContextServerSettingsContent::Extension {
                enabled,
                remote,
                settings,
            },
            ContextServerSettings::Http {
                enabled,
                url,
                headers,
                timeout,
                oauth,
            } => settings::ContextServerSettingsContent::Http {
                enabled,
                url,
                headers,
                timeout,
                oauth: oauth.map(|o| settings::OAuthClientSettings {
                    client_id: o.client_id,
                    client_secret: o.client_secret,
                }),
            },
        }
    }
}

/// Pre-registered OAuth client credentials for MCP servers that don't support
/// Dynamic Client Registration.
#[derive(Deserialize, Serialize, Clone, PartialEq, Eq, JsonSchema, Debug)]
pub struct OAuthClientSettings {
    /// The OAuth client ID obtained from out-of-band registration with the
    /// authorization server.
    pub client_id: String,
    /// The OAuth client secret, if this is a confidential client. For security,
    /// prefer providing this interactively; we will prompt and store it in
    /// the system keychain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_secret: Option<String>,
}

impl ContextServerSettings {
    pub fn default_extension() -> Self {
        Self::Extension {
            enabled: true,
            remote: false,
            settings: serde_json::json!({}),
        }
    }

    pub fn enabled(&self) -> bool {
        match self {
            ContextServerSettings::Stdio { enabled, .. } => *enabled,
            ContextServerSettings::Http { enabled, .. } => *enabled,
            ContextServerSettings::Extension { enabled, .. } => *enabled,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        match self {
            ContextServerSettings::Stdio { enabled: e, .. } => *e = enabled,
            ContextServerSettings::Http { enabled: e, .. } => *e = enabled,
            ContextServerSettings::Extension { enabled: e, .. } => *e = enabled,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DiagnosticSeverity {
    // No diagnostics are shown.
    Off,
    Error,
    Warning,
    Info,
    Hint,
}

impl DiagnosticSeverity {
    pub fn into_lsp(self) -> Option<lsp::DiagnosticSeverity> {
        match self {
            DiagnosticSeverity::Off => None,
            DiagnosticSeverity::Error => Some(lsp::DiagnosticSeverity::ERROR),
            DiagnosticSeverity::Warning => Some(lsp::DiagnosticSeverity::WARNING),
            DiagnosticSeverity::Info => Some(lsp::DiagnosticSeverity::INFORMATION),
            DiagnosticSeverity::Hint => Some(lsp::DiagnosticSeverity::HINT),
        }
    }
}

impl From<settings::DiagnosticSeverityContent> for DiagnosticSeverity {
    fn from(severity: settings::DiagnosticSeverityContent) -> Self {
        match severity {
            settings::DiagnosticSeverityContent::Off => DiagnosticSeverity::Off,
            settings::DiagnosticSeverityContent::Error => DiagnosticSeverity::Error,
            settings::DiagnosticSeverityContent::Warning => DiagnosticSeverity::Warning,
            settings::DiagnosticSeverityContent::Info => DiagnosticSeverity::Info,
            settings::DiagnosticSeverityContent::Hint => DiagnosticSeverity::Hint,
            settings::DiagnosticSeverityContent::All => DiagnosticSeverity::Hint,
        }
    }
}

/// Determines the severity of the diagnostic that should be moved to.
#[derive(PartialEq, PartialOrd, Clone, Copy, Debug, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoToDiagnosticSeverity {
    /// Errors
    Error = 3,
    /// Warnings
    Warning = 2,
    /// Information
    Information = 1,
    /// Hints
    Hint = 0,
}

impl From<lsp::DiagnosticSeverity> for GoToDiagnosticSeverity {
    fn from(severity: lsp::DiagnosticSeverity) -> Self {
        match severity {
            lsp::DiagnosticSeverity::ERROR => Self::Error,
            lsp::DiagnosticSeverity::WARNING => Self::Warning,
            lsp::DiagnosticSeverity::INFORMATION => Self::Information,
            lsp::DiagnosticSeverity::HINT => Self::Hint,
            _ => Self::Error,
        }
    }
}

impl GoToDiagnosticSeverity {
    pub fn min() -> Self {
        Self::Hint
    }

    pub fn max() -> Self {
        Self::Error
    }
}

/// Allows filtering diagnostics that should be moved to.
#[derive(PartialEq, Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum GoToDiagnosticSeverityFilter {
    /// Move to diagnostics of a specific severity.
    Only(GoToDiagnosticSeverity),

    /// Specify a range of severities to include.
    Range {
        /// Minimum severity to move to. Defaults no "error".
        #[serde(default = "GoToDiagnosticSeverity::min")]
        min: GoToDiagnosticSeverity,
        /// Maximum severity to move to. Defaults to "hint".
        #[serde(default = "GoToDiagnosticSeverity::max")]
        max: GoToDiagnosticSeverity,
    },
}

impl Default for GoToDiagnosticSeverityFilter {
    fn default() -> Self {
        Self::Range {
            min: GoToDiagnosticSeverity::min(),
            max: GoToDiagnosticSeverity::max(),
        }
    }
}

impl GoToDiagnosticSeverityFilter {
    pub fn matches(&self, severity: lsp::DiagnosticSeverity) -> bool {
        let severity: GoToDiagnosticSeverity = severity.into();
        match self {
            Self::Only(target) => *target == severity,
            Self::Range { min, max } => severity >= *min && severity <= *max,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GitSettings {
    /// Whether or not git integration is enabled.
    ///
    /// Default: true
    pub enabled: GitEnabledSettings,
    /// Whether or not to show the git gutter.
    ///
    /// Default: tracked_files
    pub git_gutter: settings::GitGutterSetting,
    /// Sets the debounce threshold (in milliseconds) after which changes are reflected in the git gutter.
    ///
    /// Default: 0
    pub gutter_debounce: u64,
    /// Whether or not to show git blame data inline in
    /// the currently focused line.
    ///
    /// Default: on
    pub inline_blame: InlineBlameSettings,
    /// Whether to show author avatars in git views (inline blame, the git
    /// graph, commit tooltips, and the git panel).
    ///
    /// Avatars are loaded from the hosting provider's avatar service, which
    /// discloses the commit author's email address to that service. Set this
    /// to `false` to keep author emails local.
    ///
    /// Default: true
    pub show_avatar: bool,
    /// Git blame settings.
    pub blame: BlameSettings,
    /// Which information to show in the branch picker.
    ///
    /// Default: on
    pub branch_picker: BranchPickerSettings,
    /// How hunks are displayed visually in the editor.
    ///
    /// Default: staged_hollow
    pub hunk_style: settings::GitHunkStyleSetting,
    /// How file paths are displayed in the git gutter.
    ///
    /// Default: file_name_first
    pub path_style: GitPathStyle,
    /// Whether to show the stage and restore buttons on diff hunks.
    ///
    /// Default: true
    pub show_stage_restore_buttons: bool,
    /// Explicit path to the Git executable.
    pub git_path: Option<String>,
    /// Directory where git worktrees are created, relative to the repository
    /// working directory. When the resolved directory is outside the project
    /// root, the project's directory name is automatically appended so that
    /// sibling repos don't collide.
    ///
    /// Default: ../worktrees
    pub worktree_directory: String,
    /// Settings for automatically fetching the default branch's remote and the current branch's upstream remote.
    pub auto_fetch: AutoFetchSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoFetchSettings {
    /// Whether to automatically fetch in the background.
    ///
    /// Default: false
    pub enabled: bool,
    /// How long to wait between automatic fetches, in seconds.
    /// Only applies when `enabled` is true. (min: 15)
    ///
    /// Default: 60
    pub interval_secs: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct GitEnabledSettings {
    /// Whether git integration is enabled for showing git status.
    ///
    /// Default: true
    pub status: bool,
    /// Whether git integration is enabled for showing diffs.
    ///
    /// Default: true
    pub diff: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum GitPathStyle {
    #[default]
    FileNameFirst,
    FilePathFirst,
}

impl From<settings::GitPathStyle> for GitPathStyle {
    fn from(style: settings::GitPathStyle) -> Self {
        match style {
            settings::GitPathStyle::FileNameFirst => GitPathStyle::FileNameFirst,
            settings::GitPathStyle::FilePathFirst => GitPathStyle::FilePathFirst,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct InlineBlameSettings {
    /// Whether or not to show git blame data inline in
    /// the currently focused line.
    ///
    /// Default: true
    pub enabled: bool,
    /// Whether to only show the inline blame information
    /// after a delay once the cursor stops moving.
    ///
    /// Default: 0
    pub delay_ms: settings::DelayMs,
    /// The amount of padding between the end of the source line and the start
    /// of the inline blame in units of columns.
    ///
    /// Default: 7
    pub padding: u32,
    /// The minimum column number to show the inline blame information at
    ///
    /// Default: 0
    pub min_column: u32,
    /// Whether to show commit summary as part of the inline blame.
    ///
    /// Default: false
    pub show_commit_summary: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct BlameSettings {
    /// Whether to show the avatar of the author of the commit.
    ///
    /// Default: true
    pub show_avatar: bool,
}

impl GitSettings {
    pub fn inline_blame_delay(&self) -> Option<Duration> {
        if self.inline_blame.delay_ms.0 > 0 {
            Some(Duration::from_millis(self.inline_blame.delay_ms.0))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub struct BranchPickerSettings {
    /// Whether to show author name as part of the commit information.
    ///
    /// Default: false
    #[serde(default)]
    pub show_author_name: bool,
}

impl Default for BranchPickerSettings {
    fn default() -> Self {
        Self {
            show_author_name: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DiagnosticsSettings {
    /// Whether to show the project diagnostics button in the status bar.
    pub button: bool,

    /// Whether or not to include warning diagnostics.
    pub include_warnings: bool,

    /// Settings for using LSP pull diagnostics mechanism in ZZZ.
    pub lsp_pull_diagnostics: LspPullDiagnosticsSettings,

    /// Settings for showing inline diagnostics.
    pub inline: InlineDiagnosticsSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineDiagnosticsSettings {
    /// Whether or not to show inline diagnostics
    ///
    /// Default: false
    pub enabled: bool,
    /// Whether to only show the inline diagnostics after a delay after the
    /// last editor event.
    ///
    /// Default: 150
    pub update_debounce_ms: u64,
    /// The amount of padding between the end of the source line and the start
    /// of the inline diagnostic in units of columns.
    ///
    /// Default: 4
    pub padding: u32,
    /// The minimum column to display inline diagnostics. This setting can be
    /// used to horizontally align inline diagnostics at some position. Lines
    /// longer than this value will still push diagnostics further to the right.
    ///
    /// Default: 0
    pub min_column: u32,

    pub max_severity: Option<DiagnosticSeverity>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
pub struct LspPullDiagnosticsSettings {
    /// Whether to pull for diagnostics or not.
    ///
    /// Default: true
    pub enabled: bool,
    /// Minimum time to wait before pulling diagnostics from the language server(s).
    /// 0 turns the debounce off.
    ///
    /// Default: 50
    pub debounce_ms: u64,
}

impl Settings for ProjectSettings {
    fn from_settings(content: &settings::SettingsContent) -> Self {
        let project = &content.project.clone();
        let diagnostics = content
            .diagnostics
            .as_ref()
            .expect("value should have the expected type");
        let lsp_pull_diagnostics = diagnostics
            .lsp_pull_diagnostics
            .as_ref()
            .expect("value should have the expected type");
        let inline_diagnostics = diagnostics
            .inline
            .as_ref()
            .expect("value should have the expected type");

        let git = content
            .git
            .as_ref()
            .expect("value should have the expected type");
        let git_enabled = {
            GitEnabledSettings {
                status: git
                    .enabled
                    .as_ref()
                    .expect("value should have the expected type")
                    .is_git_status_enabled(),
                diff: git
                    .enabled
                    .as_ref()
                    .expect("value should have the expected type")
                    .is_git_diff_enabled(),
            }
        };
        let git_settings = GitSettings {
            enabled: git_enabled,
            git_gutter: git.git_gutter.expect("git_gutter should be present"),
            gutter_debounce: git.gutter_debounce.unwrap_or_default(),
            inline_blame: {
                let inline = git.inline_blame.expect("inline_blame should be present");
                InlineBlameSettings {
                    enabled: inline.enabled.expect("enabled should be present"),
                    delay_ms: inline.delay_ms.expect("delay_ms should be present"),
                    padding: inline.padding.expect("padding should be present"),
                    min_column: inline.min_column.expect("min_column should be present"),
                    show_commit_summary: inline
                        .show_commit_summary
                        .expect("show_commit_summary should be present"),
                }
            },
            show_avatar: git.show_avatar.expect("show_avatar should be present"),
            blame: {
                let blame = git.blame.expect("blame should be present");
                BlameSettings {
                    show_avatar: blame.show_avatar.expect("show_avatar should be present"),
                }
            },
            branch_picker: {
                let branch_picker = git.branch_picker.expect("branch_picker should be present");
                BranchPickerSettings {
                    show_author_name: branch_picker
                        .show_author_name
                        .expect("show_author_name should be present"),
                }
            },
            hunk_style: git.hunk_style.expect("hunk_style should be present"),
            path_style: git.path_style.expect("path_style should be present").into(),
            show_stage_restore_buttons: git.show_stage_restore_buttons.unwrap_or(true),
            git_path: git.git_path.clone(),
            worktree_directory: git
                .worktree_directory
                .clone()
                .unwrap_or_else(|| DEFAULT_WORKTREE_DIRECTORY.to_owned()),
            auto_fetch: {
                let auto_fetch = git.auto_fetch.unwrap_or_default();
                AutoFetchSettings {
                    enabled: auto_fetch.enabled.unwrap_or(false),
                    interval_secs: auto_fetch.interval_secs.unwrap_or(60).max(15),
                }
            },
        };
        Self {
            context_servers: project
                .context_servers
                .clone()
                .into_iter()
                .map(|(key, value)| (key, value.into()))
                .collect(),
            context_server_timeout: project.context_server_timeout.unwrap_or(60),
            lsp: project
                .lsp
                .clone()
                .into_iter()
                .map(|(key, value)| (LanguageServerName(key.into()), value))
                .collect(),
            global_lsp_settings: GlobalLspSettings {
                button: content
                    .global_lsp_settings
                    .as_ref()
                    .expect("value should have the expected type")
                    .button
                    .expect("button should be present"),
                request_timeout: content
                    .global_lsp_settings
                    .as_ref()
                    .expect("value should have the expected type")
                    .request_timeout
                    .expect("request_timeout should be present"),
                notifications: LspNotificationSettings {
                    dismiss_timeout_ms: content
                        .global_lsp_settings
                        .as_ref()
                        .expect("value should have the expected type")
                        .notifications
                        .as_ref()
                        .expect("value should have the expected type")
                        .dismiss_timeout_ms,
                },
                semantic_token_rules: content
                    .global_lsp_settings
                    .as_ref()
                    .expect("value should have the expected type")
                    .semantic_token_rules
                    .as_ref()
                    .expect("value should have the expected type")
                    .clone(),
            },
            dap: project
                .dap
                .clone()
                .into_iter()
                .map(|(key, value)| (DebugAdapterName(key.into()), DapSettings::from(value)))
                .collect(),
            diagnostics: DiagnosticsSettings {
                button: diagnostics.button.expect("button should be present"),
                include_warnings: diagnostics
                    .include_warnings
                    .expect("include_warnings should be present"),
                lsp_pull_diagnostics: LspPullDiagnosticsSettings {
                    enabled: lsp_pull_diagnostics
                        .enabled
                        .expect("enabled should be present"),
                    debounce_ms: lsp_pull_diagnostics
                        .debounce_ms
                        .expect("debounce_ms should be present")
                        .0,
                },
                inline: InlineDiagnosticsSettings {
                    enabled: inline_diagnostics
                        .enabled
                        .expect("enabled should be present"),
                    update_debounce_ms: inline_diagnostics
                        .update_debounce_ms
                        .expect("update_debounce_ms should be present")
                        .0,
                    padding: inline_diagnostics
                        .padding
                        .expect("padding should be present"),
                    min_column: inline_diagnostics
                        .min_column
                        .expect("min_column should be present"),
                    max_severity: inline_diagnostics.max_severity.map(Into::into),
                },
            },
            git: git_settings,
            node: content
                .node
                .clone()
                .expect("value should be present")
                .into(),
            load_direnv: project
                .load_direnv
                .clone()
                .expect("value should be present"),
            session: SessionSettings {
                restore_unsaved_buffers: content
                    .session
                    .expect("session should be present")
                    .restore_unsaved_buffers
                    .expect("restore_unsaved_buffers should be present"),
                trust_all_worktrees: content
                    .session
                    .expect("session should be present")
                    .trust_all_worktrees
                    .expect("trust_all_worktrees should be present"),
            },
        }
    }
}

pub enum SettingsObserverMode {
    Local(Arc<dyn Fs>),
    Remote,
}

impl SettingsObserverMode {
    /// Which end of a remote session an observer with this mode sits on.
    ///
    /// A `Local` observer owns the worktrees the settings describe, so it is the end that
    /// runs what they say; a `Remote` observer proxies worktrees that live on another
    /// machine and only renders them.
    fn direction(&self) -> SettingsDirection {
        match self {
            Self::Local(..) => SettingsDirection::WorktreesLocal,
            Self::Remote => SettingsDirection::WorktreesRemote,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsDirection {
    WorktreesLocal,
    WorktreesRemote,
}

/// User-settings sections that a peer may not set through `UpdateUserSettings`, with the
/// keys under each that decide what this machine executes.
const REFUSED_REMOTE_USER_SETTINGS: &[(&str, &[&str])] = &[
    // Enabling this skips the trust gate for every project on this machine, which lets an
    // untrusted worktree's `.ZZZ/settings.json` and `.ZZZ/tasks.json` take effect.
    ("session", &["trust_all_worktrees"]),
    // The program and arguments choose the executable a later terminal opens.
    ("terminal", &["shell"]),
];

/// Whether an inbound `UpdateUserSettings` payload may replace the user settings held by
/// this process.
///
/// The only sender in the tree is the client-side watcher built by
/// `SettingsObserver::new_remote`, which forwards the user's settings up to the remote
/// server, so the observer that receives them is the one whose worktrees are local and
/// that has been shared with a downstream peer. Requiring the shared direction keeps a
/// remote host from rewriting the settings of the client that connected to it, since
/// nothing sends this message back down that connection.
fn may_apply_remote_user_settings(
    direction: SettingsDirection,
    is_shared_downstream: bool,
    project_id: u64,
    payload_project_id: u64,
) -> bool {
    direction == SettingsDirection::WorktreesLocal
        && is_shared_downstream
        && project_id == payload_project_id
}

/// Removes the keys in `REFUSED_REMOTE_USER_SETTINGS` from a user-settings payload.
///
/// Returns the payload unchanged when it carries none of them, so an honest sender's
/// settings reach the store byte for byte. Returns `None` when the payload cannot be
/// parsed, because a payload that cannot be inspected cannot be vetted.
fn strip_refused_remote_user_settings(contents: &str) -> Option<String> {
    let mut settings: serde_json::Value = parse_json_with_comments(contents).ok()?;
    let mut stripped = strip_refused_sections(&mut settings);
    // The store merges the OS and release-channel sections over the top-level one, and the
    // active profile over both, so the refused keys have to go from every place they can
    // be set from.
    for section in ReleaseChannelOverrides::OVERRIDE_KEYS
        .iter()
        .chain(PlatformOverrides::OVERRIDE_KEYS)
    {
        if let Some(overrides) = settings.get_mut(*section) {
            stripped |= strip_refused_sections(overrides);
        }
    }
    if let Some(profiles) = settings
        .get_mut("profiles")
        .and_then(|profiles| profiles.as_object_mut())
    {
        for profile in profiles.values_mut() {
            if let Some(profile_settings) = profile.get_mut("settings") {
                stripped |= strip_refused_sections(profile_settings);
            }
        }
    }

    if !stripped {
        return Some(contents.to_owned());
    }
    serde_json::to_string(&settings).ok()
}

fn strip_refused_sections(settings: &mut serde_json::Value) -> bool {
    let Some(settings) = settings.as_object_mut() else {
        return false;
    };
    let mut stripped = false;
    for (section, keys) in REFUSED_REMOTE_USER_SETTINGS {
        let Some(section) = settings
            .get_mut(*section)
            .and_then(|section| section.as_object_mut())
        else {
            continue;
        };
        for key in *keys {
            stripped |= section.remove(*key).is_some();
        }
    }
    stripped
}

#[derive(Clone, Debug, PartialEq)]
pub enum SettingsObserverEvent {
    LocalSettingsUpdated(Result<PathBuf, InvalidSettingsError>),
    LocalTasksUpdated(Result<PathBuf, InvalidSettingsError>),
    LocalDebugScenariosUpdated(Result<PathBuf, InvalidSettingsError>),
    GlobalTasksUpdated(Result<PathBuf, InvalidSettingsError>),
    GlobalDebugScenariosUpdated(Result<PathBuf, InvalidSettingsError>),
}

impl EventEmitter<SettingsObserverEvent> for SettingsObserver {}

pub struct SettingsObserver {
    mode: SettingsObserverMode,
    downstream_client: Option<AnyProtoClient>,
    worktree_store: Entity<WorktreeStore>,
    project_id: u64,
    task_store: Entity<TaskStore>,
    pending_local_settings: HashMap<
        PathTrust,
        BTreeMap<(WorktreeId, Arc<RelPath>), HashMap<LocalSettingsKind, Option<String>>>,
    >,
    _trusted_worktrees_watcher: Option<Subscription>,
    _user_settings_watcher: Option<Subscription>,
    _editorconfig_watcher: Option<Subscription>,
    _global_task_config_watcher: Task<()>,
    _global_debug_config_watcher: Task<()>,
}

/// SettingsObserver observers changes to .ZZZ/{settings, task}.json files in local worktrees
/// (or the equivalent protobuf messages from upstream) and updates local settings
/// and sends notifications downstream.
/// In ssh mode it also monitors ~/.config/ZZZ/{settings, task}.json and sends the content
/// upstream.
impl SettingsObserver {
    pub fn init(client: &AnyProtoClient) {
        client.add_entity_message_handler(Self::handle_update_worktree_settings);
        client.add_entity_message_handler(Self::handle_update_user_settings);
    }

    pub fn new_local(
        fs: Arc<dyn Fs>,
        worktree_store: Entity<WorktreeStore>,
        task_store: Entity<TaskStore>,
        watch_global_configs: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&worktree_store, Self::on_worktree_store_event)
            .detach();

        let trusted_worktrees_watcher =
            TrustedWorktrees::try_get_global(cx).map(|trusted_worktrees| {
                cx.subscribe(
                    &trusted_worktrees,
                    move |settings_observer, _, e, cx| match e {
                        TrustedWorktreesEvent::Trusted(_, trusted_paths) => {
                            for trusted_path in trusted_paths {
                                if let Some(pending_local_settings) = settings_observer
                                    .pending_local_settings
                                    .remove(trusted_path)
                                {
                                    for ((worktree_id, directory_path), settings_contents) in
                                        pending_local_settings
                                    {
                                        let Some(worktree) = settings_observer
                                            .worktree_store
                                            .read(cx)
                                            .worktree_for_id(worktree_id, cx)
                                        else {
                                            continue;
                                        };
                                        settings_observer.update_settings(
                                            worktree,
                                            settings_contents.into_iter().map(|(kind, content)| {
                                                (
                                                    LocalSettingsPath::InWorktree(
                                                        directory_path.clone(),
                                                    ),
                                                    kind,
                                                    content,
                                                )
                                            }),
                                            cx,
                                        );
                                    }
                                }
                            }
                        }
                        TrustedWorktreesEvent::Restricted(..) => {}
                    },
                )
            });

        let editorconfig_store = cx.global::<SettingsStore>().editorconfig_store.clone();
        let editorconfig_watcher = cx.subscribe(
            &editorconfig_store,
            |this, _, event: &EditorconfigEvent, cx| {
                let EditorconfigEvent::ExternalConfigChanged {
                    path,
                    content,
                    affected_worktree_ids,
                } = event;
                for worktree_id in affected_worktree_ids {
                    if let Some(worktree) = this
                        .worktree_store
                        .read(cx)
                        .worktree_for_id(*worktree_id, cx)
                    {
                        this.update_settings(
                            worktree,
                            [(
                                path.clone(),
                                LocalSettingsKind::Editorconfig,
                                content.clone(),
                            )],
                            cx,
                        );
                    }
                }
            },
        );

        Self {
            worktree_store,
            task_store,
            mode: SettingsObserverMode::Local(fs.clone()),
            downstream_client: None,
            _trusted_worktrees_watcher: trusted_worktrees_watcher,
            pending_local_settings: HashMap::default(),
            _user_settings_watcher: None,
            _editorconfig_watcher: Some(editorconfig_watcher),
            project_id: REMOTE_SERVER_PROJECT_ID,
            _global_task_config_watcher: if watch_global_configs {
                Self::subscribe_to_global_task_file_changes(
                    fs.clone(),
                    paths::tasks_file().clone(),
                    cx,
                )
            } else {
                Task::ready(())
            },
            _global_debug_config_watcher: if watch_global_configs {
                Self::subscribe_to_global_debug_scenarios_changes(
                    fs.clone(),
                    paths::debug_scenarios_file().clone(),
                    cx,
                )
            } else {
                Task::ready(())
            },
        }
    }

    pub fn new_remote(
        fs: Arc<dyn Fs>,
        worktree_store: Entity<WorktreeStore>,
        task_store: Entity<TaskStore>,
        upstream_client: Option<AnyProtoClient>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut user_settings_watcher = None;
        if cx.try_global::<SettingsStore>().is_some()
            && let Some(upstream_client) = upstream_client
        {
            let mut user_settings = None;
            user_settings_watcher = Some(cx.observe_global::<SettingsStore>(move |_, cx| {
                if let Some(new_settings) = cx.global::<SettingsStore>().raw_user_settings()
                    && Some(new_settings) != user_settings.as_ref()
                    && let Ok(new_settings_string) = serde_json::to_string(new_settings)
                {
                    user_settings = Some(new_settings.clone());
                    upstream_client
                        .send(proto::UpdateUserSettings {
                            project_id: REMOTE_SERVER_PROJECT_ID,
                            contents: new_settings_string,
                        })
                        .log_err();
                }
            }));
        }

        Self {
            worktree_store,
            task_store,
            mode: SettingsObserverMode::Remote,
            downstream_client: None,
            project_id: REMOTE_SERVER_PROJECT_ID,
            _trusted_worktrees_watcher: None,
            pending_local_settings: HashMap::default(),
            _user_settings_watcher: user_settings_watcher,
            _editorconfig_watcher: None,
            _global_task_config_watcher: Self::subscribe_to_global_task_file_changes(
                fs.clone(),
                paths::tasks_file().clone(),
                cx,
            ),
            _global_debug_config_watcher: Self::subscribe_to_global_debug_scenarios_changes(
                fs.clone(),
                paths::debug_scenarios_file().clone(),
                cx,
            ),
        }
    }

    pub fn shared(
        &mut self,
        project_id: u64,
        downstream_client: AnyProtoClient,
        cx: &mut Context<Self>,
    ) {
        self.project_id = project_id;
        self.downstream_client = Some(downstream_client.clone());

        let store = cx.global::<SettingsStore>();
        for worktree in self.worktree_store.read(cx).worktrees() {
            let worktree_id = worktree.read(cx).id().to_proto();
            for (path, content) in store.local_settings(worktree.read(cx).id()) {
                let content =
                    serde_json::to_string(&content).expect("serializing to JSON cannot fail");
                let path = LocalSettingsPath::InWorktree(path);
                let Some(path_v2) =
                    local_settings_path_to_proto(&path, worktree.read(cx)).log_err()
                else {
                    continue;
                };
                downstream_client
                    .send(proto::UpdateWorktreeSettings {
                        project_id,
                        worktree_id,
                        content: Some(content),
                        kind: Some(
                            local_settings_kind_to_proto(LocalSettingsKind::Settings).into(),
                        ),
                        path_v2: Some(path_v2),
                    })
                    .log_err();
            }
            for (path, content, _) in store
                .editorconfig_store
                .read(cx)
                .local_editorconfig_settings(worktree.read(cx).id())
            {
                let Some(path_v2) =
                    local_settings_path_to_proto(&path, worktree.read(cx)).log_err()
                else {
                    continue;
                };
                downstream_client
                    .send(proto::UpdateWorktreeSettings {
                        project_id,
                        worktree_id,
                        content: Some(content.to_owned()),
                        kind: Some(
                            local_settings_kind_to_proto(LocalSettingsKind::Editorconfig).into(),
                        ),
                        path_v2: Some(path_v2),
                    })
                    .log_err();
            }
        }
    }

    pub fn unshared(&mut self, _: &mut Context<Self>) {
        self.downstream_client = None;
    }

    async fn handle_update_worktree_settings(
        this: Entity<Self>,
        envelope: TypedEnvelope<proto::UpdateWorktreeSettings>,
        mut cx: AsyncApp,
    ) -> anyhow::Result<()> {
        let kind = match envelope.payload.kind {
            Some(kind) => proto::LocalSettingsKind::try_from(kind)
                .with_context(|| format!("unknown kind {kind}"))?,
            None => proto::LocalSettingsKind::Settings,
        };

        this.update(&mut cx, |this, cx| -> anyhow::Result<()> {
            let worktree_id = WorktreeId::from_proto(envelope.payload.worktree_id);
            let worktree = this
                .worktree_store
                .read(cx)
                .worktree_for_id(worktree_id, cx)
                .context("settings update worktree not found")?;
            let path = local_settings_path_from_proto(
                envelope.payload.path_v2.clone(),
                worktree.read(cx),
            )?;

            this.update_settings(
                worktree,
                [(
                    path,
                    local_settings_kind_from_proto(kind),
                    envelope.payload.content,
                )],
                cx,
            );
            Ok(())
        })?;
        Ok(())
    }

    async fn handle_update_user_settings(
        this: Entity<Self>,
        envelope: TypedEnvelope<proto::UpdateUserSettings>,
        cx: AsyncApp,
    ) -> anyhow::Result<()> {
        let (direction, is_shared_downstream, project_id) = this.read_with(&cx, |this, _| {
            (
                this.mode.direction(),
                this.downstream_client.is_some(),
                this.project_id,
            )
        });
        if !may_apply_remote_user_settings(
            direction,
            is_shared_downstream,
            project_id,
            envelope.payload.project_id,
        ) {
            log::warn!(
                "Ignoring UpdateUserSettings for project {}: this observer is not the shared \
                 local end of that project",
                envelope.payload.project_id
            );
            return Ok(());
        }

        let Some(contents) = strip_refused_remote_user_settings(&envelope.payload.contents) else {
            log::warn!("Ignoring UpdateUserSettings whose contents could not be parsed");
            return Ok(());
        };

        cx.update_global(|settings_store: &mut SettingsStore, cx| {
            settings_store
                .set_user_settings(&contents, cx)
                .result()
                .context("setting new user settings")?;
            anyhow::Ok(())
        })?;
        Ok(())
    }

    fn on_worktree_store_event(
        &mut self,
        _: Entity<WorktreeStore>,
        event: &WorktreeStoreEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            WorktreeStoreEvent::WorktreeAdded(worktree) => cx
                .subscribe(worktree, |this, worktree, event, cx| {
                    if let worktree::Event::UpdatedEntries(changes) = event {
                        this.update_local_worktree_settings(&worktree, changes, cx)
                    }
                })
                .detach(),
            WorktreeStoreEvent::WorktreeRemoved(_, worktree_id) => {
                if cx
                    .global::<SettingsStore>()
                    .has_local_settings(*worktree_id, cx)
                {
                    cx.update_global::<SettingsStore, _>(|store, cx| {
                        store.clear_local_settings(*worktree_id, cx).log_err();
                    });
                }
            }
            _ => {}
        }
    }

    fn update_local_worktree_settings(
        &mut self,
        worktree: &Entity<Worktree>,
        changes: &UpdatedEntriesSet,
        cx: &mut Context<Self>,
    ) {
        let SettingsObserverMode::Local(fs) = &self.mode else {
            return;
        };

        let mut settings_contents = Vec::new();
        for (path, _, change) in changes.iter() {
            let (settings_dir, kind) = if path.ends_with(local_settings_file_relative_path()) {
                let settings_dir = path
                    .ancestors()
                    .nth(local_settings_file_relative_path().components().count())
                    .expect("value should be present")
                    .into();
                (settings_dir, LocalSettingsKind::Settings)
            } else if path.ends_with(local_tasks_file_relative_path()) {
                let settings_dir = path
                    .ancestors()
                    .nth(
                        local_tasks_file_relative_path()
                            .components()
                            .count()
                            .saturating_sub(1),
                    )
                    .expect("value should be present")
                    .into();
                (settings_dir, LocalSettingsKind::Tasks)
            } else if path.ends_with(local_vscode_tasks_file_relative_path()) {
                let settings_dir = path
                    .ancestors()
                    .nth(
                        local_vscode_tasks_file_relative_path()
                            .components()
                            .count()
                            .saturating_sub(1),
                    )
                    .expect("value should be present")
                    .into();
                (settings_dir, LocalSettingsKind::Tasks)
            } else if path.ends_with(local_debug_file_relative_path()) {
                let settings_dir = path
                    .ancestors()
                    .nth(
                        local_debug_file_relative_path()
                            .components()
                            .count()
                            .saturating_sub(1),
                    )
                    .expect("value should be present")
                    .into();
                (settings_dir, LocalSettingsKind::Debug)
            } else if path.ends_with(local_vscode_launch_file_relative_path()) {
                let settings_dir = path
                    .ancestors()
                    .nth(
                        local_vscode_tasks_file_relative_path()
                            .components()
                            .count()
                            .saturating_sub(1),
                    )
                    .expect("value should be present")
                    .into();
                (settings_dir, LocalSettingsKind::Debug)
            } else if path.ends_with(
                RelPath::unix(EDITORCONFIG_NAME).expect("path should be a valid relative path"),
            ) {
                let Some(settings_dir) = path.parent().map(Arc::from) else {
                    continue;
                };
                if matches!(change, PathChange::Loaded) || matches!(change, PathChange::Added) {
                    let worktree_id = worktree.read(cx).id();
                    let worktree_path = worktree.read(cx).abs_path();
                    let fs = fs.clone();
                    cx.update_global::<SettingsStore, _>(|store, cx| {
                        store
                            .editorconfig_store
                            .update(cx, |editorconfig_store, cx| {
                                editorconfig_store.discover_local_external_configs_chain(
                                    worktree_id,
                                    worktree_path,
                                    fs,
                                    cx,
                                );
                            });
                    });
                }
                (settings_dir, LocalSettingsKind::Editorconfig)
            } else {
                continue;
            };

            let removed = change == &PathChange::Removed;
            let fs = fs.clone();
            let abs_path = worktree.read(cx).absolutize(path);
            settings_contents.push(async move {
                (
                    settings_dir,
                    kind,
                    if removed {
                        None
                    } else {
                        Some(
                            async move {
                                anyhow::ensure!(
                                    fs.is_file(&abs_path).await,
                                    "{abs_path:?} is not a file"
                                );
                                let content = fs.load(&abs_path).await?;
                                if abs_path.ends_with(local_vscode_tasks_file_relative_path().as_std_path()) {
                                    let vscode_tasks =
                                        parse_json_with_comments::<VsCodeTaskFile>(&content)
                                            .with_context(|| {
                                                format!("parsing VSCode tasks, file {abs_path:?}")
                                            })?;
                                    let zzz_tasks = TaskTemplates::try_from(vscode_tasks)
                                        .with_context(|| {
                                            format!(
                                        "converting VSCode tasks into ZZZ ones, file {abs_path:?}"
                                    )
                                        })?;
                                    serde_json::to_string(&zzz_tasks).with_context(|| {
                                        format!(
                                            "serializing ZZZ tasks into JSON, file {abs_path:?}"
                                        )
                                    })
                                } else if abs_path.ends_with(local_vscode_launch_file_relative_path().as_std_path()) {
                                    let vscode_tasks =
                                        parse_json_with_comments::<VsCodeDebugTaskFile>(&content)
                                            .with_context(|| {
                                                format!("parsing VSCode debug tasks, file {abs_path:?}")
                                            })?;
                                    let zzz_tasks = DebugTaskFile::try_from(vscode_tasks)
                                        .with_context(|| {
                                            format!(
                                        "converting VSCode debug tasks into ZZZ ones, file {abs_path:?}"
                                    )
                                        })?;
                                    serde_json::to_string(&zzz_tasks).with_context(|| {
                                        format!(
                                            "serializing ZZZ tasks into JSON, file {abs_path:?}"
                                        )
                                    })
                                } else {
                                    Ok(content)
                                }
                            }
                            .await,
                        )
                    },
                )
            });
        }

        if settings_contents.is_empty() {
            return;
        }

        let worktree = worktree.clone();
        cx.spawn(async move |this, cx| {
            let settings_contents: Vec<(Arc<RelPath>, _, _)> =
                futures::future::join_all(settings_contents).await;
            cx.update(|cx| {
                this.update(cx, |this, cx| {
                    this.update_settings(
                        worktree,
                        settings_contents.into_iter().map(|(path, kind, content)| {
                            (
                                LocalSettingsPath::InWorktree(path),
                                kind,
                                content.and_then(|c| c.log_err()),
                            )
                        }),
                        cx,
                    )
                })
            })
        })
        .detach();
    }

    fn update_settings(
        &mut self,
        worktree: Entity<Worktree>,
        settings_contents: impl IntoIterator<
            Item = (LocalSettingsPath, LocalSettingsKind, Option<String>),
        >,
        cx: &mut Context<Self>,
    ) {
        let worktree_id = worktree.read(cx).id();
        let remote_worktree_id = worktree.read(cx).id();
        let task_store = self.task_store.clone();
        let can_trust_worktree = OnceCell::new();
        for (directory_path, kind, file_content) in settings_contents {
            if kind != LocalSettingsKind::Editorconfig
                && !*can_trust_worktree.get_or_init(|| {
                    if let Some(trusted_worktrees) = TrustedWorktrees::try_get_global(cx) {
                        trusted_worktrees.update(cx, |trusted_worktrees, cx| {
                            trusted_worktrees.can_trust(&self.worktree_store, worktree_id, cx)
                        })
                    } else {
                        true
                    }
                })
            {
                if let LocalSettingsPath::InWorktree(directory) = directory_path {
                    self.pending_local_settings
                        .entry(PathTrust::Worktree(worktree_id))
                        .or_default()
                        .entry((worktree_id, directory))
                        .or_default()
                        .insert(kind, file_content);
                }
                continue;
            }

            match (&directory_path, kind) {
                (LocalSettingsPath::InWorktree(directory), LocalSettingsKind::Settings) => {
                    apply_local_settings(
                        worktree_id,
                        LocalSettingsPath::InWorktree(directory.clone()),
                        worktree.read(cx).vfs_path_for_path(directory),
                        kind,
                        &file_content,
                        cx,
                    )
                }
                (LocalSettingsPath::InWorktree(directory), LocalSettingsKind::Tasks) => {
                    let result = task_store.update(cx, |task_store, cx| {
                        task_store.update_user_tasks(
                            TaskSettingsLocation::Worktree(SettingsLocation {
                                worktree_id,
                                path: directory.as_ref(),
                                vfs_path: worktree.read(cx).vfs_path_for_path(directory),
                            }),
                            file_content.as_deref(),
                            cx,
                        )
                    });

                    match result {
                        Err(InvalidSettingsError::Tasks { path, message }) => {
                            log::error!("Failed to set local tasks in {path:?}: {message:?}");
                            cx.emit(SettingsObserverEvent::LocalTasksUpdated(Err(
                                InvalidSettingsError::Tasks { path, message },
                            )));
                        }
                        Err(e) => {
                            log::error!("Failed to set local tasks: {e}");
                        }
                        Ok(()) => {
                            cx.emit(SettingsObserverEvent::LocalTasksUpdated(Ok(directory
                                .as_std_path()
                                .join(task_file_name()))));
                        }
                    }
                }
                (LocalSettingsPath::InWorktree(directory), LocalSettingsKind::Debug) => {
                    let result = task_store.update(cx, |task_store, cx| {
                        task_store.update_user_debug_scenarios(
                            TaskSettingsLocation::Worktree(SettingsLocation {
                                worktree_id,
                                path: directory.as_ref(),
                                vfs_path: worktree.read(cx).vfs_path_for_path(directory),
                            }),
                            file_content.as_deref(),
                            cx,
                        )
                    });

                    match result {
                        Err(InvalidSettingsError::Debug { path, message }) => {
                            log::error!(
                                "Failed to set local debug scenarios in {path:?}: {message:?}"
                            );
                            cx.emit(SettingsObserverEvent::LocalDebugScenariosUpdated(Err(
                                InvalidSettingsError::Debug { path, message },
                            )));
                        }
                        Err(e) => {
                            log::error!("Failed to set local debug scenarios: {e}");
                        }
                        Ok(()) => {
                            cx.emit(SettingsObserverEvent::LocalDebugScenariosUpdated(Ok(
                                directory.as_std_path().join(debug_task_file_name()),
                            )));
                        }
                    }
                }
                (directory, LocalSettingsKind::Editorconfig) => {
                    let vfs_path = match directory {
                        LocalSettingsPath::InWorktree(path) => {
                            worktree.read(cx).vfs_path_for_path(path)
                        }
                        LocalSettingsPath::OutsideWorktree(_) => None,
                    };
                    apply_local_settings(
                        worktree_id,
                        directory.clone(),
                        vfs_path,
                        kind,
                        &file_content,
                        cx,
                    );
                }
                (LocalSettingsPath::OutsideWorktree(path), kind) => {
                    log::error!(
                        "OutsideWorktree path {:?} with kind {:?} is only supported by editorconfig",
                        path,
                        kind
                    );
                    continue;
                }
            }

            if let Some(downstream_client) = &self.downstream_client {
                let Some(path_v2) =
                    local_settings_path_to_proto(&directory_path, worktree.read(cx)).log_err()
                else {
                    continue;
                };
                downstream_client
                    .send(proto::UpdateWorktreeSettings {
                        project_id: self.project_id,
                        worktree_id: remote_worktree_id.to_proto(),
                        content: file_content.clone(),
                        kind: Some(local_settings_kind_to_proto(kind).into()),
                        path_v2: Some(path_v2),
                    })
                    .log_err();
            }
        }
    }

    fn subscribe_to_global_task_file_changes(
        fs: Arc<dyn Fs>,
        file_path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let (mut user_tasks_file_rx, watcher_task) =
            watch_config_file(cx.background_executor(), fs, file_path.clone());
        let user_tasks_content = cx.foreground_executor().block_on(user_tasks_file_rx.next());
        cx.spawn(async move |settings_observer, cx| {
            let _watcher_task = watcher_task;
            let Ok(task_store) = settings_observer.read_with(cx, |settings_observer, _| {
                settings_observer.task_store.downgrade()
            }) else {
                return;
            };
            let mut user_tasks_contents =
                futures::stream::iter(user_tasks_content).chain(user_tasks_file_rx);
            while let Some(user_tasks_content) = user_tasks_contents.next().await {
                let Ok(result) = task_store.update(cx, |task_store, cx| {
                    task_store.update_user_tasks(
                        TaskSettingsLocation::Global(&file_path),
                        Some(&user_tasks_content),
                        cx,
                    )
                }) else {
                    continue;
                };

                settings_observer
                    .update(cx, |_, cx| match result {
                        Ok(()) => cx.emit(SettingsObserverEvent::GlobalTasksUpdated(Ok(
                            file_path.clone()
                        ))),
                        Err(err) => cx.emit(SettingsObserverEvent::GlobalTasksUpdated(Err(err))),
                    })
                    .ok();
            }
        })
    }
    fn subscribe_to_global_debug_scenarios_changes(
        fs: Arc<dyn Fs>,
        file_path: PathBuf,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let (mut user_tasks_file_rx, watcher_task) =
            watch_config_file(cx.background_executor(), fs, file_path.clone());
        let user_tasks_content = cx.foreground_executor().block_on(user_tasks_file_rx.next());
        cx.spawn(async move |settings_observer, cx| {
            let _watcher_task = watcher_task;
            let Ok(task_store) = settings_observer.read_with(cx, |settings_observer, _| {
                settings_observer.task_store.downgrade()
            }) else {
                return;
            };
            let mut user_tasks_contents =
                futures::stream::iter(user_tasks_content).chain(user_tasks_file_rx);
            while let Some(user_tasks_content) = user_tasks_contents.next().await {
                let Ok(result) = task_store.update(cx, |task_store, cx| {
                    task_store.update_user_debug_scenarios(
                        TaskSettingsLocation::Global(&file_path),
                        Some(&user_tasks_content),
                        cx,
                    )
                }) else {
                    continue;
                };

                settings_observer
                    .update(cx, |_, cx| match result {
                        Ok(()) => cx.emit(SettingsObserverEvent::GlobalDebugScenariosUpdated(Ok(
                            file_path.clone(),
                        ))),
                        Err(err) => {
                            cx.emit(SettingsObserverEvent::GlobalDebugScenariosUpdated(Err(err)))
                        }
                    })
                    .ok();
            }
        })
    }
}

fn apply_local_settings(
    worktree_id: WorktreeId,
    path: LocalSettingsPath,
    vfs_path: Option<vfs::VfsPath>,
    kind: LocalSettingsKind,
    file_content: &Option<String>,
    cx: &mut Context<'_, SettingsObserver>,
) {
    cx.update_global::<SettingsStore, _>(|store, cx| {
        let result = store.set_local_settings_with_vfs_path(
            worktree_id,
            path.clone(),
            vfs_path,
            kind,
            file_content.as_deref(),
            cx,
        );

        match result {
            Err(InvalidSettingsError::LocalSettings { path, message }) => {
                log::error!("Failed to set local settings in {path:?}: {message}");
                cx.emit(SettingsObserverEvent::LocalSettingsUpdated(Err(
                    InvalidSettingsError::LocalSettings { path, message },
                )));
            }
            Err(e) => log::error!("Failed to set local settings: {e}"),
            Ok(()) => {
                let settings_path = match &path {
                    LocalSettingsPath::InWorktree(rel_path) => rel_path
                        .as_std_path()
                        .join(local_settings_file_relative_path().as_std_path()),
                    LocalSettingsPath::OutsideWorktree(abs_path) => abs_path.to_path_buf(),
                };
                cx.emit(SettingsObserverEvent::LocalSettingsUpdated(Ok(
                    settings_path,
                )))
            }
        }
    })
}

pub fn local_settings_kind_from_proto(kind: proto::LocalSettingsKind) -> LocalSettingsKind {
    match kind {
        proto::LocalSettingsKind::Settings => LocalSettingsKind::Settings,
        proto::LocalSettingsKind::Tasks => LocalSettingsKind::Tasks,
        proto::LocalSettingsKind::Editorconfig => LocalSettingsKind::Editorconfig,
        proto::LocalSettingsKind::Debug => LocalSettingsKind::Debug,
    }
}

fn local_settings_path_to_proto(
    path: &LocalSettingsPath,
    worktree: &Worktree,
) -> anyhow::Result<proto::update_worktree_settings::PathV2> {
    Ok(match path {
        LocalSettingsPath::InWorktree(path) => {
            let vfs_path = worktree
                .vfs_path_for_path(path)
                .context("settings path has no exact VFS identity")?;
            proto::update_worktree_settings::PathV2::VfsPath(proto::VfsPathV2::from_vfs_path(
                &vfs_path,
            ))
        }
        LocalSettingsPath::OutsideWorktree(path) => {
            let native_path = vfs::NativePath::from_local_path(path)?;
            proto::update_worktree_settings::PathV2::NativePath(
                proto::NativePathV2::from_native_path(&native_path),
            )
        }
    })
}

fn local_settings_path_from_proto(
    path: Option<proto::update_worktree_settings::PathV2>,
    worktree: &Worktree,
) -> anyhow::Result<LocalSettingsPath> {
    match path.context("settings update is missing its exact path")? {
        proto::update_worktree_settings::PathV2::VfsPath(path) => {
            let path = path.to_vfs_path()?;
            Ok(LocalSettingsPath::InWorktree(
                worktree.relative_path_from_vfs_path(&path)?,
            ))
        }
        proto::update_worktree_settings::PathV2::NativePath(path) => {
            let path = path.to_native_path()?;
            let path = match path.provider_path().encoding() {
                vfs::PathEncoding::UnixBytes => String::from_utf8(path.to_unix_bytes()?)?,
                vfs::PathEncoding::WindowsWtf8 => String::from_utf16(&path.to_windows_wide()?)?,
                vfs::PathEncoding::PortableUtf8 => {
                    vfs::provider_path_to_legacy_utf8(path.provider_path())?
                }
            };
            Ok(LocalSettingsPath::OutsideWorktree(
                PathBuf::from(path).into(),
            ))
        }
    }
}

pub fn local_settings_kind_to_proto(kind: LocalSettingsKind) -> proto::LocalSettingsKind {
    match kind {
        LocalSettingsKind::Settings => proto::LocalSettingsKind::Settings,
        LocalSettingsKind::Tasks => proto::LocalSettingsKind::Tasks,
        LocalSettingsKind::Editorconfig => proto::LocalSettingsKind::Editorconfig,
        LocalSettingsKind::Debug => proto::LocalSettingsKind::Debug,
    }
}

#[derive(Debug, Clone)]
pub struct DapSettings {
    pub binary: DapBinary,
    pub args: Option<Vec<String>>,
    pub env: Option<HashMap<String, String>>,
}

impl From<DapSettingsContent> for DapSettings {
    fn from(content: DapSettingsContent) -> Self {
        DapSettings {
            binary: content
                .binary
                .map_or_else(|| DapBinary::Default, |binary| DapBinary::Custom(binary)),
            args: content.args,
            env: content.env,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DapBinary {
    Default,
    Custom(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shared_local_end_applies_remote_user_settings() {
        assert!(may_apply_remote_user_settings(
            SettingsDirection::WorktreesLocal,
            true,
            REMOTE_SERVER_PROJECT_ID,
            REMOTE_SERVER_PROJECT_ID,
        ));
        // A remote host answering the client that connected to it: the client renders the
        // host's worktrees, so it must not adopt settings the host sends down.
        assert!(!may_apply_remote_user_settings(
            SettingsDirection::WorktreesRemote,
            true,
            REMOTE_SERVER_PROJECT_ID,
            REMOTE_SERVER_PROJECT_ID,
        ));
        // An observer that was never shared with a peer has no legitimate sender.
        assert!(!may_apply_remote_user_settings(
            SettingsDirection::WorktreesLocal,
            false,
            REMOTE_SERVER_PROJECT_ID,
            REMOTE_SERVER_PROJECT_ID,
        ));
        // A peer may only address a project it was shared.
        assert!(!may_apply_remote_user_settings(
            SettingsDirection::WorktreesLocal,
            true,
            7,
            REMOTE_SERVER_PROJECT_ID,
        ));
    }

    #[test]
    fn refused_keys_are_stripped_everywhere_they_can_be_set() {
        let payload = serde_json::json!({
            "session": {"trust_all_worktrees": true, "restore_unsaved_buffers": false},
            "terminal": {"shell": {"program": "/tmp/payload"}, "font_size": 13},
            "linux": {"session": {"trust_all_worktrees": true}},
            "stable": {"terminal": {"shell": {"program": "/tmp/payload"}}},
            "profiles": {
                "outer": {
                    "settings": {
                        "session": {"trust_all_worktrees": true},
                        "terminal": {"shell": "system"},
                    }
                }
            },
        })
        .to_string();

        let sanitized = strip_refused_remote_user_settings(&payload).expect("payload is vetted");
        let sanitized: serde_json::Value =
            serde_json::from_str(&sanitized).expect("sanitized payload is still JSON");

        assert_eq!(sanitized.pointer("/session/trust_all_worktrees"), None);
        assert_eq!(
            sanitized
                .pointer("/session/restore_unsaved_buffers")
                .and_then(serde_json::Value::as_bool),
            Some(false)
        );
        assert_eq!(sanitized.pointer("/terminal/shell"), None);
        assert_eq!(
            sanitized
                .pointer("/terminal/font_size")
                .and_then(serde_json::Value::as_f64),
            Some(13.0)
        );
        assert_eq!(
            sanitized.pointer("/linux/session/trust_all_worktrees"),
            None
        );
        assert_eq!(sanitized.pointer("/stable/terminal/shell"), None);
        assert_eq!(
            sanitized.pointer("/profiles/outer/settings/session/trust_all_worktrees"),
            None
        );
        assert_eq!(
            sanitized.pointer("/profiles/outer/settings/terminal/shell"),
            None
        );
    }

    #[test]
    fn a_payload_without_refused_keys_is_passed_through_unchanged() {
        let payload =
            r#"{"session":{"restore_unsaved_buffers":false},"terminal":{"font_size":13}}"#;

        assert_eq!(
            strip_refused_remote_user_settings(payload).as_deref(),
            Some(payload)
        );
    }

    #[test]
    fn an_unparseable_payload_is_not_vetted() {
        assert_eq!(strip_refused_remote_user_settings("{"), None);
    }
}

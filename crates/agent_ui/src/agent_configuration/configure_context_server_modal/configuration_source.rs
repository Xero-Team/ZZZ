//! The configuration a context server editor was opened with.
//!
//! Turning a [`ConfigurationTarget`] into the JSONC text the settings file
//! holds, and reading that text back, is a separate job from the modal's state
//! machine; `check file-size` caps each file on its own.

use super::*;

fn template_text(cx: Option<&App>, key: &'static str, fallback: &'static str) -> String {
    cx.map_or_else(
        || fallback.to_owned(),
        |cx| tr(cx, key, fallback).to_string(),
    )
}

pub(super) enum ConfigurationTarget {
    New {
        server_type: ContextServerType,
    },
    Existing {
        id: ContextServerId,
        command: ContextServerCommand,
    },
    ExistingHttp {
        id: ContextServerId,
        url: String,
        headers: HashMap<String, String>,
        timeout: Option<u64>,
        oauth: Option<OAuthClientSettings>,
    },

    Extension {
        id: ContextServerId,
        repository_url: Option<SharedString>,
        installation: Option<extension::ContextServerConfiguration>,
    },
}

pub(super) enum ConfigurationSource {
    New {
        editor: Entity<Editor>,
        server_type: ContextServerType,
    },
    Existing {
        editor: Entity<Editor>,
        server_type: ContextServerType,
    },
    Extension {
        id: ContextServerId,
        editor: Option<Entity<Editor>>,
        repository_url: Option<SharedString>,
        installation_instructions: Option<Entity<markdown::Markdown>>,
        settings_validator: Option<jsonschema::Validator>,
    },
}

impl ConfigurationSource {
    pub(super) fn has_configuration_options(&self) -> bool {
        !matches!(self, ConfigurationSource::Extension { editor: None, .. })
    }

    pub(super) fn is_new(&self) -> bool {
        matches!(self, ConfigurationSource::New { .. })
    }

    pub(super) fn from_target(
        target: ConfigurationTarget,
        language_registry: Arc<LanguageRegistry>,
        jsonc_language: Option<Arc<Language>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Self> {
        fn create_editor(
            json: String,
            jsonc_language: Option<Arc<Language>>,
            window: &mut Window,
            cx: &mut App,
        ) -> Entity<Editor> {
            cx.new(|cx| {
                let mut editor = Editor::auto_height(4, 16, window, cx);
                editor.set_text(json, window, cx);
                editor.set_show_gutter(false, cx);
                editor.set_soft_wrap_mode(language::language_settings::SoftWrap::None, cx);
                if let Some(buffer) = editor.buffer().read(cx).as_singleton() {
                    buffer.update(cx, |buffer, cx| buffer.set_language(jsonc_language, cx))
                }
                editor
            })
        }

        let source = match target {
            ConfigurationTarget::New { server_type } => ConfigurationSource::New {
                editor: create_editor(
                    match server_type {
                        ContextServerType::Remote => context_server_http_input(None, Some(cx))?,
                        ContextServerType::Local => context_server_input(None, Some(cx))?,
                    },
                    jsonc_language,
                    window,
                    cx,
                ),
                server_type,
            },
            ConfigurationTarget::Existing { id, command } => ConfigurationSource::Existing {
                editor: create_editor(
                    context_server_input(Some((id, command)), Some(cx))?,
                    jsonc_language,
                    window,
                    cx,
                ),
                server_type: ContextServerType::Local,
            },
            ConfigurationTarget::ExistingHttp {
                id,
                url,
                headers: auth,
                timeout,
                oauth,
            } => ConfigurationSource::Existing {
                editor: create_editor(
                    context_server_http_input(Some((id, url, auth, timeout, oauth)), Some(cx))?,
                    jsonc_language,
                    window,
                    cx,
                ),
                server_type: ContextServerType::Remote,
            },

            ConfigurationTarget::Extension {
                id,
                repository_url,
                installation,
            } => {
                let settings_validator = installation.as_ref().and_then(|installation| {
                    jsonschema::validator_for(&installation.settings_schema)
                        .context("Failed to load JSON schema for context server settings")
                        .log_err()
                });
                let installation_instructions = installation.as_ref().map(|installation| {
                    cx.new(|cx| {
                        Markdown::new(
                            installation.installation_instructions.clone().into(),
                            Some(language_registry.clone()),
                            None,
                            cx,
                        )
                    })
                });
                ConfigurationSource::Extension {
                    id,
                    repository_url,
                    installation_instructions,
                    settings_validator,
                    editor: installation.map(|installation| {
                        create_editor(installation.default_settings, jsonc_language, window, cx)
                    }),
                }
            }
        };
        Ok(source)
    }

    pub(super) fn output(&self, cx: &mut App) -> Result<(ContextServerId, ContextServerSettings)> {
        match self {
            ConfigurationSource::New {
                editor,
                server_type,
            }
            | ConfigurationSource::Existing {
                editor,
                server_type,
            } => match *server_type {
                ContextServerType::Remote => parse_http_input_for_ui(&editor.read(cx).text(cx), cx)
                    .map(|(id, url, auth, timeout, oauth)| {
                        (
                            id,
                            ContextServerSettings::Http {
                                enabled: true,
                                url,
                                headers: auth,
                                timeout,
                                oauth,
                            },
                        )
                    }),
                ContextServerType::Local => {
                    parse_input_for_ui(&editor.read(cx).text(cx), cx).map(|(id, command)| {
                        (
                            id,
                            ContextServerSettings::Stdio {
                                enabled: true,
                                remote: false,
                                command,
                            },
                        )
                    })
                }
            },
            ConfigurationSource::Extension {
                id,
                editor,
                settings_validator,
                ..
            } => {
                let text = editor
                    .as_ref()
                    .context(tr(
                        cx,
                        "agent_ui.context_server.no_output_available",
                        "No output available",
                    ))?
                    .read(cx)
                    .text(cx);
                let settings = serde_json_lenient::from_str::<serde_json::Value>(&text)?;
                if let Some(settings_validator) = settings_validator
                    && let Err(error) = settings_validator.validate(&settings)
                {
                    return Err(anyhow::anyhow!(error.to_string()));
                }
                Ok((
                    id.clone(),
                    ContextServerSettings::Extension {
                        enabled: true,
                        remote: false,
                        settings,
                    },
                ))
            }
        }
    }
}

pub(super) fn context_server_input(
    existing: Option<(ContextServerId, ContextServerCommand)>,
    cx: Option<&App>,
) -> Result<String> {
    let (name, command, args, env, timeout) = match existing {
        Some((id, cmd)) => {
            let name = serde_json::to_string(id.0.as_ref())
                .context("failed to serialize context server name")?;
            let args = serde_json::to_string(&cmd.args)
                .context("failed to serialize context server arguments")?;
            let env = serde_json::to_string(&cmd.env.unwrap_or_default())
                .context("failed to serialize context server environment")?;
            let command = serde_json::to_string(&cmd.path)
                .context("failed to serialize context server command")?;
            (name, command, args, env, cmd.timeout)
        }
        None => (
            serde_json::to_string("some-mcp-server")?,
            String::new(),
            "[]".to_owned(),
            "{}".to_owned(),
            None,
        ),
    };
    let timeout = timeout.map_or_else(String::new, |timeout| {
        format!(",\n    \"timeout\": {timeout}")
    });

    Ok(format!(
        r#"{{
  /// {}
  ///
  /// {}
  {name}: {{
    /// {}
    "command": {command},
    /// {}
    "args": {args},
    /// {}
    "env": {env}{timeout}
  }}
}}"#,
        template_text(
            cx,
            "agent_ui.context_server.template_local_configure_stdin_stdout",
            "Configure an MCP server that runs locally via stdin/stdout",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_local_server_name",
            "The name of your MCP server",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_local_command",
            "The command which runs the MCP server",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_local_args",
            "The arguments to pass to the MCP server",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_local_env",
            "The environment variables to set",
        )
    ))
}

pub(super) fn context_server_http_input(
    existing: Option<(
        ContextServerId,
        String,
        HashMap<String, String>,
        Option<u64>,
        Option<OAuthClientSettings>,
    )>,
    cx: Option<&App>,
) -> Result<String> {
    let (name, url, headers, timeout, oauth) = match existing {
        Some((id, url, headers, timeout, oauth)) => {
            let name = serde_json::to_string(id.0.as_ref())
                .context("failed to serialize context server name")?;
            let url =
                serde_json::to_string(&url).context("failed to serialize context server URL")?;
            let headers = if headers.is_empty() {
                r#"// "Authorization": "Bearer <token>"#.to_owned()
            } else {
                let json = serde_json::to_string_pretty(&headers)
                    .context("failed to serialize context server headers")?;
                let mut lines = json.split('\n').collect::<Vec<_>>();
                if lines.len() > 1 {
                    lines.remove(0);
                    lines.pop();
                }
                lines
                    .into_iter()
                    .map(|line| format!("  {}", line))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            (name, url, headers, timeout, oauth)
        }
        None => (
            serde_json::to_string("some-remote-server")?,
            serde_json::to_string("https://example.com/mcp")?,
            r#"// "Authorization": "Bearer <token>"#.to_owned(),
            None,
            None,
        ),
    };
    let timeout = timeout.map_or_else(String::new, |timeout| {
        format!("\n    \"timeout\": {timeout},")
    });

    let oauth = match oauth {
        None => {
            format!(
                r#"
    /// {}
    // "oauth": {{
    //   "client_id": "your-client-id",
    // }},"#,
                template_text(
                    cx,
                    "agent_ui.context_server.template_remote_oauth_comment",
                    "Uncomment to use a pre-registered OAuth client. You can include the client secret here as well, otherwise it will be prompted interactively and saved in the system keychain.",
                ),
            )
        }
        Some(oauth) => {
            let mut lines = vec![
                String::from("\n    \"oauth\": {"),
                format!(
                    "      \"client_id\": {},",
                    serde_json::to_string(&oauth.client_id)
                        .context("failed to serialize OAuth client ID")?
                ),
            ];
            if let Some(client_secret) = oauth.client_secret {
                lines.push(format!(
                    "      \"client_secret\": {}",
                    serde_json::to_string(&client_secret)
                        .context("failed to serialize OAuth client secret")?
                ));
            } else {
                lines.push(format!(
                    "      /// {}\n      // \"client_secret\": \"your-client-secret\"",
                    template_text(
                        cx,
                        "agent_ui.context_server.template_remote_optional_client_secret",
                        "Optional client secret for confidential clients",
                    ),
                ));
            }
            lines.push(String::from("    },"));

            lines.join("\n")
        }
    };

    Ok(format!(
        r#"{{
  /// {}
  ///
  /// {}
  {name}: {{
    /// {}
    "url": {url},{timeout}{oauth}
    "headers": {{
     /// {}
     {headers}
    }}
  }}
}}"#,
        template_text(
            cx,
            "agent_ui.context_server.template_remote_configure_http",
            "Configure an MCP server that you connect to over HTTP",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_remote_server_name",
            "The name of your remote MCP server",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_remote_url",
            "The URL of the remote MCP server",
        ),
        template_text(
            cx,
            "agent_ui.context_server.template_remote_headers",
            "Any headers to send along",
        )
    ))
}

pub(super) fn parse_http_input(
    text: &str,
) -> Result<(
    ContextServerId,
    String,
    HashMap<String, String>,
    Option<u64>,
    Option<OAuthClientSettings>,
)> {
    #[derive(Deserialize)]
    struct Temp {
        url: String,
        #[serde(default)]
        headers: HashMap<String, String>,
        #[serde(default)]
        timeout: Option<u64>,
        #[serde(default)]
        oauth: Option<OAuthClientSettings>,
    }
    let value: HashMap<String, Temp> = serde_json_lenient::from_str(text)?;
    if value.len() != 1 {
        anyhow::bail!("Expected exactly one context server configuration");
    }

    let Some((key, value)) = value.into_iter().next() else {
        anyhow::bail!("Expected exactly one context server configuration");
    };

    Ok((
        ContextServerId(key.into()),
        value.url,
        value.headers,
        value.timeout,
        value.oauth,
    ))
}

fn parse_http_input_for_ui(
    text: &str,
    cx: &App,
) -> Result<(
    ContextServerId,
    String,
    HashMap<String, String>,
    Option<u64>,
    Option<OAuthClientSettings>,
)> {
    parse_http_input(text).map_err(|error| {
        if error
            .to_string()
            .contains("Expected exactly one context server configuration")
        {
            anyhow::anyhow!(tr(
                cx,
                "agent_ui.context_server.expected_exactly_one_context_server_configuration",
                "Expected exactly one context server configuration",
            ))
        } else {
            error
        }
    })
}

pub(super) fn resolve_context_server_extension(
    id: ContextServerId,
    worktree_store: Entity<WorktreeStore>,
    cx: &mut App,
) -> Task<Option<ConfigurationTarget>> {
    let registry = ContextServerDescriptorRegistry::default_global(cx).read(cx);

    let Some(descriptor) = registry.context_server_descriptor(&id.0) else {
        return Task::ready(None);
    };

    let extension = crate::agent_configuration::resolve_extension_for_context_server(&id, cx);
    let failed_to_resolve_configuration = tr(
        cx,
        "agent_ui.context_server.failed_to_resolve_configuration",
        "Failed to resolve context server configuration",
    );
    cx.spawn(async move |cx| {
        let installation = descriptor
            .configuration(worktree_store, cx)
            .await
            .context(failed_to_resolve_configuration)
            .log_err()
            .flatten();

        Some(ConfigurationTarget::Extension {
            id,
            repository_url: extension
                .and_then(|(_, manifest)| manifest.repository.clone().map(SharedString::from)),
            installation,
        })
    })
}

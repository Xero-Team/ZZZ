//! Registry distribution model.
//!
//! The public [`RegistryAgent`] values the registry page renders, plus the wire
//! shapes they parse from. A distribution ZZZ cannot run is kept rather than
//! dropped so the page can say why an entry is unavailable.

use collections::HashMap;
use gpui::SharedString;
use serde::Deserialize;

use crate::AgentId;

#[derive(Clone, Debug)]
pub struct RegistryAgentMetadata {
    pub id: AgentId,
    pub name: SharedString,
    pub description: SharedString,
    pub version: SharedString,
    pub repository: Option<SharedString>,
    pub website: Option<SharedString>,
    pub license_url: Option<SharedString>,
    pub icon_path: Option<SharedString>,
}

#[derive(Clone, Debug)]
pub struct RegistryBinaryAgent {
    pub metadata: RegistryAgentMetadata,
    pub targets: HashMap<String, RegistryTargetConfig>,
    pub supports_current_platform: bool,
}

#[derive(Clone, Debug)]
pub struct RegistryNpxAgent {
    pub metadata: RegistryAgentMetadata,
    pub package: SharedString,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
}

/// An agent the registry distributes through `uvx`.
///
/// ZZZ does not run uvx-packaged agents yet, so these entries stay visible in
/// the registry page with [`RegistryAvailability::UnsupportedDistribution`]
/// instead of being dropped while parsing.
#[derive(Clone, Debug)]
pub struct RegistryUvxAgent {
    pub metadata: RegistryAgentMetadata,
    pub package: SharedString,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
}

/// An agent whose only distribution kind ZZZ does not recognize.
///
/// The registry gains distribution kinds over time, so an unknown one is data
/// to display, not a parse failure that hides the entry.
#[derive(Clone, Debug)]
pub struct RegistryUnsupportedAgent {
    pub metadata: RegistryAgentMetadata,
    pub kind: SharedString,
}

#[derive(Clone, Debug)]
pub enum RegistryAgent {
    Binary(RegistryBinaryAgent),
    Npx(RegistryNpxAgent),
    Uvx(RegistryUvxAgent),
    Unsupported(RegistryUnsupportedAgent),
}

/// Why a registry entry can or cannot be installed on this host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryAvailability {
    /// The entry can be installed and launched here.
    Runnable,
    /// The entry only ships binaries for other platforms.
    UnsupportedPlatform { supported: Vec<SharedString> },
    /// The entry's only distribution kind is one ZZZ cannot run.
    UnsupportedDistribution { kind: SharedString },
}

impl RegistryAgent {
    pub fn metadata(&self) -> &RegistryAgentMetadata {
        match self {
            RegistryAgent::Binary(agent) => &agent.metadata,
            RegistryAgent::Npx(agent) => &agent.metadata,
            RegistryAgent::Uvx(agent) => &agent.metadata,
            RegistryAgent::Unsupported(agent) => &agent.metadata,
        }
    }

    pub fn id(&self) -> &AgentId {
        &self.metadata().id
    }

    pub fn name(&self) -> &SharedString {
        &self.metadata().name
    }

    pub fn description(&self) -> &SharedString {
        &self.metadata().description
    }

    pub fn version(&self) -> &SharedString {
        &self.metadata().version
    }

    pub fn repository(&self) -> Option<&SharedString> {
        self.metadata().repository.as_ref()
    }

    pub fn website(&self) -> Option<&SharedString> {
        self.metadata().website.as_ref()
    }

    pub fn license_url(&self) -> Option<&SharedString> {
        self.metadata().license_url.as_ref()
    }

    pub fn icon_path(&self) -> Option<&SharedString> {
        self.metadata().icon_path.as_ref()
    }

    pub fn supports_current_platform(&self) -> bool {
        match self {
            RegistryAgent::Binary(agent) => agent.supports_current_platform,
            RegistryAgent::Npx(_) | RegistryAgent::Uvx(_) | RegistryAgent::Unsupported(_) => true,
        }
    }

    /// Whether this host can install and launch the entry, and if not, why.
    pub fn availability(&self) -> RegistryAvailability {
        match self {
            RegistryAgent::Binary(agent) if !agent.supports_current_platform => {
                let mut supported = agent
                    .targets
                    .keys()
                    .cloned()
                    .map(SharedString::from)
                    .collect::<Vec<_>>();
                supported.sort();
                RegistryAvailability::UnsupportedPlatform { supported }
            }
            RegistryAgent::Uvx(_) => RegistryAvailability::UnsupportedDistribution {
                kind: SharedString::from("uvx"),
            },
            RegistryAgent::Unsupported(agent) => RegistryAvailability::UnsupportedDistribution {
                kind: agent.kind.clone(),
            },
            RegistryAgent::Binary(_) | RegistryAgent::Npx(_) => RegistryAvailability::Runnable,
        }
    }

    pub fn is_runnable(&self) -> bool {
        self.availability() == RegistryAvailability::Runnable
    }
}

#[derive(Clone, Debug)]
pub struct RegistryTargetConfig {
    pub archive: String,
    pub cmd: String,
    pub args: Vec<String>,
    pub sha256: Option<String>,
    pub env: HashMap<String, String>,
}

/// Chooses which distribution of a registry entry to expose.
///
/// A binary that runs on this host wins, then npx, then uvx. When nothing is
/// runnable the most informative reason is kept: an unsupported-platform binary
/// names the platforms the entry ships for, while a uvx-only or unknown entry
/// names the distribution kind that is unsupported.
pub(crate) fn registry_agent_for_distribution(
    metadata: RegistryAgentMetadata,
    distribution: &RegistryDistribution,
    current_platform_keys: &[&str],
) -> Option<RegistryAgent> {
    let binary_agent = distribution
        .binary
        .as_ref()
        .filter(|binary| !binary.is_empty())
        .map(|binary| {
            let mut targets = HashMap::default();
            for (platform, target) in binary {
                targets.insert(
                    platform.clone(),
                    RegistryTargetConfig {
                        archive: target.archive.clone(),
                        cmd: target.cmd.clone(),
                        args: target.args.clone(),
                        sha256: target.sha256.clone(),
                        env: target.env.clone(),
                    },
                );
            }

            let supports_current_platform = current_platform_keys
                .iter()
                .any(|platform_key| targets.contains_key(*platform_key));

            RegistryBinaryAgent {
                metadata: metadata.clone(),
                targets,
                supports_current_platform,
            }
        });

    let npx_agent = distribution.npx.as_ref().map(|npx| RegistryNpxAgent {
        metadata: metadata.clone(),
        package: npx.package.clone().into(),
        args: npx.args.clone(),
        env: npx.env.clone(),
    });

    let uvx_agent = distribution.uvx.as_ref().map(|uvx| RegistryUvxAgent {
        metadata: metadata.clone(),
        package: uvx.package.clone().into(),
        args: uvx.args.clone(),
        env: uvx.env.clone(),
    });

    if let Some(binary_agent) = binary_agent {
        if binary_agent.supports_current_platform {
            return Some(RegistryAgent::Binary(binary_agent));
        }
        if let Some(npx_agent) = npx_agent {
            return Some(RegistryAgent::Npx(npx_agent));
        }
        return Some(RegistryAgent::Binary(binary_agent));
    }

    if let Some(npx_agent) = npx_agent {
        return Some(RegistryAgent::Npx(npx_agent));
    }

    if let Some(uvx_agent) = uvx_agent {
        return Some(RegistryAgent::Uvx(uvx_agent));
    }

    if let Some(kind) = distribution.unknown_kinds().first() {
        Some(RegistryAgent::Unsupported(RegistryUnsupportedAgent {
            metadata,
            kind: SharedString::from(kind.clone()),
        }))
    } else {
        log::warn!(
            "ACP registry entry '{}' has no distribution this build can read; skipping",
            metadata.id.as_ref()
        );
        None
    }
}

#[derive(Deserialize)]
pub(crate) struct RegistryDistribution {
    #[serde(default)]
    binary: Option<HashMap<String, RegistryBinaryTarget>>,
    #[serde(default)]
    npx: Option<RegistryNpxDistribution>,
    #[serde(default)]
    uvx: Option<RegistryUvxDistribution>,
    /// Distribution kinds this build does not know about.
    ///
    /// The registry adds kinds over time; keeping them means a new one shows up
    /// in the registry page as unsupported instead of vanishing silently.
    #[serde(flatten)]
    unknown: HashMap<String, serde_json::Value>,
}

impl RegistryDistribution {
    fn unknown_kinds(&self) -> Vec<String> {
        let mut kinds = self
            .unknown
            .keys()
            .filter(|kind| !self.unknown.get(*kind).is_some_and(|value| value.is_null()))
            .cloned()
            .collect::<Vec<_>>();
        kinds.sort();
        kinds
    }
}

#[derive(Deserialize)]
struct RegistryBinaryTarget {
    archive: String,
    cmd: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    env: HashMap<String, String>,
}

#[derive(Deserialize)]
struct RegistryNpxDistribution {
    package: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: HashMap<String, String>,
}

#[derive(Deserialize)]
struct RegistryUvxDistribution {
    package: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    env: HashMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap as StdHashMap;

    fn metadata() -> RegistryAgentMetadata {
        RegistryAgentMetadata {
            id: AgentId::new("test-agent"),
            name: "Test Agent".into(),
            description: "A test agent".into(),
            version: "1.0.0".into(),
            repository: None,
            website: None,
            license_url: None,
            icon_path: None,
        }
    }

    fn distribution(json: serde_json::Value) -> RegistryDistribution {
        serde_json::from_value(json).expect("distribution should parse")
    }

    #[test]
    fn binary_for_current_platform_is_preferred() {
        let distribution = distribution(serde_json::json!({
            "binary": {
                "linux-x86_64": {
                    "archive": "https://example.com/a.tar.gz",
                    "cmd": "./agent",
                    "sha256": "abc123"
                }
            },
            "npx": { "package": "@example/agent" }
        }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("entry should parse");
        assert_eq!(agent.availability(), RegistryAvailability::Runnable);
        let RegistryAgent::Binary(binary) = agent else {
            panic!("expected a binary agent, got {agent:?}");
        };
        assert!(binary.supports_current_platform);
        assert_eq!(
            binary.targets["linux-x86_64"].sha256.as_deref(),
            Some("abc123"),
            "the registry digest must survive parsing"
        );
    }

    #[test]
    fn binary_without_a_current_platform_target_falls_back_to_npx() {
        let distribution = distribution(serde_json::json!({
            "binary": {
                "darwin-aarch64": { "archive": "https://example.com/a.tar.gz", "cmd": "./agent" }
            },
            "npx": { "package": "@example/agent" }
        }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("entry should parse");
        let RegistryAgent::Npx(npx) = agent else {
            panic!("expected an npx agent, got {agent:?}");
        };
        assert_eq!(npx.package.as_ref(), "@example/agent");
    }

    #[test]
    fn binary_without_a_runnable_alternative_reports_the_platforms() {
        let distribution = distribution(serde_json::json!({
            "binary": {
                "windows-x86_64": { "archive": "https://example.com/a.zip", "cmd": "./agent.exe" },
                "darwin-aarch64": { "archive": "https://example.com/a.tar.gz", "cmd": "./agent" }
            }
        }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("entry should parse");
        let RegistryAvailability::UnsupportedPlatform { supported } = agent.availability() else {
            panic!(
                "expected an unsupported platform, got {:?}",
                agent.availability()
            );
        };
        assert_eq!(supported, vec!["darwin-aarch64", "windows-x86_64"]);
    }

    #[test]
    fn uvx_only_entries_stay_visible_as_unsupported() {
        let distribution =
            distribution(serde_json::json!({ "uvx": { "package": "fast-agent-mcp" } }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("uvx entries must not be silently dropped");
        assert!(matches!(agent, RegistryAgent::Uvx(_)));
        assert_eq!(
            agent.availability(),
            RegistryAvailability::UnsupportedDistribution {
                kind: SharedString::from("uvx")
            }
        );
    }

    #[test]
    fn unknown_distribution_kinds_are_reported() {
        let distribution = distribution(serde_json::json!({ "flatpak": { "app_id": "x.y.Z" } }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("unknown kinds must not be dropped");
        assert_eq!(
            agent.availability(),
            RegistryAvailability::UnsupportedDistribution {
                kind: SharedString::from("flatpak")
            }
        );
    }

    #[test]
    fn a_distribution_kind_with_no_payload_is_not_reported_as_supported() {
        let distribution = distribution(serde_json::json!({ "uvx": null }));

        assert!(
            registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"]).is_none(),
            "an entry with no readable distribution should be skipped"
        );
    }

    #[test]
    fn npx_env_and_args_survive_parsing() {
        let distribution = distribution(serde_json::json!({
            "npx": {
                "package": "@example/agent",
                "args": ["--flag"],
                "env": { "KEY": "value" }
            }
        }));

        let agent = registry_agent_for_distribution(metadata(), &distribution, &["linux-x86_64"])
            .expect("entry should parse");
        let RegistryAgent::Npx(npx) = agent else {
            panic!("expected an npx agent, got {agent:?}");
        };
        assert_eq!(npx.args, vec!["--flag"]);
        let env: StdHashMap<_, _> = npx
            .env
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        assert_eq!(env["KEY"], "value");
    }
}

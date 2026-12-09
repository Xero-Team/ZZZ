//! Where a provider's credential lives, and how it becomes a request header.
//!
//! The only persisted copy of a secret is the credentials provider entry this
//! module writes; nothing here touches settings, and the modal above reads a
//! credential back only to keep it unchanged.

use agent_client_protocol::v1::schema as acp;
use credentials_provider::CredentialsProvider;
use gpui::AsyncApp;
use project::AgentId;

#[cfg(test)]
#[path = "credentials_tests.rs"]
mod tests;

/// The header a provider is given when the user does not name one.
///
/// The protocols this modal offers authenticate with a bearer-style header, so a
/// blank name means `authorization`; a provider that wants something else gets
/// it from the name field.
pub(super) const DEFAULT_HEADER_NAME: &str = "authorization";

/// The credentials entry a provider's secret lives under.
pub(super) fn credential_url(agent_id: &AgentId, provider_id: &acp::ProviderId) -> String {
    format!("zzz-agent-provider://{}/{}", agent_id.as_ref(), provider_id)
}

pub(super) async fn read_credential(
    url: &str,
    credentials: &dyn CredentialsProvider,
    cx: &AsyncApp,
) -> Option<(String, Vec<u8>)> {
    match credentials.read_credentials(url, cx).await {
        Ok(credential) => credential,
        Err(error) => {
            log::error!("failed to read a provider credential: {error:#}");
            None
        }
    }
}

pub(super) async fn write_credential(
    url: &str,
    header_name: &str,
    secret: &str,
    credentials: &dyn CredentialsProvider,
    cx: &AsyncApp,
) -> anyhow::Result<()> {
    credentials
        .write_credentials(url, header_name, secret.as_bytes(), cx)
        .await
}

pub(super) async fn delete_credential(
    url: &str,
    credentials: &dyn CredentialsProvider,
    cx: &AsyncApp,
) -> anyhow::Result<()> {
    credentials.delete_credentials(url, cx).await
}

/// The header a request should carry, given what the user typed and what is
/// stored.
///
/// A typed secret always wins; an empty one means "keep the stored secret", so
/// editing only the base URL cannot silently drop the credential. A typed name
/// renames the stored credential instead of adding a second one.
pub(super) fn resolved_header(
    typed_name: &str,
    typed_secret: &str,
    stored: Option<(String, Vec<u8>)>,
) -> Option<(String, String)> {
    let typed_name = typed_name.trim();
    let typed_secret = typed_secret.trim();

    if !typed_secret.is_empty() {
        let name = if typed_name.is_empty() {
            DEFAULT_HEADER_NAME
        } else {
            typed_name
        };
        return Some((name.to_owned(), typed_secret.to_owned()));
    }

    let (stored_name, stored_secret) = stored?;
    let secret = String::from_utf8(stored_secret).ok()?;
    let secret = secret.trim();
    if secret.is_empty() {
        return None;
    }
    let name = if typed_name.is_empty() {
        stored_name
    } else {
        typed_name.to_owned()
    };
    Some((name, secret.to_owned()))
}

/// Whether the credentials provider already holds exactly this header.
pub(super) fn credential_is_stored(
    header: &Option<(String, String)>,
    stored: Option<&(String, Vec<u8>)>,
) -> bool {
    match (header, stored) {
        (Some((name, secret)), Some((stored_name, stored_secret))) => {
            let same_name = name == stored_name;
            let same_secret = secret.as_bytes() == stored_secret.as_slice();
            same_name && same_secret
        }
        (None, None) => true,
        _ => false,
    }
}

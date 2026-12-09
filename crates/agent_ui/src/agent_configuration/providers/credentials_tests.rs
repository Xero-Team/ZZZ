use super::*;

fn stored(name: &str, secret: &str) -> Option<(String, Vec<u8>)> {
    Some((name.to_owned(), secret.as_bytes().to_vec()))
}

#[test]
fn a_credential_is_namespaced_by_agent_and_provider() {
    let agent = AgentId::new("custom:my-agent");
    let provider = acp::ProviderId::new("main");

    assert_eq!(
        credential_url(&agent, &provider),
        "zzz-agent-provider://custom:my-agent/main"
    );
    assert_ne!(
        credential_url(&AgentId::new("custom:other"), &provider),
        credential_url(&agent, &provider)
    );
}

#[test]
fn a_typed_secret_becomes_the_header() {
    let header = resolved_header("x-api-key", "secret", None);
    assert_eq!(header, Some(("x-api-key".to_owned(), "secret".to_owned())));
}

#[test]
fn a_typed_secret_without_a_name_uses_the_default_header() {
    let header = resolved_header("", "secret", None);
    assert_eq!(
        header,
        Some((DEFAULT_HEADER_NAME.to_owned(), "secret".to_owned()))
    );
}

#[test]
fn an_untouched_secret_keeps_the_stored_credential() {
    let header = resolved_header("", "", stored("authorization", "secret"));
    assert_eq!(
        header,
        Some(("authorization".to_owned(), "secret".to_owned()))
    );
}

#[test]
fn a_renamed_header_moves_the_stored_secret() {
    let header = resolved_header("x-api-key", "", stored("authorization", "secret"));
    assert_eq!(header, Some(("x-api-key".to_owned(), "secret".to_owned())));
}

#[test]
fn nothing_typed_and_nothing_stored_means_no_header() {
    assert_eq!(resolved_header("x-api-key", "", None), None);
}

#[test]
fn a_stored_entry_with_an_empty_secret_is_dropped() {
    assert_eq!(resolved_header("", "", stored("authorization", "")), None);
}

#[test]
fn a_matching_entry_is_not_rewritten() {
    let header = Some(("authorization".to_owned(), "secret".to_owned()));
    assert!(credential_is_stored(
        &header,
        stored("authorization", "secret").as_ref()
    ));
    assert!(!credential_is_stored(
        &header,
        stored("authorization", "other").as_ref()
    ));
    assert!(!credential_is_stored(&header, None));
    assert!(credential_is_stored(&None, None));
}

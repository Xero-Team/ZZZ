use super::*;

#[test]
fn agent_server_settings_without_additional_instructions_deserialize() {
    let settings: CustomAgentServerSettings = serde_json::from_value(serde_json::json!({
        "type": "custom",
        "command": "/usr/local/bin/agent",
        "args": ["--flag"]
    }))
    .expect("an older config without the new field should still load");

    let CustomAgentServerSettings::Custom {
        additional_instructions,
        ..
    } = settings
    else {
        panic!("expected a custom agent");
    };
    assert_eq!(additional_instructions, None);
}

#[test]
fn registry_agent_settings_round_trip_additional_instructions() {
    let settings: CustomAgentServerSettings = serde_json::from_value(serde_json::json!({
        "type": "registry",
        "default_mode": null,
        "default_model": null,
        "favorite_models": [],
        "default_config_options": {},
        "favorite_config_option_values": {},
        "additional_instructions": "Prefer tabs over spaces."
    }))
    .expect("registry settings should parse");

    let CustomAgentServerSettings::Registry {
        additional_instructions,
        ..
    } = settings
    else {
        panic!("expected a registry agent");
    };
    assert_eq!(
        additional_instructions.as_deref(),
        Some("Prefer tabs over spaces.")
    );
}

#[test]
fn agent_config_option_value_serializes_value_id_as_string() {
    let value = AgentConfigOptionValue::from("manual");

    assert_eq!(
        serde_json::to_value(&value).expect("serialize value id"),
        serde_json::json!("manual")
    );
    assert_eq!(
        serde_json::from_value::<AgentConfigOptionValue>(serde_json::json!("manual"))
            .expect("deserialize value id"),
        AgentConfigOptionValue::ValueId("manual".to_owned())
    );
}

#[test]
fn agent_config_option_value_serializes_boolean_as_boolean() {
    let value = AgentConfigOptionValue::Boolean(true);

    assert_eq!(
        serde_json::to_value(&value).expect("serialize boolean"),
        serde_json::json!(true)
    );
    assert_eq!(
        serde_json::from_value::<AgentConfigOptionValue>(serde_json::json!(true))
            .expect("deserialize boolean"),
        AgentConfigOptionValue::Boolean(true)
    );
}

#[test]
fn agent_config_option_value_merge_replaces_existing_value() {
    use crate::merge_from::MergeFrom as _;

    let mut value = AgentConfigOptionValue::ValueId("manual".to_owned());
    value.merge_from(&AgentConfigOptionValue::Boolean(true));

    assert_eq!(value, AgentConfigOptionValue::Boolean(true));
}

#[test]
fn test_set_tool_default_permission_creates_structure() {
    let mut settings = AgentSettingsContent::default();
    assert!(settings.tool_permissions.is_none());

    settings.set_tool_default_permission("terminal", ToolPermissionMode::Allow);

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    assert_eq!(terminal_rules.default, Some(ToolPermissionMode::Allow));
}

#[test]
fn test_set_tool_default_permission_updates_existing() {
    let mut settings = AgentSettingsContent::default();

    settings.set_tool_default_permission("terminal", ToolPermissionMode::Confirm);
    settings.set_tool_default_permission("terminal", ToolPermissionMode::Allow);

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    assert_eq!(terminal_rules.default, Some(ToolPermissionMode::Allow));
}

#[test]
fn test_set_tool_default_permission_for_mcp_tool() {
    let mut settings = AgentSettingsContent::default();

    settings.set_tool_default_permission("mcp:github:create_issue", ToolPermissionMode::Allow);

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let mcp_rules = tool_permissions
        .tools
        .get("mcp:github:create_issue")
        .unwrap();
    assert_eq!(mcp_rules.default, Some(ToolPermissionMode::Allow));
}

#[test]
fn test_add_tool_allow_pattern_creates_structure() {
    let mut settings = AgentSettingsContent::default();
    assert!(settings.tool_permissions.is_none());

    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_allow = terminal_rules.always_allow.as_ref().unwrap();
    assert_eq!(always_allow.0.len(), 1);
    assert_eq!(always_allow.0[0].pattern, "^cargo\\s");
}

#[test]
fn test_add_tool_allow_pattern_appends_to_existing() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());
    settings.add_tool_allow_pattern("terminal", "^npm\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_allow = terminal_rules.always_allow.as_ref().unwrap();
    assert_eq!(always_allow.0.len(), 2);
    assert_eq!(always_allow.0[0].pattern, "^cargo\\s");
    assert_eq!(always_allow.0[1].pattern, "^npm\\s");
}

#[test]
fn test_add_tool_allow_pattern_does_not_duplicate() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());
    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());
    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_allow = terminal_rules.always_allow.as_ref().unwrap();
    assert_eq!(
        always_allow.0.len(),
        1,
        "Duplicate patterns should not be added"
    );
}

#[test]
fn test_add_tool_allow_pattern_for_different_tools() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());
    settings.add_tool_allow_pattern("fetch", "^https?://github\\.com".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();

    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    assert_eq!(
        terminal_rules.always_allow.as_ref().unwrap().0[0].pattern,
        "^cargo\\s"
    );

    let fetch_rules = tool_permissions.tools.get("fetch").unwrap();
    assert_eq!(
        fetch_rules.always_allow.as_ref().unwrap().0[0].pattern,
        "^https?://github\\.com"
    );
}

#[test]
fn test_add_tool_deny_pattern_creates_structure() {
    let mut settings = AgentSettingsContent::default();
    assert!(settings.tool_permissions.is_none());

    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_deny = terminal_rules.always_deny.as_ref().unwrap();
    assert_eq!(always_deny.0.len(), 1);
    assert_eq!(always_deny.0[0].pattern, "^rm\\s");
}

#[test]
fn test_add_tool_deny_pattern_appends_to_existing() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());
    settings.add_tool_deny_pattern("terminal", "^sudo\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_deny = terminal_rules.always_deny.as_ref().unwrap();
    assert_eq!(always_deny.0.len(), 2);
    assert_eq!(always_deny.0[0].pattern, "^rm\\s");
    assert_eq!(always_deny.0[1].pattern, "^sudo\\s");
}

#[test]
fn test_add_tool_deny_pattern_does_not_duplicate() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());
    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());
    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();
    let always_deny = terminal_rules.always_deny.as_ref().unwrap();
    assert_eq!(
        always_deny.0.len(),
        1,
        "Duplicate patterns should not be added"
    );
}

#[test]
fn test_add_tool_deny_and_allow_patterns_separate() {
    let mut settings = AgentSettingsContent::default();

    settings.add_tool_allow_pattern("terminal", "^cargo\\s".to_string());
    settings.add_tool_deny_pattern("terminal", "^rm\\s".to_string());

    let tool_permissions = settings.tool_permissions.as_ref().unwrap();
    let terminal_rules = tool_permissions.tools.get("terminal").unwrap();

    let always_allow = terminal_rules.always_allow.as_ref().unwrap();
    assert_eq!(always_allow.0.len(), 1);
    assert_eq!(always_allow.0[0].pattern, "^cargo\\s");

    let always_deny = terminal_rules.always_deny.as_ref().unwrap();
    assert_eq!(always_deny.0.len(), 1);
    assert_eq!(always_deny.0[0].pattern, "^rm\\s");
}

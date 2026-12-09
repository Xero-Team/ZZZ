//! Tests for main.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::collections::BTreeMap;

use cloud_api_types::ExtensionProvides;
use extension::{LanguageModelProviderManifestEntry, SchemaVersion};

use super::*;

fn valid_manifest() -> ExtensionManifest {
    ExtensionManifest {
        id: "test".into(),
        name: "Test Extension".to_string(),
        version: "1.0.0".into(),
        schema_version: SchemaVersion::ZERO,
        description: Some("A test extension".to_string()),
        repository: Some("https://github.com/zed-industries/zed".to_string()),
        authors: vec!["ZZZ".to_string()],
        lib: Default::default(),
        themes: Vec::new(),
        icon_themes: Vec::new(),
        languages: Vec::new(),
        grammars: BTreeMap::default(),
        language_servers: BTreeMap::default(),
        context_servers: BTreeMap::default(),
        slash_commands: BTreeMap::default(),
        snippets: None,
        capabilities: Vec::new(),
        debug_adapters: BTreeMap::default(),
        debug_locators: BTreeMap::default(),
        language_model_providers: BTreeMap::default(),
        database_drivers: Vec::new(),
    }
}

#[test]
fn test_validate_manifest_valid() {
    assert!(validate_extension_manifest(&valid_manifest()).is_ok());
}

#[test]
fn test_validate_manifest_opt_in_languages() {
    let manifest_with_language_server = |language_server: &str| -> ExtensionManifest {
        let language_server =
            toml::from_str(language_server).expect("language server entry should parse");
        ExtensionManifest {
            language_servers: BTreeMap::from_iter([("my-server".into(), language_server)]),
            ..valid_manifest()
        }
    };

    let manifest = manifest_with_language_server(
        r#"
            languages = ["Julia", "Markdown"]
            opt_in_languages = ["Julia"]
            "#,
    );
    assert_eq!(validate_extension_manifest(&manifest), Ok(()));

    let manifest = manifest_with_language_server(
        r#"
            languages = ["Markdown"]
            opt_in_languages = ["Julia"]
            "#,
    );
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(
            ExtensionManifestValidationError::OptInLanguageNotInLanguages {
                language_server: "my-server".to_string(),
                language: "Julia".to_string(),
            }
        ),
    );
}

#[test]
fn test_validate_manifest_missing_name() {
    let manifest = ExtensionManifest {
        name: "   ".to_string(),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingName),
    );
}

#[test]
fn test_validate_manifest_missing_description() {
    let manifest = ExtensionManifest {
        description: None,
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingDescription),
    );
}

#[test]
fn test_validate_manifest_empty_description() {
    let manifest = ExtensionManifest {
        description: Some("  ".to_string()),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingDescription),
    );
}

#[test]
fn test_validate_manifest_description_equal_to_name() {
    let manifest = ExtensionManifest {
        description: Some("Test Extension".to_string()),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::DescriptionNotLongerThanName),
    );
}

#[test]
fn test_validate_manifest_description_shorter_than_name() {
    let manifest = ExtensionManifest {
        description: Some("Test".to_string()),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::DescriptionNotLongerThanName),
    );
}

#[test]
fn test_validate_manifest_missing_authors() {
    let manifest = ExtensionManifest {
        authors: Vec::new(),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingAuthors),
    );
}

#[test]
fn test_validate_manifest_blank_authors() {
    let manifest = ExtensionManifest {
        authors: vec!["   ".to_string()],
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingAuthors),
    );
}

#[test]
fn test_validate_manifest_missing_repository() {
    let manifest = ExtensionManifest {
        repository: None,
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::MissingRepository),
    );
}

#[test]
fn test_validate_manifest_invalid_repository() {
    let manifest = ExtensionManifest {
        repository: Some("not-a-valid-url".to_string()),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::InvalidRepository(
            "not-a-valid-url".to_string()
        )),
    );
}

#[test]
fn test_validate_manifest_repository_without_host() {
    let manifest = ExtensionManifest {
        repository: Some("file:///some/local/path".to_string()),
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::InvalidRepository(
            "file:///some/local/path".to_string()
        )),
    );
}

#[test]
fn test_validate_manifest_language_model_providers_unsupported() {
    let mut language_model_providers = BTreeMap::new();
    language_model_providers.insert(
        "provider".into(),
        LanguageModelProviderManifestEntry {
            name: "Provider".to_string(),
            icon: None,
        },
    );
    let manifest = ExtensionManifest {
        language_model_providers,
        ..valid_manifest()
    };
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::LanguageModelProvidersUnsupported),
    );
}

#[test]
fn test_validate_manifest_rejects_slash_commands() {
    let mut manifest = valid_manifest();
    manifest.slash_commands.insert(
        "example".into(),
        extension::SlashCommandManifestEntry {
            description: "Example".into(),
            requires_argument: false,
        },
    );
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::SlashCommandsDeprecated { sole_feature: true }),
    );

    manifest
        .context_servers
        .insert("example".into(), extension::ContextServerManifestEntry {});
    assert_eq!(
        validate_extension_manifest(&manifest),
        Err(ExtensionManifestValidationError::SlashCommandsDeprecated {
            sole_feature: false
        }),
    );
}

#[test]
fn test_validate_empty_features() {
    let provides = BTreeSet::new();
    assert_eq!(
        validate_extension_features(&provides),
        Err(ExtensionFeatureError::NoFeatures),
    );
}

#[test]
fn test_validate_single_language_feature() {
    let provides = BTreeSet::from([ExtensionProvides::Languages]);
    assert_eq!(validate_extension_features(&provides), Ok(()));
}

#[test]
fn test_validate_single_themes_feature() {
    let provides = BTreeSet::from([ExtensionProvides::Themes]);
    assert_eq!(validate_extension_features(&provides), Ok(()));
}

#[test]
fn test_validate_themes_with_other_features() {
    let provides = BTreeSet::from([ExtensionProvides::Themes, ExtensionProvides::Languages]);
    assert_eq!(
        validate_extension_features(&provides),
        Err(ExtensionFeatureError::ThemesMixedWithOtherFeatures),
    );
}

#[test]
fn test_validate_single_icon_themes_feature() {
    let provides = BTreeSet::from([ExtensionProvides::IconThemes]);
    assert_eq!(validate_extension_features(&provides), Ok(()));
}

#[test]
fn test_validate_icon_themes_with_other_features() {
    let provides = BTreeSet::from([ExtensionProvides::IconThemes, ExtensionProvides::Grammars]);
    assert_eq!(
        validate_extension_features(&provides),
        Err(ExtensionFeatureError::IconThemesMixedWithOtherFeatures),
    );
}

#[test]
fn test_validate_multiple_non_theme_features() {
    let provides = BTreeSet::from([
        ExtensionProvides::Languages,
        ExtensionProvides::Grammars,
        ExtensionProvides::LanguageServers,
    ]);
    assert_eq!(validate_extension_features(&provides), Ok(()));
}

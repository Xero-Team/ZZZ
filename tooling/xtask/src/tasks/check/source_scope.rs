//! Decides which files the source-level gates read.
//!
//! `panicking-calls` and `silent-discards` both walk `git ls-files '*.rs'` and
//! then have to agree on what counts as first-party production source. That
//! decision lives here so widening the scope cannot half-land: a root added for
//! one gate is a root for both.

/// The workspace roots that hold first-party Rust sources: the product crates,
/// the build and gate tooling, and the extension examples.
const SOURCE_ROOTS: &[&str] = &["crates/", "tooling/", "extensions/"];

/// Vendored sources are not workspace code, `target/` is build output, and
/// `.rules` exempts test code and the example programs it ships with.
const EXCLUDED_FRAGMENTS: &[&str] = &["/vendor/", "/target/", "/examples/", "/tests/"];

/// Whether a repository-relative path is production source the gates read.
pub fn is_checked_source(relative: &str) -> bool {
    SOURCE_ROOTS.iter().any(|root| relative.starts_with(root))
        && !EXCLUDED_FRAGMENTS
            .iter()
            .any(|fragment| relative.contains(fragment))
        && !super::test_code::is_test_code(relative)
}

#[cfg(test)]
mod tests {
    use super::is_checked_source;

    #[test]
    fn every_first_party_root_is_checked() {
        assert!(is_checked_source("crates/editor/src/editor.rs"));
        assert!(is_checked_source("tooling/xtask/src/main.rs"));
        assert!(is_checked_source("extensions/example/src/lib.rs"));
    }

    #[test]
    fn vendored_and_generated_trees_are_not_checked() {
        assert!(!is_checked_source("vendor/serde/src/lib.rs"));
        assert!(!is_checked_source("crates/foo/target/debug/build/x.rs"));
    }

    #[test]
    fn test_and_example_directories_are_not_checked() {
        assert!(!is_checked_source("crates/foo/tests/integration.rs"));
        assert!(!is_checked_source("crates/foo/examples/demo.rs"));
        assert!(!is_checked_source(
            "crates/editor/src/editor_tests/property_test.rs"
        ));
    }

    #[test]
    fn test_named_files_are_not_checked() {
        assert!(!is_checked_source("crates/foo/src/parser_tests.rs"));
        assert!(!is_checked_source("crates/foo/src/test_helpers.rs"));
    }

    #[test]
    fn a_tree_outside_the_workspace_is_not_checked() {
        assert!(!is_checked_source("docs/src/example.rs"));
    }
}

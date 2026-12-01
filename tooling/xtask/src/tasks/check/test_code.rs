//! Recognises source files that only exist for tests and benchmarks.
//!
//! `.rules` exempts test code from the production rules, and the source gates
//! that enforce those rules have to agree on what test code is. `#[cfg(test)]`
//! modules are masked where they sit, but a module that lives in its own file is
//! declared elsewhere: `#[cfg(any(test, feature = "test-support"))] mod
//! test_context;` in `app.rs` hides the whole of `app/test_context.rs` from a
//! per-file scan.
//!
//! The list below names those files, each with the declaration that gates it, so
//! a file that is added or renamed shows up as new debt instead of disappearing
//! silently. The name patterns are the ones `.rules` itself lists.

/// Files whose only compilation is for tests or benchmarks.
const TEST_SUPPORT_FILES: &[&str] = &[
    // `#[cfg(any(test, feature = "test-support"))]` in `crates/gpui/src/app.rs`
    "crates/gpui/src/app/bench_context.rs",
    "crates/gpui/src/app/headless_app_context.rs",
    "crates/gpui/src/app/test_app.rs",
    "crates/gpui/src/app/test_context.rs",
    // `#[cfg(all(target_os = "macos", any(test, feature = "test-support")))]`
    "crates/gpui/src/app/visual_test_context.rs",
    // `#[cfg(any(test, feature = "test-support"))] mod test;` in `gpui.rs`
    "crates/gpui/src/test.rs",
    // `#[cfg(all(not(target_family = "wasm"), any(test, feature = "test-support")))]`
    "crates/gpui/src/platform/threaded_dispatcher.rs",
    // `#[cfg(all(target_os = "macos", any(test, feature = "test-support")))]`
    "crates/gpui/src/platform/visual_test.rs",
    // `#[cfg(any(test, feature = "test-support"))] mod test;` in `platform.rs`,
    // whose `platform/test.rs` re-exports the modules below it
    "crates/gpui/src/platform/test/display.rs",
    "crates/gpui/src/platform/test/dispatcher.rs",
    "crates/gpui/src/platform/test/platform.rs",
    "crates/gpui/src/platform/test/window.rs",
];

/// Whether a repository-relative path is test code.
pub fn is_test_code(relative: &str) -> bool {
    TEST_SUPPORT_FILES.contains(&relative) || name_is_test_code(relative)
}

/// Whether the file name matches one of the patterns `.rules` lists.
fn name_is_test_code(relative: &str) -> bool {
    let Some(name) = relative.rsplit('/').next() else {
        return false;
    };
    let Some(stem) = name.strip_suffix(".rs") else {
        return false;
    };
    stem.ends_with("_tests") || stem.starts_with("test_")
}

#[cfg(test)]
mod tests {
    use super::is_test_code;

    #[test]
    fn a_listed_module_file_is_test_code() {
        assert!(is_test_code("crates/gpui/src/app/test_context.rs"));
    }

    #[test]
    fn a_test_named_file_is_test_code() {
        assert!(is_test_code("crates/gpui/src/app/test_app.rs"));
        assert!(is_test_code(
            "crates/gpui_wgpu/src/wgpu_renderer/surface_tests.rs"
        ));
    }

    #[test]
    fn a_production_file_is_not_test_code() {
        assert!(!is_test_code("crates/gpui/src/app.rs"));
        assert!(!is_test_code("crates/gpui/src/platform/keystroke.rs"));
        assert!(!is_test_code("crates/gpui/src/attested.rs"));
    }
}

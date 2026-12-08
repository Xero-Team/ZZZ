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
    "crates/gpui/src/platform/test.rs",
    "crates/gpui/src/platform/test/display.rs",
    "crates/gpui/src/platform/test/dispatcher.rs",
    "crates/gpui/src/platform/test/platform.rs",
    "crates/gpui/src/platform/test/window.rs",
    // The same declaration in each crate root, for a module whose file is not
    // named `test_*` or `*_tests`, so the name patterns below cannot see it.
    "crates/client/src/test.rs",
    "crates/context_server/src/test.rs",
    "crates/editor/src/test.rs",
    "crates/util/src/test.rs",
    // `#[cfg(test)]` in the crate root, gating a module the patterns miss.
    "crates/extension_host/src/extension_store_test.rs",
    "crates/markdown/src/spec_compat.rs",
    "crates/proto/src/payload_budget.rs",
    "crates/theme_importer/src/color.rs",
    "crates/vim/src/test.rs",
    // `#[cfg(any(test, feature = "test-support"))] pub mod tests;` in
    // `debugger_ui.rs`.
    "crates/debugger_ui/src/tests.rs",
    // `#[cfg(test)] mod tests;` in the crate root, or in `data_table.rs`.
    "crates/scheduler/src/tests.rs",
    "crates/terminal_mode/src/tests.rs",
    "crates/terminal_mode_core/src/tests.rs",
    "crates/text/src/tests.rs",
    "crates/ui/src/components/data_table/tests.rs",
    // `#[cfg(any(test, feature = "test-support"))]` on a module the tests drive:
    // a mock transport, a fixture git repository, an in-memory network.
    "crates/project/src/debugger/test.rs",
    "crates/remote/src/transport/mock.rs",
    "crates/sum_tree/src/property_test.rs",
    "crates/text/src/network.rs",
    // `#[cfg(feature = "test-support")]` alone, with no `test` in the predicate.
    "crates/fs/src/fake_git_repo.rs",
    // `#[cfg(all(feature = "test-support", not(target_family = "wasm")))]`
    "crates/gpui_wgpu/src/wgpu_renderer/headless.rs",
];

/// Whether a repository-relative path is test code.
pub fn is_test_code(relative: &str) -> bool {
    TEST_SUPPORT_FILES.contains(&relative) || name_is_test_code(relative)
}

/// Whether the path matches one of the patterns `.rules` lists for a file name,
/// or sits in a directory the crate declares as its test module.
fn name_is_test_code(relative: &str) -> bool {
    let mut components = relative.split('/').peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            let Some(stem) = component.strip_suffix(".rs") else {
                return false;
            };
            return stem.ends_with("_tests") || stem.starts_with("test_");
        }
        // A directory named `test` or `*_tests` is declared as a test module by
        // the parent that owns it: `#[cfg(test)] mod editor_tests;` in
        // `editor.rs`, `#[cfg(any(test, feature = "test-support"))] pub mod
        // test;` in `util.rs`. Every file below it inherits that gate.
        if component == "test" || component.ends_with("_tests") {
            return true;
        }
    }
    false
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

    #[test]
    fn a_file_below_a_gated_directory_is_test_code() {
        assert!(is_test_code(
            "crates/editor/src/editor_tests/property_test.rs"
        ));
        assert!(is_test_code(
            "crates/editor/src/test/editor_test_context.rs"
        ));
        assert!(is_test_code("crates/vim/src/test/neovim_connection.rs"));
        assert!(is_test_code("crates/util/src/test/assertions.rs"));
    }

    #[test]
    fn a_gated_module_whose_name_the_patterns_miss_is_test_code() {
        assert!(is_test_code("crates/text/src/tests.rs"));
        assert!(is_test_code("crates/scheduler/src/tests.rs"));
        assert!(is_test_code("crates/vim/src/test.rs"));
        assert!(is_test_code(
            "crates/extension_host/src/extension_store_test.rs"
        ));
        assert!(is_test_code("crates/markdown/src/spec_compat.rs"));
        assert!(is_test_code("crates/fs/src/fake_git_repo.rs"));
    }

    #[test]
    fn a_directory_that_merely_mentions_test_is_not_test_code() {
        assert!(!is_test_code("crates/foo/src/testing/harness.rs"));
        assert!(!is_test_code("crates/foo/src/latest/state.rs"));
    }
}

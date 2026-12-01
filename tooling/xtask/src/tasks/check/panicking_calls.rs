//! Rejects new panicking calls on production paths.
//!
//! `.rules` forbids introducing `unwrap()` or `expect()` where a user can reach
//! them: a missing file, a platform call that returned an unexpected shape, or a
//! locale that does not parse should not take the process down. Review was the
//! only thing catching them, and the repository has hundreds of pre-existing
//! sites, so a reviewer cannot tell a new `unwrap()` from the surrounding noise.
//!
//! The gate covers the `gpui*` crates and counts `unwrap()`, `expect(`, and the
//! panicking macros. Assertions are not counted: `assert!` and `debug_assert!`
//! are how the code states an invariant it is entitled to rely on. Neither are
//! tests: `#[cfg(test)]` modules, `tests/` and `examples/` are exempt, because a
//! failing test is supposed to panic.
//!
//! A site passes when the line itself, or the comment run directly above the
//! statement it belongs to, carries `// reason: ...` proving the panic cannot
//! happen. Everything else is grandfathered in `panicking_calls_baseline.tsv`
//! as one `path<TAB>count` row, exact and shrink-only, so new panics fail.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};

/// Panicking calls that predate the rule, as `path<TAB>count` rows.
const BASELINE: &str = include_str!("panicking_calls_baseline.tsv");

const BASELINE_PATH: &str = "tooling/xtask/src/tasks/check/panicking_calls_baseline.tsv";

/// The crates whose panics a user can reach.
const CRATE_PREFIX: &str = "crates/gpui";

/// Vendored sources are not workspace code, `target/` is build output, and
/// `.rules` exempts test code and example programs.
const EXCLUDED_FRAGMENTS: &[&str] = &["/vendor/", "/target/", "/examples/", "/tests/"];

/// The constructs that panic, and the name each is reported under.
const CONSTRUCTS: &[(&str, &str)] = &[
    (".unwrap()", "unwrap"),
    (".expect(", "expect"),
    ("panic!(", "panic!"),
    ("unreachable!(", "unreachable!"),
    ("unimplemented!(", "unimplemented!"),
];

pub fn check() -> Result<()> {
    check_at(&super::Repo::discover()?)
}

/// The gate, rooted at an injected repository.
pub fn check_at(repo: &super::Repo) -> Result<()> {
    let baseline = super::count_baseline::parse(BASELINE, BASELINE_PATH)?;
    let mut counts = BTreeMap::new();
    let mut locations = Vec::new();

    for path in repo.tracked("*.rs")? {
        let relative = path.to_string_lossy().replace('\\', "/");
        if !relative.starts_with(CRATE_PREFIX)
            || EXCLUDED_FRAGMENTS
                .iter()
                .any(|fragment| relative.contains(fragment))
            || super::test_code::is_test_code(&relative)
        {
            continue;
        }
        let source = repo
            .read(&relative)
            .with_context(|| format!("failed to read {relative}"))?;
        let findings = unjustified_panics(&source);
        if findings.is_empty() {
            continue;
        }
        locations.extend(
            findings
                .iter()
                .map(|(line, kind)| format!("  {relative}:{line} {kind}")),
        );
        counts.insert(relative, findings.len());
    }

    let failures = super::count_baseline::compare(
        BASELINE_PATH,
        &baseline,
        &counts,
        "panicking calls",
        "handle the error, or add `// reason: ...` proving the panic cannot happen",
    );

    if failures.is_empty() {
        return Ok(());
    }
    bail!(
        "a panicking call on a production path needs a reason or an error path:\n{}\n\nunjustified sites:\n{}",
        failures.join("\n"),
        locations.join("\n")
    )
}

/// One-based line numbers and kinds of panicking calls with no stated reason.
fn unjustified_panics(source: &str) -> Vec<(usize, &'static str)> {
    let original: Vec<&str> = source.lines().collect();
    let code = super::literals::mask_test_modules(&super::literals::mask_comments(
        &super::literals::mask(source),
    ));
    let code_lines: Vec<&str> = code.lines().collect();

    let mut findings = Vec::new();
    for (index, line) in code_lines.iter().enumerate() {
        let kinds = panics_in(line);
        if kinds.is_empty() || super::reasons::justified(&original, &code_lines, index) {
            continue;
        }
        findings.extend(kinds.into_iter().map(|kind| (index + 1, kind)));
    }
    findings.sort_unstable();
    findings
}

/// The panicking constructs that appear on one masked line.
fn panics_in(masked_line: &str) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    for (needle, kind) in CONSTRUCTS {
        let mut search_from = 0;
        while let Some(offset) = masked_line[search_from..].find(needle) {
            let start = search_from + offset;
            // A macro name is a word; a method call is preceded by its receiver.
            if needle.starts_with('.') || is_word_start(masked_line, start) {
                kinds.push(*kind);
            }
            search_from = start + needle.len();
        }
    }
    kinds
}

fn is_word_start(line: &str, start: usize) -> bool {
    !line[..start]
        .chars()
        .next_back()
        .is_some_and(|character| character.is_alphanumeric() || character == '_')
}

#[cfg(test)]
mod tests {
    use super::unjustified_panics;

    fn kinds(source: &str) -> Vec<&'static str> {
        unjustified_panics(source)
            .into_iter()
            .map(|(_, kind)| kind)
            .collect()
    }

    #[test]
    fn unwrap_and_expect_are_counted() {
        assert_eq!(
            kinds("fn f() {\n    let a = read().unwrap();\n    let b = read().expect(\"x\");\n}\n"),
            vec!["unwrap", "expect"]
        );
    }

    #[test]
    fn unwrap_or_is_not_a_panic() {
        assert!(kinds("fn f() {\n    let a = read().unwrap_or(1);\n}\n").is_empty());
    }

    #[test]
    fn expect_err_is_not_a_panic() {
        assert!(kinds("fn f() {\n    let a = read().expect_err(\"x\");\n}\n").is_empty());
    }

    #[test]
    fn panicking_macros_are_counted() {
        assert_eq!(
            kinds("fn f() {\n    panic!(\"no\");\n    unreachable!();\n}\n"),
            vec!["panic!", "unreachable!"]
        );
    }

    #[test]
    fn an_identifier_ending_in_panic_is_not_the_macro() {
        assert!(kinds("fn f() {\n    hit_panic!(\"no\");\n}\n").is_empty());
    }

    #[test]
    fn a_reason_on_the_line_justifies_the_panic() {
        assert!(
            kinds(
                "fn f() {\n    let a = read().unwrap(); // reason: the field is set at startup\n}\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn a_reason_above_the_statement_justifies_the_panic() {
        assert!(
            kinds("fn f() {\n    // reason: the field is set at startup\n    let a = read().unwrap();\n}\n")
                .is_empty()
        );
    }

    #[test]
    fn a_test_module_is_ignored() {
        assert!(
            kinds("#[cfg(test)]\nmod tests {\n    fn f() { read().unwrap(); }\n}\n").is_empty()
        );
    }

    #[test]
    fn a_panic_inside_a_string_is_not_counted() {
        assert!(kinds("fn f() {\n    let note = \"read().unwrap()\";\n}\n").is_empty());
    }

    #[test]
    fn two_panics_on_one_line_are_both_counted() {
        assert_eq!(
            kinds("fn f() {\n    let a = (read().unwrap(), read().unwrap());\n}\n"),
            vec!["unwrap", "unwrap"]
        );
    }
}

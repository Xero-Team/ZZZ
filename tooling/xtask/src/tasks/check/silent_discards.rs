//! Rejects fallible results that are thrown away without a reason.
//!
//! `.rules` forbids discarding a fallible operation: `let _ =` and a statement
//! whose only effect is `.ok();` drop the error, so a clipboard write, a
//! screenshot capture, a window operation or a font load can fail with nothing
//! anywhere saying so. Review was the only thing catching them, and a reviewer
//! cannot tell a channel send whose receiver is allowed to be gone from a
//! discarded file operation.
//!
//! The gate covers the `gpui*` crates, which own those platform-facing calls.
//! `.rules` exempts test code, so `#[cfg(test)]` modules, `tests/` and
//! `examples/` are out of scope; a discard elsewhere passes when the line
//! itself, or the comment block directly above the statement it belongs to,
//! carries `// reason: ...`. A statement that already reports the error through
//! `.log_err()`, `.inspect_err(...)` or `log::error!` is not silent. Sites that
//! predate the rule are grandfathered in `silent_discards_baseline.tsv` as one
//! `path<TAB>count` row; the baseline is shrink-only and exact, so justifying a
//! site means lowering its row in the same change.
//!
//! A `.ok();` whose value is bound or returned (`let action = ... .ok();`) is
//! not a discard, so the scan walks back over the method chain to the line the
//! statement starts on before deciding.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};

/// Discards that predate the rule, as `path<TAB>count` rows.
const BASELINE: &str = include_str!("silent_discards_baseline.tsv");

const BASELINE_PATH: &str = "tooling/xtask/src/tasks/check/silent_discards_baseline.tsv";

/// The crates whose discarded errors reach a user-visible operation.
const CRATE_PREFIX: &str = "crates/gpui";

/// Vendored sources are not workspace code, `target/` is build output, and
/// `.rules` exempts test code and the example programs it ships with.
const EXCLUDED_FRAGMENTS: &[&str] = &["/vendor/", "/target/", "/examples/", "/tests/"];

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
        {
            continue;
        }
        let source = repo
            .read(&relative)
            .with_context(|| format!("failed to read {relative}"))?;
        let findings = unjustified_discards(&source);
        if findings.is_empty() {
            continue;
        }
        locations.extend(findings.iter().map(|line| format!("  {relative}:{line}")));
        counts.insert(relative, findings.len());
    }

    let failures = super::count_baseline::compare(
        BASELINE_PATH,
        &baseline,
        &counts,
        "silent discards",
        "add `// reason: ...` saying why the error cannot be lost, or handle it with `.log_err()`",
    );

    if failures.is_empty() {
        return Ok(());
    }
    bail!(
        "a fallible result must not be discarded without a stated reason:\n{}\n\nunjustified sites:\n{}",
        failures.join("\n"),
        locations.join("\n")
    )
}

/// One-based line numbers of discards with no `// reason:` justification.
fn unjustified_discards(source: &str) -> Vec<usize> {
    let original: Vec<&str> = source.lines().collect();
    let code = super::literals::mask_test_modules(&super::literals::mask_comments(
        &super::literals::mask(source),
    ));
    let code_lines: Vec<&str> = code.lines().collect();

    let mut findings = Vec::new();
    for index in 0..code_lines.len() {
        if !is_discard(&code_lines, index) {
            continue;
        }
        if is_justified(&original, &code_lines, index) {
            continue;
        }
        findings.push(index + 1);
    }
    findings
}

/// Whether the statement that ends on this line throws a fallible result away.
fn is_discard(code_lines: &[&str], index: usize) -> bool {
    let line = code_lines[index].trim_end();
    let binds = binds_underscore(line);
    let ends_in_ok = line.ends_with(".ok();");
    if !binds && !ends_in_ok {
        return false;
    }

    let start = statement_start(code_lines, index);
    let statement = code_lines[start..=index].join("\n");
    // A statement that already reports the error is not silent.
    if statement.contains(".log_err(")
        || statement.contains(".inspect_err(")
        || statement.contains("log::error!")
    {
        return false;
    }
    if binds {
        return true;
    }
    let first = code_lines[start].trim_start();
    !first.starts_with("let ") && !first.starts_with("return ")
}

/// Whether the line binds the result to `_`.
fn binds_underscore(line: &str) -> bool {
    for (offset, _) in line.match_indices("let") {
        if offset > 0
            && line[..offset]
                .chars()
                .next_back()
                .is_some_and(is_identifier_character)
        {
            continue;
        }
        let rest = line[offset + "let".len()..].trim_start();
        let Some(rest) = rest.strip_prefix('_') else {
            continue;
        };
        if rest.starts_with(is_identifier_character) {
            continue;
        }
        let rest = rest.trim_start();
        if rest.starts_with('=') && !rest.starts_with("==") {
            return true;
        }
    }
    false
}

/// The line the statement ending on `index` begins on.
///
/// Method chains put `.ok();` on its own line, so the decision needs the line
/// that owns the binding, not the line that ends the call.
fn statement_start(code_lines: &[&str], index: usize) -> usize {
    let mut cursor = index;
    while cursor > 0 {
        let current = code_lines[cursor].trim();
        let previous = code_lines[cursor - 1].trim();
        if previous.is_empty() || !(current.starts_with('.') || continues_chain(previous)) {
            break;
        }
        cursor -= 1;
    }
    cursor
}

/// Whether a line ends in a way that continues the statement below it.
fn continues_chain(line: &str) -> bool {
    line.ends_with(['.', '(', ',', '=', '&', '|', ':', '<', '[', ')'])
}

fn is_justified(original: &[&str], code_lines: &[&str], index: usize) -> bool {
    if has_reason(original[index]) {
        return true;
    }
    // The reason sits above the statement, which may span several lines and may
    // be preceded by the attributes that gate it.
    let mut cursor = statement_start(code_lines, index);
    while cursor > 0 {
        let previous = original[cursor - 1].trim();
        if previous.is_empty() || !(is_comment(previous) || previous.starts_with("#[")) {
            break;
        }
        if has_reason(previous) {
            return true;
        }
        cursor -= 1;
    }
    false
}

fn has_reason(line: &str) -> bool {
    line.contains("// reason:") || line.contains("/* reason:")
}

fn is_comment(line: &str) -> bool {
    line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
}

fn is_identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

#[cfg(test)]
mod tests {
    use super::unjustified_discards;

    #[test]
    fn an_unjustified_underscore_binding_is_counted() {
        assert_eq!(
            unjustified_discards("fn f() {\n    let _ = std::fs::write(\"a\", \"b\");\n}\n"),
            vec![2]
        );
    }

    #[test]
    fn a_reason_on_the_same_line_justifies_the_discard() {
        assert_eq!(
            unjustified_discards(
                "fn f() {\n    let _ = tx.send(1); // reason: the receiver may be gone\n}\n"
            ),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_reason_comment_above_justifies_the_discard() {
        assert_eq!(
            unjustified_discards(
                "fn f() {\n    // reason: the receiver may be gone\n    let _ = tx.send(1);\n}\n"
            ),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_reason_above_the_gating_attribute_justifies_the_discard() {
        let source = "fn f() {\n    // reason: the value is only read with the feature on\n    #[cfg(feature = \"inspector\")]\n    let _ = value;\n}\n";
        assert_eq!(unjustified_discards(source), Vec::<usize>::new());
    }

    #[test]
    fn a_statement_level_ok_is_counted() {
        assert_eq!(
            unjustified_discards("fn f() {\n    save().ok();\n}\n"),
            vec![2]
        );
    }

    #[test]
    fn a_bound_ok_result_is_not_a_discard() {
        assert_eq!(
            unjustified_discards("fn f() {\n    let action = build().ok();\n}\n"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_bound_ok_result_over_a_method_chain_is_not_a_discard() {
        let source = "fn f() {\n    let action = cx\n        .actions\n        .build(kind)\n        .ok();\n}\n";
        assert_eq!(unjustified_discards(source), Vec::<usize>::new());
    }

    #[test]
    fn a_returned_ok_result_is_not_a_discard() {
        assert_eq!(
            unjustified_discards("fn f() -> Option<u8> {\n    build().ok();\n}\n"),
            vec![2]
        );
        assert_eq!(
            unjustified_discards("fn f() -> Option<u8> {\n    return build().ok();\n}\n"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_chain_reason_above_its_first_line_justifies_the_discard() {
        let source = "fn f() {\n    // reason: the window may already be gone\n    save(state)\n        .ok();\n}\n";
        assert_eq!(unjustified_discards(source), Vec::<usize>::new());
    }

    #[test]
    fn a_literal_or_comment_mentioning_a_discard_is_not_one() {
        let source = "fn f() {\n    // let _ = write();\n    let note = \"let _ = write();\";\n}\n";
        assert_eq!(unjustified_discards(source), Vec::<usize>::new());
    }

    #[test]
    fn an_identifier_ending_in_let_is_not_the_keyword() {
        assert_eq!(
            unjustified_discards("fn f() {\n    outlet _ = 1;\n}\n"),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn a_used_option_through_is_some_is_not_a_discard() {
        assert_eq!(
            unjustified_discards("fn f() {\n    if build().ok().is_some() {}\n}\n"),
            Vec::<usize>::new()
        );
    }
}

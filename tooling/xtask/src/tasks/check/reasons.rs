//! Finds the `// reason:` that explains why a source line may break a rule.
//!
//! Two gates accept a justification instead of requiring the code to change:
//! `silent-discards` wants one before a discarded error, and `panicking-calls`
//! wants one before a panic on a production path. Both need the same answer —
//! whether the line itself, or the comment run directly above the statement it
//! belongs to, carries `// reason: ...` — and both need the same statement walk,
//! because a method chain puts the violation several lines below the line that
//! starts the statement.
//!
//! The walk runs over literal- and comment-masked source, so a comment line
//! reads as blank and stops it, while the lookup itself reads the original
//! text where the comment still exists.

/// Whether the line at `index` is justified by a `// reason:` comment.
pub fn justified(original: &[&str], code_lines: &[&str], index: usize) -> bool {
    if has_reason(original[index]) {
        return true;
    }
    let mut cursor = statement_start(code_lines, index);
    while cursor > 0 {
        let previous = original[cursor - 1].trim();
        // A gating attribute may sit between the reason and the statement.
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

/// The line the statement ending on `index` begins on.
///
/// A method chain spreads one statement over several lines, so a caller that
/// needs the statement's first line has to walk back over the chain.
pub fn statement_start(code_lines: &[&str], index: usize) -> usize {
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

fn has_reason(line: &str) -> bool {
    line.contains("// reason:") || line.contains("/* reason:")
}

fn is_comment(line: &str) -> bool {
    line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
}

#[cfg(test)]
mod tests {
    use super::justified;

    fn masked(source: &str) -> String {
        super::super::literals::mask_test_modules(&super::super::literals::mask_comments(
            &super::super::literals::mask(source),
        ))
    }

    fn check(source: &str, index: usize) -> bool {
        let original: Vec<&str> = source.lines().collect();
        let code = masked(source);
        let code_lines: Vec<&str> = code.lines().collect();
        justified(&original, &code_lines, index)
    }

    #[test]
    fn a_reason_on_the_line_justifies_it() {
        assert!(check(
            "fn f() {\n    save(); // reason: nothing to recover\n}\n",
            1
        ));
    }

    #[test]
    fn a_reason_above_the_statement_justifies_it() {
        assert!(check(
            "fn f() {\n    // reason: nothing to recover\n    save();\n}\n",
            2
        ));
    }

    #[test]
    fn a_reason_above_a_method_chain_justifies_its_last_line() {
        let source = "fn f() {\n    // reason: nothing to recover\n    cx\n        .update()\n        .ok();\n}\n";
        assert!(check(source, 4));
    }

    #[test]
    fn a_reason_above_the_gating_attribute_justifies_it() {
        let source = "fn f() {\n    // reason: only read with the feature\n    #[cfg(feature = \"x\")]\n    let _ = value;\n}\n";
        assert!(check(source, 3));
    }

    #[test]
    fn a_comment_without_a_reason_does_not_justify() {
        assert!(!check("fn f() {\n    // just a note\n    save();\n}\n", 2));
    }

    #[test]
    fn a_reason_above_a_blank_line_does_not_justify() {
        assert!(!check(
            "fn f() {\n    // reason: nothing to recover\n\n    save();\n}\n",
            3
        ));
    }

    #[test]
    fn a_masked_comment_does_not_extend_the_chain() {
        // The comment between the two chain lines is masked to spaces, so the
        // walk stops there and never reaches the statement above it.
        let source = "fn f() {\n    // reason: nothing to recover\n    cx\n        // note\n        .ok();\n}\n";
        assert!(!check(source, 4));
    }
}

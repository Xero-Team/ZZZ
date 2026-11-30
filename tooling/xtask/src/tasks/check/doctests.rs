//! Requires a crate with documented examples to actually run them.
//!
//! `cargo test --workspace --doc` is only meaningful for a crate that leaves
//! its library target doctest-enabled. A single `doctest = false` in `[lib]`
//! opts a crate out silently: the CI job still passes, and the examples in its
//! documentation are never compiled again. That is how the tree ended up with
//! `gpui`'s 86 examples disabled while `gpui` is the crate downstream code
//! documents against.
//!
//! The gate keeps the opt-out for crates that have no examples, because
//! `doctest = false` there only saves a build. A crate that carries a doc code
//! fence and still disables doctests fails instead: either the examples are
//! worth keeping and should run, or they are wrong and should be fixed.

use anyhow::{Context as _, Result, bail};
use toml::Value;

pub fn check() -> Result<()> {
    check_at(&super::Repo::discover()?)
}

/// The gate, rooted at an injected repository.
pub fn check_at(repo: &super::Repo) -> Result<()> {
    let members = super::lints_inheritance::workspace_members(repo)?;
    let files = repo.tracked("*.rs")?;
    let mut failures = Vec::new();

    for member in &members {
        let manifest_path = format!("{member}/Cargo.toml");
        let manifest = repo
            .read(&manifest_path)
            .with_context(|| format!("failed to read {manifest_path}"))?;
        let parsed: Value = toml::from_str(&manifest)
            .with_context(|| format!("failed to parse {manifest_path}"))?;
        if !disables_doctests(&parsed) {
            continue;
        }

        let fences = documented_examples(repo, member, &files)?;
        if fences > 0 {
            failures.push(format!(
                "  {member}: `doctest = false` in {manifest_path} while {fences} doc code block(s) exist; \
                 remove the flag so `cargo test --workspace --doc` runs them"
            ));
        }
    }

    if failures.is_empty() {
        return Ok(());
    }
    failures.sort();
    bail!(
        "a crate with documentation examples must keep doctests enabled:\n{}",
        failures.join("\n")
    )
}

/// Whether `[lib] doctest = false` is set.
fn disables_doctests(manifest: &Value) -> bool {
    manifest
        .get("lib")
        .and_then(|lib| lib.get("doctest"))
        .and_then(Value::as_bool)
        == Some(false)
}

/// The number of documented code blocks in the crate's hand-written sources.
fn documented_examples(
    repo: &super::Repo,
    member: &str,
    files: &[std::path::PathBuf],
) -> Result<usize> {
    let mut fences = 0;
    for path in files {
        let relative = path.to_string_lossy().replace('\\', "/");
        if !is_under(&relative, member) || relative.contains("/vendor/") {
            continue;
        }
        let source = repo
            .read(&relative)
            .with_context(|| format!("failed to read {relative}"))?;
        fences += doc_fence_lines(&source);
    }
    // A block needs an opening and a closing fence.
    Ok(fences / 2)
}

fn is_under(relative: &str, member: &str) -> bool {
    relative
        .strip_prefix(member)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Counts doc-comment lines that open or close a code fence.
fn doc_fence_lines(source: &str) -> usize {
    source
        .lines()
        .filter(|line| {
            let trimmed = line.trim_start();
            let Some(doc) = trimmed
                .strip_prefix("///")
                .or_else(|| trimmed.strip_prefix("//!"))
            else {
                return false;
            };
            doc.trim_start().starts_with("```")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::{disables_doctests, doc_fence_lines, is_under};

    #[test]
    fn a_manifest_with_doctest_false_is_detected() {
        let manifest: toml::Value =
            toml::from_str("[lib]\npath = \"src/lib.rs\"\ndoctest = false\n")
                .expect("fixture should parse");
        assert!(disables_doctests(&manifest));
    }

    #[test]
    fn a_manifest_without_the_flag_is_not_flagged() {
        let manifest: toml::Value =
            toml::from_str("[lib]\npath = \"src/lib.rs\"\n").expect("fixture should parse");
        assert!(!disables_doctests(&manifest));
    }

    #[test]
    fn doctest_true_is_not_flagged() {
        let manifest: toml::Value =
            toml::from_str("[lib]\ndoctest = true\n").expect("fixture should parse");
        assert!(!disables_doctests(&manifest));
    }

    #[test]
    fn fences_are_counted_from_doc_comments_only() {
        assert_eq!(doc_fence_lines("/// ```\n/// let x = 1;\n/// ```\n"), 2);
        assert_eq!(doc_fence_lines("//! ```rust\n//! fn f() {}\n//! ```\n"), 2);
        assert_eq!(doc_fence_lines("let note = \"```\";\n"), 0);
        assert_eq!(doc_fence_lines("// not a doc fence ```\n"), 0);
    }

    #[test]
    fn member_membership_matches_whole_components() {
        assert!(is_under("crates/gpui/src/gpui.rs", "crates/gpui"));
        assert!(!is_under("crates/gpui_macros/src/lib.rs", "crates/gpui"));
        assert!(!is_under("crates/gpui", "crates/gpui"));
    }
}

//! Parses a shrink-only `path<TAB>count` baseline.
//!
//! A gate that grandfathers existing debt needs a ledger that cannot rot in the
//! permissive direction. Two gates use the same shape: `unsafe-safety` (one row
//! per file that still has undocumented `unsafe` items) and `todos` (one row per
//! file that still carries an unfinished-work marker). The row is exact, so
//! removing one item without lowering the number fails, and a row that no
//! longer matches anything is reported as stale. That makes the ledger shrink
//! with the debt instead of silently absorbing new debt.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};

/// Parses `path<TAB>count` rows, skipping blank lines and `#` comments.
pub fn parse(source: &str, baseline_path: &str) -> Result<BTreeMap<String, usize>> {
    let mut rows = BTreeMap::new();
    for (index, line) in source.lines().enumerate() {
        let line_number = index + 1;
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let Some((path, count)) = line.split_once('\t') else {
            bail!("{baseline_path}:{line_number} is not `path<TAB>count`: {line:?}");
        };
        let path = path.trim();
        if path.is_empty() || path.starts_with('/') || path.contains("..") {
            bail!(
                "{baseline_path}:{line_number} does not name a repository-relative path: {path:?}"
            );
        }
        let count: usize = count.trim().parse().with_context(|| {
            format!("{baseline_path}:{line_number} has an unparsable count {count:?}")
        })?;
        if count == 0 {
            bail!("{baseline_path}:{line_number} records {path} at zero; remove the row");
        }
        if rows.insert(path.to_owned(), count).is_some() {
            bail!("{baseline_path}:{line_number} repeats {path}");
        }
    }
    Ok(rows)
}

/// Returns one message per file whose count does not match its row, plus one
/// per row that no longer matches.
///
/// `found` holds only the files with a non-zero count, so a missing key means
/// the debt reached zero and the row is stale.
pub fn compare(
    baseline_path: &str,
    baseline: &BTreeMap<String, usize>,
    found: &BTreeMap<String, usize>,
    noun: &str,
    hint: &str,
) -> Vec<String> {
    let mut failures = Vec::new();
    for (path, count) in found {
        match baseline.get(path) {
            Some(expected) if expected == count => {}
            Some(expected) => failures.push(format!(
                "  {path}: {count} {noun}, but {baseline_path} records {expected}; {hint}"
            )),
            None => failures.push(format!(
                "  {path}: {count} {noun}, with no baseline row; {hint}"
            )),
        }
    }
    for path in baseline.keys() {
        if !found.contains_key(path) {
            failures.push(format!(
                "  {baseline_path}: the row for {path} matches nothing; delete it"
            ));
        }
    }
    failures.sort();
    failures
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{compare, parse};

    #[test]
    fn parses_rows_and_skips_comments() {
        let rows = parse("# note\n\ncrates/a/src/a.rs\t3\n", "b.tsv").expect("valid baseline");
        assert_eq!(rows.get("crates/a/src/a.rs"), Some(&3));
    }

    #[test]
    fn rejects_a_row_without_a_tab() {
        let error = parse("crates/a/src/a.rs 3\n", "b.tsv").expect_err("no tab must fail");
        assert!(error.to_string().contains("path<TAB>count"), "{error}");
    }

    #[test]
    fn rejects_a_zero_count() {
        let error = parse("crates/a/src/a.rs\t0\n", "b.tsv").expect_err("zero must fail");
        assert!(error.to_string().contains("remove the row"), "{error}");
    }

    #[test]
    fn rejects_a_repeated_path() {
        let error = parse("a.rs\t1\na.rs\t2\n", "b.tsv").expect_err("duplicate must fail");
        assert!(error.to_string().contains("repeats"), "{error}");
    }

    #[test]
    fn rejects_a_path_outside_the_repository() {
        assert!(parse("/etc/passwd\t1\n", "b.tsv").is_err());
        assert!(parse("../outside.rs\t1\n", "b.tsv").is_err());
    }

    #[test]
    fn a_matching_row_has_no_failure() {
        let baseline = BTreeMap::from([("a.rs".to_owned(), 2)]);
        let found = BTreeMap::from([("a.rs".to_owned(), 2)]);
        assert!(compare("b.tsv", &baseline, &found, "item", "fix it").is_empty());
    }

    #[test]
    fn a_count_above_the_row_fails() {
        let baseline = BTreeMap::from([("a.rs".to_owned(), 2)]);
        let found = BTreeMap::from([("a.rs".to_owned(), 3)]);
        let failures = compare("b.tsv", &baseline, &found, "item", "fix it");
        assert_eq!(failures.len(), 1);
        assert!(failures[0].contains("records 2"), "{failures:?}");
    }

    #[test]
    fn a_new_file_without_a_row_fails() {
        let baseline = BTreeMap::new();
        let found = BTreeMap::from([("a.rs".to_owned(), 1)]);
        let failures = compare("b.tsv", &baseline, &found, "item", "fix it");
        assert!(failures[0].contains("no baseline row"), "{failures:?}");
    }

    #[test]
    fn a_stale_row_fails() {
        let baseline = BTreeMap::from([("a.rs".to_owned(), 2)]);
        let failures = compare("b.tsv", &baseline, &BTreeMap::new(), "item", "fix it");
        assert!(failures[0].contains("delete it"), "{failures:?}");
    }
}

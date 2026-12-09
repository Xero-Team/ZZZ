//! Tests for search.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::SearchQuery;
use util::paths::PathMatcher;

fn regex_query(pattern: &str, replacement: &str) -> SearchQuery {
    SearchQuery::regex(
        pattern,
        false,
        true,
        false,
        false,
        PathMatcher::default(),
        PathMatcher::default(),
        false,
        None,
    )
    .unwrap()
    .with_replacement(replacement.to_string())
}

fn replace_first_hit(pattern: &str, replacement: &str, line: &str) -> Option<String> {
    let query = regex_query(pattern, replacement);
    let hit = query.search_str(line).into_iter().next()?;
    query
        .replacement_for(line, hit)
        .map(|replacement| replacement.into_owned())
}

#[test]
fn test_replacement_for_capture_reference_followed_by_non_ascii_text() {
    assert_eq!(
        replace_first_hit(r"(\d+)e", "$1ème", "2e étage").as_deref(),
        Some("2ème")
    );
    assert_eq!(
        replace_first_hit(r"(\d+)e", "${1}ème", "2e étage").as_deref(),
        Some("2ème")
    );
    assert_eq!(
        replace_first_hit(r"(?<number>\d+)e", "$numberème", "2e étage").as_deref(),
        Some("2ème")
    );
}

#[test]
fn test_replacement_for_capture_reference_when_hit_does_not_match_in_line() {
    // The lookbehind keeps the pattern from matching at the hit within the line, which
    // exercises the fallback that matches the hit on its own.
    let query = regex_query(r"(?<!x)(\d+)e", "$1ème");
    let line = "x2e";
    let hit = 1..line.len();
    assert_eq!(query.replacement_for(line, hit).as_deref(), Some("2ème"));
}

#[test]
fn test_with_replacement_prepares_the_replacement_again() {
    let query = regex_query(r"(\d+)e", "$1ème");
    assert_eq!(query.replacement(), Some("$1ème"));
    assert_eq!(query.replacement_for("2e", 0..2).as_deref(), Some("2ème"));

    let query = query.with_replacement(r"$1è\t".to_string());
    assert_eq!(query.replacement(), Some(r"$1è\t"));
    assert_eq!(query.replacement_for("2e", 0..2).as_deref(), Some("2è\t"));
}

#[test]
fn test_replacement_for_keeps_other_capture_reference_syntax() {
    for (pattern, replacement, line, expected) in [
        // Braced references look up a group by name before trying it as an index.
        (r"(?<2>a)b", "${2}", "ab", "a"),
        (r"(?<02>a)(b)", "${02}", "ab", "a"),
        // Braces around anything but a name are literal text.
        (r"(a)", "${x:-default}", "a", "${x:-default}"),
        (r"(a)", "${${${", "a", "${${${"),
        (r"(a)", "$$1ème", "a", "$1ème"),
        // An unbraced reference that names an existing group is used whole.
        (r"(?<1ème>a)(b)", "$1ème", "ab", "a"),
        (r"(?<aé>x)?(y)", "[$aé]", "y", "[]"),
        (r"(?<数>\d+)", "$数", "12", "12"),
        // ASCII word characters still extend an unbraced reference.
        (r"old_(\w+)", "$1_old", "old_name", ""),
        (r"old_(\w+)", "${1}_old", "old_name", "name_old"),
    ] {
        assert_eq!(
            replace_first_hit(pattern, replacement, line).as_deref(),
            Some(expected),
            "replacing {pattern:?} with {replacement:?} in {line:?}"
        );
    }
}

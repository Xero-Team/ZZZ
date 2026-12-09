use super::*;
use crate::PROVISIONAL_TITLE_MAX_CHARS;

#[test]
fn provisional_title_uses_first_non_empty_line() {
    assert_eq!(
        thread_title_from_prompt("\n\n  Refactor the parser  \nsecond line").as_deref(),
        Some("Refactor the parser")
    );
}

#[test]
fn provisional_title_collapses_whitespace() {
    assert_eq!(
        thread_title_from_prompt("Refactor\t\t the   parser").as_deref(),
        Some("Refactor the parser")
    );
}

#[test]
fn provisional_title_strips_leading_markdown_markers() {
    assert_eq!(
        thread_title_from_prompt("## Fix the build").as_deref(),
        Some("Fix the build")
    );
    assert_eq!(
        thread_title_from_prompt("- Fix the build").as_deref(),
        Some("Fix the build")
    );
    assert_eq!(
        thread_title_from_prompt("> quoted prompt").as_deref(),
        Some("quoted prompt")
    );
}

#[test]
fn provisional_title_skips_code_fence_lines() {
    assert_eq!(
        thread_title_from_prompt("```rust\nfn main() {}\n```").as_deref(),
        Some("fn main() {}")
    );
}

#[test]
fn provisional_title_truncates_long_prompts() {
    let prompt = "a".repeat(500);
    let title = thread_title_from_prompt(&prompt).expect("long prompt should yield a title");
    assert!(title.ends_with("..."));
    assert_eq!(title.chars().count(), PROVISIONAL_TITLE_MAX_CHARS + 3);
}

#[test]
fn provisional_title_returns_none_without_visible_content() {
    assert_eq!(thread_title_from_prompt("   \n\n  "), None);
    assert_eq!(thread_title_from_prompt("```\n~~~\n```"), None);
}

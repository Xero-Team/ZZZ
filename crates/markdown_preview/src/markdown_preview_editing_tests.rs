use super::markdown_preview_editing::*;

/// Applies `edit` to `source`, returning the new text and where the caret lands.
fn apply(source: &str, edit: Edit) -> (String, usize) {
    let mut text = String::with_capacity(source.len() + edit.text.len());
    text.push_str(&source[..edit.range.start]);
    text.push_str(&edit.text);
    text.push_str(&source[edit.range.end..]);
    (text, edit.caret)
}

/// Splits `marked` at its `|`, runs `command` there, and returns the result with the caret
/// marked again.
fn run(marked: &str, command: impl Fn(&str, usize) -> Option<Edit>) -> String {
    let caret = marked.find('|').expect("a `|` marks the caret");
    let source = marked.replacen('|', "", 1);
    let edit = command(&source, caret).expect("the command applies");
    marked_result(apply(&source, edit))
}

fn marked_result((text, caret): (String, usize)) -> String {
    let mut marked = text;
    marked.insert(caret, '|');
    marked
}

fn enter_at(marked: &str) -> String {
    let caret = marked.find('|').expect("a `|` marks the caret");
    let source = marked.replacen('|', "", 1);
    marked_result(apply(&source, enter(&source, caret)))
}

#[test]
fn enter_continues_a_bullet_list() {
    assert_eq!(enter_at("- one|"), "- one\n- |");
}

#[test]
fn enter_continues_an_ordered_list() {
    assert_eq!(enter_at("1. one|"), "1. one\n2. |");
}

#[test]
fn enter_resets_the_checkbox_of_a_task_list() {
    assert_eq!(enter_at("- [x] done|"), "- [x] done\n- [ ] |");
}

#[test]
fn enter_keeps_the_quote() {
    assert_eq!(enter_at("> text|"), "> text\n> |");
}

#[test]
fn enter_on_an_empty_item_ends_the_list() {
    assert_eq!(enter_at("- |"), "|");
}

#[test]
fn enter_on_an_empty_nested_item_keeps_the_parent_indentation() {
    assert_eq!(enter_at("        - |"), "    |");
}

#[test]
fn enter_inside_a_fence_only_breaks_the_line() {
    assert_eq!(enter_at("```\nco|de\n```"), "```\nco\n|de\n```");
}

#[test]
fn enter_in_a_heading_starts_a_plain_paragraph() {
    assert_eq!(enter_at("# Title|"), "# Title\n|");
}

#[test]
fn backspace_removes_a_heading_marker() {
    assert_eq!(run("# |Title", backspace), "|Title");
}

#[test]
fn backspace_removes_a_list_marker_but_keeps_the_quote() {
    assert_eq!(run("> - |item", backspace), "> |item");
}

#[test]
fn backspace_deletes_one_character_away_from_a_marker() {
    assert_eq!(run("ab|", backspace), "a|");
}

#[test]
fn backspace_deletes_a_whole_grapheme() {
    assert_eq!(run("e\u{301}|", backspace), "|");
}

#[test]
fn delete_removes_the_following_character() {
    assert_eq!(run("|ab", delete), "|b");
}

#[test]
fn tab_indents_behind_the_quote() {
    assert_eq!(
        run("> - a|", |source, caret| indent(source, caret, false)),
        ">     - a|"
    );
}

#[test]
fn shift_tab_removes_one_level() {
    assert_eq!(
        run("    - a|", |source, caret| indent(source, caret, true)),
        "- a|"
    );
}

#[test]
fn shift_tab_does_nothing_on_an_unindented_line() {
    assert!(indent("- a", 3, true).is_none());
}

#[test]
fn offsets_are_clamped_to_char_boundaries() {
    assert_eq!(clamp("é", 1), 0);
    assert_eq!(clamp("é", 99), 2);
    assert_eq!(enter("é", 1).text, "\n");
}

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

/// Splits `marked` at its `«` and `»`, running `command` over the range between them.
///
/// A bare `|` marks a collapsed selection at that offset.
fn run_selection(
    marked: &str,
    command: impl Fn(&str, std::ops::Range<usize>) -> Option<Edit>,
) -> String {
    let (source, selection) = if let (Some(open), Some(close)) =
        (marked.find('«'), marked.find('»'))
    {
        (
            marked.replace(['«', '»'], ""),
            open..close - '«'.len_utf8(),
        )
    } else {
        let caret = marked.find('|').expect("a `|` or `«»` marks the caret");
        (marked.replacen('|', "", 1), caret..caret)
    };

    let edit = command(&source, selection).expect("the command applies");
    let (text, _) = apply(&source, edit.clone());
    let mut marked = text;
    if let Some(anchor) = edit.anchor.filter(|anchor| *anchor != edit.caret) {
        marked.insert(anchor.max(edit.caret), '»');
        marked.insert(anchor.min(edit.caret), '«');
    } else {
        marked.insert(edit.caret, '|');
    }
    marked
}

#[test]
fn bold_wraps_the_word_at_the_caret() {
    assert_eq!(
        run_selection("make this |bold now", |source, selection| toggle_wrap(
            source,
            selection,
            Wrap::Bold
        )),
        "make this **«bold»** now"
    );
}

#[test]
fn bold_again_unwraps_the_same_word() {
    assert_eq!(
        run_selection("make this **«bold»** now", |source, selection| toggle_wrap(
            source,
            selection,
            Wrap::Bold
        )),
        "make this «bold» now"
    );
}

#[test]
fn italic_nests_inside_bold() {
    assert_eq!(
        run_selection("**«bold»**", |source, selection| toggle_wrap(
            source,
            selection,
            Wrap::Italic
        )),
        "***«bold»***"
    );
}

#[test]
fn wrapping_keeps_the_whitespace_outside_the_markers() {
    assert_eq!(
        run_selection("|word  next", |source, selection| toggle_wrap(
            source,
            selection,
            Wrap::Code
        )),
        "`«word»`  next"
    );
}

#[test]
fn wrapping_a_selection_trims_its_edges() {
    assert_eq!(
        run_selection("a «b c »d", |source, selection| toggle_wrap(
            source,
            selection,
            Wrap::Bold
        )),
        "a **«b c»** d"
    );
}

#[test]
fn wrapping_without_a_word_inserts_nothing() {
    assert!(toggle_wrap("   ", 1..1, Wrap::Bold).is_none());
}

#[test]
fn link_turns_the_selection_into_its_text() {
    assert_eq!(
        run_selection("see «docs» here", |source, selection| Some(insert_link(
            source, selection
        ))),
        "see [docs](|) here"
    );
}

#[test]
fn link_without_a_selection_waits_for_the_text() {
    assert_eq!(
        run_selection("see |here", |source, selection| Some(insert_link(
            source, selection
        ))),
        "see [|]()here"
    );
}

#[test]
fn bullet_list_toggles_the_caret_line() {
    assert_eq!(
        run_selection("|item", |source, selection| toggle_list(
            source,
            selection,
            ListKind::Bullet
        )),
        "- |item"
    );
    assert_eq!(
        run_selection("- |item", |source, selection| toggle_list(
            source,
            selection,
            ListKind::Bullet
        )),
        "|item"
    );
}

#[test]
fn ordered_list_numbers_the_lines_of_a_selection() {
    assert_eq!(
        run_selection("«a\nb»", |source, selection| toggle_list(
            source,
            selection,
            ListKind::Ordered
        )),
        "1. «a\n2. b»"
    );
}

#[test]
fn list_markers_keep_the_quote_and_indentation() {
    assert_eq!(
        run_selection(">     |item", |source, selection| toggle_list(
            source,
            selection,
            ListKind::Bullet
        )),
        ">     - |item"
    );
}

#[test]
fn a_list_switches_kind_instead_of_gaining_a_second_marker() {
    assert_eq!(
        run_selection("- |item", |source, selection| toggle_list(
            source,
            selection,
            ListKind::Ordered
        )),
        "1. |item"
    );
}

#[test]
fn heading_sets_the_level_of_the_caret_line() {
    assert_eq!(
        run_selection("|Title", |source, selection| set_heading(
            source, selection, 2
        )),
        "## |Title"
    );
    assert_eq!(
        run_selection("# Head|", |source, selection| set_heading(
            source, selection, 3
        )),
        "### Head|"
    );
}

#[test]
fn heading_at_its_own_level_clears_it() {
    assert_eq!(
        run_selection("## |Title", |source, selection| set_heading(
            source, selection, 2
        )),
        "|Title"
    );
}

#[test]
fn heading_goes_behind_a_quote() {
    assert_eq!(
        run_selection("> |quoted", |source, selection| set_heading(
            source, selection, 1
        )),
        "> # |quoted"
    );
}

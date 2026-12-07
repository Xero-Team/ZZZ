use super::completion_edit::{CompletionEditRangeKind, OutOfRangeCompletionEdit};
use super::*;
use gpui::AppContext as _;

#[gpui::test]
fn test_parse_completion_text_edit(cx: &mut gpui::TestAppContext) {
    let buffer = cx.new(|cx| Buffer::local("foo\na😀b", cx));
    let snapshot = buffer.read_with(cx, |buffer, _| buffer.snapshot());

    let valid_edit = lsp::CompletionTextEdit::InsertAndReplace(lsp::InsertReplaceEdit {
        new_text: String::from("foobar"),
        insert: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 2)),
        replace: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 3)),
    });
    let parsed = parse_completion_text_edit(&valid_edit, &snapshot).unwrap();
    assert_eq!(parsed.new_text, "foobar");
    assert_eq!(parsed.replace_range.to_offset(&snapshot), 0..3);
    assert_eq!(
        parsed.insert_range.map(|range| range.to_offset(&snapshot)),
        Some(0..2)
    );

    let replace_out_of_range = lsp::CompletionTextEdit::Edit(lsp::TextEdit {
        range: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 5)),
        new_text: String::from("foobar"),
    });
    assert_eq!(
        parse_completion_text_edit(&replace_out_of_range, &snapshot).err(),
        Some(OutOfRangeCompletionEdit {
            kind: CompletionEditRangeKind::Replace,
            start: PointUtf16::new(0, 0),
            end: PointUtf16::new(0, 3),
            range: Unclipped(PointUtf16::new(0, 0))..Unclipped(PointUtf16::new(0, 5)),
        })
    );

    let insert_out_of_range = lsp::CompletionTextEdit::InsertAndReplace(lsp::InsertReplaceEdit {
        new_text: String::from("foobar"),
        insert: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 5)),
        replace: lsp::Range::new(lsp::Position::new(0, 0), lsp::Position::new(0, 3)),
    });
    assert_eq!(
        parse_completion_text_edit(&insert_out_of_range, &snapshot).err(),
        Some(OutOfRangeCompletionEdit {
            kind: CompletionEditRangeKind::Insert,
            start: PointUtf16::new(0, 0),
            end: PointUtf16::new(0, 3),
            range: Unclipped(PointUtf16::new(0, 0))..Unclipped(PointUtf16::new(0, 5)),
        })
    );
}

#[gpui::test]
fn test_out_of_range_completion_summary(cx: &mut gpui::TestAppContext) {
    let buffer = cx.new(|cx| Buffer::local("foo\na😀b", cx));
    let snapshot = buffer.read_with(cx, |buffer, _| buffer.snapshot());
    let server_name = lsp::LanguageServerName("test-server".into());

    let out_of_range = |start_row: u32| OutOfRangeCompletionEdit {
        kind: CompletionEditRangeKind::Replace,
        start: PointUtf16::new(start_row, 0),
        end: PointUtf16::new(start_row, 3),
        range: Unclipped(PointUtf16::new(start_row, 0))..Unclipped(PointUtf16::new(start_row, 5)),
    };

    let mut summary = OutOfRangeCompletionSummary::default();
    assert_eq!(
        summary.format_message(4, &server_name, LanguageServerId(7)),
        None
    );

    summary.record(out_of_range(0));
    summary.record(out_of_range(0));
    assert_eq!(
        summary
            .format_message(4, &server_name, LanguageServerId(7))
            .as_deref(),
        Some(
            "skipped 2/4 completions from test-server (server 7) out of expected range: \
                replace range, start: PointUtf16 { row: 0, column: 0 }, \
                end: PointUtf16 { row: 0, column: 3 }, \
                range: Unclipped(PointUtf16 { row: 0, column: 0 })..Unclipped(PointUtf16 { row: 0, column: 5 })"
        )
    );

    summary.record(out_of_range(1));
    assert!(
        summary
            .format_message(4, &server_name, LanguageServerId(7))
            .is_some_and(|message| message.contains(", first: "))
    );

    let _ = snapshot;
}

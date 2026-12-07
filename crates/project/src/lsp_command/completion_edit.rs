use std::{fmt, ops::Range};

use language::{
    Anchor, Bias, BufferSnapshot, CharKind, CharScopeContext, PointUtf16, Unclipped, range_from_lsp,
};
use lsp::{CompletionListItemDefaultsEditRange, LanguageServerId};

pub struct ParsedCompletionEdit {
    pub replace_range: Range<Anchor>,
    pub insert_range: Option<Range<Anchor>>,
    pub new_text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct OutOfRangeCompletionEdit {
    pub(crate) kind: CompletionEditRangeKind,
    pub(crate) start: PointUtf16,
    pub(crate) end: PointUtf16,
    pub(crate) range: Range<Unclipped<PointUtf16>>,
}

impl fmt::Display for OutOfRangeCompletionEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            kind,
            start,
            end,
            range,
        } = self;
        let kind = match kind {
            CompletionEditRangeKind::Replace => "replace",
            CompletionEditRangeKind::Insert => "insert",
        };
        write!(
            f,
            "{kind} range, start: {start:?}, end: {end:?}, range: {range:?}"
        )
    }
}

pub(crate) fn parse_completion_text_edit(
    edit: &lsp::CompletionTextEdit,
    snapshot: &BufferSnapshot,
) -> std::result::Result<ParsedCompletionEdit, OutOfRangeCompletionEdit> {
    let (replace_range, insert_range, new_text) = match edit {
        lsp::CompletionTextEdit::Edit(edit) => (edit.range, None, &edit.new_text),
        lsp::CompletionTextEdit::InsertAndReplace(edit) => {
            (edit.replace, Some(edit.insert), &edit.new_text)
        }
    };

    let replace_range =
        parse_completion_range(replace_range, CompletionEditRangeKind::Replace, snapshot)?;

    let insert_range = insert_range
        .map(|insert_range| {
            parse_completion_range(insert_range, CompletionEditRangeKind::Insert, snapshot)
        })
        .transpose()?;

    Ok(ParsedCompletionEdit {
        insert_range,
        replace_range,
        new_text: new_text.clone(),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CompletionEditRangeKind {
    Replace,
    Insert,
}

#[derive(Default)]
pub(crate) struct OutOfRangeCompletionSummary {
    count: usize,
    first: Option<OutOfRangeCompletionEdit>,
    has_distinct_errors: bool,
}

impl OutOfRangeCompletionSummary {
    pub(crate) fn record(&mut self, error: OutOfRangeCompletionEdit) {
        self.count += 1;
        match &self.first {
            None => self.first = Some(error),
            Some(first) if *first != error => {
                self.has_distinct_errors = true;
            }
            Some(_) => {}
        }
    }

    pub(crate) fn format_message(
        &self,
        total_completions: usize,
        server_name: &lsp::LanguageServerName,
        server_id: LanguageServerId,
    ) -> Option<String> {
        let first = self.first.as_ref()?;
        let count = self.count;
        let separator = if self.has_distinct_errors {
            ", first: "
        } else {
            ": "
        };
        Some(format!(
            "skipped {count}/{total_completions} completions from {server_name} \
            (server {server_id}) out of expected range{separator}{first}"
        ))
    }
}

fn parse_completion_range(
    lsp_range: lsp::Range,
    kind: CompletionEditRangeKind,
    snapshot: &BufferSnapshot,
) -> std::result::Result<Range<Anchor>, OutOfRangeCompletionEdit> {
    let range = range_from_lsp(lsp_range);
    let start = snapshot.clip_point_utf16(range.start, Bias::Left);
    let end = snapshot.clip_point_utf16(range.end, Bias::Left);
    if start != range.start.0 || end != range.end.0 {
        return Err(OutOfRangeCompletionEdit {
            kind,
            start,
            end,
            range,
        });
    }
    Ok(snapshot.anchor_before(start)..snapshot.anchor_after(end))
}

pub(crate) fn completion_text_edit(
    lsp_completion: &lsp::CompletionItem,
    lsp_defaults: Option<&lsp::CompletionListItemDefaults>,
) -> Option<lsp::CompletionTextEdit> {
    lsp_completion.text_edit.clone().or_else(|| {
        let default_text_edit = lsp_defaults?.edit_range.as_ref()?;
        let new_text = lsp_completion
            .text_edit_text
            .as_ref()
            .unwrap_or(&lsp_completion.label)
            .clone();
        match default_text_edit {
            CompletionListItemDefaultsEditRange::Range(range) => {
                Some(lsp::CompletionTextEdit::Edit(lsp::TextEdit {
                    range: *range,
                    new_text,
                }))
            }
            CompletionListItemDefaultsEditRange::InsertAndReplace { insert, replace } => Some(
                lsp::CompletionTextEdit::InsertAndReplace(lsp::InsertReplaceEdit {
                    new_text,
                    insert: *insert,
                    replace: *replace,
                }),
            ),
        }
    })
}

pub(crate) fn completion_token_range(snapshot: &BufferSnapshot, offset: usize) -> Range<usize> {
    let (range, kind) = snapshot.surrounding_word(offset, Some(CharScopeContext::Completion));
    if kind == Some(CharKind::Word) {
        range
    } else {
        offset..offset
    }
}

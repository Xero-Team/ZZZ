//! Source-level editing commands for the editable markdown preview.
//!
//! The preview writes to the buffer the markdown was rendered from, and the reparse that
//! follows lags behind typing, so every command here reads the raw text around the caret
//! instead of the parse result. Only the caret's line and the fence state above it are
//! examined, which keeps each command independent of how much of the document parses.

use std::ops::Range;

use editor::{Editor, MultiBufferOffset};
use gpui::{App, Entity};
use markdown::Markdown;
use unicode_segmentation::UnicodeSegmentation;

use crate::markdown_preview_caret::{CaretMovement, move_caret, next_boundary, previous_boundary};

/// The indentation one nesting level adds, in spaces.
///
/// CommonMark needs an indented child to be indented at least as far as its parent's
/// marker is wide for the nesting to survive a round trip, and four spaces is what the
/// editor inserts for a tab at the default `tab_size`.
const LIST_INDENT: &str = "    ";

/// One key press expressed against the source.
///
/// `range` is replaced by `text`; `caret` is where the caret lands afterwards.
/// `anchor` keeps the other end of a selection fixed, for editing commands that
/// leave the text they changed selected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
    pub anchor: Option<usize>,
}

impl Edit {
    fn insert(at: usize, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            caret: at + text.len(),
            range: at..at,
            text,
            anchor: None,
        }
    }

    fn replace(range: Range<usize>, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            caret: range.start + text.len(),
            range,
            text,
            anchor: None,
        }
    }

    /// Leaves `anchor..caret` selected once the edit lands.
    fn selecting(mut self, anchor: usize, caret: usize) -> Self {
        self.anchor = Some(anchor);
        self.caret = caret;
        self
    }
}

/// Returns `caret` clamped into `source` and moved back to a character boundary.
pub(crate) fn clamp(source: &str, caret: usize) -> usize {
    let mut caret = caret.min(source.len());
    while !source.is_char_boundary(caret) {
        caret -= 1;
    }
    caret
}

/// Returns the byte offset where the line holding `caret` starts.
pub(crate) fn line_start(source: &str, caret: usize) -> usize {
    let caret = clamp(source, caret);
    source[..caret].rfind('\n').map_or(0, |index| index + 1)
}

/// Returns the byte offset just past the line holding `caret`, excluding the newline.
pub(crate) fn line_end(source: &str, caret: usize) -> usize {
    let caret = clamp(source, caret);
    source[caret..]
        .find('\n')
        .map_or(source.len(), |index| caret + index)
}

/// Returns the text of the line holding `caret`, without its newline.
pub(crate) fn line_text(source: &str, caret: usize) -> &str {
    &source[line_start(source, caret)..line_end(source, caret)]
}

/// The block markers opening a line.
#[derive(Debug, Default, PartialEq, Eq)]
struct Prefix<'a> {
    /// The quote markers, each including the space after its `>`.
    quote: &'a str,
    /// The indentation between the quotes and the content.
    indent: &'a str,
    /// The list marker, including the space after it.
    marker: Option<Marker<'a>>,
}

impl Prefix<'_> {
    /// The length of the whole prefix, in bytes.
    fn len(&self) -> usize {
        self.quote.len() + self.indent.len() + self.marker.as_ref().map_or(0, |m| m.text.len())
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// A list marker at the start of a line, after the quotes and the indentation.
#[derive(Debug, PartialEq, Eq)]
struct Marker<'a> {
    text: &'a str,
    kind: MarkerKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MarkerKind {
    Bullet(char),
    Ordered(u64),
    Task,
}

/// Splits `line` into its quote markers, indentation and list marker.
fn parse_prefix(line: &str) -> Prefix<'_> {
    let quote_len = line
        .char_indices()
        .scan(0, |offset, (index, character)| {
            if index != *offset {
                return None;
            }
            match character {
                '>' => {
                    *offset = index + 1;
                    if line[index + 1..].starts_with(' ') {
                        *offset += 1;
                    }
                    Some(*offset)
                }
                _ => None,
            }
        })
        .last()
        .unwrap_or(0);
    let after_quote = &line[quote_len..];
    let indent_len = after_quote.len() - after_quote.trim_start_matches([' ', '\t']).len();
    Prefix {
        quote: &line[..quote_len],
        indent: &after_quote[..indent_len],
        marker: parse_marker(&after_quote[indent_len..]),
    }
}

/// Recognises the list marker at the start of `rest`.
fn parse_marker(rest: &str) -> Option<Marker<'_>> {
    for bullet in ['-', '*', '+'] {
        let Some(after) = rest.strip_prefix(bullet) else {
            continue;
        };
        if let Some(checked) = ["[ ]", "[x]", "[X]"]
            .iter()
            .find(|checkbox| after.starts_with(&format!(" {checkbox} ")))
        {
            let width = bullet.len_utf8() + 1 + checked.len() + 1;
            return Some(Marker {
                text: &rest[..width],
                kind: MarkerKind::Task,
            });
        }
        if after.starts_with(' ') {
            let width = bullet.len_utf8() + 1;
            return Some(Marker {
                text: &rest[..width],
                kind: MarkerKind::Bullet(bullet),
            });
        }
    }

    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let delimiter = *rest.as_bytes().get(digits)?;
    if !matches!(delimiter, b'.' | b')') || rest.as_bytes().get(digits + 1) != Some(&b' ') {
        return None;
    }
    let number = rest[..digits].parse().ok()?;
    Some(Marker {
        text: &rest[..digits + 2],
        kind: MarkerKind::Ordered(number),
    })
}

/// Returns whether `caret` sits inside a fenced code block.
///
/// Only fence lines above the caret matter, and an unclosed fence means the caret is in a
/// block, which is the same rule the renderer follows.
fn inside_fenced_code(source: &str, caret: usize) -> bool {
    let mut open: Option<&str> = None;
    for line in source[..clamp(source, caret)].split_inclusive('\n') {
        let trimmed = line.trim_start();
        let fence = if trimmed.starts_with("```") {
            Some("```")
        } else if trimmed.starts_with("~~~") {
            Some("~~~")
        } else {
            None
        };
        match (open, fence) {
            (None, Some(fence)) => open = Some(fence),
            (Some(open_fence), Some(fence)) if open_fence == fence => open = None,
            _ => {}
        }
    }
    open.is_some()
}

/// Returns the marker that continues the list `marker` belongs to.
fn next_marker(marker: &Marker<'_>) -> String {
    match marker.kind {
        MarkerKind::Bullet(bullet) => format!("{bullet} "),
        MarkerKind::Ordered(number) => format!("{}. ", number + 1),
        MarkerKind::Task => {
            let bullet = marker.text.chars().next().unwrap_or('-');
            format!("{bullet} [ ] ")
        }
    }
}

/// Returns `indent` without its last nesting level.
fn parent_indent(indent: &str) -> &str {
    if let Some(rest) = indent.strip_suffix('\t') {
        return rest;
    }
    let stripped = indent.len().saturating_sub(LIST_INDENT.len());
    &indent[..stripped]
}

/// Pressing Enter at `caret`.
///
/// In prose a new block marker opens a new paragraph, list item or quoted paragraph; on an
/// empty item Enter ends the block and keeps the parent's indentation. Inside a fenced code
/// block Enter only adds a line break.
pub(crate) fn enter(source: &str, caret: usize) -> Edit {
    let caret = clamp(source, caret);
    if inside_fenced_code(source, caret) {
        return Edit::insert(caret, "\n");
    }

    let line_start = line_start(source, caret);
    let line = line_text(source, caret);
    let prefix = parse_prefix(line);
    if !prefix.is_empty() && line[prefix.len()..].trim().is_empty() {
        let parent = format!("{}{}", prefix.quote, parent_indent(prefix.indent));
        return Edit::replace(line_start..line_start + prefix.len(), parent);
    }

    let mut continuation = String::from("\n");
    continuation.push_str(prefix.quote);
    continuation.push_str(prefix.indent);
    if let Some(marker) = &prefix.marker {
        continuation.push_str(&next_marker(marker));
    }
    Edit::insert(caret, continuation)
}

/// Returns the range of a block marker that Backspace removes when the caret follows it,
/// and where the caret lands.
fn removable_prefix(line: &str) -> Option<(Range<usize>, usize)> {
    let prefix = parse_prefix(line);
    if prefix.marker.is_some() {
        let start = prefix.quote.len() + prefix.indent.len();
        return Some((start..prefix.len(), start));
    }
    if !prefix.quote.is_empty() {
        return Some((0..prefix.len(), 0));
    }
    let heading = heading_end(line)?;
    Some((0..heading, 0))
}

/// Returns the length of a leading ATX heading marker, including the space after it.
fn heading_end(line: &str) -> Option<usize> {
    let hashes = line.bytes().take_while(|byte| *byte == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    match line.as_bytes().get(hashes) {
        Some(b' ') => Some(hashes + 1),
        None => Some(hashes),
        _ => None,
    }
}

/// Pressing Backspace at `caret`.
///
/// Right after a block marker it removes the marker instead of one character, which is the
/// only way to leave a list or a quote without deleting the text.
pub(crate) fn backspace(source: &str, caret: usize) -> Option<Edit> {
    let caret = clamp(source, caret);
    if caret == 0 {
        return None;
    }

    let line_start = line_start(source, caret);
    if let Some((range, content_start)) = removable_prefix(line_text(source, caret))
        && caret == line_start + (range.end.max(content_start))
    {
        return Some(Edit::replace(
            line_start + range.start..line_start + range.end,
            "",
        ));
    }

    let previous = previous_boundary(source, caret);
    Some(Edit::replace(previous..caret, ""))
}

/// Pressing Delete at `caret`: removes the following character.
pub(crate) fn delete(source: &str, caret: usize) -> Option<Edit> {
    let caret = clamp(source, caret);
    if caret >= source.len() {
        return None;
    }
    let next = next_boundary(source, caret);
    Some(Edit::replace(caret..next, ""))
}

/// Pressing Tab or Shift-Tab at `caret`.
///
/// Tab indents the caret's line one nesting level, behind any quote marker, so a list item
/// inside a quote stays quoted. Shift-Tab removes one level from that line.
pub(crate) fn indent(source: &str, caret: usize, outdent: bool) -> Option<Edit> {
    let caret = clamp(source, caret);
    let start = line_start(source, caret);
    let line = line_text(source, caret);
    let prefix = parse_prefix(line);
    let content_start = start + prefix.quote.len() + prefix.indent.len();

    if !outdent {
        let mut edit = Edit::insert(content_start, LIST_INDENT);
        edit.caret = caret + LIST_INDENT.len();
        return Some(edit);
    }

    if prefix.indent.is_empty() {
        return None;
    }
    let removed = if prefix.indent.ends_with('\t') {
        1
    } else {
        prefix.indent.len().min(LIST_INDENT.len())
    };
    let range_end = content_start;
    let range_start = range_end - removed;
    Some(Edit {
        caret: caret.saturating_sub(removed).max(range_start),
        range: range_start..range_end,
        text: String::new(),
        anchor: None,
    })
}

/// The inline delimiters a formatting command wraps text in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wrap {
    Bold,
    Italic,
    Code,
}

impl Wrap {
    fn marker(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "*",
            Self::Code => "`",
        }
    }
}

/// The list marker a formatting command toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKind {
    Bullet,
    Ordered,
}

/// Returns `range` clamped into `source`, on character boundaries and ordered.
fn clamp_range(source: &str, range: Range<usize>) -> Range<usize> {
    let start = clamp(source, range.start);
    let end = clamp(source, range.end);
    start.min(end)..start.max(end)
}

/// The word around `caret`, or `None` when the caret is not inside one.
fn word_range(source: &str, caret: usize) -> Option<Range<usize>> {
    source
        .split_word_bound_indices()
        .find(|(index, word)| {
            !word.trim().is_empty() && *index <= caret && caret <= index + word.len()
        })
        .map(|(index, word)| index..index + word.len())
}

/// Returns `range` without the whitespace at either end.
fn trimmed(source: &str, range: &Range<usize>) -> Range<usize> {
    let text = &source[range.clone()];
    let start = range.start + (text.len() - text.trim_start().len());
    let end = range.end - (text.len() - text.trim_end().len());
    start..end.max(start)
}

/// Whether `marker` sits directly on both sides of `range` without belonging to
/// a longer run of the same character.
fn is_wrapped(source: &str, range: &Range<usize>, marker: &str) -> bool {
    if range.start < marker.len() {
        return false;
    }
    let before = &source[..range.start];
    if !before.ends_with(marker) || before[..before.len() - marker.len()].ends_with(marker) {
        return false;
    }
    let after = &source[range.end..];
    after.starts_with(marker) && !after[marker.len()..].starts_with(marker)
}

/// Toggles `wrap` around the selection, or around the word holding the caret.
///
/// The delimiters go inside any surrounding whitespace, because emphasis does
/// not survive a space before its opening marker.
pub(crate) fn toggle_wrap(source: &str, selection: Range<usize>, wrap: Wrap) -> Option<Edit> {
    let marker = wrap.marker();
    let selection = clamp_range(source, selection);
    let content = if selection.is_empty() {
        trimmed(source, &word_range(source, selection.start)?)
    } else {
        trimmed(source, &selection)
    };
    if content.is_empty() {
        return None;
    }

    if is_wrapped(source, &content, marker) {
        let wrapped = content.start - marker.len()..content.end + marker.len();
        return Some(
            Edit::replace(wrapped.clone(), source[content.clone()].to_string())
                .selecting(wrapped.start, wrapped.start + content.len()),
        );
    }

    let mut text = String::with_capacity(content.len() + marker.len() * 2);
    text.push_str(marker);
    text.push_str(&source[content.clone()]);
    text.push_str(marker);
    Some(
        Edit::replace(content.clone(), text)
            .selecting(content.start + marker.len(), content.end + marker.len()),
    )
}

/// Inserts a link: the selection becomes its text, and the caret waits inside the
/// empty destination for the URL.
pub(crate) fn insert_link(source: &str, selection: Range<usize>) -> Edit {
    let selection = clamp_range(source, selection);
    if selection.is_empty() {
        let mut edit = Edit::insert(selection.start, "[]()");
        edit.caret = selection.start + 1;
        return edit;
    }

    let text_len = selection.end - selection.start;
    let link = format!("[{}]()", &source[selection.clone()]);
    let mut edit = Edit::replace(selection.clone(), link);
    edit.caret = selection.start + text_len + 3;
    edit
}

/// One line of a list block, and where it and its content land after rewriting.
struct LineMapping {
    old: Range<usize>,
    old_content_start: usize,
    new_content_start: usize,
    new_end: usize,
}

impl LineMapping {
    /// Where `offset` lands, keeping a caret that sat on the old line's content.
    ///
    /// An offset in the old prefix lands after the new one, because the prefix is
    /// what the command rewrote.
    fn map(&self, offset: usize) -> usize {
        if offset <= self.old_content_start {
            return self.new_content_start;
        }
        if offset >= self.old.end {
            return self.new_end;
        }
        self.new_content_start + (offset - self.old_content_start)
    }
}

/// Toggles a list marker on every line the selection touches.
///
/// A block whose lines already carry the requested kind loses its markers, so the
/// same key both enters and leaves the list.
pub(crate) fn toggle_list(
    source: &str,
    selection: Range<usize>,
    kind: ListKind,
) -> Option<Edit> {
    let selection = clamp_range(source, selection);
    let block_start = line_start(source, selection.start);
    let last = if selection.end > selection.start {
        selection.end - 1
    } else {
        selection.end
    };
    let block_end = line_end(source, last);

    let mut lines = Vec::new();
    let mut offset = block_start;
    while offset <= block_end {
        let end = line_end(source, offset);
        lines.push(offset..end);
        offset = end + 1;
    }

    let kind_of = |line: &str| {
        parse_prefix(line)
            .marker
            .as_ref()
            .map(|marker| match marker.kind {
                MarkerKind::Bullet(_) => ListKind::Bullet,
                MarkerKind::Ordered(_) => ListKind::Ordered,
                MarkerKind::Task => ListKind::Bullet,
            })
    };
    let remove = lines
        .iter()
        .all(|line| kind_of(&source[line.clone()]) == Some(kind));

    let mut text = String::new();
    let mut mappings = Vec::with_capacity(lines.len());
    let mut number = 1;
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        let line_text = &source[line.clone()];
        let prefix = parse_prefix(line_text);
        text.push_str(prefix.quote);
        text.push_str(prefix.indent);
        if !remove && !line_text[prefix.len()..].trim().is_empty() {
            match kind {
                ListKind::Bullet => text.push_str("- "),
                ListKind::Ordered => {
                    text.push_str(&format!("{number}. "));
                    number += 1;
                }
            }
        }
        let new_content_start = text.len();
        text.push_str(&line_text[prefix.len()..]);
        mappings.push(LineMapping {
            old: line.clone(),
            old_content_start: line.start + prefix.len(),
            new_content_start,
            new_end: text.len(),
        });
    }

    let map = |offset: usize| {
        mappings
            .iter()
            .find(|mapping| mapping.old.contains(&offset) || offset == mapping.old.end)
            .map_or(text.len(), |mapping| mapping.map(offset))
    };
    let anchor = map(selection.start);
    let head = map(selection.end);
    Some(
        Edit::replace(block_start..block_end, text).selecting(anchor.min(head), head.max(anchor)),
    )
}

/// Sets the heading level of the caret's line, clearing the heading when the line
/// already has that level.
pub(crate) fn set_heading(
    source: &str,
    selection: Range<usize>,
    level: u8,
) -> Option<Edit> {
    if !(1..=6).contains(&level) {
        return None;
    }
    let selection = clamp_range(source, selection);
    let start = line_start(source, selection.start);
    let line = line_text(source, selection.start);
    let prefix = parse_prefix(line);
    let content_start = start + prefix.len();
    let rest = &line[prefix.len()..];
    let existing = heading_end(rest).unwrap_or(0);
    let existing_level = rest.bytes().take_while(|byte| *byte == b'#').count() as u8;
    let replacement = if existing_level == level {
        String::new()
    } else {
        format!("{} ", "#".repeat(level as usize))
    };

    let caret = clamp(source, selection.end);
    let caret = if caret <= content_start + existing {
        content_start + replacement.len()
    } else {
        caret - existing + replacement.len()
    };
    Some(Edit {
        range: content_start..content_start + existing,
        text: replacement,
        caret,
        anchor: None,
    })
}

/// The two entities an edit touches: the buffer's editor and the rendered document.
#[derive(Clone)]
pub(crate) struct EditingTarget {
    pub(crate) editor: Entity<Editor>,
    pub(crate) markdown: Entity<Markdown>,
}

impl EditingTarget {
    /// Whether the buffer behind the rendered document accepts writes.
    pub(crate) fn is_writable(&self, cx: &App) -> bool {
        !self.editor.read(cx).read_only(cx)
    }

    /// The source the document renders, when it is a single buffer.
    pub(crate) fn source(&self, cx: &App) -> Option<String> {
        Some(
            self.editor
                .read(cx)
                .buffer()
                .read(cx)
                .as_singleton()?
                .read(cx)
                .as_rope()
                .to_string(),
        )
    }

    /// Mirrors the caret into the rendered document, which reveals markers and paints it.
    pub(crate) fn set_caret(&self, caret: Option<usize>, cx: &mut App) {
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_editing_caret(caret, cx);
        });
    }

    /// Mirrors a selection into the rendered document, with `head` as its moving end.
    pub(crate) fn set_selection(&self, anchor: usize, head: usize, cx: &mut App) {
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_editing_selection(anchor, head, cx);
        });
    }

    /// The selection head, which is where the editing caret sits.
    pub(crate) fn caret(&self, cx: &App) -> usize {
        self.markdown.read(cx).selection_head()
    }

    /// The selection in source bytes.
    pub(crate) fn selection(&self, cx: &App) -> Range<usize> {
        self.markdown.read(cx).selection_range()
    }

    /// Replaces `edit.range` in the buffer and returns the selection it leaves behind.
    pub(crate) fn apply(&self, edit: Edit, cx: &mut App) -> Range<usize> {
        self.editor.update(cx, |editor, cx| {
            editor.edit(
                [(
                    MultiBufferOffset(edit.range.start)..MultiBufferOffset(edit.range.end),
                    edit.text.as_str(),
                )],
                cx,
            );
        });
        let anchor = edit.anchor.unwrap_or(edit.caret);
        self.set_selection(anchor, edit.caret, cx);
        anchor.min(edit.caret)..anchor.max(edit.caret)
    }

    /// Deletes the rendered selection and returns the caret it leaves behind.
    pub(crate) fn delete_selection(&self, cx: &mut App) -> Option<Range<usize>> {
        let range = self.selection(cx);
        if range.is_empty() {
            return None;
        }
        Some(self.apply(
            Edit {
                caret: range.start,
                range,
                text: String::new(),
                anchor: None,
            },
            cx,
        ))
    }

    /// Runs `command` against the source at `caret`.
    pub(crate) fn run(
        &self,
        caret: usize,
        command: impl FnOnce(&str, usize) -> Option<Edit>,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        let source = self.source(cx)?;
        command(&source, caret).map(|edit| self.apply(edit, cx))
    }

    /// Runs `command` against the source and the current selection.
    pub(crate) fn run_over(
        &self,
        command: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        let source = self.source(cx)?;
        let selection = self.selection(cx);
        command(&source, selection).map(|edit| self.apply(edit, cx))
    }

    /// Moves the selection head by `movement`, keeping `anchor` fixed when extending.
    pub(crate) fn move_to(
        &self,
        anchor: usize,
        movement: CaretMovement,
        extend: bool,
        cx: &mut App,
    ) -> Option<Range<usize>> {
        let source = self.source(cx)?;
        let head = move_caret(&source, self.caret(cx), movement);
        if extend {
            self.set_selection(anchor, head, cx);
        } else {
            self.set_selection(head, head, cx);
        }
        Some(anchor.min(head)..anchor.max(head))
    }
}

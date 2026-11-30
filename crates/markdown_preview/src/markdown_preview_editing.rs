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

/// The indentation one nesting level adds, in spaces.
///
/// CommonMark needs an indented child to be indented at least as far as its parent's
/// marker is wide for the nesting to survive a round trip, and four spaces is what the
/// editor inserts for a tab at the default `tab_size`.
const LIST_INDENT: &str = "    ";

/// One key press expressed against the source.
///
/// `range` is replaced by `text`; `caret` is where the caret lands afterwards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

impl Edit {
    fn insert(at: usize, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            caret: at + text.len(),
            range: at..at,
            text,
        }
    }

    fn replace(range: Range<usize>, text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            caret: range.start + text.len(),
            range,
            text,
        }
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
    })
}

/// Returns the start of the grapheme before `caret`.
fn previous_boundary(source: &str, caret: usize) -> usize {
    source[..caret]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(index, _)| index)
}

/// Returns the end of the grapheme at `caret`.
fn next_boundary(source: &str, caret: usize) -> usize {
    source[caret..]
        .graphemes(true)
        .next()
        .map_or(source.len(), |grapheme| caret + grapheme.len())
}

/// Where a caret movement key takes the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaretMovement {
    Left,
    Right,
    Up,
    Down,
    LineStart,
    LineEnd,
}

/// Returns the caret offset after moving `caret` by `movement`.
///
/// Up and Down keep the column counted in characters, and stop at the document's edges
/// instead of wrapping around them.
pub(crate) fn move_caret(source: &str, caret: usize, movement: CaretMovement) -> usize {
    let caret = clamp(source, caret);
    let start = line_start(source, caret);
    let end = line_end(source, caret);
    match movement {
        CaretMovement::Left => previous_boundary(source, caret),
        CaretMovement::Right => next_boundary(source, caret),
        CaretMovement::LineStart => start,
        CaretMovement::LineEnd => end,
        CaretMovement::Up => {
            if start == 0 {
                return 0;
            }
            let previous_start = line_start(source, start - 1);
            let column = source[start..caret].chars().count();
            previous_start + offset_for_column(&source[previous_start..start - 1], column)
        }
        CaretMovement::Down => {
            if end >= source.len() {
                return source.len();
            }
            let next_start = end + 1;
            let next_end = line_end(source, next_start);
            let column = source[start..caret].chars().count();
            next_start + offset_for_column(&source[next_start..next_end], column)
        }
    }
}

/// Returns the byte offset of the character at `column` in `line`, or the line's length when
/// the line is shorter.
fn offset_for_column(line: &str, column: usize) -> usize {
    line.char_indices()
        .nth(column)
        .map_or(line.len(), |(offset, _)| offset)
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

    /// Replaces `edit.range` in the buffer and returns the caret the edit leaves behind.
    pub(crate) fn apply(&self, edit: Edit, cx: &mut App) -> usize {
        self.editor.update(cx, |editor, cx| {
            editor.edit(
                [(
                    MultiBufferOffset(edit.range.start)..MultiBufferOffset(edit.range.end),
                    edit.text.as_str(),
                )],
                cx,
            );
        });
        self.set_caret(Some(edit.caret), cx);
        edit.caret
    }

    /// Deletes the rendered selection and returns the caret it leaves behind.
    pub(crate) fn delete_selection(&self, cx: &mut App) -> Option<usize> {
        let range = self.markdown.read(cx).selection_range();
        if range.is_empty() {
            return None;
        }
        Some(self.apply(
            Edit {
                caret: range.start,
                range,
                text: String::new(),
            },
            cx,
        ))
    }

    /// Runs `command` against the source at `caret`, returning the new caret.
    pub(crate) fn run(
        &self,
        caret: usize,
        command: impl FnOnce(&str, usize) -> Option<Edit>,
        cx: &mut App,
    ) -> Option<usize> {
        let source = self.source(cx)?;
        command(&source, caret).map(|edit| self.apply(edit, cx))
    }

    /// Moves `caret` by `movement`, returning the new caret.
    pub(crate) fn move_to(
        &self,
        caret: usize,
        movement: CaretMovement,
        cx: &mut App,
    ) -> Option<usize> {
        let source = self.source(cx)?;
        let caret = move_caret(&source, caret, movement);
        self.set_caret(Some(caret), cx);
        Some(caret)
    }
}

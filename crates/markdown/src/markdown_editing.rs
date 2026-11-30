use std::ops::Range;

use gpui::{Hsla, SharedString};

use crate::parser::MarkdownTagEnd;

/// Clamps an editing offset into `source` and back onto a character boundary.
pub(crate) fn clamp_source_offset(source: &str, offset: usize) -> usize {
    source.floor_char_boundary(offset.min(source.len()))
}

/// The source range of the line containing `offset`, excluding its newline.
fn source_line_range(source: &str, offset: usize) -> Range<usize> {
    let start = source[..offset]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let end = source[offset..]
        .find('\n')
        .map_or(source.len(), |newline| offset + newline);
    start..end
}

/// The editing state threaded through one render pass of the Markdown element.
pub(crate) struct EditingRender {
    caret: usize,
    source: SharedString,
    /// Source ranges of the inline elements enclosing the event being rendered.
    inline_stack: Vec<Range<usize>>,
    /// Source range of the caret's line, without its newline.
    caret_line: Range<usize>,
    /// Color used for revealed syntax.
    marker_color: Hsla,
}

impl EditingRender {
    pub(crate) fn new(source: SharedString, caret: usize, marker_color: Hsla) -> Self {
        let caret = clamp_source_offset(&source, caret);
        Self {
            caret_line: source_line_range(&source, caret),
            caret,
            source,
            inline_stack: Vec::new(),
            marker_color,
        }
    }

    pub(crate) fn contains_caret(&self, range: &Range<usize>) -> bool {
        range.start <= self.caret && self.caret <= range.end
    }

    pub(crate) fn marker_color(&self) -> Hsla {
        self.marker_color
    }

    pub(crate) fn push_inline(&mut self, range: Range<usize>) {
        self.inline_stack.push(range);
    }

    pub(crate) fn pop_inline(&mut self) {
        self.inline_stack.pop();
    }

    /// Returns the part of the syntax gap `gap` that should be shown as source
    /// text, or `None` when it stays hidden.
    ///
    /// Only the caret's own line is ever revealed. Inside an inline element the
    /// markers are revealed while the caret is within that element; between
    /// inline elements they are revealed unconditionally, which makes block
    /// markers such as `#` and `-` follow the caret line by line.
    pub(crate) fn revealed_gap(&self, gap: Range<usize>) -> Option<Range<usize>> {
        let start = gap.start.max(self.caret_line.start);
        let end = gap.end.min(self.caret_line.end);
        if start >= end {
            return None;
        }
        if !self.inline_stack.is_empty()
            && !self
                .inline_stack
                .iter()
                .any(|range| self.contains_caret(range))
        {
            return None;
        }
        Some(start..end)
    }

    pub(crate) fn text(&self, range: Range<usize>) -> &str {
        self.source.get(range).unwrap_or("")
    }
}

/// A block rendered as raw source while the caret is inside it.
#[derive(Clone, Copy)]
pub(crate) enum RawBlock {
    CodeBlock,
    MathParagraph,
    Table,
    HtmlBlock,
    Metadata,
}

impl RawBlock {
    pub(crate) fn matches_end(self, tag: &MarkdownTagEnd) -> bool {
        matches!(
            (self, tag),
            (Self::CodeBlock, MarkdownTagEnd::CodeBlock)
                | (Self::MathParagraph, MarkdownTagEnd::Paragraph)
                | (Self::Table, MarkdownTagEnd::Table)
                | (Self::HtmlBlock, MarkdownTagEnd::HtmlBlock)
                | (Self::Metadata, MarkdownTagEnd::MetadataBlock(_))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clamp_source_offset() {
        let source = "a√b";
        assert_eq!(clamp_source_offset(source, 0), 0);
        assert_eq!(
            clamp_source_offset(source, 2),
            1,
            "offsets inside a character must snap back to its start"
        );
        assert_eq!(clamp_source_offset(source, 1), 1);
        assert_eq!(clamp_source_offset(source, 4), 4);
        assert_eq!(
            clamp_source_offset(source, 99),
            source.len(),
            "offsets past the source must clamp to its length"
        );
    }

    #[test]
    fn test_source_line_range() {
        let source = "one\ntwo\n\nthree";
        assert_eq!(source_line_range(source, 0), 0..3);
        assert_eq!(
            source_line_range(source, 3),
            0..3,
            "a newline ends its line"
        );
        assert_eq!(source_line_range(source, 5), 4..7);
        assert_eq!(
            source_line_range(source, 8),
            8..8,
            "an empty line has an empty range"
        );
        assert_eq!(
            source_line_range(source, source.len()),
            9..14,
            "the end of the source is the end of the last line"
        );
    }

    #[test]
    fn test_revealed_gap_follows_caret_line_and_inline_span() {
        let source = "**bold** text\n\n# head";
        let mut editing = EditingRender::new(source.into(), 3, Hsla::default());
        assert_eq!(
            editing.revealed_gap(0..2),
            Some(0..2),
            "without an inline element the gap on the caret's line is revealed"
        );
        assert_eq!(
            editing.revealed_gap(14..16),
            None,
            "a gap on another line stays hidden"
        );

        editing.push_inline(0..8);
        assert_eq!(
            editing.revealed_gap(0..2),
            Some(0..2),
            "the caret inside `**bold**` reveals its markers"
        );

        let mut editing = EditingRender::new(source.into(), 16, Hsla::default());
        editing.push_inline(0..8);
        assert_eq!(
            editing.revealed_gap(0..2),
            None,
            "an inline element that does not contain the caret stays hidden"
        );
        editing.pop_inline();
        assert_eq!(
            editing.revealed_gap(15..17),
            Some(15..17),
            "block markers on the caret's line are revealed"
        );
    }

    #[test]
    fn test_revealed_gap_checks_every_enclosing_inline_element() {
        let source = "**[link](target)** tail";
        let mut editing = EditingRender::new(source.into(), 5, Hsla::default());
        editing.push_inline(0..17);
        editing.push_inline(2..16);
        assert_eq!(
            editing.revealed_gap(0..2),
            Some(0..2),
            "the caret inside the link still reveals the surrounding strong markers"
        );
    }
}

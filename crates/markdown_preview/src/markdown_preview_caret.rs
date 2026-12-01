//! Caret movement over the markdown the preview renders.
//!
//! Every movement reads the raw source around the caret instead of the parse
//! result, because a reparse lags behind typing and the caret must move through
//! text that does not parse yet. Graphemes decide left and right so a combining
//! mark or a flag is one step, and words follow the same boundaries the rest of
//! the editor uses.

use unicode_segmentation::UnicodeSegmentation;

use crate::markdown_preview_editing::{clamp, line_end, line_start};

/// Where a caret movement key takes the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaretMovement {
    Left,
    Right,
    WordLeft,
    WordRight,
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
        CaretMovement::WordLeft => previous_word_boundary(source, caret),
        CaretMovement::WordRight => next_word_boundary(source, caret),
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

/// Returns the start of the grapheme before `caret`.
pub(crate) fn previous_boundary(source: &str, caret: usize) -> usize {
    source[..caret]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(index, _)| index)
}

/// Returns the end of the grapheme at `caret`.
pub(crate) fn next_boundary(source: &str, caret: usize) -> usize {
    source[caret..]
        .graphemes(true)
        .next()
        .map_or(source.len(), |grapheme| caret + grapheme.len())
}

/// Returns the start of the word before `caret`, skipping the whitespace before it.
fn previous_word_boundary(source: &str, caret: usize) -> usize {
    source[..caret]
        .split_word_bound_indices()
        .rev()
        .find(|(index, word)| !word.trim().is_empty() && *index < caret)
        .map_or(0, |(index, _)| index)
}

/// Returns the end of the word at or after `caret`.
fn next_word_boundary(source: &str, caret: usize) -> usize {
    source[caret..]
        .split_word_bound_indices()
        .find(|(_, word)| !word.trim().is_empty())
        .map_or(source.len(), |(index, word)| caret + index + word.len())
}

/// Returns the byte offset of the character at `column` in `line`, or the line's length when
/// the line is shorter.
fn offset_for_column(line: &str, column: usize) -> usize {
    line.char_indices()
        .nth(column)
        .map_or(line.len(), |(offset, _)| offset)
}

#[cfg(test)]
mod tests {
    use super::{CaretMovement, move_caret};

    #[test]
    fn word_movement_stops_at_word_boundaries() {
        let source = "one two three";
        assert_eq!(move_caret(source, 0, CaretMovement::WordRight), 3);
        assert_eq!(
            move_caret(source, 3, CaretMovement::WordRight),
            7,
            "trailing whitespace belongs to the step"
        );
        assert_eq!(move_caret(source, 13, CaretMovement::WordLeft), 8);
        assert_eq!(move_caret(source, 8, CaretMovement::WordLeft), 4);
        assert_eq!(
            move_caret(source, 0, CaretMovement::WordLeft),
            0,
            "the first word has nothing before it"
        );
        assert_eq!(
            move_caret(source, 13, CaretMovement::WordRight),
            13,
            "the last word has nothing after it"
        );
    }

    #[test]
    fn vertical_movement_keeps_the_column() {
        let source = "abcdef\nab\nabcdef";
        assert_eq!(
            move_caret(source, 4, CaretMovement::Down),
            9,
            "the column clamps to a shorter line"
        );
        assert_eq!(
            move_caret(source, 9, CaretMovement::Up),
            2,
            "coming back holds the column the short line allowed"
        );
        assert_eq!(move_caret(source, 0, CaretMovement::Up), 0);
        assert_eq!(move_caret(source, 16, CaretMovement::Down), 16);
    }

    #[test]
    fn horizontal_movement_steps_by_grapheme() {
        let source = "a👍🏽b";
        assert_eq!(move_caret(source, 0, CaretMovement::Right), 1);
        assert_eq!(
            move_caret(source, 1, CaretMovement::Right),
            source.len() - 1
        );
        assert_eq!(
            move_caret(source, source.len(), CaretMovement::Left),
            source.len() - 1
        );
    }

    #[test]
    fn movement_clamps_to_the_document() {
        let source = "abc";
        assert_eq!(move_caret(source, 99, CaretMovement::Left), 2);
        assert_eq!(move_caret(source, 99, CaretMovement::Right), 3);
        assert_eq!(move_caret(source, 99, CaretMovement::LineEnd), 3);
    }
}

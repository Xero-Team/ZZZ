//! The edits that keep a blank line's indentation when on-type formatting runs.
//!
//! A language server that answers an on-type request with a newline usually
//! repeats the previous line's indentation. When the cursor sits on a line that
//! is still empty, that indentation has to be dropped instead of left behind,
//! which takes a translation of the whole edit set onto the line's rows.

use std::{ops::Range, sync::Arc};

use language::{Anchor, Bias, PointUtf16, Unclipped};
use text::ToOffset as _;

use super::LocalLspStore;

impl LocalLspStore {
    pub(super) fn cursor_line_edits(
        snapshot: &text::BufferSnapshot,
        lsp_edits: &mut Vec<(Range<Unclipped<PointUtf16>>, String)>,
        cursor: PointUtf16,
    ) -> Option<Vec<(Range<Anchor>, Arc<str>)>> {
        let cursor = snapshot.clip_point_utf16(Unclipped(cursor), Bias::Left);
        let line_end = |row: u32| {
            snapshot.clip_point_utf16(Unclipped(PointUtf16::new(row, u32::MAX)), Bias::Left)
        };
        let line_start = PointUtf16::new(cursor.row, 0);
        if !snapshot
            .text_for_range(line_start..line_end(cursor.row))
            .flat_map(str::chars)
            .all(char::is_whitespace)
        {
            return None;
        }

        let ranges = lsp_edits
            .iter()
            .map(|(range, _)| {
                snapshot.clip_point_utf16(range.start, Bias::Left)
                    ..snapshot.clip_point_utf16(range.end, Bias::Left)
            })
            .collect::<Vec<_>>();
        let touches_cursor =
            |range: &Range<PointUtf16>| range.start <= cursor && cursor <= range.end;
        let cursor_first = ranges.iter().position(touches_cursor)?;
        let cursor_last = ranges.iter().rposition(touches_cursor)?;
        let merges_with = |previous_end: PointUtf16, next_start: PointUtf16| {
            next_start <= previous_end
                || next_start.row == previous_end.row + 1
                    && next_start.column == 0
                    && previous_end == line_end(previous_end.row)
        };
        let mut first = cursor_first;
        while first > 0 && merges_with(ranges[first - 1].end, ranges[first].start) {
            first -= 1;
        }
        let mut last = cursor_last;
        while last + 1 < ranges.len() && merges_with(ranges[last].end, ranges[last + 1].start) {
            last += 1;
        }
        if ranges[cursor_first].start == cursor && ranges[last].end.row == cursor.row {
            return None;
        }

        let touches_rows = |range: &Range<PointUtf16>, first_row: u32, last_row: u32| {
            let rows_start = PointUtf16::new(first_row, 0);
            let rows_end = line_end(last_row);
            if range.is_empty() {
                rows_start <= range.start && range.start <= rows_end
            } else {
                range.start <= rows_end && range.end >= rows_start
            }
        };
        let mut window_first = first;
        let mut window_last = last;
        let mut first_row = cursor.row.min(ranges[first].start.row);
        let mut last_row = cursor.row.max(ranges[last].end.row);
        loop {
            if window_first > 0 && touches_rows(&ranges[window_first - 1], first_row, last_row) {
                window_first -= 1;
            } else if window_last + 1 < ranges.len()
                && touches_rows(&ranges[window_last + 1], first_row, last_row)
            {
                window_last += 1;
            } else {
                break;
            }
            for range in [&ranges[window_first], &ranges[window_last]] {
                first_row = first_row.min(range.start.row);
                last_row = last_row.max(range.end.row);
            }
        }

        let rows_start = PointUtf16::new(first_row, 0);
        let rows_offset = rows_start.to_offset(snapshot);
        let old_offset = |point: PointUtf16| point.to_offset(snapshot) - rows_offset;
        let old_text = snapshot
            .text_for_range(rows_start..line_end(last_row))
            .collect::<String>();
        let mut new_text = String::new();
        let mut new_ranges = Vec::new();
        let mut position = rows_start;
        for (range, (_, text)) in ranges[window_first..=window_last]
            .iter()
            .zip(&lsp_edits[window_first..=window_last])
        {
            if range.start < position {
                return None;
            }
            new_text.extend(snapshot.text_for_range(position..range.start));
            new_ranges.push(new_text.len()..new_text.len() + text.len());
            new_text.push_str(text);
            position = range.end;
        }
        new_text.extend(snapshot.text_for_range(position..line_end(last_row)));
        let old_range = |first: usize, last: usize| {
            old_offset(ranges[first].start)..old_offset(ranges[last].end)
        };
        let new_range = |first: usize, last: usize| {
            new_ranges[first - window_first].start..new_ranges[last - window_first].end
        };

        let old_cursor = old_offset(cursor);
        let old_line_start = old_offset(line_start);
        let old_line_end = old_offset(line_end(cursor.row));
        let cursor_row = |first: usize, last: usize| {
            let old_edits = old_range(first, last);
            let new_edits = new_range(first, last);
            if !old_text[old_edits.clone()]
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .eq(new_text[new_edits.clone()]
                    .chars()
                    .filter(|ch| !ch.is_whitespace()))
            {
                return None;
            }

            let old_gap_start = old_text[old_edits.start..old_cursor]
                .char_indices()
                .rev()
                .find(|(_, ch)| !ch.is_whitespace())
                .map_or(old_edits.start, |(ix, ch)| {
                    old_edits.start + ix + ch.len_utf8()
                });
            let old_gap_end = old_text[old_cursor..old_edits.end]
                .find(|ch: char| !ch.is_whitespace())
                .map_or(old_edits.end, |ix| old_cursor + ix);
            let new_gap_start = match old_text[old_edits.start..old_gap_start]
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .count()
                .checked_sub(1)
            {
                None => new_edits.start,
                Some(last_code_ix) => new_text[new_edits.clone()]
                    .char_indices()
                    .filter(|(_, ch)| !ch.is_whitespace())
                    .nth(last_code_ix)
                    .map(|(ix, ch)| new_edits.start + ix + ch.len_utf8())?,
            };
            let new_gap_end = new_text[new_gap_start..new_edits.end]
                .find(|ch: char| !ch.is_whitespace())
                .map_or(new_edits.end, |ix| new_gap_start + ix);

            let old_segments = Self::gap_segments(&old_text, old_gap_start..old_gap_end);
            let new_segments = Self::gap_segments(&new_text, new_gap_start..new_gap_end);
            let breaks_before = old_text[old_gap_start..old_cursor].matches('\n').count();
            let breaks_after = old_segments.len() - 1 - breaks_before;
            let new_breaks = new_segments.len() - 1;
            let start_pinned = old_gap_start > old_line_start;
            let end_pinned = old_gap_end < old_line_end;
            let new_segment_ix = if new_breaks == breaks_before + breaks_after {
                breaks_before
            } else if start_pinned && !end_pinned {
                0
            } else if end_pinned && !start_pinned {
                new_breaks
            } else {
                let old_rows = old_segments
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, segment)| Some((ix, Self::blank_row(&old_text, segment)?)))
                    .collect::<Vec<_>>();
                let new_rows = new_segments
                    .iter()
                    .enumerate()
                    .filter_map(|(ix, segment)| Some((ix, Self::blank_row(&new_text, segment)?)))
                    .collect::<Vec<_>>();
                let cursor_row_ix = old_rows.iter().position(|(ix, _)| *ix == breaks_before)?;
                let mut indented_rows = new_rows.iter().filter(|(_, row)| !row.is_empty());
                match (indented_rows.next(), indented_rows.next()) {
                    (None, _) => {
                        new_rows
                            .get(cursor_row_ix.min(new_rows.len().checked_sub(1)?))?
                            .0
                    }
                    (Some((ix, _)), None)
                        if new_rows.len() == 1
                            || old_rows
                                .iter()
                                .all(|(ix, row)| *ix == breaks_before || row.is_empty()) =>
                    {
                        *ix
                    }
                    (Some(_), _) => return Some(None),
                }
            };
            Some(Some(Self::blank_row(
                &new_text,
                &new_segments[new_segment_ix],
            )?))
        };
        let new_line = cursor_row(cursor_first, cursor_last)
            .or_else(|| cursor_row(first, last))
            .flatten()?;
        let keep_indent = new_line.is_empty();

        let old_group = old_range(first, last);
        let new_group = new_range(first, last);
        let base_edits = if ranges[first].start.row == ranges[last].end.row {
            Vec::from([(0..old_group.len(), Arc::from(&new_text[new_group.clone()]))])
        } else {
            language::text_diff(&old_text[old_group.clone()], &new_text[new_group.clone()])
        };
        let cursor_in_group = old_cursor - old_group.start;
        let mut old_position = 0;
        let mut new_position = new_group.start;
        let mut base_cursor = None;
        for (range, text) in &base_edits {
            if range.start > cursor_in_group {
                break;
            }
            new_position += range.start - old_position + text.len();
            old_position = range.end;
            if range.end > cursor_in_group {
                base_cursor = Some(new_position);
                break;
            }
        }
        let base_cursor =
            base_cursor.unwrap_or_else(|| new_position + cursor_in_group - old_position);
        if (new_line.start..=new_line.end).contains(&base_cursor)
            && (!keep_indent || old_line_start == old_cursor)
        {
            return None;
        }

        let old_row = old_group.start.max(old_line_start)..old_group.end.min(old_line_end);
        let new_row = new_group.start.max(new_line.start)..new_group.end.min(new_line.end);

        let diff = |old: Range<usize>, new: Range<usize>| {
            language::text_diff(&old_text[old.clone()], &new_text[new])
                .into_iter()
                .map(move |(range, text)| (old.start + range.start..old.start + range.end, text))
        };
        let mut edits = Vec::new();
        let old_before = old_group.start..old_row.start;
        let new_before = new_group.start..new_row.start;
        if old_before.is_empty() || new_before.is_empty() {
            edits.extend(diff(old_before, new_before));
        } else {
            edits.extend(diff(
                old_before.start..old_before.end - 1,
                new_before.start..new_before.end - 1,
            ));
            if let Some((range, text)) = edits.last_mut()
                && *range == (old_before.end - 1..old_before.end - 1)
                && let Some(rows) = text.strip_prefix('\n')
            {
                *text = Arc::from(format!("{rows}\n"));
                *range = old_before.end..old_before.end;
            }
        }
        if !keep_indent {
            edits.extend(diff(old_row.start..old_cursor, new_row.clone()));
        }
        if old_cursor < old_row.end {
            edits.push((old_cursor..old_row.end, Arc::from("")));
        }
        let old_after = old_row.end..old_group.end;
        let new_after = new_row.end..new_group.end;
        if old_after.is_empty() && !new_after.is_empty() {
            if old_cursor < old_line_end || cursor.row == snapshot.max_point_utf16().row {
                return None;
            }
            let mut tail = String::from(&new_text[new_after.start + 1..new_after.end]);
            tail.push('\n');
            edits.push((old_line_end + 1..old_line_end + 1, Arc::from(tail)));
        } else {
            edits.extend(diff(old_after, new_after));
        }

        let line_breaks = (first..last)
            .filter(|&ix| ranges[ix].end < ranges[ix + 1].start)
            .map(|ix| old_offset(ranges[ix].end))
            .collect::<Vec<_>>();
        let base_rewrites = |offset: usize| {
            let ix = base_edits.partition_point(|(range, _)| old_group.start + range.end <= offset);
            base_edits
                .get(ix)
                .is_some_and(|(range, _)| old_group.start + range.start <= offset)
        };
        if edits.iter().any(|(range, _)| {
            line_breaks.iter().any(|offset| range.contains(offset))
                || old_text
                    .get(range.clone())
                    .unwrap_or_default()
                    .char_indices()
                    .any(|(ix, ch)| !ch.is_whitespace() && !base_rewrites(range.start + ix))
        }) {
            return None;
        }
        let edits = edits
            .into_iter()
            .map(|(range, text)| {
                let start = snapshot.anchor_after(rows_offset + range.start);
                let end = if range.is_empty() {
                    start
                } else {
                    snapshot.anchor_before(rows_offset + range.end)
                };
                (start..end, text)
            })
            .collect();
        lsp_edits.drain(first..=last);
        Some(edits)
    }

    fn gap_segments(text: &str, gap: Range<usize>) -> Vec<Range<usize>> {
        let mut segments = Vec::new();
        let mut start = gap.start;
        for (ix, _) in text[gap.clone()].match_indices('\n') {
            segments.push(start..gap.start + ix);
            start = gap.start + ix + 1;
        }
        segments.push(start..gap.end);
        segments
    }

    fn blank_row(text: &str, segment: &Range<usize>) -> Option<Range<usize>> {
        let start = text[..segment.start].rfind('\n').map_or(0, |ix| ix + 1);
        let end = text[segment.end..]
            .find('\n')
            .map_or(text.len(), |ix| segment.end + ix);
        text[start..end]
            .chars()
            .all(char::is_whitespace)
            .then_some(start..end)
    }
}

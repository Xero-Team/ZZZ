//! Query matching for the archive and thread lists.
//!
//! Both lists filter on a session title and on the last component of a working
//! directory, so the two matchers live together instead of inside either view.

use crate::thread_metadata_store::ThreadMetadata;

/// Positions in `candidate` that `query` matches, or `None` when it does not.
///
/// The match is case-insensitive and has to cover a contiguous window as wide as
/// the query, which keeps the highlighted positions meaningful in a list row.
pub fn fuzzy_match_positions(query: &str, candidate: &str) -> Option<Vec<usize>> {
    let query_chars: Vec<char> = query.chars().collect();
    if query_chars.is_empty() {
        return Some(Vec::new());
    }

    let candidate_chars: Vec<(usize, char)> = candidate.char_indices().collect();
    let window_count = candidate_chars.len().checked_sub(query_chars.len() - 1)?;

    'outer: for window_start in 0..window_count {
        for (qi, &query_char) in query_chars.iter().enumerate() {
            let (_, cand_char) = candidate_chars[window_start + qi];
            if !cand_char.eq_ignore_ascii_case(&query_char) {
                continue 'outer;
            }
        }
        return Some(
            (0..query_chars.len())
                .map(|qi| candidate_chars[window_start + qi].0)
                .collect(),
        );
    }

    None
}

/// Matches `query` against a thread's title, then against its directory names.
///
/// A directory hit returns no positions: the highlight belongs to the title, and
/// the caller renders the row anyway.
pub(crate) fn archive_match_positions(
    query: &str,
    session: &ThreadMetadata,
    default_title: &str,
) -> Option<Vec<usize>> {
    if query.is_empty() {
        return Some(Vec::new());
    }

    let title = session
        .title
        .as_ref()
        .map_or(default_title, |title| title.as_ref());

    if let Some(positions) = fuzzy_match_positions(query, title) {
        return Some(positions);
    }

    let worktree_matched = session.folder_paths().paths().iter().any(|path| {
        path.as_path()
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| fuzzy_match_positions(query, name).is_some())
    });

    worktree_matched.then(Vec::new)
}

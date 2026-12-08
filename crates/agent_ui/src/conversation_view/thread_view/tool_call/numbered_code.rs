//! `cat -n`-style numbered output, as agents report file reads.

/// `cat -n`-style numbered code block, already stripped of its line-number
/// prefixes and ready to render. Line numbers are guaranteed to be contiguous
/// starting at `first_number`, so we only store the first number and the line
/// count rather than allocating a per-line `Vec`.
///
/// `before` and `after` hold the lines an agent wrapped the numbered code in —
/// OpenCode prefixes the file's path and line range and notes when the file has
/// more lines — so those stay outside the code block instead of being
/// highlighted as if they were source.
pub(super) struct ParsedCatNumberedCode {
    pub(super) code: String,
    pub(super) first_number: u32,
    pub(super) line_count: usize,
    pub(super) before: String,
    pub(super) after: String,
}

pub(super) fn parse_cat_numbered_markdown_code_block(
    markdown: &str,
) -> Option<ParsedCatNumberedCode> {
    parse_cat_numbered_code(fenced_code_block_content(markdown)?)
}

/// Content of the first fenced code block in `markdown`.
///
/// Agents put their own text around read output — OpenCode appends a note when
/// the file has more lines — so the block is located rather than required to
/// span the whole message.
pub(super) fn fenced_code_block_content(markdown: &str) -> Option<&str> {
    let fence_start = markdown.find("```")?;
    let fence_len = markdown
        .get(fence_start..)?
        .bytes()
        .take_while(|byte| *byte == b'`')
        .count();
    let fence_end = fence_start.checked_add(fence_len)?;
    let fence = markdown.get(fence_start..fence_end)?;

    let after_opening_fence = markdown.get(fence_end..)?;
    let tag_end = after_opening_fence.find('\n')?;
    let code_start = fence_end.checked_add(tag_end)?.checked_add(1)?;
    let code = markdown.get(code_start..)?;

    let closing_fence = format!("\n{fence}");
    code.split_once(&closing_fence).map(|(code, _)| code)
}

/// Walks `code` exactly once: for each line it validates and strips the
/// `NNN<separator>` prefix, then pushes the line's content into the accumulating
/// code buffer (with `\n` between lines, no trailing newline). Verifies that the
/// line numbers form a contiguous, increasing sequence.
///
/// Lines before the first numbered line, and everything after the numbered run
/// ends, are kept in `before` and `after`: agents put their own prose there, and
/// it is not source code to be highlighted.
pub(super) fn parse_cat_numbered_code(code: &str) -> Option<ParsedCatNumberedCode> {
    if code.is_empty() {
        return None;
    }

    let mut parsed_code = String::with_capacity(code.len());
    let mut before = String::new();
    let mut after = String::new();
    let mut first_number = None;
    let mut expected_number: Option<u32> = None;
    let mut code_line_count = 0;
    let mut before_line_count = 0;
    let mut after_line_count = 0;
    let mut numbered_run_ended = false;

    for raw_line in code.split_inclusive('\n') {
        let line = strip_line_ending(raw_line);

        if !numbered_run_ended {
            match parse_cat_numbered_line(line) {
                Some((number, text)) => {
                    let continues = match expected_number {
                        Some(expected) => number == expected,
                        None => first_number.is_none(),
                    };
                    if !continues {
                        return None;
                    }
                    if code_line_count > 0 {
                        parsed_code.push('\n');
                    }
                    parsed_code.push_str(text);
                    code_line_count += 1;
                    first_number.get_or_insert(number);
                    expected_number = number.checked_add(1);
                    continue;
                }
                None if first_number.is_some() => numbered_run_ended = true,
                None => {
                    if before_line_count > 0 {
                        before.push('\n');
                    }
                    before.push_str(line);
                    before_line_count += 1;
                    continue;
                }
            }
        }

        if after_line_count > 0 {
            after.push('\n');
        }
        after.push_str(line);
        after_line_count += 1;
    }

    Some(ParsedCatNumberedCode {
        code: parsed_code,
        first_number: first_number?,
        line_count: code_line_count,
        before: before.trim_matches('\n').to_string(),
        after: after.trim_matches('\n').to_string(),
    })
}

pub(super) fn strip_line_ending(line: &str) -> &str {
    let without_lf = line.trim_suffix('\n');
    without_lf.trim_suffix('\r')
}

/// Separators that agents put between a line number and the line's content.
///
/// Zed's own read tool pads the number with spaces and ends it with a tab.
/// Agents that follow `grep -n` — OpenCode returns `${line}: ${content}` —
/// use a colon, and some use a pipe or an arrow. A single space after a
/// punctuation separator belongs to the separator; any further leading
/// whitespace is the line's own indentation.
pub(super) const LINE_NUMBER_SEPARATORS: [&str; 7] = ["\t", ": ", ":", "| ", "|", "→ ", "→"];

pub(super) fn parse_cat_numbered_line(line: &str) -> Option<(u32, &str)> {
    let number_end = line
        .bytes()
        .take_while(|byte| *byte == b' ' || byte.is_ascii_digit())
        .count();
    let number = line.get(..number_end)?.trim();
    if number.is_empty() {
        return None;
    }

    let rest = line.get(number_end..)?;
    let content = LINE_NUMBER_SEPARATORS
        .iter()
        .find_map(|separator| rest.strip_prefix(*separator))?;

    Some((number.parse().ok()?, content))
}

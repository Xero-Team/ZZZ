//! Requires every `unsafe` item to say which invariant it relies on.
//!
//! `.rules` asks for a `// SAFETY:` argument on every `unsafe` block and
//! `unsafe fn`, because the comment is the only record of the reasoning a
//! reviewer has to agree with. Nothing enforced that half of the rule:
//! `unsafe-surface` only checks which crates may contain `unsafe` at all, and
//! `clippy::missing_safety_doc` only sees the public `unsafe fn` signature. A
//! crate could add a hundred uncommented blocks and every gate stayed green.
//!
//! Blocks that predate the rule are listed in `unsafe_safety_baseline.tsv` as
//! one `path<TAB>count` row per file. The baseline is shrink-only and exact: a
//! file whose undocumented count rises fails, and so does a row that no longer
//! matches, so documenting a block requires lowering the number in the same
//! change instead of leaving a stale allowance behind.
//!
//! A block counts as documented when a `// SAFETY:` comment sits on the same
//! line, or in the comment run directly above it. The run may cross
//! continuation lines (`let layout =` / `unsafe {`), because that is how the
//! tree already writes the paired cases in `crates/gpui/src/arena.rs`. An
//! `unsafe fn` also accepts a `# Safety` doc section, which is the interface
//! contract `clippy::missing_safety_doc` already requires.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};

/// Undocumented `unsafe` items that predate the rule, as `path<TAB>count` rows.
const BASELINE: &str = include_str!("unsafe_safety_baseline.tsv");

const BASELINE_PATH: &str = "tooling/xtask/src/tasks/check/unsafe_safety_baseline.tsv";

/// Vendored sources are not workspace code, and `target/` is build output.
const EXCLUDED_FRAGMENTS: &[&str] = &["/vendor/", "/target/"];

pub fn check() -> Result<()> {
    check_at(&super::Repo::discover()?)
}

/// The gate, rooted at an injected repository.
pub fn check_at(repo: &super::Repo) -> Result<()> {
    let baseline = super::count_baseline::parse(BASELINE, BASELINE_PATH)?;
    let mut undocumented = BTreeMap::new();

    for path in repo.tracked("*.rs")? {
        let relative = path.to_string_lossy().replace('\\', "/");
        if EXCLUDED_FRAGMENTS
            .iter()
            .any(|fragment| relative.contains(fragment))
            || relative.starts_with("vendor/")
        {
            continue;
        }
        let source = repo
            .read(&relative)
            .with_context(|| format!("failed to read {relative}"))?;
        let count = undocumented_items(&source);
        if count > 0 {
            undocumented.insert(relative, count);
        }
    }

    let failures = super::count_baseline::compare(
        BASELINE_PATH,
        &baseline,
        &undocumented,
        "undocumented `unsafe` items",
        "add a `// SAFETY:` argument to each new one, and lower the row by the number you documented",
    );

    if failures.is_empty() {
        return Ok(());
    }
    bail!(
        "every `unsafe` item needs a `// SAFETY:` comment naming the invariant it relies on:\n{}",
        failures.join("\n")
    )
}

/// The number of `unsafe` items in `source` with no `// SAFETY:` argument.
fn undocumented_items(source: &str) -> usize {
    let original: Vec<&str> = source.lines().collect();
    let code = mask_comments(&super::literals::mask(source));
    let mut count = 0;
    for (index, line) in code.lines().enumerate() {
        for kind in unsafe_items(line) {
            if !is_documented(&original, index, kind) {
                count += 1;
            }
        }
    }
    count
}

/// The `unsafe` items that begin on one line.
fn unsafe_items(masked_line: &str) -> Vec<Kind> {
    let mut kinds = Vec::new();
    let mut search_from = 0;
    while let Some(offset) = masked_line[search_from..].find("unsafe") {
        let start = search_from + offset;
        let end = start + "unsafe".len();
        if is_word_boundary(masked_line, start, end)
            && let Some(kind) = item_kind(masked_line[end..].trim_start())
        {
            kinds.push(kind);
        }
        search_from = end;
    }
    kinds
}

fn is_word_boundary(line: &str, start: usize, end: usize) -> bool {
    let before_is_identifier = line[..start]
        .chars()
        .next_back()
        .is_some_and(is_identifier_character);
    let after_is_identifier = line[end..]
        .chars()
        .next()
        .is_some_and(is_identifier_character);
    !before_is_identifier && !after_is_identifier
}

/// Classifies what follows the keyword. An attribute such as
/// `#[unsafe(no_mangle)]` is not an item: its `(` is deliberately rejected.
fn item_kind(after: &str) -> Option<Kind> {
    if after.starts_with('(') {
        return None;
    }
    if after.starts_with('{') {
        return Some(Kind::Block);
    }
    for (keyword, kind) in [
        ("fn", Kind::Function),
        ("impl", Kind::Block),
        ("extern", Kind::Block),
        ("trait", Kind::Block),
    ] {
        if let Some(rest) = after.strip_prefix(keyword)
            && rest
                .chars()
                .next()
                .is_none_or(|c| !is_identifier_character(c))
        {
            return Some(kind);
        }
    }
    None
}

fn is_documented(lines: &[&str], index: usize, kind: Kind) -> bool {
    if lines[index].contains("SAFETY") {
        return true;
    }
    if has_safety_comment_above(lines, index) {
        return true;
    }
    kind == Kind::Function && has_safety_section(lines, index)
}

/// Walks up from the item over the comment run that belongs to it.
///
/// Continuation lines are crossed so `let layout =` on the line between the
/// comment and the block does not hide the argument. A blank line, a closed
/// statement, or a new block ends the run.
fn has_safety_comment_above(lines: &[&str], index: usize) -> bool {
    let mut cursor = index;
    while cursor > 0 {
        let previous = lines[cursor - 1].trim();
        if is_comment(previous) {
            if previous.contains("SAFETY") {
                return true;
            }
            cursor -= 1;
            continue;
        }
        if is_continuation(previous) {
            cursor -= 1;
            continue;
        }
        break;
    }
    false
}

/// Whether an `unsafe fn` carries the `# Safety` doc section that documents the
/// contract its callers must uphold.
fn has_safety_section(lines: &[&str], index: usize) -> bool {
    let mut cursor = index;
    while cursor > 0 {
        let previous = lines[cursor - 1].trim();
        if previous.starts_with("///") || previous.starts_with("//!") || previous.starts_with("#[")
        {
            if previous.contains("Safety") {
                return true;
            }
            cursor -= 1;
            continue;
        }
        break;
    }
    false
}

fn is_comment(line: &str) -> bool {
    line.starts_with("//") || line.starts_with("/*") || line.starts_with('*')
}

/// Whether a line ends in a way that continues the statement on the next line.
fn is_continuation(line: &str) -> bool {
    line.chars().next_back().is_some_and(|c| {
        matches!(
            c,
            '=' | '(' | ',' | '+' | '-' | '&' | '|' | '.' | ':' | '<' | '['
        )
    })
}

fn is_identifier_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// Blanks out `//` and `/* */` comment text while keeping every newline.
///
/// Rust block comments nest, and a string literal can contain `//`, so this
/// runs on text whose literals are already masked. Line structure survives, so
/// a line index in the result is the same line index in the original.
fn mask_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut masked = bytes.to_vec();
    let mut index = 0;
    let mut block_depth = 0usize;
    let mut in_line_comment = false;

    while index < bytes.len() {
        let byte = bytes[index];
        if in_line_comment {
            if byte == b'\n' {
                in_line_comment = false;
            } else {
                masked[index] = b' ';
            }
            index += 1;
            continue;
        }
        if block_depth > 0 {
            if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
                block_depth += 1;
                masked[index] = b' ';
                masked[index + 1] = b' ';
                index += 2;
                continue;
            }
            if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                block_depth -= 1;
                masked[index] = b' ';
                masked[index + 1] = b' ';
                index += 2;
                continue;
            }
            if byte != b'\n' && byte != b'\r' {
                masked[index] = b' ';
            }
            index += 1;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            in_line_comment = true;
            masked[index] = b' ';
            masked[index + 1] = b' ';
            index += 2;
            continue;
        }
        if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
            block_depth = 1;
            masked[index] = b' ';
            masked[index + 1] = b' ';
            index += 2;
            continue;
        }
        index += 1;
    }
    String::from_utf8(masked)
        .expect("masking only replaces comment bytes with spaces, which cannot break UTF-8")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Block,
    Function,
}

#[cfg(test)]
mod tests {
    use super::{Kind, item_kind, undocumented_items};

    #[test]
    fn a_block_with_a_safety_comment_above_is_documented() {
        assert_eq!(
            undocumented_items("// SAFETY: the pointer came from Box::into_raw.\nunsafe { *ptr };"),
            0
        );
    }

    #[test]
    fn a_block_without_a_comment_is_counted() {
        assert_eq!(undocumented_items("unsafe { *ptr };"), 1);
    }

    #[test]
    fn a_safety_comment_on_the_same_line_is_documented() {
        assert_eq!(
            undocumented_items(
                "let value = unsafe { libc::getuid() }; // SAFETY: no preconditions"
            ),
            0
        );
    }

    #[test]
    fn a_continuation_line_does_not_hide_the_comment() {
        let source = "// SAFETY: the layout matches the allocation.\nlet layout =\n    unsafe { dealloc(ptr, layout) };\n";
        assert_eq!(undocumented_items(source), 0);
    }

    #[test]
    fn a_blank_line_ends_the_comment_run() {
        let source = "// SAFETY: something else.\n\nunsafe { *ptr };\n";
        assert_eq!(undocumented_items(source), 1);
    }

    #[test]
    fn an_unsafe_fn_accepts_a_safety_doc_section() {
        let source =
            "/// # Safety\n/// `ptr` must be valid.\npub unsafe fn read(ptr: *const u8) {}\n";
        assert_eq!(undocumented_items(source), 0);
    }

    #[test]
    fn an_unsafe_fn_without_either_is_counted() {
        assert_eq!(undocumented_items("unsafe fn read(ptr: *const u8) {}\n"), 1);
    }

    #[test]
    fn comments_and_string_literals_are_not_items() {
        let source = "// unsafe { not a block }\nlet note = \"unsafe { also not a block }\";\n";
        assert_eq!(undocumented_items(source), 0);
    }

    #[test]
    fn a_nested_block_comment_keeps_line_numbers_and_hides_its_unsafe() {
        let source = "/* outer\n   /* inner */\n   unsafe { *ptr };\n*/\nlet value = 1;\n";
        assert_eq!(undocumented_items(source), 0);
    }

    #[test]
    fn an_unsafe_block_after_a_multi_line_comment_is_still_counted() {
        let source = "/* a note\n   spanning\n   lines */\nunsafe { *ptr };\n";
        assert_eq!(undocumented_items(source), 1);
    }

    #[test]
    fn a_block_comment_with_unsafe_is_not_an_item() {
        let source = "/* unsafe { not a block } */\nlet value = 1;\n";
        assert_eq!(undocumented_items(source), 0);
    }

    #[test]
    fn an_unsafe_attribute_is_not_an_item() {
        assert_eq!(
            undocumented_items("#[unsafe(no_mangle)]\nfn exported() {}\n"),
            0
        );
    }

    #[test]
    fn an_unsafe_impl_and_extern_block_each_count() {
        assert_eq!(undocumented_items("unsafe impl Send for Handle {}\n"), 1);
        assert_eq!(
            undocumented_items("unsafe extern \"C\" {\n    fn f();\n}\n"),
            1
        );
    }

    #[test]
    fn an_ident_containing_unsafe_is_not_the_keyword() {
        assert_eq!(
            undocumented_items("let with_unsafe = 1;\nunsafe_code();\n"),
            0
        );
    }

    #[test]
    fn the_kind_ignores_attributes_and_reads_functions() {
        assert_eq!(
            item_kind("(no_mangle)]").map(|kind| kind == Kind::Block),
            None
        );
        assert_eq!(
            item_kind("{ call() }").map(|kind| kind == Kind::Block),
            Some(true)
        );
        assert_eq!(
            item_kind("fn helper()").map(|kind| kind == Kind::Function),
            Some(true)
        );
        assert_eq!(
            item_kind("impl Send for X {}").map(|kind| kind == Kind::Block),
            Some(true)
        );
    }
}

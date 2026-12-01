//! Blanks out the inside of string and char literals before scanning source.
//!
//! A source scan that looks for attributes or keywords reads prose and test
//! fixtures as code unless the literals are removed first. That is not a
//! hypothetical: the suppression gate's own error message mentions `#[allow]`
//! and its tests build attributes as string literals, so a scanner without this
//! step flags itself.
//!
//! [`mask`] keeps the input's byte length and its line structure, so a caller
//! can find a match in the masked text and use that offset or line number
//! against the original.

/// Masks the contents of every string, raw string, and char literal.
///
/// The delimiters stay, because a scan over the masked text still has to see
/// where the literal was. Each masked byte becomes a space, so the result has
/// the input's length and stays valid UTF-8. Newlines inside a multi-line
/// literal are kept: a line number computed from the masked text has to be the
/// same line number in the original.
///
/// Lifetimes are left alone: a `'` only opens a char literal when one closes
/// within a few bytes, which is what separates `'\n'` and `'\''` from `&'a str`.
pub fn mask(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut masked = bytes.to_vec();
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'"' {
            index = mask_quoted(bytes, index + 1, &mut masked);
            continue;
        }
        if let Some((content_start, hashes)) = raw_literal_start(bytes, index) {
            index = mask_raw(bytes, content_start, hashes, &mut masked);
            continue;
        }
        if let Some((content_start, content_end)) = char_literal_contents(source, index) {
            masked[content_start..content_end].fill(b' ');
            index = content_end + 1;
            continue;
        }
        index += source[index..].chars().next().map_or(1, char::len_utf8);
    }

    String::from_utf8(masked)
        .expect("masking only replaces literal contents with spaces, which cannot break UTF-8")
}

/// Masks out `//` and `/* */` comment text while keeping every newline.
///
/// Rust block comments nest, and a string literal can contain `//`, so this
/// runs on text whose literals are already masked by [`mask`]. Line structure
/// survives, so a line index in the result is the same line index in the
/// original.
pub fn mask_comments(source: &str) -> String {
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

/// Masks out every in-file item that only compiles for tests.
///
/// `.rules` exempts test code from the production rules, so a gate that scans
/// for one has to skip test-only code instead of demanding the rule be
/// satisfied by fixtures. The mask keeps every newline and byte offset, so a
/// finding's line number is still the line number in the original.
///
/// Both forms are masked: a `#[cfg(test)] mod tests { … }` block, and a single
/// item gated the same way — `#[cfg(any(test, feature = "test-support"))] fn …`
/// or `#[cfg(any(test, feature = "leak-detection"))] impl …`. A compound
/// predicate counts too: `#[cfg(all(test, target_os = "linux"))]` and
/// `#[cfg(any(test, feature = "test-support"))]` both gate test code, and a
/// `not(test)` predicate does not. An attribute on something without a body, or
/// on a field or a parameter, is left alone because there is nothing to mask.
pub fn mask_test_items(source: &str) -> String {
    let mut masked = source.as_bytes().to_vec();
    let line_starts = line_starts(source);
    for line in 0..line_starts.len() {
        if !is_test_attribute(line_text(source, &line_starts, line)) {
            continue;
        }
        if let Some((start, end)) = test_item_span(source, &line_starts, line) {
            for byte in &mut masked[start..end] {
                blank(byte);
            }
        }
    }
    String::from_utf8(masked)
        .expect("masking only replaces source bytes with spaces, which cannot break UTF-8")
}

/// Whether an attribute line compiles its item only under the test configuration.
fn is_test_attribute(line: &str) -> bool {
    let line = line.trim();
    let Some(predicate) = line
        .strip_prefix("#[cfg(")
        .and_then(|rest| rest.strip_suffix(")]"))
    else {
        return false;
    };
    if predicate.contains("not(test)") {
        return false;
    }
    predicate.contains("\"test-support\"") || contains_word(predicate, "test")
}

/// Whether `word` appears in `text` as a whole identifier.
fn contains_word(text: &str, word: &str) -> bool {
    let mut search_from = 0;
    while let Some(offset) = text[search_from..].find(word) {
        let start = search_from + offset;
        let before = text[..start].chars().next_back();
        let after = text[start + word.len()..].chars().next();
        let is_identifier =
            |character: char| character.is_alphanumeric() || character == '_' || character == '-';
        if !before.is_some_and(is_identifier) && !after.is_some_and(is_identifier) {
            return true;
        }
        search_from = start + word.len();
    }
    false
}

/// The byte offset every line starts at.
fn line_starts(source: &str) -> Vec<usize> {
    let mut starts = vec![0];
    starts.extend(source.match_indices('\n').map(|(at, _)| at + 1));
    starts
}

/// The byte offset one line ends at, before its line break.
fn line_end(source: &str, line_starts: &[usize], line: usize) -> usize {
    line_starts
        .get(line + 1)
        .map_or(source.len(), |next| next - 1)
}

/// One line's text, without its line break.
fn line_text<'a>(source: &'a str, line_starts: &[usize], line: usize) -> &'a str {
    source
        .get(line_starts[line]..line_end(source, line_starts, line))
        .unwrap_or_default()
}

/// The byte range the test-only attribute on `line` covers.
///
/// Further attributes or comment lines may sit between the attribute and the
/// item, so the header is the first line after them that is not blank, not an
/// attribute, and not masked-out comment text.
fn test_item_span(
    source: &str,
    line_starts: &[usize],
    attribute_line: usize,
) -> Option<(usize, usize)> {
    let mut header = attribute_line + 1;
    loop {
        if header >= line_starts.len() {
            return None;
        }
        let text = line_text(source, line_starts, header).trim();
        if text.is_empty()
            || text.starts_with("#[")
            || text.starts_with("//")
            || text.starts_with('*')
        {
            header += 1;
            continue;
        }
        if !is_item_header(text) {
            return None;
        }
        break;
    }

    let mut depth = 0usize;
    let mut opened = false;
    for line in header..line_starts.len() {
        for byte in line_text(source, line_starts, line).bytes() {
            match byte {
                b'{' => {
                    depth += 1;
                    opened = true;
                }
                b'}' => depth = depth.saturating_sub(1),
                // An item with no body ends here; there is nothing to mask.
                b';' if !opened => return None,
                _ => {}
            }
        }
        if opened && depth == 0 {
            return Some((
                line_starts[attribute_line],
                line_end(source, line_starts, line),
            ));
        }
    }
    None
}

/// Whether a trimmed line opens an item body that can carry a `#[cfg]`.
fn is_item_header(text: &str) -> bool {
    let mut text = text;
    loop {
        let stripped = text
            .strip_prefix("pub(crate) ")
            .or_else(|| text.strip_prefix("pub(super) "))
            .or_else(|| text.strip_prefix("pub "))
            .or_else(|| text.strip_prefix("unsafe "))
            .or_else(|| text.strip_prefix("async "));
        match stripped {
            Some(rest) => text = rest,
            None => break,
        }
    }
    ITEM_KEYWORDS
        .iter()
        .any(|keyword| text.starts_with(keyword))
}

/// The item forms a test-only `#[cfg]` is written on in practice.
const ITEM_KEYWORDS: &[&str] = &[
    "mod ",
    "fn ",
    "impl ",
    "impl<",
    "struct ",
    "enum ",
    "union ",
    "trait ",
    "const ",
    "static ",
    "type ",
    "extern ",
    "macro_rules!",
];

/// Masks a `"` literal that starts at `from`, returning the index after its
/// closing quote or the end of input for an unterminated one.
fn mask_quoted(bytes: &[u8], from: usize, masked: &mut [u8]) -> usize {
    let mut index = from;
    while index < bytes.len() {
        match bytes[index] {
            // An escape covers the backslash and one ASCII escape character, so
            // masking both keeps `\"` from closing the literal.
            b'\\' => {
                blank(&mut masked[index]);
                index += 1;
                if index < bytes.len() {
                    blank(&mut masked[index]);
                    index += 1;
                }
            }
            b'"' => return index + 1,
            _ => {
                blank(&mut masked[index]);
                index += 1;
            }
        }
    }
    index
}

/// The content start and hash count of a raw literal beginning at `index`.
///
/// Handles `r"…"`, `r#"…"#` with any number of hashes, and the `br` byte-string
/// forms. A lone `r` that is not followed by hashes and a quote is an
/// identifier, not a literal.
fn raw_literal_start(bytes: &[u8], index: usize) -> Option<(usize, usize)> {
    let mut cursor = index;
    if bytes.get(cursor) == Some(&b'b') {
        cursor += 1;
    }
    if bytes.get(cursor) != Some(&b'r') {
        return None;
    }
    cursor += 1;
    let mut hashes = 0;
    while bytes.get(cursor) == Some(&b'#') {
        hashes += 1;
        cursor += 1;
    }
    (bytes.get(cursor) == Some(&b'"')).then_some((cursor + 1, hashes))
}

/// Masks a raw literal whose content starts at `from`, returning the index after
/// its closing quote and hashes.
fn mask_raw(bytes: &[u8], from: usize, hashes: usize, masked: &mut [u8]) -> usize {
    let mut index = from;
    while index < bytes.len() {
        if bytes[index] == b'"'
            && (1..=hashes).all(|offset| bytes.get(index + offset) == Some(&b'#'))
        {
            return index + hashes + 1;
        }
        blank(&mut masked[index]);
        index += 1;
    }
    index
}

/// Replaces one masked byte with a space, keeping the line break that a
/// multi-line literal carries so line numbers survive the mask.
fn blank(byte: &mut u8) {
    if *byte != b'\n' && *byte != b'\r' {
        *byte = b' ';
    }
}

/// The content range of a char literal starting at `index`, delimiters excluded.
///
/// The escape form scans for the closing quote instead of decoding the escape,
/// because `'\x41'` and `'\u{1F600}'` are longer than `'\n'` and the point is to
/// find where the literal ends, not what it holds.
fn char_literal_contents(source: &str, index: usize) -> Option<(usize, usize)> {
    if source.as_bytes().get(index) != Some(&b'\'') {
        return None;
    }
    let start = index + 1;
    let bytes = source.as_bytes();
    if bytes.get(start) == Some(&b'\\') {
        let mut cursor = start + 1;
        // An escape and its payload stay inside the literal, so the closing
        // quote is at most a dozen bytes away; anything further is source code
        // and not a char literal at all.
        while cursor < bytes.len() && cursor <= start + 12 {
            if bytes[cursor] == b'\'' {
                return Some((start, cursor));
            }
            cursor += 1;
        }
        return None;
    }

    let character = source[start..].chars().next()?;
    let end = start + character.len_utf8();
    (bytes.get(end) == Some(&b'\'')).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::{mask, mask_test_items};

    #[test]
    fn an_attribute_inside_a_string_is_masked() {
        let masked = mask("println!(\"use #[allow(dead_code)] here\");\n");
        assert!(!masked.contains("#[allow"));
        assert!(masked.contains("println!("));
    }

    #[test]
    fn an_escaped_quote_does_not_end_the_string() {
        let masked = mask("let text = \"a \\\" #[allow(x)] b\";\n");
        assert!(!masked.contains("#[allow"), "{masked:?}");
    }

    #[test]
    fn a_raw_string_is_masked_regardless_of_its_hashes() {
        assert!(!mask("let q = r#\"#[allow(x)]\"#;\n").contains("#[allow"));
        assert!(!mask("let q = r##\"#[allow(x)]\"##;\n").contains("#[allow"));
        assert!(!mask("let q = br\"#[allow(x)]\";\n").contains("#[allow"));
    }

    #[test]
    fn a_char_literal_is_masked() {
        assert_eq!(
            mask("let quote = '\"'; let a = 1;\n"),
            "let quote = ' '; let a = 1;\n"
        );
        assert_eq!(mask("let newline = '\\n';\n"), "let newline = '  ';\n");
    }

    #[test]
    fn an_escaped_char_literal_is_not_read_as_source() {
        let masked = mask("let quote = '\\''; let rest = \"#[allow(x)]\";\n");
        assert!(!masked.contains("#[allow"), "{masked:?}");
    }

    #[test]
    fn a_lifetime_is_left_alone() {
        let source = "fn find<'a>(value: &'a str) -> &'a str { value }\n";
        assert_eq!(mask(source), source);
    }

    #[test]
    fn a_test_module_body_is_masked() {
        let source = "#[cfg(test)]\nmod tests {\n    fn f() { let _ = g(); }\n}\nfn h() {}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("let _ ="), "{masked:?}");
        assert!(masked.contains("fn h()"), "{masked:?}");
        assert_eq!(masked.lines().count(), source.lines().count());
    }

    #[test]
    fn a_test_module_with_leading_attributes_is_masked() {
        let source = "#[cfg(test)]\n#[allow(dead_code)]\n/// Tests.\npub(crate) mod tests {\n    fn f() {}\n}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("mod tests"), "{masked:?}");
    }

    #[test]
    fn a_nested_block_inside_a_test_module_is_masked() {
        let source = "#[cfg(test)]\nmod tests {\n    fn f() { if true { g(); } }\n}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("g();"), "{masked:?}");
    }

    #[test]
    fn a_compound_cfg_test_module_is_masked() {
        let source = "#[cfg(all(test, target_os = \"linux\"))]\nmod tests {\n    fn f() { let _ = g(); }\n}\n";
        assert!(!mask_test_items(source).contains("let _ ="), "{source:?}");
    }

    #[test]
    fn a_test_support_module_is_masked() {
        let source = "#[cfg(any(test, feature = \"test-support\"))]\nmod tests {\n    fn f() { let _ = g(); }\n}\n";
        assert!(!mask_test_items(source).contains("let _ ="));
    }

    #[test]
    fn a_test_only_function_is_masked() {
        let source = "#[cfg(any(test, feature = \"test-support\"))]\npub(crate) fn advance(&self) {\n    self.dispatcher.as_test().unwrap();\n}\nfn production() {}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("unwrap"), "{masked:?}");
        assert!(masked.contains("fn production()"), "{masked:?}");
        assert_eq!(masked.lines().count(), source.lines().count());
    }

    #[test]
    fn a_test_only_impl_is_masked() {
        let source = "#[cfg(any(test, feature = \"leak-detection\"))]\nimpl Drop for Detector {\n    fn drop(&mut self) {\n        panic!(\"leaked\");\n    }\n}\nimpl Other {\n    fn keep(&self) {}\n}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("panic!"), "{masked:?}");
        assert!(!masked.contains("Detector"), "{masked:?}");
        assert!(masked.contains("impl Other"), "{masked:?}");
    }

    #[test]
    fn a_test_only_generic_impl_is_masked() {
        let source = "#[cfg(test)]\nimpl<T> Holder<T> {\n    fn get(&self) -> T { self.0.clone().unwrap() }\n}\n";
        assert!(!mask_test_items(source).contains("unwrap"));
    }

    #[test]
    fn a_test_only_static_is_masked() {
        let source = "#[cfg(all(test, target_os = \"linux\"))]\nstatic ENABLED: LazyLock<bool> = LazyLock::new(|| {\n    std::env::var(\"X\").unwrap().is_empty()\n});\nfn production() {}\n";
        let masked = mask_test_items(source);
        assert!(!masked.contains("unwrap"), "{masked:?}");
        assert!(masked.contains("fn production()"), "{masked:?}");
    }

    #[test]
    fn a_test_only_item_without_a_body_is_left_alone() {
        let source = "#[cfg(test)]\nstatic LIMIT: usize = 4;\nfn production() {}\n";
        assert_eq!(mask_test_items(source), source);
    }

    #[test]
    fn a_not_test_module_is_left_alone() {
        let source = "#[cfg(not(test))]\nmod fallback {\n    fn f() { let _ = g(); }\n}\n";
        assert_eq!(mask_test_items(source), source);
    }

    #[test]
    fn a_cfg_test_statement_is_left_alone() {
        let source = "#[cfg(test)]\nlet value = 1;\nfn h() {\n    body();\n}\n";
        assert_eq!(mask_test_items(source), source);
    }

    #[test]
    fn a_module_without_the_attribute_is_left_alone() {
        let source = "mod tests {\n    fn f() { let _ = g(); }\n}\n";
        assert_eq!(mask_test_items(source), source);
    }

    #[test]
    fn masking_preserves_the_length_of_multibyte_text() {
        let source = "let label = \"内存占用\"; #[allow(dead_code)]\n";
        let masked = mask(source);
        assert_eq!(masked.len(), source.len());
        assert!(masked.contains("#[allow(dead_code)]"));
    }

    #[test]
    fn an_unterminated_string_masks_to_the_end() {
        assert_eq!(
            mask("let a = \"unterminated"),
            format!("let a = \"{}", " ".repeat(12))
        );
    }

    #[test]
    fn a_multi_line_literal_keeps_its_line_numbers() {
        let source = "let text = r#\"first\nsecond\"#;\nlet value = 1;\n";
        assert_eq!(mask(source).lines().count(), source.lines().count());
        let source = "let text = \"first \\\nsecond\";\nlet value = 1;\n";
        assert_eq!(mask(source).lines().count(), source.lines().count());
    }
}

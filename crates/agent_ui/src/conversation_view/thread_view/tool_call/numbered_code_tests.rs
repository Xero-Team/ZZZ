use super::numbered_code::*;

#[test]

fn parses_cat_numbered_markdown_code_block() {
    let parsed = parse_cat_numbered_markdown_code_block(

            "```rs zzz/crates/example.rs\n     2\tfn main() {\n     3\t    println!(\"hi\");\n     4\t}\n```\n",

        )

        .expect("cat-numbered block should parse");

    assert_eq!(parsed.line_count, 3);

    assert_eq!(parsed.first_number, 2);

    assert_eq!(parsed.code, "fn main() {\n    println!(\"hi\");\n}");
}

#[test]

fn parses_cat_numbered_code_with_crlf_line_endings() {
    let parsed = parse_cat_numbered_code("     1\tline one\r\n     2\tline two\r\n")
        .expect("crlf-terminated cat-numbered code should parse");

    assert_eq!(parsed.line_count, 2);

    assert_eq!(parsed.first_number, 1);

    assert_eq!(parsed.code, "line one\nline two");
}

#[test]

fn parses_colon_separated_line_numbers() {
    let parsed = parse_cat_numbered_code("326:     });\n327:     assert_eq!(a, b);\n328: \n")
        .expect("OpenCode separates line numbers from content with a colon");

    assert_eq!(parsed.first_number, 326);

    assert_eq!(parsed.line_count, 3);

    assert_eq!(parsed.code, "    });\n    assert_eq!(a, b);\n");
}

#[test]

fn parses_other_line_number_separators() {
    let parsed = parse_cat_numbered_code("1:one\n2|two\n3→three\n")
        .expect("grep-style and arrow-separated line numbers should parse");

    assert_eq!(parsed.first_number, 1);

    assert_eq!(parsed.code, "one\ntwo\nthree");
}

#[test]

fn parses_numbered_code_block_surrounded_by_agent_text() {
    let leading_note = parse_cat_numbered_markdown_code_block(

            "Here are lines 80-81:\n\n```rust /test/src/diff.rs\n80: base_text,\n81: new_buffer,\n```\n",

        )

        .expect("agent text before the block should not hide the block");

    assert_eq!(leading_note.first_number, 80);

    assert_eq!(leading_note.code, "base_text,\nnew_buffer,");

    let trailing_note = parse_cat_numbered_markdown_code_block(
        "```rust\n80: base_text,\n81: new_buffer,\n```\n\n(Showing lines 80-81 of 400.)",
    )
    .expect("an agent's note after the closing fence should not hide the block");

    assert_eq!(trailing_note.first_number, 80);

    assert_eq!(trailing_note.code, "base_text,\nnew_buffer,");
}

#[test]

fn parses_numbered_code_block_with_notes_inside_the_block() {
    let parsed = parse_cat_numbered_markdown_code_block(

            "```/test/src/diff.rs\nRead file /test/src/diff.rs, lines 1-2\n1: use anyhow::Result;\n2: }\n\n(Showing lines 1-2 of 400.)\n```\n",

        )

        .expect("OpenCode's note lines should not block the numbered run");

    assert_eq!(parsed.before, "Read file /test/src/diff.rs, lines 1-2");

    assert_eq!(parsed.first_number, 1);

    assert_eq!(parsed.line_count, 2);

    assert_eq!(parsed.code, "use anyhow::Result;\n}");

    assert_eq!(parsed.after, "(Showing lines 1-2 of 400.)");
}

#[test]

fn rejects_non_cat_numbered_code_block() {
    assert!(parse_cat_numbered_markdown_code_block("```rs\nfn main() {}\n```\n").is_none());
}

#[test]

fn rejects_non_contiguous_cat_numbers() {
    assert!(
        parse_cat_numbered_markdown_code_block(
            "```rs\n     2\tlet a = 1;\n     4\tlet b = 2;\n```\n"
        )
        .is_none()
    );
}

#[test]

fn rejects_numbered_code_after_maximum_line_number() {
    assert!(parse_cat_numbered_code(&format!("{}\tlast\n1\twrapped", u32::MAX)).is_none());
}

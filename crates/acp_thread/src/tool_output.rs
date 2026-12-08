//! How a tool call's output is presented: as a document, or as program output.
//!
//! ACP gives an agent one text-content channel for everything it returns, and
//! that text arrives as markdown. Output a shell produced is not a document,
//! though: its `#`, `*`, `$...$` and `|` are characters the command printed.
//! This module decides which of the two a tool call returned, and wraps the
//! program-output case in a code block tagged with the grammar to highlight it
//! with.

use super::{ContentBlock, ToolCallContent};
use agent_client_protocol::v1::schema as acp;
use gpui::{App, SharedString};
use std::borrow::Cow;
use util::markdown::MarkdownCodeBlock;

/// Whether a tool call reads a file, and so has file contents as its output.
///
/// External agents declare this with ACP's `Read` kind. The `read_file` name is
/// also honoured because that is what in-tree agents and their recorded threads
/// use.
fn reads_file(kind: acp::ToolKind, tool_name: Option<&str>) -> bool {
    kind == acp::ToolKind::Read || tool_name == Some("read_file")
}

/// Path of the file a read tool call read.
///
/// The panel renders read output as a syntax-highlighted code block, and
/// markdown only resolves a fenced block's language when the fence is tagged
/// with a path that contains a slash (`CodeBlockKind::FencedSrc`).
fn read_output_path(
    kind: acp::ToolKind,
    tool_name: Option<&str>,
    locations: &[acp::ToolCallLocation],
    raw_input: Option<&serde_json::Value>,
) -> Option<SharedString> {
    if !reads_file(kind, tool_name) {
        return None;
    }

    let path = locations
        .first()
        .map(|location| location.path.to_string_lossy().into_owned())
        .or_else(|| {
            // Agents that report no location name the file in their input:
            // `path` for OpenCode, `file_path` for Claude Code.
            ["path", "file_path"]
                .iter()
                .find_map(|key| raw_input?.get(*key)?.as_str().map(str::to_owned))
        })?;

    path.contains('/').then(|| path.into())
}

/// Fence tag for output a shell produced.
const SHELL_OUTPUT_FENCE: &str = "bash";

/// The code-block tag an agent's text output belongs under, decided from what
/// the tool call says it did.
///
/// A read is tagged with the path it read, because markdown resolves a fenced
/// block's language from the tag and the path carries the extension. Everything
/// a shell wrote to its output is tagged with the shell's own grammar, which is
/// the closest thing a static code block has to a terminal. Tools that return
/// documents rather than program output keep rendering as prose.
pub(crate) fn output_fence_tag(
    kind: acp::ToolKind,
    tool_name: Option<&str>,
    locations: &[acp::ToolCallLocation],
    raw_input: Option<&serde_json::Value>,
) -> Option<SharedString> {
    if let Some(path) = read_output_path(kind, tool_name, locations, raw_input) {
        return Some(path);
    }

    match kind {
        acp::ToolKind::Execute | acp::ToolKind::Search => Some(SHELL_OUTPUT_FENCE.into()),
        _ => None,
    }
}

/// Wraps text output in a code block tagged with the language it is written in.
///
/// Text output is fenced rather than parsed as prose because it is not prose: a
/// shell transcript's `#`, `*`, `$...$` and `|` are characters the command
/// printed, and a build log is not a document. Tagging the fence also tells the
/// renderer which grammar to highlight the text with.
pub(crate) fn fence_tool_output(content: &mut [ToolCallContent], tag: Option<&str>, cx: &mut App) {
    let Some(tag) = tag else {
        return;
    };

    for content in content {
        let ToolCallContent::ContentBlock(ContentBlock::Markdown { markdown }) = content else {
            continue;
        };

        let fenced = {
            let source = markdown.read(cx).source();
            if source.trim().is_empty() || source.trim_start().starts_with("```") {
                continue;
            }
            let text = strip_escape_sequences(source);
            MarkdownCodeBlock {
                tag,
                text: text.as_ref(),
            }
            .to_string()
        };
        markdown.update(cx, |markdown, cx| markdown.replace(fenced, cx));
    }
}

/// Removes terminal escape sequences from program output.
///
/// The card renders output as a static code block, where a cursor-movement
/// sequence means nothing and a color sequence shows up as a literal `[32m`.
/// What the command meant to leave on the screen is the text, so everything
/// that only means something to a terminal is dropped.
pub(crate) fn strip_escape_sequences(output: &str) -> Cow<'_, str> {
    if !output.contains('\u{1b}') {
        return Cow::Borrowed(output);
    }

    let mut text = String::with_capacity(output.len());
    let mut chars = output.chars().peekable();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' {
            text.push(character);
            continue;
        }

        match chars.next() {
            // CSI: parameter and intermediate bytes, then a final byte.
            Some('[') => {
                for character in chars.by_ref() {
                    if ('\u{40}'..='\u{7e}').contains(&character) {
                        break;
                    }
                }
            }
            // OSC: a command string, terminated by BEL or by ST (`ESC \`).
            Some(']') => {
                while let Some(character) = chars.next() {
                    if character == '\u{7}' {
                        break;
                    }
                    if character == '\u{1b}' && chars.peek() == Some(&'\\') {
                        chars.next();
                        break;
                    }
                }
            }
            // Any other escape names a shorter sequence, whose remaining bytes
            // go with it.
            _ => {}
        }
    }
    Cow::Owned(text)
}

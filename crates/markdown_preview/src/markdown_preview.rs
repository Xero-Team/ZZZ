use gpui::{App, actions};
use workspace::Workspace;

mod markdown_preview_caret;
mod markdown_preview_editing;
pub mod markdown_preview_settings;
pub mod markdown_preview_view;

#[cfg(test)]
mod markdown_preview_editing_tests;

pub use zzz_actions::preview::markdown::{OpenPreview, OpenPreviewToTheSide};

use crate::markdown_preview_view::MarkdownPreviewView;

actions!(
    markdown,
    [
        /// Scrolls up by one page in the markdown preview.
        #[action(deprecated_aliases = ["markdown::MovePageUp"])]
        ScrollPageUp,
        /// Scrolls down by one page in the markdown preview.
        #[action(deprecated_aliases = ["markdown::MovePageDown"])]
        ScrollPageDown,
        /// Scrolls up by approximately one visual line.
        ScrollUp,
        /// Scrolls down by approximately one visual line.
        ScrollDown,
        /// Scrolls up by one markdown element in the markdown preview
        ScrollUpByItem,
        /// Scrolls down by one markdown element in the markdown preview
        ScrollDownByItem,
        /// Scrolls to the top of the markdown preview.
        ScrollToTop,
        /// Scrolls to the bottom of the markdown preview.
        ScrollToBottom,
        /// Opens a following markdown preview that syncs with the editor.
        OpenFollowingPreview,
        /// Closes the markdown preview and returns focus to the source editor.
        CloseAndReturnToEditor,
        /// Leaves the editing state and goes back to reading the rendered preview.
        StopEditing,
        /// Puts the caret in the rendered preview and starts editing the document.
        StartEditing,
        /// Deletes the character before the caret in the editable preview.
        EditBackspace,
        /// Deletes the character after the caret in the editable preview.
        EditDelete,
        /// Inserts a new block at the caret, continuing the list or quote it is in.
        EditEnter,
        /// Indents the caret's line by one list level.
        EditTab,
        /// Removes one list level of indentation from the caret's line.
        EditOutdent,
        /// Moves the caret to the previous character.
        EditLeft,
        /// Moves the caret to the next character.
        EditRight,
        /// Moves the caret to the line above.
        EditUp,
        /// Moves the caret to the line below.
        EditDown,
        /// Moves the caret to the start of its line.
        EditLineStart,
        /// Moves the caret to the end of its line.
        EditLineEnd,
        /// Moves the caret to the start of the previous word.
        EditWordLeft,
        /// Moves the caret to the end of the next word.
        EditWordRight,
        /// Extends the selection one character back.
        EditSelectLeft,
        /// Extends the selection one character forward.
        EditSelectRight,
        /// Extends the selection to the line above.
        EditSelectUp,
        /// Extends the selection to the line below.
        EditSelectDown,
        /// Extends the selection to the start of its line.
        EditSelectLineStart,
        /// Extends the selection to the end of its line.
        EditSelectLineEnd,
        /// Extends the selection to the start of the previous word.
        EditSelectWordLeft,
        /// Extends the selection to the end of the next word.
        EditSelectWordRight,
        /// Wraps the selection, or the word at the caret, in `**bold**`.
        EditBold,
        /// Wraps the selection, or the word at the caret, in `*italics*`.
        EditItalic,
        /// Wraps the selection, or the word at the caret, in backticks.
        EditCode,
        /// Turns the selection into the text of a link, with the caret in the destination.
        EditLink,
        /// Toggles a `-` marker on the lines the selection touches.
        EditBulletList,
        /// Toggles a numbered marker on the lines the selection touches.
        EditOrderedList
    ]
);

/// Sets the heading level of the caret's line, clearing the heading when the line
/// already has that level.
#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    serde::Deserialize,
    serde::Serialize,
    schemars::JsonSchema,
    gpui::Action,
)]
#[action(namespace = markdown)]
#[serde(deny_unknown_fields)]
pub struct SetHeadingLevel {
    pub level: u8,
}

pub fn init(cx: &mut App) {
    workspace::register_serializable_item::<MarkdownPreviewView>(cx);

    cx.observe_new(|workspace: &mut Workspace, window, cx| {
        let Some(window) = window else {
            return;
        };
        markdown_preview_view::MarkdownPreviewView::register(workspace, window, cx);
    })
    .detach();
}

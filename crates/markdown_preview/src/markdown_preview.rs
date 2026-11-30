use gpui::{App, actions};
use workspace::Workspace;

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
        EditLineEnd
    ]
);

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

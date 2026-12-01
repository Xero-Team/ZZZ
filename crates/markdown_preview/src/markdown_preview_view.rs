use std::any::TypeId;
use std::cmp::min;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use base64::Engine as _;
use editor::actions::SelectAll as EditorSelectAll;
use editor::scroll::Autoscroll;
use editor::{
    Editor, EditorEvent, EditorSettingsScrollbarProxy, MAX_TAB_TITLE_LEN, MultiBufferOffset,
    SelectionEffects,
};
use gpui::{
    Action, AnyElement, App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Focusable,
    ImageSource, InteractiveElement, IntoElement, IsZero, Pixels, Render, Resource,
    RetainAllImageCache, SMOOTH_SVG_SCALE_FACTOR, ScrollHandle, SharedString, SharedUri,
    Subscription, Task, WeakEntity, Window, point,
};
use i18n::tr;
use language::LanguageRegistry;
use markdown::{
    CodeBlockRenderer, CopyButtonVisibility, Markdown, MarkdownElement, MarkdownFont,
    MarkdownOptions, MarkdownStyle,
};
use project::search::SearchQuery;
use project::{Project, ProjectPath, image_store};
use settings::{SeedQuerySetting, Settings};
use theme::{SystemAppearance, Theme, ThemeRegistry};
use theme_settings::ThemeSettings;
use ui::{ContextMenu, ScrollAxes, Scrollbars, WithScrollbar, prelude::*, right_click_menu};
use util::{
    ResultExt,
    markdown::split_local_url_fragment,
    paths::{PathStyle, PathWithPosition},
    rel_path::RelPath,
};
use workspace::item::{
    Item, ItemBufferKind, ItemHandle, SaveOptions, SerializableItem, TabContentParams,
};
use workspace::notifications::NotifyResultExt;
use workspace::path_link::{PathMatching, resolve_open_target};
use workspace::searchable::{
    Direction, SearchEvent, SearchOptions, SearchToken, SearchableItem, SearchableItemHandle,
};
use workspace::{
    ItemId, ItemNavHistory, OpenOptions, OpenVisible, Pane, SaveIntent, Workspace, WorkspaceId,
    delete_unloaded_items,
};

use crate::markdown_preview_caret::CaretMovement;
use crate::markdown_preview_editing::{
    self, Edit, EditingTarget, ListKind, Wrap, insert_link, set_heading, toggle_list, toggle_wrap,
};
use crate::markdown_preview_settings::MarkdownPreviewSettings;
use crate::{
    CloseAndReturnToEditor, EditBackspace, EditBold, EditBulletList, EditCode, EditDelete,
    EditDown, EditEnter, EditItalic, EditLeft, EditLineEnd, EditLineStart, EditLink, EditOrderedList,
    EditOutdent, EditRight, EditSelectDown, EditSelectLeft, EditSelectLineEnd, EditSelectLineStart,
    EditSelectRight, EditSelectUp, EditSelectWordLeft, EditSelectWordRight, EditTab, EditUp,
    EditWordLeft, EditWordRight, OpenFollowingPreview, OpenPreview, OpenPreviewToTheSide,
    ScrollDown, ScrollDownByItem, SetHeadingLevel, StartEditing, StopEditing,
};
use crate::{ScrollPageDown, ScrollPageUp, ScrollToBottom, ScrollToTop, ScrollUp, ScrollUpByItem};

const REPARSE_DEBOUNCE: Duration = Duration::from_millis(200);

pub struct MarkdownPreviewView {
    workspace: WeakEntity<Workspace>,
    self_handle: WeakEntity<Self>,
    active_editor: Option<EditorState>,
    focus_handle: FocusHandle,
    markdown: Entity<Markdown>,
    _markdown_subscription: Subscription,
    active_source_index: Option<usize>,
    scroll_handle: ScrollHandle,
    image_cache: Entity<RetainAllImageCache>,
    base_directory: Option<PathBuf>,
    workspace_directory: Option<PathBuf>,
    pending_update_task: Option<Task<Result<()>>>,
    mode: MarkdownPreviewMode,
    /// Whether the preview is only rendering the document or also writing to it.
    ///
    /// The preview opens for reading: a click on rendered text moves the caret into the
    /// source, and Escape returns to reading.
    editing: PreviewEditing,
    /// The caret in source byte offsets while editing.
    ///
    /// `Markdown` mirrors this for rendering, but the mirror is cleared whenever the
    /// rendered document is replaced, so the preview keeps the authoritative copy.
    editing_caret: Option<usize>,
    /// The fixed end of a selection built with Shift.
    editing_anchor: Option<usize>,
    /// Search results depend on the parsed markdown, which lags behind the source while a
    /// background parse is in flight. Tracked so matches can be invalidated once it lands.
    markdown_parse_pending: bool,
    nav_history: Option<ItemNavHistory>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkdownPreviewMode {
    /// The preview will always show the contents of the provided editor.
    Default,
    /// The preview will "follow" the currently active editor.
    Follow,
}

impl MarkdownPreviewMode {
    fn to_db(self) -> i64 {
        match self {
            Self::Default => 0,
            Self::Follow => 1,
        }
    }

    fn from_db(value: i64) -> Self {
        match value {
            1 => Self::Follow,
            _ => Self::Default,
        }
    }
}

struct EditorState {
    editor: Entity<Editor>,
    _subscription: Subscription,
}

/// What the preview does with input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewEditing {
    /// Renders the document; clicks select text and follow links.
    Reading,
    /// Renders the document and writes the same buffer the source editor shows. The block
    /// holding the caret shows its own source so the markers can be edited.
    Editing,
}

#[derive(Clone, Copy, Debug)]
pub enum MarkdownPreviewEvent {
    SourceEditorChanged,
    SourceFileHandleChanged,
}

impl MarkdownPreviewView {
    pub fn register(workspace: &mut Workspace, _window: &mut Window, _cx: &mut Context<Workspace>) {
        workspace.register_action(move |workspace, _: &OpenPreview, window, cx| {
            if let Some(item) = workspace.item_for_action(window, cx)
                && let Some(editor) = item.act_as::<Editor>(cx)
                && Self::is_markdown_file(&editor, cx)
                && let Some(pane) = workspace.pane_for_item_id(item.item_id())
            {
                let view = Self::create_markdown_view(workspace, editor.clone(), window, cx);
                pane.update(cx, |pane, cx| {
                    if let Some(existing_view_idx) =
                        Self::find_existing_independent_preview_item_idx(pane, &editor, cx)
                    {
                        pane.activate_item(existing_view_idx, true, true, window, cx);
                    } else {
                        pane.add_item(Box::new(view.clone()), true, true, None, window, cx)
                    }
                });
                cx.notify();
            }
        });

        workspace.register_action(move |workspace, _: &OpenPreviewToTheSide, window, cx| {
            if let Some(editor) = Self::resolve_active_item_as_markdown_editor(workspace, cx) {
                let view = Self::create_markdown_view(workspace, editor.clone(), window, cx);
                let pane = workspace
                    .find_pane_in_direction(workspace::SplitDirection::Right, cx)
                    .unwrap_or_else(|| {
                        workspace.split_pane(
                            workspace.active_pane().clone(),
                            workspace::SplitDirection::Right,
                            window,
                            cx,
                        )
                    });
                pane.update(cx, |pane, cx| {
                    if let Some(existing_view_idx) =
                        Self::find_existing_independent_preview_item_idx(pane, &editor, cx)
                    {
                        pane.activate_item(existing_view_idx, true, true, window, cx);
                    } else {
                        pane.add_item(Box::new(view.clone()), false, false, None, window, cx)
                    }
                });
                editor.focus_handle(cx).focus(window, cx);
                cx.notify();
            }
        });

        workspace.register_action(move |workspace, _: &OpenFollowingPreview, window, cx| {
            if let Some(editor) = Self::resolve_active_item_as_markdown_editor(workspace, cx) {
                // Check if there's already a following preview
                let existing_follow_view_idx = {
                    let active_pane = workspace.active_pane().read(cx);
                    active_pane
                        .items_of_type::<MarkdownPreviewView>()
                        .find(|view| view.read(cx).mode == MarkdownPreviewMode::Follow)
                        .and_then(|view| active_pane.index_for_item(&view))
                };

                if let Some(existing_follow_view_idx) = existing_follow_view_idx {
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.activate_item(existing_follow_view_idx, true, true, window, cx);
                    });
                } else {
                    let view = Self::create_following_markdown_view(workspace, editor, window, cx);
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(view.clone()), true, true, None, window, cx)
                    });
                }
                cx.notify();
            }
        });
    }

    fn find_existing_independent_preview_item_idx(
        pane: &Pane,
        editor: &Entity<Editor>,
        cx: &App,
    ) -> Option<usize> {
        let target_buffer = editor.read(cx).buffer().read(cx).as_singleton()?;
        pane.items_of_type::<MarkdownPreviewView>()
            .find(|view| {
                let view_read = view.read(cx);
                // Only look for independent (Default mode) previews, not Follow previews.
                // Match by buffer entity rather than editor entity so the lookup survives
                // workspace restoration, where the preview's bound editor may differ from
                // the editor the user is currently invoking the action on even though both
                // wrap the same source buffer.
                view_read.mode == MarkdownPreviewMode::Default
                    && view_read
                        .active_editor
                        .as_ref()
                        .is_some_and(|active_editor| {
                            active_editor
                                .editor
                                .read(cx)
                                .buffer()
                                .read(cx)
                                .as_singleton()
                                .as_ref()
                                == Some(&target_buffer)
                        })
            })
            .and_then(|view| pane.index_for_item(&view))
    }

    pub fn resolve_active_item_as_markdown_editor(
        workspace: &Workspace,
        cx: &mut Context<Workspace>,
    ) -> Option<Entity<Editor>> {
        if let Some(editor) = workspace
            .active_item(cx)
            .and_then(|item| item.act_as::<Editor>(cx))
            && Self::is_markdown_file(&editor, cx)
        {
            return Some(editor);
        }
        None
    }

    pub fn create_markdown_view(
        workspace: &mut Workspace,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<MarkdownPreviewView> {
        let language_registry = workspace.project().read(cx).languages().clone();
        let workspace_directory = workspace
            .project()
            .read(cx)
            .worktrees(cx)
            .next()
            .map(|tree| tree.read(cx).abs_path().to_path_buf());
        let workspace_handle = workspace.weak_handle();
        MarkdownPreviewView::new(
            MarkdownPreviewMode::Default,
            editor,
            workspace_handle,
            workspace_directory,
            language_registry,
            window,
            cx,
        )
    }

    fn create_following_markdown_view(
        workspace: &mut Workspace,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Entity<MarkdownPreviewView> {
        let language_registry = workspace.project().read(cx).languages().clone();
        let workspace_directory = workspace
            .project()
            .read(cx)
            .worktrees(cx)
            .next()
            .map(|tree| tree.read(cx).abs_path().to_path_buf());
        let workspace_handle = workspace.weak_handle();
        MarkdownPreviewView::new(
            MarkdownPreviewMode::Follow,
            editor,
            workspace_handle,
            workspace_directory,
            language_registry,
            window,
            cx,
        )
    }

    pub fn is_markdown_path(path: impl AsRef<Path>) -> bool {
        path.as_ref().extension().is_some_and(|ext| {
            ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown")
        })
    }

    pub fn open_for_project_path(
        project_path: ProjectPath,
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let open_buffer = workspace
            .project()
            .update(cx, |project, cx| project.open_buffer(project_path, cx));

        cx.spawn_in(window, async move |workspace, cx| {
            let Some(buffer) = open_buffer
                .await
                .notify_workspace_async_err(workspace.clone(), &mut *cx)
            else {
                return;
            };

            workspace
                .update_in(cx, |workspace, window, cx| {
                    let project = workspace.project().clone();
                    let editor = cx.new(|cx| Editor::for_buffer(buffer, Some(project), window, cx));
                    let preview = Self::create_markdown_view(workspace, editor, window, cx);
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview), true, true, None, window, cx);
                    });
                })
                .ok();
        })
        .detach();
    }

    pub fn new(
        mode: MarkdownPreviewMode,
        active_editor: Entity<Editor>,
        workspace: WeakEntity<Workspace>,
        workspace_directory: Option<PathBuf>,
        language_registry: Arc<LanguageRegistry>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let markdown = cx.new(|cx| {
                Markdown::new_with_options(
                    SharedString::default(),
                    Some(language_registry),
                    None,
                    MarkdownOptions {
                        parse_html: true,
                        render_mermaid_diagrams: true,
                        render_math: MarkdownPreviewSettings::try_get(cx)
                            .is_none_or(|settings| settings.render_math),
                        parse_heading_slugs: true,
                        render_metadata_blocks: true,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let mut this = Self {
                active_editor: None,
                focus_handle: cx.focus_handle(),
                workspace: workspace.clone(),
                self_handle: cx.weak_entity(),
                _markdown_subscription: cx.observe(
                    &markdown,
                    |this: &mut Self, markdown: Entity<Markdown>, cx| {
                        this.sync_active_root_block(cx);
                        let is_parsing = markdown.read(cx).is_parsing();
                        if this.markdown_parse_pending && !is_parsing {
                            cx.emit(SearchEvent::MatchesInvalidated);
                        }
                        this.markdown_parse_pending = is_parsing;
                    },
                ),
                markdown,
                active_source_index: None,
                scroll_handle: ScrollHandle::new(),
                image_cache: RetainAllImageCache::new(cx),
                base_directory: None,
                workspace_directory,
                pending_update_task: None,
                mode,
                editing: PreviewEditing::Reading,
                editing_caret: None,
                editing_anchor: None,
                markdown_parse_pending: false,
                nav_history: None,
            };

            this.set_editor(active_editor, window, cx);

            match mode {
                MarkdownPreviewMode::Follow => {
                    if let Some(workspace) = &workspace.upgrade() {
                        cx.observe_in(workspace, window, |this, workspace, window, cx| {
                            let item = workspace.read(cx).active_item(cx);
                            this.workspace_updated(item, window, cx);
                        })
                        .detach();
                    } else {
                        log::error!("Failed to listen to workspace updates");
                    }
                }
                MarkdownPreviewMode::Default => {
                    // After workspace restoration the bound editor may be an orphan that
                    // wraps the right buffer but isn't the canonical Editor instance in
                    // any pane. Re-binding to the workspace's editor for our buffer is
                    // what restores cursor-driven scroll sync — `SelectionsChanged` only
                    // fires from the editor the user actually interacts with.
                    //
                    // Subscribing to `workspace::Event` (rather than `observe`) keeps the
                    // rebind check off the cursor-move hot path; `observe` would fire on
                    // every workspace `cx.notify`.
                    if let Some(workspace) = &workspace.upgrade() {
                        cx.subscribe_in(workspace, window, Self::on_workspace_event)
                            .detach();
                    }
                }
            }

            this
        })
    }

    fn workspace_updated(
        &mut self,
        active_item: Option<Box<dyn ItemHandle>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(item) = active_item
            && item.item_id() != cx.entity_id()
            && let Some(editor) = item.act_as::<Editor>(cx)
            && Self::is_markdown_file(&editor, cx)
        {
            self.set_editor(editor, window, cx);
        }
    }

    pub fn is_markdown_file<V>(editor: &Entity<Editor>, cx: &mut Context<V>) -> bool {
        let buffer = editor.read(cx).buffer().read(cx);
        if let Some(buffer) = buffer.as_singleton()
            && let Some(language) = buffer.read(cx).language()
        {
            return language.name() == "Markdown";
        }
        false
    }

    fn set_editor(&mut self, editor: Entity<Editor>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = &self.active_editor
            && active.editor == editor
        {
            return;
        }

        let had_active_editor = self.active_editor.is_some();
        let subscription = cx.subscribe_in(
            &editor,
            window,
            |this, editor, event: &EditorEvent, window, cx| match event {
                EditorEvent::Edited { .. }
                | EditorEvent::BufferEdited { .. }
                | EditorEvent::DirtyChanged
                | EditorEvent::BuffersEdited { .. } => {
                    // While the preview is the editing surface, the user is watching it
                    // react to their keystrokes, so the reparse cannot wait for them to
                    // pause.
                    let wait_for_debounce = this.editing == PreviewEditing::Reading;
                    this.update_markdown_from_active_editor(wait_for_debounce, false, window, cx);
                }
                EditorEvent::FileHandleChanged => {
                    this.base_directory = Self::get_folder_for_active_editor(editor.read(cx), cx);
                    this.update_markdown_from_active_editor(false, false, window, cx);
                    cx.emit(MarkdownPreviewEvent::SourceFileHandleChanged);
                }
                EditorEvent::SelectionsChanged { .. } => {
                    let (selection_start, editor_is_focused) = editor.update(cx, |editor, cx| {
                        let index = Self::selected_source_index(editor, cx);
                        let focused = editor.focus_handle(cx).is_focused(window);
                        (index, focused)
                    });
                    if let Some(selection_start) = selection_start {
                        this.sync_preview_to_source_index(selection_start, editor_is_focused, cx);
                        cx.notify();
                    }
                }
                _ => {}
            },
        );

        self.base_directory = Self::get_folder_for_active_editor(editor.read(cx), cx);
        self.active_editor = Some(EditorState {
            editor,
            _subscription: subscription,
        });
        self.update_clipboard_image_src_resolver(cx);
        self.update_markdown_from_active_editor(false, true, window, cx);
        if had_active_editor {
            cx.emit(MarkdownPreviewEvent::SourceEditorChanged);
        }
    }

    fn on_workspace_event(
        &mut self,
        workspace: &Entity<Workspace>,
        event: &workspace::Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(
            event,
            workspace::Event::ItemAdded { .. } | workspace::Event::ItemRemoved { .. }
        ) {
            return;
        }
        let candidate = self.find_canonical_editor(workspace.read(cx), cx);
        if let Some(editor) = candidate
            && self
                .active_editor
                .as_ref()
                .is_none_or(|s| s.editor != editor)
        {
            self.set_editor(editor, window, cx);
        }
    }

    fn find_canonical_editor(&self, workspace: &Workspace, cx: &App) -> Option<Entity<Editor>> {
        let current = self.active_editor.as_ref()?.editor.clone();
        let our_buffer = current.read(cx).buffer().read(cx).as_singleton()?;
        let mut fallback = None;
        for editor in workspace.items_of_type::<Editor>(cx) {
            if editor.read(cx).buffer().read(cx).as_singleton().as_ref() != Some(&our_buffer) {
                continue;
            }
            if editor == current {
                return Some(current);
            }
            fallback.get_or_insert(editor);
        }
        fallback
    }

    fn update_clipboard_image_src_resolver(&mut self, cx: &mut Context<Self>) {
        let base_directory = self.base_directory.clone();
        let workspace_directory = self.workspace_directory.clone();

        self.markdown.update(cx, |markdown, _cx| {
            markdown.set_clipboard_image_src_resolver({
                let base_directory = base_directory.clone();
                let workspace_directory = workspace_directory.clone();
                move |dest_url, app| {
                    resolve_preview_clipboard_image_src(
                        dest_url,
                        base_directory.as_deref(),
                        workspace_directory.as_deref(),
                        app,
                    )
                }
            });
        });
    }

    fn update_markdown_from_active_editor(
        &mut self,
        wait_for_debounce: bool,
        should_reveal: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(state) = &self.active_editor {
            // if there is already a task to update the ui and the current task is also debounced (not high priority), do nothing
            if wait_for_debounce && self.pending_update_task.is_some() {
                return;
            }
            self.pending_update_task = Some(self.schedule_markdown_update(
                wait_for_debounce,
                should_reveal,
                state.editor.clone(),
                window,
                cx,
            ));
        }
    }

    fn schedule_markdown_update(
        &mut self,
        wait_for_debounce: bool,
        should_reveal_selection: bool,
        editor: Entity<Editor>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        cx.spawn_in(window, async move |view, cx| {
            if wait_for_debounce {
                // Wait for the user to stop typing
                cx.background_executor().timer(REPARSE_DEBOUNCE).await;
            }

            let update = view.update(cx, |view, cx| {
                let is_active_editor = view
                    .active_editor
                    .as_ref()
                    .is_some_and(|active_editor| active_editor.editor == editor);
                if !is_active_editor {
                    return None;
                }

                editor.update(cx, |editor, cx| {
                    let contents = editor
                        .buffer()
                        .read(cx)
                        .as_singleton()?
                        .read(cx)
                        .as_rope()
                        .to_string()
                        .into();
                    let selection_start = Self::selected_source_index(editor, cx)?;
                    Some((contents, selection_start))
                })
            })?;

            view.update(cx, move |view, cx| {
                if let Some((contents, selection_start)) = update {
                    let editing_caret = view.editing_caret;
                    let editing_anchor = view.editing_anchor;
                    view.markdown.update(cx, |markdown, cx| {
                        markdown.reset(contents, cx);
                        // `reset` drops the selection along with the parsed document
                        // it belonged to, so the mirror has to be restored before the
                        // re-render that follows. A selection a formatting command
                        // left behind survives as long as its anchor is kept.
                        if let Some(caret) = editing_caret {
                            match editing_anchor {
                                Some(anchor) => markdown.set_editing_selection(anchor, caret, cx),
                                None => markdown.set_editing_caret(Some(caret), cx),
                            }
                        }
                    });
                    if view.editing == PreviewEditing::Editing {
                        view.install_edit_callback(cx);
                    }
                    view.markdown_parse_pending = view.markdown.read(cx).is_parsing();
                    view.sync_preview_to_source_index(selection_start, should_reveal_selection, cx);
                    cx.emit(SearchEvent::MatchesInvalidated);
                }
                view.pending_update_task = None;
                cx.notify();
            })
        })
    }

    fn selected_source_index(editor: &Editor, cx: &mut App) -> Option<usize> {
        let display_snapshot = editor.display_snapshot(cx);
        let source_offset = editor
            .selections
            .last::<MultiBufferOffset>(&display_snapshot)
            .range()
            .start;
        let buffer = editor.buffer().read(cx).as_singleton()?;
        let buffer_id = buffer.read(cx).remote_id();
        let (buffer_snapshot, buffer_offset) = display_snapshot
            .buffer_snapshot()
            .point_to_buffer_offset(source_offset)?;

        if buffer_snapshot.remote_id() == buffer_id {
            Some(buffer_offset.0)
        } else {
            None
        }
    }

    fn sync_preview_to_source_index(
        &mut self,
        source_index: usize,
        reveal: bool,
        cx: &mut Context<Self>,
    ) {
        self.active_source_index = Some(source_index);
        self.sync_active_root_block(cx);
        self.markdown.update(cx, |markdown, cx| {
            if reveal {
                markdown.request_autoscroll_to_source_index(source_index, cx);
            }
        });
    }

    fn sync_active_root_block(&mut self, cx: &mut Context<Self>) {
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_active_root_for_source_index(self.active_source_index, cx);
        });
    }

    fn change_selection_to_source_index(
        editor: &Entity<Editor>,
        source_index: usize,
        move_focus: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        editor.update(cx, |editor, cx| {
            let selection = MultiBufferOffset(source_index)..MultiBufferOffset(source_index);
            editor.change_selections(
                SelectionEffects::scroll(Autoscroll::center()),
                window,
                cx,
                |selections| selections.select_ranges(vec![selection]),
            );
            if move_focus {
                window.focus(&editor.focus_handle(cx), cx);
            }
        });
    }

    /// The absolute path of the file that is currently being previewed.
    fn get_folder_for_active_editor(editor: &Editor, cx: &App) -> Option<PathBuf> {
        if let Some(file) = editor.file_at(MultiBufferOffset(0), cx) {
            if let Some(file) = file.as_local() {
                file.abs_path(cx).parent().map(|p| p.to_path_buf())
            } else {
                None
            }
        } else {
            None
        }
    }

    /// The project path of the Markdown source being previewed. Unlike a local
    /// absolute directory, this also resolves in remote workspaces, where the
    /// file lives on the remote host.
    fn project_path_for_active_editor(editor: &Editor, cx: &App) -> Option<ProjectPath> {
        let file = editor.file_at(MultiBufferOffset(0), cx)?;
        Some(ProjectPath::from_file(file.as_ref(), cx))
    }

    fn line_scroll_amount(&self, cx: &App) -> Pixels {
        let settings = ThemeSettings::get_global(cx);
        settings.buffer_font_size(cx) * settings.buffer_line_height.value()
    }

    fn scroll_by_amount(&self, distance: Pixels) {
        let offset = self.scroll_handle.offset();
        self.scroll_handle
            .set_offset(point(offset.x, offset.y - distance));
    }

    fn scroll_page_up(&mut self, _: &ScrollPageUp, _window: &mut Window, cx: &mut Context<Self>) {
        let viewport_height = self.scroll_handle.bounds().size.height;
        if viewport_height.is_zero() {
            return;
        }

        self.scroll_by_amount(-viewport_height);
        cx.notify();
    }

    fn scroll_page_down(
        &mut self,
        _: &ScrollPageDown,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport_height = self.scroll_handle.bounds().size.height;
        if viewport_height.is_zero() {
            return;
        }

        self.scroll_by_amount(viewport_height);
        cx.notify();
    }

    fn scroll_up(&mut self, _: &ScrollUp, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bounds) = self
            .scroll_handle
            .bounds_for_item(self.scroll_handle.top_item())
        {
            let item_height = bounds.size.height;
            // Scroll no more than the rough equivalent of a large headline
            let max_height = window.rem_size() * 2;
            let scroll_height = min(item_height, max_height);
            self.scroll_by_amount(-scroll_height);
        } else {
            let scroll_height = self.line_scroll_amount(cx);
            if !scroll_height.is_zero() {
                self.scroll_by_amount(-scroll_height);
            }
        }
        cx.notify();
    }

    fn scroll_down(&mut self, _: &ScrollDown, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bounds) = self
            .scroll_handle
            .bounds_for_item(self.scroll_handle.top_item())
        {
            let item_height = bounds.size.height;
            // Scroll no more than the rough equivalent of a large headline
            let max_height = window.rem_size() * 2;
            let scroll_height = min(item_height, max_height);
            self.scroll_by_amount(scroll_height);
        } else {
            let scroll_height = self.line_scroll_amount(cx);
            if !scroll_height.is_zero() {
                self.scroll_by_amount(scroll_height);
            }
        }
        cx.notify();
    }

    fn scroll_up_by_item(
        &mut self,
        _: &ScrollUpByItem,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(bounds) = self
            .scroll_handle
            .bounds_for_item(self.scroll_handle.top_item())
        {
            self.scroll_by_amount(-bounds.size.height);
        }
        cx.notify();
    }

    fn scroll_down_by_item(
        &mut self,
        _: &ScrollDownByItem,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(bounds) = self
            .scroll_handle
            .bounds_for_item(self.scroll_handle.top_item())
        {
            self.scroll_by_amount(bounds.size.height);
        }
        cx.notify();
    }

    fn scroll_to_top(&mut self, _: &ScrollToTop, _window: &mut Window, cx: &mut Context<Self>) {
        self.scroll_handle.scroll_to_item(0);
        cx.notify();
    }

    fn scroll_to_bottom(
        &mut self,
        _: &ScrollToBottom,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.scroll_handle.scroll_to_bottom();
        cx.notify();
    }

    fn close_and_return_to_editor(
        &mut self,
        _: &CloseAndReturnToEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self
            .active_editor
            .as_ref()
            .map(|state| state.editor.clone())
        else {
            return;
        };
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let preview_id = cx.entity_id();

        window.defer(cx, move |window, cx| {
            workspace.update(cx, |workspace, cx| {
                let Some(pane) = workspace.pane_for_item_id(preview_id) else {
                    return;
                };
                if !workspace.activate_item(&editor, true, true, window, cx) {
                    workspace.add_item(
                        pane.clone(),
                        Box::new(editor),
                        None,
                        true,
                        true,
                        window,
                        cx,
                    );
                }

                pane.update(cx, |pane, cx| {
                    pane.close_item_by_id(preview_id, SaveIntent::Skip, window, cx)
                })
                .detach_and_log_err(cx);
            });
        });
    }

    /// Returns the theme chosen in `markdown_preview_theme`, or `None` if the
    /// user hasn't set one or it can't be resolved.
    fn resolve_preview_theme(&self, cx: &App) -> Option<Arc<Theme>> {
        let theme_settings = ThemeSettings::get_global(cx);
        let theme_selection = theme_settings.markdown_preview_theme.as_ref()?;
        let theme_name = theme_selection.name(SystemAppearance::global(cx).0);
        ThemeRegistry::global(cx).get(&theme_name.0).ok()
    }

    fn render_markdown_element(
        &self,
        preview_theme: &Option<Arc<Theme>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> MarkdownElement {
        let active_editor = self
            .active_editor
            .as_ref()
            .map(|state| state.editor.clone());
        let source_project_path = active_editor
            .as_ref()
            .and_then(|editor| Self::project_path_for_active_editor(editor.read(cx), cx));
        let project = self
            .workspace
            .upgrade()
            .map(|workspace| workspace.read(cx).project().clone());
        // A workspace-relative base directory for link resolution. In remote
        // workspaces the Markdown source has no local directory, so derive the
        // directory from its project path (a remote absolute path) instead.
        let link_cwd = self.base_directory.clone().or_else(|| {
            let project = project.as_ref()?;
            let source_project_path = source_project_path.as_ref()?;
            let parent = source_project_path.path.parent()?;
            let directory = ProjectPath {
                worktree_id: source_project_path.worktree_id,
                path: parent.into_arc(),
            };
            project.read(cx).absolute_path(&directory, cx)
        });

        let markdown_style = if let Some(theme) = preview_theme {
            MarkdownStyle::themed_with_overrides(
                MarkdownFont::Preview,
                theme.colors(),
                theme.syntax(),
                window,
                cx,
            )
        } else {
            MarkdownStyle::themed(MarkdownFont::Preview, window, cx)
        };

        let mut markdown_element = MarkdownElement::new(self.markdown.clone(), markdown_style)
            .input_focus_handle(self.focus_handle.clone())
            .code_block_renderer(CodeBlockRenderer::Default {
                copy_button_visibility: CopyButtonVisibility::VisibleOnHover,
                wrap_button_visibility: markdown::WrapButtonVisibility::Hidden,
                border: false,
            })
            .scroll_handle(self.scroll_handle.clone())
            .show_root_block_markers()
            .image_resolver({
                let base_directory = self.base_directory.clone();
                let workspace_directory = self.workspace_directory.clone();
                move |dest_url, cx| {
                    resolve_preview_image(
                        dest_url,
                        base_directory.as_deref(),
                        workspace_directory.as_deref(),
                        project.as_ref(),
                        source_project_path.as_ref(),
                        cx,
                    )
                }
            })
            .on_url_click({
                let view_handle = cx.entity().downgrade();
                let workspace = self.workspace.clone();
                move |url, window, cx| {
                    handle_url_click(url, &view_handle, link_cwd.clone(), &workspace, window, cx);
                }
            });

        if let Some(active_editor) = active_editor {
            let editor_for_checkbox = active_editor.clone();
            let view_handle = cx.entity().downgrade();
            let click_view_handle = view_handle.clone();
            markdown_element = markdown_element
                .on_source_click(move |source_index, click_count, window, cx| {
                    if click_count == 1 {
                        // The click is dispatched while `Markdown` is leased by the mouse
                        // handler that called us, so entering the editing state — which
                        // updates `Markdown` — has to wait until the dispatch is over.
                        let view = click_view_handle.clone();
                        let editor = active_editor.clone();
                        window.defer(cx, move |window, cx| {
                            Self::change_selection_to_source_index(
                                &editor,
                                source_index,
                                false,
                                window,
                                cx,
                            );
                            if let Some(view) = view.upgrade() {
                                view.update(cx, |this, cx| {
                                    this.enter_editing(Some(source_index), window, cx);
                                });
                            }
                        });
                    }
                    false
                })
                .on_checkbox_toggle(move |source_range, new_checked, window, cx| {
                    Self::apply_checkbox_toggle_to_editor(
                        &editor_for_checkbox,
                        source_range,
                        new_checked,
                        cx,
                    );
                    Self::refresh_preview(view_handle.clone(), window, cx);
                });
        }

        markdown_element
    }

    fn apply_checkbox_toggle_to_editor(
        editor: &Entity<Editor>,
        source_range: std::ops::Range<usize>,
        new_checked: bool,
        cx: &mut App,
    ) {
        let task_marker = if new_checked { "[x]" } else { "[ ]" };
        let expected_existing_marker = if new_checked { "[ ]" } else { "[x]" };

        editor.update(cx, |editor, cx| {
            let existing_marker: String = editor
                .buffer()
                .read(cx)
                .snapshot(cx)
                .text_for_range(
                    MultiBufferOffset(source_range.start)..MultiBufferOffset(source_range.end),
                )
                .collect();

            debug_assert_eq!(existing_marker, expected_existing_marker);

            editor.edit(
                [(
                    MultiBufferOffset(source_range.start)..MultiBufferOffset(source_range.end),
                    task_marker,
                )],
                cx,
            );
        });
    }

    fn refresh_preview(view_handle: WeakEntity<Self>, window: &mut Window, cx: &mut App) {
        if let Some(view) = view_handle.upgrade() {
            let preview_is_focused = view.read(cx).focus_handle.contains_focused(window, cx);
            if !preview_is_focused {
                return;
            }

            cx.update_entity(&view, |this, cx| {
                this.update_markdown_from_active_editor(false, false, window, cx);
            });
        }
    }
}

fn handle_url_click(
    url: SharedString,
    view: &WeakEntity<MarkdownPreviewView>,
    cwd: Option<PathBuf>,
    workspace: &WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) {
    let (path_part, fragment) = split_local_url_fragment(url.as_ref());

    if path_part.is_empty() {
        if let Some(fragment) = fragment {
            let view = view.clone();
            let slug = SharedString::from(fragment);
            window.defer(cx, move |window, cx| {
                if let Some(view) = view.upgrade() {
                    let markdown = view.read(cx).markdown.clone();
                    let active_editor = view
                        .read(cx)
                        .active_editor
                        .as_ref()
                        .map(|state| state.editor.clone());

                    let source_index =
                        markdown.update(cx, |markdown, cx| markdown.scroll_to_heading(&slug, cx));

                    if let Some(source_index) = source_index
                        && let Some(editor) = active_editor
                    {
                        MarkdownPreviewView::change_selection_to_source_index(
                            &editor,
                            source_index,
                            true,
                            window,
                            cx,
                        );
                    }
                }
            });
        }
    } else {
        open_preview_url(url, cwd, workspace, window, cx);
    }
}

fn open_preview_url(
    url: SharedString,
    cwd: Option<PathBuf>,
    workspace: &WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) {
    let decoded_url = urlencoding::decode(url.as_ref()).unwrap_or_else(|_| url.as_ref().into());
    let (path_text, fragment) = split_preview_url(&decoded_url);
    let path_with_position =
        preview_path_with_position(path_text, fragment).unwrap_or_else(|| path_text.to_owned());

    // Resolve every local link through the project's worktrees. This is remote
    // aware: worktree paths are matched against the worktree's own (possibly
    // remote) root instead of the client's filesystem.
    open_preview_path_with_position(
        path_with_position,
        decoded_url.into_owned(),
        cwd,
        workspace,
        window,
        cx,
    );
}

fn split_preview_url(url: &str) -> (&str, Option<&str>) {
    match url.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (url, None),
    }
}

fn source_position_from_fragment(fragment: &str) -> Option<(u32, u32)> {
    let fragment = fragment.trim_prefix('L');
    let fragment = fragment
        .split_once('-')
        .map_or(fragment, |(start, _)| start);
    let (line, column) = match fragment.split_once([',', ':', 'C']) {
        Some((line, column)) => (line, Some(column)),
        None => (fragment, None),
    };
    let line = line.parse::<u32>().ok()?.checked_sub(1)?;
    let column = column
        .and_then(|column| column.parse::<u32>().ok())
        .and_then(|column| column.checked_sub(1))
        .unwrap_or(0);
    Some((line, column))
}

fn preview_path_with_position(path: &str, fragment: Option<&str>) -> Option<String> {
    if path.contains("://") {
        return None;
    }

    if PathWithPosition::parse_str(path).row.is_some() {
        return Some(path.to_owned());
    }

    fragment
        .and_then(|fragment| fragment.strip_prefix('L'))
        .and_then(source_position_from_fragment)
        .map(|(row, column)| match column {
            0 => format!("{path}:{}", row + 1),
            _ => format!("{path}:{}:{}", row + 1, column + 1),
        })
}

fn open_preview_path_with_position(
    path_with_position: String,
    fallback_url: String,
    cwd: Option<PathBuf>,
    workspace: &WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) {
    let open_target_task = resolve_open_target(
        workspace,
        PathMatching::Exact,
        &path_with_position,
        cwd.as_deref(),
        cx,
    );
    let workspace = workspace.clone();

    window
        .spawn(cx, async move |cx| {
            let Some(open_target) = open_target_task.await else {
                cx.update(|_, cx| cx.open_url(&fallback_url))?;
                return anyhow::Ok(());
            };

            let path_to_open = open_target.path().clone();
            let is_file = open_target.is_file();
            let opened_items = workspace
                .update_in(cx, |workspace, window, cx| {
                    workspace.open_paths(
                        vec![path_to_open.path.clone()],
                        OpenOptions {
                            visible: Some(OpenVisible::None),
                            ..Default::default()
                        },
                        None,
                        window,
                        cx,
                    )
                })
                .context("opening Markdown preview link")?
                .await;

            if is_file
                && let Some(Some(Ok(opened_item))) = opened_items.first()
                && let Some(row) = path_to_open.row
                && let Some(editor) = opened_item.downcast::<Editor>()
            {
                let column = path_to_open.column.unwrap_or(0);
                editor
                    .downgrade()
                    .update_in(cx, |editor, window, cx| {
                        if let Some(buffer) = editor.buffer().read(cx).as_singleton() {
                            let point = buffer.read(cx).snapshot().point_from_external_input(
                                row.saturating_sub(1),
                                column.saturating_sub(1),
                            );
                            editor.go_to_singleton_buffer_point(point, window, cx);
                        }
                    })
                    .log_err();
            }

            anyhow::Ok(())
        })
        .detach_and_log_err(cx);
}

/// Percent-decode a Markdown image destination. A malformed escape falls back
/// to the original text, so a broken URL is still treated as a local path.
fn decode_image_destination(dest_url: &str) -> String {
    urlencoding::decode(dest_url)
        .map_or_else(|_| dest_url.to_owned(), |decoded| decoded.into_owned())
}

/// A leading `/` or `\` addresses a path from the workspace root instead of
/// the Markdown source's directory. Return the path without that prefix.
/// Preview rendering and clipboard embedding share this rule so both always
/// interpret the same destination identically.
fn strip_workspace_root_prefix(decoded: &str) -> Option<&str> {
    ['/', '\\']
        .iter()
        .find_map(|prefix| decoded.strip_prefix(*prefix))
}

/// Resolves a Markdown image destination to a client-side filesystem path.
/// This is the local-workspace fallback used when no project context is
/// available, and by the clipboard resolver, which can only embed bytes from
/// the local filesystem. Client paths always use the host's native style.
fn resolve_local_preview_image_path(
    decoded: &str,
    workspace_relative_path: Option<&str>,
    base_directory: Option<&Path>,
    workspace_directory: Option<&Path>,
) -> Option<PathBuf> {
    let client_path_style = PathStyle::local();
    let path = if let (Some(stripped), Some(root)) = (workspace_relative_path, workspace_directory)
    {
        client_path_style.join(root, Path::new(stripped))?
    } else if client_path_style.is_absolute(decoded) {
        decoded.to_owned()
    } else {
        client_path_style.join(base_directory?, Path::new(decoded))?
    };

    let path = PathBuf::from(path);
    path.exists().then_some(path)
}

fn resolve_preview_image(
    dest_url: &str,
    base_directory: Option<&Path>,
    workspace_directory: Option<&Path>,
    project: Option<&Entity<Project>>,
    source_project_path: Option<&ProjectPath>,
    cx: &App,
) -> Option<ImageSource> {
    if dest_url.starts_with("data:") {
        return None;
    }

    if dest_url.starts_with("http://") || dest_url.starts_with("https://") {
        // A Markdown document is untrusted input: requesting a remote image tells the
        // image host that the file was opened, from which address, and when. Unless the
        // user opts in, render a placeholder and make no request. `try_get` fails closed
        // when the settings store is not available.
        if !MarkdownPreviewSettings::try_get(cx)
            .is_some_and(|settings| settings.allow_remote_images)
        {
            return Some(ImageSource::Resource(Resource::Embedded(
                "icons/image.svg".into(),
            )));
        }
        return Some(ImageSource::Resource(Resource::Uri(SharedUri::from(
            dest_url.to_owned(),
        ))));
    }

    let decoded = decode_image_destination(dest_url);
    let workspace_relative_path = strip_workspace_root_prefix(&decoded);

    if let (Some(project), Some(source_project_path)) = (project, source_project_path) {
        let project_path = resolve_project_path_for_preview_image(
            &decoded,
            workspace_relative_path,
            source_project_path,
            project,
            cx,
        );
        if let Some(project_path) = project_path {
            let is_remote = project
                .read(cx)
                .worktree_for_id(project_path.worktree_id, cx)
                .is_some_and(|worktree| !worktree.read(cx).is_local());
            if is_remote {
                return Some(image_store::project_image_source(
                    project.downgrade(),
                    project_path,
                ));
            }

            let path = project.read(cx).absolute_path(&project_path, cx)?;
            return path
                .exists()
                .then(|| ImageSource::Resource(Resource::Path(Arc::from(path.as_path()))));
        } else if project.read(cx).is_remote() {
            return None;
        }
    }

    let path = resolve_local_preview_image_path(
        &decoded,
        workspace_relative_path,
        base_directory,
        workspace_directory,
    )?;

    Some(ImageSource::Resource(Resource::Path(Arc::from(
        path.as_path(),
    ))))
}

/// Resolves a Markdown image destination to a `ProjectPath` relative to the
/// worktree that contains the Markdown source. Remote worktrees have no
/// client-side absolute path, so the path must be expressed in project terms.
fn resolve_project_path_for_preview_image(
    decoded_path: &str,
    workspace_relative_path: Option<&str>,
    source_project_path: &ProjectPath,
    project: &Entity<Project>,
    cx: &App,
) -> Option<ProjectPath> {
    let worktree = project
        .read(cx)
        .worktree_for_id(source_project_path.worktree_id, cx)?;
    let path_style = worktree.read(cx).path_style();

    if workspace_relative_path.is_none() && path_style.is_absolute(decoded_path) {
        return project
            .read(cx)
            .project_path_for_absolute_path(Path::new(decoded_path), cx);
    }

    let source_directory = source_project_path.path.parent()?;
    let path: Arc<RelPath> = if let Some(workspace_relative_path) = workspace_relative_path {
        RelPath::new(Path::new(workspace_relative_path), path_style)
            .ok()?
            .into_arc()
    } else {
        let joined_path = path_style.join(source_directory.as_std_path(), decoded_path)?;
        RelPath::new(Path::new(&joined_path), path_style)
            .ok()?
            .into_arc()
    };

    Some(ProjectPath {
        worktree_id: source_project_path.worktree_id,
        path,
    })
}

/// The clipboard resolver must return a `String` synchronously, so it can
/// only embed bytes that are readable from the client filesystem. Remote
/// images are rendered through `image_store::project_image_source` instead;
/// when copying preview content to the clipboard their original `src` is kept.
fn resolve_preview_clipboard_image_src(
    dest_url: &str,
    base_directory: Option<&Path>,
    workspace_directory: Option<&Path>,
    cx: &App,
) -> Option<String> {
    if dest_url.starts_with("data:")
        || dest_url.starts_with("http://")
        || dest_url.starts_with("https://")
    {
        return None;
    }

    let decoded = decode_image_destination(dest_url);
    let workspace_relative_path = strip_workspace_root_prefix(&decoded);
    let path = resolve_local_preview_image_path(
        &decoded,
        workspace_relative_path,
        base_directory,
        workspace_directory,
    )?;

    embed_local_image_for_clipboard(&path, cx).or_else(|| file_url_for_path(&path))
}

fn embed_local_image_for_clipboard(path: &Path, cx: &App) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
    {
        let png_bytes = rasterize_svg_to_png_data_uri(&bytes, cx)?;
        return Some(png_bytes);
    }

    let mime_type = mime_type_for_image_path(path, &bytes)?;
    Some(data_uri_for_bytes(mime_type, &bytes))
}

fn rasterize_svg_to_png_data_uri(bytes: &[u8], cx: &App) -> Option<String> {
    // Rich-text targets handle PNG data URIs far more consistently than SVG ones.
    let render_image = cx.svg_renderer().render_single_frame(bytes, 1.0).ok()?;
    let size = render_image.size(0);
    let rendered_width = u32::try_from(size.width.0).ok()?;
    let rendered_height = u32::try_from(size.height.0).ok()?;
    let bgra = render_image.as_bytes(0)?;
    let mut rgba = bgra.to_vec();
    for pixel in rgba.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }

    let target_width = ((rendered_width as f32) / SMOOTH_SVG_SCALE_FACTOR).round() as u32;
    let target_height = ((rendered_height as f32) / SMOOTH_SVG_SCALE_FACTOR).round() as u32;
    let rgba = if target_width == rendered_width && target_height == rendered_height {
        rgba
    } else {
        let image: image::RgbaImage =
            image::ImageBuffer::from_raw(rendered_width, rendered_height, rgba)?;
        image::imageops::resize(
            &image,
            target_width.max(1),
            target_height.max(1),
            image::imageops::FilterType::Triangle,
        )
        .into_raw()
    };

    let mut png = Vec::new();
    {
        use image::ImageEncoder as _;

        let encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder
            .write_image(
                &rgba,
                target_width.max(1),
                target_height.max(1),
                image::ExtendedColorType::Rgba8,
            )
            .ok()?;
    }

    Some(data_uri_for_bytes("image/png", &png))
}

fn data_uri_for_bytes(mime_type: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime_type};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn mime_type_for_image_path(path: &Path, bytes: &[u8]) -> Option<&'static str> {
    mime_type_for_image_extension(path).or_else(|| {
        image::guess_format(bytes)
            .ok()
            .and_then(mime_type_for_guessed_image_format)
    })
}

fn mime_type_for_image_extension(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        "tif" | "tiff" => Some("image/tiff"),
        "ico" => Some("image/x-icon"),
        "pnm" | "pbm" | "pgm" | "ppm" | "pam" => Some("image/x-portable-anymap"),
        _ => None,
    }
}

fn mime_type_for_guessed_image_format(format: image::ImageFormat) -> Option<&'static str> {
    match format {
        image::ImageFormat::Png => Some("image/png"),
        image::ImageFormat::Jpeg => Some("image/jpeg"),
        image::ImageFormat::WebP => Some("image/webp"),
        image::ImageFormat::Gif => Some("image/gif"),
        image::ImageFormat::Bmp => Some("image/bmp"),
        image::ImageFormat::Tiff => Some("image/tiff"),
        image::ImageFormat::Ico => Some("image/x-icon"),
        image::ImageFormat::Pnm => Some("image/x-portable-anymap"),
        _ => None,
    }
}

fn file_url_for_path(path: &Path) -> Option<String> {
    url::Url::from_file_path(path)
        .ok()
        .map(|url| url.to_string())
}

impl Focusable for MarkdownPreviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<MarkdownPreviewEvent> for MarkdownPreviewView {}
impl EventEmitter<SearchEvent> for MarkdownPreviewView {}

impl MarkdownPreviewView {
    fn select_all(&mut self, _: &EditorSelectAll, _window: &mut Window, cx: &mut Context<Self>) {
        self.markdown
            .update(cx, |markdown, cx| markdown.select_all(cx));
    }

    /// The buffer and rendered document that the editing commands act on.
    fn editing_target(&self) -> Option<EditingTarget> {
        Some(EditingTarget {
            editor: self.active_editor.as_ref()?.editor.clone(),
            markdown: self.markdown.clone(),
        })
    }

    /// Moves the caret into the document and starts writing.
    fn enter_editing(&mut self, caret: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !MarkdownPreviewSettings::get_global(cx).editing {
            return;
        }
        let Some(target) = self.editing_target() else {
            return;
        };
        if !target.is_writable(cx) {
            return;
        }
        let caret = caret.or(self.active_source_index).unwrap_or(0);
        let was_reading = self.editing == PreviewEditing::Reading;
        self.editing = PreviewEditing::Editing;
        self.set_editing_caret(Some(caret), cx);
        if was_reading {
            self.install_edit_callback(cx);
        }
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn start_editing(&mut self, _: &StartEditing, window: &mut Window, cx: &mut Context<Self>) {
        self.enter_editing(None, window, cx);
    }

    fn stop_editing(&mut self, _: &StopEditing, _window: &mut Window, cx: &mut Context<Self>) {
        if self.editing == PreviewEditing::Reading {
            return;
        }
        self.editing = PreviewEditing::Reading;
        self.set_editing_caret(None, cx);
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_edit_callback(None, cx);
        });
        cx.notify();
    }

    /// Sets the caret, keeping the rendered document's copy in sync.
    fn set_editing_caret(&mut self, caret: Option<usize>, cx: &mut Context<Self>) {
        self.editing_caret = caret;
        self.editing_anchor = None;
        if let Some(target) = self.editing_target() {
            target.set_caret(caret, cx);
        }
    }

    /// Copies the caret and anchor out of the rendered document.
    ///
    /// The document is authoritative: a drag, a key repeat, or a write-through can
    /// move the selection without going through this view.
    fn record_editing_state(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.editing_target() else {
            return;
        };
        let selection = target.selection(cx);
        let head = target.caret(cx);
        self.editing_caret = Some(head);
        self.editing_anchor = if selection.start == selection.end {
            None
        } else if head == selection.start {
            Some(selection.end)
        } else {
            Some(selection.start)
        };
    }

    /// Routes text typed into the rendered document back to the buffer it came from.
    ///
    /// The callback is installed only while editing, which is what keeps typing in the
    /// reading state inert.
    fn install_edit_callback(&mut self, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_edit_callback(
                Some(Rc::new(move |edit, _window, cx: &mut App| {
                    let Some(view) = view.upgrade() else {
                        return;
                    };
                    view.update(cx, |this, cx| {
                        if let Some(target) = this.editing_target() {
                            let caret = edit.range.start + edit.caret.min(edit.text.len());
                            target.apply(
                                Edit {
                                    caret,
                                    range: edit.range,
                                    text: edit.text.to_string(),
                                    anchor: None,
                                },
                                cx,
                            );
                            this.record_editing_state(cx);
                        }
                    });
                })),
                cx,
            );
        });
    }

    /// Deletes the selection if there is one, otherwise runs `command`.
    ///
    /// A selection in the reading state belongs to copying, so it is left alone:
    /// otherwise Backspace would rewrite the buffer the preview is only showing.
    fn delete_then(
        &mut self,
        command: impl FnOnce(&str, usize) -> Option<Edit>,
        cx: &mut Context<Self>,
    ) {
        if self.editing != PreviewEditing::Editing {
            return;
        }
        let Some(target) = self.editing_target() else {
            return;
        };
        if target.delete_selection(cx).is_some() {
            self.record_editing_state(cx);
            return;
        }
        self.run_command(command, cx);
    }

    /// Runs `command` against the source around the caret.
    fn run_command(
        &mut self,
        command: impl FnOnce(&str, usize) -> Option<Edit>,
        cx: &mut Context<Self>,
    ) {
        if self.editing != PreviewEditing::Editing {
            return;
        }
        let Some(target) = self.editing_target() else {
            return;
        };
        let caret = target.caret(cx);
        if target.run(caret, command, cx).is_some() {
            self.record_editing_state(cx);
        }
    }

    /// Runs `command` against the source and the selection, and keeps what it selects.
    fn run_command_over(
        &mut self,
        command: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
        cx: &mut Context<Self>,
    ) {
        if self.editing != PreviewEditing::Editing {
            return;
        }
        let Some(target) = self.editing_target() else {
            return;
        };
        if target.run_over(command, cx).is_some() {
            self.record_editing_state(cx);
        }
    }

    fn move_editing_caret(
        &mut self,
        movement: CaretMovement,
        extend: bool,
        cx: &mut Context<Self>,
    ) {
        if self.editing != PreviewEditing::Editing {
            return;
        }
        let Some(target) = self.editing_target() else {
            return;
        };
        let anchor = match (extend, self.editing_anchor) {
            (true, Some(anchor)) => anchor,
            _ => target.caret(cx),
        };
        if target.move_to(anchor, movement, extend, cx).is_some() {
            self.record_editing_state(cx);
        }
    }

    fn edit_backspace(&mut self, _: &EditBackspace, _window: &mut Window, cx: &mut Context<Self>) {
        self.delete_then(markdown_preview_editing::backspace, cx);
    }

    fn edit_delete(&mut self, _: &EditDelete, _window: &mut Window, cx: &mut Context<Self>) {
        self.delete_then(markdown_preview_editing::delete, cx);
    }

    fn edit_enter(&mut self, _: &EditEnter, _window: &mut Window, cx: &mut Context<Self>) {
        self.delete_then(
            |source, caret| Some(markdown_preview_editing::enter(source, caret)),
            cx,
        );
    }

    fn edit_tab(&mut self, _: &EditTab, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command(
            |source, caret| markdown_preview_editing::indent(source, caret, false),
            cx,
        );
    }

    fn edit_outdent(&mut self, _: &EditOutdent, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command(
            |source, caret| markdown_preview_editing::indent(source, caret, true),
            cx,
        );
    }

    fn edit_left(&mut self, _: &EditLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::Left, false, cx);
    }

    fn edit_right(&mut self, _: &EditRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::Right, false, cx);
    }

    fn edit_up(&mut self, _: &EditUp, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing == PreviewEditing::Reading {
            self.scroll_up(&ScrollUp, window, cx);
            return;
        }
        self.move_editing_caret(CaretMovement::Up, false, cx);
    }

    fn edit_down(&mut self, _: &EditDown, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing == PreviewEditing::Reading {
            self.scroll_down(&ScrollDown, window, cx);
            return;
        }
        self.move_editing_caret(CaretMovement::Down, false, cx);
    }

    fn edit_line_start(&mut self, _: &EditLineStart, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::LineStart, false, cx);
    }

    fn edit_line_end(&mut self, _: &EditLineEnd, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::LineEnd, false, cx);
    }

    fn edit_word_left(&mut self, _: &EditWordLeft, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::WordLeft, false, cx);
    }

    fn edit_word_right(&mut self, _: &EditWordRight, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_editing_caret(CaretMovement::WordRight, false, cx);
    }

    fn edit_select_left(
        &mut self,
        _: &EditSelectLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::Left, true, cx);
    }

    fn edit_select_right(
        &mut self,
        _: &EditSelectRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::Right, true, cx);
    }

    fn edit_select_up(
        &mut self,
        _: &EditSelectUp,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::Up, true, cx);
    }

    fn edit_select_down(
        &mut self,
        _: &EditSelectDown,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::Down, true, cx);
    }

    fn edit_select_line_start(
        &mut self,
        _: &EditSelectLineStart,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::LineStart, true, cx);
    }

    fn edit_select_line_end(
        &mut self,
        _: &EditSelectLineEnd,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::LineEnd, true, cx);
    }

    fn edit_select_word_left(
        &mut self,
        _: &EditSelectWordLeft,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::WordLeft, true, cx);
    }

    fn edit_select_word_right(
        &mut self,
        _: &EditSelectWordRight,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.move_editing_caret(CaretMovement::WordRight, true, cx);
    }

    fn edit_bold(&mut self, _: &EditBold, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command_over(
            |source, selection| toggle_wrap(source, selection, Wrap::Bold),
            cx,
        );
    }

    fn edit_italic(&mut self, _: &EditItalic, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command_over(
            |source, selection| toggle_wrap(source, selection, Wrap::Italic),
            cx,
        );
    }

    fn edit_code(&mut self, _: &EditCode, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command_over(
            |source, selection| toggle_wrap(source, selection, Wrap::Code),
            cx,
        );
    }

    fn edit_link(&mut self, _: &EditLink, _window: &mut Window, cx: &mut Context<Self>) {
        self.run_command_over(|source, selection| Some(insert_link(source, selection)), cx);
    }

    fn edit_bullet_list(
        &mut self,
        _: &EditBulletList,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_command_over(
            |source, selection| toggle_list(source, selection, ListKind::Bullet),
            cx,
        );
    }

    fn edit_ordered_list(
        &mut self,
        _: &EditOrderedList,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.run_command_over(
            |source, selection| toggle_list(source, selection, ListKind::Ordered),
            cx,
        );
    }

    fn set_heading_level(
        &mut self,
        level: &SetHeadingLevel,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let level = level.level;
        self.run_command_over(move |source, selection| set_heading(source, selection, level), cx);
    }
}

impl Item for MarkdownPreviewView {
    type Event = MarkdownPreviewEvent;

    fn act_as_type<'a>(
        &'a self,
        type_id: TypeId,
        self_handle: &'a Entity<Self>,
        _: &'a App,
    ) -> Option<gpui::AnyEntity> {
        if type_id == TypeId::of::<Self>() {
            Some(self_handle.clone().into())
        } else if type_id == TypeId::of::<Editor>() {
            self.active_editor
                .as_ref()
                .map(|state| state.editor.clone().into())
        } else {
            None
        }
    }

    fn tab_icon(&self, _window: &Window, _cx: &App) -> Option<Icon> {
        Some(Icon::new(IconName::FileDoc))
    }

    fn tab_content(&self, params: TabContentParams, _window: &Window, cx: &App) -> AnyElement {
        let preview = self.self_handle.clone();
        let editor = self
            .active_editor
            .as_ref()
            .map(|editor_state| editor_state.editor.read(cx));
        let max_title_len = params.max_title_len.unwrap_or(MAX_TAB_TITLE_LEN);

        // Like editor tabs, the title is only the file name, since `tab_content_text` can be a
        // full path for files outside the project. The directories needed to tell apart files
        // with the same name are shown in the description.
        let title = match editor {
            Some(editor) if params.truncate_title_middle => tr(
                cx,
                "markdown_preview.preview_title",
                "Preview {}",
            )
            .replacen("{}", &editor.title(cx), 1),
            Some(editor) => tr(cx, "markdown_preview.preview_title", "Preview {}").replacen(
                "{}",
                &util::truncate_and_trailoff(&editor.title(cx), max_title_len),
                1,
            ),
            None => tr(cx, "markdown_preview.tab_title", "Markdown Preview"),
        };
        let description = editor
            .zip(params.detail)
            .and_then(|(editor, detail)| editor.tab_description(detail, cx))
            .map(|description| util::truncate_and_trailoff(&description, max_title_len));

        h_flex()
            .gap_1()
            .when(!params.selected, |tab| tab.track_focus(&self.focus_handle))
            .when(params.truncate_title_middle, |this| {
                this.w_full().min_w_0().overflow_hidden()
            })
            .on_action(move |action: &CloseAndReturnToEditor, window, cx| {
                preview
                    .update(cx, |preview, cx| {
                        preview.close_and_return_to_editor(action, window, cx);
                    })
                    .ok();
            })
            .child(
                Label::new(title)
                    .single_line()
                    .color(params.text_color())
                    .when(params.truncate_title_middle, |this| {
                        this.truncate_middle().flex_1()
                    }),
            )
            .when_some(description, |this, description| {
                this.child(
                    Label::new(description)
                        .single_line()
                        .size(LabelSize::XSmall)
                        .when(params.truncate_title_middle, |this| {
                            this.truncate_start().flex_shrink()
                        })
                        .color(Color::Muted),
                )
            })
            .into_any_element()
    }

    fn tab_content_text(&self, detail: usize, cx: &App) -> SharedString {
        self.active_editor.as_ref().map_or_else(
            || tr(cx, "markdown_preview.tab_title", "Markdown Preview").into(),
            |editor_state| {
                let title = editor_state.editor.read(cx).tab_content_text(detail, cx);
                tr(cx, "markdown_preview.preview_title", "Preview {}")
                    .replacen("{}", &title, 1)
                    .into()
            },
        )
    }

    // Save As writes the source file, so suggest its name rather than the tab text, which can be a
    // full path for files outside the project.
    fn suggested_filename(&self, cx: &App) -> SharedString {
        self.active_editor.as_ref().map_or_else(
            || tr(cx, "markdown_preview.tab_title", "Markdown Preview").into(),
            |editor_state| editor_state.editor.read(cx).suggested_filename(cx),
        )
    }

    fn tab_tooltip_text(&self, cx: &App) -> Option<SharedString> {
        self.active_editor
            .as_ref()?
            .editor
            .read(cx)
            .tab_tooltip_text(cx)
    }

    fn tab_extra_context_menu_actions(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(SharedString, Box<dyn Action>)> {
        vec![(
            tr(cx, "markdown_preview.tab_menu.show_source", "Show Source").into(),
            Box::new(CloseAndReturnToEditor),
        )]
    }

    fn added_to_workspace(
        &mut self,
        workspace: &mut Workspace,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mode != MarkdownPreviewMode::Default {
            return;
        }
        if let Some(editor) = self.find_canonical_editor(workspace, cx)
            && self
                .active_editor
                .as_ref()
                .is_none_or(|s| s.editor != editor)
        {
            self.set_editor(editor, window, cx);
        }
    }

    fn can_save(&self, cx: &App) -> bool {
        self.active_editor
            .as_ref()
            .is_some_and(|editor_state| editor_state.editor.read(cx).can_save(cx))
    }

    fn can_save_as(&self, cx: &App) -> bool {
        self.active_editor
            .as_ref()
            .is_some_and(|editor_state| editor_state.editor.read(cx).can_save_as(cx))
    }

    fn save(
        &mut self,
        options: SaveOptions,
        project: Entity<Project>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        self.active_editor.as_ref().map_or_else(
            || Task::ready(Ok(())),
            |editor_state| {
                editor_state
                    .editor
                    .update(cx, |editor, cx| editor.save(options, project, window, cx))
            },
        )
    }

    fn save_as(
        &mut self,
        project: Entity<Project>,
        path: project::ProjectPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        self.active_editor.as_ref().map_or_else(
            || Task::ready(Ok(())),
            |editor_state| {
                editor_state
                    .editor
                    .update(cx, |editor, cx| editor.save_as(project, path, window, cx))
            },
        )
    }

    fn reload(
        &mut self,
        _project: Entity<Project>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Task<Result<()>> {
        // The preview is not the owner of the source editor's buffer, so force-closing it should not discard editor changes.
        Task::ready(Ok(()))
    }

    fn to_item_events(event: &Self::Event, f: &mut dyn FnMut(workspace::item::ItemEvent)) {
        match event {
            MarkdownPreviewEvent::SourceEditorChanged
            | MarkdownPreviewEvent::SourceFileHandleChanged => {
                f(workspace::item::ItemEvent::UpdateTab);
                f(workspace::item::ItemEvent::UpdateBreadcrumbs);
            }
        }
    }

    fn buffer_kind(&self, _cx: &App) -> ItemBufferKind {
        ItemBufferKind::Singleton
    }

    fn as_searchable(
        &self,
        handle: &Entity<Self>,
        _: &App,
    ) -> Option<Box<dyn SearchableItemHandle>> {
        Some(Box::new(handle.clone()))
    }

    fn can_split(&self) -> bool {
        true
    }

    fn clone_on_split(
        &self,
        _workspace_id: Option<WorkspaceId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Option<Entity<Self>>>
    where
        Self: Sized,
    {
        let Some(active_editor) = self.active_editor.as_ref() else {
            return Task::ready(None);
        };

        let Some(project) = active_editor.editor.read(cx).project() else {
            return Task::ready(None);
        };

        let language_registry = project.read(cx).languages().clone();

        Task::ready(Some(MarkdownPreviewView::new(
            MarkdownPreviewMode::Default,
            active_editor.editor.clone(),
            self.workspace.clone(),
            self.workspace_directory.clone(),
            language_registry,
            window,
            cx,
        )))
    }

    fn set_nav_history(
        &mut self,
        history: ItemNavHistory,
        _window: &mut Window,
        _: &mut Context<Self>,
    ) {
        self.nav_history = Some(history);
    }

    fn deactivated(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(nav_history) = self.nav_history.as_mut() {
            nav_history.push::<()>(None, None, cx);
        }
    }
}

impl Render for MarkdownPreviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let preview_theme = self.resolve_preview_theme(cx);
        let bg_color = preview_theme.as_ref().map_or_else(
            || cx.theme().colors().editor_background,
            |theme| theme.colors().editor_background,
        );
        div()
            .image_cache(self.image_cache.clone())
            .id("MarkdownPreview")
            .key_context("MarkdownPreview")
            .track_focus(&self.focus_handle(cx))
            .on_action(cx.listener(MarkdownPreviewView::select_all))
            .on_action(cx.listener(MarkdownPreviewView::scroll_page_up))
            .on_action(cx.listener(MarkdownPreviewView::scroll_page_down))
            .on_action(cx.listener(MarkdownPreviewView::scroll_up))
            .on_action(cx.listener(MarkdownPreviewView::scroll_down))
            .on_action(cx.listener(MarkdownPreviewView::scroll_up_by_item))
            .on_action(cx.listener(MarkdownPreviewView::scroll_down_by_item))
            .on_action(cx.listener(MarkdownPreviewView::scroll_to_top))
            .on_action(cx.listener(MarkdownPreviewView::scroll_to_bottom))
            .on_action(cx.listener(MarkdownPreviewView::close_and_return_to_editor))
            .on_action(cx.listener(MarkdownPreviewView::stop_editing))
            .on_action(cx.listener(MarkdownPreviewView::start_editing))
            .on_action(cx.listener(MarkdownPreviewView::edit_backspace))
            .on_action(cx.listener(MarkdownPreviewView::edit_delete))
            .on_action(cx.listener(MarkdownPreviewView::edit_enter))
            .on_action(cx.listener(MarkdownPreviewView::edit_tab))
            .on_action(cx.listener(MarkdownPreviewView::edit_outdent))
            .on_action(cx.listener(MarkdownPreviewView::edit_left))
            .on_action(cx.listener(MarkdownPreviewView::edit_right))
            .on_action(cx.listener(MarkdownPreviewView::edit_up))
            .on_action(cx.listener(MarkdownPreviewView::edit_down))
            .on_action(cx.listener(MarkdownPreviewView::edit_line_start))
            .on_action(cx.listener(MarkdownPreviewView::edit_line_end))
            .on_action(cx.listener(MarkdownPreviewView::edit_word_left))
            .on_action(cx.listener(MarkdownPreviewView::edit_word_right))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_left))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_right))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_up))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_down))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_line_start))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_line_end))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_word_left))
            .on_action(cx.listener(MarkdownPreviewView::edit_select_word_right))
            .on_action(cx.listener(MarkdownPreviewView::edit_bold))
            .on_action(cx.listener(MarkdownPreviewView::edit_italic))
            .on_action(cx.listener(MarkdownPreviewView::edit_code))
            .on_action(cx.listener(MarkdownPreviewView::edit_link))
            .on_action(cx.listener(MarkdownPreviewView::edit_bullet_list))
            .on_action(cx.listener(MarkdownPreviewView::edit_ordered_list))
            .on_action(cx.listener(MarkdownPreviewView::set_heading_level))
            .w_full()
            .flex_1()
            .min_h_0()
            .bg(bg_color)
            .child(
                div()
                    .id("markdown-preview-scroll-container")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .p_4()
                    .child({
                        let markdown_element =
                            self.render_markdown_element(&preview_theme, window, cx);
                        let markdown = self.markdown.clone();
                        let max_width = MarkdownPreviewSettings::get_global(cx).max_width;
                        let content = right_click_menu("markdown-preview-context-menu")
                            .trigger(move |_, _, _| markdown_element)
                            .maybe_menu(move |window, cx| {
                                let focus = window.focused(cx);
                                let markdown_state = markdown.read(cx);
                                let context_menu_link = markdown_state.context_menu_link().cloned();
                                let selected_text =
                                    markdown_state.context_menu_selected_text().cloned();
                                let selected_markdown =
                                    markdown_state.context_menu_selected_markdown().cloned();
                                if context_menu_link.is_none()
                                    && selected_text.is_none()
                                    && selected_markdown.is_none()
                                {
                                    return None;
                                }
                                let copy = tr(cx, "markdown_preview.copy", "Copy");
                                let copy_as_markdown =
                                    tr(cx, "markdown_preview.copy_as_markdown", "Copy as Markdown");
                                let copy_link = tr(cx, "markdown_preview.copy_link", "Copy Link");
                                Some(ContextMenu::build(window, cx, move |menu, _, _cx| {
                                    menu.when_some(focus, |menu, focus| menu.context(focus))
                                        .when_some(selected_text, |menu, text| {
                                            menu.entry(
                                                copy.clone(),
                                                Some(Box::new(markdown::Copy)),
                                                {
                                                    move |_, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                text.to_string(),
                                                            ),
                                                        );
                                                    }
                                                },
                                            )
                                        })
                                        .when_some(selected_markdown, |menu, text| {
                                            menu.entry(
                                                copy_as_markdown.clone(),
                                                Some(Box::new(markdown::CopyAsMarkdown)),
                                                {
                                                    move |_, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(
                                                                text.to_string(),
                                                            ),
                                                        );
                                                    }
                                                },
                                            )
                                        })
                                        .when_some(context_menu_link, |menu, url| {
                                            menu.entry(copy_link.clone(), None, move |_, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    url.to_string(),
                                                ));
                                            })
                                        })
                                }))
                            });
                        div()
                            .w_full()
                            .when_some(max_width, |this, max_width| this.max_w(max_width).mx_auto())
                            .child(content)
                    }),
            )
            .custom_scrollbars(
                Scrollbars::for_settings::<EditorSettingsScrollbarProxy>()
                    .show_along(ScrollAxes::Vertical)
                    .tracked_scroll_handle(&self.scroll_handle),
                window,
                cx,
            )
    }
}

impl SearchableItem for MarkdownPreviewView {
    type Match = Range<usize>;

    fn supported_options(&self) -> SearchOptions {
        SearchOptions {
            case: true,
            word: true,
            regex: true,
            replacement: false,
            selection: false,
            select_all: false,
            find_in_results: false,
        }
    }

    fn get_matches(&self, _window: &mut Window, cx: &mut App) -> (Vec<Self::Match>, SearchToken) {
        (
            self.markdown.read(cx).search_highlights().to_vec(),
            SearchToken::default(),
        )
    }

    fn clear_matches(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let had_highlights = !self.markdown.read(cx).search_highlights().is_empty();
        self.markdown.update(cx, |markdown, cx| {
            markdown.clear_search_highlights(cx);
        });
        if had_highlights {
            cx.emit(SearchEvent::MatchesInvalidated);
        }
    }

    fn update_matches(
        &mut self,
        matches: &[Self::Match],
        active_match_index: Option<usize>,
        _token: SearchToken,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        debug_assert!(
            matches
                .windows(2)
                .all(|ranges| (ranges[0].start, ranges[0].end) <= (ranges[1].start, ranges[1].end))
        );
        let old_highlights = self.markdown.read(cx).search_highlights();
        let changed = old_highlights != matches;
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_search_highlights(matches.to_vec(), active_match_index, cx);
        });
        if changed {
            cx.emit(SearchEvent::MatchesInvalidated);
        }
    }

    fn query_suggestion(
        &mut self,
        _seed_query_override: Option<SeedQuerySetting>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        self.markdown
            .read(cx)
            .selected_source()
            .unwrap_or_default()
            .to_string()
    }

    fn activate_match(
        &mut self,
        index: usize,
        matches: &[Self::Match],
        _token: SearchToken,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(match_range) = matches.get(index) {
            let start = match_range.start;
            self.markdown.update(cx, |markdown, cx| {
                markdown.set_active_search_highlight(Some(index), cx);
                markdown.request_autoscroll_to_source_index(start, cx);
            });
        }
    }

    fn select_matches(
        &mut self,
        _matches: &[Self::Match],
        _token: SearchToken,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn replace(
        &mut self,
        _: &Self::Match,
        _: &SearchQuery,
        _token: SearchToken,
        _window: &mut Window,
        _: &mut Context<Self>,
    ) {
    }

    fn find_matches(
        &mut self,
        query: Arc<SearchQuery>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Vec<Self::Match>> {
        let markdown = self.markdown.read(cx);
        let source = markdown.source().to_owned();
        let non_rendered_ranges = markdown.non_rendered_source_ranges();
        cx.background_spawn(async move {
            filter_non_rendered_matches(query.search_str(&source), &non_rendered_ranges)
        })
    }

    fn active_match_index(
        &mut self,
        direction: Direction,
        matches: &[Self::Match],
        _token: SearchToken,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        if matches.is_empty() {
            return None;
        }

        let markdown = self.markdown.read(cx);
        let current_source_index = markdown
            .active_search_highlight()
            .and_then(|i| markdown.search_highlights().get(i))
            .map(|m| m.start)
            .or(self.active_source_index)
            .unwrap_or(0);

        match direction {
            Direction::Next => matches
                .iter()
                .position(|m| m.start >= current_source_index)
                .or(Some(0)),
            Direction::Prev => matches
                .iter()
                .rposition(|m| m.start <= current_source_index)
                .or(Some(matches.len().saturating_sub(1))),
        }
    }
}

/// `non_rendered_ranges` must be sorted by start and disjoint, as returned by
/// [`Markdown::non_rendered_source_ranges`]. Matches may arrive in any order.
fn filter_non_rendered_matches(
    matches: Vec<Range<usize>>,
    non_rendered_ranges: &[Range<usize>],
) -> Vec<Range<usize>> {
    matches
        .into_iter()
        .filter(|match_range| {
            let candidate =
                non_rendered_ranges.partition_point(|range| range.end <= match_range.start);

            non_rendered_ranges
                .get(candidate)
                .is_none_or(|range| range.start >= match_range.end)
        })
        .collect()
}

impl SerializableItem for MarkdownPreviewView {
    fn serialized_item_kind() -> &'static str {
        "MarkdownPreviewView"
    }

    fn deserialize(
        project: Entity<Project>,
        workspace: WeakEntity<Workspace>,
        workspace_id: WorkspaceId,
        item_id: ItemId,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Entity<Self>>> {
        let db = persistence::MarkdownPreviewDb::global(cx);
        window.spawn(cx, async move |cx| {
            let (abs_path, mode_value) = db
                .get_preview(item_id, workspace_id)?
                .context("No markdown preview entry found")?;
            let mode = MarkdownPreviewMode::from_db(mode_value);

            let (worktree, relative_path) = project
                .update(cx, |project, cx| {
                    project.find_or_create_worktree(abs_path.clone(), false, cx)
                })
                .await
                .context("Path not found")?;
            let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());

            let project_path = ProjectPath {
                worktree_id,
                path: relative_path,
            };

            let buffer = project
                .update(cx, |project, cx| project.open_buffer(project_path, cx))
                .await?;

            cx.update(|window, cx| {
                let language_registry = project.read(cx).languages().clone();
                let workspace_directory = workspace.upgrade().and_then(|workspace| {
                    workspace
                        .read(cx)
                        .project()
                        .read(cx)
                        .worktrees(cx)
                        .next()
                        .map(|tree| tree.read(cx).abs_path().to_path_buf())
                });
                let editor =
                    cx.new(|cx| Editor::for_buffer(buffer, Some(project.clone()), window, cx));
                MarkdownPreviewView::new(
                    mode,
                    editor,
                    workspace,
                    workspace_directory,
                    language_registry,
                    window,
                    cx,
                )
            })
        })
    }

    fn cleanup(
        workspace_id: WorkspaceId,
        alive_items: Vec<ItemId>,
        _window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<()>> {
        let db = persistence::MarkdownPreviewDb::global(cx);
        delete_unloaded_items(alive_items, workspace_id, "markdown_previews", &db, cx)
    }

    fn serialize(
        &mut self,
        workspace: &mut Workspace,
        item_id: ItemId,
        _closing: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<()>>> {
        let workspace_id = workspace.database_id()?;
        let editor = self.active_editor.as_ref()?.editor.clone();
        let buffer = editor.read(cx).buffer().read(cx).as_singleton()?;
        let file = buffer.read(cx).file()?;
        let worktree_id = file.worktree_id(cx);
        let abs_path = workspace
            .project()
            .read(cx)
            .worktree_for_id(worktree_id, cx)?
            .read(cx)
            .absolutize(file.path());
        let mode = self.mode.to_db();
        let db = persistence::MarkdownPreviewDb::global(cx);
        Some(cx.background_spawn(async move {
            db.save_preview(item_id, workspace_id, abs_path, mode).await
        }))
    }

    fn should_serialize(&self, event: &Self::Event) -> bool {
        matches!(
            event,
            MarkdownPreviewEvent::SourceEditorChanged
                | MarkdownPreviewEvent::SourceFileHandleChanged
        )
    }
}

mod persistence {
    use std::path::PathBuf;

    use db::{
        query,
        sqlez::{domain::Domain, thread_safe_connection::ThreadSafeConnection},
        sqlez_macros::sql,
    };
    use workspace::{ItemId, WorkspaceDb, WorkspaceId};

    pub struct MarkdownPreviewDb(ThreadSafeConnection);

    impl Domain for MarkdownPreviewDb {
        const NAME: &str = stringify!(MarkdownPreviewDb);

        const MIGRATIONS: &[&str] = &[sql!(
            CREATE TABLE markdown_previews (
                workspace_id INTEGER,
                item_id INTEGER,
                abs_path BLOB,
                mode INTEGER NOT NULL DEFAULT 0,

                PRIMARY KEY(workspace_id, item_id),
                FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
                ON DELETE CASCADE
            ) STRICT;
        )];
    }

    db::static_connection!(MarkdownPreviewDb, [WorkspaceDb]);

    impl MarkdownPreviewDb {
        query! {
            pub async fn save_preview(
                item_id: ItemId,
                workspace_id: WorkspaceId,
                abs_path: PathBuf,
                mode: i64
            ) -> Result<()> {
                INSERT OR REPLACE INTO markdown_previews(item_id, workspace_id, abs_path, mode)
                VALUES (?, ?, ?, ?)
            }
        }

        query! {
            pub fn get_preview(item_id: ItemId, workspace_id: WorkspaceId) -> Result<Option<(PathBuf, i64)>> {
                SELECT abs_path, mode
                FROM markdown_previews
                WHERE item_id = ? AND workspace_id = ?
            }
        }
    }
}

#[cfg(test)]
mod tests {

    use crate::{CloseAndReturnToEditor, EditEnter, StartEditing, StopEditing};
    use base64::Engine as _;
    use buffer_diff::BufferDiff;
    use editor::Editor;
    use gpui::{AppContext, Entity, Focusable as _, TestAppContext, WindowHandle};
    use image::ImageEncoder as _;
    use markdown::Markdown;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;
    use util::path;
    use util::rel_path::{RelPath, rel_path};
    use util::test::TempTree;
    use workspace::item::{Item, SerializableItem};
    use workspace::{
        AppState, ItemId, MultiWorkspace, SaveIntent, Workspace, WorkspaceId, open_paths,
    };

    use super::{
        ImageSource, MarkdownPreviewView, PreviewEditing, Resource, decode_image_destination,
        filter_non_rendered_matches, preview_path_with_position,
        resolve_preview_clipboard_image_src, resolve_preview_image, strip_workspace_root_prefix,
    };

    #[test]
    fn decodes_image_destinations_and_falls_back_on_malformed_escapes() {
        assert_eq!(
            decode_image_destination("images/a%20b.png"),
            "images/a b.png"
        );
        assert_eq!(decode_image_destination("plain.png"), "plain.png");
        // Invalid UTF-8 in a percent escape is the only reason `decode` fails;
        // the original text must survive so it is still treated as a local path.
        assert_eq!(decode_image_destination("bad%FF.png"), "bad%FF.png");
    }

    #[test]
    fn strips_both_workspace_root_prefixes() {
        assert_eq!(
            strip_workspace_root_prefix("/assets/pic.png"),
            Some("assets/pic.png")
        );
        assert_eq!(
            strip_workspace_root_prefix("\\assets\\pic.png"),
            Some("assets\\pic.png")
        );
        assert_eq!(strip_workspace_root_prefix("pic.png"), None);
        assert_eq!(strip_workspace_root_prefix(""), None);
    }

    #[test]
    fn filters_matches_in_non_rendered_link_source() {
        let matches = vec![1..9, 30..37, 58..65];
        let non_rendered_ranges = vec![0..1, 9..38];

        assert_eq!(
            filter_non_rendered_matches(matches, &non_rendered_ranges),
            vec![1..9, 58..65]
        );
    }

    #[test]
    fn filters_matches_regardless_of_match_order() {
        let non_rendered_ranges = vec![0..1, 9..38];

        assert_eq!(
            filter_non_rendered_matches(vec![58..65, 1..9, 30..37], &non_rendered_ranges),
            vec![58..65, 1..9]
        );
    }

    #[test]
    fn resolves_preview_link_positions_without_misclassifying_web_urls() {
        assert_eq!(
            preview_path_with_position("../src/main.rs:2:4", None),
            Some("../src/main.rs:2:4".to_owned())
        );
        assert_eq!(
            preview_path_with_position("guide.md", Some("L2")),
            Some("guide.md:2".to_owned())
        );
        assert_eq!(
            preview_path_with_position("guide.md", Some("L3:4")),
            Some("guide.md:3:4".to_owned())
        );
        assert_eq!(
            preview_path_with_position("guide.md", Some("L3C4")),
            Some("guide.md:3:4".to_owned())
        );
        assert_eq!(
            preview_path_with_position("guide.md", Some("L3C4-L8C10")),
            Some("guide.md:3:4".to_owned())
        );
        assert_eq!(
            preview_path_with_position("https://zed.dev/docs", None),
            None
        );
    }

    #[gpui::test]
    async fn leaves_remote_and_data_image_sources_to_default_clipboard_html_handling(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            assert_eq!(
                resolve_preview_clipboard_image_src("https://zed.dev/image.png", None, None, cx),
                None
            );
            assert_eq!(
                resolve_preview_clipboard_image_src(
                    "data:image/png;base64,abc123",
                    None,
                    None,
                    cx,
                ),
                None
            );
        });
    }

    #[gpui::test]
    async fn resolves_workspace_absolute_preview_image_path_and_rejects_missing(
        cx: &mut TestAppContext,
    ) {
        let tree = TempTree::new(json!({
            "docs": {},
            "test_image.png": "mock data"
        }));
        let workspace_directory = tree.path().to_path_buf();
        let base_directory = markdown_fixture_directory(&tree);
        let image_file = workspace_directory.join("test_image.png");

        cx.update(|cx| {
            for workspace_root_relative_path in ["/test_image.png", "\\test_image.png"] {
                let resolved = resolve_preview_image(
                    workspace_root_relative_path,
                    Some(&base_directory),
                    Some(&workspace_directory),
                    None,
                    None,
                    cx,
                );
                assert_resolved_preview_image_path(resolved, image_file.as_path());
            }

            let missing = resolve_preview_image(
                "/missing_image.png",
                Some(&base_directory),
                Some(&workspace_directory),
                None,
                None,
                cx,
            );
            assert!(missing.is_none());
        });
    }

    #[gpui::test]
    async fn resolves_remote_preview_image_through_project(cx: &mut TestAppContext) {
        use project::{Project, ProjectPath};

        init_test(cx);
        let fs = fs::FakeFs::new(cx.executor());
        let project = Project::test(fs, [], cx).await;
        let worktree_id = project.update(cx, |project, cx| {
            project
                .add_test_remote_worktree("/remote/project", cx)
                .read(cx)
                .id()
        });
        let source_project_path = ProjectPath {
            worktree_id,
            path: rel_path("docs/note.md").into(),
        };

        cx.update(|cx| {
            // Relative to the Markdown source's directory.
            let resolved = resolve_preview_image(
                "./pic.png",
                None,
                None,
                Some(&project),
                Some(&source_project_path),
                cx,
            );
            assert!(
                matches!(resolved, Some(ImageSource::Custom(_))),
                "a relative image in a remote worktree must load through the project image store"
            );

            // Workspace-root relative.
            let resolved = resolve_preview_image(
                "/assets/pic.png",
                None,
                None,
                Some(&project),
                Some(&source_project_path),
                cx,
            );
            assert!(matches!(resolved, Some(ImageSource::Custom(_))));

            // Web URLs are not fetched unless the user opts in, so the default build
            // substitutes a local placeholder instead of the remote resource.
            assert!(matches!(
                resolve_preview_image(
                    "https://example.com/pic.png",
                    None,
                    None,
                    Some(&project),
                    Some(&source_project_path),
                    cx,
                ),
                Some(ImageSource::Resource(Resource::Embedded(_)))
            ));
            assert!(
                resolve_preview_image(
                    "data:image/png;base64,AAAA",
                    None,
                    None,
                    Some(&project),
                    Some(&source_project_path),
                    cx,
                )
                .is_none()
            );
        });
    }

    #[gpui::test]
    async fn embeds_local_png_preview_image_in_clipboard_html(cx: &mut TestAppContext) {
        let tree = TempTree::new(json!({
            "docs": {}
        }));
        let base_directory = markdown_fixture_directory(&tree);
        let png_path = base_directory.join("image.png");
        let png_bytes = create_test_png_bytes([0x12, 0x34, 0x56, 0xFF]);
        std::fs::write(&png_path, &png_bytes).expect("write test png");

        cx.update(|cx| {
            let src = resolve_preview_clipboard_image_src(
                "image.png",
                Some(base_directory.as_path()),
                Some(tree.path()),
                cx,
            )
            .expect("clipboard image src");

            let encoded = src
                .strip_prefix("data:image/png;base64,")
                .expect("png data uri");
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .expect("decode png data uri");
            assert_eq!(decoded, png_bytes);
        });
    }

    #[gpui::test]
    async fn rendered_markdown_clipboard_item_embeds_local_preview_png(cx: &mut TestAppContext) {
        let tree = TempTree::new(json!({
            "docs": {}
        }));
        let base_directory = markdown_fixture_directory(&tree);
        let png_path = base_directory.join("image.png");
        let png_bytes = create_test_png_bytes([0xAB, 0xCD, 0xEF, 0xFF]);
        std::fs::write(&png_path, &png_bytes).expect("write test png");

        let markdown = cx.new(|cx| Markdown::new("![Alt](image.png)".into(), None, None, cx));
        markdown.update(cx, |markdown, _cx| {
            let base_directory = base_directory.clone();
            let workspace_directory = tree.path().to_path_buf();
            markdown.set_clipboard_image_src_resolver(move |dest_url, app| {
                resolve_preview_clipboard_image_src(
                    dest_url,
                    Some(base_directory.as_path()),
                    Some(workspace_directory.as_path()),
                    app,
                )
            });
        });
        cx.run_until_parked();

        let item = markdown.read_with(cx, |markdown, cx| {
            markdown.rendered_clipboard_item_for_document(cx)
        });
        let html = item.html().expect("html clipboard payload");
        let prefix = "<p><img src=\"data:image/png;base64,";
        let suffix = "\" alt=\"Alt\"></p>";
        assert!(html.starts_with(prefix), "unexpected html: {html}");
        assert!(html.ends_with(suffix), "unexpected html: {html}");

        let encoded = &html[prefix.len()..html.len() - suffix.len()];
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("decode png data uri");
        assert_eq!(decoded, png_bytes);
        assert_eq!(item.text().as_deref(), Some("Alt"));
    }

    #[gpui::test]
    async fn rasterizes_local_svg_preview_image_for_clipboard_html(cx: &mut TestAppContext) {
        let tree = TempTree::new(json!({
            "docs": {}
        }));
        let base_directory = markdown_fixture_directory(&tree);
        let svg_path = base_directory.join("image.svg");
        std::fs::write(
            &svg_path,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="1">
<rect width="2" height="1" fill="#38BDF8"/>
</svg>"##,
        )
        .expect("write test svg");

        cx.update(|cx| {
            let src = resolve_preview_clipboard_image_src(
                "image.svg",
                Some(base_directory.as_path()),
                Some(tree.path()),
                cx,
            )
            .expect("clipboard image src");

            let encoded = src
                .strip_prefix("data:image/png;base64,")
                .expect("png data uri");
            let decoded = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .expect("decode png data uri");
            assert_eq!(&decoded[..8], b"\x89PNG\r\n\x1a\n");

            let image = image::load_from_memory_with_format(&decoded, image::ImageFormat::Png)
                .expect("decode generated png");
            assert_eq!(image.width(), 2);
            assert_eq!(image.height(), 1);
        });
    }

    #[gpui::test]
    async fn falls_back_to_file_url_for_unknown_local_clipboard_image(cx: &mut TestAppContext) {
        let tree = TempTree::new(json!({
            "docs": {}
        }));
        let base_directory = markdown_fixture_directory(&tree);
        let image_path = base_directory.join("image.unknown");
        std::fs::write(&image_path, b"not-an-image").expect("write unknown image file");

        cx.update(|cx| {
            let src = resolve_preview_clipboard_image_src(
                "image.unknown",
                Some(base_directory.as_path()),
                Some(tree.path()),
                cx,
            )
            .expect("clipboard image src");

            assert_eq!(
                src,
                url::Url::from_file_path(&image_path)
                    .expect("valid file url")
                    .to_string()
            );
        });
    }

    #[gpui::test]
    async fn falls_back_to_file_url_for_invalid_local_svg_clipboard_image(cx: &mut TestAppContext) {
        let tree = TempTree::new(json!({
            "docs": {}
        }));
        let base_directory = markdown_fixture_directory(&tree);
        let image_path = base_directory.join("broken.svg");
        std::fs::write(&image_path, b"<svg><broken>").expect("write invalid svg file");

        cx.update(|cx| {
            let src = resolve_preview_clipboard_image_src(
                "broken.svg",
                Some(base_directory.as_path()),
                Some(tree.path()),
                cx,
            )
            .expect("clipboard image src");

            assert_eq!(
                src,
                url::Url::from_file_path(&image_path)
                    .expect("valid file url")
                    .to_string()
            );
        });
    }

    #[gpui::test]
    async fn toggles_task_checkbox_and_saves_when_preview_is_active(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "todo.md": "- [ ] Finish work\n"
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/todo.md"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let preview = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let editor: Entity<Editor> = workspace
                    .read(cx)
                    .active_item(cx)
                    .and_then(|item| item.act_as::<Editor>(cx))
                    .unwrap();

                workspace.update(cx, |workspace, cx| {
                    let preview = MarkdownPreviewView::create_markdown_view(
                        workspace,
                        editor.clone(),
                        window,
                        cx,
                    );
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    preview
                })
            })
            .unwrap();
        cx.run_until_parked();

        let save_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace: Entity<Workspace> = multi_workspace.workspace().clone();
                let view_handle = preview.downgrade();
                assert!(preview.read(cx).focus_handle.contains_focused(window, cx));
                preview.update(cx, |preview, cx| {
                    let editor = preview.active_editor.as_ref().unwrap().editor.clone();
                    MarkdownPreviewView::apply_checkbox_toggle_to_editor(&editor, 2..5, true, cx);
                });
                MarkdownPreviewView::refresh_preview(view_handle, window, cx);

                workspace.update(cx, |workspace: &mut Workspace, cx| {
                    workspace.save_active_item(SaveIntent::Save, window, cx)
                })
            })
            .unwrap();

        save_task.await.unwrap();
        cx.run_until_parked();

        assert_eq!(
            app_state
                .fs
                .load(path!("/dir/todo.md").as_ref())
                .await
                .unwrap(),
            "- [x] Finish work\n"
        );
    }

    #[gpui::test]
    async fn start_editing_writes_through_to_the_buffer(cx: &mut TestAppContext) {
        let (multi_workspace, editor) = open_markdown_file(cx, "notes.md", "Hello\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        // `Window::dispatch_action` defers the dispatch to the next frame, so each
        // step has to let the effect queue drain before checking the outcome.
        multi_workspace
            .update(cx, |_, window, cx| {
                assert_eq!(preview.read(cx).editing, PreviewEditing::Reading);
                window.dispatch_action(Box::new(StartEditing), cx);
            })
            .unwrap();
        cx.run_until_parked();
        multi_workspace
            .update(cx, |_, _, cx| {
                assert_eq!(
                    preview.read(cx).editing,
                    PreviewEditing::Editing,
                    "the action puts the preview into the editing state"
                );
            })
            .unwrap();

        multi_workspace
            .update(cx, |_, window, cx| {
                preview.update(cx, |preview, cx| preview.set_editing_caret(Some(5), cx));
                window.dispatch_action(Box::new(EditEnter), cx);
            })
            .unwrap();
        cx.run_until_parked();

        multi_workspace
            .update(cx, |_, window, cx| {
                window.dispatch_action(Box::new(StopEditing), cx);
            })
            .unwrap();
        cx.run_until_parked();
        multi_workspace
            .update(cx, |_, _, cx| {
                assert_eq!(preview.read(cx).editing, PreviewEditing::Reading);
                assert_eq!(preview.read(cx).editing_caret, None);
            })
            .unwrap();

        let contents = editor.read_with(cx, |editor, cx| {
            editor.buffer().read(cx).snapshot(cx).text()
        });
        assert_eq!(
            contents, "Hello\n\n",
            "Enter in the preview inserts a new line into the source"
        );
    }

    #[gpui::test]
    async fn preview_uses_buffer_contents_instead_of_diff_contents(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "note.md": "new\n"
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/note.md"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let preview = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    let editor: Entity<Editor> = workspace
                        .active_item(cx)
                        .and_then(|item| item.act_as::<Editor>(cx))
                        .unwrap();
                    let buffer = editor.read(cx).buffer().read(cx).as_singleton().unwrap();
                    let diff = cx.new(|cx| {
                        BufferDiff::new_with_base_text(
                            "old\n",
                            &buffer.read(cx).text_snapshot(),
                            cx,
                        )
                    });
                    let multibuffer = editor.read(cx).buffer().clone();
                    multibuffer.update(cx, |multibuffer, cx| {
                        multibuffer.add_diff(diff, cx);
                        multibuffer.set_all_diff_hunks_expanded(cx);
                    });

                    let diff_text = multibuffer.read(cx).snapshot(cx).text();
                    assert!(diff_text.contains("old"));
                    assert!(diff_text.contains("new"));

                    let preview =
                        MarkdownPreviewView::create_markdown_view(workspace, editor, window, cx);
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    preview
                })
            })
            .unwrap();
        cx.run_until_parked();

        assert_eq!(
            preview.read_with(cx, |preview, cx| preview
                .markdown
                .read(cx)
                .source()
                .to_string()),
            "new\n"
        );
    }

    #[gpui::test]
    async fn force_closing_preview_preserves_source_editor_changes(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "todo.md": "- [ ] Finish work\n"
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/todo.md"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let (preview, editor) = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                let editor: Entity<Editor> = workspace
                    .read(cx)
                    .active_item(cx)
                    .and_then(|item| item.act_as::<Editor>(cx))
                    .unwrap();

                let preview = workspace.update(cx, |workspace, cx| {
                    let preview = MarkdownPreviewView::create_markdown_view(
                        workspace,
                        editor.clone(),
                        window,
                        cx,
                    );
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    preview
                });

                (preview, editor)
            })
            .unwrap();
        cx.run_until_parked();

        multi_workspace
            .update(cx, |_, window, cx| {
                let view_handle = preview.downgrade();
                assert!(preview.read(cx).focus_handle.contains_focused(window, cx));
                MarkdownPreviewView::apply_checkbox_toggle_to_editor(&editor, 2..5, true, cx);
                MarkdownPreviewView::refresh_preview(view_handle, window, cx);
            })
            .unwrap();

        assert_eq!(
            editor.read_with(cx, |editor, cx| editor.buffer().read(cx).read(cx).text()),
            "- [x] Finish work\n"
        );

        let close_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.close_item_by_id(preview.entity_id(), SaveIntent::Skip, window, cx)
                    })
                })
            })
            .unwrap();

        close_task.await.unwrap();
        cx.run_until_parked();

        assert_eq!(
            editor.read_with(cx, |editor, cx| editor.buffer().read(cx).read(cx).text()),
            "- [x] Finish work\n"
        );
    }

    #[gpui::test]
    async fn tab_context_menu_offers_show_source(cx: &mut TestAppContext) {
        let (multi_workspace, _editor) =
            open_markdown_file(cx, "note.md", "# Note\n\nBody text\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        multi_workspace
            .update(cx, |_, window, cx| {
                let actions = preview.update(cx, |preview, cx| {
                    preview.tab_extra_context_menu_actions(window, cx)
                });
                let [(label, action)] = actions.as_slice() else {
                    panic!("expected exactly one tab menu action");
                };
                assert_eq!(label.as_ref(), "Show Source");
                assert!(action.as_any().is::<CloseAndReturnToEditor>());
            })
            .unwrap();
    }

    #[gpui::test]
    async fn tab_context_menu_offers_show_source_for_inactive_preview(cx: &mut TestAppContext) {
        let (multi_workspace, editor) =
            open_markdown_file(cx, "note.md", "# Note\n\nBody text\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    assert!(workspace.activate_item(&editor, true, true, window, cx));
                });
                let actions = preview.update(cx, |preview, cx| {
                    preview.tab_extra_context_menu_actions(window, cx)
                });
                let [(label, action)] = actions.as_slice() else {
                    panic!("expected exactly one tab menu action");
                };
                assert_eq!(label.as_ref(), "Show Source");
                assert!(action.as_any().is::<CloseAndReturnToEditor>());
            })
            .unwrap();
    }

    #[gpui::test]
    async fn tab_context_menu_offers_open_preview_for_inactive_editor(cx: &mut TestAppContext) {
        let (multi_workspace, editor) =
            open_markdown_file(cx, "note.md", "# Note\n\nBody text\n").await;
        editor.update(cx, |editor, cx| {
            let buffer = editor.buffer().read(cx).as_singleton().unwrap();
            buffer.update(cx, |buffer, cx| {
                buffer.set_language(
                    Some(Arc::new(language::Language::new(
                        markdown_language_config(),
                        None,
                    ))),
                    cx,
                );
            });
        });

        multi_workspace
            .update(cx, |_, window, cx| {
                let actions = editor.update(cx, |editor, cx| {
                    editor.tab_extra_context_menu_actions(window, cx)
                });
                let [(label, _)] = actions.as_slice() else {
                    panic!("expected exactly one tab menu action");
                };
                assert_eq!(label.as_ref(), "Open Markdown Preview");
            })
            .unwrap();

        open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        multi_workspace
            .update(cx, |_, window, cx| {
                let actions = editor.update(cx, |editor, cx| {
                    editor.tab_extra_context_menu_actions(window, cx)
                });
                let [(label, _)] = actions.as_slice() else {
                    panic!("expected exactly one tab menu action");
                };
                assert_eq!(label.as_ref(), "Open Markdown Preview");
            })
            .unwrap();
    }

    #[gpui::test]
    async fn splitting_preview_clones_into_new_pane(cx: &mut TestAppContext) {
        let (multi_workspace, _) = open_markdown_file(cx, "note.md", "# Note\n\nBody text\n").await;
        let _preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        let new_pane = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    workspace.split_and_clone(
                        workspace.active_pane().clone(),
                        workspace::SplitDirection::Right,
                        window,
                        cx,
                    )
                })
            })
            .unwrap()
            .await
            .unwrap();
        cx.run_until_parked();

        new_pane.read_with(cx, |pane, _| {
            assert!(
                pane.active_item()
                    .and_then(|item| item.downcast::<MarkdownPreviewView>())
                    .is_some(),
                "splitting a preview should clone it into a new pane"
            );
        });
    }

    #[gpui::test]
    async fn close_and_return_to_editor_closes_preview_and_focuses_source_editor(
        cx: &mut TestAppContext,
    ) {
        let (multi_workspace, editor) =
            open_markdown_file(cx, "note.md", "# Note\n\nBody text\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        dispatch_close_and_return_to_editor(cx, &multi_workspace, &preview);
        cx.run_until_parked();

        assert_editor_is_active_and_focused(cx, &multi_workspace, &editor);
        assert_no_markdown_preview_items(cx, &multi_workspace);
    }

    #[gpui::test]
    async fn close_and_return_to_editor_reopens_source_editor_when_editor_tab_was_closed(
        cx: &mut TestAppContext,
    ) {
        let (multi_workspace, editor) = open_markdown_file(cx, "note.md", "# Note\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);
        cx.run_until_parked();

        let close_editor_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.close_item_by_id(editor.entity_id(), SaveIntent::Skip, window, cx)
                    })
                })
            })
            .unwrap();
        close_editor_task.await.unwrap();
        cx.run_until_parked();

        multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().read(cx);
                assert!(
                    preview.read(cx).focus_handle.contains_focused(window, cx),
                    "preview should remain focused after closing the source editor tab"
                );
                assert!(
                    workspace
                        .items_of_type::<Editor>(cx)
                        .all(|open_editor| open_editor != editor),
                    "source editor should no longer be open in any pane"
                );
                assert_eq!(
                    workspace.items_of_type::<MarkdownPreviewView>(cx).count(),
                    1
                );
            })
            .unwrap();

        dispatch_close_and_return_to_editor(cx, &multi_workspace, &preview);
        cx.run_until_parked();

        assert_editor_is_active_and_focused(cx, &multi_workspace, &editor);
        assert_no_markdown_preview_items(cx, &multi_workspace);
    }

    #[gpui::test]
    async fn preview_serialized_path_updates_when_source_file_is_renamed(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "todo.md": "![image](image.png)\n",
                    "subdir": {},
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let open_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    let worktree_id = workspace
                        .project()
                        .read(cx)
                        .worktrees(cx)
                        .next()
                        .unwrap()
                        .read(cx)
                        .id();
                    workspace.open_path((worktree_id, rel_path("todo.md")), None, true, window, cx)
                })
            })
            .unwrap();
        open_task.await.unwrap();
        cx.run_until_parked();

        let (preview, project, workspace_id) = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    workspace.set_random_database_id();
                    let workspace_id = workspace.database_id().unwrap();
                    let project = workspace.project().clone();
                    let editor: Entity<Editor> = workspace
                        .active_item(cx)
                        .and_then(|item| item.act_as::<Editor>(cx))
                        .unwrap();
                    let preview =
                        MarkdownPreviewView::create_markdown_view(workspace, editor, window, cx);
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    (preview, project, workspace_id)
                })
            })
            .unwrap();
        let workspace_serialization_tasks = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.flush_all_serialization(window, cx)
            })
            .unwrap();
        for task in workspace_serialization_tasks {
            task.await;
        }

        let serialize_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    preview
                        .update(cx, |preview, cx| {
                            preview.serialize(workspace, cx.entity_id().as_u64(), false, window, cx)
                        })
                        .unwrap()
                })
            })
            .unwrap();
        serialize_task.await.unwrap();

        assert_eq!(
            saved_preview_path(cx, preview.entity_id().as_u64(), workspace_id),
            PathBuf::from(path!("/dir/todo.md"))
        );

        let (entry_id, worktree_id, destination_path) = preview.read_with(cx, |preview, cx| {
            let editor = &preview.active_editor.as_ref().unwrap().editor;
            let buffer = editor.read(cx).buffer().read(cx).as_singleton().unwrap();
            let buffer = buffer.read(cx);
            let file = buffer.file().unwrap();
            let worktree_id = file.worktree_id(cx);
            let source_path = file.path();
            let mut destination_path = source_path.to_rel_path_buf();
            destination_path.pop();
            destination_path.push(rel_path("subdir/renamed.md"));
            let worktree = project.read(cx).worktree_for_id(worktree_id, cx).unwrap();
            let entry_id = worktree.read(cx).entry_for_path(source_path).unwrap().id;
            (
                entry_id,
                worktree_id,
                destination_path.as_rel_path().into_arc(),
            )
        });
        project
            .update(cx, |project, cx| {
                project.rename_entry(entry_id, (worktree_id, destination_path).into(), cx)
            })
            .await
            .unwrap();
        wait_for_preview_serialization(cx).await;

        assert_eq!(
            preview.read_with(cx, |preview, _| preview.base_directory.clone()),
            Some(PathBuf::from(path!("/dir/subdir")))
        );
        assert_eq!(
            saved_preview_path(cx, preview.entity_id().as_u64(), workspace_id),
            PathBuf::from(path!("/dir/subdir/renamed.md"))
        );
    }

    #[gpui::test]
    async fn follow_preview_serialized_path_updates_when_followed_editor_changes(
        cx: &mut TestAppContext,
    ) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "a.md": "# A\n",
                    "b.md": "# B\n",
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let worktree_id = multi_workspace
            .update(cx, |multi_workspace, _, cx| {
                multi_workspace
                    .workspace()
                    .read(cx)
                    .project()
                    .read(cx)
                    .worktrees(cx)
                    .next()
                    .unwrap()
                    .read(cx)
                    .id()
            })
            .unwrap();

        let open_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.open_path((worktree_id, rel_path("a.md")), None, true, window, cx)
                })
            })
            .unwrap();
        let opened_item = open_task.await.unwrap();
        cx.run_until_parked();
        let editor_a = cx.update(|cx| opened_item.act_as::<Editor>(cx).unwrap());

        let open_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.open_path((worktree_id, rel_path("b.md")), None, true, window, cx)
                })
            })
            .unwrap();
        let opened_item = open_task.await.unwrap();
        cx.run_until_parked();
        let editor_b = cx.update(|cx| opened_item.act_as::<Editor>(cx).unwrap());
        let editor_b_path = editor_source_path(cx, &editor_b);
        assert_eq!(editor_b_path.as_ref(), rel_path("b.md"));

        let (preview, workspace_id) = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    workspace.set_random_database_id();
                    let workspace_id = workspace.database_id().unwrap();
                    let preview = MarkdownPreviewView::create_following_markdown_view(
                        workspace, editor_a, window, cx,
                    );
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    (preview, workspace_id)
                })
            })
            .unwrap();
        let workspace_serialization_tasks = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.flush_all_serialization(window, cx)
            })
            .unwrap();
        for task in workspace_serialization_tasks {
            task.await;
        }
        wait_for_preview_serialization(cx).await;

        let serialize_task = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    preview
                        .update(cx, |preview, cx| {
                            preview.serialize(workspace, cx.entity_id().as_u64(), false, window, cx)
                        })
                        .unwrap()
                })
            })
            .unwrap();
        serialize_task.await.unwrap();

        assert_eq!(
            saved_preview_path(cx, preview.entity_id().as_u64(), workspace_id),
            PathBuf::from(path!("/dir/a.md"))
        );

        multi_workspace
            .update(cx, |_, window, cx| {
                preview.update(cx, |preview, cx| {
                    preview.set_editor(editor_b, window, cx);
                });
            })
            .unwrap();
        wait_for_preview_serialization(cx).await;

        let followed_path = preview_source_path(cx, &preview);
        assert_eq!(followed_path.as_ref(), rel_path("b.md"));

        assert_eq!(
            saved_preview_path(cx, preview.entity_id().as_u64(), workspace_id),
            PathBuf::from(path!("/dir/b.md")),
            "a Follow preview should persist the source editor it most recently followed"
        );
    }

    #[gpui::test]
    async fn default_preview_stays_bound_to_invoking_editor_across_splits(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({
                    "todo.md": "- [ ] Finish work\n"
                }),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/todo.md"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let (preview, second_editor) = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    let first_editor: Entity<Editor> = workspace
                        .active_item(cx)
                        .and_then(|item| item.act_as::<Editor>(cx))
                        .unwrap();
                    let buffer = first_editor
                        .read(cx)
                        .buffer()
                        .read(cx)
                        .as_singleton()
                        .unwrap();
                    let project = workspace.project().clone();

                    let second_editor =
                        cx.new(|cx| Editor::for_buffer(buffer, Some(project), window, cx));
                    let new_pane = workspace.split_pane(
                        workspace.active_pane().clone(),
                        workspace::SplitDirection::Right,
                        window,
                        cx,
                    );
                    new_pane.update(cx, |pane, cx| {
                        pane.add_item(
                            Box::new(second_editor.clone()),
                            true,
                            true,
                            None,
                            window,
                            cx,
                        )
                    });

                    let preview = MarkdownPreviewView::create_markdown_view(
                        workspace,
                        second_editor.clone(),
                        window,
                        cx,
                    );
                    new_pane.update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    (preview, second_editor)
                })
            })
            .unwrap();
        cx.run_until_parked();

        let bound_editor = preview.read_with(cx, |preview, _| {
            preview.active_editor.as_ref().unwrap().editor.clone()
        });
        assert_eq!(
            bound_editor, second_editor,
            "a Default preview must stay bound to the editor it was opened from, not another \
             editor that happens to share the same buffer in a different split"
        );
    }

    #[gpui::test]
    async fn preview_tab_tooltip_matches_source_file_path(cx: &mut TestAppContext) {
        let (multi_workspace, source_editor) =
            open_markdown_file(cx, "guide.md", "# Guide\n").await;
        let preview = open_preview_for_active_editor(cx, &multi_workspace);

        let source_tooltip = source_editor.read_with(cx, |editor, cx| editor.tab_tooltip_text(cx));
        assert!(source_tooltip.is_some());
        assert_eq!(
            preview.read_with(cx, |preview, cx| preview.tab_tooltip_text(cx)),
            source_tooltip
        );
    }

    #[gpui::test]
    async fn go_back_returns_to_preview_after_opening_another_file(cx: &mut TestAppContext) {
        let app_state = init_test(cx);
        app_state
            .fs
            .as_fake()
            .insert_tree(
                path!("/dir"),
                json!({"note.md": "# Note\n", "other.txt": "Other File\n"}),
            )
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/note.md"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let preview = open_preview_for_active_editor(cx, &multi_workspace);

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir/other.txt"))],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();
        cx.run_until_parked();

        let go_back = multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                multi_workspace.workspace().update(cx, |workspace, cx| {
                    let pane = workspace.active_pane().downgrade();
                    workspace.go_back(pane, window, cx)
                })
            })
            .unwrap();
        go_back.await.unwrap();
        cx.run_until_parked();

        multi_workspace
            .update(cx, |multi_workspace, _, cx| {
                assert_eq!(
                    multi_workspace
                        .workspace()
                        .read(cx)
                        .active_item_as::<MarkdownPreviewView>(cx),
                    Some(preview.clone()),
                    "going back should return to the preview"
                );
            })
            .unwrap();
    }

    async fn open_markdown_file(
        cx: &mut TestAppContext,
        file_name: &str,
        contents: &str,
    ) -> (WindowHandle<MultiWorkspace>, Entity<Editor>) {
        let app_state = init_test(cx);
        let mut entries = serde_json::Map::new();
        entries.insert(file_name.to_string(), json!(contents));
        app_state
            .fs
            .as_fake()
            .insert_tree(path!("/dir"), serde_json::Value::Object(entries))
            .await;

        cx.update(|cx| {
            open_paths(
                &[PathBuf::from(path!("/dir")).join(file_name)],
                app_state.clone(),
                workspace::OpenOptions::default(),
                cx,
            )
        })
        .await
        .unwrap();

        let multi_workspace = cx.update(|cx| cx.windows()[0].downcast::<MultiWorkspace>().unwrap());
        let editor = multi_workspace
            .update(cx, |multi_workspace, _, cx| {
                multi_workspace
                    .workspace()
                    .read(cx)
                    .active_item_as::<Editor>(cx)
                    .unwrap()
            })
            .unwrap();
        (multi_workspace, editor)
    }

    fn markdown_language_config() -> language::LanguageConfig {
        language::LanguageConfig {
            name: "Markdown".into(),
            matcher: language::LanguageMatcher {
                path_suffixes: vec!["md".to_string(), "markdown".to_string()],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn open_preview_for_active_editor(
        cx: &mut TestAppContext,
        multi_workspace: &WindowHandle<MultiWorkspace>,
    ) -> Entity<MarkdownPreviewView> {
        multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().clone();
                workspace.update(cx, |workspace, cx| {
                    let editor: Entity<Editor> = workspace.active_item_as(cx).unwrap();
                    let preview =
                        MarkdownPreviewView::create_markdown_view(workspace, editor, window, cx);
                    workspace.active_pane().update(cx, |pane, cx| {
                        pane.add_item(Box::new(preview.clone()), true, true, None, window, cx)
                    });
                    preview
                })
            })
            .unwrap()
    }

    fn dispatch_close_and_return_to_editor(
        cx: &mut TestAppContext,
        multi_workspace: &WindowHandle<MultiWorkspace>,
        preview: &Entity<MarkdownPreviewView>,
    ) {
        multi_workspace
            .update(cx, |_, window, cx| {
                assert!(
                    preview.read(cx).focus_handle.contains_focused(window, cx),
                    "preview must be focused for the keyboard action to dispatch to it"
                );
                window.dispatch_action(Box::new(CloseAndReturnToEditor), cx);
            })
            .unwrap();
    }

    fn assert_editor_is_active_and_focused(
        cx: &mut TestAppContext,
        multi_workspace: &WindowHandle<MultiWorkspace>,
        expected_editor: &Entity<Editor>,
    ) {
        multi_workspace
            .update(cx, |multi_workspace, window, cx| {
                let workspace = multi_workspace.workspace().read(cx);
                let active_editor = workspace.active_item_as::<Editor>(cx).unwrap();
                assert_eq!(active_editor, *expected_editor);
                assert!(
                    expected_editor
                        .read(cx)
                        .focus_handle(cx)
                        .contains_focused(window, cx),
                    "source editor should be focused"
                );
            })
            .unwrap();
    }

    fn assert_no_markdown_preview_items(
        cx: &mut TestAppContext,
        multi_workspace: &WindowHandle<MultiWorkspace>,
    ) {
        multi_workspace
            .update(cx, |multi_workspace, _, cx| {
                assert_eq!(
                    multi_workspace
                        .workspace()
                        .read(cx)
                        .items_of_type::<MarkdownPreviewView>(cx)
                        .count(),
                    0
                );
            })
            .unwrap();
    }

    fn init_test(cx: &mut TestAppContext) -> Arc<AppState> {
        cx.update(|cx| {
            cx.set_global(db::AppDatabase::test_new());
            let state = AppState::test(cx);
            i18n::init(cx);
            editor::init(cx);
            crate::init(cx);
            state
        })
    }

    async fn wait_for_preview_serialization(cx: &mut TestAppContext) {
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_millis(250));
        cx.run_until_parked();
    }

    fn saved_preview_path(
        cx: &mut TestAppContext,
        item_id: ItemId,
        workspace_id: WorkspaceId,
    ) -> PathBuf {
        cx.update(|cx| {
            super::persistence::MarkdownPreviewDb::global(cx)
                .get_preview(item_id, workspace_id)
                .unwrap()
                .unwrap()
                .0
        })
    }

    fn preview_source_path(
        cx: &mut TestAppContext,
        preview: &Entity<MarkdownPreviewView>,
    ) -> Arc<RelPath> {
        let editor = preview.read_with(cx, |preview, _| {
            preview.active_editor.as_ref().unwrap().editor.clone()
        });
        editor_source_path(cx, &editor)
    }

    fn editor_source_path(cx: &mut TestAppContext, editor: &Entity<Editor>) -> Arc<RelPath> {
        editor.read_with(cx, |editor, cx| {
            let buffer = editor.buffer().read(cx).as_singleton().unwrap();
            buffer.read(cx).file().unwrap().path().clone()
        })
    }

    fn markdown_fixture_directory(tree: &TempTree) -> PathBuf {
        tree.path().join("docs")
    }

    #[track_caller]
    fn assert_resolved_preview_image_path(
        resolved: Option<ImageSource>,
        expected_path: &std::path::Path,
    ) {
        match resolved {
            Some(ImageSource::Resource(Resource::Path(path))) => {
                assert_eq!(path.as_ref(), expected_path);
            }
            _ => panic!("Expected preview image to resolve to a local path"),
        }
    }

    fn create_test_png_bytes(color: [u8; 4]) -> Vec<u8> {
        let mut png = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder
            .write_image(&color, 1, 1, image::ExtendedColorType::Rgba8)
            .expect("encode png");
        png
    }
}

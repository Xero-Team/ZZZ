mod clipboard_html;
pub mod html;
mod markdown_editing;
mod math;
mod mermaid;
pub mod parser;
mod path_range;
mod selection;
#[cfg(test)]
mod spec_compat;

use base64::Engine as _;
use gpui::EdgesRefinement;
use gpui::HitboxBehavior;
use gpui::TextLineBreaking;
use gpui::UnderlineStyle;
use i18n::tr;
use language::LanguageName;

use log::Level;
use math::{
    MathState, ParsedMarkdownMath, block_math_for_paragraph, extract_math_expressions,
    fenced_math_at, math_for_text_range, render_math, shield_math_events,
};
pub use mermaid::mermaid_theme;
use mermaid::{
    MermaidState, ParsedMarkdownMermaidDiagram, extract_mermaid_diagrams, render_mermaid_diagram,
};
pub use path_range::{LineCol, PathWithRange};
use settings::Settings as _;
use smallvec::SmallVec;
use theme_settings::ThemeSettings;
use ui::Checkbox;
use ui::CopyButton;
use util::maybe;

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::mem;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use collections::{HashMap, HashSet};
use gpui::{
    AnyElement, App, BorderStyle, Bounds, ClipboardItem, CursorStyle, DispatchPhase, Edges, Entity,
    FocusHandle, Focusable, FontStyle, FontWeight, GlobalElementId, Hitbox, Hsla, Image,
    ImageFormat, ImageSource, InputHandler, KeyContext, Length, MouseButton, MouseDownEvent,
    MouseEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollHandle, Stateful,
    StrikethroughStyle, StyleRefinement, StyledText, Subscription, Task, TextAlign, TextLayout,
    TextRun, TextStyle, TextStyleRefinement, UTF16Selection, WrappedLineLayout, actions, img,
    point, quad, relative, size,
};
use language::{Bias, CharClassifier, Language, LanguageRegistry, OffsetUtf16, Rope};
use parser::CodeBlockMetadata;
use parser::{
    MarkdownEvent, MarkdownTag, MarkdownTagEnd, ParsedMetadataBlock, parse_links_only,
    parse_markdown_with_options,
};
use pulldown_cmark::{Alignment, BlockQuoteKind};
use sum_tree::TreeMap;
use theme::{SyntaxTheme, Theme};
use ui::{ScrollAxes, Scrollbars, Tooltip, WithScrollbar, prelude::*};
use util::ResultExt;

use crate::parser::CodeBlockKind;
use clipboard_html::{
    basic_html_from_plain_text, html_fragment_for_selection, plain_text_for_selection,
};
use markdown_editing::{EditingRender, RawBlock, clamp_source_offset};

const MERMAID_MAX_ZOOM: f32 = 2.0;
/// Zoom levels within this distance of 1.0 snap back to exactly 1.0.
const MERMAID_ZOOM_SNAP_TOLERANCE: f32 = 0.05;
const MERMAID_ZOOM_DEBOUNCE: Duration = Duration::from_millis(300);

/// A callback function that can be used to customize the style of links based on the destination URL.
/// If the callback returns `None`, the default link style will be used.
type LinkStyleCallback = Rc<dyn Fn(&str, &App) -> Option<TextStyleRefinement>>;
pub type CodeSpanLinkCallback = Arc<dyn Fn(&str, &App) -> Option<SharedString> + 'static>;
type SourceClickCallback = Box<dyn Fn(usize, usize, &mut Window, &mut App) -> bool>;
type CheckboxToggleCallback = Rc<dyn Fn(Range<usize>, bool, &mut Window, &mut App)>;
type ClipboardImageSrcResolver = Arc<dyn Fn(&str, &App) -> Option<String> + 'static>;
/// Invoked when a Mermaid diagram's zoom level changes so an enclosing scroll
/// container can preserve its position.
pub type MermaidZoomCallback = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, Default)]
pub struct BlockQuoteKindColors {
    pub note: Hsla,
    pub tip: Hsla,
    pub important: Hsla,
    pub warning: Hsla,
    pub caution: Hsla,
}

impl BlockQuoteKindColors {
    fn for_kind(&self, kind: Option<BlockQuoteKind>, default: Hsla) -> Hsla {
        match kind {
            Some(BlockQuoteKind::Note) => self.note,
            Some(BlockQuoteKind::Tip) => self.tip,
            Some(BlockQuoteKind::Important) => self.important,
            Some(BlockQuoteKind::Warning) => self.warning,
            Some(BlockQuoteKind::Caution) => self.caution,
            None => default,
        }
    }
}

#[derive(Clone, Default)]
pub struct HeadingLevelStyles {
    pub h1: Option<TextStyleRefinement>,
    pub h2: Option<TextStyleRefinement>,
    pub h3: Option<TextStyleRefinement>,
    pub h4: Option<TextStyleRefinement>,
    pub h5: Option<TextStyleRefinement>,
    pub h6: Option<TextStyleRefinement>,
}

#[derive(Clone)]
pub struct MarkdownStyle {
    pub base_text_style: TextStyle,
    pub container_style: StyleRefinement,
    pub code_block: StyleRefinement,
    pub code_block_overflow_x_scroll: bool,
    pub inline_code: TextStyleRefinement,
    pub block_quote: TextStyleRefinement,
    pub link: TextStyleRefinement,
    pub link_callback: Option<LinkStyleCallback>,
    pub rule_color: Hsla,
    pub block_quote_border_color: Hsla,
    pub block_quote_kind_colors: BlockQuoteKindColors,
    pub syntax: Arc<SyntaxTheme>,
    pub selection_background_color: Hsla,
    pub heading: StyleRefinement,
    pub heading_level_styles: Option<HeadingLevelStyles>,
    pub heading_border_color: Option<Hsla>,
    pub paragraph_spacing: Pixels,
    pub paragraph_line_height: DefiniteLength,
    pub list_spacing: Pixels,
    pub table_cell_padding: Point<Pixels>,
    pub height_is_multiple_of_line_height: bool,
    pub prevent_mouse_interaction: bool,
    pub table_columns_min_size: bool,
    pub soft_break_as_hard_break: bool,
    pub rounded_images: bool,
    /// Theme used for palette lookups during rendering. Falls back to the
    /// active theme when `None`.
    pub theme: Option<Arc<Theme>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkdownLineBreaking {
    /// Preserve the existing GPUI greedy wrapping behavior.
    Greedy,
    #[default]
    /// Select paragraph breaks globally to reduce raggedness.
    Balanced,
    /// Select balanced breaks and stretch spaces on non-final lines.
    Justified,
}

impl Default for MarkdownStyle {
    fn default() -> Self {
        Self {
            base_text_style: Default::default(),
            container_style: Default::default(),
            code_block: Default::default(),
            code_block_overflow_x_scroll: false,
            inline_code: Default::default(),
            block_quote: Default::default(),
            link: Default::default(),
            link_callback: None,
            rule_color: Default::default(),
            block_quote_border_color: Default::default(),
            block_quote_kind_colors: Default::default(),
            syntax: Arc::new(SyntaxTheme::default()),
            selection_background_color: Default::default(),
            heading: Default::default(),
            heading_level_styles: None,
            heading_border_color: None,
            paragraph_spacing: px(8.),
            paragraph_line_height: rems(1.3).into(),
            list_spacing: px(0.),
            table_cell_padding: point(px(4.), px(2.)),
            height_is_multiple_of_line_height: false,
            prevent_mouse_interaction: false,
            table_columns_min_size: false,
            soft_break_as_hard_break: false,
            rounded_images: true,
            theme: None,
        }
    }
}

#[derive(Clone, Copy)]
pub enum MarkdownFont {
    Agent,
    Editor,
    Preview,
}

impl MarkdownStyle {
    pub fn themed(font: MarkdownFont, window: &Window, cx: &App) -> Self {
        Self::themed_with_overrides(font, cx.theme(), window, cx)
    }

    /// Like [`Self::themed`], but takes an explicit theme so callers (e.g. the
    /// markdown preview) can render markdown using a theme other than the active
    /// editor theme.
    pub fn themed_with_overrides(
        font: MarkdownFont,
        theme: &Arc<Theme>,
        window: &Window,
        cx: &App,
    ) -> Self {
        let colors = theme.colors();
        let status = theme.status();
        let theme_settings = ThemeSettings::get_global(cx);
        let is_preview = matches!(font, MarkdownFont::Preview);

        let buffer_font_weight = theme_settings.buffer_font.weight;
        let (buffer_font_size, ui_font_size) = match font {
            MarkdownFont::Agent => (
                theme_settings.agent_buffer_font_size(cx),
                theme_settings.agent_ui_font_size(cx),
            ),
            MarkdownFont::Editor => (
                theme_settings.buffer_font_size(cx),
                theme_settings.ui_font_size(cx),
            ),
            MarkdownFont::Preview => (
                theme_settings.buffer_font_size(cx),
                theme_settings.markdown_preview_font_size(),
            ),
        };

        let body_font_family = match font {
            MarkdownFont::Preview => theme_settings.markdown_preview_font_family().clone(),
            MarkdownFont::Agent => theme_settings.agent_ui_font_family().clone(),
            MarkdownFont::Editor => theme_settings.ui_font.family.clone(),
        };
        let code_font_family = match font {
            MarkdownFont::Preview => theme_settings.markdown_preview_code_font_family().clone(),
            MarkdownFont::Agent => theme_settings.agent_buffer_font_family().clone(),
            MarkdownFont::Editor => theme_settings.buffer_font.family.clone(),
        };

        let mut text_style = window.text_style();
        let line_height = buffer_font_size * 1.75;

        text_style.refine(&TextStyleRefinement {
            font_family: Some(body_font_family),
            font_fallbacks: theme_settings.ui_font.fallbacks.clone(),
            font_features: Some(theme_settings.ui_font.features.clone()),
            font_size: Some(ui_font_size.into()),
            line_height: Some(line_height.into()),
            color: Some(colors.text),
            ..Default::default()
        });

        let style = MarkdownStyle {
            base_text_style: text_style.clone(),
            syntax: theme.syntax().clone(),
            selection_background_color: colors.element_selection_background,
            rule_color: colors.border,
            block_quote_border_color: colors.border,
            block_quote_kind_colors: BlockQuoteKindColors {
                note: status.info,
                tip: status.success,
                important: status.info,
                warning: status.warning,
                caution: status.error,
            },
            theme: Some(theme.clone()),
            code_block_overflow_x_scroll: true,
            code_block: StyleRefinement {
                padding: EdgesRefinement {
                    top: Some(DefiniteLength::Absolute(AbsoluteLength::Pixels(px(8.)))),
                    left: Some(DefiniteLength::Absolute(AbsoluteLength::Pixels(px(8.)))),
                    right: Some(DefiniteLength::Absolute(AbsoluteLength::Pixels(px(8.)))),
                    bottom: Some(DefiniteLength::Absolute(AbsoluteLength::Pixels(px(8.)))),
                },
                margin: EdgesRefinement {
                    top: Some(Length::Definite(px(8.).into())),
                    left: Some(Length::Definite(px(0.).into())),
                    right: Some(Length::Definite(px(0.).into())),
                    bottom: Some(Length::Definite(px(12.).into())),
                },
                border_style: Some(BorderStyle::Solid),
                border_widths: EdgesRefinement {
                    top: Some(AbsoluteLength::Pixels(px(1.))),
                    left: Some(AbsoluteLength::Pixels(px(1.))),
                    right: Some(AbsoluteLength::Pixels(px(1.))),
                    bottom: Some(AbsoluteLength::Pixels(px(1.))),
                },
                border_color: Some(colors.border_variant),
                background: Some(colors.editor_background.into()),
                text: TextStyleRefinement {
                    font_family: Some(code_font_family.clone()),
                    font_fallbacks: theme_settings.buffer_font.fallbacks.clone(),
                    font_features: Some(theme_settings.buffer_font.features.clone()),
                    font_size: Some(buffer_font_size.into()),
                    font_weight: Some(buffer_font_weight),
                    line_height: Some(relative(theme_settings.buffer_line_height.value())),
                    ..Default::default()
                },
                ..Default::default()
            },
            inline_code: TextStyleRefinement {
                font_family: Some(code_font_family),
                font_fallbacks: theme_settings.buffer_font.fallbacks.clone(),
                font_features: Some(theme_settings.buffer_font.features.clone()),
                font_size: Some(buffer_font_size.into()),
                font_weight: Some(buffer_font_weight),
                background_color: Some(colors.editor_foreground.opacity(0.08)),
                ..Default::default()
            },
            link: TextStyleRefinement {
                background_color: Some(colors.editor_foreground.opacity(0.025)),
                color: Some(colors.text_accent),
                underline: Some(UnderlineStyle {
                    color: Some(colors.text_accent.opacity(0.5)),
                    thickness: px(1.),
                    ..Default::default()
                }),
                ..Default::default()
            },
            soft_break_as_hard_break: matches!(font, MarkdownFont::Agent),
            heading_level_styles: matches!(font, MarkdownFont::Agent).then_some(
                HeadingLevelStyles {
                    h1: Some(TextStyleRefinement {
                        font_size: Some(rems(1.15).into()),
                        ..Default::default()
                    }),
                    h2: Some(TextStyleRefinement {
                        font_size: Some(rems(1.1).into()),
                        ..Default::default()
                    }),
                    h3: Some(TextStyleRefinement {
                        font_size: Some(rems(1.05).into()),
                        ..Default::default()
                    }),
                    h4: Some(TextStyleRefinement {
                        font_size: Some(rems(1.).into()),
                        ..Default::default()
                    }),
                    h5: Some(TextStyleRefinement {
                        font_size: Some(rems(0.95).into()),
                        ..Default::default()
                    }),
                    h6: Some(TextStyleRefinement {
                        font_size: Some(rems(0.875).into()),
                        ..Default::default()
                    }),
                },
            ),
            ..Default::default()
        };

        if is_preview {
            style.with_preview_overrides(
                ui_font_size,
                colors,
                theme_settings.markdown_preview_heading_font_weight(),
            )
        } else {
            style
        }
    }

    fn with_preview_overrides(
        mut self,
        ui_font_size: Pixels,
        colors: &theme::ThemeColors,
        heading_font_weight: FontWeight,
    ) -> Self {
        let body_font_size = ui_font_size * 0.92;
        self.base_text_style.font_size = body_font_size.into();
        self.container_style.text.font_size = Some(body_font_size.into());

        self.base_text_style.color = colors.text;
        self.base_text_style.line_height = relative(1.5);
        self.paragraph_spacing = px(16.);
        self.paragraph_line_height = relative(1.5);
        self.list_spacing = px(12.);
        self.table_cell_padding = point(px(10.), px(4.));
        self.inline_code.color = Some(colors.text);
        self.inline_code.font_size = Some(rems(0.875).into());
        self.link.background_color = None;
        self.block_quote.color = Some(colors.text_muted);
        self.heading.text.color = Some(colors.text);

        self.heading_level_styles = Some(HeadingLevelStyles {
            h1: Some(TextStyleRefinement {
                font_size: Some(rems(1.75).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
            h2: Some(TextStyleRefinement {
                font_size: Some(rems(1.4).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
            h3: Some(TextStyleRefinement {
                font_size: Some(rems(1.2).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
            h4: Some(TextStyleRefinement {
                font_size: Some(rems(1.0).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
            h5: Some(TextStyleRefinement {
                font_size: Some(rems(0.875).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
            h6: Some(TextStyleRefinement {
                color: Some(colors.text_muted),
                font_size: Some(rems(0.85).into()),
                font_weight: Some(heading_font_weight),
                ..Default::default()
            }),
        });

        self.heading_border_color = Some(colors.border_variant);

        // The preview should match how GitHub and browsers render images, which
        // keep their own corners (e.g. shields.io badges).
        self.rounded_images = false;

        self
    }

    pub fn with_buffer_font(mut self, cx: &App) -> Self {
        let theme_settings = ThemeSettings::get_global(cx);
        self.base_text_style.font_family = theme_settings.buffer_font.family.clone();
        self.base_text_style.font_fallbacks = theme_settings.buffer_font.fallbacks.clone();
        self.base_text_style.font_features = theme_settings.buffer_font.features.clone();
        self.base_text_style.font_weight = theme_settings.buffer_font.weight;
        self
    }

    pub fn with_agent_buffer_font(mut self, cx: &App) -> Self {
        let theme_settings = ThemeSettings::get_global(cx);
        self.base_text_style.font_family = theme_settings.agent_buffer_font_family().clone();
        self.base_text_style.font_fallbacks = theme_settings.buffer_font.fallbacks.clone();
        self.base_text_style.font_features = theme_settings.buffer_font.features.clone();
        self.base_text_style.font_weight = theme_settings.buffer_font.weight;
        self
    }

    pub fn with_muted_text(mut self, cx: &App) -> Self {
        let colors = self.effective_theme(cx).colors();
        self.base_text_style.color = colors.text_muted;
        self
    }

    pub(crate) fn effective_theme<'a>(&'a self, cx: &'a App) -> &'a Arc<Theme> {
        self.theme.as_ref().unwrap_or_else(|| cx.theme())
    }
}

/// Per-diagram view state, keyed by source offset.
struct MermaidViewState {
    showing_code: bool,
    zoom: f32,
    zoomed_to_fit: bool,
    scroll_handle: ScrollHandle,
    debounce_task: Option<Task<()>>,
    #[cfg(test)]
    container_width_for_test: Option<Pixels>,
}

impl MermaidViewState {
    fn container_width(&self) -> Option<Pixels> {
        #[cfg(test)]
        if let Some(width) = self.container_width_for_test {
            return Some(width);
        }
        Some(self.scroll_handle.bounds().size.width).filter(|width| *width > px(0.))
    }
}

impl Default for MermaidViewState {
    fn default() -> Self {
        Self {
            showing_code: false,
            zoom: 1.0,
            zoomed_to_fit: false,
            scroll_handle: ScrollHandle::new(),
            debounce_task: None,
            #[cfg(test)]
            container_width_for_test: None,
        }
    }
}

/// Replacement text for a source range, produced by typing into the rendered
/// Markdown. The callback's owner writes the change back to the buffer.
pub type MarkdownEditCallback = Rc<dyn Fn(MarkdownEdit, &mut Window, &mut App)>;

/// One replacement the rendered Markdown asks its owner to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkdownEdit {
    /// The source range the replacement overwrites.
    pub range: Range<usize>,
    /// The text that replaces it.
    pub text: SharedString,
    /// Where the caret lands, as a byte offset within `text`.
    pub caret: usize,
}

/// Text an input method is currently composing, and the source range holding it.
///
/// A composition is already written into the document, which is what lets the
/// user see what they are typing; the range stays marked until the platform
/// commits or abandons it.
#[derive(Clone, Debug)]
pub struct MarkedText {
    pub range: Range<usize>,
    /// The composed text, byte for byte what `range` holds in the source.
    pub text: SharedString,
}

pub struct Markdown {
    source: SharedString,
    selection: Selection,
    editing_caret: Option<usize>,
    editing_marked_text: Option<MarkedText>,
    editing_callback: Option<MarkdownEditCallback>,
    pressed_link: Option<RenderedLink>,
    pressed_footnote_ref: Option<RenderedFootnoteRef>,
    autoscroll_request: Option<usize>,
    active_root_block: Option<usize>,
    parsed_markdown: ParsedMarkdown,
    images_by_source_offset: HashMap<usize, Arc<Image>>,
    should_reparse: bool,
    pending_parse: Option<Task<()>>,
    focus_handle: FocusHandle,
    language_registry: Option<Arc<LanguageRegistry>>,
    fallback_code_block_language: Option<LanguageName>,
    options: MarkdownOptions,
    mermaid_state: MermaidState,
    _mermaid_theme_subscription: Option<Subscription>,
    _mermaid_settings_subscription: Option<Subscription>,
    mermaid_ui_font_family: Option<SharedString>,
    mermaid_views: HashMap<usize, MermaidViewState>,
    math_state: MathState,
    copied_code_blocks: HashSet<ElementId>,
    wrapped_code_blocks: HashSet<usize>,
    code_block_scroll_handles: BTreeMap<usize, ScrollHandle>,
    context_menu_link: Option<SharedString>,
    context_menu_selected_text: Option<SharedString>,
    context_menu_selected_markdown: Option<SharedString>,
    search_highlights: Vec<Range<usize>>,
    active_search_highlight: Option<usize>,
    clipboard_image_src_resolver: Option<ClipboardImageSrcResolver>,
    line_breaking: MarkdownLineBreaking,
}

#[derive(Clone, Copy, Default)]
pub struct MarkdownOptions {
    pub parse_links_only: bool,
    pub parse_html: bool,
    pub render_mermaid_diagrams: bool,
    /// Whether to render `$...$`, `$$...$$`, `\(...\)`, `\[...\]` and fenced
    /// math expressions as typeset formulas. Disabled by default because `$`
    /// is ambiguous in prose.
    pub render_math: bool,
    pub parse_heading_slugs: bool,
    pub render_metadata_blocks: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CopyButtonVisibility {
    Hidden,
    AlwaysVisible,
    VisibleOnHover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrapButtonVisibility {
    Hidden,
    AlwaysVisible,
    VisibleOnHover,
}

pub enum CodeBlockRenderer {
    Default {
        copy_button_visibility: CopyButtonVisibility,
        wrap_button_visibility: WrapButtonVisibility,
        border: bool,
    },
    Custom {
        render: CodeBlockRenderFn,
        /// A function that can modify the parent container after the code block
        /// content has been appended as a child element.
        transform: Option<CodeBlockTransformFn>,
    },
}

pub type CodeBlockRenderFn = Arc<
    dyn Fn(
        &CodeBlockKind,
        &ParsedMarkdown,
        Range<usize>,
        CodeBlockMetadata,
        &mut Window,
        &App,
    ) -> Div,
>;

pub type CodeBlockTransformFn =
    Arc<dyn Fn(AnyDiv, Range<usize>, CodeBlockMetadata, &mut Window, &App) -> AnyDiv>;

actions!(
    markdown,
    [
        /// Selects all rendered markdown content.
        SelectAll,
        /// Copies the selected text to the clipboard.
        Copy,
        /// Copies the selected text as markdown to the clipboard.
        CopyAsMarkdown
    ]
);

enum EscapeAction {
    PassThrough,
    Nbsp(usize),
    DoubleNewline,
    PrefixBackslash,
}

impl EscapeAction {
    fn output_len(&self, c: char) -> usize {
        match self {
            Self::PassThrough => c.len_utf8(),
            Self::Nbsp(count) => count * '\u{00A0}'.len_utf8(),
            Self::DoubleNewline => 2,
            Self::PrefixBackslash => '\\'.len_utf8() + c.len_utf8(),
        }
    }

    fn write_to(&self, c: char, output: &mut String) {
        match self {
            Self::PassThrough => output.push(c),
            Self::Nbsp(count) => {
                for _ in 0..*count {
                    output.push('\u{00A0}');
                }
            }
            Self::DoubleNewline => {
                output.push('\n');
                output.push('\n');
            }
            Self::PrefixBackslash => {
                // '\\' is a single backslash in Rust, e.g. '|' -> '\|'
                output.push('\\');
                output.push(c);
            }
        }
    }
}

struct MarkdownEscaper {
    in_leading_whitespace: bool,
}

impl MarkdownEscaper {
    const TAB_SIZE: usize = 4;

    fn new() -> Self {
        Self {
            in_leading_whitespace: true,
        }
    }

    fn next(&mut self, c: char) -> EscapeAction {
        let action = if self.in_leading_whitespace && c == '\t' {
            EscapeAction::Nbsp(Self::TAB_SIZE)
        } else if self.in_leading_whitespace && c == ' ' {
            EscapeAction::Nbsp(1)
        } else if c == '\n' {
            EscapeAction::DoubleNewline
        } else if c.is_ascii_punctuation() {
            EscapeAction::PrefixBackslash
        } else {
            EscapeAction::PassThrough
        };

        self.in_leading_whitespace =
            c == '\n' || (self.in_leading_whitespace && (c == ' ' || c == '\t'));
        action
    }
}

impl Markdown {
    pub fn new(
        source: SharedString,
        language_registry: Option<Arc<LanguageRegistry>>,
        fallback_code_block_language: Option<LanguageName>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_options(
            source,
            language_registry,
            fallback_code_block_language,
            MarkdownOptions::default(),
            cx,
        )
    }

    pub fn new_with_options(
        source: SharedString,
        language_registry: Option<Arc<LanguageRegistry>>,
        fallback_code_block_language: Option<LanguageName>,
        options: MarkdownOptions,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let mermaid_ui_font_family = options
            .render_mermaid_diagrams
            .then(|| ThemeSettings::get_global(cx).ui_font.family.clone());
        let theme_subscription = options.render_mermaid_diagrams.then(|| {
            cx.observe_global::<theme::GlobalTheme>(|this: &mut Self, cx| {
                this.invalidate_mermaid_cache(cx);
            })
        });
        let settings_subscription = options.render_mermaid_diagrams.then(|| {
            cx.observe_global::<settings::SettingsStore>(|this: &mut Self, cx| {
                let current_font_family = ThemeSettings::get_global(cx).ui_font.family.clone();
                if this.mermaid_ui_font_family.as_ref() == Some(&current_font_family) {
                    return;
                }
                this.mermaid_ui_font_family = Some(current_font_family);
                this.invalidate_mermaid_cache(cx);
            })
        });
        let mut this = Self {
            source,
            selection: Selection::default(),
            editing_caret: None,
            editing_marked_text: None,
            editing_callback: None,
            pressed_link: None,
            pressed_footnote_ref: None,
            autoscroll_request: None,
            active_root_block: None,
            should_reparse: false,
            images_by_source_offset: Default::default(),
            parsed_markdown: ParsedMarkdown::default(),
            pending_parse: None,
            focus_handle,
            language_registry,
            fallback_code_block_language,
            options,
            mermaid_state: MermaidState::default(),
            _mermaid_theme_subscription: theme_subscription,
            _mermaid_settings_subscription: settings_subscription,
            mermaid_ui_font_family,
            mermaid_views: HashMap::default(),
            math_state: MathState::default(),
            copied_code_blocks: HashSet::default(),
            wrapped_code_blocks: HashSet::default(),
            code_block_scroll_handles: BTreeMap::default(),
            context_menu_link: None,
            context_menu_selected_text: None,
            context_menu_selected_markdown: None,
            search_highlights: Vec::new(),
            active_search_highlight: None,
            clipboard_image_src_resolver: None,
            line_breaking: MarkdownLineBreaking::Balanced,
        };
        this.parse(cx);
        this
    }

    /// Set the line-breaking strategy used by Markdown elements that do not
    /// provide an element-level override.
    pub fn set_line_breaking(
        &mut self,
        line_breaking: MarkdownLineBreaking,
        cx: &mut Context<Self>,
    ) {
        self.line_breaking = line_breaking;
        cx.notify();
    }

    /// Return the current paragraph line-breaking strategy.
    pub fn line_breaking(&self) -> MarkdownLineBreaking {
        self.line_breaking
    }

    pub fn new_text(source: SharedString, cx: &mut Context<Self>) -> Self {
        Self::new_with_options(
            source,
            None,
            None,
            MarkdownOptions {
                parse_links_only: true,
                ..Default::default()
            },
            cx,
        )
    }

    fn is_code_block_wrapped(&self, id: usize) -> bool {
        self.wrapped_code_blocks.contains(&id)
    }

    fn toggle_code_block_wrap(&mut self, id: usize) {
        if !self.wrapped_code_blocks.remove(&id) {
            self.wrapped_code_blocks.insert(id);
        }
    }

    fn code_block_scroll_handle(&mut self, id: usize) -> Option<ScrollHandle> {
        (!self.is_code_block_wrapped(id)).then(|| {
            self.code_block_scroll_handles
                .entry(id)
                .or_insert_with(ScrollHandle::new)
                .clone()
        })
    }

    fn retain_code_block_scroll_handles(&mut self, ids: &HashSet<usize>) {
        self.code_block_scroll_handles
            .retain(|id, _| ids.contains(id));
    }

    pub fn invalidate_mermaid_cache(&mut self, cx: &mut Context<Self>) {
        if !self.options.render_mermaid_diagrams || self.parsed_markdown.mermaid_diagrams.is_empty()
        {
            return;
        }

        self.mermaid_state.clear(cx);
        let mermaid_views = &self.mermaid_views;
        self.mermaid_state.update(
            &self.parsed_markdown,
            |source_offset| {
                mermaid_views
                    .get(&source_offset)
                    .map_or(1.0, |view| view.zoom)
            },
            cx,
        );
        cx.notify();
    }

    pub(crate) fn is_mermaid_showing_code(&self, source_offset: usize) -> bool {
        self.mermaid_views
            .get(&source_offset)
            .is_some_and(|view| view.showing_code)
    }

    pub(crate) fn toggle_mermaid_tab(&mut self, source_offset: usize) {
        let view = self.mermaid_views.entry(source_offset).or_default();
        view.showing_code.toggle();
    }

    pub(crate) fn mermaid_zoom_level(&self, source_offset: usize) -> f32 {
        self.mermaid_views
            .get(&source_offset)
            .map_or(1.0, |view| view.zoom)
    }

    fn mermaid_min_zoom_level(&self, source_offset: usize) -> f32 {
        let Some(diagram) = self.parsed_markdown.mermaid_diagrams.get(&source_offset) else {
            return 1.0;
        };
        let Some(natural_size) = self.mermaid_state.natural_size(&diagram.contents) else {
            return 1.0;
        };
        let Some(container_width) = self
            .mermaid_views
            .get(&source_offset)
            .and_then(MermaidViewState::container_width)
        else {
            return 1.0;
        };
        if natural_size.width <= container_width {
            return 1.0;
        }
        container_width / natural_size.width
    }

    pub(crate) fn set_mermaid_zoom_level(
        &mut self,
        source_offset: usize,
        zoom: f32,
        cx: &mut Context<Self>,
    ) {
        let min_zoom = self.mermaid_min_zoom_level(source_offset);
        let requested_zoom = zoom;
        let mut zoom = zoom.clamp(min_zoom, MERMAID_MAX_ZOOM);
        if (zoom - 1.0).abs() <= MERMAID_ZOOM_SNAP_TOLERANCE {
            zoom = 1.0;
        }
        let zoomed_to_fit = requested_zoom < min_zoom || (zoom <= min_zoom && zoom < 1.0);

        let debounce_task = self.schedule_mermaid_rerasterize(source_offset, cx);
        let view = self.mermaid_views.entry(source_offset).or_default();
        view.zoom = zoom;
        view.zoomed_to_fit = zoomed_to_fit;
        view.debounce_task = Some(debounce_task);
        cx.notify();
    }

    pub(crate) fn effective_mermaid_zoom_level(
        &mut self,
        source_offset: usize,
        cx: &mut Context<Self>,
    ) -> f32 {
        let zoom = self.mermaid_zoom_level(source_offset);
        let zoomed_to_fit = self
            .mermaid_views
            .get(&source_offset)
            .is_some_and(|view| view.zoomed_to_fit);
        if !zoomed_to_fit {
            return zoom;
        }
        let min_zoom = self.mermaid_min_zoom_level(source_offset);
        if (min_zoom - zoom).abs() < 0.001 {
            return zoom;
        }
        let debounce_task = self.schedule_mermaid_rerasterize(source_offset, cx);
        if let Some(view) = self.mermaid_views.get_mut(&source_offset) {
            view.zoom = min_zoom;
            view.debounce_task = Some(debounce_task);
        }
        min_zoom
    }

    fn schedule_mermaid_rerasterize(
        &self,
        source_offset: usize,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MERMAID_ZOOM_DEBOUNCE).await;
            this.update(cx, |this, cx| {
                if let Some(view) = this.mermaid_views.get_mut(&source_offset) {
                    view.debounce_task = None;
                }
                this.rerasterize_mermaid_diagram(source_offset, cx);
            })
            .ok();
        })
    }

    pub(crate) fn mermaid_scroll_handle(&mut self, source_offset: usize) -> ScrollHandle {
        self.mermaid_views
            .entry(source_offset)
            .or_default()
            .scroll_handle
            .clone()
    }

    fn rerasterize_mermaid_diagram(&mut self, source_offset: usize, cx: &mut Context<Self>) {
        let Some(diagram) = self.parsed_markdown.mermaid_diagrams.get(&source_offset) else {
            return;
        };
        let contents = diagram.contents.clone();
        let zoom = self.mermaid_zoom_level(source_offset);
        self.mermaid_state.rerasterize_diagram(&contents, zoom, cx);
        cx.notify();
    }

    fn clear_code_block_scroll_handles(&mut self) {
        self.code_block_scroll_handles.clear();
    }

    fn autoscroll_code_block(&self, source_index: usize, cursor_position: Point<Pixels>) {
        let Some((_, scroll_handle)) = self
            .code_block_scroll_handles
            .range(..=source_index)
            .next_back()
        else {
            return;
        };

        let bounds = scroll_handle.bounds();
        if cursor_position.y < bounds.top() || cursor_position.y > bounds.bottom() {
            return;
        }

        let horizontal_delta = if cursor_position.x < bounds.left() {
            bounds.left() - cursor_position.x
        } else if cursor_position.x > bounds.right() {
            bounds.right() - cursor_position.x
        } else {
            return;
        };

        let offset = scroll_handle.offset();
        scroll_handle.set_offset(point(offset.x + horizontal_delta, offset.y));
    }

    pub fn is_parsing(&self) -> bool {
        self.pending_parse.is_some()
    }

    pub fn scroll_to_heading(&mut self, slug: &str, cx: &mut Context<Self>) -> Option<usize> {
        if let Some(source_index) = self.parsed_markdown.heading_slugs.get(slug).copied() {
            self.autoscroll_request = Some(source_index);
            cx.notify();
            Some(source_index)
        } else {
            None
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn non_rendered_source_ranges(&self) -> Vec<Range<usize>> {
        if self.source != self.parsed_markdown.source {
            return Vec::new();
        }

        self.parsed_markdown.non_rendered_source_ranges()
    }

    pub fn rendered_clipboard_item_for_document(&self, cx: &App) -> ClipboardItem {
        let plain_text = if self.parsed_markdown.source.len() == self.source.len() {
            plain_text_for_selection(&self.parsed_markdown, 0..self.source.len())
        } else {
            self.source.to_string()
        };

        let html = if self.parsed_markdown.source.len() == self.source.len() {
            let resolve_image_src = |src: &str| {
                self.clipboard_image_src_resolver
                    .as_ref()
                    .and_then(|resolver| resolver(src, cx))
            };
            html_fragment_for_selection(
                &self.parsed_markdown,
                0..self.source.len(),
                &plain_text,
                Some(&resolve_image_src),
            )
        } else {
            basic_html_from_plain_text(&plain_text)
        };

        ClipboardItem::new_string_with_html(plain_text, html)
    }

    pub fn first_code_block_language(&self) -> Option<Arc<Language>> {
        self.parsed_markdown.events.iter().find_map(|(_, event)| {
            let MarkdownEvent::Start(MarkdownTag::CodeBlock { kind, .. }) = event else {
                return None;
            };

            match kind {
                CodeBlockKind::FencedLang(language) => self
                    .parsed_markdown
                    .languages_by_name
                    .get(language)
                    .cloned(),
                CodeBlockKind::FencedSrc(path_range) => self
                    .parsed_markdown
                    .languages_by_path
                    .get(&path_range.path)
                    .cloned(),
                CodeBlockKind::Fenced => self.parsed_markdown.fallback_code_block_language.clone(),
                CodeBlockKind::Indented => None,
            }
        })
    }

    pub fn append(&mut self, text: &str, cx: &mut Context<Self>) {
        self.source = SharedString::new(self.source.to_string() + text);
        self.parse(cx);
    }

    pub fn replace(&mut self, source: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.source = source.into();
        self.parse(cx);
    }

    pub fn request_autoscroll_to_source_index(
        &mut self,
        source_index: usize,
        cx: &mut Context<Self>,
    ) {
        self.autoscroll_request = Some(source_index);
        cx.refresh_windows();
    }

    fn footnote_definition_content_start(&self, label: &SharedString) -> Option<usize> {
        self.parsed_markdown
            .footnote_definitions
            .get(label)
            .copied()
    }

    pub fn set_active_root_for_source_index(
        &mut self,
        source_index: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let active_root_block =
            source_index.and_then(|index| self.parsed_markdown.root_block_for_source_index(index));
        if self.active_root_block == active_root_block {
            return;
        }

        self.active_root_block = active_root_block;
        cx.notify();
    }

    pub fn reset(&mut self, source: SharedString, cx: &mut Context<Self>) {
        if source == self.source() {
            return;
        }
        self.source = source;
        self.selection = Selection::default();
        self.editing_caret = self
            .editing_caret
            .map(|caret| clamp_source_offset(&self.source, caret));
        // A composition outlives the parse it started in: the text is already in
        // the document, so only its range and the copy used for offset math move.
        let marked_text = self.editing_marked_text.take().map(|marked| {
            let start = clamp_source_offset(&self.source, marked.range.start);
            let end = clamp_source_offset(&self.source, marked.range.end).max(start);
            let text = self
                .source
                .get(start..end)
                .unwrap_or(marked.text.as_ref())
                .into();
            MarkedText {
                range: start..end,
                text,
            }
        });
        self.editing_marked_text = marked_text;
        self.autoscroll_request = None;
        self.pending_parse = None;
        self.should_reparse = false;
        self.search_highlights.clear();
        self.active_search_highlight = None;
        // Don't clear parsed_markdown here - keep existing content visible until new parse completes
        self.parse(cx);
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn parsed_markdown(&self) -> &ParsedMarkdown {
        &self.parsed_markdown
    }

    pub fn escape(s: &str) -> Cow<'_, str> {
        let output_len: usize = {
            let mut escaper = MarkdownEscaper::new();
            s.chars().map(|c| escaper.next(c).output_len(c)).sum()
        };

        if output_len == s.len() {
            return s.into();
        }

        let mut escaper = MarkdownEscaper::new();
        let mut output = String::with_capacity(output_len);
        for c in s.chars() {
            escaper.next(c).write_to(c, &mut output);
        }
        output.into()
    }

    pub fn has_selection(&self) -> bool {
        self.selection.end > self.selection.start
    }

    pub fn selected_source(&self) -> Option<&str> {
        if self.selection.end <= self.selection.start {
            return None;
        }
        self.source.get(self.selection.start..self.selection.end)
    }

    /// The caret drawn in editing mode, or `None` while the preview is in
    /// reading mode.
    ///
    /// The caret mirrors the selection head: [`Self::set_editing_caret`] with
    /// `Some` collapses the selection, and [`Self::set_selection`] moves the
    /// caret to the selection head.
    pub fn editing_caret(&self) -> Option<usize> {
        self.editing_caret
    }

    /// Sets the editing caret, entering editing mode with `Some` and leaving it
    /// with `None`.
    ///
    /// `Some(caret)` is equivalent to collapsing the selection to `caret..caret`.
    /// `None` leaves the selection untouched, so reading mode can still select
    /// text for copying.
    pub fn set_editing_caret(&mut self, caret: Option<usize>, cx: &mut Context<Self>) {
        let caret = caret.map(|caret| clamp_source_offset(&self.source, caret));
        let collapsed =
            caret.is_some_and(|caret| self.selection.start != caret || self.selection.end != caret);
        if self.editing_caret == caret && !collapsed {
            return;
        }

        self.editing_caret = caret;
        if let Some(caret) = caret {
            self.selection = Selection {
                start: caret,
                end: caret,
                reversed: false,
                pending: false,
                mode: SelectMode::Character,
            };
        }
        cx.notify();
    }

    /// The selection in source bytes. A collapsed selection means the start
    /// equals the end.
    pub fn selection_range(&self) -> Range<usize> {
        self.selection.start..self.selection.end
    }

    /// Replaces the selection, keeping the current mode.
    ///
    /// Both ends are clamped into the source and onto character boundaries, and
    /// a reversed range is normalized. In editing mode the caret follows the
    /// selection head.
    pub fn set_selection(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let start = clamp_source_offset(&self.source, range.start);
        let end = clamp_source_offset(&self.source, range.end);
        let (start, end) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        self.selection = Selection {
            start,
            end,
            reversed: false,
            pending: false,
            mode: SelectMode::Character,
        };
        if self.editing_caret.is_some() {
            self.editing_caret = Some(end);
        }
        cx.notify();
    }

    /// The end of the selection the caret sits on: the selection head.
    ///
    /// A drag or a key repeat can move the selection without going through
    /// [`Self::set_editing_caret`], so editing commands read the head from here
    /// instead of keeping their own copy.
    pub fn selection_head(&self) -> usize {
        if self.selection.reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    /// Sets a selection with `head` as its moving end and `anchor` fixed.
    ///
    /// This is what extending a selection does: the caret stays on `head` while
    /// the other end stays where the extension started.
    pub fn set_editing_selection(&mut self, anchor: usize, head: usize, cx: &mut Context<Self>) {
        let anchor = clamp_source_offset(&self.source, anchor);
        let head = clamp_source_offset(&self.source, head);
        let (start, end) = if anchor <= head {
            (anchor, head)
        } else {
            (head, anchor)
        };
        self.selection = Selection {
            start,
            end,
            reversed: anchor > head,
            pending: false,
            mode: SelectMode::Character,
        };
        if self.editing_caret.is_some() {
            self.editing_caret = Some(head);
        }
        cx.notify();
    }

    /// The text an input method is composing, if any.
    pub fn editing_marked_text(&self) -> Option<&MarkedText> {
        self.editing_marked_text.as_ref()
    }

    /// Records the composition the platform is currently editing.
    pub fn set_editing_marked_text(&mut self, marked: Option<MarkedText>, cx: &mut Context<Self>) {
        let unchanged = match (&self.editing_marked_text, &marked) {
            (None, None) => true,
            (Some(old), Some(new)) => old.range == new.range && old.text == new.text,
            _ => false,
        };
        if unchanged {
            return;
        }
        // The parse this lands on may still describe the text before the edit that
        // produced the composition, so the range is taken as given and clamped
        // when the next parse arrives.
        self.editing_marked_text = marked;
        cx.notify();
    }

    /// Registers the sink for text typed into the rendered Markdown.
    pub fn set_edit_callback(
        &mut self,
        callback: Option<MarkdownEditCallback>,
        _cx: &mut Context<Self>,
    ) {
        self.editing_callback = callback;
    }

    pub fn set_search_highlights(
        &mut self,
        highlights: Vec<Range<usize>>,
        active: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let mut indexed_highlights = highlights.into_iter().enumerate().collect::<Vec<_>>();
        indexed_highlights.sort_by_key(|(_, range)| (range.start, range.end));
        self.active_search_highlight = active.and_then(|active| {
            indexed_highlights
                .iter()
                .position(|(original_ix, _)| *original_ix == active)
        });
        self.search_highlights = indexed_highlights
            .into_iter()
            .map(|(_, range)| range)
            .collect();
        cx.notify();
    }

    pub fn clear_search_highlights(&mut self, cx: &mut Context<Self>) {
        if !self.search_highlights.is_empty() || self.active_search_highlight.is_some() {
            self.search_highlights.clear();
            self.active_search_highlight = None;
            cx.notify();
        }
    }

    pub fn set_active_search_highlight(&mut self, active: Option<usize>, cx: &mut Context<Self>) {
        let active = active.filter(|active| *active < self.search_highlights.len());
        if self.active_search_highlight != active {
            self.active_search_highlight = active;
            cx.notify();
        }
    }

    pub fn search_highlights(&self) -> &[Range<usize>] {
        &self.search_highlights
    }

    pub fn active_search_highlight(&self) -> Option<usize> {
        self.active_search_highlight
    }

    pub fn set_clipboard_image_src_resolver(
        &mut self,
        resolver: impl Fn(&str, &App) -> Option<String> + 'static,
    ) {
        self.clipboard_image_src_resolver = Some(Arc::new(resolver));
    }

    pub fn clear_clipboard_image_src_resolver(&mut self) {
        self.clipboard_image_src_resolver = None;
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selection = Selection {
            start: 0,
            end: self.source.len(),
            reversed: false,
            pending: false,
            mode: SelectMode::All,
        };
        cx.notify();
    }

    fn copy(&self, text: &RenderedText, _: &mut Window, cx: &mut Context<Self>) {
        if self.selection.end <= self.selection.start {
            return;
        }
        let selection = self.selection.start..self.selection.end;
        let plain_text = text.text_for_range(selection.clone());
        let resolve_image_src = |src: &str| {
            self.clipboard_image_src_resolver
                .as_ref()
                .and_then(|resolver| resolver(src, cx))
        };
        let html = html_fragment_for_selection(
            &self.parsed_markdown,
            selection,
            &plain_text,
            Some(&resolve_image_src),
        );
        cx.write_to_clipboard(ClipboardItem::new_string_with_html(plain_text, html));
    }

    fn copy_as_markdown(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.context_menu_selected_markdown.take() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
            return;
        }
        if self.selection.end <= self.selection.start {
            return;
        }
        let text = self
            .parsed_markdown
            .rebalanced_markdown_for_selection(self.selection.start..self.selection.end);
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }

    fn capture_for_context_menu(
        &mut self,
        link: Option<SharedString>,
        rendered_text: Option<&RenderedText>,
    ) {
        let range = self.selection.start..self.selection.end;
        if range.end > range.start {
            self.context_menu_selected_markdown = Some(SharedString::new(
                self.parsed_markdown
                    .rebalanced_markdown_for_selection(range.clone()),
            ));
            self.context_menu_selected_text = rendered_text
                .map(|text| text.text_for_range(range))
                .map(SharedString::new)
                .or_else(|| self.context_menu_selected_markdown.clone());
        } else {
            self.context_menu_selected_markdown = None;
            self.context_menu_selected_text = None;
        }
        self.context_menu_link = link;
    }

    /// Returns the URL of the link that was most recently right-clicked, if any.
    /// This is set during a right-click mouse-down event and can be read by parent
    /// views to include a "Copy Link" item in their context menus.
    pub fn context_menu_link(&self) -> Option<&SharedString> {
        self.context_menu_link.as_ref()
    }

    /// Returns the rendered text that was selected when the most recent
    /// context menu invocation happened.
    pub fn context_menu_selected_text(&self) -> Option<&SharedString> {
        self.context_menu_selected_text.as_ref()
    }

    /// Returns the markdown that was selected when the most recent context
    /// menu invocation happened, rebalanced via
    /// [`ParsedMarkdown::rebalanced_markdown_for_selection`].
    pub fn context_menu_selected_markdown(&self) -> Option<&SharedString> {
        self.context_menu_selected_markdown.as_ref()
    }

    fn parse(&mut self, cx: &mut Context<Self>) {
        if self.source.is_empty() {
            self.should_reparse = false;
            self.pending_parse.take();
            self.parsed_markdown = ParsedMarkdown {
                source: self.source.clone(),
                ..Default::default()
            };
            self.active_root_block = None;
            self.images_by_source_offset.clear();
            self.mermaid_state.clear(cx);
            self.mermaid_views.clear();
            self.math_state.clear();
            Self::notify_parsed(cx);
            return;
        }

        if self.pending_parse.is_some() {
            self.should_reparse = true;
            return;
        }
        self.should_reparse = false;
        self.pending_parse = Some(self.start_background_parse(cx));
    }

    fn start_background_parse(&self, cx: &Context<Self>) -> Task<()> {
        let source = self.source.clone();
        let should_parse_links_only = self.options.parse_links_only;
        let should_parse_html = self.options.parse_html;
        let should_render_mermaid_diagrams = self.options.render_mermaid_diagrams;
        let should_render_math = self.options.render_math;
        let should_parse_heading_slugs = self.options.parse_heading_slugs;
        let should_parse_metadata_blocks = self.options.render_metadata_blocks;
        let language_registry = self.language_registry.clone();
        let fallback = self.fallback_code_block_language.clone();

        let parsed = cx.background_spawn(async move {
            if should_parse_links_only {
                return (
                    ParsedMarkdown {
                        events: Arc::from(parse_links_only(source.as_ref())),
                        source,
                        languages_by_name: TreeMap::default(),
                        languages_by_path: TreeMap::default(),
                        root_block_starts: Arc::default(),
                        html_blocks: BTreeMap::default(),
                        metadata_blocks: BTreeMap::default(),
                        mermaid_diagrams: BTreeMap::default(),
                        math_expressions: Arc::default(),
                        heading_slugs: HashMap::default(),
                        footnote_definitions: HashMap::default(),
                        link_definition_spans: Arc::default(),
                        fallback_code_block_language: None,
                    },
                    Default::default(),
                );
            }

            let parsed = parse_markdown_with_options(
                &source,
                should_parse_html,
                should_parse_heading_slugs,
                should_parse_metadata_blocks,
            );
            let mut events = parsed.events;
            let language_names = parsed.language_names;
            let paths = parsed.language_paths;
            let root_block_starts = parsed.root_block_starts;
            let html_blocks = parsed.html_blocks;
            let metadata_blocks = parsed.metadata_blocks;
            let heading_slugs = parsed.heading_slugs;
            let footnote_definitions = parsed.footnote_definitions;
            let link_definition_spans = parsed.link_definition_spans;
            let has_untagged_code_block = parsed.has_untagged_code_block;
            let mermaid_diagrams = if should_render_mermaid_diagrams {
                extract_mermaid_diagrams(&source, &events)
            } else {
                BTreeMap::default()
            };
            let math_expressions = if should_render_math {
                let math_expressions = extract_math_expressions(&source, &events);
                shield_math_events(&mut events, &math_expressions);
                math_expressions
            } else {
                Vec::new()
            };
            let mut images_by_source_offset = HashMap::default();
            let mut languages_by_name = TreeMap::default();
            let mut languages_by_path = TreeMap::default();
            let mut fallback_code_block_language = None;
            if let Some(registry) = language_registry.as_ref() {
                for name in language_names {
                    let mut language = registry.language_for_name_or_extension(&name).await;
                    if language.is_err()
                        && let Some((first_word, _)) = name.split_once(char::is_whitespace)
                    {
                        language = registry.language_for_name_or_extension(first_word).await;
                    }
                    if let Ok(language) = language {
                        languages_by_name.insert(name, language);
                    }
                }

                for path in paths {
                    if let Ok(language) = registry
                        .load_language_for_file_path(Path::new(path.as_ref()))
                        .await
                    {
                        languages_by_path.insert(path, language);
                    }
                }

                if has_untagged_code_block && let Some(fallback) = &fallback {
                    fallback_code_block_language =
                        registry.language_for_name(fallback.as_ref()).await.ok();
                }
            }

            for (range, event) in &events {
                if let MarkdownEvent::Start(MarkdownTag::Image { dest_url, .. }) = event
                    && let Some(data_url) = dest_url.strip_prefix("data:")
                {
                    let Some((mime_info, data)) = data_url.split_once(',') else {
                        continue;
                    };
                    let Some((mime_type, encoding)) = mime_info.split_once(';') else {
                        continue;
                    };
                    let Some(format) = ImageFormat::from_mime_type(mime_type) else {
                        continue;
                    };
                    let is_base64 = encoding == "base64";
                    if is_base64
                        && let Some(bytes) = base64::prelude::BASE64_STANDARD
                            .decode(data)
                            .log_with_level(Level::Debug)
                    {
                        let image = Arc::new(Image::from_bytes(format, bytes));
                        images_by_source_offset.insert(range.start, image);
                    }
                }
            }

            (
                ParsedMarkdown {
                    source,
                    events: Arc::from(events),
                    languages_by_name,
                    languages_by_path,
                    root_block_starts: Arc::from(root_block_starts),
                    html_blocks,
                    metadata_blocks,
                    mermaid_diagrams,
                    math_expressions: Arc::from(math_expressions),
                    heading_slugs,
                    footnote_definitions,
                    link_definition_spans: Arc::from(link_definition_spans),
                    fallback_code_block_language,
                },
                images_by_source_offset,
            )
        });

        cx.spawn(async move |this, cx| {
            let (parsed, images_by_source_offset) = parsed.await;

            this.update(cx, |this, cx| {
                this.parsed_markdown = parsed;
                this.images_by_source_offset = images_by_source_offset;
                if this.active_root_block.is_some_and(|block_index| {
                    block_index >= this.parsed_markdown.root_block_starts.len()
                }) {
                    this.active_root_block = None;
                }
                if this.options.render_mermaid_diagrams {
                    let parsed_markdown = this.parsed_markdown.clone();
                    this.mermaid_views
                        .retain(|offset, _| parsed_markdown.mermaid_diagrams.contains_key(offset));
                    let mermaid_views = &this.mermaid_views;
                    this.mermaid_state.update(
                        &parsed_markdown,
                        |source_offset| {
                            mermaid_views
                                .get(&source_offset)
                                .map_or(1.0, |view| view.zoom)
                        },
                        cx,
                    );
                } else {
                    this.mermaid_state.clear(cx);
                    this.mermaid_views.clear();
                }
                this.pending_parse.take();
                if this.should_reparse {
                    this.parse(cx);
                }
                Self::notify_parsed(cx);
            })
            .ok();
        })
    }

    fn notify_parsed(cx: &mut Context<Self>) {
        cx.notify();
        // Notifying doesn't reach consumers that hide the element while parsing, or that only
        // measure it without painting it.
        if cx.is_read_without_view(cx.entity_id()) {
            cx.refresh_windows();
        }
    }
}

impl Markdown {
    /// Ensure every parsed math expression has an in-flight or completed render
    /// for the current font size and color. Called lazily during layout, since
    /// the resolving font size and color are only known once the element's
    /// style is available.
    fn ensure_math_rendered(&mut self, font_size: Pixels, color: Hsla, cx: &mut Context<Self>) {
        if !self.options.render_math {
            self.math_state.clear();
            return;
        }
        let expressions = self.parsed_markdown.math_expressions.clone();
        self.math_state.update(&expressions, font_size, color, cx);
    }
}

impl Focusable for Markdown {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[derive(Debug, Default, Clone)]
enum SelectMode {
    #[default]
    Character,
    Word(Range<usize>),
    Line(Range<usize>),
    All,
}

#[derive(Clone, Default)]
struct Selection {
    start: usize,
    end: usize,
    reversed: bool,
    pending: bool,
    mode: SelectMode,
}

impl Selection {
    fn set_head(&mut self, head: usize, rendered_text: &RenderedText) {
        match &self.mode {
            SelectMode::Character => {
                if head < self.tail() {
                    if !self.reversed {
                        self.end = self.start;
                        self.reversed = true;
                    }
                    self.start = head;
                } else {
                    if self.reversed {
                        self.start = self.end;
                        self.reversed = false;
                    }
                    self.end = head;
                }
            }
            SelectMode::Word(original_range) | SelectMode::Line(original_range) => {
                let head_range = if matches!(self.mode, SelectMode::Word(_)) {
                    rendered_text.surrounding_word_range(head)
                } else {
                    rendered_text.surrounding_line_range(head)
                };

                if head < original_range.start {
                    self.start = head_range.start;
                    self.end = original_range.end;
                    self.reversed = true;
                } else if head >= original_range.end {
                    self.start = original_range.start;
                    self.end = head_range.end;
                    self.reversed = false;
                } else {
                    self.start = original_range.start;
                    self.end = original_range.end;
                    self.reversed = false;
                }
            }
            SelectMode::All => {
                self.start = 0;
                self.end = rendered_text.lines.last().map_or(0, |line| line.source_end);
                self.reversed = false;
            }
        }
    }

    fn tail(&self) -> usize {
        if self.reversed { self.end } else { self.start }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ParsedMarkdown {
    pub source: SharedString,
    pub events: Arc<[(Range<usize>, MarkdownEvent)]>,
    pub languages_by_name: TreeMap<SharedString, Arc<Language>>,
    pub languages_by_path: TreeMap<Arc<str>, Arc<Language>>,
    pub root_block_starts: Arc<[usize]>,
    pub(crate) html_blocks: BTreeMap<usize, html::html_parser::ParsedHtmlBlock>,
    pub(crate) metadata_blocks: BTreeMap<usize, ParsedMetadataBlock>,
    pub(crate) mermaid_diagrams: BTreeMap<usize, ParsedMarkdownMermaidDiagram>,
    pub(crate) math_expressions: Arc<[ParsedMarkdownMath]>,
    pub heading_slugs: HashMap<SharedString, usize>,
    pub footnote_definitions: HashMap<SharedString, usize>,
    pub(crate) link_definition_spans: Arc<[Range<usize>]>,
    pub(crate) fallback_code_block_language: Option<Arc<Language>>,
}

impl ParsedMarkdown {
    pub fn source(&self) -> &SharedString {
        &self.source
    }

    pub fn events(&self) -> &Arc<[(Range<usize>, MarkdownEvent)]> {
        &self.events
    }

    pub fn root_block_starts(&self) -> &Arc<[usize]> {
        &self.root_block_starts
    }

    /// The source offset of the first block that renders anything. Leading blank lines and
    /// HTML blocks that render nothing (such as a comment) come before it, so this is the
    /// block that sits at the top of the rendered markdown.
    fn first_rendered_block_start(&self) -> usize {
        let mut in_empty_html_block = false;
        for (range, event) in self.events.iter() {
            match event {
                MarkdownEvent::RootStart | MarkdownEvent::RootEnd(_) => {}
                MarkdownEvent::Start(MarkdownTag::HtmlBlock) => {
                    in_empty_html_block = if let Some(block) = self.html_blocks.get(&range.start) {
                        block.children.is_empty()
                    } else {
                        let html = self.source[range.clone()].trim();
                        html.starts_with("<!--") && html.ends_with("-->")
                    };
                    if !in_empty_html_block {
                        return range.start;
                    }
                }
                MarkdownEvent::End(MarkdownTagEnd::HtmlBlock) if in_empty_html_block => {
                    in_empty_html_block = false;
                }
                _ if in_empty_html_block => {}
                _ => return range.start,
            }
        }
        0
    }

    fn non_rendered_source_ranges(&self) -> Vec<Range<usize>> {
        let mut ranges = Vec::new();
        let mut active_link = None;
        let mut active_image: Option<Range<usize>> = None;

        for (event_range, event) in self.events.iter() {
            // An image renders as an image, so nothing between its start and end is text on
            // screen - not the alt text, and not the destination. Skipping these events also
            // keeps the alt text from advancing the enclosing link's cursor, which would
            // otherwise carve it out of the link's non-rendered span.
            if let Some(image_range) = &active_image {
                if matches!(event, MarkdownEvent::End(MarkdownTagEnd::Image))
                    && event_range.end >= image_range.end
                {
                    active_image = None;
                }
                continue;
            }

            match event {
                MarkdownEvent::Start(MarkdownTag::Image { .. }) => {
                    active_image = Some(event_range.clone());
                    if active_link.is_none() {
                        ranges.push(event_range.clone());
                    }
                }
                MarkdownEvent::Start(MarkdownTag::Link { .. }) => {
                    active_link = Some((event_range.clone(), event_range.start));
                }
                MarkdownEvent::Text
                | MarkdownEvent::SubstitutedText(_)
                | MarkdownEvent::Code
                | MarkdownEvent::SubstitutedCode(_) => {
                    let Some((link_range, cursor)) = active_link.as_mut() else {
                        continue;
                    };
                    let visible_start = event_range.start.max(link_range.start);
                    let visible_end = event_range.end.min(link_range.end);
                    if visible_start > *cursor {
                        ranges.push(*cursor..visible_start);
                    }
                    *cursor = (*cursor).max(visible_end);
                }
                MarkdownEvent::End(MarkdownTagEnd::Link) => {
                    if let Some((link_range, cursor)) = active_link.take()
                        && cursor < link_range.end
                    {
                        ranges.push(cursor..link_range.end);
                    }
                }
                _ => {}
            }
        }

        ranges.extend(self.link_definition_spans.iter().cloned());
        // Callers binary search these ranges, which requires them to be sorted and disjoint.
        ranges.sort_by_key(|range| range.start);
        ranges.dedup_by(|next, previous| {
            if next.start <= previous.end {
                previous.end = previous.end.max(next.end);
                true
            } else {
                false
            }
        });
        ranges
    }

    pub fn root_block_for_source_index(&self, source_index: usize) -> Option<usize> {
        if self.root_block_starts.is_empty() {
            return None;
        }

        let partition = self
            .root_block_starts
            .partition_point(|block_start| *block_start <= source_index);

        Some(partition.saturating_sub(1))
    }

    /// Extracts the markdown source for a selection, rebalancing inline
    /// delimiters (`**`, backticks, link syntax, etc.) so partial selections of
    /// styled spans stay well-formed.
    ///
    /// With an exception of a single inline code span, which is returned as plain
    /// text, since copying a command or identifier is the dominant use case there.
    pub fn rebalanced_markdown_for_selection(&self, selection: Range<usize>) -> String {
        selection::rebalanced_markdown_for_selection(
            &self.source,
            &self.events,
            &self.root_block_starts,
            selection,
        )
    }
}

pub enum AutoscrollBehavior {
    /// Propagate the request up the element tree for the nearest
    /// scrollable ancestor (e.g. `List`) to handle.
    Propagate,
    /// Directly control a specific scroll handle.
    Controlled(ScrollHandle),
}

pub struct MarkdownElement {
    markdown: Entity<Markdown>,
    style: MarkdownStyle,
    code_block_renderer: CodeBlockRenderer,
    input_focus_handle: Option<FocusHandle>,
    on_url_click: Option<Rc<dyn Fn(SharedString, &mut Window, &mut App)>>,
    code_span_link: Option<CodeSpanLinkCallback>,
    on_source_click: Option<SourceClickCallback>,
    on_checkbox_toggle: Option<CheckboxToggleCallback>,
    on_mermaid_zoom: Option<MermaidZoomCallback>,
    image_resolver: Option<Box<dyn Fn(&str, &App) -> Option<ImageSource>>>,
    show_root_block_markers: bool,
    autoscroll: AutoscrollBehavior,
    line_breaking: Option<MarkdownLineBreaking>,
    #[cfg(test)]
    on_render: Option<Box<dyn Fn(RenderedText)>>,
}

struct MarkdownRenderInputs {
    parsed_markdown: ParsedMarkdown,
    images: HashMap<usize, Arc<Image>>,
    active_root_block: Option<usize>,
    render_mermaid_diagrams: bool,
    mermaid_state: MermaidState,
    math_state: MathState,
    line_breaking: MarkdownLineBreaking,
    editing_caret: Option<usize>,
}

#[derive(Default)]
struct MarkdownEventState {
    current_image_block_range: Option<Range<usize>>,
    handled_html_block: bool,
    rendered_mermaid_block: bool,
    rendered_math_block: bool,
    rendered_metadata_block: bool,
    code_block_ids: HashSet<usize>,
    /// Text of the code block currently being rendered, accumulated from the
    /// parsed events so the copy button never includes blockquote or list
    /// prefixes.
    current_code_block_text: Option<String>,
    /// While set, the events of this block are skipped because the block itself
    /// was already rendered as raw source.
    raw_block: Option<RawBlock>,
}

impl MarkdownEventState {
    fn should_skip(&mut self, range: &Range<usize>, event: &MarkdownEvent) -> bool {
        if let Some(raw_block) = self.raw_block {
            if let MarkdownEvent::End(tag) = event
                && raw_block.matches_end(tag)
            {
                self.raw_block = None;
            }
            return true;
        }

        if let Some(current_image_block_range) = &self.current_image_block_range
            && current_image_block_range.end > range.end
        {
            return true;
        }

        if self.handled_html_block {
            if matches!(event, MarkdownEvent::End(MarkdownTagEnd::HtmlBlock)) {
                self.handled_html_block = false;
            } else {
                return true;
            }
        }

        if self.rendered_mermaid_block {
            if matches!(event, MarkdownEvent::End(MarkdownTagEnd::CodeBlock)) {
                self.rendered_mermaid_block = false;
            }
            return true;
        }

        if self.rendered_math_block {
            if matches!(
                event,
                MarkdownEvent::End(MarkdownTagEnd::CodeBlock | MarkdownTagEnd::Paragraph)
            ) {
                self.rendered_math_block = false;
            }
            return true;
        }

        if self.rendered_metadata_block {
            if matches!(event, MarkdownEvent::End(MarkdownTagEnd::MetadataBlock(_))) {
                self.rendered_metadata_block = false;
            }
            return true;
        }

        false
    }
}

impl MarkdownElement {
    pub fn new(markdown: Entity<Markdown>, style: MarkdownStyle) -> Self {
        Self {
            markdown,
            style,
            code_block_renderer: CodeBlockRenderer::Default {
                copy_button_visibility: CopyButtonVisibility::VisibleOnHover,
                wrap_button_visibility: WrapButtonVisibility::Hidden,
                border: false,
            },
            input_focus_handle: None,
            on_url_click: None,
            code_span_link: None,
            on_source_click: None,
            on_checkbox_toggle: None,
            on_mermaid_zoom: None,
            image_resolver: None,
            show_root_block_markers: false,
            autoscroll: AutoscrollBehavior::Propagate,
            line_breaking: None,
            #[cfg(test)]
            on_render: None,
        }
    }

    /// Registers a focus handle whose set text is exposed to the platform input
    /// handler, so macOS Look Up can read the rendered Markdown.
    pub fn input_focus_handle(mut self, focus_handle: FocusHandle) -> Self {
        self.input_focus_handle = Some(focus_handle);
        self
    }

    /// Override paragraph line breaking for this element.
    pub fn line_breaking(mut self, line_breaking: MarkdownLineBreaking) -> Self {
        self.line_breaking = Some(line_breaking);
        self
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn rendered_text(
        markdown: Entity<Markdown>,
        cx: &mut gpui::VisualTestContext,
        style: impl FnOnce(&Window, &App) -> MarkdownStyle,
    ) -> String {
        use gpui::size;

        let (text, _) = cx.draw(
            Default::default(),
            size(px(600.0), px(600.0)),
            |window, cx| Self::new(markdown, style(window, cx)),
        );
        text.text
            .lines
            .iter()
            .map(|line| line.layout.wrapped_text())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn code_block_renderer(mut self, variant: CodeBlockRenderer) -> Self {
        self.code_block_renderer = variant;
        self
    }

    #[cfg(test)]
    pub(crate) fn on_render(mut self, callback: impl Fn(RenderedText) + 'static) -> Self {
        self.on_render = Some(Box::new(callback));
        self
    }

    pub fn on_url_click(
        mut self,
        handler: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_url_click = Some(Rc::new(handler));
        self
    }

    pub fn on_code_span_link(
        mut self,
        callback: impl Fn(&str, &App) -> Option<SharedString> + 'static,
    ) -> Self {
        self.code_span_link = Some(Arc::new(callback));
        self
    }

    pub fn on_source_click(
        mut self,
        handler: impl Fn(usize, usize, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.on_source_click = Some(Box::new(handler));
        self
    }

    pub fn on_checkbox_toggle(
        mut self,
        handler: impl Fn(Range<usize>, bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_checkbox_toggle = Some(Rc::new(handler));
        self
    }

    /// Registers a callback invoked when a Mermaid diagram's zoom changes.
    pub fn on_mermaid_zoom(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_mermaid_zoom = Some(Rc::new(handler));
        self
    }

    pub fn image_resolver(
        mut self,
        resolver: impl Fn(&str, &App) -> Option<ImageSource> + 'static,
    ) -> Self {
        self.image_resolver = Some(Box::new(resolver));
        self
    }

    pub fn show_root_block_markers(mut self) -> Self {
        self.show_root_block_markers = true;
        self
    }

    pub fn scroll_handle(mut self, scroll_handle: ScrollHandle) -> Self {
        self.autoscroll = AutoscrollBehavior::Controlled(scroll_handle);
        self
    }

    fn push_markdown_code_span(
        &self,
        builder: &mut MarkdownElementBuilder,
        text: &str,
        range: Range<usize>,
        cx: &App,
    ) {
        let link_url = if builder.code_block_stack.is_empty()
            && builder.link_depth == 0
            && !self.style.prevent_mouse_interaction
        {
            self.code_span_link
                .as_ref()
                .and_then(|callback| callback(text, cx))
        } else {
            None
        };

        if let Some(url) = link_url {
            builder.push_link(url.clone(), range.clone());
            let link_style = self
                .style
                .link_callback
                .as_ref()
                .and_then(|callback| callback(url.as_ref(), cx))
                .unwrap_or_else(|| self.style.link.clone());
            builder.push_text_style(self.style.inline_code.clone());
            builder.push_text_style(link_style);
            builder.push_text(text, range);
            builder.pop_text_style();
            builder.pop_text_style();
        } else {
            let mut code_style = self.style.inline_code.clone();
            if builder.link_depth > 0 {
                code_style.color = self.style.link.color.or(code_style.color);
            }
            builder.push_text_style(code_style);
            builder.push_text(text, range);
            builder.pop_text_style();
        }
    }

    fn push_markdown_image(
        &self,
        builder: &mut MarkdownElementBuilder,
        range: &Range<usize>,
        dest_url: SharedString,
        source: ImageSource,
        alt_text: Option<SharedString>,
        width: Option<DefiniteLength>,
        height: Option<DefiniteLength>,
        failed_to_load_label: SharedString,
        failed_to_load_tooltip: SharedString,
    ) {
        let align = builder.text_style().text_align;
        let enclosing_link_url = (builder.link_depth > 0)
            .then(|| builder.rendered_links.last())
            .flatten()
            .map(|link| link.destination_url.clone());
        let fallback_opens_image_url = enclosing_link_url.is_none();
        let markdown = self.markdown.clone();
        let on_url_click = self.on_url_click.clone();
        builder
            .div_stack
            .last_mut()
            .expect("collection should not be empty")
            .line_break_mode = LineBreakMode::FlexWrap;
        let in_table_cell = builder.table.in_cell;
        builder.modify_current_div(move |el| {
            let mut image_container = el.flex().flex_row().flex_wrap();
            image_container = if in_table_cell {
                image_container.items_center().content_center()
            } else {
                image_container.items_start()
            };

            image_container = match align {
                TextAlign::Left => image_container.justify_start(),
                TextAlign::Center => image_container.justify_center(),
                TextAlign::Right => image_container.justify_end(),
            };

            let image_element = {
                let image_start = range.start;
                let wrapper = div()
                    .id(("markdown-image-link", range.start))
                    .debug_selector(move || format!("markdown_image_{image_start}"))
                    .min_w_0();
                let wrapper = if !self.style.prevent_mouse_interaction
                    && let Some(url) = enclosing_link_url.clone()
                {
                    let click_url = url.clone();
                    let markdown = markdown.clone();
                    let on_url_click = on_url_click.clone();
                    wrapper
                        .cursor_pointer()
                        .on_click(move |_, window, cx| {
                            if let Some(on_url_click) = on_url_click.as_ref() {
                                on_url_click(click_url.clone(), window, cx);
                            } else {
                                cx.open_url(&click_url);
                            }
                        })
                        .capture_any_mouse_down(move |event, _window, cx| {
                            if event.button == MouseButton::Right {
                                markdown.update(cx, |markdown, _| {
                                    markdown.capture_for_context_menu(Some(url.clone()), None);
                                });
                            }
                        })
                } else {
                    wrapper
                };

                wrapper.child(
                    img(source)
                        .id(("markdown-image", range.start))
                        .min_w_0()
                        .max_w_full()
                        .when(self.style.rounded_images, |this| this.rounded_md())
                        .mr_1()
                        .mb_1()
                        .when_some(height, |this, height| this.h(height))
                        .when_some(width, |this, width| this.w(width))
                        .with_fallback(move || {
                            image_fallback_element(
                                dest_url.clone(),
                                alt_text.clone(),
                                fallback_opens_image_url,
                                failed_to_load_label.clone(),
                                failed_to_load_tooltip.clone(),
                            )
                        }),
                )
            };

            image_container.child(image_element)
        });
    }

    fn push_markdown_paragraph(
        &self,
        builder: &mut MarkdownElementBuilder,
        range: &Range<usize>,
        markdown_end: usize,
        text_align_override: Option<TextAlign>,
    ) {
        let align = text_align_override.unwrap_or(self.style.base_text_style.text_align);
        let mut paragraph = div().when(!self.style.height_is_multiple_of_line_height, |el| {
            el.mb(self.style.paragraph_spacing)
                .line_height(self.style.paragraph_line_height)
        });

        paragraph = match align {
            TextAlign::Center => paragraph.text_center(),
            TextAlign::Left => paragraph.text_left(),
            TextAlign::Right => paragraph.text_right(),
        };

        builder.push_text_style(TextStyleRefinement {
            text_align: Some(align),
            ..Default::default()
        });
        builder.push_div(paragraph, range, markdown_end);
        if let Some(entry) = builder.div_stack.last_mut() {
            entry.text_line_breaking = match builder.line_breaking {
                MarkdownLineBreaking::Greedy => None,
                MarkdownLineBreaking::Balanced => Some(TextLineBreaking::Balanced),
                MarkdownLineBreaking::Justified => Some(TextLineBreaking::Justified),
            };
        }
    }

    fn pop_markdown_paragraph(&self, builder: &mut MarkdownElementBuilder) {
        builder.pop_div();
        builder.pop_text_style();
    }

    fn push_markdown_heading(
        &self,
        builder: &mut MarkdownElementBuilder,
        level: pulldown_cmark::HeadingLevel,
        range: &Range<usize>,
        markdown_end: usize,
        text_align_override: Option<TextAlign>,
    ) {
        let align = text_align_override.unwrap_or(self.style.base_text_style.text_align);
        let mut heading = div().mt_4().mb_2();
        heading = apply_heading_style(
            heading,
            level,
            self.style.heading_level_styles.as_ref(),
            self.style.heading_border_color,
        );

        heading = match align {
            TextAlign::Center => heading.text_center(),
            TextAlign::Left => heading.text_left(),
            TextAlign::Right => heading.text_right(),
        };

        let mut heading_style = self.style.heading.clone();
        let mut heading_text_style = heading_style.text_style().clone();
        heading.style().refine(&heading_style);

        if let Some(level_style) =
            heading_level_style(level, self.style.heading_level_styles.as_ref())
        {
            heading_text_style.refine(level_style);
        }

        builder.push_text_style(TextStyleRefinement {
            text_align: Some(align),
            ..heading_text_style
        });
        builder.push_div(heading, range, markdown_end);
    }

    fn pop_markdown_heading(&self, builder: &mut MarkdownElementBuilder) {
        builder.pop_div();
        builder.pop_text_style();
    }

    fn push_markdown_block_quote(
        &self,
        builder: &mut MarkdownElementBuilder,
        kind: Option<pulldown_cmark::BlockQuoteKind>,
        range: &Range<usize>,
        markdown_end: usize,
    ) {
        let border_color = self
            .style
            .block_quote_kind_colors
            .for_kind(kind, self.style.block_quote_border_color);

        let header = kind.map(|kind| {
            let (icon_name, label) = match kind {
                BlockQuoteKind::Note => (IconName::Info, "Note"),
                BlockQuoteKind::Tip => (IconName::Sparkle, "Tip"),
                BlockQuoteKind::Important => (IconName::Chat, "Important"),
                BlockQuoteKind::Warning => (IconName::Warning, "Warning"),
                BlockQuoteKind::Caution => (IconName::Stop, "Caution"),
            };
            h_flex()
                .gap_1()
                .items_center()
                .mb_1()
                .child(
                    Icon::new(icon_name)
                        .size(IconSize::Small)
                        .color(Color::Custom(border_color)),
                )
                .child(
                    Label::new(label)
                        .color(Color::Custom(border_color))
                        .weight(FontWeight::BOLD),
                )
                .into_any_element()
        });

        let block_div = div()
            .pl_4()
            .mb(self.style.paragraph_spacing)
            .border_l_4()
            .border_color(border_color);
        let block_div = match header {
            Some(header) => block_div.child(header),
            None => block_div,
        };

        builder.push_text_style(self.style.block_quote.clone());
        builder.push_div(block_div, range, markdown_end);
    }

    fn pop_markdown_block_quote(&self, builder: &mut MarkdownElementBuilder) {
        builder.pop_div();
        builder.pop_text_style();
    }

    fn push_metadata_block(
        &self,
        builder: &mut MarkdownElementBuilder,
        source: &str,
        metadata_block: &ParsedMetadataBlock,
        markdown_end: usize,
        cx: &App,
    ) {
        let content_range = &metadata_block.content_range;
        if let Some(rows) = metadata_block.rows.as_deref() {
            builder.push_div(
                div()
                    .debug_selector(|| "markdown_metadata_block".into())
                    .grid()
                    .grid_cols(2)
                    .w_full()
                    .mb_2()
                    .border_1()
                    .border_color(self.style.effective_theme(cx).colors().border)
                    .rounded_sm()
                    .overflow_hidden(),
                content_range,
                markdown_end,
            );

            for (row_index, row) in rows.iter().enumerate() {
                self.push_metadata_cell(
                    builder,
                    source,
                    row.key.clone(),
                    content_range,
                    markdown_end,
                    MetadataCellStyle {
                        row_index,
                        is_key: true,
                    },
                    cx,
                );
                self.push_metadata_cell(
                    builder,
                    source,
                    row.value.clone(),
                    content_range,
                    markdown_end,
                    MetadataCellStyle {
                        row_index,
                        is_key: false,
                    },
                    cx,
                );
            }

            builder.pop_div();
        } else {
            let mut metadata_block = div().w_full().rounded_md();
            metadata_block.style().refine(&self.style.code_block);
            builder.push_text_style(self.style.code_block.text.clone());
            builder.push_code_block(None);
            builder.push_div(metadata_block, content_range, markdown_end);
            builder.push_text(&source[content_range.clone()], content_range.clone());
            builder.trim_trailing_newline();
            builder.pop_div();
            builder.pop_code_block();
            builder.pop_text_style();
        }
    }

    fn push_metadata_cell(
        &self,
        builder: &mut MarkdownElementBuilder,
        source: &str,
        text_range: Range<usize>,
        block_range: &Range<usize>,
        markdown_end: usize,
        cell_style: MetadataCellStyle,
        cx: &App,
    ) {
        let colors = self.style.effective_theme(cx).colors();
        builder.push_div(
            div()
                .debug_selector(|| {
                    format!(
                        "markdown_metadata_cell_{}_{}",
                        cell_style.row_index,
                        if cell_style.is_key { "key" } else { "value" }
                    )
                })
                .flex()
                .flex_col()
                .min_w_0()
                .px_2()
                .py_1()
                .border_color(colors.border)
                .when(cell_style.row_index > 0, |this| this.border_t_1())
                .when(!cell_style.is_key, |this| this.border_l_1())
                .when(cell_style.is_key, |this| this.bg(colors.panel_background)),
            block_range,
            markdown_end,
        );

        let text_style = if cell_style.is_key {
            TextStyleRefinement {
                color: Some(colors.text_muted),
                font_weight: Some(FontWeight::SEMIBOLD),
                ..Default::default()
            }
        } else {
            TextStyleRefinement::default()
        };
        builder.push_text_style(text_style);
        builder.push_text(&source[text_range.clone()], text_range);
        builder.pop_text_style();
        builder.pop_div();
    }

    fn push_markdown_list_item(
        &self,
        builder: &mut MarkdownElementBuilder,
        bullet: AnyElement,
        range: &Range<usize>,
        markdown_end: usize,
    ) {
        builder.push_div(
            div()
                .when(!self.style.height_is_multiple_of_line_height, |el| {
                    el.mb_1()
                        .gap_1()
                        .line_height(self.style.paragraph_line_height)
                })
                .h_flex()
                .items_start()
                .child(bullet),
            range,
            markdown_end,
        );
        builder.push_div(div().flex_1().min_w_0(), range, markdown_end);
    }

    fn pop_markdown_list_item(&self, builder: &mut MarkdownElementBuilder) {
        builder.pop_div();
        builder.pop_div();
    }

    fn paint_highlight_range(
        start: usize,
        end: usize,
        color: Hsla,
        rendered_text: &RenderedText,
        window: &mut Window,
    ) {
        for bounds in rendered_text.bounds_for_source_range(start..end) {
            window.paint_quad(quad(
                bounds,
                Pixels::ZERO,
                color,
                Edges::default(),
                Hsla::transparent_black(),
                BorderStyle::default(),
            ));
        }
    }

    fn paint_selection(&self, rendered_text: &RenderedText, window: &mut Window, cx: &mut App) {
        let selection = self.markdown.read(cx).selection.clone();
        Self::paint_highlight_range(
            selection.start,
            selection.end,
            self.style.selection_background_color,
            rendered_text,
            window,
        );
    }

    /// Draws the editing caret at the selection head. The line is drawn even
    /// when the selection is not collapsed, so typing always has a visible
    /// insertion point.
    fn paint_editing_caret(&self, rendered_text: &RenderedText, window: &mut Window, cx: &mut App) {
        let markdown = self.markdown.read(cx);
        if markdown.editing_caret.is_none() {
            return;
        }
        let caret = markdown.selection_head();
        let Some((position, line_height)) = rendered_text.position_for_source_index(caret) else {
            return;
        };
        window.paint_quad(quad(
            Bounds {
                origin: position,
                size: size(px(1.), line_height),
            },
            Pixels::ZERO,
            self.style.base_text_style.color,
            Edges::default(),
            Hsla::transparent_black(),
            BorderStyle::default(),
        ));
    }

    /// Underlines the text an input method is composing.
    ///
    /// The composed text is already in the document, so an underline is the only
    /// mark that separates it from what the user committed.
    fn paint_editing_composition(
        &self,
        rendered_text: &RenderedText,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(marked) = self.markdown.read(cx).editing_marked_text.clone() else {
            return;
        };
        for bounds in rendered_text.bounds_for_source_range(marked.range) {
            let thickness = px(1.);
            window.paint_quad(quad(
                Bounds {
                    origin: point(bounds.left(), bounds.bottom() - thickness),
                    size: size(bounds.size.width, thickness),
                },
                Pixels::ZERO,
                self.style.base_text_style.color,
                Edges::default(),
                Hsla::transparent_black(),
                BorderStyle::default(),
            ));
        }
    }

    fn paint_search_highlights(
        &self,
        rendered_text: &RenderedText,
        window: &mut Window,
        cx: &mut App,
    ) {
        let markdown = self.markdown.read(cx);
        let active_index = markdown.active_search_highlight;
        let colors = cx.theme().colors();

        let highlight_bounds = rendered_text.bounds_for_sorted_source_ranges(
            markdown
                .search_highlights
                .iter()
                .enumerate()
                .map(|(ix, range)| (ix, range.clone())),
        );
        for (highlight_ix, bounds) in highlight_bounds {
            let color = if Some(highlight_ix) == active_index {
                colors.search_active_match_background
            } else {
                colors.search_match_background
            };
            window.paint_quad(quad(
                bounds,
                Pixels::ZERO,
                color,
                Edges::default(),
                Hsla::transparent_black(),
                BorderStyle::default(),
            ));
        }
    }

    fn paint_mouse_listeners(
        &mut self,
        hitbox: &Hitbox,
        rendered_text: &RenderedText,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.style.prevent_mouse_interaction {
            return;
        }

        let is_hovering_clickable = hitbox.is_hovered(window)
            && !self.markdown.read(cx).selection.pending
            && rendered_text
                .source_index_for_position(window.mouse_position())
                .is_ok_and(|source_index| {
                    rendered_text.link_for_source_index(source_index).is_some()
                        || rendered_text
                            .footnote_ref_for_source_index(source_index)
                            .is_some()
                });

        if is_hovering_clickable {
            window.set_cursor_style(CursorStyle::PointingHand, hitbox);
        } else {
            window.set_cursor_style(CursorStyle::IBeam, hitbox);
        }

        let on_open_url = self.on_url_click.take();
        let on_source_click = self.on_source_click.take();

        self.on_mouse_event(window, cx, {
            let hitbox = hitbox.clone();
            let rendered_text = rendered_text.clone();
            move |markdown, event: &MouseDownEvent, phase, window, _cx| {
                if phase.capture()
                    && event.button == MouseButton::Right
                    && hitbox.is_hovered(window)
                {
                    let link = rendered_text
                        .source_index_for_position(event.position)
                        .ok()
                        .and_then(|ix| rendered_text.link_for_source_index(ix))
                        .map(|link| link.destination_url.clone());
                    markdown.capture_for_context_menu(link, Some(&rendered_text));
                }
            }
        });

        self.on_mouse_event(window, cx, {
            let rendered_text = rendered_text.clone();
            let hitbox = hitbox.clone();
            move |markdown, event: &MouseDownEvent, phase, window, cx| {
                if hitbox.is_hovered(window) {
                    if phase.bubble() && event.button != MouseButton::Right {
                        let position_result =
                            rendered_text.source_index_for_position(event.position);

                        if let Ok(source_index) = position_result {
                            if let Some(footnote_ref) =
                                rendered_text.footnote_ref_for_source_index(source_index)
                            {
                                markdown.pressed_footnote_ref = Some(footnote_ref.clone());
                            } else if let Some(link) =
                                rendered_text.link_for_source_index(source_index)
                            {
                                markdown.pressed_link = Some(link.clone());
                            }
                        }

                        if markdown.pressed_footnote_ref.is_none()
                            && markdown.pressed_link.is_none()
                        {
                            let source_index = match position_result {
                                Ok(ix) | Err(ix) => ix,
                            };
                            if let Some(handler) = on_source_click.as_ref() {
                                let blocked = handler(source_index, event.click_count, window, cx);
                                if blocked {
                                    markdown.selection = Selection::default();
                                    markdown.pressed_link = None;
                                    window.prevent_default();
                                    cx.notify();
                                    return;
                                }
                            }
                            let (range, mode, reversed) = match event.click_count {
                                1 if event.modifiers.shift => {
                                    let tail = markdown.selection.tail();
                                    let reversed = source_index < tail;
                                    let range = if reversed {
                                        source_index..tail
                                    } else {
                                        tail..source_index
                                    };
                                    (range, SelectMode::Character, reversed)
                                }
                                1 => {
                                    let range = source_index..source_index;
                                    (range, SelectMode::Character, false)
                                }
                                2 => {
                                    let range = rendered_text.surrounding_word_range(source_index);
                                    (range.clone(), SelectMode::Word(range), false)
                                }
                                3 => {
                                    let range = rendered_text.surrounding_line_range(source_index);
                                    (range.clone(), SelectMode::Line(range), false)
                                }
                                _ => {
                                    let range = 0..rendered_text
                                        .lines
                                        .last()
                                        .map_or(0, |line| line.source_end);
                                    (range, SelectMode::All, false)
                                }
                            };
                            markdown.selection = Selection {
                                start: range.start,
                                end: range.end,
                                reversed,
                                pending: true,
                                mode,
                            };
                            window.focus(&markdown.focus_handle, cx);
                        }

                        window.prevent_default();
                        cx.notify();
                    }
                } else if phase.capture() && event.button == MouseButton::Left {
                    markdown.selection = Selection::default();
                    markdown.pressed_link = None;
                    cx.notify();
                }
            }
        });
        self.on_mouse_event(window, cx, {
            let rendered_text = rendered_text.clone();
            let hitbox = hitbox.clone();
            let was_hovering_clickable = is_hovering_clickable;
            move |markdown, event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    return;
                }

                if markdown.selection.pending {
                    let source_index = match rendered_text.source_index_for_position(event.position)
                    {
                        Ok(ix) | Err(ix) => ix,
                    };
                    markdown.selection.set_head(source_index, &rendered_text);
                    markdown.autoscroll_code_block(source_index, event.position);
                    markdown.autoscroll_request = Some(source_index);
                    cx.notify();
                } else {
                    let is_hovering_clickable = hitbox.is_hovered(window)
                        && rendered_text
                            .source_index_for_position(event.position)
                            .is_ok_and(|source_index| {
                                rendered_text.link_for_source_index(source_index).is_some()
                                    || rendered_text
                                        .footnote_ref_for_source_index(source_index)
                                        .is_some()
                            });
                    if is_hovering_clickable != was_hovering_clickable {
                        cx.notify();
                    }
                }
            }
        });
        self.on_mouse_event(window, cx, {
            let rendered_text = rendered_text.clone();
            move |markdown, event: &MouseUpEvent, phase, window, cx| {
                if phase.bubble() {
                    let source_index = rendered_text.source_index_for_position(event.position).ok();
                    if let Some(pressed_footnote_ref) = markdown.pressed_footnote_ref.take()
                        && source_index
                            .and_then(|ix| rendered_text.footnote_ref_for_source_index(ix))
                            == Some(&pressed_footnote_ref)
                    {
                        if let Some(source_index) =
                            markdown.footnote_definition_content_start(&pressed_footnote_ref.label)
                        {
                            markdown.autoscroll_request = Some(source_index);
                            cx.notify();
                        }
                    } else if let Some(pressed_link) = markdown.pressed_link.take()
                        && source_index.and_then(|ix| rendered_text.link_for_source_index(ix))
                            == Some(&pressed_link)
                    {
                        if let Some(open_url) = on_open_url.as_ref() {
                            open_url(pressed_link.destination_url, window, cx);
                        } else {
                            cx.open_url(&pressed_link.destination_url);
                        }
                    }
                } else if markdown.selection.pending {
                    markdown.selection.pending = false;
                    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                    {
                        let text = rendered_text
                            .text_for_range(markdown.selection.start..markdown.selection.end);
                        cx.write_to_primary(ClipboardItem::new_string(text))
                    }
                    cx.notify();
                }
            }
        });
    }

    fn autoscroll(
        &self,
        rendered_text: &RenderedText,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<()> {
        let autoscroll_index = self
            .markdown
            .update(cx, |markdown, _| markdown.autoscroll_request.take())?;
        let (position, line_height) = rendered_text.position_for_source_index(autoscroll_index)?;

        match &self.autoscroll {
            AutoscrollBehavior::Controlled(scroll_handle) => {
                let viewport = scroll_handle.bounds();
                let margin = line_height * 3.;
                let top_goal = viewport.top() + margin;
                let bottom_goal = viewport.bottom() - margin;
                let current_offset = scroll_handle.offset();

                let new_offset_y = if position.y < top_goal {
                    current_offset.y + (top_goal - position.y)
                } else if position.y + line_height > bottom_goal {
                    current_offset.y + (bottom_goal - (position.y + line_height))
                } else {
                    current_offset.y
                };

                scroll_handle.set_offset(point(
                    current_offset.x,
                    new_offset_y.clamp(-scroll_handle.max_offset().y, Pixels::ZERO),
                ));
            }
            AutoscrollBehavior::Propagate => {
                let text_style = self.style.base_text_style.clone();
                let font_id = window.text_system().resolve_font(&text_style.font());
                let font_size = text_style.font_size.to_pixels(window.rem_size());
                let em_width = window
                    .text_system()
                    .em_width(font_id, font_size)
                    .unwrap_or_else(|error| {
                        log::warn!("Failed to measure markdown em width: {error}");
                        font_size
                    });
                window.request_autoscroll(Bounds::from_corners(
                    point(position.x - 3. * em_width, position.y - 3. * line_height),
                    point(position.x + 3. * em_width, position.y + 3. * line_height),
                ));
            }
        }
        Some(())
    }

    fn on_mouse_event<T: MouseEvent>(
        &self,
        window: &mut Window,
        _cx: &mut App,
        mut f: impl 'static
        + FnMut(&mut Markdown, &T, DispatchPhase, &mut Window, &mut Context<Markdown>),
    ) {
        window.on_mouse_event({
            let markdown = self.markdown.downgrade();
            move |event, phase, window, cx| {
                markdown
                    .update(cx, |markdown, cx| f(markdown, event, phase, window, cx))
                    .log_err();
            }
        });
    }
}

impl Styled for MarkdownElement {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style.container_style
    }
}

impl MarkdownElement {
    fn ensure_math_rendered(&self, math_font_size: Pixels, math_color: Hsla, cx: &mut App) {
        if self.markdown.read(cx).options.render_math {
            self.markdown.update(cx, |markdown, cx| {
                markdown.ensure_math_rendered(math_font_size, math_color, cx);
            });
        }
    }

    fn snapshot_render_inputs(&self, cx: &App) -> MarkdownRenderInputs {
        let markdown = self.markdown.read(cx);
        MarkdownRenderInputs {
            parsed_markdown: markdown.parsed_markdown.clone(),
            images: markdown.images_by_source_offset.clone(),
            active_root_block: markdown.active_root_block,
            render_mermaid_diagrams: markdown.options.render_mermaid_diagrams,
            mermaid_state: markdown.mermaid_state.clone(),
            math_state: markdown.math_state.clone(),
            line_breaking: markdown.line_breaking,
            editing_caret: markdown.editing_caret,
        }
    }

    fn push_block_math(
        &self,
        builder: &mut MarkdownElementBuilder,
        math: &ParsedMarkdownMath,
        math_state: &MathState,
        math_font_size: Pixels,
        math_color: Hsla,
        cx: &mut App,
    ) {
        let element = render_math(math, math_state, math_font_size, math_color, cx);
        builder.push_full_width_sourced_element(
            math.source_range.clone(),
            div()
                .w_full()
                .flex()
                .justify_center()
                .my(self.style.paragraph_spacing)
                .child(element)
                .into_any_element(),
        );
    }

    fn push_markdown_image_block(
        &self,
        builder: &mut MarkdownElementBuilder,
        state: &mut MarkdownEventState,
        images: &HashMap<usize, Arc<Image>>,
        range: &Range<usize>,
        dest_url: &SharedString,
        events: &[(Range<usize>, MarkdownEvent)],
        source: &str,
        cx: &mut App,
    ) {
        let alt_text = collect_image_alt_text(events, source);
        let failed_to_load_label: SharedString =
            tr(cx, "markdown.image.failed_to_load", "Failed to Load: {}").into();
        let failed_to_load_tooltip: SharedString = tr(
            cx,
            "markdown.image.failed_to_load_tooltip",
            "Image failed to load. Open `zzz: log` for more details.",
        )
        .into();

        let image_source = images
            .get(&range.start)
            .cloned()
            .map(ImageSource::from)
            .or_else(|| {
                self.image_resolver
                    .as_ref()
                    .and_then(|resolve| resolve(dest_url.as_ref(), cx))
            });
        let Some(image_source) = image_source else {
            return;
        };

        state.current_image_block_range = Some(range.clone());
        self.push_markdown_image(
            builder,
            range,
            dest_url.clone(),
            image_source,
            alt_text,
            None,
            None,
            failed_to_load_label,
            failed_to_load_tooltip,
        );
    }

    fn push_markdown_code_block(
        &self,
        builder: &mut MarkdownElementBuilder,
        state: &mut MarkdownEventState,
        inputs: &MarkdownRenderInputs,
        kind: &CodeBlockKind,
        range: &Range<usize>,
        markdown_end: usize,
        math_font_size: Pixels,
        math_color: Hsla,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(math) = fenced_math_at(&inputs.parsed_markdown.math_expressions, range.start) {
            self.push_block_math(
                builder,
                math,
                &inputs.math_state,
                math_font_size,
                math_color,
                cx,
            );
            state.rendered_math_block = true;
            return;
        }

        let language = match kind {
            CodeBlockKind::Fenced => inputs.parsed_markdown.fallback_code_block_language.clone(),
            CodeBlockKind::FencedLang(language) => inputs
                .parsed_markdown
                .languages_by_name
                .get(language)
                .cloned(),
            CodeBlockKind::FencedSrc(path_range) => inputs
                .parsed_markdown
                .languages_by_path
                .get(&path_range.path)
                .cloned(),
            _ => None,
        };

        if inputs.render_mermaid_diagrams
            && let Some(mermaid_diagram) = inputs.parsed_markdown.mermaid_diagrams.get(&range.start)
        {
            let (showing_code, zoom) = self.markdown.update(cx, |markdown, cx| {
                (
                    markdown.is_mermaid_showing_code(range.start),
                    markdown.effective_mermaid_zoom_level(range.start, cx),
                )
            });
            let copy_button_visibility = match &self.code_block_renderer {
                CodeBlockRenderer::Default {
                    copy_button_visibility,
                    ..
                } => *copy_button_visibility,
                _ => CopyButtonVisibility::VisibleOnHover,
            };
            builder.push_sourced_element(
                mermaid_diagram.content_range.clone(),
                render_mermaid_diagram(
                    mermaid_diagram,
                    &inputs.mermaid_state,
                    &self.style,
                    language,
                    self.markdown.clone(),
                    range.start,
                    showing_code,
                    zoom,
                    copy_button_visibility,
                    self.on_mermaid_zoom.clone(),
                    window,
                    cx,
                ),
            );
            state.rendered_mermaid_block = true;
            return;
        }

        let is_indented = matches!(kind, CodeBlockKind::Indented);
        let scroll_handle = if self.style.code_block_overflow_x_scroll {
            self.markdown.update(cx, |markdown, _| {
                markdown.code_block_scroll_handle(range.start)
            })
        } else {
            None
        };
        if scroll_handle.is_some() {
            state.code_block_ids.insert(range.start);
        }

        match (&self.code_block_renderer, is_indented) {
            (CodeBlockRenderer::Default { .. }, _) | (_, true) => {
                let theme = self.style.effective_theme(cx).clone();
                let colors = theme.colors();
                let mut parent_container = div()
                    .debug_selector(|| format!("markdown_code_block_{}", range.start))
                    .group("code_block")
                    .relative()
                    .w_full()
                    .when(scroll_handle.is_some(), |this| this.rounded_lg());

                if let CodeBlockRenderer::Default { border: true, .. } = &self.code_block_renderer {
                    parent_container = parent_container
                        .rounded_md()
                        .border_1()
                        .border_color(colors.border_variant);
                }

                // Styles must be final before `custom_scrollbars`, which reads the
                // corner radii and borders to round the scrollbar track.
                parent_container.style().refine(&self.style.code_block);

                let parent_container: AnyDiv = if let Some(scroll_handle) = scroll_handle.as_ref() {
                    let scrollbars = Scrollbars::new(ScrollAxes::Horizontal)
                        .id(("markdown-code-block-scrollbar", range.start))
                        .tracked_scroll_handle(scroll_handle)
                        .theme(theme.clone())
                        .with_track_along(ScrollAxes::Horizontal, colors.editor_background)
                        .notify_content();

                    let mut parent_container =
                        parent_container.custom_scrollbars(scrollbars, window, cx);
                    // Keep the code block's padding over the space reserved for the scrollbar track.
                    parent_container
                        .style()
                        .padding
                        .refine(&self.style.code_block.padding);
                    parent_container.into()
                } else {
                    parent_container.into()
                };
                builder.push_div(parent_container, range, markdown_end);

                let code_block =
                    div()
                        .id(("code-block", range.start))
                        .rounded_lg()
                        .map(|mut code_block| {
                            if let Some(scroll_handle) = scroll_handle.as_ref() {
                                code_block.style().restrict_scroll_to_axis = Some(true);
                                code_block
                                    .flex()
                                    .overflow_x_scroll()
                                    .track_scroll(scroll_handle)
                            } else {
                                code_block.w_full()
                            }
                        });

                builder.push_text_style(self.style.code_block.text.clone());
                builder.push_code_block(language);
                builder.push_div(code_block, range, markdown_end);
            }
            (CodeBlockRenderer::Custom { .. }, _) => {}
        }
    }

    fn clean_up_code_block_scroll_handles(&self, code_block_ids: HashSet<usize>, cx: &mut App) {
        if self.style.code_block_overflow_x_scroll {
            self.markdown.update(cx, move |markdown, _| {
                markdown.retain_code_block_scroll_handles(&code_block_ids);
            });
        } else {
            self.markdown
                .update(cx, |markdown, _| markdown.clear_code_block_scroll_handles());
        }
    }
}

impl Element for MarkdownElement {
    type RequestLayoutState = RenderedMarkdown;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let math_font_size = self
            .style
            .base_text_style
            .font_size
            .to_pixels(window.rem_size());
        let math_color = self.style.base_text_style.color;
        self.ensure_math_rendered(math_font_size, math_color, cx);

        let render_inputs = self.snapshot_render_inputs(cx);

        let mut builder = MarkdownElementBuilder::new(
            &self.style.container_style,
            self.style.base_text_style.clone(),
            self.style.syntax.clone(),
            self.line_breaking.unwrap_or(render_inputs.line_breaking),
            render_inputs.parsed_markdown.first_rendered_block_start(),
        );
        let parsed_markdown = &render_inputs.parsed_markdown;
        builder.editing = render_inputs.editing_caret.map(|caret| {
            EditingRender::new(
                parsed_markdown.source.clone(),
                caret,
                cx.theme().colors().text_muted,
            )
        });
        let markdown_end = if let Some(last) = parsed_markdown.events.last() {
            last.0.end
        } else {
            0
        };
        let theme = self.style.effective_theme(cx).clone();
        let colors = theme.colors();
        let mut event_state = MarkdownEventState::default();
        for (index, (range, event)) in parsed_markdown.events.iter().enumerate() {
            if event_state.should_skip(range, event) {
                continue;
            }

            if let MarkdownEvent::Start(tag) = event {
                let raw_block = builder
                    .editing
                    .as_ref()
                    .filter(|editing| editing.contains_caret(range))
                    .and_then(|_| match tag {
                        MarkdownTag::CodeBlock { .. } => Some(RawBlock::CodeBlock),
                        MarkdownTag::Paragraph
                            if block_math_for_paragraph(
                                parsed_markdown.source.as_ref(),
                                &parsed_markdown.math_expressions,
                                range,
                            )
                            .is_some() =>
                        {
                            Some(RawBlock::MathParagraph)
                        }
                        MarkdownTag::Table(_) => Some(RawBlock::Table),
                        MarkdownTag::HtmlBlock => Some(RawBlock::HtmlBlock),
                        MarkdownTag::MetadataBlock(_) => Some(RawBlock::Metadata),
                        _ => None,
                    });
                if let Some(raw_block) = raw_block {
                    builder.push_raw_block(
                        &parsed_markdown.source[range.clone()],
                        range.clone(),
                        self.style.code_block.text.clone(),
                    );
                    event_state.raw_block = Some(raw_block);
                    continue;
                }
                if selection::is_inline_span_tag(tag) {
                    builder.push_inline_span(range.clone());
                }
            } else if let MarkdownEvent::End(tag) = event
                && selection::is_inline_span_tag_end(tag)
            {
                builder.reveal_gap_to(range.end);
                builder.pop_inline_span();
            }

            match event {
                MarkdownEvent::RootStart => {
                    if self.show_root_block_markers {
                        builder.push_root_block(range, markdown_end);
                    }
                }
                MarkdownEvent::RootEnd(root_block_index) => {
                    if self.show_root_block_markers {
                        builder.pop_root_block(
                            render_inputs.active_root_block == Some(*root_block_index),
                            colors.border,
                            colors.border_variant,
                        );
                    }
                }
                MarkdownEvent::Start(tag) => match tag {
                    MarkdownTag::Image { dest_url, .. } => {
                        self.push_markdown_image_block(
                            &mut builder,
                            &mut event_state,
                            &render_inputs.images,
                            range,
                            dest_url,
                            &parsed_markdown.events[index..],
                            parsed_markdown.source.as_ref(),
                            cx,
                        );
                    }
                    MarkdownTag::Paragraph => {
                        if let Some(math) = block_math_for_paragraph(
                            parsed_markdown.source.as_ref(),
                            &parsed_markdown.math_expressions,
                            range,
                        ) {
                            self.push_block_math(
                                &mut builder,
                                math,
                                &render_inputs.math_state,
                                math_font_size,
                                math_color,
                                cx,
                            );
                            event_state.rendered_math_block = true;
                            continue;
                        }
                        let text_align_override = builder
                            .table
                            .current_cell_alignment()
                            .and_then(alignment_to_text_align);
                        self.push_markdown_paragraph(
                            &mut builder,
                            range,
                            markdown_end,
                            text_align_override,
                        );
                    }
                    MarkdownTag::Heading { level, .. } => {
                        let text_align_override = builder
                            .table
                            .current_cell_alignment()
                            .and_then(alignment_to_text_align);
                        self.push_markdown_heading(
                            &mut builder,
                            *level,
                            range,
                            markdown_end,
                            text_align_override,
                        );
                    }
                    MarkdownTag::BlockQuote(kind) => {
                        self.push_markdown_block_quote(&mut builder, *kind, range, markdown_end);
                    }
                    MarkdownTag::CodeBlock { kind, .. } => {
                        event_state.current_code_block_text = match &self.code_block_renderer {
                            CodeBlockRenderer::Default {
                                copy_button_visibility,
                                ..
                            } if *copy_button_visibility != CopyButtonVisibility::Hidden => {
                                Some(String::new())
                            }
                            _ => None,
                        };
                        self.push_markdown_code_block(
                            &mut builder,
                            &mut event_state,
                            &render_inputs,
                            kind,
                            range,
                            markdown_end,
                            math_font_size,
                            math_color,
                            window,
                            cx,
                        );
                    }
                    MarkdownTag::HtmlBlock => {
                        builder.push_div(div(), range, markdown_end);
                        if let Some(block) = parsed_markdown.html_blocks.get(&range.start) {
                            self.render_html_block(block, &mut builder, markdown_end, cx);
                            event_state.handled_html_block = true;
                        }
                    }
                    MarkdownTag::List(bullet_index) => {
                        builder.push_list(*bullet_index);
                        builder.push_div(div().pl_2p5(), range, markdown_end);
                    }
                    MarkdownTag::Item => {
                        let bullet = if let Some((task_range, checked)) =
                            task_list_marker_for_item(&parsed_markdown.events, index)
                        {
                            let source = &parsed_markdown.source()[range.clone()];
                            let toggle_state = if checked {
                                ToggleState::Selected
                            } else {
                                ToggleState::Unselected
                            };
                            let checkbox = Checkbox::new(
                                ElementId::Name(source.to_owned().into()),
                                toggle_state,
                            )
                            .fill();

                            let checkbox = if let Some(on_toggle) = self.on_checkbox_toggle.clone()
                            {
                                let task_source_range = task_range;
                                checkbox.on_click(move |_state, window, cx| {
                                    on_toggle(task_source_range.clone(), !checked, window, cx);
                                })
                            } else {
                                checkbox.visualization_only(true)
                            };

                            let line_height = self
                                .style
                                .paragraph_line_height
                                .to_pixels(builder.text_style().font_size, window.rem_size());
                            // List items top-align their bullet, which suits text bullets
                            // but leaves the taller checkbox sitting above the text.
                            // Centering it in a slot one line tall aligns it with the
                            // first line, even when the item wraps.
                            div()
                                .h(line_height)
                                .flex()
                                .items_center()
                                .child(checkbox)
                                .into_any_element()
                        } else if let Some(bullet_index) = builder.next_bullet_index() {
                            div().child(format!("{}.", bullet_index)).into_any_element()
                        } else {
                            div().child("•").into_any_element()
                        };
                        self.push_markdown_list_item(&mut builder, bullet, range, markdown_end);
                    }
                    MarkdownTag::Emphasis => builder.push_text_style(TextStyleRefinement {
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    }),
                    MarkdownTag::Strong => builder.push_text_style(TextStyleRefinement {
                        font_weight: Some(FontWeight::BOLD),
                        ..Default::default()
                    }),
                    MarkdownTag::Strikethrough => builder.push_text_style(TextStyleRefinement {
                        strikethrough: Some(StrikethroughStyle {
                            thickness: px(1.),
                            color: None,
                        }),
                        ..Default::default()
                    }),
                    MarkdownTag::Link { dest_url, .. } => {
                        if builder.code_block_stack.is_empty() {
                            builder.link_depth += 1;
                            builder.push_link(dest_url.clone(), range.clone());
                            let style = self
                                .style
                                .link_callback
                                .as_ref()
                                .and_then(|callback| callback(dest_url, cx))
                                .unwrap_or_else(|| self.style.link.clone());
                            builder.push_text_style(style)
                        }
                    }
                    MarkdownTag::FootnoteDefinition(label) => {
                        if !builder.rendered_footnote_separator {
                            builder.rendered_footnote_separator = true;
                            builder.push_div(
                                div()
                                    .border_t_1()
                                    .mt_2()
                                    .border_color(self.style.rule_color),
                                range,
                                markdown_end,
                            );
                            builder.pop_div();
                        }
                        builder.push_div(
                            div()
                                .pt_1()
                                .mb_1()
                                .line_height(rems(1.3))
                                .text_size(rems(0.85))
                                .h_flex()
                                .items_start()
                                .gap_2()
                                .child(div().text_size(rems(0.85)).child(format!("{}.", label))),
                            range,
                            markdown_end,
                        );
                        builder.push_div(div().flex_1().w_0(), range, markdown_end);
                    }
                    MarkdownTag::MetadataBlock(_) => {
                        if let Some(metadata_block) =
                            parsed_markdown.metadata_blocks.get(&range.start)
                        {
                            self.push_metadata_block(
                                &mut builder,
                                &parsed_markdown.source,
                                metadata_block,
                                markdown_end,
                                cx,
                            );
                            event_state.rendered_metadata_block = true;
                        }
                    }
                    MarkdownTag::Table(alignments) => {
                        builder.table.start(alignments.clone());

                        let column_count = alignments.len();
                        let mut table = div()
                            .id(("table", range.start))
                            .grid()
                            .grid_cols(column_count as u16)
                            .when(self.style.table_columns_min_size, |this| {
                                this.grid_cols_min_content(column_count as u16)
                            })
                            .when(!self.style.table_columns_min_size, |this| {
                                this.grid_cols(column_count as u16)
                            })
                            .w_full()
                            .mb_2()
                            .border(px(1.5))
                            .border_color(colors.border)
                            .rounded_sm()
                            .overflow_x_scroll();
                        // Keep vertical scroll events going to the surrounding pane so the
                        // scrollbar below only takes horizontal ones.
                        table.style().restrict_scroll_to_axis = Some(true);
                        builder.push_div(
                            table.custom_scrollbars(
                                Scrollbars::new(ScrollAxes::Horizontal)
                                    .id(("markdown-table-scrollbar", range.start))
                                    .theme(theme.clone())
                                    .notify_content(),
                                window,
                                cx,
                            ),
                            range,
                            markdown_end,
                        );
                    }
                    MarkdownTag::TableHead => {
                        builder.table.start_head();
                        builder.push_text_style(TextStyleRefinement {
                            font_weight: Some(FontWeight::SEMIBOLD),
                            ..Default::default()
                        });
                    }
                    MarkdownTag::TableRow => {
                        builder.table.start_row();
                    }
                    MarkdownTag::TableCell => {
                        builder.table.start_cell();
                        let is_header = builder.table.in_head;
                        let row_index = builder.table.row_index;
                        let col_index = builder.table.col_index;
                        let alignment = builder.table.current_cell_alignment();
                        let text_align = alignment
                            .and_then(alignment_to_text_align)
                            .unwrap_or(self.style.base_text_style.text_align);

                        let mut cell_div = div()
                            .debug_selector(|| {
                                if is_header {
                                    format!("markdown_table_header_cell_{col_index}")
                                } else {
                                    format!("markdown_table_cell_{row_index}_{col_index}")
                                }
                            })
                            .flex()
                            .flex_col()
                            .h_full()
                            .when(col_index > 0, |this| this.border_l_1())
                            .when(row_index > 0, |this| this.border_t_1())
                            .border_color(colors.border)
                            .px(self.style.table_cell_padding.x)
                            .py(self.style.table_cell_padding.y)
                            .when(is_header, |this| this.bg(colors.title_bar_background))
                            .when(!is_header && row_index % 2 == 1, |this| {
                                this.bg(colors.panel_background)
                            });

                        cell_div = match alignment {
                            Some(Alignment::Center) => cell_div.items_center(),
                            Some(Alignment::Right) => cell_div.items_end(),
                            _ => cell_div,
                        };

                        builder.push_text_style(TextStyleRefinement {
                            text_align: Some(text_align),
                            ..Default::default()
                        });
                        builder.push_div(cell_div, range, markdown_end);
                        builder.push_div(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .w_full()
                                .justify_center()
                                .text_align(text_align),
                            range,
                            markdown_end,
                        );
                    }
                    _ => log::debug!("unsupported markdown tag {:?}", tag),
                },
                MarkdownEvent::End(tag) => match tag {
                    MarkdownTagEnd::Image => {
                        event_state.current_image_block_range.take();
                    }
                    MarkdownTagEnd::Paragraph => {
                        self.pop_markdown_paragraph(&mut builder);
                    }
                    MarkdownTagEnd::Heading(_) => {
                        self.pop_markdown_heading(&mut builder);
                    }
                    MarkdownTagEnd::BlockQuote(_kind) => {
                        self.pop_markdown_block_quote(&mut builder);
                    }
                    MarkdownTagEnd::CodeBlock => {
                        builder.trim_trailing_newline();

                        builder.pop_div();
                        builder.pop_code_block();
                        builder.pop_text_style();

                        let code = event_state
                            .current_code_block_text
                            .take()
                            .unwrap_or_default();

                        if let CodeBlockRenderer::Default {
                            copy_button_visibility,
                            wrap_button_visibility,
                            ..
                        } = &self.code_block_renderer
                            && (*copy_button_visibility != CopyButtonVisibility::Hidden
                                || *wrap_button_visibility != WrapButtonVisibility::Hidden)
                        {
                            let copy_button_visibility = *copy_button_visibility;
                            let wrap_button_visibility = *wrap_button_visibility;
                            builder.modify_current_div(|el| {
                                let any_hover = copy_button_visibility
                                    == CopyButtonVisibility::VisibleOnHover
                                    || wrap_button_visibility
                                        == WrapButtonVisibility::VisibleOnHover;
                                let any_always = copy_button_visibility
                                    == CopyButtonVisibility::AlwaysVisible
                                    || wrap_button_visibility
                                        == WrapButtonVisibility::AlwaysVisible;
                                let use_hover = any_hover && !any_always;

                                let button_row = h_flex()
                                    .gap_0p5()
                                    .absolute()
                                    .bg(colors.editor_background)
                                    .when_else(
                                        use_hover,
                                        |this| {
                                            this.top_1().right_1().visible_on_hover("code_block")
                                        },
                                        |this| this.top_1p5().right_1p5(),
                                    )
                                    .when(
                                        wrap_button_visibility != WrapButtonVisibility::Hidden,
                                        |this| {
                                            let is_wrapped = self
                                                .markdown
                                                .read(cx)
                                                .is_code_block_wrapped(range.start);

                                            this.child(render_wrap_code_block_button(
                                                range.start,
                                                is_wrapped,
                                                self.markdown.clone(),
                                            ))
                                        },
                                    )
                                    .when(
                                        copy_button_visibility != CopyButtonVisibility::Hidden,
                                        |this| {
                                            this.child(render_copy_code_block_button(
                                                range.end,
                                                code,
                                                self.markdown.clone(),
                                                theme.clone(),
                                            ))
                                        },
                                    );

                                el.child(button_row)
                            });
                        }

                        // Pop the parent container.
                        builder.pop_div();
                    }
                    MarkdownTagEnd::HtmlBlock => builder.pop_div(),
                    MarkdownTagEnd::List(_) => {
                        builder.pop_list();
                        builder.pop_div();
                    }
                    MarkdownTagEnd::Item => {
                        self.pop_markdown_list_item(&mut builder);
                    }
                    MarkdownTagEnd::Emphasis => builder.pop_text_style(),
                    MarkdownTagEnd::Strong => builder.pop_text_style(),
                    MarkdownTagEnd::Strikethrough => builder.pop_text_style(),
                    MarkdownTagEnd::Link => {
                        if builder.code_block_stack.is_empty() {
                            builder.link_depth = builder.link_depth.saturating_sub(1);
                            builder.pop_text_style()
                        }
                    }
                    MarkdownTagEnd::Table => {
                        builder.pop_div();
                        builder.table.end();
                    }
                    MarkdownTagEnd::TableHead => {
                        builder.pop_text_style();
                        builder.table.end_head();
                    }
                    MarkdownTagEnd::TableRow => {
                        builder.table.end_row();
                    }
                    MarkdownTagEnd::TableCell => {
                        builder.replace_pending_checkbox(self.on_checkbox_toggle.clone());
                        builder.pop_div();
                        builder.pop_div();
                        builder.pop_text_style();
                        builder.table.end_cell();
                    }
                    MarkdownTagEnd::FootnoteDefinition => {
                        builder.pop_div();
                        builder.pop_div();
                    }
                    MarkdownTagEnd::MetadataBlock(_) => {}
                    _ => log::debug!("unsupported markdown tag end: {:?}", tag),
                },
                MarkdownEvent::Text => {
                    let source = parsed_markdown.source.as_ref();
                    if let Some(current_code_block_text) = &mut event_state.current_code_block_text
                    {
                        current_code_block_text.push_str(&source[range.clone()]);
                    }
                    let math_slice = math_for_text_range(&parsed_markdown.math_expressions, range);
                    if math_slice.is_empty() {
                        builder.push_text(&source[range.clone()], range.clone());
                    } else {
                        let mut cursor = range.start;
                        for math in math_slice {
                            if math.source_range.start < cursor || math.source_range.end > range.end
                            {
                                continue;
                            }
                            if cursor < math.source_range.start {
                                builder.push_text(
                                    &source[cursor..math.source_range.start],
                                    cursor..math.source_range.start,
                                );
                            }
                            // A formula renders as an element, so its source never
                            // reaches the text runs. Reveal it as source when the
                            // caret is inside it, the same way a block shows its own
                            // markers, so it can be edited in place.
                            let revealed = builder
                                .editing
                                .as_ref()
                                .is_some_and(|editing| editing.contains_caret(&math.source_range));
                            if revealed {
                                builder.push_text(
                                    &source[math.source_range.clone()],
                                    math.source_range.clone(),
                                );
                            } else if math.contents.display {
                                builder.begin_inline_flow();
                                self.push_block_math(
                                    &mut builder,
                                    math,
                                    &render_inputs.math_state,
                                    math_font_size,
                                    math_color,
                                    cx,
                                );
                            } else {
                                let element = render_math(
                                    math,
                                    &render_inputs.math_state,
                                    math_font_size,
                                    math_color,
                                    cx,
                                );
                                builder.push_inline_sourced_element(
                                    math.source_range.clone(),
                                    element,
                                );
                            }
                            cursor = math.source_range.end;
                        }
                        if cursor < range.end {
                            builder.push_text(&source[cursor..range.end], cursor..range.end);
                        }
                    }
                }
                MarkdownEvent::SubstitutedText(text) => {
                    if let Some(current_code_block_text) = &mut event_state.current_code_block_text
                    {
                        current_code_block_text.push_str(text);
                    }
                    builder.push_text(text, range.clone());
                }
                MarkdownEvent::Code => {
                    let full_range =
                        selection::inline_code_full_range(parsed_markdown.source.as_ref(), &range);
                    builder.push_inline_span(full_range.clone());
                    self.push_markdown_code_span(
                        &mut builder,
                        &parsed_markdown.source[range.clone()],
                        range.clone(),
                        cx,
                    );
                    builder.reveal_gap_to(full_range.end);
                    builder.pop_inline_span();
                }
                MarkdownEvent::SubstitutedCode(text) => {
                    let full_range =
                        selection::inline_code_full_range(parsed_markdown.source.as_ref(), &range);
                    builder.push_inline_span(full_range.clone());
                    self.push_markdown_code_span(&mut builder, text, range.clone(), cx);
                    builder.reveal_gap_to(full_range.end);
                    builder.pop_inline_span();
                }
                MarkdownEvent::Html => {
                    let html = &parsed_markdown.source[range.clone()];
                    if html.starts_with("<!--") {
                        builder.html_comment = true;
                    }
                    if html.trim_end().ends_with("-->") {
                        builder.html_comment = false;
                        continue;
                    }
                    if builder.html_comment {
                        continue;
                    }
                    builder.push_text(html, range.clone());
                }
                MarkdownEvent::InlineHtml => {
                    let html = &parsed_markdown.source[range.clone()];
                    if let Some(code) = html.strip_circumfix("<code>", "</code>") {
                        let code_start = range.start + "<code>".len();
                        self.push_markdown_code_span(
                            &mut builder,
                            code,
                            code_start..code_start + code.len(),
                            cx,
                        );
                        continue;
                    }
                    if html.starts_with("<code>") {
                        builder.push_text_style(self.style.inline_code.clone());
                        continue;
                    }
                    if html.trim_end().starts_with("</code>") {
                        builder.pop_text_style();
                        continue;
                    }
                    builder.push_text(&parsed_markdown.source[range.clone()], range.clone());
                }
                MarkdownEvent::Rule => {
                    builder.push_div(
                        div()
                            .border_b_1()
                            .my(self.style.paragraph_spacing)
                            .border_color(self.style.rule_color),
                        range,
                        markdown_end,
                    );
                    builder.pop_div()
                }
                MarkdownEvent::SoftBreak if !self.style.soft_break_as_hard_break => {
                    builder.push_soft_break(range.clone());
                }
                MarkdownEvent::SoftBreak | MarkdownEvent::HardBreak => {
                    builder.push_line_break(range.clone());
                }
                MarkdownEvent::TaskListMarker(_) => {
                    // handled inside the `MarkdownTag::Item` case
                }
                MarkdownEvent::FootnoteReference(label) => {
                    builder.push_footnote_ref(label.clone(), range.clone());
                    builder.push_text_style(self.style.link.clone());
                    builder.push_text(&format!("[{label}]"), range.clone());
                    builder.pop_text_style();
                }
            }
        }
        self.clean_up_code_block_scroll_handles(event_state.code_block_ids, cx);
        let mut rendered_markdown = builder.build();
        #[cfg(test)]
        if let Some(on_render) = self.on_render.as_ref() {
            on_render(rendered_markdown.text.clone());
        }
        let child_layout_id = rendered_markdown.element.request_layout(window, cx);
        let layout_id = window.request_layout(gpui::Style::default(), [child_layout_id], cx);
        (layout_id, rendered_markdown)
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        rendered_markdown: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let focus_handle = self.markdown.read(cx).focus_handle.clone();
        window.set_focus_handle(&focus_handle, cx);
        window.set_view_id(self.markdown.entity_id());

        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        rendered_markdown.element.prepaint(window, cx);
        rendered_markdown
            .text
            .visible_bounds
            .set(Some(bounds.intersect(&window.content_mask().bounds)));
        self.autoscroll(&rendered_markdown.text, window, cx);
        hitbox
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        _bounds: Bounds<Pixels>,
        rendered_markdown: &mut Self::RequestLayoutState,
        hitbox: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let mut context = KeyContext::default();
        context.add("Markdown");
        window.set_key_context(context);

        let markdown_focus_handle = self.markdown.read(cx).focus_handle.clone();
        let input_focus_handle = if markdown_focus_handle.is_focused(window) {
            Some(markdown_focus_handle)
        } else {
            self.input_focus_handle
                .clone()
                .filter(|focus_handle| focus_handle.is_focused(window))
        };
        if let Some(input_focus_handle) = input_focus_handle {
            window.handle_input(
                &input_focus_handle,
                MarkdownInputHandler::new(self.markdown.clone(), rendered_markdown.text.clone()),
                cx,
            );
        }

        window.on_action(std::any::TypeId::of::<crate::Copy>(), {
            let entity = self.markdown.clone();
            let text = rendered_markdown.text.clone();
            move |_, phase, window, cx| {
                let text = text.clone();
                if phase == DispatchPhase::Bubble {
                    entity.update(cx, move |this, cx| this.copy(&text, window, cx))
                }
            }
        });
        window.on_action(std::any::TypeId::of::<crate::SelectAll>(), {
            let entity = self.markdown.clone();
            move |_, phase, _window, cx| {
                if phase == DispatchPhase::Bubble {
                    entity.update(cx, move |this, cx| this.select_all(cx))
                }
            }
        });
        window.on_action(std::any::TypeId::of::<crate::CopyAsMarkdown>(), {
            let entity = self.markdown.clone();
            move |_, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    entity.update(cx, move |this, cx| this.copy_as_markdown(window, cx))
                }
            }
        });

        self.paint_mouse_listeners(hitbox, &rendered_markdown.text, window, cx);
        rendered_markdown.element.paint(window, cx);
        self.paint_search_highlights(&rendered_markdown.text, window, cx);
        self.paint_selection(&rendered_markdown.text, window, cx);
        self.paint_editing_composition(&rendered_markdown.text, window, cx);
        self.paint_editing_caret(&rendered_markdown.text, window, cx);
    }
}

fn collect_image_alt_text(
    events_from_image_start: &[(Range<usize>, MarkdownEvent)],
    source: &str,
) -> Option<SharedString> {
    let mut alt_text = String::new();
    for (range, event) in events_from_image_start.iter().skip(1) {
        match event {
            MarkdownEvent::End(MarkdownTagEnd::Image) => break,
            MarkdownEvent::Text => alt_text.push_str(&source[range.clone()]),
            _ => {}
        }
    }
    if alt_text.is_empty() {
        None
    } else {
        Some(alt_text.into())
    }
}

fn image_fallback_element(
    dest_url: SharedString,
    alt_text: Option<SharedString>,
    open_image_url_on_click: bool,
    failed_to_load_label: SharedString,
    failed_to_load_tooltip: SharedString,
) -> AnyElement {
    let link_label = alt_text
        .filter(|alt| !alt.is_empty())
        .unwrap_or_else(|| dest_url.clone());

    let label = failed_to_load_label.replace("{}", link_label.as_str());

    div()
        .id("image-fallback")
        .min_w_0()
        .child(Label::new(label).color(Color::Warning).underline())
        .tooltip(Tooltip::text(failed_to_load_tooltip))
        .when(open_image_url_on_click, |this| {
            this.cursor_pointer().on_click(move |_, _, cx| {
                cx.stop_propagation();
                cx.open_url(&dest_url);
            })
        })
        .into_any_element()
}
fn apply_heading_style(
    mut heading: Div,
    level: pulldown_cmark::HeadingLevel,
    custom_styles: Option<&HeadingLevelStyles>,
    border_color: Option<Hsla>,
) -> Div {
    heading = match level {
        pulldown_cmark::HeadingLevel::H1 => heading.text_3xl(),
        pulldown_cmark::HeadingLevel::H2 => heading.text_2xl(),
        pulldown_cmark::HeadingLevel::H3 => heading.text_xl(),
        pulldown_cmark::HeadingLevel::H4 => heading.text_lg(),
        pulldown_cmark::HeadingLevel::H5 => heading.text_base(),
        pulldown_cmark::HeadingLevel::H6 => heading.text_sm(),
    };

    heading = match level {
        pulldown_cmark::HeadingLevel::H1 => heading,
        _ => heading.mt_6(),
    };

    if let Some(border_color) = border_color
        && matches!(
            level,
            pulldown_cmark::HeadingLevel::H1
                | pulldown_cmark::HeadingLevel::H2
                | pulldown_cmark::HeadingLevel::H3
        )
    {
        heading = heading.pb_1().border_b_1().border_color(border_color);
    }

    if let Some(style) = heading_level_style(level, custom_styles) {
        heading.style().text = style.clone();
    }

    heading
}

fn heading_level_style(
    level: pulldown_cmark::HeadingLevel,
    custom_styles: Option<&HeadingLevelStyles>,
) -> Option<&TextStyleRefinement> {
    let styles = custom_styles?;
    match level {
        pulldown_cmark::HeadingLevel::H1 => styles.h1.as_ref(),
        pulldown_cmark::HeadingLevel::H2 => styles.h2.as_ref(),
        pulldown_cmark::HeadingLevel::H3 => styles.h3.as_ref(),
        pulldown_cmark::HeadingLevel::H4 => styles.h4.as_ref(),
        pulldown_cmark::HeadingLevel::H5 => styles.h5.as_ref(),
        pulldown_cmark::HeadingLevel::H6 => styles.h6.as_ref(),
    }
}

fn render_wrap_code_block_button(
    id: usize,
    is_wrapped: bool,
    markdown: Entity<Markdown>,
) -> impl IntoElement {
    let (icon, tooltip) = if is_wrapped {
        (IconName::TextUnwrap, "Unwrap Content")
    } else {
        (IconName::TextWrap, "Wrap Content")
    };

    IconButton::new(("wrap-code-block", id), icon)
        .icon_size(IconSize::Small)
        .icon_color(Color::Muted)
        .tooltip(Tooltip::text(tooltip))
        .on_click(move |_event, _window, cx| {
            markdown.update(cx, |markdown, cx| {
                markdown.toggle_code_block_wrap(id);
                cx.notify();
            });
        })
}

fn render_copy_code_block_button(
    id: usize,
    code: String,
    markdown: Entity<Markdown>,
    theme: Arc<Theme>,
) -> impl IntoElement {
    let id = ElementId::named_usize("copy-markdown-code", id);

    CopyButton::new(id.clone(), code.clone())
        .theme(theme)
        .custom_on_click({
            let markdown = markdown;
            move |_window, cx| {
                let id = id.clone();
                markdown.update(cx, |this, cx| {
                    this.copied_code_blocks.insert(id.clone());

                    cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));

                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(2)).await;

                        cx.update(|cx| {
                            this.update(cx, |this, cx| {
                                this.copied_code_blocks.remove(&id);
                                cx.notify();
                            })
                        })
                        .ok();
                    })
                    .detach();
                });
            }
        })
}

impl IntoElement for MarkdownElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

pub enum AnyDiv {
    Div(Div),
    Stateful(Stateful<Div>),
}

impl AnyDiv {
    fn into_any_element(self) -> AnyElement {
        match self {
            Self::Div(div) => div.into_any_element(),
            Self::Stateful(div) => div.into_any_element(),
        }
    }
}

impl From<Div> for AnyDiv {
    fn from(value: Div) -> Self {
        Self::Div(value)
    }
}

impl From<Stateful<Div>> for AnyDiv {
    fn from(value: Stateful<Div>) -> Self {
        Self::Stateful(value)
    }
}

impl Styled for AnyDiv {
    fn style(&mut self) -> &mut StyleRefinement {
        match self {
            Self::Div(div) => div.style(),
            Self::Stateful(div) => div.style(),
        }
    }
}

impl ParentElement for AnyDiv {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        match self {
            Self::Div(div) => div.extend(elements),
            Self::Stateful(div) => div.extend(elements),
        }
    }
}

#[derive(Default)]
struct TableState {
    alignments: Vec<Alignment>,
    in_head: bool,
    in_cell: bool,
    row_index: usize,
    col_index: usize,
}

impl TableState {
    fn start(&mut self, alignments: Vec<Alignment>) {
        self.alignments = alignments;
        self.in_head = false;
        self.in_cell = false;
        self.row_index = 0;
        self.col_index = 0;
    }

    fn end(&mut self) {
        self.alignments.clear();
        self.in_head = false;
        self.in_cell = false;
        self.row_index = 0;
        self.col_index = 0;
    }

    fn start_head(&mut self) {
        self.in_head = true;
    }

    fn end_head(&mut self) {
        self.in_head = false;
    }

    fn start_row(&mut self) {
        self.col_index = 0;
    }

    fn end_row(&mut self) {
        self.row_index += 1;
    }

    fn start_cell(&mut self) {
        self.in_cell = true;
    }

    fn end_cell(&mut self) {
        self.in_cell = false;
        self.col_index += 1;
    }

    fn current_cell_alignment(&self) -> Option<Alignment> {
        if self.alignments.is_empty() {
            return None;
        }
        if self.in_head {
            return Some(Alignment::Center);
        }
        self.alignments.get(self.col_index).copied()
    }
}

fn alignment_to_text_align(alignment: Alignment) -> Option<TextAlign> {
    match alignment {
        Alignment::Left => Some(TextAlign::Left),
        Alignment::Center => Some(TextAlign::Center),
        Alignment::Right => Some(TextAlign::Right),
        Alignment::None => None,
    }
}

// The contents of loose list items are wrapped in a paragraph, so their task
// marker follows `Start(Paragraph)` rather than `Start(Item)`.
fn task_list_marker_for_item(
    events: &[(Range<usize>, MarkdownEvent)],
    item_index: usize,
) -> Option<(Range<usize>, bool)> {
    let next_index = item_index.checked_add(1)?;
    let marker_index = match &events.get(next_index)?.1 {
        MarkdownEvent::Start(MarkdownTag::Paragraph) => next_index.checked_add(1)?,
        MarkdownEvent::TaskListMarker(_) => next_index,
        _ => return None,
    };

    match events.get(marker_index)? {
        (range, MarkdownEvent::TaskListMarker(checked)) => Some((range.clone(), *checked)),
        _ => None,
    }
}

struct MetadataCellStyle {
    row_index: usize,
    is_key: bool,
}

struct MarkdownElementBuilder {
    div_stack: Vec<DivStackEntry>,
    rendered_lines: Vec<RenderedLine>,
    pending_line: PendingLine,
    rendered_links: Vec<RenderedLink>,
    rendered_footnote_refs: Vec<RenderedFootnoteRef>,
    current_source_index: usize,
    /// The source offset of the first rendered block, whose top margin is removed.
    first_block_start: usize,
    html_comment: bool,
    rendered_footnote_separator: bool,
    base_text_style: TextStyle,
    text_style_stack: Vec<TextStyleRefinement>,
    code_block_stack: Vec<Option<Arc<Language>>>,
    link_depth: usize,
    list_stack: Vec<ListStackEntry>,
    table: TableState,
    syntax_theme: Arc<SyntaxTheme>,
    line_breaking: MarkdownLineBreaking,
    /// Set while the preview is in editing mode.
    editing: Option<EditingRender>,
}

struct DivStackEntry {
    div: AnyDiv,
    line_break_mode: LineBreakMode,
    text_line_breaking: Option<TextLineBreaking>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum LineBreakMode {
    TextLayout,
    FlexWrap,
}

impl DivStackEntry {
    fn new(div: impl Into<AnyDiv>) -> Self {
        Self {
            div: div.into(),
            line_break_mode: LineBreakMode::TextLayout,
            text_line_breaking: None,
        }
    }
}

#[derive(Default)]
struct PendingLine {
    text: String,
    runs: Vec<TextRun>,
    source_mappings: Vec<SourceMapping>,
}

struct ListStackEntry {
    bullet_index: Option<u64>,
}

impl MarkdownElementBuilder {
    fn new(
        container_style: &StyleRefinement,
        base_text_style: TextStyle,
        syntax_theme: Arc<SyntaxTheme>,
        line_breaking: MarkdownLineBreaking,
        first_block_start: usize,
    ) -> Self {
        Self {
            div_stack: vec![{
                let mut base_div = div();
                base_div.style().refine(container_style);
                DivStackEntry::new(base_div.debug_selector(|| "inner".into()))
            }],
            rendered_lines: Vec::new(),
            pending_line: PendingLine::default(),
            rendered_links: Vec::new(),
            rendered_footnote_refs: Vec::new(),
            current_source_index: 0,
            first_block_start,
            html_comment: false,
            rendered_footnote_separator: false,
            base_text_style,
            text_style_stack: Vec::new(),
            code_block_stack: Vec::new(),
            link_depth: 0,
            list_stack: Vec::new(),
            table: TableState::default(),
            syntax_theme,
            line_breaking,
            editing: None,
        }
    }

    fn push_text_style(&mut self, style: TextStyleRefinement) {
        self.text_style_stack.push(style);
    }

    fn text_style(&self) -> TextStyle {
        let mut style = self.base_text_style.clone();
        for refinement in &self.text_style_stack {
            style.refine(refinement);
        }
        style
    }

    fn pop_text_style(&mut self) {
        self.text_style_stack.pop();
    }

    fn push_div(&mut self, div: impl Into<AnyDiv>, range: &Range<usize>, markdown_end: usize) {
        let mut div = div.into();
        self.flush_text();

        if range.start == self.first_block_start {
            // Remove the top margin on the first element.
            div.style().refine(&StyleRefinement {
                margin: gpui::EdgesRefinement {
                    top: Some(Length::Definite(px(0.).into())),
                    left: None,
                    right: None,
                    bottom: None,
                },
                ..Default::default()
            });
        }

        if range.end == markdown_end {
            div.style().refine(&StyleRefinement {
                margin: gpui::EdgesRefinement {
                    top: None,
                    left: None,
                    right: None,
                    bottom: Some(Length::Definite(rems(0.).into())),
                },
                ..Default::default()
            });
        }

        self.div_stack.push(DivStackEntry::new(div));
    }

    fn push_root_block(&mut self, range: &Range<usize>, markdown_end: usize) {
        self.push_div(
            div().group("markdown-root-block").relative(),
            range,
            markdown_end,
        );
        self.push_div(div().pl_4(), range, markdown_end);
    }

    fn push_line_break(&mut self, source_range: Range<usize>) {
        if self.uses_flex_line_breaks() {
            self.modify_current_div(|el| el.child(div().w_full().h_0()));
        } else {
            self.push_text("\n", source_range);
        }
    }

    fn push_soft_break(&mut self, source_range: Range<usize>) {
        // A soft break right after an item in flex wrap container would otherwise
        // render as a stray leading space before the next wrapped item.
        if self.uses_flex_line_breaks() && self.pending_line.text.is_empty() {
            return;
        }
        self.push_text(" ", source_range);
    }

    fn append_child(&mut self, child: AnyElement) {
        self.div_stack
            .last_mut()
            .expect("collection should not be empty")
            .div
            .extend([child]);
    }

    fn uses_flex_line_breaks(&self) -> bool {
        self.div_stack
            .last()
            .is_some_and(|entry| entry.line_break_mode == LineBreakMode::FlexWrap)
    }
    fn modify_current_div(&mut self, f: impl FnOnce(AnyDiv) -> AnyDiv) {
        self.flush_text();
        if let Some(mut entry) = self.div_stack.pop() {
            entry.div = f(entry.div);
            self.div_stack.push(entry);
        }
    }

    fn pop_root_block(
        &mut self,
        is_active: bool,
        active_gutter_color: Hsla,
        hovered_gutter_color: Hsla,
    ) {
        self.pop_div();
        self.modify_current_div(|el| {
            el.child(
                div()
                    .h_full()
                    .w(px(4.0))
                    .when(is_active, |this| this.bg(active_gutter_color))
                    .group_hover("markdown-root-block", |this| {
                        if is_active {
                            this
                        } else {
                            this.bg(hovered_gutter_color)
                        }
                    })
                    .rounded_xs()
                    .absolute()
                    .left_0()
                    .top_0(),
            )
        });
        self.pop_div();
    }

    fn pop_div(&mut self) {
        self.flush_text();
        let div = self
            .div_stack
            .pop()
            .expect("collection should not be empty")
            .div
            .into_any_element();
        self.append_child(div);
    }

    fn push_sourced_element(&mut self, source_range: Range<usize>, element: impl Into<AnyElement>) {
        self.push_sourced_element_sized(source_range, false, element);
    }

    /// Like [`Self::push_sourced_element`], but the wrapper spans the full
    /// container width. A centered display formula needs this so its inner
    /// `w_full` content is sized against the container even when the
    /// surrounding row is a flex container.
    fn push_full_width_sourced_element(
        &mut self,
        source_range: Range<usize>,
        element: impl Into<AnyElement>,
    ) {
        self.push_sourced_element_sized(source_range, true, element);
    }

    fn push_sourced_element_sized(
        &mut self,
        source_range: Range<usize>,
        full_width: bool,
        element: impl Into<AnyElement>,
    ) {
        self.flush_text();
        let anchor = self.render_source_anchor(source_range.clone());
        let wrapper = div()
            .relative()
            .when(full_width, |wrapper| wrapper.w_full());
        self.append_child(
            wrapper
                .child(anchor)
                .child(element.into())
                .into_any_element(),
        );
        // The element consumed its source range, so the syntax revealed before the
        // next text run must start after it instead of repeating the block source.
        self.current_source_index = self.current_source_index.max(source_range.end);
    }

    /// Switch the current container to a wrapping flex row so text and the
    /// inline elements that interrupt it share a line, matching how inline
    /// images are laid out. Text flushed after this point is allowed to shrink
    /// and wrap instead of overflowing the row.
    fn begin_inline_flow(&mut self) {
        let align = self.text_style().text_align;
        if let Some(entry) = self.div_stack.last_mut() {
            entry.line_break_mode = LineBreakMode::FlexWrap;
        }
        self.modify_current_div(|el| {
            let el = el.flex().flex_row().flex_wrap().items_baseline();
            match align {
                TextAlign::Left => el.justify_start(),
                TextAlign::Center => el.justify_center(),
                TextAlign::Right => el.justify_end(),
            }
        });
    }

    /// Append a sourced element that should flow inline with surrounding text,
    /// such as an inline equation.
    fn push_inline_sourced_element(
        &mut self,
        source_range: Range<usize>,
        element: impl Into<AnyElement>,
    ) {
        self.begin_inline_flow();
        self.push_sourced_element(source_range, element);
    }

    fn push_list(&mut self, bullet_index: Option<u64>) {
        self.list_stack.push(ListStackEntry { bullet_index });
    }

    fn next_bullet_index(&mut self) -> Option<u64> {
        self.list_stack.last_mut().and_then(|entry| {
            let item_index = entry.bullet_index.as_mut()?;
            *item_index += 1;
            Some(*item_index - 1)
        })
    }

    fn pop_list(&mut self) {
        self.list_stack.pop();
    }

    fn push_code_block(&mut self, language: Option<Arc<Language>>) {
        self.code_block_stack.push(language);
    }

    fn pop_code_block(&mut self) {
        self.code_block_stack.pop();
    }

    fn push_link(&mut self, destination_url: SharedString, source_range: Range<usize>) {
        self.rendered_links.push(RenderedLink {
            source_range,
            destination_url,
        });
    }

    fn push_footnote_ref(&mut self, label: SharedString, source_range: Range<usize>) {
        self.rendered_footnote_refs.push(RenderedFootnoteRef {
            source_range,
            label,
        });
    }

    fn push_text(&mut self, text: &str, source_range: Range<usize>) {
        self.reveal_gap_to(source_range.start);
        self.push_text_unrevealed(text, source_range);
    }

    /// Renders the syntax the parser skipped between the last rendered text and
    /// `end` in the muted reveal color when the caret asks for it.
    fn reveal_gap_to(&mut self, end: usize) {
        let Some(editing) = self.editing.as_ref() else {
            return;
        };
        if end < self.current_source_index {
            return;
        }
        let gap = self.current_source_index..end;
        let revealed = editing.revealed_gap(gap).map(|revealed| {
            (
                editing.text(revealed.clone()).to_owned(),
                editing.marker_color(),
                revealed,
            )
        });

        // Consume the gap even when it stays hidden, so the next text run does
        // not mistake skipped syntax for a block marker.
        self.current_source_index = end;

        let Some((text, color, revealed)) = revealed else {
            return;
        };
        self.text_style_stack.push(TextStyleRefinement {
            color: Some(color),
            ..Default::default()
        });
        self.push_text_unrevealed(&text, revealed);
        self.text_style_stack.pop();
    }

    fn push_inline_span(&mut self, range: Range<usize>) {
        if let Some(editing) = self.editing.as_mut() {
            editing.push_inline(range);
        }
    }

    fn pop_inline_span(&mut self) {
        if let Some(editing) = self.editing.as_mut() {
            editing.pop_inline();
        }
    }

    /// Renders a whole non-prose block as its raw source, one text run per line.
    fn push_raw_block(
        &mut self,
        text: &str,
        source_range: Range<usize>,
        style: TextStyleRefinement,
    ) {
        self.push_text_style(style);
        let mut offset = source_range.start;
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                offset += 1;
                self.push_line_break(offset..offset);
            }
            if !line.is_empty() {
                self.push_text(line, offset..offset + line.len());
                offset += line.len();
            }
        }
        self.pop_text_style();
    }

    fn push_text_unrevealed(&mut self, text: &str, source_range: Range<usize>) {
        let rendered_start = self.pending_line.text.len();
        self.pending_line.source_mappings.push(SourceMapping {
            rendered_index: rendered_start,
            source_index: source_range.start,
        });
        // Within a mapping, a rendered index and its source index advance together. Text
        // longer than its source, such as dashes substituted for a run of hyphens, would
        // run out of source that way, so each of its characters gets a mapping of its own.
        if text.len() > source_range.len() {
            let mut previous_source_index = source_range.start;
            for (char_index, _) in text.char_indices().skip(1) {
                let source_index =
                    source_range.start + char_index * source_range.len() / text.len();
                if source_index > previous_source_index {
                    self.pending_line.source_mappings.push(SourceMapping {
                        rendered_index: rendered_start + char_index,
                        source_index,
                    });
                    previous_source_index = source_index;
                }
            }
        }
        self.pending_line.text.push_str(text);
        self.current_source_index = source_range.end;

        // Compute the base text style once
        let text_style = self.text_style();

        if let Some(Some(language)) = self.code_block_stack.last() {
            let mut offset = 0;
            for (range, highlight_id) in language.highlight_text(&Rope::from(text), 0..text.len()) {
                if range.start > offset {
                    self.pending_line
                        .runs
                        .push(text_style.to_run(range.start - offset));
                }

                let run_len = range.len();
                if let Some(highlight) = self.syntax_theme.get(highlight_id).cloned() {
                    self.pending_line
                        .runs
                        .push(text_style.clone().highlight(highlight).to_run(run_len));
                } else {
                    self.pending_line.runs.push(text_style.to_run(run_len));
                }
                offset = range.end;
            }

            if offset < text.len() {
                self.pending_line
                    .runs
                    .push(text_style.to_run(text.len() - offset));
            }
        } else {
            self.pending_line.runs.push(text_style.to_run(text.len()));
        }
    }

    fn trim_trailing_newline(&mut self) {
        if self.pending_line.text.ends_with('\n') {
            self.pending_line
                .text
                .truncate(self.pending_line.text.len() - 1);
            self.pending_line
                .runs
                .last_mut()
                .expect("collection should not be empty")
                .len -= 1;
            self.current_source_index -= 1;
        }
    }

    fn replace_pending_checkbox(&mut self, on_toggle: Option<CheckboxToggleCallback>) {
        let text = &self.pending_line.text;
        let trimmed = text.trim();
        if trimmed != "[x]" && trimmed != "[X]" && trimmed != "[ ]" {
            return;
        }
        let checked = trimmed != "[ ]";
        let leading_whitespace = text.len() - text.trim_start().len();
        let marker_rendered = leading_whitespace..leading_whitespace + trimmed.len();
        let marker_source = self
            .source_range_for_rendered(&marker_rendered)
            .expect("pending checkbox text must have source mappings");

        self.pending_line = PendingLine::default();

        let toggle_state = if checked {
            ToggleState::Selected
        } else {
            ToggleState::Unselected
        };
        let checkbox = Checkbox::new(
            ElementId::Name(
                format!(
                    "table_checkbox_{}_{}",
                    marker_source.start, marker_source.end
                )
                .into(),
            ),
            toggle_state,
        )
        .fill();

        let checkbox = if let Some(on_toggle) = on_toggle {
            checkbox
                .on_click(move |_state, window, cx| {
                    on_toggle(marker_source.clone(), !checked, window, cx);
                })
                .into_any_element()
        } else {
            checkbox.visualization_only(true).into_any_element()
        };

        let mut checkbox_container = h_flex().w_full();
        checkbox_container = match self.text_style().text_align {
            TextAlign::Left => checkbox_container.justify_start(),
            TextAlign::Center => checkbox_container.justify_center(),
            TextAlign::Right => checkbox_container.justify_end(),
        };

        self.append_child(checkbox_container.child(checkbox).into_any_element());
    }

    fn source_range_for_rendered(&self, rendered: &Range<usize>) -> Option<Range<usize>> {
        source_range_for_rendered(&self.pending_line.source_mappings, rendered)
    }

    fn render_source_anchor(&mut self, source_range: Range<usize>) -> AnyElement {
        let mut text_style = self.base_text_style.clone();
        text_style.color = Hsla::transparent_black();
        let text = "\u{200B}";
        let styled_text = StyledText::new(text).with_runs(vec![text_style.to_run(text.len())]);
        self.rendered_lines.push(RenderedLine {
            layout: styled_text.layout().clone(),
            source_mappings: vec![SourceMapping {
                rendered_index: 0,
                source_index: source_range.start,
            }],
            source_end: source_range.end,
            language: None,
            text_align: TextAlign::Left,
        });
        div()
            .absolute()
            .top_0()
            .left_0()
            .opacity(0.)
            .child(styled_text)
            .into_any_element()
    }

    fn flush_text(&mut self) {
        let line = mem::take(&mut self.pending_line);
        if line.text.is_empty() {
            return;
        }

        let mut text = StyledText::new(line.text).with_runs(line.runs);
        if let Some(line_breaking) = self
            .div_stack
            .last()
            .and_then(|entry| entry.text_line_breaking)
        {
            text = text.with_line_breaking(line_breaking);
        }
        let text_align = self.text_style().text_align;
        self.rendered_lines.push(RenderedLine {
            layout: text.layout().clone(),
            source_mappings: line.source_mappings,
            source_end: self.current_source_index,
            language: self.code_block_stack.last().cloned().flatten(),
            text_align,
        });
        if self.uses_flex_line_breaks() {
            self.append_child(div().max_w_full().min_w_0().child(text).into_any_element());
        } else {
            self.append_child(text.into_any());
        }
    }

    fn build(mut self) -> RenderedMarkdown {
        debug_assert_eq!(self.div_stack.len(), 1);
        self.flush_text();
        RenderedMarkdown {
            element: self
                .div_stack
                .pop()
                .expect("collection should not be empty")
                .div
                .into_any_element(),
            text: RenderedText {
                lines: self.rendered_lines.into(),
                links: self.rendered_links.into(),
                footnote_refs: self.rendered_footnote_refs.into(),
                visible_bounds: Rc::new(Cell::new(None)),
            },
        }
    }
}

struct RenderedLine {
    layout: TextLayout,
    source_mappings: Vec<SourceMapping>,
    source_end: usize,
    language: Option<Arc<Language>>,
    text_align: TextAlign,
}

impl RenderedLine {
    /// Returns the rendered index for a source index, which may lie in syntax this line hides.
    ///
    /// A source index in hidden syntax maps to the nearest rendered text: the end of the segment
    /// before it, or the start of the line. The result is not necessarily a character boundary,
    /// because rendered text can differ from its source.
    fn rendered_index_for_source_index(&self, source_index: usize) -> usize {
        if source_index >= self.source_end {
            return self.layout.len();
        }

        let mapping_ix = self
            .source_mappings
            .partition_point(|mapping| mapping.source_index <= source_index)
            .saturating_sub(1);
        let Some(mapping) = self.source_mappings.get(mapping_ix) else {
            return 0;
        };
        let segment_end = self
            .source_mappings
            .get(mapping_ix + 1)
            .map_or(self.layout.len(), |next_mapping| {
                next_mapping.rendered_index
            });
        (mapping.rendered_index + source_index.saturating_sub(mapping.source_index))
            .min(segment_end)
    }

    /// Returns the source index for a rendered index.
    ///
    /// Rendered text can be longer than its source, so the result is kept within the source of
    /// the segment containing the index.
    fn source_index_for_rendered_index(&self, rendered_index: usize) -> usize {
        if rendered_index >= self.layout.len() {
            return self.source_end;
        }

        let mapping_ix = match self
            .source_mappings
            .binary_search_by_key(&rendered_index, |probe| probe.rendered_index)
        {
            Ok(ix) => ix,
            Err(0) => return 0,
            Err(ix) => ix - 1,
        };
        let mapping = &self.source_mappings[mapping_ix];
        let segment_source_end = self
            .source_mappings
            .get(mapping_ix + 1)
            .map_or(self.source_end, |next_mapping| next_mapping.source_index);
        (mapping.source_index + (rendered_index - mapping.rendered_index)).min(segment_source_end)
    }

    /// Returns the source index for use as an exclusive range end at a word/selection boundary.
    /// When the rendered index is exactly at the start of a segment with a gap from the previous
    /// segment (e.g., after stripped markdown syntax like backticks), this returns the end of the
    /// previous segment rather than the start of the current one.
    fn source_index_for_exclusive_rendered_end(&self, rendered_index: usize) -> usize {
        if rendered_index >= self.layout.len() {
            return self.source_end;
        }

        let Ok(ix) = self
            .source_mappings
            .binary_search_by_key(&rendered_index, |probe| probe.rendered_index)
        else {
            return self.source_index_for_rendered_index(rendered_index);
        };

        // Exact match at the start of a segment. Check if there's a gap from the previous segment.
        if ix > 0 {
            let prev_mapping = &self.source_mappings[ix - 1];
            let mapping = &self.source_mappings[ix];
            let prev_segment_len = mapping.rendered_index - prev_mapping.rendered_index;
            let prev_source_end = prev_mapping.source_index + prev_segment_len;
            if prev_source_end < mapping.source_index {
                return prev_source_end;
            }
        }

        self.source_mappings[ix].source_index
    }

    fn alignment_offset_for_segment(
        &self,
        available_width: Pixels,
        segment_start_x: Pixels,
        segment_end_x: Pixels,
    ) -> Pixels {
        let segment_width = segment_end_x - segment_start_x;
        match self.text_align {
            TextAlign::Left => px(0.),
            TextAlign::Center => ((available_width - segment_width) / 2.).max(px(0.)),
            TextAlign::Right => (available_width - segment_width).max(px(0.)),
        }
    }

    fn source_index_for_position(&self, position: Point<Pixels>) -> Result<usize, usize> {
        let adjusted_position = maybe!({
            if self.text_align == TextAlign::Left {
                return None;
            }

            let Some(wrapped_line) = self.layout.line_layout_for_index(0) else {
                return None;
            };

            let bounds = self.layout.bounds();
            let line_height = self.layout.line_height();
            let relative_y = (position.y - bounds.top()).max(px(0.));
            let wrapped_row_ix = (relative_y / line_height) as usize;
            let boundaries = wrapped_line.wrap_boundaries();

            let segment_start_x = if wrapped_row_ix == 0 {
                px(0.)
            } else {
                boundaries.get(wrapped_row_ix - 1).map_or(px(0.), |b| {
                    wrapped_line.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix]
                        .position
                        .x
                })
            };
            let segment_end_x =
                boundaries
                    .get(wrapped_row_ix)
                    .map_or(wrapped_line.unwrapped_layout.width, |b| {
                        wrapped_line.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix]
                            .position
                            .x
                    });

            let alignment_offset = self.alignment_offset_for_segment(
                bounds.size.width,
                segment_start_x,
                segment_end_x,
            );
            Some(point(position.x - alignment_offset, position.y))
        })
        .unwrap_or(position);

        let line_rendered_index;
        let out_of_bounds;
        match self.layout.index_for_position(adjusted_position) {
            Ok(ix) => {
                line_rendered_index = ix;
                out_of_bounds = false;
            }
            Err(ix) => {
                line_rendered_index = ix;
                out_of_bounds = true;
            }
        }
        let source_index = self.source_index_for_rendered_index(line_rendered_index);
        if out_of_bounds {
            Err(source_index)
        } else {
            Ok(source_index)
        }
    }
}

#[derive(Copy, Clone, Debug, Default)]
struct SourceMapping {
    rendered_index: usize,
    source_index: usize,
}

fn source_range_for_rendered(
    mappings: &[SourceMapping],
    rendered: &Range<usize>,
) -> Option<Range<usize>> {
    if rendered.start >= rendered.end {
        return None;
    }
    let start = source_index_for_rendered(mappings, rendered.start)?;
    let end = source_index_for_rendered(mappings, rendered.end - 1)? + 1;
    Some(start..end)
}

fn source_index_for_rendered(mappings: &[SourceMapping], rendered_index: usize) -> Option<usize> {
    let mut last_mapping = None;
    for mapping in mappings {
        if mapping.rendered_index <= rendered_index {
            last_mapping = Some(mapping);
        } else {
            break;
        }
    }

    last_mapping.map(|mapping| mapping.source_index + (rendered_index - mapping.rendered_index))
}

pub struct RenderedMarkdown {
    element: AnyElement,
    text: RenderedText,
}

#[derive(Clone)]
struct RenderedText {
    lines: Rc<[RenderedLine]>,
    links: Rc<[RenderedLink]>,
    footnote_refs: Rc<[RenderedFootnoteRef]>,
    /// Clip region recorded during prepaint, so hit-testing cannot resolve
    /// text that is scrolled out of the viewport. Shared so that a clone taken
    /// before prepaint observes the bounds recorded afterwards.
    visible_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

struct WrappedLineSegment {
    start: usize,
    end: usize,
    row_top: Pixels,
    layout: Arc<WrappedLineLayout>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct RenderedLink {
    source_range: Range<usize>,
    destination_url: SharedString,
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct RenderedFootnoteRef {
    source_range: Range<usize>,
    label: SharedString,
}

impl RenderedText {
    fn bounds_for_source_range(&self, range: Range<usize>) -> Vec<Bounds<Pixels>> {
        self.bounds_for_sorted_source_ranges([(0, range)])
            .into_iter()
            .map(|(_, bounds)| bounds)
            .collect()
    }

    fn bounds_for_sorted_source_ranges(
        &self,
        ranges: impl IntoIterator<Item = (usize, Range<usize>)>,
    ) -> Vec<(usize, Bounds<Pixels>)> {
        let ranges = ranges.into_iter().collect::<Vec<_>>();
        let mut all_bounds = Vec::new();
        let mut first_possible_range_ix = 0;

        for line in self.lines.iter() {
            let line_source_start = line
                .source_mappings
                .first()
                .expect("collection should not be empty")
                .source_index;
            while ranges
                .get(first_possible_range_ix)
                .is_some_and(|(_, range)| range.end <= line_source_start)
            {
                first_possible_range_ix += 1;
            }

            let Some((_, first_possible_range)) = ranges.get(first_possible_range_ix) else {
                break;
            };
            if first_possible_range.start >= line.source_end {
                continue;
            }

            let wrapped_line_segments = Self::wrapped_line_segments(line);
            if wrapped_line_segments.is_empty() {
                continue;
            }

            let mut range_ix = first_possible_range_ix;
            while let Some((highlight_ix, range)) = ranges.get(range_ix) {
                if range.start >= line.source_end {
                    break;
                }
                Self::push_bounds_for_line_source_range(
                    &mut all_bounds,
                    *highlight_ix,
                    line,
                    &wrapped_line_segments,
                    range.start.max(line_source_start)..range.end.min(line.source_end),
                );
                range_ix += 1;
            }
        }

        all_bounds
    }

    fn wrapped_line_segments(line: &RenderedLine) -> SmallVec<[WrappedLineSegment; 1]> {
        let layout = &line.layout;
        let line_height = layout.line_height();
        let mut row_top = layout.bounds().top();
        let mut wrapped_line_start = 0;
        let mut segments = SmallVec::new();

        for wrapped_line in layout.line_layouts() {
            let wrapped_line_end = wrapped_line_start + wrapped_line.len();
            let wrapped_line_height = wrapped_line.size(line_height).height;
            segments.push(WrappedLineSegment {
                start: wrapped_line_start,
                end: wrapped_line_end,
                row_top,
                layout: wrapped_line,
            });
            row_top += wrapped_line_height;
            wrapped_line_start = wrapped_line_end + 1;
        }

        segments
    }

    fn push_bounds_for_line_source_range(
        all_bounds: &mut Vec<(usize, Bounds<Pixels>)>,
        highlight_ix: usize,
        line: &RenderedLine,
        wrapped_line_segments: &[WrappedLineSegment],
        range: Range<usize>,
    ) {
        if range.start >= range.end {
            return;
        }

        let layout = &line.layout;
        let line_bounds = layout.bounds();
        let line_height = layout.line_height();

        let rendered_start = line.rendered_index_for_source_index(range.start);
        let rendered_end = line.rendered_index_for_source_index(range.end);

        for wrapped_line_segment in wrapped_line_segments {
            if wrapped_line_segment.start >= rendered_end {
                break;
            }
            if wrapped_line_segment.end <= rendered_start {
                continue;
            }

            let wrapped_line = &wrapped_line_segment.layout;
            let unwrapped_layout = &wrapped_line.unwrapped_layout;
            let wrapped_line_start = wrapped_line_segment.start;
            let wrapped_line_end = wrapped_line_segment.end;
            let mut row_top = wrapped_line_segment.row_top;

            let row_ends = wrapped_line
                .wrap_boundaries()
                .iter()
                .map(|wrap_boundary| {
                    let glyph =
                        &unwrapped_layout.runs[wrap_boundary.run_ix].glyphs[wrap_boundary.glyph_ix];
                    (wrapped_line_start + glyph.index, glyph.position.x)
                })
                .chain([(wrapped_line_end, unwrapped_layout.width)]);

            let mut row_start = wrapped_line_start;
            let mut row_start_x = Pixels::ZERO;

            for (row_end, row_end_x) in row_ends {
                let selection_start = rendered_start.max(row_start);
                let selection_end = rendered_end.min(row_end);

                if selection_start < selection_end {
                    let alignment_offset = line.alignment_offset_for_segment(
                        line_bounds.size.width,
                        row_start_x,
                        row_end_x,
                    );
                    let x_for_index = |index| {
                        line_bounds.left()
                            + alignment_offset
                            + unwrapped_layout.x_for_index(index - wrapped_line_start)
                            - row_start_x
                    };
                    all_bounds.push((
                        highlight_ix,
                        Bounds::from_corners(
                            point(x_for_index(selection_start), row_top),
                            point(x_for_index(selection_end), row_top + line_height),
                        ),
                    ));
                }

                row_start = row_end;
                row_start_x = row_end_x;
                row_top += line_height;
            }
        }
    }

    fn utf16_index_for_source_index(&self, source_index: usize) -> usize {
        self.text_for_range(0..source_index).encode_utf16().count()
    }

    fn utf16_range_for_source_range(&self, range: Range<usize>) -> Range<usize> {
        self.utf16_index_for_source_index(range.start)..self.utf16_index_for_source_index(range.end)
    }

    fn source_index_for_utf16_index(&self, utf16_index: usize) -> usize {
        let mut line_start_utf16 = 0;
        let mut last_source_end = 0;

        for (line_index, line) in self.lines.iter().enumerate() {
            let line_text = line.layout.text();
            let line_utf16_len = line_text.encode_utf16().count();
            let line_end_utf16 = line_start_utf16 + line_utf16_len;
            last_source_end = line.source_end;

            if utf16_index <= line_end_utf16 {
                let local_utf16_index = utf16_index.saturating_sub(line_start_utf16);
                let rendered_text = Rope::from(line_text.as_str());
                let rendered_index = rendered_text.offset_utf16_to_offset(
                    rendered_text.clip_offset_utf16(OffsetUtf16(local_utf16_index), Bias::Left),
                );
                return line.source_index_for_rendered_index(rendered_index);
            }

            line_start_utf16 = line_end_utf16;
            if line_index + 1 < self.lines.len() {
                line_start_utf16 += 1;
            }
        }

        last_source_end
    }

    fn source_range_for_utf16_range(&self, range_utf16: Range<usize>) -> Range<usize> {
        self.source_index_for_utf16_index(range_utf16.start)
            ..self.source_index_for_utf16_index(range_utf16.end)
    }

    fn text_for_utf16_range(
        &self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
    ) -> String {
        let mut rendered_text = String::new();
        for (line_index, line) in self.lines.iter().enumerate() {
            if line_index > 0 {
                rendered_text.push('\n');
            }
            rendered_text.push_str(&line.layout.text());
        }

        let rendered_text = Rope::from(rendered_text);
        let start = rendered_text.clip_offset_utf16(OffsetUtf16(range_utf16.start), Bias::Left);
        let end = rendered_text.clip_offset_utf16(OffsetUtf16(range_utf16.end), Bias::Right);

        if (start.0..end.0) != range_utf16 {
            adjusted_range.replace(start.0..end.0);
        }

        rendered_text
            .chunks_in_range(
                rendered_text.offset_utf16_to_offset(start)
                    ..rendered_text.offset_utf16_to_offset(end),
            )
            .collect()
    }

    fn source_index_for_visible_position(&self, position: Point<Pixels>) -> Option<usize> {
        if !self.visible_bounds.get()?.contains(&position) {
            return None;
        }
        self.source_index_for_position(position).ok()
    }

    fn source_index_for_position(&self, position: Point<Pixels>) -> Result<usize, usize> {
        let mut lines = self.lines.iter().peekable();
        let mut fallback_line: Option<&RenderedLine> = None;
        let mut gap_source_index: Option<usize> = None;

        while let Some(line) = lines.next() {
            let line_bounds = line.layout.bounds();

            // Exact match: position is within bounds (handles overlapping bounds like table columns)
            if line_bounds.contains(&position) {
                return line.source_index_for_position(position);
            }

            // Track fallback for Y-coordinate based matching
            if position.y <= line_bounds.bottom() && fallback_line.is_none() {
                fallback_line = Some(line);
            }

            // Handle gap between lines
            if position.y > line_bounds.bottom()
                && let Some(next_line) = lines.peek()
                && position.y < next_line.layout.bounds().top()
                && gap_source_index.is_none()
            {
                // A later table cell may contain the position, so defer the gap fallback.
                gap_source_index = Some(line.source_end);
            }
        }

        if let Some(source_index) = gap_source_index {
            return Err(source_index);
        }

        // Fall back to Y-coordinate matched line
        if let Some(line) = fallback_line {
            return line.source_index_for_position(position);
        }

        Err(self.lines.last().map_or(0, |line| line.source_end))
    }

    fn position_for_source_index(&self, source_index: usize) -> Option<(Point<Pixels>, Pixels)> {
        for line in self.lines.iter() {
            let line_source_start = line
                .source_mappings
                .first()
                .expect("collection should not be empty")
                .source_index;
            if source_index < line_source_start {
                break;
            }
            if source_index > line.source_end {
                continue;
            }
            let line_height = line.layout.line_height();
            let rendered_index_within_line = line.rendered_index_for_source_index(source_index);
            let position = line.layout.position_for_index(rendered_index_within_line)?;
            return Some((position, line_height));
        }
        None
    }

    fn surrounding_word_range(&self, source_index: usize) -> Range<usize> {
        for line in self.lines.iter() {
            if source_index > line.source_end {
                continue;
            }

            let line_rendered_start = line
                .source_mappings
                .first()
                .expect("collection should not be empty")
                .rendered_index;
            let text = line.layout.text();
            let rendered_index_in_line = text.floor_char_boundary(
                line.rendered_index_for_source_index(source_index) - line_rendered_start,
            );

            let scope = line.language.as_ref().map(|l| l.default_scope());
            let classifier = CharClassifier::new(scope);

            let mut prev_chars = text[..rendered_index_in_line].chars().rev().peekable();
            let mut next_chars = text[rendered_index_in_line..].chars().peekable();

            let word_kind = std::cmp::max(
                prev_chars.peek().map(|&c| classifier.kind(c)),
                next_chars.peek().map(|&c| classifier.kind(c)),
            );

            let mut start = rendered_index_in_line;
            for c in prev_chars {
                if Some(classifier.kind(c)) == word_kind {
                    start -= c.len_utf8();
                } else {
                    break;
                }
            }

            let mut end = rendered_index_in_line;
            for c in next_chars {
                if Some(classifier.kind(c)) == word_kind {
                    end += c.len_utf8();
                } else {
                    break;
                }
            }

            return line.source_index_for_rendered_index(line_rendered_start + start)
                ..line.source_index_for_exclusive_rendered_end(line_rendered_start + end);
        }

        source_index..source_index
    }

    fn surrounding_line_range(&self, source_index: usize) -> Range<usize> {
        for line in self.lines.iter() {
            if source_index > line.source_end {
                continue;
            }

            // A `RenderedLine` is a whole block, so its text can span several
            // lines, as in a code block or a paragraph with hard breaks. The
            // clicked line is therefore bounded by the nearest newline on each
            // side of the rendered index.
            //
            // A source index can map into the middle of a rendered character,
            // because rendered text can differ from its source, hence the
            // `floor_char_boundary`.
            let text = line.layout.text();
            let rendered_index =
                text.floor_char_boundary(line.rendered_index_for_source_index(source_index));
            let start = text[..rendered_index]
                .rfind('\n')
                .map_or(0, |newline| newline + 1);
            let end = text[rendered_index..]
                .find('\n')
                .map_or(text.len(), |newline| rendered_index + newline);

            return line.source_index_for_rendered_index(start)
                ..line.source_index_for_exclusive_rendered_end(end);
        }

        source_index..source_index
    }

    fn text_for_range(&self, range: Range<usize>) -> String {
        let mut accumulator = String::new();

        for line in self.lines.iter() {
            if range.start > line.source_end {
                continue;
            }
            let line_source_start = line
                .source_mappings
                .first()
                .expect("collection should not be empty")
                .source_index;
            if range.end < line_source_start {
                break;
            }

            let text = line.layout.text();

            let start = if range.start < line_source_start {
                0
            } else {
                line.rendered_index_for_source_index(range.start)
            };
            let end = if range.end > line.source_end {
                line.rendered_index_for_source_index(line.source_end)
            } else {
                line.rendered_index_for_source_index(range.end)
            };
            // A source index can map into the middle of a rendered character: rendered text
            // can differ from its source, and a selection can outlive the source it was made in.
            let end = text.floor_char_boundary(end);
            let start = text.floor_char_boundary(start).min(end);

            accumulator.push_str(&text[start..end]);
            accumulator.push('\n');
        }
        // Remove trailing newline
        accumulator.pop();
        accumulator
    }

    fn link_for_source_index(&self, source_index: usize) -> Option<&RenderedLink> {
        self.links
            .iter()
            .find(|link| link.source_range.contains(&source_index))
    }

    fn footnote_ref_for_source_index(&self, source_index: usize) -> Option<&RenderedFootnoteRef> {
        self.footnote_refs
            .iter()
            .find(|fref| fref.source_range.contains(&source_index))
    }
}

struct MarkdownInputHandler {
    markdown: Entity<Markdown>,
    rendered_text: RenderedText,
}

impl MarkdownInputHandler {
    fn new(markdown: Entity<Markdown>, rendered_text: RenderedText) -> Self {
        Self {
            markdown,
            rendered_text,
        }
    }

    /// The source range a platform replacement range refers to.
    ///
    /// While a composition is in flight the platform reports the range relative
    /// to the marked text it was last given, in UTF-16 units; outside one the
    /// range is absolute in the rendered text.
    fn replacement_range(
        &self,
        range_utf16: Option<Range<usize>>,
        cx: &App,
    ) -> Option<Range<usize>> {
        let markdown = self.markdown.read(cx);
        match (markdown.editing_marked_text.as_ref(), range_utf16) {
            (Some(marked), Some(relative)) => {
                let start = byte_offset_for_utf16_offset(&marked.text, relative.start);
                let end = byte_offset_for_utf16_offset(&marked.text, relative.end);
                Some(marked.range.start + start..marked.range.start + end)
            }
            (Some(marked), None) => Some(marked.range.clone()),
            (None, Some(range_utf16)) => {
                Some(self.rendered_text.source_range_for_utf16_range(range_utf16))
            }
            (None, None) => Some(markdown.selection.start..markdown.selection.end),
        }
    }

    /// Forwards a replacement to the edit callback. The document itself is
    /// owned elsewhere, so the rendered Markdown never mutates its own source.
    fn replace_text(
        &mut self,
        range: Range<usize>,
        text: &str,
        caret: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(callback) = self.markdown.read(cx).editing_callback.clone() else {
            return;
        };
        callback(
            MarkdownEdit {
                range,
                text: text.into(),
                caret,
            },
            window,
            cx,
        );
    }

    fn clear_marked_text(&mut self, cx: &mut App) {
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_editing_marked_text(None, cx)
        });
    }
}

/// Converts a UTF-16 offset inside `text` into a byte offset, snapping into the
/// character that contains it.
fn byte_offset_for_utf16_offset(text: &str, utf16_offset: usize) -> usize {
    let mut utf16_offset_seen = 0;
    for (index, character) in text.char_indices() {
        if utf16_offset_seen >= utf16_offset {
            return index;
        }
        let next = utf16_offset_seen + character.len_utf16();
        if next > utf16_offset {
            return index;
        }
        utf16_offset_seen = next;
    }
    text.len()
}

impl InputHandler for MarkdownInputHandler {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<UTF16Selection> {
        self.markdown.update(cx, |markdown, _cx| {
            let range = markdown.selection.start..markdown.selection.end;
            Some(UTF16Selection {
                range: self.rendered_text.utf16_range_for_source_range(range),
                reversed: markdown.selection.reversed,
            })
        })
    }

    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        let marked = self.markdown.read(cx).editing_marked_text.clone()?;
        let start = self
            .rendered_text
            .utf16_index_for_source_index(marked.range.start);
        Some(start..start + marked.text.encode_utf16().count())
    }

    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<String> {
        if range_utf16.start > range_utf16.end {
            return None;
        }

        Some(
            self.rendered_text
                .text_for_utf16_range(range_utf16, adjusted_range),
        )
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(range) = self.replacement_range(range_utf16, cx) else {
            return;
        };
        // A commit ends the composition it replaces, so the caret lands at the end
        // of the inserted text.
        self.replace_text(range, text, text.len(), window, cx);
        self.clear_marked_text(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        marked_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(range) = self.replacement_range(range_utf16, cx) else {
            return;
        };
        let caret = marked_range_utf16
            .map_or(text.len(), |marked_range_utf16| {
                byte_offset_for_utf16_offset(text, marked_range_utf16.end)
            })
            .min(text.len());
        self.replace_text(range.clone(), text, caret, window, cx);

        // The composition is in the document as soon as the callback returns, so
        // the marked range names the text just written. An empty replacement ends
        // the composition instead of starting an empty one.
        let marked = (!text.is_empty()).then(|| MarkedText {
            range: range.start..range.start + text.len(),
            text: text.into(),
        });
        self.markdown.update(cx, |markdown, cx| {
            markdown.set_editing_marked_text(marked, cx)
        });
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut App) {
        self.clear_marked_text(cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let source_range = self.rendered_text.source_range_for_utf16_range(range_utf16);
        self.rendered_text
            .bounds_for_source_range(source_range.clone())
            .into_iter()
            .next()
            .or_else(|| {
                self.rendered_text
                    .position_for_source_index(source_range.start)
                    .map(|(position, line_height)| Bounds {
                        origin: position,
                        size: size(px(0.), line_height),
                    })
            })
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<usize> {
        let source_index = self
            .rendered_text
            .source_index_for_visible_position(point)?;
        Some(
            self.rendered_text
                .utf16_index_for_source_index(source_index),
        )
    }

    fn accepts_text_input(&mut self, _: &mut Window, cx: &mut App) -> bool {
        self.markdown.read(cx).editing_caret.is_some()
    }
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;

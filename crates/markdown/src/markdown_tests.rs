use super::*;
use gpui::{
    AnyView, Modifiers, RenderImage, ScrollDelta, ScrollWheelEvent, TestAppContext, TouchPhase,
    UpdateGlobal, VisualTestContext, size,
};
use language::{Language, LanguageConfig, LanguageMatcher};
use std::cell::RefCell;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct MarkdownTestView {
    markdown: Entity<Markdown>,
    style: MarkdownStyle,
    rendered_text: Rc<RefCell<Option<RenderedText>>>,
}

impl Render for MarkdownTestView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rendered_text = self.rendered_text.clone();
        MarkdownElement::new(self.markdown.clone(), self.style.clone())
            .on_render(move |text| *rendered_text.borrow_mut() = Some(text))
            .code_block_renderer(CodeBlockRenderer::Default {
                copy_button_visibility: CopyButtonVisibility::Hidden,
                wrap_button_visibility: WrapButtonVisibility::Hidden,
                border: false,
            })
    }
}

struct TestWindow;

impl Render for TestWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn ensure_theme_initialized(cx: &mut TestAppContext) {
    cx.update(|cx| {
        if !cx.has_global::<settings::SettingsStore>() {
            settings::init(cx);
        }
        if !i18n::is_initialized(cx) {
            i18n::init(cx);
        }
        if !cx.has_global::<theme::GlobalTheme>() {
            theme_settings::init(theme::LoadThemes::JustBase, cx);
        }
    });
}

#[gpui::test]
fn test_non_rendered_source_ranges(cx: &mut TestAppContext) {
    let source = "[@octocat](https://github.com/octocat) https://github.com/octocat";
    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    cx.run_until_parked();

    assert_eq!(
        markdown.read_with(cx, |markdown, _| markdown.non_rendered_source_ranges()),
        vec![0..1, 9..38]
    );
}

#[gpui::test]
fn test_non_rendered_source_ranges_for_reference_definitions(cx: &mut TestAppContext) {
    let source = "[@octocat][octocat]\n\n[octocat]: https://github.com/octocat";
    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    cx.run_until_parked();

    assert_eq!(
        markdown.read_with(cx, |markdown, _| markdown.non_rendered_source_ranges()),
        vec![0..1, 9..19, 21..58]
    );
}

#[gpui::test]
fn test_non_rendered_source_ranges_for_images(cx: &mut TestAppContext) {
    let source = "![alt](https://example.com/img.png \"title\")";
    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    cx.run_until_parked();

    assert_eq!(
        markdown.read_with(cx, |markdown, _| markdown.non_rendered_source_ranges()),
        vec![0..source.len()]
    );
}

#[gpui::test]
fn test_mappings(cx: &mut TestAppContext) {
    // Formatting.
    assert_mappings(
        &render_markdown("He*l*lo", cx),
        vec![vec![(0, 0), (1, 1), (2, 3), (3, 5), (4, 6), (5, 7)]],
    );

    // Multiple lines.
    assert_mappings(
        &render_markdown("Hello\n\nWorld", cx),
        vec![
            vec![(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5)],
            vec![(0, 7), (1, 8), (2, 9), (3, 10), (4, 11), (5, 12)],
        ],
    );

    // Multi-byte characters.
    assert_mappings(
        &render_markdown("αβγ\n\nδεζ", cx),
        vec![
            vec![(0, 0), (2, 2), (4, 4), (6, 6)],
            vec![(0, 8), (2, 10), (4, 12), (6, 14)],
        ],
    );

    // Smart quotes.
    assert_mappings(&render_markdown("\"", cx), vec![vec![(0, 0), (3, 1)]]);
    assert_mappings(
        &render_markdown("\"hey\"", cx),
        vec![vec![(0, 0), (3, 1), (4, 2), (5, 3), (6, 4), (9, 5)]],
    );

    // Dashes are longer than the run of hyphens they are substituted for.
    assert_mappings(
        &render_markdown("--------я", cx),
        vec![vec![(0, 0), (3, 2), (6, 4), (9, 6), (12, 8), (14, 10)]],
    );

    // HTML Comments are ignored
    assert_mappings(
        &render_markdown(
            "<!--\nrdoc-file=string.c\n- str.intern   -> symbol\n- str.to_sym   -> symbol\n-->\nReturns",
            cx,
        ),
        vec![vec![
            (0, 78),
            (1, 79),
            (2, 80),
            (3, 81),
            (4, 82),
            (5, 83),
            (6, 84),
        ]],
    );
}

#[gpui::test]
fn test_lookup_rejects_clipped_text(cx: &mut TestAppContext) {
    struct ClippedMarkdownView(Entity<MarkdownTestView>);

    impl Render for ClippedMarkdownView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut container = div()
                .id("clipped-markdown")
                .w(px(300.))
                .h(px(80.))
                .overflow_y_scroll();
            container.style().restrict_scroll_to_axis = Some(true);
            container.child(self.0.clone())
        }
    }

    ensure_theme_initialized(cx);
    let source = indoc::indoc! {r#"
        ```txt
        one_extremely_long_code_line_that_overflows_the_viewport_and_keeps_going_and_going
        ```

        first paragraph

        second paragraph

        last paragraph
    "#};
    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    cx.run_until_parked();
    let rendered_text = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let rendered_text = rendered_text.clone();
        let markdown = markdown.clone();
        move |_, cx| {
            ClippedMarkdownView(cx.new(|_| MarkdownTestView {
                markdown,
                style: MarkdownStyle {
                    code_block_overflow_x_scroll: true,
                    ..MarkdownStyle::default()
                },
                rendered_text,
            }))
        }
    });
    cx.simulate_resize(size(px(1000.), px(200.)));
    cx.run_until_parked();
    let rendered = rendered_text.borrow().clone().expect("rendered");
    assert!(
        rendered.visible_bounds.get().is_some(),
        "prepaint must record the clip region for hit-testing"
    );
    let first_line = &rendered.lines[0];
    let clipped_character_index = 60;
    let horizontal_clipped_position = first_line
        .layout
        .position_for_index(clipped_character_index)
        .expect("clipped character position")
        + point(px(0.1), first_line.layout.line_height() / 2.);
    assert!(
        horizontal_clipped_position.x > px(300.),
        "test point must lie outside viewport: {horizontal_clipped_position:?}"
    );
    assert!(
        horizontal_clipped_position.x < px(1000.),
        "test point must remain inside the window"
    );
    let visible_character_index = 2;
    let visible_position = first_line
        .layout
        .position_for_index(visible_character_index)
        .expect("visible character position")
        + point(px(0.1), first_line.layout.line_height() / 2.);
    let last_line = rendered.lines.last().expect("last paragraph");
    let vertical_clipped_position = last_line
        .layout
        .position_for_index(visible_character_index)
        .expect("paragraph position")
        + point(px(0.1), last_line.layout.line_height() / 2.);
    assert!(vertical_clipped_position.y > px(80.));
    assert!(vertical_clipped_position.y < px(200.));

    let mut handler = MarkdownInputHandler::new(markdown, rendered);
    assert_eq!(
        cx.update(|window, cx| handler.character_index_for_point(
            horizontal_clipped_position,
            window,
            cx
        )),
        None,
        "point outside visible viewport must not expose clipped text: {horizontal_clipped_position:?}"
    );
    assert_eq!(
        cx.update(|window, cx| handler.character_index_for_point(
            vertical_clipped_position,
            window,
            cx
        )),
        None,
    );
    assert_eq!(
        cx.update(|window, cx| handler.character_index_for_point(visible_position, window, cx)),
        Some(visible_character_index),
    );
}

#[gpui::test]
fn test_copy_code_block_uses_parsed_text(cx: &mut TestAppContext) {
    for (source, expected) in [
        (
            "> ```bash\n> echo \"Zed is awesome!\"\n> ```",
            "echo \"Zed is awesome!\"\n",
        ),
        (
            "> Level 1\n> > Level 2\n> > ```bash\n> > echo \"Zed is awesome!\"\n> > ```",
            "echo \"Zed is awesome!\"\n",
        ),
        (
            "> [!NOTE]\n> This is a note containing code:\n> ```bash\n> echo \"Zed is awesome!\"\n> ```",
            "echo \"Zed is awesome!\"\n",
        ),
        (
            "> * Indentation plus quote:\n>   ```bash\n>   echo \"Zed is awesome!\"\n>   ```",
            "echo \"Zed is awesome!\"\n",
        ),
        (
            "* Here is a list item:\n  ```bash\n  echo \"Zed is awesome!\"\n  ```",
            "echo \"Zed is awesome!\"\n",
        ),
        ("> ~~~text\n> > comparison\n> ~~~", "> comparison\n"),
        (
            "> ```bash\n> echo \"Zed is awesome!\"\n",
            "echo \"Zed is awesome!\"\n",
        ),
        ("> ```text\n>\n> value\n>\n> ```", "\nvalue\n\n"),
    ] {
        assert_code_block_copy(source, expected, cx);
    }
}

fn assert_code_block_copy(source: &str, expected: &str, cx: &mut TestAppContext) {
    struct CodeBlockCopyTestView {
        markdown: Entity<Markdown>,
    }

    impl Render for CodeBlockCopyTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(
                MarkdownElement::new(self.markdown.clone(), MarkdownStyle::default())
                    .code_block_renderer(CodeBlockRenderer::Default {
                        copy_button_visibility: CopyButtonVisibility::AlwaysVisible,
                        wrap_button_visibility: WrapButtonVisibility::Hidden,
                        border: false,
                    }),
            )
        }
    }

    ensure_theme_initialized(cx);

    let source = source.to_string();
    let (_, cx) = cx.add_window_view(|_, cx| CodeBlockCopyTestView {
        markdown: cx.new(|cx| Markdown::new(source.into(), None, None, cx)),
    });
    cx.run_until_parked();

    let copy_button_bounds = cx
        .debug_bounds("ICON-Copy")
        .expect("copy code button should be rendered");
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
        "<copy button did not write to the clipboard>".to_string(),
    ));
    cx.simulate_click(copy_button_bounds.center(), gpui::Modifiers::default());

    assert_eq!(
        cx.read_from_clipboard().and_then(|item| item.text()),
        Some(expected.to_string())
    );

    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
}

#[gpui::test]
fn test_text_for_utf16_range_uses_rendered_text(cx: &mut TestAppContext) {
    let rendered = render_markdown("**世界** 😄", cx);
    let mut adjusted_range = None;
    assert_eq!(
        rendered.text_for_utf16_range(3..4, &mut adjusted_range),
        "😄"
    );
    assert_eq!(adjusted_range, Some(3..5));
}

fn render_markdown(markdown: &str, cx: &mut TestAppContext) -> RenderedText {
    render_markdown_with_language_registry(markdown, None, cx)
}

fn render_markdown_with_editing_caret(
    markdown: &str,
    caret: Option<usize>,
    cx: &mut TestAppContext,
) -> RenderedText {
    render_markdown_with_editing_caret_and_options(markdown, caret, MarkdownOptions::default(), cx)
}

fn render_markdown_with_editing_caret_and_options(
    markdown: &str,
    caret: Option<usize>,
    options: MarkdownOptions,
    cx: &mut TestAppContext,
) -> RenderedText {
    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown_entity = cx
        .new(|cx| Markdown::new_with_options(markdown.to_string().into(), None, None, options, cx));
    markdown_entity.update(cx, |markdown, cx| markdown.set_editing_caret(caret, cx));
    cx.run_until_parked();
    let (rendered, _) = cx.draw(
        Default::default(),
        size(px(600.0), px(600.0)),
        |_window, _cx| {
            MarkdownElement::new(markdown_entity, MarkdownStyle::default()).code_block_renderer(
                CodeBlockRenderer::Default {
                    copy_button_visibility: CopyButtonVisibility::Hidden,
                    wrap_button_visibility: WrapButtonVisibility::Hidden,
                    border: false,
                },
            )
        },
    );
    rendered.text
}

fn line_source_ranges(rendered: &RenderedText) -> Vec<(usize, usize)> {
    rendered
        .lines
        .iter()
        .map(|line| {
            (
                line.source_mappings
                    .first()
                    .map_or(0, |mapping| mapping.source_index),
                line.source_end,
            )
        })
        .collect()
}

#[gpui::test]
fn test_code_block_highlights_with_partial_tabs(cx: &mut TestAppContext) {
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    language_registry.add(Arc::new(Language::new(
        LanguageConfig {
            name: "Rust".into(),
            ..LanguageConfig::default()
        },
        None,
    )));

    for (source, expected) in [
        (" ```rust\n\tfn main() {}\n ```\n", "   fn main() {}"),
        ("  ```rust\n\tfn café() {}\n  ```\n", "  fn café() {}"),
        ("   ```rust\r\n\tfn 界() {}\r\n   ```\r\n", " fn 界() {}"),
        ("- ```rust\n\tfn main() {}\n  ```\n", "  fn main() {}"),
        (" ```rust\n\tfn main() {}", "   fn main() {}"),
    ] {
        let rendered =
            render_markdown_with_language_registry(source, Some(language_registry.clone()), cx);
        assert_eq!(
            rendered.text_for_range(0..source.len()),
            expected,
            "source: {source:?}"
        );
    }
}

#[gpui::test]
fn test_active_search_highlight_uses_match_index(cx: &mut TestAppContext) {
    let markdown = cx.new(|cx| Markdown::new("zero one two".into(), None, None, cx));

    markdown.update(cx, |markdown, cx| {
        markdown.set_search_highlights(vec![0..4, 5..8, 9..12], Some(0), cx);
        assert_eq!(markdown.search_highlights(), &[0..4, 5..8, 9..12]);
        assert_eq!(markdown.active_search_highlight(), Some(0));

        markdown.set_active_search_highlight(Some(1), cx);
        assert_eq!(markdown.active_search_highlight(), Some(1));

        markdown.set_active_search_highlight(Some(2), cx);
        assert_eq!(markdown.active_search_highlight(), Some(2));

        markdown.set_active_search_highlight(Some(3), cx);
        assert_eq!(markdown.active_search_highlight(), None);
    });
}
fn render_markdown_with_code_span_link(
    markdown: &str,
    callback: impl Fn(&str, &App) -> Option<SharedString> + 'static,
    cx: &mut TestAppContext,
) -> RenderedText {
    render_markdown_with_code_span_link_style(markdown, MarkdownStyle::default(), callback, cx)
}

fn render_markdown_with_code_span_link_style(
    markdown: &str,
    style: MarkdownStyle,
    callback: impl Fn(&str, &App) -> Option<SharedString> + 'static,
    cx: &mut TestAppContext,
) -> RenderedText {
    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| Markdown::new(markdown.to_string().into(), None, None, cx));
    cx.run_until_parked();
    let (rendered, _) = cx.draw(
        Default::default(),
        size(px(600.0), px(600.0)),
        |_window, _cx| {
            MarkdownElement::new(markdown, style)
                .on_code_span_link(callback)
                .code_block_renderer(CodeBlockRenderer::Default {
                    copy_button_visibility: CopyButtonVisibility::Hidden,
                    wrap_button_visibility: WrapButtonVisibility::Hidden,
                    border: false,
                })
        },
    );
    rendered.text
}

fn render_markdown_with_language_registry(
    markdown: &str,
    language_registry: Option<Arc<LanguageRegistry>>,
    cx: &mut TestAppContext,
) -> RenderedText {
    render_markdown_with_options(markdown, language_registry, MarkdownOptions::default(), cx)
}

#[gpui::test]
fn test_code_block_language_prefers_full_info_string(cx: &mut TestAppContext) {
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    for name in ["Go", "Go Mod"] {
        language_registry.add(Arc::new(Language::new(
            LanguageConfig {
                name: name.into(),
                ..LanguageConfig::default()
            },
            None,
        )));
    }

    let source = "```Go Mod\nmodule example\n```\n\n```Go extra\npackage main\n```";
    let markdown = cx.new(|cx| Markdown::new(source.into(), Some(language_registry), None, cx));
    cx.run_until_parked();

    markdown.read_with(cx, |markdown, _| {
        let languages_by_name = &markdown.parsed_markdown().languages_by_name;
        let resolved_name = |info: &str| {
            languages_by_name
                .get(&SharedString::from(info))
                .map(|language| language.name())
        };
        assert_eq!(resolved_name("Go Mod"), Some("Go Mod".into()));
        assert_eq!(resolved_name("Go extra"), Some("Go".into()));
    });
}

#[gpui::test]
fn test_fallback_language_highlights_untagged_code_blocks(cx: &mut TestAppContext) {
    let language = language::rust_lang();
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    language_registry.add(language.clone());

    let source = indoc::indoc! {"
        ```
        fn main() {}
        ```
    "};
    let markdown = cx.new(|cx| {
        Markdown::new(
            source.into(),
            Some(language_registry),
            Some(language.name()),
            cx,
        )
    });
    cx.run_until_parked();

    markdown.read_with(cx, |markdown, _| {
        let fallback = markdown
            .parsed_markdown()
            .fallback_code_block_language
            .as_ref()
            .expect("the fallback language must be resolved for untagged code blocks");
        assert_eq!(fallback.name(), language.name());
        assert_eq!(
            markdown
                .first_code_block_language()
                .map(|language| language.name()),
            Some(language.name()),
            "untagged code blocks must resolve to the fallback language"
        );
    });
}

#[gpui::test]
fn test_no_fallback_language_without_untagged_code_blocks(cx: &mut TestAppContext) {
    let language = language::rust_lang();
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    language_registry.add(language.clone());

    let source = indoc::indoc! {"
        ```rust
        fn main() {}
        ```
    "};
    let markdown = cx.new(|cx| {
        Markdown::new(
            source.into(),
            Some(language_registry),
            Some(language.name()),
            cx,
        )
    });
    cx.run_until_parked();

    markdown.read_with(cx, |markdown, _| {
        assert_eq!(
            markdown
                .parsed_markdown()
                .fallback_code_block_language
                .as_ref()
                .map(|language| language.name()),
            None,
            "The fallback language must not be loaded when no code block needs it"
        );
    });
}

#[gpui::test]
fn test_code_block_tagged_with_a_file_path_resolves_the_file_language(cx: &mut TestAppContext) {
    let language = language::markdown_lang();
    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    language_registry.add(language.clone());

    let source = indoc::indoc! {"
        ```zzz/README.md
        # Title
        ```
    "};
    let markdown = cx.new(|cx| Markdown::new(source.into(), Some(language_registry), None, cx));
    cx.run_until_parked();

    markdown.read_with(cx, |markdown, _| {
        assert_eq!(
            markdown
                .first_code_block_language()
                .map(|language| language.name()),
            Some(language.name()),
            "A code block tagged with a file path must resolve that file's language"
        );
    });
}

#[gpui::test]
fn test_frontmatter_renders_without_delimiters(cx: &mut TestAppContext) {
    let rendered = render_markdown_with_options(
        "---\ntitle: Post\n---\nBody",
        None,
        MarkdownOptions {
            render_metadata_blocks: true,
            ..Default::default()
        },
        cx,
    );
    assert_eq!(rendered.text_for_range(0..24), "title\nPost\nBody");
}

#[gpui::test]
fn test_frontmatter_falls_back_to_code_block_for_nested_yaml(cx: &mut TestAppContext) {
    let rendered = render_markdown_with_options(
        "---\ntags:\n  - zzz\n---\nBody",
        None,
        MarkdownOptions {
            render_metadata_blocks: true,
            ..Default::default()
        },
        cx,
    );
    assert_eq!(rendered.text_for_range(0..26), "tags:\n  - zzz\nBody");
}

#[gpui::test]
fn test_rendered_clipboard_item_for_document(cx: &mut TestAppContext) {
    struct TestWindow;

    impl Render for TestWindow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| {
        Markdown::new(
            "**bold**\n\n[link](https://example.com)".into(),
            None,
            None,
            cx,
        )
    });
    cx.run_until_parked();

    let item = markdown.read_with(cx, |markdown, cx| {
        markdown.rendered_clipboard_item_for_document(cx)
    });

    assert_eq!(item.text().as_deref(), Some("bold\nlink"));
    assert_eq!(
        item.html().map(String::as_str),
        Some("<p><strong>bold</strong></p><p><a href=\"https://example.com\">link</a></p>")
    );
}

#[gpui::test]
fn test_rendered_clipboard_item_for_document_uses_image_src_resolver(cx: &mut TestAppContext) {
    struct TestWindow;

    impl Render for TestWindow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| Markdown::new("![Alt](./image.png)".into(), None, None, cx));
    markdown.update(cx, |markdown, _cx| {
        markdown.set_clipboard_image_src_resolver(|src, _cx| {
            (src == "./image.png").then(|| "data:image/png;base64,abc123".to_string())
        });
    });
    cx.run_until_parked();

    let item = markdown.read_with(cx, |markdown, cx| {
        markdown.rendered_clipboard_item_for_document(cx)
    });

    assert_eq!(item.text().as_deref(), Some("Alt"));
    assert_eq!(
        item.html().map(String::as_str),
        Some("<p><img src=\"data:image/png;base64,abc123\" alt=\"Alt\"></p>")
    );
}

#[gpui::test]
fn test_select_all_action_selects_entire_document(cx: &mut TestAppContext) {
    struct TestWindow {
        markdown: Entity<Markdown>,
    }

    impl Render for TestWindow {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            MarkdownElement::new(
                self.markdown.clone(),
                MarkdownStyle::themed(MarkdownFont::Editor, window, cx),
            )
        }
    }

    ensure_theme_initialized(cx);

    let source = "**bold**\n\n[link](https://example.com)";
    let (view, cx) = cx.add_window_view(|_, cx| TestWindow {
        markdown: cx.new(|cx| Markdown::new(source.into(), None, None, cx)),
    });
    let markdown = view.read_with(cx, |view, _| view.markdown.clone());

    cx.focus(&markdown);
    cx.dispatch_action(SelectAll);
    cx.run_until_parked();

    assert_eq!(
        markdown.read_with(cx, |markdown, _| (
            markdown.selection.start,
            markdown.selection.end
        )),
        (0, source.len())
    );
}

fn render_markdown_with_options(
    markdown: &str,
    language_registry: Option<Arc<LanguageRegistry>>,
    options: MarkdownOptions,
    cx: &mut TestAppContext,
) -> RenderedText {
    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| {
        Markdown::new_with_options(
            markdown.to_string().into(),
            language_registry,
            None,
            options,
            cx,
        )
    });
    cx.run_until_parked();
    let (rendered, _) = cx.draw(
        Default::default(),
        size(px(600.0), px(600.0)),
        |_window, _cx| {
            MarkdownElement::new(markdown, MarkdownStyle::default()).code_block_renderer(
                CodeBlockRenderer::Default {
                    copy_button_visibility: CopyButtonVisibility::Hidden,
                    wrap_button_visibility: WrapButtonVisibility::Hidden,
                    border: false,
                },
            )
        },
    );
    rendered.text
}

fn render_markdown_with_image_resolver(
    markdown: &str,
    options: MarkdownOptions,
    resolver: impl Fn(&str, &App) -> Option<ImageSource> + 'static,
    cx: &mut TestAppContext,
) -> RenderedText {
    ensure_theme_initialized(cx);

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx
        .new(|cx| Markdown::new_with_options(markdown.to_string().into(), None, None, options, cx));
    cx.run_until_parked();
    let (rendered, _) = cx.draw(
        Default::default(),
        size(px(600.0), px(600.0)),
        |_window, _cx| {
            MarkdownElement::new(markdown, MarkdownStyle::default())
                .image_resolver(resolver)
                .code_block_renderer(CodeBlockRenderer::Default {
                    copy_button_visibility: CopyButtonVisibility::Hidden,
                    wrap_button_visibility: WrapButtonVisibility::Hidden,
                    border: false,
                })
        },
    );
    rendered.text
}

fn test_image(cx: &mut TestAppContext) -> Arc<RenderImage> {
    cx.update(|cx| {
        cx.svg_renderer()
            .render_single_frame(
                br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"></svg>"#,
                1.0,
            )
            .expect("test svg should render")
    })
}

#[gpui::test]
fn test_soft_break_keeps_space_in_paragraph_with_image(cx: &mut TestAppContext) {
    let image = test_image(cx);
    let rendered = render_markdown_with_image_resolver(
        "Here is an image ![alt](https://example.com/a.png) and more text\nthat continues",
        MarkdownOptions::default(),
        move |_, _| Some(ImageSource::Render(image.clone())),
        cx,
    );
    let text: String = rendered
        .lines
        .iter()
        .map(|line| line.layout.wrapped_text())
        .collect();
    assert!(
        text.contains("more text that continues"),
        "soft break in an image paragraph should still separate words with a space; got: {text:?}"
    );
    assert!(
        !text.contains("textthat"),
        "soft break between words must not be dropped; got: {text:?}"
    );
}

#[gpui::test]
fn test_soft_break_after_image_does_not_insert_leading_space(cx: &mut TestAppContext) {
    let image = test_image(cx);
    let rendered = render_markdown_with_image_resolver(
        "![alt](https://example.com/a.png)\ncaption",
        MarkdownOptions::default(),
        move |_, _| Some(ImageSource::Render(image.clone())),
        cx,
    );
    let text: String = rendered
        .lines
        .iter()
        .map(|line| line.layout.wrapped_text())
        .collect();
    assert_eq!(
        text, "caption",
        "a soft break after an image should not insert leading whitespace before caption text; got: {text:?}"
    );
}

#[gpui::test]
fn test_break_between_images_does_not_inject_leading_space(cx: &mut TestAppContext) {
    let image = test_image(cx);
    let rendered = render_markdown_with_image_resolver(
        "![Image 3](https://example.com/3.png)\n<br>\n![Image 4](https://example.com/4.png)",
        MarkdownOptions {
            parse_html: true,
            ..Default::default()
        },
        move |_, _| Some(ImageSource::Render(image.clone())),
        cx,
    );
    let stray_whitespace_line = rendered.lines.iter().find_map(|line| {
        let text = line.layout.wrapped_text();
        (!text.is_empty() && text.trim().is_empty()).then_some(text)
    });
    assert!(
        stray_whitespace_line.is_none(),
        "soft break after a <br> between images must not render a stray space \
         before the wrapped image; got whitespace-only line: {stray_whitespace_line:?}"
    );
}

#[gpui::test]
fn test_break_in_tight_list_item_after_image_item_is_newline(cx: &mut TestAppContext) {
    let image = test_image(cx);
    let rendered = render_markdown_with_image_resolver(
        "- ![alt](https://example.com/a.png)\n- first<br>second",
        MarkdownOptions {
            parse_html: true,
            ..Default::default()
        },
        move |_, _| Some(ImageSource::Render(image.clone())),
        cx,
    );
    let text: String = rendered
        .lines
        .iter()
        .map(|line| line.layout.wrapped_text())
        .collect();
    assert!(
        text.contains("first\nsecond"),
        "break in a text-only tight list item should render as a newline; got: {text:?}"
    );
}

#[gpui::test]
fn test_hard_style_soft_break_after_image_moves_caption_to_next_row(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    let image = test_image(cx);
    let markdown_source = "![alt](https://example.com/a.png)\ncaption";
    let caption_range = markdown_source.len() - "caption".len()..markdown_source.len();

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| {
        Markdown::new_with_options(
            markdown_source.to_string().into(),
            None,
            None,
            MarkdownOptions::default(),
            cx,
        )
    });
    cx.run_until_parked();

    let mut caption_top = |soft_break_as_hard_break: bool| {
        let mut style = MarkdownStyle::default();
        style.soft_break_as_hard_break = soft_break_as_hard_break;
        let image = image.clone();
        let (rendered, _) = cx.draw(
            Default::default(),
            size(px(600.0), px(600.0)),
            |_window, _cx| {
                MarkdownElement::new(markdown.clone(), style)
                    .image_resolver(move |_, _| Some(ImageSource::Render(image.clone())))
                    .code_block_renderer(CodeBlockRenderer::Default {
                        copy_button_visibility: CopyButtonVisibility::Hidden,
                        wrap_button_visibility: WrapButtonVisibility::Hidden,
                        border: false,
                    })
            },
        );
        rendered
            .text
            .bounds_for_source_range(caption_range.clone())
            .into_iter()
            .next()
            .expect("caption should have text bounds")
            .top()
    };

    let caption_top_with_break = caption_top(true);
    let caption_top_without_break = caption_top(false);

    assert!(
        caption_top_with_break > caption_top_without_break,
        "caption should render below the image for hard-style soft breaks; \
         top with break: {caption_top_with_break:?}, top without break: {caption_top_without_break:?}"
    );
}

#[gpui::test]
fn test_wrapped_code_block_has_no_scroll_handle(cx: &mut TestAppContext) {
    let markdown =
        cx.new(|cx| Markdown::new("```rust\nlet value = 1;\n```".into(), None, None, cx));

    markdown.update(cx, |markdown, _| {
        assert!(markdown.code_block_scroll_handle(0).is_some());

        markdown.toggle_code_block_wrap(0);
        assert!(markdown.code_block_scroll_handle(0).is_none());

        markdown.toggle_code_block_wrap(0);
        assert!(markdown.code_block_scroll_handle(0).is_some());
    });
}

#[gpui::test]
fn test_surrounding_word_range(cx: &mut TestAppContext) {
    let rendered = render_markdown("Hello world tesεζ", cx);

    // Test word selection for "Hello"
    let word_range = rendered.surrounding_word_range(2); // Simulate click on 'l' in "Hello"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "Hello");

    // Test word selection for "world"
    let word_range = rendered.surrounding_word_range(7); // Simulate click on 'o' in "world"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "world");

    // Test word selection for "tesεζ"
    let word_range = rendered.surrounding_word_range(14); // Simulate click on 's' in "tesεζ"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "tesεζ");

    // Test word selection at word boundary (space)
    let word_range = rendered.surrounding_word_range(5); // Simulate click on space between "Hello" and "world", expect highlighting word to the left
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "Hello");

    // A source index in the list marker, before the line's first rendered text.
    let rendered = render_markdown("- foo", cx);
    assert_eq!(rendered.surrounding_word_range(0), 2..5);
}

#[gpui::test]
fn test_surrounding_line_range(cx: &mut TestAppContext) {
    let rendered = render_markdown("First line\n\nSecond line\n\nThird lineεζ", cx);

    // Test getting line range for first line
    let line_range = rendered.surrounding_line_range(5); // Simulate click somewhere in first line
    let selected_text = rendered.text_for_range(line_range);
    assert_eq!(selected_text, "First line");

    // Test getting line range for second line
    let line_range = rendered.surrounding_line_range(13); // Simulate click at beginning in second line
    let selected_text = rendered.text_for_range(line_range);
    assert_eq!(selected_text, "Second line");

    // Test getting line range for third line
    let line_range = rendered.surrounding_line_range(37); // Simulate click at end of third line with multi-byte chars
    let selected_text = rendered.text_for_range(line_range);
    assert_eq!(selected_text, "Third lineεζ");

    // Test clicking a line within a code block selects only that line,
    // respecting the newline characters, and not the whole code block
    // range.
    let rendered = render_markdown("```\nfirst\nsecond\nthird\n```", cx);
    let line_range_a = rendered.surrounding_line_range(6);
    let line_range_b = rendered.surrounding_line_range(12);
    let line_range_c = rendered.surrounding_line_range(19);
    assert_eq!(rendered.text_for_range(line_range_a), "first");
    assert_eq!(rendered.text_for_range(line_range_b), "second");
    assert_eq!(rendered.text_for_range(line_range_c), "third");

    // Test clicking after a hard break selects only that line, and not the
    // whole paragraph.
    let rendered = render_markdown("first\\\nsecond", cx);
    let line_range = rendered.surrounding_line_range(10);
    assert_eq!(rendered.text_for_range(line_range), "second");
}

#[gpui::test]
fn test_selection_head_movement(cx: &mut TestAppContext) {
    let rendered = render_markdown("Hello world test", cx);

    let mut selection = Selection {
        start: 5,
        end: 5,
        reversed: false,
        pending: false,
        mode: SelectMode::Character,
    };

    // Test forward selection
    selection.set_head(10, &rendered);
    assert_eq!(selection.start, 5);
    assert_eq!(selection.end, 10);
    assert!(!selection.reversed);
    assert_eq!(selection.tail(), 5);

    // Test backward selection
    selection.set_head(2, &rendered);
    assert_eq!(selection.start, 2);
    assert_eq!(selection.end, 5);
    assert!(selection.reversed);
    assert_eq!(selection.tail(), 5);

    // Test forward selection again from reversed state
    selection.set_head(15, &rendered);
    assert_eq!(selection.start, 5);
    assert_eq!(selection.end, 15);
    assert!(!selection.reversed);
    assert_eq!(selection.tail(), 5);
}

#[gpui::test]
fn test_word_selection_drag(cx: &mut TestAppContext) {
    let rendered = render_markdown("Hello world test", cx);

    // Start with a simulated double-click on "world" (index 6-10)
    let word_range = rendered.surrounding_word_range(7); // Click on 'o' in "world"
    let mut selection = Selection {
        start: word_range.start,
        end: word_range.end,
        reversed: false,
        pending: true,
        mode: SelectMode::Word(word_range),
    };

    // Drag forward to "test" - should expand selection to include "test"
    selection.set_head(13, &rendered); // Index in "test"
    assert_eq!(selection.start, 6); // Start of "world"
    assert_eq!(selection.end, 16); // End of "test"
    assert!(!selection.reversed);
    let selected_text = rendered.text_for_range(selection.start..selection.end);
    assert_eq!(selected_text, "world test");

    // Drag backward to "Hello" - should expand selection to include "Hello"
    selection.set_head(2, &rendered); // Index in "Hello"
    assert_eq!(selection.start, 0); // Start of "Hello"
    assert_eq!(selection.end, 11); // End of "world" (original selection)
    assert!(selection.reversed);
    let selected_text = rendered.text_for_range(selection.start..selection.end);
    assert_eq!(selected_text, "Hello world");

    // Drag back within original word - should revert to original selection
    selection.set_head(8, &rendered); // Back within "world"
    assert_eq!(selection.start, 6); // Start of "world"
    assert_eq!(selection.end, 11); // End of "world"
    assert!(!selection.reversed);
    let selected_text = rendered.text_for_range(selection.start..selection.end);
    assert_eq!(selected_text, "world");
}

#[gpui::test]
fn test_selection_with_markdown_formatting(cx: &mut TestAppContext) {
    let rendered = render_markdown(
        "This is **bold** text, this is *italic* text, use `code` here",
        cx,
    );
    let word_range = rendered.surrounding_word_range(10); // Inside "bold"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "bold");

    let word_range = rendered.surrounding_word_range(32); // Inside "italic"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "italic");

    let word_range = rendered.surrounding_word_range(51); // Inside "code"
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "code");
}

#[gpui::test]
fn test_table_column_selection(cx: &mut TestAppContext) {
    let rendered = render_markdown("| a | b |\n|---|---|\n| c | d |", cx);

    assert!(rendered.lines.len() >= 2);
    let first_bounds = rendered.lines[0].layout.bounds();
    let second_bounds = rendered.lines[1].layout.bounds();

    let first_index = match rendered.source_index_for_position(first_bounds.center()) {
        Ok(index) | Err(index) => index,
    };
    let second_index = match rendered.source_index_for_position(second_bounds.center()) {
        Ok(index) | Err(index) => index,
    };

    let first_word = rendered.text_for_range(rendered.surrounding_word_range(first_index));
    let second_word = rendered.text_for_range(rendered.surrounding_word_range(second_index));

    assert_eq!(first_word, "a");
    assert_eq!(second_word, "b");
}

#[gpui::test]
fn test_center_aligned_table_header_selection_uses_visual_offset(cx: &mut TestAppContext) {
    let source = "| header |\n| :----: |\n| value |";
    let rendered = render_markdown(source, cx);
    let header_start = source.find("header").unwrap();
    let header_end = header_start + "header".len();
    let header_bounds = rendered.bounds_for_source_range(header_start..header_end);

    assert_eq!(header_bounds.len(), 1);

    let header_bounds = header_bounds[0];
    let line_bounds = rendered.lines[0].layout.bounds();
    assert!(header_bounds.left() > line_bounds.left());

    let index = match rendered.source_index_for_position(header_bounds.center()) {
        Ok(index) | Err(index) => index,
    };
    assert!((header_start..header_end).contains(&index));
}

#[gpui::test]
fn test_hit_testing_outside_text_preserves_source_indices(cx: &mut TestAppContext) {
    let empty = render_markdown("", cx);
    assert_eq!(
        empty.source_index_for_position(point(px(0.), px(0.))),
        Err(0)
    );

    let rendered = render_markdown("First\n\nSecond", cx);
    let mut lines = rendered.lines.iter();
    let first = lines.next().expect("first paragraph should be rendered");
    let second = lines.next().expect("second paragraph should be rendered");
    let first_bounds = first.layout.bounds();
    let second_bounds = second.layout.bounds();
    assert!(first_bounds.bottom() < second_bounds.top());
    for (position, source_index) in [
        (
            point(first_bounds.center().x, first_bounds.top() - px(1.)),
            0,
        ),
        (
            point(first_bounds.left() - px(1.), first_bounds.center().y),
            0,
        ),
        (
            point(first_bounds.right() + px(1.), first_bounds.center().y),
            5,
        ),
        (
            point(
                first_bounds.center().x,
                (first_bounds.bottom() + second_bounds.top()) / 2.,
            ),
            5,
        ),
        (
            point(second_bounds.center().x, second_bounds.bottom() + px(1.)),
            13,
        ),
    ] {
        assert_eq!(
            rendered.source_index_for_position(position),
            Err(source_index)
        );
    }
}

#[test]
fn test_table_state_current_cell_alignment_centers_headers() {
    let mut table = TableState::default();
    table.start(vec![Alignment::Left, Alignment::Right, Alignment::None]);

    table.start_head();
    for _ in 0..3 {
        assert_eq!(table.current_cell_alignment(), Some(Alignment::Center));
        table.end_cell();
    }

    table.end_head();
    table.start_row();
    assert_eq!(table.current_cell_alignment(), Some(Alignment::Left));
    table.end_cell();
    assert_eq!(table.current_cell_alignment(), Some(Alignment::Right));
    table.end_cell();
    assert_eq!(table.current_cell_alignment(), Some(Alignment::None));
    table.end_cell();
    table.end_row();

    table.end();
    assert_eq!(table.current_cell_alignment(), None);
}

#[test]
fn test_table_state_current_cell_alignment_outside_table() {
    let table = TableState::default();
    assert_eq!(table.current_cell_alignment(), None);
}

#[test]
fn test_table_state_tracks_whether_inside_a_cell() {
    let mut table = TableState::default();
    assert!(!table.in_cell);

    table.start(vec![Alignment::Left]);
    assert!(!table.in_cell);
    table.start_head();
    table.start_cell();
    assert!(table.in_cell);
    table.end_cell();
    assert!(!table.in_cell);
    table.end_head();

    table.start_row();
    table.start_cell();
    assert!(table.in_cell);
    table.end();
    assert!(!table.in_cell);
}

struct ImageLayoutView {
    markdown: Entity<Markdown>,
    icon: Arc<RenderImage>,
    tall_image: Arc<RenderImage>,
}

impl Render for ImageLayoutView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let icon = self.icon.clone();
        let tall_image = self.tall_image.clone();
        div().size_full().child(
            MarkdownElement::new(self.markdown.clone(), MarkdownStyle::default()).image_resolver(
                move |dest_url, _| {
                    let image = if dest_url == "tall.png" {
                        tall_image.clone()
                    } else {
                        icon.clone()
                    };
                    Some(ImageSource::Render(image))
                },
            ),
        )
    }
}

fn render_image_layout(source: &'static str, cx: &mut TestAppContext) -> VisualTestContext {
    ensure_theme_initialized(cx);
    let render_svg = |svg: &'static [u8], cx: &mut TestAppContext| {
        cx.update(|cx| {
            cx.svg_renderer()
                .render_single_frame(svg, 1.0)
                .expect("test svg should render")
        })
    };
    let icon = render_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>"#,
        cx,
    );
    let tall_image = render_svg(
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="80"></svg>"#,
        cx,
    );
    let window = cx.open_window(size(px(800.), px(600.)), |_, cx| {
        let markdown = cx.new(|cx| {
            Markdown::new_with_options(
                source.into(),
                None,
                None,
                MarkdownOptions {
                    parse_html: true,
                    ..Default::default()
                },
                cx,
            )
        });
        ImageLayoutView {
            markdown,
            icon,
            tall_image,
        }
    });
    cx.run_until_parked();
    VisualTestContext::from_window(window.into(), cx)
}

fn image_selectors(source: &str) -> Vec<&'static str> {
    source
        .match_indices("![")
        .map(|(offset, _)| &*format!("markdown_image_{offset}").leak())
        .collect()
}

#[gpui::test]
fn test_first_rendered_block_has_no_top_margin(cx: &mut TestAppContext) {
    let mut heading_top = |source: &'static str| {
        let mut cx = render_image_layout(source, cx);
        let selectors = image_selectors(source);
        let [image] = selectors.as_slice() else {
            panic!("expected one image, found {}", selectors.len());
        };
        cx.debug_bounds(image)
            .expect("image should be rendered")
            .top()
    };

    // Leading blank lines and comments render nothing, so the heading after them is the
    // first rendered block. Its top margin would otherwise collapse through the empty
    // blocks before it and push everything below it down.
    let expected = heading_top("# ![](icon.png)");
    for source in [
        "\n# ![](icon.png)",
        "<!-- comment -->\n\n# ![](icon.png)",
        "<!--\nmulti-line\ncomment\n-->\n\n# ![](icon.png)",
        "<!-- one -->\n<!-- two -->\n\n# ![](icon.png)",
        "[zed]: https://zed.dev\n\n# ![](icon.png)",
    ] {
        assert_eq!(
            heading_top(source),
            expected,
            "heading in {source:?} should sit at the top like it does without the leading content"
        );
    }
}

#[gpui::test]
fn test_images_in_table_cells_follow_column_alignment(cx: &mut TestAppContext) {
    let source = "| Left column | Center column | Right column | Tall |\n\
                  |:---|:---:|---:|:---|\n\
                  | ![](icon.png) | ![](icon.png) | ![](icon.png) | ![](tall.png) |";
    let mut cx = render_image_layout(source, cx);
    let selectors = image_selectors(source);
    let [left_image, center_image, right_image, _] = selectors.as_slice() else {
        panic!("expected four images, found {}", selectors.len());
    };

    let mut gaps = |image: &'static str, cell: &'static str| {
        let image = cx.debug_bounds(image).expect("image should be rendered");
        let cell = cx.debug_bounds(cell).expect("cell should be rendered");
        (
            image.left() - cell.left(),
            cell.right() - image.right(),
            image.top() - cell.top(),
            cell.bottom() - image.bottom(),
            cell.size.height,
        )
    };
    let left = gaps(left_image, "markdown_table_cell_0_0");
    let center = gaps(center_image, "markdown_table_cell_0_1");
    let right = gaps(right_image, "markdown_table_cell_0_2");

    assert!(
        left.0 < px(8.) && left.1 > px(20.),
        "image in a left-aligned column should sit at the left edge: {left:?}"
    );
    assert!(
        (center.0 - center.1).abs() <= px(1.5) && center.0 > px(8.),
        "image in a center-aligned column should be horizontally centered: {center:?}"
    );
    assert!(
        right.1 < px(8.) && right.0 > px(20.),
        "image in a right-aligned column should sit at the right edge: {right:?}"
    );

    for (column, gaps) in [("left", left), ("center", center), ("right", right)] {
        assert!(
            gaps.4 > px(60.),
            "the tall image should make the row taller than the icon: {gaps:?}"
        );
        assert!(
            (gaps.2 - gaps.3).abs() <= px(1.5),
            "image in the {column} column should be vertically centered in a tall row: {gaps:?}"
        );
    }
}

#[gpui::test]
fn test_images_outside_tables_keep_top_alignment(cx: &mut TestAppContext) {
    let source = "![](icon.png)![](tall.png)";
    let mut cx = render_image_layout(source, cx);
    let selectors = image_selectors(source);
    let [icon, tall_image] = selectors.as_slice() else {
        panic!("expected two images, found {}", selectors.len());
    };

    let icon = cx.debug_bounds(icon).expect("icon should be rendered");
    let tall_image = cx
        .debug_bounds(tall_image)
        .expect("tall image should be rendered");
    assert_eq!(
        icon.top(),
        tall_image.top(),
        "images in a paragraph should stay top-aligned"
    );
    assert!(icon.left() < tall_image.left());
}

fn leading_image_and_container_bounds(
    source: &'static str,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let mut cx = render_image_layout(source, cx);
    let image = cx
        .debug_bounds("markdown_image_0")
        .expect("image should be rendered");
    let container = cx
        .debug_bounds("inner")
        .expect("markdown container should be rendered");
    (image, container)
}

#[gpui::test]
fn test_images_in_html_blocks_follow_text_align(cx: &mut TestAppContext) {
    for (source, expected_alignment) in [
        (r#"<p><img src="icon.png"></p>"#, TextAlign::Left),
        (
            r#"<p align="center"><img src="icon.png"></p>"#,
            TextAlign::Center,
        ),
        (
            r#"<p align="right"><img src="icon.png"></p>"#,
            TextAlign::Right,
        ),
        (
            r#"<p style="text-align: center"><a href="https://zed.dev"><img src="icon.png"></a></p>"#,
            TextAlign::Center,
        ),
    ] {
        let (image, container) = leading_image_and_container_bounds(source, cx);
        let left_gap = image.left() - container.left();
        let right_gap = container.right() - image.right();
        let aligned = match expected_alignment {
            TextAlign::Left => left_gap < px(1.) && right_gap > px(100.),
            TextAlign::Center => (left_gap - right_gap).abs() <= px(1.5) && left_gap > px(100.),
            TextAlign::Right => right_gap < px(1.) && left_gap > px(100.),
        };
        assert!(
            aligned,
            "image in {source:?} should be {expected_alignment:?} aligned: \
             left gap {left_gap:?}, right gap {right_gap:?}"
        );
    }
}

#[test]
fn test_task_list_marker_for_item() {
    let task_marker_states = |markdown: &str| -> Vec<(String, bool)> {
        let events =
            crate::parser::parse_markdown_with_options(markdown, false, false, false).events;

        events
            .iter()
            .enumerate()
            .filter_map(|(index, (_, event))| {
                matches!(event, MarkdownEvent::Start(MarkdownTag::Item))
                    .then(|| task_list_marker_for_item(&events, index))
                    .flatten()
            })
            .map(|(range, checked)| (markdown[range].to_string(), checked))
            .collect::<Vec<_>>()
    };

    assert_eq!(
        task_marker_states("- [ ] task"),
        vec![("[ ]".to_string(), false)]
    );
    assert_eq!(
        task_marker_states("- [x] first\n\n- [ ] second"),
        vec![("[x]".to_string(), true), ("[ ]".to_string(), false)]
    );
    assert_eq!(
        task_marker_states("- [ ] top task\n\n- [x] done task\n\n  - [x] nested done\n"),
        vec![
            ("[ ]".to_string(), false),
            ("[x]".to_string(), true),
            ("[x]".to_string(), true)
        ]
    );
    assert_eq!(task_marker_states("- ordinary item"), vec![]);
}

#[test]
fn test_table_checkbox_detection() {
    let md = "| Done |\n|------|\n| [x] |\n| [ ] |";
    let events = crate::parser::parse_markdown_with_options(md, false, false, false).events;

    let mut in_table = false;
    let mut cell_texts: Vec<String> = Vec::new();
    let mut current_cell = String::new();

    for (range, event) in &events {
        match event {
            MarkdownEvent::Start(MarkdownTag::Table(_)) => in_table = true,
            MarkdownEvent::End(MarkdownTagEnd::Table) => in_table = false,
            MarkdownEvent::Start(MarkdownTag::TableCell) => current_cell.clear(),
            MarkdownEvent::End(MarkdownTagEnd::TableCell) => {
                if in_table {
                    cell_texts.push(current_cell.clone());
                }
            }
            MarkdownEvent::Text if in_table => {
                current_cell.push_str(&md[range.clone()]);
            }
            _ => {}
        }
    }

    let checkbox_cells: Vec<&String> = cell_texts
        .iter()
        .filter(|t| {
            let trimmed = t.trim();
            trimmed == "[x]" || trimmed == "[X]" || trimmed == "[ ]"
        })
        .collect();
    assert_eq!(
        checkbox_cells.len(),
        2,
        "Expected 2 checkbox cells, got: {cell_texts:?}"
    );
    assert_eq!(checkbox_cells[0].trim(), "[x]");
    assert_eq!(checkbox_cells[1].trim(), "[ ]");
}

#[test]
fn test_table_checkbox_marker_source_range() {
    let markdown = "| Done |\n|------|\n|  [x]  |\n| [ ] |";
    let events = crate::parser::parse_markdown_with_options(markdown, false, false, false).events;

    let mut in_cell = false;
    let mut pending_text = String::new();
    let mut mappings: Vec<SourceMapping> = Vec::new();
    let mut cell_ranges: Vec<Range<usize>> = Vec::new();

    for (range, event) in &events {
        match event {
            MarkdownEvent::Start(MarkdownTag::TableCell) => {
                in_cell = true;
                pending_text.clear();
                mappings.clear();
            }
            MarkdownEvent::End(MarkdownTagEnd::TableCell) => {
                if in_cell {
                    let trimmed = pending_text.trim();
                    if trimmed == "[x]" || trimmed == "[X]" || trimmed == "[ ]" {
                        let leading_whitespace =
                            pending_text.len() - pending_text.trim_start().len();
                        let rendered = leading_whitespace..leading_whitespace + trimmed.len();
                        let marker_source = source_range_for_rendered(&mappings, &rendered)
                            .expect("marker source range");
                        cell_ranges.push(marker_source);
                    }
                }
                in_cell = false;
            }
            MarkdownEvent::Text if in_cell => {
                mappings.push(SourceMapping {
                    rendered_index: pending_text.len(),
                    source_index: range.start,
                });
                pending_text.push_str(&markdown[range.clone()]);
            }
            _ => {}
        }
    }

    assert_eq!(cell_ranges.len(), 2);
    for marker_range in &cell_ranges {
        let slice = &markdown[marker_range.clone()];
        assert!(
            slice == "[x]" || slice == "[X]" || slice == "[ ]",
            "expected checkbox marker, got {slice:?} at {marker_range:?}",
        );
    }
}

#[gpui::test]
fn test_escaped_pipes_in_inline_code_inside_tables(cx: &mut TestAppContext) {
    let markdown = "\
| Pattern | What it does |
| --- | --- |
| `^echo(\\s\\|$)` | command pattern |
| `a\\|b` | alternation |
| `(a\\|b)` | grouped alternation |
| `a\\|\\|b` | empty middle alternative |";
    let rendered = render_markdown(markdown, cx);
    let text = rendered.text_for_range(0..markdown.len());

    assert_eq!(
        text,
        "Pattern\n\
         What it does\n\
         ^echo(\\s|$)\n\
         command pattern\n\
         a|b\n\
         alternation\n\
         (a|b)\n\
         grouped alternation\n\
         a||b\n\
         empty middle alternative"
    );
}

#[test]
fn test_source_range_for_rendered_handles_split_chunks() {
    let mappings = vec![
        SourceMapping {
            rendered_index: 0,
            source_index: 20,
        },
        SourceMapping {
            rendered_index: 1,
            source_index: 21,
        },
        SourceMapping {
            rendered_index: 2,
            source_index: 22,
        },
    ];

    assert_eq!(source_range_for_rendered(&mappings, &(0..3)), Some(20..23));
    assert_eq!(source_range_for_rendered(&mappings, &(1..2)), Some(21..22));
    assert_eq!(source_range_for_rendered(&mappings, &(2..2)), None);
}

#[gpui::test]
fn test_inline_code_word_selection_excludes_backticks(cx: &mut TestAppContext) {
    // Test that double-clicking on inline code selects just the code content,
    // not the backticks. This verifies the fix for the bug where selecting
    // inline code would include the trailing backtick.
    let rendered = render_markdown("use `blah` here", cx);

    // Source layout: "use `blah` here"
    //                 0123456789...
    // The inline code "blah" is at source positions 5-8 (content range 5..9)

    // Click inside "blah" - should select just "blah", not "blah`"
    let word_range = rendered.surrounding_word_range(6); // 'l' in "blah"

    // text_for_range extracts from the rendered text (without backticks), so it
    // would return "blah" even with a wrong source range. We check it anyway.
    let selected_text = rendered.text_for_range(word_range.clone());
    assert_eq!(selected_text, "blah");

    // The source range is what matters for copy_as_markdown and selected_text,
    // which extract directly from the source. With the bug, this would be 5..10
    // which includes the closing backtick at position 9.
    assert_eq!(word_range, 5..9);
}

#[gpui::test]
fn test_surrounding_word_range_respects_word_characters(cx: &mut TestAppContext) {
    let rendered = render_markdown("foo.bar() baz", cx);

    // Double clicking on 'f' in "foo" - should select just "foo"
    let word_range = rendered.surrounding_word_range(0);
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "foo");

    // Double clicking on 'b' in "bar" - should select just "bar"
    let word_range = rendered.surrounding_word_range(4);
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "bar");

    // Double clicking on 'b' in "baz" - should select "baz"
    let word_range = rendered.surrounding_word_range(10);
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "baz");

    // Double clicking selects word characters in code blocks
    let javascript_language = Arc::new(Language::new(
        LanguageConfig {
            name: "JavaScript".into(),
            matcher: LanguageMatcher {
                path_suffixes: vec!["js".to_string()],
                ..Default::default()
            },
            word_characters: ['$', '#'].into_iter().collect(),
            ..Default::default()
        },
        None,
    ));

    let language_registry = Arc::new(LanguageRegistry::test(cx.executor()));
    language_registry.add(javascript_language);

    let rendered = render_markdown_with_language_registry(
        "```javascript\n$foo #bar\n```",
        Some(language_registry),
        cx,
    );

    let word_range = rendered.surrounding_word_range(14);
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "$foo");

    let word_range = rendered.surrounding_word_range(19);
    let selected_text = rendered.text_for_range(word_range);
    assert_eq!(selected_text, "#bar");
}

#[gpui::test]
fn test_all_selection(cx: &mut TestAppContext) {
    let rendered = render_markdown("Hello world\n\nThis is a test\n\nwith multiple lines", cx);

    let total_length = rendered.lines.last().map_or(0, |line| line.source_end);

    let mut selection = Selection {
        start: 0,
        end: total_length,
        reversed: false,
        pending: true,
        mode: SelectMode::All,
    };

    selection.set_head(5, &rendered); // Try to set head in middle
    assert_eq!(selection.start, 0);
    assert_eq!(selection.end, total_length);
    assert!(!selection.reversed);

    selection.set_head(25, &rendered); // Try to set head near end
    assert_eq!(selection.start, 0);
    assert_eq!(selection.end, total_length);
    assert!(!selection.reversed);

    let selected_text = rendered.text_for_range(selection.start..selection.end);
    assert_eq!(
        selected_text,
        "Hello world\nThis is a test\nwith multiple lines"
    );
}

fn nbsp(n: usize) -> String {
    "\u{00A0}".repeat(n)
}

#[test]
fn test_escape_plain_text() {
    assert_eq!(Markdown::escape("hello world"), "hello world");
    assert_eq!(Markdown::escape(""), "");
    assert_eq!(Markdown::escape("café ☕ naïve"), "café ☕ naïve");
}

#[test]
fn test_escape_punctuation() {
    assert_eq!(Markdown::escape("hello `world`"), r"hello \`world\`");
    assert_eq!(Markdown::escape("a|b"), r"a\|b");
}

#[test]
fn test_escape_leading_spaces() {
    assert_eq!(Markdown::escape("    hello"), [&nbsp(4), "hello"].concat());
    assert_eq!(
        Markdown::escape("    | { a: string }"),
        [&nbsp(4), r"\| \{ a\: string \}"].concat()
    );
    assert_eq!(
        Markdown::escape("  first\n  second"),
        [&nbsp(2), "first\n\n", &nbsp(2), "second"].concat()
    );
    assert_eq!(Markdown::escape("hello   world"), "hello   world");
}

#[test]
fn test_escape_leading_tabs() {
    assert_eq!(Markdown::escape("\thello"), [&nbsp(4), "hello"].concat());
    assert_eq!(
        Markdown::escape("hello\n\t\tindented"),
        ["hello\n\n", &nbsp(8), "indented"].concat()
    );
    assert_eq!(
        Markdown::escape(" \t hello"),
        [&nbsp(1 + 4 + 1), "hello"].concat()
    );
    assert_eq!(Markdown::escape("hello\tworld"), "hello\tworld");
}

#[test]
fn test_escape_newlines() {
    assert_eq!(Markdown::escape("a\nb"), "a\n\nb");
    assert_eq!(Markdown::escape("a\n\nb"), "a\n\n\n\nb");
    assert_eq!(Markdown::escape("\nhello"), "\n\nhello");
}

#[test]
fn test_escape_multiline_diagnostic() {
    assert_eq!(
        Markdown::escape("    | { a: string }\n    | { b: number }"),
        [
            &nbsp(4),
            r"\| \{ a\: string \}",
            "\n\n",
            &nbsp(4),
            r"\| \{ b\: number \}",
        ]
        .concat()
    );
}

#[test]
fn test_escape_non_ascii() {
    // Cyrillic characters should not have backslashes added before them,
    // but ASCII punctuation should still be escaped.
    assert_eq!(Markdown::escape("Привет, мир"), r"Привет\, мир");
    // Test with markdown special characters mixed in
    assert_eq!(Markdown::escape("Привет, *мир*"), r"Привет\, \*мир\*");
    // Test with the exact example from the issue (single quotes are also ASCII punctuation)
    assert_eq!(
        Markdown::escape("Отсутствует пробел справа от ','"),
        r"Отсутствует пробел справа от \'\,\'"
    );
    // Test more non-ASCII scripts
    assert_eq!(
        Markdown::escape("こんにちは *world*"),
        r"こんにちは \*world\*"
    );
    assert_eq!(Markdown::escape("العربيّة [link]"), r"العربيّة \[link\]");
    assert_eq!(Markdown::escape("Ελληνικά _text_"), r"Ελληνικά \_text\_");
    assert_eq!(Markdown::escape("עברית `code`"), r"עברית \`code\`");
    // Non-ASCII followed by ASCII punctuation
    assert_eq!(Markdown::escape("Test: тест"), r"Test\: тест");
}

fn has_code_block(markdown: &str) -> bool {
    let parsed_data = parse_markdown_with_options(markdown, false, false, false);
    parsed_data
        .events
        .iter()
        .any(|(_, event)| matches!(event, MarkdownEvent::Start(MarkdownTag::CodeBlock { .. })))
}

#[test]
fn test_escape_output_len_matches_precomputed() {
    let cases = [
        "",
        "hello world",
        "hello `world`",
        "    hello",
        "    | { a: string }",
        "\thello",
        "hello\n\t\tindented",
        " \t hello",
        "hello\tworld",
        "a\nb",
        "a\n\nb",
        "\nhello",
        "    | { a: string }\n    | { b: number }",
        "café ☕ naïve",
    ];
    for input in cases {
        let mut escaper = MarkdownEscaper::new();
        let precomputed: usize = input.chars().map(|c| escaper.next(c).output_len(c)).sum();

        let mut escaper = MarkdownEscaper::new();
        let mut output = String::new();
        for c in input.chars() {
            escaper.next(c).write_to(c, &mut output);
        }

        assert_eq!(precomputed, output.len(), "length mismatch for {:?}", input);
    }
}

#[gpui::test]
fn test_inline_br_renders_as_line_break(cx: &mut TestAppContext) {
    let options = MarkdownOptions {
        parse_html: true,
        ..Default::default()
    };

    for br in ["<br>", "<br/>", "<br />"] {
        let md = format!("first{br}second");
        let rendered = render_markdown_with_options(&md, None, options, cx);
        let text: String = rendered
            .lines
            .iter()
            .map(|line| line.layout.wrapped_text())
            .collect();
        assert!(
            !text.contains(br),
            "{br} should not appear as literal text; got: {text:?}"
        );
        assert!(
            text.contains("first\nsecond"),
            "{br} should produce a newline between 'first' and 'second'; got: {text:?}"
        );
    }
}

#[gpui::test]
fn test_hard_break_in_text_paragraph_after_paragraph(cx: &mut TestAppContext) {
    let options = MarkdownOptions {
        parse_html: true,
        ..Default::default()
    };
    let rendered = render_markdown_with_options("para one\n\nfirst<br>second", None, options, cx);
    let all_text: String = rendered
        .lines
        .iter()
        .map(|line| line.layout.wrapped_text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all_text.contains("first") && all_text.contains("second"),
        "both sides of <br> should be present; got: {all_text:?}"
    );
    assert!(
        !all_text.contains("<br>"),
        "<br> should not appear as literal text; got: {all_text:?}"
    );
}

#[test]
fn test_escape_prevents_code_block() {
    let diagnostic = "    | { a: string }";
    assert!(has_code_block(diagnostic));
    assert!(!has_code_block(&Markdown::escape(diagnostic)));
}

#[gpui::test]
fn test_link_detected_for_source_index(cx: &mut TestAppContext) {
    let rendered = render_markdown("[Click here](https://example.com)", cx);

    assert_eq!(rendered.links.len(), 1);
    assert_eq!(rendered.links[0].destination_url, "https://example.com");

    // Source index 1 ('C' in "Click") is inside the link's source range
    let link = rendered.link_for_source_index(1);
    assert!(link.is_some());
    assert_eq!(link.unwrap().destination_url, "https://example.com");

    // A source index past the end of the link range returns None
    let past_end = rendered.links[0].source_range.end;
    assert!(rendered.link_for_source_index(past_end).is_none());
}

#[gpui::test]
fn test_link_for_source_index_ignores_plain_text(cx: &mut TestAppContext) {
    let rendered = render_markdown("Hello world", cx);

    assert!(rendered.links.is_empty());
    assert!(rendered.link_for_source_index(0).is_none());
    assert!(rendered.link_for_source_index(5).is_none());
}

#[gpui::test]
fn test_code_span_link_detected_for_source_index(cx: &mut TestAppContext) {
    let source = "see `foo.rs` for details";
    let rendered = render_markdown_with_code_span_link(
        source,
        |text, _cx| (text == "foo.rs").then(|| "file:///tmp/foo.rs".into()),
        cx,
    );

    assert_eq!(rendered.links.len(), 1);
    assert_eq!(rendered.links[0].destination_url, "file:///tmp/foo.rs");

    let code_index = source.find("foo.rs").unwrap();
    let link = rendered.link_for_source_index(code_index);
    assert!(link.is_some());
    assert_eq!(link.unwrap().destination_url, "file:///tmp/foo.rs");

    assert!(
        rendered
            .link_for_source_index(source.find("see").unwrap())
            .is_none()
    );
}

#[gpui::test]
fn test_code_span_link_receives_decoded_inline_code(cx: &mut TestAppContext) {
    let source = r"| Pattern |
| --- |
| `a\|b` |";
    let rendered = render_markdown_with_code_span_link(
        source,
        |text, _cx| (text == "a|b").then(|| "file:///tmp/a-or-b".into()),
        cx,
    );

    assert_eq!(rendered.links.len(), 1);
    assert_eq!(rendered.links[0].destination_url, "file:///tmp/a-or-b");
}

#[gpui::test]
fn test_code_span_link_ignores_code_when_mouse_interaction_is_prevented(cx: &mut TestAppContext) {
    let callback_count = Arc::new(AtomicUsize::new(0));
    let rendered = render_markdown_with_code_span_link_style(
        "see `foo.rs` for details",
        MarkdownStyle {
            prevent_mouse_interaction: true,
            ..MarkdownStyle::default()
        },
        {
            let callback_count = callback_count.clone();
            move |text, _cx| {
                callback_count.fetch_add(1, Ordering::Relaxed);
                (text == "foo.rs").then(|| "file:///tmp/foo.rs".into())
            }
        },
        cx,
    );

    assert!(rendered.links.is_empty());
    assert_eq!(callback_count.load(Ordering::Relaxed), 0);
}

#[gpui::test]
fn test_code_span_link_ignores_code_without_callback(cx: &mut TestAppContext) {
    let rendered = render_markdown("see `foo.rs` for details", cx);

    assert!(rendered.links.is_empty());
}

#[gpui::test]
fn test_code_span_link_ignores_code_inside_markdown_link(cx: &mut TestAppContext) {
    let source = "see [`foo.rs`](https://example.com) for details";
    let rendered = render_markdown_with_code_span_link(
        source,
        |text, _cx| (text == "foo.rs").then(|| "file:///tmp/foo.rs".into()),
        cx,
    );

    assert_eq!(rendered.links.len(), 1);
    assert_eq!(rendered.links[0].destination_url, "https://example.com");
}

#[gpui::test]
fn test_context_menu_link_initial_state(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);
    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown =
        cx.new(|cx| Markdown::new("Hello [world](https://example.com)".into(), None, None, cx));
    cx.run_until_parked();

    cx.update(|_window, cx| {
        assert!(markdown.read(cx).context_menu_link().is_none());
    });
}

#[gpui::test]
fn test_capture_for_context_menu(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);
    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| Markdown::new("some text".into(), None, None, cx));
    cx.run_until_parked();

    // Simulates right-clicking on a link, with "text" selected.
    let url: SharedString = "https://example.com".into();
    markdown.update(cx, |md, _cx| {
        md.selection.start = 5;
        md.selection.end = 9;
        md.capture_for_context_menu(Some(url.clone()), None);
    });
    cx.update(|_window, cx| {
        let markdown = markdown.read(cx);
        assert_eq!(
            markdown.context_menu_link().map(SharedString::as_ref),
            Some("https://example.com")
        );
        assert_eq!(
            markdown
                .context_menu_selected_markdown()
                .map(SharedString::as_ref),
            Some("text")
        );
        assert_eq!(
            markdown
                .context_menu_selected_text()
                .map(SharedString::as_ref),
            Some("text")
        );
    });

    // Simulates right-clicking on plain text with no selection.
    markdown.update(cx, |md, _cx| {
        md.selection.start = 0;
        md.selection.end = 0;
        md.capture_for_context_menu(None, None);
    });
    cx.update(|_window, cx| {
        let markdown = markdown.read(cx);
        assert!(markdown.context_menu_link().is_none());
        assert!(markdown.context_menu_selected_markdown().is_none());
        assert!(markdown.context_menu_selected_text().is_none());
    });
}

fn failing_image_source() -> ImageSource {
    ImageSource::Custom(Arc::new(|_, _| {
        Some(Err(gpui::ImageCacheError::Asset(
            "failed to load image".into(),
        )))
    }))
}

fn loaded_image_source() -> ImageSource {
    let buffer = image::ImageBuffer::from_pixel(16, 16, image::Rgba([0, 0, 0, 255]));
    ImageSource::Render(Arc::new(gpui::RenderImage::new(SmallVec::from_elem(
        image::Frame::new(buffer),
        1,
    ))))
}

fn open_markdown_image_test_window<'a>(
    source: &str,
    image_source: ImageSource,
    cx: &'a mut TestAppContext,
) -> &'a mut gpui::VisualTestContext {
    struct ImageTestView {
        markdown: Entity<Markdown>,
        image_source: ImageSource,
    }

    impl Render for ImageTestView {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let image_source = self.image_source.clone();
            div().size_full().child(
                MarkdownElement::new(self.markdown.clone(), MarkdownStyle::default())
                    .image_resolver(move |_, _| Some(image_source.clone())),
            )
        }
    }

    ensure_theme_initialized(cx);

    let source = source.to_string();
    let (_, cx) = cx.add_window_view(|_, cx| ImageTestView {
        markdown: cx.new(|cx| Markdown::new(source.into(), None, None, cx)),
        image_source,
    });
    cx.run_until_parked();
    cx
}

#[gpui::test]
fn test_clicking_image_fallback_opens_image_url(cx: &mut TestAppContext) {
    let cx = open_markdown_image_test_window(
        "![alt text](https://example.com/image.png)",
        failing_image_source(),
        cx,
    );

    cx.simulate_click(point(px(8.), px(8.)), gpui::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://example.com/image.png".to_string())
    );
}

#[gpui::test]
fn test_clicking_image_fallback_inside_link_opens_link_url(cx: &mut TestAppContext) {
    let cx = open_markdown_image_test_window(
        "[![alt text](https://example.com/image.png)](https://example.com/link)",
        failing_image_source(),
        cx,
    );

    cx.simulate_click(point(px(8.), px(8.)), gpui::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://example.com/link".to_string())
    );
}

#[gpui::test]
fn test_clicking_loaded_image_inside_link_opens_link_url(cx: &mut TestAppContext) {
    let cx = open_markdown_image_test_window(
        "[![alt text](https://example.com/image.png)](https://example.com/link)",
        loaded_image_source(),
        cx,
    );

    cx.simulate_click(point(px(8.), px(8.)), gpui::Modifiers::default());
    assert_eq!(
        cx.opened_url(),
        Some("https://example.com/link".to_string())
    );
}

#[track_caller]
fn assert_mappings(rendered: &RenderedText, expected: Vec<Vec<(usize, usize)>>) {
    assert_eq!(rendered.lines.len(), expected.len(), "line count mismatch");
    for (line_ix, line_mappings) in expected.into_iter().enumerate() {
        let line = &rendered.lines[line_ix];

        assert!(
            line.source_mappings.windows(2).all(|mappings| {
                mappings[0].source_index < mappings[1].source_index
                    && mappings[0].rendered_index < mappings[1].rendered_index
            }),
            "line {} has duplicate mappings: {:?}",
            line_ix,
            line.source_mappings
        );

        for (rendered_ix, source_ix) in line_mappings {
            assert_eq!(
                line.source_index_for_rendered_index(rendered_ix),
                source_ix,
                "line {}, rendered_ix {}",
                line_ix,
                rendered_ix
            );

            assert_eq!(
                line.rendered_index_for_source_index(source_ix),
                rendered_ix,
                "line {}, source_ix {}",
                line_ix,
                source_ix
            );
        }
    }
}

#[gpui::test]
fn test_bounds_for_source_range_skips_gaps_between_rendered_lines(cx: &mut TestAppContext) {
    let source = "First\n\nSecond";
    let rendered = render_markdown(source, cx);
    let highlight_bounds = rendered.bounds_for_source_range(0..source.len());
    assert_eq!(highlight_bounds.len(), rendered.lines.len());

    for (line, highlight_bounds) in rendered.lines.iter().zip(highlight_bounds.iter()) {
        let line_bounds = line.layout.bounds();
        assert_eq!(highlight_bounds.top(), line_bounds.top());
        assert_eq!(
            highlight_bounds.bottom(),
            line_bounds.top() + line.layout.line_height()
        );
    }
}

#[gpui::test]
fn test_bounds_for_source_range_returns_one_bound_per_soft_wrap_row(cx: &mut TestAppContext) {
    let sentence = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, \
        sed do eiusmod tempor incididunt ut labore et dolore magna aliqua.";
    let source = [sentence, sentence, sentence, sentence].join(" ");
    let rendered = render_markdown(&source, cx);
    let line = &rendered.lines[0];
    let line_bounds = line.layout.bounds();
    let line_height = line.layout.line_height();
    let wrapped_line = line.layout.line_layout_for_index(0).unwrap();
    let visual_row_count = wrapped_line.wrap_boundaries().len() + 1;

    let highlight_bounds = rendered.bounds_for_source_range(0..source.len());
    assert_eq!(highlight_bounds.len(), visual_row_count);

    let mut row_top = line_bounds.top();
    for (row_index, row_bounds) in highlight_bounds.iter().enumerate() {
        assert_eq!(row_bounds.top(), row_top);
        assert_eq!(row_bounds.bottom(), row_top + line_height);
        assert!(
            row_bounds.size.width > Pixels::ZERO,
            "row {row_index} should have a non-empty highlight"
        );
        row_top += line_height;
    }
}

#[gpui::test]
fn test_heading_font_sizes_are_distinct(cx: &mut TestAppContext) {
    let rendered = render_markdown("# H1\n\n## H2\n\n### H3\n\nBody text", cx);

    assert!(
        rendered.lines.len() >= 4,
        "expected at least 4 rendered lines, got {}",
        rendered.lines.len()
    );

    let h1_line_height = rendered.lines[0].layout.line_height();
    let h2_line_height = rendered.lines[1].layout.line_height();
    let h3_line_height = rendered.lines[2].layout.line_height();
    let body_line_height = rendered.lines[3].layout.line_height();

    assert!(
        h1_line_height > h2_line_height,
        "H1 line height ({h1_line_height:?}) should be greater than H2 ({h2_line_height:?})"
    );
    assert!(
        h2_line_height > h3_line_height,
        "H2 line height ({h2_line_height:?}) should be greater than H3 ({h3_line_height:?})"
    );
    assert!(
        h3_line_height > body_line_height,
        "H3 line height ({h3_line_height:?}) should be greater than body text ({body_line_height:?})"
    );
}

fn preview_heading_weights(cx: &mut TestAppContext, font: MarkdownFont) -> [FontWeight; 6] {
    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    cx.update(|window, cx| {
        let style = MarkdownStyle::themed(font, window, cx);
        let levels = style
            .heading_level_styles
            .expect("preview markdown should define per-level heading styles");
        [
            levels.h1, levels.h2, levels.h3, levels.h4, levels.h5, levels.h6,
        ]
        .map(|level| {
            level
                .and_then(|level| level.font_weight)
                .expect("every preview heading level should set a font weight")
        })
    })
}

#[gpui::test]
fn test_markdown_preview_heading_font_weight_defaults_to_semibold(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    assert_eq!(
        preview_heading_weights(cx, MarkdownFont::Preview),
        [FontWeight::SEMIBOLD; 6]
    );
}

#[gpui::test]
fn test_markdown_preview_heading_font_weight_follows_setting(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    cx.update(|cx| {
        settings::SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings
                    .markdown_preview
                    .get_or_insert_default()
                    .heading_font_weight = Some(400.0.into());
            });
        });
    });
    cx.run_until_parked();

    assert_eq!(
        preview_heading_weights(cx, MarkdownFont::Preview),
        [FontWeight::NORMAL; 6]
    );

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    cx.update(|window, cx| {
        let editor_style = MarkdownStyle::themed(MarkdownFont::Editor, window, cx);
        assert!(
            editor_style.heading_level_styles.is_none(),
            "the preview heading weight must not leak into editor markdown"
        );
        let agent_style = MarkdownStyle::themed(MarkdownFont::Agent, window, cx);
        let agent_h1 = agent_style
            .heading_level_styles
            .and_then(|levels| levels.h1)
            .expect("agent markdown defines an h1 style");
        assert_eq!(
            agent_h1.font_weight, None,
            "the preview heading weight must not leak into agent markdown"
        );
    });
}

#[gpui::test]
fn test_ui_zoom_does_not_affect_markdown_preview(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    cx.update(|cx| {
        settings::SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.theme.ui_font_size = Some(16.0.into());
                settings.theme.markdown_preview_font_size = None;
            });
        });
    });
    cx.run_until_parked();

    cx.update(|cx| {
        let before = ThemeSettings::get_global(cx).markdown_preview_font_size();
        assert_eq!(before, px(16.0));

        theme_settings::adjust_ui_font_size(cx, |size| size + px(3.0));

        assert_eq!(ThemeSettings::get_global(cx).ui_font_size(cx), px(19.0));
        assert_eq!(
            ThemeSettings::get_global(cx).markdown_preview_font_size(),
            before
        );
    });
}

#[gpui::test]
fn test_long_unbreakable_tokens_wrap_with_balanced_line_breaking(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    let long_code = format!("`{}`", "a".repeat(300));
    let long_url = format!("<https://example.com/{}>", "b".repeat(300));
    let source = format!("{long_code}\n\n{long_url}");

    let (_, cx) = cx.add_window_view(|_, _| TestWindow);
    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    cx.run_until_parked();
    let (rendered, _) = cx.draw(
        Default::default(),
        size(px(600.0), px(600.0)),
        |_window, _cx| {
            MarkdownElement::new(markdown, MarkdownStyle::default())
                .w(px(200.0))
                .code_block_renderer(CodeBlockRenderer::Default {
                    copy_button_visibility: CopyButtonVisibility::Hidden,
                    wrap_button_visibility: WrapButtonVisibility::Hidden,
                    border: false,
                })
        },
    );

    for (ix, line) in rendered.text.lines.iter().enumerate() {
        assert!(
            line.layout.wrapped_text().contains('\n'),
            "line {ix} should wrap a long unbreakable token, got {:?}",
            line.layout.wrapped_text(),
        );
    }
}

#[gpui::test]
fn test_markdown_preview_follows_ui_font_size_setting_when_unset(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);

    cx.update(|cx| {
        settings::SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.theme.ui_font_size = Some(20.0.into());
                settings.theme.markdown_preview_font_size = None;
            });
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            ThemeSettings::get_global(cx).markdown_preview_font_size(),
            px(20.0)
        );
    });

    cx.update(|cx| {
        settings::SettingsStore::update_global(cx, |store, cx| {
            store.update_user_settings(cx, |settings| {
                settings.theme.ui_font_size = Some(24.0.into());
            });
        });
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(
            ThemeSettings::get_global(cx).markdown_preview_font_size(),
            px(24.0)
        );
    });
}

#[gpui::test]
fn test_wide_table_scrolls_horizontally(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);
    let source = indoc::indoc! {r#"
        | left | right |
        | --- | --- |
        | value | far_right_cell_content_that_is_much_wider_than_the_viewport |
    "#};
    let left_cell_start = source.find("left").expect("left cell should be present");
    let left_cell_range = left_cell_start..left_cell_start + "left".len();
    let right_cell = "far_right_cell_content_that_is_much_wider_than_the_viewport";
    let right_cell_start = source
        .find(right_cell)
        .expect("right cell should be present");
    let right_cell_range = right_cell_start..right_cell_start + right_cell.len();

    let markdown = cx.new(|cx| Markdown::new(source.into(), None, None, cx));
    let rendered_text = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let rendered_text = rendered_text.clone();
        move |_, _| MarkdownTestView {
            markdown,
            style: MarkdownStyle {
                table_columns_min_size: true,
                ..MarkdownStyle::default()
            },
            rendered_text,
        }
    });
    cx.simulate_resize(size(px(300.), px(200.)));
    cx.run_until_parked();

    let (event_position, right_cell_before_scroll) = {
        let rendered_text = rendered_text.borrow();
        let rendered_text = rendered_text
            .as_ref()
            .expect("markdown should be rendered before scrolling");
        let event_position = rendered_text
            .bounds_for_source_range(left_cell_range)
            .into_iter()
            .next()
            .expect("left cell should have bounds")
            .center();
        let right_cell_bounds = rendered_text
            .bounds_for_source_range(right_cell_range.clone())
            .into_iter()
            .next()
            .expect("right cell should have bounds");
        (event_position, right_cell_bounds)
    };

    cx.simulate_event(ScrollWheelEvent {
        position: event_position,
        delta: ScrollDelta::Pixels(point(px(-100.), px(0.))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
    });
    cx.run_until_parked();

    let right_cell_after_scroll = rendered_text
        .borrow()
        .as_ref()
        .expect("markdown should be rendered after scrolling")
        .bounds_for_source_range(right_cell_range)
        .into_iter()
        .next()
        .expect("right cell should have bounds after scrolling");

    assert!(right_cell_after_scroll.left() < right_cell_before_scroll.left());
    assert_eq!(
        right_cell_after_scroll.top(),
        right_cell_before_scroll.top()
    );
}

// `AnyView::cached` bypasses its prepaint cache whenever accessibility is
// compiled in, so there is no cache to observe in those builds.
#[cfg(not(feature = "accessibility"))]
#[gpui::test]
fn test_parsing_painted_markdown_does_not_redraw_cached_siblings(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);
    let markdown = cx.new(|cx| Markdown::new("Hello".into(), None, None, cx));
    let sibling_renders = Rc::new(Cell::new(0));
    let sibling = cx.new(|_| RenderCounter(sibling_renders.clone()));
    let rendered_text = Rc::new(RefCell::new(None));
    let (_, cx) = cx.add_window_view({
        let markdown = markdown.clone();
        let rendered_text = rendered_text.clone();
        move |_, _| MarkdownWithCachedSibling {
            markdown,
            sibling,
            rendered_text,
        }
    });
    cx.run_until_parked();
    let initial_sibling_renders = sibling_renders.get();

    markdown.update(cx, |markdown, cx| markdown.append(" world", cx));
    cx.run_until_parked();

    let rendered_text = rendered_text.borrow().clone().unwrap();
    assert_eq!(
        rendered_text
            .text_for_range(0.."Hello world".len())
            .trim_end(),
        "Hello world"
    );
    assert_eq!(sibling_renders.get(), initial_sibling_renders);
}

#[gpui::test]
fn test_editing_disabled_renders_identically(cx: &mut TestAppContext) {
    let source = "# Title\n\nA **bold** and `code` paragraph.\n\n- item\n\n```rust\nfn main() {}\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n";
    let expected_text = "Title\nA bold and code paragraph.\nitem\nfn main() {}\na\nb\n1\n2";
    let expected_line_ranges = vec![
        (2, 7),
        (9, 41),
        (45, 49),
        (59, 71),
        (79, 80),
        (83, 84),
        (99, 100),
        (103, 104),
    ];

    let reading_mode = render_markdown(source, cx);
    assert_eq!(
        reading_mode.text_for_range(0..source.len()),
        expected_text,
        "reading mode must keep skipping all syntax"
    );
    assert_eq!(line_source_ranges(&reading_mode), expected_line_ranges);

    let explicit_reading_mode = render_markdown_with_editing_caret(source, None, cx);
    assert_eq!(
        explicit_reading_mode.text_for_range(0..source.len()),
        expected_text,
        "leaving editing mode must render exactly like reading mode"
    );
    assert_eq!(
        line_source_ranges(&explicit_reading_mode),
        expected_line_ranges
    );
}

#[gpui::test]
fn test_editing_reveals_inline_markers(cx: &mut TestAppContext) {
    let source = "A **bold** and `code` here.";

    let inside_bold = render_markdown_with_editing_caret(source, Some(5), cx);
    assert_eq!(
        inside_bold.text_for_range(0..source.len()),
        "A **bold** and code here.",
        "the caret inside bold reveals its delimiters but not other spans"
    );

    let inside_code = render_markdown_with_editing_caret(source, Some(17), cx);
    assert_eq!(
        inside_code.text_for_range(0..source.len()),
        "A bold and `code` here.",
        "the caret inside inline code reveals its backticks"
    );

    let plain = render_markdown_with_editing_caret(source, Some(23), cx);
    assert_eq!(
        plain.text_for_range(0..source.len()),
        "A bold and code here.",
        "syntax markers stay hidden when the caret is not inside the element"
    );
}

#[gpui::test]
fn test_editing_reveals_block_markers_on_caret_line(cx: &mut TestAppContext) {
    let source = "# Head\n\npara\n\n- item\n";

    let in_heading = render_markdown_with_editing_caret(source, Some(3), cx);
    assert_eq!(
        in_heading.text_for_range(0..source.len()),
        "# Head\npara\nitem"
    );

    let in_paragraph = render_markdown_with_editing_caret(source, Some(10), cx);
    assert_eq!(
        in_paragraph.text_for_range(0..source.len()),
        "Head\npara\nitem",
        "block markers on other lines stay hidden"
    );

    let in_list_item = render_markdown_with_editing_caret(source, Some(17), cx);
    assert_eq!(
        in_list_item.text_for_range(0..source.len()),
        "Head\npara\n- item",
        "the list marker is revealed only on its own line"
    );
}

#[gpui::test]
fn test_editing_renders_code_block_as_source(cx: &mut TestAppContext) {
    let source = "before\n\n```rust\nfn main() {}\n```\n\nafter\n";

    let reading_mode = render_markdown(source, cx);
    assert!(
        !reading_mode.text_for_range(0..source.len()).contains("```"),
        "reading mode keeps the code block rendered"
    );

    let editing = render_markdown_with_editing_caret(source, Some(20), cx);
    let text = editing.text_for_range(0..source.len());
    assert!(
        text.contains("```rust\nfn main() {}\n```"),
        "the whole code block renders as source while the caret is inside it: {text:?}"
    );
}

#[gpui::test]
fn test_editing_reveals_formula_source_only_while_the_caret_is_inside_it(cx: &mut TestAppContext) {
    let source = "before $\\frac{1}{2}$\n\nafter the formula\n";
    let options = MarkdownOptions {
        render_math: true,
        ..Default::default()
    };
    let formula_start = source.find("frac").unwrap();

    let inside =
        render_markdown_with_editing_caret_and_options(source, Some(formula_start), options, cx);
    let inside_text = inside.text_for_range(0..source.len());
    assert_eq!(
        inside_text.matches("frac").count(),
        1,
        "the formula source must appear exactly once while it is editable: {inside_text:?}"
    );
    assert!(
        inside_text.contains("before $\\frac{1}{2}$"),
        "the formula shows its own source at the caret: {inside_text:?}"
    );
    assert!(
        inside_text.contains("after the formula"),
        "the paragraph after the formula still renders: {inside_text:?}"
    );

    let before_formula =
        render_markdown_with_editing_caret_and_options(source, Some(6), options, cx);
    let before_text = before_formula.text_for_range(0..source.len());
    assert!(
        !before_text.contains("frac"),
        "the formula stays rendered when the caret is elsewhere on its line: {before_text:?}"
    );
    assert!(
        !before_text.contains("after the formula$"),
        "the rendered paragraph must not repeat hidden syntax: {before_text:?}"
    );
}

#[gpui::test]
fn test_editing_reveals_display_formula_paragraph_as_source(cx: &mut TestAppContext) {
    let source = "$$\\frac{1}{2}$$\n\nafter\n";
    let options = MarkdownOptions {
        render_math: true,
        ..Default::default()
    };

    let editing = render_markdown_with_editing_caret_and_options(
        source,
        Some(source.find("frac").unwrap()),
        options,
        cx,
    );
    let text = editing.text_for_range(0..source.len());
    assert!(
        text.contains("$$\\frac{1}{2}$$"),
        "a display formula renders as source while the caret is inside it: {text:?}"
    );
    assert!(text.contains("after"), "{text:?}");

    let reading = render_markdown_with_editing_caret_and_options(source, None, options, cx);
    assert!(
        !reading.text_for_range(0..source.len()).contains("frac"),
        "the formula renders as an element while reading"
    );
}

#[gpui::test]
fn test_editing_caret_clamps_to_source(cx: &mut TestAppContext) {
    let markdown = cx.new(|cx| Markdown::new("a√b".into(), None, None, cx));
    markdown.update(cx, |markdown, cx| {
        markdown.set_editing_caret(Some(99), cx);
        assert_eq!(
            markdown.editing_caret(),
            Some(5),
            "out-of-range offsets clamp to the source length"
        );

        markdown.set_editing_caret(Some(2), cx);
        assert_eq!(
            markdown.editing_caret(),
            Some(1),
            "offsets inside a character snap back to its start"
        );
        assert_eq!(markdown.selection_range(), 1..1);

        let (start, end) = (5, 2);
        markdown.set_selection(start..end, cx);
        assert_eq!(
            markdown.selection_range(),
            1..5,
            "reversed ranges are ordered"
        );
        assert_eq!(markdown.editing_caret(), Some(5));

        markdown.set_editing_caret(None, cx);
        assert_eq!(markdown.editing_caret(), None);
        assert_eq!(
            markdown.selection_range(),
            1..5,
            "leaving editing mode keeps the selection for copying"
        );
    });
}

#[gpui::test]
fn test_parsing_redraws_markdown_shown_only_once_parsed(cx: &mut TestAppContext) {
    ensure_theme_initialized(cx);
    let markdown = cx.new(|cx| Markdown::new("Hello".into(), None, None, cx));
    let rendered_text = Rc::new(RefCell::new(None));
    let child = cx.new(|_| MarkdownOnceParsed {
        markdown: markdown.clone(),
        rendered_text: rendered_text.clone(),
    });
    let (_, cx) = cx.add_window_view({
        let child = child.clone();
        |_, _| CachedChild(child)
    });
    cx.run_until_parked();

    let text = rendered_text.borrow().clone().unwrap();
    assert_eq!(text.text_for_range(0.."Hello".len()).trim_end(), "Hello");

    markdown.update(cx, |markdown, cx| markdown.append(" world", cx));
    child.update(cx, |_, cx| cx.notify());
    assert!(markdown.read_with(cx, |markdown, _| markdown.is_parsing()));
    cx.run_until_parked();

    let text = rendered_text.borrow().clone().unwrap();
    let range = 0.."Hello world".len();
    assert_eq!(text.text_for_range(range).trim_end(), "Hello world");
}

#[test]
fn test_utf16_offsets_snap_to_character_boundaries() {
    assert_eq!(byte_offset_for_utf16_offset("abc", 0), 0);
    assert_eq!(byte_offset_for_utf16_offset("abc", 2), 2);
    assert_eq!(byte_offset_for_utf16_offset("abc", 99), 3);

    // CJK characters are one UTF-16 unit but three bytes each.
    assert_eq!(byte_offset_for_utf16_offset("你好", 1), 3);
    assert_eq!(byte_offset_for_utf16_offset("你好", 2), 6);

    // An offset that falls between a surrogate pair snaps before it.
    assert_eq!(byte_offset_for_utf16_offset("😀", 1), 0);
    assert_eq!(byte_offset_for_utf16_offset("😀", 2), 4);
}

#[gpui::test]
fn test_editing_selection_head_is_the_moving_end(cx: &mut TestAppContext) {
    let markdown = cx.new(|cx| Markdown::new("hello world".into(), None, None, cx));
    markdown.update(cx, |markdown, cx| markdown.set_editing_caret(Some(3), cx));

    markdown.update(cx, |markdown, cx| markdown.set_editing_selection(3, 8, cx));
    markdown.read_with(cx, |markdown, _| {
        assert_eq!(markdown.selection_range(), 3..8);
        assert_eq!(markdown.selection_head(), 8);
        assert_eq!(markdown.editing_caret, Some(8));
    });

    markdown.update(cx, |markdown, cx| markdown.set_editing_selection(8, 3, cx));
    markdown.read_with(cx, |markdown, _| {
        assert_eq!(markdown.selection_range(), 3..8);
        assert_eq!(
            markdown.selection_head(),
            3,
            "extending backwards keeps the head at the moving end"
        );
        assert_eq!(markdown.editing_caret, Some(3));
    });
}

#[gpui::test]
fn test_reset_keeps_the_composition_inside_the_new_source(cx: &mut TestAppContext) {
    let markdown = cx.new(|cx| Markdown::new("你好".into(), None, None, cx));
    markdown.update(cx, |markdown, cx| {
        markdown.set_editing_marked_text(
            Some(MarkedText {
                range: 0..6,
                text: "你好".into(),
            }),
            cx,
        )
    });

    markdown.update(cx, |markdown, cx| markdown.reset("你好!".into(), cx));
    markdown.read_with(cx, |markdown, _| {
        let marked = markdown
            .editing_marked_text()
            .expect("a composition outlives the reparse");
        assert_eq!(marked.range, 0..6);
        assert_eq!(marked.text.as_ref(), "你好");
    });

    // The composed text is already in the document, so a shorter source
    // shrinks the range and refreshes the copy used for offset math.
    markdown.update(cx, |markdown, cx| markdown.reset("你".into(), cx));
    markdown.read_with(cx, |markdown, _| {
        let marked = markdown.editing_marked_text().expect("still composed");
        assert_eq!(marked.range, 0..3);
        assert_eq!(marked.text.as_ref(), "你");
    });
}

#[cfg(not(feature = "accessibility"))]
struct RenderCounter(Rc<Cell<usize>>);

#[cfg(not(feature = "accessibility"))]
impl Render for RenderCounter {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.set(self.0.get() + 1);
        div().size_full()
    }
}

#[cfg(not(feature = "accessibility"))]
struct MarkdownWithCachedSibling {
    markdown: Entity<Markdown>,
    sibling: Entity<RenderCounter>,
    rendered_text: Rc<RefCell<Option<RenderedText>>>,
}

#[cfg(not(feature = "accessibility"))]
impl Render for MarkdownWithCachedSibling {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rendered_text = self.rendered_text.clone();
        div()
            .size_full()
            .child(
                MarkdownElement::new(self.markdown.clone(), MarkdownStyle::default())
                    .on_render(move |text| *rendered_text.borrow_mut() = Some(text)),
            )
            .child(
                AnyView::from(self.sibling.clone()).cached(StyleRefinement::default().size_full()),
            )
    }
}

struct MarkdownOnceParsed {
    markdown: Entity<Markdown>,
    rendered_text: Rc<RefCell<Option<RenderedText>>>,
}

impl Render for MarkdownOnceParsed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_parsing = self.markdown.read(cx).is_parsing();
        let rendered_text = self.rendered_text.clone();
        div().size_full().when(!is_parsing, |this| {
            this.child(
                MarkdownElement::new(self.markdown.clone(), MarkdownStyle::default())
                    .on_render(move |text| *rendered_text.borrow_mut() = Some(text)),
            )
        })
    }
}

struct CachedChild(Entity<MarkdownOnceParsed>);

impl Render for CachedChild {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        AnyView::from(self.0.clone()).cached(StyleRefinement::default().size_full())
    }
}

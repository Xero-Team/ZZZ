use crate::AppleTextSystem;
use anyhow::{Context as _, Result};
use gpui::{
    FontFallbacks, FontId, FontRun, FontStyle, FontWeight, GlyphId, GlyphRasterFormat,
    PlatformTextSystem, Point, RasterizedGlyph, RenderGlyphParams, font, px,
};
use std::{borrow::Cow, path::PathBuf, sync::Arc};

struct GlyphFixture {
    file_name: &'static str,
    family: &'static str,
    weight: FontWeight,
    character: char,
    expected_format: GlyphRasterFormat,
}

fn rasterize_fixture(fixture: &GlyphFixture) -> Result<RasterizedGlyph> {
    let text_system = AppleTextSystem::new();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/fonts/text-rendering-fixtures")
        .join(fixture.file_name);
    text_system.add_fonts(vec![Cow::Owned(std::fs::read(&path)?)])?;
    let mut descriptor = font(fixture.family);
    descriptor.weight = fixture.weight;
    let font_id = text_system.font_id(&descriptor)?;
    let glyph_id = text_system
        .glyph_for_char(font_id, fixture.character)
        .with_context(|| format!("{} does not contain {}", path.display(), fixture.character))?;
    let params = RenderGlyphParams {
        font_id,
        glyph_id,
        font_size: px(64.0),
        subpixel_variant: Point::default(),
        scale_factor: 1.0,
        synthetic_italic: Default::default(),
        synthetic_bold: Default::default(),
        is_emoji: true,
        subpixel_rendering: false,
        dilation: 0,
    };
    let raster_info = text_system.glyph_raster_info(&params)?;
    assert_eq!(raster_info.format, fixture.expected_format);
    text_system.rasterize_glyph(&params, raster_info)
}

#[test]
fn test_layout_line_sets_a_lone_run_at_its_exact_size() {
    use core_foundation::attributed_string::CFMutableAttributedString;
    use core_foundation::base::{CFRange, TCFType};
    use core_foundation::string::CFString;
    use core_text::line::CTLine;
    use core_text::string_attributes::kCTFontAttributeName;

    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font(".SystemUIFont")).unwrap();
    let text = "Hamburgefonstiv 0123 Wafer";
    let bom = "\u{feff}";
    let with_bom = format!("{bom}{text}");
    for size in [11., 17., 22.] {
        let exact = fonts.0.read().fonts[font_id.0]
            .native_font()
            .clone_with_font_size(size as f64);
        let mut string = CFMutableAttributedString::new();
        string.replace_str(&CFString::new(text), CFRange::init(0, 0));
        let range = CFRange::init(0, string.char_len());
        // SAFETY: `range` covers the string's own length and `exact` is a live
        // CFType that outlives the attributed string.
        unsafe { string.set_attribute(range, kCTFontAttributeName, &exact) };
        let line = CTLine::new_with_attributed_string(string.as_concrete_TypeRef());
        let width = line.get_typographic_bounds().width as f32;

        let layout = fonts.layout_line(
            text,
            px(size),
            &[FontRun {
                font_id,
                len: text.len(),
                font_style: Default::default(),
                font_weight: Default::default(),
            }],
        );
        assert_eq!(f32::from(layout.width), width, "{size} px");

        // replace_str drops a leading BOM, so its run must not count as the previous run.
        let layout = fonts.layout_line(
            &with_bom,
            px(size),
            &[
                FontRun {
                    font_id,
                    len: bom.len(),
                    font_style: Default::default(),
                    font_weight: Default::default(),
                },
                FontRun {
                    font_id,
                    len: text.len(),
                    font_style: Default::default(),
                    font_weight: Default::default(),
                },
            ],
        );
        assert_eq!(f32::from(layout.width), width, "{size} px after a BOM run");
    }
}

#[test]
fn test_layout_line_breaks_ligatures_between_runs() {
    let fonts = AppleTextSystem::new();
    fonts
        .add_fonts(vec![
            include_bytes!("../../../assets/fonts/lilex/Lilex-Regular.ttf")
                .as_slice()
                .into(),
        ])
        .unwrap();
    let glyphs = |text: &str, runs: &[(FontId, usize)]| -> Vec<GlyphId> {
        let runs = runs
            .iter()
            .map(|&(font_id, len)| FontRun {
                font_id,
                len,
                font_style: Default::default(),
                font_weight: Default::default(),
            })
            .collect::<Vec<_>>();
        fonts
            .layout_line(text, px(16.), &runs)
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.id))
            .collect()
    };

    let lilex = fonts.font_id(&font("Lilex")).unwrap();
    let gt = glyphs(">", &[(lilex, 1)])[0];
    assert_ne!(glyphs(">>>", &[(lilex, 3)]), vec![gt; 3], ">>> as one run");
    assert_eq!(
        glyphs(">>>", &[(lilex, 1), (lilex, 1), (lilex, 1)]),
        vec![gt; 3]
    );
    let mut split = glyphs(">>", &[(lilex, 2)]);
    split.push(gt);
    assert_eq!(glyphs(">>>", &[(lilex, 2), (lilex, 1)]), split);
    let mut split = vec![gt];
    split.extend(glyphs(">>", &[(lilex, 2)]));
    assert_eq!(glyphs(">>>", &[(lilex, 1), (lilex, 2)]), split);

    // Distinct font ids that resolve to the same font.
    let mono = fonts.font_id(&font(".ZZZMono")).unwrap();
    let mut no_fallbacks = font("Lilex");
    no_fallbacks.fallbacks = Some(FontFallbacks(Arc::new(Vec::new())));
    let no_fallbacks = fonts.font_id(&no_fallbacks).unwrap();
    for other in [mono, no_fallbacks] {
        assert_ne!(lilex, other);
        assert_eq!(
            glyphs(">>>", &[(lilex, 1), (other, 1), (lilex, 1)]),
            vec![gt; 3]
        );
    }

    // Empty runs between two runs of one font.
    let times = fonts.font_id(&font("Times")).unwrap();
    let helvetica = fonts.font_id(&font("Helvetica")).unwrap();
    let system = fonts.font_id(&font(".SystemUIFont")).unwrap();
    let mut split = glyphs("f", &[(times, 1)]);
    split.extend(glyphs("i", &[(times, 1)]));
    assert_ne!(glyphs("fi", &[(times, 2)]), split, "fi as one run");
    assert_eq!(
        glyphs("fi", &[(times, 1), (helvetica, 0), (system, 0), (times, 1)]),
        split
    );

    // Runs of different fonts that both fall back to Geeza Pro for Arabic.
    assert_eq!(glyphs("لا", &[(helvetica, 4)]).len(), 1, "لا as one run");
    assert_eq!(glyphs("لا", &[(helvetica, 2), (times, 2)]).len(), 2);
}

#[test]
#[ignore = "requires a native macOS CoreText color renderer"]
fn color_font_fixture_runner() -> Result<()> {
    let fixtures = [
        GlyphFixture {
            file_name: "noto-colrv1-grinning-face.ttf",
            family: "Noto Color Emoji",
            weight: FontWeight::NORMAL,
            character: '😀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            file_name: "noto-color-emoji-bitmap-grinning-face.ttf",
            family: "Noto Color Emoji",
            weight: FontWeight::NORMAL,
            character: '😀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            file_name: "twitter-color-emoji-svg-rocket.ttf",
            family: "Twitter Color Emoji",
            weight: FontWeight::NORMAL,
            character: '🚀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            file_name: "../openmoji/openmoji.ttf",
            family: "OpenMoji",
            weight: FontWeight::BLACK,
            character: '😀',
            expected_format: GlyphRasterFormat::Alpha8,
        },
    ];
    for fixture in fixtures {
        let rasterized = rasterize_fixture(&fixture)?;
        assert!(!rasterized.pixels.is_empty());
        match rasterized.info.format {
            GlyphRasterFormat::ColorBgra8 => {
                assert!(rasterized.pixels.chunks_exact(4).any(|pixel| {
                    pixel[3] > 0
                        && (pixel[0].abs_diff(pixel[1]) > 8 || pixel[1].abs_diff(pixel[2]) > 8)
                }));
            }
            GlyphRasterFormat::Alpha8 => {
                assert!(rasterized.pixels.iter().any(|pixel| *pixel > 0));
            }
            GlyphRasterFormat::SubpixelBgra8 => {
                panic!("fixture runner does not request subpixel rendering");
            }
        }
    }
    Ok(())
}

#[test]
fn color_glyph_trait_drives_raster_format_and_synthetic_styles() -> Result<()> {
    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Apple Color Emoji"))?;
    let glyph_id = fonts
        .glyph_for_char(font_id, '😀')
        .context("Apple Color Emoji must contain the grinning face")?;
    let params = RenderGlyphParams {
        font_id,
        glyph_id,
        font_size: px(32.0),
        subpixel_variant: Point::default(),
        scale_factor: 1.0,
        synthetic_italic: Default::default(),
        synthetic_bold: Default::default(),
        is_emoji: false,
        subpixel_rendering: false,
        dilation: 0,
    };
    assert_eq!(
        fonts.glyph_raster_info(&params)?.format,
        GlyphRasterFormat::ColorBgra8
    );

    let text = "😀";
    let layout = fonts.layout_line(
        text,
        px(32.0),
        &[FontRun {
            font_id,
            len: text.len(),
            font_style: FontStyle::Italic,
            font_weight: FontWeight::BOLD,
        }],
    );
    let run = layout
        .runs
        .first()
        .context("color glyph layout must produce a run")?;
    assert!(!run.synthetic_italic.is_enabled());
    assert!(!run.synthetic_bold.is_enabled());
    assert!(run.glyphs.iter().all(|glyph| glyph.is_emoji));
    Ok(())
}

#[test]
fn test_layout_line_reuses_sized_fonts() {
    use core_foundation::base::TCFType;

    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Helvetica")).unwrap();
    let runs = [
        FontRun {
            len: 2,
            font_id,
            font_style: Default::default(),
            font_weight: Default::default(),
        },
        FontRun {
            len: 3,
            font_id,
            font_style: Default::default(),
            font_weight: Default::default(),
        },
    ];
    fonts.layout_line("fi fl", px(16.), &runs);
    let first = fonts.0.read().sized_fonts.clone();
    fonts.layout_line("fi fl", px(16.), &runs);
    let second = fonts.0.read().sized_fonts.clone();

    // The exact size and its `next_up()` neighbour for the second run.
    assert_eq!(first.len(), 2);
    for (key, font) in &first {
        // `CTFont`'s `==` is `CFEqual`, which holds for a rebuilt copy too.
        assert_eq!(
            font.as_concrete_TypeRef(),
            second[key].as_concrete_TypeRef()
        );
    }
}

#[test]
fn test_layout_line_bounds_its_sized_fonts() {
    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Helvetica")).unwrap();
    for step in 0..super::MAX_SIZED_FONTS + 10 {
        let size = px(10. + step as f32 / 64.);
        fonts.layout_line(
            "a",
            size,
            &[FontRun {
                len: 1,
                font_id,
                font_style: Default::default(),
                font_weight: Default::default(),
            }],
        );
    }
    assert!(fonts.0.read().sized_fonts.len() <= super::MAX_SIZED_FONTS);
}

#[test]
fn test_layout_line_bom_char() {
    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Helvetica")).unwrap();
    let line = "\u{feff}";
    let mut style = FontRun {
        font_id,
        len: line.len(),
        font_style: Default::default(),
        font_weight: FontWeight::default(),
    };

    let layout = fonts.layout_line(line, px(16.), &[style]);
    assert_eq!(layout.len, line.len());
    assert!(layout.runs.is_empty());

    let line = "a\u{feff}b";
    style.len = line.len();
    let layout = fonts.layout_line(line, px(16.), &[style]);
    assert_eq!(layout.len, line.len());
    assert_eq!(layout.runs.len(), 1);
    assert_eq!(layout.runs[0].glyphs.len(), 2);
    assert_eq!(layout.runs[0].glyphs[0].id, GlyphId(68u32)); // a
    // There's no glyph for \u{feff}
    assert_eq!(layout.runs[0].glyphs[1].id, GlyphId(69u32)); // b

    let line = "\u{feff}ab";
    let font_runs = &[
        FontRun {
            len: "\u{feff}".len(),
            font_id,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        },
        FontRun {
            len: "ab".len(),
            font_id,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        },
    ];
    let layout = fonts.layout_line(line, px(16.), font_runs);
    assert_eq!(layout.len, line.len());
    assert_eq!(layout.runs.len(), 1);
    assert_eq!(layout.runs[0].glyphs.len(), 2);
    // There's no glyph for \u{feff}
    assert_eq!(layout.runs[0].glyphs[0].id, GlyphId(68u32)); // a
    assert_eq!(layout.runs[0].glyphs[1].id, GlyphId(69u32)); // b
}

#[test]
fn test_layout_line_zwnj_insertion() {
    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Helvetica")).unwrap();

    let text = "hello world";
    let font_runs = &[
        FontRun {
            font_id,
            len: 5,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // "hello"
        FontRun {
            font_id,
            len: 6,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // " world"
    ];

    let layout = fonts.layout_line(text, px(16.), font_runs);
    assert_eq!(layout.len, text.len());

    for run in &layout.runs {
        for glyph in &run.glyphs {
            assert!(
                glyph.index < text.len(),
                "Glyph index {} is out of bounds for text length {}",
                glyph.index,
                text.len()
            );
        }
    }

    // Test with different font runs - should not insert ZWNJ
    let font_id2 = fonts.font_id(&font("Times")).unwrap_or(font_id);
    let font_runs_different = &[
        FontRun {
            font_id,
            len: 5,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // "hello"
        // " world"
        FontRun {
            font_id: font_id2,
            len: 6,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        },
    ];

    let layout2 = fonts.layout_line(text, px(16.), font_runs_different);
    assert_eq!(layout2.len, text.len());

    for run in &layout2.runs {
        for glyph in &run.glyphs {
            assert!(
                glyph.index < text.len(),
                "Glyph index {} is out of bounds for text length {}",
                glyph.index,
                text.len()
            );
        }
    }
}

#[test]
fn test_layout_line_zwnj_edge_cases() {
    let fonts = AppleTextSystem::new();
    let font_id = fonts.font_id(&font("Helvetica")).unwrap();

    let text = "hello";
    let font_runs = &[FontRun {
        font_id,
        len: 5,
        font_style: Default::default(),
        font_weight: FontWeight::default(),
    }];
    let layout = fonts.layout_line(text, px(16.), font_runs);
    assert_eq!(layout.len, text.len());

    let text = "abc";
    let font_runs = &[
        FontRun {
            font_id,
            len: 1,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // "a"
        FontRun {
            font_id,
            len: 1,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // "b"
        FontRun {
            font_id,
            len: 1,
            font_style: Default::default(),
            font_weight: FontWeight::default(),
        }, // "c"
    ];
    let layout = fonts.layout_line(text, px(16.), font_runs);
    assert_eq!(layout.len, text.len());

    for run in &layout.runs {
        for glyph in &run.glyphs {
            assert!(
                glyph.index < text.len(),
                "Glyph index {} is out of bounds for text length {}",
                glyph.index,
                text.len()
            );
        }
    }

    // Test with empty text
    let text = "";
    let font_runs = &[];
    let layout = fonts.layout_line(text, px(16.), font_runs);
    assert_eq!(layout.len, 0);
    assert!(layout.runs.is_empty());
}

#[test]
fn variable_font_draws_bold_with_its_bold_instance() -> Result<()> {
    let fonts = AppleTextSystem::new();
    fonts.add_fonts(vec![Cow::Borrowed(include_bytes!(
        "../../gpui/test_fonts/GpuiTestVariable.ttf"
    ))])?;
    let family = "GpuiTestVariable";
    let regular = fonts.font_id(&font(family))?;
    let bold = fonts.font_id(&Font {
        weight: FontWeight::BOLD,
        ..font(family)
    })?;
    assert_ne!(regular, bold);

    let ink_width = |font_id: FontId| -> Result<i32> {
        let glyph_id = fonts
            .glyph_for_char(font_id, 'l')
            .context("glyph for 'l'")?;
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size: px(64.),
            subpixel_variant: Default::default(),
            scale_factor: 1.,
            is_emoji: false,
            subpixel_rendering: false,
            dilation: 0,
            synthetic_bold: Default::default(),
            synthetic_italic: Default::default(),
        };
        Ok(fonts.glyph_raster_info(&params)?.bounds.size.width.0)
    };
    let (regular_width, bold_width) = (ink_width(regular)?, ink_width(bold)?);
    assert!(
        bold_width > regular_width,
        "bold stem {bold_width} should be wider than regular stem {regular_width}"
    );

    let layout = fonts.layout_line(
        "thin bold",
        px(16.),
        &[
            FontRun {
                font_id: regular,
                len: 5,
                font_style: FontStyle::Normal,
                font_weight: FontWeight::NORMAL,
            },
            FontRun {
                font_id: bold,
                len: 4,
                font_style: FontStyle::Normal,
                font_weight: FontWeight::BOLD,
            },
        ],
    );
    let font_ids = layout
        .runs
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|_| run.font_id))
        .collect::<Vec<_>>();
    assert_eq!(font_ids[..5], [regular; 5]);
    assert_eq!(font_ids[5..], [bold; 4]);
    Ok(())
}

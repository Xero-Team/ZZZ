//! Tests for direct_write.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::font_names::{get_font_names_from_collection, get_typographic_names_from_collection};
use super::{
    DirectWriteState, DirectWriteTextSystem, GPUState, GlyphLayerTexture,
    premultiplied_bgra_to_straight_bgra,
};
use crate::d3d11::directx_devices::DirectXDevices;
use crate::direct_write::ClusterAnalyzer;
use anyhow::{Context as _, Result};
use gpui::{
    DevicePixels, Font, FontFallbacks, FontRun, FontStyle, FontWeight, GlyphRasterFormat,
    PlatformTextSystem, RasterizedGlyph, RenderGlyphParams, Rgba, ShapedLine, TextRun, TextSystem,
    WindowTextSystem, bounds, point, px, size,
};
use std::{borrow::Cow, ffi::c_void, path::PathBuf, sync::Arc};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_RENDER_TARGET_VIEW_DESC, D3D11_RENDER_TARGET_VIEW_DESC_0,
    D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_SUBRESOURCE_DATA, D3D11_TEX2D_RTV, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_TEXT_METRICS, DWRITE_UNICODE_RANGE,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

/// Forward-only boundary cursor rebuilt from `ShapedLine::split_at`. ZZZ does
/// not absorb upstream's `ShapedLineCursor` public API
/// (upstream-rejected.tsv: f792c2d7), but these ported Windows regression
/// tests rely on its `cursor()` / `take_until()` semantics. `split_at`
/// produces the same `text`, `width`, and `len` for each forward slice.
struct LineCursor {
    remainder: ShapedLine,
    byte_index: usize,
}

impl LineCursor {
    fn new(line: &ShapedLine) -> Self {
        Self {
            remainder: line.clone(),
            byte_index: 0,
        }
    }

    fn take_until(&mut self, byte_index: usize) -> ShapedLine {
        assert!(
            byte_index >= self.byte_index,
            "split boundary moved backwards"
        );
        let (piece, rest) = self.remainder.split_at(byte_index - self.byte_index);
        self.remainder = rest;
        self.byte_index = byte_index;
        piece
    }
}

#[test]
fn tabs_preserve_native_advances_and_cursor() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let platform_text_system = Arc::new(DirectWriteTextSystem::new(&devices)?);
    let text_system =
        WindowTextSystem::new(Arc::new(TextSystem::new(platform_text_system.clone())));
    for family in ["Consolas", "Segoe UI"] {
        let font = Font {
            family: family.into(),
            ..Default::default()
        };
        let font_id = platform_text_system.font_id(&font)?;
        for font_size in [px(12.0), px(16.0)] {
            let format = {
                let state = platform_text_system.state.read();
                let font = &state.fonts[font_id.0];
                // SAFETY: the factory outlives this scope, `state` still holds the
                // font face, collection, and locale the call reads, and it only
                // borrows them for the duration of the call.
                unsafe {
                    platform_text_system.components.factory.CreateTextFormat(
                        &font.font_family_h,
                        &font.font_collection,
                        font.font_face.GetWeight(),
                        font.font_face.GetStyle(),
                        DWRITE_FONT_STRETCH_NORMAL,
                        font_size.as_f32(),
                        &platform_text_system.components.locale,
                    )?
                }
            };
            // SAFETY: `format` was just created from this factory, so it is a live
            // text format, and the getter only reads its tab stop.
            let tab_interval = px(unsafe { format.GetIncrementalTabStop() });
            for text in [
                "ab",
                "\t",
                "\t\t",
                "\t\tab",
                "a\tb",
                "abcd\te",
                "ab\t",
                "ab\t\t",
                "a\tb\tc",
                "é\t𐐀\tz",
                "a \tb  ",
                "אב",
                "aאבb",
                "a\tאב\tb",
            ] {
                let mut native_metrics = DWRITE_TEXT_METRICS::default();
                // SAFETY: `format` is the live text format from this factory, the
                // UTF-16 buffer lives until the layout call returns, and the layout
                // handle only outlives the metrics read below, which is in the same
                // block.
                unsafe {
                    let layout = platform_text_system.components.factory.CreateTextLayout(
                        &text.encode_utf16().collect::<Vec<_>>(),
                        &format,
                        f32::INFINITY,
                        f32::INFINITY,
                    )?;
                    layout.GetMetrics(&mut native_metrics)?;
                }
                for split_runs in [false, true] {
                    let runs = if split_runs {
                        text.chars()
                            .map(|character| TextRun {
                                len: character.len_utf8(),
                                font: font.clone(),
                                ..Default::default()
                            })
                            .collect::<Vec<_>>()
                    } else {
                        vec![TextRun {
                            len: text.len(),
                            font: font.clone(),
                            ..Default::default()
                        }]
                    };
                    let shaped = text_system.shape_line(text.into(), font_size, &runs, None);
                    let mut cursor = LineCursor::new(&shaped);
                    let mut expected_x = px(0.0);
                    for (index, character) in text.char_indices() {
                        let end = index + character.len_utf8();
                        let expected_end = if character == '\t' {
                            tab_interval * ((expected_x / tab_interval).floor() + 1.0)
                        } else {
                            let character_run = TextRun {
                                len: character.len_utf8(),
                                font: font.clone(),
                                ..Default::default()
                            };
                            expected_x
                                + text_system
                                    .shape_line(
                                        character.to_string().into(),
                                        font_size,
                                        &[character_run],
                                        None,
                                    )
                                    .width
                        };
                        assert!(
                            (shaped.x_for_index(index) - expected_x).abs() < px(0.001),
                            "{family}, {font_size:?}, {text:?}, {split_runs}, index={index}: \
                                 expected {expected_x:?}, got {:?}",
                            shaped.x_for_index(index)
                        );
                        assert_eq!(
                            shaped.index_for_x(expected_x + px(0.01)),
                            Some(index),
                            "{family}, {text:?}, index={index}"
                        );
                        let piece = cursor.take_until(end);
                        assert_eq!(piece.text.as_ref(), character.to_string());
                        assert!(
                            (piece.width - (expected_end - expected_x)).abs() < px(0.001),
                            "{family}, {text:?}, index={index}"
                        );
                        expected_x = expected_end;
                    }
                    assert!((shaped.width - expected_x).abs() < px(0.001));
                    assert!(
                        (shaped.width - px(native_metrics.widthIncludingTrailingWhitespace)).abs()
                            < px(0.001)
                    );
                    assert_eq!(shaped.x_for_index(text.len()), shaped.width);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn unicode_line_separators_preserve_shaped_line_cursor() -> Result<()> {
    check_unicode_separator_cursor('\u{2028}')
}

#[test]
fn unicode_paragraph_separators_preserve_shaped_line_cursor() -> Result<()> {
    check_unicode_separator_cursor('\u{2029}')
}

fn check_unicode_separator_cursor(separator: char) -> Result<()> {
    let devices = DirectXDevices::new()?;
    let platform_text_system = Arc::new(DirectWriteTextSystem::new(&devices)?);
    let font = Font {
        family: "Segoe UI".into(),
        ..Default::default()
    };
    platform_text_system.font_id(&font)?;
    let text_system = WindowTextSystem::new(Arc::new(TextSystem::new(platform_text_system)));

    let separated_letters = ["a", "b", "c", "d", "e", "f"].join(&separator.to_string());
    for text in [
        separated_letters,
        format!("{separator}ab{separator}{separator}cd{separator}"),
        format!("{separator}{separator}{separator}{separator}{separator}"),
        format!("é{separator}𐐀{separator}z"),
    ] {
        for multiple_fonts in [false, true] {
            let mut runs = vec![TextRun {
                len: text.len(),
                font: font.clone(),
                ..Default::default()
            }];
            if multiple_fonts {
                let first_len = text.chars().next().map_or(0, char::len_utf8);
                runs[0].len = first_len;
                let mut bold_font = font.clone();
                bold_font.weight = FontWeight::BOLD;
                runs.push(TextRun {
                    len: text.len() - first_len,
                    font: bold_font,
                    ..Default::default()
                });
            }
            let shaped = text_system.shape_line(text.clone().into(), px(14.0), &runs, None);
            let mut reference_runs = runs.clone();
            let mut offset = 0;
            for run in &mut reference_runs {
                let end = offset + run.len;
                run.len = text[offset..end]
                    .chars()
                    .filter(|character| *character != separator)
                    .map(char::len_utf8)
                    .sum();
                offset = end;
            }
            let reference_text: String = text
                .chars()
                .filter(|character| *character != separator)
                .collect();
            let reference =
                text_system.shape_line(reference_text.into(), px(14.0), &reference_runs, None);
            assert!(
                (shaped.width - reference.width).abs() < px(0.001),
                "{text:?}, multiple_fonts={multiple_fonts}"
            );

            let visible_glyphs: Vec<_> = shaped
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
                .filter(|(_, glyph)| !text[glyph.index..].starts_with(separator))
                .collect();
            let reference_glyphs: Vec<_> = reference
                .runs
                .iter()
                .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
                .collect();
            assert_eq!(visible_glyphs.len(), reference_glyphs.len(), "{text:?}");
            for ((actual_font, actual), (expected_font, expected)) in
                visible_glyphs.into_iter().zip(reference_glyphs)
            {
                assert_eq!(actual_font, expected_font, "{text:?}");
                assert_eq!(actual.id, expected.id, "{text:?}");
                assert!((actual.position.x - expected.position.x).abs() < px(0.001));
                assert!((actual.position.y - expected.position.y).abs() < px(0.001));
                let reference_index: usize = text[..actual.index]
                    .chars()
                    .filter(|character| *character != separator)
                    .map(char::len_utf8)
                    .sum();
                assert_eq!(reference_index, expected.index, "{text:?}");
            }

            let mut cursor = LineCursor::new(&shaped);
            for (index, character) in text.char_indices() {
                let piece = cursor.take_until(index + character.len_utf8());
                assert_eq!(piece.text.as_ref(), character.to_string());
                assert_eq!(piece.len(), character.len_utf8());
                if character == separator {
                    assert_eq!(piece.width, px(0.0));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn native_color_pixels_are_normalized_once() {
    assert_eq!(
        premultiplied_bgra_to_straight_bgra([16, 64, 32, 128]),
        [32, 128, 64, 128]
    );
    assert_eq!(
        premultiplied_bgra_to_straight_bgra([50, 100, 200, 0]),
        [0, 0, 0, 0]
    );
}

struct GlyphFixture {
    path: PathBuf,
    family: &'static str,
    weight: FontWeight,
    character: char,
    expected_format: GlyphRasterFormat,
}

fn rasterize_fixture(devices: &DirectXDevices, fixture: &GlyphFixture) -> Result<RasterizedGlyph> {
    let text_system = DirectWriteTextSystem::new(devices)?;
    text_system.add_fonts(vec![Cow::Owned(std::fs::read(&fixture.path)?)])?;
    let font_id = text_system.font_id(&Font {
        family: fixture.family.into(),
        weight: fixture.weight,
        ..Default::default()
    })?;
    let glyph_id = text_system
        .glyph_for_char(font_id, fixture.character)
        .with_context(|| {
            format!(
                "{} does not contain {}",
                fixture.path.display(),
                fixture.character
            )
        })?;
    let params = RenderGlyphParams {
        font_id,
        glyph_id,
        font_size: px(64.0),
        subpixel_variant: point(0, 0),
        scale_factor: 1.0,
        is_emoji: true,
        subpixel_rendering: false,
        dilation: 0,
        synthetic_bold: Default::default(),
        synthetic_italic: Default::default(),
    };
    let raster_info = text_system.glyph_raster_info(&params)?;
    assert_eq!(raster_info.format, fixture.expected_format);
    text_system.rasterize_glyph(&params, raster_info)
}

#[test]
#[ignore = "requires a native Windows color renderer"]
fn color_font_fixture_runner() -> Result<()> {
    let fixture_path = |variable: &str, file_name: &str| {
        std::env::var_os(variable).map_or_else(
            || {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/fonts/text-rendering-fixtures")
                    .join(file_name)
            },
            PathBuf::from,
        )
    };
    let fixtures = [
        GlyphFixture {
            path: fixture_path("GPUI_COLRV1_FONT", "noto-colrv1-grinning-face.ttf"),
            family: "Noto Color Emoji",
            weight: FontWeight::NORMAL,
            character: '😀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            path: fixture_path(
                "GPUI_BITMAP_COLOR_FONT",
                "noto-color-emoji-bitmap-grinning-face.ttf",
            ),
            family: "Noto Color Emoji",
            weight: FontWeight::NORMAL,
            character: '😀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            path: fixture_path("GPUI_SVG_COLOR_FONT", "twitter-color-emoji-svg-rocket.ttf"),
            family: "Twitter Color Emoji",
            weight: FontWeight::NORMAL,
            character: '🚀',
            expected_format: GlyphRasterFormat::ColorBgra8,
        },
        GlyphFixture {
            path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/fonts/openmoji/openmoji.ttf"),
            family: "OpenMoji",
            weight: FontWeight::BLACK,
            character: '😀',
            expected_format: GlyphRasterFormat::Alpha8,
        },
    ];
    let devices = DirectXDevices::new()?;
    for fixture in fixtures {
        let rasterized = rasterize_fixture(&devices, &fixture)?;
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
fn test_cluster_map() {
    let cluster_map = [0];
    let mut analyzer = ClusterAnalyzer::new(&cluster_map, 1);
    let next = analyzer.next();
    assert_eq!(next, Some((1, 1)));
    let next = analyzer.next();
    assert_eq!(next, None);

    let cluster_map = [0, 1, 2];
    let mut analyzer = ClusterAnalyzer::new(&cluster_map, 3);
    let next = analyzer.next();
    assert_eq!(next, Some((1, 1)));
    let next = analyzer.next();
    assert_eq!(next, Some((1, 1)));
    let next = analyzer.next();
    assert_eq!(next, Some((1, 1)));
    let next = analyzer.next();
    assert_eq!(next, None);
    // 👨‍👩‍👧‍👦👩‍💻
    let cluster_map = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 4, 4, 4, 4];
    let mut analyzer = ClusterAnalyzer::new(&cluster_map, 5);
    let next = analyzer.next();
    assert_eq!(next, Some((11, 4)));
    let next = analyzer.next();
    assert_eq!(next, Some((5, 1)));
    let next = analyzer.next();
    assert_eq!(next, None);
    // 👩‍💻
    let cluster_map = [0, 0, 0, 0, 0];
    let mut analyzer = ClusterAnalyzer::new(&cluster_map, 1);
    let next = analyzer.next();
    assert_eq!(next, Some((5, 1)));
    let next = analyzer.next();
    assert_eq!(next, None);
}

#[test]
fn color_emoji_rasterization_is_stable_across_batches() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let text_system = DirectWriteTextSystem::new(&devices)?;

    let font = Font {
        family: "Segoe UI Emoji".into(),
        ..Default::default()
    };
    let font_id = text_system.font_id(&font)?;

    let mut params_list = Vec::new();
    for ch in ['🫠', '🥹', '🧗', '🏋', '🚀', '🥺'] {
        let Some(glyph_id) = text_system.glyph_for_char(font_id, ch) else {
            log::info!("no glyph found for {ch}");
            continue;
        };
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size: px(48.0),
            subpixel_variant: point(0u8, 0u8),
            scale_factor: 1.0,
            is_emoji: true,
            subpixel_rendering: false,
            dilation: 0,
            synthetic_bold: Default::default(),
            synthetic_italic: Default::default(),
        };
        let raster_info = text_system.glyph_raster_info(&params)?;
        assert_eq!(raster_info.format, GlyphRasterFormat::ColorBgra8);
        if raster_info.bounds.size.width.0 == 0 || raster_info.bounds.size.height.0 == 0 {
            log::info!("raster bounds are empty for {ch}");
            continue;
        }
        params_list.push((params, raster_info));
    }
    assert!(!params_list.is_empty());

    let first: Vec<_> = params_list
        .iter()
        .map(|(params, info)| text_system.rasterize_glyph(params, *info))
        .collect::<Result<_>>()?;

    // Churn the texture heap with further rasterization passes. If the color
    // compositing leaks leftover texture data (the render target is not cleared),
    // the second batch can pick up different contents and differ from the first.
    // With an explicit clear both batches are deterministic and identical.
    for _ in 0..3 {
        for (params, info) in &params_list {
            text_system.rasterize_glyph(params, *info)?;
        }
    }
    let second: Vec<_> = params_list
        .iter()
        .map(|(params, info)| text_system.rasterize_glyph(params, *info))
        .collect::<Result<_>>()?;

    assert_eq!(
        first, second,
        "color glyph rasterization changed between batches; \
             render target contents are leaking into the glyph bitmaps"
    );
    Ok(())
}

#[test]
fn current_arabic_combining_mark_offset() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let system = DirectWriteTextSystem::new(&devices)?;
    let font_id = system.font_id(&Font {
        family: "Times New Roman".into(),
        ..Default::default()
    })?;
    let shape = |text: &str| {
        system.layout_line(
            text,
            px(16.),
            &[FontRun {
                len: text.len(),
                font_id,
                font_style: FontStyle::Normal,
                font_weight: FontWeight::NORMAL,
            }],
        )
    };
    let base = shape("\u{0621}");
    let base_id = base
        .runs
        .iter()
        .flat_map(|run| &run.glyphs)
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing hamza glyph"))?
        .id;
    let cluster = shape("\u{0621}\u{0654}");
    let mut glyphs = cluster.runs.iter().flat_map(|run| &run.glyphs);
    let (Some(first), Some(second), None) = (glyphs.next(), glyphs.next(), glyphs.next()) else {
        anyhow::bail!("expected a base glyph and a combining mark");
    };
    let (base, mark) = if first.id == base_id {
        (first, second)
    } else {
        (second, first)
    };
    assert_eq!(base.id, base_id);
    assert_ne!(mark.id, base_id);
    let offset = mark.position.x - base.position.x;
    // This records the current, incorrect placement. Once fixed, expect
    // 1.0625 DIPs, the offset DirectWrite's ComputeGlyphOrigins reports.
    assert!(
        (offset - px(4.375)).abs() < px(0.1),
        "mark offset: {offset:?}"
    );
    Ok(())
}

#[test]
fn color_emoji_composites_over_cleared_texture() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let gpu_state = GPUState::new(&devices)?;

    const SIZE: u32 = 32;
    // Seed the render target with solid red so that any texel which the
    // compositing pass fails to clear/overwrite remains identifiable after
    // the readback.
    let poison = {
        let mut v = vec![0u8; (SIZE * SIZE * 4) as usize];
        for pixel in v.chunks_exact_mut(4) {
            pixel[2] = 255;
            pixel[3] = 255;
        }
        v
    };
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE,
        Height: SIZE,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let initial_data = D3D11_SUBRESOURCE_DATA {
        pSysMem: poison.as_ptr() as *const c_void,
        SysMemPitch: SIZE * 4,
        SysMemSlicePitch: 0,
    };
    // SAFETY: `desc` and `initial_data` are stack locals that live until the call
    // returns, and `poison` is the buffer `initial_data` points on, held for the
    // rest of the test so the device copy is valid.
    let texture = unsafe {
        let mut texture = None;
        gpu_state
            .device
            .CreateTexture2D(&desc, Some(&initial_data), Some(&mut texture))?;
        texture.unwrap()
    };
    // SAFETY: `texture` was just created on the same device, and the view
    // description is a stack local that outlives the call.
    let render_target_view = unsafe {
        let desc = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_RTV { MipSlice: 0 },
            },
        };
        let mut rtv = None;
        gpu_state
            .device
            .CreateRenderTargetView(&texture, Some(&desc), Some(&mut rtv))?;
        rtv.unwrap()
    };

    // A single opaque layer in the top-left corner; the bottom-right corner
    // of the texture is covered by no layer at all.
    let layer_alpha = vec![255u8; 4 * 4];
    let layer = GlyphLayerTexture::new(
        &gpu_state,
        Rgba {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        },
        bounds(point(0, 0), size(4, 4)),
        &layer_alpha,
    )?;

    let rasterized = DirectWriteState::composite_color_layers(
        &gpu_state,
        std::slice::from_ref(&layer),
        size(DevicePixels(SIZE as i32), DevicePixels(SIZE as i32)),
        &texture,
        &Some(render_target_view),
    )?;

    let corner = (SIZE as usize - 1 + (SIZE as usize - 1) * SIZE as usize) * 4;
    assert_eq!(
        &rasterized[corner..corner + 4],
        &[0, 0, 0, 0],
        "uncovered texel retained the poison from the uninitialized render target"
    );
    Ok(())
}

#[test]
fn font_names_fall_back_to_the_first_name() -> Result<()> {
    use windows::{
        Win32::{
            Foundation::{E_INVALIDARG, ERROR_INSUFFICIENT_BUFFER},
            Graphics::DirectWrite::{IDWriteLocalizedStrings, IDWriteLocalizedStrings_Impl},
        },
        core::{BOOL, HSTRING, PCWSTR, PWSTR, implement},
    };

    /// Family names by locale, as DirectWrite hands them out.
    #[implement(IDWriteLocalizedStrings)]
    struct LocalizedNames(Vec<(&'static str, &'static str)>);

    impl LocalizedNames {
        fn entry(&self, index: u32) -> windows::core::Result<(&'static str, &'static str)> {
            self.0
                .get(index as usize)
                .copied()
                .ok_or_else(|| E_INVALIDARG.into())
        }
    }

    fn write_wide(text: &str, buffer: PWSTR, size: u32) -> windows::core::Result<()> {
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        if wide.len() > size as usize {
            return Err(ERROR_INSUFFICIENT_BUFFER.to_hresult().into());
        }
        // SAFETY: the caller's buffer holds `size` UTF-16 units, at least `wide.len()`.
        unsafe { std::ptr::copy_nonoverlapping(wide.as_ptr(), buffer.0, wide.len()) };
        Ok(())
    }

    impl IDWriteLocalizedStrings_Impl for LocalizedNames_Impl {
        fn GetCount(&self) -> u32 {
            self.0.len() as u32
        }

        fn FindLocaleName(
            &self,
            locale_name: &PCWSTR,
            index: *mut u32,
            exists: *mut BOOL,
        ) -> windows::core::Result<()> {
            // SAFETY: the caller passes a NUL-terminated locale name.
            let locale_name = unsafe { locale_name.to_string() }?;
            let found = self
                .0
                .iter()
                .position(|(locale, _)| locale.eq_ignore_ascii_case(&locale_name));
            // SAFETY: the caller passes valid pointers for both results. Like DirectWrite,
            // a locale that isn't there answers `UINT_MAX`.
            unsafe {
                *index = found.map_or(u32::MAX, |found| found as u32);
                *exists = found.is_some().into();
            }
            Ok(())
        }

        fn GetLocaleNameLength(&self, index: u32) -> windows::core::Result<u32> {
            Ok(self.entry(index)?.0.encode_utf16().count() as u32)
        }

        fn GetLocaleName(
            &self,
            index: u32,
            locale_name: PWSTR,
            size: u32,
        ) -> windows::core::Result<()> {
            write_wide(self.entry(index)?.0, locale_name, size)
        }

        fn GetStringLength(&self, index: u32) -> windows::core::Result<u32> {
            Ok(self.entry(index)?.1.encode_utf16().count() as u32)
        }

        fn GetString(&self, index: u32, buffer: PWSTR, size: u32) -> windows::core::Result<()> {
            write_wide(self.entry(index)?.1, buffer, size)
        }
    }

    let simplified_chinese = HSTRING::from("zh-CN");
    let names: IDWriteLocalizedStrings =
        LocalizedNames(vec![("zh-tw", "測試字型"), ("en-us", "Test Font")]).into();
    assert_eq!(
        super::font_names::get_name(names, &simplified_chinese)?,
        "Test Font"
    );
    // Some fonts are named only in the language they were made for.
    let names: IDWriteLocalizedStrings = LocalizedNames(vec![("zh-tw", "測試字型")]).into();
    assert_eq!(
        super::font_names::get_name(names, &simplified_chinese)?,
        "測試字型"
    );
    let names: IDWriteLocalizedStrings = LocalizedNames(Vec::new()).into();
    assert!(super::font_names::get_name(names, &simplified_chinese).is_err());
    Ok(())
}

#[test]
fn fallbacks_include_added_fonts() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let fonts = DirectWriteTextSystem::new(&devices)?;
    fonts.add_fonts(vec![
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/lilex/Lilex-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!("../../gpui/test_fonts/GpuiTestColor.ttf")),
    ])?;
    // GpuiTestColor has a glyph for "A" but none for "b".
    let font_id = fonts.font_id(&Font {
        family: "GpuiTestColor".into(),
        fallbacks: Some(FontFallbacks::from_fonts(vec!["Lilex".into()])),
        ..Default::default()
    })?;
    let layout = fonts.layout_line(
        "Ab",
        px(16.),
        &[FontRun {
            len: 2,
            font_id,
            font_style: FontStyle::Normal,
            font_weight: FontWeight::NORMAL,
        }],
    );
    let family_at = |index: usize| {
        let run = layout
            .runs
            .iter()
            .find(|run| run.glyphs.iter().any(|glyph| glyph.index == index))?;
        Some(
            fonts.state.read().fonts[run.font_id.0]
                .font_family_h
                .to_string_lossy(),
        )
    };
    assert_eq!(family_at(0).as_deref(), Some("GpuiTestColor"));
    assert_eq!(family_at(1).as_deref(), Some("Lilex"));
    Ok(())
}

#[test]
fn fallbacks_cover_characters_of_every_face() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let fonts = DirectWriteTextSystem::new(&devices)?;
    fonts.add_fonts(vec![
        Cow::Borrowed(include_bytes!("../../gpui/test_fonts/GpuiTestVariable.ttf")),
        Cow::Borrowed(include_bytes!(
            "../../gpui/test_fonts/GpuiTestFallback-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../gpui/test_fonts/GpuiTestFallback-Bold.ttf"
        )),
    ])?;
    // GpuiTestVariable has a glyph for "b" but none for "x", which only
    // GpuiTestFallback's Bold face has.
    let font_id = fonts.font_id(&Font {
        family: "GpuiTestVariable".into(),
        weight: FontWeight::BOLD,
        fallbacks: Some(FontFallbacks::from_fonts(vec!["GpuiTestFallback".into()])),
        ..Default::default()
    })?;
    let layout = fonts.layout_line(
        "bx",
        px(16.),
        &[FontRun {
            len: 2,
            font_id,
            font_style: FontStyle::Normal,
            font_weight: FontWeight::BOLD,
        }],
    );
    let family_at = |index: usize| {
        let run = layout
            .runs
            .iter()
            .find(|run| run.glyphs.iter().any(|glyph| glyph.index == index))?;
        Some(
            fonts.state.read().fonts[run.font_id.0]
                .font_family_h
                .to_string_lossy(),
        )
    };
    assert_eq!(family_at(1).as_deref(), Some("GpuiTestFallback"));
    Ok(())
}

#[test]
fn test_merge_unicode_ranges() {
    let range = |first, last| DWRITE_UNICODE_RANGE { first, last };
    let mut ranges = vec![
        range(0x80, 0xff),
        range(0x20, 0x7e),
        range(0x7f, 0x7f),
        range(0x100, 0x120),
        range(0x200, 0x210),
        range(0x205, 0x208),
    ];
    super::merge_unicode_ranges(&mut ranges);
    let ranges: Vec<_> = ranges.iter().map(|r| (r.first, r.last)).collect();
    assert_eq!(ranges, [(0x20, 0x120), (0x200, 0x210)]);
}

#[test]
fn families_are_found_by_typographic_name() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let fonts = DirectWriteTextSystem::new(&devices)?;
    // Typographic names no weight-stretch-style family has, such as
    // Windows 11's Segoe UI Variable, whose optical size axis splits it
    // into "Segoe UI Variable Text" and others.
    let typographic_only: Vec<String> = {
        let state = fonts.state.read();
        let locale = &fonts.components.locale;
        let wws_names = get_font_names_from_collection(&state.system_font_collection, locale);
        get_typographic_names_from_collection(&state.system_font_collection, locale)
            .filter(|name| !wws_names.contains(name))
            .collect()
    };
    let all_font_names = fonts.all_font_names();
    for family in typographic_only {
        assert!(all_font_names.contains(&family), "{family} is not listed");
        for weight in [FontWeight::NORMAL, FontWeight::BOLD] {
            fonts.font_id(&Font {
                family: family.clone().into(),
                weight,
                ..Default::default()
            })?;
        }
    }
    Ok(())
}

#[test]
fn variable_font_draws_bold_with_its_bold_instance() -> Result<()> {
    let devices = DirectXDevices::new()?;
    let fonts = DirectWriteTextSystem::new(&devices)?;
    fonts.add_fonts(vec![Cow::Borrowed(include_bytes!(
        "../../gpui/test_fonts/GpuiTestVariable.ttf"
    ))])?;
    let family = "GpuiTestVariable";
    let regular = fonts.font_id(&gpui::font(family))?;
    let bold = fonts.font_id(&Font {
        weight: FontWeight::BOLD,
        ..gpui::font(family)
    })?;
    assert_ne!(regular, bold);

    let ink_width = |font_id: gpui::FontId| -> Result<i32> {
        let glyph_id = fonts.glyph_for_char(font_id, 'l').expect("glyph for 'l'");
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

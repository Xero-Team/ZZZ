use super::*;

impl Window {
    /// Paints a monochrome (non-emoji) glyph into the scene for the next frame at the current z-index.
    ///
    /// The y component of the origin is the baseline of the glyph.
    /// You should generally prefer to use the [`ShapedLine::paint`](crate::ShapedLine::paint) or
    /// [`WrappedLine::paint`](crate::WrappedLine::paint) methods in the [`TextSystem`](crate::TextSystem).
    /// This method is only useful if you need to paint a single glyph that has already been shaped.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn paint_glyph(
        &mut self,
        origin: Point<Pixels>,
        font_id: FontId,
        glyph_id: GlyphId,
        font_size: Pixels,
        color: Hsla,
        synthetic_italic: crate::SyntheticItalic,
        synthetic_bold: crate::SyntheticBold,
    ) -> Result<()> {
        self.invalidator.debug_assert_paint();

        let element_opacity = self.element_opacity();
        let scale_factor = self.scale_factor();
        let glyph_origin = origin.scale(scale_factor);

        let quantized_origin = Point::new(
            quantize_glyph_coordinate(glyph_origin.x.0, SUBPIXEL_VARIANTS_X),
            quantize_glyph_coordinate(glyph_origin.y.0, SUBPIXEL_VARIANTS_Y),
        );
        let subpixel_variant = quantized_origin.map(|coordinate| coordinate.variant);
        let integer_origin =
            quantized_origin.map(|coordinate| ScaledPixels(coordinate.integer as f32));
        let subpixel_rendering = self.should_use_subpixel_rendering(font_id, font_size);
        let dilation = self.text_system().glyph_dilation_for_color(color);
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size,
            subpixel_variant,
            scale_factor,
            synthetic_italic,
            synthetic_bold,
            is_emoji: false,
            subpixel_rendering,
            dilation,
        };

        self.paint_rasterized_glyph(integer_origin, params, color.opacity(element_opacity))
    }

    fn should_use_subpixel_rendering(&self, font_id: FontId, font_size: Pixels) -> bool {
        // Checked first because it's cheap, while some platforms lock the window to read its
        // background appearance, and this runs for every glyph.
        if !self.platform_window.is_subpixel_rendering_supported() {
            return false;
        }

        if self.platform_window.background_appearance() != WindowBackgroundAppearance::Opaque {
            return false;
        }

        let mode = match self.text_rendering_mode.get() {
            TextRenderingMode::PlatformDefault => self
                .text_system()
                .recommended_rendering_mode(font_id, font_size),
            mode => mode,
        };

        mode == TextRenderingMode::Subpixel
    }

    /// Paints an emoji glyph into the scene for the next frame at the current z-index.
    ///
    /// The y component of the origin is the baseline of the glyph.
    /// You should generally prefer to use the [`ShapedLine::paint`](crate::ShapedLine::paint) or
    /// [`WrappedLine::paint`](crate::WrappedLine::paint) methods in the [`TextSystem`](crate::TextSystem).
    /// This method is only useful if you need to paint a single emoji that has already been shaped.
    ///
    /// This method should only be called as part of the paint phase of element drawing.
    pub fn paint_emoji(
        &mut self,
        origin: Point<Pixels>,
        font_id: FontId,
        glyph_id: GlyphId,
        font_size: Pixels,
    ) -> Result<()> {
        self.paint_emoji_with_color_hint(origin, font_id, glyph_id, font_size, crate::white())
    }

    pub(crate) fn paint_emoji_with_color_hint(
        &mut self,
        origin: Point<Pixels>,
        font_id: FontId,
        glyph_id: GlyphId,
        font_size: Pixels,
        color: Hsla,
    ) -> Result<()> {
        self.invalidator.debug_assert_paint();

        let scale_factor = self.scale_factor();
        let glyph_origin = origin.scale(scale_factor);
        let integer_origin = glyph_origin.map(|coordinate| {
            ScaledPixels(quantize_glyph_coordinate(coordinate.0, 1).integer as f32)
        });
        let params = RenderGlyphParams {
            font_id,
            glyph_id,
            font_size,
            subpixel_variant: Default::default(),
            scale_factor,
            synthetic_italic: Default::default(),
            synthetic_bold: Default::default(),
            is_emoji: true,
            subpixel_rendering: false,
            dilation: 0,
        };

        self.paint_rasterized_glyph(
            integer_origin,
            params,
            color.opacity(self.element_opacity()),
        )
    }

    fn paint_rasterized_glyph(
        &mut self,
        integer_origin: Point<ScaledPixels>,
        params: RenderGlyphParams,
        tint: Hsla,
    ) -> Result<()> {
        let raster_info = self.text_system().raster_info(&params)?;
        if raster_info.bounds.is_zero() {
            return Ok(());
        }
        let key = AtlasKey::glyph(params.clone(), raster_info.format);
        let tile = self.sprite_atlas.get_or_insert_with(key, &mut || {
            let rasterized = self.text_system().rasterize_glyph(&params)?;
            Ok(Some((
                rasterized.info.bounds.size,
                Cow::Owned(rasterized.pixels),
            )))
        })?;
        // reason: the closure above only returns `Ok(Some(..))`, so a miss
        // always inserts a tile and this call cannot answer `None`.
        let tile = tile.expect("invariant: non-empty glyph raster info produces pixels");
        let bounds = Bounds {
            origin: integer_origin + raster_info.bounds.origin.map(Into::into),
            size: tile.bounds.size.map(Into::into),
        };
        let content_mask = self.snapped_content_mask();

        match raster_info.format {
            GlyphRasterFormat::Alpha8 => {
                self.interaction
                    .next_frame
                    .scene
                    .insert_primitive(MonochromeSprite {
                        order: 0,
                        pad: 0,
                        bounds,
                        content_mask,
                        color: tint,
                        tile,
                        transformation: TransformationMatrix::unit(),
                    });
            }
            GlyphRasterFormat::SubpixelBgra8 => {
                self.interaction
                    .next_frame
                    .scene
                    .insert_primitive(SubpixelSprite {
                        order: 0,
                        pad: 0,
                        bounds,
                        content_mask,
                        color: tint,
                        tile,
                        transformation: TransformationMatrix::unit(),
                    });
            }
            GlyphRasterFormat::ColorBgra8 => {
                self.interaction
                    .next_frame
                    .scene
                    .insert_primitive(PolychromeSprite {
                        order: 0,
                        pad: 0,
                        grayscale: false.into(),
                        bounds,
                        corner_radii: Default::default(),
                        content_mask,
                        tile,
                        opacity: tint.a,
                    });
            }
        }
        Ok(())
    }
}

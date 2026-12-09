//! The instance layouts the path shaders read.
//!
//! Both Direct3D backends upload one structured buffer per batch, and the HLSL
//! declarations have to match these fields byte for byte, so the two structs
//! that GPUI does not already define live in one place instead of once per
//! backend.

use gpui::{Background, Bounds, Point, ScaledPixels};

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct PathRasterizationSprite {
    pub(crate) xy_position: Point<ScaledPixels>,
    pub(crate) st_position: Point<f32>,
    pub(crate) color: Background,
    pub(crate) bounds: Bounds<ScaledPixels>,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct PathSprite {
    pub(crate) bounds: Bounds<ScaledPixels>,
}

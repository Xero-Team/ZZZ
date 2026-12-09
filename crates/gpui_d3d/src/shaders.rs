//! HLSL modules shared by the Direct3D backends.
//!
//! `build.rs` compiles every module twice: Shader Model 4.1, which the D3D11
//! renderer keeps so it still runs on feature level 10 hardware, and Shader
//! Model 5.1, which D3D12 requires. Debug builds compile from the sources at
//! startup instead, so a shader edit is visible without touching the build
//! script's output.

use anyhow::{Context as _, Result};

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ShaderModule {
    Quad,
    Shadow,
    Underline,
    PathRasterization,
    PathSprite,
    MonochromeSprite,
    SubpixelSprite,
    PolychromeSprite,
    EmojiRasterization,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ShaderTarget {
    Vertex,
    Fragment,
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub(crate) enum ShaderModel {
    /// The model the D3D11 renderer links against.
    Sm41,
    /// The lowest model a D3D12 pipeline state accepts.
    Sm51,
}

impl ShaderModel {
    #[cfg(debug_assertions)]
    fn version(self) -> &'static str {
        match self {
            ShaderModel::Sm41 => "4_1",
            ShaderModel::Sm51 => "5_1",
        }
    }
}

pub(crate) struct RawShaderBytes<'t> {
    inner: &'t [u8],

    #[cfg(debug_assertions)]
    _blob: ID3DBlob,
}

impl<'t> RawShaderBytes<'t> {
    pub(crate) fn new(module: ShaderModule, target: ShaderTarget) -> Result<Self> {
        Self::for_model(module, target, ShaderModel::Sm41)
    }

    pub(crate) fn new_sm51(module: ShaderModule, target: ShaderTarget) -> Result<Self> {
        Self::for_model(module, target, ShaderModel::Sm51)
    }

    fn for_model(module: ShaderModule, target: ShaderTarget, model: ShaderModel) -> Result<Self> {
        #[cfg(not(debug_assertions))]
        {
            Ok(Self::from_bytes(module, target, model))
        }
        #[cfg(debug_assertions)]
        {
            let blob = build_shader_blob(module, target, model)?;
            // SAFETY: `blob` is an `ID3DBlob` owned by `self` for the lifetime
            // of the returned slice, and it exposes `GetBufferSize` readable
            // bytes at the pointer it reports.
            let inner = unsafe {
                std::slice::from_raw_parts(
                    blob.GetBufferPointer() as *const u8,
                    blob.GetBufferSize(),
                )
            };
            Ok(Self { inner, _blob: blob })
        }
    }

    pub(crate) fn as_bytes(&'t self) -> &'t [u8] {
        self.inner
    }

    #[cfg(not(debug_assertions))]
    fn from_bytes(module: ShaderModule, target: ShaderTarget, model: ShaderModel) -> Self {
        let bytes = match (module, model) {
            (ShaderModule::Quad, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => QUAD_VERTEX_BYTES,
                ShaderTarget::Fragment => QUAD_FRAGMENT_BYTES,
            },
            (ShaderModule::Quad, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => QUAD_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => QUAD_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::Shadow, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => SHADOW_VERTEX_BYTES,
                ShaderTarget::Fragment => SHADOW_FRAGMENT_BYTES,
            },
            (ShaderModule::Shadow, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => SHADOW_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => SHADOW_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::Underline, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => UNDERLINE_VERTEX_BYTES,
                ShaderTarget::Fragment => UNDERLINE_FRAGMENT_BYTES,
            },
            (ShaderModule::Underline, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => UNDERLINE_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => UNDERLINE_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::PathRasterization, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => PATH_RASTERIZATION_VERTEX_BYTES,
                ShaderTarget::Fragment => PATH_RASTERIZATION_FRAGMENT_BYTES,
            },
            (ShaderModule::PathRasterization, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => PATH_RASTERIZATION_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => PATH_RASTERIZATION_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::PathSprite, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => PATH_SPRITE_VERTEX_BYTES,
                ShaderTarget::Fragment => PATH_SPRITE_FRAGMENT_BYTES,
            },
            (ShaderModule::PathSprite, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => PATH_SPRITE_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => PATH_SPRITE_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::MonochromeSprite, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => MONOCHROME_SPRITE_VERTEX_BYTES,
                ShaderTarget::Fragment => MONOCHROME_SPRITE_FRAGMENT_BYTES,
            },
            (ShaderModule::MonochromeSprite, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => MONOCHROME_SPRITE_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => MONOCHROME_SPRITE_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::SubpixelSprite, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => SUBPIXEL_SPRITE_VERTEX_BYTES,
                ShaderTarget::Fragment => SUBPIXEL_SPRITE_FRAGMENT_BYTES,
            },
            (ShaderModule::SubpixelSprite, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => SUBPIXEL_SPRITE_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => SUBPIXEL_SPRITE_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::PolychromeSprite, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => POLYCHROME_SPRITE_VERTEX_BYTES,
                ShaderTarget::Fragment => POLYCHROME_SPRITE_FRAGMENT_BYTES,
            },
            (ShaderModule::PolychromeSprite, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => POLYCHROME_SPRITE_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => POLYCHROME_SPRITE_FRAGMENT_BYTES_SM51,
            },
            (ShaderModule::EmojiRasterization, ShaderModel::Sm41) => match target {
                ShaderTarget::Vertex => EMOJI_RASTERIZATION_VERTEX_BYTES,
                ShaderTarget::Fragment => EMOJI_RASTERIZATION_FRAGMENT_BYTES,
            },
            (ShaderModule::EmojiRasterization, ShaderModel::Sm51) => match target {
                ShaderTarget::Vertex => EMOJI_RASTERIZATION_VERTEX_BYTES_SM51,
                ShaderTarget::Fragment => EMOJI_RASTERIZATION_FRAGMENT_BYTES_SM51,
            },
        };
        Self { inner: bytes }
    }
}

#[cfg(debug_assertions)]
use windows::{
    Win32::Graphics::Direct3D::{
        Fxc::{D3DCOMPILE_DEBUG, D3DCOMPILE_SKIP_OPTIMIZATION, D3DCompileFromFile},
        ID3DBlob,
    },
    core::{HSTRING, PCSTR},
};

#[cfg(debug_assertions)]
fn build_shader_blob(
    entry: ShaderModule,
    target: ShaderTarget,
    model: ShaderModel,
) -> Result<ID3DBlob> {
    // SAFETY: every pointer handed to `D3DCompileFromFile` below points at a
    // NUL-terminated buffer owned by this function for the duration of the
    // call, and the standard include handler is the sentinel D3D defines for
    // "use the default" rather than a real vtable.
    unsafe {
        use windows::Win32::Graphics::{
            Direct3D::ID3DInclude, Hlsl::D3D_COMPILE_STANDARD_FILE_INCLUDE,
        };

        let shader_name = if matches!(entry, ShaderModule::EmojiRasterization) {
            "color_text_raster.hlsl"
        } else {
            "shaders.hlsl"
        };

        let entry_point = format!(
            "{}_{}\0",
            entry.as_str(),
            match target {
                ShaderTarget::Vertex => "vertex",
                ShaderTarget::Fragment => "fragment",
            }
        );
        let target = format!(
            "{}_{}\0",
            match target {
                ShaderTarget::Vertex => "vs",
                ShaderTarget::Fragment => "ps",
            },
            model.version()
        );

        let mut compile_blob = None;
        let mut error_blob = None;
        let shader_path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(&format!("src/{}", shader_name))
            .canonicalize()?;

        let entry_point = PCSTR::from_raw(entry_point.as_ptr());
        let target_cstr = PCSTR::from_raw(target.as_ptr());

        // really dirty trick because winapi bindings are unhappy otherwise
        let include_handler =
            &std::mem::transmute::<usize, ID3DInclude>(D3D_COMPILE_STANDARD_FILE_INCLUDE as usize);

        let ret = D3DCompileFromFile(
            &HSTRING::from(
                shader_path
                    .to_str()
                    .context("the shader path is not valid UTF-8")?,
            ),
            None,
            include_handler,
            entry_point,
            target_cstr,
            D3DCOMPILE_DEBUG | D3DCOMPILE_SKIP_OPTIMIZATION,
            0,
            &mut compile_blob,
            Some(&mut error_blob),
        );
        if ret.is_err() {
            let Some(error_blob) = error_blob else {
                return Err(anyhow::anyhow!("{ret:?}"));
            };

            let error_string = std::ffi::CStr::from_ptr(error_blob.GetBufferPointer() as *const i8)
                .to_string_lossy();
            log::error!("Shader compile error: {}", error_string);
            return Err(anyhow::anyhow!("Compile error: {}", error_string));
        }
        compile_blob.ok_or_else(|| anyhow::anyhow!("D3DCompileFromFile returned no shader blob"))
    }
}

#[cfg(not(debug_assertions))]
include!(concat!(env!("OUT_DIR"), "/shaders_bytes.rs"));

#[cfg(debug_assertions)]
impl ShaderModule {
    fn as_str(self) -> &'static str {
        match self {
            ShaderModule::Quad => "quad",
            ShaderModule::Shadow => "shadow",
            ShaderModule::Underline => "underline",
            ShaderModule::PathRasterization => "path_rasterization",
            ShaderModule::PathSprite => "path_sprite",
            ShaderModule::MonochromeSprite => "monochrome_sprite",
            ShaderModule::SubpixelSprite => "subpixel_sprite",
            ShaderModule::PolychromeSprite => "polychrome_sprite",
            ShaderModule::EmojiRasterization => "emoji_rasterization",
        }
    }
}

//! The root signature and pipeline states the Direct3D 12 backend draws with.
//!
//! The HLSL modules bind one constant buffer (`b0`), one texture (`t0`), one
//! structured buffer (`t1`), and one sampler (`s0`), so the root signature maps
//! exactly those and every pipeline state differs only in its shaders, blend
//! mode, and render target count.

use std::marker::PhantomData;

use anyhow::{Context as _, Result};
use windows::Win32::Graphics::{
    Direct3D::ID3DBlob,
    Direct3D12::{
        D3D_ROOT_SIGNATURE_VERSION_1, D3D12_BLEND, D3D12_BLEND_DESC, D3D12_BLEND_INV_SRC_ALPHA,
        D3D12_BLEND_INV_SRC1_COLOR, D3D12_BLEND_ONE, D3D12_BLEND_OP_ADD, D3D12_BLEND_SRC_ALPHA,
        D3D12_BLEND_SRC1_COLOR, D3D12_BLEND_ZERO, D3D12_COLOR_WRITE_ENABLE_ALL,
        D3D12_COLOR_WRITE_ENABLE_ALPHA, D3D12_COMPARISON_FUNC_ALWAYS,
        D3D12_CONSERVATIVE_RASTERIZATION_MODE_OFF, D3D12_CULL_MODE_NONE, D3D12_DEPTH_STENCIL_DESC,
        D3D12_DEPTH_STENCILOP_DESC, D3D12_DEPTH_WRITE_MASK_ZERO, D3D12_DESCRIPTOR_RANGE,
        D3D12_DESCRIPTOR_RANGE_TYPE_SRV, D3D12_FILL_MODE_SOLID, D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        D3D12_GRAPHICS_PIPELINE_STATE_DESC, D3D12_LOGIC_OP_NOOP, D3D12_PIPELINE_STATE_FLAG_NONE,
        D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, D3D12_RASTERIZER_DESC,
        D3D12_RENDER_TARGET_BLEND_DESC, D3D12_ROOT_DESCRIPTOR, D3D12_ROOT_DESCRIPTOR_TABLE,
        D3D12_ROOT_PARAMETER, D3D12_ROOT_PARAMETER_0, D3D12_ROOT_PARAMETER_TYPE_CBV,
        D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_SIGNATURE_DESC,
        D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
        D3D12_ROOT_SIGNATURE_FLAG_DENY_DOMAIN_SHADER_ROOT_ACCESS,
        D3D12_ROOT_SIGNATURE_FLAG_DENY_HULL_SHADER_ROOT_ACCESS, D3D12_SHADER_BYTECODE,
        D3D12_SHADER_VISIBILITY_ALL, D3D12_SHADER_VISIBILITY_PIXEL,
        D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK, D3D12_STATIC_SAMPLER_DESC,
        D3D12_STENCIL_OP_KEEP, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12SerializeRootSignature,
        ID3D12Device, ID3D12PipelineState, ID3D12RootSignature,
    },
    Dxgi::Common::DXGI_SAMPLE_DESC,
};

use crate::shaders::{RawShaderBytes, ShaderModule, ShaderTarget};

use super::resources::{PATH_MULTISAMPLE_COUNT, RENDER_TARGET_FORMAT};

/// The descriptor table slot holding the path rasterization resolve target.
pub(crate) const PATH_TEXTURE_SLOT: u32 = 0;

/// The descriptor table slot an atlas tile texture is written into per draw.
pub(crate) const ATLAS_TEXTURE_SLOT: u32 = 1;

/// The first descriptor table slot handed to a batch's instance buffer.
///
/// Each pipeline gets its own slot so a draw can set both tables without
/// rewriting the one the previous draw used.
pub(crate) const INSTANCE_SLOT_BASE: u32 = 2;

/// The number of pipelines, and therefore of instance buffer slots.
pub(crate) const PIPELINE_COUNT: u32 = 8;

/// The number of descriptors the renderer's shader-visible heap holds.
pub(crate) const DESCRIPTOR_SLOT_COUNT: u32 = INSTANCE_SLOT_BASE + PIPELINE_COUNT;

/// The root parameter index of the `b0` constant buffer view.
pub(crate) const GLOBAL_PARAMS_PARAMETER: u32 = 0;

/// The root parameter index of the `t0` texture table.
pub(crate) const TEXTURE_PARAMETER: u32 = 1;

/// The root parameter index of the `t1` instance table.
pub(crate) const INSTANCE_PARAMETER: u32 = 2;

/// The per-frame values the `b0` constant buffer carries.
///
/// The layout mirrors `GlobalParams` in `shaders.hlsl`; the trailing padding
/// keeps the buffer at a 16-byte multiple, which the HLSL packing rules expect.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct GlobalParams {
    pub(crate) gamma_ratios: [f32; 4],
    pub(crate) viewport_size: [f32; 2],
    pub(crate) grayscale_enhanced_contrast: f32,
    pub(crate) subpixel_enhanced_contrast: f32,
    pub(crate) is_bgr: u32,
    pub(crate) _pad: [u32; 3],
}

/// Which blend mode a pipeline's shaders expect.
#[derive(Clone, Copy)]
pub(crate) enum BlendMode {
    /// Source alpha over the destination, used by quads, shadows, and glyphs.
    Alpha,
    /// Coverage taken from the second render target, used by ClearType glyphs.
    Subpixel,
    /// Coverage accumulated in the alpha channel, then composited as a sprite.
    PathRasterization,
    /// The resolve target composited with straight alpha.
    PathSprite,
}

pub(crate) struct DirectX12Pipelines {
    root_signature: ID3D12RootSignature,
    shadow: PipelineState<gpui::Shadow>,
    quad: PipelineState<gpui::Quad>,
    path_rasterization: PipelineState<crate::instances::PathRasterizationSprite>,
    path_sprite: PipelineState<crate::instances::PathSprite>,
    underline: PipelineState<gpui::Underline>,
    monochrome_sprites: PipelineState<gpui::MonochromeSprite>,
    subpixel_sprites: PipelineState<gpui::SubpixelSprite>,
    polychrome_sprites: PipelineState<gpui::PolychromeSprite>,
}

impl DirectX12Pipelines {
    pub(crate) fn new(device: &ID3D12Device) -> Result<Self> {
        let root_signature = create_root_signature(device)?;
        Ok(Self {
            shadow: PipelineState::new(
                device,
                &root_signature,
                "shadow_pipeline",
                ShaderModule::Shadow,
                BlendMode::Alpha,
                1,
                INSTANCE_SLOT_BASE,
            )?,
            quad: PipelineState::new(
                device,
                &root_signature,
                "quad_pipeline",
                ShaderModule::Quad,
                BlendMode::Alpha,
                1,
                INSTANCE_SLOT_BASE + 1,
            )?,
            path_rasterization: PipelineState::new(
                device,
                &root_signature,
                "path_rasterization_pipeline",
                ShaderModule::PathRasterization,
                BlendMode::PathRasterization,
                1,
                INSTANCE_SLOT_BASE + 2,
            )?,
            path_sprite: PipelineState::new(
                device,
                &root_signature,
                "path_sprite_pipeline",
                ShaderModule::PathSprite,
                BlendMode::PathSprite,
                1,
                INSTANCE_SLOT_BASE + 3,
            )?,
            underline: PipelineState::new(
                device,
                &root_signature,
                "underline_pipeline",
                ShaderModule::Underline,
                BlendMode::Alpha,
                1,
                INSTANCE_SLOT_BASE + 4,
            )?,
            monochrome_sprites: PipelineState::new(
                device,
                &root_signature,
                "monochrome_sprite_pipeline",
                ShaderModule::MonochromeSprite,
                BlendMode::Alpha,
                1,
                INSTANCE_SLOT_BASE + 5,
            )?,
            subpixel_sprites: PipelineState::new(
                device,
                &root_signature,
                "subpixel_sprite_pipeline",
                ShaderModule::SubpixelSprite,
                BlendMode::Subpixel,
                // ClearType text uses dual-source blending: the fragment
                // shader writes `SV_Target1` as the second blend input, so only
                // one render target is bound, exactly as the D3D11 backend does.
                1,
                INSTANCE_SLOT_BASE + 6,
            )?,
            polychrome_sprites: PipelineState::new(
                device,
                &root_signature,
                "polychrome_sprite_pipeline",
                ShaderModule::PolychromeSprite,
                BlendMode::Alpha,
                1,
                INSTANCE_SLOT_BASE + 7,
            )?,
            root_signature,
        })
    }

    pub(crate) fn root_signature(&self) -> &ID3D12RootSignature {
        &self.root_signature
    }

    pub(crate) fn shadow(&self) -> &PipelineState<gpui::Shadow> {
        &self.shadow
    }

    pub(crate) fn quad(&self) -> &PipelineState<gpui::Quad> {
        &self.quad
    }

    pub(crate) fn path_rasterization(
        &self,
    ) -> &PipelineState<crate::instances::PathRasterizationSprite> {
        &self.path_rasterization
    }

    pub(crate) fn path_sprite(&self) -> &PipelineState<crate::instances::PathSprite> {
        &self.path_sprite
    }

    pub(crate) fn underline(&self) -> &PipelineState<gpui::Underline> {
        &self.underline
    }

    pub(crate) fn monochrome_sprites(&self) -> &PipelineState<gpui::MonochromeSprite> {
        &self.monochrome_sprites
    }

    pub(crate) fn subpixel_sprites(&self) -> &PipelineState<gpui::SubpixelSprite> {
        &self.subpixel_sprites
    }

    pub(crate) fn polychrome_sprites(&self) -> &PipelineState<gpui::PolychromeSprite> {
        &self.polychrome_sprites
    }
}

/// A pipeline state paired with the descriptor slot and stride of its batch.
pub(crate) struct PipelineState<T> {
    label: &'static str,
    pipeline_state: ID3D12PipelineState,
    slot: u32,
    stride: u32,
    _marker: PhantomData<fn() -> T>,
}

impl<T> PipelineState<T> {
    fn new(
        device: &ID3D12Device,
        root_signature: &ID3D12RootSignature,
        label: &'static str,
        module: ShaderModule,
        blend: BlendMode,
        render_target_count: u32,
        slot: u32,
    ) -> Result<Self> {
        let vertex = RawShaderBytes::new_sm51(module, ShaderTarget::Vertex)
            .with_context(|| format!("Compiling the {label} vertex shader"))?;
        let fragment = RawShaderBytes::new_sm51(module, ShaderTarget::Fragment)
            .with_context(|| format!("Compiling the {label} fragment shader"))?;
        let pipeline_state = create_pipeline_state(
            device,
            root_signature,
            vertex.as_bytes(),
            fragment.as_bytes(),
            blend,
            render_target_count,
        )
        .with_context(|| format!("Creating the {label} pipeline state"))?;

        Ok(Self {
            label,
            pipeline_state,
            slot,
            stride: std::mem::size_of::<T>() as u32,
            _marker: PhantomData,
        })
    }

    pub(crate) fn label(&self) -> &'static str {
        self.label
    }

    pub(crate) fn pipeline_state(&self) -> &ID3D12PipelineState {
        &self.pipeline_state
    }

    /// The descriptor slot the instance buffer view is written into.
    pub(crate) fn slot(&self) -> u32 {
        self.slot
    }

    /// The number of bytes one instance occupies in the structured buffer.
    pub(crate) fn stride(&self) -> u32 {
        self.stride
    }
}

fn create_root_signature(device: &ID3D12Device) -> Result<ID3D12RootSignature> {
    let texture_range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    };
    let instance_range = D3D12_DESCRIPTOR_RANGE {
        BaseShaderRegister: 1,
        ..texture_range
    };
    let parameters = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_CBV,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Descriptor: D3D12_ROOT_DESCRIPTOR {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &texture_range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &instance_range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
    ];
    // The D3D11 backend clamps to the edge and samples linearly; a static
    // sampler keeps the same filter without a sampler heap.
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        BorderColor: D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    };
    let description = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: parameters.len() as u32,
        pParameters: parameters.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        // No stage before the vertex shader or after the pixel shader exists,
        // so denying their root access lets the driver drop the unused slots.
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_HULL_SHADER_ROOT_ACCESS
            | D3D12_ROOT_SIGNATURE_FLAG_DENY_DOMAIN_SHADER_ROOT_ACCESS,
    };

    let mut blob: Option<ID3DBlob> = None;
    let mut error_blob: Option<ID3DBlob> = None;
    // SAFETY: the description, its parameter array, and its sampler live for the
    // whole call, and Direct3D only reads them before returning the serialized
    // blob it allocates.
    let serialized = unsafe {
        D3D12SerializeRootSignature(
            &description,
            D3D_ROOT_SIGNATURE_VERSION_1,
            &mut blob,
            Some(&mut error_blob),
        )
    };
    if let Err(error) = serialized {
        let detail = error_blob
            .map(|blob| {
                // SAFETY: a Direct3D error blob carries a NUL-terminated string
                // that stays valid while the blob is alive.
                unsafe { std::ffi::CStr::from_ptr(blob.GetBufferPointer().cast()) }
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_else(|| error.message().to_owned());
        anyhow::bail!("serializing the root signature failed: {detail}");
    }
    let blob = blob.context("Direct3D returned no serialized root signature")?;
    // SAFETY: `blob` owns `GetBufferSize` bytes at `GetBufferPointer`, and
    // `CreateRootSignature` only reads them while deserializing.
    let bytes = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
    };
    // SAFETY: the blob holds one serialized root signature, which is exactly
    // what this call deserializes for node mask zero.
    unsafe { device.CreateRootSignature(0, bytes) }.context("Creating the root signature")
}

fn create_pipeline_state(
    device: &ID3D12Device,
    root_signature: &ID3D12RootSignature,
    vertex: &[u8],
    fragment: &[u8],
    blend: BlendMode,
    render_target_count: u32,
) -> Result<ID3D12PipelineState> {
    let mut description = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: std::mem::ManuallyDrop::new(Some(root_signature.clone())),
        VS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: vertex.as_ptr().cast(),
            BytecodeLength: vertex.len(),
        },
        PS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: fragment.as_ptr().cast(),
            BytecodeLength: fragment.len(),
        },
        BlendState: blend_description(blend),
        SampleMask: u32::MAX,
        RasterizerState: rasterizer_description(),
        DepthStencilState: depth_stencil_description(),
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: render_target_count,
        // Direct3D 12 validates the sample count against the target the state
        // draws into, which Direct3D 11 left to the bound render target.
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: sample_count(blend),
            Quality: 0,
        },
        Flags: D3D12_PIPELINE_STATE_FLAG_NONE,
        ..Default::default()
    };
    for format in description
        .RTVFormats
        .iter_mut()
        .take(render_target_count as usize)
    {
        *format = RENDER_TARGET_FORMAT;
    }

    // SAFETY: the bytecode slices outlive the call, the root signature is kept
    // alive by the caller, and the remaining state is a plain aggregate.
    unsafe { device.CreateGraphicsPipelineState(&description) }
        .context("Creating a Direct3D 12 graphics pipeline state")
}

/// The sample count of the target a blend mode draws into.
///
/// Only path rasterization draws into the multisampled intermediate; every other
/// pipeline draws straight into the single-sampled back buffer.
fn sample_count(mode: BlendMode) -> u32 {
    match mode {
        BlendMode::PathRasterization => PATH_MULTISAMPLE_COUNT,
        BlendMode::Alpha | BlendMode::Subpixel | BlendMode::PathSprite => 1,
    }
}

fn rasterizer_description() -> D3D12_RASTERIZER_DESC {
    D3D12_RASTERIZER_DESC {
        FillMode: D3D12_FILL_MODE_SOLID,
        CullMode: D3D12_CULL_MODE_NONE,
        FrontCounterClockwise: false.into(),
        DepthBias: 0,
        DepthBiasClamp: 0.0,
        SlopeScaledDepthBias: 0.0,
        DepthClipEnable: true.into(),
        // Every multisampled pipeline shares one state, and the resolve pass
        // needs the sample count to match the target it renders into.
        MultisampleEnable: true.into(),
        AntialiasedLineEnable: false.into(),
        ForcedSampleCount: 0,
        ConservativeRaster: D3D12_CONSERVATIVE_RASTERIZATION_MODE_OFF,
    }
}

fn depth_stencil_description() -> D3D12_DEPTH_STENCIL_DESC {
    // GPUI paints in submission order and carries its own clip rectangles, so
    // no pipeline binds a depth or stencil buffer.
    D3D12_DEPTH_STENCIL_DESC {
        DepthEnable: false.into(),
        DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ZERO,
        DepthFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        StencilEnable: false.into(),
        StencilReadMask: 0,
        StencilWriteMask: 0,
        FrontFace: stencil_operations(),
        BackFace: stencil_operations(),
    }
}

fn stencil_operations() -> D3D12_DEPTH_STENCILOP_DESC {
    D3D12_DEPTH_STENCILOP_DESC {
        StencilFailOp: D3D12_STENCIL_OP_KEEP,
        StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
        StencilPassOp: D3D12_STENCIL_OP_KEEP,
        StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
    }
}

fn blend_description(mode: BlendMode) -> D3D12_BLEND_DESC {
    let mut description = D3D12_BLEND_DESC {
        AlphaToCoverageEnable: false.into(),
        IndependentBlendEnable: false.into(),
        ..Default::default()
    };
    description.RenderTarget[0] = match mode {
        BlendMode::Alpha => render_target_blend(
            D3D12_BLEND_SRC_ALPHA,
            D3D12_BLEND_INV_SRC_ALPHA,
            D3D12_BLEND_ONE,
            D3D12_BLEND_INV_SRC_ALPHA,
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        ),
        BlendMode::Subpixel => render_target_blend(
            D3D12_BLEND_SRC1_COLOR,
            D3D12_BLEND_INV_SRC1_COLOR,
            // Transparent subpixel-rendered text cannot be meaningfully
            // alpha-blended, so the alpha channel is left untouched.
            D3D12_BLEND_ONE,
            D3D12_BLEND_ZERO,
            (D3D12_COLOR_WRITE_ENABLE_ALL.0 & !D3D12_COLOR_WRITE_ENABLE_ALPHA.0) as u8,
        ),
        BlendMode::PathRasterization | BlendMode::PathSprite => render_target_blend(
            D3D12_BLEND_ONE,
            D3D12_BLEND_INV_SRC_ALPHA,
            D3D12_BLEND_ONE,
            D3D12_BLEND_INV_SRC_ALPHA,
            D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        ),
    };
    description
}

fn render_target_blend(
    source: D3D12_BLEND,
    destination: D3D12_BLEND,
    source_alpha: D3D12_BLEND,
    destination_alpha: D3D12_BLEND,
    write_mask: u8,
) -> D3D12_RENDER_TARGET_BLEND_DESC {
    D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        LogicOpEnable: false.into(),
        SrcBlend: source,
        DestBlend: destination,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: source_alpha,
        DestBlendAlpha: destination_alpha,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: write_mask,
    }
}

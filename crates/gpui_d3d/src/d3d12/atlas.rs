//! The Direct3D 12 sprite atlas backend.
//!
//! Direct3D 12 has no `UpdateSubresource` equivalent, so a tile upload is staged
//! in an upload-heap buffer and copied into the texture with a texture copy.
//! The copies are recorded into one command list and executed once per frame,
//! before the frame that samples them is recorded: submitting per tile would
//! stall the queue hundreds of times per frame, and one submission keeps the
//! ordering the renderer relies on.

use anyhow::{Context as _, Result};
use collections::FxHashMap;
use gpui::{
    Atlas, AtlasBackend, AtlasEpoch, AtlasFrame, AtlasKey, AtlasSnapshot, AtlasTextureDescriptor,
    AtlasTextureId, AtlasTextureKind, AtlasTile, AtlasUpload, AtlasUsage, DevicePixels,
    PlatformAtlas, Size,
};
use windows::Win32::Graphics::{
    Direct3D12::{
        D3D12_BOX, D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
        D3D12_MEMORY_POOL_UNKNOWN, D3D12_PLACED_SUBRESOURCE_FOOTPRINT, D3D12_RESOURCE_DESC,
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE,
        D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        D3D12_RESOURCE_STATES, D3D12_SUBRESOURCE_FOOTPRINT, D3D12_TEXTURE_COPY_LOCATION,
        D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_DATA_PITCH_ALIGNMENT,
        D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT, D3D12_TEXTURE_LAYOUT_UNKNOWN,
        ID3D12CommandAllocator, ID3D12CommandList, ID3D12Device, ID3D12GraphicsCommandList,
        ID3D12Resource,
    },
    Dxgi::Common::{
        DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_SAMPLE_DESC,
    },
};
use windows::core::Interface as _;

use super::{
    device::{DirectX12Devices, transition_barrier},
    upload::UploadBuffer,
};

const MAX_ATLAS_SIZE: Size<DevicePixels> = Size {
    width: DevicePixels(16384),
    height: DevicePixels(16384),
};

/// The number of bytes the staging buffer starts with.
///
/// A frame uploads a few hundred kilobytes of glyphs in the common case, so this
/// covers it without a reallocation, and the buffer grows once when a scene
/// brings more new tiles than that.
const INITIAL_STAGING_BYTES: u64 = 1024 * 1024;

pub(crate) struct DirectX12Atlas(Atlas<DirectX12AtlasTextures>);

struct DirectX12AtlasTextures {
    devices: DirectX12Devices,
    textures: FxHashMap<AtlasTextureId, DirectX12AtlasTexture>,
    commands: CopyCommands,
    staging: UploadBuffer,
    upload_calls: u64,
    uploaded_bytes: u64,
}

struct DirectX12AtlasTexture {
    resource: ID3D12Resource,
    format: DXGI_FORMAT,
    bytes_per_pixel: u32,
    /// The state the recorded commands leave the texture in.
    state: D3D12_RESOURCE_STATES,
}

/// The command list tile copies are recorded into.
struct CopyCommands {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    open: bool,
}

impl DirectX12Atlas {
    pub(crate) fn new(devices: &DirectX12Devices) -> Result<Self> {
        let textures = DirectX12AtlasTextures::new(devices)?;
        Ok(Self(Atlas::new(textures, MAX_ATLAS_SIZE)))
    }

    /// The texture backing `id`, or `None` once every tile in it has been
    /// removed. A cached view can still replay a paint whose image is gone, so
    /// callers skip such sprites instead of assuming the texture exists.
    pub(crate) fn get_texture(&self, id: AtlasTextureId) -> Option<(ID3D12Resource, DXGI_FORMAT)> {
        self.0.with_backend(|textures| {
            textures
                .textures
                .get(&id)
                .map(|texture| (texture.resource.clone(), texture.format))
        })
    }

    /// Executes the copies recorded since the previous flush.
    ///
    /// The renderer calls this before recording a frame, so every tile that
    /// frame samples is already in its texture.
    pub(crate) fn flush(&self) -> Result<()> {
        self.0
            .update_backend(|textures| textures.flush())
            .context("Uploading atlas tiles to Direct3D 12")
    }

    pub(crate) fn handle_device_lost(&self, devices: &DirectX12Devices) -> Result<()> {
        let mut failure = None;
        self.0.reset(MAX_ATLAS_SIZE, |textures| {
            if let Err(error) = textures.adopt_devices(devices) {
                failure = Some(error);
            }
        });
        match failure {
            Some(error) => Err(error.context("Recreating the Direct3D 12 atlas")),
            None => Ok(()),
        }
    }
}

/// Rejecting the recreation of the atlas is not a construction failure of the
/// renderer, so setup reports it through the same channel the uploads use.
impl DirectX12AtlasTextures {
    fn new(devices: &DirectX12Devices) -> Result<Self> {
        Ok(Self {
            devices: devices.clone(),
            textures: FxHashMap::default(),
            commands: CopyCommands::new(&devices.device)?,
            staging: UploadBuffer::new(&devices.device, INITIAL_STAGING_BYTES)?,
            upload_calls: 0,
            uploaded_bytes: 0,
        })
    }

    fn adopt_devices(&mut self, devices: &DirectX12Devices) -> Result<()> {
        self.textures.clear();
        self.devices = devices.clone();
        self.commands = CopyCommands::new(&devices.device)?;
        self.staging = UploadBuffer::new(&devices.device, INITIAL_STAGING_BYTES)?;
        Ok(())
    }

    /// Records one tile copy, flushing first when the staging buffer has no room
    /// left for it.
    fn record_copy(&mut self, upload: AtlasUpload<'_>) -> Result<()> {
        let (format, row_bytes, rows) = {
            let texture = self
                .textures
                .get(&upload.texture_id)
                .context("atlas upload refers to a missing texture")?;
            let row_bytes = upload
                .bounds
                .size
                .width
                .to_bytes(texture.bytes_per_pixel as u8) as usize;
            let rows = upload.bounds.size.height.0.max(0) as usize;
            anyhow::ensure!(
                upload.bytes.len() >= row_bytes.saturating_mul(rows),
                "Direct3D 12 atlas upload has {} bytes but the {}x{} region requires {}",
                upload.bytes.len(),
                upload.bounds.size.width.0,
                upload.bounds.size.height.0,
                row_bytes.saturating_mul(rows),
            );
            (texture.format, row_bytes, rows)
        };

        // A copy destination row starts on a pitch boundary, which is usually
        // larger than the tight row the caller hands over, so the rows are
        // gathered into the staging buffer one by one.
        let row_pitch = row_bytes.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
        let size = (row_pitch * rows) as u64;
        let (staging, offset) = self.reserve_staging(size)?;
        let region = self.staging.region(offset, size);
        for row in 0..rows {
            let source = &upload.bytes[row * row_bytes..(row + 1) * row_bytes];
            region[row * row_pitch..row * row_pitch + row_bytes].copy_from_slice(source);
        }

        if !self.commands.open {
            self.commands.begin(&self.devices.device)?;
        }
        let texture = self
            .textures
            .get_mut(&upload.texture_id)
            .context("atlas upload refers to a missing texture")?;
        if texture.state != D3D12_RESOURCE_STATE_COPY_DEST {
            let barrier = transition_barrier(
                &texture.resource,
                texture.state,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            // SAFETY: the barrier names the texture with the state the previous
            // recorded commands left it in, on the list that recorded them.
            unsafe { self.commands.list.ResourceBarrier(&[barrier]) };
            texture.state = D3D12_RESOURCE_STATE_COPY_DEST;
        }

        let destination = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(staging)),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: offset,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: format,
                        Width: upload.bounds.size.width.0 as u32,
                        Height: upload.bounds.size.height.0 as u32,
                        Depth: 1,
                        RowPitch: row_pitch as u32,
                    },
                },
            },
        };
        let source = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(texture.resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        // SAFETY: the source box lies inside the texture, the destination
        // footprint was sized for exactly that box, and both resources outlive
        // the submission this list becomes.
        unsafe {
            self.commands.list.CopyTextureRegion(
                &destination,
                0,
                0,
                0,
                &source,
                Some(&D3D12_BOX {
                    left: upload.bounds.left().0 as u32,
                    top: upload.bounds.top().0 as u32,
                    front: 0,
                    right: upload.bounds.right().0 as u32,
                    bottom: upload.bounds.bottom().0 as u32,
                    back: 1,
                }),
            );
        }

        let barrier = transition_barrier(
            &texture.resource,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        // SAFETY: the copy above left the texture in the copy destination
        // state, and the frame that samples it is recorded after the flush.
        unsafe { self.commands.list.ResourceBarrier(&[barrier]) };
        texture.state = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        Ok(())
    }

    /// The staging buffer and the offset `size` bytes were reserved at.
    ///
    /// Anything already recorded is executed first when the slice does not fit,
    /// because the buffer may only be grown or reused once the GPU is done with
    /// what it still reads.
    fn reserve_staging(&mut self, size: u64) -> Result<(ID3D12Resource, u64)> {
        let alignment = u64::from(D3D12_TEXTURE_DATA_PLACEMENT_ALIGNMENT);
        if let Ok(offset) = self.staging.reserve(size, alignment) {
            return Ok((self.staging.resource().clone(), offset));
        }
        self.flush()?;
        if let Ok(offset) = self.staging.reserve(size, alignment) {
            return Ok((self.staging.resource().clone(), offset));
        }
        let capacity = (self.staging.capacity() + size).next_power_of_two();
        log::debug!(
            "Growing the atlas staging buffer from {} to {capacity} bytes",
            self.staging.capacity()
        );
        self.staging = UploadBuffer::new(&self.devices.device, capacity)?;
        let offset = self.staging.reserve(size, alignment)?;
        Ok((self.staging.resource().clone(), offset))
    }

    fn flush(&mut self) -> Result<()> {
        if !self.commands.open {
            return Ok(());
        }
        self.commands.close()?;
        // SAFETY: the list was just closed and is submitted once.
        unsafe {
            self.devices
                .queue
                .ExecuteCommandLists(&[Some(self.commands.list.cast::<ID3D12CommandList>()?)]);
        }
        let value = self
            .devices
            .fence
            .signal(&self.devices.queue)
            .context("Signalling the atlas fence")?;
        self.devices.fence.wait(value)?;
        self.staging.reset();
        Ok(())
    }
}

impl CopyCommands {
    fn new(device: &ID3D12Device) -> Result<Self> {
        // SAFETY: the allocator outlives the list it is passed to below.
        let allocator: ID3D12CommandAllocator =
            unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
                .context("Creating the atlas command allocator")?;
        // SAFETY: the allocator outlives the list, and a null initial pipeline
        // state leaves the list in its default state.
        let list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
        }
        .context("Creating the atlas command list")?;
        // SAFETY: the allocator outlives the list, and the list is closed so the
        // first `Reset` has a closed list to reuse.
        unsafe { list.Close() }.context("Closing the atlas command list")?;
        Ok(Self {
            allocator,
            list,
            open: false,
        })
    }

    /// Reopens the list; the caller has waited for the previous submission.
    fn begin(&mut self, device: &ID3D12Device) -> Result<()> {
        let _ = device;
        // SAFETY: `flush` waits for the submission that used this allocator
        // before the list is opened again, so nothing still reads it.
        unsafe { self.allocator.Reset() }.context("Resetting the atlas command allocator")?;
        // SAFETY: the allocator is free and no pipeline state is inherited.
        unsafe { self.list.Reset(&self.allocator, None) }
            .context("Resetting the atlas command list")?;
        self.open = true;
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        // SAFETY: the list was opened by `begin` and is closed once here.
        unsafe { self.list.Close() }.context("Closing the atlas command list")?;
        self.open = false;
        Ok(())
    }
}

impl PlatformAtlas for DirectX12Atlas {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> Result<Option<(Size<DevicePixels>, std::borrow::Cow<'a, [u8]>)>>,
    ) -> Result<Option<AtlasTile>> {
        self.0.get_or_insert_with(key, build)
    }

    fn remove(&self, key: &AtlasKey) {
        self.0.remove(key);
    }

    fn begin_frame(&self) -> AtlasFrame {
        self.0.begin_frame()
    }

    fn finish_frame(&self, frame: AtlasFrame, usage: &AtlasUsage) -> AtlasEpoch {
        self.0.finish_frame(frame, usage)
    }

    fn current_epoch(&self) -> AtlasEpoch {
        self.0.current_epoch()
    }

    fn snapshot(&self) -> AtlasSnapshot {
        self.0.snapshot()
    }
}

impl AtlasBackend for DirectX12AtlasTextures {
    fn create_texture(&mut self, descriptor: AtlasTextureDescriptor) -> Result<()> {
        anyhow::ensure!(
            !self.textures.contains_key(&descriptor.texture_id),
            "atlas texture identity was reused"
        );
        let (format, bytes_per_pixel) = match descriptor.kind {
            AtlasTextureKind::Monochrome => (DXGI_FORMAT_R8_UNORM, 1),
            AtlasTextureKind::Polychrome => (DXGI_FORMAT_B8G8R8A8_UNORM, 4),
            AtlasTextureKind::Subpixel => (DXGI_FORMAT_R8G8B8A8_UNORM, 4),
        };
        let description = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(descriptor.size.width.0.max(1) as u32),
            Height: descriptor.size.height.0.max(1) as u32,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
            MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
            CreationNodeMask: 0,
            VisibleNodeMask: 0,
        };
        let mut created = None;
        // SAFETY: a texture that is only ever copied into and sampled starts in
        // the pixel shader resource state, and no clear value applies to it.
        unsafe {
            self.devices.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &description,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                None,
                &mut created,
            )
        }
        .context("Creating a Direct3D 12 atlas texture")?;
        let resource = created.context("Direct3D returned no atlas texture")?;
        self.textures.insert(
            descriptor.texture_id,
            DirectX12AtlasTexture {
                resource,
                format,
                bytes_per_pixel,
                state: D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            },
        );
        Ok(())
    }

    fn upload(&mut self, upload: AtlasUpload<'_>) -> Result<()> {
        let uploaded_bytes = upload.bytes.len();
        self.record_copy(upload)?;
        self.upload_calls = self.upload_calls.saturating_add(1);
        self.uploaded_bytes = self
            .uploaded_bytes
            .saturating_add(u64::try_from(uploaded_bytes).unwrap_or(u64::MAX));
        Ok(())
    }

    fn destroy_texture(&mut self, texture_id: AtlasTextureId) {
        self.textures.remove(&texture_id);
    }

    fn clear_textures(&mut self) {
        self.textures.clear();
    }

    fn snapshot(&self) -> AtlasSnapshot {
        AtlasSnapshot {
            upload_calls: self.upload_calls,
            uploaded_bytes: self.uploaded_bytes,
            ..AtlasSnapshot::default()
        }
    }
}

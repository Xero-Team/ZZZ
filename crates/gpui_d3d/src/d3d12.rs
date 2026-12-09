//! The Direct3D 12 backend.
//!
//! It shares the presentation and path-rasterization design of the Direct3D 11
//! backend and differs only where Direct3D 12 makes the caller manage what
//! Direct3D 11 tracked: resource states, descriptor heaps, command allocators,
//! and fence-paced frame slots.

pub(crate) mod atlas;
pub(crate) mod device;
pub(crate) mod frame;
pub(crate) mod frame_context;
pub(crate) mod pipelines;
#[cfg(any(test, feature = "test-support"))]
pub(crate) mod readback;
pub(crate) mod renderer;
pub(crate) mod resources;
pub(crate) mod upload;
pub(crate) mod views;

//! Tests for layer-shell size negotiation in `window.rs`.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::os::unix::net::UnixStream;

use wayland_client::Connection;

use super::*;

fn panel(requested: Size<Pixels>) -> WaylandLayerSurfaceState {
    // Exercise the layer role without a display server or a GPU.
    let (client, _server) = UnixStream::pair().unwrap();
    let connection = Connection::from_socket(client).unwrap();
    let surface =
        zwlr_layer_surface_v1::ZwlrLayerSurfaceV1::inert(connection.backend().downgrade());
    WaylandLayerSurfaceState::new(surface, requested)
}

#[test]
fn full_output_configures_do_not_override_panel_height() {
    let layer = panel(size(px(0.), px(38.)));
    let mut drawable = size(px(1.), px(38.));
    for (width, height) in [(2560, 1440), (1920, 38), (1920, 1080)] {
        drawable = layer.configured_size(width, height, drawable);
        assert_eq!(drawable, size(px(width as f32), px(38.)));
    }
}

#[test]
fn zero_suggestions_keep_only_the_unspecified_dimension() {
    let layer = panel(size(px(0.), px(0.)));
    let mut drawable = size(px(1.), px(1.));
    for (width, height, expected) in [
        (0, 0, size(px(1.), px(1.))),
        (0, 720, size(px(1.), px(720.))),
        (1280, 0, size(px(1280.), px(720.))),
        (0, 0, size(px(1280.), px(720.))),
    ] {
        drawable = layer.configured_size(width, height, drawable);
        assert_eq!(drawable, expected);
    }
}

#[test]
fn resize_changes_which_dimensions_the_compositor_controls() {
    let mut layer = panel(size(px(0.), px(38.)));
    let mut drawable = layer.configured_size(1280, 38, size(px(1.), px(38.)));
    layer.request_size(size(px(400.), px(0.)));
    drawable = layer.configured_size(1280, 720, drawable);
    assert_eq!(drawable, size(px(400.), px(720.)));

    layer.request_size(size(px(800.), px(56.)));
    assert_eq!(layer.configured_size(0, 0, drawable), size(px(800.), px(56.)));
}

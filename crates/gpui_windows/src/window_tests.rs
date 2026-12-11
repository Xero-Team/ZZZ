use super::{
    ClickState, WindowBorderOffset, calculate_client_rect, calculate_window_rect,
    windows_capabilities, windows_window_controls,
};
use gpui::{Bounds, DevicePixels, MouseButton, point, px, size};
use std::{cell::Cell, time::Duration};

fn border(width: i32, height: i32, left: i32, top: i32) -> WindowBorderOffset {
    WindowBorderOffset {
        width_offset: Cell::new(width),
        height_offset: Cell::new(height),
        left_offset: Cell::new(left),
        top_offset: Cell::new(top),
        caption_height: Cell::new(top),
    }
}

fn requested() -> Bounds<DevicePixels> {
    Bounds::new(
        point(DevicePixels(200), DevicePixels(150)),
        size(DevicePixels(360), DevicePixels(240)),
    )
}

#[test]
fn test_frame_sides_follow_the_real_client_offset() {
    // System title bar: the caption is all above the client area.
    assert_eq!(border(16, 39, 8, 31).sides(), (8, 31, 8, 8));
    // Frameless: the client top stays at the window top, the whole frame height is below.
    assert_eq!(border(16, 8, 8, 0).sides(), (8, 0, 8, 8));
    // Offsets outside the frame are clamped instead of producing negative sides.
    assert_eq!(border(16, 8, 20, -3).sides(), (16, 0, 0, 8));
}

#[test]
fn test_window_rect_keeps_the_requested_client_origin() {
    // (border, expected window rect as left, top, right, bottom)
    for (border, expected) in [
        (border(16, 39, 8, 31), (192, 119, 568, 398)),
        (border(16, 8, 8, 0), (192, 150, 568, 398)),
    ] {
        let rect = calculate_window_rect(requested(), &border);
        assert_eq!((rect.left, rect.top, rect.right, rect.bottom), expected);

        let client = calculate_client_rect(rect, &border, 1.0);
        assert_eq!(client.origin, point(px(200.), px(150.)));
        assert_eq!(client.size, size(px(360.), px(240.)));
    }
}

#[test]
fn capability_matrix_matches_windows_services() {
    let capabilities = windows_capabilities();
    assert!(capabilities.text_input);
    assert!(capabilities.ime_candidate_position);
    assert!(capabilities.frame_callbacks);
    assert!(capabilities.system_bell);
    assert!(capabilities.native_prompt);
    assert_eq!(
        capabilities.clipboard,
        gpui::ClipboardCapabilities::READ_WRITE
    );
    assert_eq!(capabilities.accessibility, cfg!(feature = "accessibility"));
    assert!(windows_window_controls().attention);
    assert!(!windows_window_controls().move_window);
    assert!(!windows_window_controls().resize_window);
    assert!(windows_window_controls().fullscreen);
    assert!(windows_window_controls().maximize);
    assert!(windows_window_controls().minimize);
    assert!(windows_window_controls().window_menu);
    assert_eq!(
        capabilities.window_services,
        gpui::WindowServiceCapabilities::default()
    );
}

#[test]
fn test_double_click_interval() {
    let state = ClickState::new();
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(0), DevicePixels(0))),
        1
    );
    assert_eq!(
        state.update(MouseButton::Right, point(DevicePixels(0), DevicePixels(0))),
        1
    );
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(0), DevicePixels(0))),
        1
    );
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(0), DevicePixels(0))),
        2
    );
    state
        .last_click
        .update(|it| it - Duration::from_millis(700));
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(0), DevicePixels(0))),
        1
    );
}

#[test]
fn test_double_click_spatial_tolerance() {
    let state = ClickState::new();
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(-3), DevicePixels(0))),
        1
    );
    assert_eq!(
        state.update(MouseButton::Left, point(DevicePixels(0), DevicePixels(3))),
        2
    );
    assert_eq!(
        state.update(MouseButton::Right, point(DevicePixels(3), DevicePixels(2))),
        1
    );
    assert_eq!(
        state.update(MouseButton::Right, point(DevicePixels(10), DevicePixels(0))),
        1
    );
}

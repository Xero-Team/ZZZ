use super::{ClickState, windows_capabilities, windows_window_controls};
use gpui::{DevicePixels, MouseButton, point};
use std::time::Duration;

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

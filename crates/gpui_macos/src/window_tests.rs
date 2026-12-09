//! Tests for window.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;

#[test]
fn capability_matrix_matches_macos_services() {
    let capabilities = macos_capabilities();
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
    assert!(capabilities.accessibility_settings);
    assert!(macos_window_controls().attention);
    assert!(macos_window_controls().move_window);
    assert!(!macos_window_controls().resize_window);
    assert!(macos_window_controls().fullscreen);
    assert!(macos_window_controls().maximize);
    assert!(macos_window_controls().minimize);
    assert!(macos_window_controls().window_menu);
    assert_eq!(
        capabilities.window_services,
        gpui::WindowServiceCapabilities {
            document_metadata: true,
            character_palette: true,
            simple_fullscreen: true,
            system_tabs: true,
            titlebar_actions: true,
            ..Default::default()
        }
    );
}

#[test]
fn display_id_for_screen_returns_none_for_null_screen() {
    assert_eq!(display_id_for_screen(ptr::null_mut::<AnyObject>()), None);
}

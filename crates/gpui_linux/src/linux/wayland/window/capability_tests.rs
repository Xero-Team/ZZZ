use super::*;

#[test]
fn capability_matrix_marks_compositor_gaps() {
    let capabilities = wayland_capabilities(false);
    assert!(capabilities.text_input);
    assert!(capabilities.ime_candidate_position);
    assert!(capabilities.frame_callbacks);
    assert_eq!(capabilities.accessibility, cfg!(feature = "accessibility"));
    assert!(capabilities.accessibility_settings);
    assert!(!capabilities.headless_renderer);
    assert!(!capabilities.system_bell);
    assert!(!capabilities.native_prompt);
    assert_eq!(
        capabilities.clipboard,
        gpui::ClipboardCapabilities::READ_WRITE
    );
    assert_eq!(
        capabilities.window_services,
        gpui::WindowServiceCapabilities {
            decorations: true,
            input_region: true,
            client_inset: true,
            app_id: true,
            ..Default::default()
        }
    );
}

//! Tests for the X11 size hints in `window.rs`.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;

use gpui::size;

#[test]
fn min_size_hint_is_in_device_pixels() {
    let min_size = size(px(400.), px(300.));
    assert_eq!(min_size_hint(min_size, 1.), (400, 300));
    assert_eq!(min_size_hint(min_size, 1.5), (600, 450));
    assert_eq!(min_size_hint(min_size, 2.), (800, 600));
}

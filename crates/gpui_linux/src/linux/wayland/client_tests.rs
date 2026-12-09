//! Tests for client.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use std::cell::Cell;

use super::*;

#[test]
fn ascii_ranges_map_one_to_one() {
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 1, 2), Some(1..2));
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 0, 3), Some(0..3));
}

#[test]
fn empty_range_is_a_plain_cursor() {
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 0, 0), Some(0..0));
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 3, 3), Some(3..3));
    assert_eq!(utf8_byte_range_to_utf16_range("", 0, 0), Some(0..0));
}

#[test]
fn bmp_multibyte_chars_count_as_one_utf16_unit() {
    assert_eq!(utf8_byte_range_to_utf16_range("çğ", 2, 4), Some(1..2));
    assert_eq!(utf8_byte_range_to_utf16_range("çğ", 0, 4), Some(0..2));
    assert_eq!(utf8_byte_range_to_utf16_range("日本語", 3, 6), Some(1..2));
    assert_eq!(utf8_byte_range_to_utf16_range("日本語", 0, 9), Some(0..3));
}

#[test]
fn mixed_ascii_and_multibyte_offsets_are_converted() {
    assert_eq!(utf8_byte_range_to_utf16_range("aあb", 1, 4), Some(1..2));
    assert_eq!(utf8_byte_range_to_utf16_range("aあb", 4, 5), Some(2..3));
}

#[test]
fn surrogate_pairs_count_as_two_utf16_units() {
    assert_eq!(utf8_byte_range_to_utf16_range("a😀b", 1, 5), Some(1..3));
    assert_eq!(utf8_byte_range_to_utf16_range("a😀b", 5, 6), Some(3..4));
    assert_eq!(utf8_byte_range_to_utf16_range("a😀b", 0, 6), Some(0..4));
}

#[test]
fn offset_inside_a_char_is_rejected() {
    assert_eq!(utf8_byte_range_to_utf16_range("çğ", 1, 2), None);
    assert_eq!(utf8_byte_range_to_utf16_range("日本", 1, 3), None);
    assert_eq!(utf8_byte_range_to_utf16_range("日本", 0, 2), None);
    assert_eq!(utf8_byte_range_to_utf16_range("😀", 0, 2), None);
}

#[test]
fn negative_offsets_are_rejected() {
    assert_eq!(utf8_byte_range_to_utf16_range("abc", -1, -1), None);
    assert_eq!(utf8_byte_range_to_utf16_range("abc", -1, 2), None);
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 0, -1), None);
}

#[test]
fn inverted_range_is_rejected() {
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 2, 1), None);
}

#[test]
fn out_of_bounds_offsets_are_rejected() {
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 0, 4), None);
    assert_eq!(utf8_byte_range_to_utf16_range("abc", 4, 4), None);
    assert_eq!(utf8_byte_range_to_utf16_range("", 0, 1), None);
}

#[test]
fn clamps_required_globals_to_supported_versions() {
    assert_eq!(wl_seat_version(5), 5);
    assert_eq!(wl_seat_version(12), 9);
    assert_eq!(wl_output_version(2), 2);
    assert_eq!(wl_output_version(7), 4);
}

#[derive(Clone)]
struct FakeDataOffer {
    name: &'static str,
    finished: Rc<Cell<bool>>,
    destroyed: Rc<Cell<bool>>,
}

impl FakeDataOffer {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            finished: Rc::new(Cell::new(false)),
            destroyed: Rc::new(Cell::new(false)),
        }
    }
}

impl FileDragDataOffer for FakeDataOffer {
    fn finish(&self) {
        self.finished.set(true);
    }

    fn destroy(&self) {
        self.destroyed.set(true);
    }
}

fn drag_state() -> DragState<FakeDataOffer, &'static str> {
    DragState {
        data_offer: None,
        window: None,
        position: Point::default(),
        uri_read_generation: 0,
    }
}

fn complete_drag_uri_read(
    drag: &mut DragState<FakeDataOffer, &'static str>,
    generation: u64,
    data_offer: FakeDataOffer,
    window: &'static str,
) -> Option<(&'static str, PlatformInput)> {
    drag.complete_uri_read(
        generation,
        data_offer,
        window,
        Point::default(),
        gpui::ExternalPaths(SmallVec::from_vec(vec![PathBuf::from("/tmp/file")])),
    )
}

fn record_entered(
    input: Option<(&'static str, PlatformInput)>,
    entered_windows: &mut Vec<&'static str>,
) {
    if let Some((window, PlatformInput::FileDrop(FileDropEvent::Entered { .. }))) = input {
        entered_windows.push(window);
    }
}

#[test]
fn leave_discards_pending_drag_uri_read() {
    let mut drag = drag_state();
    let data_offer = FakeDataOffer::new("A");
    let generation = drag.begin_uri_read();
    let mut entered_windows = Vec::new();

    record_entered(drag.handle_leave(), &mut entered_windows);
    record_entered(
        complete_drag_uri_read(&mut drag, generation, data_offer.clone(), "window A"),
        &mut entered_windows,
    );

    assert!(entered_windows.is_empty());
    assert!(data_offer.destroyed.get());
    assert!(drag.data_offer.is_none());
    assert!(drag.window.is_none());
}

#[test]
fn drop_then_leave_discards_pending_drag_uri_read() {
    let mut drag = drag_state();
    let data_offer = FakeDataOffer::new("A");
    let generation = drag.begin_uri_read();
    let mut entered_windows = Vec::new();

    record_entered(drag.handle_drop(), &mut entered_windows);
    assert_ne!(drag.uri_read_generation, generation);
    record_entered(drag.handle_leave(), &mut entered_windows);
    record_entered(
        complete_drag_uri_read(&mut drag, generation, data_offer.clone(), "window A"),
        &mut entered_windows,
    );

    assert!(entered_windows.is_empty());
    assert!(!data_offer.finished.get());
    assert!(data_offer.destroyed.get());
    assert!(drag.data_offer.is_none());
    assert!(drag.window.is_none());
}

#[test]
fn stale_completion_preserves_newer_drag_destination() {
    let mut drag = drag_state();
    let data_offer_a = FakeDataOffer::new("A");
    let generation_a = drag.begin_uri_read();
    let mut entered_windows = Vec::new();
    record_entered(drag.handle_leave(), &mut entered_windows);

    let data_offer_b = FakeDataOffer::new("B");
    let generation_b = drag.begin_uri_read();
    record_entered(
        complete_drag_uri_read(&mut drag, generation_b, data_offer_b.clone(), "window B"),
        &mut entered_windows,
    );
    record_entered(
        complete_drag_uri_read(&mut drag, generation_a, data_offer_a.clone(), "window A"),
        &mut entered_windows,
    );

    assert_eq!(entered_windows, ["window B"]);
    assert!(data_offer_a.destroyed.get());
    assert!(!data_offer_b.destroyed.get());
    assert_eq!(drag.data_offer.as_ref().map(|offer| offer.name), Some("B"));
    assert_eq!(drag.window, Some("window B"));
}

#[derive(Default)]
struct FakeImeCursorRectangleSink {
    cursor_rectangles: RefCell<Vec<(i32, i32, i32, i32)>>,
    commit_count: Cell<usize>,
}

impl ImeCursorRectangleSink for FakeImeCursorRectangleSink {
    fn set_ime_cursor_rectangle(&self, x: i32, y: i32, width: i32, height: i32) {
        self.cursor_rectangles
            .borrow_mut()
            .push((x, y, width, height));
    }

    fn commit_ime_state(&self) {
        self.commit_count.set(self.commit_count.get() + 1);
    }
}

fn ime_cursor_bounds(x: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(20.25)), size(px(1.0), px(18.75)))
}

#[test]
fn caches_cursor_rectangle_committed_after_done() {
    let text_input = FakeImeCursorRectangleSink::default();
    let mut last_ime_cursor_rectangle = None;
    let initial_bounds = ime_cursor_bounds(10.0);
    let updated_bounds = ime_cursor_bounds(20.0);

    update_ime_cursor_rectangle(&text_input, &mut last_ime_cursor_rectangle, initial_bounds);
    set_ime_cursor_rectangle_after_done(
        &text_input,
        &mut last_ime_cursor_rectangle,
        updated_bounds,
        true,
    );
    update_ime_cursor_rectangle(&text_input, &mut last_ime_cursor_rectangle, updated_bounds);

    assert_eq!(text_input.commit_count.get(), 2);
    assert_eq!(text_input.cursor_rectangles.borrow().len(), 2);
}

#[test]
fn skips_unchanged_cursor_rectangle_after_done() {
    let text_input = FakeImeCursorRectangleSink::default();
    let mut last_ime_cursor_rectangle = None;
    let bounds = ime_cursor_bounds(10.0);

    update_ime_cursor_rectangle(&text_input, &mut last_ime_cursor_rectangle, bounds);
    set_ime_cursor_rectangle_after_done(&text_input, &mut last_ime_cursor_rectangle, bounds, true);

    assert_eq!(text_input.commit_count.get(), 1);
    assert_eq!(text_input.cursor_rectangles.borrow().len(), 1);
}

#[test]
fn skips_cursor_rectangles_with_unchanged_protocol_coordinates() {
    let text_input = FakeImeCursorRectangleSink::default();
    let mut last_ime_cursor_rectangle = None;

    update_ime_cursor_rectangle(
        &text_input,
        &mut last_ime_cursor_rectangle,
        ime_cursor_bounds(10.25),
    );
    update_ime_cursor_rectangle(
        &text_input,
        &mut last_ime_cursor_rectangle,
        ime_cursor_bounds(10.75),
    );

    assert_eq!(text_input.commit_count.get(), 1);
    assert_eq!(
        text_input.cursor_rectangles.borrow().as_slice(),
        &[(10, 20, 1, 18)]
    );
}

//! Tests for img.rs.
//!
//! The file is named so `check file-size`, which skips `*_tests.rs`,
//! does not count it.

use super::*;
use crate::{ParentElement as _, TestAppContext, canvas, div, point, px, size};
use image::{Frame, ImageBuffer, Rgba};

const TEST_IMG_ID: &str = "test-img";

fn test_image(frame_count: usize) -> Arc<RenderImage> {
    let frame = Frame::new(ImageBuffer::from_pixel(1, 1, Rgba([0, 0, 0, 0])));
    Arc::new(RenderImage::new(SmallVec::from_iter(
        (0..frame_count).map(|_| frame.clone()),
    )))
}

fn test_image_with_size(width: u32, height: u32) -> Arc<RenderImage> {
    let frame = Frame::new(ImageBuffer::from_pixel(width, height, Rgba([0, 0, 0, 0])));
    Arc::new(RenderImage::new(SmallVec::from_elem(frame, 1)))
}

/// Overwrites the cached `frame_index` of the sibling `img` during paint.
fn seed_frame_index(frame_index: usize) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            window.with_global_id(TEST_IMG_ID.into(), |id, window| {
                window.with_element_state::<ImgState, _>(id, |state, _| {
                    let mut state = state.expect("img state should be initialized");
                    state.frame_index = frame_index;
                    ((), state)
                });
            });
        },
    )
}

#[gpui::test]
fn zero_frame_image_does_not_panic_on_paint(cx: &mut TestAppContext) {
    cx.add_empty_window()
        .draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
            img(ImageSource::Render(test_image(0))).into_any_element()
        });
}

#[gpui::test]
fn image_object_fit_cover_crops_to_element_bounds(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();
    let image = test_image_with_size(200, 100);
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(image.clone()))
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    });
    let full_tile = window.update(|window, _| {
        window
            .interaction
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("fill image should paint a sprite")
            .tile
    });

    window.draw(point(px(10.), px(20.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(image))
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    });

    let (rendered_bounds, rendered_tile, scale_factor) = window.update(|window, _| {
        let sprite = window
            .interaction
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("cover image should paint a sprite");
        (sprite.bounds, sprite.tile, window.scale_factor())
    });
    assert_eq!(
        rendered_bounds,
        Bounds {
            origin: point(px(10.).scale(scale_factor), px(20.).scale(scale_factor)),
            size: size(px(100.).scale(scale_factor), px(100.).scale(scale_factor)),
        }
    );
    assert_eq!(
        (
            rendered_tile.bounds.origin.x.0 - full_tile.bounds.origin.x.0,
            rendered_tile.bounds.origin.y.0 - full_tile.bounds.origin.y.0,
            rendered_tile.bounds.size.width.0,
            rendered_tile.bounds.size.height.0,
        ),
        (50, 0, 100, 100),
    );
    assert_eq!(rendered_tile.texture_id, full_tile.texture_id);
    assert_eq!(rendered_tile.tile_id, full_tile.tile_id);
    assert_eq!(rendered_tile.padding, full_tile.padding);
    assert_eq!(rendered_tile.padding, 1);
}

#[gpui::test]
fn explicit_aspect_ratio_is_not_overridden_by_intrinsic_ratio(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();

    // A portrait image in a square container
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        div()
            .size(px(100.))
            .overflow_hidden()
            .child(
                img(ImageSource::Render(test_image_with_size(100, 200)))
                    .size_full()
                    .aspect_square()
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    });

    let (rendered_bounds, scale_factor) = window.update(|window, _| {
        let sprite = window
            .interaction
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("contained image should paint a sprite");
        (sprite.bounds, window.scale_factor())
    });

    // The element stays 100x100, so the image is letterboxed horizontally
    assert_eq!(
        rendered_bounds,
        Bounds {
            origin: point(px(25.).scale(scale_factor), px(0.).scale(scale_factor)),
            size: size(px(50.).scale(scale_factor), px(100.).scale(scale_factor)),
        }
    );
}

#[gpui::test]
fn image_object_fit_cover_clamps_corner_radii_to_visible_bounds(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(test_image_with_size(200, 100)))
            .size_full()
            .rounded(px(100.))
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    });

    let (corner_radius, expected_corner_radius) = window.update(|window, _| {
        (
            window
                .interaction
                .rendered_frame
                .scene
                .polychrome_sprites
                .last()
                .map(|sprite| sprite.corner_radii.top_left),
            px(50.).scale(window.scale_factor()),
        )
    });
    assert_eq!(corner_radius, Some(expected_corner_radius));
}

#[gpui::test]
fn stale_frame_index_is_clamped_when_image_changes(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();

    // Assert that a cached frame_index from a previous multi-frame image
    // does not cause an out-of-bounds panic when the image is replaced
    // with one that has fewer frames.
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        div()
            .child(img(ImageSource::Render(test_image(5))).id(TEST_IMG_ID))
            .child(seed_frame_index(4))
            .into_any_element()
    });
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(test_image(1)))
            .id(TEST_IMG_ID)
            .into_any_element()
    });
}

const CRATE_MANIFEST_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");

fn io_error_kind(result: Result<Vec<u8>, ImageCacheError>) -> io::ErrorKind {
    match result {
        Err(ImageCacheError::Io(error)) => error.kind(),
        other => panic!("expected an IO error, got {other:?}"),
    }
}

#[test]
fn local_image_within_limit_is_read() {
    let path = Path::new(CRATE_MANIFEST_PATH);
    let length = fs::metadata(path).expect("manifest should exist").len();
    let bytes = read_local_image(path, length).expect("file at the limit should be read");
    assert_eq!(bytes.len() as u64, length);
}

#[test]
fn local_image_over_limit_is_rejected() {
    let path = Path::new(CRATE_MANIFEST_PATH);
    let length = fs::metadata(path).expect("manifest should exist").len();
    assert_eq!(
        io_error_kind(read_local_image(path, length - 1)),
        io::ErrorKind::FileTooLarge
    );
}

struct UnreadableReader;

impl io::Read for UnreadableReader {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        panic!("reader should not be read")
    }
}

#[test]
fn local_read_stops_one_byte_past_the_limit() {
    let at_limit = io::Cursor::new(vec![0; 16]);
    let bytes = read_at_most(at_limit, 16, 0).expect("read should succeed");
    assert_eq!(bytes.map(|bytes| bytes.len()), Some(16));

    let over_limit = io::Cursor::new(vec![0; 17]).chain(UnreadableReader);
    let bytes = read_at_most(over_limit, 16, 0).expect("read should succeed");
    assert!(bytes.is_none());
}

#[test]
fn local_image_must_be_a_regular_file() {
    assert_eq!(
        io_error_kind(read_local_image(
            Path::new(env!("CARGO_MANIFEST_DIR")),
            MAX_LOCAL_IMAGE_BYTES
        )),
        io::ErrorKind::InvalidInput
    );

    #[cfg(unix)]
    assert_eq!(
        io_error_kind(read_local_image(
            Path::new("/dev/zero"),
            MAX_LOCAL_IMAGE_BYTES
        )),
        io::ErrorKind::InvalidInput
    );
}

#[cfg(not(target_family = "wasm"))]
mod remote {
    use super::*;
    use futures::{AsyncRead, executor::block_on};
    use http_client::{FakeHttpClient, RequestTimeout, Response};
    use std::{pin::Pin, task::Poll};

    fn test_uri() -> SharedUri {
        SharedUri::from("https://example.com/image.png")
    }

    fn client_with_response(
        status: u16,
        content_length: Option<u64>,
        body: impl Fn() -> AsyncBody + Send + Sync + 'static,
    ) -> Arc<dyn HttpClient> {
        let body = Arc::new(body);
        FakeHttpClient::create(move |_| {
            let body = body.clone();
            async move {
                let mut response = Response::builder().status(status);
                if let Some(content_length) = content_length {
                    response = response.header(CONTENT_LENGTH, content_length);
                }
                Ok(response.body(body())?)
            }
        })
    }

    fn assert_too_large(result: Result<Vec<u8>, ImageCacheError>) {
        match result {
            Err(ImageCacheError::Other(error)) => {
                assert!(error.to_string().contains("exceeds the limit"), "{error}")
            }
            other => panic!("expected a size limit error, got {other:?}"),
        }
    }

    struct UnreadableBody;

    impl AsyncRead for UnreadableBody {
        fn poll_read(
            self: Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
            _: &mut [u8],
        ) -> Poll<io::Result<usize>> {
            panic!("body should not be read")
        }
    }

    /// A body that panics if read past `prefix`. A broken read cap then fails the test
    /// instead of exhausting memory.
    fn prefix_then_unreadable(prefix: Vec<u8>) -> AsyncBody {
        AsyncBody::from_reader(futures::AsyncReadExt::chain(
            futures::io::Cursor::new(prefix),
            UnreadableBody,
        ))
    }

    #[test]
    fn reading_stops_one_byte_past_the_limit() {
        let client = client_with_response(200, None, || prefix_then_unreadable(vec![0; 1025]));
        assert_too_large(block_on(fetch_remote_image(client, &test_uri(), 1024)));
    }

    #[test]
    fn body_at_limit_is_accepted() {
        let limit = 16;
        let client = client_with_response(200, None, move || {
            AsyncBody::from_reader(futures::io::Cursor::new(vec![0; limit]))
        });
        let body = block_on(fetch_remote_image(client, &test_uri(), limit as u64))
            .expect("body at the limit should be accepted");
        assert_eq!(body.len(), limit);
    }

    #[test]
    fn oversized_content_length_is_rejected_before_reading() {
        let client =
            client_with_response(200, Some(1025), || AsyncBody::from_reader(UnreadableBody));
        assert_too_large(block_on(fetch_remote_image(client, &test_uri(), 1024)));
    }

    #[test]
    fn failure_status_reports_first_line_of_body() {
        let client = client_with_response(404, None, || {
            AsyncBody::from(b"not found\nmore details".as_slice())
        });
        match block_on(fetch_remote_image(client, &test_uri(), 1024)) {
            Err(ImageCacheError::BadStatus { uri, status, body }) => {
                assert_eq!(uri, test_uri());
                assert_eq!(status.as_u16(), 404);
                assert_eq!(body, "not found");
            }
            other => panic!("expected a bad status error, got {other:?}"),
        }

        let client = client_with_response(500, None, || {
            prefix_then_unreadable(vec![b'a'; MAX_ERROR_BODY_BYTES as usize])
        });
        match block_on(fetch_remote_image(client, &test_uri(), 1024)) {
            Err(ImageCacheError::BadStatus { status, body, .. }) => {
                assert_eq!(status.as_u16(), 500);
                assert_eq!(body.len() as u64, MAX_ERROR_BODY_BYTES);
            }
            other => panic!("expected a bad status error, got {other:?}"),
        }
    }

    #[test]
    fn remote_image_request_has_timeout() {
        let timeout = Arc::new(std::sync::Mutex::new(None));
        let client = FakeHttpClient::create({
            let timeout = timeout.clone();
            move |request| {
                *timeout.lock().unwrap() = request.extensions().get::<RequestTimeout>().cloned();
                async {
                    Ok(Response::builder()
                        .status(200)
                        .body(AsyncBody::from(vec![0]))?)
                }
            }
        });
        block_on(fetch_remote_image(client, &test_uri(), 1024)).unwrap();
        assert_eq!(
            *timeout.lock().unwrap(),
            Some(RequestTimeout(REMOTE_IMAGE_TIMEOUT))
        );
    }
}

use super::add_rounded_rect;
use gpui::{Bounds, Corners, Pixels, point, px, size};

fn rectangles(area: Bounds<i32>, radii: Corners<Pixels>) -> Vec<(i32, i32, i32, i32)> {
    let mut rectangles = Vec::new();
    add_rounded_rect(area, radii, |x, y, width, height| {
        rectangles.push((x, y, width, height));
    });
    rectangles
}

#[test]
fn square_corners() {
    let area = Bounds::new(point(10, 20), size(8, 8));
    assert_eq!(rectangles(area, Corners::default()), vec![(10, 20, 8, 8)]);
}

#[test]
fn independent_corners() {
    let area = Bounds::new(point(10, 20), size(8, 8));
    let radii = Corners {
        top_left: px(4.0),
        top_right: px(0.0),
        bottom_left: px(0.0),
        bottom_right: px(4.0),
    };
    assert_eq!(
        rectangles(area, radii),
        vec![
            (12, 20, 6, 1),
            (11, 21, 7, 1),
            (10, 22, 8, 1),
            (10, 23, 8, 1),
            (10, 27, 6, 1),
            (10, 26, 7, 1),
            (10, 25, 8, 1),
            (10, 24, 8, 1),
        ]
    );
}

#[test]
fn clamps_radii() {
    let area = Bounds::new(point(10, 20), size(10, 6));
    assert_eq!(
        rectangles(area, Corners::all(px(100.0))),
        rectangles(area, Corners::all(px(3.0)))
    );
    assert_eq!(
        rectangles(area, Corners::all(px(-1.0))),
        rectangles(area, Corners::default())
    );
}

#[test]
fn empty_area() {
    for dimensions in [size(0, 10), size(10, 0), size(-1, 10), size(10, -1)] {
        let area = Bounds::new(point(10, 20), dimensions);
        assert!(rectangles(area, Corners::all(px(4.0))).is_empty());
    }
}

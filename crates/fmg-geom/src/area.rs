//! Polygon area via the shoelace formula.

use delaunator::Point;

/// Shoelace formula; positive when the ring winds counter-clockwise in
/// standard math orientation, negative on screen (y-down) polygons.
#[must_use]
pub fn polygon_area(points: &[Point]) -> f64 {
    let mut area = 0.0;
    for window in points.windows(2) {
        area += window[0].x * window[1].y - window[1].x * window[0].y;
    }
    if let (Some(last), Some(first)) = (points.last(), points.first()) {
        area += last.x * first.y - first.x * last.y;
    }
    area * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn unit_square_area_is_one() {
        let square = [
            point(0.0, 0.0),
            point(1.0, 0.0),
            point(1.0, 1.0),
            point(0.0, 1.0),
        ];
        assert!((polygon_area(&square) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn winding_flips_sign() {
        let ccw = [
            point(0.0, 0.0),
            point(1.0, 0.0),
            point(1.0, 1.0),
            point(0.0, 1.0),
        ];
        let mut cw = ccw.clone();
        cw.reverse();
        assert!((polygon_area(&ccw) + polygon_area(&cw)).abs() < 1e-12);
    }
}

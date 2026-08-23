//! Sutherland–Hodgman polygon clipping.

use delaunator::Point;

/// Clip one edge of a polygon against the halfplane `distance(p) >= 0`.
///
/// Shared by every rect pass in [`clip_polygon_to_rect`]; kept public for
/// callers clipping against arbitrary convex halfplanes.
pub fn clip_line(
    polygon: &[Point],
    distance: impl Fn(&Point) -> f64,
    intersect: impl Fn(&Point, &Point) -> Point,
) -> Vec<Point> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let mut output = Vec::with_capacity(polygon.len() + 1);
    let mut previous_index = polygon.len() - 1;
    for current_index in 0..polygon.len() {
        let previous = &polygon[previous_index];
        let current = &polygon[current_index];
        let previous_side = distance(previous) >= 0.0;
        let current_side = distance(current) >= 0.0;
        if current_side {
            if !previous_side {
                output.push(intersect(previous, current));
            }
            output.push(current.clone());
        } else if previous_side {
            output.push(intersect(previous, current));
        }
        previous_index = current_index;
    }
    output
}

/// Clip a polygon to the rectangle `[0,w] × [0,h]` (Sutherland–Hodgman,
/// one rect edge at a time). Polygons with fewer than three vertices are
/// returned unchanged.
#[must_use]
pub fn clip_polygon_to_rect(polygon: &[Point], width: f64, height: f64) -> Vec<Point> {
    if polygon.len() < 3 {
        return polygon.to_vec();
    }

    let mut clipped = polygon.to_vec();
    // Left edge: keep x >= 0.
    clipped = clip_line(
        &clipped,
        |p| p.x,
        |a, b| {
            let t = a.x / (a.x - b.x);
            Point {
                x: 0.0,
                y: a.y + t * (b.y - a.y),
            }
        },
    );
    // Right edge: keep x <= width -> signed distance width - x.
    clipped = clip_line(
        &clipped,
        |p| width - p.x,
        |a, b| {
            let t = (width - a.x) / (b.x - a.x);
            Point {
                x: width,
                y: a.y + t * (b.y - a.y),
            }
        },
    );
    // Top edge: keep y >= 0.
    clipped = clip_line(
        &clipped,
        |p| p.y,
        |a, b| {
            let t = a.y / (a.y - b.y);
            Point {
                x: a.x + t * (b.x - a.x),
                y: 0.0,
            }
        },
    );
    // Bottom edge: keep y <= height.
    clipped = clip_line(
        &clipped,
        |p| height - p.y,
        |a, b| {
            let t = (height - a.y) / (b.y - a.y);
            Point {
                x: a.x + t * (b.x - a.x),
                y: height,
            }
        },
    );
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn interior_polygon_passes_through_unchanged() {
        let square = [
            point(1.0, 1.0),
            point(3.0, 1.0),
            point(3.0, 3.0),
            point(1.0, 3.0),
        ];
        let clipped = clip_polygon_to_rect(&square, 8.0, 6.0);
        assert_eq!(clipped.len(), 4);
    }

    #[test]
    fn straddling_square_is_trimmed_at_right_edge() {
        // Square from x=6..10 against an x<=8 map: right side cut at 8.
        let straddling = [
            point(6.0, 1.0),
            point(10.0, 1.0),
            point(10.0, 3.0),
            point(6.0, 3.0),
        ];
        let clipped = clip_polygon_to_rect(&straddling, 8.0, 6.0);
        assert!(clipped.iter().all(|p| p.x <= 8.0));
        assert!(clipped.iter().any(|p| (p.x - 8.0).abs() < f64::EPSILON));
    }

    #[test]
    fn fully_outside_polygon_disappears() {
        let outside = [
            point(9.0, 9.0),
            point(12.0, 9.0),
            point(12.0, 12.0),
            point(9.0, 12.0),
        ];
        let clipped = clip_polygon_to_rect(&outside, 8.0, 6.0);
        assert!(clipped.is_empty());
    }

    #[test]
    fn degenerate_polygons_pass_through() {
        let line = [point(1.0, 1.0), point(2.0, 2.0)];
        assert_eq!(clip_polygon_to_rect(&line, 8.0, 6.0).len(), 2);
        assert_eq!(clip_polygon_to_rect(&[], 8.0, 6.0).len(), 0);
    }
}

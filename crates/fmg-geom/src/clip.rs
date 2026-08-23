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
    secure: bool,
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
                if secure {
                    output.push(intersect(previous, current));
                }
            }
            output.push(current.clone());
        } else if previous_side {
            output.push(intersect(previous, current));
            if secure {
                output.push(intersect(previous, current));
            }
        }
        previous_index = current_index;
    }
    output
}

/// Sutherland–Hodgman rect clipping, matching the JS `polygonclip`
/// (lineclip.min.js `ln`): passes run in bit order Left(1), Right(2),
/// Bottom(4), Top(8); when `secure` is set each crossing point is pushed
/// twice (JS `secure=1`, used to close SVG strokes at crossings).
///
/// Polygons with fewer than three vertices are returned unchanged.
#[must_use]
pub fn clip_polygon_to_rect_secure(
    polygon: &[Point],
    width: f64,
    height: f64,
    secure: bool,
) -> Vec<Point> {
    if polygon.len() < 3 {
        return polygon.to_vec();
    }

    let mut clipped = polygon.to_vec();
    // Bit 1: Left edge (keep x >= bbox.x0 = 0).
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
        secure,
    );
    // Bit 2: Right edge (keep x <= width).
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
        secure,
    );
    // Bit 4: Bottom edge (keep y <= height).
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
        secure,
    );
    // Bit 8: Top edge (keep y >= 0).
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
        secure,
    );
    clipped
}

/// Clip a closed polygon to the map rectangle (non-secure mode).
#[must_use]
pub fn clip_polygon_to_rect(polygon: &[Point], width: f64, height: f64) -> Vec<Point> {
    clip_polygon_to_rect_secure(polygon, width, height, false)
}

/// Cohen–Sutherland polyline clipping (JS lineclip.min.js `lineclip`).
///
/// Clips an OPEN polyline against the rect and returns the resulting
/// pieces as separate rings. Matches the JS entry point used by
/// resample.js for sea routes.
#[must_use]
pub fn clip_line_string(points: &[Point], width: f64, height: f64) -> Vec<Vec<Point>> {
    if points.is_empty() {
        return Vec::new();
    }

    let code = |p: &Point| -> u8 {
        let mut c = 0_u8;
        if p.x < 0.0 {
            c |= 1;
        } else if p.x > width {
            c |= 2;
        }
        if p.y < 0.0 {
            c |= 4;
        } else if p.y > height {
            c |= 8;
        }
        c
    };

    // Move the outside endpoint of a segment onto its boundary crossing
    // (lineclip's `intersect(i, u, code, bbox)` reassignment).
    let move_in = |a: &Point, b: &Point, out_code: u8| -> Point {
        match out_code {
            8 => Point {
                x: a.x + (b.x - a.x) * (height - a.y) / (b.y - a.y),
                y: height,
            },
            4 => Point {
                x: a.x + (b.x - a.x) * (0.0 - a.y) / (b.y - a.y),
                y: 0.0,
            },
            2 => Point {
                x: width,
                y: a.y + (b.y - a.y) * (width - a.x) / (b.x - a.x),
            },
            _ => Point {
                x: 0.0,
                y: a.y + (b.y - a.y) * (0.0 - a.x) / (b.x - a.x),
            },
        }
    };

    let mut rings: Vec<Vec<Point>> = Vec::new();
    let mut ring: Vec<Point> = Vec::new();
    let len = points.len();

    let mut code_a = code(&points[0]);
    for i in 1..len {
        let mut a = points[i - 1].clone();
        let mut b = points[i].clone();
        let start_code_b = code(&b);
        let mut ca = code_a;
        let mut cb = start_code_b;

        loop {
            if ca | cb == 0 {
                ring.push(a.clone());
                if cb != ca {
                    ring.push(b.clone());
                    if i < len - 1 {
                        rings.push(std::mem::take(&mut ring));
                    }
                } else if i == len - 1 {
                    ring.push(b.clone());
                }
                break;
            }
            if ca & cb != 0 {
                break;
            }
            if ca != 0 {
                a = move_in(&a, &b, ca);
                ca = code(&a);
            } else {
                b = move_in(&a, &b, cb);
                cb = code(&b);
            }
        }

        code_a = start_code_b;
    }

    if !ring.is_empty() {
        rings.push(ring);
    }
    rings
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
    fn secure_mode_duplicates_crossings_for_closed_strokes() {
        let straddling = [
            point(6.0, 1.0),
            point(10.0, 1.0),
            point(10.0, 3.0),
            point(6.0, 3.0),
        ];
        let plain = clip_polygon_to_rect(&straddling, 8.0, 6.0);
        let secure = clip_polygon_to_rect_secure(&straddling, 8.0, 6.0, true);
        assert!(
            secure.len() > plain.len(),
            "secure must duplicate crossings"
        );
        assert!(plain
            .iter()
            .chain(secure.iter())
            .all(|p| p.x <= 8.0 && p.y <= 6.0));
    }

    #[test]
    fn pass_order_keeps_result_inside_bounds_on_double_edge_crossing() {
        // Polygon poking past BOTH the left edge and the bottom edge:
        // pass order (L,R,B,T per JS bit order) changes which corner
        // vertices survive, but the result must stay within bounds.
        let corner = [
            point(-2.0, 4.0),
            point(2.0, 4.0),
            point(2.0, 9.0),
            point(-2.0, 9.0),
        ];
        let clipped = clip_polygon_to_rect(&corner, 8.0, 6.0);
        assert!(clipped
            .iter()
            .all(|p| p.x >= 0.0 && p.y >= 0.0 && p.x <= 8.0 && p.y <= 6.0));
        assert!(!clipped.is_empty());
    }

    #[test]
    fn line_string_split_into_rings_by_map_edges() {
        // Polyline starting outside on the left, crossing in, then exiting
        // through the top edge.
        let route = [point(-3.0, 3.0), point(4.0, 3.0), point(7.5, 12.0)];
        let rings = clip_line_string(&route, 8.0, 6.0);
        assert_eq!(rings.len(), 1, "one continuous inside piece expected");
        assert!(rings[0]
            .iter()
            .all(|p| p.x >= 0.0 && p.x <= 8.0 && p.y >= 0.0 && p.y <= 6.0));
        assert!(rings[0].len() >= 2);
    }

    #[test]
    fn line_string_fully_outside_yields_nothing() {
        let route = [point(-9.0, -1.0), point(-4.0, 20.0)];
        assert!(clip_line_string(&route, 8.0, 6.0).is_empty());
    }

    #[test]
    fn degenerate_polygons_pass_through() {
        let line = [point(1.0, 1.0), point(2.0, 2.0)];
        assert_eq!(clip_polygon_to_rect(&line, 8.0, 6.0).len(), 2);
        assert_eq!(clip_polygon_to_rect(&[], 8.0, 6.0).len(), 0);
    }
}

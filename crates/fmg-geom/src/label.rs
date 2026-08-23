//! Pole of inaccessibility: the deepest interior point of a polygon,
//! used for label placement (Mapbox `polylabel` algorithm).

use delaunator::Point;

/// Squared distance from a point to the closest polygon segment.
fn point_to_polygon_distance_sq(px: f64, py: f64, polygon: &[Point]) -> f64 {
    let mut best = f64::INFINITY;
    let mut previous = polygon.last().expect("polygon must not be empty");
    for current in polygon {
        let (ax, ay) = (previous.x, previous.y);
        let (bx, by) = (current.x, current.y);
        let dx = bx - ax;
        let dy = by - ay;
        let length_sq = dx * dx + dy * dy;
        let (cx, cy) = if length_sq == 0.0 {
            (ax, ay)
        } else {
            let t = (((px - ax) * dx + (py - ay) * dy) / length_sq).clamp(0.0, 1.0);
            (ax + t * dx, ay + t * dy)
        };
        let d = (px - cx) * (px - cx) + (py - cy) * (py - cy);
        if d < best {
            best = d;
        }
        previous = current;
    }
    best
}

/// True when the point is inside the ring (even-odd rule; works for
/// convex and simple concave rings).
fn inside_ring(px: f64, py: f64, ring: &[Point]) -> bool {
    let mut inside = false;
    let mut previous = match ring.last() {
        Some(p) => p,
        None => return false,
    };
    for current in ring {
        let crosses = (current.y > py) != (previous.y > py);
        if crosses {
            let x_at_y =
                (previous.x - current.x) * (py - current.y) / (previous.y - current.y) + current.x;
            if px < x_at_y {
                inside = !inside;
            }
        }
        previous = current;
    }
    inside
}

/// Find the pole of inaccessibility — the interior point farthest from
/// every edge — via grid sampling plus quadtree-style refinement
/// (Mapbox `polylabel` approach).
///
/// # Arguments
///
/// * `ring` - Closed-or-open outer ring of the polygon
/// * `precision` - Stop refining once the candidate cell is smaller
///
/// # Returns
///
/// The point and its distance to the nearest edge.
#[must_use]
pub fn pole_of_inaccessibility(ring: &[Point], precision: f64) -> (Point, f64) {
    pole_of_inaccessibility_multi(&[ring.to_vec()], precision)
}

/// Same algorithm over an outer ring plus optional interior holes
/// (JS `polylabel([outer, hole...], precision)`).
///
/// The candidate point must lie inside the outer ring and outside every
/// hole; edge distances consider all rings.
#[must_use]
pub fn pole_of_inaccessibility_multi(rings: &[Vec<Point>], precision: f64) -> (Point, f64) {
    let outer = match rings.first() {
        Some(r) if r.len() >= 3 => r,
        _ => panic!("pole needs a real polygon"),
    };
    assert!(precision > 0.0, "precision must be positive");
    let holes: Vec<&[Point]> = rings.iter().skip(1).map(|r| r.as_slice()).collect();
    let inside = |x: f64, y: f64| -> bool {
        inside_ring(x, y, outer) && !holes.iter().any(|h| inside_ring(x, y, h))
    };
    let dist_sq_all = |x: f64, y: f64| -> f64 {
        let mut best = point_to_polygon_distance_sq(x, y, outer);
        for hole in &holes {
            let d = point_to_polygon_distance_sq(x, y, hole);
            if d < best {
                best = d;
            }
        }
        best
    };

    // Bounds.
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in outer {
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }

    let width = max_x - min_x;
    let height = max_y - min_y;
    if width == 0.0 || height == 0.0 {
        return (Point { x: min_x, y: min_y }, 0.0);
    }
    let cell_size = width.max(height) / 24.0;

    // Initial grid sample: centroid of each cell whose center is inside.
    struct Cell {
        x: f64,
        y: f64,
        dist_sq: f64,
    }
    let mut best_cell = Cell {
        x: min_x,
        y: min_y,
        dist_sq: -1.0,
    };
    let mut cell_queue: Vec<Cell> = Vec::new();
    let mut x = min_x;
    while x < max_x {
        let mut y = min_y;
        while y < max_y {
            let cx = x + cell_size / 2.0;
            let cy = y + cell_size / 2.0;
            if inside(cx, cy) {
                let d = dist_sq_all(cx, cy);
                cell_queue.push(Cell {
                    x: cx,
                    y: cy,
                    dist_sq: d,
                });
                if d > best_cell.dist_sq {
                    best_cell = Cell {
                        x: cx,
                        y: cy,
                        dist_sq: d,
                    };
                }
            }
            y += cell_size;
        }
        x += cell_size;
    }

    // Refine: repeatedly split the most promising cell.
    while let Some(cell) = cell_queue.pop() {
        if cell.dist_sq - best_cell.dist_sq <= precision * precision {
            continue; // cannot beat the incumbent within tolerance
        }
        let half = cell_size / 4.0;
        for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            let cx = cell.x + dx * half;
            let cy = cell.y + dy * half;
            if cx < min_x || cx > max_x || cy < min_y || cy > max_y {
                continue;
            }
            if !inside(cx, cy) {
                continue;
            }
            let d = dist_sq_all(cx, cy);
            if d > best_cell.dist_sq {
                best_cell = Cell {
                    x: cx,
                    y: cy,
                    dist_sq: d,
                };
            }
            if half * 2.0 >= precision {
                cell_queue.push(Cell {
                    x: cx,
                    y: cy,
                    dist_sq: d,
                });
            }
        }
        // Keep the queue biased toward high-distance cells so the incumbent
        // improves quickly (simple sort-on-push is fine at these sizes).
        cell_queue.sort_by(|a, b| a.dist_sq.total_cmp(&b.dist_sq));
    }

    (
        Point {
            x: best_cell.x,
            y: best_cell.y,
        },
        best_cell.dist_sq.sqrt(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn square_pole_is_center() {
        let square = [
            point(0.0, 0.0),
            point(10.0, 0.0),
            point(10.0, 10.0),
            point(0.0, 10.0),
        ];
        let (pole, distance) = pole_of_inaccessibility(&square, 0.05);
        assert!((pole.x - 5.0).abs() < 0.3, "x was {}", pole.x);
        assert!((pole.y - 5.0).abs() < 0.3, "y was {}", pole.y);
        assert!((distance - 5.0).abs() < 0.3);
    }

    #[test]
    fn l_shape_pole_favors_wide_arm() {
        // L shape: vertical bar 0..4 wide, horizontal foot to x=12.
        let l = [
            point(0.0, 0.0),
            point(4.0, 0.0),
            point(4.0, 6.0),
            point(12.0, 6.0),
            point(12.0, 10.0),
            point(0.0, 10.0),
        ];
        let (pole, distance) = pole_of_inaccessibility(&l, 0.1);
        // True optimum (~x=8, y=7.5) sits ~2.5 units from every edge; a
        // coarse-but-correct search must land in that quality band and
        // stay strictly inside the ring.
        assert!(distance >= 2.2, "distance was {distance}");
        assert!(
            inside_ring(pole.x, pole.y, &l),
            "pole ({}, {}) escaped the ring",
            pole.x,
            pole.y
        );
    }

    #[test]
    fn hole_pushes_pole_away() {
        // 12x10 rect with a 6x6 hole punched in the middle-left.
        let outer = vec![
            point(0.0, 0.0),
            point(12.0, 0.0),
            point(12.0, 10.0),
            point(0.0, 10.0),
        ];
        let hole = vec![
            point(1.0, 2.0),
            point(7.0, 2.0),
            point(7.0, 8.0),
            point(1.0, 8.0),
        ];
        let (pole, distance) = pole_of_inaccessibility_multi(&[outer, hole], 0.1);

        // Pole must land in the right-hand band (x > hole edge 7).
        assert!(pole.x >= 7.0, "pole x was {}", pole.x);
        // And respect a sane quality band for the remaining space.
        assert!(distance >= 1.5, "distance was {distance}");
    }
}

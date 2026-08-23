//! Douglas–Peucker polyline simplification.

use delaunator::Point;

/// Squared perpendicular distance from `p` to the segment `a`–`b`.
fn segment_distance_sq(p: &Point, a: &Point, b: &Point) -> f64 {
    let (ax, ay) = (a.x, a.y);
    let (bx, by) = (b.x, b.y);
    let (px, py) = (p.x, p.y);
    let dx = bx - ax;
    let dy = by - ay;
    let length_sq = dx * dx + dy * dy;

    if length_sq == 0.0 {
        // Degenerate segment: plain distance to the single point.
        return (px - ax) * (px - ax) + (py - ay) * (py - ay);
    }

    // Project and clamp to the segment.
    let t = (((px - ax) * dx + (py - ay) * dy) / length_sq).clamp(0.0, 1.0);
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    (px - cx) * (px - cx) + (py - cy) * (py - cy)
}

/// Simplify a polyline with Douglas–Peucker at `tolerance` (max deviation).
///
/// First and last points are always kept. Iterative stack version — no
/// recursion-depth limits on long coastlines.
#[must_use]
pub fn simplify(points: &[Point], tolerance: f64) -> Vec<Point> {
    if points.len() <= 2 {
        return points.to_vec();
    }

    let tolerance_sq = tolerance * tolerance;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;

    // Stack of (start, end) index ranges still to process.
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let mut max_distance_sq = -1.0_f64;
        let mut max_index = start;
        for i in start + 1..end {
            let d = segment_distance_sq(&points[i], &points[start], &points[end]);
            if d > max_distance_sq {
                max_distance_sq = d;
                max_index = i;
            }
        }
        if max_distance_sq > tolerance_sq {
            keep[max_index] = true;
            stack.push((start, max_index));
            stack.push((max_index, end));
        }
    }

    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| if k { Some(p.clone()) } else { None })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn straight_line_collapses_to_endpoints() {
        let line: Vec<Point> = (0..=10)
            .map(|i| point(i as f64, (i as f64) * 0.5))
            .collect();
        let simplified = simplify(&line, 0.01);
        assert_eq!(simplified.len(), 2);
    }

    #[test]
    fn sharp_corner_is_kept() {
        let vee = [point(0.0, 0.0), point(5.0, 5.0), point(10.0, 0.0)];
        let simplified = simplify(&vee, 0.5);
        assert_eq!(simplified.len(), 3);
    }

    #[test]
    fn endpoints_always_survive() {
        let noisy: Vec<Point> = (0..100)
            .map(|i| point(i as f64, (i as f64 % 7.0) * 0.3))
            .collect();
        let simplified = simplify(&noisy, 1.0);
        assert_eq!(simplified.first(), noisy.first());
        assert_eq!(simplified.last(), noisy.last());
    }
}

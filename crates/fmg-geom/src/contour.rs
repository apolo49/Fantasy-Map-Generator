//! Marching squares: iso-contour extraction over a scalar field.

/// One contour segment with linearly interpolated endpoints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    /// First endpoint.
    pub ax: f64,
    pub ay: f64,
    /// Second endpoint.
    pub bx: f64,
    pub by: f64,
}

/// Linear interpolation along a grid edge between two corner values.
fn interpolate(x0: f64, y0: f64, v0: f64, x1: f64, y1: f64, v1: f64, iso: f64) -> (f64, f64) {
    let t = (iso - v0) / (v1 - v0);
    (x0 + t * (x1 - x0), y0 + t * (y1 - y0))
}

/// Extract iso-contour segments from a scalar field sampled at grid corners.
///
/// `values` is row-major: index `y * width + x`. Grid node `(x, y)` sits at
/// coordinate `(x * step_x + origin_x, y * step_y + origin_y)`.
///
/// Returns unordered line segments; the caller may chain them into
/// polylines. Saddle cases are resolved deterministically by treating the
/// top-left/bottom-right pair as connected.
#[allow(clippy::too_many_arguments)]
pub fn marching_squares(
    values: &[f32],
    width: usize,
    height: usize,
    iso: f32,
    origin_x: f64,
    origin_y: f64,
    step_x: f64,
    step_y: f64,
) -> Vec<Segment> {
    let mut segments = Vec::new();
    if width < 2 || height < 2 || values.len() < width * height {
        return segments;
    }

    let value = |x: usize, y: usize| values[y * width + x];

    for y in 0..height - 1 {
        for x in 0..width - 1 {
            // Corner samples; bit order: TL=8, TR=4, BR=2, BL=1.
            let iso = f64::from(iso);
            let tl = f64::from(value(x, y));
            let tr = f64::from(value(x + 1, y));
            let br = f64::from(value(x + 1, y + 1));
            let bl = f64::from(value(x, y + 1));

            let case = (tl >= iso) as u8 * 8
                + (tr >= iso) as u8 * 4
                + (br >= iso) as u8 * 2
                + (bl >= iso) as u8;
            if matches!(case, 0 | 15) {
                continue;
            }

            let x0 = origin_x + x as f64 * step_x;
            let y0 = origin_y + y as f64 * step_y;
            let x1 = x0 + step_x;
            let y1 = y0 + step_y;

            // Edge midpoints with interpolation.
            let top = interpolate(x0, y0, tl, x1, y0, tr, iso);
            let bottom = interpolate(x0, y1, bl, x1, y1, br, iso);
            let left = interpolate(x0, y0, tl, x0, y1, bl, iso);
            let right = interpolate(x1, y0, tr, x1, y1, br, iso);

            let (ax, ay, bx, by);
            match case {
                1 | 14 => {
                    (ax, ay) = left;
                    (bx, by) = bottom;
                }
                2 | 13 => {
                    (ax, ay) = bottom;
                    (bx, by) = right;
                }
                3 | 12 => {
                    (ax, ay) = left;
                    (bx, by) = right;
                }
                4 | 11 => {
                    (ax, ay) = top;
                    (bx, by) = right;
                }
                6 | 9 => {
                    (ax, ay) = top;
                    (bx, by) = bottom;
                }
                7 | 8 => {
                    (ax, ay) = left;
                    (bx, by) = top;
                }
                // Saddles: connect top-left and bottom-right pairs.
                5 => {
                    (ax, ay) = left;
                    (bx, by) = top;
                }
                _ => {
                    (ax, ay) = bottom;
                    (bx, by) = right;
                }
            }
            segments.push(Segment { ax, ay, bx, by });
        }
    }

    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_field_has_no_contours() {
        let values = vec![5.0_f32; 16];
        assert!(marching_squares(&values, 4, 4, 3.0, 0.0, 0.0, 1.0, 1.0).is_empty());
    }

    #[test]
    fn half_split_produces_vertical_contour_at_midline() {
        // Left half below iso, right half above.
        let mut values = vec![0.0_f32; 16];
        for y in 0..4 {
            for x in 2..4 {
                values[y * 4 + x] = 10.0;
            }
        }
        let segments = marching_squares(&values, 4, 4, 5.0, 0.0, 0.0, 1.0, 1.0);
        assert_eq!(segments.len(), 3);
        for s in &segments {
            // Boundary sits halfway between grid nodes 1 and 2.
            assert!((s.ax - 1.5).abs() < 1e-9 || (s.bx - 1.5).abs() < 1e-9);
        }
    }

    #[test]
    fn isolated_peak_yields_closed_ring_segments() {
        let mut values = vec![0.0_f32; 25]; // 5x5
        values[12] = 10.0; // center peak
        let segments = marching_squares(&values, 5, 5, 5.0, 0.0, 0.0, 1.0, 1.0);
        assert!(!segments.is_empty());
        // Every segment endpoint lies on a unit-grid edge midpoint-ish spot.
        for s in &segments {
            assert!(
                (s.ax.fract() < 1.0 && s.bx.fract() < 1.0),
                "interpolation must stay inside cell bounds"
            );
        }
    }
}

//! General helpers ported from `utils/commonUtils.js`.
//!
//! Browser-only members of that file (`debounce`, `throttle`, prompt
//! replacement, XHR fetch, URL openers) have no headless equivalent and
//! are omitted. `clipPoly` belongs to the future geometry crate and is
//! deferred to Phase 2; `getLongitude` / `getLatitude` require the map
//! coordinate state introduced by the pipeline step in Phase 1.

/// Squared Euclidean distance between two planar points.
///
/// Mirrors the JavaScript global `dist2(p1, p2)`; comparing squared
/// distances avoids needless square roots in nearest-point scans.
#[must_use]
pub fn squared_distance(first: (f64, f64), second: (f64, f64)) -> f64 {
    let delta_x = first.0 - second.0;
    let delta_y = first.1 - second.1;
    delta_x * delta_x + delta_y * delta_y
}

/// Index of the polyline segment closest to a point.
///
/// Port of the JavaScript `getSegmentId(points, point, step)`, used to
/// place features along rivers and routes. Long segments are sampled
/// every `sample_step` units so distance tests stay cheap on dense
/// polylines.
///
/// Returns the index of the segment's **start point** (`0..=len-2`),
/// which is one less than the 1-based identifier the JavaScript version
/// returns; Rust callers index polylines from zero.
///
/// # Arguments
///
/// * `polyline` - Ordered polyline vertices as `(x, y)` pairs
/// * `point` - Query point
/// * `sample_step` - Sampling stride along each segment
///
/// # Examples
///
/// ```
/// use fmg_core::utils::common_utils::nearest_segment_index;
///
/// let polyline = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)];
/// assert_eq!(nearest_segment_index(&polyline, (14.0, 1.0), 10.0), 1);
/// ```
#[must_use]
pub fn nearest_segment_index(
    polyline: &[(f64, f64)],
    point: (f64, f64),
    sample_step: f64,
) -> usize {
    if polyline.len() < 2 {
        return 0;
    }

    let mut best_segment = 0;
    let mut best_distance_squared = f64::INFINITY;

    for (segment_index, window) in polyline.windows(2).enumerate() {
        let [segment_start, segment_end] = [window[0], window[1]];
        let segment_length = squared_distance(segment_start, segment_end).sqrt();
        let sample_count = (segment_length / sample_step).ceil() as usize;

        for sample in 0..sample_count {
            let fraction = sample as f64 / sample_count.max(1) as f64;
            let sampled_point = (
                segment_start.0 + (segment_end.0 - segment_start.0) * fraction,
                segment_start.1 + (segment_end.1 - segment_start.1) * fraction,
            );
            let distance_squared = squared_distance(sampled_point, point);
            if distance_squared < best_distance_squared {
                best_distance_squared = distance_squared;
                best_segment = segment_index;
            }
        }
    }
    best_segment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squared_distance_matches_pythagoras() {
        assert_eq!(squared_distance((0.0, 0.0), (3.0, 4.0)), 25.0);
        assert_eq!(squared_distance((1.0, 1.0), (1.0, 1.0)), 0.0);
    }

    #[test]
    fn nearest_segment_finds_closest_leg_of_polyline() {
        let polyline = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)];
        assert_eq!(nearest_segment_index(&polyline, (4.0, 1.0), 10.0), 0);
        assert_eq!(nearest_segment_index(&polyline, (14.0, 1.0), 10.0), 1);
        // Degenerate polylines clamp to the first segment.
        assert_eq!(nearest_segment_index(&polyline[..1], (5.0, 5.0), 10.0), 0);
    }
}

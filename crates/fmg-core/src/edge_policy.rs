//! Edge wrapping and polar convergence configuration.
//!
//! Controls how the rectangular grid's edges behave: hard walls, x-axis
//! wrap-around, and/or dedicated polar convergence cells. Stored on
//! [`crate::options::GenerationOptions`] and mirrored onto
//! [`crate::graph::Grid`] so every downstream pass can consult it.

use crate::graph::Grid;

/// Per-edge spatial behavior, independently configurable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EdgePolicy {
    /// X-axis wraps seamlessly (east/west seam bridge).
    pub wrap_x: bool,
    /// Dedicated north pole cell replaces the top boundary.
    pub north_pole: bool,
    /// Dedicated south pole cell replaces the bottom boundary.
    pub south_pole: bool,
}

impl EdgePolicy {
    /// All walls — flat rectangle (submap default).
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// Full cylinder with both polar caps.
    #[must_use]
    pub fn full() -> Self {
        Self {
            wrap_x: true,
            north_pole: true,
            south_pole: true,
        }
    }

    /// True when any edge deviates from a flat rectangle.
    #[must_use]
    pub fn is_wrapped(&self) -> bool {
        self.wrap_x || self.north_pole || self.south_pole
    }
}

/// Wrapped horizontal distance between two x coordinates.
///
/// When `wrap_x` is active the two candidate distances across the seam
/// are compared and the shorter is returned.
#[must_use]
pub fn wrapped_x_distance(policy: &EdgePolicy, width: f64, a: f64, b: f64) -> f64 {
    let dx = (a - b).abs();
    if policy.wrap_x && dx > width / 2.0 {
        width - dx
    } else {
        dx
    }
}

/// Squared Euclidean distance honoring edge policy.
#[must_use]
pub fn wrapped_distance_sq(
    policy: &EdgePolicy,
    width: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
) -> f64 {
    let dx = wrapped_x_distance(policy, width, ax, bx);
    let dy = ay - by;
    dx * dx + dy * dy
}

/// Step a cell index horizontally, wrapping when the policy allows.
///
/// Returns `None` at non-wrapped boundaries.
pub fn step_horizontal(
    policy: &EdgePolicy,
    columns: usize,
    cell_index: usize,
    direction: isize,
) -> Option<usize> {
    let row = cell_index / columns;
    let col = cell_index % columns;
    let new_col = isize::try_from(col).ok()? + direction;
    if new_col < 0 {
        if policy.wrap_x {
            Some((row + 1) * columns - 1)
        } else {
            None
        }
    } else if new_col >= columns as isize {
        if policy.wrap_x {
            Some(row * columns)
        } else {
            None
        }
    } else {
        Some(row * columns + usize::try_from(new_col).ok()?)
    }
}

/// Step a cell index vertically. Returns `None` at top/bottom edges.
pub fn step_vertical(
    cell_index: usize,
    columns: usize,
    rows: usize,
    direction: isize,
) -> Option<usize> {
    let new_row = isize::try_from(cell_index / columns).ok()? + direction;
    if new_row < 0 || new_row >= rows as isize {
        return None;
    }
    Some(usize::try_from(new_row).ok()? * columns + cell_index % columns)
}

/// Convenience wrapper for grid-level distance checks.
#[must_use]
pub fn grid_distance_sq(grid: &Grid, a: usize, b: usize) -> f64 {
    let (pa, pb) = match (grid.points.get(a), grid.points.get(b)) {
        (Some(pa), Some(pb)) => (pa, pb),
        _ => return f64::INFINITY,
    };
    wrapped_distance_sq(
        &grid.edge_policy,
        f64::from(grid.graph_width()),
        pa.x,
        pa.y,
        pb.x,
        pb.y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Grid;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn wrapped_distance_crosses_the_seam() {
        let policy = EdgePolicy {
            wrap_x: true,
            ..EdgePolicy::none()
        };
        let width = 400.0;
        // Points at x=398 and x=2: raw distance 396, wrapped distance 4.
        let d = wrapped_x_distance(&policy, width, 398.0, 2.0);
        assert!((d - 4.0).abs() < 1e-9, "got {d}");
        // Without wrapping, returns raw distance.
        let flat = EdgePolicy::none();
        assert!((wrapped_x_distance(&flat, width, 398.0, 2.0) - 396.0).abs() < 1e-9);
    }

    #[test]
    fn step_horizontal_wraps_at_edges() {
        let wrap = EdgePolicy {
            wrap_x: true,
            ..EdgePolicy::none()
        };
        let flat = EdgePolicy::none();
        let cols = 10_usize;

        // Wrapping: stepping left from column 0 wraps to last column.
        assert_eq!(step_horizontal(&wrap, cols, 5, -1), Some(4));
        assert_eq!(step_horizontal(&wrap, cols, 5, 1), Some(6));
        assert_eq!(step_horizontal(&wrap, cols, 0, -1), Some(cols - 1));
        assert_eq!(step_horizontal(&wrap, cols, 9, 1), Some(0));

        // Flat: same steps hit walls.
        assert_eq!(step_horizontal(&flat, cols, 0, -1), None);
        assert_eq!(step_horizontal(&flat, cols, 9, 1), None);
    }

    #[test]
    fn step_vertical_stops_at_poles() {
        let cols = 10_usize;
        let rows = 5_usize;
        // Vertical always stops at edges regardless of policy.
        assert_eq!(step_vertical(15, cols, rows, -1), Some(5));
        assert_eq!(step_vertical(0, cols, rows, -1), None);
        assert_eq!(step_vertical(45, cols, rows, 1), None);
    }

    #[test]
    fn full_policy_is_wrapped() {
        let full = EdgePolicy::full();
        assert!(full.is_wrapped());
        assert!(!EdgePolicy::none().is_wrapped());
    }

    #[test]
    fn grid_distance_uses_edge_policy() {
        let mut rng = StdRng::seed_from_u64(1);
        let mut grid = Grid::new(2000, &mut rng, [1; 32], 400, 300);
        grid.edge_policy = EdgePolicy {
            wrap_x: true,
            ..EdgePolicy::none()
        };
        grid.graph_width = 400;
        grid.graph_height = 300;

        // Find a cell pair on opposite sides of the x=0/W seam.
        let mut left_cell = None;
        let mut right_cell = None;
        for (i, p) in grid.points.iter().enumerate() {
            if p.x < 10.0 && left_cell.is_none() {
                left_cell = Some(i);
            }
            if p.x > 390.0 && right_cell.is_none() {
                right_cell = Some(i);
            }
        }
        let (Some(lc), Some(rc)) = (left_cell, right_cell) else {
            return; // fixture lacks edge cells; skip
        };
        let dist_sq = grid_distance_sq(&grid, lc, rc);
        assert!(
            dist_sq.sqrt() < 60.0,
            "seam neighbors should be close: dist {}",
            dist_sq.sqrt()
        );
    }
}

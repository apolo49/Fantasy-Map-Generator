//! Voronoi construction over a Delaunay triangulation.
//!
//! Build order mirrors the JS original bit-for-bit where it matters:
//!
//! 1. **Cell fans** (sequential): for every interior point, walk the
//!    halfedge fan starting at its lowest unbuilt incoming halfedge; retry
//!    while the neighbor list comes back empty (hull truncation), exactly
//!    like the JS loop's `neighboring_cells[p].is_empty()` guard.
//! 2. **Triangle vertices** (rayon-parallel): circumcenters and triangle
//!    adjacency/members are pure functions of `t`, so each worker writes
//!    only its own slots with no locking.
//!
//! Fidelity note: hull cells can end up with truncated fans — identical to
//! the JavaScript original, which downstream passes tolerate.

use delaunator::{Point, Triangulation};
use log::{debug, info};
use rayon::prelude::*;

use crate::cell::{GridCells, Vertices};

/// Degree hint for Voronoi fans (~6 on average, hull cells fewer).
const FAN_CAPACITY: usize = 8;

/// Voronoi diagram derived from a Delaunay triangulation.
///
/// Owns the built cell and vertex tables; the input triangulation and
/// point set are consumed during construction and not retained.
#[derive(Debug)]
pub struct Voronoi {
    pub cells: GridCells,
    pub vertices: Vertices,
}

impl Voronoi {
    /// Build the dual Voronoi diagram from a Delaunay triangulation.
    ///
    /// # Arguments
    ///
    /// * `delaunay` - Triangulation over all `points`
    /// * `points` - Interior cell seed points followed by boundary ring
    ///   points, in that order
    /// * `interior_cell_count` - Number of leading points that are real
    ///   cells; trailing boundary points participate in the triangulation
    ///   but never appear as neighbors or rows of the cell tables
    pub fn new(delaunay: Triangulation, points: Vec<Point>, interior_cell_count: usize) -> Voronoi {
        let points_n = interior_cell_count;
        let total_halfedges = delaunay.triangles.len();
        let triangle_count = total_halfedges / 3;
        info!(
            "Voronoi: processing {total_halfedges} halfedges for {points_n} interior cells \
             ({triangle_count} triangles)"
        );
        let construction_start = std::time::Instant::now();

        // -- Pass 1: cell fans (sequential, exact JS retry semantics) -----
        // JS walks the first halfedge seen per point and RETRIES while the
        // neighbor list comes back empty (hull truncation).
        let mut corner_vertices: Vec<Vec<u32>> = vec![Vec::new(); points_n];
        let mut neighboring_cells: Vec<Vec<u32>> = vec![Vec::new(); points_n];
        let mut border_flags: Vec<bool> = vec![false; points_n];

        let mut fan_edges: Vec<usize> = Vec::with_capacity(FAN_CAPACITY);
        let mut built_any = vec![false; points_n];
        for e in 0..total_halfedges {
            let p = delaunay.triangles[Self::next_halfedge(e)];
            if p >= points_n || built_any[p] {
                continue;
            }

            Self::edges_around_point(&delaunay, e, &mut fan_edges);

            let mut neighbors = Vec::with_capacity(fan_edges.len());
            for &edge in &fan_edges {
                let cell = delaunay.triangles[edge] as u32;
                if (cell as usize) < points_n {
                    neighbors.push(cell);
                }
            }
            if neighbors.is_empty() {
                continue; // keep scanning later halfedges (JS is_empty guard)
            }

            corner_vertices[p] = fan_edges
                .iter()
                .map(|&e| Self::triangle_of_edge(e) as u32)
                .collect();
            neighboring_cells[p] = neighbors;
            border_flags[p] = fan_edges.len() > neighboring_cells[p].len();
            built_any[p] = true;
        }

        let populated = neighboring_cells.iter().filter(|n| !n.is_empty()).count();

        // -- Pass 2: triangle vertices (rayon, pure per triangle) --------
        let coordinates: Vec<Point> = (0..triangle_count)
            .into_par_iter()
            .map(|t| Self::triangle_center(&delaunay, &points, t))
            .collect();
        let member_cells: Vec<Vec<u32>> = (0..triangle_count)
            .into_par_iter()
            .map(|t| {
                let mut out = Vec::with_capacity(3);
                for edge in Self::edges_of_triangle(t) {
                    out.push(delaunay.triangles[edge] as u32);
                }
                out
            })
            .collect();
        let neighboring_vertices: Vec<Vec<u32>> = (0..triangle_count)
            .into_par_iter()
            .map(|t| {
                let mut out = Vec::with_capacity(3);
                for edge in Self::edges_of_triangle(t) {
                    let opposite = delaunay.halfedges[edge];
                    if opposite != usize::MAX {
                        out.push(Self::triangle_of_edge(opposite) as u32);
                    }
                }
                out
            })
            .collect();

        let cells = GridCells {
            neighboring_cells,
            corner_vertices,
            border_flags,
            ..GridCells::default()
        };
        let vertices = Vertices {
            coordinates,
            member_cells,
            neighboring_vertices,
        };

        debug!(
            "Voronoi: {} vertices, {} cells populated in {:.2?}",
            vertices.coordinates.len(),
            populated,
            construction_start.elapsed()
        );

        Self { cells, vertices }
    }

    fn edges_of_triangle(t: usize) -> [usize; 3] {
        [3 * t, 3 * t + 1, 3 * t + 2]
    }

    #[inline]
    fn triangle_of_edge(e: usize) -> usize {
        e / 3
    }

    #[inline]
    fn next_halfedge(e: usize) -> usize {
        if e % 3 == 2 { e - 2 } else { e + 1 }
    }

    /// Collect the halfedges ringing one point's Voronoi fan into
    /// `result` (cleared first), preserving the JS walk order.
    ///
    /// Terminates at a hull halfedge (no twin) or on returning to start;
    /// degenerate triangulations get a generous iteration cap.
    fn edges_around_point(delaunay: &Triangulation, start: usize, result: &mut Vec<usize>) {
        const MAX_FAN_EDGES: usize = 4096;

        result.clear();
        let mut incoming = start;
        loop {
            result.push(incoming);
            let outgoing = Self::next_halfedge(incoming);
            let next_incoming = delaunay.halfedges[outgoing];
            if next_incoming == usize::MAX || next_incoming == start {
                break;
            }
            incoming = next_incoming;
            if result.len() >= MAX_FAN_EDGES {
                log::warn!(
                    "Voronoi fan walk from halfedge {start} hit the {MAX_FAN_EDGES}-edge \
                     safety bound; the triangulation is likely degenerate near this point"
                );
                break;
            }
        }
    }

    #[inline]
    fn triangle_center(delaunay: &Triangulation, points: &[Point], t: usize) -> Point {
        let [e0, e1, e2] = Self::edges_of_triangle(t);
        let a = &points[delaunay.triangles[e0]];
        let b = &points[delaunay.triangles[e1]];
        let c = &points[delaunay.triangles[e2]];
        Self::circumcenter(a.x, a.y, b.x, b.y, c.x, c.y)
    }

    #[inline]
    fn circumcenter(ax: f64, ay: f64, bx: f64, by: f64, cx: f64, cy: f64) -> Point {
        let ad = ax * ax + ay * ay;
        let bd = bx * bx + by * by;
        let cd = cx * cx + cy * cy;
        let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));

        if d == 0.0 {
            return Point { x: 0., y: 0. };
        }

        let x = (ad * (by - cy) + bd * (cy - ay) + cd * (ay - by)) / d;
        let y = (ad * (cx - bx) + bd * (ax - cx) + cd * (bx - ax)) / d;
        Point { x, y }
    }
}

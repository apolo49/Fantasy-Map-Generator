use delaunator::{Point, Triangulation};
use log::{debug, info};

use crate::cell::{GridCells, Vertices};

/// Voronoi diagram derived from a Delaunay triangulation.
///
/// Owns the built cell and vertex tables; the input triangulation and
/// point set are consumed during construction and not retained.
///
/// Fidelity note: neighbor lists are captured from the first halfedge
/// walk seen per cell. Cells whose point lies on or near the convex
/// hull can end up with a truncated fan (fewer neighbors than geometry
/// implies) — identical to the JavaScript original, which downstream
/// passes tolerate.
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
    ///   (clipping edge cells) but never appear as neighbors or rows of
    ///   the cell tables
    pub fn new(delaunay: Triangulation, points: Vec<Point>, interior_cell_count: usize) -> Voronoi {
        let points_n = interior_cell_count;
        let mut cells = GridCells {
            neighboring_cells: vec![Vec::new(); points_n],
            corner_vertices: vec![Vec::new(); points_n],
            border_flags: vec![false; points_n],
            ..GridCells::default()
        };
        let mut vertices = Vertices {
            coordinates: vec![Point { x: 0., y: 0. }; delaunay.triangles.len() / 3],
            member_cells: vec![Vec::new(); delaunay.triangles.len() / 3],
            neighboring_vertices: vec![Vec::new(); delaunay.triangles.len() / 3],
        };

        let total_halfedges = delaunay.triangles.len();
        info!("Voronoi: processing {total_halfedges} halfedges for {points_n} interior cells");
        let construction_start = std::time::Instant::now();
        let progress_stride = (total_halfedges / 10).max(1);
        for e in 0..total_halfedges {
            if e % progress_stride == 0 {
                debug!(
                    "Voronoi progress: {}/{} halfedges ({:.2?} elapsed)",
                    e,
                    total_halfedges,
                    construction_start.elapsed()
                );
            }
            let p = delaunay.triangles[Self::next_halfedge(e)];

            if p < points_n && cells.neighboring_cells[p].is_empty() {
                let edges = Self::edges_around_point(&delaunay, e);
                cells.corner_vertices[p] = edges
                    .iter()
                    .map(|&e| Self::triangle_of_edge(e) as u32)
                    .collect();
                cells.neighboring_cells[p] = edges
                    .iter()
                    .map(|&e| delaunay.triangles[e] as u32)
                    .filter(|&c| c < points_n as u32)
                    .collect();
                cells.border_flags[p] = edges.len() > cells.neighboring_cells[p].len();
            }

            let t = Self::triangle_of_edge(e);
            if vertices.coordinates[t] == (Point { x: 0., y: 0. }) {
                vertices.coordinates[t] = Self::triangle_center(&delaunay, &points, t);
                vertices.neighboring_vertices[t] =
                    Self::triangles_adjacent_to_triangle(&delaunay, t)
                        .into_iter()
                        .map(|x| x as u32)
                        .collect();
                vertices.member_cells[t] = Self::points_of_triangle(&delaunay, t)
                    .into_iter()
                    .map(|x| x as u32)
                    .collect();
            }
        }

        debug!(
            "Voronoi: {} vertices, {} cells populated in {:.2?}",
            vertices.coordinates.len(),
            cells
                .neighboring_cells
                .iter()
                .filter(|n| !n.is_empty())
                .count(),
            construction_start.elapsed()
        );

        Self { cells, vertices }
    }

    fn points_of_triangle(delaunay: &Triangulation, t: usize) -> Vec<usize> {
        Self::edges_of_triangle(t)
            .iter()
            .map(|&edge| delaunay.triangles[edge])
            .collect()
    }

    fn triangles_adjacent_to_triangle(delaunay: &Triangulation, t: usize) -> Vec<usize> {
        let mut triangles = Vec::new();
        for edge in Self::edges_of_triangle(t) {
            let opposite = delaunay.halfedges[edge];
            if opposite != usize::MAX {
                triangles.push(Self::triangle_of_edge(opposite));
            }
        }
        triangles
    }

    /// Collect the halfedges ringing one point's Voronoi fan.
    ///
    /// The walk normally terminates at either a hull halfedge (no twin)
    /// or by revisiting its start. Degenerate triangulations — duplicate
    /// jittered seeds clamped to identical coordinates — can produce
    /// cycles that satisfy neither condition, so a generous iteration
    /// cap guards against hanging; tripping it logs a warning.
    fn edges_around_point(delaunay: &Triangulation, start: usize) -> Vec<usize> {
        const MAX_FAN_EDGES: usize = 4096;

        let mut result = Vec::new();
        let mut incoming = start;
        loop {
            result.push(incoming);
            let outgoing = Self::next_halfedge(incoming);
            // Hull halfedges carry no opposite, ending the walk; otherwise
            // we always return to the starting edge.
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
        result
    }

    fn triangle_center(delaunay: &Triangulation, points: &[Point], t: usize) -> Point {
        let verts: Vec<Point> = Self::points_of_triangle(delaunay, t)
            .iter()
            .map(|&p| points[p].clone())
            .collect();
        Self::circumcenter(verts[0].clone(), verts[1].clone(), verts[2].clone())
    }

    fn edges_of_triangle(t: usize) -> [usize; 3] {
        [3 * t, 3 * t + 1, 3 * t + 2]
    }

    fn triangle_of_edge(e: usize) -> usize {
        e / 3
    }

    fn next_halfedge(e: usize) -> usize {
        if e % 3 == 2 { e - 2 } else { e + 1 }
    }

    fn circumcenter(a: Point, b: Point, c: Point) -> Point {
        let (ax, ay) = (a.x, a.y);
        let (bx, by) = (b.x, b.y);
        let (cx, cy) = (c.x, c.y);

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

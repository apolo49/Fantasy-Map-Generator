//! fmg-geom: drawing-preparation geometry primitives.
//!
//! Pure, allocation-conscious geometry operating on [`delaunator::Point`]
//! that is not simulation logic:
//!
//! - Sutherland–Hodgman polygon clipping against a rectangle
//!   ([`clip::clip_polygon_to_rect`])
//! - Shoelace signed area ([`area::polygon_area`])
//! - Douglas–Peucker polyline simplification ([`simplify::simplify`])
//! - Pole of inaccessibility for polygon label placement
//!   ([`label::pole_of_inaccessibility`])
//! - Marching-squares iso-contours over scalar fields
//!   ([`contour::marching_squares`])

pub mod area;
pub mod clip;
pub mod contour;
pub mod label;
pub mod simplify;

pub use delaunator::Point;

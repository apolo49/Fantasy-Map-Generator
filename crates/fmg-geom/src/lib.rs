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
//!
//! ## JS parity map
//!
//! | fmg-geom item | JS source | Parity notes |
//! |---|---|---|
//! | `clip::clip_polygon_to_rect[_secure]` | `libs/lineclip.min.js` `polygonclip` via `commonUtils.clipPoly` | Pass order matches JS bit order (L, R, B, T); `secure` duplicates crossings like JS `secure=1` |
//! | `clip::clip_line_string` | `libs/lineclip.min.js` `lineclip` (used by resample.js sea routes) | Cohen–Sutherland polyline clip returning open rings |
//! | `simplify::simplify` | `libs/simplify.js` (Agafonkin) | Same iterative Douglas–Peucker with squared tolerance |
//! | `label::pole_of_inaccessibility[_multi]` | `libs/polylabel.min.js` (Mapbox) | Grid+refinement variant; holes supported; precision semantics match |
//! | `area::polygon_area` | `d3.polygonArea` / inline shoelace in features.js | Identical formula |
//! | `contour::marching_squares` | *(no JS counterpart)* | New capability for renderer depth bands |

pub mod area;
pub mod clip;
pub mod contour;
pub mod label;
pub mod simplify;

pub use delaunator::Point;

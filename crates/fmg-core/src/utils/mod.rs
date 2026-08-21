//! Shared helpers ported from the JavaScript `utils/` folder.
//!
//! Mapping notes for porting later phases:
//!
//! * JavaScript `minmax(v, min, max)` / `lim(v)` map onto Rust's
//!   [`f64::clamp`] — no dedicated helpers exist here.
//! * `deepCopy`, `getTypedArray`, and `createTypedArray` are covered by
//!   ownership/`Clone` and concrete `Vec<T>` columns (see
//!   [`array_utils`] docs).

pub mod array_utils;
pub mod common_utils;
pub mod number_utils;
pub mod probability_utils;
pub mod string_utils;
pub mod unit_utils;

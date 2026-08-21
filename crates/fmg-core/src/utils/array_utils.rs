//! Array helpers ported from `utils/arrayUtils.js`.
//!
//! Several JavaScript helpers are unnecessary in Rust and are
//! intentionally omitted:
//!
//! * `deepCopy` — Rust ownership plus `#[derive(Clone)]` covers this.
//! * `getTypedArray` / `createTypedArray` — `Vec<T>` with concrete
//!   element types replaces the dynamic width selection; column widths
//!   are fixed per field on the cell structs.

use std::collections::HashSet;
use std::hash::Hash;

/// Deduplicate items while preserving first-occurrence order.
///
/// Port of the JavaScript `unique(array)`, which spreads into a `Set`.
///
/// # Examples
///
/// ```
/// use fmg_core::utils::array_utils::unique_preserving_order;
///
/// assert_eq!(unique_preserving_order([3, 1, 3, 2, 1]), vec![3, 1, 2]);
/// ```
#[must_use]
pub fn unique_preserving_order<T>(items: impl IntoIterator<Item = T>) -> Vec<T>
where
    T: Eq + Hash + Clone,
{
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| seen.insert(item.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplication_keeps_first_occurrence_order() {
        assert_eq!(
            unique_preserving_order(["b", "a", "b", "c"]),
            vec!["b", "a", "c"]
        );
        assert!(unique_preserving_order(Vec::<u8>::new()).is_empty());
    }
}

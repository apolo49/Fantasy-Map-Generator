//! Fantasy Map Generator core simulation library.
//!
//! Owns the full map generation pipeline: graph construction, heightmap
//! synthesis, and (in later phases) hydrology, biomes, cultures, states,
//! and everything downstream of them.
//!
//! # Rendering boundary
//!
//! This crate is strictly logical. It may hold geometry *as data*
//! (points, adjacency, coast-distance fields) because the simulation
//! consumes it, but nothing whose sole consumer is drawing: no colours,
//! icon densities, fonts, contour tracing, or path emission. Those live
//! in the future `fmg-geom`/`fmg-render` crates, which read core state
//! and key visual tables off stable ids. The dependency allowlist below
//! enforces the boundary mechanically:
//!
//! ```text
//! delaunator, rand, log, thiserror   (+ serde later for IO)
//! ```

pub mod app;
pub mod cell;
pub mod climate;
pub mod edge_policy;
pub mod entities;
pub mod graph;
pub mod heightmap;
pub mod modules;
pub mod options;
pub mod pack;
pub mod pipeline;
pub mod utils;

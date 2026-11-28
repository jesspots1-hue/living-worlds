//! Living Worlds simulation core: deterministic world state, economy, tree
//! growth, animals and offline progress. No I/O; persistence lives in the
//! `persistence` crate and the Tauri shell drives the clock.
pub mod buildings;
pub mod config;
pub mod rng;
pub mod world;

pub use config::Config;
pub use world::{AdvanceReport, World, STATE_VERSION};

#[cfg(test)]
mod tests;

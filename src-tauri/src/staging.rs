//! Per-run staging state for VFS launches.
//!
//! VFS launches never modify the real game folder, so staging only tracks the
//! run lock and process ownership, prepares per-run farm layers and cleans up
//! the VFS session when the game or tool exits.

pub mod farm;
pub(crate) mod launch;
pub(crate) mod scope;
pub(crate) mod state;

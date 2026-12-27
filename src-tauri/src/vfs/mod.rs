//! Per-process virtual filesystem for S2MM runs.
//!
//! Enabled mods become one hardlink farm (the layer), Overwrite is the writable
//! upper layer and the real game folder is the bottom layer. The `LD_PRELOAD`
//! shim in [`shim`] resolves every path below the game root as
//! Overwrite > layer > real game folder, so the running game sees the merged
//! files while the real folder stays untouched. Existing mod files are written
//! in place, base-game files copy up into Overwrite, new paths go to Overwrite,
//! and deletes become whiteouts.

use crate::staging::farm::LayerInfo;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod exec;
pub mod session;
pub mod shim;

/// Everything the VFS exec helper needs. Serialized into the child process.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecSpec {
    /// Game root.
    pub game: String,
    /// Overwrite directory; the writable upper layer.
    pub upper: String,
    pub work: String,
    /// Layer directories in ascending load order (lowest priority first).
    pub layers: Vec<String>,
    pub cwd: String,
    pub argv: Vec<String>,
    /// Variables set in the child before `exec` (direct launches). The child
    /// always defaults `S2MM_VFS_UPPER_ROOTS` to the shared root mapping.
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

/// Renders the plan summary used by the CLI and debugging output.
pub fn describe(layers: &[LayerInfo], game: &Path, upper: &Path) -> String {
    let mut text = String::new();
    for layer in layers {
        text.push_str(&format!("layer {}: {} files -> {}\n", layer.mod_id, layer.files, layer.dir.display()));
    }
    text.push_str(&format!("upper: {}\n", upper.display()));
    text.push_str(&format!("game:  {}\n", game.display()));
    text
}

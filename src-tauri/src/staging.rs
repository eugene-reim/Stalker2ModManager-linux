//! Transactional staging (mode C) foundation.
//!
//! Mode C deploys the winning plan into the game folder for a launch/tool run and
//! removes it again afterwards. This module contains the pure data layer needed for
//! that: a deployment manifest, game snapshots, a baseline/current diff and a
//! crash-recovery plan. Nothing here touches the game folder; execution is added in
//! a later step so the decisions stay testable and reviewable.
//!
//! Safety rules encoded here:
//! - Only paths listed in the manifest are S2MM-owned and may be removed.
//! - Files that existed before the run (baseline) and were not touched are never
//!   deleted.
//! - New or modified files that are not S2MM-owned are captured into Overwrite,
//!   never deleted.
//! - A missing/empty baseline disables Overwrite capture instead of guessing.

pub mod farm;
pub(crate) mod launch;
pub(crate) mod manifest;
pub(crate) mod recovery;
pub(crate) mod scope;
pub(crate) mod snapshot;
pub(crate) mod state;

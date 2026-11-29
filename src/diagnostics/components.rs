use bevy::prelude::*;

/// An enemy's current `AgentPos` cell, and the time it entered it. The stuck
/// rule's `NotMoving` reads how long ago that was.
///
/// `systems::start_last_step` inserts it when an enemy gets its `AgentPos`,
/// and `systems::track_last_step` keeps it current, in every build.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct LastStep {
    pub cell: UVec3,
    /// `Time<Virtual>::elapsed_secs` when the enemy entered `cell`: the
    /// time of the frame, in `FixedUpdate` too.
    pub at_secs: f32,
}

impl LastStep {
    /// Seconds since the enemy entered its cell, at `now`.
    pub fn still_secs(&self, now: f32) -> f32 {
        now - self.at_secs
    }
}

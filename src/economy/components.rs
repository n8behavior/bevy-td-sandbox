use bevy::prelude::*;

use crate::records::DamageSource;

#[derive(Component)]
pub struct ScrapDrop {
    pub value: u32,
    pub lifetime: Timer,
    /// The source credited with the kill that made the drop (the dying
    /// enemy's `LastDamagedBy`). The `ScrapCollected` record copies it.
    pub dropped_by: Option<DamageSource>,
}

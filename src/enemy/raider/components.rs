//! Raider-specific components.

use bevy::prelude::*;

/// Marker for Raider enemies.
#[derive(Component)]
pub struct Raider;

/// The tower the Raider hunts. `None` until `systems::hunt_towers` picks
/// one, and again when the Raider gives up hunting and steals scrap.
#[derive(Component, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RaiderTarget(pub Option<Entity>);

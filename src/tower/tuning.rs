//! Tower tuning data: each tower type's numbers, from the `stats.ron` in
//! its module (see [`crate::tuning`]).
//!
//! A tower type's stats struct implements [`TowerStats`], and its plugin
//! adds [`TowerStatsPlugin`] after `embedded_tuning!`. The type's
//! `register` sets the blueprint's cost from `Tuned<T>` at Startup, and
//! [`TowerStatsPlugin`] sets it again on each reload. A reload also
//! replaces the placement preview if that tower type is selected, so the
//! next click places a tower with the new values. Towers already placed
//! keep theirs.

use std::marker::PhantomData;

use bevy::prelude::*;
use serde::Deserialize;

use crate::tuning::{Tuned, TuningData, require_positive};

use super::components::TowerRegistry;
use super::placement::{SelectedTower, spawn_preview};

/// The tuning numbers of one tower type.
pub trait TowerStats: TuningData {
    /// The `TowerBlueprint::name` of the tower type.
    const NAME: &'static str;

    /// What the tower costs. The blueprint's cost, `BaseCost` and the
    /// tower's HP come from it.
    fn cost(&self) -> u32;
}

/// Checks the cost of a tower, for [`TuningData::validate`]: HP comes from
/// it, so it must be greater than 0.
pub fn require_cost(cost: u32) -> Result<(), String> {
    require_positive("cost", cost as f32)
}

/// Damage to every enemy near a hit, for `AoEOnHit`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AoeStats {
    pub radius: f32,
    pub damage: f32,
}

impl AoeStats {
    pub fn validate(&self) -> Result<(), String> {
        require_positive("aoe.radius", self.radius)
    }
}

/// A slow aura, for `SlowOnHit`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SlowStats {
    /// Speed multiplier at the tower. It rises to 1 at the edge of range.
    pub factor: f32,
    /// Seconds the slow lasts after an enemy leaves the aura.
    pub duration: f32,
}

impl SlowStats {
    pub fn validate(&self) -> Result<(), String> {
        require_positive("slow.duration", self.duration)
    }
}

/// Applies a reload of `T` to the tower type's blueprint and to its
/// placement preview.
pub struct TowerStatsPlugin<T>(PhantomData<fn() -> T>);

impl<T> Default for TowerStatsPlugin<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: TowerStats> Plugin for TowerStatsPlugin<T> {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            apply_tower_stats::<T>
                .run_if(resource_changed::<Tuned<T>>)
                .in_set(TowerStatsSystems),
        );
    }
}

/// The systems that apply a reloaded tower file. `TowerPlugin` runs them
/// before placement, so a click in the frame of a reload places a tower
/// with the new values.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TowerStatsSystems;

/// Sets the cost of `T`'s blueprint from `Tuned<T>`. If that tower type is
/// selected, spawns its placement preview again: `spawn_fn` built the old
/// one from the old values.
fn apply_tower_stats<T: TowerStats>(
    tuned: Res<Tuned<T>>,
    mut registry: ResMut<TowerRegistry>,
    mut selected: ResMut<SelectedTower>,
    mut commands: Commands,
) {
    let Some(index) = registry.blueprints.iter().position(|b| b.name == T::NAME) else {
        return;
    };
    registry.blueprints[index].cost = tuned.0.cost();

    if selected.index == Some(index)
        && let Some(preview) = selected.entity.take()
    {
        commands.entity(preview).despawn();
        selected.entity = Some(spawn_preview(&mut commands, &registry.blueprints[index]));
    }
}

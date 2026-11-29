//! Per-run statistics: run totals in [`resources::RunStats`], and what each
//! placed tower did in [`towers::TowerRecords`].
//!
//! [`systems::init_stats`] inserts a zeroed `RunStats` and an empty
//! `TowerRecords` on `OnEnter(Playing)`. [`systems::on_enemy_died_stats`]
//! observes [`EnemyDied`](crate::enemy::events::EnemyDied) to increment
//! per-type kill counters, and [`systems::track_survival_time`] updates
//! elapsed time each frame.
//!
//! A tower's record starts with its `TowerPlaced` and outlives the tower.
//! [`systems::count_tower_records`] counts the gameplay records
//! (`crate::records`) into it in `PostUpdate`:
//!
//! - `TowerPlaced`: starts the record, with the placement cost.
//! - `DamageDealt` and `EnemyKilled`: the damage and the kills of a tower
//!   source.
//! - `ScrapCollected`: the return. A drop counts for the tower whose kill
//!   made it, whoever picks it up, and for the tower that picks it up, once
//!   for a tower that is both. An expired drop counts for no one.
//! - `TowerDamaged`: the damage taken, and rubble on the hit that destroys
//!   the tower.
//! - `TowerSold`: the refund, added to the return, and the status `Sold`.
//!
//! No record carries an upgrade's or a repair's cost, or the slow time of
//! an aura: `apply_track_upgrade`, `apply_repair` and `slow_aura` add them
//! where they happen. The pile and terrain have no `TowerId`, so they get
//! no tower record; `RunStats` still counts them.
//!
//! [`panel`] shows the inspected tower's record in the tower panel.

pub mod panel;
pub mod resources;
pub mod systems;
pub mod towers;

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;

use crate::states::GameState;
use crate::tower::upgrade::{InspectedTower, PanelSections};

pub struct StatsPlugin;

impl Plugin for StatsPlugin {
    fn build(&self, app: &mut App) {
        // `TowerPlugin` owns the panel's resources; the stats section reads
        // them, so they exist without it too.
        app.init_resource::<towers::TowerRecords>()
            .init_resource::<PanelSections>()
            .init_resource::<InspectedTower>()
            .add_systems(Startup, panel::register_tower_stats_section)
            .add_systems(OnEnter(GameState::Playing), systems::init_stats)
            .add_systems(
                Update,
                (
                    systems::track_survival_time,
                    panel::refresh_tower_stats_rows
                        .run_if(on_timer(Duration::from_secs_f32(panel::REFRESH_SECS))),
                )
                    .run_if(in_state(GameState::Playing)),
            )
            // In `PostUpdate`, like the diagnostics, so a frame's records
            // are counted in that frame.
            .add_systems(
                PostUpdate,
                systems::count_tower_records.run_if(in_state(GameState::Playing)),
            )
            .add_observer(systems::on_enemy_died_stats);
    }
}

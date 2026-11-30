//! Junk pile: the player's scrap stockpile at the grid center.
//!
//! `PileScrap` is the wallet: a purchase asks [`spending::Spending`] what it
//! may spend. `PileGrowth` is the scrap the pile has taken in, which only
//! goes up; `update_pile_state` converts it to a circular cell footprint
//! (`PileState`) and triggers `PileGrew` with the cells it takes, and
//! `update_pile_visuals` syncs grid cell sprites to match.

pub mod components;
pub mod events;
pub mod resources;
pub mod spending;
pub mod systems;

pub use systems::{compute_pile_cells, nearest_edge_cell, nearest_pile_cell, pile_radius};

use bevy::prelude::*;

use crate::common::constants::*;
use crate::save::restore::PendingLoad;
use crate::states::{GameMode, GameState};
use crate::tower::components::{CollectionAuraRingConfig, ScrapCollector};

use resources::{EdgeCells, PileGrowth, PileScrap, PileState};

pub struct PilePlugin;

impl Plugin for PilePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            OnEnter(GameState::Playing),
            init_pile.after(crate::grid::systems::spawn_grid_visuals),
        )
        .add_systems(
            Update,
            // update_pile_state runs after the scrap collected this frame,
            // and before update_pile_visuals so visuals always reflect the
            // current pile cell set. Both run before tower placement, so a
            // click on the frame the pile grows sees the new cells and
            // cannot place a tower on one.
            (
                systems::update_pile_state.run_if(systems::pile_can_grow),
                systems::update_pile_visuals,
            )
                .chain()
                .after(crate::tower::systems::scrap_magnet_collect)
                .before(crate::tower::placement::update_placing_tower)
                .run_if(in_state(GameState::Playing)),
        );
    }
}

/// Starts the pile of a run with the mode's starting scrap, or with the
/// saved wallet, growth total and radius for a load.
pub fn init_pile(
    mut commands: Commands,
    config: Res<GridConfig>,
    game_mode: Res<GameMode>,
    load: Option<Res<PendingLoad>>,
) {
    let starting_scrap = match *game_mode {
        GameMode::Classic => STARTING_SCRAP,
        GameMode::Endless => ENDLESS_STARTING_SCRAP,
    };
    let (scrap, growth, radius) = match load {
        Some(load) => {
            let pile = load.run.pile;
            (pile.scrap, pile.growth, pile.radius)
        }
        None => (
            starting_scrap,
            starting_scrap,
            systems::pile_radius(starting_scrap),
        ),
    };
    let center = config.center();

    let cells = systems::compute_pile_cells(center, radius as f32, config.width, config.height);

    commands.insert_resource(PileScrap { amount: scrap });
    commands.insert_resource(PileGrowth { total: growth });
    commands.insert_resource(PileState {
        cells,
        center,
        radius,
    });

    // Compute edge cells once.
    let mut edges = Vec::new();
    for x in 0..config.width {
        edges.push(UVec3::new(x, 0, 0));
        edges.push(UVec3::new(x, config.height - 1, 0));
    }
    for y in 1..config.height - 1 {
        edges.push(UVec3::new(0, y, 0));
        edges.push(UVec3::new(config.width - 1, y, 0));
    }
    commands.insert_resource(EdgeCells(edges));

    // Pile center entity: acts as a scrap collector with aura visual.
    let pile_range = PILE_COLLECTOR_RANGE;
    let world_pos = crate::grid::systems::grid_to_world_cfg(center, &config);
    commands.spawn((
        ScrapCollector { range: pile_range },
        CollectionAuraRingConfig {
            range: pile_range,
            color: COLLECTION_AURA_COLOR,
        },
        Transform::from_translation(world_pos.extend(0.25)),
        Visibility::Inherited,
        DespawnOnExit(GameState::Playing),
    ));
}

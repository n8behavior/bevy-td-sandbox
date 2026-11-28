use bevy::prelude::*;
use std::collections::HashSet;

/// The player's spendable scrap: towers, upgrades and repairs cost it,
/// sales refund to it, enemies steal from it. It does not set the pile's
/// size; [`PileGrowth`] does.
#[derive(Resource)]
pub struct PileScrap {
    pub amount: u32,
}

/// The scrap the pile has taken in this run: the starting scrap plus every
/// drop collected. Spending, refunds and theft leave it alone, so it only
/// goes up. It sets the pile's size (`pile_radius`).
#[derive(Resource)]
pub struct PileGrowth {
    pub total: u32,
}

#[derive(Resource)]
pub struct PileState {
    pub cells: HashSet<UVec3>,
    pub center: UVec3,
    /// Radius of `cells` in whole tiles.
    pub radius: u32,
}

#[derive(Resource)]
pub struct EdgeCells(pub Vec<UVec3>);

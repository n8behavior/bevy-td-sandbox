//! The run that the autosave holds: [`SavedRun`].
//!
//! It is the state of a Classic run as a Building phase starts, when no
//! enemy, drop or shot is left on the field. It holds what the run setup
//! can't rebuild: the grid size, the terrain, the pile, the wave, the
//! stats and records, and each tower's type, cell, tiers, HP, state,
//! targeting mode and cost. It holds no tuning and nothing derived: a load
//! rebuilds each tower from its blueprint and its tiers
//! ([`super::restore`]).
//!
//! bevy_settings writes it to TOML by reflection, so it holds only what
//! TOML can: strings, integers, floats, bools, lists, structs, unit enums
//! and maps with string keys. A name is a `String`, which
//! [`SavedRun::load`] maps back to the game's `&'static str` through the
//! registries. There is no `Option` in it: bevy_settings reads a `None`
//! back only as a field of the settings group itself (`Autosave::run`).
//!
//! The format is these types, the game types they hold by reflection
//! (`Terrain`, `TargetingMode`, `TowerStatus`, `Matchup`, `EnemyCounts`,
//! `ScrapFlow`, `TowerCounts`), the blueprint names and the
//! `UpgradeKind::LABEL`s. A change to any of them raises
//! [`super::SAVE_VERSION`].

use std::collections::{BTreeMap, HashSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::common::constants::{CHUNK_SIZE, GridConfig, PILE_MAX_RADIUS};
use crate::diagnostics::EnemyCounts;
use crate::diagnostics::resources::UNNAMED;
use crate::enemy::components::EnemyRegistry;
use crate::pile::resources::{PileGrowth, PileScrap, PileState};
use crate::stats::enemies::{EnemyTypeRecord, EnemyTypeRecords};
use crate::stats::resources::RunStats;
use crate::stats::towers::{Matchup, RunMoment, TowerRecord, TowerRecords, TowerStatus};
use crate::stats::waves::{ScrapFlow, TowerCounts, WaveRecord, WaveRecords};
use crate::terrain::components::{Terrain, TerrainMap};
use crate::tower::components::{
    TargetingMode, Tower, TowerCost, TowerHealth, TowerId, TowerRegistry, TowerSerials, TowerState,
};
use crate::wave::resources::WaveManager;
use crate::wave::systems::TOTAL_WAVES;

use super::restore::{PendingLoad, SaveTracks};

/// The longest side of a grid that a save may have, in cells, so that a
/// file edited by hand can't ask for a huge map. A grid from a window
/// (`GridConfig::from_window`) is 24 to 56 cells high, and 512 cells wide
/// for a window of 10 240 pixels at the smallest pixel scale.
const MAX_GRID_SIDE: u32 = 512;

/// A Classic run as its Building phase starts.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
pub struct SavedRun {
    /// `WaveManager::current_wave`: the waves beaten. The HUD shows wave
    /// `wave + 1`.
    pub wave: u32,
    pub grid: SavedGrid,
    /// The cells with terrain.
    pub terrain: Vec<SavedTerrain>,
    pub pile: SavedPile,
    pub stats: SavedStats,
    /// The placed towers, rubble included.
    pub towers: Vec<SavedTower>,
}

/// The size of the grid in cells. `pixel_scale` is not saved: it comes
/// from the window of the load.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SavedGrid {
    pub width: u32,
    pub height: u32,
}

/// A grid cell.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SavedCell {
    pub x: i32,
    pub y: i32,
}

/// A cell with terrain.
#[derive(Reflect, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedTerrain {
    pub cell: SavedCell,
    pub terrain: Terrain,
}

/// The pile as the Building phase starts. A Classic pile grows only in
/// Building, so its radius can lag its growth total there. A load restores
/// all three, and the first frame after it grows the pile as the first
/// frame after the save did.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SavedPile {
    /// `PileScrap::amount`, the wallet.
    pub scrap: u32,
    /// `PileGrowth::total`.
    pub growth: u32,
    /// `PileState::radius`.
    pub radius: u32,
}

/// `RunStats`, `TowerRecords`, `EnemyTypeRecords`, `WaveRecords` and
/// `TowerSerials`.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
pub struct SavedStats {
    /// `RunStats::survival_time_secs`. A load sets `start_time` to now
    /// minus it.
    pub survival_secs: f32,
    /// Kills by enemy blueprint.
    pub kills: BTreeMap<String, u32>,
    pub scrap_collected: u32,
    pub scrap_spent: u32,
    pub scrap_refunded: u32,
    pub scrap_stolen: u32,
    pub scrap_expired: u32,
    pub towers_placed: u32,
    pub upgrades: u32,
    pub repairs: u32,
    pub towers_sold: u32,
    /// `TowerRecords`, sold towers included, by kind, then serial.
    pub tower_records: Vec<SavedTowerRecord>,
    /// `EnemyTypeRecords`, by enemy type.
    pub enemy_records: BTreeMap<String, SavedEnemyTypeRecord>,
    /// `WaveRecords`, oldest first.
    pub wave_records: Vec<SavedWaveRecord>,
    /// `TowerSerials`: the last serial handed out for each kind.
    pub serials: BTreeMap<String, u32>,
}

/// A `TowerId`.
#[derive(Reflect, Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedTowerId {
    pub kind: String,
    pub serial: u32,
    pub cell: SavedCell,
}

/// A `TowerRecord`.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct SavedTowerRecord {
    pub id: SavedTowerId,
    /// `TowerRecord::order`.
    pub order: u32,
    pub status: TowerStatus,
    pub invested: u32,
    pub repairs_spent: u32,
    pub returned: u32,
    pub refund: u32,
    /// The wave in which it paid off, or 0 if it has not. A Classic run
    /// notes the wave (`RunMoment::Wave`), from 1.
    pub paid_off_wave: u32,
    pub kill_points: f32,
    pub damage_dealt: f32,
    pub damage_taken: f32,
    /// By enemy type.
    pub matchups: BTreeMap<String, Matchup>,
    pub slow_secs: f32,
    pub rubbled: u32,
    pub repairs: u32,
    pub rubble_secs: f32,
    /// Whether a stretch as rubble is open (`TowerRecord::rubble_since`).
    pub rubble_open: bool,
    /// When the open stretch as rubble started, in seconds from the start
    /// of the run: the clock of the load is another one.
    pub rubble_since: f32,
}

/// An `EnemyTypeRecord`.
#[derive(Reflect, Clone, Debug, Default, PartialEq)]
pub struct SavedEnemyTypeRecord {
    pub spawned: u32,
    pub leaked: u32,
    pub scrap_lost: u32,
    pub alive_secs: f32,
    pub lifetimes: u32,
    /// By tower type.
    pub damage_by_tower: BTreeMap<String, f32>,
    pub damage_by_terrain: Vec<SavedTerrainDamage>,
}

/// The health that one terrain removed from an enemy type.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
pub struct SavedTerrainDamage {
    pub terrain: Terrain,
    pub damage: f32,
}

/// A `WaveRecord`.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct SavedWaveRecord {
    pub wave: u32,
    pub duration_secs: f32,
    /// Per enemy kind.
    pub enemies: BTreeMap<String, EnemyCounts>,
    pub scrap: ScrapFlow,
    pub pile_start: u32,
    pub pile_end: u32,
    pub towers: TowerCounts,
    pub tower_deltas: Vec<SavedTowerRecord>,
}

/// A placed tower.
#[derive(Reflect, Clone, Debug, PartialEq)]
pub struct SavedTower {
    /// Its `TowerId`, whose kind is its blueprint (`TowerName`) and whose
    /// cell is its `GridCell`.
    pub id: SavedTowerId,
    pub rubble: bool,
    /// Its HP over its max (`TowerHealth::fraction`): 1.0 for a tower
    /// without HP (the Tar Pit), and 0.0 for rubble.
    pub hp: f32,
    /// Its `TargetingMode`, or the default for a tower without one (the
    /// Tar Pit and the Magnet).
    pub targeting: TargetingMode,
    /// `TowerCost`: what was paid for it and its upgrades. A sale refunds
    /// a share of it.
    pub cost: u32,
    /// Its tier on each upgrade track it has, by `UpgradeKind::LABEL`.
    pub tiers: BTreeMap<String, u8>,
}

impl From<IVec2> for SavedCell {
    fn from(cell: IVec2) -> Self {
        Self {
            x: cell.x,
            y: cell.y,
        }
    }
}

impl From<SavedCell> for IVec2 {
    fn from(cell: SavedCell) -> Self {
        IVec2::new(cell.x, cell.y)
    }
}

impl SavedRun {
    /// The run in `world` now, or `None` if a resource of a run is missing.
    pub fn capture(world: &mut World) -> Option<Self> {
        let mut towers = world.query_filtered::<EntityRef, With<Tower>>();
        let world = &*world;
        let config = world.get_resource::<GridConfig>()?;
        let mut terrain: Vec<SavedTerrain> = world
            .get_resource::<TerrainMap>()?
            .cells
            .iter()
            .map(|(&cell, &terrain)| SavedTerrain {
                cell: cell.into(),
                terrain,
            })
            .collect();
        terrain.sort_by_key(|saved| (saved.cell.x, saved.cell.y));
        let tracks = world.get_resource::<SaveTracks>()?;
        let mut towers: Vec<SavedTower> = towers
            .iter(world)
            .filter_map(|tower| SavedTower::capture(tower, tracks))
            .collect();
        towers.sort_by(|a, b| (&a.id.kind, a.id.serial).cmp(&(&b.id.kind, b.id.serial)));
        Some(Self {
            wave: world.get_resource::<WaveManager>()?.current_wave,
            grid: SavedGrid {
                width: config.width,
                height: config.height,
            },
            terrain,
            pile: SavedPile {
                scrap: world.get_resource::<PileScrap>()?.amount,
                growth: world.get_resource::<PileGrowth>()?.total,
                radius: world.get_resource::<PileState>()?.radius,
            },
            stats: SavedStats::new(
                world.get_resource::<RunStats>()?,
                world.get_resource::<TowerRecords>()?,
                world.get_resource::<EnemyTypeRecords>()?,
                world.get_resource::<WaveRecords>()?,
                world.get_resource::<TowerSerials>()?,
            ),
            towers,
        })
    }

    /// Checks the run, and gives what its load inserts. The error says why
    /// it can't load: a name of a tower, an enemy or an upgrade track that
    /// this build doesn't have, a cell outside the grid, a tier above its
    /// track's `UpgradeKind::MAX_TIER`, or a value that no run has (a grid
    /// that is not whole chunks, a wave past the last, a pile too big, an
    /// HP outside 0 to 1, two towers on one cell or with one `TowerId`, a
    /// serial past the last one handed out).
    pub fn load(&self, names: &SaveNames) -> Result<PendingLoad, String> {
        let grid = self.grid;
        grid.check()?;
        if self.wave >= TOTAL_WAVES {
            return Err(format!("it is at wave {}, past the last", self.wave + 1));
        }
        for terrain in &self.terrain {
            grid.check_cell(terrain.cell)?;
        }
        if self.pile.radius > PILE_MAX_RADIUS {
            return Err(format!("its pile has radius {}", self.pile.radius));
        }
        let serials: TowerSerials = self
            .stats
            .serials
            .iter()
            .map(|(kind, &serial)| Ok((names.tower(kind)?, serial)))
            .collect::<Result<_, String>>()?;
        let mut cells = HashSet::new();
        let mut ids = HashSet::new();
        for tower in &self.towers {
            let id = tower.check(grid, names, &serials)?;
            if !cells.insert(id.cell) || !ids.insert((id.kind, id.serial)) {
                return Err(format!(
                    "it has two towers on the cell or with the id of {id}"
                ));
            }
        }
        let tower_records = self
            .stats
            .tower_records
            .iter()
            .map(|record| record.load(grid, names, &serials))
            .collect::<Result<_, _>>()?;
        Ok(PendingLoad {
            run: self.clone(),
            stats: self.stats.run_stats(names)?,
            tower_records,
            enemy_records: self
                .stats
                .enemy_records
                .iter()
                .map(|(kind, record)| Ok((names.enemy(kind)?, record.load(names)?)))
                .collect::<Result<_, String>>()?,
            wave_records: WaveRecords {
                waves: self
                    .stats
                    .wave_records
                    .iter()
                    .map(|record| record.load(grid, names, &serials))
                    .collect::<Result<_, _>>()?,
            },
            serials,
        })
    }

    /// The saved tower with the `TowerId` `id`.
    pub fn tower(&self, id: &TowerId) -> Option<&SavedTower> {
        self.towers
            .iter()
            .find(|tower| tower.id.kind == id.kind && tower.id.serial == id.serial)
    }

    /// The terrain of the saved cells.
    pub fn terrain_map(&self) -> TerrainMap {
        TerrainMap {
            cells: self
                .terrain
                .iter()
                .map(|saved| (saved.cell.into(), saved.terrain))
                .collect(),
        }
    }
}

impl SavedGrid {
    /// A grid of whole chunks, which `GridConfig::from_window` makes.
    fn check(self) -> Result<(), String> {
        let fits = |side: u32| {
            side.is_multiple_of(CHUNK_SIZE) && (CHUNK_SIZE..=MAX_GRID_SIDE).contains(&side)
        };
        if fits(self.width) && fits(self.height) {
            Ok(())
        } else {
            Err(format!("its grid is {}x{} cells", self.width, self.height))
        }
    }

    fn check_cell(self, cell: SavedCell) -> Result<(), String> {
        let inside = |at: i32, side: u32| u32::try_from(at).is_ok_and(|at| at < side);
        if inside(cell.x, self.width) && inside(cell.y, self.height) {
            Ok(())
        } else {
            Err(format!(
                "cell ({}, {}) is outside its {}x{} grid",
                cell.x, cell.y, self.width, self.height
            ))
        }
    }
}

impl SavedStats {
    fn new(
        stats: &RunStats,
        towers: &TowerRecords,
        enemies: &EnemyTypeRecords,
        waves: &WaveRecords,
        serials: &TowerSerials,
    ) -> Self {
        let record = |record| SavedTowerRecord::new(record, stats.start_time);
        let mut tower_records: Vec<SavedTowerRecord> = towers.iter().map(record).collect();
        tower_records.sort_by(|a, b| (&a.id.kind, a.id.serial).cmp(&(&b.id.kind, b.id.serial)));
        Self {
            survival_secs: stats.survival_time_secs,
            kills: stats
                .kills
                .iter()
                .map(|(&kind, &count)| (kind.to_string(), count))
                .collect(),
            scrap_collected: stats.scrap_collected,
            scrap_spent: stats.scrap_spent,
            scrap_refunded: stats.scrap_refunded,
            scrap_stolen: stats.scrap_stolen,
            scrap_expired: stats.scrap_expired,
            towers_placed: stats.towers_placed,
            upgrades: stats.upgrades,
            repairs: stats.repairs,
            towers_sold: stats.towers_sold,
            tower_records,
            enemy_records: enemies
                .iter()
                .map(|(kind, record)| (kind.to_string(), SavedEnemyTypeRecord::new(record)))
                .collect(),
            wave_records: waves
                .waves
                .iter()
                .map(|wave| SavedWaveRecord::new(wave, stats.start_time))
                .collect(),
            serials: serials
                .iter()
                .map(|(kind, serial)| (kind.to_string(), serial))
                .collect(),
        }
    }

    /// The `RunStats`, with `start_time` 0: the run setup sets it.
    fn run_stats(&self, names: &SaveNames) -> Result<RunStats, String> {
        Ok(RunStats {
            start_time: 0.0,
            survival_time_secs: self.survival_secs,
            kills: self
                .kills
                .iter()
                .map(|(kind, &count)| Ok((names.enemy(kind)?, count)))
                .collect::<Result<_, String>>()?,
            scrap_collected: self.scrap_collected,
            scrap_spent: self.scrap_spent,
            scrap_refunded: self.scrap_refunded,
            scrap_stolen: self.scrap_stolen,
            scrap_expired: self.scrap_expired,
            towers_placed: self.towers_placed,
            upgrades: self.upgrades,
            repairs: self.repairs,
            towers_sold: self.towers_sold,
        })
    }
}

impl SavedTowerId {
    fn new(id: &TowerId) -> Self {
        Self {
            kind: id.kind.to_string(),
            serial: id.serial,
            cell: id.cell.into(),
        }
    }

    /// The `TowerId`, of a kind of this build, on a cell of `grid`, with a
    /// serial that `serials` has handed out.
    fn load(
        &self,
        grid: SavedGrid,
        names: &SaveNames,
        serials: &TowerSerials,
    ) -> Result<TowerId, String> {
        grid.check_cell(self.cell)?;
        let id = TowerId {
            kind: names.tower(&self.kind)?,
            serial: self.serial,
            cell: self.cell.into(),
        };
        let last = serials
            .iter()
            .find(|&(kind, _)| kind == id.kind)
            .map_or(0, |(_, serial)| serial);
        if id.serial == 0 || id.serial > last {
            return Err(format!(
                "{id} has a serial that the run did not hand out: its last is {last}"
            ));
        }
        Ok(id)
    }
}

impl SavedTowerRecord {
    /// The saved form of `record` of a run that started at `start_time`
    /// (`Time::elapsed_secs`).
    fn new(record: &TowerRecord, start_time: f32) -> Self {
        Self {
            id: SavedTowerId::new(&record.id),
            order: record.order as u32,
            status: record.status,
            invested: record.invested,
            repairs_spent: record.repairs_spent,
            returned: record.returned,
            refund: record.refund,
            paid_off_wave: match record.paid_off {
                Some(RunMoment::Wave(wave)) => wave,
                _ => 0,
            },
            kill_points: record.kill_points,
            damage_dealt: record.damage_dealt,
            damage_taken: record.damage_taken,
            matchups: record
                .matchups
                .iter()
                .map(|(&kind, &matchup)| (kind.to_string(), matchup))
                .collect(),
            slow_secs: record.slow_secs,
            rubbled: record.rubbled,
            repairs: record.repairs,
            rubble_secs: record.rubble_secs,
            rubble_open: record.rubble_since.is_some(),
            rubble_since: record.rubble_since.map_or(0.0, |since| since - start_time),
        }
    }

    /// The record, with its open time as rubble from the start of the run:
    /// `PendingLoad::records_from` puts it on the clock of the load.
    fn load(
        &self,
        grid: SavedGrid,
        names: &SaveNames,
        serials: &TowerSerials,
    ) -> Result<TowerRecord, String> {
        Ok(TowerRecord {
            id: self.id.load(grid, names, serials)?,
            order: self.order as usize,
            status: self.status,
            invested: self.invested,
            repairs_spent: self.repairs_spent,
            returned: self.returned,
            refund: self.refund,
            paid_off: (self.paid_off_wave > 0).then_some(RunMoment::Wave(self.paid_off_wave)),
            kill_points: self.kill_points,
            damage_dealt: self.damage_dealt,
            damage_taken: self.damage_taken,
            matchups: self
                .matchups
                .iter()
                .map(|(kind, &matchup)| Ok((names.enemy(kind)?, matchup)))
                .collect::<Result<_, String>>()?,
            slow_secs: self.slow_secs,
            rubbled: self.rubbled,
            repairs: self.repairs,
            rubble_secs: self.rubble_secs,
            rubble_since: self.rubble_open.then_some(self.rubble_since),
        })
    }
}

impl SavedEnemyTypeRecord {
    fn new(record: &EnemyTypeRecord) -> Self {
        let mut damage_by_terrain: Vec<SavedTerrainDamage> = record
            .damage_by_terrain
            .iter()
            .map(|(&terrain, &damage)| SavedTerrainDamage { terrain, damage })
            .collect();
        damage_by_terrain.sort_by_key(|saved| saved.terrain as u8);
        Self {
            spawned: record.spawned,
            leaked: record.leaked,
            scrap_lost: record.scrap_lost,
            alive_secs: record.alive_secs,
            lifetimes: record.lifetimes,
            damage_by_tower: record
                .damage_by_tower
                .iter()
                .map(|(&kind, &damage)| (kind.to_string(), damage))
                .collect(),
            damage_by_terrain,
        }
    }

    fn load(&self, names: &SaveNames) -> Result<EnemyTypeRecord, String> {
        Ok(EnemyTypeRecord {
            spawned: self.spawned,
            leaked: self.leaked,
            scrap_lost: self.scrap_lost,
            alive_secs: self.alive_secs,
            lifetimes: self.lifetimes,
            damage_by_tower: self
                .damage_by_tower
                .iter()
                .map(|(kind, &damage)| Ok((names.tower(kind)?, damage)))
                .collect::<Result<_, String>>()?,
            damage_by_terrain: self
                .damage_by_terrain
                .iter()
                .map(|saved| (saved.terrain, saved.damage))
                .collect(),
        })
    }
}

impl SavedWaveRecord {
    fn new(record: &WaveRecord, start_time: f32) -> Self {
        Self {
            wave: record.wave,
            duration_secs: record.duration_secs,
            enemies: record
                .enemies
                .iter()
                .map(|(&kind, &counts)| (kind.to_string(), counts))
                .collect(),
            scrap: record.scrap,
            pile_start: record.pile_start,
            pile_end: record.pile_end,
            towers: record.towers,
            tower_deltas: record
                .tower_deltas
                .iter()
                .map(|delta| SavedTowerRecord::new(delta, start_time))
                .collect(),
        }
    }

    fn load(
        &self,
        grid: SavedGrid,
        names: &SaveNames,
        serials: &TowerSerials,
    ) -> Result<WaveRecord, String> {
        Ok(WaveRecord {
            wave: self.wave,
            duration_secs: self.duration_secs,
            enemies: self
                .enemies
                .iter()
                .map(|(kind, &counts)| Ok((names.enemy(kind)?, counts)))
                .collect::<Result<_, String>>()?,
            scrap: self.scrap,
            pile_start: self.pile_start,
            pile_end: self.pile_end,
            towers: self.towers,
            tower_deltas: self
                .tower_deltas
                .iter()
                .map(|delta| delta.load(grid, names, serials))
                .collect::<Result<_, _>>()?,
        })
    }
}

impl SavedTower {
    /// The saved form of a placed tower, or `None` for a preview.
    fn capture(tower: EntityRef, tracks: &SaveTracks) -> Option<Self> {
        let id = tower.get::<TowerId>()?;
        let state = tower.get::<TowerState>()?;
        if !state.is_placed() {
            return None;
        }
        Some(Self {
            id: SavedTowerId::new(id),
            rubble: *state == TowerState::Rubble,
            hp: tower
                .get::<TowerHealth>()
                .map_or(1.0, TowerHealth::fraction),
            targeting: tower.get::<TargetingMode>().copied().unwrap_or_default(),
            cost: tower.get::<TowerCost>().map_or(0, |cost| cost.0),
            tiers: tracks.tiers_of(tower),
        })
    }

    /// Its tier on the track `label`: 0 if it has none saved.
    pub fn tier(&self, label: &str) -> u8 {
        self.tiers.get(label).copied().unwrap_or(0)
    }

    /// Checks the tower, and gives its `TowerId`.
    fn check(
        &self,
        grid: SavedGrid,
        names: &SaveNames,
        serials: &TowerSerials,
    ) -> Result<TowerId, String> {
        let id = self.id.load(grid, names, serials)?;
        if !(0.0..=1.0).contains(&self.hp) {
            return Err(format!("{id} has HP {}", self.hp));
        }
        for (label, &tier) in &self.tiers {
            let max = names
                .tracks
                .max_tier(label)
                .ok_or_else(|| format!("it names an unknown upgrade track `{label}`"))?;
            if tier > max {
                return Err(format!(
                    "{id} is at tier {tier} of `{label}`, above its maximum {max}"
                ));
            }
        }
        Ok(id)
    }
}

/// The names that a save may hold, of this build: the tower and enemy
/// blueprints, and the upgrade tracks.
#[derive(SystemParam)]
pub struct SaveNames<'w> {
    towers: Res<'w, TowerRegistry>,
    enemies: Res<'w, EnemyRegistry>,
    tracks: Res<'w, SaveTracks>,
}

impl SaveNames<'_> {
    /// The name of the tower blueprint `name`.
    fn tower(&self, name: &str) -> Result<&'static str, String> {
        self.towers
            .lookup(name)
            .map(|blueprint| blueprint.name)
            .ok_or_else(|| format!("it names an unknown tower `{name}`"))
    }

    /// The name of the enemy blueprint `name`, or the diagnostics' kind of
    /// an enemy without one.
    fn enemy(&self, name: &str) -> Result<&'static str, String> {
        if name == UNNAMED {
            return Ok(UNNAMED);
        }
        self.enemies
            .lookup(name)
            .map(|blueprint| blueprint.name)
            .ok_or_else(|| format!("it names an unknown enemy `{name}`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save of any window's grid loads: the grid a window gives fits the
    /// bound on a saved grid.
    #[test]
    fn the_grid_of_each_window_fits_a_save() {
        for (width, height) in [
            (800.0, 600.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (2560.0, 1080.0),
            (3840.0, 2160.0),
            (5120.0, 1440.0),
            (7680.0, 4320.0),
            (11_520.0, 2160.0),
            (1080.0, 1920.0),
        ] {
            let config = GridConfig::from_window(width, height);
            let grid = SavedGrid {
                width: config.width,
                height: config.height,
            };
            assert_eq!(grid.check(), Ok(()), "{width}x{height}: {grid:?}");
        }
    }

    #[test]
    fn a_grid_that_is_not_whole_chunks_or_is_too_big_does_not_fit() {
        for (width, height) in [(0, 32), (64, 30), (64, MAX_GRID_SIDE + CHUNK_SIZE)] {
            assert!(
                SavedGrid { width, height }.check().is_err(),
                "{width}x{height}"
            );
        }
    }
}

//! Load: the run setup builds the saved run instead of a new one.
//!
//! The main menu checks the autosave when `L` is pressed, and inserts what
//! its load needs as [`PendingLoad`]. The `OnEnter(GameState::Playing)`
//! setup reads it: the grid takes the saved size, the terrain the saved
//! cells, and the pile, the wave, the stats, the records and the serials
//! the saved values. Then [`restore_towers`] places each saved tower, and
//! each upgrade track restores its tier ([`TrackSavePlugin`]). Leaving the
//! setup, on `OnEnter(PlayPhase::Building)`, removes `PendingLoad`.
//!
//! A tower is rebuilt from the tuning files of this build: if they are
//! unchanged since the save, it equals the saved tower. Its `TowerCost`
//! is the saved one, so a sale refunds the same share of what the player
//! paid as before the save.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use bevy::prelude::*;

use crate::states::GameState;
use crate::stats::enemies::EnemyTypeRecords;
use crate::stats::resources::RunStats;
use crate::stats::towers::{TowerRecord, TowerRecords};
use crate::stats::waves::WaveRecords;
use crate::tower::components::{
    Restored, TargetingMode, TowerHealth, TowerId, TowerRegistry, TowerSerials, TowerState,
};
use crate::tower::placement::{PlaceTower, spawn_preview};
use crate::tower::upgrade::{UpgradeApplied, UpgradeKind, UpgradeTrack};

use super::run::SavedRun;

/// A checked saved run that the next run setup loads, with its stats and
/// records under the game's names. The run setup reads it, and the
/// Building phase that follows removes it.
#[derive(Resource, Debug)]
pub struct PendingLoad {
    /// The saved run: its grid, terrain, pile, wave and towers.
    pub run: SavedRun,
    /// `RunStats` with `start_time` 0: `init_stats` sets it to now minus
    /// the survival time.
    pub stats: RunStats,
    /// The tower records, with each open time as rubble from the start of
    /// the run: [`Self::records_from`] puts them on the clock.
    pub tower_records: TowerRecords,
    pub enemy_records: EnemyTypeRecords,
    /// The wave records, whose tower deltas are tower records too.
    pub wave_records: WaveRecords,
    pub serials: TowerSerials,
}

impl PendingLoad {
    /// Its tower and wave records on the clock (`Time::elapsed_secs`) of a
    /// run that started at `start_time`: an open time as rubble starts
    /// that much later than in the save, which counts from the run's start.
    pub fn records_from(&self, start_time: f32) -> (TowerRecords, WaveRecords) {
        let on_clock = |record: &TowerRecord| TowerRecord {
            rubble_since: record.rubble_since.map(|since| start_time + since),
            ..record.clone()
        };
        let mut waves = self.wave_records.clone();
        for wave in &mut waves.waves {
            wave.tower_deltas = wave.tower_deltas.iter().map(on_clock).collect();
        }
        (self.tower_records.iter().map(on_clock).collect(), waves)
    }
}

/// One upgrade track whose tier a save holds.
struct SaveTrack {
    /// `UpgradeKind::LABEL`, the track's key in `SavedTower::tiers`.
    label: &'static str,
    max_tier: u8,
    /// The tower's tier on the track, or `None` if it has no such track.
    tier_of: fn(EntityRef) -> Option<u8>,
}

/// The upgrade tracks whose tiers a save holds, keyed by
/// `UpgradeKind::LABEL`. Each track adds itself with [`TrackSavePlugin`].
#[derive(Resource, Default)]
pub struct SaveTracks(Vec<SaveTrack>);

impl SaveTracks {
    fn add<K: UpgradeKind>(&mut self) {
        self.0.push(SaveTrack {
            label: K::LABEL,
            max_tier: K::MAX_TIER,
            tier_of: |tower| tower.get::<UpgradeTrack<K>>().map(|track| track.tier),
        });
    }

    /// The highest tier of the track `label`, or `None` for an unknown
    /// track.
    pub fn max_tier(&self, label: &str) -> Option<u8> {
        self.0
            .iter()
            .find(|track| track.label == label)
            .map(|track| track.max_tier)
    }

    /// The tower's tier on each track it has.
    pub fn tiers_of(&self, tower: EntityRef) -> BTreeMap<String, u8> {
        self.0
            .iter()
            .filter_map(|track| Some((track.label.to_string(), (track.tier_of)(tower)?)))
            .collect()
    }
}

/// Saves and restores the tier of the upgrade track `K`. A track adds it
/// next to its `apply_track_upgrade::<K>`, and needs no other save code,
/// but for one rule: a scaler of the track with an effect of play only (a
/// flash, a sound) skips a tower that is `Restored`.
pub struct TrackSavePlugin<K>(PhantomData<fn() -> K>);

impl<K> Default for TrackSavePlugin<K> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<K: UpgradeKind> Plugin for TrackSavePlugin<K> {
    fn build(&self, app: &mut App) {
        app.init_resource::<SaveTracks>();
        app.world_mut().resource_mut::<SaveTracks>().add::<K>();
        app.add_systems(
            OnEnter(GameState::Playing),
            restore_track::<K>.after(restore_towers),
        );
    }
}

/// On entering `Playing` for a load, places each saved tower: its
/// blueprint's preview ([`spawn_preview`]) becomes a placed tower
/// ([`PlaceTower`]) with its saved `TowerId` and `TowerCost`, as a
/// placement does, but nothing is spent, counted or recorded. Then it sets
/// the saved HP, which an upgrade keeps as a fraction, the targeting mode
/// and rubble, and marks the tower [`Restored`]. Its tiers come after it,
/// from [`restore_track`].
pub fn restore_towers(
    mut commands: Commands,
    load: Option<Res<PendingLoad>>,
    registry: Res<TowerRegistry>,
) {
    let Some(load) = load else { return };
    for saved in &load.run.towers {
        let Some(blueprint) = registry.lookup(&saved.id.kind) else {
            continue;
        };
        let id = TowerId {
            kind: blueprint.name,
            serial: saved.id.serial,
            cell: saved.id.cell.into(),
        };
        let (hp, targeting, rubble) = (saved.hp, saved.targeting, saved.rubble);
        let tower = spawn_preview(&mut commands, blueprint);
        commands
            .entity(tower)
            .queue(PlaceTower::new(blueprint, id, saved.cost))
            .queue(move |mut tower: EntityWorldMut| {
                if let Some(mut health) = tower.get_mut::<TowerHealth>() {
                    health.current = if rubble { 0.0 } else { health.max * hp };
                }
                if let Some(mut mode) = tower.get_mut::<TargetingMode>() {
                    *mode = targeting;
                }
                if rubble {
                    tower.insert(TowerState::Rubble);
                }
                tower.insert(Restored);
            });
    }
}

/// On entering `Playing` for a load, after [`restore_towers`]: sets each
/// restored tower's tier on the track `K`, and writes one
/// `UpgradeApplied<K>` from tier 0 to it. The track's scalers apply it in
/// the next `Update` as they apply an upgrade, from the tables of this
/// build.
pub fn restore_track<K: UpgradeKind>(
    load: Option<Res<PendingLoad>>,
    mut towers: Query<(Entity, &TowerId, &mut UpgradeTrack<K>), With<Restored>>,
    mut upgrades: MessageWriter<UpgradeApplied<K>>,
) {
    let Some(load) = load else { return };
    for (tower, id, mut track) in &mut towers {
        let tier = load.run.tower(id).map_or(0, |saved| saved.tier(K::LABEL));
        if tier > 0 {
            track.tier = tier;
            upgrades.write(UpgradeApplied::new(tower, 0, tier));
        }
    }
}

/// On entering the Building phase, the end of the run setup: the load is
/// done.
pub fn end_load(mut commands: Commands) {
    commands.remove_resource::<PendingLoad>();
}

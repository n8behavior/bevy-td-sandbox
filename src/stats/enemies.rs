//! What happened to each enemy type during the run: [`EnemyTypeRecords`],
//! keyed by `EnemyName`, so a new enemy type needs no code change.
//!
//! The kills of each type are `RunStats::kills`; they aren't counted here
//! again. The rest is counted:
//!
//! - spawned, on `EnemySpawned`, which also fires for the Shamblers that a
//!   splitting Boss leaves behind
//!   ([`super::systems::on_enemy_spawned_stats`]);
//! - leaked and the scrap lost, on `EnemyEscaped`
//!   ([`super::systems::on_enemy_escaped_stats`]);
//! - the time alive, from the spawn time an enemy carries ([`SpawnedAt`])
//!   to its `EnemyDied` or its `EnemyEscaped`;
//! - the damage taken from each tower type and each terrain, from the
//!   `DamageDealt` records ([`super::systems::count_enemy_type_records`]).

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::diagnostics::resources::kind_name;
use crate::records::{DamageDealt, DamageSource};
use crate::terrain::components::Terrain;

/// When an enemy spawned, in `Time<Virtual>::elapsed_secs`. Inserted on its
/// `EnemySpawned`. Waves spawn and enemies die in `FixedUpdate`, where
/// `Time` is the fixed clock, so its spawn and its end both read
/// `Time<Virtual>`.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct SpawnedAt(pub f32);

impl SpawnedAt {
    /// The seconds from the spawn to `now`, in `Time<Virtual>::elapsed_secs`.
    pub fn secs_until(self, now: f32) -> f32 {
        (now - self.0).max(0.0)
    }
}

/// What happened to the enemies of one type during the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnemyTypeRecord {
    /// Enemies spawned, the Shamblers of a splitting Boss included.
    pub spawned: u32,
    /// Enemies that escaped off the map: thieves that got away.
    pub leaked: u32,
    /// Scrap that its escaping thieves carried off the map, their
    /// `StolenScrap`. A thief killed first drops it instead.
    pub scrap_lost: u32,
    /// Seconds from spawn to death or escape, of all its enemies that died
    /// or escaped.
    pub alive_secs: f32,
    /// The enemies whose time is in [`Self::alive_secs`]. An enemy still
    /// on the field when the run ends has none.
    pub lifetimes: u32,
    /// Health that each tower type (`TowerName`, `TowerId::kind`) removed
    /// from them, after armor, without overkill.
    pub damage_by_tower: HashMap<&'static str, f32>,
    /// Health that each terrain removed from them: damage from no tower.
    pub damage_by_terrain: HashMap<Terrain, f32>,
}

impl EnemyTypeRecord {
    /// The average time alive of its enemies that died or escaped, or
    /// `None` if none did.
    pub fn average_alive_secs(&self) -> Option<f32> {
        (self.lifetimes > 0).then(|| self.alive_secs / self.lifetimes as f32)
    }

    /// Health removed from them by every source: towers and terrain.
    pub fn damage_taken(&self) -> f32 {
        self.damage_by_tower.values().sum::<f32>() + self.damage_by_terrain.values().sum::<f32>()
    }

    /// The tower type that removed the most health from them, with its
    /// share of the health that every source removed (terrain included),
    /// from 0 to 1. A tie goes to the name first in alphabetical order.
    /// `None` if no tower damaged them.
    pub fn top_tower(&self) -> Option<(&'static str, f32)> {
        let total = self.damage_taken();
        self.damage_by_tower
            .iter()
            .filter(|(_, damage)| **damage > 0.0)
            .max_by(|(a_kind, a), (b_kind, b)| a.total_cmp(b).then_with(|| b_kind.cmp(a_kind)))
            .map(|(&kind, damage)| (kind, damage / total))
    }
}

/// The record of each enemy type of this run, keyed by `EnemyName`. A
/// fresh one is inserted when a run starts, or the saved one when it is a
/// load.
#[derive(Resource, Clone, Default, Debug)]
pub struct EnemyTypeRecords(HashMap<&'static str, EnemyTypeRecord>);

/// The records of a saved run, by enemy type.
impl FromIterator<(&'static str, EnemyTypeRecord)> for EnemyTypeRecords {
    fn from_iter<I: IntoIterator<Item = (&'static str, EnemyTypeRecord)>>(records: I) -> Self {
        Self(records.into_iter().collect())
    }
}

impl EnemyTypeRecords {
    /// The record of the enemy type `kind`, if anything happened to it.
    pub fn get(&self, kind: &str) -> Option<&EnemyTypeRecord> {
        self.0.get(kind)
    }

    /// Every enemy type and its record, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &EnemyTypeRecord)> {
        self.0.iter().map(|(&kind, record)| (kind, record))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The record of the enemy type `kind`, an `EnemyName` or a record's
    /// copy of it.
    fn record(&mut self, kind: Option<&'static str>) -> &mut EnemyTypeRecord {
        self.0.entry(kind_name(kind)).or_default()
    }

    /// Counts an enemy spawned.
    pub fn count_spawn(&mut self, kind: Option<&'static str>) {
        self.record(kind).spawned += 1;
    }

    /// Adds the time alive of an enemy that died or escaped, `secs` from
    /// its spawn.
    pub fn count_lifetime(&mut self, kind: Option<&'static str>, secs: f32) {
        let record = self.record(kind);
        record.alive_secs += secs;
        record.lifetimes += 1;
    }

    /// Counts an enemy that escaped with `stolen` scrap.
    pub fn count_escape(&mut self, kind: Option<&'static str>, stolen: u32) {
        let record = self.record(kind);
        record.leaked += 1;
        record.scrap_lost += stolen;
    }

    /// Adds the health a hit removed to its source: the tower's type, or
    /// the terrain.
    pub fn count_damage(&mut self, hit: &DamageDealt) {
        let record = self.record(hit.target_kind);
        match hit.source {
            DamageSource::Tower(tower) => {
                *record.damage_by_tower.entry(tower.kind).or_default() += hit.dealt;
            }
            DamageSource::Terrain(terrain) => {
                *record.damage_by_terrain.entry(terrain).or_default() += hit.dealt;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tower::components::TowerId;

    fn tower(kind: &'static str, serial: u32) -> DamageSource {
        DamageSource::Tower(TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 3),
        })
    }

    const RADIOACTIVE: DamageSource = DamageSource::Terrain(Terrain::Radioactive);

    fn hit(source: DamageSource, kind: &'static str, dealt: f32) -> DamageDealt {
        DamageDealt {
            source,
            target: Entity::PLACEHOLDER,
            target_kind: Some(kind),
            raw: dealt + 3.0,
            dealt,
            overkill: 3.0,
        }
    }

    #[test]
    fn damage_counts_for_the_tower_type_and_terrain_for_itself() {
        let mut records = EnemyTypeRecords::default();
        records.count_damage(&hit(tower("Railgun", 1), "Brute", 60.0));
        records.count_damage(&hit(tower("Railgun", 2), "Brute", 40.0));
        records.count_damage(&hit(tower("ScrapGun", 1), "Brute", 30.0));
        records.count_damage(&hit(RADIOACTIVE, "Brute", 70.0));
        records.count_damage(&hit(tower("ScrapGun", 1), "Runner", 12.0));

        let brute = records.get("Brute").unwrap();
        assert_eq!(brute.damage_by_tower.len(), 2, "one entry per tower type");
        assert_eq!(brute.damage_by_tower["Railgun"], 100.0, "dealt, not raw");
        assert_eq!(brute.damage_by_tower["ScrapGun"], 30.0);
        assert_eq!(
            brute.damage_by_terrain[&Terrain::Radioactive],
            70.0,
            "terrain is its own source"
        );
        assert_eq!(brute.damage_taken(), 200.0);
        assert_eq!(records.get("Runner").unwrap().damage_taken(), 12.0);
    }

    #[test]
    fn the_top_tower_type_has_its_share_of_all_the_damage_terrain_included() {
        let mut records = EnemyTypeRecords::default();
        records.count_damage(&hit(RADIOACTIVE, "Brute", 90.0));
        records.count_damage(&hit(tower("ScrapGun", 1), "Brute", 30.0));
        records.count_damage(&hit(tower("Railgun", 1), "Brute", 80.0));

        assert_eq!(
            records.get("Brute").unwrap().top_tower(),
            Some(("Railgun", 0.4)),
            "a tower type, though terrain dealt more"
        );

        records.count_damage(&hit(tower("ScrapGun", 2), "Brute", 50.0));
        assert_eq!(
            records.get("Brute").unwrap().top_tower(),
            Some(("Railgun", 80.0 / 250.0)),
            "a tie goes to the first name"
        );
    }

    #[test]
    fn a_type_that_no_tower_damaged_has_no_top_tower() {
        let mut records = EnemyTypeRecords::default();
        records.count_spawn(Some("Runner"));
        assert_eq!(records.get("Runner").unwrap().top_tower(), None);
        records.count_damage(&hit(RADIOACTIVE, "Runner", 20.0));
        assert_eq!(records.get("Runner").unwrap().top_tower(), None);
    }

    #[test]
    fn the_average_time_alive_is_over_the_enemies_that_died_or_escaped() {
        let mut records = EnemyTypeRecords::default();
        for _ in 0..3 {
            records.count_spawn(Some("Runner"));
        }
        assert_eq!(records.get("Runner").unwrap().average_alive_secs(), None);

        records.count_lifetime(Some("Runner"), 10.0);
        records.count_lifetime(Some("Runner"), 25.0);
        let runner = records.get("Runner").unwrap();
        assert_eq!(runner.lifetimes, 2, "the third is still alive");
        assert_eq!(runner.average_alive_secs(), Some(17.5));
    }

    #[test]
    fn an_escape_counts_a_leak_and_the_scrap_it_carried_off() {
        let mut records = EnemyTypeRecords::default();
        records.count_escape(Some("Shambler"), 12);
        records.count_escape(Some("Shambler"), 0);
        let shambler = records.get("Shambler").unwrap();
        assert_eq!(shambler.leaked, 2);
        assert_eq!(shambler.scrap_lost, 12);
    }

    #[test]
    fn an_enemy_without_a_name_counts_as_unnamed() {
        let mut records = EnemyTypeRecords::default();
        records.count_spawn(None);
        assert_eq!(records.get(kind_name(None)).unwrap().spawned, 1);
    }

    #[test]
    fn time_alive_never_runs_backward() {
        assert_eq!(SpawnedAt(4.0).secs_until(10.5), 6.5);
        assert_eq!(SpawnedAt(4.0).secs_until(3.0), 0.0);
    }
}

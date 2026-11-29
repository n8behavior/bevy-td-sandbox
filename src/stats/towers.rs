//! What each placed tower did during the run: [`TowerRecords`].
//!
//! The record of a tower starts when its `TowerPlaced` is read, and it
//! outlives the tower: a sold tower keeps its record, with the status
//! [`TowerStatus::Sold`], until the next run starts.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::endless::resources::EndlessSpawner;
use crate::records::{
    Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, TowerDamaged, TowerPlaced,
    TowerSold,
};
use crate::states::GameMode;
use crate::tower::components::TowerId;
use crate::wave::resources::WaveManager;

/// What a placed tower is now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TowerStatus {
    #[default]
    Active,
    /// Destroyed by enemies, and still on the map until it is repaired or
    /// sold.
    Rubble,
    Sold,
}

/// A moment of the run, as the HUD shows it: the wave number in Classic,
/// the run time in Endless.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RunMoment {
    /// The 1-indexed wave number, `WaveManager::current_wave + 1`.
    Wave(u32),
    /// Seconds since the run started, `EndlessSpawner::elapsed_time`.
    Time(f32),
}

impl RunMoment {
    /// The moment the HUD shows now, or `None` when the mode's resource is
    /// missing.
    pub fn now(
        mode: GameMode,
        waves: Option<&WaveManager>,
        endless: Option<&EndlessSpawner>,
    ) -> Option<Self> {
        match mode {
            GameMode::Classic => waves.map(|waves| Self::Wave(waves.current_wave + 1)),
            GameMode::Endless => endless.map(|spawner| Self::Time(spawner.elapsed_time)),
        }
    }
}

/// What one placed tower did during the run.
#[derive(Clone, Debug, PartialEq)]
pub struct TowerRecord {
    pub id: TowerId,
    pub status: TowerStatus,
    /// Scrap paid for the placement and the upgrades of every track, like
    /// `TowerCost`.
    pub invested: u32,
    /// Scrap paid for repairs.
    pub repairs_spent: u32,
    /// Scrap that reached the pile because of this tower: the drops of its
    /// kills, whoever picked them up, and the drops of other kills that it
    /// picked up. Each drop counts once.
    pub returned: u32,
    /// Scrap its sale returned to the pile.
    pub refund: u32,
    /// When [`Self::net`] first reached 0. Kept once set.
    pub paid_off: Option<RunMoment>,
    /// Enemies it gave the killing blow.
    pub kills: u32,
    /// Health it removed from enemies, after armor, without overkill.
    pub damage_dealt: f32,
    /// Health enemies removed from it.
    pub damage_taken: f32,
    /// Enemy-seconds spent inside its slow aura while it was operational:
    /// two enemies inside for 1 s count 2 s.
    pub slow_secs: f32,
}

impl TowerRecord {
    /// The record of a tower just placed, before its placement is counted.
    pub fn new(id: TowerId) -> Self {
        Self {
            id,
            status: TowerStatus::Active,
            invested: 0,
            repairs_spent: 0,
            returned: 0,
            refund: 0,
            paid_off: None,
            kills: 0,
            damage_dealt: 0.0,
            damage_taken: 0.0,
            slow_secs: 0.0,
        }
    }

    /// Everything spent on the tower: placement, upgrades and repairs.
    pub fn cost(&self) -> u32 {
        self.invested + self.repairs_spent
    }

    /// Everything the tower brought back: [`Self::returned`] plus the
    /// refund of its sale.
    pub fn total_return(&self) -> u32 {
        self.returned + self.refund
    }

    /// Return minus cost, in scrap.
    pub fn net(&self) -> i64 {
        i64::from(self.total_return()) - i64::from(self.cost())
    }

    /// Notes `now` as the moment the tower paid off, the first time its net
    /// is at least 0. Only a return raises the net, so only a return calls
    /// it.
    fn note_paid_off(&mut self, now: Option<RunMoment>) {
        if self.paid_off.is_none() && self.net() >= 0 {
            self.paid_off = now;
        }
    }
}

/// The record of each tower placed in this run, keyed by its `TowerId`.
/// The only copy: no tower carries its stats, so a record survives the sale
/// and the end of the run. A fresh one is inserted when a run starts.
///
/// The gameplay records (`crate::records`) update it in
/// [`super::systems::count_tower_records`]. The few facts that no record
/// carries are added where they happen: upgrade costs in
/// `apply_track_upgrade`, repair costs in `apply_repair`, and slow time in
/// `slow_aura`. Sources without a `TowerId` (the pile, terrain) have no
/// record.
#[derive(Resource, Default, Debug)]
pub struct TowerRecords(HashMap<TowerId, TowerRecord>);

impl TowerRecords {
    /// The record of `tower`, if it was placed in this run.
    pub fn get(&self, tower: &TowerId) -> Option<&TowerRecord> {
        self.0.get(tower)
    }

    /// Every record, in no particular order.
    pub fn iter(&self) -> impl Iterator<Item = &TowerRecord> {
        self.0.values()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Starts the record of a placed tower, with its placement cost.
    pub fn count_placed(&mut self, placed: &TowerPlaced) {
        let record = self
            .0
            .entry(placed.tower)
            .or_insert_with(|| TowerRecord::new(placed.tower));
        record.invested += placed.cost;
    }

    /// Adds the cost of an upgrade, on any track, to `tower`'s investment.
    pub fn count_upgrade(&mut self, tower: &TowerId, cost: u32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.invested += cost;
        }
    }

    /// Adds the cost of a repair. A repair leaves the tower active, rubble
    /// or not.
    pub fn count_repair(&mut self, tower: &TowerId, cost: u32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.repairs_spent += cost;
            record.status = TowerStatus::Active;
        }
    }

    /// Adds `enemy_secs` of slow time: the enemies inside the aura times the
    /// time they spent there.
    pub fn count_slow(&mut self, tower: &TowerId, enemy_secs: f32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.slow_secs += enemy_secs;
        }
    }

    /// Adds the health a tower's hit removed.
    pub fn count_damage(&mut self, hit: &DamageDealt) {
        if let DamageSource::Tower(tower) = hit.source
            && let Some(record) = self.0.get_mut(&tower)
        {
            record.damage_dealt += hit.dealt;
        }
    }

    /// Counts a kill for the tower that gave the killing blow.
    pub fn count_kill(&mut self, kill: &EnemyKilled) {
        if let Some(DamageSource::Tower(tower)) = kill.killer
            && let Some(record) = self.0.get_mut(&tower)
        {
            record.kills += 1;
        }
    }

    /// Adds a picked-up drop to the return of the tower whose kill made it,
    /// and to the return of the tower that picked it up, once for a tower
    /// that is both.
    pub fn count_pickup(&mut self, pickup: &ScrapCollected, now: Option<RunMoment>) {
        let killer = match pickup.dropped_by {
            Some(DamageSource::Tower(tower)) => Some(tower),
            _ => None,
        };
        if let Some(tower) = killer {
            self.add_return(&tower, pickup.amount, now);
        }
        if let Collector::Tower(tower) = pickup.collector
            && killer != Some(tower)
        {
            self.add_return(&tower, pickup.amount, now);
        }
    }

    /// Adds an enemy's attack to the damage the tower took. The hit that
    /// destroys it makes it rubble.
    pub fn count_hit(&mut self, hit: &TowerDamaged) {
        if let Some(record) = self.0.get_mut(&hit.tower) {
            record.damage_taken += hit.dealt;
            if hit.destroyed {
                record.status = TowerStatus::Rubble;
            }
        }
    }

    /// Ends the record of a sold tower: adds its refund to its return.
    pub fn count_sale(&mut self, sale: &TowerSold, now: Option<RunMoment>) {
        if let Some(record) = self.0.get_mut(&sale.tower) {
            record.refund += sale.refund;
            record.status = TowerStatus::Sold;
            record.note_paid_off(now);
        }
    }

    fn add_return(&mut self, tower: &TowerId, amount: u32, now: Option<RunMoment>) {
        if let Some(record) = self.0.get_mut(tower) {
            record.returned += amount;
            record.note_paid_off(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::components::Terrain;

    fn id(kind: &'static str, serial: u32) -> TowerId {
        TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 7),
        }
    }

    fn placed(tower: TowerId, cost: u32) -> TowerRecords {
        let mut records = TowerRecords::default();
        records.count_placed(&TowerPlaced { tower, cost });
        records
    }

    fn pickup(collector: Collector, amount: u32, dropped_by: Option<TowerId>) -> ScrapCollected {
        ScrapCollected {
            collector,
            amount,
            dropped_by: dropped_by.map(DamageSource::Tower),
        }
    }

    #[test]
    fn net_is_return_minus_cost() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        records.count_upgrade(&gun, 50);
        records.count_repair(&gun, 30);
        records.count_pickup(&pickup(Collector::Pile, 40, Some(gun)), None);
        let record = records.get(&gun).unwrap();
        assert_eq!(record.cost(), 180);
        assert_eq!(record.total_return(), 40);
        assert_eq!(record.net(), -140);
    }

    #[test]
    fn only_a_placement_starts_a_record() {
        let gun = id("ScrapGun", 1);
        let mut records = TowerRecords::default();
        records.count_upgrade(&gun, 50);
        records.count_repair(&gun, 30);
        records.count_slow(&gun, 1.0);
        records.count_pickup(&pickup(Collector::Tower(gun), 5, Some(gun)), None);
        assert!(records.is_empty());
    }

    #[test]
    fn paid_off_notes_the_first_moment_the_net_reaches_zero_and_keeps_it() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 20);
        let drop = pickup(Collector::Pile, 10, Some(gun));

        records.count_pickup(&drop, Some(RunMoment::Wave(2)));
        assert_eq!(records.get(&gun).unwrap().paid_off, None, "net -10");
        records.count_pickup(&drop, Some(RunMoment::Wave(3)));
        assert_eq!(
            records.get(&gun).unwrap().paid_off,
            Some(RunMoment::Wave(3)),
            "net 0"
        );

        records.count_upgrade(&gun, 100);
        records.count_pickup(&drop, Some(RunMoment::Wave(5)));
        assert_eq!(
            records.get(&gun).unwrap().paid_off,
            Some(RunMoment::Wave(3)),
            "kept after the net falls below 0 again"
        );
    }

    #[test]
    fn a_sale_that_brings_the_net_to_zero_pays_off() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        records.count_pickup(&pickup(Collector::Pile, 40, Some(gun)), None);
        records.count_sale(
            &TowerSold {
                tower: gun,
                refund: 60,
            },
            Some(RunMoment::Time(65.0)),
        );
        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Sold);
        assert_eq!(record.paid_off, Some(RunMoment::Time(65.0)));
    }

    #[test]
    fn rubble_until_repaired() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        let hit = |dealt, destroyed| TowerDamaged {
            tower: gun,
            attacker: Entity::PLACEHOLDER,
            attacker_kind: Some("Brute"),
            raw: 30.0,
            dealt,
            destroyed,
        };
        records.count_hit(&hit(30.0, false));
        assert_eq!(records.get(&gun).unwrap().status, TowerStatus::Active);
        records.count_hit(&hit(20.0, true));
        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Rubble);
        assert_eq!(record.damage_taken, 50.0);

        records.count_repair(&gun, 50);
        assert_eq!(records.get(&gun).unwrap().status, TowerStatus::Active);
    }

    #[test]
    fn terrain_damage_and_kills_count_for_no_tower() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        let before = records.get(&gun).unwrap().clone();
        let terrain = DamageSource::Terrain(Terrain::Radioactive);
        records.count_damage(&DamageDealt {
            source: terrain,
            target: Entity::PLACEHOLDER,
            target_kind: None,
            raw: 5.0,
            dealt: 5.0,
            overkill: 0.0,
        });
        records.count_kill(&EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: None,
            killer: Some(terrain),
            loot: 5,
        });
        assert_eq!(records.get(&gun).unwrap(), &before);
    }

    #[test]
    fn run_moment_is_what_the_hud_shows() {
        let waves = WaveManager {
            current_wave: 6,
            waves: Vec::new(),
            spawn_timer: Timer::default(),
            spawn_queue: Vec::new(),
        };
        let spawner = EndlessSpawner {
            elapsed_time: 65.5,
            spawn_timer: Timer::default(),
            enemies_spawned: 0,
        };
        assert_eq!(
            RunMoment::now(GameMode::Classic, Some(&waves), Some(&spawner)),
            Some(RunMoment::Wave(7))
        );
        assert_eq!(
            RunMoment::now(GameMode::Endless, Some(&waves), Some(&spawner)),
            Some(RunMoment::Time(65.5))
        );
        assert_eq!(RunMoment::now(GameMode::Endless, Some(&waves), None), None);
    }
}

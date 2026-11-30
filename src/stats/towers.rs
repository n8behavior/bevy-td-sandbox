//! What each placed tower did during the run: [`TowerRecords`].
//!
//! The record of a tower starts when its `TowerPlaced` is read, and it
//! outlives the tower: a sold tower keeps its record, with the status
//! [`TowerStatus::Sold`], until the next run starts.
//!
//! Its time as rubble is measured on the clock of `Time::elapsed_secs`,
//! from each time it turns to rubble to its repair, its sale or the end of
//! the run ([`TowerRecords::end_run`]).
//!
//! Its damage dealt, kill points and damage taken are also split by enemy
//! type ([`TowerRecord::matchups`]), keyed by `EnemyName`, so a new enemy
//! type needs no code change.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::diagnostics::resources::kind_name;
use crate::endless::resources::EndlessSpawner;
use crate::records::{
    Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, TowerDamaged, TowerPlaced,
    TowerSold,
};
use crate::states::GameMode;
use crate::tower::components::TowerId;

/// What a placed tower is now.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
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
    /// The 1-indexed wave number of [`ShownWave`].
    Wave(u32),
    /// Seconds since the run started, `EndlessSpawner::elapsed_time`.
    Time(f32),
}

impl RunMoment {
    /// The moment the HUD shows now, or `None` before the mode has one.
    pub fn now(mode: GameMode, wave: &ShownWave, endless: Option<&EndlessSpawner>) -> Option<Self> {
        match mode {
            GameMode::Classic => wave.0.map(Self::Wave),
            GameMode::Endless => endless.map(|spawner| Self::Time(spawner.elapsed_time)),
        }
    }
}

/// The wave number the HUD shows in Classic, `WaveManager::current_wave +
/// 1`, noted when each phase starts
/// ([`super::systems::note_shown_wave`]). `on_wave_complete` advances
/// `current_wave` a frame before Building starts, so a pickup in the frame
/// its wave ends still counts in that wave.
#[derive(Resource, Default, Debug)]
pub struct ShownWave(pub Option<u32>);

/// What a tower did to the enemies of one type, and what they did to it.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq)]
pub struct Matchup {
    /// Health it removed from them, as [`TowerRecord::damage_dealt`].
    pub damage_dealt: f32,
    /// Its shares of their kills, as [`TowerRecord::kill_points`].
    pub kill_points: f32,
    /// Health they removed from it, as [`TowerRecord::damage_taken`].
    pub damage_taken: f32,
}

impl Matchup {
    /// Each count minus its count in `start`.
    fn since(&self, start: &Matchup) -> Matchup {
        Matchup {
            damage_dealt: self.damage_dealt - start.damage_dealt,
            kill_points: self.kill_points - start.kill_points,
            damage_taken: self.damage_taken - start.damage_taken,
        }
    }
}

/// What one placed tower did during the run.
#[derive(Clone, Debug, PartialEq)]
pub struct TowerRecord {
    pub id: TowerId,
    /// Its place in the order of the run's placements: 0 for the first
    /// tower.
    pub order: usize,
    pub status: TowerStatus,
    /// Scrap paid for the placement and the upgrades of every track, like
    /// `TowerCost`.
    pub invested: u32,
    /// Scrap paid for repairs.
    pub repairs_spent: u32,
    /// Scrap that reached the pile because of this tower: the drops of the
    /// enemies it gave the killing blow, whoever picked them up, and the
    /// drops of other kills that it picked up. Each drop counts once.
    pub returned: u32,
    /// Scrap its sale returned to the pile.
    pub refund: u32,
    /// When [`Self::net`] first reached 0. Kept once set.
    pub paid_off: Option<RunMoment>,
    /// Its shares of the kills of the enemies it damaged
    /// (`EnemyKilled::shares`): each kill is worth 1 point, shared by the
    /// health each source removed. 50 damage on a 200 HP enemy is 0.25.
    pub kill_points: f32,
    /// Health it removed from enemies, after armor, without overkill.
    pub damage_dealt: f32,
    /// Health enemies removed from it.
    pub damage_taken: f32,
    /// Its damage dealt, kill points and damage taken, split by the type
    /// (`EnemyName`) of the enemy each was dealt to or taken from. Over all
    /// types they add up to [`Self::damage_dealt`], [`Self::kill_points`]
    /// and [`Self::damage_taken`]. A type it never met has no entry.
    pub matchups: HashMap<&'static str, Matchup>,
    /// Enemy-seconds spent inside its slow aura while it was operational:
    /// two enemies inside for 1 s count 2 s.
    pub slow_secs: f32,
    /// Times it turned to rubble.
    pub rubbled: u32,
    /// Repairs bought, of a damaged tower or of rubble.
    pub repairs: u32,
    /// Seconds it spent as rubble, until it was repaired or sold, or the
    /// run ended. A stretch that is still open counts once it ends.
    pub rubble_secs: f32,
    /// When its open stretch as rubble started (`Time::elapsed_secs`), while
    /// it is rubble.
    pub rubble_since: Option<f32>,
}

impl TowerRecord {
    /// The record of a tower just placed, before its placement is counted.
    pub fn new(id: TowerId) -> Self {
        Self {
            id,
            order: 0,
            status: TowerStatus::Active,
            invested: 0,
            repairs_spent: 0,
            returned: 0,
            refund: 0,
            paid_off: None,
            kill_points: 0.0,
            damage_dealt: 0.0,
            damage_taken: 0.0,
            matchups: HashMap::default(),
            slow_secs: 0.0,
            rubbled: 0,
            repairs: 0,
            rubble_secs: 0.0,
            rubble_since: None,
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

    /// What the tower did since `start`, its record at an earlier moment:
    /// each count minus the count in `start`, or the whole record for a
    /// tower placed since. The order, the status, `paid_off` and
    /// `rubble_since` stay this record's.
    pub fn since(&self, start: Option<&TowerRecord>) -> TowerRecord {
        let Some(start) = start else {
            return self.clone();
        };
        TowerRecord {
            invested: self.invested.saturating_sub(start.invested),
            repairs_spent: self.repairs_spent.saturating_sub(start.repairs_spent),
            returned: self.returned.saturating_sub(start.returned),
            refund: self.refund.saturating_sub(start.refund),
            kill_points: self.kill_points - start.kill_points,
            damage_dealt: self.damage_dealt - start.damage_dealt,
            damage_taken: self.damage_taken - start.damage_taken,
            matchups: self
                .matchups
                .iter()
                .map(|(&kind, matchup)| {
                    let before = start.matchups.get(kind).copied().unwrap_or_default();
                    (kind, matchup.since(&before))
                })
                .collect(),
            slow_secs: self.slow_secs - start.slow_secs,
            rubbled: self.rubbled.saturating_sub(start.rubbled),
            repairs: self.repairs.saturating_sub(start.repairs),
            rubble_secs: self.rubble_secs - start.rubble_secs,
            ..self.clone()
        }
    }

    /// The enemy type it dealt the most damage to, with that type's share
    /// of its damage dealt, from 0 to 1. A tie goes to the name first in
    /// alphabetical order. `None` if it dealt no damage.
    pub fn best_vs(&self) -> Option<(&'static str, f32)> {
        if self.damage_dealt <= 0.0 {
            return None;
        }
        self.matchups
            .iter()
            .filter(|(_, matchup)| matchup.damage_dealt > 0.0)
            .max_by(|(a_kind, a), (b_kind, b)| {
                a.damage_dealt
                    .total_cmp(&b.damage_dealt)
                    .then_with(|| b_kind.cmp(a_kind))
            })
            .map(|(&kind, matchup)| (kind, matchup.damage_dealt / self.damage_dealt))
    }

    /// Its counts against the enemy type `kind`, an `EnemyName` or a
    /// record's copy of it.
    fn matchup(&mut self, kind: Option<&'static str>) -> &mut Matchup {
        self.matchups.entry(kind_name(kind)).or_default()
    }

    /// Notes `now` as the moment the tower paid off, the first time its net
    /// is at least 0. Only a return raises the net, so only a return calls
    /// it.
    fn note_paid_off(&mut self, now: Option<RunMoment>) {
        if self.paid_off.is_none() && self.net() >= 0 {
            self.paid_off = now;
        }
    }

    /// Ends its open stretch as rubble, if it has one, at `elapsed`
    /// (`Time::elapsed_secs`).
    fn end_rubble(&mut self, elapsed: f32) {
        if let Some(since) = self.rubble_since.take() {
            self.rubble_secs += (elapsed - since).max(0.0);
        }
    }
}

/// The record of each tower placed in this run, keyed by its `TowerId`.
/// The only copy: no tower carries its stats, so a record survives the sale
/// and the end of the run. A fresh one is inserted when a run starts, or
/// the saved one when it is a load.
///
/// The gameplay records (`crate::records`) update it in
/// [`super::systems::count_tower_records`]. The few facts that no record
/// carries are added where they happen: upgrade costs in
/// `apply_track_upgrade`, repairs in `apply_repair`, slow time in
/// `slow_aura`, and rubble in [`super::systems::on_tower_rubble_stats`].
/// Sources without a `TowerId` (the pile, terrain) have no record.
///
/// A copy of it at the start of a round gives what each tower did in the
/// round: [`Self::since`].
#[derive(Resource, Clone, Default, Debug)]
pub struct TowerRecords(HashMap<TowerId, TowerRecord>);

/// The records of a saved run, each keyed by its `TowerId`.
impl FromIterator<TowerRecord> for TowerRecords {
    fn from_iter<I: IntoIterator<Item = TowerRecord>>(records: I) -> Self {
        Self(
            records
                .into_iter()
                .map(|record| (record.id, record))
                .collect(),
        )
    }
}

impl TowerRecords {
    /// The record of `tower`, if it was placed in this run.
    pub fn get(&self, tower: &TowerId) -> Option<&TowerRecord> {
        self.0.get(tower)
    }

    /// What each tower did since `start`, a copy of the records at an
    /// earlier moment ([`TowerRecord::since`]), in `TowerId` order: by
    /// kind, then serial. A tower already sold at `start` is left out.
    pub fn since(&self, start: &TowerRecords) -> Vec<TowerRecord> {
        let mut deltas: Vec<TowerRecord> = self
            .0
            .values()
            .filter_map(|record| {
                let before = start.get(&record.id);
                let sold = before.is_some_and(|before| before.status == TowerStatus::Sold);
                (!sold).then(|| record.since(before))
            })
            .collect();
        deltas.sort_by_key(|record| (record.id.kind, record.id.serial));
        deltas
    }

    /// Every record of the run, in no order.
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
        let order = self.0.len();
        let record = self.0.entry(placed.tower).or_insert_with(|| TowerRecord {
            order,
            ..TowerRecord::new(placed.tower)
        });
        record.invested += placed.cost;
    }

    /// Adds the cost of an upgrade, on any track, to `tower`'s investment.
    pub fn count_upgrade(&mut self, tower: &TowerId, cost: u32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.invested += cost;
        }
    }

    /// Adds a repair and its cost. A repair leaves the tower active, rubble
    /// or not, and ends its time as rubble at `elapsed`
    /// (`Time::elapsed_secs`).
    pub fn count_repair(&mut self, tower: &TowerId, cost: u32, elapsed: f32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.repairs += 1;
            record.repairs_spent += cost;
            record.status = TowerStatus::Active;
            record.end_rubble(elapsed);
        }
    }

    /// Counts a tower turning to rubble at `elapsed` (`Time::elapsed_secs`),
    /// which starts its time as rubble.
    pub fn count_rubble(&mut self, tower: &TowerId, elapsed: f32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.rubbled += 1;
            record.status = TowerStatus::Rubble;
            record.rubble_since = Some(elapsed);
        }
    }

    /// Ends the run at `elapsed` (`Time::elapsed_secs`): the time as rubble
    /// of each tower still rubble counts until then. Its status stays
    /// rubble.
    pub fn end_run(&mut self, elapsed: f32) {
        for record in self.0.values_mut() {
            record.end_rubble(elapsed);
        }
    }

    /// Adds `enemy_secs` of slow time: the enemies inside the aura times the
    /// time they spent there.
    pub fn count_slow(&mut self, tower: &TowerId, enemy_secs: f32) {
        if let Some(record) = self.0.get_mut(tower) {
            record.slow_secs += enemy_secs;
        }
    }

    /// Adds the health a tower's hit removed, in all and against the type
    /// of the enemy hit.
    pub fn count_damage(&mut self, hit: &DamageDealt) {
        if let DamageSource::Tower(tower) = hit.source
            && let Some(record) = self.0.get_mut(&tower)
        {
            record.damage_dealt += hit.dealt;
            record.matchup(hit.target_kind).damage_dealt += hit.dealt;
        }
    }

    /// Adds each tower's share of a kill to its kill points, in all and
    /// against the type of the enemy killed. A share of terrain goes to no
    /// tower.
    pub fn count_kill(&mut self, kill: &EnemyKilled) {
        for &(source, share) in &kill.shares {
            if let DamageSource::Tower(tower) = source
                && let Some(record) = self.0.get_mut(&tower)
            {
                record.kill_points += share;
                record.matchup(kill.kind).kill_points += share;
            }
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

    /// Adds an enemy's attack to the damage the tower took, in all and
    /// from the attacker's type. The hit that destroys it doesn't make it
    /// rubble here: [`Self::count_rubble`] does, on its
    /// `TowerBecameRubble`.
    pub fn count_hit(&mut self, hit: &TowerDamaged) {
        if let Some(record) = self.0.get_mut(&hit.tower) {
            record.damage_taken += hit.dealt;
            record.matchup(hit.attacker_kind).damage_taken += hit.dealt;
        }
    }

    /// Ends the record of a sold tower: adds its refund to its return, and
    /// ends its time as rubble at `elapsed` (`Time::elapsed_secs`).
    pub fn count_sale(&mut self, sale: &TowerSold, now: Option<RunMoment>, elapsed: f32) {
        if let Some(record) = self.0.get_mut(&sale.tower) {
            record.refund += sale.refund;
            record.status = TowerStatus::Sold;
            record.note_paid_off(now);
            record.end_rubble(elapsed);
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
        records.count_repair(&gun, 30, 0.0);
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
        records.count_repair(&gun, 30, 0.0);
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
            0.0,
        );
        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Sold);
        assert_eq!(record.paid_off, Some(RunMoment::Time(65.0)));
    }

    #[test]
    fn hits_add_the_damage_taken_and_rubble_lasts_until_the_repair() {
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
        records.count_hit(&hit(20.0, true));
        let record = records.get(&gun).unwrap();
        assert_eq!(record.damage_taken, 50.0);
        assert_eq!(
            record.status,
            TowerStatus::Active,
            "rubble on its TowerBecameRubble, not on the hit"
        );

        records.count_rubble(&gun, 10.0);
        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Rubble);
        assert_eq!(record.rubbled, 1);

        records.count_repair(&gun, 50, 14.5);
        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Active);
        assert_eq!(record.repairs, 1);
        assert_eq!(record.rubble_secs, 4.5);
    }

    #[test]
    fn repairs_count_both_kinds_and_rubble_time_adds_each_stretch() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        // A repair of a damaged tower: no time as rubble.
        records.count_repair(&gun, 20, 3.0);
        records.count_rubble(&gun, 5.0);
        records.count_repair(&gun, 50, 7.0);
        records.count_rubble(&gun, 20.0);
        records.count_repair(&gun, 50, 30.0);

        let record = records.get(&gun).unwrap();
        assert_eq!(record.rubbled, 2);
        assert_eq!(record.repairs, 3);
        assert_eq!(record.repairs_spent, 120);
        assert_eq!(record.rubble_secs, 2.0 + 10.0);
        assert_eq!(record.rubble_since, None);
    }

    #[test]
    fn a_tower_still_rubble_at_the_end_of_the_run_counts_until_the_end() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        records.count_rubble(&gun, 40.0);
        assert_eq!(
            records.get(&gun).unwrap().rubble_secs,
            0.0,
            "an open stretch counts once it ends"
        );

        records.end_run(65.0);
        let record = records.get(&gun).unwrap();
        assert_eq!(record.rubble_secs, 25.0);
        assert_eq!(record.status, TowerStatus::Rubble, "still rubble");
        assert_eq!(record.rubbled, 1);
        assert_eq!(record.repairs, 0);

        records.end_run(80.0);
        assert_eq!(records.get(&gun).unwrap().rubble_secs, 25.0, "once");
    }

    #[test]
    fn selling_rubble_ends_its_time_as_rubble() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        records.count_rubble(&gun, 10.0);
        let sale = TowerSold {
            tower: gun,
            refund: 20,
        };
        records.count_sale(&sale, None, 16.0);
        records.end_run(100.0);

        let record = records.get(&gun).unwrap();
        assert_eq!(record.status, TowerStatus::Sold);
        assert_eq!(record.rubble_secs, 6.0);
    }

    #[test]
    fn records_keep_the_order_of_placement() {
        let mut records = placed(id("Railgun", 1), 150);
        for tower in [id("ScrapGun", 1), id("Magnet", 1), id("ScrapGun", 2)] {
            records.count_placed(&TowerPlaced { tower, cost: 50 });
        }
        let order = |kind, serial| records.get(&id(kind, serial)).unwrap().order;
        assert_eq!(
            [
                order("Railgun", 1),
                order("ScrapGun", 1),
                order("Magnet", 1),
                order("ScrapGun", 2)
            ],
            [0, 1, 2, 3]
        );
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
            shares: vec![(terrain, 1.0)],
            loot: 5,
        });
        assert_eq!(records.get(&gun).unwrap(), &before);
    }

    /// The kill of an enemy that `shares` damaged, finished by `killer`.
    fn kill(killer: DamageSource, shares: Vec<(DamageSource, f32)>) -> EnemyKilled {
        EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some("Brute"),
            killer: Some(killer),
            shares,
            loot: 30,
        }
    }

    #[test]
    fn each_tower_adds_its_share_of_a_kill_to_its_kill_points() {
        let gun = id("ScrapGun", 1);
        let rail = id("Railgun", 2);
        let mut records = placed(gun, 100);
        records.count_placed(&TowerPlaced {
            tower: rail,
            cost: 150,
        });
        let (gun_source, rail_source) = (DamageSource::Tower(gun), DamageSource::Tower(rail));

        // The Railgun's last hit doesn't take the whole kill.
        records.count_kill(&kill(
            rail_source,
            vec![(gun_source, 0.75), (rail_source, 0.25)],
        ));
        assert_eq!(records.get(&gun).unwrap().kill_points, 0.75);
        assert_eq!(records.get(&rail).unwrap().kill_points, 0.25);

        records.count_kill(&kill(gun_source, vec![(gun_source, 1.0)]));
        assert_eq!(records.get(&gun).unwrap().kill_points, 1.75);
        assert_eq!(records.get(&rail).unwrap().kill_points, 0.25);
    }

    #[test]
    fn a_share_of_radioactive_terrain_is_credited_to_no_tower() {
        let gun = id("ScrapGun", 1);
        let idle = id("Railgun", 2);
        let mut records = placed(gun, 100);
        records.count_placed(&TowerPlaced {
            tower: idle,
            cost: 150,
        });
        let gun_source = DamageSource::Tower(gun);
        let terrain = DamageSource::Terrain(Terrain::Radioactive);

        records.count_kill(&kill(gun_source, vec![(terrain, 0.6), (gun_source, 0.4)]));

        assert_eq!(
            records.get(&gun).unwrap().kill_points,
            0.4,
            "its own share, not terrain's"
        );
        assert_eq!(
            records.get(&idle).unwrap().kill_points,
            0.0,
            "a tower that didn't damage the enemy"
        );
    }

    /// A hit of `dealt` by `source` on an enemy of type `kind`.
    fn hit_on(source: DamageSource, kind: &'static str, dealt: f32) -> DamageDealt {
        DamageDealt {
            source,
            target: Entity::PLACEHOLDER,
            target_kind: Some(kind),
            raw: dealt,
            dealt,
            overkill: 0.0,
        }
    }

    /// The kill of an enemy of type `kind`, shared by `shares`.
    fn kill_of(kind: &'static str, shares: Vec<(DamageSource, f32)>) -> EnemyKilled {
        EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some(kind),
            killer: shares.last().map(|&(source, _)| source),
            shares,
            loot: 10,
        }
    }

    /// An attack of `dealt` on `tower` by an enemy of type `kind`.
    fn attack_by(tower: TowerId, kind: &'static str, dealt: f32) -> TowerDamaged {
        TowerDamaged {
            tower,
            attacker: Entity::PLACEHOLDER,
            attacker_kind: Some(kind),
            raw: dealt,
            dealt,
            destroyed: false,
        }
    }

    #[test]
    fn damage_kills_and_hits_add_to_the_matchup_of_the_enemy_type_of_the_right_tower() {
        let gun = id("ScrapGun", 1);
        let rail = id("Railgun", 2);
        let mut records = placed(gun, 100);
        records.count_placed(&TowerPlaced {
            tower: rail,
            cost: 150,
        });
        let (gun_source, rail_source) = (DamageSource::Tower(gun), DamageSource::Tower(rail));
        let terrain = DamageSource::Terrain(Terrain::Radioactive);

        records.count_damage(&hit_on(gun_source, "Runner", 12.0));
        records.count_damage(&hit_on(gun_source, "Brute", 30.0));
        records.count_damage(&hit_on(gun_source, "Runner", 8.0));
        records.count_damage(&hit_on(rail_source, "Brute", 90.0));
        records.count_damage(&hit_on(terrain, "Brute", 5.0));
        records.count_kill(&kill_of("Runner", vec![(gun_source, 1.0)]));
        records.count_kill(&kill_of(
            "Brute",
            vec![(terrain, 0.1), (gun_source, 0.2), (rail_source, 0.7)],
        ));
        records.count_hit(&attack_by(gun, "Brute", 25.0));
        records.count_hit(&attack_by(rail, "Raider", 15.0));

        let gun = records.get(&gun).unwrap();
        let runner = Matchup {
            damage_dealt: 20.0,
            kill_points: 1.0,
            damage_taken: 0.0,
        };
        let brute = Matchup {
            damage_dealt: 30.0,
            kill_points: 0.2,
            damage_taken: 25.0,
        };
        assert_eq!(gun.matchups.len(), 2);
        assert_eq!(gun.matchups["Runner"], runner);
        assert_eq!(gun.matchups["Brute"], brute);

        let rail = records.get(&rail).unwrap();
        assert_eq!(rail.matchups.len(), 2);
        assert_eq!(
            rail.matchups["Brute"],
            Matchup {
                damage_dealt: 90.0,
                kill_points: 0.7,
                damage_taken: 0.0,
            }
        );
        assert_eq!(
            rail.matchups["Raider"],
            Matchup {
                damage_taken: 15.0,
                ..default()
            },
            "a type that only attacked it"
        );

        for record in [gun, rail] {
            let sum = |count: fn(&Matchup) -> f32| record.matchups.values().map(count).sum::<f32>();
            assert_eq!(sum(|m| m.damage_dealt), record.damage_dealt);
            assert_eq!(sum(|m| m.kill_points), record.kill_points);
            assert_eq!(sum(|m| m.damage_taken), record.damage_taken);
        }
    }

    #[test]
    fn an_enemy_without_a_name_has_the_unnamed_matchup() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        records.count_damage(&DamageDealt {
            target_kind: None,
            ..hit_on(DamageSource::Tower(gun), "Runner", 4.0)
        });
        let record = records.get(&gun).unwrap();
        assert_eq!(record.matchups[kind_name(None)].damage_dealt, 4.0);
    }

    #[test]
    fn best_vs_is_the_type_it_dealt_the_most_damage_to_with_its_share() {
        let gun = id("ScrapGun", 1);
        let source = DamageSource::Tower(gun);
        let mut records = placed(gun, 100);
        assert_eq!(records.get(&gun).unwrap().best_vs(), None, "no damage");

        records.count_hit(&attack_by(gun, "Brute", 40.0));
        assert_eq!(
            records.get(&gun).unwrap().best_vs(),
            None,
            "damage taken is not dealt"
        );

        records.count_damage(&hit_on(source, "Runner", 30.0));
        records.count_damage(&hit_on(source, "Brute", 70.0));
        assert_eq!(records.get(&gun).unwrap().best_vs(), Some(("Brute", 0.7)));

        records.count_damage(&hit_on(source, "Runner", 40.0));
        assert_eq!(
            records.get(&gun).unwrap().best_vs(),
            Some(("Brute", 0.5)),
            "a tie goes to the first name"
        );
    }

    #[test]
    fn since_is_each_count_minus_its_count_at_the_start() {
        let gun = id("ScrapGun", 1);
        let mut records = placed(gun, 100);
        let hit = DamageDealt {
            source: DamageSource::Tower(gun),
            target: Entity::PLACEHOLDER,
            target_kind: Some("Runner"),
            raw: 12.0,
            dealt: 12.0,
            overkill: 0.0,
        };
        let kill = EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some("Runner"),
            killer: Some(DamageSource::Tower(gun)),
            shares: vec![(DamageSource::Tower(gun), 0.75)],
            loot: 10,
        };
        let attack = TowerDamaged {
            tower: gun,
            attacker: Entity::PLACEHOLDER,
            attacker_kind: Some("Brute"),
            raw: 20.0,
            dealt: 20.0,
            destroyed: false,
        };
        records.count_damage(&hit);
        records.count_kill(&kill);
        records.count_hit(&attack);
        records.count_pickup(&pickup(Collector::Pile, 10, Some(gun)), None);
        records.count_slow(&gun, 2.0);
        records.count_rubble(&gun, 1.0);
        records.count_repair(&gun, 40, 4.0);
        let start = records.clone();

        records.count_upgrade(&gun, 50);
        records.count_repair(&gun, 30, 5.0);
        records.count_damage(&hit);
        records.count_kill(&kill);
        records.count_hit(&TowerDamaged {
            destroyed: true,
            ..attack
        });
        records.count_rubble(&gun, 10.0);
        records.count_repair(&gun, 40, 12.0);
        records.count_rubble(&gun, 20.0);
        records.count_pickup(&pickup(Collector::Tower(gun), 15, None), None);
        records.count_slow(&gun, 1.5);

        let deltas = records.since(&start);
        assert_eq!(deltas.len(), 1);
        let delta = &deltas[0];
        assert_eq!(delta.invested, 50);
        assert_eq!(delta.repairs_spent, 70);
        assert_eq!(delta.returned, 15);
        assert_eq!(delta.kill_points, 0.75);
        assert_eq!(delta.damage_dealt, 12.0);
        assert_eq!(delta.damage_taken, 20.0);
        assert_eq!(
            delta.matchups["Runner"],
            Matchup {
                damage_dealt: 12.0,
                kill_points: 0.75,
                damage_taken: 0.0,
            }
        );
        assert_eq!(
            delta.matchups["Brute"],
            Matchup {
                damage_taken: 20.0,
                ..default()
            }
        );
        assert_eq!(delta.slow_secs, 1.5);
        assert_eq!(delta.rubbled, 2);
        assert_eq!(delta.repairs, 2);
        assert_eq!(delta.rubble_secs, 2.0, "the stretch that ended");
        assert_eq!(delta.status, TowerStatus::Rubble, "the status at the end");
        assert_eq!(delta.rubble_since, Some(20.0));
    }

    #[test]
    fn since_has_all_of_a_tower_placed_since_and_none_of_one_sold_before() {
        let gun = id("ScrapGun", 1);
        let magnet = id("Magnet", 1);
        let mut records = placed(gun, 100);
        records.count_sale(
            &TowerSold {
                tower: gun,
                refund: 60,
            },
            None,
            0.0,
        );
        let start = records.clone();
        records.count_placed(&TowerPlaced {
            tower: magnet,
            cost: 80,
        });

        let deltas = records.since(&start);
        assert_eq!(deltas, [records.get(&magnet).unwrap().clone()]);
    }

    #[test]
    fn run_moment_is_the_wave_in_classic_and_the_time_in_endless() {
        let wave = ShownWave(Some(7));
        let spawner = EndlessSpawner {
            elapsed_time: 65.5,
            spawn_timer: Timer::default(),
            enemies_spawned: 0,
        };
        assert_eq!(
            RunMoment::now(GameMode::Classic, &wave, Some(&spawner)),
            Some(RunMoment::Wave(7))
        );
        assert_eq!(
            RunMoment::now(GameMode::Endless, &wave, Some(&spawner)),
            Some(RunMoment::Time(65.5))
        );
        assert_eq!(RunMoment::now(GameMode::Endless, &wave, None), None);
    }
}

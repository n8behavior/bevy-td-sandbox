//! What happened in each wave of a Classic run: [`WaveRecords`].
//!
//! A wave's record covers its round: the Building phase before the wave,
//! and the wave itself. The first round starts with the run, and each later
//! one where the wave before it ended. So the scrap spent and the towers
//! placed in Building count in the next wave's record. The duration counts
//! only the wave.
//!
//! [`write_wave_record`] writes the record as the wave leaves Defending,
//! right after the diagnostics close their window of it. In Classic only
//! `on_wave_complete` leaves Defending, once per `WaveComplete`: a wave
//! won, the last wave and a lost wave alike. It waits for that, and doesn't
//! write in a `WaveComplete` observer, because the wave's last frame is
//! counted only in `PostUpdate`, after `WaveComplete`: the diagnostics and
//! `TowerRecords` count the gameplay records there, and the last drop of a
//! wave is often picked up in that frame.
//!
//! The numbers come from:
//!
//! - The diagnostics' window of the wave (`crate::diagnostics`), which
//!   spans the same round: the wave number, the duration, the enemies
//!   spawned, killed and escaped per kind, and the towers placed, sold and
//!   turned to rubble. The diagnostics count them already, so they aren't
//!   counted here again.
//! - `RunStats` at the end of the round minus its copy at the start
//!   ([`RoundStart`]): the scrap picked up, spent, refunded, stolen and
//!   expired, and the upgrades and repairs bought.
//! - `TowerRecords` at the end of the round against its copy at the start
//!   ([`TowerRecords::since`]): what each tower did in the round. The copy
//!   is of whole records, so a field that a later part adds to them comes
//!   along.
//! - The pile's scrap at the start of the round and at its end.

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::diagnostics::{DiagnosticsHistory, EnemyCounts, WaveSummary};
use crate::pile::resources::PileScrap;

use super::resources::RunStats;
use super::towers::{TowerRecord, TowerRecords};

/// The scrap that moved in a round.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrapFlow {
    /// Drops picked up, by the pile or by a tower.
    pub picked_up: u32,
    /// Placements, upgrades and repairs.
    pub spent: u32,
    /// Sale refunds.
    pub refunds: u32,
    /// Carried off the map by escaping thieves.
    pub stolen: u32,
    /// The value of the drops that expired.
    pub expired: u32,
}

impl ScrapFlow {
    /// The scrap that moved from `start` to `end`, two copies of
    /// `RunStats`.
    fn between(start: &RunStats, end: &RunStats) -> Self {
        Self {
            picked_up: end.scrap_collected - start.scrap_collected,
            spent: end.scrap_spent - start.scrap_spent,
            refunds: end.scrap_refunded - start.scrap_refunded,
            stolen: end.scrap_stolen - start.scrap_stolen,
            expired: end.scrap_expired - start.scrap_expired,
        }
    }
}

/// What happened to the towers in a round.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TowerCounts {
    pub placed: u32,
    /// Upgrades bought, on any track.
    pub upgraded: u32,
    /// Towers turned to rubble.
    pub lost: u32,
    /// Repairs bought, of a damaged tower or of rubble.
    pub repaired: u32,
    pub sold: u32,
}

/// What happened in one round of a Classic run: the Building phase before a
/// wave, and the wave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveRecord {
    /// The wave number, from 1.
    pub wave: u32,
    /// Seconds from the start of the wave to its end.
    pub duration_secs: f32,
    /// Per enemy kind (`EnemyName`), as the diagnostics count them. A kind
    /// that nothing happened to has no entry.
    pub enemies: HashMap<&'static str, EnemyCounts>,
    pub scrap: ScrapFlow,
    /// The pile's scrap at the start of the round.
    pub pile_start: u32,
    /// The pile's scrap at the end of the wave.
    pub pile_end: u32,
    pub towers: TowerCounts,
    /// What each tower did in the round ([`TowerRecords::since`]), by kind,
    /// then serial.
    pub tower_deltas: Vec<TowerRecord>,
}

impl WaveRecord {
    /// The record of the round that ended with the diagnostics' `summary`
    /// of its wave, numbered `wave`. `start` is the round's start, and
    /// `stats`, `towers` and `pile` are as the round ends.
    fn new(
        wave: u32,
        summary: &WaveSummary,
        start: &RoundStart,
        stats: &RunStats,
        towers: &TowerRecords,
        pile: u32,
    ) -> Self {
        let count = |ids: &[_]| ids.len() as u32;
        Self {
            wave,
            duration_secs: summary.duration_secs,
            enemies: summary.enemies.clone(),
            scrap: ScrapFlow::between(&start.stats, stats),
            pile_start: start.pile,
            pile_end: pile,
            towers: TowerCounts {
                placed: count(&summary.towers.placed),
                upgraded: stats.upgrades - start.stats.upgrades,
                lost: count(&summary.towers.rubble),
                repaired: stats.repairs - start.stats.repairs,
                sold: count(&summary.towers.sold),
            },
            tower_deltas: towers.since(&start.towers),
        }
    }

    /// The enemies spawned in the wave, of every kind.
    pub fn spawned(&self) -> u32 {
        self.enemies.values().map(|counts| counts.spawned).sum()
    }

    /// The enemies killed in the wave, of every kind.
    pub fn kills(&self) -> u32 {
        self.enemies.values().map(|counts| counts.killed).sum()
    }

    /// The enemies of `kind` killed in the wave.
    pub fn kills_of(&self, kind: &str) -> u32 {
        self.enemies.get(kind).map_or(0, |counts| counts.killed)
    }

    /// The enemies that escaped in the wave, of every kind.
    pub fn leaks(&self) -> u32 {
        self.enemies.values().map(|counts| counts.escaped).sum()
    }

    /// The enemies of `kind` that escaped in the wave.
    pub fn leaks_of(&self, kind: &str) -> u32 {
        self.enemies.get(kind).map_or(0, |counts| counts.escaped)
    }

    /// The kinds that escaped, with their count: the most first, then by
    /// name.
    pub fn leaks_by_kind(&self) -> Vec<(&'static str, u32)> {
        let mut leaks: Vec<(&'static str, u32)> = self
            .enemies
            .iter()
            .filter(|(_, counts)| counts.escaped > 0)
            .map(|(kind, counts)| (*kind, counts.escaped))
            .collect();
        leaks.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        leaks
    }
}

/// The record of each wave of the Classic run, oldest first. A fresh one is
/// inserted when a run starts, or the saved one when it is a load. Endless
/// has no waves, so it has none.
#[derive(Resource, Clone, Default, Debug)]
pub struct WaveRecords {
    pub waves: Vec<WaveRecord>,
}

/// The start of the open round, which its wave's record is measured from:
/// copies of `RunStats` and `TowerRecords`, and the pile's scrap.
#[derive(Resource, Default, Debug)]
pub struct RoundStart {
    stats: RunStats,
    towers: TowerRecords,
    pile: u32,
}

impl RoundStart {
    fn now(stats: &RunStats, towers: &TowerRecords, pile: Option<&PileScrap>) -> Self {
        Self {
            stats: stats.clone(),
            towers: towers.clone(),
            pile: pile.map_or(0, |pile| pile.amount),
        }
    }
}

/// Starts the first round with the run, once `init_stats` and `init_pile`
/// have inserted their resources.
pub fn start_first_round(
    mut commands: Commands,
    stats: Res<RunStats>,
    towers: Res<TowerRecords>,
    pile: Option<Res<PileScrap>>,
) {
    commands.insert_resource(RoundStart::now(&stats, &towers, pile.as_deref()));
}

/// On leaving a Classic wave, right after the diagnostics close their
/// window of it: writes the wave's record, and starts the next round.
/// Endless has one window, closed at the end of the run with no wave
/// number, so it writes none.
pub fn write_wave_record(
    history: Option<Res<DiagnosticsHistory>>,
    stats: Res<RunStats>,
    towers: Res<TowerRecords>,
    pile: Option<Res<PileScrap>>,
    mut start: ResMut<RoundStart>,
    mut records: ResMut<WaveRecords>,
) {
    let Some(summary) = history.as_ref().and_then(|history| history.waves.last()) else {
        return;
    };
    let Some(wave) = summary.wave else {
        return;
    };
    let pile = pile.as_deref();
    let end = pile.map_or(0, |pile| pile.amount);
    records
        .waves
        .push(WaveRecord::new(wave, summary, &start, &stats, &towers, end));
    *start = RoundStart::now(&stats, &towers, pile);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::economy::components::ScrapDrop;
    use crate::economy::systems::scrap_drop_lifetime;
    use crate::enemy::components::{EnemyName, StolenScrap};
    use crate::enemy::events::{EnemyEscaped, EnemySpawned};
    use crate::records::{DamageDealt, DamageSource, EnemyKilled, TowerPlaced, TowerSold};
    use crate::states::{GameMode, GameState, PlayPhase};
    use crate::test_helpers::{
        WAVE_RUN_FRAME, complete_wave, start_wave, wave_records, wave_run_app,
    };
    use crate::tower::components::{ScrapCollector, TowerId};
    use crate::tower::events::TowerBecameRubble;
    use crate::tower::systems::scrap_magnet_collect;
    use crate::wave::resources::WaveManager;

    const GUN: TowerId = TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(3, 4),
    };
    const MAGNET: TowerId = TowerId {
        kind: "Magnet",
        serial: 1,
        cell: IVec2::new(9, 4),
    };

    /// A Classic run with a pile of 250, at the Building phase before
    /// wave 1. Drops are picked up by a collector at the origin and
    /// expire, as in the game.
    fn run() -> App {
        let mut app = wave_run_app(GameMode::Classic, 250);
        app.add_systems(
            Update,
            (
                scrap_magnet_collect,
                scrap_drop_lifetime.after(scrap_magnet_collect),
            ),
        );
        app.world_mut()
            .spawn((ScrapCollector { range: 10.0 }, Transform::default()));
        app
    }

    /// Plays the next wave: Defending, `during`, an update that counts
    /// what `during` wrote, and `WaveComplete`. Returns the wave's record.
    fn play_wave(app: &mut App, during: impl FnOnce(&mut App)) -> WaveRecord {
        start_wave(app);
        during(app);
        app.update();
        complete_wave(app);
        wave_records(app)
            .last()
            .expect("a record of the wave")
            .clone()
    }

    /// Runs `during` in the Building phase, and an update that counts it.
    fn build(app: &mut App, during: impl FnOnce(&mut App)) {
        assert_eq!(
            app.world().resource::<State<PlayPhase>>().get(),
            &PlayPhase::Building
        );
        during(app);
        app.update();
    }

    fn stats(app: &mut App) -> Mut<'_, RunStats> {
        app.world_mut().resource_mut::<RunStats>()
    }

    fn pile(app: &mut App) -> Mut<'_, PileScrap> {
        app.world_mut().resource_mut::<PileScrap>()
    }

    /// Spawns an enemy of each kind, as a wave does.
    fn spawn(app: &mut App, kinds: &[&'static str]) {
        for kind in kinds {
            let enemy = app.world_mut().spawn(EnemyName(kind)).id();
            app.world_mut().trigger(EnemySpawned {
                entity: enemy,
                wave: 1,
            });
        }
    }

    /// Records the kill of an enemy of each kind, as `check_enemy_death`
    /// does.
    fn kill(app: &mut App, kinds: &[&'static str]) {
        for kind in kinds {
            app.world_mut().write_message(EnemyKilled {
                enemy: Entity::PLACEHOLDER,
                kind: Some(kind),
                killer: None,
                shares: Vec::new(),
                loot: 10,
            });
        }
    }

    /// A thief of `kind` escapes with `stolen` scrap, as `enemy_escaped`
    /// sees it.
    fn escape(app: &mut App, kind: &'static str, stolen: u32) {
        let mut enemy = app.world_mut().spawn(EnemyName(kind));
        if stolen > 0 {
            enemy.insert(StolenScrap(stolen));
        }
        let enemy = enemy.id();
        app.world_mut().trigger(EnemyEscaped { entity: enemy });
    }

    /// A drop worth `value`, at the collector (`picked_up`) or far from it
    /// and at the end of its lifetime.
    fn drop_scrap(app: &mut App, value: u32, picked_up: bool) {
        let (at, secs) = if picked_up {
            (Vec3::ZERO, 10.0)
        } else {
            (Vec3::new(500.0, 0.0, 0.0), 0.01)
        };
        app.world_mut().spawn((
            ScrapDrop {
                value,
                lifetime: Timer::from_seconds(secs, TimerMode::Once),
                dropped_by: None,
            },
            Sprite::default(),
            Transform::from_translation(at),
        ));
    }

    fn place(app: &mut App, tower: TowerId, cost: u32) {
        app.world_mut().write_message(TowerPlaced { tower, cost });
    }

    fn damage(app: &mut App, tower: TowerId, dealt: f32) {
        app.world_mut().write_message(DamageDealt {
            source: DamageSource::Tower(tower),
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: dealt,
            dealt,
            overkill: 0.0,
        });
    }

    // -----------------------------------------------------------------------
    // One record per wave
    // -----------------------------------------------------------------------

    #[test]
    fn each_wave_complete_writes_the_record_of_its_wave() {
        let mut app = run();
        assert!(wave_records(&app).is_empty(), "none before wave 1");
        for wave in 1..=3 {
            play_wave(&mut app, |_| {});
            assert_eq!(wave_records(&app).len(), wave as usize);
            assert_eq!(wave_records(&app)[wave as usize - 1].wave, wave);
        }
    }

    #[test]
    fn a_lost_wave_writes_its_record() {
        let mut app = run();
        play_wave(&mut app, |_| {});

        let record = play_wave(&mut app, |app| {
            escape(app, "Runner", 0);
            pile(app).amount = 0;
        });

        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::GameOver
        );
        assert_eq!(wave_records(&app).len(), 2);
        assert_eq!(record.wave, 2);
        assert_eq!(record.leaks(), 1);
        assert_eq!(record.pile_end, 0);
    }

    #[test]
    fn the_last_wave_writes_its_record() {
        let mut app = run();
        let last = {
            let mut waves = app.world_mut().resource_mut::<WaveManager>();
            waves.current_wave = waves.waves.len() as u32 - 1;
            waves.waves.len() as u32
        };

        let record = play_wave(&mut app, |app| kill(app, &["Boss"]));

        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::GameOver,
            "the run is won"
        );
        assert_eq!(record.wave, last);
        assert_eq!(record.kills_of("Boss"), 1);
    }

    #[test]
    fn the_records_reset_when_a_run_starts() {
        let mut app = run();
        play_wave(&mut app, |_| {});
        let mut next = app.world_mut().resource_mut::<NextState<GameState>>();
        next.set(GameState::GameOver);
        app.update();
        assert_eq!(wave_records(&app).len(), 1, "they outlive the run");

        let mut next = app.world_mut().resource_mut::<NextState<GameState>>();
        next.set(GameState::Playing);
        app.update();
        assert!(wave_records(&app).is_empty());
    }

    #[test]
    fn endless_writes_no_wave_record() {
        let mut app = wave_run_app(GameMode::Endless, 400);
        start_wave(&mut app);
        spawn(&mut app, &["Shambler"]);
        app.update();
        let mut next = app.world_mut().resource_mut::<NextState<GameState>>();
        next.set(GameState::GameOver);
        app.update();
        assert!(wave_records(&app).is_empty());
    }

    // -----------------------------------------------------------------------
    // The round: the Building phase before the wave, and the wave
    // -----------------------------------------------------------------------

    #[test]
    fn a_tower_placed_in_building_counts_in_the_next_waves_record() {
        let mut app = run();
        build(&mut app, |app| {
            place(app, GUN, 50);
            stats(app).scrap_spent += 50;
        });
        let first = play_wave(&mut app, |_| {});
        build(&mut app, |app| {
            place(app, MAGNET, 100);
            stats(app).scrap_spent += 100;
        });
        let second = play_wave(&mut app, |_| {});

        assert_eq!(first.towers.placed, 1, "placed before wave 1");
        assert_eq!(first.scrap.spent, 50);
        assert_eq!(second.towers.placed, 1);
        assert_eq!(second.scrap.spent, 100);
        let magnet = second.tower_deltas.iter().find(|t| t.id == MAGNET);
        assert_eq!(magnet.map(|t| t.invested), Some(100));
    }

    #[test]
    fn the_tower_deltas_are_what_each_tower_did_in_the_round() {
        let mut app = run();
        build(&mut app, |app| {
            place(app, GUN, 50);
            place(app, MAGNET, 100);
        });
        let first = play_wave(&mut app, |app| damage(app, GUN, 400.0));
        let second = play_wave(&mut app, |app| damage(app, GUN, 30.0));
        build(&mut app, |app| {
            app.world_mut().write_message(TowerSold {
                tower: MAGNET,
                refund: 60,
            });
        });
        let third = play_wave(&mut app, |_| {});

        let dealt = |record: &WaveRecord| -> Vec<(TowerId, f32)> {
            record
                .tower_deltas
                .iter()
                .map(|t| (t.id, t.damage_dealt))
                .collect()
        };
        assert_eq!(dealt(&first), [(MAGNET, 0.0), (GUN, 400.0)]);
        assert_eq!(dealt(&second), [(MAGNET, 0.0), (GUN, 30.0)], "not 430");
        let magnet = &third.tower_deltas[0];
        assert_eq!(
            (magnet.id, magnet.refund),
            (MAGNET, 60),
            "sold in its round"
        );

        let fourth = play_wave(&mut app, |_| {});
        let ids: Vec<TowerId> = fourth.tower_deltas.iter().map(|t| t.id).collect();
        assert_eq!(ids, [GUN], "a tower sold before the round is left out");
    }

    // -----------------------------------------------------------------------
    // Each counter: the second wave's record counts only its own round
    // -----------------------------------------------------------------------

    #[test]
    fn spawned_counts_each_kind() {
        let mut app = run();
        let first = play_wave(&mut app, |app| spawn(app, &["Shambler", "Shambler"]));
        let second = play_wave(&mut app, |app| spawn(app, &["Shambler", "Runner"]));

        assert_eq!(first.spawned(), 2);
        assert_eq!(second.enemies["Shambler"].spawned, 1);
        assert_eq!(second.enemies["Runner"].spawned, 1);
        assert_eq!(second.spawned(), 2);
    }

    #[test]
    fn kills_count_each_kind() {
        let mut app = run();
        let first = play_wave(&mut app, |app| kill(app, &["Shambler"; 3]));
        let second = play_wave(&mut app, |app| kill(app, &["Shambler", "Runner", "Runner"]));

        assert_eq!(first.kills(), 3);
        assert_eq!(second.kills_of("Shambler"), 1);
        assert_eq!(second.kills_of("Runner"), 2);
        assert_eq!(second.kills(), 3);
    }

    #[test]
    fn leaks_count_each_kind() {
        let mut app = run();
        let first = play_wave(&mut app, |app| escape(app, "Runner", 0));
        let second = play_wave(&mut app, |app| {
            escape(app, "Runner", 0);
            escape(app, "Runner", 0);
            escape(app, "Shambler", 0);
        });

        assert_eq!(first.leaks(), 1);
        assert_eq!(second.leaks_of("Runner"), 2);
        assert_eq!(second.leaks_of("Shambler"), 1);
        assert_eq!(second.leaks_by_kind(), [("Runner", 2), ("Shambler", 1)]);
    }

    #[test]
    fn picked_up_is_the_scrap_collected() {
        let mut app = run();
        let first = play_wave(&mut app, |app| drop_scrap(app, 40, true));
        let second = play_wave(&mut app, |app| {
            drop_scrap(app, 10, true);
            drop_scrap(app, 15, true);
        });

        assert_eq!(first.scrap.picked_up, 40);
        assert_eq!(second.scrap.picked_up, 25);
    }

    #[test]
    fn spent_is_the_scrap_paid_for_purchases() {
        let mut app = run();
        // Placements, upgrades and repairs each add their cost to
        // `RunStats::scrap_spent`.
        let first = play_wave(&mut app, |app| stats(app).scrap_spent += 120);
        build(&mut app, |app| stats(app).scrap_spent += 50);
        let second = play_wave(&mut app, |app| stats(app).scrap_spent += 25);

        assert_eq!(first.scrap.spent, 120);
        assert_eq!(second.scrap.spent, 75, "Building and the wave");
    }

    #[test]
    fn refunds_are_the_sale_refunds() {
        let mut app = run();
        // `TowerSales::sell` adds each refund to `RunStats::scrap_refunded`.
        let first = play_wave(&mut app, |app| stats(app).scrap_refunded += 30);
        let second = play_wave(&mut app, |app| stats(app).scrap_refunded += 18);

        assert_eq!(first.scrap.refunds, 30);
        assert_eq!(second.scrap.refunds, 18);
    }

    #[test]
    fn stolen_is_the_scrap_that_escaping_thieves_carry_off() {
        let mut app = run();
        let first = play_wave(&mut app, |app| escape(app, "Shambler", 25));
        let second = play_wave(&mut app, |app| {
            escape(app, "Runner", 15);
            escape(app, "Runner", 0);
        });

        assert_eq!(first.scrap.stolen, 25);
        assert_eq!(second.scrap.stolen, 15);
    }

    #[test]
    fn expired_is_the_value_of_the_drops_that_expired() {
        let mut app = run();
        let first = play_wave(&mut app, |app| {
            drop_scrap(app, 15, false);
            drop_scrap(app, 40, true);
        });
        let second = play_wave(&mut app, |app| drop_scrap(app, 5, false));

        assert_eq!(first.scrap.expired, 15);
        assert_eq!(first.scrap.picked_up, 40);
        assert_eq!(second.scrap.expired, 5);
    }

    #[test]
    fn placed_counts_the_towers_placed() {
        let mut app = run();
        let first = play_wave(&mut app, |app| place(app, GUN, 50));
        build(&mut app, |app| place(app, MAGNET, 100));
        let second = play_wave(&mut app, |app| {
            let gun = TowerId { serial: 2, ..GUN };
            place(app, gun, 50);
        });

        assert_eq!(first.towers.placed, 1);
        assert_eq!(second.towers.placed, 2, "Building and the wave");
    }

    #[test]
    fn sold_counts_the_towers_sold() {
        let mut app = run();
        build(&mut app, |app| {
            place(app, GUN, 50);
            place(app, MAGNET, 100);
        });
        let first = play_wave(&mut app, |app| {
            app.world_mut().write_message(TowerSold {
                tower: GUN,
                refund: 30,
            });
        });
        let second = play_wave(&mut app, |app| {
            app.world_mut().write_message(TowerSold {
                tower: MAGNET,
                refund: 60,
            });
        });

        assert_eq!(first.towers.sold, 1);
        assert_eq!(second.towers.sold, 1);
    }

    #[test]
    fn upgraded_counts_the_upgrades_bought() {
        let mut app = run();
        // `apply_track_upgrade` counts each upgrade, on any track.
        let first = play_wave(&mut app, |app| stats(app).upgrades += 2);
        build(&mut app, |app| stats(app).upgrades += 1);
        let second = play_wave(&mut app, |_| {});

        assert_eq!(first.towers.upgraded, 2);
        assert_eq!(second.towers.upgraded, 1);
    }

    #[test]
    fn lost_counts_the_towers_turned_to_rubble() {
        let mut app = run();
        let rubble = |app: &mut App, id: TowerId| {
            let tower = app.world_mut().spawn(id).id();
            app.world_mut().trigger(TowerBecameRubble { entity: tower });
        };
        let first = play_wave(&mut app, |app| rubble(app, GUN));
        let second = play_wave(&mut app, |app| {
            rubble(app, MAGNET);
            rubble(app, TowerId { serial: 2, ..GUN });
        });

        assert_eq!(first.towers.lost, 1);
        assert_eq!(second.towers.lost, 2);
    }

    #[test]
    fn repaired_counts_the_repairs_bought() {
        let mut app = run();
        // `apply_repair` counts each repair, of rubble or of a damaged
        // tower.
        let first = play_wave(&mut app, |app| stats(app).repairs += 1);
        build(&mut app, |app| stats(app).repairs += 2);
        let second = play_wave(&mut app, |app| stats(app).repairs += 1);

        assert_eq!(first.towers.repaired, 1);
        assert_eq!(second.towers.repaired, 3);
    }

    #[test]
    fn the_pile_is_noted_at_the_start_of_the_round_and_the_end_of_the_wave() {
        let mut app = run();
        build(&mut app, |app| pile(app).amount -= 50);
        let first = play_wave(&mut app, |app| pile(app).amount += 30);
        build(&mut app, |app| pile(app).amount += 20);
        let second = play_wave(&mut app, |app| pile(app).amount -= 100);

        assert_eq!((first.pile_start, first.pile_end), (250, 230));
        assert_eq!((second.pile_start, second.pile_end), (230, 150));
    }

    #[test]
    fn the_duration_counts_only_the_wave() {
        let mut app = run();
        build(&mut app, |app| {
            for _ in 0..20 {
                app.update();
            }
        });
        let record = play_wave(&mut app, |app| {
            for _ in 0..38 {
                app.update();
            }
        });

        // From the update that starts the wave to the one that ends it.
        let frames = 38.0 + 2.0;
        let expected = frames * WAVE_RUN_FRAME.as_secs_f32();
        assert!(
            (record.duration_secs - expected).abs() < 1e-3,
            "{} s, not {expected} s",
            record.duration_secs
        );
    }
}

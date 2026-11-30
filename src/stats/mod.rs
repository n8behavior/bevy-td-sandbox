//! Per-run statistics: run totals in [`resources::RunStats`], what each
//! placed tower did in [`towers::TowerRecords`], what happened to each
//! enemy type in [`enemies::EnemyTypeRecords`], and what happened in each
//! Classic wave in [`waves::WaveRecords`].
//!
//! [`systems::init_stats`] inserts a zeroed `RunStats`, and empty
//! `TowerRecords`, `EnemyTypeRecords` and `WaveRecords`, on
//! `OnEnter(Playing)`, or the saved ones for a load (`crate::save`). [`systems::on_enemy_died_stats`] observes
//! [`EnemyDied`](crate::enemy::events::EnemyDied) to increment per-type
//! kill counters, [`systems::on_enemy_escaped_stats`] counts the scrap
//! that escaping thieves carry off, and [`systems::track_survival_time`]
//! updates elapsed time each frame. The systems that spend, refund and
//! expire scrap, and that upgrade and repair towers, count into `RunStats`
//! where they happen.
//!
//! A tower's record starts with its `TowerPlaced` and outlives the tower.
//! [`systems::count_tower_records`] counts the gameplay records
//! (`crate::records`) into it in `PostUpdate`:
//!
//! - `TowerPlaced`: starts the record, with the placement cost.
//! - `DamageDealt`: the damage of a tower source.
//! - `EnemyKilled`: the kill points, each tower's share of the kill
//!   (`EnemyKilled::shares`). A share of terrain goes to no tower.
//! - `ScrapCollected`: the return. A drop counts for the tower that gave
//!   the killing blow, whoever picks it up, and for the tower that picks it
//!   up, once for a tower that is both. An expired drop counts for no one.
//! - `TowerDamaged`: the damage taken.
//! - `TowerSold`: the refund, added to the return, and the status `Sold`.
//!
//! The damage dealt, the kill points and the damage taken also count
//! against the enemy type the record names (`TowerRecord::matchups`).
//!
//! No record carries an upgrade or a repair, or the slow time of an aura:
//! `apply_track_upgrade`, `apply_repair` and `slow_aura` add them where
//! they happen. [`systems::on_tower_rubble_stats`] observes
//! `TowerBecameRubble`: the status `Rubble`, the times turned to rubble,
//! and the start of the time as rubble, which a repair, a sale or the end
//! of the run ([`systems::end_tower_records`], on leaving Playing) ends.
//! The pile and terrain have no `TowerId`, so they get no tower record;
//! `RunStats` still counts them.
//!
//! A record notes when the tower paid off as the HUD shows it: the wave
//! ([`towers::ShownWave`], noted as each phase starts) or the run time.
//!
//! The record of an enemy type ([`enemies`]) counts its enemies spawned,
//! leaked and their time alive in the observers of `EnemySpawned`,
//! `EnemyDied` and `EnemyEscaped`, and the damage it took from each tower
//! type and terrain in [`systems::count_enemy_type_records`]. Its kills
//! are those of `RunStats`.
//!
//! [`panel`] shows the inspected tower's record in the tower panel.
//!
//! A wave's record ([`waves`]) is written as the wave leaves Defending,
//! from the diagnostics' window of it and the differences of `RunStats`
//! and `TowerRecords` over its round, so it needs `GameDiagnosticsPlugin`
//! too. [`summary`] shows it in the Building phase that follows.
//!
//! [`report`] builds the tables of the end-of-run report from
//! `TowerRecords`, `EnemyTypeRecords` and `WaveRecords`, and prints them to
//! the log on entering GameOver.

pub mod enemies;
pub mod panel;
pub mod report;
pub mod resources;
pub mod summary;
pub mod systems;
pub mod towers;
pub mod waves;

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::common_conditions::on_timer;

use crate::states::{GameState, PlayPhase};
use crate::tower::upgrade::{InspectedTower, PanelSections};

pub struct StatsPlugin;

impl Plugin for StatsPlugin {
    fn build(&self, app: &mut App) {
        // `TowerPlugin` owns the panel's resources; the stats section reads
        // them, so they exist without it too.
        app.init_resource::<towers::TowerRecords>()
            .init_resource::<enemies::EnemyTypeRecords>()
            .init_resource::<towers::ShownWave>()
            .init_resource::<waves::WaveRecords>()
            .init_resource::<waves::RoundStart>()
            .init_resource::<PanelSections>()
            .init_resource::<InspectedTower>()
            .add_systems(Startup, panel::register_tower_stats_section)
            .add_systems(
                OnEnter(GameState::Playing),
                (
                    systems::init_stats,
                    waves::start_first_round
                        .after(systems::init_stats)
                        .after(crate::pile::init_pile),
                ),
            )
            .add_systems(OnExit(GameState::Playing), systems::end_tower_records)
            .add_systems(OnEnter(GameState::GameOver), report::log_run_report)
            .add_systems(
                OnEnter(PlayPhase::Building),
                (systems::note_shown_wave, summary::show_wave_summary),
            )
            .add_systems(OnEnter(PlayPhase::Defending), systems::note_shown_wave)
            .add_systems(
                OnExit(PlayPhase::Defending),
                waves::write_wave_record.after(crate::diagnostics::systems::close_window),
            )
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
                (
                    systems::count_tower_records,
                    systems::count_enemy_type_records,
                )
                    .run_if(in_state(GameState::Playing)),
            )
            .add_observer(systems::on_enemy_spawned_stats)
            .add_observer(systems::on_enemy_died_stats)
            .add_observer(systems::on_enemy_escaped_stats)
            .add_observer(systems::on_tower_rubble_stats);
    }
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::enemies::{EnemyTypeRecords, SpawnedAt};
    use super::resources::RunStats;
    use super::towers::{Matchup, RunMoment, TowerRecords, TowerStatus};
    use super::*;
    use crate::camera::components::ScreenShake;
    use crate::endless::resources::EndlessSpawner;
    use crate::enemy::components::{Health, SplitsOnDeath, StolenScrap};
    use crate::enemy::events::EnemyEscaped;
    use crate::enemy::systems::{check_enemy_death, on_splits_on_death};
    use crate::records::{
        Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, TowerDamaged,
        TowerPlaced, TowerSold,
    };
    use crate::states::{GameMode, PlayPhase};
    use crate::terrain::components::Terrain;
    use crate::test_helpers::{
        enemy_app, insert_pile, spawn_enemy, test_app, test_wave_manager, tower_record,
    };
    use crate::tower::components::TowerId;
    use crate::tower::events::TowerBecameRubble;
    use crate::wave::resources::WaveManager;

    const A: TowerId = TowerId {
        kind: "ScrapGun",
        serial: 3,
        cell: IVec2::new(61, 7),
    };
    const B: TowerId = TowerId {
        kind: "Magnet",
        serial: 1,
        cell: IVec2::new(20, 16),
    };

    /// A headless app with `StatsPlugin` in `GameState::Playing`, in
    /// `mode`, with a Classic `WaveManager` at its first wave.
    fn stats_app(mode: GameMode) -> App {
        let mut app = test_app();
        app.init_state::<GameState>()
            .add_sub_state::<PlayPhase>()
            .insert_resource(mode)
            .insert_resource(test_wave_manager())
            .add_plugins(StatsPlugin);
        app.update();
        set_state(&mut app, GameState::Playing);
        app
    }

    fn set_state(app: &mut App, state: GameState) {
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(state);
        app.update();
    }

    fn set_phase(app: &mut App, phase: PlayPhase) {
        app.world_mut()
            .resource_mut::<NextState<PlayPhase>>()
            .set(phase);
        app.update();
    }

    fn records(app: &App) -> &TowerRecords {
        app.world().resource::<TowerRecords>()
    }

    fn place(app: &mut App, tower: TowerId, cost: u32) {
        app.world_mut().write_message(TowerPlaced { tower, cost });
        app.update();
    }

    /// A pickup of a drop worth `amount` by `collector`, from a kill by
    /// `killer`.
    fn collect(app: &mut App, collector: Collector, killer: DamageSource, amount: u32) {
        app.world_mut().write_message(ScrapCollected {
            collector,
            amount,
            dropped_by: Some(killer),
        });
        app.update();
    }

    #[test]
    fn tower_placed_starts_a_record_labeled_with_its_id() {
        let mut app = stats_app(GameMode::Classic);
        assert!(records(&app).is_empty());

        place(&mut app, A, 50);

        assert_eq!(records(&app).len(), 1);
        let record = tower_record(&app, &A);
        assert_eq!(record.id.to_string(), "ScrapGun #3 (61, 7)");
        assert_eq!(record.cost(), 50);
        assert_eq!(record.status, TowerStatus::Active);
    }

    #[test]
    fn records_reset_when_a_run_starts() {
        let mut app = stats_app(GameMode::Classic);
        place(&mut app, A, 50);
        place(&mut app, B, 80);
        assert_eq!(records(&app).len(), 2);

        set_state(&mut app, GameState::GameOver);
        assert_eq!(records(&app).len(), 2, "the records outlive the run");
        set_state(&mut app, GameState::Playing);

        assert!(records(&app).is_empty(), "the second run starts with none");
    }

    #[test]
    fn each_record_updates_the_tower_it_names() {
        let mut app = stats_app(GameMode::Classic);
        place(&mut app, A, 50);
        place(&mut app, B, 80);
        let enemy = Entity::PLACEHOLDER;

        app.world_mut().write_message(DamageDealt {
            source: DamageSource::Tower(A),
            target: enemy,
            target_kind: Some("Runner"),
            raw: 20.0,
            dealt: 12.0,
            overkill: 6.0,
        });
        app.world_mut().write_message(EnemyKilled {
            enemy,
            kind: Some("Runner"),
            killer: Some(DamageSource::Tower(A)),
            shares: vec![(DamageSource::Tower(A), 1.0)],
            loot: 10,
        });
        app.world_mut().write_message(TowerDamaged {
            tower: B,
            attacker: enemy,
            attacker_kind: Some("Brute"),
            raw: 30.0,
            dealt: 25.0,
            destroyed: true,
        });
        app.update();
        // B picks up the drop of A's kill.
        collect(&mut app, Collector::Tower(B), DamageSource::Tower(A), 10);
        app.world_mut().write_message(TowerSold {
            tower: B,
            refund: 48,
        });
        app.update();

        let a = tower_record(&app, &A);
        assert_eq!(a.damage_dealt, 12.0, "dealt, without overkill");
        assert_eq!(a.kill_points, 1.0);
        assert_eq!(a.returned, 10, "the drop of its kill");
        assert_eq!(a.damage_taken, 0.0);
        assert_eq!(a.status, TowerStatus::Active);
        assert_eq!(a.matchups.len(), 1);
        assert_eq!(
            a.matchups["Runner"],
            Matchup {
                damage_dealt: 12.0,
                kill_points: 1.0,
                damage_taken: 0.0,
            },
            "its hit and its kill of a Runner"
        );

        let b = tower_record(&app, &B);
        assert_eq!(b.damage_dealt, 0.0);
        assert_eq!(b.kill_points, 0.0);
        assert_eq!(b.returned, 10, "the drop it picked up");
        assert_eq!(b.damage_taken, 25.0);
        assert_eq!(b.matchups.len(), 1);
        assert_eq!(
            b.matchups["Brute"],
            Matchup {
                damage_taken: 25.0,
                ..default()
            },
            "the attack of a Brute"
        );
        assert_eq!(b.refund, 48);
        assert_eq!(b.total_return(), 58);
        assert_eq!(b.status, TowerStatus::Sold);
    }

    #[test]
    fn pile_pickups_and_terrain_update_no_tower_record() {
        let mut app = stats_app(GameMode::Classic);
        place(&mut app, A, 50);
        let before = tower_record(&app, &A).clone();
        let terrain = DamageSource::Terrain(Terrain::Radioactive);

        app.world_mut().write_message(DamageDealt {
            source: terrain,
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: 5.0,
            dealt: 5.0,
            overkill: 0.0,
        });
        app.world_mut().write_message(EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some("Shambler"),
            killer: Some(terrain),
            shares: vec![(terrain, 1.0)],
            loot: 5,
        });
        app.update();
        collect(&mut app, Collector::Pile, terrain, 5);

        assert_eq!(records(&app).len(), 1);
        assert_eq!(tower_record(&app, &A), &before);
    }

    #[test]
    fn paid_off_notes_the_wave_the_hud_shows_and_keeps_it() {
        let mut app = stats_app(GameMode::Classic);
        place(&mut app, A, 20);
        app.world_mut().resource_mut::<WaveManager>().current_wave = 6;
        set_phase(&mut app, PlayPhase::Defending);
        collect(&mut app, Collector::Pile, DamageSource::Tower(A), 10);
        assert_eq!(tower_record(&app, &A).paid_off, None, "net -10");

        // Its last pickup ends the wave: `on_wave_complete` advances
        // `current_wave` before Building starts.
        app.world_mut().resource_mut::<WaveManager>().current_wave = 7;
        collect(&mut app, Collector::Pile, DamageSource::Tower(A), 10);
        assert_eq!(
            tower_record(&app, &A).paid_off,
            Some(RunMoment::Wave(7)),
            "net 0 in wave 7, which the HUD showed"
        );

        set_phase(&mut app, PlayPhase::Building);
        collect(&mut app, Collector::Pile, DamageSource::Tower(A), 10);
        assert_eq!(tower_record(&app, &A).paid_off, Some(RunMoment::Wave(7)));

        place(&mut app, B, 10);
        collect(&mut app, Collector::Pile, DamageSource::Tower(B), 10);
        assert_eq!(
            tower_record(&app, &B).paid_off,
            Some(RunMoment::Wave(8)),
            "Building shows the next wave"
        );
    }

    #[test]
    fn paid_off_notes_the_run_time_in_endless() {
        let mut app = stats_app(GameMode::Endless);
        app.insert_resource(EndlessSpawner {
            elapsed_time: 65.5,
            spawn_timer: Timer::default(),
            enemies_spawned: 0,
        });
        place(&mut app, B, 10);
        collect(&mut app, Collector::Tower(B), DamageSource::Tower(A), 15);

        assert_eq!(tower_record(&app, &B).paid_off, Some(RunMoment::Time(65.5)));
    }

    /// Turns the tower `id` to rubble, as `on_tower_becomes_rubble` does.
    fn turn_to_rubble(app: &mut App, id: TowerId) {
        let tower = app.world_mut().spawn(id).id();
        app.world_mut().trigger(TowerBecameRubble { entity: tower });
    }

    #[test]
    fn time_as_rubble_runs_until_the_sale_or_the_end_of_the_run() {
        let mut app = stats_app(GameMode::Classic);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            250,
        )));
        place(&mut app, A, 50);
        place(&mut app, B, 80);
        turn_to_rubble(&mut app, A);
        turn_to_rubble(&mut app, B);
        assert_eq!(tower_record(&app, &A).status, TowerStatus::Rubble);
        assert_eq!(tower_record(&app, &A).rubbled, 1);

        for _ in 0..4 {
            app.update();
        }
        // B is sold as rubble, in the fifth update.
        app.world_mut().write_message(TowerSold {
            tower: B,
            refund: 10,
        });
        app.update();
        for _ in 0..4 {
            app.update();
        }
        // A is still rubble when the run ends, in the tenth update.
        set_state(&mut app, GameState::GameOver);
        for _ in 0..4 {
            app.update();
        }

        let near = |secs: f32, expected: f32| (secs - expected).abs() < 1e-3;
        let a = tower_record(&app, &A);
        assert_eq!(a.status, TowerStatus::Rubble, "still rubble at the end");
        assert!(near(a.rubble_secs, 2.5), "{} s, not 2.5 s", a.rubble_secs);
        let b = tower_record(&app, &B);
        assert_eq!(b.status, TowerStatus::Sold);
        assert!(near(b.rubble_secs, 1.25), "{} s, not 1.25 s", b.rubble_secs);
    }

    // -- the records of each enemy type --

    /// The time each update of an [`enemy_stats_app`] advances.
    const FRAME: Duration = Duration::from_millis(250);

    /// A Classic run with `StatsPlugin`, the five enemy types and the
    /// Boss's split, so enemies spawn from their blueprints as in a wave.
    /// An enemy at 0 HP dies in the next update. Each update advances
    /// [`FRAME`].
    fn enemy_stats_app() -> App {
        let mut app = enemy_app();
        app.init_state::<GameState>()
            .add_sub_state::<PlayPhase>()
            .insert_resource(GameMode::Classic)
            .insert_resource(test_wave_manager())
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            // The Boss's death shakes the screen.
            .init_resource::<ScreenShake>()
            .add_plugins(StatsPlugin)
            .add_observer(on_splits_on_death)
            .add_systems(Update, check_enemy_death);
        insert_pile(&mut app, 100);
        app.update();
        set_state(&mut app, GameState::Playing);
        app
    }

    fn updates(app: &mut App, count: u32) {
        for _ in 0..count {
            app.update();
        }
    }

    /// Takes the last health of `enemy`: it dies in the next update.
    fn kill_enemy(app: &mut App, enemy: Entity) {
        app.world_mut().get_mut::<Health>(enemy).unwrap().current = 0.0;
        app.update();
    }

    fn enemy_types(app: &App) -> &EnemyTypeRecords {
        app.world().resource::<EnemyTypeRecords>()
    }

    fn near(secs: f32, expected: f32) -> bool {
        (secs - expected).abs() < 1e-3
    }

    #[test]
    fn enemy_type_records_count_spawns_kills_leaks_scrap_lost_and_time_alive() {
        let mut app = enemy_stats_app();
        let boss = spawn_enemy(&mut app, "Boss", 1);
        let thief = spawn_enemy(&mut app, "Runner", 1);
        let runner = spawn_enemy(&mut app, "Runner", 1);
        let splits = app.world().get::<SplitsOnDeath>(boss).unwrap().count;
        assert!(splits > 0, "the Boss splits");
        let spawned_at = app.world().get::<SpawnedAt>(boss).copied();
        assert!(spawned_at.is_some(), "an enemy notes its spawn time");

        // The Boss dies in the fifth update: 1.25 s alive. It leaves its
        // Shamblers behind.
        updates(&mut app, 4);
        kill_enemy(&mut app, boss);
        // The thief escapes with 15 scrap at once, also after 1.25 s.
        app.world_mut().entity_mut(thief).insert(StolenScrap(15));
        app.world_mut().trigger(EnemyEscaped { entity: thief });
        // The other Runner dies 0.75 s later: 2 s alive.
        updates(&mut app, 2);
        kill_enemy(&mut app, runner);

        let stats = app.world().resource::<RunStats>();
        assert_eq!(stats.kills_of("Boss"), 1);
        assert_eq!(stats.kills_of("Runner"), 1, "the thief got away");
        assert_eq!(stats.kills_of("Shambler"), 0);

        let records = enemy_types(&app);
        let boss = records.get("Boss").unwrap();
        assert_eq!((boss.spawned, boss.leaked, boss.scrap_lost), (1, 0, 0));
        assert_eq!(boss.lifetimes, 1);
        assert!(near(boss.alive_secs, 1.25), "{} s", boss.alive_secs);

        let runner = records.get("Runner").unwrap();
        assert_eq!(
            (runner.spawned, runner.leaked, runner.scrap_lost),
            (2, 1, 15)
        );
        assert_eq!(runner.lifetimes, 2, "the kill and the escape");
        assert!(
            near(runner.alive_secs, 1.25 + 2.0),
            "{} s",
            runner.alive_secs
        );

        let shambler = records.get("Shambler").unwrap();
        assert_eq!(shambler.spawned, splits, "the Boss's split");
        assert_eq!(shambler.lifetimes, 0, "all still alive");
        assert_eq!(shambler.average_alive_secs(), None);
    }

    #[test]
    fn damage_counts_for_the_tower_type_and_terrain_as_its_own_source() {
        let mut app = enemy_stats_app();
        let terrain = DamageSource::Terrain(Terrain::Radioactive);
        for (source, kind, dealt) in [
            (DamageSource::Tower(A), "Brute", 40.0),
            (DamageSource::Tower(B), "Brute", 10.0),
            (terrain, "Brute", 25.0),
            (DamageSource::Tower(A), "Runner", 12.0),
        ] {
            app.world_mut().write_message(DamageDealt {
                source,
                target: Entity::PLACEHOLDER,
                target_kind: Some(kind),
                raw: dealt,
                dealt,
                overkill: 0.0,
            });
        }
        app.update();

        let brute = enemy_types(&app).get("Brute").unwrap();
        assert_eq!(brute.damage_by_tower.len(), 2);
        assert_eq!(brute.damage_by_tower[A.kind], 40.0);
        assert_eq!(brute.damage_by_tower[B.kind], 10.0);
        assert_eq!(brute.damage_by_terrain[&Terrain::Radioactive], 25.0);
        assert!(
            !brute.damage_by_tower.contains_key("Radioactive"),
            "terrain is under no tower type"
        );
        assert_eq!(brute.top_tower(), Some((A.kind, 40.0 / 75.0)));
        assert_eq!(
            enemy_types(&app).get("Runner").unwrap().damage_taken(),
            12.0
        );
    }

    #[test]
    fn enemy_type_records_reset_when_a_run_starts() {
        let mut app = enemy_stats_app();
        spawn_enemy(&mut app, "Shambler", 1);
        assert!(!enemy_types(&app).is_empty());

        set_state(&mut app, GameState::GameOver);
        assert!(!enemy_types(&app).is_empty(), "the records outlive the run");
        set_state(&mut app, GameState::Playing);

        assert!(
            enemy_types(&app).is_empty(),
            "the second run starts with none"
        );
    }
}

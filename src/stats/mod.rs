//! Per-run statistics: run totals in [`resources::RunStats`], what each
//! placed tower did in [`towers::TowerRecords`], and what happened in each
//! Classic wave in [`waves::WaveRecords`].
//!
//! [`systems::init_stats`] inserts a zeroed `RunStats`, an empty
//! `TowerRecords` and empty `WaveRecords` on `OnEnter(Playing)`.
//! [`systems::on_enemy_died_stats`] observes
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
//! [`panel`] shows the inspected tower's record in the tower panel.
//!
//! A wave's record ([`waves`]) is written as the wave leaves Defending,
//! from the diagnostics' window of it and the differences of `RunStats`
//! and `TowerRecords` over its round, so it needs `GameDiagnosticsPlugin`
//! too. [`summary`] shows it in the Building phase that follows.
//!
//! [`report`] builds the tables of the end-of-run report from
//! `TowerRecords` and `WaveRecords`, and prints them to the log on entering
//! GameOver.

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
                systems::count_tower_records.run_if(in_state(GameState::Playing)),
            )
            .add_observer(systems::on_enemy_died_stats)
            .add_observer(systems::on_enemy_escaped_stats)
            .add_observer(systems::on_tower_rubble_stats);
    }
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::towers::{RunMoment, TowerRecords, TowerStatus};
    use super::*;
    use crate::endless::resources::EndlessSpawner;
    use crate::records::{
        Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, TowerDamaged,
        TowerPlaced, TowerSold,
    };
    use crate::states::{GameMode, PlayPhase};
    use crate::terrain::components::Terrain;
    use crate::test_helpers::{test_app, test_wave_manager, tower_record};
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

        let b = tower_record(&app, &B);
        assert_eq!(b.damage_dealt, 0.0);
        assert_eq!(b.kill_points, 0.0);
        assert_eq!(b.returned, 10, "the drop it picked up");
        assert_eq!(b.damage_taken, 25.0);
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
}

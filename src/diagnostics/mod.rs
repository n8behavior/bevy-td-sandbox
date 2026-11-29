//! Diagnostics for developers: one summary per wave of what happened to the
//! enemies, how often pathfinding failed, which enemies got stuck, and what
//! happened to the towers.
//!
//! [`WaveDiagnostics`] is the open window. It counts the gameplay records
//! (`crate::records`), a few triggers (`EnemySpawned`, `EnemyEscaped`,
//! `TowerBecameRubble`, `TowerRepaired`, `GridChanged`, and the addition of
//! `PathfindingFailed`), and its own stuck check, which runs every
//! [`systems::STUCK_CHECK_SECS`] with the shared stuck rule
//! (`pathfinding::systems::stuck_reason`). Its queries don't need
//! `EnemyState`, so they count every enemy.
//!
//! On `OnExit(PlayPhase::Defending)` the window closes. It becomes a
//! [`WaveSummary`], which is logged and pushed to [`DiagnosticsHistory`],
//! and the window starts over. A Classic run closes one window per wave,
//! and a tower placed or sold during Building counts in the next wave's
//! summary. An Endless run never leaves Defending until it ends, so it gets
//! one summary, at the end. Both resources reset when a run starts.
//!
//! The summary goes to the log in three levels: one `info` line per window,
//! a `warn` line that lists the stuck enemies when there are any, and the
//! per-kind breakdowns at `debug`.
//!
//! It is compiled into every build: it is a few counters and a few log lines
//! per wave. It is not Bevy's `bevy::diagnostic`, which measures the engine.

pub mod components;
pub mod resources;
pub mod systems;

pub use components::LastStep;
pub use resources::{
    DiagnosticsHistory, EnemyCounts, KillSource, StuckEntry, StuckSummary, TowerChanges,
    WaveDiagnostics, WaveSummary,
};

use bevy::prelude::*;

use crate::enemy::raider::systems::hunt_towers;
use crate::enemy::systems::{enemy_escaped, enemy_reached_pile};
use crate::states::{GameState, PlayPhase};

pub struct GameDiagnosticsPlugin;

impl Plugin for GameDiagnosticsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WaveDiagnostics>()
            .init_resource::<DiagnosticsHistory>()
            .add_observer(systems::start_last_step)
            .add_observer(systems::count_spawn)
            .add_observer(systems::count_escape)
            .add_observer(systems::count_path_failure)
            .add_observer(systems::count_grid_change)
            .add_observer(systems::count_rubble)
            .add_observer(systems::count_repair)
            .add_systems(OnEnter(GameState::Playing), systems::reset_diagnostics)
            .add_systems(OnEnter(PlayPhase::Defending), systems::open_window)
            .add_systems(OnExit(PlayPhase::Defending), systems::close_window)
            .add_systems(Update, systems::track_last_step)
            // An enemy at its goal loses its `Path` and `Pathfind` to
            // bevy_northstar in `Update`. A thief at the pile gets its flee
            // route, an escaped enemy loses `Enemy`, and a Raider in range
            // of its target becomes `Engaged`, in the next `FixedUpdate`.
            // Checking after those three never takes that moment for
            // `NoRoute`.
            .add_systems(
                FixedUpdate,
                systems::check_stuck
                    .after(enemy_reached_pile)
                    .after(enemy_escaped)
                    .after(hunt_towers)
                    .run_if(in_state(PlayPhase::Defending)),
            )
            // In `PostUpdate`, so the last frame's records are counted
            // before the next frame's `OnExit(PlayPhase::Defending)`.
            .add_systems(
                PostUpdate,
                systems::count_records.run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fmt;
    use std::sync::Once;
    use std::time::Duration;

    use bevy::ecs::schedule::SingleThreadedExecutor;
    use bevy::log::tracing::field::{Field, Visit};
    use bevy::log::tracing::{self, Event, Level, Subscriber};
    use bevy::log::tracing_subscriber::layer::{Context, Layer, SubscriberExt};
    use bevy::log::tracing_subscriber::registry;
    use bevy::time::TimeUpdateStrategy;
    use bevy_northstar::prelude::*;

    use super::resources::UNNAMED;
    use super::*;
    use crate::enemy::components::{Enemy, EnemyState, Engaged, LootValue, StealsScrap};
    use crate::enemy::events::{EnemyEscaped, EnemySpawned};
    use crate::pathfinding::GridChanged;
    use crate::pathfinding::systems::{NOT_MOVING_SECS, StuckReason};
    use crate::pile::resources::PileState;
    use crate::records::{DamageSource, EnemyKilled, ScrapStolen, TowerPlaced, TowerSold};
    use crate::states::GameMode;
    use crate::terrain::components::Terrain;
    use crate::test_helpers::{
        EnemyBuilder, TowerBuilder, insert_pile, test_app, test_wave_manager,
    };
    use crate::tower::components::TowerId;
    use crate::tower::events::{TowerBecameRubble, TowerRepaired};
    use crate::wave::resources::WaveManager;

    /// The time each update advances.
    const FRAME: Duration = Duration::from_millis(250);

    fn cell(x: u32, y: u32) -> UVec3 {
        UVec3::new(x, y, 0)
    }

    /// A headless app with the diagnostics, in `GameState::Playing` and
    /// `PlayPhase::Building`, with a Classic `WaveManager` at its first
    /// wave even in Endless.
    fn diagnostics_app(mode: GameMode) -> App {
        let mut app = test_app();
        app.init_state::<GameState>()
            .add_sub_state::<PlayPhase>()
            .insert_resource(mode)
            .insert_resource(test_wave_manager())
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_plugins(GameDiagnosticsPlugin);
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

    fn now(app: &App) -> f32 {
        app.world().resource::<Time>().elapsed_secs()
    }

    /// Updates `app` until `secs` more have passed.
    fn advance(app: &mut App, secs: f32) {
        let until = now(app) + secs;
        while now(app) < until {
            app.update();
        }
    }

    fn window(app: &App) -> &WaveDiagnostics {
        app.world().resource::<WaveDiagnostics>()
    }

    fn history(app: &App) -> &[WaveSummary] {
        &app.world().resource::<DiagnosticsHistory>().waves
    }

    /// The stuck reasons recorded for `enemy` in the open window.
    fn stuck_reasons(app: &App, enemy: Entity) -> Vec<StuckReason> {
        window(app)
            .stuck
            .keys()
            .filter(|(entity, _)| *entity == enemy)
            .map(|(_, reason)| *reason)
            .collect()
    }

    /// Spawns an enemy of `kind` that has a step to take, as a wave does.
    fn spawn_walker(app: &mut App, kind: &'static str) -> Entity {
        let enemy = EnemyBuilder::new()
            .named(kind)
            .agent_pos(cell(1, 1))
            .next_pos(cell(2, 1))
            .spawn(app);
        app.world_mut().trigger(EnemySpawned {
            entity: enemy,
            wave: 1,
        });
        enemy
    }

    /// Records the kill of `enemy`, as `check_enemy_death` does.
    fn kill(app: &mut App, enemy: Entity, kind: &'static str, killer: DamageSource) {
        app.world_mut().write_message(EnemyKilled {
            enemy,
            kind: Some(kind),
            killer: Some(killer),
            shares: vec![(killer, 1.0)],
            loot: 5,
        });
        app.world_mut().entity_mut(enemy).remove::<Enemy>();
    }

    fn tower_id(kind: &'static str, serial: u32) -> TowerId {
        TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 3),
        }
    }

    // -----------------------------------------------------------------------
    // The window
    // -----------------------------------------------------------------------

    #[test]
    fn a_window_sums_up_its_wave_and_starts_over() {
        let mut app = diagnostics_app(GameMode::Classic);
        app.world_mut().resource_mut::<WaveManager>().current_wave = 6;
        let gun = tower_id("ScrapGun", 1);
        let wall = tower_id("ScrapGun", 2);
        let magnet = tower_id("ScrapMagnet", 1);

        // A tower placed during Building counts in the coming wave.
        app.world_mut().write_message(TowerPlaced {
            tower: gun,
            cost: 50,
        });
        app.update();

        set_phase(&mut app, PlayPhase::Defending);
        let started = now(&app);
        let shamblers = [(); 3].map(|_| spawn_walker(&mut app, "Shambler"));
        let runners = [(); 2].map(|_| spawn_walker(&mut app, "Runner"));

        kill(&mut app, shamblers[0], "Shambler", DamageSource::Tower(gun));
        kill(&mut app, runners[0], "Runner", DamageSource::Tower(gun));
        let radioactive = DamageSource::Terrain(Terrain::Radioactive);
        kill(&mut app, shamblers[1], "Shambler", radioactive);

        // A thief fails to find a path once, reaches the pile, and escapes.
        app.world_mut()
            .entity_mut(shamblers[2])
            .insert(PathfindingFailed);
        app.world_mut().write_message(ScrapStolen {
            enemy: shamblers[2],
            kind: Some("Shambler"),
            amount: 5,
        });
        app.world_mut().trigger(EnemyEscaped {
            entity: shamblers[2],
        });
        app.world_mut().entity_mut(shamblers[2]).remove::<Enemy>();

        // A runner enters PathfindingFailed twice, and stays alive in it.
        let stuck = runners[1];
        let stuck_at = app.world().get::<LastStep>(stuck).unwrap().at_secs;
        app.world_mut()
            .entity_mut(stuck)
            .remove::<NextPos>()
            .insert(PathfindingFailed)
            .remove::<PathfindingFailed>()
            .insert(PathfindingFailed);

        for _ in 0..3 {
            app.world_mut().trigger(GridChanged);
        }
        app.world_mut().write_message(TowerPlaced {
            tower: wall,
            cost: 50,
        });
        app.world_mut().write_message(TowerSold {
            tower: wall,
            refund: 30,
        });
        let magnet_tower = TowerBuilder::new().id(magnet).spawn(&mut app);
        app.world_mut().trigger(TowerBecameRubble {
            entity: magnet_tower,
        });
        app.world_mut().trigger(TowerRepaired {
            entity: magnet_tower,
        });

        // Until the stuck check finds the runner.
        let mut checked_at = None;
        for _ in 0..20 {
            app.update();
            if !window(&app).stuck.is_empty() {
                checked_at = Some(now(&app));
                break;
            }
        }
        let checked_at = checked_at.expect("the stuck check runs every 2 s");

        set_phase(&mut app, PlayPhase::Building);
        let closed = now(&app);

        let secs = checked_at - stuck_at;
        let expected = WaveSummary {
            wave: Some(7),
            duration_secs: closed - started,
            enemies: [
                (
                    "Shambler",
                    EnemyCounts {
                        spawned: 3,
                        killed: 2,
                        reached_pile: 1,
                        escaped: 1,
                        alive: 0,
                        path_failures: 1,
                        failed_enemies: 1,
                    },
                ),
                (
                    "Runner",
                    EnemyCounts {
                        spawned: 2,
                        killed: 1,
                        reached_pile: 0,
                        escaped: 0,
                        alive: 1,
                        path_failures: 2,
                        failed_enemies: 1,
                    },
                ),
            ]
            .into_iter()
            .collect(),
            kills: [
                (Some(KillSource::Tower("ScrapGun")), 2),
                (Some(KillSource::Terrain(Terrain::Radioactive)), 1),
            ]
            .into_iter()
            .collect(),
            grid_changes: 3,
            stuck: StuckSummary {
                enemies: 1,
                max_secs: secs,
                entries: vec![StuckEntry {
                    entity: stuck,
                    kind: "Runner",
                    cell: cell(1, 1),
                    reason: StuckReason::Failed,
                    secs,
                }],
            },
            towers: TowerChanges {
                placed: vec![gun, wall],
                sold: vec![wall],
                rubble: vec![magnet],
                repaired: vec![magnet],
            },
        };
        assert_eq!(history(&app), [expected]);
        let summary = &history(&app)[0];
        assert!(summary.duration_secs > 0.0);
        assert!(secs > 0.0);
        assert_eq!(summary.total().spawned, 5);
        assert_eq!(summary.total().failed_enemies, 2);
        assert_eq!(summary.failure_rate(), 0.4);

        assert_eq!(*window(&app), WaveDiagnostics::default(), "starts over");
    }

    #[test]
    fn classic_pushes_one_summary_per_wave() {
        let mut app = diagnostics_app(GameMode::Classic);
        for wave in 1..=2 {
            set_phase(&mut app, PlayPhase::Defending);
            spawn_walker(&mut app, "Shambler");
            advance(&mut app, 3.0);
            assert_eq!(history(&app).len(), wave - 1, "none while Defending");

            set_phase(&mut app, PlayPhase::Building);
            // `on_wave_complete` advances the wave.
            app.world_mut().resource_mut::<WaveManager>().current_wave += 1;
            advance(&mut app, 3.0);
            assert_eq!(history(&app).len(), wave, "one per wave");
        }

        // The last wave ends the run from Defending.
        set_phase(&mut app, PlayPhase::Defending);
        advance(&mut app, 3.0);
        set_state(&mut app, GameState::GameOver);
        let waves: Vec<_> = history(&app).iter().map(|s| s.wave).collect();
        assert_eq!(waves, [Some(1), Some(2), Some(3)]);
        let spawned: Vec<_> = history(&app).iter().map(|s| s.total().spawned).collect();
        assert_eq!(spawned, [1, 1, 0]);

        set_state(&mut app, GameState::Playing);
        assert!(history(&app).is_empty(), "a new run starts over");
        assert_eq!(*window(&app), WaveDiagnostics::default());
    }

    #[test]
    fn endless_pushes_one_summary_at_the_end_of_the_run() {
        let mut app = diagnostics_app(GameMode::Endless);
        set_phase(&mut app, PlayPhase::Defending);
        for _ in 0..3 {
            spawn_walker(&mut app, "Runner");
            advance(&mut app, 10.0);
        }
        assert!(history(&app).is_empty());

        set_state(&mut app, GameState::GameOver);
        assert_eq!(history(&app).len(), 1);
        let summary = &history(&app)[0];
        assert_eq!(summary.wave, None);
        assert_eq!(summary.total().spawned, 3);
        assert_eq!(summary.total().alive, 3);
        assert!(summary.duration_secs >= 30.0);
    }

    // -----------------------------------------------------------------------
    // LastStep and stuck enemies
    // -----------------------------------------------------------------------

    #[test]
    fn last_step_moves_only_on_a_cell_change() {
        let mut app = diagnostics_app(GameMode::Classic);
        let enemy = EnemyBuilder::new().agent_pos(cell(5, 5)).spawn(&mut app);
        let spawned = now(&app);
        assert_eq!(
            app.world().get::<LastStep>(enemy),
            Some(&LastStep {
                cell: cell(5, 5),
                at_secs: spawned,
            })
        );

        app.update();
        app.world_mut().get_mut::<AgentPos>(enemy).unwrap().0 = cell(6, 5);
        app.update();
        let moved = now(&app);
        assert!(moved > spawned);

        // Updates without a cell change, one of them a write of the same cell.
        app.update();
        app.world_mut().get_mut::<AgentPos>(enemy).unwrap().0 = cell(6, 5);
        app.update();
        assert_eq!(
            app.world().get::<LastStep>(enemy),
            Some(&LastStep {
                cell: cell(6, 5),
                at_secs: moved,
            })
        );
    }

    #[test]
    fn an_enemy_is_reported_once_for_each_reason() {
        let mut app = diagnostics_app(GameMode::Classic);
        set_phase(&mut app, PlayPhase::Defending);
        let failed = app
            .world_mut()
            .spawn((
                Enemy,
                AgentPos(cell(1, 1)),
                Pathfind::new(cell(9, 9)),
                PathfindingFailed,
            ))
            .id();
        let no_route = app.world_mut().spawn((Enemy, AgentPos(cell(2, 2)))).id();
        let not_moving = app
            .world_mut()
            .spawn((Enemy, AgentPos(cell(3, 3)), NextPos(cell(4, 3))))
            .id();

        // Six checks.
        advance(&mut app, 12.0);
        assert_eq!(stuck_reasons(&app, failed), [StuckReason::Failed]);
        assert_eq!(stuck_reasons(&app, no_route), [StuckReason::NoRoute]);
        assert_eq!(stuck_reasons(&app, not_moving), [StuckReason::NotMoving]);

        set_phase(&mut app, PlayPhase::Building);
        let stuck = &history(&app)[0].stuck;
        assert_eq!(stuck.enemies, 3);
        assert_eq!(stuck.entries.len(), 3, "one entry each");
        let longest = stuck.entries[0].secs;
        assert_eq!(stuck.max_secs, longest);
        assert!(longest >= 10.0, "kept at its longest, {longest}s");
    }

    #[test]
    fn not_moving_waits_for_5_s_without_a_cell_change() {
        let mut app = diagnostics_app(GameMode::Classic);
        set_phase(&mut app, PlayPhase::Defending);
        let enemy = app
            .world_mut()
            .spawn((Enemy, AgentPos(cell(3, 3)), NextPos(cell(4, 3))))
            .id();
        let spawned = now(&app);

        while stuck_reasons(&app, enemy).is_empty() {
            assert!(now(&app) - spawned < 10.0, "reported within 10 s");
            app.update();
        }
        let entry = window(&app).stuck[&(enemy, StuckReason::NotMoving)];
        assert!(
            entry.secs >= NOT_MOVING_SECS,
            "reported after {}s",
            entry.secs
        );
        assert_eq!(entry.secs, now(&app) - spawned);
    }

    #[test]
    fn a_route_that_changed_cell_1_s_ago_is_not_reported() {
        let mut app = diagnostics_app(GameMode::Classic);
        set_phase(&mut app, PlayPhase::Defending);
        let enemy = app
            .world_mut()
            .spawn((Enemy, AgentPos(cell(0, 3)), NextPos(cell(1, 3))))
            .id();

        // One cell a second for 12 s: six checks.
        for x in 1..=12 {
            advance(&mut app, 1.0);
            app.world_mut().get_mut::<AgentPos>(enemy).unwrap().0 = cell(x, 3);
        }
        assert!(window(&app).stuck.is_empty());
    }

    #[test]
    fn an_enemy_without_enemy_state_is_reported() {
        let mut app = diagnostics_app(GameMode::Classic);
        set_phase(&mut app, PlayPhase::Defending);
        // No `EnemyState`, unlike `EnemyBuilder`'s enemies, and no route.
        let enemy = app.world_mut().spawn((Enemy, AgentPos(cell(2, 2)))).id();

        advance(&mut app, 3.0);
        assert_eq!(stuck_reasons(&app, enemy), [StuckReason::NoRoute]);
    }

    #[test]
    fn an_engaged_enemy_is_not_reported() {
        let mut app = diagnostics_app(GameMode::Classic);
        set_phase(&mut app, PlayPhase::Defending);
        // A Raider in range of its target: no `EnemyState` and no route.
        let enemy = app
            .world_mut()
            .spawn((Enemy, Engaged, AgentPos(cell(2, 2))))
            .id();

        advance(&mut app, 3.0 + NOT_MOVING_SECS);
        assert!(stuck_reasons(&app, enemy).is_empty());
    }

    /// As bevy_northstar does in `Update` for an enemy at its goal: removes
    /// its `Pathfind` and `Path`. It also turns the enemy back to
    /// Approaching, so it reaches the pile again.
    fn arrive_at_pile(
        mut commands: Commands,
        mut enemies: Query<(Entity, &mut EnemyState), With<Enemy>>,
    ) {
        for (entity, mut state) in &mut enemies {
            *state = EnemyState::Approaching;
            commands.entity(entity).remove::<(Pathfind, Path)>();
        }
    }

    #[test]
    fn a_thief_waiting_at_the_pile_for_its_flee_route_is_not_stuck() {
        let mut app = diagnostics_app(GameMode::Classic);
        insert_pile(&mut app, 100);
        // A fixed step longer than a frame, as on a fast display: two
        // frames in three run no `FixedUpdate`, and through those the thief
        // waits at the pile with no route.
        app.insert_resource(Time::<Fixed>::from_seconds(0.75))
            .add_systems(FixedUpdate, enemy_reached_pile)
            .add_systems(Update, arrive_at_pile);
        set_phase(&mut app, PlayPhase::Defending);
        let center = app.world().resource::<PileState>().center;
        let thief = EnemyBuilder::new().agent_pos(center).spawn(&mut app);
        app.world_mut()
            .entity_mut(thief)
            .insert((StealsScrap, LootValue(5)));

        // It reaches the pile on every frame, through six checks.
        advance(&mut app, 12.0);
        assert!(window(&app).enemies[UNNAMED].reached_pile >= 10);
        assert!(window(&app).stuck.is_empty(), "{:?}", window(&app).stuck);
    }

    // -----------------------------------------------------------------------
    // Logging
    // -----------------------------------------------------------------------

    thread_local! {
        /// The events of this module logged on this thread, while a test
        /// captures them.
        static CAPTURED: RefCell<Option<Vec<(Level, String)>>> = const { RefCell::new(None) };
    }

    /// Records the events of this module into [`CAPTURED`].
    struct Capture;

    impl<S: Subscriber> Layer<S> for Capture {
        fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
            let metadata = event.metadata();
            if !metadata
                .target()
                .starts_with("bevy_td_sandbox::diagnostics")
            {
                return;
            }
            CAPTURED.with_borrow_mut(|captured| {
                if let Some(captured) = captured {
                    let mut message = Message(String::new());
                    event.record(&mut message);
                    captured.push((*metadata.level(), message.0));
                }
            });
        }
    }

    struct Message(String);

    impl Visit for Message {
        fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
            if field.name() == "message" {
                self.0 = format!("{value:?}");
            }
        }
    }

    /// The messages that this module logged at each level.
    struct Logs(Vec<(Level, String)>);

    impl Logs {
        fn at(&self, level: Level) -> Vec<&str> {
            self.0
                .iter()
                .filter(|(at, _)| *at == level)
                .map(|(_, message)| message.as_str())
                .collect()
        }
    }

    /// Runs `f`, and returns what this module logged on this thread
    /// meanwhile.
    ///
    /// The subscriber is global. tracing caches whether a log line is
    /// enabled when a thread first reaches it, and with a scoped subscriber
    /// a test on another thread can get there first and disable it.
    fn capture_logs(f: impl FnOnce()) -> Logs {
        static GLOBAL: Once = Once::new();
        GLOBAL.call_once(|| {
            tracing::subscriber::set_global_default(registry().with(Capture))
                .expect("no other global subscriber in the tests");
        });
        CAPTURED.set(Some(Vec::new()));
        f();
        Logs(CAPTURED.take().unwrap_or_default())
    }

    /// Runs a wave of `secs` from Building, and returns to Building.
    fn run_wave(app: &mut App, secs: f32, during: impl FnOnce(&mut App)) {
        set_phase(app, PlayPhase::Defending);
        during(app);
        advance(app, secs);
        set_phase(app, PlayPhase::Building);
        advance(app, 3.0);
    }

    #[test]
    fn logs_the_summary_once_per_window_and_the_stuck_list_only_when_any() {
        let mut app = diagnostics_app(GameMode::Classic);
        // So that `close_window` logs on this thread.
        app.edit_schedule(OnExit(PlayPhase::Defending), |schedule| {
            schedule.set_executor(SingleThreadedExecutor::new());
        });

        // Wave 1: an enemy that walks, and dies, so nothing is stuck.
        let logs = capture_logs(|| {
            run_wave(&mut app, 3.0, |app| {
                let walker = spawn_walker(app, "Shambler");
                app.world_mut().entity_mut(walker).remove::<Enemy>();
            });
        });
        let info = logs.at(Level::INFO);
        assert_eq!(info.len(), 1, "{info:?}");
        assert!(info[0].starts_with("wave 1 ("), "{}", info[0]);
        assert!(info[0].contains("stuck: 0;"), "{}", info[0]);
        assert_eq!(logs.at(Level::WARN), Vec::<&str>::new());
        let debug = logs.at(Level::DEBUG);
        assert!(debug.contains(&"wave 1: towers placed: ; sold: ; rubble: ; repaired: "));

        // Wave 2: an enemy with no route.
        app.world_mut().resource_mut::<WaveManager>().current_wave += 1;
        let mut stuck = None;
        let logs = capture_logs(|| {
            run_wave(&mut app, 3.0, |app| {
                stuck = Some(app.world_mut().spawn((Enemy, AgentPos(cell(2, 2)))).id());
            });
        });
        let info = logs.at(Level::INFO);
        assert_eq!(info.len(), 1, "{info:?}");
        assert!(info[0].starts_with("wave 2 ("), "{}", info[0]);
        assert!(info[0].contains("stuck: 1 (max "), "{}", info[0]);
        let warn = logs.at(Level::WARN);
        assert_eq!(warn.len(), 1, "{warn:?}");
        let entry = format!(
            "wave 2: stuck enemies: unnamed {} at (2, 2) NoRoute ",
            stuck.unwrap()
        );
        assert!(warn[0].starts_with(&entry), "{}", warn[0]);
    }
}

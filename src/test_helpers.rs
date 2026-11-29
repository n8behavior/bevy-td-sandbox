//! Shared test infrastructure: app setup, resource helpers, and entity builders.
//!
//! Entity builders ([`TowerBuilder`], [`EnemyBuilder`]) centralize component
//! construction so that adding or changing a required component propagates
//! automatically instead of requiring updates at every test spawn site.

use bevy::asset::LoadState;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy_northstar::prelude::*;
use std::collections::HashSet;
use std::time::{Duration, Instant};

use crate::common::constants::{CHUNK_SIZE, GridConfig};
use crate::common::shapes::{Shape, ShapeImages, ShapesPlugin};
use crate::diagnostics::GameDiagnosticsPlugin;
use crate::enemy::boss::BossPlugin;
use crate::enemy::brute::BrutePlugin;
use crate::enemy::components::{
    Armor, AttacksTowers, Enemy, EnemyName, EnemyRegistry, EnemyState, Health, LootValue, MoveSpeed,
};
use crate::enemy::raider::components::{Raider, RaiderTarget};
use crate::enemy::raider::{RaiderPlugin, RaiderStats};
use crate::enemy::runner::RunnerPlugin;
use crate::enemy::shambler::ShamblerPlugin;
use crate::enemy::spawn::spawn_from_blueprint;
use crate::enemy::systems::{scale_health_on_spawn, scale_speed_on_spawn};
use crate::pile::resources::{EdgeCells, PileGrowth, PileScrap, PileState};
use crate::pile::systems::{compute_pile_cells, pile_radius};
use crate::records::RecordsPlugin;
use crate::states::{GameMode, GameState, PlayPhase};
use crate::stats::StatsPlugin;
use crate::stats::resources::RunStats;
use crate::stats::systems::count_tower_records;
use crate::stats::towers::{ShownWave, TowerRecord, TowerRecords};
use crate::stats::waves::{WaveRecord, WaveRecords};
use crate::tower::TowerPlugin;
use crate::tower::components::{
    BaseCost, Damage, ProjectileVisuals, Range, SlowOnHit, TargetingMode, Tower, TowerBlueprint,
    TowerHealth, TowerId, TowerName, TowerRegistry, TowerState, Turret,
};
use crate::tower::placement::{SelectedTower, handle_tower_selection, spawn_preview};
use crate::tower::tuning::{TowerRules, TowerTypeRules};
use crate::tuning::{TuningData, TuningFile, parse};
use crate::wave::resources::WaveManager;
use crate::wave::systems::{WaveComplete, generate_waves, on_wave_complete};

/// Minimal headless App for testing (time ticking, no window/renderer).
/// Registers the gameplay record messages, which damage systems write.
pub fn test_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(bevy::state::app::StatesPlugin);
    app.add_plugins(RecordsPlugin);
    app
}

/// Every message of type `M` still in the app's buffers (written in this
/// update or the one before), oldest first.
pub fn read_messages<M: Message + Clone>(app: &App) -> Vec<M> {
    let messages = app.world().resource::<Messages<M>>();
    messages.get_cursor().read(messages).cloned().collect()
}

/// Removes every message of type `M` from the app's buffers and returns
/// them, oldest first, so the next call returns only newer ones.
pub fn take_messages<M: Message>(app: &mut App) -> Vec<M> {
    app.world_mut()
        .resource_mut::<Messages<M>>()
        .drain()
        .collect()
}

/// Minimal headless App with asset support (for testing materials, meshes, etc.).
///
/// File watching is off. Under the default `native` feature, every test app
/// would otherwise start an embedded-asset watcher over the whole crate
/// directory, `target/` included. Run in parallel, those exhaust the inotify
/// watch limit and the tests panic with `MaxFilesWatch`.
pub fn test_app_with_assets() -> App {
    let mut app = test_app();
    app.add_plugins(bevy::asset::AssetPlugin {
        watch_for_changes_override: Some(false),
        ..default()
    });
    app
}

/// Updates `app` until `done` returns true, for work that finishes on
/// another thread, such as an asset load. Panics after 10 seconds.
pub fn update_until(app: &mut App, mut done: impl FnMut(&World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        app.update();
        if done(app.world()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("update_until: not done after 10 seconds");
}

/// Updates `app` until the asset server has loaded the tuning file of `T`.
/// Panics with the load error if the file fails to load.
pub fn load_tuning<T: TuningData>(app: &mut App) {
    update_until(app, |world| {
        let handle = &world.resource::<TuningFile<T>>().handle;
        match world.resource::<AssetServer>().load_state(handle) {
            LoadState::Failed(err) => panic!("{err}"),
            state => state.is_loaded(),
        }
    });
}

/// The rules of every tower from the shipped `src/tower/stats.ron`, which
/// `TowerPlugin` loads.
pub fn tower_rules() -> TowerRules {
    parse(include_bytes!("tower/stats.ron")).expect("src/tower/stats.ron is valid")
}

/// The rules of each tower type with the shared rules of the shipped file
/// and no override, as the shipped tower files have none.
pub fn tower_type_rules() -> TowerTypeRules {
    TowerTypeRules::new(tower_rules())
}

/// The text of the tower file `file` with a `rules` field of `rules` at
/// its end, as a player adds an override of the shared rules.
pub fn with_rules(file: &str, rules: &str) -> String {
    let end = file.rfind(')').expect("a tower file is one RON struct");
    format!("{}    rules: {rules},\n{}", &file[..end], &file[end..])
}

/// Inserts [`tower_type_rules`], for an app that runs tower systems
/// (upgrades, repairs, sales, the upgrade panel) without `TowerPlugin`.
pub fn insert_tower_rules(app: &mut App) {
    app.insert_resource(tower_type_rules());
}

/// Headless app with the five enemy types and wave scaling, for spawn
/// tests. Built on [`test_app_with_assets`]: each type loads its
/// `stats.ron` through the asset server. Its grid has the size of
/// [`test_grid_config`].
pub fn enemy_app() -> App {
    let mut app = test_app_with_assets();
    app.init_resource::<EnemyRegistry>()
        .add_observer(scale_health_on_spawn)
        .add_observer(scale_speed_on_spawn)
        .add_plugins((
            ShamblerPlugin,
            RunnerPlugin,
            BrutePlugin,
            BossPlugin,
            RaiderPlugin,
        ));
    let config = test_grid_config();
    spawn_test_grid(&mut app, config.width, config.height);
    app.update(); // Startup: each type registers its blueprint.
    app
}

/// Adds [`ShapesPlugin`], so an inserted `Shape` sets its entity's sprite
/// image, and the asset support it needs if the app has none.
pub fn add_shapes(app: &mut App) {
    if !app.is_plugin_added::<bevy::asset::AssetPlugin>() {
        app.add_plugins(bevy::asset::AssetPlugin {
            watch_for_changes_override: Some(false),
            ..default()
        });
    }
    app.init_asset::<Image>().add_plugins(ShapesPlugin);
}

/// The image that `shape` shows. Needs [`add_shapes`].
pub fn shape_image(app: &App, shape: Shape) -> Handle<Image> {
    app.world().resource::<ShapeImages>().get(shape)
}

/// The image of `entity`'s sprite.
pub fn sprite_image(app: &App, entity: Entity) -> Handle<Image> {
    app.world()
        .get::<Sprite>(entity)
        .expect("entity has a Sprite")
        .image
        .clone()
}

/// Spawns one enemy from the blueprint `name` at `wave`, as a wave does,
/// and runs its commands and spawn observers. It spawns on the corner cell
/// (0, 0) and walks to the pile's center cell of [`test_grid_config`].
/// Needs [`enemy_app`].
pub fn spawn_enemy(app: &mut App, name: &'static str, wave: u32) -> Entity {
    app.world_mut()
        .run_system_once_with(spawn_enemy_system, (name, wave))
        .expect("spawn system runs")
}

fn spawn_enemy_system(
    In((name, wave)): In<(&'static str, u32)>,
    mut commands: Commands,
    registry: Res<EnemyRegistry>,
    grid: Query<Entity, With<OrdinalGrid>>,
) -> Entity {
    let blueprint = registry.lookup(name).expect("blueprint is registered");
    let grid = grid.single().expect("enemy_app spawns one grid");
    let config = test_grid_config();
    spawn_from_blueprint(
        &mut commands,
        blueprint,
        UVec3::ZERO,
        config.center(),
        grid,
        &config,
        wave,
    )
}

/// Asserts the `Health`, `MoveSpeed` and `LootValue` of an enemy that
/// spawned at wave 1, where scaling multiplies by 1.
pub fn assert_base_stats(app: &App, enemy: Entity, health: f32, speed: f32, loot: u32) {
    let enemy = app.world().entity(enemy);
    let hp = enemy.get::<Health>().expect("enemy has Health");
    assert_eq!((hp.current, hp.max), (health, health), "Health");
    let move_speed = enemy.get::<MoveSpeed>().expect("enemy has MoveSpeed");
    assert_eq!(
        (move_speed.base, move_speed.current),
        (speed, speed),
        "MoveSpeed"
    );
    let loot_value = enemy.get::<LootValue>().expect("enemy has LootValue");
    assert_eq!(loot_value.0, loot, "LootValue");
}

/// Puts `values` in the tuning file's asset of `T`, as the asset server
/// does when the file is saved, and updates until the game has applied it.
/// Call [`load_tuning`] first, or the first load would replace `values`.
pub fn reload_tuning<T: TuningData>(app: &mut App, values: T) {
    let handle = app.world().resource::<TuningFile<T>>().handle.clone();
    app.world_mut()
        .resource_mut::<Assets<T>>()
        .insert(&handle, values)
        .expect("the tuning file has an asset");
    app.update(); // Sends AssetEvent::Modified.
    app.update(); // TuningPlugin replaces Tuned<T>; the systems after it apply it.
}

/// Headless app with `TowerPlugin` and its seven tower types, for spawn
/// and reload tests. Built on [`test_app_with_assets`]: each type loads
/// its `stats.ron` through the asset server. The app has no `GameState`,
/// so only the systems that run in every state run, such as the reload of
/// a tower file.
pub fn tower_app() -> App {
    let mut app = test_app_with_assets();
    app.init_asset::<Pitch>().add_plugins(TowerPlugin);
    app.update(); // Startup: each type registers its blueprint.
    app
}

fn tower_blueprint<'a>(registry: &'a TowerRegistry, name: &str) -> &'a TowerBlueprint {
    registry
        .blueprints
        .iter()
        .find(|b| b.name == name)
        .unwrap_or_else(|| panic!("no blueprint named {name}"))
}

/// The cost on the blueprint `name`, which the palette shows and placement
/// charges.
pub fn blueprint_cost(app: &App, name: &str) -> u32 {
    tower_blueprint(app.world().resource::<TowerRegistry>(), name).cost
}

/// Spawns one tower from the blueprint `name`, as a placement preview, and
/// runs its commands. Needs [`tower_app`].
pub fn spawn_tower(app: &mut App, name: &'static str) -> Entity {
    app.world_mut()
        .run_system_once_with(spawn_tower_system, name)
        .expect("spawn system runs")
}

fn spawn_tower_system(
    In(name): In<&'static str>,
    mut commands: Commands,
    registry: Res<TowerRegistry>,
) -> Entity {
    spawn_preview(&mut commands, tower_blueprint(&registry, name))
}

/// Selects the tower type `name` with its key, as the player does, and
/// returns the preview that the selection spawns. Needs [`tower_app`].
pub fn select_tower(app: &mut App, name: &str) -> Entity {
    let key = tower_blueprint(app.world().resource::<TowerRegistry>(), name).key;
    let mut keyboard = ButtonInput::<KeyCode>::default();
    keyboard.press(key);
    app.insert_resource(keyboard);
    app.world_mut()
        .run_system_once(handle_tower_selection)
        .expect("selection system runs");
    app.world()
        .resource::<SelectedTower>()
        .entity
        .expect("the selection spawns a preview")
}

/// The `T` of `entity`. Panics if it has none.
pub fn component<T: Component>(app: &App, entity: Entity) -> &T {
    app.world()
        .get::<T>(entity)
        .unwrap_or_else(|| panic!("no {}", std::any::type_name::<T>()))
}

/// Asserts the values of a tower's `Turret`.
pub fn assert_turret(
    app: &App,
    tower: Entity,
    damage: f32,
    range: f32,
    cooldown: f32,
    aim_tolerance: f32,
) {
    let turret = component::<Turret>(app, tower);
    assert_eq!(turret.damage.0, damage, "Turret.damage");
    assert_eq!(turret.range.0, range, "Turret.range");
    assert_eq!(
        turret.cooldown.0.duration(),
        Duration::from_secs_f32(cooldown),
        "Turret.cooldown"
    );
    assert_eq!(turret.aim_tolerance, aim_tolerance, "Turret.aim_tolerance");
}

/// Asserts a tower's `BaseCost`, and its full `TowerHealth`, which comes
/// from the cost and the `hp_per_cost` of its type.
pub fn assert_cost(app: &App, tower: Entity, cost: u32) {
    assert_eq!(component::<BaseCost>(app, tower).0, cost, "BaseCost");
    let health = component::<TowerHealth>(app, tower);
    let rules = app.world().resource::<TowerTypeRules>();
    let max = cost as f32
        * rules
            .of_tower(app.world().get::<TowerName>(tower))
            .hp_per_cost;
    assert_eq!((health.current, health.max), (max, max), "TowerHealth");
}

/// Deterministic 40x32 grid config (equivalent to an 800x640 window).
pub fn test_grid_config() -> GridConfig {
    GridConfig {
        width: 40,
        height: 32,
        pixel_scale: 1,
    }
}

/// Initialize pile-related resources as `init_pile` does with a starting
/// scrap: the wallet and the growth total both hold `scrap`, and the pile's
/// cells come from the growth total.
pub fn insert_pile(app: &mut App, scrap: u32) {
    let config = test_grid_config();
    let center = config.center();
    let radius = pile_radius(scrap);
    let cells = compute_pile_cells(center, radius as f32, config.width, config.height);

    app.insert_resource(PileScrap { amount: scrap });
    app.insert_resource(PileGrowth { total: scrap });
    app.insert_resource(PileState {
        cells,
        center,
        radius,
    });
    app.insert_resource(EdgeCells(Vec::new()));
    app.insert_resource(config);
}

/// Initialize pile resources with empty pile state (for manual control).
/// The wallet and the growth total both hold `scrap`.
pub fn insert_empty_pile(app: &mut App, scrap: u32, config: GridConfig) {
    let center = config.center();
    app.insert_resource(PileScrap { amount: scrap });
    app.insert_resource(PileGrowth { total: scrap });
    app.insert_resource(PileState {
        cells: HashSet::new(),
        center,
        radius: 0,
    });
    app.insert_resource(EdgeCells(Vec::new()));
    app.insert_resource(config);
}

/// Default WaveManager for tests: wave 0, no queue, 1s timer.
pub fn test_wave_manager() -> WaveManager {
    WaveManager {
        current_wave: 0,
        waves: Vec::new(),
        spawn_timer: Timer::from_seconds(1.0, TimerMode::Repeating),
        spawn_queue: Vec::new(),
    }
}

/// `RunStats` with `start_time = 0` and all counters zeroed.
pub fn make_test_stats() -> RunStats {
    RunStats::new(0.0)
}

/// Counts the gameplay records into an empty `TowerRecords` in
/// `PostUpdate`, as `StatsPlugin` does, for an app without it. The app is
/// Classic unless it has a `GameMode`.
pub fn add_tower_records(app: &mut App) {
    app.init_resource::<TowerRecords>()
        .init_resource::<ShownWave>()
        .init_resource::<GameMode>()
        .add_systems(PostUpdate, count_tower_records);
}

/// The record of `tower`. Panics if it has none.
pub fn tower_record<'a>(app: &'a App, tower: &TowerId) -> &'a TowerRecord {
    app.world()
        .resource::<TowerRecords>()
        .get(tower)
        .unwrap_or_else(|| panic!("no record of {tower}"))
}

/// The time each update of a [`wave_run_app`] advances.
pub const WAVE_RUN_FRAME: Duration = Duration::from_millis(250);

/// A run in `mode`, at the Building phase before its first wave, with the
/// stats, the diagnostics, the end of a Classic wave (`on_wave_complete`)
/// and its real lineup of waves, and a pile of `scrap`. Each update
/// advances [`WAVE_RUN_FRAME`].
pub fn wave_run_app(mode: GameMode, scrap: u32) -> App {
    let mut app = test_app();
    app.init_state::<GameState>()
        .add_sub_state::<PlayPhase>()
        .insert_resource(mode)
        .insert_resource(WaveManager {
            waves: generate_waves(),
            ..test_wave_manager()
        })
        .insert_resource(TimeUpdateStrategy::ManualDuration(WAVE_RUN_FRAME))
        .add_plugins((StatsPlugin, GameDiagnosticsPlugin))
        .add_observer(on_wave_complete);
    insert_pile(&mut app, scrap);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    app
}

/// Starts the next wave of a [`wave_run_app`]: `PlayPhase::Defending`.
pub fn start_wave(app: &mut App) {
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();
}

/// Ends the wave of a [`wave_run_app`] as `check_wave_complete` does: it
/// triggers `WaveComplete`, and the next update leaves Defending.
pub fn complete_wave(app: &mut App) {
    app.world_mut().trigger(WaveComplete);
    app.update();
}

/// The wave records of the run, oldest first.
pub fn wave_records(app: &App) -> &[WaveRecord] {
    &app.world().resource::<WaveRecords>().waves
}

/// Minimal headless App for UI system testing.
///
/// Sets up states ([`GameState`], [`PlayPhase`]) and [`GameMode`] resource,
/// then transitions to `Playing` / `Building` so UI systems can run.
pub fn ui_app() -> App {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.init_resource::<GameMode>();

    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Building);
    app.update();

    app
}

// ---------------------------------------------------------------------------
// Entity builders
// ---------------------------------------------------------------------------

/// Spawn an all-passable [`OrdinalGrid`] and return its [`Entity`].
///
/// Every cell is set to `Nav::Passable(1)` before `.build()` is called.
/// `width` and `height` must be multiples of [`CHUNK_SIZE`].
pub fn spawn_test_grid(app: &mut App, width: u32, height: u32) -> Entity {
    debug_assert_eq!(
        width % CHUNK_SIZE,
        0,
        "width must be a multiple of CHUNK_SIZE"
    );
    debug_assert_eq!(
        height % CHUNK_SIZE,
        0,
        "height must be a multiple of CHUNK_SIZE"
    );

    let settings = GridSettingsBuilder::new_2d(width, height)
        .chunk_size(CHUNK_SIZE)
        .build();
    let mut grid = OrdinalGrid::new(&settings);
    for x in 0..width {
        for y in 0..height {
            grid.set_nav(UVec3::new(x, y, 0), Nav::Passable(1));
        }
    }
    grid.build();
    app.world_mut().spawn(grid).id()
}

/// Builder for tower entities in tests.
///
/// Spawns with `Tower`, `TowerState::Active`, `TowerId`, and `Transform`.
/// Optional components — `SlowOnHit` (aura) and `Turret` (firing) — are
/// added via method chaining.
///
/// # Defaults
/// - `pos`: `Vec3::ZERO`
/// - `damage`: `0.0`
/// - `range`: `100.0`
/// - `id`: "TestTower #1 (0, 0)"
///
/// # Examples
/// ```ignore
/// TowerBuilder::aura().spawn(&mut app);
/// TowerBuilder::new().damage(10.0).turret(1.0).spawn(&mut app);
/// ```
pub struct TowerBuilder {
    pos: Vec3,
    damage: f32,
    range: f32,
    slow: Option<(f32, f32)>,
    turret_cooldown: Option<f32>,
    aim_tolerance: Option<f32>,
    projectile_visuals: Option<ProjectileVisuals>,
    targeting: Option<TargetingMode>,
    id: TowerId,
}

impl Default for TowerBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl TowerBuilder {
    /// Base tower at origin with damage=0, range=100.
    pub fn new() -> Self {
        Self {
            pos: Vec3::ZERO,
            damage: 0.0,
            range: 100.0,
            slow: None,
            turret_cooldown: None,
            aim_tolerance: None,
            projectile_visuals: None,
            targeting: None,
            id: TowerId {
                kind: "TestTower",
                serial: 1,
                cell: IVec2::ZERO,
            },
        }
    }

    /// Preset: aura tower with `SlowOnHit { factor: 0.5, duration: 2.0 }`.
    pub fn aura() -> Self {
        Self::new().slow(0.5, 2.0)
    }

    /// Preset: turret tower with damage=10, cooldown=1s, and default visuals.
    pub fn turret() -> Self {
        Self::new().damage(10.0).with_turret(1.0)
    }

    /// Set world position.
    pub fn at(mut self, pos: Vec3) -> Self {
        self.pos = pos;
        self
    }

    /// Set tower damage.
    pub fn damage(mut self, d: f32) -> Self {
        self.damage = d;
        self
    }

    /// Set tower range.
    pub fn range(mut self, r: f32) -> Self {
        self.range = r;
        self
    }

    /// Add `SlowOnHit` component.
    pub fn slow(mut self, factor: f32, duration: f32) -> Self {
        self.slow = Some((factor, duration));
        self
    }

    /// Add a `Turret` aggregate (with default 0.1 aim tolerance), default
    /// `ProjectileVisuals`, and `TargetingMode::Closest`.
    pub fn with_turret(mut self, cooldown: f32) -> Self {
        self.turret_cooldown = Some(cooldown);
        self.aim_tolerance = Some(0.1);
        self.projectile_visuals = Some(ProjectileVisuals {
            speed: 200.0,
            color: Color::WHITE,
            size: Vec2::splat(4.0),
            trail_color: Color::WHITE,
            trail_interval: 0.05,
            particle_size: 2.0,
            particle_lifetime: 0.3,
        });
        self.targeting = Some(TargetingMode::Closest);
        self
    }

    /// Override targeting mode (call after `.with_turret()`).
    pub fn targeting(mut self, mode: TargetingMode) -> Self {
        self.targeting = Some(mode);
        self
    }

    /// Override the `TowerId`.
    pub fn id(mut self, id: TowerId) -> Self {
        self.id = id;
        self
    }

    /// Spawn the tower entity and return its [`Entity`].
    pub fn spawn(self, app: &mut App) -> Entity {
        let mut entity = app.world_mut().spawn((
            Tower,
            TowerState::Active,
            self.id,
            Transform::from_translation(self.pos),
        ));
        if let Some((factor, duration)) = self.slow {
            entity.insert(SlowOnHit {
                range: Range(self.range),
                factor,
                duration,
            });
        }
        if let Some(cooldown) = self.turret_cooldown {
            let tolerance = self.aim_tolerance.unwrap_or(0.1);
            entity.insert(Turret::new(
                Damage(self.damage),
                Range(self.range),
                cooldown,
                tolerance,
            ));
        }
        if let Some(visuals) = self.projectile_visuals {
            entity.insert(visuals);
        }
        if let Some(mode) = self.targeting {
            entity.insert(mode);
        }
        entity.id()
    }
}

/// Builder for enemy entities in tests.
///
/// Spawns with `Enemy` and `EnemyState::Approaching` (the default state),
/// or as a hunting Raider without `EnemyState` (`.raider()`).
/// All other components are optional and added via method chaining.
///
/// # Minimal spawn
/// `EnemyBuilder::new().spawn(&mut app)` produces only `(Enemy, EnemyState::Approaching)`.
/// For pathfinding tests, also call `.agent_pos()`, `.on_grid()`, and `.pathfind_to()`.
/// For targeting/damage tests, also call `.health()` and `.at()`.
///
/// # Examples
/// ```ignore
/// // Targeting test enemy with health and position
/// EnemyBuilder::new()
///     .health(100.0, 100.0)
///     .at(Vec3::new(30.0, 0.0, 0.0))
///     .spawn(&mut app);
/// ```
pub struct EnemyBuilder {
    pos: Option<Vec3>,
    health: Option<(f32, f32)>,
    agent_pos: Option<UVec3>,
    agent_of_grid: Option<Entity>,
    pathfind_goal: Option<UVec3>,
    next_pos: Option<UVec3>,
    path: Option<(Vec<UVec3>, u32)>,
    name: Option<&'static str>,
    armor: Option<f32>,
    sprite: bool,
    raider: bool,
}

impl Default for EnemyBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl EnemyBuilder {
    /// Minimal enemy: `Enemy` + `EnemyState::Approaching`.
    pub fn new() -> Self {
        Self {
            pos: None,
            health: None,
            agent_pos: None,
            agent_of_grid: None,
            pathfind_goal: None,
            next_pos: None,
            path: None,
            name: None,
            armor: None,
            sprite: false,
            raider: false,
        }
    }

    /// Set world position via `Transform`.
    pub fn at(mut self, pos: Vec3) -> Self {
        self.pos = Some(pos);
        self
    }

    /// Add `Health` component.
    pub fn health(mut self, current: f32, max: f32) -> Self {
        self.health = Some((current, max));
        self
    }

    /// Set `AgentPos` (grid coordinates).
    pub fn agent_pos(mut self, pos: UVec3) -> Self {
        self.agent_pos = Some(pos);
        self
    }

    /// Set `AgentOfGrid` (the grid entity this enemy navigates).
    pub fn on_grid(mut self, grid_entity: Entity) -> Self {
        self.agent_of_grid = Some(grid_entity);
        self
    }

    /// Add `Pathfind` request toward `goal` with `PathfindMode::AStar`.
    pub fn pathfind_to(mut self, goal: UVec3) -> Self {
        self.pathfind_goal = Some(goal);
        self
    }

    /// Set stale `NextPos` (for path-invalidation tests).
    pub fn next_pos(mut self, pos: UVec3) -> Self {
        self.next_pos = Some(pos);
        self
    }

    /// Set stale `Path` (for path-invalidation tests).
    pub fn path(mut self, waypoints: Vec<UVec3>, cost: u32) -> Self {
        self.path = Some((waypoints, cost));
        self
    }

    /// Add `EnemyName` (the blueprint name that damage records copy).
    pub fn named(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    /// Add `Armor` with the given flat reduction.
    pub fn armor(mut self, reduction: f32) -> Self {
        self.armor = Some(reduction);
        self
    }

    /// Add a white `Sprite` (projectile hits and Chain Lightning flash it).
    pub fn with_sprite(mut self) -> Self {
        self.sprite = true;
        self
    }

    /// Make it a Raider that hunts towers, as a Raider spawns: `Raider`, no
    /// target yet, the `AttacksTowers` of `enemy/raider/stats.ron`, the name
    /// "Raider", and no `EnemyState`.
    pub fn raider(mut self) -> Self {
        self.raider = true;
        self.name = Some("Raider");
        self
    }

    /// Spawn the enemy entity and return its [`Entity`].
    pub fn spawn(self, app: &mut App) -> Entity {
        let mut entity = app.world_mut().spawn(Enemy);
        if self.raider {
            let stats: RaiderStats =
                parse(include_bytes!("enemy/raider/stats.ron")).expect("the Raider file is valid");
            entity.insert((
                Raider,
                RaiderTarget::default(),
                AttacksTowers {
                    cooldown: Timer::from_seconds(stats.attack.cooldown, TimerMode::Once),
                    damage: stats.attack.damage,
                    range: stats.attack.range,
                },
            ));
        } else {
            entity.insert(EnemyState::Approaching);
        }
        if let Some(pos) = self.pos {
            entity.insert(Transform::from_translation(pos));
        }
        if let Some((current, max)) = self.health {
            entity.insert(Health { current, max });
        }
        if let Some(pos) = self.agent_pos {
            entity.insert(AgentPos(pos));
        }
        if let Some(grid_entity) = self.agent_of_grid {
            entity.insert(AgentOfGrid(grid_entity));
        }
        if let Some(goal) = self.pathfind_goal {
            entity.insert(Pathfind::new(goal).mode(PathfindMode::AStar));
        }
        if let Some(pos) = self.next_pos {
            entity.insert(NextPos(pos));
        }
        if let Some((waypoints, cost)) = self.path {
            entity.insert(Path::new(waypoints, cost));
        }
        if let Some(name) = self.name {
            entity.insert(EnemyName(name));
        }
        if let Some(reduction) = self.armor {
            entity.insert(Armor { reduction });
        }
        if self.sprite {
            entity.insert(Sprite::from_color(Color::WHITE, Vec2::splat(10.0)));
        }
        entity.id()
    }
}

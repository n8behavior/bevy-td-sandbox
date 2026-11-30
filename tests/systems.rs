use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::time::Duration;

use bevy::asset::LoadState;
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
use bevy::ecs::system::RunSystemOnce;
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::mouse::MouseWheel;
use bevy::prelude::*;
use bevy::reflect::enums::DynamicEnum;
use bevy::reflect::serde::{
    ReflectSerializerProcessor, TypedReflectDeserializer, TypedReflectSerializer,
};
use bevy::reflect::{PartialReflect, ReflectMut, TypeInfo, TypeRegistry, Typed};
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{ComputedNode, UiGlobalTransform};
use bevy::window::{ExitCondition, PrimaryWindow, WindowResolution};
use bevy_northstar::prelude::*;
use bevy_td_sandbox::audio::{GameAudioPlugin, GameSound, PlaySound};
use bevy_td_sandbox::camera::CameraPlugin;
use bevy_td_sandbox::camera::components::{CameraController, ScreenShake};
use bevy_td_sandbox::camera::systems::{apply_screen_shake, camera_reset};
use bevy_td_sandbox::common::constants::{
    ENDLESS_STARTING_SCRAP, GridConfig, PAPER_COLOR, PILE_COLLECTOR_RANGE, PILE_COLOR,
    PILE_MAX_RADIUS, PILE_PREVIEW_COLOR, PUDDLE_SLOW_FACTOR, RADIOACTIVE_DPS, RUBBLE_TOWER_COLOR,
    STARTING_SCRAP, TILE_SIZE,
};
use bevy_td_sandbox::common::shapes::Shape;
use bevy_td_sandbox::diagnostics::{EnemyCounts, WaveDiagnostics};
use bevy_td_sandbox::economy::components::ScrapDrop;
use bevy_td_sandbox::economy::systems::{on_enemy_died_spawn_drop, scrap_drop_lifetime};
use bevy_td_sandbox::endless::resources::EndlessSpawner;
use bevy_td_sandbox::endless::systems::endless_check_game_over;
use bevy_td_sandbox::endless::systems::endless_spawn_enemies;
use bevy_td_sandbox::enemy::EnemyPlugin;
use bevy_td_sandbox::enemy::components::*;
use bevy_td_sandbox::enemy::events::EnemySpawned;
use bevy_td_sandbox::enemy::raider::components::RaiderTarget;
use bevy_td_sandbox::enemy::raider::systems::{hunt_towers, retarget_on_grid_change, side_cells};
use bevy_td_sandbox::enemy::systems::{
    attacks_towers_system, check_enemy_death, enemy_escaped, enemy_reached_pile,
};
use bevy_td_sandbox::grid::components::GridCell;
use bevy_td_sandbox::grid::systems::{grid_to_world_cfg, setup_camera};
use bevy_td_sandbox::particles::ParticlesPlugin;
use bevy_td_sandbox::pathfinding::GridChanged;
use bevy_td_sandbox::pathfinding::systems::recalculate_enemy_paths;
use bevy_td_sandbox::pile::PilePlugin;
use bevy_td_sandbox::pile::components::PileCell;
use bevy_td_sandbox::pile::events::PileGrew;
use bevy_td_sandbox::pile::resources::{EdgeCells, PileGrowth, PileScrap, PileState};
use bevy_td_sandbox::pile::systems::{pile_can_grow, update_pile_state, update_pile_visuals};
use bevy_td_sandbox::projectile::ProjectilePlugin;
use bevy_td_sandbox::projectile::components::{AoEPayload, Projectile, TrailParticle};
use bevy_td_sandbox::projectile::events::ProjectileHit;
use bevy_td_sandbox::projectile::systems::{
    on_projectile_hit_burst, on_projectile_hit_damage, on_projectile_hit_particles,
    on_projectile_hit_splash, projectile_hit_detection, projectile_movement,
};
use bevy_td_sandbox::records::{
    Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, ScrapStolen, TowerDamaged,
    TowerPlaced, TowerSold,
};
use bevy_td_sandbox::save::Autosave;
use bevy_td_sandbox::save::restore::PendingLoad;
use bevy_td_sandbox::save::run::{
    SaveNames, SavedCell, SavedEnemyTypeRecord, SavedGrid, SavedPile, SavedRun, SavedStats,
    SavedTerrain, SavedTerrainDamage, SavedTower, SavedTowerId, SavedTowerRecord, SavedWaveRecord,
};
use bevy_td_sandbox::shader::{CircleMaterial, CircleMesh};
use bevy_td_sandbox::states::{GameMode, GameState, PlayPhase};
use bevy_td_sandbox::stats::enemies::{EnemyTypeRecord, EnemyTypeRecords};
use bevy_td_sandbox::stats::report::{ENEMY_COLUMNS, TOWER_COLUMNS, tower_rows};
use bevy_td_sandbox::stats::resources::RunStats;
use bevy_td_sandbox::stats::summary::{WaveSummaryPanel, spawn_wave_summary, summary_lines};
use bevy_td_sandbox::stats::systems::on_enemy_escaped_stats;
use bevy_td_sandbox::stats::towers::{Matchup, TowerRecord, TowerRecords, TowerStatus};
use bevy_td_sandbox::stats::waves::{ScrapFlow, TowerCounts, WaveRecord, WaveRecords};
use bevy_td_sandbox::terrain::components::{Terrain, TerrainMap};
use bevy_td_sandbox::terrain::systems::{apply_puddle_slow, apply_radioactive_damage};
use bevy_td_sandbox::test_helpers::*;
use bevy_td_sandbox::tower::TowerPlugin;
use bevy_td_sandbox::tower::chain_lightning::components::{
    ChainCooldown, ChainLightning, LightningArc,
};
use bevy_td_sandbox::tower::chain_lightning::systems::chain_lightning_fire;
use bevy_td_sandbox::tower::components::*;
use bevy_td_sandbox::tower::events::TowerWantsToFire;
use bevy_td_sandbox::tower::explosive::ExplosivePlugin;
use bevy_td_sandbox::tower::mortar::components::{ReloadKind, ReloadSecs};
use bevy_td_sandbox::tower::mortar::{MortarPlugin, MortarStats};
use bevy_td_sandbox::tower::placement::{
    SELL_TEXT_COLOR, SelectedTower, SellText, TowerSales, animate_sell_text,
    confirm_tower_placement, handle_tower_selection, reset_tower_serials, sell_tower,
    sell_towers_under_pile, spawn_float_text, spawn_preview, update_placing_tower,
};
use bevy_td_sandbox::tower::scrap_gun::ScrapGunStats;
use bevy_td_sandbox::tower::scrap_magnet::ScrapMagnetStats;
use bevy_td_sandbox::tower::systems::{
    default_fire_observer, on_tower_becomes_rubble, scrap_magnet_collect, slow_aura,
    turret_state_machine,
};
use bevy_td_sandbox::tower::tuning::{TowerRules, TowerStatsSystems, TowerTypeRules};
use bevy_td_sandbox::tower::upgrade::{
    InspectedTower, PanelSections, Pickup, Primary, REPAIR_TEXT_COLOR, UpgradeApplied, UpgradeKind,
    UpgradePanel, UpgradeTrack, apply_repair, apply_track_upgrade, register_default_panel_sections,
    setup_upgrade_panel, update_upgrade_panel,
};
use bevy_td_sandbox::tuning::{Tuned, TuningData, TuningFile, parse};
use bevy_td_sandbox::ui::game_over::{
    LoadOption, ReportBody, ReportHint, ReportScreen, ReportTable, ReportView, tower_pages,
};
use bevy_td_sandbox::ui::hud::*;
use bevy_td_sandbox::ui::tower_menu::{
    PaletteCost, TowerPalette, TowerPaletteIndex, UNAFFORDABLE_COLOR, WavePreviewPanel,
    highlight_selected_tower, refresh_tower_palette, setup_tower_palette, tint_palette_costs,
    update_wave_preview,
};
use bevy_td_sandbox::wave::resources::{WaveConfig, WaveManager};
use bevy_td_sandbox::wave::systems::{
    check_wave_complete, generate_waves, on_wave_complete, spawn_enemies,
};
use serde::de::DeserializeSeed;

// ---------------------------------------------------------------------------
// update_pile_state
// ---------------------------------------------------------------------------

/// The growth total at which the pile reaches radius 1 (5 cells).
const RADIUS_1: u32 = 943;

fn pile_cells(app: &App) -> HashSet<UVec3> {
    app.world().resource::<PileState>().cells.clone()
}

fn growth_total(app: &App) -> u32 {
    app.world().resource::<PileGrowth>().total
}

fn wallet(app: &App) -> u32 {
    app.world().resource::<PileScrap>().amount
}

#[test]
fn update_pile_state_grows_with_the_growth_total() {
    let mut app = test_app();
    insert_empty_pile(&mut app, 0, test_grid_config());
    app.add_systems(Update, update_pile_state);

    // First update — growth is 0, should compute with radius 0 (center cell only).
    app.update();
    assert_eq!(pile_cells(&app).len(), 1);

    app.world_mut().resource_mut::<PileGrowth>().total = 3_770;
    app.update();
    let pile_state = app.world().resource::<PileState>();
    assert_eq!(pile_state.radius, 2);
    assert_eq!(pile_state.cells.len(), 13);
}

#[test]
fn update_pile_state_zero_scrap_minimal_cells() {
    let mut app = test_app();
    insert_empty_pile(&mut app, 0, test_grid_config());
    app.add_systems(Update, update_pile_state);

    app.update();
    let pile_state = app.world().resource::<PileState>();
    // Radius 0 still includes the center cell
    assert_eq!(pile_state.cells.len(), 1);
}

#[test]
fn update_pile_state_stops_at_the_cap() {
    let mut app = test_app();
    insert_pile(&mut app, 0);
    app.add_systems(Update, update_pile_state);

    app.world_mut().resource_mut::<PileGrowth>().total = u32::MAX;
    app.update();

    let pile_state = app.world().resource::<PileState>();
    assert_eq!(pile_state.radius, PILE_MAX_RADIUS);
    assert_eq!(pile_state.cells.len(), 29);
}

#[test]
fn update_pile_state_keeps_cells_below_the_next_step() {
    let mut app = test_app();
    insert_pile(&mut app, RADIUS_1);
    app.add_systems(Update, update_pile_state);
    app.update();
    let cells_before = pile_cells(&app);
    assert_eq!(cells_before.len(), 5, "precondition: radius 1");

    // One short of radius 2.
    app.world_mut().resource_mut::<PileGrowth>().total = 3_769;
    app.update();

    assert_eq!(pile_cells(&app), cells_before);
}

#[test]
fn update_pile_state_cache_bypassed_when_empty() {
    let mut app = test_app();
    // Manually set up: non-zero growth, matching radius, but empty cells.
    insert_empty_pile(&mut app, RADIUS_1, test_grid_config());
    app.world_mut().resource_mut::<PileState>().radius = 1;
    app.add_systems(Update, update_pile_state);

    app.update();

    assert_eq!(
        pile_cells(&app).len(),
        5,
        "cache should be bypassed when cells are empty, even if the radius matches"
    );
}

/// Every cell that `PileGrew` reported.
#[derive(Resource, Default)]
struct TakenCells(HashSet<UVec3>);

#[test]
fn update_pile_state_triggers_pile_grew_with_the_cells_it_took() {
    let mut app = test_app();
    insert_pile(&mut app, 0);
    app.init_resource::<TakenCells>();
    app.add_observer(|grew: On<PileGrew>, mut taken: ResMut<TakenCells>| {
        taken.0.extend(grew.cells.iter().copied());
    });
    app.add_systems(Update, update_pile_state);

    app.update();
    assert!(
        app.world().resource::<TakenCells>().0.is_empty(),
        "no growth, no PileGrew"
    );

    app.world_mut().resource_mut::<PileGrowth>().total = RADIUS_1;
    app.update();

    let center = test_grid_config().center();
    let ring: HashSet<UVec3> = [
        UVec3::new(center.x + 1, center.y, 0),
        UVec3::new(center.x - 1, center.y, 0),
        UVec3::new(center.x, center.y + 1, 0),
        UVec3::new(center.x, center.y - 1, 0),
    ]
    .into();
    assert_eq!(app.world().resource::<TakenCells>().0, ring);
}

// ---------------------------------------------------------------------------
// update_pile_visuals
// ---------------------------------------------------------------------------

#[test]
fn update_pile_visuals_adds_pile_cell_and_color() {
    let mut app = test_app();
    app.init_resource::<GameMode>();
    insert_pile(&mut app, 50_000);

    let config = test_grid_config();
    let center = config.center();

    // Spawn a grid cell at the pile center — should be inside the pile.
    let cell = app
        .world_mut()
        .spawn((
            GridCell {
                coord: IVec2::new(center.x as i32, center.y as i32),
            },
            Sprite::from_color(PAPER_COLOR, Vec2::splat(19.0)),
        ))
        .id();

    app.add_systems(Update, update_pile_visuals);
    app.update();

    assert!(
        app.world().get::<PileCell>(cell).is_some(),
        "cell inside pile should have PileCell marker"
    );
    let sprite = app.world().get::<Sprite>(cell).unwrap();
    assert_eq!(
        sprite.color, PILE_COLOR,
        "cell inside pile should be PILE_COLOR"
    );
}

#[test]
fn update_pile_visuals_removes_pile_cell_and_restores_color() {
    let mut app = test_app();
    app.init_resource::<GameMode>();
    insert_empty_pile(&mut app, 0, test_grid_config());

    let config = test_grid_config();
    let center = config.center();

    // Spawn a cell that already has PileCell and PILE_COLOR but is NOT in the pile.
    let cell = app
        .world_mut()
        .spawn((
            GridCell {
                coord: IVec2::new(center.x as i32, center.y as i32),
            },
            Sprite::from_color(PILE_COLOR, Vec2::splat(19.0)),
            PileCell,
        ))
        .id();

    app.add_systems(Update, update_pile_visuals);
    // First update processes the "changed" resource from insert_empty_pile which
    // computes the empty pile state. We need a second update after update_pile_state
    // ran, but since we only added update_pile_visuals, the PileState is already
    // marked as changed from insertion.
    app.update();

    assert!(
        app.world().get::<PileCell>(cell).is_none(),
        "cell outside pile should not have PileCell marker"
    );
    let sprite = app.world().get::<Sprite>(cell).unwrap();
    assert_eq!(
        sprite.color, PAPER_COLOR,
        "cell outside pile should be restored to PAPER_COLOR"
    );
}

#[test]
fn update_pile_visuals_skips_tower_entities() {
    let mut app = test_app();
    app.init_resource::<GameMode>();
    insert_pile(&mut app, 50_000);

    let config = test_grid_config();
    let center = config.center();

    // Spawn a grid cell with Tower — should be excluded by Without<Tower> filter.
    let cell = app
        .world_mut()
        .spawn((
            GridCell {
                coord: IVec2::new(center.x as i32, center.y as i32),
            },
            Sprite::from_color(PAPER_COLOR, Vec2::splat(19.0)),
            Tower,
        ))
        .id();

    app.add_systems(Update, update_pile_visuals);
    app.update();

    assert!(
        app.world().get::<PileCell>(cell).is_none(),
        "tower cell should not get PileCell even if inside pile"
    );
    let sprite = app.world().get::<Sprite>(cell).unwrap();
    assert_eq!(
        sprite.color, PAPER_COLOR,
        "tower cell color should be unchanged"
    );
}

#[test]
fn update_pile_visuals_skips_terrain_entities() {
    let mut app = test_app();
    app.init_resource::<GameMode>();
    insert_pile(&mut app, 50_000);

    let config = test_grid_config();
    let center = config.center();

    // Spawn a grid cell with Terrain — should be excluded by Without<Terrain> filter.
    let cell = app
        .world_mut()
        .spawn((
            GridCell {
                coord: IVec2::new(center.x as i32, center.y as i32),
            },
            Sprite::from_color(PAPER_COLOR, Vec2::splat(19.0)),
            Terrain::Rubble,
        ))
        .id();

    app.add_systems(Update, update_pile_visuals);
    app.update();

    assert!(
        app.world().get::<PileCell>(cell).is_none(),
        "terrain cell should not get PileCell even if inside pile"
    );
    let sprite = app.world().get::<Sprite>(cell).unwrap();
    assert_eq!(
        sprite.color, PAPER_COLOR,
        "terrain cell color should be unchanged"
    );
}

/// Spawns a paper grid cell at `offset` from the pile center.
fn spawn_cell_near_pile(app: &mut App, offset: IVec2) -> Entity {
    let center = test_grid_config().center().truncate().as_ivec2();
    app.world_mut()
        .spawn((
            GridCell {
                coord: center + offset,
            },
            Sprite::from_color(PAPER_COLOR, Vec2::splat(19.0)),
        ))
        .id()
}

fn cell_color(app: &App, cell: Entity) -> Color {
    app.world().get::<Sprite>(cell).unwrap().color
}

fn set_phase(app: &mut App, phase: PlayPhase) {
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(phase);
    app.update();
}

#[test]
fn classic_tints_the_next_step_only_during_building() {
    let mut app = ui_app();
    insert_pile(&mut app, STARTING_SCRAP);
    let pile = spawn_cell_near_pile(&mut app, IVec2::ZERO);
    let next_step = spawn_cell_near_pile(&mut app, IVec2::X);
    let beyond = spawn_cell_near_pile(&mut app, IVec2::new(2, 0));
    app.add_systems(Update, update_pile_visuals);

    app.update();
    assert_eq!(cell_color(&app, pile), PILE_COLOR);
    assert_eq!(cell_color(&app, next_step), PILE_PREVIEW_COLOR);
    assert_eq!(cell_color(&app, beyond), PAPER_COLOR);

    set_phase(&mut app, PlayPhase::Defending);
    assert_eq!(
        cell_color(&app, next_step),
        PAPER_COLOR,
        "no preview in a wave"
    );

    set_phase(&mut app, PlayPhase::Building);
    assert_eq!(cell_color(&app, next_step), PILE_PREVIEW_COLOR);
}

#[test]
fn endless_tints_the_next_step_while_defending() {
    let mut app = ui_app();
    app.insert_resource(GameMode::Endless);
    set_phase(&mut app, PlayPhase::Defending);
    insert_pile(&mut app, ENDLESS_STARTING_SCRAP);
    let next_step = spawn_cell_near_pile(&mut app, IVec2::NEG_Y);
    app.add_systems(Update, update_pile_visuals);

    app.update();

    assert_eq!(cell_color(&app, next_step), PILE_PREVIEW_COLOR);
}

#[test]
fn no_cells_are_tinted_at_the_cap() {
    let mut app = ui_app();
    insert_pile(&mut app, u32::MAX);
    let edge = spawn_cell_near_pile(&mut app, IVec2::new(3, 0));
    let outside = spawn_cell_near_pile(&mut app, IVec2::new(4, 0));
    app.add_systems(Update, update_pile_visuals);

    app.update();

    assert_eq!(cell_color(&app, edge), PILE_COLOR);
    assert_eq!(cell_color(&app, outside), PAPER_COLOR);
}
// ---------------------------------------------------------------------------
// Pile constants
// ---------------------------------------------------------------------------

/// The Magnet's shipped `stats.ron`.
fn magnet_file() -> ScrapMagnetStats {
    bevy_td_sandbox::tuning::parse(include_bytes!("../src/tower/scrap_magnet/stats.ron")).unwrap()
}

/// The Mortar's shipped `stats.ron`.
fn mortar_file() -> MortarStats {
    bevy_td_sandbox::tuning::parse(include_bytes!("../src/tower/mortar/stats.ron")).unwrap()
}

#[test]
fn pile_collector_range_derives_from_magnet() {
    assert_eq!(
        PILE_COLLECTOR_RANGE,
        magnet_file().range * 1.5,
        "pile collector range should be 1.5x the range in the Magnet's stats.ron"
    );
}

#[test]
fn init_pile_spawns_collector_with_constant_range() {
    use bevy_td_sandbox::pile::init_pile;
    use bevy_td_sandbox::states::GameMode;

    let mut app = test_app();
    app.insert_resource(test_grid_config());
    app.insert_resource(GameMode::Classic);
    app.add_systems(Update, init_pile);
    app.update();

    let mut found = false;
    for collector in app.world_mut().query::<&ScrapCollector>().iter(app.world()) {
        if collector.range == PILE_COLLECTOR_RANGE {
            found = true;
            break;
        }
    }
    assert!(
        found,
        "init_pile should spawn a ScrapCollector with range == PILE_COLLECTOR_RANGE ({PILE_COLLECTOR_RANGE})"
    );
}

#[test]
fn init_pile_seeds_the_wallet_and_the_growth_total() {
    use bevy_td_sandbox::pile::init_pile;

    for (mode, starting_scrap) in [
        (GameMode::Classic, STARTING_SCRAP),
        (GameMode::Endless, ENDLESS_STARTING_SCRAP),
    ] {
        let mut app = test_app();
        app.insert_resource(test_grid_config());
        app.insert_resource(mode);
        app.add_systems(Update, init_pile);
        app.update();

        assert_eq!(wallet(&app), starting_scrap, "{mode:?} wallet");
        assert_eq!(growth_total(&app), starting_scrap, "{mode:?} growth");
        assert_eq!(pile_cells(&app).len(), 1, "{mode:?} starts at radius 0");
    }
}

// ---------------------------------------------------------------------------
// Pile growth: only collected scrap grows the pile, never the wallet
// ---------------------------------------------------------------------------

/// Lets the pile grow at any time (Endless), with `update_pile_state` in
/// `PostUpdate`, after the wallet changes that a test makes in `Update`.
fn grow_pile_at_any_time(app: &mut App) {
    app.insert_resource(GameMode::Endless);
    app.add_systems(PostUpdate, update_pile_state.run_if(pile_can_grow));
}

/// Asserts that the pile still has the growth total `total` and the cells
/// `cells`, whatever the wallet did.
fn assert_pile_unchanged(app: &App, total: u32, cells: &HashSet<UVec3>) {
    assert_eq!(growth_total(app), total, "growth total");
    assert_eq!(&pile_cells(app), cells, "pile cells");
}

/// The pile and the wallet both start at `RADIUS_1`, so any spending that
/// sized the pile would shrink it to its center cell.
#[test]
fn placing_a_tower_leaves_the_pile() {
    let mut app = placement_app();
    insert_pile(&mut app, RADIUS_1);
    grow_pile_at_any_time(&mut app);
    app.update();
    let cells = pile_cells(&app);
    assert_eq!(cells.len(), 5, "precondition: radius 1");

    place_tower(&mut app, 0, IVec2::new(2, 3));

    assert_eq!(wallet(&app), RADIUS_1 - 10, "the tower is paid");
    assert_pile_unchanged(&app, RADIUS_1, &cells);
}

/// Pays the `K` upgrade of an inspected tower, with the pile and the wallet
/// at `RADIUS_1`, and `K`'s tables from `tuning`.
fn assert_upgrade_leaves_the_pile<K: UpgradeKind>(tuning: K::Tuning) {
    let mut app = test_app();
    app.insert_resource(tuning);
    insert_pile(&mut app, RADIUS_1);
    grow_pile_at_any_time(&mut app);
    app.init_resource::<ButtonInput<KeyCode>>();
    app.add_message::<UpgradeApplied<K>>();
    let tower = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Active,
            UpgradeTrack::<K>::default(),
            TowerCost(100),
            BaseCost(100),
            Transform::default(),
        ))
        .id();
    app.insert_resource(InspectedTower(Some(tower)));
    app.add_systems(Update, apply_track_upgrade::<K>);
    app.update();
    let cells = pile_cells(&app);

    press_key(&mut app, K::KEY);

    assert_eq!(
        app.world().get::<UpgradeTrack<K>>(tower).unwrap().tier,
        1,
        "the {} upgrade is applied",
        K::LABEL
    );
    assert_eq!(
        wallet(&app),
        RADIUS_1 - K::cost(app.world().resource::<K::Tuning>(), None, 0, 100),
        "the upgrade is paid"
    );
    assert_pile_unchanged(&app, RADIUS_1, &cells);
}

#[test]
fn primary_upgrade_leaves_the_pile() {
    assert_upgrade_leaves_the_pile::<Primary>(tower_type_rules());
}

#[test]
fn pickup_upgrade_leaves_the_pile() {
    assert_upgrade_leaves_the_pile::<Pickup>(tower_type_rules());
}

#[test]
fn mortar_reload_upgrade_leaves_the_pile() {
    assert_upgrade_leaves_the_pile::<ReloadKind>(Tuned(mortar_file()));
}

#[test]
fn repair_leaves_the_pile() {
    let mut app = test_app();
    insert_tower_rules(&mut app);
    insert_pile(&mut app, RADIUS_1);
    grow_pile_at_any_time(&mut app);
    app.init_resource::<ButtonInput<KeyCode>>();
    let tower = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Active,
            TowerHealth {
                current: 10.0,
                max: 300.0,
            },
            BaseCost(100),
            TowerColor(Color::WHITE),
            UpgradeTrack::<Primary>::default(),
            Sprite::default(),
            Transform::default(),
        ))
        .id();
    app.insert_resource(InspectedTower(Some(tower)));
    app.add_systems(Update, apply_repair);
    app.update();
    let cells = pile_cells(&app);

    press_key(&mut app, KeyCode::KeyR);

    assert_eq!(
        app.world().get::<TowerHealth>(tower).unwrap().current,
        300.0
    );
    assert_eq!(wallet(&app), RADIUS_1 - 30, "the repair is paid");
    assert_pile_unchanged(&app, RADIUS_1, &cells);
}

/// The pile never shrinks: a theft after a growth step leaves its cells.
#[test]
fn theft_after_a_growth_step_leaves_the_pile() {
    let mut app = test_app();
    insert_pile(&mut app, STARTING_SCRAP);
    grow_pile_at_any_time(&mut app);
    app.world_mut().resource_mut::<PileScrap>().amount = RADIUS_1;
    app.world_mut().resource_mut::<PileGrowth>().total = RADIUS_1;
    app.update();
    let cells = pile_cells(&app);
    assert_eq!(cells.len(), 5, "precondition: the pile grew to radius 1");

    let thief = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            StealsScrap,
            LootValue(900),
            AgentPos(test_grid_config().center()),
        ))
        .id();
    app.add_systems(Update, enemy_reached_pile);
    app.update();

    assert_eq!(
        app.world().get::<StolenScrap>(thief).map(|s| s.0),
        Some(900)
    );
    assert_eq!(
        wallet(&app),
        RADIUS_1 - 900,
        "the thief takes its loot value"
    );
    assert_pile_unchanged(&app, RADIUS_1, &cells);
}

#[test]
fn collecting_a_drop_adds_its_value_to_the_growth_total() {
    let mut app = test_app();
    insert_pile(&mut app, RADIUS_1 - 1);
    grow_pile_at_any_time(&mut app);
    app.world_mut()
        .spawn((ScrapCollector { range: 100.0 }, Transform::default()));
    app.world_mut().spawn((
        ScrapDrop {
            value: 1,
            lifetime: Timer::from_seconds(10.0, TimerMode::Once),
            dropped_by: None,
        },
        Transform::default(),
    ));
    app.add_systems(Update, scrap_magnet_collect);

    app.update();

    assert_eq!(wallet(&app), RADIUS_1);
    assert_eq!(growth_total(&app), RADIUS_1);
    assert_eq!(pile_cells(&app).len(), 5, "the drop grows the pile");
}

// ---------------------------------------------------------------------------
// Pile growth: when it grows (Classic at Building, Endless at once)
// ---------------------------------------------------------------------------

/// A run in `mode` with the real `PilePlugin`, defending, and
/// `scrap_magnet_collect` collecting drops into the pile.
fn pile_run_app(mode: GameMode) -> App {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.insert_resource(mode);
    app.insert_resource(test_grid_config());
    app.add_plugins(PilePlugin);
    app.add_systems(
        Update,
        scrap_magnet_collect.run_if(in_state(GameState::Playing)),
    );
    set_game_state(&mut app, GameState::Playing);
    set_phase(&mut app, PlayPhase::Defending);
    app
}

/// Drops `value` scrap on the pile center: the pile collects it in the next
/// update.
fn drop_on_pile(app: &mut App, value: u32) {
    let config = test_grid_config();
    let center = grid_to_world_cfg(config.center(), &config);
    app.world_mut().spawn((
        ScrapDrop {
            value,
            lifetime: Timer::from_seconds(10.0, TimerMode::Once),
            dropped_by: None,
        },
        Transform::from_translation(center.extend(0.0)),
    ));
}

#[test]
fn classic_pile_grows_when_the_next_building_phase_starts() {
    let mut app = pile_run_app(GameMode::Classic);
    assert_eq!(pile_cells(&app).len(), 1, "precondition: radius 0");

    drop_on_pile(&mut app, RADIUS_1 - STARTING_SCRAP);
    app.update();
    assert_eq!(growth_total(&app), RADIUS_1, "the drop is collected");
    app.update();
    assert_eq!(
        pile_cells(&app).len(),
        1,
        "the pile waits for the wave to end"
    );

    set_phase(&mut app, PlayPhase::Building);
    assert_eq!(
        pile_cells(&app).len(),
        5,
        "the pile grows as Building starts"
    );
}

#[test]
fn endless_pile_grows_on_the_frame_the_total_passes_a_step() {
    let mut app = pile_run_app(GameMode::Endless);

    drop_on_pile(&mut app, RADIUS_1 - ENDLESS_STARTING_SCRAP - 1);
    app.update();
    assert_eq!(growth_total(&app), RADIUS_1 - 1);
    assert_eq!(pile_cells(&app).len(), 1, "one short of the step");

    drop_on_pile(&mut app, 1);
    app.update();
    assert_eq!(growth_total(&app), RADIUS_1);
    assert_eq!(
        pile_cells(&app).len(),
        5,
        "the pile grows in the update that collects the drop"
    );
}

// ---------------------------------------------------------------------------
// Pile growth: towers in its way are sold
// ---------------------------------------------------------------------------

/// How many times `GridChanged` was triggered.
#[derive(Resource, Default)]
struct GridChanges(u32);

fn count_grid_changes(_changed: On<GridChanged>, mut changes: ResMut<GridChanges>) {
    changes.0 += 1;
}

/// An app on an open 40x32 nav grid where the pile, with the wallet and
/// the growth total at `scrap`, can grow at any time and sells the towers
/// it grows over. Counts `GridChanged` in `GridChanges`.
fn tower_sale_app(scrap: u32) -> App {
    let mut app = test_app();
    insert_tower_rules(&mut app);
    insert_pile(&mut app, scrap);
    grow_pile_at_any_time(&mut app);
    app.init_resource::<InspectedTower>();
    app.init_resource::<GridChanges>();
    app.add_observer(sell_towers_under_pile);
    app.add_observer(count_grid_changes);
    spawn_test_grid(&mut app, 40, 32);
    app
}

fn set_nav(app: &mut App, cell: IVec2, nav: Nav) {
    let mut grids = app.world_mut().query::<&mut OrdinalGrid>();
    let mut grid = grids.single_mut(app.world_mut()).unwrap();
    grid.set_nav(cell.as_uvec2().extend(0), nav);
    grid.build();
}

fn nav_at(app: &mut App, cell: IVec2) -> Option<Nav> {
    let mut grids = app.world_mut().query::<&OrdinalGrid>();
    grids
        .single(app.world())
        .unwrap()
        .nav(cell.as_uvec2().extend(0))
}

/// Spawns a placed, path-blocking tower on `cell` that cost `cost`, and
/// makes its cell impassable. Like a placed tower, it has a `TowerId`.
fn spawn_blocking_tower(app: &mut App, cell: IVec2, state: TowerState, cost: u32) -> Entity {
    let tower = app
        .world_mut()
        .spawn((
            Tower,
            state,
            GridCell { coord: cell },
            TowerId {
                kind: "TestTower",
                serial: 1,
                cell,
            },
            TowerCost(cost),
            BlocksNav,
            Transform::default(),
        ))
        .id();
    set_nav(app, cell, Nav::Impassable);
    tower
}

/// The texts of the floating "+N" refunds, sorted.
fn sell_texts(app: &mut App) -> Vec<String> {
    let mut texts: Vec<String> = app
        .world_mut()
        .query_filtered::<&Text2d, With<SellText>>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect();
    texts.sort();
    texts
}

#[test]
fn pile_sells_the_towers_it_grows_over() {
    let mut app = tower_sale_app(STARTING_SCRAP);
    let center = test_grid_config().center().truncate().as_ivec2();
    let active_cell = center + IVec2::X;
    let rubble_cell = center + IVec2::Y;
    let far_cell = center + IVec2::new(5, 0);
    let active = spawn_blocking_tower(&mut app, active_cell, TowerState::Active, 100);
    let rubble = spawn_blocking_tower(&mut app, rubble_cell, TowerState::Rubble, 200);
    let far = spawn_blocking_tower(&mut app, far_cell, TowerState::Active, 100);
    app.insert_resource(InspectedTower(Some(active)));
    app.update();
    assert_eq!(app.world().resource::<GridChanges>().0, 0, "no growth yet");

    app.world_mut().resource_mut::<PileGrowth>().total = RADIUS_1;
    app.update();

    assert_eq!(
        wallet(&app),
        STARTING_SCRAP + 60 + 120,
        "60% of each tower's cost"
    );
    assert!(
        app.world().get::<Tower>(active).is_none(),
        "active tower sold"
    );
    assert!(
        app.world().get::<Tower>(rubble).is_none(),
        "rubble tower sold"
    );
    assert!(
        app.world().get::<Tower>(far).is_some(),
        "the far tower stays"
    );
    assert_eq!(nav_at(&mut app, active_cell), Some(Nav::Passable(1)));
    assert_eq!(nav_at(&mut app, rubble_cell), Some(Nav::Passable(1)));
    assert_eq!(nav_at(&mut app, far_cell), Some(Nav::Impassable));
    assert_eq!(app.world().resource::<GridChanges>().0, 2, "one per sale");
    assert_eq!(app.world().resource::<InspectedTower>().0, None);
    assert_eq!(sell_texts(&mut app), ["+120", "+60"]);
}

/// A sale by the pile growing over a tower ends the tower's record, as a
/// right-click sale does, and counts its refund in the run's stats.
#[test]
fn pile_growing_over_a_tower_writes_tower_sold() {
    let mut app = tower_sale_app(STARTING_SCRAP);
    app.insert_resource(make_test_stats());
    let center = test_grid_config().center().truncate().as_ivec2();
    let active_cell = center + IVec2::X;
    let rubble_cell = center + IVec2::Y;
    spawn_blocking_tower(&mut app, active_cell, TowerState::Active, 100);
    spawn_blocking_tower(&mut app, rubble_cell, TowerState::Rubble, 200);
    spawn_blocking_tower(&mut app, center + IVec2::new(5, 0), TowerState::Active, 100);
    app.update();
    assert!(
        take_messages::<TowerSold>(&mut app).is_empty(),
        "no growth yet"
    );

    app.world_mut().resource_mut::<PileGrowth>().total = RADIUS_1;
    app.update();

    let mut sold: Vec<(IVec2, u32)> = take_messages::<TowerSold>(&mut app)
        .iter()
        .map(|s| (s.tower.cell, s.refund))
        .collect();
    sold.sort_by_key(|&(cell, _)| (cell.x, cell.y));
    let mut expected = vec![(active_cell, 60), (rubble_cell, 120)];
    expected.sort_by_key(|&(cell, _)| (cell.x, cell.y));
    assert_eq!(
        sold, expected,
        "one record per tower sold, none for the far one"
    );
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.towers_sold, 2);
    assert_eq!(stats.scrap_refunded, 60 + 120);
}

/// Puts a window and a 2D camera over the 40x32 test grid, with the cursor
/// over `cell`, so `sell_tower` can read a click.
fn point_cursor_at(app: &mut App, cell: IVec2) {
    let config = test_grid_config();
    let size = Vec2::new(config.width as f32, config.height as f32) * TILE_SIZE;
    let world = grid_to_world_cfg(cell.as_uvec2().extend(0), &config);
    // The viewport's y axis points down, the world's up.
    let cursor = Vec2::new(world.x + size.x / 2.0, size.y / 2.0 - world.y);

    let mut window = Window {
        resolution: WindowResolution::new(size.x as u32, size.y as u32),
        ..default()
    };
    window.set_cursor_position(Some(cursor));
    app.world_mut().spawn(window);

    // The game's 2D projection at pixel scale 1, as `camera_system` would
    // compute it for this window.
    let mut projection = OrthographicProjection::default_2d();
    projection.update(size.x, size.y);
    app.world_mut().spawn((
        Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: size.as_uvec2(),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        },
        GlobalTransform::IDENTITY,
    ));
}

/// Right-click sales work as before the sale moved into `TowerSales`. The
/// refund also takes the wallet past a step, and the pile stays.
#[test]
fn right_click_sells_a_tower() {
    let mut app = tower_sale_app(RADIUS_1 - 1);
    app.init_resource::<ButtonInput<MouseButton>>();
    let cell = IVec2::new(5, 5);
    let tower = spawn_blocking_tower(&mut app, cell, TowerState::Active, 100);
    app.insert_resource(InspectedTower(Some(tower)));
    point_cursor_at(&mut app, cell);
    app.add_systems(Update, sell_tower);
    app.update();
    let cells = pile_cells(&app);
    assert!(
        app.world().get::<Tower>(tower).is_some(),
        "no click, no sale"
    );

    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app.update();

    assert!(app.world().get::<Tower>(tower).is_none(), "tower sold");
    assert_eq!(wallet(&app), RADIUS_1 - 1 + 60, "60% of the tower's cost");
    assert_eq!(nav_at(&mut app, cell), Some(Nav::Passable(1)));
    assert_eq!(app.world().resource::<GridChanges>().0, 1);
    assert_eq!(app.world().resource::<InspectedTower>().0, None);
    assert_eq!(sell_texts(&mut app), ["+60"]);
    assert_pile_unchanged(&app, RADIUS_1 - 1, &cells);
}

/// The pile grows over a blocking tower next to it. A new enemy's goal is
/// the nearest pile cell, the one the tower stood on: the sale made it
/// passable, so A* can reach it.
#[test]
fn enemy_goal_is_never_an_impassable_pile_cell() {
    let mut app = spawn_enemies_app();
    let config = test_grid_config();
    let center = config.center();
    // The only edge cell is right of the pile.
    app.insert_resource(EdgeCells(vec![UVec3::new(config.width - 1, center.y, 0)]));
    app.init_resource::<InspectedTower>();
    insert_tower_rules(&mut app);
    app.add_observer(sell_towers_under_pile);
    let next_to_pile = center.truncate().as_ivec2() + IVec2::X;
    spawn_blocking_tower(&mut app, next_to_pile, TowerState::Active, 50);

    app.world_mut().resource_mut::<PileGrowth>().total = RADIUS_1;
    app.world_mut()
        .run_system_once(update_pile_state)
        .expect("update_pile_state runs");
    for _ in 0..3 {
        app.update();
    }

    let goal = app
        .world_mut()
        .query_filtered::<&Pathfind, With<Enemy>>()
        .single(app.world())
        .expect("one enemy spawned")
        .goal;
    assert_eq!(goal, next_to_pile.as_uvec2().extend(0));
    let nav = nav_at(&mut app, next_to_pile);
    assert!(
        matches!(nav, Some(Nav::Passable(_))),
        "the goal must be passable, got {nav:?}"
    );
}

/// The game's plugins order the pile's growth against the placement check,
/// so the check never reads a pile that grows later in the same frame.
/// Bevy lists each unordered pair of systems with conflicting access.
#[test]
fn the_pile_grows_before_placement_reads_it() {
    let mut app = test_app_with_assets();
    app.add_plugins((PilePlugin, TowerPlugin));

    let mut schedule = app
        .world_mut()
        .resource_mut::<Schedules>()
        .remove(Update)
        .expect("an Update schedule");
    schedule.initialize(app.world_mut()).expect("Update builds");
    let graph = schedule.graph();
    let pile = graph
        .systems_in_set(update_pile_state.into_system_set().intern())
        .expect("update_pile_state is in Update");
    let placement = graph
        .systems_in_set(update_placing_tower.into_system_set().intern())
        .expect("update_placing_tower is in Update");
    let unordered = graph
        .conflicting_systems()
        .iter()
        .filter(|(a, b, _)| {
            (pile.contains(a) && placement.contains(b))
                || (pile.contains(b) && placement.contains(a))
        })
        .count();
    assert_eq!(
        unordered, 0,
        "update_pile_state and update_placing_tower must be ordered"
    );
}

/// A click on a cell of the next ring, in the update whose pickup grows
/// the pile over that cell. The pile grows first, so the click is refused
/// and the enemies' goal stays passable.
#[test]
fn a_click_as_the_pile_grows_cannot_place_a_tower_on_it() {
    let mut app = pile_run_app(GameMode::Endless);
    app.init_resource::<ButtonInput<MouseButton>>();
    app.init_resource::<SelectedTower>();
    app.init_resource::<TowerSerials>();
    let mut registry = TowerRegistry::default();
    registry.blueprints.push(test_tower_blueprint(
        "ScrapGun",
        KeyCode::Digit1,
        Shape::Square,
    ));
    app.insert_resource(registry);
    app.add_systems(
        Update,
        (update_placing_tower, confirm_tower_placement)
            .chain()
            .run_if(in_state(GameState::Playing)),
    );
    spawn_test_grid(&mut app, 40, 32);
    drop_on_pile(&mut app, RADIUS_1 - ENDLESS_STARTING_SCRAP - 1);
    app.update();
    let cell = test_grid_config().center().truncate().as_ivec2() + IVec2::X;
    let cell_uvec = cell.as_uvec2().extend(0);
    assert!(
        !pile_cells(&app).contains(&cell_uvec),
        "precondition: one short of the step, the cell is free"
    );

    point_cursor_at(&mut app, cell);
    let preview = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Placing,
            PlacementValid(true),
            BlocksNav,
            Transform::default(),
            Visibility::Hidden,
        ))
        .with_child(RangeRing)
        .id();
    *app.world_mut().resource_mut::<SelectedTower>() = SelectedTower {
        index: Some(0),
        entity: Some(preview),
    };
    drop_on_pile(&mut app, 1);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();

    assert!(
        pile_cells(&app).contains(&cell_uvec),
        "the pile grows over the cell"
    );
    assert_eq!(
        app.world().get::<TowerState>(preview),
        Some(&TowerState::Placing),
        "the click is refused"
    );
    assert_eq!(wallet(&app), RADIUS_1, "nothing is paid");
    assert_eq!(nav_at(&mut app, cell), Some(Nav::Passable(1)));
}

// ---------------------------------------------------------------------------
// Pile growth: the HUD shows the scrap to the next step
// ---------------------------------------------------------------------------

/// The growth text after one update in `mode` and `phase`, with the growth
/// total at `total`.
fn growth_text(mode: GameMode, phase: PlayPhase, total: u32) -> String {
    let mut app = ui_app();
    app.insert_resource(mode);
    set_phase(&mut app, phase);
    app.insert_resource(PileGrowth { total });
    app.world_mut().spawn((Text::new("stale"), PileGrowthText));
    app.add_systems(
        Update,
        update_pile_growth_text.run_if(in_state(GameState::Playing)),
    );
    app.update();
    app.world_mut()
        .query_filtered::<&Text, With<PileGrowthText>>()
        .single(app.world())
        .unwrap()
        .0
        .clone()
}

#[test]
fn hud_growth_text_during_classic_building() {
    let text = growth_text(GameMode::Classic, PlayPhase::Building, STARTING_SCRAP);
    assert_eq!(text, "Pile grows in 693");
}

#[test]
fn hud_growth_text_hidden_during_classic_defending() {
    let text = growth_text(GameMode::Classic, PlayPhase::Defending, STARTING_SCRAP);
    assert_eq!(text, "");
}

#[test]
fn hud_growth_text_in_endless() {
    let text = growth_text(
        GameMode::Endless,
        PlayPhase::Defending,
        ENDLESS_STARTING_SCRAP,
    );
    assert_eq!(text, "Pile grows in 543");
}

#[test]
fn hud_growth_text_hidden_at_the_cap() {
    let text = growth_text(GameMode::Classic, PlayPhase::Building, 8_483);
    assert_eq!(text, "");
}

// ---------------------------------------------------------------------------
// check_wave_complete
// ---------------------------------------------------------------------------

/// Helper: set up a Defending-phase app with check_wave_complete and given scrap.
fn wave_app(scrap: u32) -> App {
    wave_app_on_wave(scrap, 0)
}

/// Like [`wave_app`], defending the 0-indexed `current_wave` of the real
/// wave lineup, so completion can tell the last wave from the others.
fn wave_app_on_wave(scrap: u32, current_wave: u32) -> App {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();

    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();

    app.insert_resource(PileScrap { amount: scrap });
    app.insert_resource(WaveManager {
        current_wave,
        waves: generate_waves(),
        ..test_wave_manager()
    });

    app.add_observer(on_wave_complete);
    app.add_systems(
        Update,
        check_wave_complete.run_if(in_state(PlayPhase::Defending)),
    );
    app
}

// ---------------------------------------------------------------------------
// check_wave_complete — game over integrated
// Game over is checked when wave resolves: pile=0 → GameOver, else → Building
// ---------------------------------------------------------------------------

fn game_state(app: &App) -> GameState {
    app.world().resource::<State<GameState>>().get().clone()
}

/// Wave resolved with scrap remaining → Building phase (next wave).
#[test]
fn wave_complete_with_scrap_transitions_to_building() {
    let mut app = wave_app(100);
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<PlayPhase>>().get(),
        PlayPhase::Building
    );
    assert_eq!(game_state(&app), GameState::Playing);
}

/// Wave resolved with pile empty → GameOver.
#[test]
fn wave_complete_with_empty_pile_triggers_game_over() {
    let mut app = wave_app(0);
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::GameOver);
}

fn last_wave_index() -> u32 {
    generate_waves().len() as u32 - 1
}

/// Regression #76: beating the last wave ends the run as a win, instead of
/// returning to Building at "Wave 21 / 20" with no wave left to start.
#[test]
fn regression_76_last_wave_complete_with_scrap_wins() {
    let mut app = wave_app_on_wave(100, last_wave_index());
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::GameOver);
    let wave_mgr = app.world().resource::<WaveManager>();
    assert!(wave_mgr.all_waves_cleared(), "the run should count as won");
    assert_eq!(wave_mgr.current_wave as usize, wave_mgr.waves.len());
}

/// An empty pile still loses on the last wave, and the run does not count
/// as won.
#[test]
fn last_wave_complete_with_empty_pile_loses() {
    let mut app = wave_app_on_wave(0, last_wave_index());
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::GameOver);
    let wave_mgr = app.world().resource::<WaveManager>();
    assert!(
        !wave_mgr.all_waves_cleared(),
        "the run should count as lost"
    );
}

/// Alive enemies prevent wave from resolving (regardless of pile state).
#[test]
fn wave_does_not_resolve_with_alive_enemies() {
    let mut app = wave_app(0);
    EnemyBuilder::new().spawn(&mut app);
    app.update();
    app.update();
    // Wave not resolved — still Defending, no game over.
    assert_eq!(
        *app.world().resource::<State<PlayPhase>>().get(),
        PlayPhase::Defending
    );
    assert_eq!(game_state(&app), GameState::Playing);
}

/// Drops on ground prevent wave from resolving.
#[test]
fn wave_does_not_resolve_with_drops() {
    let mut app = wave_app(0);
    app.world_mut().spawn(ScrapDrop {
        value: 10,
        lifetime: Timer::from_seconds(10.0, TimerMode::Once),
        dropped_by: None,
    });
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<PlayPhase>>().get(),
        PlayPhase::Defending
    );
}

/// Dying/Dead enemies (DeathAnimation without Enemy) don't block wave resolution.
#[test]
fn wave_resolves_with_only_dying_and_dead_enemies() {
    let mut app = wave_app(0);
    // These entities have DeathAnimation but no Enemy component — they are corpses.
    app.world_mut().spawn(DeathAnimation {
        timer: Timer::from_seconds(0.3, TimerMode::Once),
    });
    app.world_mut().spawn(DeathAnimation {
        timer: Timer::from_seconds(0.3, TimerMode::Once),
    });
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::GameOver);
}

/// #10: boss steals last scrap, escapes (DeathAnimation + StolenScrap, no Enemy) → game over.
/// The stolen scrap is already lost — it was subtracted from the pile at
/// steal time and escaping doesn't return it.
#[test]
fn regression_10_escaped_enemy_with_stolen_scrap() {
    let mut app = wave_app(0);
    // Boss escaped: has DeathAnimation and StolenScrap but no Enemy component.
    app.world_mut().spawn((
        DeathAnimation {
            timer: Timer::from_seconds(0.3, TimerMode::Once),
        },
        StolenScrap(5),
    ));
    app.update();
    app.update();
    // No Enemy entities → wave resolves → pile=0 → game over.
    assert_eq!(game_state(&app), GameState::GameOver);
}

/// Non-empty spawn queue prevents wave from completing.
#[test]
fn wave_does_not_resolve_with_nonempty_queue() {
    let mut app = wave_app(100);
    app.world_mut()
        .resource_mut::<WaveManager>()
        .spawn_queue
        .push(bevy_td_sandbox::wave::resources::SpawnEntry {
            enemy_blueprint: "Shambler",
        });
    app.update();
    app.update();
    assert_eq!(
        *app.world().resource::<State<PlayPhase>>().get(),
        PlayPhase::Defending,
        "wave should not resolve while spawn queue has entries"
    );
}

/// on_wave_complete advances current_wave when scrap > 0.
#[test]
fn on_wave_complete_increments_wave() {
    let mut app = wave_app(100);
    app.update();
    app.update();
    let wave_mgr = app.world().resource::<WaveManager>();
    assert_eq!(
        wave_mgr.current_wave, 1,
        "current_wave should advance from 0 to 1"
    );
}

// ---------------------------------------------------------------------------
// spawn_enemies
// ---------------------------------------------------------------------------

/// Helper: app with all resources needed by spawn_enemies.
fn spawn_enemies_app() -> App {
    use bevy_td_sandbox::common::constants::CHUNK_SIZE;
    use bevy_td_sandbox::wave::resources::SpawnEntry;

    let mut app = test_app();
    let config = test_grid_config();

    insert_pile(&mut app, 200);

    // Override EdgeCells with a known edge cell (insert_pile sets empty).
    app.insert_resource(bevy_td_sandbox::pile::resources::EdgeCells(vec![
        UVec3::new(0, 0, 0),
    ]));

    let settings = GridSettingsBuilder::new_2d(config.width, config.height)
        .chunk_size(CHUNK_SIZE)
        .build();
    let mut grid = OrdinalGrid::new(&settings);
    for x in 0..config.width {
        for y in 0..config.height {
            grid.set_nav(UVec3::new(x, y, 0), Nav::Passable(1));
        }
    }
    grid.build();
    app.world_mut().spawn(grid);

    let mut mgr = test_wave_manager();
    mgr.spawn_queue.push(SpawnEntry {
        enemy_blueprint: "Shambler",
    });
    mgr.spawn_timer = Timer::from_seconds(0.0, TimerMode::Repeating);
    app.insert_resource(mgr);

    // `spawn_enemies` looks up blueprints from the registry; register a
    // minimal Shambler blueprint that inserts the components the test
    // assertions expect.
    let mut registry = bevy_td_sandbox::enemy::components::EnemyRegistry::default();
    registry.blueprints.push(test_enemy_blueprint());
    app.insert_resource(registry);

    // Use Update (not FixedUpdate) so the system runs with real time deltas
    // in test. FixedUpdate doesn't accumulate enough wall-clock time between
    // app.update() calls in a test harness.
    app.add_systems(Update, spawn_enemies);
    app
}

/// Minimal Shambler blueprint for tests: inserts the marker, Health, and
/// MoveSpeed without sprite/health-bar visuals.
fn test_enemy_blueprint() -> bevy_td_sandbox::enemy::components::EnemyBlueprint {
    use bevy_td_sandbox::enemy::components::*;
    EnemyBlueprint {
        name: "Shambler",
        color: Color::WHITE,
        ui_color: Color::WHITE,
        shape: Shape::Circle,
        spawn_fn: |cmds| {
            cmds.insert((
                StealsScrap,
                EnemyState::default(),
                Health {
                    current: 50.0,
                    max: 50.0,
                },
                MoveSpeed {
                    base: 40.0,
                    current: 40.0,
                },
                LootValue(10),
            ));
        },
    }
}

/// Timer not finished → no enemy spawned, queue intact.
#[test]
fn spawn_enemies_timer_gates_spawning() {
    let mut app = spawn_enemies_app();
    app.world_mut().resource_mut::<WaveManager>().spawn_timer =
        Timer::from_seconds(999.0, TimerMode::Repeating);

    app.update();

    let enemy_count = app
        .world_mut()
        .query_filtered::<(), With<Enemy>>()
        .iter(app.world())
        .count();
    assert_eq!(
        enemy_count, 0,
        "no enemy should spawn before timer finishes"
    );
    assert_eq!(
        app.world().resource::<WaveManager>().spawn_queue.len(),
        1,
        "queue should still have the entry"
    );
}

/// Timer fires → enemy entity spawned, queue emptied.
#[test]
fn spawn_enemies_pops_queue_and_spawns() {
    let mut app = spawn_enemies_app();

    // Multiple updates: first has dt=0, subsequent have real deltas
    // that will exceed the 0.01s timer.
    for _ in 0..3 {
        app.update();
    }

    let enemy_count = app
        .world_mut()
        .query_filtered::<(), With<Enemy>>()
        .iter(app.world())
        .count();
    assert_eq!(enemy_count, 1, "one enemy should be spawned from the queue");
    assert!(
        app.world().resource::<WaveManager>().spawn_queue.is_empty(),
        "queue should be empty after spawning"
    );
}

// ---------------------------------------------------------------------------
// recalculate_enemy_paths (#11)
// ---------------------------------------------------------------------------

/// #11: placing a tower mid-game should invalidate stale NextPos AND Path so
/// bevy_northstar's next_position system doesn't pop from the old path.
#[test]
fn regression_11_recalculate_clears_stale_path_state() {
    let mut app = test_app();
    insert_pile(&mut app, 200);

    // Spawn enemy mid-movement: has stale NextPos AND old Path from previous route.
    let enemy = EnemyBuilder::new()
        .agent_pos(UVec3::new(5, 5, 0))
        .next_pos(UVec3::new(6, 5, 0))
        .path(vec![UVec3::new(6, 5, 0), UVec3::new(10, 5, 0)], 5)
        .spawn(&mut app);

    app.add_systems(Update, recalculate_enemy_paths);
    app.update();

    assert!(
        app.world().get::<NextPos>(enemy).is_none(),
        "stale NextPos should be removed after path recalculation"
    );
    assert!(
        app.world().get::<Path>(enemy).is_none(),
        "stale Path should be removed so next_position doesn't pop old waypoints"
    );
    assert!(
        app.world().get::<Pathfind>(enemy).is_some(),
        "new Pathfind should be inserted after path recalculation"
    );
}

/// #11 integration: after blocking a cell and recalculating, bevy_northstar
/// produces a new path that avoids the blocked cell.
#[test]
fn regression_11_enemy_reroutes_around_blocked_cell() {
    use bevy_td_sandbox::common::constants::GridConfig;

    let mut app = test_app();
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());

    // Small 16x16 grid (must be chunk-aligned).
    let size: u32 = 16;
    let config = GridConfig {
        width: size,
        height: size,
        pixel_scale: 1,
    };
    insert_empty_pile(&mut app, 200, config);

    let grid_entity = spawn_test_grid(&mut app, size, size);

    // Enemy at left edge, pathing toward pile center (8,8) along row 8.
    // recalculate_enemy_paths uses nearest_pile_cell which returns (8,8).
    let start = UVec3::new(0, 8, 0);
    let goal = UVec3::new(size / 2, size / 2, 0); // pile center
    let enemy = EnemyBuilder::new()
        .agent_pos(start)
        .on_grid(grid_entity)
        .pathfind_to(goal)
        .spawn(&mut app);

    // Let bevy_northstar compute the initial path.
    for _ in 0..5 {
        app.update();
    }
    let has_path =
        app.world().get::<Path>(enemy).is_some() || app.world().get::<NextPos>(enemy).is_some();
    assert!(has_path, "enemy should have an active path after init");

    // Block a cell on the straight-line path (NOT the goal itself).
    let blocked = UVec3::new(4, 8, 0);
    {
        let mut state = app.world_mut().query::<&mut OrdinalGrid>();
        let mut grid = state.single_mut(app.world_mut()).unwrap();
        grid.set_nav(blocked, Nav::Impassable);
        grid.build();
    }

    // Recalculate paths (same as GridChanged observer does).
    app.add_systems(Update, recalculate_enemy_paths);
    for _ in 0..5 {
        app.update();
    }

    // The new path must not pass through the blocked cell.
    if let Some(path) = app.world().get::<Path>(enemy) {
        assert!(
            !path.is_position_in_path(blocked),
            "recalculated path should not contain the blocked cell"
        );
    }
    if let Some(next) = app.world().get::<NextPos>(enemy) {
        assert_ne!(
            next.0, blocked,
            "next waypoint should not be the blocked cell"
        );
    }
}

// ---------------------------------------------------------------------------
// spawn_nav_grid
// ---------------------------------------------------------------------------

#[test]
fn spawn_nav_grid_creates_passable_grid() {
    use bevy_td_sandbox::grid::systems::spawn_nav_grid;

    let mut app = test_app();
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());

    let config = test_grid_config();
    app.insert_resource(config);
    app.add_systems(Update, spawn_nav_grid);
    app.update();

    // Verify an OrdinalGrid entity was spawned with viable paths.
    let mut query = app.world_mut().query::<&OrdinalGrid>();
    let grid = query.single(app.world()).unwrap();
    let start = UVec3::new(0, 0, 0);
    let goal = UVec3::new(5, 5, 0);
    assert!(
        grid.pathfind(&mut PathfindArgs::new(start, goal).astar())
            .is_some(),
        "interior path should be viable"
    );
}

// ---------------------------------------------------------------------------
// slow_aura
// ---------------------------------------------------------------------------

#[test]
fn slow_aura_affects_enemies_in_range() {
    let mut app = test_app();

    // Spawn aura tower at origin with range 100.
    TowerBuilder::aura().spawn(&mut app);

    // Enemy in range (at 50 units away).
    let in_range = EnemyBuilder::new()
        .at(Vec3::new(50.0, 0.0, 0.0))
        .spawn(&mut app);

    // Enemy out of range (at 200 units away).
    let out_of_range = EnemyBuilder::new()
        .at(Vec3::new(200.0, 0.0, 0.0))
        .spawn(&mut app);

    app.add_systems(Update, slow_aura);
    app.update();

    assert!(
        app.world().get::<SlowEffect>(in_range).is_some(),
        "enemy in range should have SlowEffect"
    );
    assert!(
        app.world().get::<SlowEffect>(out_of_range).is_none(),
        "enemy out of range should not have SlowEffect"
    );
}

#[test]
fn slow_aura_stronger_at_center() {
    let mut app = test_app();

    TowerBuilder::aura().spawn(&mut app);

    let close = EnemyBuilder::new()
        .at(Vec3::new(10.0, 0.0, 0.0))
        .spawn(&mut app);

    let far = EnemyBuilder::new()
        .at(Vec3::new(90.0, 0.0, 0.0))
        .spawn(&mut app);

    app.add_systems(Update, slow_aura);
    app.update();

    let close_slow = app.world().get::<SlowEffect>(close).unwrap().factor;
    let far_slow = app.world().get::<SlowEffect>(far).unwrap().factor;
    // Closer enemy should have stronger slow (lower factor = slower).
    assert!(
        close_slow < far_slow,
        "close slow ({close_slow}) should be stronger (lower) than far ({far_slow})"
    );
}

// ---------------------------------------------------------------------------
// find_best_target (via system-level test)
// ---------------------------------------------------------------------------

#[test]
fn find_best_target_closest_mode() {
    let mut app = test_app();

    // We test find_best_target indirectly: spawn a tower with turret in Idle,
    // and enemies at different distances. After update, tower should acquire
    // closest enemy.
    insert_pile(&mut app, 200);

    // Tower at origin.
    TowerBuilder::turret().spawn(&mut app);

    // Close enemy.
    let close = EnemyBuilder::new()
        .health(100.0, 100.0)
        .at(Vec3::new(30.0, 0.0, 0.0))
        .spawn(&mut app);

    // Far enemy.
    EnemyBuilder::new()
        .health(100.0, 100.0)
        .at(Vec3::new(80.0, 0.0, 0.0))
        .spawn(&mut app);

    app.add_systems(Update, turret_state_machine);
    app.update();

    // Tower should have acquired the closest enemy.
    let turret = app
        .world_mut()
        .query::<&Turret>()
        .iter(app.world())
        .next()
        .unwrap();
    match turret.phase {
        TurretPhase::Acquiring { target } => assert_eq!(target, close),
        _ => panic!("expected Acquiring phase, got Idle or Tracking"),
    }
}

// ---------------------------------------------------------------------------
// apply_puddle_slow
// ---------------------------------------------------------------------------

#[test]
fn puddle_slow_reduces_speed() {
    let mut app = test_app();
    let config = test_grid_config();

    // Place puddle at cell (5, 5).
    let mut terrain_map = TerrainMap::default();
    terrain_map.cells.insert(IVec2::new(5, 5), Terrain::Puddle);

    let world_pos = grid_to_world_cfg(UVec3::new(5, 5, 0), &config);

    app.insert_resource(config);
    app.insert_resource(terrain_map);

    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            Transform::from_translation(world_pos.extend(0.0)),
            MoveSpeed {
                base: 100.0,
                current: 100.0,
            },
        ))
        .id();

    app.add_systems(Update, apply_puddle_slow);
    app.update();

    let speed = app.world().get::<MoveSpeed>(enemy).unwrap();
    let expected = 100.0 * PUDDLE_SLOW_FACTOR;
    assert!(
        (speed.current - expected).abs() < 0.01,
        "speed should be {expected}, got {}",
        speed.current
    );
}

#[test]
fn puddle_no_effect_off_puddle() {
    let mut app = test_app();
    let config = test_grid_config();

    // Terrain map has a puddle, but the enemy is on a different cell.
    let mut terrain_map = TerrainMap::default();
    terrain_map.cells.insert(IVec2::new(5, 5), Terrain::Puddle);

    let world_pos = grid_to_world_cfg(UVec3::new(10, 10, 0), &config);

    app.insert_resource(config);
    app.insert_resource(terrain_map);

    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            Transform::from_translation(world_pos.extend(0.0)),
            MoveSpeed {
                base: 100.0,
                current: 100.0,
            },
        ))
        .id();

    app.add_systems(Update, apply_puddle_slow);
    app.update();

    let speed = app.world().get::<MoveSpeed>(enemy).unwrap();
    assert!(
        (speed.current - 100.0).abs() < 0.01,
        "speed should be unchanged, got {}",
        speed.current
    );
}

#[test]
fn puddle_slow_idempotent_across_frames() {
    let mut app = test_app();
    let config = test_grid_config();

    let mut terrain_map = TerrainMap::default();
    terrain_map.cells.insert(IVec2::new(5, 5), Terrain::Puddle);

    let world_pos = grid_to_world_cfg(UVec3::new(5, 5, 0), &config);

    app.insert_resource(config);
    app.insert_resource(terrain_map);

    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            Transform::from_translation(world_pos.extend(0.0)),
            MoveSpeed {
                base: 100.0,
                current: 100.0,
            },
        ))
        .id();

    app.add_systems(Update, apply_puddle_slow);

    // Run multiple frames.
    for _ in 0..5 {
        app.update();
    }

    let speed = app.world().get::<MoveSpeed>(enemy).unwrap();
    let expected = 100.0 * PUDDLE_SLOW_FACTOR;
    assert!(
        (speed.current - expected).abs() < 0.01,
        "speed should stabilize at {expected}, got {}",
        speed.current
    );
}

// ---------------------------------------------------------------------------
// apply_radioactive_damage
// ---------------------------------------------------------------------------

#[test]
fn radioactive_damage_reduces_health() {
    let mut app = test_app();
    let config = test_grid_config();

    let mut terrain_map = TerrainMap::default();
    terrain_map
        .cells
        .insert(IVec2::new(5, 5), Terrain::Radioactive);

    let world_pos = grid_to_world_cfg(UVec3::new(5, 5, 0), &config);

    app.insert_resource(config);
    app.insert_resource(terrain_map);

    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            Transform::from_translation(world_pos.extend(0.0)),
            Health {
                current: 100.0,
                max: 100.0,
            },
        ))
        .id();

    app.add_systems(Update, apply_radioactive_damage);

    // First update initializes time (delta=0), second has a real delta.
    app.update();
    app.update();

    let health = app.world().get::<Health>(enemy).unwrap();
    assert!(
        health.current < 100.0,
        "health should decrease from radioactive damage, got {}",
        health.current
    );
}

#[test]
fn radioactive_no_damage_off_grid() {
    let mut app = test_app();
    let config = test_grid_config();

    let mut terrain_map = TerrainMap::default();
    terrain_map
        .cells
        .insert(IVec2::new(5, 5), Terrain::Radioactive);

    app.insert_resource(config);
    app.insert_resource(terrain_map);

    // Enemy far off-grid.
    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Approaching,
            Transform::from_translation(Vec3::new(10000.0, 10000.0, 0.0)),
            Health {
                current: 100.0,
                max: 100.0,
            },
        ))
        .id();

    app.add_systems(Update, apply_radioactive_damage);
    app.update();

    let health = app.world().get::<Health>(enemy).unwrap();
    assert!(
        (health.current - 100.0).abs() < 0.01,
        "off-grid enemy should not take damage, got {}",
        health.current
    );
}

#[test]
fn radioactive_tick_writes_damage_dealt() {
    let mut app = test_app();
    let config = test_grid_config();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        250,
    )));

    let mut terrain_map = TerrainMap::default();
    terrain_map
        .cells
        .insert(IVec2::new(5, 5), Terrain::Radioactive);
    let world_pos = grid_to_world_cfg(UVec3::new(5, 5, 0), &config);
    app.insert_resource(config);
    app.insert_resource(terrain_map);

    // Armor is ignored by radioactive terrain.
    let enemy = EnemyBuilder::new()
        .health(100.0, 100.0)
        .armor(5.0)
        .named("Runner")
        .at(world_pos.extend(0.0))
        .spawn(&mut app);
    app.add_systems(Update, apply_radioactive_damage);

    // The first update has no time delta; the second ticks 0.25 s.
    app.update();
    app.update();

    let records = read_messages::<DamageDealt>(&app);
    assert_eq!(records.len(), 2, "one record per enemy per tick");
    let tick = records[1];
    assert_eq!(tick.source, DamageSource::Terrain(Terrain::Radioactive));
    assert_eq!(tick.target, enemy);
    assert_eq!(tick.target_kind, Some("Runner"));
    let expected = RADIOACTIVE_DPS * 0.25;
    assert!((tick.raw - expected).abs() < 1e-4, "raw {}", tick.raw);
    assert!((tick.dealt - expected).abs() < 1e-4, "dealt {}", tick.dealt);
    assert_eq!(tick.overkill, 0.0);
}

// ---------------------------------------------------------------------------
// start_damage_flash / animate_damage_flash
// ---------------------------------------------------------------------------

fn sprite_color(app: &App, entity: Entity) -> Color {
    app.world().get::<Sprite>(entity).unwrap().color
}

/// A second hit during a running flash must not take the flash's white as
/// the color to restore, or the enemy stays white.
#[test]
fn regression_101_second_hit_during_flash_restores_enemy_color() {
    use bevy::time::TimeUpdateStrategy;
    use bevy_td_sandbox::enemy::systems::{animate_damage_flash, start_damage_flash};
    use std::time::Duration;

    let mut app = test_app();
    let step = Duration::from_millis(50);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
    app.add_systems(Update, animate_damage_flash);
    // The first update only starts the clock: its delta is zero.
    app.update();

    let color = Color::srgb(0.2, 0.6, 0.3);
    let enemy = app
        .world_mut()
        .spawn((Enemy, Sprite::from_color(color, Vec2::splat(10.0))))
        .id();

    start_damage_flash(app.world_mut().entity_mut(enemy));
    app.update();
    assert_eq!(
        sprite_color(&app, enemy),
        Color::WHITE,
        "the first hit flashes white"
    );

    // The second hit lands 0.05 s after the first, while the enemy is white.
    start_damage_flash(app.world_mut().entity_mut(enemy));
    let flash = app.world().get::<DamageFlash>(enemy).unwrap();
    assert_eq!(
        flash.original_color, color,
        "the second hit keeps the color to restore"
    );
    assert_eq!(
        flash.timer.elapsed(),
        Duration::ZERO,
        "the second hit restarts the timer"
    );

    // 0.2 s more: past the end of both 0.1 s timers.
    for _ in 0..4 {
        app.update();
    }
    assert!(
        app.world().get::<DamageFlash>(enemy).is_none(),
        "the flash should have ended"
    );
    assert_eq!(
        sprite_color(&app, enemy),
        color,
        "the enemy should have its own color back"
    );
}

// ---------------------------------------------------------------------------
// apply_screen_shake
// ---------------------------------------------------------------------------

#[test]
fn screen_shake_decays_over_updates() {
    let mut app = test_app();
    app.insert_resource(ScreenShake {
        intensity: 10.0,
        timer: Timer::from_seconds(2.0, TimerMode::Once),
        decay: 0.5,
        current_offset: Vec3::ZERO,
    });
    app.world_mut().spawn(Camera2d);
    app.add_systems(Update, apply_screen_shake);

    // Run several updates so time advances and decay kicks in.
    for _ in 0..10 {
        app.update();
    }

    let shake = app.world().resource::<ScreenShake>();
    assert!(
        shake.intensity < 10.0,
        "intensity should have decayed, got {}",
        shake.intensity
    );
}

#[test]
fn screen_shake_zero_intensity_no_offset() {
    let mut app = test_app();
    app.insert_resource(ScreenShake {
        intensity: 0.0,
        timer: Timer::from_seconds(1.0, TimerMode::Once),
        decay: 0.5,
        current_offset: Vec3::ZERO,
    });
    app.world_mut().spawn(Camera2d);
    app.add_systems(Update, apply_screen_shake);
    app.update();

    let transform = app
        .world_mut()
        .query_filtered::<&Transform, With<Camera2d>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        transform.translation,
        Vec3::ZERO,
        "zero intensity should produce no offset"
    );
}

#[test]
fn screen_shake_undoes_offset_after_expiry() {
    let mut app = test_app();
    // Pre-tick the timer past its duration so the system sees it as finished.
    let mut timer = Timer::from_seconds(0.01, TimerMode::Once);
    timer.tick(std::time::Duration::from_secs(1));
    app.insert_resource(ScreenShake {
        intensity: 8.0,
        timer,
        decay: 0.01,
        current_offset: Vec3::ZERO,
    });
    app.world_mut().spawn(Camera2d);
    app.add_systems(Update, apply_screen_shake);

    app.update();

    let shake = app.world().resource::<ScreenShake>();
    assert_eq!(
        shake.intensity, 0.0,
        "intensity should be zero after expiry"
    );
    assert_eq!(
        shake.current_offset,
        Vec3::ZERO,
        "offset should be zero after expiry"
    );
}

// ---------------------------------------------------------------------------
// camera_reset
// ---------------------------------------------------------------------------

#[test]
fn reset_restores_home_position_and_scale() {
    let mut app = test_app();
    app.world_mut().spawn((
        Camera2d,
        Transform::from_translation(Vec3::new(100.0, 200.0, 0.0)),
        CameraController {
            min_scale: 0.1,
            max_scale: 10.0,
            zoom_step: 1.15,
            home_translation: Vec3::ZERO,
            home_scale: 1.0,
        },
    ));

    // Simulate pressing the Home key.
    let mut keys = ButtonInput::<KeyCode>::default();
    keys.press(KeyCode::Home);
    app.insert_resource(keys);

    app.add_systems(Update, camera_reset);
    app.update();

    let (transform, projection) = app
        .world_mut()
        .query_filtered::<(&Transform, &Projection), With<Camera2d>>()
        .single(app.world())
        .unwrap();

    assert_eq!(
        transform.translation,
        Vec3::ZERO,
        "translation should be reset to home"
    );
    if let Projection::Orthographic(ortho) = projection {
        assert_eq!(ortho.scale, 1.0, "scale should be reset to home_scale");
    } else {
        panic!("expected orthographic projection");
    }
}

#[test]
fn reset_no_op_without_home_press() {
    let mut app = test_app();
    app.world_mut().spawn((
        Camera2d,
        Transform::from_translation(Vec3::new(50.0, 75.0, 0.0)),
        CameraController {
            min_scale: 0.1,
            max_scale: 10.0,
            zoom_step: 1.15,
            home_translation: Vec3::ZERO,
            home_scale: 1.0,
        },
    ));

    // Insert empty key input (no Home press).
    app.insert_resource(ButtonInput::<KeyCode>::default());

    app.add_systems(Update, camera_reset);
    app.update();

    let transform = app
        .world_mut()
        .query_filtered::<&Transform, With<Camera2d>>()
        .single(app.world())
        .unwrap();

    assert_eq!(
        transform.translation,
        Vec3::new(50.0, 75.0, 0.0),
        "translation should be unchanged without Home press"
    );
}

// ---------------------------------------------------------------------------
// Audio: PlaySound observer
// ---------------------------------------------------------------------------

#[test]
fn play_sound_observer_spawns_audio_player() {
    let mut app = test_app_with_assets();
    app.add_plugins((bevy::audio::AudioPlugin::default(), GameAudioPlugin));
    app.update(); // Startup: init_sound_assets

    app.world_mut()
        .commands()
        .trigger(PlaySound(GameSound::TowerDestroyed));
    app.update();

    let count = app
        .world_mut()
        .query::<&AudioPlayer<Pitch>>()
        .iter(app.world())
        .count();
    assert_eq!(count, 1, "expected one AudioPlayer entity");
}

#[test]
fn play_sound_multiple_triggers_spawn_multiple() {
    let mut app = test_app_with_assets();
    app.add_plugins((bevy::audio::AudioPlugin::default(), GameAudioPlugin));
    app.update();

    app.world_mut()
        .commands()
        .trigger(PlaySound(GameSound::EnemyDeath));
    app.world_mut()
        .commands()
        .trigger(PlaySound(GameSound::WaveStart));
    app.update();

    let count = app
        .world_mut()
        .query::<&AudioPlayer<Pitch>>()
        .iter(app.world())
        .count();
    assert_eq!(count, 2);
}

#[test]
fn init_sound_assets_serves_all_variants() {
    let mut app = test_app_with_assets();
    app.add_plugins((bevy::audio::AudioPlugin::default(), GameAudioPlugin));
    app.update();

    // Trigger every variant — if any handle is missing, the observer panics.
    for &sound in GameSound::ALL {
        app.world_mut().commands().trigger(PlaySound(sound));
    }
    app.update();

    let count = app
        .world_mut()
        .query::<&AudioPlayer<Pitch>>()
        .iter(app.world())
        .count();
    assert_eq!(count, GameSound::ALL.len());
}

// ---------------------------------------------------------------------------
// Particle systems
// ---------------------------------------------------------------------------

#[test]
fn impact_particles_despawn_after_timer() {
    use bevy_td_sandbox::particles::components::ImpactParticle;
    use bevy_td_sandbox::particles::systems::animate_impact_particles;

    let mut app = test_app();
    let mut timer = Timer::from_seconds(0.01, TimerMode::Once);
    timer.tick(std::time::Duration::from_secs(1));
    app.world_mut().spawn((
        ImpactParticle {
            timer,
            velocity: Vec2::new(10.0, 0.0),
        },
        Sprite::from_color(Color::WHITE, Vec2::splat(3.0)),
        Transform::default(),
    ));
    app.add_systems(Update, animate_impact_particles);
    app.update();

    let count = app
        .world_mut()
        .query::<&ImpactParticle>()
        .iter(app.world())
        .count();
    assert_eq!(count, 0, "impact particle should be despawned after timer");
}

#[test]
fn death_particles_despawn_after_timer() {
    use bevy_td_sandbox::particles::components::DeathParticle;
    use bevy_td_sandbox::particles::systems::animate_death_particles;

    let mut app = test_app();
    let mut timer = Timer::from_seconds(0.01, TimerMode::Once);
    timer.tick(std::time::Duration::from_secs(1));
    app.world_mut().spawn((
        DeathParticle {
            timer,
            velocity: Vec2::new(10.0, 5.0),
        },
        Sprite::from_color(Color::WHITE, Vec2::splat(4.0)),
        Transform::default(),
    ));
    app.add_systems(Update, animate_death_particles);
    app.update();

    let count = app
        .world_mut()
        .query::<&DeathParticle>()
        .iter(app.world())
        .count();
    assert_eq!(count, 0, "death particle should be despawned after timer");
}

#[test]
fn sparkle_particles_despawn_after_timer() {
    use bevy_td_sandbox::particles::components::SparkleParticle;
    use bevy_td_sandbox::particles::systems::animate_sparkle_particles;

    let mut app = test_app();
    let mut timer = Timer::from_seconds(0.01, TimerMode::Once);
    timer.tick(std::time::Duration::from_secs(1));
    app.world_mut().spawn((
        SparkleParticle { timer },
        Sprite::from_color(Color::WHITE, Vec2::splat(2.0)),
        Transform::default(),
    ));
    app.add_systems(Update, animate_sparkle_particles);
    app.update();

    let count = app
        .world_mut()
        .query::<&SparkleParticle>()
        .iter(app.world())
        .count();
    assert_eq!(count, 0, "sparkle particle should be despawned after timer");
}

#[test]
fn spawn_impact_particles_count() {
    use bevy_td_sandbox::particles::components::ImpactParticle;
    use bevy_td_sandbox::particles::systems::spawn_impact_particles;
    use rand::rngs::SmallRng;
    use rand::{RngExt, SeedableRng};

    let mut app = test_app();

    // Determine expected count from a parallel seeded RNG.
    let mut rng_check = SmallRng::seed_from_u64(42);
    let expected_count = rng_check.random_range(3u32..=5);

    let mut rng = SmallRng::seed_from_u64(42);
    spawn_impact_particles(
        &mut app.world_mut().commands(),
        Vec2::new(100.0, 50.0),
        Color::WHITE,
        &mut rng,
    );
    app.update(); // flush commands

    let count = app
        .world_mut()
        .query::<&ImpactParticle>()
        .iter(app.world())
        .count();
    assert_eq!(count, expected_count as usize);
}

#[test]
fn death_particles_gravity_pulls_down() {
    use bevy_td_sandbox::particles::components::DeathParticle;
    use bevy_td_sandbox::particles::systems::animate_death_particles;

    let mut app = test_app();
    let initial_vel_y = 50.0;
    app.world_mut().spawn((
        DeathParticle {
            timer: Timer::from_seconds(2.0, TimerMode::Once),
            velocity: Vec2::new(0.0, initial_vel_y),
        },
        Sprite::from_color(Color::WHITE, Vec2::splat(4.0)),
        Transform::default(),
    ));
    app.add_systems(Update, animate_death_particles);

    // First update has dt=0, second has real dt.
    app.update();
    app.update();

    let particle = app
        .world_mut()
        .query::<&DeathParticle>()
        .single(app.world())
        .unwrap();
    assert!(
        particle.velocity.y < initial_vel_y,
        "gravity should reduce y velocity: got {}",
        particle.velocity.y
    );
}

#[test]
fn sparkle_particles_float_upward() {
    use bevy_td_sandbox::particles::components::SparkleParticle;
    use bevy_td_sandbox::particles::systems::animate_sparkle_particles;

    let mut app = test_app();
    app.world_mut().spawn((
        SparkleParticle {
            timer: Timer::from_seconds(2.0, TimerMode::Once),
        },
        Sprite::from_color(Color::WHITE, Vec2::splat(2.0)),
        Transform::from_translation(Vec3::new(0.0, 0.0, 3.0)),
    ));
    app.add_systems(Update, animate_sparkle_particles);

    app.update();
    app.update();

    let tf = app
        .world_mut()
        .query_filtered::<&Transform, With<SparkleParticle>>()
        .single(app.world())
        .unwrap();
    assert!(
        tf.translation.y > 0.0,
        "sparkle should float upward, got y={}",
        tf.translation.y
    );
}

// ---------------------------------------------------------------------------
// update_hud — wiring verification
// Verifies the system reads resources/queries and writes to the correct Text
// entities. Formatting correctness is covered by unit tests in hud::tests.
// ---------------------------------------------------------------------------

/// Spawn all five HUD marker entities so the `Without<>` queries resolve.
fn spawn_hud_text(app: &mut App) {
    app.world_mut()
        .spawn((Text::new(""), TextColor::default(), ScrapText));
    app.world_mut()
        .spawn((Text::new(""), TextColor::default(), GroundScrapText));
    app.world_mut()
        .spawn((Text::new(""), TextColor::default(), StolenScrapText));
    app.world_mut()
        .spawn((Text::new(""), TextColor::default(), WaveText));
    app.world_mut()
        .spawn((Text::new(""), TextColor::default(), PhaseText));
}

#[test]
fn hud_updates_scrap_texts() {
    let mut app = ui_app();
    app.insert_resource(PileScrap { amount: 42 });
    app.insert_resource(test_wave_manager());
    spawn_hud_text(&mut app);

    // Spawn some ground drops and stolen-scrap enemies.
    app.world_mut().spawn(ScrapDrop {
        value: 10,
        lifetime: Timer::from_seconds(5.0, TimerMode::Once),
        dropped_by: None,
    });
    app.world_mut().spawn(ScrapDrop {
        value: 5,
        lifetime: Timer::from_seconds(5.0, TimerMode::Once),
        dropped_by: None,
    });
    app.world_mut().spawn((Enemy, StolenScrap(7)));

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let scrap = app
        .world_mut()
        .query_filtered::<&Text, With<ScrapText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**scrap, "Pile: 42");

    let ground = app
        .world_mut()
        .query_filtered::<&Text, With<GroundScrapText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**ground, "Ground: 15");

    let stolen = app
        .world_mut()
        .query_filtered::<&Text, With<StolenScrapText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**stolen, "Stolen: 7");
}

#[test]
fn hud_scrap_texts_empty_world() {
    let mut app = ui_app();
    app.insert_resource(PileScrap { amount: 0 });
    app.insert_resource(test_wave_manager());
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let ground = app
        .world_mut()
        .query_filtered::<&Text, With<GroundScrapText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**ground, "Ground: 0");

    let stolen = app
        .world_mut()
        .query_filtered::<&Text, With<StolenScrapText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**stolen, "Stolen: 0");
}

#[test]
fn hud_wave_text_classic_mode() {
    let mut app = ui_app();
    app.insert_resource(PileScrap { amount: 100 });
    let mut wm = test_wave_manager();
    wm.current_wave = 4;
    wm.waves = (0..20)
        .map(|_| WaveConfig {
            enemies: Vec::new(),
            spawn_interval: 1.0,
        })
        .collect();
    app.insert_resource(wm);
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let wave = app
        .world_mut()
        .query_filtered::<&Text, With<WaveText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**wave, "Wave: 5 / 20");
}

#[test]
fn hud_wave_text_endless_mode() {
    let mut app = ui_app();
    app.insert_resource(GameMode::Endless);
    app.insert_resource(PileScrap { amount: 100 });
    app.insert_resource(EndlessSpawner {
        elapsed_time: 125.0,
        spawn_timer: Timer::from_seconds(1.0, TimerMode::Repeating),
        enemies_spawned: 0,
    });
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let wave = app
        .world_mut()
        .query_filtered::<&Text, With<WaveText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**wave, "Time: 02:05");
}

#[test]
fn hud_phase_text_building() {
    let mut app = ui_app();
    app.insert_resource(PileScrap { amount: 100 });
    app.insert_resource(test_wave_manager());
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let (text, color) = app
        .world_mut()
        .query_filtered::<(&Text, &TextColor), With<PhaseText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**text, "BUILDING [Enter]");
    assert_eq!(color.0, Color::srgb(0.3, 0.9, 0.3));
}

#[test]
fn hud_phase_text_defending() {
    let mut app = ui_app();
    // Transition to Defending phase.
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();

    app.insert_resource(PileScrap { amount: 100 });
    app.insert_resource(test_wave_manager());
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let (text, color) = app
        .world_mut()
        .query_filtered::<(&Text, &TextColor), With<PhaseText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**text, "DEFENDING");
    assert_eq!(color.0, Color::srgb(0.9, 0.3, 0.3));
}

#[test]
fn hud_phase_text_endless() {
    let mut app = ui_app();
    app.insert_resource(GameMode::Endless);
    app.insert_resource(PileScrap { amount: 100 });
    app.insert_resource(EndlessSpawner {
        elapsed_time: 0.0,
        spawn_timer: Timer::from_seconds(1.0, TimerMode::Repeating),
        enemies_spawned: 0,
    });
    spawn_hud_text(&mut app);

    app.add_systems(Update, update_hud.run_if(in_state(GameState::Playing)));
    app.update();

    let (text, color) = app
        .world_mut()
        .query_filtered::<(&Text, &TextColor), With<PhaseText>>()
        .single(app.world())
        .unwrap();
    assert_eq!(**text, "ENDLESS");
    assert_eq!(color.0, Color::srgb(0.9, 0.6, 0.2));
}

// ---------------------------------------------------------------------------
// highlight_selected_tower — wiring verification
// ---------------------------------------------------------------------------

#[test]
fn tower_highlight_selected() {
    let mut app = ui_app();
    app.insert_resource(SelectedTower {
        index: Some(1),
        entity: None,
    });

    app.world_mut()
        .spawn((TowerPaletteIndex(0), BackgroundColor(Color::NONE)));
    app.world_mut()
        .spawn((TowerPaletteIndex(1), BackgroundColor(Color::NONE)));

    app.add_systems(Update, highlight_selected_tower);
    app.update();

    let mut results: Vec<(usize, BackgroundColor)> = app
        .world_mut()
        .query::<(&TowerPaletteIndex, &BackgroundColor)>()
        .iter(app.world())
        .map(|(idx, bg)| (idx.0, *bg))
        .collect();
    results.sort_by_key(|(idx, _)| *idx);

    assert_eq!(results[0].1, BackgroundColor(Color::NONE));
    assert_eq!(
        results[1].1,
        BackgroundColor(Color::srgba(0.5, 0.45, 0.2, 0.6))
    );
}

#[test]
fn tower_highlight_deselected() {
    let mut app = ui_app();
    app.insert_resource(SelectedTower {
        index: None,
        entity: None,
    });

    app.world_mut()
        .spawn((TowerPaletteIndex(0), BackgroundColor(Color::WHITE)));
    app.world_mut()
        .spawn((TowerPaletteIndex(1), BackgroundColor(Color::WHITE)));

    app.add_systems(Update, highlight_selected_tower);
    app.update();

    let all_none = app
        .world_mut()
        .query::<&BackgroundColor>()
        .iter(app.world())
        .all(|bg| *bg == BackgroundColor(Color::NONE));
    assert!(all_none, "all buttons should be deselected");
}

// ---------------------------------------------------------------------------
// A saved tower file: palette and preview
// ---------------------------------------------------------------------------

/// What `just run` does when `src/tower/scrap_gun/stats.ron` is saved with
/// the ScrapGun selected: `embedded_watcher` puts the new file in the
/// embedded registry, and the asset server reloads it. The palette shows
/// the new cost, and the preview, which the next click places, has the new
/// values.
#[test]
fn saved_scrap_gun_file_updates_the_palette_and_the_preview() {
    let mut app = tower_app();
    add_shapes(&mut app); // The palette shows each tower's shape.
    app.insert_resource(GameMode::Classic);
    app.add_systems(Update, refresh_tower_palette.after(TowerStatsSystems));
    app.world_mut()
        .run_system_once(setup_tower_palette)
        .expect("palette setup runs");
    load_tuning::<ScrapGunStats>(&mut app);
    let old_preview = select_tower(&mut app, "ScrapGun");

    let saved = "(
        cost: 999,
        damage: 99.0,
        range: 80.0,
        cooldown: 1.0,
        aim_tolerance: 0.15,
        collect_range: 30.0,
        projectile_speed: 200.0,
    )";
    let path = app
        .world()
        .resource::<TuningFile<ScrapGunStats>>()
        .path
        .clone();
    app.world()
        .resource::<EmbeddedAssetRegistry>()
        .insert_asset(PathBuf::new(), path.path(), saved.as_bytes());
    app.world().resource::<AssetServer>().reload(path);
    update_until(&mut app, |world| {
        world.resource::<Tuned<ScrapGunStats>>().0.cost == 999
    });

    // Each palette entry is its key and name, with the cost in a span.
    let mut costs = app
        .world_mut()
        .query_filtered::<(&TextSpan, &ChildOf), With<PaletteCost>>();
    let world = app.world();
    let labels: Vec<String> = costs
        .iter(world)
        .map(|(cost, parent)| {
            let name = world.get::<Text>(parent.parent()).expect("a palette text");
            format!("{}{}", name.0, cost.0)
        })
        .collect();
    assert!(
        labels.iter().any(|label| label == "1: ScrapGun  999$"),
        "{labels:?}"
    );
    let preview = app.world().resource::<SelectedTower>().entity.unwrap();
    assert_ne!(preview, old_preview, "the preview is spawned again");
    assert_eq!(component::<BaseCost>(&app, preview).0, 999);
    assert_eq!(component::<Turret>(&app, preview).damage.0, 99.0);
}

// ---------------------------------------------------------------------------
// A reloaded table: the upgrade panel and the next upgrade
// ---------------------------------------------------------------------------

/// Scrap in the pile of `inspected_tower_app`.
const INSPECT_SCRAP: u32 = 1000;

/// A `tower_app` with `INSPECT_SCRAP` in the pile, that inspects a placed
/// tower of the type `name`. It runs the upgrades and the upgrade panel
/// after a reload is applied, in the same frame: the app has no
/// `GameState`, so `TowerPlugin`'s own instances of them never run.
fn inspected_tower_app(name: &'static str) -> (App, Entity) {
    let mut app = tower_app();
    insert_pile(&mut app, INSPECT_SCRAP);
    app.insert_resource(GameMode::Classic);
    app.init_resource::<ButtonInput<KeyCode>>();
    app.add_systems(
        Update,
        (
            apply_track_upgrade::<Primary>,
            apply_track_upgrade::<Pickup>,
            apply_track_upgrade::<ReloadKind>,
            update_upgrade_panel,
        )
            .chain()
            .after(TowerStatsSystems),
    );
    app.world_mut()
        .run_system_once(setup_upgrade_panel)
        .expect("panel setup runs");
    let tower = placed_tower(&mut app, name);
    inspect(&mut app, tower);
    (app, tower)
}

/// Spawns a tower of the type `name`, placed and paid for.
fn placed_tower(app: &mut App, name: &'static str) -> Entity {
    let tower = spawn_tower(app, name);
    let cost = blueprint_cost(app, name);
    app.world_mut()
        .entity_mut(tower)
        .insert((TowerState::Active, TowerCost(cost)));
    tower
}

/// Inspects `tower`, and updates, so the upgrade panel shows it.
fn inspect(app: &mut App, tower: Entity) {
    app.insert_resource(InspectedTower(Some(tower)));
    app.update();
}

/// The one text of the upgrade panel that starts with `prefix`.
fn panel_line(app: &mut App, prefix: &str) -> String {
    let world = app.world_mut();
    let lines: Vec<String> = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .filter(|text| text.starts_with(prefix))
        .collect();
    assert_eq!(lines.len(), 1, "one line starts with {prefix:?}: {lines:?}");
    lines[0].clone()
}

fn track_tier<K: UpgradeKind>(app: &App, tower: Entity) -> u8 {
    component::<UpgradeTrack<K>>(app, tower).tier
}

/// What `just run` does when `src/tower/stats.ron` is saved with new
/// `pickup.costs` while a tower is inspected: `embedded_watcher` puts the
/// new file in the embedded registry, and the asset server reloads it. The
/// panel shows the new cost at once, and the next pickup upgrade pays it.
#[test]
fn saved_tower_rules_update_the_panel_and_the_next_upgrade() {
    let (mut app, tower) = inspected_tower_app("ScrapGun");
    load_tuning::<TowerRules>(&mut app);
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $25");

    let shipped = include_str!("../src/tower/stats.ron");
    let saved = shipped.replace("costs: [25, 50, 75]", "costs: [40, 55, 75]");
    assert_ne!(saved, shipped, "the saved file has new pickup costs");
    let path = app
        .world()
        .resource::<TuningFile<TowerRules>>()
        .path
        .clone();
    app.world()
        .resource::<EmbeddedAssetRegistry>()
        .insert_asset(PathBuf::new(), path.path(), saved.into_bytes());
    app.world().resource::<AssetServer>().reload(path);
    update_until(&mut app, |world| {
        world.resource::<Tuned<TowerRules>>().0.pickup.costs[0] == 40
    });

    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $40");
    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(track_tier::<Pickup>(&app, tower), 1);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 40, "the new cost is paid");
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $55");
}

/// The Scrap Magnet tower has no pickup upgrade: its panel shows the
/// pickup at its max, and no `[M]` line (#150).
#[test]
fn the_scrap_magnet_panel_shows_no_pickup_upgrade() {
    let (mut app, _) = inspected_tower_app("Magnet");
    assert_eq!(panel_line(&mut app, "PICKUP"), "PICKUP: MAX");
    let world = app.world_mut();
    let m_lines = world
        .query::<&Text>()
        .iter(world)
        .filter(|text| text.0.starts_with("[M]"))
        .count();
    assert_eq!(m_lines, 0);
}

/// A reload of `primary.cost_mult` and `sell_refund_percent` applies to a
/// tower placed before it: the panel shows the new upgrade cost and
/// refund, and the next upgrade pays the new cost.
#[test]
fn reloaded_primary_costs_apply_to_a_placed_tower() {
    let (mut app, tower) = inspected_tower_app("ScrapGun");
    load_tuning::<TowerRules>(&mut app);
    let base = component::<BaseCost>(&app, tower).0;
    let mut rules = tower_rules();
    rules.primary.cost_mult = vec![2.0, 3.0];
    rules.sell_refund_percent = 50;
    reload_tuning(&mut app, rules);

    let cost = base * 2;
    assert_eq!(
        panel_line(&mut app, "[U] Upgrade"),
        format!("[U] Upgrade: ${cost}")
    );
    assert_eq!(
        panel_line(&mut app, "[RMB] Sell"),
        format!("[RMB] Sell: +${}", base / 2)
    );
    press_key(&mut app, KeyCode::KeyU);
    assert_eq!(track_tier::<Primary>(&app, tower), 1);
    assert_eq!(wallet(&app), INSPECT_SCRAP - cost, "the new cost is paid");
    assert_eq!(
        panel_line(&mut app, "[U] Upgrade"),
        format!("[U] Upgrade: ${}", base * 3)
    );
}

/// A reload of the Mortar's `reload_upgrade.costs` shows in the panel of a
/// Mortar placed before it, and the next reload upgrade pays it.
#[test]
fn reloaded_mortar_reload_costs_apply_to_a_placed_mortar() {
    let (mut app, tower) = inspected_tower_app("Mortar");
    load_tuning::<MortarStats>(&mut app);
    assert_eq!(panel_line(&mut app, "[L] Reload"), "[L] Reload: $60");
    let mut stats = mortar_file();
    stats.reload_upgrade.costs = vec![80, 120];
    reload_tuning(&mut app, stats);

    assert_eq!(panel_line(&mut app, "[L] Reload"), "[L] Reload: $80");
    press_key(&mut app, KeyCode::KeyL);
    assert_eq!(track_tier::<ReloadKind>(&app, tower), 1);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 80, "the new cost is paid");
}

// ---------------------------------------------------------------------------
// A tower type's own rules: an override in its file
// ---------------------------------------------------------------------------

/// The Scrap Gun's shipped `stats.ron`.
const SCRAP_GUN_FILE: &str = include_str!("../src/tower/scrap_gun/stats.ron");

/// The shipped `src/tower/stats.ron`.
const TOWER_RULES_FILE: &str = include_str!("../src/tower/stats.ron");

/// The Scrap Gun's file with its own pickup costs, a RON list.
fn scrap_gun_with_pickup_costs(costs: &str) -> String {
    with_rules(SCRAP_GUN_FILE, &format!("(pickup: (costs: {costs}))"))
}

/// What `just run` does when the tuning file of `T` is saved as `text`:
/// `embedded_watcher` puts it in the embedded registry, and the asset
/// server reloads it. Updates until the game has the new values, or until
/// the load fails, and returns its error.
fn save_tuning_file<T: TuningData + PartialEq>(app: &mut App, text: &str) -> Result<(), String> {
    let path = app.world().resource::<TuningFile<T>>().path.clone();
    app.world()
        .resource::<EmbeddedAssetRegistry>()
        .insert_asset(PathBuf::new(), path.path(), text.as_bytes().to_vec());
    app.world().resource::<AssetServer>().reload(path);
    if let Ok(values) = parse::<T>(text.as_bytes()) {
        update_until(app, |world| world.resource::<Tuned<T>>().0 == values);
        return Ok(());
    }
    let mut error = String::new();
    update_until(app, |world| {
        let handle = &world.resource::<TuningFile<T>>().handle;
        match world.resource::<AssetServer>().load_state(handle) {
            LoadState::Failed(err) => {
                error = err.to_string();
                true
            }
            _ => false,
        }
    });
    app.update();
    Err(error)
}

/// With pickup costs in the Scrap Gun's file, a Scrap Gun's M upgrade
/// costs them, and an Explosive's still costs the shared value.
#[test]
fn a_scrap_gun_override_of_pickup_costs_is_for_scrap_guns_alone() {
    let (mut app, scrap_gun) = inspected_tower_app("ScrapGun");
    load_tuning::<ScrapGunStats>(&mut app);
    let explosive = placed_tower(&mut app, "Explosive");
    save_tuning_file::<ScrapGunStats>(&mut app, &scrap_gun_with_pickup_costs("[30, 60, 90]"))
        .unwrap();

    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(track_tier::<Pickup>(&app, scrap_gun), 1);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 30, "the Scrap Gun's own cost");

    inspect(&mut app, explosive);
    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(track_tier::<Pickup>(&app, explosive), 1);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 30 - 25, "the shared cost");
}

/// An override of `primary.cost_mult` alone changes a Scrap Gun's U
/// upgrade, and keeps every other shared table for the Scrap Gun.
#[test]
fn an_override_of_one_table_keeps_the_other_shared_tables() {
    let (mut app, tower) = inspected_tower_app("ScrapGun");
    load_tuning::<ScrapGunStats>(&mut app);
    let saved = with_rules(SCRAP_GUN_FILE, "(primary: (cost_mult: [2.0, 3.0]))");
    save_tuning_file::<ScrapGunStats>(&mut app, &saved).unwrap();

    let mut expected = tower_rules();
    expected.primary.cost_mult = vec![2.0, 3.0];
    let rules = app.world().resource::<TowerTypeRules>();
    assert_eq!(rules.of("ScrapGun"), &expected);
    assert_eq!(rules.of("Explosive"), &tower_rules());

    let base = component::<BaseCost>(&app, tower).0;
    assert_eq!(
        panel_line(&mut app, "[U] Upgrade"),
        format!("[U] Upgrade: ${}", base * 2)
    );
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $25");
    assert_eq!(
        panel_line(&mut app, "[RMB] Sell"),
        format!("[RMB] Sell: +${}", base * 60 / 100)
    );
    press_key(&mut app, KeyCode::KeyU);
    assert_eq!(
        wallet(&app),
        INSPECT_SCRAP - base * 2,
        "the override is paid"
    );
}

/// Saving the Scrap Gun's file with its own pickup costs changes the next
/// M upgrade of a Scrap Gun placed before it, and its panel, at once.
/// Saving the shared file then changes what the types do not override:
/// the Explosive's pickup cost, and the refund of both. The Scrap Gun
/// keeps its own pickup costs.
#[test]
fn saved_tower_and_shared_files_apply_at_once_to_each_type() {
    let (mut app, scrap_gun) = inspected_tower_app("ScrapGun");
    load_tuning::<ScrapGunStats>(&mut app);
    load_tuning::<TowerRules>(&mut app);
    let explosive = placed_tower(&mut app, "Explosive");
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $25");

    save_tuning_file::<ScrapGunStats>(&mut app, &scrap_gun_with_pickup_costs("[30, 60, 90]"))
        .unwrap();
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $30");
    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 30, "the new cost is paid");
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $60");

    let saved = TOWER_RULES_FILE
        .replace("costs: [25, 50, 75]", "costs: [40, 55, 75]")
        .replace("sell_refund_percent: 60", "sell_refund_percent: 50");
    assert!(
        saved.contains("costs: [40, 55, 75]") && saved.contains("sell_refund_percent: 50"),
        "the saved file has the new values"
    );
    save_tuning_file::<TowerRules>(&mut app, &saved).unwrap();
    assert_eq!(
        panel_line(&mut app, "[M] Pickup"),
        "[M] Pickup: $60",
        "the Scrap Gun's own cost"
    );
    let refund = component::<TowerCost>(&app, scrap_gun).0 / 2;
    assert_eq!(
        panel_line(&mut app, "[RMB] Sell"),
        format!("[RMB] Sell: +${refund}"),
        "the shared refund"
    );

    inspect(&mut app, explosive);
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $40");
    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 30 - 40, "the new shared cost");
}

/// A Scrap Gun file saved with a pickup cost table of the wrong length is
/// rejected with an error that names the file and the field, and the
/// values of the file before it stay.
#[test]
fn a_bad_override_names_the_file_and_the_field_and_keeps_the_old_values() {
    let (mut app, _) = inspected_tower_app("ScrapGun");
    load_tuning::<ScrapGunStats>(&mut app);
    save_tuning_file::<ScrapGunStats>(&mut app, &scrap_gun_with_pickup_costs("[30, 60, 90]"))
        .unwrap();
    let before = app.world().resource::<Tuned<ScrapGunStats>>().0.clone();

    let error =
        save_tuning_file::<ScrapGunStats>(&mut app, &scrap_gun_with_pickup_costs("[30, 60]"))
            .unwrap_err();

    assert!(error.contains("tower/scrap_gun/stats.ron"), "{error}");
    assert!(error.contains("`rules.pickup.costs`"), "{error}");
    assert!(error.contains("must have 3 entries"), "{error}");
    assert_eq!(app.world().resource::<Tuned<ScrapGunStats>>().0, before);
    let rules = app.world().resource::<TowerTypeRules>();
    assert_eq!(rules.of("ScrapGun").pickup.costs, [30, 60, 90]);
    assert_eq!(panel_line(&mut app, "[M] Pickup"), "[M] Pickup: $30");
    press_key(&mut app, KeyCode::KeyM);
    assert_eq!(wallet(&app), INSPECT_SCRAP - 30, "the old override is paid");
}

/// The shipped tower files override nothing: every type has the shared
/// rules.
#[test]
fn every_tower_type_has_the_shared_rules() {
    let app = tower_app();
    let rules = app.world().resource::<TowerTypeRules>();
    for blueprint in &app.world().resource::<TowerRegistry>().blueprints {
        assert_eq!(
            rules.of(blueprint.name),
            &tower_rules(),
            "{}",
            blueprint.name
        );
    }
}

// ===========================================================================
// Endless mode — game-over (three-fold gate) and spawn guards
// ===========================================================================

/// Headless app for testing endless game-over logic.
///
/// Sets up states (Playing / Defending), [`PileScrap`] with the given amount,
/// and registers [`endless_check_game_over`] in `Update`.
fn endless_game_over_app(scrap: u32) -> App {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();

    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();

    app.insert_resource(PileScrap { amount: scrap });

    app.add_systems(
        Update,
        endless_check_game_over.run_if(in_state(PlayPhase::Defending)),
    );
    app
}

/// Scrap remaining → no game over (gate 1 blocks).
#[test]
fn endless_game_over_blocked_by_scrap() {
    let mut app = endless_game_over_app(100);
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::Playing);
}

/// Pile empty but drops on field → no game over (gate 2 blocks).
#[test]
fn endless_game_over_blocked_by_drops() {
    let mut app = endless_game_over_app(0);
    app.world_mut().spawn(ScrapDrop {
        value: 10,
        lifetime: Timer::from_seconds(10.0, TimerMode::Once),
        dropped_by: None,
    });
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::Playing);
}

/// Pile empty but enemies alive → no game over (gate 3 blocks).
#[test]
fn endless_game_over_blocked_by_enemies() {
    let mut app = endless_game_over_app(0);
    app.world_mut().spawn((Enemy, EnemyState::Approaching));
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::Playing);
}

/// Pile empty, no drops, no enemies → GameOver (all gates pass).
#[test]
fn endless_game_over_triggers_when_bankrupt() {
    let mut app = endless_game_over_app(0);
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::GameOver);
}

/// Pile empty but both drops and enemies present → no game over.
#[test]
fn endless_game_over_blocked_by_drops_and_enemies() {
    let mut app = endless_game_over_app(0);
    app.world_mut().spawn(ScrapDrop {
        value: 5,
        lifetime: Timer::from_seconds(10.0, TimerMode::Once),
        dropped_by: None,
    });
    app.world_mut().spawn((Enemy, EnemyState::Approaching));
    app.update();
    app.update();
    assert_eq!(game_state(&app), GameState::Playing);
}

// ---------------------------------------------------------------------------
// Endless spawn guards
// ---------------------------------------------------------------------------

/// Headless app for testing endless spawn guards.
///
/// Sets up states (Playing / Defending), an [`EndlessSpawner`], a grid
/// entity, and pile resources. Registers [`endless_spawn_enemies`] in
/// `FixedUpdate` to match production scheduling.
fn endless_spawn_app() -> App {
    use bevy_td_sandbox::common::constants::CHUNK_SIZE;

    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();

    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::Playing);
    app.update();
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();

    let config = test_grid_config();

    app.insert_resource(EndlessSpawner {
        elapsed_time: 0.0,
        spawn_timer: Timer::from_seconds(1.5, TimerMode::Repeating),
        enemies_spawned: 0,
    });
    // The spawn system needs it. `FixedUpdate` runs only once enough real
    // time has passed, so without it a slow machine panics the tests.
    app.init_resource::<EnemyRegistry>();

    // The system needs a registry whenever a fixed tick runs, which a slow
    // update allows.
    app.init_resource::<EnemyRegistry>();

    // Empty edge cells and pile state by default (tests override as needed).
    app.insert_resource(EdgeCells(Vec::new()));
    app.insert_resource(PileState {
        cells: HashSet::new(),
        center: config.center(),
        radius: 0,
    });
    app.insert_resource(config);
    // A system parameter. Without it, each FixedUpdate step panics, and one
    // runs only when the updates take long enough, so the tests flaked.
    app.init_resource::<bevy_td_sandbox::enemy::components::EnemyRegistry>();

    // Spawn a grid entity (required by the system's grid_query).
    let settings = GridSettingsBuilder::new_2d(40, 32)
        .chunk_size(CHUNK_SIZE)
        .build();
    let grid = OrdinalGrid::new(&settings);
    app.world_mut().spawn(grid);

    app.add_systems(
        FixedUpdate,
        endless_spawn_enemies.run_if(in_state(PlayPhase::Defending)),
    );
    app
}

/// Empty edge_cells → no enemies spawned, no panic.
#[test]
fn endless_spawn_guard_empty_edge_cells() {
    let mut app = endless_spawn_app();
    // edge_cells is already empty; add pile cells so only the edge guard fires.
    app.world_mut()
        .resource_mut::<PileState>()
        .cells
        .insert(UVec3::new(20, 16, 0));

    for _ in 0..5 {
        app.update();
    }

    let enemy_count = app
        .world_mut()
        .query_filtered::<(), With<Enemy>>()
        .iter(app.world())
        .count();
    assert_eq!(
        enemy_count, 0,
        "no enemies should spawn with empty edge_cells"
    );
}

/// Empty pile_state.cells → no enemies spawned, no panic.
#[test]
fn endless_spawn_guard_empty_pile_cells() {
    let mut app = endless_spawn_app();
    // Add edge cells so only the pile guard fires.
    app.insert_resource(EdgeCells(vec![UVec3::new(0, 0, 0)]));

    for _ in 0..5 {
        app.update();
    }

    let enemy_count = app
        .world_mut()
        .query_filtered::<(), With<Enemy>>()
        .iter(app.world())
        .count();
    assert_eq!(
        enemy_count, 0,
        "no enemies should spawn with empty pile cells"
    );
}

/// Both empty → no enemies spawned, no panic.
#[test]
fn endless_spawn_guard_both_empty() {
    let mut app = endless_spawn_app();

    for _ in 0..5 {
        app.update();
    }

    let enemy_count = app
        .world_mut()
        .query_filtered::<(), With<Enemy>>()
        .iter(app.world())
        .count();
    assert_eq!(
        enemy_count, 0,
        "no enemies should spawn with both guards empty"
    );
}

// ---------------------------------------------------------------------------
// #66: Tower placement mid-game freezes all enemies
// ---------------------------------------------------------------------------

/// Build a 24×24 grid with a U-shaped tower wall around the pile center,
/// then spawn an enemy and verify it can pathfind through the opening.
///
/// Validates that enemies pathfind correctly through a U-shaped tower wall
/// after mid-game placement narrows the opening.
#[test]
fn regression_66_three_sided_towers_enemy_still_pathfinds() {
    use bevy_td_sandbox::common::constants::GridConfig;
    use bevy_td_sandbox::pathfinding::systems::recalculate_enemy_paths;
    use bevy_td_sandbox::tower::placement::would_block_all_paths;

    let mut app = test_app();
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());

    // 24×24 grid → 3×3 chunks of size 8.
    let size: u32 = 24;
    let config = GridConfig {
        width: size,
        height: size,
        pixel_scale: 1,
    };
    let center = UVec3::new(size / 2, size / 2, 0); // (12, 12)
    insert_empty_pile(&mut app, 200, config);

    // Override pile state with just the center cell so nearest_pile_cell
    // returns a known value.
    {
        let mut pile = app.world_mut().resource_mut::<PileState>();
        pile.cells.insert(center);
    }
    app.insert_resource(bevy_td_sandbox::pile::resources::EdgeCells(vec![
        UVec3::new(0, size / 2, 0),
    ]));

    let grid_entity = spawn_test_grid(&mut app, size, size);

    // Place towers in a U-shape around the pile center (12, 12).
    // The opening faces south (low-y direction).
    //
    // West wall:  x = 10, y = 10..14
    // East wall:  x = 14, y = 10..14
    // North wall: y = 14, x = 10..14
    let mut tower_cells = Vec::new();
    for y in 10..=14 {
        tower_cells.push(UVec3::new(10, y, 0)); // west
        tower_cells.push(UVec3::new(14, y, 0)); // east
    }
    for x in 11..=13 {
        tower_cells.push(UVec3::new(x, 14, 0)); // north
    }

    {
        let mut state = app.world_mut().query::<&mut OrdinalGrid>();
        let mut grid = state.single_mut(app.world_mut()).unwrap();
        for cell in &tower_cells {
            grid.set_nav(*cell, Nav::Impassable);
        }
        grid.build();
    }

    // --- Diagnostic: verify path exists -----------------------------------------
    let enemy_start = UVec3::new(0, 12, 0);
    let astar_ok;
    let thetastar_ok;
    {
        let mut state = app.world_mut().query::<&OrdinalGrid>();
        let grid = state.single(app.world()).unwrap();
        astar_ok = grid
            .pathfind(&mut PathfindArgs::new(enemy_start, center).astar())
            .is_some();
        thetastar_ok = grid
            .pathfind(&mut PathfindArgs::new(enemy_start, center).thetastar())
            .is_some();
    }
    assert!(
        astar_ok,
        "A* should find a path from enemy start to pile center (south opening exists)"
    );
    assert!(
        thetastar_ok,
        "ThetaStar should also find a path through the south opening"
    );

    // --- Integration: spawn enemy, recalculate, verify path -------------------
    let enemy = EnemyBuilder::new()
        .agent_pos(enemy_start)
        .on_grid(grid_entity)
        .pathfind_to(center)
        .spawn(&mut app);

    // Let bevy_northstar compute paths.
    for _ in 0..5 {
        app.update();
    }

    let has_path =
        app.world().get::<Path>(enemy).is_some() || app.world().get::<NextPos>(enemy).is_some();
    assert!(
        has_path,
        "enemy should have an active path with three-sided tower wall"
    );

    // Simulate a mid-game tower placement: block one more cell on the south
    // opening, then recalculate and verify the enemy reroutes.
    let new_tower = UVec3::new(12, 10, 0);
    {
        let mut state = app.world_mut().query::<&mut OrdinalGrid>();
        let mut grid = state.single_mut(app.world_mut()).unwrap();

        // Validation check (same as update_placing_tower).
        let edge_midpoints = [
            UVec3::new(0, size / 2, 0),
            UVec3::new(size - 1, size / 2, 0),
            UVec3::new(size / 2, 0, 0),
            UVec3::new(size / 2, size - 1, 0),
        ];
        let would_block = would_block_all_paths(&mut grid, new_tower, center, &edge_midpoints);
        assert!(
            !would_block,
            "placing tower at {:?} should not block all paths — south opening \
             still has gaps at (11,10) and (13,10)",
            new_tower
        );

        grid.set_nav(new_tower, Nav::Impassable);
        grid.build();
    }

    // Recalculate (same as GridChanged observer).
    app.add_systems(Update, recalculate_enemy_paths);
    for _ in 0..5 {
        app.update();
    }

    let has_path_after =
        app.world().get::<Path>(enemy).is_some() || app.world().get::<NextPos>(enemy).is_some();
    assert!(
        has_path_after,
        "enemy should still have a path after partial south-wall tower placement"
    );
}

/// #66 root cause: HPA*-based modes (Waypoints, Refined) can't represent
/// diagonal cross-chunk moves in the chunk graph. When towers surround the
/// pile at a chunk boundary so the only entry is a diagonal cross-chunk move,
/// HPA* fails while A*/ThetaStar succeed.
///
/// Fix: enemies now use `PathfindMode::AStar` (same algorithm as validation),
/// which operates on the raw grid and bypasses the HPA* chunk graph entirely.
///
/// This test verifies:
/// 1. A* finds the path (raw grid pathfinding works).
/// 2. Waypoints/HPA* fails (confirming the old bug existed).
#[test]
fn regression_66_diagonal_cross_chunk_mismatch() {
    let mut app = test_app();
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());

    let config = test_grid_config(); // 40×32
    insert_empty_pile(&mut app, 200, config);
    let center = UVec3::new(20, 16, 0);
    {
        let mut pile = app.world_mut().resource_mut::<PileState>();
        pile.cells.insert(center);
    }

    let _grid_entity = spawn_test_grid(&mut app, 40, 32);

    // Towers seal all cardinal + intra-chunk-diagonal access to (20, 16).
    // The ONLY way in is a diagonal cross-chunk move: (19,15)→(20,16).
    let towers = [
        UVec3::new(19, 16, 0), // left on border
        UVec3::new(21, 16, 0), // right on border
        UVec3::new(20, 17, 0), // above (inside chunk)
        UVec3::new(19, 17, 0), // upper-left diagonal (inside chunk)
        UVec3::new(21, 17, 0), // upper-right diagonal (inside chunk)
        UVec3::new(20, 15, 0), // below (adjacent chunk — blocks cardinal border node)
    ];

    {
        let mut state = app.world_mut().query::<&mut OrdinalGrid>();
        let mut grid = state.single_mut(app.world_mut()).unwrap();
        for cell in &towers {
            grid.set_nav(*cell, Nav::Impassable);
        }
        grid.build();
    }

    let enemy_start = UVec3::new(0, 16, 0);

    let astar_found;
    let thetastar_found;
    let waypoints_found;
    {
        let mut state = app.world_mut().query::<&mut OrdinalGrid>();
        let grid = state.single_mut(app.world_mut()).unwrap();
        astar_found = grid
            .pathfind(&mut PathfindArgs::new(enemy_start, center).astar())
            .is_some();
        thetastar_found = grid
            .pathfind(&mut PathfindArgs::new(enemy_start, center).thetastar())
            .is_some();
        waypoints_found = grid
            .pathfind(&mut PathfindArgs::new(enemy_start, center).waypoints())
            .is_some();
    }

    assert!(
        astar_found,
        "A* must find a path via diagonal cross-chunk move (19,15)→(20,16)"
    );
    assert!(
        thetastar_found,
        "ThetaStar (our new enemy pathfinding mode) must also find the path"
    );
    // Waypoints/HPA* can't find the path — this confirms the old bug existed.
    assert!(
        !waypoints_found,
        "Waypoints/HPA* should NOT find this path (confirms diagonal cross-chunk \
         limitation that caused bug #66)"
    );
}

// ---------------------------------------------------------------------------
// TowerId: assigned once, on placement
// ---------------------------------------------------------------------------

/// What placing a tower of a `test_tower_blueprint` costs.
const TEST_TOWER_COST: u32 = 10;

fn test_tower_blueprint(name: &'static str, key: KeyCode, shape: Shape) -> TowerBlueprint {
    TowerBlueprint {
        name,
        cost: TEST_TOWER_COST,
        color: Color::WHITE,
        ui_color: Color::WHITE,
        shape,
        key,
        special_label: "",
        spawn_fn: |_| {},
    }
}

/// App in Classic `Playing` (Building) that runs `confirm_tower_placement`,
/// with a ScrapGun (index 0) and a Railgun (index 1) blueprint. Shapes are
/// on.
fn placement_app() -> App {
    let mut app = test_app();
    add_shapes(&mut app);
    insert_pile(&mut app, 10_000);
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.init_resource::<GameMode>();
    app.init_resource::<ButtonInput<MouseButton>>();
    app.init_resource::<SelectedTower>();
    app.init_resource::<TowerSerials>();
    let mut registry = TowerRegistry::default();
    registry.blueprints.push(test_tower_blueprint(
        "ScrapGun",
        KeyCode::Digit1,
        Shape::Square,
    ));
    registry.blueprints.push(test_tower_blueprint(
        "Railgun",
        KeyCode::Digit4,
        Shape::Pill,
    ));
    app.insert_resource(registry);
    app.add_systems(OnEnter(GameState::Playing), reset_tower_serials);
    app.add_systems(
        Update,
        confirm_tower_placement.run_if(in_state(GameState::Playing)),
    );
    set_game_state(&mut app, GameState::Playing);
    app
}

fn set_game_state(app: &mut App, state: GameState) {
    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(state);
    app.update();
}

/// Place a tower of blueprint `index` on `cell` the way a click does: a
/// valid preview (with its range ring child) under the cursor, then a left
/// click. Returns the placed tower.
fn place_tower(app: &mut App, index: usize, cell: IVec2) -> Entity {
    try_place_tower(app, index, cell).expect("the preview should be placed")
}

/// Like [`place_tower`], but returns `None` when the placement is refused,
/// and then despawns the preview so that the next click finds one preview.
fn try_place_tower(app: &mut App, index: usize, cell: IVec2) -> Option<Entity> {
    let pos = grid_to_world_cfg(
        UVec3::new(cell.x as u32, cell.y as u32, 0),
        &test_grid_config(),
    );
    let preview = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Placing,
            PlacementValid(true),
            Transform::from_translation(pos.extend(2.0)),
        ))
        .with_child(RangeRing)
        .id();
    *app.world_mut().resource_mut::<SelectedTower>() = SelectedTower {
        index: Some(index),
        entity: Some(preview),
    };

    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.release(MouseButton::Left);
    mouse.clear();

    if app.world().get::<TowerState>(preview) == Some(&TowerState::Active) {
        Some(preview)
    } else {
        app.world_mut().entity_mut(preview).despawn();
        None
    }
}

fn tower_id(app: &App, tower: Entity) -> Option<TowerId> {
    app.world().get::<TowerId>(tower).copied()
}

#[test]
fn placing_towers_assigns_tower_ids() {
    let mut app = placement_app();
    let first = place_tower(&mut app, 0, IVec2::new(2, 3));
    let second = place_tower(&mut app, 0, IVec2::new(5, 3));
    let railgun = place_tower(&mut app, 1, IVec2::new(8, 9));

    let ids: Vec<String> = [first, second, railgun]
        .iter()
        .map(|&t| {
            tower_id(&app, t)
                .expect("placed tower has an id")
                .to_string()
        })
        .collect();
    assert_eq!(
        ids,
        [
            "ScrapGun #1 (2, 3)",
            "ScrapGun #2 (5, 3)",
            "Railgun #1 (8, 9)"
        ]
    );
    assert_eq!(
        tower_id(&app, second),
        Some(TowerId {
            kind: "ScrapGun",
            serial: 2,
            cell: IVec2::new(5, 3),
        })
    );

    // The preview spawned for the next placement gets no id.
    let preview = app.world().resource::<SelectedTower>().entity.unwrap();
    assert_eq!(
        app.world().get::<TowerState>(preview),
        Some(&TowerState::Placing)
    );
    assert_eq!(tower_id(&app, preview), None);
}

#[test]
fn tower_ids_restart_in_a_new_run() {
    let mut app = placement_app();
    place_tower(&mut app, 0, IVec2::new(2, 3));
    place_tower(&mut app, 0, IVec2::new(5, 3));

    set_game_state(&mut app, GameState::GameOver);
    set_game_state(&mut app, GameState::Playing);

    let tower = place_tower(&mut app, 0, IVec2::new(2, 3));
    assert_eq!(tower_id(&app, tower).map(|id| id.serial), Some(1));
}

// ---------------------------------------------------------------------------
// Spending during a Classic wave (#103): a purchase keeps the last scrap
// ---------------------------------------------------------------------------

/// Base cost of the tower that `shop_app` inspects.
const SHOP_TOWER_BASE_COST: u32 = 100;
/// What repairing that tower costs while it is damaged: 30% of its base
/// cost. The Building test checks it: the repair there empties the pile.
const SHOP_REPAIR_COST: u32 = 30;

/// A `placement_app` in `mode` and `phase`, with `scrap` in the pile, that
/// also runs upgrades, repairs, the tower palette and the upgrade panel. It
/// inspects a damaged tier-1 tower, and its displays are up to date.
fn shop_app(mode: GameMode, phase: PlayPhase, scrap: u32) -> App {
    let mut app = placement_app();
    insert_tower_rules(&mut app);
    app.insert_resource(mode);
    app.add_message::<UpgradeApplied<Primary>>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<InspectedTower>();
    app.init_resource::<PanelSections>();
    app.add_systems(
        Update,
        (
            apply_track_upgrade::<Primary>,
            apply_repair,
            tint_palette_costs,
            update_upgrade_panel,
        )
            .run_if(in_state(GameState::Playing)),
    );
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(phase);
    app.update();

    let world = app.world_mut();
    world.run_system_once(setup_tower_palette).unwrap();
    world.run_system_once(setup_upgrade_panel).unwrap();
    world
        .run_system_once(register_default_panel_sections)
        .unwrap();
    let tower = world
        .spawn((
            Tower,
            TowerState::Active,
            TowerName("ShopTower"),
            UpgradeTrack::<Primary>::default(),
            TowerCost(SHOP_TOWER_BASE_COST),
            BaseCost(SHOP_TOWER_BASE_COST),
            TowerHealth {
                current: 1.0,
                max: 100.0,
            },
            TowerColor(Color::WHITE),
            PanelStats::default(),
            Sprite::default(),
        ))
        .id();
    world.insert_resource(InspectedTower(Some(tower)));
    world.resource_mut::<PileScrap>().amount = scrap;
    app.update();
    app
}

fn pile(app: &App) -> u32 {
    app.world().resource::<PileScrap>().amount
}

/// Press and release `key` around one update.
fn press_key(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(key);
    keys.clear();
}

/// The color of the first text that starts with `prefix`.
fn text_color(app: &mut App, prefix: &str) -> Color {
    let world = app.world_mut();
    world
        .query::<(&Text, &TextColor)>()
        .iter(world)
        .find(|(text, _)| text.0.starts_with(prefix))
        .map(|(_, color)| color.0)
        .unwrap_or_else(|| panic!("no text starts with {prefix:?}"))
}

/// The three purchases, each made in a `shop_app` the way the player
/// makes it.
#[derive(Clone, Copy, Debug)]
enum Purchase {
    Place,
    Upgrade,
    Repair,
}

impl Purchase {
    const ALL: [Self; 3] = [Self::Place, Self::Upgrade, Self::Repair];

    fn cost(self) -> u32 {
        match self {
            Self::Place => TEST_TOWER_COST,
            Self::Upgrade => Primary::cost(&tower_type_rules(), None, 0, SHOP_TOWER_BASE_COST),
            Self::Repair => SHOP_REPAIR_COST,
        }
    }

    /// The color of the purchase's cost: in the palette for a placement,
    /// in the upgrade panel for an upgrade or a repair.
    fn cost_color(self, app: &mut App) -> Color {
        match self {
            Self::Place => {
                let world = app.world_mut();
                world
                    .query::<(&PaletteCost, &TextColor)>()
                    .iter(world)
                    .find(|(cost, _)| cost.0 == 0)
                    .map(|(_, color)| color.0)
                    .expect("the palette shows the cost of blueprint 0")
            }
            Self::Upgrade => text_color(app, "[U] Upgrade"),
            Self::Repair => text_color(app, "[R] Repair"),
        }
    }

    /// Tries the purchase. Returns whether it went through.
    fn make(self, app: &mut App) -> bool {
        let tower = app.world().resource::<InspectedTower>().0.unwrap();
        match self {
            Self::Place => try_place_tower(app, 0, IVec2::new(2, 3)).is_some(),
            Self::Upgrade => {
                press_key(app, KeyCode::KeyU);
                app.world()
                    .get::<UpgradeTrack<Primary>>(tower)
                    .unwrap()
                    .tier
                    == 1
            }
            Self::Repair => {
                press_key(app, KeyCode::KeyR);
                let health = app.world().get::<TowerHealth>(tower).unwrap();
                health.current == health.max
            }
        }
    }
}

/// During a Classic wave, with exactly its cost in the pile, the purchase
/// shows as unaffordable and is refused, and the pile keeps its scrap.
fn assert_refused_during_classic_wave(purchase: Purchase) {
    let mut app = shop_app(GameMode::Classic, PlayPhase::Defending, purchase.cost());
    assert_eq!(
        purchase.cost_color(&mut app),
        UNAFFORDABLE_COLOR,
        "{purchase:?}: the cost should show as unaffordable"
    );
    assert!(!purchase.make(&mut app), "{purchase:?} should be refused");
    assert_eq!(pile(&app), purchase.cost(), "{purchase:?}");
}

#[test]
fn classic_wave_refuses_a_placement_that_empties_the_pile() {
    assert_refused_during_classic_wave(Purchase::Place);
}

#[test]
fn classic_wave_refuses_an_upgrade_that_empties_the_pile() {
    assert_refused_during_classic_wave(Purchase::Upgrade);
}

#[test]
fn classic_wave_refuses_a_repair_that_empties_the_pile() {
    assert_refused_during_classic_wave(Purchase::Repair);
}

/// During a Classic wave, a purchase may still spend all but the last
/// scrap.
#[test]
fn classic_wave_allows_a_purchase_that_leaves_one_scrap() {
    for purchase in Purchase::ALL {
        let mut app = shop_app(GameMode::Classic, PlayPhase::Defending, purchase.cost() + 1);
        assert_ne!(purchase.cost_color(&mut app), UNAFFORDABLE_COLOR);
        assert!(purchase.make(&mut app), "{purchase:?} should go through");
        assert_eq!(pile(&app), 1, "{purchase:?}");
    }
}

/// In Building, and in Endless (always in Defending), a purchase may still
/// spend the last scrap.
#[test]
fn building_and_endless_allow_a_purchase_that_empties_the_pile() {
    for (mode, phase) in [
        (GameMode::Classic, PlayPhase::Building),
        (GameMode::Endless, PlayPhase::Defending),
    ] {
        for purchase in Purchase::ALL {
            let mut app = shop_app(mode, phase.clone(), purchase.cost());
            assert_ne!(
                purchase.cost_color(&mut app),
                UNAFFORDABLE_COLOR,
                "{mode:?}, {phase:?}: {purchase:?}"
            );
            assert!(
                purchase.make(&mut app),
                "{mode:?}, {phase:?}: {purchase:?} should go through"
            );
            assert_eq!(pile(&app), 0, "{mode:?}, {phase:?}: {purchase:?}");
        }
    }
}

/// A cost that the pile can pay turns red when the wave starts, without
/// any change to the pile.
#[test]
fn starting_a_wave_shows_a_cost_that_empties_the_pile_as_unaffordable() {
    for purchase in Purchase::ALL {
        let mut app = shop_app(GameMode::Classic, PlayPhase::Building, purchase.cost());
        assert_ne!(purchase.cost_color(&mut app), UNAFFORDABLE_COLOR);
        app.world_mut()
            .resource_mut::<NextState<PlayPhase>>()
            .set(PlayPhase::Defending);
        app.update();
        assert_eq!(
            purchase.cost_color(&mut app),
            UNAFFORDABLE_COLOR,
            "{purchase:?}"
        );
    }
}

/// Regression #103: in Classic, spending during a wave could lose the run.
/// The player places a tower, and the next placement would empty the pile.
/// Then the last enemy escapes without scrap, and the wave ends. Before the
/// fix, that placement went through, and the wave ended in a loss that no
/// enemy caused.
#[test]
fn regression_103_spending_during_a_wave_does_not_lose_the_run() {
    let mut app = shop_app(GameMode::Classic, PlayPhase::Defending, 2 * TEST_TOWER_COST);
    let enemy = app
        .world_mut()
        .spawn((
            Enemy,
            EnemyState::Fleeing,
            StealsScrap,
            Transform::default(),
        ))
        .id();
    app.insert_resource(WaveManager {
        waves: generate_waves(),
        ..test_wave_manager()
    });
    app.add_observer(on_wave_complete);
    app.add_systems(
        Update,
        (enemy_escaped, check_wave_complete)
            .chain()
            .run_if(in_state(PlayPhase::Defending)),
    );

    assert!(try_place_tower(&mut app, 0, IVec2::new(2, 3)).is_some());
    assert!(
        try_place_tower(&mut app, 0, IVec2::new(5, 3)).is_none(),
        "the placement that would empty the pile should be refused"
    );
    assert_eq!(pile(&app), TEST_TOWER_COST);

    let edge = grid_to_world_cfg(UVec3::new(0, 16, 0), &test_grid_config());
    app.world_mut()
        .get_mut::<Transform>(enemy)
        .unwrap()
        .translation = edge.extend(0.0);
    app.update();
    app.update();

    assert!(
        app.world().get::<Enemy>(enemy).is_none(),
        "the enemy escaped"
    );
    assert_eq!(game_state(&app), GameState::Playing);
    assert_eq!(
        *app.world().resource::<State<PlayPhase>>().get(),
        PlayPhase::Building
    );
    assert_eq!(app.world().resource::<WaveManager>().current_wave, 1);
}

// ---------------------------------------------------------------------------
// Shapes: each tower, enemy and projectile shows its shape's image
// ---------------------------------------------------------------------------

#[test]
fn tower_preview_shows_its_shape() {
    let mut app = placement_app();
    app.init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<InspectedTower>()
        .add_systems(Update, handle_tower_selection);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Digit4);
    app.update();

    let preview = app.world().resource::<SelectedTower>().entity.unwrap();
    assert_eq!(
        app.world().get::<TowerState>(preview),
        Some(&TowerState::Placing)
    );
    assert_eq!(sprite_image(&app, preview), shape_image(&app, Shape::Pill));
}

#[test]
fn placed_tower_and_the_next_preview_show_their_shape() {
    let mut app = placement_app();
    let tower = place_tower(&mut app, 1, IVec2::new(8, 9));
    // Placement replaces the whole Sprite of the preview.
    assert_eq!(sprite_image(&app, tower), shape_image(&app, Shape::Pill));

    let next_preview = app.world().resource::<SelectedTower>().entity.unwrap();
    assert_ne!(next_preview, tower);
    assert_eq!(
        sprite_image(&app, next_preview),
        shape_image(&app, Shape::Pill)
    );
}

#[test]
fn rubble_tower_keeps_its_shape() {
    let mut app = placement_app();
    app.add_systems(Update, on_tower_becomes_rubble);
    let tower = place_tower(&mut app, 1, IVec2::new(8, 9));

    *app.world_mut().get_mut::<TowerState>(tower).unwrap() = TowerState::Rubble;
    app.update();

    let sprite = app.world().get::<Sprite>(tower).unwrap();
    assert_eq!(sprite.color, RUBBLE_TOWER_COLOR);
    assert_eq!(sprite.image, shape_image(&app, Shape::Pill));
}

#[test]
fn enemy_from_blueprint_shows_its_shape() {
    let mut app = enemy_app();
    add_shapes(&mut app);
    for (name, shape) in [("Shambler", Shape::Circle), ("Runner", Shape::Arrowhead)] {
        let enemy = spawn_enemy(&mut app, name, 1);
        assert_eq!(
            sprite_image(&app, enemy),
            shape_image(&app, shape),
            "{name}"
        );
    }
}

#[test]
fn projectile_is_round_and_faces_its_flight() {
    let mut app = firing_app();
    add_shapes(&mut app);
    let tower = TowerBuilder::turret().spawn(&mut app);
    let enemy = EnemyBuilder::new()
        .health(50.0, 50.0)
        .at(Vec3::new(0.0, 100.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, enemy, 5.0);
    let projectile = app
        .world_mut()
        .query_filtered::<Entity, With<Projectile>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        sprite_image(&app, projectile),
        shape_image(&app, Shape::Circle)
    );

    app.update();
    let forward = app.world().get::<Transform>(projectile).unwrap().rotation * Vec3::X;
    assert!(
        forward.abs_diff_eq(Vec3::Y, 1e-4),
        "faces the enemy above it: {forward}"
    );
}

/// The children of `row`: its shape icon, then its text.
fn icon_and_text(app: &App, row: Entity) -> (ImageNode, String) {
    let children = app.world().get::<Children>(row).expect("row has children");
    assert_eq!(children.len(), 2, "an icon and a text");
    let icon = app
        .world()
        .get::<ImageNode>(children[0])
        .expect("icon first");
    let text = app.world().get::<Text>(children[1]).expect("then text");
    (icon.clone(), text.0.clone())
}

#[test]
fn tower_palette_shows_each_shape_next_to_its_name() {
    let mut app = ui_app();
    add_shapes(&mut app);
    let mut registry = TowerRegistry::default();
    for (name, key, shape) in [
        ("ScrapGun", KeyCode::Digit1, Shape::Square),
        ("TarPit", KeyCode::Digit2, Shape::Ring),
    ] {
        let mut blueprint = test_tower_blueprint(name, key, shape);
        blueprint.ui_color = Color::srgb(0.1, 0.2, 0.3);
        registry.blueprints.push(blueprint);
    }
    app.insert_resource(registry);
    app.world_mut()
        .run_system_once(setup_tower_palette)
        .unwrap();

    let mut rows: Vec<(usize, Entity)> = app
        .world_mut()
        .query::<(&TowerPaletteIndex, Entity)>()
        .iter(app.world())
        .map(|(index, row)| (index.0, row))
        .collect();
    rows.sort();
    assert_eq!(rows.len(), 2);
    for ((_, row), (name, shape)) in rows
        .into_iter()
        .zip([("ScrapGun", Shape::Square), ("TarPit", Shape::Ring)])
    {
        let (icon, text) = icon_and_text(&app, row);
        assert_eq!(icon.image, shape_image(&app, shape), "{name}");
        assert_eq!(icon.color, Color::srgb(0.1, 0.2, 0.3), "{name}: ui_color");
        assert!(text.contains(name), "{text:?}");
    }
}

#[test]
fn wave_preview_shows_each_shape_next_to_its_name() {
    use bevy_td_sandbox::wave::resources::WaveEnemy;

    let mut app = ui_app();
    add_shapes(&mut app);
    app.init_resource::<HudState>();
    let mut registry = EnemyRegistry::default();
    registry.blueprints.push(test_enemy_blueprint()); // A Shambler circle.
    app.insert_resource(registry);
    let mut waves = test_wave_manager();
    waves.waves.push(WaveConfig {
        enemies: vec![WaveEnemy {
            enemy_blueprint: "Shambler",
            count: 3,
        }],
        spawn_interval: 1.5,
    });
    app.insert_resource(waves);
    let panel = app
        .world_mut()
        .spawn((WavePreviewPanel, Visibility::Hidden))
        .id();

    app.world_mut()
        .run_system_once(update_wave_preview)
        .unwrap();

    let rows: Vec<Entity> = app
        .world()
        .get::<Children>(panel)
        .unwrap()
        .iter()
        .filter(|&row| app.world().get::<Children>(row).is_some())
        .collect();
    assert_eq!(rows.len(), 1, "one row for the Shamblers");
    let (icon, text) = icon_and_text(&app, rows[0]);
    assert_eq!(icon.image, shape_image(&app, Shape::Circle));
    assert_eq!(text, " 3x Shambler");
}

// ---------------------------------------------------------------------------
// ProjectileHit observers, each triggered directly (no projectile, no tower)
// ---------------------------------------------------------------------------

const TEST_TOWER: TowerId = TowerId {
    kind: "TestTower",
    serial: 1,
    cell: IVec2::ZERO,
};

fn projectile_hit(
    target: Entity,
    position: Vec3,
    damage: f32,
    aoe: Option<AoEPayload>,
) -> ProjectileHit {
    ProjectileHit {
        entity: target,
        source: DamageSource::Tower(TEST_TOWER),
        position,
        damage,
        aoe,
    }
}

/// Trigger `hit` and apply the commands its observers queued.
fn trigger_hit(app: &mut App, hit: ProjectileHit) {
    app.world_mut().trigger(hit);
    app.world_mut().flush();
}

fn hp(app: &App, enemy: Entity) -> f32 {
    app.world().get::<Health>(enemy).unwrap().current
}

fn assert_close(actual: f32, expected: f32, what: &str) {
    assert!(
        (actual - expected).abs() < 1e-3,
        "{what}: got {actual}, want {expected}"
    );
}

#[test]
fn hit_damage_applies_armor_with_a_minimum_of_one() {
    let mut app = test_app();
    app.add_observer(on_projectile_hit_damage);
    let enemy = EnemyBuilder::new()
        .health(100.0, 100.0)
        .armor(10.0)
        .with_sprite()
        .at(Vec3::ZERO)
        .spawn(&mut app);

    trigger_hit(&mut app, projectile_hit(enemy, Vec3::ZERO, 25.0, None));
    assert_close(hp(&app, enemy), 85.0, "25 - 10 armor");
    assert!(app.world().get::<DamageFlash>(enemy).is_some());

    trigger_hit(&mut app, projectile_hit(enemy, Vec3::ZERO, 5.0, None));
    assert_close(hp(&app, enemy), 84.0, "armor lets 1 through");
}

#[test]
fn hit_splash_falls_off_through_armor_and_skips_the_target() {
    let mut app = test_app();
    app.add_observer(on_projectile_hit_splash);
    let spawn = |app: &mut App, pos: Vec3, armor: Option<f32>| {
        let mut b = EnemyBuilder::new()
            .health(100.0, 100.0)
            .with_sprite()
            .at(pos);
        if let Some(a) = armor {
            b = b.armor(a);
        }
        b.spawn(app)
    };
    let target = spawn(&mut app, Vec3::ZERO, None);
    let half_way = spawn(&mut app, Vec3::new(25.0, 0.0, 0.0), Some(5.0));
    let close = spawn(&mut app, Vec3::new(0.0, 10.0, 0.0), None);
    let outside = spawn(&mut app, Vec3::new(60.0, 0.0, 0.0), None);

    let aoe = AoEPayload {
        radius: 50.0,
        damage: 40.0,
    };
    trigger_hit(
        &mut app,
        projectile_hit(target, Vec3::ZERO, 30.0, Some(aoe)),
    );

    assert_close(hp(&app, target), 100.0, "the direct target takes no splash");
    assert_close(hp(&app, half_way), 85.0, "40 * 0.5 falloff - 5 armor");
    assert_close(hp(&app, close), 68.0, "40 * 0.8 falloff");
    assert_close(hp(&app, outside), 100.0, "outside the radius");
    assert!(app.world().get::<DamageFlash>(half_way).is_some());
    assert!(app.world().get::<DamageFlash>(outside).is_none());

    // No splash without an AoE payload.
    trigger_hit(&mut app, projectile_hit(target, Vec3::ZERO, 30.0, None));
    assert_close(hp(&app, close), 68.0, "no aoe, no splash");
}

#[test]
fn hit_spawns_impact_particles_at_the_hit() {
    use bevy_td_sandbox::particles::components::ImpactParticle;

    let mut app = test_app();
    app.add_observer(on_projectile_hit_particles);
    let enemy = EnemyBuilder::new().at(Vec3::ZERO).spawn(&mut app);

    trigger_hit(
        &mut app,
        projectile_hit(enemy, Vec3::new(7.0, 3.0, 1.0), 10.0, None),
    );

    let positions: Vec<Vec2> = app
        .world_mut()
        .query_filtered::<&Transform, With<ImpactParticle>>()
        .iter(app.world())
        .map(|tf| tf.translation.truncate())
        .collect();
    assert!(!positions.is_empty(), "a hit should spawn impact particles");
    assert!(positions.iter().all(|&p| p == Vec2::new(7.0, 3.0)));
}

#[test]
fn hit_bursts_and_shakes_only_with_aoe() {
    let mut app = test_app_with_assets();
    app.init_asset::<CircleMaterial>();
    app.init_resource::<ScreenShake>();
    app.insert_resource(CircleMesh(Handle::default()));
    app.add_observer(on_projectile_hit_burst);
    let enemy = EnemyBuilder::new().at(Vec3::ZERO).spawn(&mut app);

    let bursts = |app: &mut App| {
        app.world_mut()
            .query::<&AoEBurst>()
            .iter(app.world())
            .map(|b| b.max_radius)
            .collect::<Vec<_>>()
    };

    trigger_hit(&mut app, projectile_hit(enemy, Vec3::ZERO, 10.0, None));
    assert!(bursts(&mut app).is_empty(), "no aoe, no burst");
    assert_eq!(app.world().resource::<ScreenShake>().intensity, 0.0);

    let aoe = AoEPayload {
        radius: 40.0,
        damage: 20.0,
    };
    trigger_hit(&mut app, projectile_hit(enemy, Vec3::ZERO, 10.0, Some(aoe)));
    assert_eq!(bursts(&mut app), [80.0], "one burst, twice the radius");
    assert!(app.world().resource::<ScreenShake>().intensity > 0.0);
}

// ---------------------------------------------------------------------------
// DamageDealt: one record per application, on every enemy-damage path
// ---------------------------------------------------------------------------

/// App that fires towers through `default_fire_observer` and resolves hits
/// with the projectile systems and damage observers.
fn firing_app() -> App {
    let mut app = test_app();
    app.add_observer(default_fire_observer)
        .add_observer(on_projectile_hit_damage)
        .add_observer(on_projectile_hit_splash)
        .add_systems(
            Update,
            (projectile_movement, projectile_hit_detection).chain(),
        );
    app
}

/// Make `tower` fire at `target` at full effectiveness, and spawn the
/// projectile.
fn fire(app: &mut App, tower: Entity, target: Entity, damage: f32) {
    app.world_mut().trigger(TowerWantsToFire {
        entity: tower,
        target,
        damage,
        effectiveness: 1.0,
    });
    app.world_mut().flush();
}

fn record_for(records: &[DamageDealt], target: Entity) -> DamageDealt {
    let mine: Vec<_> = records.iter().filter(|r| r.target == target).collect();
    assert_eq!(mine.len(), 1, "one record for {target}, got {records:?}");
    *mine[0]
}

#[test]
fn turret_projectile_writes_damage_dealt() {
    let mut app = firing_app();
    let id = TowerId {
        kind: "ScrapGun",
        serial: 2,
        cell: IVec2::new(4, 5),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    let enemy = EnemyBuilder::new()
        .health(12.0, 50.0)
        .armor(2.0)
        .named("Brute")
        .with_sprite()
        .at(Vec3::new(3.0, 0.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, enemy, 20.0);
    app.update();

    let records = read_messages::<DamageDealt>(&app);
    assert_eq!(records.len(), 1);
    let hit = records[0];
    assert_eq!(hit.source, DamageSource::Tower(id));
    assert_eq!(hit.target, enemy);
    assert_eq!(hit.target_kind, Some("Brute"));
    assert_close(hit.raw, 20.0, "raw");
    assert_close(hit.dealt, 12.0, "dealt: the health left");
    assert_close(hit.overkill, 6.0, "overkill: 18 after armor - 12");
}

#[test]
fn explosive_splash_writes_damage_dealt_per_enemy() {
    let mut app = firing_app();
    let id = TowerId {
        kind: "Explosive",
        serial: 1,
        cell: IVec2::new(4, 5),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    app.world_mut().entity_mut(tower).insert(AoEOnHit {
        radius: 50.0,
        damage: 40.0,
    });
    let target = EnemyBuilder::new()
        .health(100.0, 100.0)
        .named("Shambler")
        .with_sprite()
        .at(Vec3::new(3.0, 0.0, 0.0))
        .spawn(&mut app);
    let splashed = EnemyBuilder::new()
        .health(100.0, 100.0)
        .armor(5.0)
        .named("Brute")
        .with_sprite()
        .at(Vec3::new(28.0, 0.0, 0.0))
        .spawn(&mut app);
    let far = EnemyBuilder::new()
        .health(100.0, 100.0)
        .with_sprite()
        .at(Vec3::new(63.0, 0.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, target, 30.0);
    app.update();

    let records = read_messages::<DamageDealt>(&app);
    assert_eq!(records.len(), 2, "the direct hit and one splash");
    assert!(records.iter().all(|r| r.source == DamageSource::Tower(id)));
    assert!(records.iter().all(|r| r.target != far));

    let direct = record_for(&records, target);
    assert_close(direct.raw, 30.0, "direct raw");
    assert_close(direct.dealt, 30.0, "direct dealt");

    // 25 units from the hit: half of the AoE damage, then armor.
    let splash = record_for(&records, splashed);
    assert_eq!(splash.target_kind, Some("Brute"));
    assert_close(splash.raw, 20.0, "splash raw");
    assert_close(splash.dealt, 15.0, "splash dealt");
    assert_close(splash.overkill, 0.0, "splash overkill");
}

const CHAIN_LIGHTNING_ID: TowerId = TowerId {
    kind: "Chain Lightning",
    serial: 1,
    cell: IVec2::new(1, 1),
};

/// App that runs `chain_lightning_fire`, with the Chain Lightning tower
/// `CHAIN_LIGHTNING_ID` at the origin: 20 damage, 70% falloff, aimed at
/// the closest enemy.
fn chain_lightning_app() -> App {
    let mut app = test_app();
    insert_pile(&mut app, 0);
    app.add_systems(Update, chain_lightning_fire);

    let tower = TowerBuilder::new().id(CHAIN_LIGHTNING_ID).spawn(&mut app);
    app.world_mut().entity_mut(tower).insert((
        ChainLightning {
            damage: Damage(20.0),
            primary_range: Range(90.0),
            arc_range: 60.0,
            damage_falloff: 0.7,
        },
        ChainCooldown::new(2.0),
        TargetingMode::Closest,
    ));
    app
}

#[test]
fn chain_lightning_writes_damage_dealt_per_hop() {
    let mut app = chain_lightning_app();
    let first = EnemyBuilder::new()
        .health(100.0, 100.0)
        .named("Shambler")
        .with_sprite()
        .at(Vec3::new(30.0, 0.0, 0.0))
        .spawn(&mut app);
    // Chain Lightning pierces armor (#104): the armor takes nothing off.
    let second = EnemyBuilder::new()
        .health(10.0, 100.0)
        .armor(5.0)
        .named("Brute")
        .with_sprite()
        .at(Vec3::new(70.0, 0.0, 0.0))
        .spawn(&mut app);

    app.update();

    let records = read_messages::<DamageDealt>(&app);
    assert_eq!(records.len(), 2, "one record per hop");
    assert!(
        records
            .iter()
            .all(|r| r.source == DamageSource::Tower(CHAIN_LIGHTNING_ID))
    );

    let hop1 = record_for(&records, first);
    assert_eq!(hop1.target_kind, Some("Shambler"));
    assert_close(hop1.raw, 20.0, "first hop raw");
    assert_close(hop1.dealt, 20.0, "first hop dealt");

    let hop2 = record_for(&records, second);
    assert_eq!(hop2.target_kind, Some("Brute"));
    assert_close(hop2.raw, 14.0, "second hop raw: 20 * 0.7 falloff");
    assert_close(hop2.dealt, 10.0, "second hop dealt: the health left");
    assert_close(hop2.overkill, 4.0, "second hop overkill");
}

/// Chain Lightning pierces armor (#104): it's the tower that counters the
/// armored Boss. Every hop removes its full damage.
#[test]
fn chain_lightning_hops_pierce_armor() {
    let mut app = chain_lightning_app();
    // The Boss's armor takes 5 off each projectile or blast hit.
    let first = EnemyBuilder::new()
        .health(100.0, 100.0)
        .armor(5.0)
        .with_sprite()
        .at(Vec3::new(30.0, 0.0, 0.0))
        .spawn(&mut app);
    let second = EnemyBuilder::new()
        .health(100.0, 100.0)
        .armor(5.0)
        .with_sprite()
        .at(Vec3::new(70.0, 0.0, 0.0))
        .spawn(&mut app);

    app.update();

    assert_close(hp(&app, first), 80.0, "first hop: all 20 damage");
    assert_close(hp(&app, second), 86.0, "second hop: all 14 damage");
}

#[test]
fn projectile_names_its_tower_after_the_tower_is_sold() {
    let mut app = firing_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    let id = TowerId {
        kind: "Railgun",
        serial: 3,
        cell: IVec2::new(9, 4),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    let enemy = EnemyBuilder::new()
        .health(100.0, 100.0)
        .with_sprite()
        .at(Vec3::new(40.0, 0.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, enemy, 10.0);
    // Selling a tower despawns it.
    app.world_mut().despawn(tower);

    let mut records = Vec::new();
    for _ in 0..10 {
        app.update();
        records = read_messages::<DamageDealt>(&app);
        if !records.is_empty() {
            break;
        }
    }
    assert_eq!(records.len(), 1, "the projectile should land");
    assert_eq!(records[0].source, DamageSource::Tower(id));
    assert_close(hp(&app, enemy), 90.0, "the hit still deals its damage");
}

// ---------------------------------------------------------------------------
// A damaged tower's blast is weakened like its direct hit
// ---------------------------------------------------------------------------

/// Spawn the `name` blueprint (Explosive or Mortar) at the origin with
/// `hp_fraction` of its HP, let `turret_state_machine` fire it once at an
/// enemy in range, and check that the projectile's direct damage and AoE
/// damage are both scaled by `effectiveness`, and its radius is not.
fn assert_blast_scaled(name: &'static str, hp_fraction: f32, effectiveness: f32) {
    let mut app = test_app_with_assets();
    app.init_asset::<Pitch>();
    insert_pile(&mut app, 0);
    app.init_resource::<TowerRegistry>();
    app.init_resource::<PanelSections>();
    // The reload of a tower file reads the selection.
    app.init_resource::<SelectedTower>();
    // A tower's HP comes from `hp_per_cost`.
    insert_tower_rules(&mut app);
    app.add_plugins((ExplosivePlugin, MortarPlugin));
    app.add_observer(default_fire_observer);
    app.add_systems(Update, turret_state_machine);
    // Startup registers the blueprints.
    app.update();

    let spawn_fn = app
        .world()
        .resource::<TowerRegistry>()
        .blueprints
        .iter()
        .find(|b| b.name == name)
        .expect("blueprint registered")
        .spawn_fn;
    let id = TowerId {
        kind: name,
        serial: 1,
        cell: IVec2::ZERO,
    };
    let mut commands = app.world_mut().commands();
    let mut tower = commands.spawn((Tower, TowerState::Active, id, Transform::default()));
    spawn_fn(&mut tower);
    let tower = tower.id();
    app.world_mut().flush();

    let mut health = app.world_mut().get_mut::<TowerHealth>(tower).unwrap();
    health.current = health.max * hp_fraction;
    // In range, and straight ahead of the tower, so it is already aimed.
    EnemyBuilder::new()
        .health(100.0, 100.0)
        .at(Vec3::new(50.0, 0.0, 0.0))
        .spawn(&mut app);

    // Idle -> Acquiring -> Tracking -> Fire, one step per update.
    for _ in 0..3 {
        app.update();
    }

    let tower = app.world().entity(tower);
    let direct = tower.get::<Turret>().unwrap().damage.0;
    let aoe = tower.get::<AoEOnHit>().unwrap();
    let (aoe_radius, aoe_damage) = (aoe.radius, aoe.damage);
    let (shot, blast) = app
        .world_mut()
        .query::<(&Projectile, &AoEPayload)>()
        .single(app.world())
        .unwrap_or_else(|e| panic!("{name} should fire one shot with a blast: {e}"));
    let what = format!("{name} at {hp_fraction} HP");
    assert_close(
        shot.damage,
        direct * effectiveness,
        &format!("{what}: direct"),
    );
    assert_close(
        blast.damage,
        aoe_damage * effectiveness,
        &format!("{what}: blast"),
    );
    assert_eq!(blast.radius, aoe_radius, "{what}: the radius stays");
}

#[test]
fn damaged_tower_fires_a_weakened_blast() {
    for name in ["Explosive", "Mortar"] {
        assert_blast_scaled(name, 0.4, 0.75);
    }
}

#[test]
fn tower_at_full_hp_fires_a_full_blast() {
    for name in ["Explosive", "Mortar"] {
        assert_blast_scaled(name, 1.0, 1.0);
    }
}

// ---------------------------------------------------------------------------
// check_enemy_death runs after the damage systems
// ---------------------------------------------------------------------------

#[test]
fn lethal_projectile_hit_marks_enemy_dying_in_the_same_update() {
    let mut app = test_app_with_assets();
    app.init_asset::<CircleMaterial>();
    insert_pile(&mut app, 1_000);
    app.init_resource::<ScreenShake>();
    app.insert_resource(CircleMesh(Handle::default()));
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.add_plugins((EnemyPlugin, ProjectilePlugin));
    // Each update runs exactly one fixed tick (after the first update).
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));

    set_game_state(&mut app, GameState::Playing);
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();

    let pos = Vec3::new(100.0, 0.0, 1.0);
    let enemy = EnemyBuilder::new()
        .health(5.0, 50.0)
        .named("Shambler")
        .with_sprite()
        .at(pos)
        .spawn(&mut app);
    app.world_mut().spawn((
        Projectile {
            damage: 10.0,
            speed: 200.0,
            target: enemy,
            source: DamageSource::Tower(TEST_TOWER),
        },
        Transform::from_translation(pos),
    ));

    app.update();

    assert!(
        app.world().get::<Enemy>(enemy).is_none(),
        "a lethal hit should mark the enemy dying in the same update"
    );
    assert!(app.world().get::<DeathAnimation>(enemy).is_some());
}

// ---------------------------------------------------------------------------
// EnemyKilled: the hit that takes the last health gets the kill
// ---------------------------------------------------------------------------

/// `firing_app` plus the death check, after hit detection as in the game.
fn kill_app() -> App {
    let mut app = firing_app();
    app.add_systems(Update, check_enemy_death.after(projectile_hit_detection));
    app
}

/// A `ProjectileHit` on `target` at the origin, from `source`.
fn hit_from(source: DamageSource, target: Entity, damage: f32) -> ProjectileHit {
    ProjectileHit {
        source,
        ..projectile_hit(target, Vec3::ZERO, damage, None)
    }
}

#[test]
fn projectile_kill_writes_enemy_killed() {
    let mut app = kill_app();
    let id = TowerId {
        kind: "ScrapGun",
        serial: 2,
        cell: IVec2::new(4, 5),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    let enemy = EnemyBuilder::new()
        .health(12.0, 50.0)
        .named("Runner")
        .with_sprite()
        .at(Vec3::new(3.0, 0.0, 0.0))
        .spawn(&mut app);
    // Its drop is its loot plus the scrap it stole.
    app.world_mut()
        .entity_mut(enemy)
        .insert((LootValue(8), StolenScrap(3)));

    fire(&mut app, tower, enemy, 20.0);
    app.update();

    let kills = read_messages::<EnemyKilled>(&app);
    assert_eq!(kills.len(), 1, "{kills:?}");
    let kill = &kills[0];
    assert_eq!(kill.enemy, enemy);
    assert_eq!(kill.kind, Some("Runner"));
    assert_eq!(kill.killer, Some(DamageSource::Tower(id)));
    assert_eq!(kill.loot, 11);
}

#[test]
fn a_hit_after_the_lethal_one_does_not_take_the_kill() {
    let mut app = test_app();
    app.add_observer(on_projectile_hit_damage)
        .add_systems(Update, check_enemy_death);
    let a = DamageSource::Tower(TowerId {
        kind: "Railgun",
        serial: 1,
        cell: IVec2::new(2, 2),
    });
    let b = DamageSource::Tower(TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(6, 2),
    });
    let enemy = EnemyBuilder::new()
        .health(10.0, 50.0)
        .named("Shambler")
        .with_sprite()
        .at(Vec3::ZERO)
        .spawn(&mut app);

    // A takes the enemy to 0 HP, and B hits it again before the death check.
    trigger_hit(&mut app, hit_from(a, enemy, 15.0));
    trigger_hit(&mut app, hit_from(b, enemy, 15.0));
    app.update();

    let hits = read_messages::<DamageDealt>(&app);
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[1].source, b);
    assert_close(hits[1].dealt, 0.0, "B's hit on an enemy at 0 HP");

    let kills = read_messages::<EnemyKilled>(&app);
    assert_eq!(kills.len(), 1, "{kills:?}");
    assert_eq!(kills[0].killer, Some(a));
}

#[test]
fn radioactive_terrain_gets_the_kill_it_finishes() {
    let mut app = test_app();
    let config = test_grid_config();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        250,
    )));
    let mut terrain_map = TerrainMap::default();
    terrain_map
        .cells
        .insert(IVec2::new(5, 5), Terrain::Radioactive);
    let world_pos = grid_to_world_cfg(UVec3::new(5, 5, 0), &config);
    app.insert_resource(config);
    app.insert_resource(terrain_map);
    app.add_observer(on_projectile_hit_damage).add_systems(
        Update,
        (apply_radioactive_damage, check_enemy_death).chain(),
    );

    let enemy = EnemyBuilder::new()
        .health(10.0, 50.0)
        .named("Runner")
        .with_sprite()
        .at(world_pos.extend(0.0))
        .spawn(&mut app);
    let tower = DamageSource::Tower(TEST_TOWER);
    trigger_hit(&mut app, hit_from(tower, enemy, 9.0));

    // The first update has no time delta: the tower's hit left 1 HP.
    app.update();
    assert!(read_messages::<EnemyKilled>(&app).is_empty());
    assert_close(hp(&app, enemy), 1.0, "after the tower's hit");
    // The second ticks 0.25 s of radiation, more than the 1 HP left.
    app.update();
    assert_close(hp(&app, enemy), 1.0 - RADIOACTIVE_DPS * 0.25, "radiation");

    let kills = read_messages::<EnemyKilled>(&app);
    assert_eq!(kills.len(), 1, "{kills:?}");
    assert_eq!(kills[0].enemy, enemy);
    assert_eq!(
        kills[0].killer,
        Some(DamageSource::Terrain(Terrain::Radioactive))
    );
    // The radiation took only the last 1 HP of 10, so its share is 0.1.
    let shares = &kills[0].shares;
    assert_eq!(shares.len(), 2, "{shares:?}");
    assert_eq!(shares[0].0, tower);
    assert_close(shares[0].1, 0.9, "the tower's share");
    assert_eq!(shares[1].0, DamageSource::Terrain(Terrain::Radioactive));
    assert_close(shares[1].1, 0.1, "the radiation's share");
}

#[test]
fn a_sold_towers_projectile_still_gets_the_kill() {
    let mut app = kill_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    let id = TowerId {
        kind: "Railgun",
        serial: 3,
        cell: IVec2::new(9, 4),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    let enemy = EnemyBuilder::new()
        .health(10.0, 100.0)
        .with_sprite()
        .at(Vec3::new(40.0, 0.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, enemy, 10.0);
    // Selling a tower despawns it.
    app.world_mut().despawn(tower);

    let mut kills = Vec::new();
    for _ in 0..10 {
        app.update();
        kills = read_messages::<EnemyKilled>(&app);
        if !kills.is_empty() {
            break;
        }
    }
    assert_eq!(kills.len(), 1, "the projectile should kill the enemy");
    assert_eq!(kills[0].killer, Some(DamageSource::Tower(id)));
}

// ---------------------------------------------------------------------------
// ScrapCollected: who picked up a drop, and who made the kill
// ---------------------------------------------------------------------------

/// App where a hit kills an enemy, it drops scrap, and collectors pick the
/// drop up, at 0.1 s per update.
fn pickup_app() -> App {
    let mut app = test_app();
    insert_pile(&mut app, 0);
    app.insert_resource(make_test_stats());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    app.add_observer(on_projectile_hit_damage)
        .add_observer(on_enemy_died_spawn_drop)
        .add_systems(Update, (check_enemy_death, scrap_magnet_collect).chain());
    app
}

/// Kill an enemy worth 10 scrap at the origin with a hit from `killer`,
/// and return the `ScrapCollected` records once its drop is picked up.
fn collect_drop_of_kill(app: &mut App, killer: DamageSource) -> Vec<ScrapCollected> {
    let enemy = EnemyBuilder::new()
        .health(5.0, 50.0)
        .with_sprite()
        .at(Vec3::ZERO)
        .spawn(app);
    app.world_mut().entity_mut(enemy).insert(LootValue(10));
    trigger_hit(app, hit_from(killer, enemy, 10.0));

    for _ in 0..20 {
        app.update();
        let records = read_messages::<ScrapCollected>(app);
        if !records.is_empty() {
            return records;
        }
    }
    panic!("the drop should be collected");
}

#[test]
fn the_pile_collecting_a_drop_writes_scrap_collected() {
    let mut app = pickup_app();
    // The pile's collector, as `init_pile` spawns it: no tower, no id.
    app.world_mut().spawn((
        ScrapCollector {
            range: PILE_COLLECTOR_RANGE,
        },
        Transform::default(),
    ));
    let killer = DamageSource::Tower(TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(3, 3),
    });

    let records = collect_drop_of_kill(&mut app, killer);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].collector, Collector::Pile);
    assert_eq!(records[0].amount, 10);
    assert_eq!(records[0].dropped_by, Some(killer));
    assert_eq!(app.world().resource::<PileScrap>().amount, 10);
    assert_eq!(app.world().resource::<RunStats>().scrap_collected, 10);
}

#[test]
fn a_tower_collecting_a_drop_writes_its_id() {
    let mut app = pickup_app();
    let magnet = TowerId {
        kind: "Magnet",
        serial: 1,
        cell: IVec2::new(20, 16),
    };
    let tower = TowerBuilder::new().id(magnet).spawn(&mut app);
    app.world_mut().entity_mut(tower).insert(ScrapCollector {
        range: magnet_file().range,
    });
    // Another tower made the kill, and the drop still credits it.
    let killer = DamageSource::Tower(TowerId {
        kind: "Railgun",
        serial: 2,
        cell: IVec2::new(9, 4),
    });

    let records = collect_drop_of_kill(&mut app, killer);
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(records[0].collector, Collector::Tower(magnet));
    assert_eq!(records[0].amount, 10);
    assert_eq!(records[0].dropped_by, Some(killer));
    assert_eq!(app.world().resource::<PileScrap>().amount, 10);
    assert_eq!(app.world().resource::<RunStats>().scrap_collected, 10);
}

// ---------------------------------------------------------------------------
// ScrapStolen: one record per thief at the pile, 0 from an empty pile
// ---------------------------------------------------------------------------

#[test]
fn reaching_the_pile_writes_scrap_stolen() {
    let mut app = test_app();
    insert_pile(&mut app, 20);
    app.add_systems(Update, enemy_reached_pile);
    // A thief with no path left has reached the pile.
    let thief = |app: &mut App, name: &'static str| {
        let enemy = EnemyBuilder::new()
            .agent_pos(UVec3::new(20, 16, 0))
            .named(name)
            .spawn(app);
        app.world_mut()
            .entity_mut(enemy)
            .insert((StealsScrap, LootValue(30)));
        enemy
    };

    // It can carry 30, and the pile has 20: it takes all of it.
    let brute = thief(&mut app, "Brute");
    app.update();
    let stolen = take_messages::<ScrapStolen>(&mut app);
    assert_eq!(stolen.len(), 1, "{stolen:?}");
    assert_eq!(stolen[0].enemy, brute);
    assert_eq!(stolen[0].kind, Some("Brute"));
    assert_eq!(stolen[0].amount, 20);
    assert_eq!(app.world().resource::<PileScrap>().amount, 0);
    assert_eq!(app.world().get::<StolenScrap>(brute).map(|s| s.0), Some(20));

    // The next thief finds the pile empty. The first one, fleeing now,
    // writes no second record.
    let runner = thief(&mut app, "Runner");
    app.update();
    let stolen = take_messages::<ScrapStolen>(&mut app);
    assert_eq!(stolen.len(), 1, "{stolen:?}");
    assert_eq!(stolen[0].enemy, runner);
    assert_eq!(stolen[0].kind, Some("Runner"));
    assert_eq!(stolen[0].amount, 0);
    assert!(app.world().get::<StolenScrap>(runner).is_none());
}

// ---------------------------------------------------------------------------
// TowerDamaged: each Brute attack, until the tower is rubble
// ---------------------------------------------------------------------------

/// Finish the attack cooldown of `attacker`, run one update, and return the
/// `TowerDamaged` records written.
fn attack_now(app: &mut App, attacker: Entity) -> Vec<TowerDamaged> {
    app.world_mut()
        .get_mut::<AttacksTowers>(attacker)
        .unwrap()
        .cooldown
        .tick(Duration::from_secs(60));
    app.update();
    take_messages::<TowerDamaged>(app)
}

#[test]
fn brute_attacks_write_tower_damaged() {
    let mut app = test_app();
    app.add_systems(Update, attacks_towers_system);
    let id = TowerId {
        kind: "ScrapGun",
        serial: 4,
        cell: IVec2::new(7, 7),
    };
    let tower = TowerBuilder::new().id(id).spawn(&mut app);
    app.world_mut().entity_mut(tower).insert((
        BlocksNav,
        TowerHealth {
            current: 50.0,
            max: 50.0,
        },
        TowerColor(Color::WHITE),
        UpgradeTrack::<Primary>::default(),
        Sprite::default(),
    ));
    let brute = EnemyBuilder::new()
        .named("Brute")
        .at(Vec3::new(20.0, 0.0, 0.0))
        .spawn(&mut app);
    app.world_mut().entity_mut(brute).insert(AttacksTowers {
        cooldown: Timer::from_seconds(1.0, TimerMode::Once),
        damage: 20.0,
        range: 30.0,
    });

    // 50 HP: two full hits, then one that takes the 10 left.
    for (dealt, destroyed) in [(20.0, false), (20.0, false), (10.0, true)] {
        let records = attack_now(&mut app, brute);
        assert_eq!(records.len(), 1, "{records:?}");
        let hit = records[0];
        assert_eq!(hit.tower, id);
        assert_eq!(hit.attacker, brute);
        assert_eq!(hit.attacker_kind, Some("Brute"));
        assert_close(hit.raw, 20.0, "raw");
        assert_close(hit.dealt, dealt, "dealt");
        assert_eq!(hit.destroyed, destroyed, "destroyed after {dealt} dealt");
    }
    assert_eq!(
        app.world().get::<TowerState>(tower),
        Some(&TowerState::Rubble)
    );

    // Rubble is no target: no attack, no record.
    assert!(attack_now(&mut app, brute).is_empty());
}

// ---------------------------------------------------------------------------
// Raiders hunt towers (#82)
// ---------------------------------------------------------------------------

/// An app on an open 40x32 nav grid with bevy_northstar and the pile at
/// its center, that runs the Raider's hunt: `hunt_towers` and its
/// `GridChanged` observer. `hunt_towers` runs in `Update`: `FixedUpdate`
/// doesn't accumulate enough time between updates in tests. Nothing moves
/// the enemies (`enemy_movement` uses real time), so a test places them.
fn raider_app() -> App {
    let mut app = test_app();
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());
    insert_pile(&mut app, 200);
    spawn_test_grid(&mut app, 40, 32);
    app.add_systems(Update, hunt_towers);
    app.add_observer(retarget_on_grid_change);
    app
}

fn cell(x: u32, y: u32) -> UVec3 {
    UVec3::new(x, y, 0)
}

fn cell_center(cell: UVec3) -> Vec3 {
    grid_to_world_cfg(cell, &test_grid_config()).extend(1.0)
}

/// Spawns a Raider on `cell` with the first route of a spawn: to the pile.
fn spawn_raider(app: &mut App, cell: UVec3) -> Entity {
    let grid = app
        .world_mut()
        .query_filtered::<Entity, With<OrdinalGrid>>()
        .single(app.world())
        .unwrap();
    let pile = app.world().resource::<PileState>().center;
    EnemyBuilder::new()
        .raider()
        .agent_pos(cell)
        .at(cell_center(cell))
        .on_grid(grid)
        .pathfind_to(pile)
        .spawn(app)
}

/// Spawns an operational, path-blocking tower with `hp` on `cell`, and
/// makes its cell impassable, as a placement does.
fn spawn_prey(app: &mut App, cell: UVec3, hp: f32) -> Entity {
    let at = cell.truncate().as_ivec2();
    let tower = TowerBuilder::new()
        .at(cell_center(cell).with_z(0.5))
        .id(TowerId {
            kind: "ScrapGun",
            serial: 1,
            cell: at,
        })
        .spawn(app);
    app.world_mut().entity_mut(tower).insert((
        BlocksNav,
        GridCell { coord: at },
        TowerHealth {
            current: hp,
            max: hp,
        },
        TowerColor(Color::WHITE),
        UpgradeTrack::<Primary>::default(),
        Sprite::default(),
    ));
    set_nav(app, at, Nav::Impassable);
    tower
}

fn block(app: &mut App, cells: impl IntoIterator<Item = UVec3>) {
    for cell in cells {
        set_nav(app, cell.truncate().as_ivec2(), Nav::Impassable);
    }
}

/// Lets the hunt choose and bevy_northstar find the path.
fn settle(app: &mut App) {
    for _ in 0..5 {
        app.update();
    }
}

fn target_of(app: &App, raider: Entity) -> Option<Entity> {
    app.world().get::<RaiderTarget>(raider).unwrap().0
}

fn goal_of(app: &App, raider: Entity) -> UVec3 {
    app.world()
        .get::<Pathfind>(raider)
        .expect("the Raider has a Pathfind")
        .goal
}

/// The cells the Raider will walk: its `NextPos`, then its `Path`.
fn route_of(app: &App, raider: Entity) -> Vec<UVec3> {
    let raider = app.world().entity(raider);
    let next = raider.get::<NextPos>().map(|next| next.0);
    let path = raider.get::<Path>().map_or(&[][..], |path| path.path());
    next.into_iter().chain(path.iter().copied()).collect()
}

/// Asserts that the Raider walks to a passable side cell of `tower_cell`,
/// with a path from bevy_northstar, and returns that cell.
fn assert_walks_beside(app: &mut App, raider: Entity, tower_cell: UVec3) -> UVec3 {
    let goal = goal_of(app, raider);
    assert!(
        side_cells(tower_cell).any(|side| side == goal),
        "{goal} is beside {tower_cell}"
    );
    assert!(matches!(
        nav_at(app, goal.truncate().as_ivec2()),
        Some(Nav::Passable(_))
    ));
    let route = route_of(app, raider);
    assert_eq!(route.last(), Some(&goal), "route {route:?}");
    assert!(!app.world().entity(raider).contains::<Engaged>());
    goal
}

#[test]
fn raider_walks_beside_the_nearest_tower() {
    let mut app = raider_app();
    let near = spawn_prey(&mut app, cell(10, 8), 100.0);
    spawn_prey(&mut app, cell(30, 25), 100.0);
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);

    assert_eq!(target_of(&app, raider), Some(near));
    let goal = assert_walks_beside(&mut app, raider, cell(10, 8));
    assert_eq!(goal, cell(9, 8), "the side cell nearest the Raider");
}

#[test]
fn raider_beside_its_target_is_engaged_and_hits_it() {
    let mut app = raider_app();
    app.add_systems(Update, attacks_towers_system);
    let tower = spawn_prey(&mut app, cell(10, 8), 100.0);
    let raider = spawn_raider(&mut app, cell(9, 8));
    app.update();

    assert_eq!(target_of(&app, raider), Some(tower));
    let engaged = |app: &App| {
        let raider = app.world().entity(raider);
        raider.contains::<Engaged>()
            && !raider.contains::<Pathfind>()
            && !raider.contains::<Path>()
            && !raider.contains::<NextPos>()
    };
    assert!(engaged(&app), "Engaged, with no Pathfind, Path or NextPos");

    let damage = app.world().get::<AttacksTowers>(raider).unwrap().damage;
    let hits = attack_now(&mut app, raider);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].attacker_kind, Some("Raider"));
    let health = app.world().get::<TowerHealth>(tower).unwrap();
    assert_close(health.current, 100.0 - damage, "tower HP");
    assert!(engaged(&app), "still Engaged after its hit");
}

#[test]
fn raider_moves_on_when_its_target_becomes_rubble() {
    let mut app = raider_app();
    app.add_systems(Update, attacks_towers_system);
    let first = spawn_prey(&mut app, cell(10, 8), 10.0);
    let next = spawn_prey(&mut app, cell(14, 12), 100.0);
    spawn_prey(&mut app, cell(30, 25), 100.0);
    let raider = spawn_raider(&mut app, cell(9, 8));
    app.update();
    assert_eq!(target_of(&app, raider), Some(first));

    let hits = attack_now(&mut app, raider);
    assert!(hits[0].destroyed, "{hits:?}");
    assert_eq!(
        app.world().get::<TowerState>(first),
        Some(&TowerState::Rubble)
    );
    settle(&mut app);

    assert_eq!(target_of(&app, raider), Some(next));
    assert_walks_beside(&mut app, raider, cell(14, 12));
}

#[test]
fn raider_finds_a_new_path_when_a_tower_is_placed_on_its_route() {
    let mut app = raider_app();
    // A wall the Raider walks around, over its top end.
    block(&mut app, (0..=14).map(|y| cell(4, y)));
    let target = spawn_prey(&mut app, cell(7, 8), 100.0);
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);
    assert_walks_beside(&mut app, raider, cell(7, 8));
    let gap = cell(4, 15);
    assert!(route_of(&app, raider).contains(&gap), "it walks the gap");

    // A tower in the gap, farther from the Raider than its target.
    spawn_prey(&mut app, gap, 100.0);
    app.world_mut().trigger(GridChanged);
    settle(&mut app);

    assert_eq!(target_of(&app, raider), Some(target));
    assert_walks_beside(&mut app, raider, cell(7, 8));
    let route = route_of(&app, raider);
    assert!(!route.contains(&gap), "the new route {route:?} avoids it");
}

#[test]
fn raider_targets_a_nearer_tower_placed_on_the_grid() {
    let mut app = raider_app();
    let far = spawn_prey(&mut app, cell(15, 8), 100.0);
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);
    assert_eq!(target_of(&app, raider), Some(far));

    let near = spawn_prey(&mut app, cell(5, 9), 100.0);
    app.world_mut().trigger(GridChanged);
    settle(&mut app);

    assert_eq!(target_of(&app, raider), Some(near));
    let goal = assert_walks_beside(&mut app, raider, cell(5, 9));
    assert_eq!(goal, cell(4, 9));
}

#[test]
fn raider_skips_a_tower_it_cannot_reach() {
    let mut app = raider_app();
    // The nearest tower has no passable side cell.
    spawn_prey(&mut app, cell(6, 8), 100.0);
    block(&mut app, side_cells(cell(6, 8)));
    // The next one has passable side cells inside a closed ring.
    spawn_prey(&mut app, cell(8, 20), 100.0);
    block(
        &mut app,
        (6..=10)
            .flat_map(|x| (18..=22).map(move |y| cell(x, y)))
            .filter(|c| c.x == 6 || c.x == 10 || c.y == 18 || c.y == 22),
    );
    let open = spawn_prey(&mut app, cell(16, 4), 100.0);
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);

    assert_eq!(target_of(&app, raider), Some(open));
    assert_walks_beside(&mut app, raider, cell(16, 4));
}

#[test]
fn raider_with_no_reachable_tower_steals_scrap() {
    let mut app = raider_app();
    let rubble = spawn_prey(&mut app, cell(5, 8), 100.0);
    *app.world_mut().get_mut::<TowerState>(rubble).unwrap() = TowerState::Rubble;
    spawn_prey(&mut app, cell(10, 20), 100.0);
    block(&mut app, side_cells(cell(10, 20)));
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);

    let entity = app.world().entity(raider);
    assert!(entity.contains::<StealsScrap>());
    assert_eq!(entity.get::<EnemyState>(), Some(&EnemyState::Approaching));
    assert!(!entity.contains::<Engaged>());
    assert_eq!(target_of(&app, raider), None);
    let goal = goal_of(&app, raider);
    assert!(
        app.world().resource::<PileState>().cells.contains(&goal),
        "{goal} is a pile cell"
    );
}

/// The game's enemy systems (the Raider's with them) and bevy_northstar,
/// in Defending, on an open 40x32 grid with the pile at its center and
/// every border cell an edge to flee to. Each update runs one fixed tick.
fn raid_app() -> App {
    let mut app = test_app_with_assets();
    app.init_asset::<CircleMaterial>();
    insert_pile(&mut app, 1_000);
    let config = test_grid_config();
    let edges = (0..config.width)
        .flat_map(|x| (0..config.height).map(move |y| cell(x, y)))
        .filter(|c| c.x == 0 || c.y == 0 || c.x == config.width - 1 || c.y == config.height - 1)
        .collect();
    app.insert_resource(EdgeCells(edges));
    app.init_resource::<ScreenShake>();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.add_plugins((
        EnemyPlugin,
        NorthstarPlugin::<OrdinalNeighborhood>::default(),
    ));
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    spawn_test_grid(&mut app, config.width, config.height);
    set_game_state(&mut app, GameState::Playing);
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();
    app
}

/// Updates `app` until `done`. Panics after `max` updates, naming `what`.
fn tick_until(app: &mut App, max: u32, what: &str, done: impl Fn(&App) -> bool) {
    for _ in 0..max {
        if done(app) {
            return;
        }
        app.update();
    }
    panic!("{what}: not after {max} ticks");
}

/// End to end, with movement: the Raider hunts each tower down, then steals
/// scrap and escapes, so it never stalls a wave.
#[test]
fn raider_wrecks_each_tower_then_steals_and_escapes() {
    let mut app = raid_app();
    // Two hits each.
    let first = spawn_prey(&mut app, cell(8, 4), 40.0);
    let second = spawn_prey(&mut app, cell(14, 4), 40.0);
    let raider = spawn_enemy(&mut app, "Raider", 1);
    let state = |app: &App, tower: Entity| *app.world().get::<TowerState>(tower).unwrap();
    let engaged = |app: &App| app.world().entity(raider).contains::<Engaged>();

    // It walks to the nearer tower, stops beside it, and wrecks it.
    tick_until(&mut app, 1_000, "it reaches the first tower", engaged);
    assert_eq!(target_of(&app, raider), Some(first));
    tick_until(&mut app, 1_000, "the first tower is rubble", |app| {
        state(app, first) == TowerState::Rubble
    });
    assert_eq!(state(&app, second), TowerState::Active);

    // Then the next one.
    tick_until(&mut app, 10, "it moves on", |app| {
        target_of(app, raider) == Some(second)
    });
    tick_until(&mut app, 1_000, "it reaches the second tower", engaged);
    tick_until(&mut app, 1_000, "the second tower is rubble", |app| {
        state(app, second) == TowerState::Rubble
    });

    tick_until(&mut app, 10, "it gives up hunting", |app| {
        app.world().entity(raider).contains::<StealsScrap>()
    });
    assert!(!app.world().entity(raider).contains::<Engaged>());

    tick_until(&mut app, 3_000, "it steals and escapes", |app| {
        app.world().get::<Enemy>(raider).is_none()
    });
    let entity = app.world().entity(raider);
    assert_eq!(entity.get::<EnemyState>(), Some(&EnemyState::Fleeing));
    assert!(
        entity.get::<Health>().unwrap().current > 0.0,
        "it escaped alive"
    );
}

#[test]
fn raider_chooses_again_when_its_path_fails() {
    let mut app = raider_app();
    spawn_prey(&mut app, cell(10, 8), 100.0);
    let raider = spawn_raider(&mut app, cell(0, 8));
    settle(&mut app);
    assert_eq!(goal_of(&app, raider), cell(9, 8));

    // The grid changed between its choice and bevy_northstar's pathfind.
    block(&mut app, [cell(9, 8)]);
    app.world_mut().entity_mut(raider).insert(PathfindingFailed);
    settle(&mut app);

    assert!(!app.world().entity(raider).contains::<PathfindingFailed>());
    let goal = assert_walks_beside(&mut app, raider, cell(10, 8));
    assert_ne!(goal, cell(9, 8));
}

// ---------------------------------------------------------------------------
// TowerPlaced and TowerSold: the start and the end of a tower's record
// ---------------------------------------------------------------------------

/// `placement_app` that also sells towers on a right click, with a window
/// and a 2D camera at the origin to read the cursor through.
fn sell_app() -> App {
    let mut app = placement_app();
    insert_tower_rules(&mut app);
    app.init_resource::<InspectedTower>();
    app.insert_resource(make_test_stats());
    app.add_systems(Update, sell_tower.run_if(in_state(GameState::Playing)));

    // No renderer computes the camera's values, so set them as it would.
    let window = Window::default();
    let mut projection = OrthographicProjection::default_2d();
    projection.update(window.width(), window.height());
    let camera = Camera {
        computed: ComputedCameraValues {
            clip_from_view: projection.get_clip_from_view(),
            target_info: Some(RenderTargetInfo {
                physical_size: window.physical_size(),
                scale_factor: window.scale_factor(),
            }),
            ..default()
        },
        ..default()
    };
    app.world_mut().spawn((camera, GlobalTransform::IDENTITY));
    app.world_mut().spawn(window);
    app
}

/// Right-click the center of `cell`.
fn right_click(app: &mut App, cell: IVec2) {
    let pos = grid_to_world_cfg(
        UVec3::new(cell.x as u32, cell.y as u32, 0),
        &test_grid_config(),
    );
    let world = app.world_mut();
    let cursor = {
        let (camera, camera_tf) = world
            .query::<(&Camera, &GlobalTransform)>()
            .single(world)
            .unwrap();
        camera
            .world_to_viewport(camera_tf, pos.extend(0.0))
            .unwrap()
    };
    world
        .query::<&mut Window>()
        .single_mut(world)
        .unwrap()
        .set_cursor_position(Some(cursor));

    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app.update();
    let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
    mouse.release(MouseButton::Right);
    mouse.clear();
}

#[test]
fn placing_and_selling_a_tower_write_tower_placed_and_tower_sold() {
    let mut app = sell_app();
    let cell = IVec2::new(2, 3);
    let tower = place_tower(&mut app, 0, cell);
    let id = tower_id(&app, tower).unwrap();

    let placed = take_messages::<TowerPlaced>(&mut app);
    assert_eq!(placed.len(), 1, "{placed:?}");
    assert_eq!(placed[0].tower, id);
    assert_eq!(placed[0].cost, 10);

    right_click(&mut app, cell);
    assert!(
        app.world().get_entity(tower).is_err(),
        "the right click should sell the tower"
    );
    let sold = take_messages::<TowerSold>(&mut app);
    assert_eq!(sold.len(), 1, "{sold:?}");
    assert_eq!(sold[0].tower, id);
    assert_eq!(sold[0].refund, 6, "60% of the cost of 10");

    assert_eq!(app.world().resource::<PileScrap>().amount, 10_000 - 10 + 6);
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.towers_placed, 1);
    assert_eq!(stats.scrap_spent, 10);
    assert_eq!(stats.towers_sold, 1);
    assert_eq!(stats.scrap_refunded, 6);
}

#[test]
fn selling_rubble_writes_tower_sold() {
    let mut app = sell_app();
    let cell = IVec2::new(8, 9);
    let tower = place_tower(&mut app, 1, cell);
    let id = tower_id(&app, tower).unwrap();
    *app.world_mut().get_mut::<TowerState>(tower).unwrap() = TowerState::Rubble;

    right_click(&mut app, cell);
    let sold = take_messages::<TowerSold>(&mut app);
    assert_eq!(sold.len(), 1, "{sold:?}");
    assert_eq!(sold[0].tower, id);
    assert_eq!(sold[0].refund, 6);
}

// ---------------------------------------------------------------------------
// TowerRecords: what each placed tower did (#93)
// ---------------------------------------------------------------------------

#[test]
fn a_placement_starts_the_towers_record_with_its_cost() {
    let mut app = placement_app();
    add_tower_records(&mut app);

    let tower = place_tower(&mut app, 0, IVec2::new(2, 3));

    let id = tower_id(&app, tower).unwrap();
    let record = tower_record(&app, &id);
    assert_eq!(record.id.to_string(), "ScrapGun #1 (2, 3)");
    assert_eq!(record.invested, TEST_TOWER_COST);
    assert_eq!(record.cost(), TEST_TOWER_COST);
    assert_eq!(record.status, TowerStatus::Active);
}

/// Places a tower for 100, then pays two `K` upgrades of it, with `K`'s
/// tables from `tuning`. The record's cost holds the placement and both
/// upgrades, as the tower's `TowerCost` does, and the run's stats count
/// both upgrades.
fn assert_upgrades_add_to_the_cost<K: UpgradeKind>(tuning: K::Tuning) {
    let mut app = test_app();
    app.insert_resource(tuning);
    insert_pile(&mut app, 10_000);
    add_tower_records(&mut app);
    app.insert_resource(make_test_stats());
    app.init_resource::<ButtonInput<KeyCode>>();
    app.add_message::<UpgradeApplied<K>>();
    let id = TowerId {
        kind: "Mortar",
        serial: 1,
        cell: IVec2::new(4, 4),
    };
    let tower = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Active,
            id,
            UpgradeTrack::<K>::default(),
            TowerCost(100),
            BaseCost(100),
            Transform::default(),
        ))
        .id();
    app.insert_resource(InspectedTower(Some(tower)));
    app.add_systems(Update, apply_track_upgrade::<K>);
    app.world_mut().write_message(TowerPlaced {
        tower: id,
        cost: 100,
    });
    app.update();

    press_key(&mut app, K::KEY);
    press_key(&mut app, K::KEY);

    assert_eq!(component::<UpgradeTrack<K>>(&app, tower).tier, 2);
    let tuning = app.world().resource::<K::Tuning>();
    let upgrades = K::cost(tuning, None, 0, 100) + K::cost(tuning, None, 1, 100);
    let record = tower_record(&app, &id);
    assert_eq!(record.invested, 100 + upgrades, "{} upgrades", K::LABEL);
    assert_eq!(record.invested, component::<TowerCost>(&app, tower).0);
    assert_eq!(record.cost(), 100 + upgrades);
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.upgrades, 2);
    assert_eq!(stats.scrap_spent, upgrades);
}

#[test]
fn primary_upgrades_add_to_the_towers_cost() {
    assert_upgrades_add_to_the_cost::<Primary>(tower_type_rules());
}

#[test]
fn pickup_upgrades_add_to_the_towers_cost() {
    assert_upgrades_add_to_the_cost::<Pickup>(tower_type_rules());
}

#[test]
fn mortar_reload_upgrades_add_to_the_towers_cost() {
    assert_upgrades_add_to_the_cost::<ReloadKind>(Tuned(mortar_file()));
}

#[test]
fn repairs_add_to_the_towers_cost() {
    let mut app = test_app();
    insert_tower_rules(&mut app);
    insert_pile(&mut app, 10_000);
    add_tower_records(&mut app);
    app.insert_resource(make_test_stats());
    app.init_resource::<ButtonInput<KeyCode>>();
    let id = TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(4, 4),
    };
    let tower = app
        .world_mut()
        .spawn((
            Tower,
            TowerState::Active,
            id,
            TowerHealth {
                current: 10.0,
                max: 300.0,
            },
            TowerCost(100),
            BaseCost(100),
            TowerColor(Color::WHITE),
            UpgradeTrack::<Primary>::default(),
            Sprite::default(),
            Transform::default(),
        ))
        .id();
    app.insert_resource(InspectedTower(Some(tower)));
    app.add_systems(Update, apply_repair);
    app.world_mut().write_message(TowerPlaced {
        tower: id,
        cost: 100,
    });
    app.update();

    // Damaged, then rubble: a rubble repair costs more.
    press_key(&mut app, KeyCode::KeyR);
    let mut entity = app.world_mut().entity_mut(tower);
    entity.get_mut::<TowerHealth>().unwrap().current = 0.0;
    *entity.get_mut::<TowerState>().unwrap() = TowerState::Rubble;
    press_key(&mut app, KeyCode::KeyR);

    assert_eq!(component::<TowerState>(&app, tower), &TowerState::Active);
    let rules = tower_rules();
    let damaged = (100.0 * rules.repair_cost_frac) as u32;
    let rubble = (100.0 * rules.repair_rubble_cost_frac) as u32;
    let record = tower_record(&app, &id);
    assert_eq!(record.repairs_spent, damaged + rubble);
    assert_eq!(record.repairs, 2, "a damaged tower's repair and rubble's");
    assert_eq!(record.invested, 100, "repairs are not in TowerCost");
    assert_eq!(record.cost(), 100 + damaged + rubble);
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.repairs, 2, "a damaged tower's repair and rubble's");
    assert_eq!(stats.scrap_spent, damaged + rubble);
}

#[test]
fn a_sold_tower_keeps_its_record_with_the_refund_in_its_return() {
    let mut app = sell_app();
    add_tower_records(&mut app);
    let cell = IVec2::new(2, 3);
    let tower = place_tower(&mut app, 0, cell);
    let id = tower_id(&app, tower).unwrap();

    right_click(&mut app, cell);

    assert!(app.world().get_entity(tower).is_err(), "the tower is sold");
    let record = tower_record(&app, &id);
    assert_eq!(record.status, TowerStatus::Sold);
    assert_eq!(record.refund, 6, "60% of the cost of 10");
    assert_eq!(record.total_return(), 6);
    assert_eq!(record.net(), 6 - 10);
}

#[test]
fn a_scrap_guns_projectile_kill_shows_in_its_record() {
    let mut app = kill_app();
    add_tower_records(&mut app);
    let id = TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(4, 5),
    };
    let tower = TowerBuilder::turret().id(id).spawn(&mut app);
    app.world_mut().write_message(TowerPlaced {
        tower: id,
        cost: 50,
    });
    let enemy = EnemyBuilder::new()
        .health(12.0, 50.0)
        .named("Runner")
        .with_sprite()
        .at(Vec3::new(3.0, 0.0, 0.0))
        .spawn(&mut app);

    fire(&mut app, tower, enemy, 20.0);
    app.update();

    let record = tower_record(&app, &id);
    assert_close(record.kill_points, 1.0, "the only tower that damaged it");
    assert_close(
        record.damage_dealt,
        12.0,
        "the health it took, not the overkill",
    );
}

#[test]
fn two_towers_that_kill_an_enemy_together_share_the_kill_by_their_damage() {
    let mut app = kill_app();
    add_tower_records(&mut app);
    insert_pile(&mut app, 0);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )))
    .add_systems(
        Update,
        (turret_state_machine, chain_lightning_fire).before(projectile_movement),
    );
    let gun_id = TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::new(0, 0),
    };
    let chain_id = TowerId {
        kind: "Chain Lightning",
        serial: 1,
        cell: IVec2::new(0, 2),
    };
    // A gun at the origin that shoots 30 a second, and Chain Lightning
    // above it that strikes 20 every 2 s, from the first update.
    TowerBuilder::turret()
        .damage(30.0)
        .id(gun_id)
        .spawn(&mut app);
    let chain = TowerBuilder::new()
        .at(Vec3::new(0.0, 40.0, 0.0))
        .id(chain_id)
        .spawn(&mut app);
    app.world_mut().entity_mut(chain).insert((
        ChainLightning {
            damage: Damage(20.0),
            primary_range: Range(90.0),
            arc_range: 60.0,
            damage_falloff: 0.7,
        },
        ChainCooldown::new(2.0),
        TargetingMode::Closest,
    ));
    for tower in [gun_id, chain_id] {
        app.world_mut()
            .write_message(TowerPlaced { tower, cost: 50 });
    }
    // Straight ahead of the gun, so it is already aimed.
    EnemyBuilder::new()
        .health(100.0, 100.0)
        .named("Brute")
        .with_sprite()
        .at(Vec3::new(50.0, 0.0, 0.0))
        .spawn(&mut app);

    let mut kills = Vec::new();
    for _ in 0..60 {
        app.update();
        kills = read_messages::<EnemyKilled>(&app);
        if !kills.is_empty() {
            break;
        }
    }
    assert_eq!(kills.len(), 1, "the towers should kill the enemy");

    let gun = tower_record(&app, &gun_id);
    let chain = tower_record(&app, &chain_id);
    assert!(
        gun.damage_dealt > 0.0 && chain.damage_dealt > 0.0,
        "both damaged it: {} and {}",
        gun.damage_dealt,
        chain.damage_dealt
    );
    let total = gun.damage_dealt + chain.damage_dealt;
    assert_close(total, 100.0, "together they took its 100 HP");
    assert_close(gun.kill_points, gun.damage_dealt / total, "the gun's share");
    assert_close(
        chain.kill_points,
        chain.damage_dealt / total,
        "Chain Lightning's share",
    );
    assert_close(gun.kill_points + chain.kill_points, 1.0, "one kill");
}

/// `pickup_app` that also counts the tower records, and lets drops expire.
fn return_app() -> App {
    let mut app = pickup_app();
    add_tower_records(&mut app);
    app.add_systems(Update, scrap_drop_lifetime);
    app
}

/// Places a tower `id` at the origin, with a `ScrapCollector` of
/// `collect_range` if it has one.
fn place_at_origin(app: &mut App, id: TowerId, collect_range: Option<f32>) {
    let tower = TowerBuilder::new().id(id).spawn(app);
    if let Some(range) = collect_range {
        app.world_mut()
            .entity_mut(tower)
            .insert(ScrapCollector { range });
    }
    app.world_mut().write_message(TowerPlaced {
        tower: id,
        cost: 50,
    });
    app.update();
}

const RETURN_GUN: TowerId = TowerId {
    kind: "ScrapGun",
    serial: 1,
    cell: IVec2::new(3, 3),
};
const RETURN_MAGNET: TowerId = TowerId {
    kind: "Magnet",
    serial: 1,
    cell: IVec2::new(20, 16),
};

#[test]
fn a_tower_that_picks_up_the_drop_of_its_kill_gets_it_once() {
    let mut app = return_app();
    place_at_origin(&mut app, RETURN_GUN, Some(100.0));

    let records = collect_drop_of_kill(&mut app, DamageSource::Tower(RETURN_GUN));

    assert_eq!(records[0].collector, Collector::Tower(RETURN_GUN));
    assert_eq!(tower_record(&app, &RETURN_GUN).returned, 10);
}

#[test]
fn a_kill_by_one_tower_picked_up_by_another_returns_to_both() {
    let mut app = return_app();
    place_at_origin(&mut app, RETURN_GUN, None);
    place_at_origin(&mut app, RETURN_MAGNET, Some(100.0));

    let records = collect_drop_of_kill(&mut app, DamageSource::Tower(RETURN_GUN));

    assert_eq!(records[0].collector, Collector::Tower(RETURN_MAGNET));
    assert_eq!(tower_record(&app, &RETURN_GUN).returned, 10, "its kill");
    assert_eq!(
        tower_record(&app, &RETURN_MAGNET).returned,
        10,
        "its pickup"
    );
}

#[test]
fn an_expired_drop_returns_nothing() {
    let mut app = return_app();
    place_at_origin(&mut app, RETURN_GUN, None);
    let enemy = EnemyBuilder::new()
        .health(5.0, 50.0)
        .with_sprite()
        .at(Vec3::ZERO)
        .spawn(&mut app);
    app.world_mut().entity_mut(enemy).insert(LootValue(10));
    trigger_hit(
        &mut app,
        hit_from(DamageSource::Tower(RETURN_GUN), enemy, 10.0),
    );
    app.update();
    let mut drops = app.world_mut().query::<&ScrapDrop>();
    assert_eq!(drops.iter(app.world()).count(), 1, "the kill drops scrap");

    // Nothing picks it up for longer than its 10 s.
    for _ in 0..110 {
        app.update();
    }

    assert_eq!(drops.iter(app.world()).count(), 0, "the drop expired");
    let record = tower_record(&app, &RETURN_GUN);
    assert_close(record.kill_points, 1.0, "the only tower that damaged it");
    assert_eq!(record.returned, 0);
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.scrap_expired, 10);
    assert_eq!(stats.scrap_collected, 0);
}

/// A drop picked up in the frame its lifetime ends counts as picked up,
/// not as expired too: `EconomyPlugin` runs `scrap_drop_lifetime` after
/// `scrap_magnet_collect`.
#[test]
fn a_drop_picked_up_in_its_last_frame_does_not_also_expire() {
    let mut app = test_app();
    insert_pile(&mut app, 0);
    app.insert_resource(make_test_stats())
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )))
        .init_state::<GameState>()
        .add_plugins(bevy_td_sandbox::economy::EconomyPlugin)
        .add_systems(Update, scrap_magnet_collect);
    set_game_state(&mut app, GameState::Playing);
    app.world_mut().spawn((
        ScrapCollector {
            range: PILE_COLLECTOR_RANGE,
        },
        Transform::default(),
    ));
    let mut lifetime = Timer::from_seconds(1.0, TimerMode::Once);
    lifetime.tick(Duration::from_millis(950));
    app.world_mut().spawn((
        ScrapDrop {
            value: 10,
            lifetime,
            dropped_by: None,
        },
        Sprite::default(),
        Transform::default(),
    ));

    app.update();

    let mut drops = app.world_mut().query::<&ScrapDrop>();
    assert_eq!(drops.iter(app.world()).count(), 0);
    let stats = app.world().resource::<RunStats>();
    assert_eq!(stats.scrap_collected, 10);
    assert_eq!(stats.scrap_expired, 0);
}

/// A thief that escapes with stolen scrap adds it to the run's stats and to
/// the scrap lost by its type; one that escapes with nothing adds nothing.
/// Both leak.
#[test]
fn an_escaping_thief_counts_the_scrap_it_carries_off() {
    let mut app = test_app();
    app.insert_resource(make_test_stats())
        .init_resource::<EnemyTypeRecords>()
        .insert_resource(test_grid_config())
        .add_observer(on_enemy_escaped_stats)
        .add_systems(Update, enemy_escaped);
    let edge = grid_to_world_cfg(UVec3::new(0, 16, 0), &test_grid_config());
    for stolen in [Some(7), None] {
        let mut thief = app.world_mut().spawn((
            Enemy,
            EnemyName("Runner"),
            EnemyState::Fleeing,
            StealsScrap,
            Transform::from_translation(edge.extend(0.0)),
        ));
        if let Some(stolen) = stolen {
            thief.insert(StolenScrap(stolen));
        }
    }

    app.update();

    let mut enemies = app.world_mut().query_filtered::<(), With<Enemy>>();
    assert_eq!(enemies.iter(app.world()).count(), 0, "both escaped");
    assert_eq!(app.world().resource::<RunStats>().scrap_stolen, 7);
    let runner = app.world().resource::<EnemyTypeRecords>().get("Runner");
    let runner = runner.expect("a record of the Runners");
    assert_eq!((runner.leaked, runner.scrap_lost), (2, 7));
}

/// Fixed ticks run, counted in `FixedUpdate`.
#[derive(Resource, Default)]
struct FixedTicks(u32);

fn count_fixed_tick(mut ticks: ResMut<FixedTicks>) {
    ticks.0 += 1;
}

/// App that runs `slow_aura` in `FixedUpdate`, one fixed tick per update,
/// and counts the tower records. It has an aura tower `id` at the origin
/// with a range of 100, and enemies at `enemies`, already placed.
fn aura_app(id: TowerId, enemies: &[Vec3]) -> (App, Entity) {
    let mut app = test_app();
    add_tower_records(&mut app);
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(step))
        .init_resource::<FixedTicks>()
        .add_systems(FixedUpdate, (slow_aura, count_fixed_tick));
    let tower = TowerBuilder::aura().id(id).spawn(&mut app);
    for &pos in enemies {
        EnemyBuilder::new().at(pos).spawn(&mut app);
    }
    app.world_mut().write_message(TowerPlaced {
        tower: id,
        cost: 40,
    });
    app.update();
    (app, tower)
}

/// Runs `ticks` updates of an `aura_app`, and returns the slow time that
/// `id`'s record gained.
fn slow_time_over(app: &mut App, id: &TowerId, ticks: u32) -> f32 {
    let before = (
        app.world().resource::<FixedTicks>().0,
        tower_record(app, id).slow_secs,
    );
    for _ in 0..ticks {
        app.update();
    }
    let ran = app.world().resource::<FixedTicks>().0 - before.0;
    assert_eq!(ran, ticks, "one fixed tick per update");
    tower_record(app, id).slow_secs - before.1
}

#[test]
fn a_tar_pit_records_the_fixed_delta_of_each_tick_an_enemy_is_inside() {
    let tar_pit = TowerId {
        kind: "TarPit",
        serial: 1,
        cell: IVec2::ZERO,
    };
    let inside = Vec3::new(50.0, 0.0, 0.0);
    let outside = Vec3::new(200.0, 0.0, 0.0);
    let (mut app, _) = aura_app(tar_pit, &[inside, outside]);
    let step = app
        .world()
        .resource::<Time<Fixed>>()
        .timestep()
        .as_secs_f32();

    let slowed = slow_time_over(&mut app, &tar_pit, 30);

    assert_close(slowed, 30.0 * step, "N ticks × the fixed delta");
}

#[test]
fn two_enemies_inside_an_aura_count_twice() {
    let tar_pit = TowerId {
        kind: "TarPit",
        serial: 1,
        cell: IVec2::ZERO,
    };
    let (mut app, _) = aura_app(
        tar_pit,
        &[Vec3::new(50.0, 0.0, 0.0), Vec3::new(-20.0, 0.0, 0.0)],
    );
    let step = app
        .world()
        .resource::<Time<Fixed>>()
        .timestep()
        .as_secs_f32();

    let slowed = slow_time_over(&mut app, &tar_pit, 30);

    assert_close(slowed, 2.0 * 30.0 * step, "enemy-seconds");
}

#[test]
fn a_rubble_magnet_records_no_slow_time() {
    let magnet = TowerId {
        kind: "Magnet",
        serial: 1,
        cell: IVec2::ZERO,
    };
    let (mut app, tower) = aura_app(magnet, &[Vec3::new(50.0, 0.0, 0.0)]);
    app.world_mut().entity_mut(tower).insert((
        TowerState::Rubble,
        TowerHealth {
            current: 0.0,
            max: 100.0,
        },
    ));

    assert_eq!(slow_time_over(&mut app, &magnet, 30), 0.0);
}

// ---------------------------------------------------------------------------
// Layout at 1280x720: the panels that share a side of the screen don't touch
// ---------------------------------------------------------------------------

/// The game in a 1280x720 window, with no window system, renderer or log,
/// in Classic `Playing`, Building. The UI lays itself out as in the game.
fn game_at_1280x720() -> App {
    let mut app = game_in_menu(Autosave::default());
    set_game_state(&mut app, GameState::Playing);
    app
}

/// The game of [`game_at_1280x720`] in its main menu, after its first
/// frame, with `autosave` as bevy_settings loaded it at the start. Real
/// time runs, so a test that waits on game time uses `update_until`.
fn game_in_menu(autosave: Autosave) -> App {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .build()
            .disable::<bevy::winit::WinitPlugin>()
            .disable::<bevy::log::LogPlugin>()
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: None,
                    ..default()
                })),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0),
                    ..default()
                }),
                exit_condition: ExitCondition::DontExit,
                close_when_requested: false,
                ..default()
            })
            .set(AssetPlugin {
                watch_for_changes_override: Some(false),
                ..default()
            }),
    );
    bevy_td_sandbox::add_game_plugins(&mut app);
    app.insert_resource(autosave);
    app.finish();
    app.cleanup();
    app.update();
    app
}

/// The entity with the component `T`.
fn single_with<T: Component>(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<T>>()
        .single(world)
        .unwrap()
}

/// The top and the bottom of `entity`'s UI node, in logical pixels from
/// the top of the window.
fn node_span(app: &App, entity: Entity) -> (f32, f32) {
    let node = component::<ComputedNode>(app, entity);
    let center = component::<UiGlobalTransform>(app, entity).translation;
    let half = node.size().y / 2.0;
    let scale = node.inverse_scale_factor();
    ((center.y - half) * scale, (center.y + half) * scale)
}

/// The tallest tower panel is a damaged tier 1 Mortar's, with its stats
/// section. The tallest wave preview is the Building preview of the wave
/// with the most enemy types. #78 measured them without the stats section.
#[test]
fn the_tallest_tower_panel_and_wave_preview_do_not_touch_at_1280x720() {
    let mut app = game_at_1280x720();
    let world = app.world_mut();
    let mut waves = world.resource_mut::<WaveManager>();
    let widest = (0..waves.waves.len())
        .max_by_key(|&wave| waves.waves[wave].enemies.len())
        .unwrap();
    waves.current_wave = widest as u32;

    // A Mortar placed for its cost and damaged, its Repair line showing.
    let mortar = world
        .run_system_once(|mut commands: Commands, registry: Res<TowerRegistry>| {
            let blueprint = registry.blueprints.iter().find(|b| b.name == "Mortar");
            spawn_preview(&mut commands, blueprint.unwrap())
        })
        .unwrap();
    let cost = world.get::<BaseCost>(mortar).unwrap().0;
    let id = TowerId {
        kind: "Mortar",
        serial: 1,
        cell: IVec2::new(3, 3),
    };
    let mut tower = world.entity_mut(mortar);
    tower
        .insert((
            TowerState::Active,
            id,
            TowerCost(cost),
            GridCell { coord: id.cell },
        ))
        .remove::<PlacementValid>();
    let mut health = tower.get_mut::<TowerHealth>().unwrap();
    health.current = health.max * 0.4;
    world.write_message(TowerPlaced { tower: id, cost });
    app.update();
    app.insert_resource(InspectedTower(Some(mortar)));
    app.update();

    let panel = single_with::<UpgradePanel>(&mut app);
    let texts: Vec<String> = component::<Children>(&app, panel)
        .iter()
        .filter_map(|line| app.world().get::<Text>(line).map(|text| text.0.clone()))
        .collect();
    for line in ["PAID OFF: not yet", "[L] Reload", "[R] Repair"] {
        assert!(
            texts.iter().any(|text| text.starts_with(line)),
            "no {line:?} in {texts:?}"
        );
    }
    let (panel_top, panel_bottom) = node_span(&app, panel);
    let preview = single_with::<WavePreviewPanel>(&mut app);
    let (preview_top, preview_bottom) = node_span(&app, preview);
    assert!(
        preview_bottom < panel_top,
        "the preview ({:.0} px, down to {preview_bottom:.0}) reaches the panel \
         ({:.0} px, from {panel_top:.0})",
        preview_bottom - preview_top,
        panel_bottom - panel_top,
    );
}

/// The left and the right of `entity`'s UI node, in logical pixels from
/// the left of the window.
fn node_x_span(app: &App, entity: Entity) -> (f32, f32) {
    let node = component::<ComputedNode>(app, entity);
    let center = component::<UiGlobalTransform>(app, entity).translation;
    let half = node.size().x / 2.0;
    let scale = node.inverse_scale_factor();
    ((center.x - half) * scale, (center.x + half) * scale)
}

/// The tallest wave summary has all 8 lines. Its widest lines name the
/// longest tower kind, with two-digit serials and counts.
fn widest_wave_summary() -> WaveRecord {
    let chain = |serial| TowerId {
        kind: "Chain Lightning",
        serial,
        cell: IVec2::new(serial as i32, 3),
    };
    let tower = |serial, damage| TowerRecord {
        damage_dealt: damage,
        ..TowerRecord::new(chain(serial))
    };
    let counts = |spawned, killed, escaped| EnemyCounts {
        spawned,
        killed,
        escaped,
        ..default()
    };
    WaveRecord {
        wave: 19,
        duration_secs: 599.0,
        enemies: [
            ("Shambler", counts(43, 31, 12)),
            ("Runner", counts(21, 10, 11)),
            ("Brute", counts(10, 0, 10)),
            ("Raider", counts(5, 0, 5)),
        ]
        .into_iter()
        .collect(),
        scrap: ScrapFlow {
            picked_up: 12_345,
            spent: 12_345,
            refunds: 12_345,
            stolen: 12_345,
            expired: 12_345,
        },
        pile_start: 12_345,
        pile_end: 12_345,
        towers: TowerCounts {
            placed: 99,
            upgraded: 99,
            lost: 99,
            repaired: 99,
            sold: 99,
        },
        tower_deltas: vec![
            tower(10, 99_999.0),
            tower(11, 99_998.0),
            tower(12, 99_997.0),
            tower(13, 0.0),
            tower(14, 0.0),
            tower(15, 0.0),
            tower(16, 0.0),
            tower(17, 0.0),
        ],
    }
}

/// The wave summary at the top left and the tower palette at the bottom
/// left don't touch, nor does the summary reach the wave preview at the top
/// right. Each is at its tallest: the summary with all 8 lines, the
/// palette in Classic with every hint.
#[test]
fn the_tallest_wave_summary_does_not_touch_the_tower_palette_at_1280x720() {
    let mut app = game_at_1280x720();
    let record = widest_wave_summary();
    let lines = summary_lines(&record);
    assert_eq!(lines.len(), 8, "{lines:?}");
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            spawn_wave_summary(&mut commands, &record, HudState::Visible);
        })
        .unwrap();
    app.update();

    let summary = single_with::<WaveSummaryPanel>(&mut app);
    let (summary_top, summary_bottom) = node_span(&app, summary);
    let palette = single_with::<TowerPalette>(&mut app);
    let (palette_top, palette_bottom) = node_span(&app, palette);
    assert!(
        summary_bottom < palette_top,
        "the summary ({:.0} px, from {summary_top:.0} down to {summary_bottom:.0}) reaches \
         the palette ({:.0} px, from {palette_top:.0} down to {palette_bottom:.0})",
        summary_bottom - summary_top,
        palette_bottom - palette_top,
    );

    let (_, summary_right) = node_x_span(&app, summary);
    let preview = single_with::<WavePreviewPanel>(&mut app);
    let (preview_left, _) = node_x_span(&app, preview);
    assert!(
        summary_right < preview_left,
        "the summary (to {summary_right:.0} px) reaches the wave preview (from \
         {preview_left:.0} px)"
    );
}

/// The records of 25 towers with the widest cells of the Towers table: the
/// longest kind, two-digit serials, three-digit cells, big numbers, and
/// all the damage on the longest enemy type.
fn widest_tower_records() -> TowerRecords {
    let mut records = TowerRecords::default();
    for serial in 75..100 {
        let tower = TowerId {
            kind: "Chain Lightning",
            serial,
            cell: IVec2::new(100 + serial as i32, serial as i32),
        };
        let source = DamageSource::Tower(tower);
        records.count_placed(&TowerPlaced { tower, cost: 9_999 });
        records.count_damage(&DamageDealt {
            source,
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: 999_999.0,
            dealt: 999_999.0,
            overkill: 0.0,
        });
        records.count_kill(&EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some("Boss"),
            killer: Some(source),
            shares: vec![(source, 999.9)],
            loot: 99,
        });
        records.count_hit(&TowerDamaged {
            tower,
            attacker: Entity::PLACEHOLDER,
            attacker_kind: Some("Brute"),
            raw: 9_999.0,
            dealt: 9_999.0,
            destroyed: true,
        });
        records.count_rubble(&tower, 0.0);
        records.count_repair(&tower, 9_999, 3_599.0);
        for _ in 0..98 {
            records.count_repair(&tower, 1, 3_599.0);
        }
        records.count_pickup(
            &ScrapCollected {
                collector: Collector::Pile,
                amount: 99_999,
                dropped_by: Some(source),
            },
            None,
        );
    }
    records
}

/// The record of wave `wave` with the widest cells of the Waves table.
fn widest_wave_row(wave: u32) -> WaveRecord {
    WaveRecord {
        wave,
        ..widest_wave_summary()
    }
}

/// The enemy types, with the longest name last.
const ENEMY_TYPES: [&str; 5] = ["Boss", "Brute", "Runner", "Raider", "Shambler"];

/// The records of every enemy type with the widest cells of the Enemies
/// table: four- and five-digit counts, an hour alive, and the longest
/// tower kind with all the damage.
fn widest_enemy_type_records() -> EnemyTypeRecords {
    let mut records = EnemyTypeRecords::default();
    let tower = TowerId {
        kind: "Chain Lightning",
        serial: 99,
        cell: IVec2::new(199, 99),
    };
    for kind in ENEMY_TYPES {
        for _ in 0..9_999 {
            records.count_spawn(Some(kind));
            records.count_escape(Some(kind), 10);
        }
        records.count_lifetime(Some(kind), 3_599.0);
        records.count_damage(&DamageDealt {
            source: DamageSource::Tower(tower),
            target: Entity::PLACEHOLDER,
            target_kind: Some(kind),
            raw: 999_999.0,
            dealt: 999_999.0,
            overkill: 0.0,
        });
    }
    records
}

/// The game at the end-of-run screen of a Classic run of 20 waves, with
/// the widest records, in `view`.
fn report_at_1280x720(view: ReportView) -> App {
    let mut app = game_at_1280x720();
    app.insert_resource(widest_tower_records());
    app.insert_resource(widest_enemy_type_records());
    let mut stats = app.world_mut().resource_mut::<RunStats>();
    for kind in ENEMY_TYPES {
        stats.kills.insert(kind, 9_999);
    }
    app.insert_resource(WaveRecords {
        waves: (1..=20).map(widest_wave_row).collect(),
    });
    set_game_state(&mut app, GameState::GameOver);
    app.world_mut().resource_mut::<ReportScreen>().view = view;
    app.update();
    app
}

/// The screen's title, its view and its hint are all inside the window,
/// and the table is as wide as the window at most.
fn assert_report_fits_1280x720(app: &mut App, rows: usize) {
    let table = single_with::<ReportTable>(app);
    assert_eq!(
        component::<Children>(app, table).len() % rows,
        0,
        "{rows} rows, the header included"
    );
    let body = single_with::<ReportBody>(app);
    let root = component::<ChildOf>(app, body).parent();
    let title = component::<Children>(app, root)[0];
    let (title_top, _) = node_span(app, title);
    let hint = single_with::<ReportHint>(app);
    let (_, hint_bottom) = node_span(app, hint);
    assert!(
        title_top >= 0.0 && hint_bottom <= 720.0,
        "the screen runs from {title_top:.0} px to {hint_bottom:.0} px"
    );
    let (table_left, table_right) = node_x_span(app, table);
    assert!(
        table_left >= 0.0 && table_right <= 1280.0,
        "the table runs from {table_left:.0} px to {table_right:.0} px"
    );
}

#[test]
fn the_waves_view_of_20_waves_fits_at_1280x720() {
    let mut app = report_at_1280x720(ReportView::Waves);
    assert_report_fits_1280x720(&mut app, 21);
}

#[test]
fn a_page_of_the_widest_towers_fits_at_1280x720() {
    let mut app = report_at_1280x720(ReportView::Towers);
    let table = single_with::<ReportTable>(&mut app);
    let cells = component::<Children>(&app, table).len();
    assert_eq!(
        cells,
        13 * TOWER_COLUMNS.len(),
        "the header and a page of 12 rows"
    );
    let row = &tower_rows(app.world().resource::<TowerRecords>())[0];
    assert_eq!(row[8], "Shambler 100%", "the widest Best vs");
    assert_report_fits_1280x720(&mut app, 13);
}

#[test]
fn the_enemies_view_of_the_widest_types_fits_at_1280x720() {
    let mut app = report_at_1280x720(ReportView::Enemies);
    let table = single_with::<ReportTable>(&mut app);
    let cells = component::<Children>(&app, table).len();
    assert_eq!(cells, 6 * ENEMY_COLUMNS.len(), "the header and 5 types");
    assert_report_fits_1280x720(&mut app, 6);
}

/// In the whole game, a Classic wave writes its record from the start of
/// the run, and the Building phase after it shows its summary.
#[test]
fn a_classic_wave_writes_its_record_and_the_next_building_phase_shows_it() {
    let mut app = game_at_1280x720();
    let mut summaries = app
        .world_mut()
        .query_filtered::<(), With<WaveSummaryPanel>>();
    assert_eq!(summaries.iter(app.world()).count(), 0, "none before wave 1");

    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();
    // A wave with no enemies ends at once.
    app.world_mut()
        .resource_mut::<WaveManager>()
        .spawn_queue
        .clear();
    update_until(&mut app, |world| {
        *world.resource::<State<PlayPhase>>().get() == PlayPhase::Building
    });

    let records = &app.world().resource::<WaveRecords>().waves;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].wave, 1);
    assert_eq!(
        records[0].pile_start, STARTING_SCRAP,
        "from the run's start"
    );
    assert_eq!(records[0].pile_end, STARTING_SCRAP);
    assert_eq!(summaries.iter(app.world()).count(), 1);
}

// ---------------------------------------------------------------------------
// The end of a wave: nothing it spawned stays on the field (#151)
// ---------------------------------------------------------------------------

/// The number of entities with the component `T`.
fn count_with<T: Component>(app: &mut App) -> usize {
    let world = app.world_mut();
    world.query_filtered::<(), With<T>>().iter(world).count()
}

/// An app in a wave (`Playing`, `Defending`) with the projectile and
/// particle plugins, where a turret fires through `default_fire_observer`.
/// Each update runs exactly one fixed tick.
fn wave_end_app() -> App {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    app.add_plugins((ProjectilePlugin, ParticlesPlugin));
    app.add_observer(default_fire_observer);
    app.insert_resource(TimeUpdateStrategy::FixedTimesteps(1));
    set_game_state(&mut app, GameState::Playing);
    set_phase(&mut app, PlayPhase::Defending);
    app
}

/// Fire a shot from a turret at the origin at an enemy 1,000 units above
/// it, and fly it for a few ticks. Returns the shot and the enemy.
fn shot_in_flight(app: &mut App) -> (Entity, Entity) {
    let tower = TowerBuilder::turret().spawn(app);
    let enemy = EnemyBuilder::new()
        .health(50.0, 50.0)
        .at(Vec3::new(0.0, 1000.0, 0.0))
        .spawn(app);
    fire(app, tower, enemy, 5.0);
    let shot = single_with::<Projectile>(app);
    for _ in 0..10 {
        app.update();
    }
    let y = component::<Transform>(app, shot).translation.y;
    assert!(0.0 < y && y < 900.0, "flying, far from its target: y = {y}");
    assert!(count_with::<TrailParticle>(app) > 0, "with a trail");
    (shot, enemy)
}

/// A shot only flies during a wave. One still in flight when the wave
/// ends used to stay where it was, a yellow dot, until the next wave.
#[test]
fn regression_151_a_shot_in_flight_ends_with_the_wave() {
    let mut app = wave_end_app();
    let (shot, enemy) = shot_in_flight(&mut app);

    set_phase(&mut app, PlayPhase::Building);

    assert!(app.world().get_entity(shot).is_err(), "the shot stayed");
    assert_eq!(count_with::<TrailParticle>(&mut app), 0, "its trail stayed");
    assert!(
        app.world().get_entity(enemy).is_ok(),
        "the target is still there, so the shot did not end for want of one"
    );
}

#[test]
fn regression_151_a_shot_in_flight_ends_with_the_run() {
    let mut app = wave_end_app();
    let (shot, _) = shot_in_flight(&mut app);

    set_game_state(&mut app, GameState::GameOver);

    assert!(app.world().get_entity(shot).is_err(), "the shot stayed");
    assert_eq!(count_with::<TrailParticle>(&mut app), 0, "its trail stayed");
}

/// Spawn the particles of a hit, a death and a scrap drop, as the
/// observers of a wave do.
fn spawn_wave_particles(app: &mut App) {
    use bevy_td_sandbox::particles::systems::{
        spawn_death_particles, spawn_impact_particles, spawn_scrap_sparkle,
    };

    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            let mut rng = rand::rng();
            spawn_impact_particles(&mut commands, Vec2::ZERO, Color::WHITE, &mut rng);
            spawn_death_particles(&mut commands, Vec2::ZERO, Color::WHITE, &mut rng);
            spawn_scrap_sparkle(&mut commands, Vec2::ZERO, &mut rng);
        })
        .unwrap();
}

/// The number of impact, death and sparkle particles.
fn particle_count(app: &mut App) -> usize {
    use bevy_td_sandbox::particles::components::{DeathParticle, ImpactParticle, SparkleParticle};

    count_with::<ImpactParticle>(app)
        + count_with::<DeathParticle>(app)
        + count_with::<SparkleParticle>(app)
}

/// Particles fade on their own timers, which still run in Building.
#[test]
fn wave_particles_fade_out_after_the_wave() {
    let mut app = wave_end_app();
    spawn_wave_particles(&mut app);

    set_phase(&mut app, PlayPhase::Building);
    assert!(particle_count(&mut app) > 0, "they finish their fade");

    // 40 ticks of 1/64 s: longer than the longest particle, 0.4 s.
    for _ in 0..40 {
        app.update();
    }
    assert_eq!(particle_count(&mut app), 0);
}

/// Their timers stop when the run ends: a particle used to freeze behind
/// the end screen, and show at the start of the next run.
#[test]
fn regression_151_wave_particles_end_with_the_run() {
    let mut app = wave_end_app();
    spawn_wave_particles(&mut app);

    set_game_state(&mut app, GameState::GameOver);

    assert_eq!(particle_count(&mut app), 0, "particles stayed");
}

#[test]
fn regression_151_a_lightning_arc_ends_with_the_run() {
    let mut app = chain_lightning_app();
    app.init_state::<GameState>();
    app.add_sub_state::<PlayPhase>();
    set_game_state(&mut app, GameState::Playing);
    set_phase(&mut app, PlayPhase::Defending);
    EnemyBuilder::new()
        .health(100.0, 100.0)
        .with_sprite()
        .at(Vec3::new(30.0, 0.0, 0.0))
        .spawn(&mut app);
    app.update();
    assert_eq!(count_with::<LightningArc>(&mut app), 1, "one hop, one arc");

    set_game_state(&mut app, GameState::GameOver);

    assert_eq!(count_with::<LightningArc>(&mut app), 0, "the arc stayed");
}

/// A floating text (a sale, an upgrade, a repair) can also be alive when
/// a wave ends the run.
#[test]
fn regression_151_a_float_text_ends_with_the_run() {
    let mut app = wave_end_app();
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            spawn_float_text(&mut commands, "+6".into(), Color::WHITE, Vec2::ZERO);
        })
        .unwrap();
    assert_eq!(sell_texts(&mut app), ["+6"]);

    set_game_state(&mut app, GameState::GameOver);

    assert!(sell_texts(&mut app).is_empty(), "the text stayed");
}

/// [`raid_app`] in a Classic wave with `scrap` in the pile, whose last
/// enemy ends the wave and, with the pile empty, the run.
fn last_enemy_app(scrap: u32) -> App {
    let mut app = raid_app();
    app.insert_resource(PileScrap { amount: scrap });
    app.insert_resource(WaveManager {
        waves: generate_waves(),
        ..test_wave_manager()
    });
    app.add_observer(on_wave_complete);
    app.add_systems(
        Update,
        check_wave_complete.run_if(in_state(PlayPhase::Defending)),
    );
    app
}

/// Spawn a Shambler on `from`, as a wave does, walking to `to`.
fn spawn_shambler(app: &mut App, from: UVec3, to: UVec3) -> Entity {
    use bevy_td_sandbox::enemy::spawn::spawn_from_blueprint;

    app.world_mut()
        .run_system_once(
            move |mut commands: Commands,
                  registry: Res<EnemyRegistry>,
                  grid: Single<Entity, With<OrdinalGrid>>| {
                let shambler = registry.lookup("Shambler").unwrap();
                let config = test_grid_config();
                spawn_from_blueprint(&mut commands, shambler, from, to, *grid, &config, 1)
            },
        )
        .unwrap()
}

/// The usual loss: the last thief escapes with the last scrap. The run
/// ends during its death animation, which runs only in `Playing`, so the
/// thief used to freeze there with its stolen-scrap decal, and show again
/// in the next run.
#[test]
fn regression_151_the_last_thief_ends_with_the_run() {
    let mut app = last_enemy_app(1);
    // It steals at the end of its path, then flees back to the edge.
    let thief = spawn_shambler(&mut app, cell(0, 8), cell(2, 8));
    tick_until(&mut app, 1_000, "it steals the last scrap", |app| {
        app.world().get::<StolenScrap>(thief).is_some()
    });
    assert_eq!(count_with::<ScrapCarrierDecal>(&mut app), 1);

    tick_until(&mut app, 1_000, "it escapes and the run ends", |app| {
        game_state(app) == GameState::GameOver
    });

    assert!(app.world().get_entity(thief).is_err(), "the thief stayed");
    assert_eq!(
        count_with::<ScrapCarrierDecal>(&mut app),
        0,
        "its decal stayed"
    );
    assert_eq!(
        count_with::<HealthBar>(&mut app),
        0,
        "its health bar stayed"
    );
}

/// The same for the last enemy killed with the pile empty.
#[test]
fn regression_151_the_last_dying_enemy_ends_with_the_run() {
    let mut app = last_enemy_app(0);
    let enemy = spawn_shambler(&mut app, cell(0, 8), cell(2, 8));
    app.update();
    app.world_mut().get_mut::<Health>(enemy).unwrap().current = 0.0;

    tick_until(&mut app, 10, "it dies and the run ends", |app| {
        game_state(app) == GameState::GameOver
    });

    assert!(app.world().get_entity(enemy).is_err(), "the enemy stayed");
    assert_eq!(
        count_with::<HealthBar>(&mut app),
        0,
        "its health bar stayed"
    );
}

// ---------------------------------------------------------------------------
// Floating texts and the screen shake (#159)
// ---------------------------------------------------------------------------

/// The color of the floating text that starts with `prefix`.
fn float_text_color(app: &mut App, prefix: &str) -> Color {
    let world = app.world_mut();
    world
        .query_filtered::<(&Text2d, &TextColor), With<SellText>>()
        .iter(world)
        .find(|(text, _)| text.0.starts_with(prefix))
        .map(|(_, color)| color.0)
        .unwrap_or_else(|| panic!("no floating text starts with {prefix:?}"))
}

/// An upgrade's text and a "Repaired!" fade in their own colors, and a
/// sale's refund in its yellow. Each text used to turn that yellow after
/// its first frame.
#[test]
fn regression_159_floating_texts_fade_in_their_own_colors() {
    let mut app = tower_sale_app(1_000);
    app.init_resource::<ButtonInput<KeyCode>>();
    app.add_message::<UpgradeApplied<Pickup>>();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        100,
    )));
    app.add_systems(
        Update,
        (
            apply_track_upgrade::<Pickup>,
            apply_repair,
            animate_sell_text,
        ),
    );
    let cell = IVec2::new(5, 5);
    let tower = spawn_blocking_tower(&mut app, cell, TowerState::Active, 100);
    app.world_mut().entity_mut(tower).insert((
        BaseCost(100),
        TowerHealth {
            current: 10.0,
            max: 300.0,
        },
        TowerColor(Color::WHITE),
        UpgradeTrack::<Primary>::default(),
        UpgradeTrack::<Pickup>::default(),
        Sprite::default(),
    ));
    app.insert_resource(InspectedTower(Some(tower)));
    app.update();

    // An upgrade, a repair and a sale, one frame (0.1 s) apart.
    press_key(&mut app, Pickup::KEY);
    press_key(&mut app, KeyCode::KeyR);
    app.world_mut().trigger(PileGrew {
        cells: vec![cell.as_uvec2().extend(0)],
    });
    app.world_mut().flush();
    assert!(app.world().get_entity(tower).is_err(), "the tower is sold");
    // Each text is 0.1 to 0.2 s into its fade of 0.8 s.
    app.update();

    for (prefix, own) in [
        (Pickup::float_text(1), Pickup::FLOAT_COLOR),
        ("Repaired!".into(), REPAIR_TEXT_COLOR),
        ("+".into(), SELL_TEXT_COLOR),
    ] {
        let color = float_text_color(&mut app, &prefix);
        let alpha = color.alpha();
        assert!(
            0.0 < alpha && alpha < 1.0,
            "{prefix:?} fades: alpha {alpha}"
        );
        assert_eq!(color.with_alpha(1.0), own, "the color of {prefix:?}");
    }
}

/// The translation of the camera, and its rest position.
fn camera_and_rest(app: &mut App) -> (Vec3, Vec3) {
    let world = app.world_mut();
    let (transform, controller) = world
        .query_filtered::<(&Transform, &CameraController), With<Camera2d>>()
        .single(world)
        .expect("one camera");
    (transform.translation, controller.home_translation)
}

/// A shake still running when a wave ends the run used to go on in the
/// next run, and to leave its camera off its rest position until Home.
#[test]
fn regression_159_a_run_starts_without_the_last_runs_shake() {
    let mut app = test_app();
    app.init_state::<GameState>();
    app.insert_resource(test_grid_config());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    app.add_message::<MouseWheel>();
    app.init_resource::<ButtonInput<MouseButton>>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.add_plugins(CameraPlugin);
    app.add_systems(OnEnter(GameState::Playing), setup_camera);
    set_game_state(&mut app, GameState::Playing);

    // The shake of a Boss's death, as the run ends.
    *app.world_mut().resource_mut::<ScreenShake>() = ScreenShake {
        intensity: 6.0,
        timer: Timer::from_seconds(0.5, TimerMode::Once),
        decay: 0.03,
        current_offset: Vec3::ZERO,
    };
    app.update();
    let (camera, rest) = camera_and_rest(&mut app);
    assert_ne!(camera, rest, "the shake moves the camera");
    set_game_state(&mut app, GameState::GameOver);

    set_game_state(&mut app, GameState::Playing);

    let shake = app.world().resource::<ScreenShake>();
    assert_eq!(shake.intensity, 0.0, "the shake goes on");
    assert_eq!(shake.current_offset, Vec3::ZERO, "an offset stays");
    assert_eq!(shake.timer, Timer::default(), "its timer stays");
    let (camera, rest) = camera_and_rest(&mut app);
    assert_eq!(camera, rest, "the camera is off its rest position");
}

// ---------------------------------------------------------------------------
// Autosave and Load (#71)
// ---------------------------------------------------------------------------

/// What bevy_settings 0.20.1 writes for a `None`: an empty table, as its private
/// `SettingsSerializerProcessor` does, since TOML has no `None`.
struct NoneAsEmptyTable;

impl ReflectSerializerProcessor for NoneAsEmptyTable {
    fn try_serialize<S: serde::Serializer>(
        &self,
        value: &dyn PartialReflect,
        _registry: &TypeRegistry,
        serializer: S,
    ) -> Result<Result<S::Ok, S>, S::Error> {
        let is_none = value
            .get_represented_type_info()
            .is_some_and(is_option_type)
            && value
                .reflect_ref()
                .as_enum()
                .is_ok_and(|value| value.variant_name() == "None");
        if is_none {
            let map = serializer.serialize_map(Some(0))?;
            return Ok(Ok(serde::ser::SerializeMap::end(map)?));
        }
        Ok(Err(serializer))
    }
}

fn is_option_type(info: &TypeInfo) -> bool {
    let path = info.type_path_table();
    path.module_path() == Some("core::option") && path.ident() == Some("Option")
}

/// The type registry of an app that registers `Autosave`, as the game's
/// `AutosaveStorePlugin` does.
fn autosave_types() -> AppTypeRegistry {
    let types = AppTypeRegistry::default();
    types.write().register::<Autosave>();
    types
}

/// The text of the `autosave.toml` that bevy_settings writes for
/// `autosave`, by its path (`resources_to_toml`, then
/// `SettingsStore::save`): the reflect serializer into a `toml::Value`,
/// which it unwraps, in the table of the group `autosave`.
fn autosave_file(autosave: &Autosave) -> String {
    let types = autosave_types();
    let types = types.read();
    let serializer = TypedReflectSerializer::with_processor(
        autosave.as_partial_reflect(),
        &types,
        &NoneAsEmptyTable,
    );
    let value = toml::Value::try_from(serializer).expect("TOML holds the autosave");
    let mut file = toml::Table::new();
    file.insert("autosave".to_string(), value);
    file.to_string()
}

/// The `Autosave` that bevy_settings loads from the text `file`, by its
/// path in 0.20.1 (`decode_toml_file`, then `load_properties`): the default, with
/// each field of the group that deserializes applied. A file that is not
/// TOML loads as the default, and an empty table as a `None`.
fn autosave_from_file(file: &str) -> Autosave {
    let mut autosave = Autosave::default();
    let Ok(toml::Value::Table(file)) = toml::from_str::<toml::Value>(file) else {
        return autosave;
    };
    let Some(group) = file.get("autosave").and_then(toml::Value::as_table) else {
        return autosave;
    };
    let types = autosave_types();
    let types = types.read();
    let TypeInfo::Struct(info) = Autosave::type_info() else {
        unreachable!("Autosave is a struct");
    };
    let ReflectMut::Struct(fields) = autosave.reflect_mut() else {
        unreachable!("Autosave is a struct");
    };
    for (index, name) in info.field_names().iter().enumerate() {
        let Some(value) = group.get(*name) else {
            continue;
        };
        let field_type = types
            .get(info.field_at(index).unwrap().type_id())
            .expect("the field's type is registered");
        let field = fields.field_at_mut(index).unwrap();
        if is_option_type(field_type.type_info())
            && value.as_table().is_some_and(toml::Table::is_empty)
        {
            let mut none = DynamicEnum::new_with_index(0, "None", ());
            none.set_represented_type(Some(field_type.type_info()));
            field.apply(none.as_partial_reflect());
        } else if let Ok(value) =
            TypedReflectDeserializer::new(field_type, &types).deserialize(value.clone())
        {
            field.apply(&*value);
        }
    }
    autosave
}

/// A tower record with every count set, from `seed`.
fn saved_tower_record(kind: &str, serial: u32, seed: u32, status: TowerStatus) -> SavedTowerRecord {
    SavedTowerRecord {
        id: SavedTowerId {
            kind: kind.to_string(),
            serial,
            cell: SavedCell {
                x: seed as i32,
                y: 3,
            },
        },
        status,
        invested: 100 + seed,
        repairs_spent: 15 + seed,
        returned: 40 + seed,
        refund: if status == TowerStatus::Sold { 60 } else { 0 },
        paid_off_wave: seed % 4,
        kill_points: 2.75 + seed as f32,
        damage_dealt: 812.5 + seed as f32,
        damage_taken: 33.25,
        matchups: [
            (
                "Shambler".to_string(),
                Matchup {
                    damage_dealt: 512.5,
                    kill_points: 2.75,
                    damage_taken: 0.0,
                },
            ),
            (
                "Brute".to_string(),
                Matchup {
                    damage_dealt: 300.0 + seed as f32,
                    kill_points: seed as f32,
                    damage_taken: 33.25,
                },
            ),
        ]
        .into_iter()
        .collect(),
        slow_secs: 4.5,
        rubbled: u32::from(status == TowerStatus::Rubble) + 1,
        repairs: 1,
        rubble_secs: 12.5,
        rubble_open: status == TowerStatus::Rubble,
        rubble_since: if status == TowerStatus::Rubble {
            480.25
        } else {
            0.0
        },
        order: seed,
    }
}

/// An autosave with each kind of value a run holds: terrain of each kind,
/// towers of several types on each track, a damaged one and rubble, kills,
/// records of towers sold and not, and wave records.
fn full_autosave() -> Autosave {
    let tiers = |tiers: &[(&str, u8)]| -> BTreeMap<String, u8> {
        tiers
            .iter()
            .map(|&(label, tier)| (label.to_string(), tier))
            .collect()
    };
    let tower = |blueprint: &str, serial, x, tiers, hp, targeting, rubble| SavedTower {
        id: SavedTowerId {
            kind: String::from(blueprint),
            serial,
            cell: SavedCell { x, y: 5 },
        },
        rubble,
        hp,
        targeting,
        cost: 175 + serial,
        tiers,
    };
    let counts = |spawned, killed| EnemyCounts {
        spawned,
        killed,
        reached_pile: 1,
        escaped: spawned - killed,
        alive: 0,
        path_failures: 2,
        failed_enemies: 1,
    };
    let wave = |wave: u32| SavedWaveRecord {
        wave,
        duration_secs: 61.5 + wave as f32,
        enemies: [
            ("Shambler".to_string(), counts(9, 8)),
            ("Runner".to_string(), counts(4, 4)),
        ]
        .into_iter()
        .collect(),
        scrap: ScrapFlow {
            picked_up: 120,
            spent: 75,
            refunds: 30,
            stolen: 10,
            expired: 5,
        },
        pile_start: 250,
        pile_end: 300,
        towers: TowerCounts {
            placed: 2,
            upgraded: 1,
            lost: 1,
            repaired: 1,
            sold: 0,
        },
        tower_deltas: vec![saved_tower_record("ScrapGun", 1, wave, TowerStatus::Active)],
    };
    Autosave::of(SavedRun {
        wave: 4,
        grid: SavedGrid {
            width: 64,
            height: 32,
        },
        terrain: vec![
            SavedTerrain {
                cell: SavedCell { x: 2, y: 9 },
                terrain: Terrain::Rubble,
            },
            SavedTerrain {
                cell: SavedCell { x: 7, y: 20 },
                terrain: Terrain::Puddle,
            },
            SavedTerrain {
                cell: SavedCell { x: 50, y: 4 },
                terrain: Terrain::Radioactive,
            },
        ],
        pile: SavedPile {
            scrap: 340,
            growth: 1_200,
            radius: 1,
        },
        stats: SavedStats {
            survival_secs: 512.75,
            kills: [("Shambler".to_string(), 31), ("Boss".to_string(), 1)]
                .into_iter()
                .collect(),
            scrap_collected: 900,
            scrap_spent: 760,
            scrap_refunded: 60,
            scrap_stolen: 25,
            scrap_expired: 15,
            towers_placed: 7,
            upgrades: 6,
            repairs: 2,
            towers_sold: 1,
            tower_records: vec![
                saved_tower_record("Chain Lightning", 1, 1, TowerStatus::Active),
                saved_tower_record("Mortar", 1, 2, TowerStatus::Rubble),
                saved_tower_record("ScrapGun", 2, 3, TowerStatus::Sold),
            ],
            wave_records: (1..=4).map(wave).collect(),
            enemy_records: [
                (
                    "Shambler".to_string(),
                    SavedEnemyTypeRecord {
                        spawned: 36,
                        leaked: 4,
                        scrap_lost: 25,
                        alive_secs: 912.5,
                        lifetimes: 35,
                        damage_by_tower: [
                            ("ScrapGun".to_string(), 640.5),
                            ("Chain Lightning".to_string(), 220.0),
                        ]
                        .into_iter()
                        .collect(),
                        damage_by_terrain: vec![SavedTerrainDamage {
                            terrain: Terrain::Radioactive,
                            damage: 48.25,
                        }],
                    },
                ),
                (
                    "Boss".to_string(),
                    SavedEnemyTypeRecord {
                        spawned: 1,
                        lifetimes: 1,
                        alive_secs: 61.0,
                        ..default()
                    },
                ),
            ]
            .into_iter()
            .collect(),
            serials: [
                ("Chain Lightning".to_string(), 1),
                ("Magnet".to_string(), 1),
                ("Mortar".to_string(), 1),
                ("ScrapGun".to_string(), 2),
                ("TarPit".to_string(), 1),
            ]
            .into_iter()
            .collect(),
        },
        towers: vec![
            tower(
                "Chain Lightning",
                1,
                10,
                tiers(&[("Tier", 2), ("Pickup", 3)]),
                0.5,
                TargetingMode::HighestHp,
                false,
            ),
            tower(
                "Mortar",
                1,
                12,
                tiers(&[("Tier", 1), ("Pickup", 0), ("Reload", 2)]),
                0.0,
                TargetingMode::FurthestAlongPath,
                true,
            ),
            tower(
                "TarPit",
                1,
                14,
                tiers(&[("Tier", 1), ("Pickup", 1)]),
                1.0,
                TargetingMode::default(),
                false,
            ),
            tower(
                "Magnet",
                1,
                16,
                tiers(&[("Tier", 2)]),
                0.25,
                TargetingMode::default(),
                false,
            ),
        ],
    })
}

/// bevy_settings writes a full autosave to TOML and reads it back whole,
/// by its own path: no value is lost on the way, and TOML holds each one
/// (bevy_settings unwraps the conversion).
#[test]
fn a_full_autosave_round_trips_through_the_toml_of_bevy_settings() {
    let autosave = full_autosave();
    let file = autosave_file(&autosave);

    assert_eq!(autosave_from_file(&file), autosave, "the file:\n{file}");
}

/// A cleared autosave is an empty table for its run, as bevy_settings
/// writes a `None`, and it reads back with no run.
#[test]
fn a_cleared_autosave_round_trips_with_no_run() {
    let file = autosave_file(&Autosave::cleared());
    let table: toml::Table = toml::from_str(&file).unwrap();
    let run = table["autosave"].get("run").and_then(toml::Value::as_table);
    assert!(run.is_some_and(toml::Table::is_empty), "the file:\n{file}");

    assert_eq!(autosave_from_file(&file), Autosave::cleared());
}

/// The primary window of a [`game_in_menu`].
fn primary_window(app: &mut App) -> Entity {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, With<PrimaryWindow>>()
        .single(world)
        .expect("the game has a window")
}

/// Presses `key` for one frame and releases it in the next, as the window
/// system reports a key press.
fn type_key(app: &mut App, key: KeyCode) {
    let window = primary_window(app);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }
}

/// Clicks `button` for one frame and releases it in the next.
fn click(app: &mut App, button: MouseButton) {
    let window = primary_window(app);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(MouseButtonInput {
            button,
            state,
            window,
        });
        app.update();
    }
}

/// Moves the cursor over `cell`, with the camera at rest, and runs a frame,
/// in which the placement preview follows it.
fn point_at_cell(app: &mut App, cell: IVec2) {
    let config = app.world().resource::<GridConfig>();
    let world = grid_to_world_cfg(cell.as_uvec2().extend(0), config) * config.pixel_scale as f32;
    let window = primary_window(app);
    let mut window = app.world_mut().get_mut::<Window>(window).unwrap();
    let size = Vec2::new(window.width(), window.height());
    // The viewport's y axis points down, the world's up.
    window.set_cursor_position(Some(Vec2::new(
        size.x / 2.0 + world.x,
        size.y / 2.0 - world.y,
    )));
    app.update();
}

/// The placed tower on `cell`.
fn tower_on(app: &mut App, cell: IVec2) -> Option<Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &TowerId)>()
        .iter(world)
        .find(|(_, id)| id.cell == cell)
        .map(|(tower, _)| tower)
}

/// Places a tower of the blueprint `name` on `cell` as the player does:
/// its key, the cursor over the cell, and a left click.
fn place_in_game(app: &mut App, name: &str, cell: IVec2) -> Entity {
    let key = app
        .world()
        .resource::<TowerRegistry>()
        .blueprints
        .iter()
        .find(|blueprint| blueprint.name == name)
        .unwrap_or_else(|| panic!("no blueprint {name}"))
        .key;
    type_key(app, key);
    point_at_cell(app, cell);
    click(app, MouseButton::Left);
    tower_on(app, cell).unwrap_or_else(|| panic!("no {name} placed on {cell}"))
}

/// Cells for towers, free of terrain and of the pile, two apart so that
/// they block no path: a row of them on each side of the pile.
fn free_cells(app: &App, count: usize) -> Vec<IVec2> {
    let config = app.world().resource::<GridConfig>();
    let center = config.center().truncate().as_ivec2();
    let terrain = &app.world().resource::<TerrainMap>().cells;
    [-6, 6]
        .into_iter()
        .flat_map(|dy| {
            (-12..=12)
                .step_by(2)
                .map(move |dx| center + IVec2::new(dx, dy))
        })
        .filter(|cell| !terrain.contains_key(cell))
        .take(count)
        .collect()
}

/// A click places a tower in the whole game, through the camera.
#[test]
fn a_click_places_a_tower_in_the_game() {
    let mut app = game_at_1280x720();
    let cell = free_cells(&app, 1)[0];

    let tower = place_in_game(&mut app, "ScrapGun", cell);

    assert_eq!(component::<TowerState>(&app, tower), &TowerState::Active);
    assert_eq!(component::<TowerId>(&app, tower).serial, 1);
}

/// The autosave of the app.
fn autosave(app: &App) -> &Autosave {
    app.world().resource::<Autosave>()
}

/// The run that the autosave of the app holds.
fn saved_run(app: &App) -> &SavedRun {
    autosave(app)
        .run
        .as_ref()
        .expect("the autosave holds a run")
}

fn phase(app: &App) -> PlayPhase {
    app.world().resource::<State<PlayPhase>>().get().clone()
}

/// Plays the next Classic wave with no enemy, as
/// `a_classic_wave_writes_its_record_and_the_next_building_phase_shows_it`
/// does: `during` runs in it, then the wave ends.
fn play_empty_wave(app: &mut App, during: impl FnOnce(&mut App)) {
    app.world_mut()
        .resource_mut::<NextState<PlayPhase>>()
        .set(PlayPhase::Defending);
    app.update();
    app.world_mut()
        .resource_mut::<WaveManager>()
        .spawn_queue
        .clear();
    during(app);
    update_until(app, |world| {
        *world.resource::<State<GameState>>().get() != GameState::Playing
            || *world.resource::<State<PlayPhase>>().get() == PlayPhase::Building
    });
}

/// Starts a Classic run from the main menu, with Space.
fn start_classic(app: &mut App) {
    type_key(app, KeyCode::Space);
    assert_eq!(game_state(app), GameState::Playing);
}

/// Entering Building in a Classic run writes the run to the autosave: as
/// the run starts, and after each wave, with the record of the wave just
/// played.
#[test]
fn entering_building_in_a_classic_run_writes_the_autosave() {
    let mut app = game_in_menu(Autosave::cleared());
    start_classic(&mut app);

    let run = saved_run(&app);
    assert_eq!(autosave(&app).version, bevy_td_sandbox::save::SAVE_VERSION);
    assert_eq!(run.wave, 0);
    assert_eq!(run.pile.scrap, STARTING_SCRAP);
    let config = app.world().resource::<GridConfig>();
    assert_eq!(
        (run.grid.width, run.grid.height),
        (config.width, config.height)
    );
    assert_eq!(
        run.terrain_map().cells,
        app.world().resource::<TerrainMap>().cells
    );
    assert!(run.stats.wave_records.is_empty());

    play_empty_wave(&mut app, |_| {});

    let run = saved_run(&app);
    assert_eq!(run.wave, 1, "the wave after the one played");
    assert_eq!(run.stats.wave_records.len(), 1, "the wave just played");
    assert_eq!(run.stats.wave_records[0].wave, 1);
}

/// A new Classic run replaces the autosave at its first Building phase.
#[test]
fn a_new_classic_run_replaces_the_autosave() {
    let old = full_autosave();
    let mut app = game_in_menu(old.clone());
    assert_eq!(autosave(&app), &old, "a valid autosave stays");

    start_classic(&mut app);

    let run = saved_run(&app);
    assert_eq!(run.wave, 0);
    assert!(run.towers.is_empty());
    assert_eq!(run.pile.scrap, STARTING_SCRAP);
}

/// Losing a Classic run clears the autosave.
#[test]
fn losing_a_classic_run_clears_the_autosave() {
    let mut app = game_in_menu(Autosave::cleared());
    start_classic(&mut app);
    assert!(autosave(&app).run.is_some());

    play_empty_wave(&mut app, |app| {
        app.world_mut().resource_mut::<PileScrap>().amount = 0;
    });

    assert_eq!(game_state(&app), GameState::GameOver);
    assert_eq!(autosave(&app), &Autosave::cleared());
}

/// Winning a Classic run, by beating its last wave, clears the autosave.
#[test]
fn winning_a_classic_run_clears_the_autosave() {
    let mut app = game_in_menu(Autosave::cleared());
    start_classic(&mut app);
    let last = app.world().resource::<WaveManager>().waves.len() as u32 - 1;
    app.world_mut().resource_mut::<WaveManager>().current_wave = last;

    play_empty_wave(&mut app, |_| {});

    assert_eq!(game_state(&app), GameState::GameOver);
    assert!(
        app.world().resource::<WaveManager>().all_waves_cleared(),
        "won"
    );
    assert_eq!(autosave(&app), &Autosave::cleared());
}

/// An Endless run passes through Building as it starts, and writes no
/// autosave there. It ends without clearing the Classic run's autosave.
#[test]
fn an_endless_run_never_writes_or_clears_the_autosave() {
    let old = full_autosave();
    let mut app = game_in_menu(old.clone());

    type_key(&mut app, KeyCode::KeyE);
    app.update();
    assert_eq!(phase(&app), PlayPhase::Defending);
    assert_eq!(autosave(&app), &old);

    app.world_mut().resource_mut::<PileScrap>().amount = 0;
    update_until(&mut app, |world| {
        *world.resource::<State<GameState>>().get() == GameState::GameOver
    });
    assert_eq!(autosave(&app), &old);
}

/// The main menu's Load line: its text, or `None` while it is hidden.
fn load_line(app: &mut App) -> Option<String> {
    let world = app.world_mut();
    let (text, node) = world
        .query_filtered::<(&Text, &Node), With<LoadOption>>()
        .single(world)
        .expect("the main menu has a Load line");
    (node.display != Display::None).then(|| text.0.clone())
}

/// With an autosave, the main menu shows the wave, the pile's scrap and
/// the towers of its run. Without one, it shows no Load line.
#[test]
fn the_main_menu_names_the_autosave_run() {
    let mut app = game_in_menu(full_autosave());
    assert_eq!(
        load_line(&mut app).as_deref(),
        Some("[L] Load: Wave 5, 340 scrap, 4 towers")
    );

    let mut app = game_in_menu(Autosave::cleared());
    assert_eq!(load_line(&mut app), None);
    type_key(&mut app, KeyCode::KeyL);
    assert_eq!(game_state(&app), GameState::MainMenu, "L loads nothing");
}

/// Why `autosave` can't load in the game `app`, or `None` if it can.
fn load_error(app: &mut App, autosave: &Autosave) -> Option<String> {
    let autosave = autosave.clone();
    app.world_mut()
        .run_system_once(move |names: SaveNames| autosave.check(&names).err())
        .unwrap()
}

/// An autosave that can't load, for the reason that `why` names, is
/// ignored: the game starts with it cleared, the main menu shows no Load
/// line, and L starts nothing. `why` is `None` for a run that does not
/// even read, which loads as no run.
fn assert_ignored_and_cleared(autosave_at_start: Autosave, why: Option<&str>) {
    let mut app = game_in_menu(autosave_at_start.clone());

    let error = load_error(&mut app, &autosave_at_start);
    assert_eq!(
        error
            .as_deref()
            .map(|error| why.is_some_and(|why| error.contains(why))),
        why.map(|_| true),
        "the reason: {error:?}, not {why:?}"
    );
    assert_eq!(autosave(&app), &Autosave::cleared());
    assert_eq!(load_line(&mut app), None);
    type_key(&mut app, KeyCode::KeyL);
    assert_eq!(game_state(&app), GameState::MainMenu);
}

/// A file that is not TOML, and one whose run does not fit the save,
/// both load as no run (bevy_settings skips a field it can't read).
#[test]
fn a_broken_autosave_file_is_ignored_and_cleared() {
    let text = "this is not [[ TOML";
    assert_eq!(autosave_from_file(text), Autosave::default());
    assert_ignored_and_cleared(autosave_from_file(text), None);

    let mut file = autosave_file(&full_autosave());
    file = file.replacen("wave = 4", "wave = \"five\"", 1);
    let broken = autosave_from_file(&file);
    assert_eq!(broken.run, None, "the run does not deserialize");
    assert_ignored_and_cleared(broken, None);
}

#[test]
fn an_autosave_of_another_version_is_ignored_and_cleared() {
    let mut other = full_autosave();
    other.version += 1;
    assert_ignored_and_cleared(other, Some("version 2"));
}

/// The run of [`full_autosave`], changed by `change`.
fn full_autosave_with(change: impl FnOnce(&mut SavedRun)) -> Autosave {
    let mut autosave = full_autosave();
    change(autosave.run.as_mut().unwrap());
    autosave
}

#[test]
fn an_autosave_with_an_unknown_blueprint_is_ignored_and_cleared() {
    assert_ignored_and_cleared(
        full_autosave_with(|run| run.towers[0].id.kind = "Flamethrower".to_string()),
        Some("unknown tower `Flamethrower`"),
    );
    assert_ignored_and_cleared(
        full_autosave_with(|run| {
            run.stats.kills.insert("Dragon".to_string(), 1);
        }),
        Some("unknown enemy `Dragon`"),
    );
}

#[test]
fn an_autosave_with_a_cell_outside_its_grid_is_ignored_and_cleared() {
    assert_ignored_and_cleared(
        full_autosave_with(|run| run.towers[0].id.cell.x = run.grid.width as i32),
        Some("cell (64, 5) is outside its 64x32 grid"),
    );
    assert_ignored_and_cleared(
        full_autosave_with(|run| run.terrain[0].cell.y = -1),
        Some("cell (2, -1) is outside"),
    );
}

#[test]
fn an_autosave_with_a_tier_above_the_maximum_is_ignored_and_cleared() {
    let max = ReloadKind::MAX_TIER;
    assert_ignored_and_cleared(
        full_autosave_with(|run| {
            run.towers[1]
                .tiers
                .insert(ReloadKind::LABEL.to_string(), max + 1);
        }),
        Some(&format!(
            "Mortar #1 (12, 5) is at tier 3 of `Reload`, above its maximum {max}"
        )),
    );
}

/// Each check of a saved run says why it fails, and the run that the
/// checks start from loads.
#[test]
fn each_check_of_a_saved_run_names_why_it_fails() {
    let mut app = game_in_menu(Autosave::cleared());
    assert_eq!(load_error(&mut app, &full_autosave()), None);

    let cases: [(fn(&mut SavedRun), &str); 10] = [
        (|run| run.grid.width = 60, "its grid is 60x32"),
        (|run| run.wave = 20, "wave 21, past the last"),
        (|run| run.pile.radius = 4, "its pile has radius 4"),
        (
            |run| run.towers[1].id.cell = run.towers[0].id.cell,
            "two towers",
        ),
        (
            |run| run.towers[2].id.serial = 2,
            "did not hand out: its last is 1",
        ),
        (|run| run.towers[0].hp = 1.5, "has HP 1.5"),
        (
            |run| {
                run.towers[0].tiers.insert("Turbo".to_string(), 1);
            },
            "unknown upgrade track `Turbo`",
        ),
        (
            |run| {
                run.towers[0].tiers.insert(Primary::LABEL.to_string(), 3);
            },
            "at tier 3 of `Tier`, above its maximum 2",
        ),
        (
            |run| {
                run.towers[0].tiers.insert(Pickup::LABEL.to_string(), 4);
            },
            "at tier 4 of `Pickup`, above its maximum 3",
        ),
        (
            |run| {
                let enemies = &mut run.stats.wave_records[0].enemies;
                enemies.insert("Dragon".to_string(), EnemyCounts::default());
            },
            "unknown enemy `Dragon`",
        ),
    ];
    for (change, why) in cases {
        let error = load_error(&mut app, &full_autosave_with(change));
        assert!(
            error.as_deref().is_some_and(|error| error.contains(why)),
            "{error:?}, not {why:?}"
        );
    }
}

/// Whether no entity has the component `T`.
fn nothing_with<T: Component>(world: &World) -> bool {
    world
        .try_query_filtered::<(), With<T>>()
        .is_none_or(|mut towers| towers.iter(world).next().is_none())
}

/// Inspects `tower` and buys an upgrade with each of `keys`: U, M or L.
fn upgrade_in_game(app: &mut App, tower: Entity, keys: &[KeyCode]) {
    app.insert_resource(InspectedTower(Some(tower)));
    for &key in keys {
        type_key(app, key);
    }
}

/// Sets `tower`'s HP to `fraction` of its max, as an enemy's attacks do:
/// rubble at 0, with a `TowerDamaged` record of the attack.
fn damage_in_game(app: &mut App, tower: Entity, fraction: f32) {
    let id = *component::<TowerId>(app, tower);
    let world = app.world_mut();
    let mut health = world.get_mut::<TowerHealth>(tower).unwrap();
    let dealt = health.current - health.max * fraction;
    health.current = health.max * fraction;
    let destroyed = fraction == 0.0;
    if destroyed {
        *world.get_mut::<TowerState>(tower).unwrap() = TowerState::Rubble;
    }
    world.write_message(TowerDamaged {
        tower: id,
        attacker: Entity::PLACEHOLDER,
        attacker_kind: Some("Brute"),
        raw: dealt,
        dealt,
        destroyed,
    });
}

/// Records that `tower` killed `count` enemies of `kind` in this wave, as
/// a wave's spawns and `check_enemy_death` do.
fn kill_in_game(app: &mut App, tower: Entity, kind: &'static str, count: u32) {
    let source = DamageSource::Tower(*component::<TowerId>(app, tower));
    for _ in 0..count {
        let world = app.world_mut();
        let enemy = world.spawn(EnemyName(kind)).id();
        world.trigger(EnemySpawned {
            entity: enemy,
            wave: 1,
        });
        world.write_message(DamageDealt {
            source,
            target: enemy,
            target_kind: Some(kind),
            raw: 30.0,
            dealt: 30.0,
            overkill: 0.0,
        });
        world.write_message(EnemyKilled {
            enemy,
            kind: Some(kind),
            killer: Some(source),
            shares: vec![(source, 1.0)],
            loot: 5,
        });
        world.resource_mut::<RunStats>().record_kill(kind);
        // What the spawn's observers queued (its `SpawnedAt`), then the end.
        world.flush();
        world.despawn(enemy);
    }
}

/// A Classic run at the Building phase of wave 5, played as a player
/// does: seven tower types at different tiers on each track, the U, M and
/// L upgrades, targeting modes changed, a tower sold, one damaged, one
/// turned to rubble, and kills in each wave. Returns the app and the
/// cells of its towers, the sold one last.
fn play_a_run_to_wave_5() -> (App, Vec<IVec2>) {
    use KeyCode::{KeyL, KeyM, KeyU};
    let mut app = game_at_1280x720();
    app.world_mut().resource_mut::<PileScrap>().amount = 5_000;
    let cells = free_cells(&app, 8);
    let place = |app: &mut App, name, at: usize| place_in_game(app, name, cells[at]);
    let gun = place(&mut app, "ScrapGun", 0);
    let chain = place(&mut app, "Chain Lightning", 1);
    let mortar = place(&mut app, "Mortar", 2);
    let tar_pit = place(&mut app, "TarPit", 3);
    let magnet = place(&mut app, "Magnet", 4);
    let explosive = place(&mut app, "Explosive", 5);
    let railgun = place(&mut app, "Railgun", 6);
    upgrade_in_game(&mut app, gun, &[KeyU, KeyU, KeyM]);
    upgrade_in_game(&mut app, chain, &[KeyU, KeyM, KeyM, KeyM]);
    upgrade_in_game(&mut app, mortar, &[KeyU, KeyL, KeyL, KeyM]);
    upgrade_in_game(&mut app, tar_pit, &[KeyU, KeyM]);
    upgrade_in_game(&mut app, magnet, &[KeyU, KeyU]);
    upgrade_in_game(&mut app, explosive, &[KeyU]);
    for (tower, mode) in [
        (gun, TargetingMode::Closest),
        (chain, TargetingMode::HighestHp),
        (mortar, TargetingMode::FurthestAlongPath),
    ] {
        *app.world_mut().get_mut::<TargetingMode>(tower).unwrap() = mode;
    }
    // The flashes of the upgrades end before any damage, as they do in
    // play: a flash ends on the color it started with.
    update_until(&mut app, nothing_with::<UpgradeFlash>);
    play_empty_wave(&mut app, |app| kill_in_game(app, gun, "Shambler", 3));

    // A second ScrapGun, sold with a right click.
    place(&mut app, "ScrapGun", 7);
    point_at_cell(&mut app, cells[7]);
    click(&mut app, MouseButton::Right);
    assert_eq!(tower_on(&mut app, cells[7]), None, "sold");
    play_empty_wave(&mut app, |app| {
        damage_in_game(app, explosive, 0.5);
        damage_in_game(app, mortar, 0.0);
        kill_in_game(app, chain, "Runner", 2);
    });
    // A repair of the damaged Explosive.
    upgrade_in_game(&mut app, explosive, &[KeyCode::KeyR]);
    update_until(&mut app, nothing_with::<UpgradeFlash>);
    play_empty_wave(&mut app, |app| {
        kill_in_game(app, railgun, "Shambler", 4);
        pick_up_in_game(app, gun, 300);
    });
    play_empty_wave(&mut app, |app| {
        kill_in_game(app, gun, "Runner", 1);
        damage_in_game(app, explosive, 0.5);
    });

    assert_eq!(phase(&app), PlayPhase::Building);
    assert_eq!(app.world().resource::<WaveManager>().current_wave, 4);
    (app, cells)
}

/// Records that the pile picked up the drop, worth `amount`, of a kill by
/// `tower`, as `scrap_magnet_collect` does.
fn pick_up_in_game(app: &mut App, tower: Entity, amount: u32) {
    let killer = DamageSource::Tower(*component::<TowerId>(app, tower));
    let world = app.world_mut();
    world.resource_mut::<PileScrap>().amount += amount;
    world.resource_mut::<PileGrowth>().total += amount;
    world.resource_mut::<RunStats>().scrap_collected += amount;
    world.write_message(ScrapCollected {
        collector: Collector::Pile,
        amount,
        dropped_by: Some(killer),
    });
}

/// The placed towers, by `TowerId`.
fn towers_by_id(app: &mut App) -> std::collections::HashMap<TowerId, Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &TowerId)>()
        .iter(world)
        .map(|(tower, id)| (*id, tower))
        .collect()
}

/// What a load restores of a tower exactly: its identity, state, tiers,
/// cost and look.
#[derive(Debug, PartialEq)]
struct TowerFacts {
    name: &'static str,
    cell: IVec2,
    state: TowerState,
    targeting: Option<TargetingMode>,
    cost: u32,
    base_cost: u32,
    tiers: [Option<u8>; 3],
    position: Vec3,
    color: Color,
    /// Range rings, slow auras, collection auras and targeting labels.
    children: [usize; 4],
}

fn tower_facts(app: &App, tower: Entity) -> TowerFacts {
    let entity = app.world().entity(tower);
    let children: Vec<Entity> = entity
        .get::<Children>()
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    let count = |has: fn(EntityRef) -> bool| {
        children
            .iter()
            .filter(|&&child| has(app.world().entity(child)))
            .count()
    };
    TowerFacts {
        name: entity.get::<TowerName>().unwrap().0,
        cell: entity.get::<GridCell>().unwrap().coord,
        state: *entity.get::<TowerState>().unwrap(),
        targeting: entity.get::<TargetingMode>().copied(),
        cost: entity.get::<TowerCost>().unwrap().0,
        base_cost: entity.get::<BaseCost>().unwrap().0,
        tiers: [
            entity
                .get::<UpgradeTrack<Primary>>()
                .map(|track| track.tier),
            entity.get::<UpgradeTrack<Pickup>>().map(|track| track.tier),
            entity
                .get::<UpgradeTrack<ReloadKind>>()
                .map(|track| track.tier),
        ],
        position: entity.get::<Transform>().unwrap().translation,
        color: entity.get::<Sprite>().unwrap().color,
        children: [
            count(|child| child.contains::<RangeRing>()),
            count(|child| child.contains::<AuraVisual>()),
            count(|child| child.contains::<CollectionAura>()),
            count(|child| child.contains::<TargetingModeLabel>()),
        ],
    }
}

/// The values that a tower's blueprint and tiers give it, and its HP.
fn tower_stats(app: &App, tower: Entity) -> Vec<(&'static str, f32)> {
    let entity = app.world().entity(tower);
    let mut stats = Vec::new();
    if let Some(health) = entity.get::<TowerHealth>() {
        stats.extend([("hp", health.current), ("max hp", health.max)]);
    }
    if let Some(turret) = entity.get::<Turret>() {
        stats.extend([
            ("damage", turret.damage.0),
            ("range", turret.range.0),
            ("cooldown", turret.cooldown.0.duration().as_secs_f32()),
        ]);
    }
    if let Some(aoe) = entity.get::<AoEOnHit>() {
        stats.extend([("aoe radius", aoe.radius), ("aoe damage", aoe.damage)]);
    }
    if let Some(slow) = entity.get::<SlowOnHit>() {
        stats.extend([("slow range", slow.range.0), ("slow", slow.factor)]);
    }
    if let Some(collector) = entity.get::<ScrapCollector>() {
        stats.push(("collect range", collector.range));
    }
    if let Some(chain) = entity.get::<ChainLightning>() {
        stats.extend([
            ("chain damage", chain.damage.0),
            ("chain range", chain.primary_range.0),
            ("arc range", chain.arc_range),
        ]);
    }
    if let Some(cooldown) = entity.get::<ChainCooldown>() {
        stats.push(("chain cooldown", cooldown.timer.duration().as_secs_f32()));
    }
    if let Some(reload) = entity.get::<ReloadSecs>() {
        stats.push(("reload", reload.0));
    }
    stats
}

/// The cells that the nav grid blocks.
fn blocked_cells(app: &mut App) -> HashSet<UVec3> {
    let config = app.world().resource::<GridConfig>();
    let (width, height) = (config.width, config.height);
    let world = app.world_mut();
    let grid = world.query::<&OrdinalGrid>().single(world).unwrap();
    (0..width)
        .flat_map(|x| (0..height).map(move |y| UVec3::new(x, y, 0)))
        .filter(|&cell| grid.nav(cell) == Some(Nav::Impassable))
        .collect()
}

/// The lines of the wave summary on screen.
fn summary_texts(app: &mut App) -> Vec<String> {
    let panel = single_with::<WaveSummaryPanel>(app);
    component::<Children>(app, panel)
        .iter()
        .filter_map(|line| app.world().get::<Text>(line).map(|text| text.0.clone()))
        .collect()
}

/// Sells `tower` as a right click does, and returns the scrap it refunds.
fn sell_for(app: &mut App, tower: Entity) -> u32 {
    let before = wallet(app);
    app.world_mut()
        .run_system_once(move |mut sales: TowerSales| sales.sell(tower))
        .unwrap();
    wallet(app) - before
}

/// The game sounds triggered, from when this is added.
#[derive(Resource, Default)]
struct SoundsPlayed(Vec<GameSound>);

fn note_sound(sound: On<PlaySound>, mut played: ResMut<SoundsPlayed>) {
    played.0.push(sound.0);
}

/// A run saved at wave 5 and loaded with L in a fresh game is the run that
/// was saved: its grid, terrain and nav grid, its pile and wave, each
/// tower with its derived stats and look, its stats and records, the
/// summary of the wave before, and the next serial. The load spends
/// nothing and writes no record.
#[test]
fn l_restores_the_saved_run_in_a_fresh_game() {
    let (mut played, cells) = play_a_run_to_wave_5();
    let saved = autosave(&played).clone();
    let run = saved.run.as_ref().expect("Building wrote the autosave");
    assert_eq!(run.wave, 4, "wave 5");
    assert_eq!(run.towers.len(), 7, "the sold one is gone");
    assert!(run.towers.iter().any(|tower| tower.rubble));
    assert!(run.towers.iter().any(|tower| tower.hp == 0.5));
    assert_eq!(run.stats.wave_records.len(), 4);
    assert_eq!(run.stats.kills.values().sum::<u32>(), 10);
    let scrap = wallet(&played);

    let mut loaded = game_in_menu(saved.clone());
    assert_eq!(
        load_line(&mut loaded),
        Some(format!("[L] Load: Wave 5, {scrap} scrap, 7 towers"))
    );
    loaded
        .init_resource::<SoundsPlayed>()
        .add_observer(note_sound);
    type_key(&mut loaded, KeyCode::KeyL);

    // The load: no scrap spent, no record of a placement, and the
    // autosave that its Building phase writes is the one it loaded.
    assert_eq!(game_state(&loaded), GameState::Playing);
    assert_eq!(phase(&loaded), PlayPhase::Building);
    assert_eq!(wallet(&loaded), scrap);
    assert!(read_messages::<TowerPlaced>(&loaded).is_empty());
    assert!(loaded.world().get_resource::<PendingLoad>().is_none());
    assert_eq!(autosave(&loaded), &saved);
    assert!(
        nothing_with::<UpgradeFlash>(loaded.world()),
        "a load flashes nothing"
    );

    // Both settle: the restored towers take their look, and the flashes of
    // the upgrades bought end.
    for app in [&mut played, &mut loaded] {
        update_until(app, |world| {
            nothing_with::<Restored>(world) && nothing_with::<UpgradeFlash>(world)
        });
    }

    // The grid, its terrain, and the cells the nav grid blocks.
    let grid = |app: &App| {
        let config = app.world().resource::<GridConfig>();
        (config.width, config.height)
    };
    assert_eq!(grid(&loaded), grid(&played));
    assert_eq!(
        loaded.world().resource::<TerrainMap>().cells,
        played.world().resource::<TerrainMap>().cells
    );
    assert_eq!(blocked_cells(&mut loaded), blocked_cells(&mut played));

    // The pile and the wave.
    let pile = |app: &App| {
        let world = app.world();
        (
            world.resource::<PileScrap>().amount,
            world.resource::<PileGrowth>().total,
            world.resource::<PileState>().radius,
            world.resource::<WaveManager>().current_wave,
        )
    };
    assert_eq!(pile(&loaded), pile(&played));

    // Each tower.
    let played_towers = towers_by_id(&mut played);
    let loaded_towers = towers_by_id(&mut loaded);
    let mut ids: Vec<&TowerId> = played_towers.keys().collect();
    ids.sort_by_key(|id| (id.kind, id.serial));
    assert_eq!(
        loaded_towers.keys().collect::<HashSet<_>>(),
        ids.iter().copied().collect::<HashSet<_>>()
    );
    for id in ids {
        let (was, is) = (played_towers[id], loaded_towers[id]);
        assert_eq!(tower_facts(&loaded, is), tower_facts(&played, was), "{id}");
        let (was, is) = (tower_stats(&played, was), tower_stats(&loaded, is));
        assert_eq!(was.len(), is.len(), "{id}: {was:?} {is:?}");
        for ((name, was), (_, is)) in was.iter().zip(&is) {
            assert!(
                (was - is).abs() <= 1e-4 * was.abs().max(1.0),
                "{id} {name}: {is}, saved {was}"
            );
        }
    }

    // A restored rubble tower played no sound and counted no rubble, and
    // the load changed no cell of the nav grid as a placement does.
    assert!(
        !loaded
            .world()
            .resource::<SoundsPlayed>()
            .0
            .contains(&GameSound::TowerDestroyed)
    );
    let diagnostics = loaded.world().resource::<WaveDiagnostics>();
    assert!(diagnostics.towers.rubble.is_empty());
    assert!(diagnostics.towers.placed.is_empty());
    assert_eq!(diagnostics.grid_changes, 0);

    // The stats and the records.
    let stats = |app: &App| {
        let stats = app.world().resource::<RunStats>();
        (
            stats.kills.clone(),
            [
                stats.scrap_collected,
                stats.scrap_spent,
                stats.scrap_refunded,
                stats.scrap_stolen,
                stats.scrap_expired,
                stats.towers_placed,
                stats.upgrades,
                stats.repairs,
                stats.towers_sold,
            ],
        )
    };
    assert_eq!(stats(&loaded), stats(&played));
    let survival = |app: &App| app.world().resource::<RunStats>().survival_time_secs;
    assert!(survival(&loaded) >= saved_run(&loaded).stats.survival_secs);
    assert_eq!(stats(&loaded).1[7], 1, "the repair");
    // The records, with an open time as rubble from the start of the run:
    // each app has its own clock.
    let records = |app: &App| {
        let start = app.world().resource::<RunStats>().start_time;
        let mut records: Vec<TowerRecord> = app
            .world()
            .resource::<TowerRecords>()
            .iter()
            .map(|record| TowerRecord {
                rubble_since: record
                    .rubble_since
                    .map(|since| ((since - start) * 1_000.0).round()),
                ..record.clone()
            })
            .collect();
        records.sort_by_key(|record| (record.id.kind, record.id.serial));
        records
    };
    assert_eq!(records(&loaded), records(&played));
    assert_eq!(records(&loaded).len(), 8, "the sold tower's record stays");
    let gun_record = records(&loaded)
        .into_iter()
        .find(|record| record.id.kind == "ScrapGun" && record.id.serial == 1)
        .unwrap();
    assert!(gun_record.paid_off.is_some(), "{gun_record:?}");
    assert!(
        records(&loaded)
            .iter()
            .any(|record| record.rubble_since.is_some()),
        "the Mortar is still rubble"
    );
    let enemy_types = |app: &App| {
        let mut records: Vec<(&str, EnemyTypeRecord)> = app
            .world()
            .resource::<EnemyTypeRecords>()
            .iter()
            .map(|(kind, record)| (kind, record.clone()))
            .collect();
        records.sort_by_key(|(kind, _)| *kind);
        records
    };
    assert_eq!(enemy_types(&loaded), enemy_types(&played));
    assert_eq!(enemy_types(&loaded).len(), 2, "Shamblers and Runners");
    let waves = |app: &App| {
        let start = app.world().resource::<RunStats>().start_time;
        let mut waves = wave_records(app).to_vec();
        for delta in waves.iter_mut().flat_map(|wave| &mut wave.tower_deltas) {
            delta.rubble_since = delta
                .rubble_since
                .map(|since| ((since - start) * 1_000.0).round());
        }
        waves
    };
    assert_eq!(waves(&loaded), waves(&played));

    // The summary of wave 4, as the first Building phase after it showed.
    let summary = summary_texts(&mut played);
    assert!(summary[0].starts_with("== WAVE 4 DONE"), "{summary:?}");
    assert_eq!(summary_texts(&mut loaded), summary);

    // A sale of a restored tower refunds what it did before the save.
    let gun = TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: cells[0],
    };
    let refund = sell_for(&mut played, played_towers[&gun]);
    assert_eq!(sell_for(&mut loaded, loaded_towers[&gun]), refund);
    assert!(refund > 0);

    // The next ScrapGun gets the serial after the sold one's.
    let next = place_in_game(&mut loaded, "ScrapGun", cells[7]);
    assert_eq!(component::<TowerId>(&loaded, next).serial, 3);
}

/// A Classic pile whose growth passed a step during a wave grows in the
/// first frame of the next Building phase, and sells the tower in its
/// way. The autosave is written as that phase starts, before the pile
/// grows, so a load grows it in its first frame and sells the same tower.
#[test]
fn a_load_grows_the_pile_as_the_saved_run_did() {
    let mut played = game_at_1280x720();
    let center = played
        .world()
        .resource::<GridConfig>()
        .center()
        .truncate()
        .as_ivec2();
    let in_the_way = center + IVec2::X;
    place_in_game(&mut played, "ScrapGun", in_the_way);
    play_empty_wave(&mut played, |app| {
        app.world_mut().resource_mut::<PileGrowth>().total = 1_000;
    });
    let saved = autosave(&played).clone();
    let pile = saved.run.as_ref().unwrap().pile;
    assert_eq!(
        (pile.growth, pile.radius),
        (1_000, 0),
        "saved before it grew"
    );
    assert_eq!(saved.run.as_ref().unwrap().towers.len(), 1);

    let mut loaded = game_in_menu(saved);
    type_key(&mut loaded, KeyCode::KeyL);

    for app in [&mut played, &mut loaded] {
        assert_eq!(app.world().resource::<PileState>().radius, 1);
        assert_eq!(tower_on(app, in_the_way), None, "sold");
    }
    assert_eq!(wallet(&loaded), wallet(&played));
    let sold = |app: &App| {
        let records = app.world().resource::<TowerRecords>();
        records
            .iter()
            .map(|record| record.status)
            .collect::<Vec<_>>()
    };
    assert_eq!(sold(&loaded), [TowerStatus::Sold]);
    assert_eq!(sold(&played), [TowerStatus::Sold]);
}

// ---------------------------------------------------------------------------
// On-screen text is ASCII: the default font has no other glyphs (#165)
// ---------------------------------------------------------------------------

/// Every text of the app: each `Text`, `Text2d` and `TextSpan`, shown or
/// hidden.
fn all_texts(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut texts: Vec<String> = world
        .query::<&Text>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect();
    texts.extend(
        world
            .query::<&Text2d>()
            .iter(world)
            .map(|text| text.0.clone()),
    );
    texts.extend(
        world
            .query::<&TextSpan>()
            .iter(world)
            .map(|text| text.0.clone()),
    );
    texts
}

/// The characters of `texts` that are not ASCII, each with its text, as
/// `'·' (U+00B7) in "Wave 5 · 340 scrap"`.
fn non_ascii(texts: &[String]) -> Vec<String> {
    texts
        .iter()
        .flat_map(|text| {
            let mut chars: Vec<char> = text.chars().filter(|c| !c.is_ascii()).collect();
            chars.sort();
            chars.dedup();
            chars
                .into_iter()
                .map(move |c| format!("{c:?} (U+{:04X}) in {text:?}", c as u32))
        })
        .collect()
}

/// Asserts that `screen` is up, a text of `app` holding `shows`, and that
/// each text is ASCII. The game loads no font, and Bevy's default one has
/// glyphs for ASCII alone: any other character shows as a missing glyph.
fn assert_ascii_screen(app: &mut App, screen: &str, shows: &str) {
    let texts = all_texts(app);
    assert!(
        texts.iter().any(|text| text.contains(shows)),
        "{screen}: no text holds {shows:?}, in {texts:?}"
    );
    let missing = non_ascii(&texts);
    assert!(
        missing.is_empty(),
        "{screen}: the default font has no glyph for {}",
        missing.join(", ")
    );
}

/// The check names each character that the default font can't draw, in
/// a `Text`, a `Text2d` and a `TextSpan`, and nothing else.
#[test]
fn the_ascii_check_names_each_character_the_default_font_lacks() {
    let mut app = App::new();
    app.world_mut()
        .spawn(Text::new("[L] Load: Wave 5 · 340 scrap · 12 towers"));
    app.world_mut().spawn(Text2d::new("10 × 3"));
    app.world_mut().spawn(TextSpan::new("← / →: page"));
    app.world_mut()
        .spawn(Text::new("[L] Load: Wave 5, 340 scrap"));

    let mut missing = non_ascii(&all_texts(&mut app));
    missing.sort();

    assert_eq!(
        missing,
        [
            "'·' (U+00B7) in \"[L] Load: Wave 5 · 340 scrap · 12 towers\"",
            "'×' (U+00D7) in \"10 × 3\"",
            "'←' (U+2190) in \"← / →: page\"",
            "'→' (U+2192) in \"← / →: page\"",
        ]
    );
}

/// Shows each view of the end-of-run report, as Tab does, and each page
/// of its Towers view, and asserts that each is ASCII. The Summary view
/// shows `headline`.
fn assert_each_report_view_is_ascii(app: &mut App, mode: GameMode, headline: &str) {
    for (index, &view) in ReportView::cycle(mode).iter().enumerate() {
        if index > 0 {
            type_key(app, KeyCode::Tab);
        }
        assert_eq!(app.world().resource::<ReportScreen>().view, view);
        let shows = match view {
            ReportView::Summary => headline,
            ReportView::Towers => "TOWERS",
            ReportView::Enemies => "ENEMIES",
            ReportView::Waves => "WAVES",
        };
        assert_ascii_screen(app, &format!("the {view:?} view"), shows);
        if view == ReportView::Towers {
            let pages = tower_pages(app.world().resource::<TowerRecords>().len());
            for page in 2..=pages {
                type_key(app, KeyCode::ArrowRight);
                assert_ascii_screen(
                    app,
                    &format!("page {page} of the Towers view"),
                    &format!("page {page}/{pages}"),
                );
            }
        }
    }
}

/// Every screen of a Classic run is ASCII: the main menu with its Load
/// line, Building with the wave summary, the panel of each tower type,
/// Defending, and each view of the end-of-run report of a won run.
#[test]
fn every_screen_of_a_classic_run_is_ascii() {
    let mut app = game_in_menu(full_autosave());
    assert_ascii_screen(&mut app, "the main menu", "[L] Load: Wave 5");

    // The load's first Building phase shows the summary of its wave 4.
    type_key(&mut app, KeyCode::KeyL);
    assert_ascii_screen(&mut app, "Building", "== WAVE 4 DONE");

    // A tower of each type, damaged so that its panel offers a repair,
    // next to the four of the save, one of them rubble. Each panel shows
    // before and after an upgrade.
    app.world_mut().resource_mut::<PileScrap>().amount = 100_000;
    let names: Vec<&str> = app
        .world()
        .resource::<TowerRegistry>()
        .blueprints
        .iter()
        .map(|blueprint| blueprint.name)
        .collect();
    for (name, cell) in names.iter().zip(free_cells(&app, names.len())) {
        let tower = place_in_game(&mut app, name, cell);
        // A Tar Pit has no HP.
        if let Some(mut health) = app.world_mut().get_mut::<TowerHealth>(tower) {
            health.current = health.max / 2.0;
        }
    }
    type_key(&mut app, KeyCode::Escape);
    let world = app.world_mut();
    let mut towers: Vec<TowerId> = world.query::<&TowerId>().iter(world).copied().collect();
    towers.sort_by_key(|id| (id.kind, id.serial));
    assert_eq!(towers.len(), names.len() + 4);
    for id in towers {
        point_at_cell(&mut app, id.cell);
        click(&mut app, MouseButton::Left);
        let inspected = app.world().resource::<InspectedTower>().0;
        assert_eq!(
            inspected.map(|tower| *component::<TowerId>(&app, tower)),
            Some(id)
        );
        let screen = format!("the panel of {} #{}", id.kind, id.serial);
        let header = format!("== {} (Tier", id.kind);
        assert_ascii_screen(&mut app, &screen, &header);
        type_key(&mut app, Primary::KEY);
        assert_ascii_screen(&mut app, &format!("{screen}, upgraded"), &header);
    }

    play_empty_wave(&mut app, |app| {
        assert_ascii_screen(app, "Defending", "Enemies: ");
    });
    assert_ascii_screen(&mut app, "Building after a wave", "== WAVE 5 DONE");

    let last = app.world().resource::<WaveManager>().waves.len() as u32 - 1;
    app.world_mut().resource_mut::<WaveManager>().current_wave = last;
    play_empty_wave(&mut app, |_| {});
    assert_eq!(game_state(&app), GameState::GameOver);
    assert_ascii_screen(&mut app, "the end of a won run", "YOU SURVIVED");
    assert_each_report_view_is_ascii(&mut app, GameMode::Classic, "Waves Survived");
}

/// Every screen of an Endless run is ASCII: the main menu without a Load
/// line, the HUD, and each view of the end-of-run report of a lost run.
#[test]
fn every_screen_of_an_endless_run_is_ascii() {
    let mut app = game_in_menu(Autosave::cleared());
    assert_ascii_screen(&mut app, "the main menu", "[E] Endless Mode");

    type_key(&mut app, KeyCode::KeyE);
    app.update();
    assert_eq!(phase(&app), PlayPhase::Defending);
    assert_ascii_screen(&mut app, "the Endless HUD", "ENDLESS");

    app.world_mut().resource_mut::<PileScrap>().amount = 0;
    update_until(&mut app, |world| {
        *world.resource::<State<GameState>>().get() == GameState::GameOver
    });
    assert_ascii_screen(&mut app, "the end of a lost run", "GAME OVER");
    assert_each_report_view_is_ascii(&mut app, GameMode::Endless, "Survival Time");
}

/// Each view of the widest end-of-run report is ASCII, with every enemy
/// type and the three pages of its 25 towers.
#[test]
fn every_page_of_the_widest_report_is_ascii() {
    let mut app = report_at_1280x720(ReportView::Summary);
    assert_each_report_view_is_ascii(&mut app, GameMode::Classic, "Waves Survived");
}

use std::marker::PhantomData;
use std::time::Duration;

use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::sprite_render::MeshMaterial2d;
use bevy::ui_widgets::{ActivateOnPress, Button};

use crate::audio::{GameSound, PlaySound};
use crate::common::constants::{GridConfig, TILE_SIZE};
use crate::grid::components::GridCell;
use crate::grid::systems::world_to_grid;
use crate::pile::resources::PileScrap;
use crate::pile::spending::Spending;
use crate::shader::{CircleMaterial, CircleMesh};
use crate::stats::resources::RunStats;
use crate::stats::towers::TowerRecords;
use crate::ui::tower_menu::UNAFFORDABLE_COLOR;

use super::chain_lightning::components::ChainLightning;
use super::components::*;
use super::events::TowerRepaired;
use super::placement::{SelectedTower, spawn_float_text};
use super::targeting::TargetingButton;
use super::tuning::{TowerRules, TowerTypeRules};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const TIER_COLOR_BOOST: [f32; 3] = [0.0, 0.15, 0.3];

const LABEL_COLOR: Color = Color::srgb(0.95, 0.85, 0.5);
const HINT_COLOR: Color = Color::srgb(0.7, 0.65, 0.5);
/// The color of a stat line in the panel.
pub(crate) const STAT_COLOR: Color = Color::srgb(0.6, 0.6, 0.55);

// ---------------------------------------------------------------------------
// Generic upgrade-track machinery
//
// Towers can declare any number of independent upgrade dimensions. Each
// dimension is a zero-sized type implementing `UpgradeKind`. The generic
// `apply_track_upgrade::<K>` system handles the input-driven flow (key
// press, scrap debit, tier bump, message emission, floating-text feedback);
// per-capability scaler systems listen on `UpgradeApplied<K>` and apply
// their domain-specific scaling.
// ---------------------------------------------------------------------------

/// Declares an independent upgrade dimension on a tower (e.g. the "Pickup"
/// track that scales scrap-collection range). Each implementor provides a
/// hotkey, a tier ceiling, presentation hints, and a cost function.
pub trait UpgradeKind: Send + Sync + 'static {
    /// Hotkey that gates `apply_track_upgrade::<Self>`.
    const KEY: KeyCode;
    /// Highest tier value the track can reach (inclusive). The tables of
    /// the track in `Self::Tuning` are validated against it.
    const MAX_TIER: u8;
    /// Human-readable label used by the floating-text feedback. It is also
    /// the track's key in an autosave (`crate::save`), so a new name makes
    /// the saved tiers of the old one unloadable.
    const LABEL: &'static str;
    /// Color of the floating-text feedback shown on upgrade.
    const FLOAT_COLOR: Color;

    /// The resource that holds the track's tables: `TowerTypeRules` for a
    /// track of the shared rules, or the `Tuned` file of the one tower type
    /// with the track. A caller reads it when it needs a cost, so a reload
    /// applies from the next upgrade.
    type Tuning: Resource;

    /// Scrap cost for upgrading FROM `current_tier` to `current_tier + 1`,
    /// from the cost table in `tuning`. `tower` is the tower's `TowerName`,
    /// for a kind whose tables a tower type can override. Receives the
    /// tower's base cost for kinds whose cost scales with the tower's
    /// original price (e.g. the primary tier). Fixed-cost kinds (e.g.
    /// Pickup) ignore `base_cost`.
    fn cost(
        tuning: &Self::Tuning,
        tower: Option<&TowerName>,
        current_tier: u8,
        base_cost: u32,
    ) -> u32;

    /// Floating-text label shown after an upgrade is applied. The default
    /// renders `"{LABEL} {new_tier}"`. Kinds that prefer a 1-indexed display
    /// (like the primary tier) can override.
    fn float_text(new_tier: u8) -> String {
        format!("{} {}", Self::LABEL, new_tier)
    }
}

/// A typed upgrade-tier counter for the dimension `K`. Towers carry one
/// `UpgradeTrack<K>` per dimension they participate in. The shared
/// `apply_track_upgrade::<K>` system increments the counter and emits
/// `UpgradeApplied<K>` on each upgrade.
#[derive(Component, Debug)]
pub struct UpgradeTrack<K: UpgradeKind> {
    pub tier: u8,
    _marker: PhantomData<K>,
}

impl<K: UpgradeKind> Default for UpgradeTrack<K> {
    fn default() -> Self {
        Self {
            tier: 0,
            _marker: PhantomData,
        }
    }
}

/// Broadcast once per upgrade applied on the `K` track. Per-capability
/// scalers listen on this message and apply domain-specific scaling using
/// the `old_tier` / `new_tier` ratio against their own multiplier table.
///
/// **Idempotency contract:** callers (`apply_track_upgrade::<K>`, and a
/// load's `crate::save::restore::restore_track::<K>`) must emit exactly
/// once per tier transition. Per-capability scalers apply ratio math
/// (`live *= MULT[new] / MULT[old]`) and are NOT idempotent — emitting
/// the same message twice double-applies the scaling. The ratio math lets
/// one message jump tiers: a load writes one from tier 0 to the saved
/// tier, and a scaler with an effect of play only (a flash) skips a tower
/// that is `Restored`.
#[derive(Message, Debug)]
pub struct UpgradeApplied<K: UpgradeKind> {
    pub tower: Entity,
    pub old_tier: u8,
    pub new_tier: u8,
    _marker: PhantomData<K>,
}

impl<K: UpgradeKind> UpgradeApplied<K> {
    pub fn new(tower: Entity, old_tier: u8, new_tier: u8) -> Self {
        Self {
            tower,
            old_tier,
            new_tier,
            _marker: PhantomData,
        }
    }
}

/// Generic system: gates on `K::KEY`, validates the inspected tower, debits
/// scrap, bumps `UpgradeTrack<K>.tier`, and emits `UpgradeApplied<K>`.
/// Spawns a floating-text feedback node using `K::float_text` and
/// `K::FLOAT_COLOR`. No gameplay record carries the cost, so it adds it to
/// the tower's `TowerRecords` entry here.
pub fn apply_track_upgrade<K: UpgradeKind>(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    inspected: Res<InspectedTower>,
    mut towers: Query<
        (
            Entity,
            &mut UpgradeTrack<K>,
            &mut TowerCost,
            &BaseCost,
            &Transform,
            &TowerState,
            Option<&TowerId>,
            Option<&TowerName>,
        ),
        With<Tower>,
    >,
    mut pile_scrap: ResMut<PileScrap>,
    spending: Spending,
    mut run_stats: Option<ResMut<RunStats>>,
    mut tower_records: Option<ResMut<TowerRecords>>,
    mut writer: MessageWriter<UpgradeApplied<K>>,
    tuning: Res<K::Tuning>,
) {
    if !keyboard.just_pressed(K::KEY) {
        return;
    }
    let Some(entity) = inspected.0 else { return };
    let Ok((tower_entity, mut track, mut cost, base_cost, transform, tower_state, id, name)) =
        towers.get_mut(entity)
    else {
        return;
    };

    if !tower_state.is_operational() {
        return;
    }

    if track.tier >= K::MAX_TIER {
        return;
    }

    let ucost = K::cost(&tuning, name, track.tier, base_cost.0);
    if !spending.can_afford(&pile_scrap, ucost) {
        return;
    }

    pile_scrap.amount -= ucost;
    cost.0 += ucost;
    if let Some(run_stats) = run_stats.as_mut() {
        run_stats.scrap_spent += ucost;
        run_stats.upgrades += 1;
    }
    if let (Some(records), Some(id)) = (tower_records.as_mut(), id) {
        records.count_upgrade(id, ucost);
    }
    let old_tier = track.tier;
    track.tier += 1;
    let new_tier = track.tier;

    writer.write(UpgradeApplied::<K>::new(tower_entity, old_tier, new_tier));

    spawn_float_text(
        &mut commands,
        K::float_text(new_tier),
        K::FLOAT_COLOR,
        transform.translation.truncate(),
    );
}

// ---------------------------------------------------------------------------
// Panel section registry
//
// The upgrade panel is composed of a fixed shared header (tower name + stats)
// followed by a sorted list of `PanelSection`s. Each section owns its own
// queries/lookups via `&mut World` access and renders zero or more text rows
// as children of the panel entity. Per-tower modules can register sections
// for their own interactive controls without touching the shared panel
// system.
// ---------------------------------------------------------------------------

/// One contributor to the upgrade panel. Sections render in ascending order
/// of `order`. The render function receives full world access at sync time
/// (queued via `Commands::queue`) so it can read any components on the
/// `tower` entity and spawn UI rows as children of the `panel` entity.
/// `spendable` is the scrap a purchase may spend now
/// ([`Spending::spendable`]): a cost above it shows as unaffordable.
#[derive(Clone, Copy)]
pub struct PanelSection {
    pub order: i32,
    pub render: fn(world: &mut World, panel: Entity, tower: Entity, spendable: u32),
}

/// Resource-backed list of panel sections. Per-tower (or per-capability)
/// plugins push their `PanelSection` on Startup; the shared
/// `update_upgrade_panel` system iterates the list at render time.
#[derive(Resource, Default)]
pub struct PanelSections {
    sections: Vec<PanelSection>,
}

impl PanelSections {
    /// Add a section, keeping the list sorted by `order` (lower runs first
    /// = appears higher in the panel).
    pub fn add(&mut self, section: PanelSection) {
        self.sections.push(section);
        self.sections.sort_by_key(|s| s.order);
    }

    /// Iterate sections in render order.
    pub fn iter(&self) -> impl Iterator<Item = &PanelSection> {
        self.sections.iter()
    }
}

// ---------------------------------------------------------------------------
// Built-in upgrade kinds
// ---------------------------------------------------------------------------

/// The primary combat-tier upgrade dimension (key U). Cost scales with the
/// tower's base cost via a per-tier multiplier table. Damage, range,
/// cooldown, AOE, slow factor, and HP all scale via per-capability scalers
/// listening on `UpgradeApplied<Primary>`. Its tables are
/// `TowerRules::primary`, of the tower's type.
#[derive(Debug)]
pub struct Primary;

impl UpgradeKind for Primary {
    const KEY: KeyCode = KeyCode::KeyU;
    const MAX_TIER: u8 = 2;
    const LABEL: &'static str = "Tier";
    const FLOAT_COLOR: Color = Color::srgb(0.9, 0.8, 0.2);

    type Tuning = TowerTypeRules;

    fn cost(
        rules: &TowerTypeRules,
        tower: Option<&TowerName>,
        current_tier: u8,
        base_cost: u32,
    ) -> u32 {
        let cost_mult = &rules.of_tower(tower).primary.cost_mult;
        (base_cost as f32 * cost_mult[current_tier as usize]) as u32
    }

    fn float_text(new_tier: u8) -> String {
        // Primary tier is displayed 1-indexed in the panel header, so the
        // floating-text feedback uses the same convention.
        format!("Tier {}", new_tier + 1)
    }
}

/// The scrap pickup upgrade dimension. Towers with `UpgradeTrack<Pickup>`
/// can spend scrap (M key) to expand their collection radius. Its tables
/// are `TowerRules::pickup`, of the tower's type. The Scrap Magnet tower has
/// no such track.
#[derive(Debug)]
pub struct Pickup;

impl UpgradeKind for Pickup {
    const KEY: KeyCode = KeyCode::KeyM;
    const MAX_TIER: u8 = 3;
    const LABEL: &'static str = "Pickup";
    const FLOAT_COLOR: Color = Color::srgb(0.4, 0.7, 1.0);

    type Tuning = TowerTypeRules;

    fn cost(
        rules: &TowerTypeRules,
        tower: Option<&TowerName>,
        current_tier: u8,
        _base_cost: u32,
    ) -> u32 {
        rules.of_tower(tower).pickup.costs[current_tier as usize]
    }
}

/// Per-capability scaler for the Pickup track: scales `ScrapCollector.range`
/// using the pickup-tier ratio and refreshes the collection-aura ring. A
/// tower that a load restores has no ring yet in its first frame.
pub fn scale_pickup_on_track(
    mut events: MessageReader<UpgradeApplied<Pickup>>,
    mut commands: Commands,
    mut towers: Query<(
        &mut ScrapCollector,
        Option<&Children>,
        Option<&CollectionAuraRingConfig>,
        Option<&TowerName>,
    )>,
    collection_auras: Query<Entity, With<CollectionAura>>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((mut collector, children, aura_config, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let range = &rules.of_tower(name).pickup.range;
        collector.range *= tier_ratio(range, ev.old_tier, ev.new_tier);

        for &child in children.into_iter().flatten() {
            if collection_auras.contains(child) {
                commands.entity(child).despawn();
            }
        }

        let color = aura_config
            .map(|c| c.color)
            .unwrap_or(crate::common::constants::COLLECTION_AURA_COLOR);
        let new_range = collector.range;
        let mut ecmds = commands.entity(ev.tower);
        ecmds.remove::<CollectionAuraRingConfig>();
        ecmds.insert(CollectionAuraRingConfig {
            range: new_range,
            color,
        });
    }
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

/// Tracks which placed tower the player is currently inspecting.
#[derive(Resource, Default)]
pub struct InspectedTower(pub Option<Entity>);

// ---------------------------------------------------------------------------
// UI marker
// ---------------------------------------------------------------------------

#[derive(Component)]
pub struct UpgradePanel;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn tier_color(base: Color, tier: u8) -> Color {
    let Srgba {
        red,
        green,
        blue,
        alpha,
    } = Srgba::from(base);
    let boost = TIER_COLOR_BOOST[tier as usize];
    Color::srgba(
        (red + boost).min(1.0),
        (green + boost).min(1.0),
        (blue + boost).min(1.0),
        alpha,
    )
}

/// Compute tower sprite color based on health degradation + tier.
pub fn degradation_color(base: Color, tier: u8, health: &TowerHealth) -> Color {
    use crate::common::constants::RUBBLE_TOWER_COLOR;
    let eff = health.effectiveness();
    let tc = tier_color(base, tier);
    if eff >= 1.0 {
        tc
    } else if eff >= 0.75 {
        darken(tc, 0.15)
    } else if eff > 0.0 {
        darken(tc, 0.35)
    } else {
        RUBBLE_TOWER_COLOR
    }
}

fn darken(color: Color, amount: f32) -> Color {
    let Srgba {
        red,
        green,
        blue,
        alpha,
    } = Srgba::from(color);
    Color::srgba(
        (red - amount).max(0.0),
        (green - amount).max(0.0),
        (blue - amount).max(0.0),
        alpha,
    )
}

/// Scrap refund when selling a tower: `sell_refund_percent` of its total
/// investment.
pub(crate) fn sell_refund(rules: &TowerRules, total_cost: u32) -> u32 {
    total_cost * rules.sell_refund_percent / 100
}

/// Scrap cost to fully repair a tower. Rubble towers cost more.
pub(crate) fn repair_cost(rules: &TowerRules, base_cost: u32, is_rubble: bool) -> u32 {
    let frac = if is_rubble {
        rules.repair_rubble_cost_frac
    } else {
        rules.repair_cost_frac
    };
    (base_cost as f32 * frac) as u32
}

// ---------------------------------------------------------------------------
// Per-capability tier scalers
//
// Each scaler reads `UpgradeApplied<Primary>` and mutates only the capability it owns,
// using ratio math against its own multiplier table. Towers without the
// capability are absent from the per-scaler query and skipped automatically.
// ---------------------------------------------------------------------------

/// Compute the ratio between two tiers in the same multiplier table.
fn tier_ratio(mults: &[f32], old_tier: u8, new_tier: u8) -> f32 {
    mults[new_tier as usize] / mults[old_tier as usize]
}

/// Scale a `Turret`'s damage, range, and cooldown for the new tier.
pub fn scale_turret_on_tier(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut towers: Query<(&mut Turret, Option<&TowerName>)>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((mut turret, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let primary = &rules.of_tower(name).primary;
        turret.damage.0 *= tier_ratio(&primary.damage, ev.old_tier, ev.new_tier);
        turret.range.0 *= tier_ratio(&primary.range, ev.old_tier, ev.new_tier);
        let cur_secs = turret.cooldown.0.duration().as_secs_f32();
        let new_secs = cur_secs * tier_ratio(&primary.cooldown, ev.old_tier, ev.new_tier);
        turret
            .cooldown
            .0
            .set_duration(Duration::from_secs_f32(new_secs));
    }
}

/// Scale an `AoEOnHit`'s blast radius and explosion damage for the new tier.
pub fn scale_aoe_on_tier(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut towers: Query<(&mut AoEOnHit, Option<&TowerName>)>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((mut aoe, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let primary = &rules.of_tower(name).primary;
        aoe.radius *= tier_ratio(&primary.aoe_radius, ev.old_tier, ev.new_tier);
        aoe.damage *= tier_ratio(&primary.damage, ev.old_tier, ev.new_tier);
    }
}

/// Scale a `SlowOnHit`'s aura range and slow factor for the new tier.
pub fn scale_slow_on_tier(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut towers: Query<(&mut SlowOnHit, Option<&TowerName>)>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((mut slow, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let primary = &rules.of_tower(name).primary;
        slow.range.0 *= tier_ratio(&primary.range, ev.old_tier, ev.new_tier);
        slow.factor *= tier_ratio(&primary.slow, ev.old_tier, ev.new_tier);
    }
}

/// Scale `TowerHealth.max` for the new tier while preserving the current
/// damage fraction (a tower at 50% HP stays at 50% HP after upgrading).
pub fn scale_health_on_tier(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut towers: Query<(&mut TowerHealth, Option<&TowerName>)>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((mut health, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let primary = &rules.of_tower(name).primary;
        let frac = health.fraction();
        health.max *= tier_ratio(&primary.hp, ev.old_tier, ev.new_tier);
        health.current = health.max * frac;
    }
}

// ---------------------------------------------------------------------------
// Systems
// ---------------------------------------------------------------------------

/// Left-click a placed tower (when not in placement mode) to inspect it.
/// Escape clears the inspection. Targeting mode is changed via inline buttons
/// in the upgrade panel — no world-space radial menu.
pub fn inspect_tower(
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    towers: Query<(Entity, &GridCell, &TowerState), With<Tower>>,
    selected: Res<SelectedTower>,
    mut inspected: ResMut<InspectedTower>,
    config: Res<GridConfig>,
) {
    if keyboard.just_pressed(KeyCode::Escape) && selected.index.is_none() {
        inspected.0 = None;
        return;
    }

    // Entering placement mode clears inspection.
    if selected.is_changed() && selected.index.is_some() {
        inspected.0 = None;
    }

    // Left-click when no tower selected for placement.
    if !mouse.just_pressed(MouseButton::Left) || selected.index.is_some() {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Ok((camera, cam_transform)) = cameras.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(cam_transform, cursor_pos) else {
        return;
    };
    let Some(grid_pos) = world_to_grid(world_pos, &config) else {
        inspected.0 = None;
        return;
    };

    if let Some((entity, _, _)) = towers
        .iter()
        .find(|(_, gc, s)| s.is_placed() && gc.coord == grid_pos)
    {
        inspected.0 = Some(entity);
    } else {
        inspected.0 = None;
    }
}

/// Per-capability scaler that handles the visual side of a primary-tier
/// upgrade: refreshes the range/aura ring config (so visuals scale with
/// the new range) and triggers the white-flash sprite tween into the new
/// tier color. Stat scaling lives in the other `scale_*_on_tier` systems.
/// A tier that a load restores refreshes the rings but does not flash:
/// `settle_restored_towers` gives the tower its color.
#[allow(clippy::type_complexity)]
pub fn scale_primary_visuals_on_upgrade(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut commands: Commands,
    mut towers: Query<(
        &TowerColor,
        Option<&Children>,
        &mut Sprite,
        Option<&RangeRingConfig>,
        Option<&SlowAuraRingConfig>,
        Option<&TowerName>,
        Has<Restored>,
    )>,
    range_rings: Query<Entity, With<RangeRing>>,
    aura_visuals: Query<Entity, With<AuraVisual>>,
    rules: Res<TowerTypeRules>,
) {
    for ev in events.read() {
        let Ok((tower_color, children, mut sprite, range_ring, aura_ring, name, restored)) =
            towers.get_mut(ev.tower)
        else {
            continue;
        };

        // Despawn old ring children before re-inserting configs.
        for &child in children.into_iter().flatten() {
            if range_rings.contains(child) || aura_visuals.contains(child) {
                commands.entity(child).despawn();
            }
        }

        let range = &rules.of_tower(name).primary.range;
        let range_ratio = tier_ratio(range, ev.old_tier, ev.new_tier);
        let mut ecmds = commands.entity(ev.tower);
        if let Some(rr) = range_ring {
            ecmds.remove::<RangeRingConfig>();
            ecmds.insert(RangeRingConfig {
                range: rr.range * range_ratio,
                color: rr.color,
            });
        }
        if let Some(ar) = aura_ring {
            ecmds.remove::<SlowAuraRingConfig>();
            ecmds.insert(SlowAuraRingConfig {
                range: ar.range * range_ratio,
                color: ar.color,
            });
        }

        if restored {
            continue;
        }
        // Visual feedback: white flash tweening into the new tier color.
        let new_color = tier_color(tower_color.0, ev.new_tier);
        sprite.color = Color::WHITE;
        ecmds.insert(UpgradeFlash {
            timer: Timer::from_seconds(0.15, TimerMode::Once),
            target_color: new_color,
        });
    }
}

/// When a tower WITHOUT `UpgradeTrack<Pickup>` (i.e. ScrapMagnet) gets a
/// primary-tier upgrade, sync its `ScrapCollector.range` to the new aura
/// range stored on `SlowOnHit.range` — ScrapMagnet's collector and slow
/// aura share a radius. Towers WITH `UpgradeTrack<Pickup>` manage collection
/// range via `scale_pickup_on_track`.
pub fn sync_collector_on_upgrade(
    mut towers: Query<
        (&SlowOnHit, &mut ScrapCollector, &TowerState),
        (
            With<Tower>,
            Without<UpgradeTrack<Pickup>>,
            Changed<UpgradeTrack<Primary>>,
        ),
    >,
) {
    for (slow, mut collector, tower_state) in &mut towers {
        if !tower_state.is_placed() {
            continue;
        }
        collector.range = slow.range.0;
    }
}

/// Color of the floating "Repaired!" over a repaired tower.
pub const REPAIR_TEXT_COLOR: Color = Color::srgb(0.3, 0.9, 0.3);

/// Press R to repair the inspected damaged tower. No gameplay record
/// carries a repair, so it counts the repair and its cost in the tower's
/// `TowerRecords` entry, which ends the tower's time as rubble.
#[allow(clippy::type_complexity)]
pub fn apply_repair(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    inspected: Res<InspectedTower>,
    mut towers: Query<
        (
            Entity,
            &mut TowerHealth,
            &BaseCost,
            &TowerColor,
            &UpgradeTrack<Primary>,
            &mut Sprite,
            &Transform,
            &mut TowerState,
            Option<&TowerId>,
            Option<&TowerName>,
        ),
        With<Tower>,
    >,
    mut pile_scrap: ResMut<PileScrap>,
    spending: Spending,
    mut run_stats: Option<ResMut<RunStats>>,
    mut tower_records: Option<ResMut<TowerRecords>>,
    rules: Res<TowerTypeRules>,
    time: Res<Time>,
) {
    if !keyboard.just_pressed(KeyCode::KeyR) {
        return;
    }
    let Some(entity) = inspected.0 else { return };
    let Ok((
        entity,
        mut health,
        base_cost,
        tower_color,
        tier,
        mut sprite,
        transform,
        mut tower_state,
        id,
        name,
    )) = towers.get_mut(entity)
    else {
        return;
    };

    if !tower_state.is_placed() {
        return;
    }

    // No-op if already at full HP.
    if health.current >= health.max {
        return;
    }

    let is_rubble = *tower_state == TowerState::Rubble;
    let repair_cost = repair_cost(rules.of_tower(name), base_cost.0, is_rubble);

    if !spending.can_afford(&pile_scrap, repair_cost) {
        return;
    }

    pile_scrap.amount -= repair_cost;
    if let Some(run_stats) = run_stats.as_mut() {
        run_stats.scrap_spent += repair_cost;
        run_stats.repairs += 1;
    }
    if let (Some(records), Some(id)) = (tower_records.as_mut(), id) {
        records.count_repair(id, repair_cost, time.elapsed_secs());
    }

    health.current = health.max;

    if is_rubble {
        *tower_state = TowerState::Active;
        // Per-capability observers listen on `TowerRepaired` to re-insert
        // their ring config components, retriggering the reactive ring
        // spawners.
        commands.trigger(TowerRepaired { entity });
    }

    // Visual: white flash restoring to healthy tier color.
    let healthy_color = tier_color(tower_color.0, tier.tier);
    sprite.color = Color::WHITE;
    commands.entity(entity).insert(UpgradeFlash {
        timer: Timer::from_seconds(0.15, TimerMode::Once),
        target_color: healthy_color,
    });

    commands.trigger(PlaySound(GameSound::TowerRepaired));

    spawn_float_text(
        &mut commands,
        "Repaired!".into(),
        REPAIR_TEXT_COLOR,
        transform.translation.truncate(),
    );
}

/// Animate the upgrade flash: hold white, then restore target color.
pub fn animate_upgrade_flash(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut Sprite, &mut UpgradeFlash)>,
) {
    for (entity, mut sprite, mut flash) in &mut query {
        flash.timer.tick(time.delta());
        if flash.timer.is_finished() {
            sprite.color = flash.target_color;
            commands.entity(entity).remove::<UpgradeFlash>();
        }
    }
}

// ---------------------------------------------------------------------------
// Selection ring
// ---------------------------------------------------------------------------

/// Spawn / despawn the selection ring when InspectedTower changes.
pub fn manage_selection_ring(
    mut commands: Commands,
    inspected: Res<InspectedTower>,
    existing_rings: Query<Entity, With<SelectionRing>>,
    circle_mesh: Res<CircleMesh>,
    mut materials: ResMut<Assets<CircleMaterial>>,
) {
    if !inspected.is_changed() {
        return;
    }

    // Despawn old ring(s).
    for ring in &existing_rings {
        commands.entity(ring).despawn();
    }

    // Spawn new ring on inspected tower.
    let Some(entity) = inspected.0 else { return };
    let mat = materials.add(CircleMaterial {
        color: Color::srgba(1.0, 1.0, 1.0, 0.35),
        softness: 0.15,
        fill_fade: 0.0,
        ripple_speed: 0.6,
        time: 0.0,
    });
    commands.entity(entity).with_child((
        SelectionRing,
        Mesh2d(circle_mesh.0.clone()),
        MeshMaterial2d(mat),
        Transform::from_translation(Vec3::new(0.0, 0.0, -0.05))
            .with_scale(Vec3::splat(TILE_SIZE + 6.0)),
    ));
}

// ---------------------------------------------------------------------------
// Upgrade panel UI
// ---------------------------------------------------------------------------

pub fn setup_upgrade_panel(mut commands: Commands) {
    commands.spawn((
        crate::ui::tower_menu::panel_node(crate::ui::tower_menu::PanelAnchor::BottomRight),
        Visibility::Hidden,
        UpgradePanel,
    ));
}

// ---------------------------------------------------------------------------
// PanelStats writers
// ---------------------------------------------------------------------------

/// HP color thresholds: green > 50%, yellow > 25%, red otherwise; dark red for rubble.
fn hp_color(state: &TowerState, health: &TowerHealth) -> Color {
    if *state == TowerState::Rubble {
        Color::srgb(0.5, 0.2, 0.2)
    } else if health.fraction() > 0.5 {
        Color::srgb(0.3, 0.8, 0.3)
    } else if health.fraction() > 0.25 {
        Color::srgb(0.9, 0.8, 0.2)
    } else {
        Color::srgb(0.9, 0.3, 0.3)
    }
}

/// Reactively repopulate `PanelStats.common` and `PanelStats.next_tier` for any
/// tower whose stats changed, and for every tower when `TowerTypeRules`
/// changes: the next-tier preview reads the tables of the tower's type.
/// Tower-type-agnostic:
/// handles HP, DMG, RNG, FIRE RATE (turret), AOE, SLOW, COLLECT — everything
/// driven by shared components. Per-tower extras (e.g. Chain Lightning's ARC)
/// are written by per-tower systems into `PanelStats.extra`.
///
/// DMG and RNG are sourced from whichever capability owns them: `Turret` for
/// projectile turrets, `ChainLightning` for chain towers, or `SlowOnHit` for
/// pure aura towers (which only have a range).
#[allow(clippy::type_complexity)]
pub fn rebuild_common_stats(
    mut towers: Query<
        (
            Entity,
            &mut PanelStats,
            &UpgradeTrack<Primary>,
            Option<&Turret>,
            Option<&ChainLightning>,
            Option<&AoEOnHit>,
            Option<&SlowOnHit>,
            Option<&TowerHealth>,
            Option<&ScrapCollector>,
            &TowerState,
            Option<&TowerName>,
        ),
        With<Tower>,
    >,
    changed: Query<
        (),
        (
            With<Tower>,
            Or<(
                Changed<Turret>,
                Changed<ChainLightning>,
                Changed<UpgradeTrack<Primary>>,
                Changed<TowerHealth>,
                Changed<AoEOnHit>,
                Changed<SlowOnHit>,
                Changed<ScrapCollector>,
            )>,
        ),
    >,
    rules: Res<TowerTypeRules>,
) {
    for (entity, mut panel, tier, turret, chain, aoe, slow, health, collector, tower_state, name) in
        &mut towers
    {
        if !rules.is_changed() && !panel.is_added() && !changed.contains(entity) {
            continue;
        }
        panel.common.clear();
        panel.next_tier_common.clear();

        if let Some(h) = health {
            let value = if *tower_state == TowerState::Rubble {
                "RUBBLE".to_string()
            } else {
                format!("{:.1}/{:.1}", h.current, h.max)
            };
            panel.common.push(StatLine {
                label: "HP",
                value,
                color: hp_color(tower_state, h),
            });
        }

        // DMG comes from whichever firing capability is present.
        if let Some(t) = turret {
            panel.common.push(StatLine {
                label: "DMG",
                value: format!("{:.0}", t.damage.0),
                color: STAT_COLOR,
            });
        } else if let Some(c) = chain {
            panel.common.push(StatLine {
                label: "DMG",
                value: format!("{:.0}", c.damage.0),
                color: STAT_COLOR,
            });
        }

        // RNG comes from the primary-range field of whichever capability owns
        // it. Pure aura towers (TarPit, ScrapMagnet) advertise their slow
        // aura's range as RNG.
        if let Some(t) = turret {
            panel.common.push(StatLine {
                label: "RNG",
                value: format!("{:.0}", t.range.0),
                color: STAT_COLOR,
            });
        } else if let Some(c) = chain {
            panel.common.push(StatLine {
                label: "RNG",
                value: format!("{:.0}", c.primary_range.0),
                color: STAT_COLOR,
            });
        } else if let Some(s) = slow {
            panel.common.push(StatLine {
                label: "RNG",
                value: format!("{:.0}", s.range.0),
                color: STAT_COLOR,
            });
        }

        if let Some(t) = turret {
            panel.common.push(StatLine {
                label: "FIRE RATE",
                value: format!("{:.2}s", t.cooldown.0.duration().as_secs_f32()),
                color: STAT_COLOR,
            });
        }

        if let Some(a) = aoe {
            panel.common.push(StatLine {
                label: "AOE",
                value: format!("{:.0} radius", a.radius),
                color: STAT_COLOR,
            });
        }

        if let Some(s) = slow {
            panel.common.push(StatLine {
                label: "SLOW",
                value: format!("{:.0}%", (1.0 - s.factor) * 100.0),
                color: STAT_COLOR,
            });
        }

        if let Some(c) = collector {
            panel.common.push(StatLine {
                label: "COLLECT",
                value: format!("{:.0}", c.range),
                color: STAT_COLOR,
            });
        }

        if tier.tier < Primary::MAX_TIER {
            let cur = tier.tier;
            let next = cur + 1;
            let primary = &rules.of_tower(name).primary;
            let dmg_ratio = tier_ratio(&primary.damage, cur, next);
            let rng_ratio = tier_ratio(&primary.range, cur, next);
            let aoe_ratio = tier_ratio(&primary.aoe_radius, cur, next);

            // Only preview DMG for towers that actually deal damage. Compute
            // the next-tier value as a ratio of the current capability value.
            if let Some(t) = turret {
                panel.next_tier_common.push(StatLine {
                    label: "DMG",
                    value: format!("{:.0}", t.damage.0 * dmg_ratio),
                    color: STAT_COLOR,
                });
            } else if let Some(c) = chain {
                panel.next_tier_common.push(StatLine {
                    label: "DMG",
                    value: format!("{:.0}", c.damage.0 * dmg_ratio),
                    color: STAT_COLOR,
                });
            }
            // RNG preview applies to any tower with a range capability.
            if let Some(t) = turret {
                panel.next_tier_common.push(StatLine {
                    label: "RNG",
                    value: format!("{:.0}", t.range.0 * rng_ratio),
                    color: STAT_COLOR,
                });
            } else if let Some(c) = chain {
                panel.next_tier_common.push(StatLine {
                    label: "RNG",
                    value: format!("{:.0}", c.primary_range.0 * rng_ratio),
                    color: STAT_COLOR,
                });
            } else if let Some(s) = slow {
                panel.next_tier_common.push(StatLine {
                    label: "RNG",
                    value: format!("{:.0}", s.range.0 * rng_ratio),
                    color: STAT_COLOR,
                });
            }
            if let Some(a) = aoe
                && a.radius > 0.0
            {
                panel.next_tier_common.push(StatLine {
                    label: "AOE",
                    value: format!("{:.0}", a.radius * aoe_ratio),
                    color: STAT_COLOR,
                });
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Upgrade panel render
// ---------------------------------------------------------------------------

/// Spawn a single text line as a panel child.
fn spawn_text_line(
    parent: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    color: Color,
    font_size: f32,
) {
    parent.spawn((
        Text::new(text.into()),
        TextColor(color),
        TextFont {
            font_size: FontSize::Px(font_size),
            ..default()
        },
    ));
}

/// Format a stat line as `LABEL: value`.
fn format_stat(line: &StatLine) -> String {
    format!("{}: {}", line.label, line.value)
}

// ---------------------------------------------------------------------------
// Default panel sections
//
// Sections receive `&mut World` access (via `Commands::queue`) so they can
// look up arbitrary components on the inspected tower without forcing the
// shared panel system to query them. Each section spawns its UI as direct
// child entities of the panel, using the world helpers below.
// ---------------------------------------------------------------------------

/// Spawn a text node and attach it as a child of `panel`. World-based
/// equivalent of `spawn_text_line` for use inside `Commands::queue` closures.
fn spawn_text_line_world(
    world: &mut World,
    panel: Entity,
    text: impl Into<String>,
    color: Color,
    font_size: f32,
) {
    let child = world
        .spawn((
            Text::new(text.into()),
            TextColor(color),
            TextFont {
                font_size: FontSize::Px(font_size),
                ..default()
            },
        ))
        .id();
    world.entity_mut(panel).add_child(child);
}

/// Spawn the targeting-button row (C/H/L/F) as a child of `panel`.
/// World-based equivalent of `spawn_targeting_buttons`.
fn spawn_targeting_buttons_world(
    world: &mut World,
    panel: Entity,
    tower: Entity,
    current_mode: TargetingMode,
) {
    let row = world
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(4.0),
            margin: UiRect::top(Val::Px(2.0)),
            ..default()
        })
        .id();

    for &mode in &TargetingMode::ALL {
        let bg = if mode == current_mode {
            Color::srgba(0.3, 0.7, 0.3, 0.8)
        } else {
            Color::srgba(0.2, 0.2, 0.2, 0.7)
        };
        let btn = world
            .spawn((
                Button,
                ActivateOnPress,
                Hovered::default(),
                Node {
                    width: Val::Px(28.0),
                    height: Val::Px(22.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(bg),
                TargetingButton { tower, mode },
            ))
            .id();
        let label = world
            .spawn((
                Text::new(mode.label()),
                TextColor(Color::WHITE),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
            ))
            .id();
        world.entity_mut(btn).add_child(label);
        world.entity_mut(row).add_child(btn);
    }
    world.entity_mut(panel).add_child(row);
}

/// Targeting-mode label + button row. Renders only on towers with a
/// `TargetingMode` component.
fn render_targeting_section(world: &mut World, panel: Entity, tower: Entity, _spendable: u32) {
    let Some(mode) = world.entity(tower).get::<TargetingMode>().copied() else {
        return;
    };
    spawn_text_line_world(
        world,
        panel,
        format!("TARGET: {}", mode.name()),
        STAT_COLOR,
        13.0,
    );
    spawn_targeting_buttons_world(world, panel, tower, mode);
}

/// Pickup upgrade button. Towers with `UpgradeTrack<Pickup>` show the next
/// upgrade cost; towers with a `ScrapCollector` but no track show MAX.
fn render_pickup_section(world: &mut World, panel: Entity, tower: Entity, spendable: u32) {
    let entity_ref = world.entity(tower);
    let track_tier = entity_ref.get::<UpgradeTrack<Pickup>>().map(|t| t.tier);
    let has_collector = entity_ref.contains::<ScrapCollector>();
    let base_cost = entity_ref.get::<BaseCost>().map(|c| c.0).unwrap_or(0);
    let name = entity_ref.get::<TowerName>();

    let line = if let Some(tier) = track_tier {
        if tier < Pickup::MAX_TIER {
            let rules = world.resource::<TowerTypeRules>();
            let mcost = Pickup::cost(rules, name, tier, base_cost);
            let mcost_color = if spendable >= mcost {
                LABEL_COLOR
            } else {
                UNAFFORDABLE_COLOR
            };
            Some((format!("[M] Pickup: ${mcost}"), mcost_color))
        } else {
            Some(("PICKUP: MAX".to_string(), Color::srgb(0.4, 0.7, 1.0)))
        }
    } else if has_collector {
        Some(("PICKUP: MAX".to_string(), Color::srgb(0.4, 0.7, 1.0)))
    } else {
        None
    };

    if let Some((text, color)) = line {
        spawn_text_line_world(world, panel, text, color, 13.0);
    }
}

/// Repair button. Renders only on towers with a `TowerHealth` that is below
/// max. Cost depends on whether the tower is rubble or merely damaged.
fn render_repair_section(world: &mut World, panel: Entity, tower: Entity, spendable: u32) {
    let entity_ref = world.entity(tower);
    let Some(health) = entity_ref.get::<TowerHealth>() else {
        return;
    };
    if health.current >= health.max {
        return;
    }
    let Some(base_cost) = entity_ref.get::<BaseCost>().map(|c| c.0) else {
        return;
    };
    let Some(tower_state) = entity_ref.get::<TowerState>().copied() else {
        return;
    };

    let is_rubble = tower_state == TowerState::Rubble;
    let rules = world.resource::<TowerTypeRules>();
    let rcost = repair_cost(
        rules.of_tower(entity_ref.get::<TowerName>()),
        base_cost,
        is_rubble,
    );
    let repair_color = if spendable >= rcost {
        LABEL_COLOR
    } else {
        UNAFFORDABLE_COLOR
    };
    spawn_text_line_world(
        world,
        panel,
        format!("[R] Repair: ${rcost}"),
        repair_color,
        13.0,
    );
}

/// Sell hint, shown on every placed tower. Reads `TowerCost` for the refund
/// amount.
fn render_sell_section(world: &mut World, panel: Entity, tower: Entity, _spendable: u32) {
    let entity_ref = world.entity(tower);
    let Some(cost) = entity_ref.get::<TowerCost>().map(|c| c.0) else {
        return;
    };
    let rules = world.resource::<TowerTypeRules>();
    let refund = sell_refund(rules.of_tower(entity_ref.get::<TowerName>()), cost);
    spawn_text_line_world(
        world,
        panel,
        format!("[RMB] Sell: +${refund}"),
        HINT_COLOR,
        11.0,
    );
}

/// Register the four built-in panel sections (targeting, pickup, repair,
/// sell). Step 7 of issue #81 keeps these in shared code; future steps can
/// move them into per-tower plugins.
pub fn register_default_panel_sections(mut sections: ResMut<PanelSections>) {
    sections.add(PanelSection {
        order: 100,
        render: render_targeting_section,
    });
    sections.add(PanelSection {
        order: 200,
        render: render_pickup_section,
    });
    sections.add(PanelSection {
        order: 300,
        render: render_repair_section,
    });
    sections.add(PanelSection {
        order: 400,
        render: render_sell_section,
    });
}

/// Rebuild the upgrade panel contents when the inspected tower changes.
///
/// A reload rebuilds it too, since its costs come from tuning files: the
/// rules of the tower's type (`TowerTypeRules`, which changes on a reload
/// of the shared file or of a tower file), or a tower file's own tables,
/// such as the Mortar's reload costs. `TowerStatsPlugin` sets the
/// blueprint's cost on each reload of a tower file, so `TowerRegistry`
/// changes.
///
/// Renders the shared header + `PanelStats` (common + extra stat lines) plus
/// the hardcoded primary-tier upgrade button. All other interactive controls
/// are contributed via `PanelSections`; sections render at sync time with
/// full world access so they can query their own components.
#[allow(clippy::type_complexity)]
pub fn update_upgrade_panel(
    mut commands: Commands,
    inspected: Res<InspectedTower>,
    towers: Query<
        (
            &TowerName,
            &UpgradeTrack<Primary>,
            &BaseCost,
            &PanelStats,
            &TowerState,
        ),
        With<Tower>,
    >,
    panel_stats_check: Query<(), (With<Tower>, Changed<PanelStats>)>,
    mut panel_query: Query<(Entity, &mut Visibility), With<UpgradePanel>>,
    pile_scrap: Res<PileScrap>,
    spending: Spending,
    rules: Res<TowerTypeRules>,
    registry: Res<TowerRegistry>,
) {
    let Ok((panel_entity, mut vis)) = panel_query.single_mut() else {
        return;
    };

    // Rebuild when something relevant changes.
    let panel_stats_changed = inspected.0.is_some_and(|e| panel_stats_check.contains(e));
    if !panel_stats_changed
        && !inspected.is_changed()
        && !pile_scrap.is_changed()
        && !spending.is_changed()
        && !rules.is_changed()
        && !registry.is_changed()
    {
        return;
    }

    let Some(entity) = inspected.0 else {
        *vis = Visibility::Hidden;
        return;
    };

    let Ok((name, tier, base_cost, panel, tower_state)) = towers.get(entity) else {
        *vis = Visibility::Hidden;
        return;
    };

    if !tower_state.is_placed() {
        *vis = Visibility::Hidden;
        return;
    }

    *vis = Visibility::Inherited;

    commands.entity(panel_entity).despawn_related::<Children>();

    // Capture the data the deferred section pass will need.
    let spendable = spending.spendable(&pile_scrap);
    let tower = entity;

    commands.entity(panel_entity).with_children(|parent| {
        // Header
        spawn_text_line(
            parent,
            format!(
                "== {} (Tier {}/{}) ==",
                name.0,
                tier.tier + 1,
                Primary::MAX_TIER + 1
            ),
            LABEL_COLOR,
            15.0,
        );

        // Current stats: common (shared) + extra (per-tower).
        for line in panel.common.iter().chain(panel.extra.iter()) {
            spawn_text_line(parent, format_stat(line), line.color, 13.0);
        }

        // Upgrade button / next-tier preview / max-tier banner. Stays
        // hardcoded for now; step 9 will migrate it to a panel section.
        if *tower_state == TowerState::Rubble {
            spawn_text_line(
                parent,
                "\nREPAIR REQUIRED",
                Color::srgb(0.9, 0.3, 0.3),
                13.0,
            );
        } else if tier.tier < Primary::MAX_TIER {
            let preview = panel
                .next_tier_common
                .iter()
                .chain(panel.next_tier_extra.iter())
                .map(|l| format!("{} {}", l.label, l.value))
                .collect::<Vec<_>>()
                .join("  ");
            if !preview.is_empty() {
                spawn_text_line(
                    parent,
                    format!("\nNext: {preview}"),
                    Color::srgb(0.8, 0.75, 0.4),
                    13.0,
                );
            }

            let ucost = Primary::cost(&rules, Some(name), tier.tier, base_cost.0);
            let cost_color = if spendable >= ucost {
                LABEL_COLOR
            } else {
                UNAFFORDABLE_COLOR
            };
            spawn_text_line(parent, format!("[U] Upgrade: ${ucost}"), cost_color, 13.0);
        } else {
            spawn_text_line(parent, "\nMAX TIER", Color::srgb(0.4, 0.9, 0.4), 13.0);
        }
    });

    // Run registered panel sections at the next sync point. Sections see
    // full world access so they can query their own components without
    // forcing the shared system to do so. The ESC hint is appended last.
    commands.queue(move |world: &mut World| {
        let sections: Vec<PanelSection> = world.resource::<PanelSections>().sections.clone();
        for section in &sections {
            (section.render)(world, panel_entity, tower, spendable);
        }
        spawn_text_line_world(world, panel_entity, "[ESC] Close", HINT_COLOR, 11.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{insert_tower_rules, tower_rules, tower_type_rules};
    use crate::tower::tuning::TowerRulesOverride;

    // -- Primary::cost --

    #[test]
    fn primary_cost_tier_0() {
        // Tier 0→1: base_cost * cost_mult[0] (1.0)
        assert_eq!(Primary::cost(&tower_type_rules(), None, 0, 100), 100);
    }

    #[test]
    fn primary_cost_tier_1() {
        // Tier 1→2: base_cost * cost_mult[1] (1.5)
        assert_eq!(Primary::cost(&tower_type_rules(), None, 1, 100), 150);
    }

    /// The scalers read the tables of the tower's type: a type that
    /// overrides `primary.damage` scales by its own table, and a tower of
    /// another type, or without a `TowerName`, by the shared one.
    #[test]
    fn scalers_read_the_tables_of_the_towers_type() {
        let mut app = scaler_test_app();
        app.add_systems(Update, scale_turret_on_tier);
        let mut rules = TowerRulesOverride::default();
        rules.primary.damage = Some(vec![1.0, 3.0, 4.0]);
        app.world_mut()
            .resource_mut::<TowerTypeRules>()
            .set_override("ScrapGun", rules);
        let turret = || Turret::new(Damage(10.0), Range(100.0), 1.0, 0.1);
        let towers = [
            app.world_mut()
                .spawn((turret(), TowerName("ScrapGun")))
                .id(),
            app.world_mut().spawn((turret(), TowerName("Railgun"))).id(),
            app.world_mut().spawn(turret()).id(),
        ];

        for tower in towers {
            app.world_mut()
                .write_message(UpgradeApplied::<Primary>::new(tower, 0, 1));
        }
        app.update();

        let damage = towers.map(|tower| app.world().get::<Turret>(tower).unwrap().damage.0);
        assert_eq!(damage, [30.0, 14.0, 14.0], "10 × 3.0, then 10 × 1.4");
    }

    // -- Pickup --

    #[test]
    fn pickup_float_text_names_the_pickup() {
        assert_eq!(Pickup::float_text(2), "Pickup 2");
    }

    // -- per-capability scalers (UpgradeApplied<Primary>) --

    fn scaler_test_app() -> App {
        let mut app = App::new();
        app.add_message::<UpgradeApplied<Primary>>();
        insert_tower_rules(&mut app);
        app
    }

    #[test]
    fn scale_turret_applies_tier_ratio() {
        let mut app = scaler_test_app();
        app.add_systems(Update, scale_turret_on_tier);

        let entity = app
            .world_mut()
            .spawn(Turret::new(Damage(10.0), Range(100.0), 1.0, 0.1))
            .id();

        app.world_mut()
            .write_message(UpgradeApplied::<Primary>::new(entity, 0, 1));
        app.update();

        let turret = app.world().get::<Turret>(entity).unwrap();
        // Tier 0→1: damage *1.4, range *1.1, cooldown *0.85.
        assert!((turret.damage.0 - 14.0).abs() < 1e-4);
        assert!((turret.range.0 - 110.0).abs() < 1e-4);
        assert!(
            (turret.cooldown.0.duration().as_secs_f32() - 0.85).abs() < 1e-4,
            "cooldown was {:?}",
            turret.cooldown.0.duration()
        );
    }

    #[test]
    fn scalers_are_not_idempotent() {
        // The scalers apply ratio math (live *= MULT[new]/MULT[old]) and are
        // intentionally NOT idempotent. Emitting the same `UpgradeApplied`
        // twice double-applies the scaling. This is a contract: callers
        // (i.e. `apply_track_upgrade`) must emit exactly once per tier
        // transition.
        let mut app = scaler_test_app();
        app.add_systems(Update, scale_turret_on_tier);

        let entity = app
            .world_mut()
            .spawn(Turret::new(Damage(10.0), Range(100.0), 1.0, 0.1))
            .id();

        // Two identical messages → ratio applied twice.
        app.world_mut()
            .write_message(UpgradeApplied::<Primary>::new(entity, 0, 1));
        app.world_mut()
            .write_message(UpgradeApplied::<Primary>::new(entity, 0, 1));
        app.update();

        let turret = app.world().get::<Turret>(entity).unwrap();
        // 10.0 * 1.4 * 1.4 = 19.6, NOT 14.0 (the idempotent answer).
        assert!(
            (turret.damage.0 - 19.6).abs() < 1e-3,
            "expected double-application 19.6, got {}",
            turret.damage.0
        );
    }

    #[test]
    fn scale_health_preserves_fraction() {
        let mut app = scaler_test_app();
        app.add_systems(Update, scale_health_on_tier);

        // Tower at 50% HP before upgrade.
        let entity = app
            .world_mut()
            .spawn(TowerHealth {
                current: 50.0,
                max: 100.0,
            })
            .id();

        app.world_mut()
            .write_message(UpgradeApplied::<Primary>::new(entity, 0, 1));
        app.update();

        let h = app.world().get::<TowerHealth>(entity).unwrap();
        // Tier 0→1: max *1.4 = 140.0; fraction preserved at 50% → current = 70.0.
        assert!((h.max - 140.0).abs() < 1e-4);
        assert!((h.current - 70.0).abs() < 1e-4);
        assert!((h.fraction() - 0.5).abs() < 1e-4);
    }

    // -- rebuild_common_stats --

    /// The value of the next-tier preview line `label` of `tower`.
    fn next_tier(app: &App, tower: Entity, label: &str) -> String {
        let panel = app.world().get::<PanelStats>(tower).unwrap();
        let line = panel.next_tier_common.iter().find(|l| l.label == label);
        line.unwrap_or_else(|| panic!("no {label} preview"))
            .value
            .clone()
    }

    /// A change of `TowerTypeRules` (a reload of the shared file or of a
    /// tower file) rebuilds the next-tier preview of a tower whose
    /// components did not change, and no other update does.
    #[test]
    fn reloaded_rules_rebuild_the_next_tier_preview() {
        let mut app = App::new();
        insert_tower_rules(&mut app);
        app.add_systems(Update, rebuild_common_stats);
        let tower = app
            .world_mut()
            .spawn((
                Tower,
                TowerState::Active,
                UpgradeTrack::<Primary>::default(),
                Turret::new(Damage(10.0), Range(100.0), 1.0, 0.1),
                PanelStats::default(),
            ))
            .id();
        app.update();
        assert_eq!(next_tier(&app, tower, "DMG"), "14", "10 × 1.4 / 1.0");

        app.world_mut()
            .get_mut::<PanelStats>(tower)
            .unwrap()
            .next_tier_common = Vec::new();
        app.update();
        assert!(
            app.world()
                .get::<PanelStats>(tower)
                .unwrap()
                .next_tier_common
                .is_empty(),
            "nothing changed, so nothing is rebuilt"
        );

        let mut rules = tower_rules();
        rules.primary.damage = vec![1.0, 1.5, 2.0];
        app.world_mut()
            .resource_mut::<TowerTypeRules>()
            .set_shared(rules);
        app.update();
        assert_eq!(next_tier(&app, tower, "DMG"), "15", "10 × 1.5 / 1.0");
    }

    /// The HP row shows current and max HP with one decimal, and a rubble
    /// tower shows `RUBBLE`.
    #[test]
    fn hp_row_shows_one_decimal() {
        let mut app = App::new();
        insert_tower_rules(&mut app);
        app.add_systems(Update, rebuild_common_stats);
        let mut spawn = |state: TowerState, current: f32| {
            app.world_mut()
                .spawn((
                    Tower,
                    state,
                    UpgradeTrack::<Primary>::default(),
                    TowerHealth {
                        current,
                        max: 150.0,
                    },
                    PanelStats::default(),
                ))
                .id()
        };
        let damaged = spawn(TowerState::Active, 112.5);
        let full = spawn(TowerState::Active, 150.0);
        let rubble = spawn(TowerState::Rubble, 0.0);
        app.update();

        let hp = |tower: Entity| {
            let panel = app.world().get::<PanelStats>(tower).unwrap();
            let line = panel.common.iter().find(|l| l.label == "HP");
            line.expect("no HP row").value.clone()
        };
        assert_eq!(hp(damaged), "112.5/150.0");
        assert_eq!(hp(full), "150.0/150.0");
        assert_eq!(hp(rubble), "RUBBLE");
    }

    // -- sell_refund --

    #[test]
    fn sell_refund_sixty_percent() {
        assert_eq!(sell_refund(&tower_rules(), 100), 60);
        assert_eq!(sell_refund(&tower_rules(), 150), 90);
    }

    #[test]
    fn sell_refund_zero_cost() {
        assert_eq!(sell_refund(&tower_rules(), 0), 0);
    }

    // -- repair_cost --

    #[test]
    fn repair_cost_damaged() {
        // repair_cost_frac: 0.3
        assert_eq!(repair_cost(&tower_rules(), 100, false), 30);
    }

    #[test]
    fn repair_cost_rubble() {
        // repair_rubble_cost_frac: 0.5
        assert_eq!(repair_cost(&tower_rules(), 100, true), 50);
    }

    // -- tier_color --

    #[test]
    fn tier_color_base_unchanged() {
        let base = Color::srgb(0.5, 0.5, 0.5);
        let result = tier_color(base, 0);
        let Srgba {
            red, green, blue, ..
        } = Srgba::from(result);
        assert!((red - 0.5).abs() < 0.001);
        assert!((green - 0.5).abs() < 0.001);
        assert!((blue - 0.5).abs() < 0.001);
    }

    #[test]
    fn tier_color_clamped_at_one() {
        let bright = Color::srgb(0.95, 0.95, 0.95);
        let result = tier_color(bright, 2); // boost = 0.3
        let Srgba {
            red, green, blue, ..
        } = Srgba::from(result);
        assert_eq!(red, 1.0);
        assert_eq!(green, 1.0);
        assert_eq!(blue, 1.0);
    }

    // -- degradation_color --

    #[test]
    fn degradation_full_health_returns_tier_color() {
        let base = Color::srgb(0.5, 0.5, 0.5);
        let health = TowerHealth {
            current: 100.0,
            max: 100.0,
        };
        let result = degradation_color(base, 0, &health);
        let expected = tier_color(base, 0);
        assert_eq!(result, expected);
    }

    #[test]
    fn degradation_zero_health_returns_rubble() {
        use crate::common::constants::RUBBLE_TOWER_COLOR;
        let health = TowerHealth {
            current: 0.0,
            max: 100.0,
        };
        let result = degradation_color(Color::WHITE, 0, &health);
        assert_eq!(result, RUBBLE_TOWER_COLOR);
    }
}

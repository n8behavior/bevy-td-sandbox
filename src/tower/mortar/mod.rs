//! Mortar — heavy artillery turret with a unique reload phase.
//!
//! Mortar is the issue #81 acceptance scaffold: a tower added entirely
//! inside `src/tower/mortar/` plus one line in `tower/mod.rs`. It exercises
//! every extension point introduced by the refactor:
//!
//! - **Unique behavioral phase**: `Reloading` holds the turret in `Idle`
//!   between shots via `block_mortar_during_reload`.
//! - **Unique stat**: `ReloadSecs` is the live reload duration.
//! - **Unique upgrade dimension**: `ReloadKind` (key L) shrinks the reload
//!   time via `apply_track_upgrade::<ReloadKind>` + `scale_reload_on_track`,
//!   and an autosave keeps its tier (`TrackSavePlugin::<ReloadKind>`).
//! - **Custom-fire observer**: `mortar_fire_observer` runs on
//!   `TowerWantsToFire` and inserts `Reloading` after spawning the
//!   projectile. Mortars carry the `CustomFire` marker so the default fire
//!   observer skips them.
//! - **Panel section**: `render_mortar_section` adds the `[L] Reload`
//!   button to the upgrade panel.

pub mod components;
pub mod systems;

use std::time::Duration;

use bevy::audio::Volume;
use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::save::restore::TrackSavePlugin;
use crate::states::{GameState, PlayPhase};
use crate::tower::components::*;
use crate::tower::events::TowerFired;
use crate::tower::tuning::{
    AoeStats, TowerRulesOverride, TowerStats, TowerStatsPlugin, TowerTypeRules, require_cost,
    require_costs, require_multipliers,
};
use crate::tower::upgrade::{Pickup, Primary, UpgradeApplied, UpgradeTrack, apply_track_upgrade};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

use components::{Mortar, ReloadKind, ReloadSecs};

const FIRE_HZ: f32 = 165.0;
const FIRE_MS: u64 = 320;
const FIRE_VOLUME: f32 = 0.45;

/// The Mortar's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MortarStats {
    pub cost: u32,
    pub damage: f32,
    pub range: f32,
    pub cooldown: f32,
    pub aim_tolerance: f32,
    pub aoe: AoeStats,
    /// Seconds after each shot before the Mortar can aim again.
    pub reload: f32,
    pub reload_upgrade: ReloadTables,
    pub collect_range: f32,
    pub projectile_speed: f32,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

/// The tables of the Mortar's reload upgrade ([`ReloadKind`]).
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReloadTables {
    /// The scrap cost of each upgrade.
    pub costs: Vec<u32>,
    /// `ReloadSecs` at each tier, times `reload`, from tier 0.
    pub reload: Vec<f32>,
}

impl TuningData for MortarStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        require_positive("cooldown", self.cooldown)?;
        require_positive("aim_tolerance", self.aim_tolerance)?;
        self.aoe.validate()?;
        require_positive("reload", self.reload)?;
        require_costs::<ReloadKind, _>("reload_upgrade.costs", &self.reload_upgrade.costs)?;
        require_multipliers::<ReloadKind>("reload_upgrade.reload", &self.reload_upgrade.reload)?;
        require_positive("collect_range", self.collect_range)?;
        require_positive("projectile_speed", self.projectile_speed)
    }
}

impl TowerStats for MortarStats {
    const NAME: &'static str = "Mortar";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

#[derive(Resource)]
struct FireSound(Handle<Pitch>);

pub struct MortarPlugin;

impl Plugin for MortarPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, MortarStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<MortarStats>::default())
            .add_plugins(TrackSavePlugin::<ReloadKind>::default())
            .add_message::<UpgradeApplied<ReloadKind>>()
            .add_systems(
                Startup,
                (register, init_fire_sound, systems::register_mortar_section),
            )
            .add_observer(systems::mortar_fire_observer)
            .add_observer(on_tower_fired)
            .add_systems(
                FixedUpdate,
                systems::block_mortar_during_reload
                    .before(crate::tower::systems::turret_state_machine)
                    .run_if(in_state(GameState::Playing))
                    .run_if(in_state(PlayPhase::Defending)),
            )
            .add_systems(
                Update,
                (
                    systems::tick_reload,
                    (
                        apply_track_upgrade::<ReloadKind>,
                        systems::scale_reload_on_track,
                    )
                        .chain(),
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

fn init_fire_sound(mut commands: Commands, mut pitches: ResMut<Assets<Pitch>>) {
    let handle = pitches.add(Pitch::new(FIRE_HZ, Duration::from_millis(FIRE_MS)));
    commands.insert_resource(FireSound(handle));
}

fn on_tower_fired(
    trigger: On<TowerFired>,
    mortars: Query<(), With<Mortar>>,
    sound: Res<FireSound>,
    mut commands: Commands,
) {
    if mortars.contains(trigger.entity) {
        commands.spawn((
            AudioPlayer::<Pitch>(sound.0.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(FIRE_VOLUME)),
        ));
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<MortarStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: MortarStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.55, 0.4, 0.25),
        ui_color: Color::srgb(0.85, 0.6, 0.35),
        shape: Shape::Hexagon,
        key: KeyCode::Digit7,
        special_label: "RELOAD",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.55, 0.4, 0.25);
            cmds.insert((
                Mortar,
                CustomFire,
                BlocksNav,
                TargetingMode::default(),
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                UpgradeTrack::<ReloadKind>::default(),
                UpgradeTrack::<Pickup>::default(),
                TowerName(MortarStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<MortarStats>>().0.clone();
                let rules = entity.resource::<TowerTypeRules>().of(MortarStats::NAME);
                let health = TowerHealth::for_cost(stats.cost, rules);
                entity.insert((
                    Turret::new(
                        Damage(stats.damage),
                        Range(stats.range),
                        stats.cooldown,
                        stats.aim_tolerance,
                    ),
                    RangeRingConfig {
                        range: stats.range,
                        color: Color::srgba(0.85, 0.55, 0.2, 0.15),
                    },
                    ProjectileVisuals {
                        speed: stats.projectile_speed,
                        color: Color::srgb(0.95, 0.7, 0.4),
                        size: Vec2::splat(8.0),
                        trail_color: Color::srgb(0.85, 0.55, 0.25),
                        trail_interval: 0.04,
                        particle_size: 5.0,
                        particle_lifetime: 0.35,
                    },
                    AoEOnHit {
                        radius: stats.aoe.radius,
                        damage: stats.aoe.damage,
                    },
                    ReloadSecs(stats.reload),
                    ScrapCollector {
                        range: stats.collect_range,
                    },
                    CollectionAuraRingConfig {
                        range: stats.collect_range,
                        color: COLLECTION_AURA_COLOR,
                    },
                    BaseCost(stats.cost),
                    health,
                ));
            });
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{
        assert_cost, assert_turret, blueprint_cost, component, spawn_tower, tower_app,
    };
    use crate::tuning::parse;

    fn file_stats() -> MortarStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn bad_reload_tables_are_named() {
        let mut stats = file_stats();
        stats.reload_upgrade.costs.push(240);
        let err = stats.validate().unwrap_err();
        assert!(err.contains("`reload_upgrade.costs`"), "{err}");

        let mut stats = file_stats();
        stats.reload_upgrade.reload.pop();
        let err = stats.validate().unwrap_err();
        assert!(err.contains("`reload_upgrade.reload`"), "{err}");

        let mut stats = file_stats();
        stats.reload_upgrade.reload[2] = 0.0;
        let err = stats.validate().unwrap_err();
        assert!(err.contains("`reload_upgrade.reload[2]`"), "{err}");
    }

    #[test]
    fn spawned_mortar_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "Mortar");
        let stats = file_stats();

        assert_turret(
            &app,
            tower,
            stats.damage,
            stats.range,
            stats.cooldown,
            stats.aim_tolerance,
        );
        let aoe = component::<AoEOnHit>(&app, tower);
        assert_eq!(
            (aoe.radius, aoe.damage),
            (stats.aoe.radius, stats.aoe.damage),
            "AoEOnHit"
        );
        assert_eq!(
            component::<ReloadSecs>(&app, tower).0,
            stats.reload,
            "ReloadSecs"
        );
        let visuals = component::<ProjectileVisuals>(&app, tower);
        assert_eq!(visuals.speed, stats.projectile_speed, "ProjectileVisuals");
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_cost(&app, tower, stats.cost);
        assert_eq!(blueprint_cost(&app, "Mortar"), stats.cost);
    }
}

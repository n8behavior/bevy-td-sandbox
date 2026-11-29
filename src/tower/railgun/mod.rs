use std::time::Duration;

use bevy::audio::Volume;
use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::tower::components::*;
use crate::tower::events::TowerFired;
use crate::tower::tuning::{
    TowerRulesOverride, TowerStats, TowerStatsPlugin, TowerTypeRules, require_cost,
};
use crate::tower::upgrade::{Pickup, Primary, UpgradeTrack};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

const FIRE_HZ: f32 = 2200.0;
const FIRE_MS: u64 = 50;
const FIRE_VOLUME: f32 = 0.3;

#[derive(Component)]
pub struct Railgun;

/// The Railgun's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RailgunStats {
    pub cost: u32,
    pub damage: f32,
    pub range: f32,
    pub cooldown: f32,
    pub aim_tolerance: f32,
    pub collect_range: f32,
    pub projectile_speed: f32,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

impl TuningData for RailgunStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        require_positive("cooldown", self.cooldown)?;
        require_positive("aim_tolerance", self.aim_tolerance)?;
        require_positive("collect_range", self.collect_range)?;
        require_positive("projectile_speed", self.projectile_speed)
    }
}

impl TowerStats for RailgunStats {
    const NAME: &'static str = "Railgun";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

#[derive(Resource)]
struct FireSound(Handle<Pitch>);

pub struct RailgunPlugin;

impl Plugin for RailgunPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, RailgunStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<RailgunStats>::default())
            .add_systems(Startup, (register, init_fire_sound))
            .add_observer(on_tower_fired);
    }
}

fn init_fire_sound(mut commands: Commands, mut pitches: ResMut<Assets<Pitch>>) {
    let handle = pitches.add(Pitch::new(FIRE_HZ, Duration::from_millis(FIRE_MS)));
    commands.insert_resource(FireSound(handle));
}

fn on_tower_fired(
    trigger: On<TowerFired>,
    railguns: Query<(), With<Railgun>>,
    sound: Res<FireSound>,
    mut commands: Commands,
) {
    if railguns.contains(trigger.entity) {
        commands.spawn((
            AudioPlayer::<Pitch>(sound.0.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(FIRE_VOLUME)),
        ));
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<RailgunStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: RailgunStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.6, 0.65, 0.75),
        ui_color: Color::srgb(0.75, 0.8, 0.9),
        shape: Shape::Pill,
        key: KeyCode::Digit4,
        special_label: "",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.6, 0.65, 0.75);
            cmds.insert((
                Railgun,
                BlocksNav,
                TargetingMode::default(),
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                UpgradeTrack::<Pickup>::default(),
                TowerName(RailgunStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<RailgunStats>>().0.clone();
                let rules = entity.resource::<TowerTypeRules>().of(RailgunStats::NAME);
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
                        color: Color::srgba(0.6, 0.6, 0.0, 0.15),
                    },
                    ProjectileVisuals {
                        speed: stats.projectile_speed,
                        color: Color::srgb(0.6, 0.8, 1.0),
                        size: Vec2::new(10.0, 4.0),
                        trail_color: Color::srgb(0.4, 0.7, 1.0),
                        trail_interval: 0.008,
                        particle_size: 6.0,
                        particle_lifetime: 0.4,
                    },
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

    fn file_stats() -> RailgunStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_railgun_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "Railgun");
        let stats = file_stats();

        assert_turret(
            &app,
            tower,
            stats.damage,
            stats.range,
            stats.cooldown,
            stats.aim_tolerance,
        );
        let visuals = component::<ProjectileVisuals>(&app, tower);
        assert_eq!(visuals.speed, stats.projectile_speed, "ProjectileVisuals");
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_cost(&app, tower, stats.cost);
        assert_eq!(blueprint_cost(&app, "Railgun"), stats.cost);
    }
}

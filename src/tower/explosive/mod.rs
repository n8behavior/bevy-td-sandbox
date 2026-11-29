use std::time::Duration;

use bevy::audio::Volume;
use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::tower::components::*;
use crate::tower::events::TowerFired;
use crate::tower::tuning::{
    AoeStats, TowerRulesOverride, TowerStats, TowerStatsPlugin, TowerTypeRules, require_cost,
};
use crate::tower::upgrade::{Pickup, Primary, UpgradeTrack};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

const FIRE_HZ: f32 = 110.0;
const FIRE_MS: u64 = 250;
const FIRE_VOLUME: f32 = 0.4;

#[derive(Component)]
pub struct Explosive;

/// The Explosive tower's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ExplosiveStats {
    pub cost: u32,
    pub damage: f32,
    pub range: f32,
    pub cooldown: f32,
    pub aim_tolerance: f32,
    pub aoe: AoeStats,
    pub collect_range: f32,
    pub projectile_speed: f32,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

impl TuningData for ExplosiveStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        require_positive("cooldown", self.cooldown)?;
        require_positive("aim_tolerance", self.aim_tolerance)?;
        self.aoe.validate()?;
        require_positive("collect_range", self.collect_range)?;
        require_positive("projectile_speed", self.projectile_speed)
    }
}

impl TowerStats for ExplosiveStats {
    const NAME: &'static str = "Explosive";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

#[derive(Resource)]
struct FireSound(Handle<Pitch>);

pub struct ExplosivePlugin;

impl Plugin for ExplosivePlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, ExplosiveStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<ExplosiveStats>::default())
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
    explosives: Query<(), With<Explosive>>,
    sound: Res<FireSound>,
    mut commands: Commands,
) {
    if explosives.contains(trigger.entity) {
        commands.spawn((
            AudioPlayer::<Pitch>(sound.0.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(FIRE_VOLUME)),
        ));
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<ExplosiveStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: ExplosiveStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.9, 0.3, 0.1),
        ui_color: Color::srgb(1.0, 0.5, 0.2),
        shape: Shape::Plus,
        key: KeyCode::Digit3,
        special_label: "AOE",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.9, 0.3, 0.1);
            cmds.insert((
                Explosive,
                BlocksNav,
                TargetingMode::default(),
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                UpgradeTrack::<Pickup>::default(),
                TowerName(ExplosiveStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<ExplosiveStats>>().0.clone();
                let rules = entity.resource::<TowerTypeRules>().of(ExplosiveStats::NAME);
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
                        color: Color::srgba(0.9, 0.2, 0.0, 0.15),
                    },
                    ProjectileVisuals {
                        speed: stats.projectile_speed,
                        color: Color::srgb(1.0, 1.0, 0.6),
                        // Larger than the ScrapGun's 6 px shot.
                        size: Vec2::splat(9.0),
                        trail_color: Color::srgb(0.9, 0.4, 0.1),
                        trail_interval: 0.03,
                        particle_size: 4.0,
                        particle_lifetime: 0.2,
                    },
                    AoEOnHit {
                        radius: stats.aoe.radius,
                        damage: stats.aoe.damage,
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

    fn file_stats() -> ExplosiveStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_explosive_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "Explosive");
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
        let visuals = component::<ProjectileVisuals>(&app, tower);
        assert_eq!(visuals.speed, stats.projectile_speed, "ProjectileVisuals");
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_cost(&app, tower, stats.cost);
        assert_eq!(blueprint_cost(&app, "Explosive"), stats.cost);
    }

    #[test]
    fn shot_is_larger_than_the_scrap_guns() {
        let mut app = tower_app();
        let explosive = spawn_tower(&mut app, "Explosive");
        let scrap_gun = spawn_tower(&mut app, "ScrapGun");
        let size = |tower| component::<ProjectileVisuals>(&app, tower).size;
        assert!(size(explosive).min_element() > size(scrap_gun).max_element());
    }
}

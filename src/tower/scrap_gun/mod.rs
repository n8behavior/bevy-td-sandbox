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

const FIRE_HZ: f32 = 880.0;
const FIRE_MS: u64 = 80;
const FIRE_VOLUME: f32 = 0.3;

#[derive(Component)]
pub struct ScrapGun;

/// The ScrapGun's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScrapGunStats {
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

impl TuningData for ScrapGunStats {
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

impl TowerStats for ScrapGunStats {
    const NAME: &'static str = "ScrapGun";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

#[derive(Resource)]
struct FireSound(Handle<Pitch>);

pub struct ScrapGunPlugin;

impl Plugin for ScrapGunPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, ScrapGunStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<ScrapGunStats>::default())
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
    scrap_guns: Query<(), With<ScrapGun>>,
    sound: Res<FireSound>,
    mut commands: Commands,
) {
    if scrap_guns.contains(trigger.entity) {
        commands.spawn((
            AudioPlayer::<Pitch>(sound.0.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(FIRE_VOLUME)),
        ));
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<ScrapGunStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: ScrapGunStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.7, 0.7, 0.3),
        ui_color: Color::srgb(0.95, 0.9, 0.4),
        shape: Shape::Square,
        key: KeyCode::Digit1,
        special_label: "",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.7, 0.7, 0.3);
            cmds.insert((
                ScrapGun,
                BlocksNav,
                TargetingMode::default(),
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                UpgradeTrack::<Pickup>::default(),
                TowerName(ScrapGunStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<ScrapGunStats>>().0.clone();
                let rules = entity.resource::<TowerTypeRules>().of(ScrapGunStats::NAME);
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
                        color: Color::srgb(1.0, 1.0, 0.6),
                        size: Vec2::splat(6.0),
                        trail_color: Color::srgb(1.0, 1.0, 0.4),
                        trail_interval: 0.03,
                        particle_size: 4.0,
                        particle_lifetime: 0.2,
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
        assert_cost, assert_turret, blueprint_cost, component, load_tuning, reload_tuning,
        select_tower, spawn_tower, tower_app, tower_rules,
    };
    use crate::tower::placement::SelectedTower;
    use crate::tuning::parse;

    fn file_stats() -> ScrapGunStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    fn assert_matches(app: &App, tower: Entity, stats: &ScrapGunStats) {
        assert_turret(
            app,
            tower,
            stats.damage,
            stats.range,
            stats.cooldown,
            stats.aim_tolerance,
        );
        let visuals = component::<ProjectileVisuals>(app, tower);
        assert_eq!(visuals.speed, stats.projectile_speed, "ProjectileVisuals");
        let collector = component::<ScrapCollector>(app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_cost(app, tower, stats.cost);
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_scrap_gun_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "ScrapGun");
        let stats = file_stats();
        assert_matches(&app, tower, &stats);
        assert_eq!(blueprint_cost(&app, "ScrapGun"), stats.cost);
    }

    #[test]
    fn reload_changes_the_cost_the_selected_preview_and_later_towers() {
        let mut app = tower_app();
        load_tuning::<ScrapGunStats>(&mut app);
        let placed = spawn_tower(&mut app, "ScrapGun");
        app.world_mut()
            .entity_mut(placed)
            .insert(TowerState::Active);
        let old_preview = select_tower(&mut app, "ScrapGun");

        let old = file_stats();
        let new = ScrapGunStats {
            cost: old.cost + 25,
            damage: old.damage * 2.0,
            range: old.range + 20.0,
            cooldown: old.cooldown / 2.0,
            aim_tolerance: old.aim_tolerance * 2.0,
            collect_range: old.collect_range + 10.0,
            projectile_speed: old.projectile_speed * 2.0,
            rules: old.rules.clone(),
        };
        reload_tuning(&mut app, new.clone());
        assert_eq!(app.world().resource::<Tuned<ScrapGunStats>>().0, new);

        assert_eq!(blueprint_cost(&app, "ScrapGun"), new.cost);
        assert_matches(&app, placed, &old);

        let preview = app.world().resource::<SelectedTower>().entity.unwrap();
        assert_ne!(preview, old_preview, "the preview is spawned again");
        assert!(app.world().get_entity(old_preview).is_err());
        assert_eq!(component::<TowerState>(&app, preview), &TowerState::Placing);
        assert_matches(&app, preview, &new);

        let after = spawn_tower(&mut app, "ScrapGun");
        assert_matches(&app, after, &new);
    }

    /// An override of `hp_per_cost` in this file applies to the Scrap Guns
    /// spawned after it, and not to the towers of another type.
    #[test]
    fn an_override_of_hp_per_cost_applies_to_new_scrap_guns() {
        let mut app = tower_app();
        load_tuning::<ScrapGunStats>(&mut app);
        let mut stats = file_stats();
        stats.rules.hp_per_cost = Some(5.0);
        reload_tuning(&mut app, stats.clone());

        let tower = spawn_tower(&mut app, "ScrapGun");
        let health = component::<TowerHealth>(&app, tower);
        let max = stats.cost as f32 * 5.0;
        assert_eq!((health.current, health.max), (max, max));
        let explosive = spawn_tower(&mut app, "Explosive");
        let health = component::<TowerHealth>(&app, explosive);
        let max = blueprint_cost(&app, "Explosive") as f32 * tower_rules().hp_per_cost;
        assert_eq!(health.max, max, "the shared hp_per_cost");
    }
}

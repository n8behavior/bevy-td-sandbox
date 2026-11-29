//! Raider — hunts the player's towers instead of the pile.
//!
//! A Raider walks to the nearest operational tower that it can reach, and
//! attacks it from beside it (`systems::hunt_towers`). It carries
//! `AttacksTowers`, so the shared `attacks_towers_system` deals the damage,
//! and like a Brute it also hits the towers it passes. While it stands in
//! range of its target it is `Engaged`, which the stuck rule skips.
//!
//! It has no `StealsScrap` and no `EnemyState` until no tower is left that
//! it can reach. Then it becomes a scrap stealer, and the shared
//! steal-and-flee code takes over. So a Raider ends up attacking, stealing
//! and fleeing, or dead: it never stalls a wave.
//!
//! Waves bring Raiders from wave 8 (`wave::systems::generate_waves`), and
//! Endless from 4:00 (`endless::systems::raider_chance`).

pub mod components;
pub mod systems;

use bevy::prelude::*;
use serde::Deserialize;

use crate::camera::components::ScreenShake;
use crate::common::shapes::Shape;
use crate::enemy::components::*;
use crate::enemy::events::EnemyDied;
use crate::states::{GameState, PlayPhase};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

use components::{Raider, RaiderTarget};

const RAIDER_COLOR: Color = Color::srgb(0.85, 0.35, 0.1);
const RAIDER_UI_COLOR: Color = Color::srgb(1.0, 0.55, 0.2);
const RAIDER_SIZE: f32 = 16.0;

/// The Raider's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RaiderStats {
    pub health: f32,
    pub speed: f32,
    pub loot: u32,
    pub attack: RaiderAttack,
}

/// The Raider's attack on towers, for its `AttacksTowers`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RaiderAttack {
    pub damage: f32,
    /// Seconds between hits.
    pub cooldown: f32,
    /// Max world distance to a tower it hits. At least
    /// [`systems::side_cell_reach`], so it reaches its target from the
    /// side cell it walks to.
    pub range: f32,
}

impl TuningData for RaiderStats {
    fn validate(&self) -> Result<(), String> {
        require_positive("health", self.health)?;
        require_positive("speed", self.speed)?;
        // A Raider that deals no damage would stand at its tower forever.
        require_positive("attack.damage", self.attack.damage)?;
        require_positive("attack.cooldown", self.attack.cooldown)?;
        let reach = systems::side_cell_reach();
        if self.attack.range >= reach {
            Ok(())
        } else {
            Err(format!(
                "`attack.range` must be at least {reach:.1}, to reach a tower from beside it, not {}",
                self.attack.range
            ))
        }
    }
}

pub struct RaiderPlugin;

impl Plugin for RaiderPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, RaiderStats, "stats.ron");
        app.add_systems(Startup, register)
            .add_observer(on_raider_died_rumble)
            .add_observer(systems::retarget_on_grid_change)
            .add_systems(
                FixedUpdate,
                // After movement, so a Raider that steps into range stops
                // in the same tick, before anything reads it as stuck.
                systems::hunt_towers
                    .after(crate::enemy::systems::enemy_movement)
                    .run_if(in_state(GameState::Playing))
                    .run_if(in_state(PlayPhase::Defending)),
            );
    }
}

fn register(mut registry: ResMut<EnemyRegistry>) {
    registry.blueprints.push(EnemyBlueprint {
        name: "Raider",
        color: RAIDER_COLOR,
        ui_color: RAIDER_UI_COLOR,
        shape: Shape::Crescent,
        spawn_fn: |cmds| {
            cmds.insert((
                Raider,
                RaiderTarget::default(),
                Sprite::from_color(RAIDER_COLOR, Vec2::splat(RAIDER_SIZE)),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn. The `EnemySpawned`
            // observers run after it and scale the values by wave.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<RaiderStats>>().0.clone();
                entity.insert((
                    Health {
                        current: stats.health,
                        max: stats.health,
                    },
                    MoveSpeed {
                        base: stats.speed,
                        current: stats.speed,
                    },
                    LootValue(stats.loot),
                    AttacksTowers {
                        cooldown: Timer::from_seconds(stats.attack.cooldown, TimerMode::Once),
                        damage: stats.attack.damage,
                        range: stats.attack.range,
                    },
                ));
            });
            cmds.with_child((
                HealthBar {
                    y_offset: RAIDER_SIZE / 2.0 + 3.0,
                },
                Sprite::from_color(Color::srgb(0.2, 0.8, 0.2), Vec2::new(16.0, 2.0)),
                Transform::from_translation(Vec3::new(0.0, RAIDER_SIZE / 2.0 + 3.0, 0.1)),
            ));
        },
    });
}

/// Brief screen rumble when a Raider falls, smaller than the Boss's shake.
fn on_raider_died_rumble(
    trigger: On<EnemyDied>,
    raiders: Query<(), With<Raider>>,
    mut shake: ResMut<ScreenShake>,
) {
    if raiders.contains(trigger.entity) {
        shake.intensity = shake.intensity.max(2.0);
        shake.timer = Timer::from_seconds(0.15, TimerMode::Once);
        shake.decay = 0.05;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{assert_base_stats, enemy_app, spawn_enemy};
    use crate::tuning::parse;
    use std::time::Duration;

    fn file_stats() -> RaiderStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_raider_matches_its_file() {
        let mut app = enemy_app();
        let raider = spawn_enemy(&mut app, "Raider", 1);
        let stats = file_stats();
        assert_base_stats(&app, raider, stats.health, stats.speed, stats.loot);

        let attack = app.world().get::<AttacksTowers>(raider).unwrap();
        assert_eq!(attack.damage, stats.attack.damage);
        assert_eq!(attack.range, stats.attack.range);
        let cooldown = Duration::from_secs_f32(stats.attack.cooldown);
        assert_eq!(attack.cooldown.duration(), cooldown);
    }

    #[test]
    fn spawned_raider_hunts_and_steals_nothing_yet() {
        let mut app = enemy_app();
        let raider = spawn_enemy(&mut app, "Raider", 1);
        let raider = app.world().entity(raider);
        assert!(raider.contains::<Raider>());
        assert_eq!(raider.get::<RaiderTarget>(), Some(&RaiderTarget(None)));
        assert!(!raider.contains::<StealsScrap>());
        assert!(!raider.contains::<EnemyState>());
    }

    #[test]
    fn spawned_raider_scales_with_the_wave() {
        let mut app = enemy_app();
        let raider = spawn_enemy(&mut app, "Raider", 9);
        let stats = file_stats();
        let raider = app.world().entity(raider);
        let health = raider.get::<Health>().unwrap();
        assert!(health.max > stats.health, "{} HP", health.max);
        assert_eq!(health.current, health.max);
        assert!(raider.get::<MoveSpeed>().unwrap().base > stats.speed);
    }

    #[test]
    fn a_range_that_cannot_reach_from_beside_a_tower_is_rejected() {
        let file = "(
            health: 80.0,
            speed: 55.0,
            loot: 25,
            attack: (damage: 25.0, cooldown: 1.125, range: 20.0),
        )";
        let err = parse::<RaiderStats>(file.as_bytes()).unwrap_err();
        assert!(err.to_string().contains("`attack.range`"), "{err}");
    }

    #[test]
    fn zero_damage_is_rejected() {
        let file = "(
            health: 80.0,
            speed: 55.0,
            loot: 25,
            attack: (damage: 0.0, cooldown: 1.125, range: 30.0),
        )";
        let err = parse::<RaiderStats>(file.as_bytes()).unwrap_err();
        assert!(err.to_string().contains("`attack.damage`"), "{err}");
    }
}

pub mod systems;

use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::states::{GameState, PlayPhase};
use crate::tower::components::*;
use crate::tower::tuning::{
    SlowStats, TowerRulesOverride, TowerStats, TowerStatsPlugin, TowerTypeRules, require_cost,
};
use crate::tower::upgrade::{Primary, UpgradeTrack};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

/// The dedicated Magnet tower type. Only this tower pulls enemies (via
/// magnetic_pull_enemies).
#[derive(Component)]
pub struct ScrapMagnet {
    /// World units per second at the tower, falling to 0 at the edge of
    /// its range.
    pub pull_speed: f32,
}

/// The Magnet's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScrapMagnetStats {
    pub cost: u32,
    /// Reach of its pull, its slow aura and its scrap pickup.
    pub range: f32,
    pub slow: SlowStats,
    pub pull_speed: f32,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

impl TuningData for ScrapMagnetStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        self.slow.validate()?;
        require_positive("pull_speed", self.pull_speed)
    }
}

impl TowerStats for ScrapMagnetStats {
    const NAME: &'static str = "Magnet";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

pub struct ScrapMagnetPlugin;

impl Plugin for ScrapMagnetPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, ScrapMagnetStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<ScrapMagnetStats>::default())
            .add_systems(Startup, register)
            .add_systems(
                FixedUpdate,
                systems::magnetic_pull_enemies
                    .run_if(in_state(GameState::Playing))
                    .run_if(in_state(PlayPhase::Defending)),
            );
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<ScrapMagnetStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: ScrapMagnetStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.2, 0.5, 0.8),
        ui_color: Color::srgb(0.4, 0.7, 1.0),
        shape: Shape::Horseshoe,
        key: KeyCode::Digit5,
        special_label: "PULL",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.2, 0.5, 0.8);
            cmds.insert((
                BlocksNav,
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                TowerName(ScrapMagnetStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<ScrapMagnetStats>>().0.clone();
                let rules = entity
                    .resource::<TowerTypeRules>()
                    .of(ScrapMagnetStats::NAME);
                let health = TowerHealth::for_cost(stats.cost, rules);
                entity.insert((
                    ScrapMagnet {
                        pull_speed: stats.pull_speed,
                    },
                    RangeRingConfig {
                        range: stats.range,
                        color: Color::srgba(0.2, 0.4, 0.8, 0.2),
                    },
                    SlowAuraRingConfig {
                        range: stats.range,
                        color: COLLECTION_AURA_COLOR,
                    },
                    ScrapCollector { range: stats.range },
                    SlowOnHit {
                        range: Range(stats.range),
                        factor: stats.slow.factor,
                        duration: stats.slow.duration,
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
    use crate::test_helpers::{assert_cost, blueprint_cost, component, spawn_tower, tower_app};
    use crate::tuning::parse;

    fn file_stats() -> ScrapMagnetStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_magnet_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "Magnet");
        let stats = file_stats();

        let magnet = component::<ScrapMagnet>(&app, tower);
        assert_eq!(magnet.pull_speed, stats.pull_speed, "ScrapMagnet");
        let slow = component::<SlowOnHit>(&app, tower);
        assert_eq!(
            (slow.range.0, slow.factor, slow.duration),
            (stats.range, stats.slow.factor, stats.slow.duration),
            "SlowOnHit"
        );
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.range, "ScrapCollector");
        assert_cost(&app, tower, stats.cost);
        assert_eq!(blueprint_cost(&app, "Magnet"), stats.cost);
    }
}

use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::tower::components::*;
use crate::tower::tuning::{
    SlowStats, TowerRulesOverride, TowerStats, TowerStatsPlugin, require_cost,
};
use crate::tower::upgrade::{Pickup, Primary, UpgradeTrack};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

#[derive(Component)]
pub struct TarPit;

/// The TarPit's tuning numbers, from `stats.ron` next to this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TarPitStats {
    pub cost: u32,
    pub range: f32,
    pub slow: SlowStats,
    pub collect_range: f32,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

impl TuningData for TarPitStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        self.slow.validate()?;
        require_positive("collect_range", self.collect_range)
    }
}

impl TowerStats for TarPitStats {
    const NAME: &'static str = "TarPit";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

pub struct TarPitPlugin;

impl Plugin for TarPitPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, TarPitStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<TarPitStats>::default())
            .add_systems(Startup, register);
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<TarPitStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: TarPitStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.3, 0.25, 0.2),
        ui_color: Color::srgb(0.7, 0.55, 0.35),
        shape: Shape::Ring,
        key: KeyCode::Digit2,
        special_label: "SLOW",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.3, 0.25, 0.2);
            cmds.insert((
                UpgradeTrack::<Pickup>::default(),
                TarPit,
                // No BlocksNav — enemies walk through
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                TowerName(TarPitStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<TarPitStats>>().0.clone();
                entity.insert((
                    RangeRingConfig {
                        range: stats.range,
                        color: Color::srgba(0.3, 0.1, 0.35, 0.25),
                    },
                    SlowAuraRingConfig {
                        range: stats.range,
                        color: Color::srgba(0.4, 0.15, 0.45, 0.55),
                    },
                    SlowOnHit {
                        range: Range(stats.range),
                        factor: stats.slow.factor,
                        duration: stats.slow.duration,
                    },
                    CollectionAuraRingConfig {
                        range: stats.collect_range,
                        color: COLLECTION_AURA_COLOR,
                    },
                    ScrapCollector {
                        range: stats.collect_range,
                    },
                    BaseCost(stats.cost),
                ));
            });
        },
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{blueprint_cost, component, spawn_tower, tower_app};
    use crate::tuning::parse;

    fn file_stats() -> TarPitStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn spawned_tar_pit_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "TarPit");
        let stats = file_stats();

        let slow = component::<SlowOnHit>(&app, tower);
        assert_eq!(
            (slow.range.0, slow.factor, slow.duration),
            (stats.range, stats.slow.factor, stats.slow.duration),
            "SlowOnHit"
        );
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_eq!(component::<BaseCost>(&app, tower).0, stats.cost, "BaseCost");
        assert!(app.world().get::<TowerHealth>(tower).is_none());
        assert_eq!(blueprint_cost(&app, "TarPit"), stats.cost);
    }
}

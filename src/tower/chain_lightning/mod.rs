pub mod components;
pub mod systems;

use std::time::Duration;

use bevy::audio::Volume;
use bevy::prelude::*;
use serde::Deserialize;

use crate::common::constants::COLLECTION_AURA_COLOR;
use crate::common::shapes::Shape;
use crate::enemy::damage::EnemyDamageSystems;
use crate::states::{GameState, PlayPhase};
use crate::tower::components::*;
use crate::tower::events::TowerFired;
use crate::tower::tuning::{
    TowerRulesOverride, TowerStats, TowerStatsPlugin, TowerTypeRules, require_cost,
    require_multipliers,
};
use crate::tower::upgrade::{Pickup, Primary, UpgradeTrack};
use crate::tuning::{Tuned, TuningData, embedded_tuning, require_positive};

use components::{ChainCooldown, ChainLightning, ChainLightningMarker};

const FIRE_HZ: f32 = 660.0;
const FIRE_MS: u64 = 120;
const FIRE_VOLUME: f32 = 0.3;

/// The Chain Lightning tower's tuning numbers, from `stats.ron` next to
/// this file.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChainLightningStats {
    pub cost: u32,
    pub damage: f32,
    pub range: f32,
    pub cooldown: f32,
    pub arc_range: f32,
    pub damage_falloff: f32,
    pub collect_range: f32,
    pub primary: ChainLightningTables,
    /// The type's overrides of the shared rules of `src/tower/stats.ron`:
    /// none unless the file has `rules`.
    #[serde(default)]
    pub rules: TowerRulesOverride,
}

/// Chain Lightning's own tables for the [`Primary`] upgrade. The shared
/// ones (damage, range, cooldown) are in `TowerRules::primary`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ChainLightningTables {
    /// `ChainLightning::arc_range` at each tier, times `arc_range`, from
    /// tier 0.
    pub arc_range: Vec<f32>,
}

impl TuningData for ChainLightningStats {
    fn validate(&self) -> Result<(), String> {
        require_cost(self.cost)?;
        self.rules.validate()?;
        require_positive("range", self.range)?;
        require_positive("cooldown", self.cooldown)?;
        require_positive("arc_range", self.arc_range)?;
        require_positive("collect_range", self.collect_range)?;
        require_multipliers::<Primary>("primary.arc_range", &self.primary.arc_range)
    }
}

impl TowerStats for ChainLightningStats {
    const NAME: &'static str = "Chain Lightning";

    fn cost(&self) -> u32 {
        self.cost
    }

    fn rules(&self) -> &TowerRulesOverride {
        &self.rules
    }
}

#[derive(Resource)]
struct FireSound(Handle<Pitch>);

pub struct ChainLightningPlugin;

impl Plugin for ChainLightningPlugin {
    fn build(&self, app: &mut App) {
        embedded_tuning!(app, ChainLightningStats, "stats.ron");
        app.add_plugins(TowerStatsPlugin::<ChainLightningStats>::default())
            .add_systems(Startup, (register, init_fire_sound))
            .add_observer(on_tower_fired)
            .add_systems(
                FixedUpdate,
                systems::chain_lightning_fire
                    .in_set(EnemyDamageSystems)
                    .run_if(in_state(GameState::Playing))
                    .run_if(in_state(PlayPhase::Defending)),
            )
            .add_systems(
                Update,
                (
                    systems::animate_lightning_arcs,
                    systems::scale_chain_on_tier_change,
                    systems::rebuild_chain_panel_stats
                        .after(crate::tower::upgrade::rebuild_common_stats),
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
    chain_lightnings: Query<(), With<ChainLightningMarker>>,
    sound: Res<FireSound>,
    mut commands: Commands,
) {
    if chain_lightnings.contains(trigger.entity) {
        commands.spawn((
            AudioPlayer::<Pitch>(sound.0.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(FIRE_VOLUME)),
        ));
    }
}

fn register(mut registry: ResMut<TowerRegistry>, stats: Res<Tuned<ChainLightningStats>>) {
    registry.blueprints.push(TowerBlueprint {
        name: ChainLightningStats::NAME,
        cost: stats.0.cost,
        color: Color::srgb(0.3, 0.6, 1.0),
        ui_color: Color::srgb(0.4, 0.7, 1.0),
        shape: Shape::Diamond,
        key: KeyCode::Digit6,
        special_label: "Chain",
        spawn_fn: |cmds| {
            let color = Color::srgb(0.3, 0.6, 1.0);
            cmds.insert((
                ChainLightningMarker,
                BlocksNav,
                TargetingMode::default(),
                TowerColor(color),
                UpgradeTrack::<Primary>::default(),
                UpgradeTrack::<Pickup>::default(),
                TowerName(ChainLightningStats::NAME),
                PanelStats::default(),
            ));
            // The stats are read when this command runs, so a reload of
            // `stats.ron` shows on the next spawn.
            cmds.queue(|mut entity: EntityWorldMut| {
                let stats = entity.resource::<Tuned<ChainLightningStats>>().0.clone();
                let rules = entity
                    .resource::<TowerTypeRules>()
                    .of(ChainLightningStats::NAME);
                let health = TowerHealth::for_cost(stats.cost, rules);
                entity.insert((
                    ChainLightning {
                        damage: Damage(stats.damage),
                        primary_range: Range(stats.range),
                        arc_range: stats.arc_range,
                        damage_falloff: stats.damage_falloff,
                    },
                    ChainCooldown::new(stats.cooldown),
                    RangeRingConfig {
                        range: stats.range,
                        color: Color::srgba(0.3, 0.5, 1.0, 0.15),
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
    use crate::test_helpers::{assert_cost, blueprint_cost, component, spawn_tower, tower_app};
    use crate::tuning::parse;

    fn file_stats() -> ChainLightningStats {
        parse(include_bytes!("stats.ron")).unwrap()
    }

    #[test]
    fn stats_file_parses_and_validates() {
        file_stats();
    }

    #[test]
    fn bad_arc_range_table_is_named() {
        let mut stats = file_stats();
        stats.primary.arc_range[0] = 1.333;
        let err = stats.validate().unwrap_err();
        assert!(err.contains("`primary.arc_range`"), "{err}");
        assert!(err.contains("start with 1.0"), "{err}");
    }

    #[test]
    fn spawned_chain_lightning_matches_its_file() {
        let mut app = tower_app();
        let tower = spawn_tower(&mut app, "Chain Lightning");
        let stats = file_stats();

        let chain = component::<ChainLightning>(&app, tower);
        assert_eq!(chain.damage.0, stats.damage, "ChainLightning.damage");
        assert_eq!(chain.primary_range.0, stats.range, "ChainLightning.range");
        assert_eq!(chain.arc_range, stats.arc_range, "ChainLightning.arc_range");
        assert_eq!(
            chain.damage_falloff, stats.damage_falloff,
            "ChainLightning.damage_falloff"
        );
        let cooldown = component::<ChainCooldown>(&app, tower);
        assert_eq!(
            cooldown.timer.duration(),
            Duration::from_secs_f32(stats.cooldown),
            "ChainCooldown"
        );
        let collector = component::<ScrapCollector>(&app, tower);
        assert_eq!(collector.range, stats.collect_range, "ScrapCollector");
        assert_cost(&app, tower, stats.cost);
        assert_eq!(blueprint_cost(&app, "Chain Lightning"), stats.cost);
    }
}

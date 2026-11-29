//! Systems specific to the Chain Lightning tower.

use std::time::Duration;

use bevy::prelude::*;

use crate::common::constants::GridConfig;
use crate::enemy::components::{DamageLedger, Enemy, EnemyName, Health, LastDamagedBy};
use crate::enemy::damage::damage_enemy;
use crate::enemy::systems::start_damage_flash;
use crate::grid::systems::grid_to_world_cfg;
use crate::pile::resources::PileState;
use crate::records::{DamageDealt, DamageSource};
use crate::states::GameState;

use super::ChainLightningStats;
use super::components::{ChainCooldown, ChainLightning, LightningArc};
use crate::tower::components::{
    PanelStats, StatLine, TargetingMode, Tower, TowerHealth, TowerId, TowerName, TowerState,
};
use crate::tower::events::TowerFired;
use crate::tower::systems::best_target_from;
use crate::tower::tuning::TowerTypeRules;
use crate::tower::upgrade::{Primary, UpgradeApplied, UpgradeKind, UpgradeTrack};
use crate::tuning::Tuned;

/// Stat color used by the upgrade panel for non-interactive stat lines.
/// Matches `tower::upgrade::STAT_COLOR`; redeclared here to keep this module
/// self-contained.
const STAT_COLOR: Color = Color::srgb(0.6, 0.6, 0.55);

/// Chain lightning towers: find target, build chain, deal damage, spawn arcs.
pub fn chain_lightning_fire(
    mut commands: Commands,
    mut towers: Query<
        (
            Entity,
            &Transform,
            &ChainLightning,
            &mut ChainCooldown,
            Option<&TargetingMode>,
            Option<&TowerHealth>,
            &TowerState,
            &TowerId,
        ),
        With<Tower>,
    >,
    mut enemies: Query<
        (
            Entity,
            &mut Health,
            &Transform,
            Option<&EnemyName>,
            &mut LastDamagedBy,
            &mut DamageLedger,
        ),
        With<Enemy>,
    >,
    time: Res<Time>,
    pile_state: Res<PileState>,
    config: Res<GridConfig>,
    mut records: MessageWriter<DamageDealt>,
) {
    let pile_center_world = grid_to_world_cfg(pile_state.center, &config);
    for (
        tower_entity,
        tower_tf,
        chain,
        mut cooldown,
        targeting,
        tower_health,
        tower_state,
        tower_id,
    ) in &mut towers
    {
        if !tower_state.is_operational() {
            continue;
        }
        let eff = tower_health.map_or(1.0, |h| h.effectiveness());
        cooldown
            .timer
            .tick(Duration::from_secs_f64(time.delta_secs_f64() * eff as f64));
        if !cooldown.timer.is_finished() {
            continue;
        }

        let tower_pos = tower_tf.translation.truncate();
        let mode = targeting.copied().unwrap_or_default();

        let Some(first_target) = best_target_from(
            enemies
                .iter()
                .map(|(e, h, tf, _, _, _)| (e, tf.translation.truncate(), h.current)),
            tower_pos,
            chain.primary_range.0,
            mode,
            pile_center_world,
        ) else {
            continue;
        };

        cooldown.timer.reset();
        commands.trigger(TowerFired {
            entity: tower_entity,
        });

        // Build chain (read-only pass via .iter() / .get()).
        let mut chain_targets: Vec<(Entity, Vec2, f32)> = Vec::new();
        let mut hit_set = vec![first_target];
        let mut current_damage = chain.damage.0 * eff;

        if let Ok((_, _, tf, _, _, _)) = enemies.get(first_target) {
            let pos = tf.translation.truncate();
            chain_targets.push((first_target, pos, current_damage));

            loop {
                current_damage *= chain.damage_falloff;
                if current_damage < 1.0 {
                    break;
                }

                let last_pos = chain_targets.last().unwrap().1;

                // Find nearest unhit enemy within arc range.
                let mut best: Option<(Entity, Vec2, f32)> = None;
                for (e, _, tf, _, _, _) in enemies.iter() {
                    if hit_set.contains(&e) {
                        continue;
                    }
                    let pos = tf.translation.truncate();
                    let dist = last_pos.distance(pos);
                    if dist <= chain.arc_range && best.is_none_or(|(_, _, d)| dist < d) {
                        best = Some((e, pos, dist));
                    }
                }

                if let Some((entity, pos, _)) = best {
                    chain_targets.push((entity, pos, current_damage));
                    hit_set.push(entity);
                } else {
                    break;
                }
            }
        }

        // Apply damage (mutable pass via .get_mut()).
        let arc_color = Color::srgba(0.7, 0.85, 1.0, 0.9);
        let mut prev_pos = tower_pos;

        for &(entity, pos, damage) in &chain_targets {
            if let Ok((_, mut health, _, name, mut last_damaged_by, mut ledger)) =
                enemies.get_mut(entity)
            {
                // Chain Lightning pierces armor, by design (#104).
                damage_enemy(
                    entity,
                    name.map(|n| n.0),
                    &mut health,
                    &mut last_damaged_by,
                    &mut ledger,
                    None,
                    damage,
                    DamageSource::Tower(*tower_id),
                    &mut records,
                );
                commands.entity(entity).queue(start_damage_flash);
            }

            spawn_lightning_arc(&mut commands, prev_pos, pos, arc_color);
            prev_pos = pos;
        }
    }
}

/// Spawn an arc from `from` to `to`. `animate_lightning_arcs` fades it in
/// every phase of `Playing`; one alive when the run ends goes with it.
fn spawn_lightning_arc(commands: &mut Commands, from: Vec2, to: Vec2, color: Color) {
    let midpoint = (from + to) / 2.0;
    let diff = to - from;
    let distance = diff.length();
    let angle = diff.y.atan2(diff.x);

    commands.spawn((
        LightningArc {
            timer: Timer::from_seconds(0.15, TimerMode::Once),
        },
        Sprite::from_color(color, Vec2::new(1.0, 2.0)),
        Transform::from_translation(midpoint.extend(5.0))
            .with_rotation(Quat::from_rotation_z(angle))
            .with_scale(Vec3::new(distance, 1.0, 1.0)),
        DespawnOnExit(GameState::Playing),
    ));
}

/// Write Chain Lightning's per-tower stat lines (ARC, FIRE RATE) into
/// `PanelStats.extra`, plus the next-tier ARC preview into
/// `PanelStats.next_tier`. Reactive: runs only when chain-specific components
/// or the primary tier change, once on spawn (`PanelStats` added), and for
/// every Chain Lightning when its `stats.ron` reloads: the preview reads its
/// `primary.arc_range` table.
#[allow(clippy::type_complexity)]
pub fn rebuild_chain_panel_stats(
    mut towers: Query<
        (
            Entity,
            &mut PanelStats,
            &ChainLightning,
            &ChainCooldown,
            &UpgradeTrack<Primary>,
        ),
        With<Tower>,
    >,
    changed: Query<
        (),
        (
            With<Tower>,
            Or<(
                Changed<ChainLightning>,
                Changed<ChainCooldown>,
                Changed<UpgradeTrack<Primary>>,
            )>,
        ),
    >,
    stats: Res<Tuned<ChainLightningStats>>,
) {
    for (entity, mut panel, chain, cd, tier) in &mut towers {
        if !stats.is_changed() && !panel.is_added() && !changed.contains(entity) {
            continue;
        }
        panel.extra.clear();
        panel.extra.push(StatLine {
            label: "ARC",
            value: format!("{:.0}", chain.arc_range),
            color: STAT_COLOR,
        });
        panel.extra.push(StatLine {
            label: "FIRE RATE",
            value: format!("{:.2}s", cd.timer.duration().as_secs_f32()),
            color: STAT_COLOR,
        });

        panel.next_tier_extra.clear();
        if tier.tier < Primary::MAX_TIER {
            let cur = tier.tier as usize;
            let next = cur + 1;
            let arc_mult = &stats.0.primary.arc_range;
            let next_arc = chain.arc_range * arc_mult[next] / arc_mult[cur];
            panel.next_tier_extra.push(StatLine {
                label: "ARC",
                value: format!("{:.0}", next_arc),
                color: STAT_COLOR,
            });
        }
    }
}

/// React to `UpgradeApplied<Primary>` on Chain Lightning towers: scale
/// primary range, damage, arc range, and cooldown using ratio math against
/// the upgrade multiplier tables (`TowerRules::primary` of Chain
/// Lightning's type, and the arc range table in its `stats.ron`).
pub fn scale_chain_on_tier_change(
    mut events: MessageReader<UpgradeApplied<Primary>>,
    mut towers: Query<(&mut ChainLightning, &mut ChainCooldown, Option<&TowerName>), With<Tower>>,
    rules: Res<TowerTypeRules>,
    stats: Res<Tuned<ChainLightningStats>>,
) {
    let arc_mult = &stats.0.primary.arc_range;
    for ev in events.read() {
        let Ok((mut chain, mut cc, name)) = towers.get_mut(ev.tower) else {
            continue;
        };
        let primary = &rules.of_tower(name).primary;
        let old = ev.old_tier as usize;
        let new = ev.new_tier as usize;
        chain.damage.0 *= primary.damage[new] / primary.damage[old];
        chain.primary_range.0 *= primary.range[new] / primary.range[old];
        chain.arc_range *= arc_mult[new] / arc_mult[old];
        let cur_secs = cc.timer.duration().as_secs_f32();
        let new_secs = cur_secs * primary.cooldown[new] / primary.cooldown[old];
        cc.timer.set_duration(Duration::from_secs_f32(new_secs));
    }
}

/// Fade and despawn lightning arc visuals.
pub fn animate_lightning_arcs(
    mut commands: Commands,
    mut arcs: Query<(Entity, &mut LightningArc, &mut Sprite)>,
    time: Res<Time>,
) {
    for (entity, mut arc, mut sprite) in &mut arcs {
        arc.timer.tick(time.delta());
        let t = arc.timer.fraction();
        sprite.color = sprite.color.with_alpha(0.9 * (1.0 - t));
        if arc.timer.is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::insert_tower_rules;
    use crate::tower::components::{Damage, Range};
    use crate::tuning::parse;

    /// An app with the shipped tables and one Chain Lightning at tier 0.
    fn chain_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_message::<UpgradeApplied<Primary>>();
        insert_tower_rules(&mut app);
        let stats: ChainLightningStats = parse(include_bytes!("stats.ron")).unwrap();
        app.insert_resource(Tuned(stats));
        let tower = app
            .world_mut()
            .spawn((
                Tower,
                UpgradeTrack::<Primary>::default(),
                ChainLightning {
                    damage: Damage(20.0),
                    primary_range: Range(90.0),
                    arc_range: 60.0,
                    damage_falloff: 0.7,
                },
                ChainCooldown::new(2.0),
                PanelStats::default(),
            ))
            .id();
        (app, tower)
    }

    fn next_arc(app: &App, tower: Entity) -> String {
        let panel = app.world().get::<PanelStats>(tower).unwrap();
        let line = panel.next_tier_extra.iter().find(|l| l.label == "ARC");
        line.expect("an ARC preview").value.clone()
    }

    /// The tier upgrade scales the arc range by Chain Lightning's own
    /// table, and damage, range and cooldown by `TowerRules::primary`.
    #[test]
    fn tier_upgrade_reads_both_tables() {
        let (mut app, tower) = chain_app();
        app.add_systems(Update, scale_chain_on_tier_change);
        app.world_mut()
            .write_message(UpgradeApplied::<Primary>::new(tower, 0, 1));
        app.update();

        let chain = app.world().get::<ChainLightning>(tower).unwrap();
        assert!((chain.arc_range - 60.0 * 1.333).abs() < 1e-3, "arc_range");
        assert!((chain.damage.0 - 20.0 * 1.4).abs() < 1e-3, "damage");
        assert!((chain.primary_range.0 - 90.0 * 1.1).abs() < 1e-3, "range");
        let cooldown = app.world().get::<ChainCooldown>(tower).unwrap();
        let secs = cooldown.timer.duration().as_secs_f32();
        assert!((secs - 2.0 * 0.85).abs() < 1e-3, "cooldown");
    }

    /// A reload of Chain Lightning's `stats.ron` rebuilds the ARC preview
    /// of a Chain Lightning whose components did not change.
    #[test]
    fn reloaded_arc_table_rebuilds_the_arc_preview() {
        let (mut app, tower) = chain_app();
        app.add_systems(Update, rebuild_chain_panel_stats);
        app.update();
        assert_eq!(next_arc(&app, tower), "80", "60 × 1.333");

        let mut stats = app.world_mut().resource_mut::<Tuned<ChainLightningStats>>();
        stats.0.primary.arc_range = vec![1.0, 2.0, 3.0];
        app.update();
        assert_eq!(next_arc(&app, tower), "120", "60 × 2.0");
    }
}

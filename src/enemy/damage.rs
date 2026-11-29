//! Enemy damage: [`damage_enemy`], the only code that lowers enemy
//! `Health`, and [`EnemyDamageSystems`], the set every damage system joins.

use bevy::prelude::*;

use crate::records::{DamageDealt, DamageSource};

use super::components::{DamageLedger, Health, LastDamagedBy};

/// Every system that damages enemies, directly or through the observers of
/// a trigger it fires (projectile hits, Chain Lightning, radioactive
/// terrain). `check_enemy_death` runs after this set.
///
/// Bevy inserts a sync point on that ordering edge, which applies the
/// set's commands and so runs the observers of its triggers. A lethal hit
/// is therefore detected in the same fixed tick.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EnemyDamageSystems;

/// Apply `raw` damage from `source` to an enemy, write one [`DamageDealt`],
/// and return a copy of it.
///
/// `armor` is a flat reduction per hit, but at least 1 point always gets
/// through. Sources that ignore armor pass `None`. `kind` is the enemy's
/// `EnemyName`, copied into the record.
///
/// A hit that removes health sets `last_damaged_by` to `source`, and adds
/// the health it removed to `source` in `ledger`. A hit on an enemy already
/// at 0 HP removes none, so the killing blow keeps the kill, and the hit
/// gets no share of it.
pub fn damage_enemy(
    target: Entity,
    kind: Option<&'static str>,
    health: &mut Health,
    last_damaged_by: &mut LastDamagedBy,
    ledger: &mut DamageLedger,
    armor: Option<f32>,
    raw: f32,
    source: DamageSource,
    records: &mut MessageWriter<DamageDealt>,
) -> DamageDealt {
    let effective = match armor {
        Some(reduction) => (raw - reduction).max(1.0),
        None => raw,
    };
    let dealt = effective.min(health.current).max(0.0);
    health.current -= effective;
    if dealt > 0.0 {
        last_damaged_by.0 = Some(source);
        ledger.add(source, dealt);
    }

    let record = DamageDealt {
        source,
        target,
        target_kind: kind,
        raw,
        dealt,
        overkill: effective - dealt,
    };
    records.write(record);
    record
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::camera::components::ScreenShake;
    use crate::enemy::components::{Armor, Enemy, Regeneration};
    use crate::enemy::systems::{check_enemy_death, regeneration_system};
    use crate::records::EnemyKilled;
    use crate::terrain::components::Terrain;
    use crate::test_helpers::{enemy_app, read_messages, spawn_enemy, test_app};
    use crate::tower::components::TowerId;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::time::TimeUpdateStrategy;

    const SOURCE: DamageSource = DamageSource::Terrain(Terrain::Radioactive);

    /// The source of the enemy's hit before the one under test.
    const EARLIER: DamageSource = DamageSource::Tower(TowerId {
        kind: "ScrapGun",
        serial: 1,
        cell: IVec2::ZERO,
    });

    /// The health `EARLIER` removed before the hit under test.
    const EARLIER_DEALT: f32 = 30.0;

    /// What one `damage_enemy` call did to an enemy.
    struct Outcome {
        returned: DamageDealt,
        written: Vec<DamageDealt>,
        health_after: f32,
        last_damaged_by: Option<DamageSource>,
        shares: Vec<(DamageSource, f32)>,
    }

    /// Call `damage_enemy` once on an enemy at `current` HP, last damaged
    /// by `EARLIER`, which removed `EARLIER_DEALT`.
    fn hit(current: f32, armor: Option<f32>, raw: f32) -> Outcome {
        let mut world = World::new();
        world.init_resource::<Messages<DamageDealt>>();
        let mut ledger = DamageLedger::default();
        ledger.add(EARLIER, EARLIER_DEALT);
        let enemy = world
            .spawn((
                Health {
                    current,
                    max: 100.0,
                },
                LastDamagedBy(Some(EARLIER)),
                ledger,
            ))
            .id();

        let returned = world
            .run_system_once(
                move |mut enemies: Query<(&mut Health, &mut LastDamagedBy, &mut DamageLedger)>,
                      mut records: MessageWriter<DamageDealt>| {
                    let (mut health, mut last, mut ledger) = enemies.get_mut(enemy).unwrap();
                    damage_enemy(
                        enemy,
                        Some("Brute"),
                        &mut health,
                        &mut last,
                        &mut ledger,
                        armor,
                        raw,
                        SOURCE,
                        &mut records,
                    )
                },
            )
            .unwrap();

        let messages = world.resource::<Messages<DamageDealt>>();
        let written = messages.get_cursor().read(messages).copied().collect();
        Outcome {
            returned,
            written,
            health_after: world.get::<Health>(enemy).unwrap().current,
            last_damaged_by: world.get::<LastDamagedBy>(enemy).unwrap().0,
            shares: world.get::<DamageLedger>(enemy).unwrap().shares(),
        }
    }

    #[test]
    fn writes_the_record_it_returns() {
        let out = hit(100.0, None, 25.0);
        assert_eq!(out.written.len(), 1);
        let written = out.written[0];
        assert_eq!(written.target, out.returned.target);
        assert_eq!(written.target_kind, Some("Brute"));
        assert_eq!(written.source, SOURCE);
        assert_eq!(written.raw, out.returned.raw);
        assert_eq!(written.dealt, out.returned.dealt);
        assert_eq!(written.overkill, out.returned.overkill);
    }

    #[test]
    fn no_armor_full_damage() {
        let out = hit(100.0, None, 25.0);
        assert_eq!(out.health_after, 75.0);
        assert_eq!(out.returned.raw, 25.0);
        assert_eq!(out.returned.dealt, 25.0);
        assert_eq!(out.returned.overkill, 0.0);
    }

    #[test]
    fn armor_reduces_damage() {
        let out = hit(100.0, Some(10.0), 25.0);
        assert_eq!(out.health_after, 85.0); // 25 - 10 = 15 damage
        assert_eq!(out.returned.raw, 25.0);
        assert_eq!(out.returned.dealt, 15.0);
    }

    #[test]
    fn armor_cannot_negate_all() {
        let out = hit(100.0, Some(50.0), 5.0);
        assert_eq!(out.health_after, 99.0); // min 1 damage
        assert_eq!(out.returned.dealt, 1.0);
    }

    #[test]
    fn zero_damage_with_armor() {
        let out = hit(100.0, Some(10.0), 0.0);
        assert_eq!(out.health_after, 99.0); // (0 - 10).max(1) = 1
        assert_eq!(out.returned.dealt, 1.0);
    }

    #[test]
    fn dealt_plus_overkill_is_damage_after_armor() {
        // (health, armor, raw, damage after armor)
        let cases = [
            (100.0, None, 25.0, 25.0),
            (10.0, None, 25.0, 25.0),
            (100.0, Some(10.0), 25.0, 15.0),
            (12.0, Some(10.0), 25.0, 15.0),
            (0.5, Some(50.0), 5.0, 1.0),
            (0.0, None, 8.0, 8.0),
            (-3.0, Some(5.0), 20.0, 15.0),
        ];
        for (current, armor, raw, after_armor) in cases {
            let out = hit(current, armor, raw);
            let sum = out.returned.dealt + out.returned.overkill;
            assert!(
                (sum - after_armor).abs() < 1e-4,
                "health {current}, armor {armor:?}, raw {raw}: \
                 dealt + overkill = {sum}, want {after_armor}"
            );
            assert!(
                (out.health_after - (current - after_armor)).abs() < 1e-4,
                "health should drop by the damage after armor"
            );
        }
    }

    #[test]
    fn dealt_never_exceeds_health_left() {
        let out = hit(10.0, None, 25.0);
        assert_eq!(out.returned.dealt, 10.0);
        assert_eq!(out.returned.overkill, 15.0);
        assert_eq!(out.health_after, -15.0);

        let out = hit(12.0, Some(10.0), 25.0);
        assert_eq!(out.returned.dealt, 12.0);
        assert_eq!(out.returned.overkill, 3.0);
    }

    #[test]
    fn hit_at_zero_hp_deals_nothing() {
        let out = hit(0.0, None, 8.0);
        assert_eq!(out.returned.dealt, 0.0);
        assert_eq!(out.returned.overkill, 8.0);

        // Below zero (lethal hit already landed, not yet marked dying).
        let out = hit(-3.0, Some(5.0), 20.0);
        assert_eq!(out.returned.dealt, 0.0);
        assert_eq!(out.returned.overkill, 15.0);
    }

    #[test]
    fn hit_that_removes_health_becomes_the_last_damage() {
        assert_eq!(hit(100.0, None, 25.0).last_damaged_by, Some(SOURCE));
        // Armor lets 1 point through, which still counts.
        assert_eq!(hit(100.0, Some(50.0), 5.0).last_damaged_by, Some(SOURCE));
        // The lethal hit counts, overkill and all.
        assert_eq!(hit(10.0, None, 25.0).last_damaged_by, Some(SOURCE));
    }

    #[test]
    fn hit_at_zero_hp_leaves_the_killing_blow() {
        assert_eq!(hit(0.0, None, 8.0).last_damaged_by, Some(EARLIER));
        assert_eq!(hit(-3.0, Some(5.0), 20.0).last_damaged_by, Some(EARLIER));
    }

    /// Asserts each source of `actual`, in order, and its share, to 1e-5.
    fn assert_shares(actual: &[(DamageSource, f32)], expected: &[(DamageSource, f32)]) {
        assert_eq!(actual.len(), expected.len(), "shares {actual:?}");
        for ((source, share), (want_source, want)) in actual.iter().zip(expected) {
            assert_eq!(source, want_source, "shares {actual:?}");
            assert!(
                (share - want).abs() < 1e-5,
                "{source:?}: share {share}, want {want}"
            );
        }
    }

    #[test]
    fn hit_that_removes_health_adds_it_to_the_ledger() {
        // 25 after EARLIER's 30.
        assert_shares(
            &hit(100.0, None, 25.0).shares,
            &[(EARLIER, 30.0 / 55.0), (SOURCE, 25.0 / 55.0)],
        );
        // The lethal hit adds the 10 HP it removed, not its overkill.
        assert_shares(
            &hit(10.0, None, 25.0).shares,
            &[(EARLIER, 0.75), (SOURCE, 0.25)],
        );
    }

    #[test]
    fn hit_at_zero_hp_adds_nothing_to_the_ledger() {
        assert_shares(&hit(0.0, None, 8.0).shares, &[(EARLIER, 1.0)]);
        assert_shares(&hit(-3.0, Some(5.0), 20.0).shares, &[(EARLIER, 1.0)]);
    }

    #[test]
    fn an_empty_ledger_has_no_shares() {
        assert!(DamageLedger::default().shares().is_empty());
    }

    // -- the shares of a kill --

    const TOWER_A: DamageSource = DamageSource::Tower(TowerId {
        kind: "ScrapGun",
        serial: 2,
        cell: IVec2::new(2, 2),
    });
    const TOWER_B: DamageSource = DamageSource::Tower(TowerId {
        kind: "Railgun",
        serial: 1,
        cell: IVec2::new(6, 2),
    });

    /// Hits `enemy` for `raw` from `source`, through its armor, as a damage
    /// system does, and returns the record.
    fn damage(app: &mut App, enemy: Entity, source: DamageSource, raw: f32) -> DamageDealt {
        app.world_mut()
            .run_system_once(
                move |mut enemies: Query<
                    (
                        &mut Health,
                        &mut LastDamagedBy,
                        &mut DamageLedger,
                        Option<&Armor>,
                    ),
                    With<Enemy>,
                >,
                      mut records: MessageWriter<DamageDealt>| {
                    let (mut health, mut last, mut ledger, armor) = enemies.get_mut(enemy).unwrap();
                    damage_enemy(
                        enemy,
                        None,
                        &mut health,
                        &mut last,
                        &mut ledger,
                        armor.map(|a| a.reduction),
                        raw,
                        source,
                        &mut records,
                    )
                },
            )
            .unwrap()
    }

    /// The one `EnemyKilled` record written so far.
    fn the_kill(app: &App) -> EnemyKilled {
        let kills = read_messages::<EnemyKilled>(app);
        assert_eq!(kills.len(), 1, "{kills:?}");
        kills.into_iter().next().unwrap()
    }

    #[test]
    fn two_towers_that_deal_150_and_50_to_a_200_hp_enemy_get_0_75_and_0_25() {
        let mut app = test_app();
        app.add_systems(Update, check_enemy_death);
        let enemy = app
            .world_mut()
            .spawn((
                Enemy,
                Health {
                    current: 200.0,
                    max: 200.0,
                },
            ))
            .id();

        for _ in 0..3 {
            damage(&mut app, enemy, TOWER_A, 50.0);
        }
        // B's hit takes the last 50 HP; its overkill is no one's.
        let lethal = damage(&mut app, enemy, TOWER_B, 80.0);
        assert_eq!(lethal.dealt, 50.0);
        app.update();

        let kill = the_kill(&app);
        assert_eq!(kill.killer, Some(TOWER_B), "the last hit");
        assert_shares(&kill.shares, &[(TOWER_A, 0.75), (TOWER_B, 0.25)]);
    }

    #[test]
    fn the_shares_of_a_boss_that_regenerated_still_add_up_to_1() {
        let mut app = enemy_app();
        // The Boss's death shakes the screen.
        app.init_resource::<ScreenShake>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                250,
            )))
            .add_systems(Update, (regeneration_system, check_enemy_death).chain());
        let boss = spawn_enemy(&mut app, "Boss", 1);
        assert!(app.world().get::<Regeneration>(boss).is_some());
        let max = app.world().get::<Health>(boss).unwrap().max;

        // A hit of `max` through the armor leaves the Boss a few HP, and it
        // regenerates for 2 s.
        let first = damage(&mut app, boss, TOWER_A, max);
        let after_a = app.world().get::<Health>(boss).unwrap().current;
        for _ in 0..9 {
            app.update();
        }
        let regenerated = app.world().get::<Health>(boss).unwrap().current;
        assert!(regenerated > after_a, "{regenerated} HP after {after_a}");
        let last = damage(&mut app, boss, TOWER_B, max);
        app.update();

        let total = first.dealt + last.dealt;
        assert!(total > max, "A and B removed {total} of {max} HP");
        let kill = the_kill(&app);
        assert_shares(
            &kill.shares,
            &[
                (TOWER_A, first.dealt / total),
                (TOWER_B, last.dealt / total),
            ],
        );
        let sum: f32 = kill.shares.iter().map(|(_, share)| share).sum();
        assert!((sum - 1.0).abs() < 1e-5, "the shares add up to {sum}");
    }

    #[test]
    fn an_enemy_that_nothing_damaged_has_no_shares() {
        let mut app = test_app();
        app.add_systems(Update, check_enemy_death);
        app.world_mut().spawn((
            Enemy,
            Health {
                current: 0.0,
                max: 50.0,
            },
        ));
        app.update();

        let kill = the_kill(&app);
        assert_eq!(kill.killer, None);
        assert!(kill.shares.is_empty(), "{:?}", kill.shares);
    }
}

//! Tower tuning data: each tower type's numbers, from the `stats.ron` in
//! its module, and the rules of every tower, from `src/tower/stats.ron`
//! (see [`crate::tuning`]).
//!
//! A tower type's stats struct implements [`TowerStats`], and its plugin
//! adds [`TowerStatsPlugin`] after `embedded_tuning!`. The type's
//! `register` sets the blueprint's cost from `Tuned<T>` at Startup, and
//! [`TowerStatsPlugin`] sets it again on each reload. A reload also
//! replaces the placement preview if that tower type is selected, so the
//! next click places a tower with the new values. Towers already placed
//! keep theirs.
//!
//! [`TowerRules`] and the tier tables in a tower's own file are read when
//! something happens (an upgrade, a repair, a sale, a panel preview), so a
//! reload applies from the next one, on every tower.

use std::marker::PhantomData;

use bevy::prelude::*;
use serde::Deserialize;

use crate::tuning::{Tuned, TuningData, require_non_negative, require_positive};

use super::components::TowerRegistry;
use super::placement::{SelectedTower, spawn_preview};
use super::upgrade::{Magnet, Primary, UpgradeKind};

/// The rules of every tower, from `src/tower/stats.ron`: the tables of the
/// [`Primary`] and [`Magnet`] upgrades, HP per cost, and the repair and
/// sale rates.
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TowerRules {
    pub primary: PrimaryTables,
    pub magnet: MagnetTables,
    /// A tower's full HP per scrap of its cost. Read when a tower spawns.
    pub hp_per_cost: f32,
    /// The repair of a damaged tower, as a fraction of its base cost.
    pub repair_cost_frac: f32,
    /// The repair of a rubble tower, as a fraction of its base cost.
    pub repair_rubble_cost_frac: f32,
    /// The percent of a tower's `TowerCost` that its sale refunds.
    pub sell_refund_percent: u32,
}

/// The tables of the [`Primary`] upgrade. Each multiplier table has an
/// entry per tier, from tier 0.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PrimaryTables {
    /// The cost of each upgrade, times the tower's base cost.
    pub cost_mult: Vec<f32>,
    pub damage: Vec<f32>,
    /// Range, of a turret, of Chain Lightning's first strike and of a slow
    /// aura.
    pub range: Vec<f32>,
    pub cooldown: Vec<f32>,
    pub aoe_radius: Vec<f32>,
    /// The slow factor (`SlowOnHit::factor`).
    pub slow: Vec<f32>,
    /// Max HP (`TowerHealth::max`).
    pub hp: Vec<f32>,
}

/// The tables of the [`Magnet`] upgrade.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MagnetTables {
    /// The scrap cost of each upgrade.
    pub costs: Vec<u32>,
    /// `ScrapCollector::range` at each tier, from tier 0.
    pub range: Vec<f32>,
}

impl TuningData for TowerRules {
    fn validate(&self) -> Result<(), String> {
        let primary = &self.primary;
        require_costs::<Primary, _>("primary.cost_mult", &primary.cost_mult)?;
        for (tier, &mult) in primary.cost_mult.iter().enumerate() {
            require_non_negative(&format!("primary.cost_mult[{tier}]"), mult)?;
        }
        require_multipliers::<Primary>("primary.damage", &primary.damage)?;
        require_multipliers::<Primary>("primary.range", &primary.range)?;
        require_multipliers::<Primary>("primary.cooldown", &primary.cooldown)?;
        require_multipliers::<Primary>("primary.aoe_radius", &primary.aoe_radius)?;
        require_multipliers::<Primary>("primary.slow", &primary.slow)?;
        require_multipliers::<Primary>("primary.hp", &primary.hp)?;
        require_costs::<Magnet, _>("magnet.costs", &self.magnet.costs)?;
        require_multipliers::<Magnet>("magnet.range", &self.magnet.range)?;
        require_positive("hp_per_cost", self.hp_per_cost)?;
        require_non_negative("repair_cost_frac", self.repair_cost_frac)?;
        require_non_negative("repair_rubble_cost_frac", self.repair_rubble_cost_frac)?;
        if self.sell_refund_percent > 100 {
            return Err(format!(
                "`sell_refund_percent` must be at most 100, not {}",
                self.sell_refund_percent
            ));
        }
        Ok(())
    }
}

/// Checks a multiplier table of the upgrade `K`, for
/// [`TuningData::validate`]: an entry per tier (`K::MAX_TIER + 1`), the
/// first 1.0 (tier 0 is the spawned value), and each greater than 0, since
/// an upgrade divides by the entry of the tier it leaves.
pub fn require_multipliers<K: UpgradeKind>(field: &str, table: &[f32]) -> Result<(), String> {
    let tiers = K::MAX_TIER as usize + 1;
    if table.len() != tiers {
        return Err(format!(
            "`{field}` must have {tiers} entries, one per tier, not {}",
            table.len()
        ));
    }
    for (tier, &mult) in table.iter().enumerate() {
        require_positive(&format!("{field}[{tier}]"), mult)?;
    }
    if table[0] != 1.0 {
        return Err(format!(
            "`{field}` must start with 1.0 at tier 0, not {}",
            table[0]
        ));
    }
    Ok(())
}

/// Checks a cost table of the upgrade `K`, for [`TuningData::validate`]: an
/// entry per upgrade (`K::MAX_TIER`).
pub fn require_costs<K: UpgradeKind, T>(field: &str, table: &[T]) -> Result<(), String> {
    let upgrades = K::MAX_TIER as usize;
    if table.len() != upgrades {
        return Err(format!(
            "`{field}` must have {upgrades} entries, one per upgrade, not {}",
            table.len()
        ));
    }
    Ok(())
}

/// The tuning numbers of one tower type.
pub trait TowerStats: TuningData {
    /// The `TowerBlueprint::name` of the tower type.
    const NAME: &'static str;

    /// What the tower costs. The blueprint's cost, `BaseCost` and the
    /// tower's HP come from it.
    fn cost(&self) -> u32;
}

/// Checks the cost of a tower, for [`TuningData::validate`]: HP comes from
/// it, so it must be greater than 0.
pub fn require_cost(cost: u32) -> Result<(), String> {
    require_positive("cost", cost as f32)
}

/// Damage to every enemy near a hit, for `AoEOnHit`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AoeStats {
    pub radius: f32,
    pub damage: f32,
}

impl AoeStats {
    pub fn validate(&self) -> Result<(), String> {
        require_positive("aoe.radius", self.radius)
    }
}

/// A slow aura, for `SlowOnHit`.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SlowStats {
    /// Speed multiplier at the tower. It rises to 1 at the edge of range.
    pub factor: f32,
    /// Seconds the slow lasts after an enemy leaves the aura.
    pub duration: f32,
}

impl SlowStats {
    pub fn validate(&self) -> Result<(), String> {
        require_positive("slow.duration", self.duration)
    }
}

/// Applies a reload of `T` to the tower type's blueprint and to its
/// placement preview.
pub struct TowerStatsPlugin<T>(PhantomData<fn() -> T>);

impl<T> Default for TowerStatsPlugin<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: TowerStats> Plugin for TowerStatsPlugin<T> {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            apply_tower_stats::<T>
                .run_if(resource_changed::<Tuned<T>>)
                .in_set(TowerStatsSystems),
        );
    }
}

/// The systems that apply a reloaded tower file. `TowerPlugin` runs them
/// before placement, so a click in the frame of a reload places a tower
/// with the new values.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct TowerStatsSystems;

/// Sets the cost of `T`'s blueprint from `Tuned<T>`. If that tower type is
/// selected, spawns its placement preview again: `spawn_fn` built the old
/// one from the old values.
fn apply_tower_stats<T: TowerStats>(
    tuned: Res<Tuned<T>>,
    mut registry: ResMut<TowerRegistry>,
    mut selected: ResMut<SelectedTower>,
    mut commands: Commands,
) {
    let Some(index) = registry.blueprints.iter().position(|b| b.name == T::NAME) else {
        return;
    };
    registry.blueprints[index].cost = tuned.0.cost();

    if selected.index == Some(index)
        && let Some(preview) = selected.entity.take()
    {
        commands.entity(preview).despawn();
        selected.entity = Some(spawn_preview(&mut commands, &registry.blueprints[index]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::tower_rules;

    /// The values that were Rust constants before `src/tower/stats.ron`.
    fn todays_rules() -> TowerRules {
        TowerRules {
            primary: PrimaryTables {
                cost_mult: vec![1.0, 1.5],
                damage: vec![1.0, 1.4, 2.0],
                range: vec![1.0, 1.1, 1.2],
                cooldown: vec![1.0, 0.85, 0.7],
                aoe_radius: vec![1.0, 1.15, 1.3],
                slow: vec![1.0, 0.85, 0.7],
                hp: vec![1.0, 1.4, 2.0],
            },
            magnet: MagnetTables {
                costs: vec![25, 50, 75],
                range: vec![1.0, 1.5, 2.0, 2.5],
            },
            hp_per_cost: 3.0,
            repair_cost_frac: 0.3,
            repair_rubble_cost_frac: 0.5,
            sell_refund_percent: 60,
        }
    }

    /// Each multiplier table of `TowerRules`, by its name in the file.
    const MULTIPLIER_TABLES: [(&str, fn(&mut TowerRules) -> &mut Vec<f32>); 7] = [
        ("primary.damage", |r| &mut r.primary.damage),
        ("primary.range", |r| &mut r.primary.range),
        ("primary.cooldown", |r| &mut r.primary.cooldown),
        ("primary.aoe_radius", |r| &mut r.primary.aoe_radius),
        ("primary.slow", |r| &mut r.primary.slow),
        ("primary.hp", |r| &mut r.primary.hp),
        ("magnet.range", |r| &mut r.magnet.range),
    ];

    /// The error of `validate` after `change` to the shipped rules.
    fn error_after(change: impl FnOnce(&mut TowerRules)) -> String {
        let mut rules = tower_rules();
        change(&mut rules);
        rules.validate().expect_err("the change is invalid")
    }

    #[test]
    fn shipped_rules_parse_validate_and_hold_todays_values() {
        assert_eq!(tower_rules(), todays_rules());
    }

    #[test]
    fn multiplier_table_of_the_wrong_length_is_named() {
        for (name, table) in MULTIPLIER_TABLES {
            let short = error_after(|r| {
                table(r).pop();
            });
            let long = error_after(|r| table(r).push(3.0));
            for err in [short, long] {
                assert!(err.contains(&format!("`{name}`")), "{name}: {err}");
                assert!(err.contains("entries, one per tier"), "{name}: {err}");
            }
        }
    }

    #[test]
    fn multiplier_table_with_a_zero_entry_is_named() {
        for (name, table) in MULTIPLIER_TABLES {
            let err = error_after(|r| table(r)[1] = 0.0);
            assert!(err.contains(&format!("`{name}[1]`")), "{name}: {err}");
            assert!(err.contains("greater than 0"), "{name}: {err}");
        }
    }

    #[test]
    fn multiplier_table_that_does_not_start_at_one_is_named() {
        for (name, table) in MULTIPLIER_TABLES {
            let err = error_after(|r| table(r)[0] = 1.2);
            assert!(err.contains(&format!("`{name}`")), "{name}: {err}");
            assert!(err.contains("start with 1.0"), "{name}: {err}");
        }
    }

    #[test]
    fn cost_table_of_the_wrong_length_is_named() {
        let err = error_after(|r| r.primary.cost_mult.push(2.0));
        assert!(err.contains("`primary.cost_mult`"), "{err}");
        let err = error_after(|r| {
            r.magnet.costs.pop();
        });
        assert!(err.contains("`magnet.costs`"), "{err}");
        assert!(err.contains("entries, one per upgrade"), "{err}");
    }

    #[test]
    fn negative_cost_multiplier_is_named() {
        let err = error_after(|r| r.primary.cost_mult[1] = -1.0);
        assert!(err.contains("`primary.cost_mult[1]`"), "{err}");
    }

    #[test]
    fn rates_out_of_range_are_named() {
        let err = error_after(|r| r.sell_refund_percent = 101);
        assert!(err.contains("`sell_refund_percent`"), "{err}");
        let err = error_after(|r| r.repair_cost_frac = -0.1);
        assert!(err.contains("`repair_cost_frac`"), "{err}");
        let err = error_after(|r| r.repair_rubble_cost_frac = -0.1);
        assert!(err.contains("`repair_rubble_cost_frac`"), "{err}");
        let err = error_after(|r| r.hp_per_cost = 0.0);
        assert!(err.contains("`hp_per_cost`"), "{err}");
    }

    #[test]
    fn full_refund_and_free_repairs_are_valid() {
        let mut rules = tower_rules();
        rules.sell_refund_percent = 100;
        rules.repair_cost_frac = 0.0;
        rules.repair_rubble_cost_frac = 0.0;
        assert_eq!(rules.validate(), Ok(()));
    }
}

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
//! A tower type's file can override the rules of `src/tower/stats.ron` for
//! that type alone, in its `rules` field ([`TowerRulesOverride`]).
//! [`TowerTypeRules`] holds the rules of each type, and the game reads
//! them there. They and the tier tables in a tower's own file are read
//! when something happens (an upgrade, a repair, a sale, a panel preview),
//! so a reload applies from the next one, on every tower.

use std::marker::PhantomData;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use serde::Deserialize;

use crate::tuning::{Tuned, TuningData, require_non_negative, require_positive};

use super::components::{TowerName, TowerRegistry};
use super::placement::{SelectedTower, spawn_preview};
use super::upgrade::{Pickup, Primary, UpgradeKind};

/// The rules of every tower, from `src/tower/stats.ron`: the tables of the
/// [`Primary`] and [`Pickup`] upgrades, HP per cost, and the repair and
/// sale rates. A tower type can override them ([`TowerRulesOverride`]), so
/// read the rules of a tower's type from [`TowerTypeRules`].
#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TowerRules {
    pub primary: PrimaryTables,
    pub pickup: PickupTables,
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

/// The tables of the [`Pickup`] upgrade.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PickupTables {
    /// The scrap cost of each upgrade.
    pub costs: Vec<u32>,
    /// `ScrapCollector::range` at each tier, from tier 0.
    pub range: Vec<f32>,
}

impl TuningData for TowerRules {
    fn validate(&self) -> Result<(), String> {
        TowerRulesOverride::from(self.clone()).check("")
    }
}

/// A tower type's own rules, from the `rules` field of its file: the shape
/// of [`TowerRules`], with each field optional. Each table or rate that it
/// sets replaces the shared one whole, for that type alone. The others
/// come from `src/tower/stats.ron`. In `scrap_gun/stats.ron`:
///
/// ```ron
/// rules: (
///     pickup: ( costs: [30, 60, 90] ),
/// ),
/// ```
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct TowerRulesOverride {
    pub primary: PrimaryOverride,
    pub pickup: PickupOverride,
    pub hp_per_cost: Option<f32>,
    pub repair_cost_frac: Option<f32>,
    pub repair_rubble_cost_frac: Option<f32>,
    pub sell_refund_percent: Option<u32>,
}

/// The tables of [`PrimaryTables`] that a tower type overrides.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct PrimaryOverride {
    pub cost_mult: Option<Vec<f32>>,
    pub damage: Option<Vec<f32>>,
    pub range: Option<Vec<f32>>,
    pub cooldown: Option<Vec<f32>>,
    pub aoe_radius: Option<Vec<f32>>,
    pub slow: Option<Vec<f32>>,
    pub hp: Option<Vec<f32>>,
}

/// The tables of [`PickupTables`] that a tower type overrides.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct PickupOverride {
    pub costs: Option<Vec<u32>>,
    pub range: Option<Vec<f32>>,
}

impl TowerRulesOverride {
    /// Checks each table and rate that the override sets, with the checks
    /// of [`TowerRules`], for the [`TuningData::validate`] of a tower type.
    /// Each check is of one table or rate, so the rules of the type pass
    /// them when its override and `src/tower/stats.ron` do. An error names
    /// the field as `rules.<field>`.
    pub fn validate(&self) -> Result<(), String> {
        self.check("rules.")
    }

    /// The checks of every table and rate, on the ones that are set.
    /// `prefix` comes before each field name in an error.
    fn check(&self, prefix: &str) -> Result<(), String> {
        let field = |name: &str| format!("{prefix}{name}");
        let primary = &self.primary;
        if let Some(cost_mult) = &primary.cost_mult {
            require_costs::<Primary, _>(&field("primary.cost_mult"), cost_mult)?;
            for (tier, &mult) in cost_mult.iter().enumerate() {
                require_non_negative(&field(&format!("primary.cost_mult[{tier}]")), mult)?;
            }
        }
        let multipliers = [
            ("primary.damage", &primary.damage),
            ("primary.range", &primary.range),
            ("primary.cooldown", &primary.cooldown),
            ("primary.aoe_radius", &primary.aoe_radius),
            ("primary.slow", &primary.slow),
            ("primary.hp", &primary.hp),
        ];
        for (name, table) in multipliers {
            if let Some(table) = table {
                require_multipliers::<Primary>(&field(name), table)?;
            }
        }
        if let Some(costs) = &self.pickup.costs {
            require_costs::<Pickup, _>(&field("pickup.costs"), costs)?;
        }
        if let Some(range) = &self.pickup.range {
            require_multipliers::<Pickup>(&field("pickup.range"), range)?;
        }
        if let Some(hp_per_cost) = self.hp_per_cost {
            require_positive(&field("hp_per_cost"), hp_per_cost)?;
        }
        if let Some(frac) = self.repair_cost_frac {
            require_non_negative(&field("repair_cost_frac"), frac)?;
        }
        if let Some(frac) = self.repair_rubble_cost_frac {
            require_non_negative(&field("repair_rubble_cost_frac"), frac)?;
        }
        if let Some(percent) = self.sell_refund_percent
            && percent > 100
        {
            return Err(format!(
                "`{}` must be at most 100, not {percent}",
                field("sell_refund_percent")
            ));
        }
        Ok(())
    }

    /// The rules of `shared`, with each table and rate that the override
    /// sets in place of theirs.
    pub fn apply(&self, shared: &TowerRules) -> TowerRules {
        fn set<T: Clone>(value: &mut T, with: &Option<T>) {
            if let Some(with) = with {
                value.clone_from(with);
            }
        }
        let mut rules = shared.clone();
        let (primary, from) = (&mut rules.primary, &self.primary);
        set(&mut primary.cost_mult, &from.cost_mult);
        set(&mut primary.damage, &from.damage);
        set(&mut primary.range, &from.range);
        set(&mut primary.cooldown, &from.cooldown);
        set(&mut primary.aoe_radius, &from.aoe_radius);
        set(&mut primary.slow, &from.slow);
        set(&mut primary.hp, &from.hp);
        set(&mut rules.pickup.costs, &self.pickup.costs);
        set(&mut rules.pickup.range, &self.pickup.range);
        set(&mut rules.hp_per_cost, &self.hp_per_cost);
        set(&mut rules.repair_cost_frac, &self.repair_cost_frac);
        set(
            &mut rules.repair_rubble_cost_frac,
            &self.repair_rubble_cost_frac,
        );
        set(&mut rules.sell_refund_percent, &self.sell_refund_percent);
        rules
    }
}

impl From<TowerRules> for TowerRulesOverride {
    /// An override that sets every table and rate of `rules`: the shared
    /// file is checked with the checks of an override.
    fn from(rules: TowerRules) -> Self {
        let TowerRules {
            primary,
            pickup,
            hp_per_cost,
            repair_cost_frac,
            repair_rubble_cost_frac,
            sell_refund_percent,
        } = rules;
        let PrimaryTables {
            cost_mult,
            damage,
            range,
            cooldown,
            aoe_radius,
            slow,
            hp,
        } = primary;
        Self {
            primary: PrimaryOverride {
                cost_mult: Some(cost_mult),
                damage: Some(damage),
                range: Some(range),
                cooldown: Some(cooldown),
                aoe_radius: Some(aoe_radius),
                slow: Some(slow),
                hp: Some(hp),
            },
            pickup: PickupOverride {
                costs: Some(pickup.costs),
                range: Some(pickup.range),
            },
            hp_per_cost: Some(hp_per_cost),
            repair_cost_frac: Some(repair_cost_frac),
            repair_rubble_cost_frac: Some(repair_rubble_cost_frac),
            sell_refund_percent: Some(sell_refund_percent),
        }
    }
}

/// The rules of each tower type: those of `src/tower/stats.ron`, with the
/// overrides of the type's own file in place of theirs. Upgrades, the
/// scalers, repairs, sales, the upgrade panel and a tower's HP at spawn
/// read the rules of the tower's type here.
///
/// It is up to date after [`TowerStatsSystems`]: [`TowerStatsPlugin`] sets
/// a type's override when its file loads or reloads, and `TowerPlugin`
/// sets the shared rules when `src/tower/stats.ron` does. So it changes
/// on a reload of either file.
#[derive(Resource, Debug)]
pub struct TowerTypeRules {
    shared: TowerRules,
    overrides: HashMap<&'static str, TowerRulesOverride>,
    /// The rules of each type with an override, merged.
    merged: HashMap<&'static str, TowerRules>,
}

impl TowerTypeRules {
    /// The shared rules `shared` for every type, with no override.
    pub fn new(shared: TowerRules) -> Self {
        Self {
            shared,
            overrides: HashMap::default(),
            merged: HashMap::default(),
        }
    }

    /// The rules of the tower type `name`, its `TowerBlueprint::name`.
    pub fn of(&self, name: &str) -> &TowerRules {
        self.merged.get(name).unwrap_or(&self.shared)
    }

    /// The rules of a tower's type, from its `TowerName`. A tower without
    /// one, such as a test tower, has the shared rules.
    pub fn of_tower(&self, name: Option<&TowerName>) -> &TowerRules {
        name.map_or(&self.shared, |name| self.of(name.0))
    }

    /// Replaces the shared rules, and merges each override with them.
    pub fn set_shared(&mut self, shared: TowerRules) {
        self.merged = self
            .overrides
            .iter()
            .map(|(&name, rules)| (name, rules.apply(&shared)))
            .collect();
        self.shared = shared;
    }

    /// Replaces the override of the tower type `name`.
    pub fn set_override(&mut self, name: &'static str, rules: TowerRulesOverride) {
        self.merged.insert(name, rules.apply(&self.shared));
        self.overrides.insert(name, rules);
    }
}

/// Sets the shared rules of [`TowerTypeRules`] from `Tuned<TowerRules>`,
/// on a load or reload of `src/tower/stats.ron`.
pub(super) fn apply_tower_rules(tuned: Res<Tuned<TowerRules>>, mut rules: ResMut<TowerTypeRules>) {
    rules.set_shared(tuned.0.clone());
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

    /// The type's overrides of the shared rules, from the `rules` field of
    /// its file. The type's `validate` checks them with
    /// [`TowerRulesOverride::validate`].
    fn rules(&self) -> &TowerRulesOverride;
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

/// Applies a reload of `T` to the tower type's blueprint, to its rules in
/// [`TowerTypeRules`] and to its placement preview.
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

/// Sets the cost of `T`'s blueprint, and `T`'s override in
/// [`TowerTypeRules`], from `Tuned<T>`. If that tower type is selected,
/// spawns its placement preview again: `spawn_fn` built the old one from
/// the old values.
fn apply_tower_stats<T: TowerStats>(
    tuned: Res<Tuned<T>>,
    mut registry: ResMut<TowerRegistry>,
    mut selected: ResMut<SelectedTower>,
    mut type_rules: ResMut<TowerTypeRules>,
    mut commands: Commands,
) {
    type_rules.set_override(T::NAME, tuned.0.rules().clone());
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
    use crate::test_helpers::{tower_rules, with_rules};
    use crate::tuning::{TuningError, parse, ron_options};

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
            pickup: PickupTables {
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
        ("pickup.range", |r| &mut r.pickup.range),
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
            r.pickup.costs.pop();
        });
        assert!(err.contains("`pickup.costs`"), "{err}");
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

    // -- overrides --

    /// The override `text`, the `rules` of a tower file.
    fn parse_override(text: &str) -> TowerRulesOverride {
        ron_options().from_str(text).expect("the override parses")
    }

    /// The error of an override of every table and rate of the shipped
    /// rules, after `change` to them.
    fn override_error_after(change: impl FnOnce(&mut TowerRules)) -> String {
        let mut rules = tower_rules();
        change(&mut rules);
        let rules = TowerRulesOverride::from(rules);
        rules.validate().expect_err("the change is invalid")
    }

    #[test]
    fn an_override_of_one_table_keeps_every_other_shared_table() {
        let rules = parse_override("(primary: (cost_mult: [2.0, 3.0]))");
        let mut expected = tower_rules();
        expected.primary.cost_mult = vec![2.0, 3.0];
        assert_eq!(rules.apply(&tower_rules()), expected);
    }

    #[test]
    fn an_override_replaces_each_table_and_rate_that_it_sets() {
        let rules = parse_override(
            "(
                primary: (damage: [1.0, 2.0, 3.0], hp: [1.0, 1.5, 3.0]),
                pickup: (costs: [30, 60, 90]),
                hp_per_cost: 5.0,
                sell_refund_percent: 80,
            )",
        );
        let mut expected = tower_rules();
        expected.primary.damage = vec![1.0, 2.0, 3.0];
        expected.primary.hp = vec![1.0, 1.5, 3.0];
        expected.pickup.costs = vec![30, 60, 90];
        expected.hp_per_cost = 5.0;
        expected.sell_refund_percent = 80;
        assert_eq!(rules.apply(&tower_rules()), expected);
    }

    #[test]
    fn an_empty_override_is_the_shared_rules() {
        assert_eq!(parse_override("()"), TowerRulesOverride::default());
        let rules = TowerRulesOverride::default();
        assert_eq!(rules.apply(&tower_rules()), tower_rules());
    }

    #[test]
    fn an_override_of_every_table_is_the_override_of_its_rules() {
        let rules = TowerRulesOverride::from(tower_rules());
        let mut other = tower_rules();
        other.primary.cost_mult = vec![9.0, 9.0];
        other.pickup.range = vec![1.0, 9.0, 9.0, 9.0];
        other.hp_per_cost = 9.0;
        assert_eq!(rules.apply(&other), tower_rules());
    }

    #[test]
    fn a_bad_override_table_is_named_under_rules() {
        for (name, table) in MULTIPLIER_TABLES {
            let err = override_error_after(|r| {
                table(r).pop();
            });
            assert!(err.contains(&format!("`rules.{name}`")), "{name}: {err}");
            assert!(err.contains("entries, one per tier"), "{name}: {err}");
        }
        let err = override_error_after(|r| r.primary.cost_mult.push(2.0));
        assert!(err.contains("`rules.primary.cost_mult`"), "{err}");
        let err = override_error_after(|r| {
            r.pickup.costs.pop();
        });
        assert!(err.contains("`rules.pickup.costs`"), "{err}");
        let err = override_error_after(|r| r.primary.cost_mult[1] = -1.0);
        assert!(err.contains("`rules.primary.cost_mult[1]`"), "{err}");
    }

    #[test]
    fn a_bad_override_rate_is_named_under_rules() {
        let err = override_error_after(|r| r.sell_refund_percent = 101);
        assert!(err.contains("`rules.sell_refund_percent`"), "{err}");
        let err = override_error_after(|r| r.repair_cost_frac = -0.1);
        assert!(err.contains("`rules.repair_cost_frac`"), "{err}");
        let err = override_error_after(|r| r.repair_rubble_cost_frac = -0.1);
        assert!(err.contains("`rules.repair_rubble_cost_frac`"), "{err}");
        let err = override_error_after(|r| r.hp_per_cost = 0.0);
        assert!(err.contains("`rules.hp_per_cost`"), "{err}");
    }

    /// `T`'s shipped file `file` overrides nothing, takes a `rules` field,
    /// and is rejected with a bad one, which its error names.
    fn assert_takes_rules<T: TowerStats + std::fmt::Debug>(file: &str) {
        let shipped = parse::<T>(file.as_bytes()).expect("the shipped file is valid");
        assert_eq!(
            shipped.rules(),
            &TowerRulesOverride::default(),
            "{}",
            T::NAME
        );

        let saved = with_rules(file, "(pickup: (costs: [30, 60, 90]))");
        let stats = parse::<T>(saved.as_bytes()).expect("the override is valid");
        let costs = &stats.rules().pickup.costs;
        assert_eq!(costs, &Some(vec![30, 60, 90]), "{}", T::NAME);

        let saved = with_rules(file, "(pickup: (costs: [30, 60]))");
        let err = parse::<T>(saved.as_bytes()).expect_err("a short table is invalid");
        assert!(matches!(err, TuningError::Invalid(_)), "{}: {err}", T::NAME);
        let err = err.to_string();
        assert!(err.contains("`rules.pickup.costs`"), "{}: {err}", T::NAME);

        let saved = with_rules(file, "(pickup: (cost: [30, 60, 90]))");
        let err = parse::<T>(saved.as_bytes()).expect_err("a mistyped field is an error");
        assert!(matches!(err, TuningError::Parse(_)), "{}: {err}", T::NAME);
        assert!(err.to_string().contains("`cost`"), "{}: {err}", T::NAME);
    }

    #[test]
    fn every_tower_file_takes_its_own_rules() {
        use crate::tower::*;
        assert_takes_rules::<scrap_gun::ScrapGunStats>(include_str!("scrap_gun/stats.ron"));
        assert_takes_rules::<tar_pit::TarPitStats>(include_str!("tar_pit/stats.ron"));
        assert_takes_rules::<explosive::ExplosiveStats>(include_str!("explosive/stats.ron"));
        assert_takes_rules::<railgun::RailgunStats>(include_str!("railgun/stats.ron"));
        assert_takes_rules::<scrap_magnet::ScrapMagnetStats>(include_str!(
            "scrap_magnet/stats.ron"
        ));
        assert_takes_rules::<chain_lightning::ChainLightningStats>(include_str!(
            "chain_lightning/stats.ron"
        ));
        assert_takes_rules::<mortar::MortarStats>(include_str!("mortar/stats.ron"));
    }

    // -- TowerTypeRules --

    fn pickup_costs(costs: [u32; 3]) -> TowerRulesOverride {
        let mut rules = TowerRulesOverride::default();
        rules.pickup.costs = Some(costs.to_vec());
        rules
    }

    #[test]
    fn a_type_without_an_override_has_the_shared_rules() {
        let mut rules = TowerTypeRules::new(tower_rules());
        rules.set_override("ScrapGun", pickup_costs([30, 60, 90]));
        assert_eq!(rules.of("Explosive"), &tower_rules());
        assert_eq!(rules.of_tower(None), &tower_rules());
        let explosive = TowerName("Explosive");
        assert_eq!(rules.of_tower(Some(&explosive)), &tower_rules());
        let scrap_gun = TowerName("ScrapGun");
        assert_eq!(rules.of_tower(Some(&scrap_gun)).pickup.costs, [30, 60, 90]);
    }

    /// A new shared file keeps each override, and a new override keeps
    /// the shared file, in either order.
    #[test]
    fn new_shared_rules_and_a_new_override_merge_in_either_order() {
        let mut shared = tower_rules();
        shared.pickup.costs = vec![40, 55, 75];
        shared.sell_refund_percent = 50;
        let mut expected = shared.clone();
        expected.pickup.costs = vec![35, 65, 95];

        let mut rules = TowerTypeRules::new(tower_rules());
        rules.set_override("ScrapGun", pickup_costs([30, 60, 90]));
        rules.set_shared(shared.clone());
        rules.set_override("ScrapGun", pickup_costs([35, 65, 95]));
        assert_eq!(rules.of("ScrapGun"), &expected);
        assert_eq!(rules.of("Explosive"), &shared);

        let mut rules = TowerTypeRules::new(tower_rules());
        rules.set_override("ScrapGun", pickup_costs([35, 65, 95]));
        rules.set_shared(shared.clone());
        assert_eq!(rules.of("ScrapGun"), &expected);
        assert_eq!(rules.of("Explosive"), &shared);
    }
}

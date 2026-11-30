use std::fmt;

use bevy::platform::collections::HashMap;
use bevy::prelude::*;

use crate::common::shapes::Shape;
use crate::projectile::components::AoEPayload;

use super::tuning::TowerRules;

// ---------------------------------------------------------------------------
// Base tower marker
// ---------------------------------------------------------------------------

/// Base marker for all towers.
#[derive(Component)]
pub struct Tower;

/// Tower lifecycle state.
#[derive(Component, Default, PartialEq, Eq, Debug, Clone, Copy)]
pub enum TowerState {
    #[default]
    Placing, // being positioned by player, not committed
    Active, // placed and functional
    Rubble, // destroyed, non-functional but still impassable
}

impl TowerState {
    /// Tower is placed and operational (not placing, not rubble).
    pub fn is_operational(&self) -> bool {
        matches!(self, Self::Active)
    }
    /// Tower exists on the grid (not in placement preview).
    pub fn is_placed(&self) -> bool {
        matches!(self, Self::Active | Self::Rubble)
    }
}

/// Per-tower targeting priority. Only present on towers with active targeting
/// (turret towers and chain lightning). Aura towers (TarPit, Magnet) don't get this.
#[derive(Component, Reflect, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetingMode {
    Closest,
    #[default]
    LowestHp,
    HighestHp,
    FurthestAlongPath,
}

impl TargetingMode {
    /// Short label for world-space display on the tower sprite.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Closest => "C",
            Self::LowestHp => "L",
            Self::HighestHp => "H",
            Self::FurthestAlongPath => "F",
        }
    }

    /// Human-readable name for the upgrade panel.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Closest => "Closest",
            Self::LowestHp => "Lowest HP",
            Self::HighestHp => "Highest HP",
            Self::FurthestAlongPath => "Furthest Along",
        }
    }

    /// All modes in radial menu order: top, right, bottom, left.
    pub const ALL: [TargetingMode; 4] = [
        Self::Closest,
        Self::HighestHp,
        Self::FurthestAlongPath,
        Self::LowestHp,
    ];
}

/// Marker for the Text2d child that shows the targeting mode letter on a tower.
#[derive(Component)]
pub struct TargetingModeLabel;

// ---------------------------------------------------------------------------
// Placement state
// ---------------------------------------------------------------------------

/// Whether the tower's current placement position is valid.
#[derive(Component)]
pub struct PlacementValid(pub bool);

// ---------------------------------------------------------------------------
// Behavioral components (shared across tower types)
// ---------------------------------------------------------------------------

/// Entities with this block navigation and require path validation on placement.
#[derive(Component)]
pub struct BlocksNav;

/// Original cost of a placed tower (used for sell refund calculation).
/// Accumulates total investment when upgraded (base cost + upgrade costs).
#[derive(Component)]
pub struct TowerCost(pub u32);

/// Immutable base cost of a tower, set at spawn time. Used by upgrade-cost
/// and repair-cost calculations that scale with the tower's original price
/// regardless of accumulated investment in `TowerCost`.
#[derive(Component, Clone, Copy)]
pub struct BaseCost(pub u32);

/// Display name for a placed tower (set by the tower-type plugin).
#[derive(Component)]
pub struct TowerName(pub &'static str);

/// Stable name of a placed tower, displayed as "ScrapGun #3 (61, 7)".
/// Gameplay records copy it, so it still names the tower after the tower is
/// sold, unlike its `Entity`.
///
/// `confirm_tower_placement` inserts it once, so placement previews have
/// none.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TowerId {
    /// Blueprint name, e.g. "ScrapGun".
    pub kind: &'static str,
    /// Counts per kind from 1, in placement order. Never reused within a run.
    pub serial: u32,
    /// Grid cell the tower was placed on.
    pub cell: IVec2,
}

impl fmt::Display for TowerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} #{} ({}, {})",
            self.kind, self.serial, self.cell.x, self.cell.y
        )
    }
}

/// The last `TowerId::serial` handed out for each tower kind. Reset when a
/// run starts, or set to the saved serials for a load.
#[derive(Resource, Default, Clone, Debug)]
pub struct TowerSerials(HashMap<&'static str, u32>);

impl TowerSerials {
    /// Take the next serial for `kind`: 1 for its first tower in the run.
    pub fn next(&mut self, kind: &'static str) -> u32 {
        let serial = self.0.entry(kind).or_insert(0);
        *serial += 1;
        *serial
    }

    /// The last serial handed out for each kind that has one, in no order.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, u32)> + '_ {
        self.0.iter().map(|(&kind, &serial)| (kind, serial))
    }
}

/// The serials of a saved run: the last one handed out for each kind.
impl FromIterator<(&'static str, u32)> for TowerSerials {
    fn from_iter<I: IntoIterator<Item = (&'static str, u32)>>(serials: I) -> Self {
        Self(serials.into_iter().collect())
    }
}

/// A tower that a load has just restored (`crate::save::restore`), until
/// the end of its first frame, when `settle_restored_towers` gives it the
/// look of its state. Meanwhile the systems that react to a tower's
/// change leave out what only a change in play does: a restored upgrade
/// does not flash the tower, and restored rubble plays no sound and
/// triggers no `TowerBecameRubble`.
#[derive(Component)]
pub struct Restored;

/// Marker for the selection ring child spawned on the inspected tower.
#[derive(Component)]
pub struct SelectionRing;

/// Brief white flash after upgrading a tower.
#[derive(Component)]
pub struct UpgradeFlash {
    pub timer: Timer,
    pub target_color: Color,
}

/// Tower hit points. Only on BlocksNav towers (impassable towers that can be attacked).
/// When current reaches 0, the tower becomes rubble.
#[derive(Component)]
pub struct TowerHealth {
    pub current: f32,
    pub max: f32,
}

impl TowerHealth {
    /// Full health for a tower that costs `cost`: `cost × hp_per_cost`.
    pub fn for_cost(cost: u32, rules: &TowerRules) -> Self {
        let max = cost as f32 * rules.hp_per_cost;
        Self { current: max, max }
    }

    /// Effectiveness multiplier based on HP thresholds.
    /// Above 50% → 1.0, above 25% up to 50% → 0.75, above 0 up to 25% → 0.5,
    /// 0 → 0.0
    pub fn effectiveness(&self) -> f32 {
        let frac = self.fraction();
        if frac > 0.5 {
            1.0
        } else if frac > 0.25 {
            0.75
        } else if frac > 0.0 {
            0.5
        } else {
            0.0
        }
    }

    /// HP fraction 0.0..1.0.
    pub fn fraction(&self) -> f32 {
        (self.current / self.max).clamp(0.0, 1.0)
    }
}

/// Aura capability: continuously slows enemies within `range` by multiplying
/// their speed by `factor` for `duration` seconds. Bundles area, strength,
/// and persistence into one component so the slow_aura system needs only
/// `&SlowOnHit` to operate.
#[derive(Component)]
pub struct SlowOnHit {
    pub range: Range,
    pub factor: f32,
    pub duration: f32,
}

#[derive(Component)]
pub struct AoEOnHit {
    pub radius: f32,
    pub damage: f32,
}

impl AoEOnHit {
    /// The blast of one shot from a tower at `effectiveness`: the full
    /// radius, and the damage scaled like the shot's direct damage.
    pub fn payload(&self, effectiveness: f32) -> AoEPayload {
        AoEPayload {
            radius: self.radius,
            damage: self.damage * effectiveness,
        }
    }
}

/// Marker for the visual aura ring sprites (children of an aura tower).
#[derive(Component)]
pub struct AuraVisual;

/// Marker for the range ring preview child (despawned on placement).
#[derive(Component)]
pub struct RangeRing;

/// Projectile visual configuration. Towers with this fire projectiles.
#[derive(Component, Clone)]
pub struct ProjectileVisuals {
    pub speed: f32,
    pub color: Color,
    pub size: Vec2,
    pub trail_color: Color,
    pub trail_interval: f32,
    pub particle_size: f32,
    pub particle_lifetime: f32,
}

// ---------------------------------------------------------------------------
// Turret firing-phase enum (used as a field of the `Turret` capability)
// ---------------------------------------------------------------------------

/// Phase of a turret's targeting state machine. Stored as a field on the
/// `Turret` capability component (see below). The shared `turret_state_machine`
/// system advances this phase; per-tower systems can override it (e.g. force
/// `Idle` while a `Reloading` component is present) before the state machine
/// runs.
#[derive(Default, Debug, PartialEq, Clone, Copy)]
pub enum TurretPhase {
    #[default]
    Idle,
    Acquiring {
        target: Entity,
    },
    Tracking {
        target: Entity,
    },
}

// ---------------------------------------------------------------------------
// Composable capabilities (issue #81)
//
// Each capability is a `Component` that owns the slice of state it cares
// about as fields, expressed via domain-newtype properties (`Damage`,
// `Range`, `Cooldown`, `Speed`). The implicit "kind" of a property is its
// home: `Turret.range` is firing range, `ScrapCollector.range` is scrap
// pickup range, `ChainLightning.arc_range` is chain hop range.
// ---------------------------------------------------------------------------

/// Per-shot damage value. Domain newtype — used as a field on capability
/// components (e.g. `Turret.damage`, `AoeOnHit.damage`), not as a component
/// on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Damage(pub f32);

/// Distance in world units. Domain newtype — used as a field on capability
/// components (e.g. `Turret.range`, `ScrapCollector.range`,
/// `ChainLightning.arc_range`). The kind of range is implicit in the field's
/// home; no generic `Range<K>` is needed because each capability owns the
/// range that means something to it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Range(pub f32);

/// One-shot timer that gates a periodic action (firing, reloading). Domain
/// newtype — used as a field on capability components, not a component on its
/// own.
#[derive(Clone, Debug)]
pub struct Cooldown(pub Timer);

impl Cooldown {
    /// Creates a one-shot cooldown of `secs` seconds, pre-ticked to fully
    /// elapsed so the first action fires immediately on aim lock.
    pub fn from_secs(secs: f32) -> Self {
        let mut t = Timer::from_seconds(secs, TimerMode::Once);
        t.tick(t.duration());
        Self(t)
    }
}

/// Movement or projectile speed in world units per second. Domain newtype.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed(pub f32);

/// Aggregate firing capability for projectile-launching towers. Owns the
/// damage, range, cooldown, aiming tolerance, and current phase as fields.
/// Custom turret-like behaviors (e.g. a Mortar Reloading phase) extend purely
/// additively by inserting an extra component and a per-tower system that
/// mutates `phase` before the shared `turret_state_machine` runs.
#[derive(Component)]
pub struct Turret {
    pub damage: Damage,
    pub range: Range,
    pub cooldown: Cooldown,
    pub aim_tolerance: f32,
    pub phase: TurretPhase,
}

impl Turret {
    /// Builds a `Turret` from the discrete properties supplied at spawn time.
    /// `cooldown_secs` becomes a fully-elapsed one-shot timer so the first
    /// shot fires on aim lock.
    pub fn new(damage: Damage, range: Range, cooldown_secs: f32, aim_tolerance: f32) -> Self {
        Self {
            damage,
            range,
            cooldown: Cooldown::from_secs(cooldown_secs),
            aim_tolerance,
            phase: TurretPhase::Idle,
        }
    }
}

/// Immutable display color of a tower's body sprite. Used by the upgrade-flash
/// reset, the degradation tint, and the tier-flash transition. The canonical
/// source of a tower's "default look".
#[derive(Component, Clone, Copy)]
pub struct TowerColor(pub Color);

/// Marker for towers that supply their own `TowerWantsToFire` observer and
/// must opt out of the default projectile-spawning observer. Bespoke firing
/// behavior (e.g. an arcing mortar shell, a multi-shot burst) lives in the
/// per-tower module's plugin.
#[derive(Component)]
pub struct CustomFire;

// ---------------------------------------------------------------------------
// Tower registry
// ---------------------------------------------------------------------------

/// A blueprint describing how to spawn a tower type. Tower-type plugins
/// register one of these during startup.
pub struct TowerBlueprint {
    pub name: &'static str,
    /// From the tower type's `stats.ron`: set at Startup and again on each
    /// reload (`tower::tuning`).
    pub cost: u32,
    pub color: Color,
    pub ui_color: Color,
    /// Silhouette on the field and in the build palette. No two tower or
    /// enemy types share one.
    pub shape: Shape,
    pub key: KeyCode,
    pub special_label: &'static str,
    /// Called on the EntityCommands of a freshly spawned tower entity to insert
    /// all type-specific components (marker, stats, visuals, etc.).
    pub spawn_fn: fn(&mut EntityCommands),
}

/// Registry of all available tower types. Tower-type plugins push blueprints
/// here during startup.
#[derive(Resource, Default)]
pub struct TowerRegistry {
    pub blueprints: Vec<TowerBlueprint>,
}

impl TowerRegistry {
    /// The blueprint named `name`, if one is registered.
    pub fn lookup(&self, name: &str) -> Option<&TowerBlueprint> {
        self.blueprints
            .iter()
            .find(|blueprint| blueprint.name == name)
    }
}

// ---------------------------------------------------------------------------
// Range ring config (reactive system spawns the actual shader mesh)
// ---------------------------------------------------------------------------

/// Insert on a tower entity to request a range ring child.
/// A reactive system converts this into a `Mesh2d` + `CircleMaterial`.
#[derive(Component)]
pub struct RangeRingConfig {
    pub range: f32,
    pub color: Color,
}

/// Insert on a tower entity to request gradient slow-aura ring children.
/// Used by towers with `SlowOnHit` (TarPit, ScrapMagnet).
#[derive(Component)]
pub struct SlowAuraRingConfig {
    pub range: f32,
    pub color: Color,
}

/// Pulls nearby scrap drops toward this entity and auto-collects on contact.
/// Present on the pile, the dedicated Magnet tower, and mechanical towers.
#[derive(Component)]
pub struct ScrapCollector {
    pub range: f32,
}

// ---------------------------------------------------------------------------
// Scrap collection aura components
// ---------------------------------------------------------------------------

/// Insert on a tower entity to request a scrap collection aura ring child.
/// A reactive system converts this into a `Mesh2d` + `CircleMaterial`.
/// Separate from `SlowAuraRingConfig` so towers can have both (e.g. TarPit
/// has a slow aura AND a collection aura).
#[derive(Component)]
pub struct CollectionAuraRingConfig {
    pub range: f32,
    pub color: Color,
}

/// Marker for the collection aura ring child (spawned from
/// `CollectionAuraRingConfig`). Distinct from `AuraVisual` to avoid
/// interference during tower stat upgrades.
#[derive(Component)]
pub struct CollectionAura;

// ---------------------------------------------------------------------------
// Upgrade panel stat lines
// ---------------------------------------------------------------------------

/// A single labeled stat line in the upgrade panel.
#[derive(Clone)]
pub struct StatLine {
    pub label: &'static str,
    pub value: String,
    pub color: Color,
}

/// Per-tower stat lines for the upgrade panel.
///
/// `*_common` slots are populated by the shared writer in `tower::upgrade`
/// (DMG, RNG, HP, FIRE RATE, AoE, SLOW, COLLECT). `*_extra` slots are
/// populated by per-tower modules (e.g. Chain Lightning's ARC). Each writer
/// owns its own slot, clears it before re-populating, and never touches
/// other slots — so writers never fight over which lines to keep.
///
/// Decoupling per-tower lines into `extra` (written by tower-owned systems)
/// lets shared `update_upgrade_panel` render any tower without knowing its
/// type.
#[derive(Component, Default)]
pub struct PanelStats {
    pub common: Vec<StatLine>,
    pub extra: Vec<StatLine>,
    pub next_tier_common: Vec<StatLine>,
    pub next_tier_extra: Vec<StatLine>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effectiveness_full_health() {
        let h = TowerHealth {
            current: 100.0,
            max: 100.0,
        };
        assert_eq!(h.effectiveness(), 1.0);
    }

    #[test]
    fn effectiveness_above_half() {
        let h = TowerHealth {
            current: 51.0,
            max: 100.0,
        };
        assert_eq!(h.effectiveness(), 1.0);
    }

    #[test]
    fn effectiveness_at_half() {
        let h = TowerHealth {
            current: 50.0,
            max: 100.0,
        };
        // 50% is not > 50%, so falls to 0.75
        assert_eq!(h.effectiveness(), 0.75);
    }

    #[test]
    fn effectiveness_above_quarter() {
        let h = TowerHealth {
            current: 26.0,
            max: 100.0,
        };
        assert_eq!(h.effectiveness(), 0.75);
    }

    #[test]
    fn effectiveness_at_quarter() {
        let h = TowerHealth {
            current: 25.0,
            max: 100.0,
        };
        // 25% is not > 25%, so falls to 0.5
        assert_eq!(h.effectiveness(), 0.5);
    }

    #[test]
    fn effectiveness_low_health() {
        let h = TowerHealth {
            current: 1.0,
            max: 100.0,
        };
        assert_eq!(h.effectiveness(), 0.5);
    }

    #[test]
    fn effectiveness_zero_health() {
        let h = TowerHealth {
            current: 0.0,
            max: 100.0,
        };
        assert_eq!(h.effectiveness(), 0.0);
    }

    #[test]
    fn fraction_clamped() {
        let over = TowerHealth {
            current: 150.0,
            max: 100.0,
        };
        assert_eq!(over.fraction(), 1.0);

        let under = TowerHealth {
            current: -10.0,
            max: 100.0,
        };
        assert_eq!(under.fraction(), 0.0);
    }

    #[test]
    fn tower_id_display() {
        let id = TowerId {
            kind: "ScrapGun",
            serial: 3,
            cell: IVec2::new(61, 7),
        };
        assert_eq!(id.to_string(), "ScrapGun #3 (61, 7)");
    }

    #[test]
    fn tower_serials_count_per_kind() {
        let mut serials = TowerSerials::default();
        assert_eq!(serials.next("ScrapGun"), 1);
        assert_eq!(serials.next("ScrapGun"), 2);
        assert_eq!(serials.next("Railgun"), 1);
        assert_eq!(serials.next("ScrapGun"), 3);
    }

    #[test]
    fn tower_state_is_operational() {
        assert!(!TowerState::Placing.is_operational());
        assert!(TowerState::Active.is_operational());
        assert!(!TowerState::Rubble.is_operational());
    }

    #[test]
    fn tower_state_is_placed() {
        assert!(!TowerState::Placing.is_placed());
        assert!(TowerState::Active.is_placed());
        assert!(TowerState::Rubble.is_placed());
    }
}

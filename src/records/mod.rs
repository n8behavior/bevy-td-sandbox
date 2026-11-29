//! Gameplay records: the event stream that stats, diagnostics and dev views
//! read.
//!
//! A record is a buffered [`Message`] that states one gameplay fact, such as
//! [`DamageDealt`]. Readers count records in batches. A record copies the
//! stable names it needs ([`TowerId`], the enemy's `EnemyName`), so a reader
//! never has to look up an entity that may be gone by the time it reads.
//!
//! The records, and the code that writes each one:
//!
//! - [`DamageDealt`]: `enemy::damage::damage_enemy`, for each hit on an enemy.
//! - [`EnemyKilled`]: `check_enemy_death`, with the source of the killing
//!   blow and the share of each source that damaged the enemy.
//! - [`ScrapCollected`]: `scrap_magnet_collect`, for each drop picked up.
//! - [`ScrapStolen`]: `enemy_reached_pile`, each time a thief reaches the pile.
//! - [`TowerDamaged`]: `attacks_towers_system`, for each attack on a tower.
//! - [`TowerPlaced`] and [`TowerSold`]: the start and the end of a tower.
//!
//! Records are for counting, not for reacting. Something that must happen
//! now (damage, a flash, particles) is a trigger: an `Event` with observers,
//! such as `projectile::events::ProjectileHit`.

use bevy::prelude::*;

use crate::terrain::components::Terrain;
use crate::tower::components::TowerId;

/// What dealt a point of damage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DamageSource {
    /// A placed tower. The id outlives the tower, so a shot that lands
    /// after its tower is sold still names it.
    Tower(TowerId),
    /// A damaging terrain cell. Only `Radioactive` deals damage today.
    Terrain(Terrain),
}

/// One application of damage to an enemy. Written by
/// `enemy::damage::damage_enemy`, the only code that lowers enemy `Health`.
///
/// `dealt + overkill` is the damage after armor.
#[derive(Message, Clone, Copy, Debug)]
pub struct DamageDealt {
    pub source: DamageSource,
    /// The enemy hit. Bevy never reuses an `Entity` value, so this stays a
    /// fine key after the enemy despawns.
    pub target: Entity,
    /// The enemy's `EnemyName`; every spawned enemy has one.
    pub target_kind: Option<&'static str>,
    /// Damage before armor.
    pub raw: f32,
    /// Health removed: after armor, at most the health left, never negative.
    pub dealt: f32,
    /// Damage after armor beyond the health left.
    pub overkill: f32,
}

/// An enemy killed. Written by `check_enemy_death` when it triggers
/// `EnemyDied`.
///
/// The killer is the source of the hit that took the enemy's last health
/// (`enemy::components::LastDamagedBy`). A later hit on an enemy already at
/// 0 HP deals nothing, so it doesn't take the kill.
///
/// The kill is also shared between every source that damaged the enemy,
/// in proportion to the health each removed
/// (`enemy::components::DamageLedger`).
#[derive(Message, Clone, Debug)]
pub struct EnemyKilled {
    pub enemy: Entity,
    /// The enemy's `EnemyName`.
    pub kind: Option<&'static str>,
    /// `None` only if nothing ever damaged it, e.g. a test that sets
    /// `Health`.
    pub killer: Option<DamageSource>,
    /// Each source's share of the kill, in the order the sources first hit:
    /// the health it removed divided by the health all of them removed. The
    /// shares add up to 1, also for an enemy that regenerated. Terrain keeps
    /// its share, so the shares of towers can add up to less. Empty when
    /// `killer` is `None`.
    pub shares: Vec<(DamageSource, f32)>,
    /// `LootValue` plus `StolenScrap`: the value of its drop.
    pub loot: u32,
}

/// What picked up a scrap drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Collector {
    /// The scrap pile's own collector.
    Pile,
    /// A placed tower with a `ScrapCollector`.
    Tower(TowerId),
}

/// A scrap drop picked up and added to the pile. Written by
/// `scrap_magnet_collect`.
#[derive(Message, Clone, Copy, Debug)]
pub struct ScrapCollected {
    pub collector: Collector,
    /// The drop's value.
    pub amount: u32,
    /// The source credited with the kill that made the drop, whoever picks
    /// it up.
    pub dropped_by: Option<DamageSource>,
}

/// A scrap thief reached the pile. Written by `enemy_reached_pile`, once
/// for each thief that gets there, so it also counts the visits.
#[derive(Message, Clone, Copy, Debug)]
pub struct ScrapStolen {
    pub enemy: Entity,
    /// The thief's `EnemyName`.
    pub kind: Option<&'static str>,
    /// Scrap taken from the pile: 0 when the pile is empty.
    pub amount: u32,
}

/// One attack on a tower. Written by `attacks_towers_system`.
#[derive(Message, Clone, Copy, Debug)]
pub struct TowerDamaged {
    pub tower: TowerId,
    pub attacker: Entity,
    /// The attacker's `EnemyName`.
    pub attacker_kind: Option<&'static str>,
    /// The attack's damage.
    pub raw: f32,
    /// Health removed: at most the health the tower had left.
    pub dealt: f32,
    /// True only on the hit that turns the tower to rubble.
    pub destroyed: bool,
}

/// A tower placed: the start of its record. Written by
/// `confirm_tower_placement`.
#[derive(Message, Clone, Copy, Debug)]
pub struct TowerPlaced {
    pub tower: TowerId,
    /// Scrap paid for it.
    pub cost: u32,
}

/// A tower sold, rubble or not: the end of its record. Written by
/// `TowerSales::sell`, for a right-click sale and for the pile growing over
/// the tower.
#[derive(Message, Clone, Copy, Debug)]
pub struct TowerSold {
    pub tower: TowerId,
    /// Scrap returned to the pile.
    pub refund: u32,
}

/// Registers the record messages.
pub struct RecordsPlugin;

impl Plugin for RecordsPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<DamageDealt>()
            .add_message::<EnemyKilled>()
            .add_message::<ScrapCollected>()
            .add_message::<ScrapStolen>()
            .add_message::<TowerDamaged>()
            .add_message::<TowerPlaced>()
            .add_message::<TowerSold>();
    }
}

//! Components specific to the Mortar tower.
//!
//! Mortar demonstrates the issue #81 acceptance criterion: a tower with a
//! unique behavioral phase (`Reloading`), a unique stat (`ReloadSecs`), and
//! a unique upgrade dimension (`ReloadKind`) — all defined inside this
//! module without touching shared tower code.

use bevy::prelude::*;

use crate::tower::components::TowerName;
use crate::tower::upgrade::UpgradeKind;
use crate::tuning::Tuned;

use super::MortarStats;

/// Marker for Mortar towers.
#[derive(Component)]
pub struct Mortar;

/// Active reload state. Inserted by `mortar_fire_observer` immediately after
/// a Mortar fires; removed by `tick_reload` when the timer expires. While
/// present, `block_mortar_during_reload` forces `Turret.phase = Idle` each
/// FixedUpdate so the shared turret state machine never advances to `Fire`.
#[derive(Component)]
pub struct Reloading {
    pub timer: Timer,
}

/// Live reload duration in seconds. Mutated by `scale_reload_on_track` when
/// `UpgradeApplied<ReloadKind>` fires (ratio against the previous tier's
/// multiplier in `MortarStats::reload_upgrade` — no separate snapshot
/// needed).
#[derive(Component, Clone, Copy)]
pub struct ReloadSecs(pub f32);

/// The reload upgrade dimension: spend scrap (L key) to reduce the Mortar's
/// reload time. A self-contained `UpgradeKind` impl that demonstrates how a
/// per-tower module declares its own track without touching the shared
/// upgrade machinery. Its tables are `MortarStats::reload_upgrade`, in the
/// Mortar's own `stats.ron`.
#[derive(Debug)]
pub struct ReloadKind;

impl UpgradeKind for ReloadKind {
    const KEY: KeyCode = KeyCode::KeyL;
    const MAX_TIER: u8 = 2;
    const LABEL: &'static str = "Reload";
    const FLOAT_COLOR: Color = Color::srgb(0.95, 0.55, 0.25);

    type Tuning = Tuned<MortarStats>;

    fn cost(
        stats: &Tuned<MortarStats>,
        _tower: Option<&TowerName>,
        current_tier: u8,
        _base_cost: u32,
    ) -> u32 {
        stats.0.reload_upgrade.costs[current_tier as usize]
    }
}

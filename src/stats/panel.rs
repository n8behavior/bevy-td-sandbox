//! The stats section of the tower panel: three lines from the inspected
//! tower's [`TowerRecord`].
//!
//! ```text
//! KILLS 12  DMG 840  TAKEN 60
//! COST 150  RETURN 95  NET -55
//! PAID OFF: wave 7
//! ```
//!
//! The panel rebuilds only on its own triggers (`update_upgrade_panel`),
//! and a hit doesn't rebuild it. So the rows carry a [`TowerStatsRow`], and
//! [`refresh_tower_stats_rows`] rewrites their text every
//! [`REFRESH_SECS`] while the panel is open.

use bevy::prelude::*;

use crate::tower::components::{SlowOnHit, Tower, TowerHealth, TowerId};
use crate::tower::upgrade::{InspectedTower, PanelSection, PanelSections, STAT_COLOR};
use crate::ui::hud::format_clock;

use super::towers::{RunMoment, TowerRecord, TowerRecords};

/// How often the stats rows of an open panel are rewritten.
pub const REFRESH_SECS: f32 = 0.5;

/// The section's place in the panel: below the tower's stats and upgrade
/// line, above the controls (targeting is 100).
const SECTION_ORDER: i32 = 50;

/// One line of the stats section, showing line `line` of
/// [`stats_lines`] for `tower`.
#[derive(Component, Debug)]
pub struct TowerStatsRow {
    pub tower: Entity,
    pub line: usize,
}

/// Which combat numbers a tower's first stats line shows.
#[derive(Clone, Copy, Debug)]
pub struct StatsLayout {
    /// A `SlowOnHit` tower shows its slow time instead of its kills and
    /// damage.
    pub slows: bool,
    /// A tower with `TowerHealth` shows the damage it took.
    pub takes_damage: bool,
}

/// The three lines of the stats section for `record`.
pub fn stats_lines(record: &TowerRecord, layout: StatsLayout) -> [String; 3] {
    let mut combat = if layout.slows {
        vec![format!("SLOWED {:.0}s", record.slow_secs)]
    } else {
        vec![
            format!("KILLS {}", record.kills),
            format!("DMG {:.0}", record.damage_dealt),
        ]
    };
    if layout.takes_damage {
        combat.push(format!("TAKEN {:.0}", record.damage_taken));
    }

    let net = record.net();
    let sign = if net > 0 { "+" } else { "" };
    let economy = format!(
        "COST {}  RETURN {}  NET {sign}{net}",
        record.cost(),
        record.total_return()
    );

    let paid_off = match record.paid_off {
        None => "PAID OFF: not yet".to_string(),
        Some(RunMoment::Wave(wave)) => format!("PAID OFF: wave {wave}"),
        Some(RunMoment::Time(secs)) => format!("PAID OFF: {}", format_clock(secs)),
    };

    [combat.join("  "), economy, paid_off]
}

/// The stats lines of the placed tower `tower`, if it has a record.
fn lines_of(
    tower: &TowerId,
    slows: bool,
    takes_damage: bool,
    records: &TowerRecords,
) -> Option<[String; 3]> {
    let layout = StatsLayout {
        slows,
        takes_damage,
    };
    records.get(tower).map(|record| stats_lines(record, layout))
}

/// Panel section: the three stats lines of the inspected tower.
fn render_tower_stats_section(world: &mut World, panel: Entity, tower: Entity, _spendable: u32) {
    let entity = world.entity(tower);
    let Some(id) = entity.get::<TowerId>() else {
        return;
    };
    let Some(records) = world.get_resource::<TowerRecords>() else {
        return;
    };
    let slows = entity.contains::<SlowOnHit>();
    let takes_damage = entity.contains::<TowerHealth>();
    let Some(lines) = lines_of(id, slows, takes_damage, records) else {
        return;
    };
    for (line, text) in lines.into_iter().enumerate() {
        let row = world
            .spawn((
                Text::new(text),
                TextColor(STAT_COLOR),
                TextFont {
                    font_size: FontSize::Px(13.0),
                    ..default()
                },
                TowerStatsRow { tower, line },
            ))
            .id();
        world.entity_mut(panel).add_child(row);
    }
}

/// Registers the stats section in the tower panel.
pub fn register_tower_stats_section(mut sections: ResMut<PanelSections>) {
    sections.add(PanelSection {
        order: SECTION_ORDER,
        render: render_tower_stats_section,
    });
}

/// Rewrites the stats rows of the open panel from the inspected tower's
/// record. Runs every [`REFRESH_SECS`], and touches only the text that
/// changed.
pub fn refresh_tower_stats_rows(
    inspected: Res<InspectedTower>,
    towers: Query<(&TowerId, Has<SlowOnHit>, Has<TowerHealth>), With<Tower>>,
    records: Res<TowerRecords>,
    mut rows: Query<(&TowerStatsRow, &mut Text)>,
) {
    let Some(tower) = inspected.0 else { return };
    let Ok((id, slows, takes_damage)) = towers.get(tower) else {
        return;
    };
    let Some(lines) = lines_of(id, slows, takes_damage, &records) else {
        return;
    };
    for (row, mut text) in &mut rows {
        if row.tower == tower {
            text.set_if_neq(Text::new(lines[row.line].clone()));
        }
    }
}

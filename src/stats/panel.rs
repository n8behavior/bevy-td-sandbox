//! The stats section of the tower panel: three lines from the inspected
//! tower's [`TowerRecord`].
//!
//! ```text
//! KILLS 12.4  DMG 840  TAKEN 60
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
    /// A `SlowOnHit` tower shows its slow time instead of its kill points
    /// and damage.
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
            format!("KILLS {:.1}", record.kill_points),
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

/// Panel section: the three stats lines of the inspected tower.
fn render_tower_stats_section(world: &mut World, panel: Entity, tower: Entity, _spendable: u32) {
    let entity = world.entity(tower);
    let Some(id) = entity.get::<TowerId>() else {
        return;
    };
    let Some(record) = world
        .get_resource::<TowerRecords>()
        .and_then(|records| records.get(id))
    else {
        return;
    };
    let layout = StatsLayout {
        slows: entity.contains::<SlowOnHit>(),
        takes_damage: entity.contains::<TowerHealth>(),
    };
    let lines = stats_lines(record, layout);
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
    let Some(record) = records.get(id) else {
        return;
    };
    let lines = stats_lines(
        record,
        StatsLayout {
            slows,
            takes_damage,
        },
    );
    for (row, mut text) in &mut rows {
        if row.tower == tower {
            text.set_if_neq(Text::new(lines[row.line].clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::ecs::system::RunSystemOnce;
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::pile::resources::PileScrap;
    use crate::records::{DamageDealt, DamageSource, EnemyKilled, TowerPlaced};
    use crate::states::{GameState, PlayPhase};
    use crate::stats::StatsPlugin;
    use crate::test_helpers::{insert_tower_rules, make_test_stats, ui_app};
    use crate::tower::components::{
        BaseCost, PanelStats, TowerCost, TowerName, TowerRegistry, TowerState,
    };
    use crate::tower::upgrade::{
        Primary, UpgradeTrack, register_default_panel_sections, setup_upgrade_panel,
        update_upgrade_panel,
    };

    const GUN: TowerId = TowerId {
        kind: "ScrapGun",
        serial: 3,
        cell: IVec2::new(61, 7),
    };
    const GUN_LAYOUT: StatsLayout = StatsLayout {
        slows: false,
        takes_damage: true,
    };
    const TAR_PIT_LAYOUT: StatsLayout = StatsLayout {
        slows: true,
        takes_damage: false,
    };
    const MAGNET_LAYOUT: StatsLayout = StatsLayout {
        slows: true,
        takes_damage: true,
    };

    // -- stats_lines --

    #[test]
    fn a_gun_that_has_not_paid_off_shows_a_negative_net() {
        let record = TowerRecord {
            kill_points: 12.38,
            damage_dealt: 840.4,
            damage_taken: 60.0,
            invested: 120,
            repairs_spent: 30,
            returned: 95,
            ..TowerRecord::new(GUN)
        };
        assert_eq!(
            stats_lines(&record, GUN_LAYOUT),
            [
                "KILLS 12.4  DMG 840  TAKEN 60",
                "COST 150  RETURN 95  NET -55",
                "PAID OFF: not yet",
            ]
        );
    }

    #[test]
    fn kill_points_show_one_decimal() {
        for (points, shown) in [
            (0.0, "KILLS 0.0"),
            (1.0 / 3.0, "KILLS 0.3"),
            (2.96, "KILLS 3.0"),
            (41.0, "KILLS 41.0"),
        ] {
            let record = TowerRecord {
                kill_points: points,
                ..TowerRecord::new(GUN)
            };
            let combat = &stats_lines(&record, GUN_LAYOUT)[0];
            assert!(combat.starts_with(&format!("{shown}  DMG")), "{combat}");
        }
    }

    #[test]
    fn a_tar_pit_shows_its_slow_time_and_no_damage_taken() {
        let record = TowerRecord {
            slow_secs: 42.3,
            invested: 60,
            returned: 75,
            paid_off: Some(RunMoment::Wave(4)),
            ..TowerRecord::new(GUN)
        };
        assert_eq!(
            stats_lines(&record, TAR_PIT_LAYOUT),
            [
                "SLOWED 42s",
                "COST 60  RETURN 75  NET +15",
                "PAID OFF: wave 4"
            ]
        );
    }

    #[test]
    fn a_magnet_shows_its_slow_time_and_the_damage_it_took() {
        let record = TowerRecord {
            slow_secs: 9.0,
            damage_taken: 30.0,
            invested: 40,
            returned: 40,
            paid_off: Some(RunMoment::Time(65.5)),
            ..TowerRecord::new(GUN)
        };
        assert_eq!(
            stats_lines(&record, MAGNET_LAYOUT),
            [
                "SLOWED 9s  TAKEN 30",
                "COST 40  RETURN 40  NET 0",
                "PAID OFF: 01:05",
            ]
        );
    }

    #[test]
    fn a_sold_towers_refund_is_part_of_its_return() {
        let record = TowerRecord {
            invested: 100,
            returned: 10,
            refund: 60,
            ..TowerRecord::new(GUN)
        };
        assert_eq!(
            stats_lines(&record, GUN_LAYOUT)[1],
            "COST 100  RETURN 70  NET -30"
        );
    }

    // -- the section in the panel --

    /// The time each update advances.
    const FRAME: Duration = Duration::from_millis(100);

    /// `ui_app` with the tower panel, its default sections, and
    /// `StatsPlugin`, at [`FRAME`] per update.
    fn panel_app() -> App {
        let mut app = ui_app();
        insert_tower_rules(&mut app);
        // The app entered `Playing` before the plugin was added.
        app.insert_resource(make_test_stats())
            .insert_resource(PileScrap { amount: 1_000 })
            .init_resource::<TowerRegistry>()
            .insert_resource(TimeUpdateStrategy::ManualDuration(FRAME))
            .add_plugins(StatsPlugin)
            .add_systems(
                Update,
                update_upgrade_panel.run_if(in_state(GameState::Playing)),
            );
        // Startup ran before the plugin was added, too.
        let world = app.world_mut();
        world.run_system_once(setup_upgrade_panel).unwrap();
        world
            .run_system_once(register_default_panel_sections)
            .unwrap();
        world.run_system_once(register_tower_stats_section).unwrap();
        app
    }

    /// Places a ScrapGun for 50, then inspects it.
    fn inspect_gun(app: &mut App) -> Entity {
        let tower = app
            .world_mut()
            .spawn((
                Tower,
                TowerState::Active,
                TowerName("ScrapGun"),
                GUN,
                UpgradeTrack::<Primary>::default(),
                TowerCost(50),
                BaseCost(50),
                TowerHealth {
                    current: 250.0,
                    max: 250.0,
                },
                PanelStats::default(),
            ))
            .id();
        app.world_mut().write_message(TowerPlaced {
            tower: GUN,
            cost: 50,
        });
        app.update();
        app.insert_resource(InspectedTower(Some(tower)));
        app.update();
        tower
    }

    /// The stats rows, in line order.
    fn rows(app: &mut App) -> Vec<(Entity, String)> {
        let world = app.world_mut();
        let mut rows: Vec<_> = world
            .query::<(Entity, &TowerStatsRow, &Text)>()
            .iter(world)
            .map(|(entity, row, text)| (row.line, entity, text.0.clone()))
            .collect();
        rows.sort();
        rows.into_iter()
            .map(|(_, entity, text)| (entity, text))
            .collect()
    }

    /// The text of each line of the panel, top to bottom.
    fn panel_texts(app: &mut App) -> Vec<String> {
        let world = app.world_mut();
        let panel = world
            .query_filtered::<&Children, With<crate::tower::upgrade::UpgradePanel>>()
            .single(world)
            .unwrap()
            .to_vec();
        panel
            .iter()
            .filter_map(|&child| world.get::<Text>(child).map(|text| text.0.clone()))
            .collect()
    }

    #[test]
    fn the_panel_shows_the_stats_lines_below_the_upgrade_line() {
        let mut app = panel_app();
        let tower = inspect_gun(&mut app);

        let texts: Vec<String> = rows(&mut app).into_iter().map(|(_, text)| text).collect();
        assert_eq!(
            texts,
            [
                "KILLS 0.0  DMG 0  TAKEN 0",
                "COST 50  RETURN 0  NET -50",
                "PAID OFF: not yet",
            ]
        );
        assert!(
            rows(&mut app)
                .iter()
                .all(|(row, _)| { app.world().get::<TowerStatsRow>(*row).unwrap().tower == tower })
        );

        let panel = panel_texts(&mut app);
        let upgrade = panel.iter().position(|t| t.starts_with("[U] Upgrade"));
        let stats = panel.iter().position(|t| t.starts_with("KILLS"));
        let sell = panel.iter().position(|t| t.starts_with("[RMB] Sell"));
        assert_eq!(
            (upgrade.map(|i| i + 1), stats.map(|i| i + 3)),
            (stats, sell),
            "stats right after the upgrade line, the controls after them: {panel:?}"
        );
    }

    #[test]
    fn during_a_wave_the_rows_update_at_most_twice_a_second_without_a_rebuild() {
        let mut app = panel_app();
        inspect_gun(&mut app);
        app.world_mut()
            .resource_mut::<NextState<PlayPhase>>()
            .set(PlayPhase::Defending);
        app.update();
        let before: Vec<Entity> = rows(&mut app).into_iter().map(|(row, _)| row).collect();
        let mut text = rows(&mut app)[0].1.clone();

        // A hit every frame for 2 s.
        let mut rewrites = 0;
        for _ in 0..20 {
            app.world_mut().write_message(DamageDealt {
                source: DamageSource::Tower(GUN),
                target: Entity::PLACEHOLDER,
                target_kind: Some("Runner"),
                raw: 1.0,
                dealt: 1.0,
                overkill: 0.0,
            });
            app.update();
            let now = rows(&mut app)[0].1.clone();
            if now != text {
                rewrites += 1;
                text = now;
            }
        }

        assert!(
            (3..=4).contains(&rewrites),
            "every 0.5 s in 2 s: {rewrites} rewrites"
        );
        let after: Vec<Entity> = rows(&mut app).into_iter().map(|(row, _)| row).collect();
        assert_eq!(after, before, "the same rows: the panel was not rebuilt");

        for _ in 0..5 {
            app.update();
        }
        assert_eq!(rows(&mut app)[0].1, "KILLS 0.0  DMG 20  TAKEN 0");
    }

    #[test]
    fn the_open_panel_shows_the_guns_share_of_a_kill_that_another_tower_finished() {
        let mut app = panel_app();
        inspect_gun(&mut app);
        let other = DamageSource::Tower(TowerId {
            kind: "Railgun",
            serial: 1,
            cell: IVec2::new(9, 9),
        });

        app.world_mut().write_message(EnemyKilled {
            enemy: Entity::PLACEHOLDER,
            kind: Some("Brute"),
            killer: Some(other),
            shares: vec![(DamageSource::Tower(GUN), 2.0 / 3.0), (other, 1.0 / 3.0)],
            loot: 30,
        });
        for _ in 0..6 {
            app.update();
        }

        assert_eq!(rows(&mut app)[0].1, "KILLS 0.7  DMG 0  TAKEN 0");
    }
}

//! The tables of the end-of-run report: every tower of the run, and each
//! wave of a Classic run.
//!
//! [`tower_rows`] and [`wave_rows`] build the rows as text from the
//! records alone, so the end-of-run screen (`crate::ui::game_over`) only
//! lays them out. [`log_run_report`] prints the same tables to the log on
//! entering GameOver, so every playtest leaves a record of its run. On web
//! the log is the browser console.
//!
//! ```text
//! Run report, towers: 2
//! Tower                Status  Cost  Return  Net  Paid off  Kills  Damage  Taken   Rubbled  Repairs
//! Railgun #1 (40, 12)  Active   150     210  +60    wave 4   12.4     840     60         0        0
//! ScrapGun #1 (3, 4)     Sold    70      30  -40     never    0.5      40     80  1 (0:12)        1
//! Run report, waves: 1
//! Wave  Time  Kills  Leaked  Picked up  Spent  Lost        Pile  Towers lost
//! 1     1:02      0       0          0      0     0  250 -> 230            0
//! ```
//!
//! Rubbled is the times a tower turned to rubble, and the time it spent as
//! rubble. Lost is the scrap stolen and expired in the wave.

use bevy::prelude::*;

use crate::states::GameMode;
use crate::ui::hud::format_clock;

use super::summary::format_duration;
use super::towers::{RunMoment, TowerRecord, TowerRecords, TowerStatus};
use super::waves::{WaveRecord, WaveRecords};

/// The columns of the Towers table, one per cell of [`tower_rows`].
pub const TOWER_COLUMNS: [&str; 11] = [
    "Tower", "Status", "Cost", "Return", "Net", "Paid off", "Kills", "Damage", "Taken", "Rubbled",
    "Repairs",
];

/// The columns of the Waves table, one per cell of [`wave_rows`].
pub const WAVE_COLUMNS: [&str; 9] = [
    "Wave",
    "Time",
    "Kills",
    "Leaked",
    "Picked up",
    "Spent",
    "Lost",
    "Pile",
    "Towers lost",
];

/// The rows of the Towers table: one per tower of the run, sold and rubble
/// towers included, the most damage dealt first. A tie keeps the order in
/// which the towers were placed.
pub fn tower_rows(records: &TowerRecords) -> Vec<Vec<String>> {
    let mut towers: Vec<&TowerRecord> = records.iter().collect();
    towers.sort_by(|a, b| {
        b.damage_dealt
            .total_cmp(&a.damage_dealt)
            .then(a.order.cmp(&b.order))
    });
    towers.into_iter().map(tower_row).collect()
}

/// A row of the Towers table. Kills have one decimal, as in the tower
/// panel; damage is whole.
fn tower_row(tower: &TowerRecord) -> Vec<String> {
    vec![
        tower.id.to_string(),
        status_label(tower.status).to_string(),
        tower.cost().to_string(),
        tower.total_return().to_string(),
        format_net(tower.net()),
        format_paid_off(tower.paid_off),
        format!("{:.1}", tower.kill_points),
        format!("{:.0}", tower.damage_dealt),
        format!("{:.0}", tower.damage_taken),
        format_rubbled(tower),
        tower.repairs.to_string(),
    ]
}

/// "Active", "Rubble" or "Sold".
pub fn status_label(status: TowerStatus) -> &'static str {
    match status {
        TowerStatus::Active => "Active",
        TowerStatus::Rubble => "Rubble",
        TowerStatus::Sold => "Sold",
    }
}

/// A net in scrap, with a sign unless it is 0: "+60", "-20", "0".
pub fn format_net(net: i64) -> String {
    if net > 0 {
        format!("+{net}")
    } else {
        net.to_string()
    }
}

/// When a tower paid off, as the HUD showed it: "wave 4" in Classic, the
/// run clock in Endless ("01:05"), or "never".
pub fn format_paid_off(paid_off: Option<RunMoment>) -> String {
    match paid_off {
        None => "never".to_string(),
        Some(RunMoment::Wave(wave)) => format!("wave {wave}"),
        Some(RunMoment::Time(secs)) => format_clock(secs),
    }
}

/// The times a tower turned to rubble, then the time it spent as rubble
/// if it ever did: "0", "1 (0:12)".
pub fn format_rubbled(tower: &TowerRecord) -> String {
    if tower.rubbled == 0 {
        return "0".to_string();
    }
    format!("{} ({})", tower.rubbled, format_duration(tower.rubble_secs))
}

/// The rows of the Waves table: one per wave played, the first first.
/// Lost is the scrap stolen and expired, and Pile its scrap at the start of
/// the round and the end of the wave.
pub fn wave_rows(records: &WaveRecords) -> Vec<Vec<String>> {
    records.waves.iter().map(wave_row).collect()
}

fn wave_row(wave: &WaveRecord) -> Vec<String> {
    vec![
        wave.wave.to_string(),
        format_duration(wave.duration_secs),
        wave.kills().to_string(),
        wave.leaks().to_string(),
        wave.scrap.picked_up.to_string(),
        wave.scrap.spent.to_string(),
        (wave.scrap.stolen + wave.scrap.expired).to_string(),
        format!("{} -> {}", wave.pile_start, wave.pile_end),
        wave.towers.lost.to_string(),
    ]
}

/// A table as lines of plain text: the header, then a line per row. Each
/// column is as wide as its widest cell; the first is aligned left, the
/// others right, and two spaces part them.
pub fn table_lines(columns: &[&str], rows: &[Vec<String>]) -> Vec<String> {
    let widths: Vec<usize> = (0..columns.len())
        .map(|column| {
            rows.iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .chain([columns[column].chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let line = |cells: Vec<&str>| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .enumerate()
            .map(|(column, (cell, &width))| {
                if column == 0 {
                    format!("{cell:<width$}")
                } else {
                    format!("{cell:>width$}")
                }
            })
            .collect();
        padded.join("  ").trim_end().to_string()
    };
    std::iter::once(line(columns.to_vec()))
        .chain(
            rows.iter()
                .map(|row| line(row.iter().map(String::as_str).collect())),
        )
        .collect()
}

/// The report as the log prints it, a line each: the Towers table, then
/// in Classic the Waves table. Endless has no waves.
pub fn report_lines(mode: GameMode, towers: &TowerRecords, waves: &WaveRecords) -> Vec<String> {
    let rows = tower_rows(towers);
    let mut lines = vec![format!("Run report, towers: {}", rows.len())];
    lines.extend(table_lines(&TOWER_COLUMNS, &rows));
    if mode == GameMode::Classic {
        let rows = wave_rows(waves);
        lines.push(format!("Run report, waves: {}", rows.len()));
        lines.extend(table_lines(&WAVE_COLUMNS, &rows));
    }
    lines
}

/// On entering GameOver, prints the report to the log at `info`, a line per
/// row. It runs after `end_tower_records`, on leaving Playing, so the time
/// as rubble of a tower still rubble counts until the end.
pub fn log_run_report(mode: Res<GameMode>, towers: Res<TowerRecords>, waves: Res<WaveRecords>) {
    for line in report_lines(*mode, &towers, &waves) {
        info!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::EnemyCounts;
    use crate::records::{
        Collector, DamageDealt, DamageSource, EnemyKilled, ScrapCollected, TowerDamaged,
        TowerPlaced, TowerSold,
    };
    use crate::stats::waves::{ScrapFlow, TowerCounts};
    use crate::tower::components::TowerId;

    fn id(kind: &'static str, serial: u32) -> TowerId {
        TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 4),
        }
    }

    fn place(records: &mut TowerRecords, tower: TowerId, cost: u32) {
        records.count_placed(&TowerPlaced { tower, cost });
    }

    fn damage(records: &mut TowerRecords, tower: TowerId, dealt: f32) {
        records.count_damage(&DamageDealt {
            source: DamageSource::Tower(tower),
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: dealt,
            dealt,
            overkill: 0.0,
        });
    }

    /// The first cell of each row: the tower.
    fn names(rows: &[Vec<String>]) -> Vec<String> {
        rows.iter().map(|row| row[0].clone()).collect()
    }

    #[test]
    fn towers_sort_by_damage_dealt_and_ties_by_placement() {
        let mut records = TowerRecords::default();
        // Placed in this order: the serials don't tell it across kinds.
        let towers = [
            (id("ScrapGun", 1), 40.0),
            (id("Railgun", 1), 900.0),
            (id("Magnet", 1), 0.0),
            (id("ScrapGun", 2), 40.0),
            (id("Explosive", 1), 40.0),
            (id("TarPit", 1), 0.0),
        ];
        for (tower, dealt) in towers {
            place(&mut records, tower, 50);
            damage(&mut records, tower, dealt);
        }

        assert_eq!(
            names(&tower_rows(&records)),
            [
                "Railgun #1 (1, 4)",
                "ScrapGun #1 (1, 4)",
                "ScrapGun #2 (2, 4)",
                "Explosive #1 (1, 4)",
                "Magnet #1 (1, 4)",
                "TarPit #1 (1, 4)",
            ]
        );
    }

    #[test]
    fn every_tower_has_a_row_with_its_status() {
        let (active, rubble, sold) = (id("Railgun", 1), id("ScrapGun", 1), id("Magnet", 1));
        let mut records = TowerRecords::default();
        place(&mut records, active, 150);
        place(&mut records, rubble, 50);
        place(&mut records, sold, 80);
        damage(&mut records, active, 30.0);
        damage(&mut records, rubble, 20.0);
        records.count_rubble(&rubble, 10.0);
        records.count_sale(
            &TowerSold {
                tower: sold,
                refund: 40,
            },
            None,
            12.0,
        );

        let rows = tower_rows(&records);
        let statuses: Vec<(&str, &str)> = rows
            .iter()
            .map(|row| (row[0].as_str(), row[1].as_str()))
            .collect();
        assert_eq!(
            statuses,
            [
                ("Railgun #1 (1, 4)", "Active"),
                ("ScrapGun #1 (1, 4)", "Rubble"),
                ("Magnet #1 (1, 4)", "Sold"),
            ]
        );
    }

    #[test]
    fn a_tower_row_has_a_cell_per_column() {
        let gun = id("ScrapGun", 3);
        let mut records = TowerRecords::default();
        place(&mut records, gun, 100);
        records.count_upgrade(&gun, 50);
        damage(&mut records, gun, 840.4);
        for share in [1.0, 0.26] {
            records.count_kill(&EnemyKilled {
                enemy: Entity::PLACEHOLDER,
                kind: Some("Brute"),
                killer: Some(DamageSource::Tower(gun)),
                shares: vec![(DamageSource::Tower(gun), share)],
                loot: 30,
            });
        }
        records.count_hit(&TowerDamaged {
            tower: gun,
            attacker: Entity::PLACEHOLDER,
            attacker_kind: Some("Brute"),
            raw: 60.6,
            dealt: 60.6,
            destroyed: true,
        });
        records.count_rubble(&gun, 20.0);
        records.count_repair(&gun, 30, 85.0);
        records.count_pickup(
            &ScrapCollected {
                collector: Collector::Pile,
                amount: 95,
                dropped_by: Some(DamageSource::Tower(gun)),
            },
            None,
        );

        let rows = tower_rows(&records);
        assert_eq!(
            rows,
            [[
                "ScrapGun #3 (3, 4)",
                "Active",
                "180",
                "95",
                "-85",
                "never",
                "1.3",
                "840",
                "61",
                "1 (1:05)",
                "1",
            ]]
        );
        assert_eq!(rows[0].len(), TOWER_COLUMNS.len());
    }

    #[test]
    fn net_has_a_sign_unless_it_is_zero() {
        assert_eq!(format_net(60), "+60");
        assert_eq!(format_net(-20), "-20");
        assert_eq!(format_net(0), "0");
    }

    #[test]
    fn paid_off_is_the_wave_the_run_clock_or_never() {
        assert_eq!(format_paid_off(Some(RunMoment::Wave(4))), "wave 4");
        assert_eq!(format_paid_off(Some(RunMoment::Time(65.5))), "01:05");
        assert_eq!(format_paid_off(None), "never");
    }

    #[test]
    fn rubbled_shows_the_time_as_rubble_once_there_is_some() {
        let mut tower = TowerRecord::new(id("ScrapGun", 1));
        assert_eq!(format_rubbled(&tower), "0");
        tower.rubbled = 2;
        tower.rubble_secs = 125.0;
        assert_eq!(format_rubbled(&tower), "2 (2:05)");
    }

    fn wave(number: u32) -> WaveRecord {
        WaveRecord {
            wave: number,
            duration_secs: 102.4,
            enemies: [(
                "Runner",
                EnemyCounts {
                    spawned: 14,
                    killed: 12,
                    escaped: 2,
                    ..default()
                },
            )]
            .into_iter()
            .collect(),
            scrap: ScrapFlow {
                picked_up: 410,
                spent: 350,
                refunds: 30,
                stolen: 25,
                expired: 15,
            },
            pile_start: 240,
            pile_end: 310,
            towers: TowerCounts {
                lost: 1,
                ..default()
            },
            tower_deltas: Vec::new(),
        }
    }

    #[test]
    fn a_wave_row_has_a_cell_per_column() {
        let records = WaveRecords {
            waves: vec![wave(1), wave(2)],
        };
        let rows = wave_rows(&records);
        assert_eq!(
            rows,
            [
                [
                    "1",
                    "1:42",
                    "12",
                    "2",
                    "410",
                    "350",
                    "40",
                    "240 -> 310",
                    "1"
                ],
                [
                    "2",
                    "1:42",
                    "12",
                    "2",
                    "410",
                    "350",
                    "40",
                    "240 -> 310",
                    "1"
                ],
            ]
        );
        assert_eq!(rows[0].len(), WAVE_COLUMNS.len());
    }

    #[test]
    fn table_lines_pad_each_column_to_its_widest_cell() {
        let rows = vec![
            vec!["Railgun #1".to_string(), "840".to_string()],
            vec!["Gun".to_string(), "5".to_string()],
        ];
        assert_eq!(
            table_lines(&["Tower", "Damage"], &rows),
            [
                "Tower       Damage",
                "Railgun #1     840",
                "Gun              5",
            ]
        );
    }

    #[test]
    fn the_log_text_lists_every_tower_and_in_classic_every_wave() {
        let mut towers = TowerRecords::default();
        let ids: Vec<TowerId> = (1..=15).map(|serial| id("ScrapGun", serial)).collect();
        for &tower in &ids {
            place(&mut towers, tower, 50);
        }
        towers.count_rubble(&ids[3], 1.0);
        towers.count_sale(
            &TowerSold {
                tower: ids[7],
                refund: 25,
            },
            None,
            2.0,
        );
        let waves = WaveRecords {
            waves: vec![wave(1), wave(2), wave(3)],
        };

        let lines = report_lines(GameMode::Classic, &towers, &waves);
        for tower in &ids {
            let name = tower.to_string();
            assert_eq!(
                lines.iter().filter(|line| line.starts_with(&name)).count(),
                1,
                "{name} in {lines:#?}"
            );
        }
        assert_eq!(lines[0], "Run report, towers: 15");
        assert!(lines[1].starts_with("Tower"), "{lines:#?}");
        assert_eq!(lines[17], "Run report, waves: 3");
        assert!(lines[18].starts_with("Wave"), "{lines:#?}");
        assert_eq!(lines.len(), 1 + 1 + 15 + 1 + 1 + 3);
        assert!(lines.iter().any(|line| line.contains("Rubble")));
        assert!(lines.iter().any(|line| line.contains("Sold")));

        let endless = report_lines(GameMode::Endless, &towers, &waves);
        assert_eq!(endless, lines[..17], "no waves in Endless");
    }
}

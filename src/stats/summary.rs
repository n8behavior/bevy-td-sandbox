//! The wave summary: a panel at the top left, below the HUD bar, that sums
//! up the wave just played while the Building phase after it lasts.
//!
//! ```text
//! == WAVE 7 DONE (1:42) ==
//! Kills 38   Leaked 2 (Runner 2)
//! Scrap +410 picked up   -350 spent   +30 refunds
//! Lost: 25 stolen, 15 expired
//! Pile 240 -> 310
//! Towers: +2 placed, 1 upgraded, 1 lost, 1 repaired, 0 sold
//! Top: Railgun #1 820 dmg, ScrapGun #3 400, Explosive #2 380
//! Idle: Magnet #1, TarPit #2
//! ```
//!
//! [`summary_lines`] builds the lines from a [`WaveRecord`] alone. Top and
//! Idle read its per-tower deltas, what each tower did in that round, and
//! not the run totals. A line with no tower to name is left out.
//!
//! It shows only in Classic, after a wave that the run goes on from: not
//! before wave 1, and not after the last wave or a lost one, which end the
//! run instead. It is a `HudPanel`, so Tab hides it, and it goes when the
//! next wave starts.

use bevy::prelude::*;

use crate::states::{GameMode, PlayPhase};
use crate::tower::components::TowerId;
use crate::ui::hud::{HudPanel, HudState};
use crate::ui::tower_menu::{LABEL_COLOR, PanelAnchor, STAT_COLOR, panel_node};

use super::towers::{TowerRecord, TowerStatus};
use super::waves::{WaveRecord, WaveRecords};

/// How many towers the Top line names.
pub const TOP_TOWERS: usize = 3;

/// How many towers the Idle line names before "and N more".
pub const IDLE_NAMES: usize = 3;

/// The summary panel of the wave just played.
#[derive(Component)]
pub struct WaveSummaryPanel;

/// The lines of the summary of `record`: 6, then a Top line if a tower
/// dealt damage, and an Idle line if a tower did nothing.
pub fn summary_lines(record: &WaveRecord) -> Vec<String> {
    let scrap = &record.scrap;
    let towers = &record.towers;
    let mut lines = vec![
        format!(
            "== WAVE {} DONE ({}) ==",
            record.wave,
            format_duration(record.duration_secs)
        ),
        format!("Kills {}   {}", record.kills(), leaked(record)),
        format!(
            "Scrap +{} picked up   -{} spent   +{} refunds",
            scrap.picked_up, scrap.spent, scrap.refunds
        ),
        format!("Lost: {} stolen, {} expired", scrap.stolen, scrap.expired),
        format!("Pile {} -> {}", record.pile_start, record.pile_end),
        format!(
            "Towers: +{} placed, {} upgraded, {} lost, {} repaired, {} sold",
            towers.placed, towers.upgraded, towers.lost, towers.repaired, towers.sold
        ),
    ];

    let top = top_towers(&record.tower_deltas);
    if !top.is_empty() {
        let entries: Vec<String> = top
            .iter()
            .enumerate()
            .map(|(rank, tower)| {
                let unit = if rank == 0 { " dmg" } else { "" };
                format!("{} {:.0}{unit}", tower_name(&tower.id), tower.damage_dealt)
            })
            .collect();
        lines.push(format!("Top: {}", entries.join(", ")));
    }

    let idle = idle_towers(&record.tower_deltas);
    if !idle.is_empty() {
        let names: Vec<String> = idle
            .iter()
            .take(IDLE_NAMES)
            .map(|tower| tower_name(&tower.id))
            .collect();
        let more = match idle.len().saturating_sub(IDLE_NAMES) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        lines.push(format!("Idle: {}{more}", names.join(", ")));
    }
    lines
}

/// The towers that dealt the most damage in the round, from `deltas`, the
/// most first: up to [`TOP_TOWERS`], and none that dealt no damage. A tie
/// keeps the order of `deltas`.
pub fn top_towers(deltas: &[TowerRecord]) -> Vec<&TowerRecord> {
    let mut top: Vec<&TowerRecord> = deltas
        .iter()
        .filter(|tower| tower.damage_dealt > 0.0)
        .collect();
    top.sort_by(|a, b| b.damage_dealt.total_cmp(&a.damage_dealt));
    top.truncate(TOP_TOWERS);
    top
}

/// The towers that did nothing in the round, from `deltas`: no damage
/// dealt, no scrap returned (so none picked up) and no slow time. A tower
/// sold by the end of the round is left out.
pub fn idle_towers(deltas: &[TowerRecord]) -> Vec<&TowerRecord> {
    deltas
        .iter()
        .filter(|tower| {
            tower.status != TowerStatus::Sold
                && tower.damage_dealt == 0.0
                && tower.returned == 0
                && tower.slow_secs == 0.0
        })
        .collect()
}

/// "Leaked 2 (Runner 2)", or "Leaked 0".
fn leaked(record: &WaveRecord) -> String {
    let leaks = record.leaks_by_kind();
    if leaks.is_empty() {
        return "Leaked 0".to_string();
    }
    let kinds: Vec<String> = leaks
        .iter()
        .map(|(kind, count)| format!("{kind} {count}"))
        .collect();
    format!("Leaked {} ({})", record.leaks(), kinds.join(", "))
}

/// A tower's kind and serial, e.g. "Railgun #1".
fn tower_name(id: &TowerId) -> String {
    format!("{} #{}", id.kind, id.serial)
}

/// Minutes and seconds, e.g. "1:42".
pub(crate) fn format_duration(secs: f32) -> String {
    let secs = secs.max(0.0) as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Spawns the summary panel of `record`: hidden if the HUD is, and gone
/// when Building ends.
pub fn spawn_wave_summary(commands: &mut Commands, record: &WaveRecord, hud: HudState) -> Entity {
    let visibility = if hud.is_visible() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    commands
        .spawn((
            panel_node(PanelAnchor::TopLeft),
            visibility,
            HudPanel,
            WaveSummaryPanel,
            DespawnOnExit(PlayPhase::Building),
        ))
        .with_children(|panel| {
            for (index, line) in summary_lines(record).into_iter().enumerate() {
                let (color, size) = if index == 0 {
                    (LABEL_COLOR, 15.0)
                } else {
                    (STAT_COLOR, 13.0)
                };
                panel.spawn((
                    Text::new(line),
                    TextColor(color),
                    TextFont {
                        font_size: FontSize::Px(size),
                        ..default()
                    },
                ));
            }
        })
        .id()
}

/// On entering Building in Classic, shows the summary of the wave just
/// played. The records are reset when a run starts, so the Building phase
/// before wave 1 has none to show. A load restores them, so its first
/// Building phase shows the summary that the saved one showed.
pub fn show_wave_summary(
    mut commands: Commands,
    mode: Res<GameMode>,
    records: Res<WaveRecords>,
    hud: Option<Res<HudState>>,
) {
    if *mode != GameMode::Classic {
        return;
    }
    let Some(record) = records.waves.last() else {
        return;
    };
    let hud = hud.map_or(HudState::Visible, |hud| *hud);
    spawn_wave_summary(&mut commands, record, hud);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::EnemyCounts;
    use crate::records::{DamageDealt, DamageSource, TowerPlaced, TowerSold};
    use crate::states::GameState;
    use crate::stats::towers::TowerRecords;
    use crate::stats::waves::{ScrapFlow, TowerCounts};
    use crate::test_helpers::{complete_wave, start_wave, wave_records, wave_run_app};
    use crate::ui::hud::{handle_hud_toggle_input, on_toggle_hud};
    use crate::wave::resources::WaveManager;

    fn id(kind: &'static str, serial: u32) -> TowerId {
        TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 5),
        }
    }

    /// A tower's delta for a round: `damage` dealt, `returned` scrap and
    /// `slow` time.
    fn delta(id: TowerId, damage: f32, returned: u32, slow: f32) -> TowerRecord {
        TowerRecord {
            damage_dealt: damage,
            returned,
            slow_secs: slow,
            ..TowerRecord::new(id)
        }
    }

    fn counts(spawned: u32, killed: u32, escaped: u32) -> EnemyCounts {
        EnemyCounts {
            spawned,
            killed,
            escaped,
            ..default()
        }
    }

    /// The example of #94: wave 7.
    fn wave_7() -> WaveRecord {
        WaveRecord {
            wave: 7,
            duration_secs: 102.4,
            enemies: [
                ("Shambler", counts(24, 24, 0)),
                ("Runner", counts(14, 12, 2)),
                ("Brute", counts(2, 2, 0)),
            ]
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
                placed: 2,
                upgraded: 1,
                lost: 1,
                repaired: 1,
                sold: 0,
            },
            tower_deltas: vec![
                delta(id("Explosive", 2), 380.0, 40, 0.0),
                delta(id("Magnet", 1), 0.0, 0, 0.0),
                delta(id("Railgun", 1), 820.4, 60, 0.0),
                delta(id("ScrapGun", 3), 400.0, 30, 0.0),
                delta(id("ScrapGun", 4), 10.0, 0, 0.0),
                delta(id("TarPit", 2), 0.0, 0, 0.0),
            ],
        }
    }

    #[test]
    fn summary_lines_match_the_example() {
        assert_eq!(
            summary_lines(&wave_7()),
            [
                "== WAVE 7 DONE (1:42) ==",
                "Kills 38   Leaked 2 (Runner 2)",
                "Scrap +410 picked up   -350 spent   +30 refunds",
                "Lost: 25 stolen, 15 expired",
                "Pile 240 -> 310",
                "Towers: +2 placed, 1 upgraded, 1 lost, 1 repaired, 0 sold",
                "Top: Railgun #1 820 dmg, ScrapGun #3 400, Explosive #2 380",
                "Idle: Magnet #1, TarPit #2",
            ]
        );
    }

    #[test]
    fn a_quiet_wave_has_no_top_line_and_no_leaks_to_list() {
        let record = WaveRecord {
            wave: 1,
            duration_secs: 9.9,
            enemies: [("Shambler", counts(5, 5, 0))].into_iter().collect(),
            ..default()
        };
        assert_eq!(
            summary_lines(&record),
            [
                "== WAVE 1 DONE (0:09) ==",
                "Kills 5   Leaked 0",
                "Scrap +0 picked up   -0 spent   +0 refunds",
                "Lost: 0 stolen, 0 expired",
                "Pile 0 -> 0",
                "Towers: +0 placed, 0 upgraded, 0 lost, 0 repaired, 0 sold",
            ]
        );
    }

    #[test]
    fn leaked_lists_each_kind_the_most_first() {
        let record = WaveRecord {
            enemies: [
                ("Shambler", counts(9, 8, 1)),
                ("Runner", counts(6, 3, 3)),
                ("Brute", counts(1, 0, 1)),
            ]
            .into_iter()
            .collect(),
            ..default()
        };
        assert_eq!(
            summary_lines(&record)[1],
            "Kills 11   Leaked 5 (Runner 3, Brute 1, Shambler 1)"
        );
    }

    #[test]
    fn top_and_idle_come_from_the_rounds_deltas_not_the_run_totals() {
        let veteran = id("Railgun", 1);
        let rookie = id("ScrapGun", 1);
        let mut start = TowerRecords::default();
        start.count_placed(&TowerPlaced {
            tower: veteran,
            cost: 150,
        });
        let hit = |tower, dealt| DamageDealt {
            source: DamageSource::Tower(tower),
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: dealt,
            dealt,
            overkill: 0.0,
        };
        // Earlier waves: the Railgun dealt a lot.
        start.count_damage(&hit(veteran, 5_000.0));
        let mut end = start.clone();
        // This round: only the new Scrap Gun did anything.
        end.count_placed(&TowerPlaced {
            tower: rookie,
            cost: 50,
        });
        end.count_damage(&hit(rookie, 40.0));

        let record = WaveRecord {
            tower_deltas: end.since(&start),
            ..default()
        };
        let lines = summary_lines(&record);
        assert_eq!(lines[6], "Top: ScrapGun #1 40 dmg");
        assert_eq!(lines[7], "Idle: Railgun #1");
    }

    #[test]
    fn top_names_the_three_that_dealt_the_most() {
        let deltas = [
            delta(id("ScrapGun", 1), 50.0, 0, 0.0),
            delta(id("ScrapGun", 2), 300.0, 0, 0.0),
            delta(id("ScrapGun", 3), 120.0, 0, 0.0),
            delta(id("ScrapGun", 4), 0.0, 0, 0.0),
            delta(id("ScrapGun", 5), 120.0, 0, 0.0),
        ];
        let top: Vec<u32> = top_towers(&deltas).iter().map(|t| t.id.serial).collect();
        assert_eq!(top, [2, 3, 5], "a tie keeps the id order");
    }

    #[test]
    fn idle_leaves_out_towers_that_picked_up_slowed_or_were_sold() {
        let mut sold = delta(id("ScrapGun", 3), 0.0, 0, 0.0);
        sold.status = TowerStatus::Sold;
        let mut rubble = delta(id("ScrapGun", 4), 0.0, 0, 0.0);
        rubble.status = TowerStatus::Rubble;
        let deltas = [
            delta(id("Magnet", 1), 0.0, 25, 0.0),
            delta(id("TarPit", 1), 0.0, 0, 3.5),
            delta(id("ScrapGun", 1), 5.0, 0, 0.0),
            delta(id("ScrapGun", 2), 0.0, 0, 0.0),
            sold,
            rubble,
        ];
        let idle: Vec<TowerId> = idle_towers(&deltas).iter().map(|t| t.id).collect();
        assert_eq!(idle, [id("ScrapGun", 2), id("ScrapGun", 4)]);
    }

    #[test]
    fn idle_names_three_then_how_many_more() {
        let deltas: Vec<TowerRecord> = (1..=5)
            .map(|serial| delta(id("ScrapGun", serial), 0.0, 0, 0.0))
            .collect();
        let record = WaveRecord {
            tower_deltas: deltas,
            ..default()
        };
        assert_eq!(
            summary_lines(&record).last().unwrap(),
            "Idle: ScrapGun #1, ScrapGun #2, ScrapGun #3 and 2 more"
        );
    }

    // -----------------------------------------------------------------------
    // The panel
    // -----------------------------------------------------------------------

    /// A [`wave_run_app`] in `mode` whose Tab key toggles the HUD.
    fn panel_app(mode: GameMode) -> App {
        let mut app = wave_run_app(mode, 250);
        app.init_resource::<HudState>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_observer(on_toggle_hud)
            .add_systems(Update, handle_hud_toggle_input);
        app
    }

    /// The summary panel, if one is showing, and its lines.
    fn panel(app: &mut App) -> Option<(Entity, Vec<String>)> {
        let world = app.world_mut();
        let panel = world
            .query_filtered::<Entity, With<WaveSummaryPanel>>()
            .iter(world)
            .collect::<Vec<_>>();
        assert!(panel.len() <= 1, "one panel at most: {panel:?}");
        let panel = *panel.first()?;
        let lines = world
            .get::<Children>(panel)
            .unwrap()
            .iter()
            .filter_map(|line| world.get::<Text>(line).map(|text| text.0.clone()))
            .collect();
        Some((panel, lines))
    }

    fn play_wave(app: &mut App) {
        start_wave(app);
        app.update();
        complete_wave(app);
    }

    fn press_tab(app: &mut App) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Tab);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Tab);
        keys.clear();
    }

    fn visibility(app: &App, entity: Entity) -> Visibility {
        *app.world().get::<Visibility>(entity).unwrap()
    }

    #[test]
    fn no_summary_before_wave_1() {
        let mut app = panel_app(GameMode::Classic);
        assert_eq!(
            app.world().resource::<State<PlayPhase>>().get(),
            &PlayPhase::Building
        );
        assert!(panel(&mut app).is_none());
    }

    #[test]
    fn the_summary_of_a_wave_shows_until_the_next_wave_starts() {
        let mut app = panel_app(GameMode::Classic);
        play_wave(&mut app);

        let (_, lines) = panel(&mut app).expect("the summary of wave 1");
        assert_eq!(lines, summary_lines(&wave_records(&app)[0]));
        assert!(lines[0].starts_with("== WAVE 1 DONE"), "{lines:?}");

        start_wave(&mut app);
        assert!(panel(&mut app).is_none(), "gone once wave 2 starts");

        complete_wave(&mut app);
        let (_, lines) = panel(&mut app).expect("the summary of wave 2");
        assert!(lines[0].starts_with("== WAVE 2 DONE"), "{lines:?}");
    }

    #[test]
    fn tab_hides_the_summary() {
        let mut app = panel_app(GameMode::Classic);
        play_wave(&mut app);
        let (summary, _) = panel(&mut app).unwrap();
        assert_eq!(visibility(&app, summary), Visibility::Inherited);

        press_tab(&mut app);
        assert_eq!(visibility(&app, summary), Visibility::Hidden);

        // A summary that shows while the HUD is hidden starts hidden.
        play_wave(&mut app);
        let (summary, lines) = panel(&mut app).unwrap();
        assert!(lines[0].starts_with("== WAVE 2 DONE"), "{lines:?}");
        assert_eq!(visibility(&app, summary), Visibility::Hidden);

        press_tab(&mut app);
        assert_eq!(visibility(&app, summary), Visibility::Inherited);
    }

    #[test]
    fn no_summary_once_the_run_ends() {
        let mut app = panel_app(GameMode::Classic);
        {
            let mut waves = app.world_mut().resource_mut::<WaveManager>();
            waves.current_wave = waves.waves.len() as u32 - 1;
        }
        play_wave(&mut app);
        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::GameOver
        );
        assert_eq!(wave_records(&app).len(), 1);
        assert!(panel(&mut app).is_none(), "the end-of-run screen covers it");
    }

    #[test]
    fn no_summary_in_endless() {
        let mut app = panel_app(GameMode::Endless);
        assert!(panel(&mut app).is_none());

        // Even with a record, as a Classic run would have.
        app.world_mut()
            .resource_mut::<WaveRecords>()
            .waves
            .push(wave_7());
        start_wave(&mut app);
        app.world_mut()
            .resource_mut::<NextState<PlayPhase>>()
            .set(PlayPhase::Building);
        app.update();
        assert!(panel(&mut app).is_none());
    }

    #[test]
    fn the_summary_counts_a_sale_in_building_in_the_next_wave() {
        let mut app = panel_app(GameMode::Classic);
        let gun = id("ScrapGun", 1);
        app.world_mut().write_message(TowerPlaced {
            tower: gun,
            cost: 50,
        });
        app.update();
        play_wave(&mut app);
        let (_, lines) = panel(&mut app).unwrap();
        assert_eq!(
            lines[5],
            "Towers: +1 placed, 0 upgraded, 0 lost, 0 repaired, 0 sold"
        );

        app.world_mut().write_message(TowerSold {
            tower: gun,
            refund: 30,
        });
        app.update();
        play_wave(&mut app);
        let (_, lines) = panel(&mut app).unwrap();
        assert_eq!(
            lines[5],
            "Towers: +0 placed, 0 upgraded, 0 lost, 0 repaired, 1 sold"
        );
    }
}

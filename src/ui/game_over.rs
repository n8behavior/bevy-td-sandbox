//! The main menu, and the end-of-run screen: the run's summary and the
//! tables of its report, one view at a time. Tab cycles the views
//! ([`ReportView::cycle`]), and ←/→ turn the pages of the Towers view.
//!
//! The main menu starts Classic (Space) or Endless (E), and with an
//! autosave, it shows a Load line ([`LoadOption`]): L loads the saved
//! Classic run (`crate::save`).

use crate::save::run::SaveNames;
use crate::save::{Autosave, begin_load};
use crate::states::{GameMode, GameState};
use crate::stats::enemies::EnemyTypeRecords;
use crate::stats::report::{
    ENEMY_COLUMNS, TOWER_COLUMNS, WAVE_COLUMNS, enemy_rows, tower_rows, wave_rows,
};
use crate::stats::resources::RunStats;
use crate::stats::towers::TowerRecords;
use crate::stats::waves::WaveRecords;
use crate::ui::CAN_QUIT;
use crate::wave::resources::WaveManager;
use bevy::prelude::*;

/// The main menu's Load line, `[L] Load: Wave 5, 340 scrap, 12 towers`,
/// shown while the autosave holds a run ([`show_load_option`]).
#[derive(Component)]
pub struct LoadOption;

pub fn setup_main_menu(mut commands: Commands) {
    commands.spawn((Camera2d, DespawnOnExit(GameState::MainMenu)));

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.08, 0.08, 0.06)),
            DespawnOnExit(GameState::MainMenu),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new("SCRAP DEFENCE"),
                TextColor(Color::srgb(0.9, 0.7, 0.2)),
                TextFont {
                    font_size: FontSize::Px(64.0),
                    ..default()
                },
            ));

            parent.spawn((
                Text::new("[SPACE] Classic Mode  |  [E] Endless Mode"),
                TextColor(Color::srgb(0.6, 0.6, 0.5)),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
            ));

            parent.spawn((
                LoadOption,
                Text::default(),
                TextColor(Color::srgb(0.85, 0.75, 0.45)),
                TextFont {
                    font_size: FontSize::Px(22.0),
                    ..default()
                },
                Node {
                    display: Display::None,
                    ..default()
                },
            ));

            if let Some(quit_hint) = main_menu_quit_hint(CAN_QUIT) {
                parent.spawn((
                    Text::new(quit_hint),
                    TextColor(Color::srgb(0.4, 0.4, 0.35)),
                    TextFont {
                        font_size: FontSize::Px(16.0),
                        ..default()
                    },
                ));
            }
        });
}

/// The main menu's quit hint, or `None` when quitting doesn't exist.
pub(crate) fn main_menu_quit_hint(can_quit: bool) -> Option<&'static str> {
    can_quit.then_some("ESC ESC: Quit")
}

/// Shared main-menu key handling: Space → Classic, E → Endless.
fn apply_main_menu_keys(
    keyboard: &ButtonInput<KeyCode>,
    next_state: &mut NextState<GameState>,
    game_mode: &mut GameMode,
) {
    if keyboard.just_pressed(KeyCode::Space) {
        *game_mode = GameMode::Classic;
        next_state.set(GameState::Playing);
    }
    if keyboard.just_pressed(KeyCode::KeyE) {
        *game_mode = GameMode::Endless;
        next_state.set(GameState::Playing);
    }
}

pub fn handle_main_menu_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut game_mode: ResMut<GameMode>,
) {
    apply_main_menu_keys(&keyboard, &mut next_state, &mut game_mode);
}

/// L in the main menu loads the autosave's run, in Classic. An autosave
/// that can't load is cleared, and nothing starts.
pub fn handle_load_input(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut autosave: ResMut<Autosave>,
    names: SaveNames,
    mut next_state: ResMut<NextState<GameState>>,
    mut game_mode: ResMut<GameMode>,
) {
    if keyboard.just_pressed(KeyCode::KeyL) && begin_load(&mut commands, &mut autosave, &names) {
        *game_mode = GameMode::Classic;
        next_state.set(GameState::Playing);
    }
}

/// Shows the Load line while the autosave holds a run, with its label
/// ([`Autosave::label`]), and hides it otherwise. It follows the autosave:
/// the menu first appears before `PostStartup` checks it.
pub fn show_load_option(
    autosave: Res<Autosave>,
    mut lines: Query<(&mut Text, &mut Node), With<LoadOption>>,
) {
    let label = autosave.label();
    let display = if label.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    let label = label.unwrap_or_default();
    for (mut text, mut node) in &mut lines {
        if node.display != display {
            node.display = display;
        }
        if text.0 != label {
            text.0.clone_from(&label);
        }
    }
}

/// Whether the run that just ended was won: only a Classic run can be,
/// by beating its last wave. Endless runs always end in a loss.
pub(crate) fn run_won(game_mode: GameMode, wave_mgr: Option<&WaveManager>) -> bool {
    game_mode == GameMode::Classic && wave_mgr.is_some_and(WaveManager::all_waves_cleared)
}

/// The end-of-run screen: the summary of the run, and the tables of its
/// report (`crate::stats::report`), one view at a time.
pub struct GameOverPlugin;

impl Plugin for GameOverPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ReportScreen>()
            .add_systems(OnEnter(GameState::GameOver), setup_game_over)
            .add_systems(
                Update,
                (
                    handle_game_over_input,
                    show_report_view.run_if(resource_changed::<ReportScreen>),
                )
                    .chain()
                    .run_if(in_state(GameState::GameOver)),
            );
    }
}

/// The views of the end-of-run screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportView {
    /// The run's totals.
    #[default]
    Summary,
    /// Every tower of the run, [`TOWER_ROWS_PER_PAGE`] a page.
    Towers,
    /// Each enemy type of the run.
    Enemies,
    /// Each wave of a Classic run.
    Waves,
}

impl ReportView {
    /// The views of a run in `mode`, in the order Tab shows them. Endless
    /// has no waves.
    pub fn cycle(mode: GameMode) -> &'static [ReportView] {
        match mode {
            GameMode::Classic => &[Self::Summary, Self::Towers, Self::Enemies, Self::Waves],
            GameMode::Endless => &[Self::Summary, Self::Towers, Self::Enemies],
        }
    }

    /// The view that Tab shows after this one in `mode`: the next, or the
    /// first after the last.
    pub fn next(self, mode: GameMode) -> Self {
        let views = Self::cycle(mode);
        let index = views.iter().position(|view| *view == self).unwrap_or(0);
        views[(index + 1) % views.len()]
    }
}

/// What the end-of-run screen shows: a view, and the page of the Towers
/// view, from 0. Reset on entering GameOver.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReportScreen {
    pub view: ReportView,
    pub page: usize,
}

/// The rows on a page of the Towers view.
pub const TOWER_ROWS_PER_PAGE: usize = 12;

/// The pages of a Towers view of `rows` rows: 1 when there are none.
pub fn tower_pages(rows: usize) -> usize {
    rows.div_ceil(TOWER_ROWS_PER_PAGE).max(1)
}

/// The node below the title that holds the current view.
#[derive(Component)]
pub struct ReportBody;

/// The key hint at the bottom of the end-of-run screen.
#[derive(Component)]
pub struct ReportHint;

/// The grid of a table view: a child per cell, the header first, then
/// each row.
#[derive(Component)]
pub struct ReportTable;

const HEADLINE_COLOR: Color = Color::srgb(0.9, 0.6, 0.2);
const STAT_COLOR: Color = Color::srgb(0.75, 0.7, 0.55);
const HINT_COLOR: Color = Color::srgb(0.6, 0.6, 0.5);

/// The size of the text of a table, its header included.
const TABLE_FONT_PX: f32 = 13.0;

/// End-of-run screen, for both outcomes. A win and a loss share the layout
/// and the stats; only the title and colors differ. The title stays, and
/// [`show_report_view`] fills the body below it with the current view.
pub fn setup_game_over(
    mut commands: Commands,
    game_mode: Res<GameMode>,
    wave_mgr: Option<Res<WaveManager>>,
    mut screen: ResMut<ReportScreen>,
) {
    *screen = ReportScreen::default();
    commands.spawn((Camera2d, DespawnOnExit(GameState::GameOver)));

    let (title, title_color, background) = if run_won(*game_mode, wave_mgr.as_deref()) {
        (
            "YOU SURVIVED",
            Color::srgb(0.45, 0.9, 0.35),
            Color::srgb(0.02, 0.08, 0.03),
        )
    } else {
        (
            "GAME OVER",
            Color::srgb(0.9, 0.2, 0.2),
            Color::srgb(0.1, 0.02, 0.02),
        )
    };

    commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(background),
            DespawnOnExit(GameState::GameOver),
        ))
        .with_children(|parent| {
            parent.spawn((
                Text::new(title),
                TextColor(title_color),
                TextFont {
                    font_size: FontSize::Px(64.0),
                    ..default()
                },
            ));

            parent.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(12.0),
                    ..default()
                },
                ReportBody,
            ));

            parent.spawn((
                Text::default(),
                TextColor(HINT_COLOR),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                ReportHint,
            ));
        });
}

/// Fills the report body with the view of [`ReportScreen`], and writes the
/// key hint for it. Runs when the screen changes: on entering GameOver, and
/// on each key that changes the view or the page.
pub fn show_report_view(
    mut commands: Commands,
    screen: Res<ReportScreen>,
    bodies: Query<Entity, With<ReportBody>>,
    mut hints: Query<&mut Text, With<ReportHint>>,
    game_mode: Res<GameMode>,
    stats: Option<Res<RunStats>>,
    wave_mgr: Option<Res<WaveManager>>,
    towers: Option<Res<TowerRecords>>,
    enemies: Option<Res<EnemyTypeRecords>>,
    waves: Option<Res<WaveRecords>>,
) {
    let Ok(body) = bodies.single() else {
        return;
    };
    let towers = towers.as_deref().map(tower_rows).unwrap_or_default();
    let pages = tower_pages(towers.len());

    let mut body = commands.entity(body);
    body.despawn_children();
    body.with_children(|view| match screen.view {
        ReportView::Summary => {
            if let Some(stats) = &stats {
                spawn_summary(view, stats, *game_mode, wave_mgr.as_deref());
            }
        }
        ReportView::Towers => {
            spawn_heading(view, "TOWERS");
            if towers.is_empty() {
                spawn_note(view, "No tower was placed.".to_string());
            } else {
                let start = (screen.page * TOWER_ROWS_PER_PAGE).min(towers.len());
                let end = (start + TOWER_ROWS_PER_PAGE).min(towers.len());
                spawn_table(view, &TOWER_COLUMNS, &towers[start..end]);
            }
            spawn_note(view, format!("page {}/{pages}", screen.page + 1));
        }
        ReportView::Enemies => {
            spawn_heading(view, "ENEMIES");
            let rows = match (enemies.as_deref(), stats.as_deref()) {
                (Some(enemies), Some(stats)) => enemy_rows(enemies, stats),
                _ => Vec::new(),
            };
            if rows.is_empty() {
                spawn_note(view, "No enemy was spawned.".to_string());
            } else {
                spawn_table(view, &ENEMY_COLUMNS, &rows);
            }
        }
        ReportView::Waves => {
            spawn_heading(view, "WAVES");
            let rows = waves.as_deref().map(wave_rows).unwrap_or_default();
            if rows.is_empty() {
                spawn_note(view, "No wave was played.".to_string());
            } else {
                spawn_table(view, &WAVE_COLUMNS, &rows);
            }
        }
    });

    if let Ok(mut hint) = hints.single_mut() {
        let paged = screen.view == ReportView::Towers && pages > 1;
        hint.0 = game_over_hint(CAN_QUIT, paged);
    }
}

/// The Summary view: the headline of the mode, the kills per type, and the
/// run's scrap and towers.
fn spawn_summary(
    view: &mut ChildSpawnerCommands,
    stats: &RunStats,
    game_mode: GameMode,
    wave_mgr: Option<&WaveManager>,
) {
    let stat_font = TextFont {
        font_size: FontSize::Px(18.0),
        ..default()
    };

    // Mode-specific headline.
    let headline = match game_mode {
        GameMode::Endless => {
            let mins = (stats.survival_time_secs / 60.0) as u32;
            let secs = (stats.survival_time_secs % 60.0) as u32;
            format!("Survival Time: {:02}:{:02}", mins, secs)
        }
        GameMode::Classic => {
            let (survived, total) = wave_mgr.map_or((0, 0), |w| (w.current_wave, w.waves.len()));
            format!("Waves Survived: {survived} / {total}")
        }
    };
    view.spawn((
        Text::new(headline),
        TextColor(HEADLINE_COLOR),
        TextFont {
            font_size: FontSize::Px(28.0),
            ..default()
        },
    ));

    // Kill breakdown — iterate the per-blueprint counter so adding a new
    // enemy type adds a row automatically.
    let mut entries: Vec<(&&'static str, &u32)> = stats.kills.iter().collect();
    entries.sort_by_key(|(name, _)| *name);
    let breakdown = entries
        .iter()
        .map(|(name, count)| format!("{name}: {count}"))
        .collect::<Vec<_>>()
        .join("  ");
    let total_line = if breakdown.is_empty() {
        format!("Kills: {}", stats.total_kills())
    } else {
        format!("Kills: {}  ({breakdown})", stats.total_kills())
    };
    view.spawn((
        Text::new(total_line),
        TextColor(STAT_COLOR),
        stat_font.clone(),
    ));

    // Economy.
    view.spawn((
        Text::new(format!(
            "Scrap Collected: {}  |  Scrap Spent: {}",
            stats.scrap_collected, stats.scrap_spent,
        )),
        TextColor(STAT_COLOR),
        stat_font.clone(),
    ));

    // Towers.
    view.spawn((
        Text::new(format!(
            "Towers Placed: {}  |  Towers Sold: {}",
            stats.towers_placed, stats.towers_sold,
        )),
        TextColor(STAT_COLOR),
        stat_font,
    ));
}

/// The name of a table view, above its table.
fn spawn_heading(view: &mut ChildSpawnerCommands, heading: &str) {
    view.spawn((
        Text::new(heading),
        TextColor(HEADLINE_COLOR),
        TextFont {
            font_size: FontSize::Px(20.0),
            ..default()
        },
    ));
}

/// A line of text below or in place of a table.
fn spawn_note(view: &mut ChildSpawnerCommands, note: String) {
    view.spawn((
        Text::new(note),
        TextColor(HINT_COLOR),
        TextFont {
            font_size: FontSize::Px(TABLE_FONT_PX),
            ..default()
        },
    ));
}

/// `rows` under the header `columns`, as a grid with a node per cell, so
/// the columns line up whatever the font. The first column is aligned
/// left, the others right.
fn spawn_table(view: &mut ChildSpawnerCommands, columns: &[&str], rows: &[Vec<String>]) {
    let cell = |grid: &mut ChildSpawnerCommands, column: usize, text: &str, color: Color| {
        let justify_self = if column == 0 {
            JustifySelf::Start
        } else {
            JustifySelf::End
        };
        grid.spawn((
            Text::new(text),
            TextColor(color),
            TextFont {
                font_size: FontSize::Px(TABLE_FONT_PX),
                ..default()
            },
            Node {
                justify_self,
                ..default()
            },
        ));
    };
    view.spawn((
        Node {
            display: Display::Grid,
            grid_template_columns: RepeatedGridTrack::auto(columns.len() as u16),
            column_gap: Val::Px(18.0),
            row_gap: Val::Px(3.0),
            ..default()
        },
        ReportTable,
    ))
    .with_children(|grid| {
        for (column, header) in columns.iter().enumerate() {
            cell(grid, column, header, HEADLINE_COLOR);
        }
        for row in rows {
            for (column, text) in row.iter().enumerate() {
                cell(grid, column, text, STAT_COLOR);
            }
        }
    });
}

/// The game-over screen's key hint. It names the page keys only when the
/// view has pages to turn, and the quit key only when quitting exists.
pub(crate) fn game_over_hint(can_quit: bool, paged: bool) -> String {
    let mut keys = vec!["TAB: next view"];
    if paged {
        keys.push("LEFT/RIGHT: page");
    }
    keys.push("SPACE: restart");
    if can_quit {
        keys.push("ESC ESC: Quit");
    }
    keys.join("  |  ")
}

/// Shared game-over key handling: Space → MainMenu.
fn apply_game_over_keys(keyboard: &ButtonInput<KeyCode>, next_state: &mut NextState<GameState>) {
    if keyboard.just_pressed(KeyCode::Space) {
        next_state.set(GameState::MainMenu);
    }
}

/// The report's keys: Tab shows the next view, at its first page, and
/// ←/→ turn the page of the Towers view, of `tower_pages` pages. A page
/// key at the first or the last page does nothing.
fn apply_report_keys(
    keyboard: &ButtonInput<KeyCode>,
    screen: &mut ReportScreen,
    game_mode: GameMode,
    tower_pages: usize,
) {
    if keyboard.just_pressed(KeyCode::Tab) {
        *screen = ReportScreen {
            view: screen.view.next(game_mode),
            page: 0,
        };
        return;
    }
    if screen.view != ReportView::Towers {
        return;
    }
    if keyboard.just_pressed(KeyCode::ArrowRight) {
        screen.page = (screen.page + 1).min(tower_pages.saturating_sub(1));
    }
    if keyboard.just_pressed(KeyCode::ArrowLeft) {
        screen.page = screen.page.saturating_sub(1);
    }
}

pub fn handle_game_over_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut screen: ResMut<ReportScreen>,
    game_mode: Res<GameMode>,
    towers: Option<Res<TowerRecords>>,
) {
    apply_game_over_keys(&keyboard, &mut next_state);
    let mut next = *screen;
    let pages = tower_pages(towers.map_or(0, |towers| towers.len()));
    apply_report_keys(&keyboard, &mut next, *game_mode, pages);
    screen.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_menu_space_selects_classic() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Space);
        let mut next_state = NextState::<GameState>::default();
        let mut game_mode = GameMode::default();

        apply_main_menu_keys(&keys, &mut next_state, &mut game_mode);

        assert_eq!(game_mode, GameMode::Classic);
        assert!(matches!(next_state, NextState::Pending(GameState::Playing)));
    }

    #[test]
    fn main_menu_e_selects_endless() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyE);
        let mut next_state = NextState::<GameState>::default();
        let mut game_mode = GameMode::default();

        apply_main_menu_keys(&keys, &mut next_state, &mut game_mode);

        assert_eq!(game_mode, GameMode::Endless);
        assert!(matches!(next_state, NextState::Pending(GameState::Playing)));
    }

    #[test]
    fn main_menu_no_key_is_noop() {
        let keys = ButtonInput::<KeyCode>::default();
        let mut next_state = NextState::<GameState>::default();
        let mut game_mode = GameMode::default();

        apply_main_menu_keys(&keys, &mut next_state, &mut game_mode);

        assert_eq!(game_mode, GameMode::Classic); // unchanged default
        assert!(matches!(next_state, NextState::Unchanged));
    }

    #[test]
    fn game_over_space_returns_to_menu() {
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Space);
        let mut next_state = NextState::<GameState>::default();

        apply_game_over_keys(&keys, &mut next_state);

        assert!(matches!(
            next_state,
            NextState::Pending(GameState::MainMenu)
        ));
    }

    fn wave_manager_at(current_wave: u32) -> WaveManager {
        WaveManager {
            current_wave,
            waves: crate::wave::systems::generate_waves(),
            ..crate::test_helpers::test_wave_manager()
        }
    }

    #[test]
    fn run_won_when_classic_clears_every_wave() {
        let total = wave_manager_at(0).waves.len() as u32;
        assert!(run_won(GameMode::Classic, Some(&wave_manager_at(total))));
    }

    #[test]
    fn run_lost_when_classic_ends_before_the_last_wave() {
        let total = wave_manager_at(0).waves.len() as u32;
        assert!(!run_won(
            GameMode::Classic,
            Some(&wave_manager_at(total - 1))
        ));
    }

    #[test]
    fn endless_run_is_never_won() {
        // A finished Classic run leaves its WaveManager behind; a later
        // Endless run must not read it as a win.
        let total = wave_manager_at(0).waves.len() as u32;
        assert!(!run_won(GameMode::Endless, Some(&wave_manager_at(total))));
    }

    #[test]
    fn run_lost_without_wave_manager() {
        assert!(!run_won(GameMode::Classic, None));
    }

    #[test]
    fn main_menu_names_quit_only_when_quitting_exists() {
        assert!(main_menu_quit_hint(true).is_some_and(|hint| hint.contains("Quit")));
        assert_eq!(main_menu_quit_hint(false), None);
    }

    #[test]
    fn game_over_hint_names_quit_only_when_quitting_exists() {
        assert_eq!(
            game_over_hint(true, false),
            "TAB: next view  |  SPACE: restart  |  ESC ESC: Quit"
        );
        assert_eq!(
            game_over_hint(false, false),
            "TAB: next view  |  SPACE: restart"
        );
    }

    #[test]
    fn game_over_hint_names_the_page_keys_only_when_there_are_pages() {
        assert_eq!(
            game_over_hint(false, true),
            "TAB: next view  |  LEFT/RIGHT: page  |  SPACE: restart"
        );
    }

    #[test]
    fn game_over_no_key_is_noop() {
        let keys = ButtonInput::<KeyCode>::default();
        let mut next_state = NextState::<GameState>::default();

        apply_game_over_keys(&keys, &mut next_state);

        assert!(matches!(next_state, NextState::Unchanged));
    }

    // -----------------------------------------------------------------------
    // The end-of-run screen and its views
    // -----------------------------------------------------------------------

    use crate::records::{DamageDealt, DamageSource, TowerPlaced, TowerSold};
    use crate::stats::waves::WaveRecord;
    use crate::test_helpers::{make_test_stats, test_app};
    use crate::tower::components::TowerId;

    fn tower(kind: &'static str, serial: u32) -> TowerId {
        TowerId {
            kind,
            serial,
            cell: IVec2::new(serial as i32, 2),
        }
    }

    /// The records of `towers`, placed in this order, each with the damage
    /// it dealt.
    fn tower_records(towers: &[(TowerId, f32)]) -> TowerRecords {
        let mut records = TowerRecords::default();
        for &(tower, dealt) in towers {
            records.count_placed(&TowerPlaced { tower, cost: 50 });
            records.count_damage(&DamageDealt {
                source: DamageSource::Tower(tower),
                target: Entity::PLACEHOLDER,
                target_kind: Some("Shambler"),
                raw: dealt,
                dealt,
                overkill: 0.0,
            });
        }
        records
    }

    fn wave_records(waves: u32) -> WaveRecords {
        WaveRecords {
            waves: (1..=waves)
                .map(|wave| WaveRecord { wave, ..default() })
                .collect(),
        }
    }

    /// The totals of a Classic run that survived 3 waves.
    fn run_stats() -> RunStats {
        let mut stats = make_test_stats();
        stats.survival_time_secs = 125.0;
        for kind in ["Shambler", "Runner", "Shambler", "Runner", "Shambler"] {
            stats.record_kill(kind);
        }
        stats.scrap_collected = 410;
        stats.scrap_spent = 350;
        stats.towers_placed = 4;
        stats.towers_sold = 1;
        stats
    }

    /// A run in `mode` that ends with `towers` and `waves`, at the
    /// end-of-run screen, after 3 waves of Classic.
    fn report_app(mode: GameMode, towers: TowerRecords, waves: WaveRecords) -> App {
        let mut app = test_app();
        app.init_state::<GameState>()
            .insert_resource(mode)
            .init_resource::<ButtonInput<KeyCode>>()
            .insert_resource(run_stats())
            .insert_resource(wave_manager_at(3))
            .insert_resource(towers)
            .init_resource::<EnemyTypeRecords>()
            .insert_resource(waves)
            .add_plugins(GameOverPlugin);
        app.update();
        set_game_state(&mut app, GameState::GameOver);
        app
    }

    fn set_game_state(app: &mut App, state: GameState) {
        app.world_mut()
            .resource_mut::<NextState<GameState>>()
            .set(state);
        app.update();
    }

    fn press(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }

    fn screen(app: &App) -> ReportScreen {
        *app.world().resource::<ReportScreen>()
    }

    /// The texts under `entity`, depth first.
    fn texts_under(world: &World, entity: Entity, texts: &mut Vec<String>) {
        if let Some(text) = world.get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        for &child in world.get::<Children>(entity).into_iter().flatten() {
            texts_under(world, child, texts);
        }
    }

    fn single<T: Component>(app: &mut App) -> Entity {
        let world = app.world_mut();
        world
            .query_filtered::<Entity, With<T>>()
            .single(world)
            .unwrap()
    }

    /// The texts of the current view, depth first.
    fn view_texts(app: &mut App) -> Vec<String> {
        let body = single::<ReportBody>(app);
        let mut texts = Vec::new();
        texts_under(app.world(), body, &mut texts);
        texts
    }

    /// The rows of the table on view, its header first, `columns` cells a
    /// row.
    fn table(app: &mut App, columns: usize) -> Vec<Vec<String>> {
        let table = single::<ReportTable>(app);
        let mut cells = Vec::new();
        texts_under(app.world(), table, &mut cells);
        assert_eq!(cells.len() % columns, 0, "{cells:?}");
        cells.chunks(columns).map(<[String]>::to_vec).collect()
    }

    fn hint(app: &mut App) -> String {
        let hint = single::<ReportHint>(app);
        app.world().get::<Text>(hint).unwrap().0.clone()
    }

    /// The heading of the view on show: "TOWERS", "WAVES", or the headline
    /// of the Summary.
    fn heading(app: &mut App) -> String {
        view_texts(app).first().cloned().unwrap_or_default()
    }

    #[test]
    fn tab_cycles_summary_towers_enemies_and_waves_in_classic() {
        let towers = tower_records(&[(tower("ScrapGun", 1), 10.0)]);
        let mut app = report_app(GameMode::Classic, towers, wave_records(3));
        assert_eq!(screen(&app).view, ReportView::Summary);
        assert_eq!(heading(&mut app), "Waves Survived: 3 / 20");
        assert!(hint(&mut app).starts_with("TAB: next view"));

        let mut seen = Vec::new();
        for _ in 0..4 {
            press(&mut app, KeyCode::Tab);
            seen.push((screen(&app).view, heading(&mut app)));
        }
        assert_eq!(
            seen,
            [
                (ReportView::Towers, "TOWERS".to_string()),
                (ReportView::Enemies, "ENEMIES".to_string()),
                (ReportView::Waves, "WAVES".to_string()),
                (ReportView::Summary, "Waves Survived: 3 / 20".to_string()),
            ]
        );
    }

    #[test]
    fn tab_cycles_summary_towers_and_enemies_in_endless() {
        let towers = tower_records(&[(tower("ScrapGun", 1), 10.0)]);
        let mut app = report_app(GameMode::Endless, towers, WaveRecords::default());
        assert_eq!(heading(&mut app), "Survival Time: 02:05");

        press(&mut app, KeyCode::Tab);
        assert_eq!(screen(&app).view, ReportView::Towers);
        assert_eq!(heading(&mut app), "TOWERS");
        press(&mut app, KeyCode::Tab);
        assert_eq!(screen(&app).view, ReportView::Enemies);
        assert_eq!(heading(&mut app), "ENEMIES");
        press(&mut app, KeyCode::Tab);
        assert_eq!(screen(&app).view, ReportView::Summary, "no Waves view");
        assert_eq!(heading(&mut app), "Survival Time: 02:05");
    }

    #[test]
    fn the_enemies_view_has_a_row_per_enemy_type() {
        let mut app = report_app(GameMode::Classic, TowerRecords::default(), wave_records(3));
        // `run_stats` killed 2 Runners and 3 Shamblers.
        let mut enemies = EnemyTypeRecords::default();
        for kind in [
            "Shambler", "Runner", "Shambler", "Runner", "Shambler", "Runner",
        ] {
            enemies.count_spawn(Some(kind));
        }
        enemies.count_escape(Some("Runner"), 15);
        for secs in [30.0, 34.0, 38.0] {
            enemies.count_lifetime(Some("Shambler"), secs);
        }
        enemies.count_damage(&DamageDealt {
            source: DamageSource::Tower(tower("Railgun", 1)),
            target: Entity::PLACEHOLDER,
            target_kind: Some("Shambler"),
            raw: 90.0,
            dealt: 90.0,
            overkill: 0.0,
        });
        app.insert_resource(enemies);

        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Tab);
        assert_eq!(heading(&mut app), "ENEMIES");
        let rows = table(&mut app, ENEMY_COLUMNS.len());
        assert_eq!(rows[0], ENEMY_COLUMNS);
        assert_eq!(
            rows[1..],
            [
                ["Runner", "3", "2", "1", "15", "-", "-"],
                ["Shambler", "3", "3", "0", "0", "0:34", "Railgun 100%"],
            ]
        );
        assert!(!hint(&mut app).contains("page"), "one page");
    }

    #[test]
    fn the_enemies_view_says_so_when_no_enemy_spawned() {
        let mut app = report_app(GameMode::Endless, TowerRecords::default(), wave_records(0));
        app.world_mut().resource_mut::<RunStats>().kills.clear();
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Tab);
        assert_eq!(view_texts(&mut app), ["ENEMIES", "No enemy was spawned."]);
    }

    #[test]
    fn the_summary_view_shows_the_runs_totals() {
        let mut app = report_app(
            GameMode::Classic,
            TowerRecords::default(),
            WaveRecords::default(),
        );
        assert_eq!(
            view_texts(&mut app),
            [
                "Waves Survived: 3 / 20",
                "Kills: 5  (Runner: 2  Shambler: 3)",
                "Scrap Collected: 410  |  Scrap Spent: 350",
                "Towers Placed: 4  |  Towers Sold: 1",
            ]
        );
        let world = app.world_mut();
        let titles: Vec<String> = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .filter(|text| text == "GAME OVER")
            .collect();
        assert_eq!(titles.len(), 1, "the title of a loss");
    }

    #[test]
    fn the_towers_view_lists_every_tower_with_its_status() {
        let (active, rubble, sold) = (
            tower("Railgun", 1),
            tower("ScrapGun", 1),
            tower("Magnet", 1),
        );
        let mut towers = tower_records(&[(active, 300.0), (rubble, 200.0), (sold, 0.0)]);
        towers.count_rubble(&rubble, 5.0);
        towers.end_run(35.0);
        towers.count_sale(
            &TowerSold {
                tower: sold,
                refund: 20,
            },
            None,
            9.0,
        );
        let mut app = report_app(GameMode::Classic, towers, wave_records(3));

        press(&mut app, KeyCode::Tab);
        let rows = table(&mut app, TOWER_COLUMNS.len());
        assert_eq!(rows[0], TOWER_COLUMNS);
        let statuses: Vec<(&str, &str)> = rows[1..]
            .iter()
            .map(|row| (row[0].as_str(), row[1].as_str()))
            .collect();
        assert_eq!(
            statuses,
            [
                ("Railgun #1 (1, 2)", "Active"),
                ("ScrapGun #1 (1, 2)", "Rubble"),
                ("Magnet #1 (1, 2)", "Sold"),
            ]
        );
        assert_eq!(rows[2][10], "1 (0:30)", "rubbled once, for 30 s");
        assert!(view_texts(&mut app).contains(&"page 1/1".to_string()));
        assert!(!hint(&mut app).contains("page"), "one page: no page keys");
    }

    #[test]
    fn left_and_right_page_the_towers_view_12_rows_a_page() {
        // 25 towers, each dealing less damage than the one placed before.
        let towers: Vec<(TowerId, f32)> = (1..=25)
            .map(|serial| (tower("ScrapGun", serial), 1000.0 - serial as f32))
            .collect();
        let mut app = report_app(GameMode::Classic, tower_records(&towers), wave_records(3));
        press(&mut app, KeyCode::Tab);

        let page = |app: &mut App| {
            let texts = view_texts(app);
            let label = texts.last().cloned().unwrap();
            let serials: Vec<String> = table(app, TOWER_COLUMNS.len())[1..]
                .iter()
                .map(|row| row[0].split(' ').nth(1).unwrap().to_string())
                .collect();
            (label, serials.first().cloned(), serials.len())
        };
        let first = (String::from("page 1/3"), Some("#1".to_string()), 12);
        let second = (String::from("page 2/3"), Some("#13".to_string()), 12);
        let third = (String::from("page 3/3"), Some("#25".to_string()), 1);
        assert_eq!(page(&mut app), first);
        assert!(hint(&mut app).contains("LEFT/RIGHT: page"));

        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(page(&mut app), second);
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(page(&mut app), third);
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(page(&mut app), third, "the last page stays");
        press(&mut app, KeyCode::ArrowLeft);
        assert_eq!(page(&mut app), second);
        press(&mut app, KeyCode::ArrowLeft);
        press(&mut app, KeyCode::ArrowLeft);
        assert_eq!(page(&mut app), first, "the first page stays");

        // Tab back to the Towers view: at its first page.
        press(&mut app, KeyCode::ArrowRight);
        for _ in 0..ReportView::cycle(GameMode::Classic).len() {
            press(&mut app, KeyCode::Tab);
        }
        assert_eq!(screen(&app).view, ReportView::Towers);
        assert_eq!(page(&mut app), first);
    }

    #[test]
    fn page_keys_do_nothing_in_the_other_views() {
        let towers: Vec<(TowerId, f32)> = (1..=13)
            .map(|serial| (tower("ScrapGun", serial), 10.0))
            .collect();
        let mut app = report_app(GameMode::Classic, tower_records(&towers), wave_records(3));
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(screen(&app), ReportScreen::default());
        assert!(!hint(&mut app).contains("page"), "{}", hint(&mut app));
    }

    #[test]
    fn the_waves_view_has_a_row_per_wave() {
        let mut app = report_app(GameMode::Classic, TowerRecords::default(), wave_records(4));
        press(&mut app, KeyCode::Tab);
        assert_eq!(
            view_texts(&mut app),
            ["TOWERS", "No tower was placed.", "page 1/1"]
        );

        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Tab);
        assert_eq!(heading(&mut app), "WAVES");
        let rows = table(&mut app, WAVE_COLUMNS.len());
        assert_eq!(rows[0], WAVE_COLUMNS);
        let waves: Vec<&str> = rows[1..].iter().map(|row| row[0].as_str()).collect();
        assert_eq!(waves, ["1", "2", "3", "4"]);
    }

    #[test]
    fn entering_game_over_shows_the_summary_again() {
        let towers = tower_records(&[(tower("ScrapGun", 1), 10.0)]);
        let mut app = report_app(GameMode::Classic, towers, wave_records(3));
        press(&mut app, KeyCode::Tab);
        assert_eq!(screen(&app).view, ReportView::Towers);

        press(&mut app, KeyCode::Space);
        app.update();
        assert_eq!(
            app.world().resource::<State<GameState>>().get(),
            &GameState::MainMenu
        );
        set_game_state(&mut app, GameState::GameOver);
        assert_eq!(screen(&app), ReportScreen::default());
        assert_eq!(heading(&mut app), "Waves Survived: 3 / 20");
    }
}

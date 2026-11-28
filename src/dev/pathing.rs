//! Show pathing (`F2`): draws each enemy's route, where it has been since
//! it spawned and where it is still trying to go, and circles the enemies
//! with a pathing problem.
//!
//! `F2` cycles Off → All → Problems → Off. Problems draws only the enemies
//! that the shared stuck rule ([`stuck_reason`]) flags.
//!
//! Each enemy keeps a [`Trail`] of its cells while dev mode is compiled in,
//! with the display on or off, so turning it on mid-wave shows each whole
//! history. Lines run through cell centers, with no jitter, so enemies in
//! one corridor share one line.

use bevy::prelude::*;
use bevy_northstar::prelude::*;

use super::DevToggles;
use super::indicator::update_indicator;
use super::keys::SHOW_PATHING;
use crate::common::constants::GridConfig;
use crate::enemy::components::{Enemy, EnemyName, EnemyRegistry};
use crate::grid::systems::grid_to_world_cfg;
use crate::pathfinding::systems::{Pathing, PathingItem, stuck_reason};

/// Alpha of the traveled part of a route. The remaining part is opaque.
const TRAVELED_ALPHA: f32 = 0.35;

/// Radius of the goal circle, and half the size of the ✕ in its place.
const GOAL_SIZE: f32 = 4.0;

/// Radius of the circle around a problem enemy.
const PROBLEM_RADIUS: f32 = 13.0;

/// Color of the problem circle, and of the ✕ on a goal out of reach.
const PROBLEM_COLOR: Color = Color::srgb(0.9, 0.05, 0.05);

pub struct ShowPathingPlugin;

impl Plugin for ShowPathingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PathingMode>()
            .add_observer(start_trail)
            .add_systems(
                Update,
                (
                    cycle_pathing_mode.before(update_indicator),
                    record_trails,
                    // `GridConfig` is inserted on the first entry to Playing.
                    draw_pathing
                        .run_if(not(resource_equals(PathingMode::Off)))
                        .run_if(resource_exists::<GridConfig>),
                )
                    .chain(),
            );
    }
}

/// What Show pathing draws.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathingMode {
    #[default]
    Off,
    /// The route of every enemy.
    All,
    /// Only the routes of problem enemies ([`is_problem`]).
    Problems,
}

impl PathingMode {
    /// The mode that `F2` turns this one into.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::Problems,
            Self::Problems => Self::Off,
        }
    }

    /// Its state in the DEV indicator, or `None` for Off.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Self::Off => None,
            Self::All => Some("all"),
            Self::Problems => Some("problems"),
        }
    }

    /// Whether this mode draws an enemy, given whether it is a problem.
    pub fn shows(self, problem: bool) -> bool {
        match self {
            Self::Off => false,
            Self::All => true,
            Self::Problems => problem,
        }
    }
}

/// The cells an enemy has been in since it spawned, oldest first.
#[derive(Component, Debug, Default)]
pub struct Trail {
    pub cells: Vec<UVec3>,
    /// `Time::elapsed_secs` when the enemy's cell last changed.
    pub changed_at: f32,
}

/// Starts a [`Trail`] at the spawn cell of each new enemy.
pub fn start_trail(
    add: On<Add<Enemy>>,
    mut commands: Commands,
    positions: Query<&AgentPos>,
    time: Res<Time>,
) {
    // An enemy without an `AgentPos` yet gets its first cell from `record_trails`.
    let cells = positions
        .get(add.entity)
        .map(|pos| vec![pos.0])
        .unwrap_or_default();
    commands.entity(add.entity).insert(Trail {
        cells,
        changed_at: time.elapsed_secs(),
    });
}

/// Adds a cell to an enemy's [`Trail`] when its `AgentPos` moves into one.
/// `enemy_movement` writes `AgentPos` on every tick while an enemy walks,
/// mostly with the cell it already has.
pub fn record_trails(
    mut enemies: Query<(&AgentPos, &mut Trail), (With<Enemy>, Changed<AgentPos>)>,
    time: Res<Time>,
) {
    for (pos, mut trail) in &mut enemies {
        if trail.cells.last() != Some(&pos.0) {
            trail.cells.push(pos.0);
            trail.changed_at = time.elapsed_secs();
        }
    }
}

/// `F2` moves Show pathing to its next mode, and shows the mode in the DEV
/// indicator.
pub fn cycle_pathing_mode(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut mode: ResMut<PathingMode>,
    mut toggles: ResMut<DevToggles>,
) {
    if !keyboard.just_pressed(SHOW_PATHING) {
        return;
    }
    *mode = mode.next();
    match mode.label() {
        Some(label) => toggles.set(SHOW_PATHING, label),
        None => toggles.clear(SHOW_PATHING),
    }
}

/// The traveled route: the center of each trail cell, then the enemy's
/// `position`.
pub fn traveled_route(trail: &Trail, position: Vec2, config: &GridConfig) -> Vec<Vec2> {
    trail
        .cells
        .iter()
        .map(|&cell| grid_to_world_cfg(cell, config))
        .chain([position])
        .collect()
}

/// The remaining route: the enemy's `position`, the center of its
/// `NextPos`, then the center of each `Path` cell. It is empty when the
/// enemy has no step to take.
pub fn remaining_route(position: Vec2, pathing: &PathingItem, config: &GridConfig) -> Vec<Vec2> {
    if !pathing.has_route() {
        return Vec::new();
    }
    let next = pathing.next_pos.map(|next| next.0);
    let path = pathing.path.map_or(&[][..], Path::path);
    let cells = next.into_iter().chain(path.iter().copied());
    std::iter::once(position)
        .chain(cells.map(|cell| grid_to_world_cfg(cell, config)))
        .collect()
}

/// Whether the enemy cannot reach its goal: pathfinding failed, or its
/// path is partial.
pub fn goal_out_of_reach(pathing: &PathingItem) -> bool {
    pathing.failed || pathing.path.is_some_and(Path::is_partial)
}

/// Whether the enemy has a pathing problem at `now`, by the shared stuck
/// rule, with the time since its last cell change from its trail.
pub fn is_problem(pathing: &PathingItem, trail: &Trail, now: f32) -> bool {
    stuck_reason(pathing, Some(now - trail.changed_at)).is_some()
}

/// Draws the route of each enemy that the mode shows: traveled in the
/// enemy type's color at [`TRAVELED_ALPHA`], remaining in that color, a
/// circle at the goal, and a red circle around a problem enemy. Runs only
/// while the mode is not Off.
pub fn draw_pathing(
    mode: Res<PathingMode>,
    enemies: Query<(&Transform, &Trail, Option<&EnemyName>, Pathing), With<Enemy>>,
    registry: Res<EnemyRegistry>,
    config: Res<GridConfig>,
    time: Res<Time>,
    mut gizmos: Gizmos,
) {
    let now = time.elapsed_secs();
    for (transform, trail, name, pathing) in &enemies {
        let problem = is_problem(&pathing, trail, now);
        if !mode.shows(problem) {
            continue;
        }
        let position = transform.translation.truncate();
        let color = name
            .and_then(|name| registry.lookup(name.0))
            .map_or(Color::WHITE, |blueprint| blueprint.ui_color);

        gizmos.linestrip_2d(
            traveled_route(trail, position, &config),
            color.with_alpha(TRAVELED_ALPHA),
        );
        gizmos.linestrip_2d(remaining_route(position, &pathing, &config), color);
        if let Some(pathfind) = pathing.pathfind {
            let goal = grid_to_world_cfg(pathfind.goal, &config);
            if goal_out_of_reach(&pathing) {
                let turned = Isometry2d::new(goal, Rot2::degrees(45.0));
                gizmos.cross_2d(turned, GOAL_SIZE, PROBLEM_COLOR);
            } else {
                gizmos.circle_2d(goal, GOAL_SIZE, color);
            }
        }
        if problem {
            gizmos.circle_2d(position, PROBLEM_RADIUS, PROBLEM_COLOR);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::constants::CHUNK_SIZE;
    use crate::dev::indicator::DevToggleLines;
    use crate::dev::test_support::{dev_app, tap, with_dev};
    use crate::pathfinding::systems::NOT_MOVING_SECS;
    use crate::test_helpers::{
        EnemyBuilder, spawn_test_grid, test_app, test_app_with_assets, test_grid_config,
    };
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    fn cell(x: u32, y: u32) -> UVec3 {
        UVec3::new(x, y, 0)
    }

    fn center(x: u32, y: u32) -> Vec2 {
        grid_to_world_cfg(cell(x, y), &test_grid_config())
    }

    fn no_pathing<'w, 's>() -> PathingItem<'w, 's> {
        PathingItem {
            failed: false,
            pathfind: None,
            path: None,
            next_pos: None,
        }
    }

    fn trail_since(changed_at: f32) -> Trail {
        Trail {
            cells: vec![cell(5, 5)],
            changed_at,
        }
    }

    fn mode(app: &App) -> PathingMode {
        *app.world().resource::<PathingMode>()
    }

    fn toggle_lines(app: &mut App) -> String {
        app.world_mut()
            .query_filtered::<&Text, With<DevToggleLines>>()
            .single(app.world())
            .unwrap()
            .0
            .clone()
    }

    #[test]
    fn f2_cycles_off_all_problems_off() {
        let mut app = dev_app();
        assert_eq!(mode(&app), PathingMode::Off);

        tap(&mut app, KeyCode::F2);
        assert_eq!(mode(&app), PathingMode::All);
        assert_eq!(toggle_lines(&mut app), "Show pathing: all");

        tap(&mut app, KeyCode::F2);
        assert_eq!(mode(&app), PathingMode::Problems);
        assert_eq!(toggle_lines(&mut app), "Show pathing: problems");

        tap(&mut app, KeyCode::F2);
        assert_eq!(mode(&app), PathingMode::Off);
        assert_eq!(toggle_lines(&mut app), "");
    }

    #[test]
    fn trail_records_each_cell_change() {
        let mut app = dev_app();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
        let enemy = app.world_mut().spawn((Enemy, AgentPos(cell(5, 5)))).id();
        app.update();

        for next in [cell(6, 5), cell(7, 6), cell(7, 7)] {
            app.world_mut().get_mut::<AgentPos>(enemy).unwrap().0 = next;
            app.update();
        }
        let changed_at = app.world().get::<Trail>(enemy).unwrap().changed_at;

        // Updates without a cell change, one of them a write of the same cell.
        app.update();
        app.world_mut().get_mut::<AgentPos>(enemy).unwrap().0 = cell(7, 7);
        app.update();

        let trail = app.world().get::<Trail>(enemy).unwrap();
        assert_eq!(
            trail.cells,
            [cell(5, 5), cell(6, 5), cell(7, 6), cell(7, 7)]
        );
        assert!(changed_at > 0.0);
        assert_eq!(trail.changed_at, changed_at, "no cell change since");
    }

    #[test]
    fn trail_starts_at_the_first_agent_pos() {
        let mut app = dev_app();
        // `EnemyBuilder` adds `AgentPos` after `Enemy`.
        let enemy = EnemyBuilder::new().agent_pos(cell(3, 4)).spawn(&mut app);
        app.update();
        app.update();
        assert_eq!(app.world().get::<Trail>(enemy).unwrap().cells, [cell(3, 4)]);
    }

    #[test]
    fn traveled_route_ends_at_the_enemy() {
        let trail = Trail {
            cells: vec![cell(5, 5), cell(6, 5)],
            changed_at: 0.0,
        };
        let position = center(6, 5) + Vec2::new(3.0, -2.0);
        assert_eq!(
            traveled_route(&trail, position, &test_grid_config()),
            [center(5, 5), center(6, 5), position]
        );
    }

    #[test]
    fn remaining_route_runs_through_next_pos_then_path() {
        let next_pos = NextPos(cell(6, 5));
        let path = Path::new(vec![cell(7, 6), cell(8, 6)], 3);
        let pathfind = Pathfind::new(cell(8, 6));
        let pathing = PathingItem {
            pathfind: Some(&pathfind),
            path: Some(&path),
            next_pos: Some(&next_pos),
            ..no_pathing()
        };
        let position = center(5, 5) + Vec2::new(4.0, 1.0);
        assert_eq!(
            remaining_route(position, &pathing, &test_grid_config()),
            [position, center(6, 5), center(7, 6), center(8, 6)]
        );
    }

    #[test]
    fn remaining_route_is_empty_when_pathfinding_failed() {
        let pathfind = Pathfind::new(cell(8, 6));
        let pathing = PathingItem {
            failed: true,
            pathfind: Some(&pathfind),
            ..no_pathing()
        };
        assert!(remaining_route(Vec2::ZERO, &pathing, &test_grid_config()).is_empty());
        assert!(goal_out_of_reach(&pathing));
    }

    /// bevy_northstar fails to reach a goal walled off by impassable cells:
    /// the enemy has no remaining route and is a problem.
    #[test]
    fn a_walled_off_goal_is_a_failed_route() {
        let mut app = test_app();
        app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default());
        let mut app = with_dev(app);
        let grid = spawn_test_grid(&mut app, CHUNK_SIZE, CHUNK_SIZE);
        {
            let mut grid = app.world_mut().get_mut::<OrdinalGrid>(grid).unwrap();
            for x in 4..=6 {
                for y in 4..=6 {
                    grid.set_nav(cell(x, y), Nav::Impassable);
                }
            }
            grid.set_nav(cell(5, 5), Nav::Passable(1));
            grid.build();
        }
        let enemy = EnemyBuilder::new()
            .agent_pos(cell(0, 0))
            .on_grid(grid)
            .pathfind_to(cell(5, 5))
            .spawn(&mut app);
        for _ in 0..3 {
            app.update();
        }

        let mut query = app.world_mut().query::<(Pathing, &Trail)>();
        let (pathing, trail) = query.get(app.world(), enemy).unwrap();
        assert!(pathing.failed, "pathfinding should fail");
        assert!(remaining_route(Vec2::ZERO, &pathing, &test_grid_config()).is_empty());
        assert!(is_problem(&pathing, trail, trail.changed_at));
    }

    #[test]
    fn is_problem_when_pathfinding_failed() {
        let pathfind = Pathfind::new(cell(8, 6));
        let pathing = PathingItem {
            failed: true,
            pathfind: Some(&pathfind),
            ..no_pathing()
        };
        assert!(is_problem(&pathing, &trail_since(10.0), 10.0));
    }

    #[test]
    fn is_problem_without_pathfind_path_or_next_pos() {
        assert!(is_problem(&no_pathing(), &trail_since(10.0), 10.0));
    }

    #[test]
    fn is_problem_when_a_route_has_not_moved_for_5_s() {
        let next_pos = NextPos(cell(6, 5));
        let pathing = PathingItem {
            next_pos: Some(&next_pos),
            ..no_pathing()
        };
        assert_eq!(NOT_MOVING_SECS, 5.0);
        assert!(is_problem(&pathing, &trail_since(10.0), 15.0));
        assert!(!is_problem(&pathing, &trail_since(10.0), 14.0));
    }

    #[test]
    fn a_moving_enemy_with_a_route_is_not_a_problem() {
        let next_pos = NextPos(cell(6, 5));
        let path = Path::new(vec![cell(7, 5)], 2);
        let pathfind = Pathfind::new(cell(7, 5));
        let pathing = PathingItem {
            pathfind: Some(&pathfind),
            path: Some(&path),
            next_pos: Some(&next_pos),
            ..no_pathing()
        };
        assert!(!is_problem(&pathing, &trail_since(10.0), 10.5));
        assert!(!goal_out_of_reach(&pathing));
    }

    #[test]
    fn problems_mode_keeps_only_problem_enemies() {
        let next_pos = NextPos(cell(6, 5));
        let pathfind = Pathfind::new(cell(8, 6));
        let walking = || PathingItem {
            pathfind: Some(&pathfind),
            next_pos: Some(&next_pos),
            ..no_pathing()
        };
        let failed = PathingItem {
            failed: true,
            pathfind: Some(&pathfind),
            ..no_pathing()
        };
        let now = 20.0;
        let enemies = [
            ("moving", walking(), trail_since(now - 0.5)),
            ("failed", failed, trail_since(now - 0.5)),
            ("no route", no_pathing(), trail_since(now - 0.5)),
            ("not moving", walking(), trail_since(now - 6.0)),
        ];
        let shown = |mode: PathingMode| -> Vec<&str> {
            enemies
                .iter()
                .filter(|(_, pathing, trail)| mode.shows(is_problem(pathing, trail, now)))
                .map(|(name, ..)| *name)
                .collect()
        };

        assert_eq!(
            shown(PathingMode::Problems),
            ["failed", "no route", "not moving"]
        );
        assert_eq!(
            shown(PathingMode::All),
            ["moving", "failed", "no route", "not moving"]
        );
        assert!(shown(PathingMode::Off).is_empty());
    }

    /// `app` with dev mode, everything `draw_pathing` reads but `Gizmos`,
    /// and two enemies: one walking from (5, 5) to (6, 5), and one at
    /// (20, 20) with no route.
    fn with_two_enemies(app: App) -> App {
        let mut app = with_dev(app);
        app.insert_resource(test_grid_config())
            .init_resource::<EnemyRegistry>();
        EnemyBuilder::new()
            .at(center(5, 5).extend(1.0))
            .agent_pos(cell(5, 5))
            .next_pos(cell(6, 5))
            .spawn(&mut app);
        EnemyBuilder::new()
            .at(center(20, 20).extend(1.0))
            .agent_pos(cell(20, 20))
            .spawn(&mut app);
        app
    }

    /// The line strip points that gizmos drew in the last update.
    fn drawn_points(app: &App) -> Vec<Vec3> {
        use bevy::gizmos::GizmoHandles;
        use std::any::TypeId;

        let world = app.world();
        let handles = world.resource::<GizmoHandles>().handles();
        match handles.get(&TypeId::of::<DefaultGizmoConfigGroup>()) {
            Some(Some(handle)) => world
                .resource::<Assets<GizmoAsset>>()
                .get(handle)
                .unwrap()
                .buffer()
                .strip_positions
                .clone(),
            _ => Vec::new(),
        }
    }

    /// Without `Gizmos`, `draw_pathing` would panic on a missing resource
    /// as soon as it ran, so these updates show that it does not run.
    #[test]
    fn draw_pathing_does_not_run_while_off() {
        let mut app = with_two_enemies(test_app());
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(mode(&app), PathingMode::Off);
    }

    #[test]
    fn draw_pathing_draws_the_enemies_the_mode_shows() {
        let mut app = test_app_with_assets();
        app.init_asset::<GizmoAsset>()
            .init_gizmo_group::<DefaultGizmoConfigGroup>();
        let mut app = with_two_enemies(app);
        let walking_next = center(6, 5).extend(0.0);
        let stuck = center(20, 20).extend(0.0);
        assert!(drawn_points(&app).is_empty(), "Off draws nothing");

        tap(&mut app, KeyCode::F2);
        assert_eq!(mode(&app), PathingMode::All);
        let drawn = drawn_points(&app);
        assert!(drawn.contains(&walking_next), "All draws the walking route");
        assert!(drawn.contains(&stuck), "All draws the stuck enemy");

        tap(&mut app, KeyCode::F2);
        assert_eq!(mode(&app), PathingMode::Problems);
        let drawn = drawn_points(&app);
        assert!(
            !drawn.contains(&walking_next),
            "Problems skips the walking enemy"
        );
        assert!(drawn.contains(&stuck), "Problems draws the stuck enemy");
    }
}

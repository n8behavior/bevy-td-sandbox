use bevy::ecs::query::QueryData;
use bevy::prelude::*;
use bevy_northstar::prelude::*;

use super::GridChanged;
use crate::enemy::components::{Enemy, EnemyState};
use crate::pile::resources::{EdgeCells, PileState};
use crate::pile::systems::{nearest_edge_cell, nearest_pile_cell};

/// Observer handler for [`GridChanged`]: recalculates paths for all enemies.
pub fn on_grid_changed(
    _trigger: On<GridChanged>,
    commands: Commands,
    enemies: Query<(Entity, &AgentPos, &EnemyState), With<Enemy>>,
    pile_state: Res<PileState>,
    edge_cells: Res<EdgeCells>,
) {
    recalculate_enemy_paths(commands, enemies, pile_state, edge_cells);
}

pub fn recalculate_enemy_paths(
    mut commands: Commands,
    enemies: Query<(Entity, &AgentPos, &EnemyState), With<Enemy>>,
    pile_state: Res<PileState>,
    edge_cells: Res<EdgeCells>,
) {
    let mut count = 0u32;
    for (entity, agent_pos, state) in &enemies {
        let goal = match state {
            EnemyState::Approaching => nearest_pile_cell(agent_pos.0, &pile_state),
            EnemyState::Fleeing => nearest_edge_cell(agent_pos.0, &edge_cells.0),
        };
        commands
            .entity(entity)
            // Clear stale failure markers so bevy_northstar retries cleanly.
            .remove::<(NextPos, Path, PathfindingFailed)>()
            // A* operates on the raw grid, matching the algorithm used by
            // would_block_all_paths validation and avoiding HPA* chunk-graph
            // limitations with diagonal cross-chunk moves (#66).
            .insert(Pathfind::new(goal).mode(PathfindMode::AStar));
        count += 1;
    }
    if count > 0 {
        debug!("recalculate_enemy_paths: {count} enemies");
    }
}

/// Warn once per enemy when bevy_northstar marks pathfinding as failed.
pub fn log_pathfinding_failures(
    enemies: Query<(Entity, &AgentPos, &EnemyState), (With<Enemy>, Added<PathfindingFailed>)>,
) {
    for (entity, agent_pos, state) in &enemies {
        warn!(
            "PathfindingFailed: {entity:?} at {:?} state={state:?}",
            agent_pos.0
        );
    }
}

/// How long an enemy with a route can stay in one cell before it is
/// [`StuckReason::NotMoving`]. The slowest enemy, the Boss at speed 20,
/// takes about 1 s to cross a cell, so this leaves room for slows.
pub const NOT_MOVING_SECS: f32 = 5.0;

/// Why an enemy is stuck, from [`stuck_reason`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StuckReason {
    /// bevy_northstar found no path to its goal (`PathfindingFailed`).
    Failed,
    /// It has none of `Pathfind`, `Path` and `NextPos`.
    NoRoute,
    /// It has a route, but its cell has not changed for [`NOT_MOVING_SECS`].
    NotMoving,
}

/// The pathfinding components of an enemy that [`stuck_reason`] reads.
#[derive(QueryData)]
pub struct Pathing {
    pub failed: Has<PathfindingFailed>,
    pub pathfind: Option<&'static Pathfind>,
    pub path: Option<&'static Path>,
    pub next_pos: Option<&'static NextPos>,
}

impl PathingItem<'_, '_> {
    /// Whether it has a step to take: a `NextPos`, or a `Path` with cells left.
    pub fn has_route(&self) -> bool {
        self.next_pos.is_some() || self.path.is_some_and(|path| !path.is_empty())
    }
}

/// The stuck rule: why the enemy is stuck, or `None` when it is not.
/// `check_stuck_enemies`, the per-wave diagnostics
/// (`diagnostics::systems::check_stuck`) and dev mode's Show pathing all
/// use it.
///
/// `still_secs` is how long the enemy's cell has not changed, from its
/// `diagnostics::LastStep`. A caller that does not read that time passes
/// `None`, and gets no `NotMoving`.
pub fn stuck_reason(pathing: &PathingItem, still_secs: Option<f32>) -> Option<StuckReason> {
    if pathing.failed {
        Some(StuckReason::Failed)
    } else if pathing.pathfind.is_none() && pathing.path.is_none() && pathing.next_pos.is_none() {
        Some(StuckReason::NoRoute)
    } else if pathing.has_route() && still_secs.is_some_and(|secs| secs >= NOT_MOVING_SECS) {
        Some(StuckReason::NotMoving)
    } else {
        None
    }
}

/// Periodic check (every 2 s) for enemies stuck without any pathfinding state.
///
/// It warns only about [`StuckReason::NoRoute`]: `log_pathfinding_failures`
/// warns once about each failure, and the per-wave diagnostics report
/// `NotMoving` with the other reasons.
pub fn check_stuck_enemies(
    enemies: Query<(Entity, &AgentPos, &EnemyState, Pathing), With<Enemy>>,
    time: Res<Time>,
    mut timer: Local<Option<Timer>>,
) {
    let timer = timer.get_or_insert_with(|| Timer::from_seconds(2.0, TimerMode::Repeating));
    timer.tick(time.delta());
    if !timer.just_finished() {
        return;
    }

    for (entity, pos, state, pathing) in &enemies {
        if stuck_reason(&pathing, None) == Some(StuckReason::NoRoute) {
            warn!(
                "STUCK {entity:?} at {:?} {state:?} — no Pathfind/Path/NextPos",
                pos.0
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::insert_pile;
    use crate::test_helpers::test_app;

    // Note: nearest_pile_cell / nearest_edge_cell edge cases (empty pile, empty
    // edges) are already covered by unit tests in src/pile/systems.rs.

    // -----------------------------------------------------------------------
    // recalculate_enemy_paths
    // -----------------------------------------------------------------------

    #[test]
    fn recalculate_no_enemies_is_noop() {
        let mut app = test_app();
        insert_pile(&mut app, 200);
        app.add_systems(Update, recalculate_enemy_paths);
        app.update();
        // No panic, no entities — just verifying the system handles empty queries.
    }

    #[test]
    fn recalculate_approaching_enemy_gets_pile_goal() {
        let mut app = test_app();
        insert_pile(&mut app, 200);

        let enemy = app
            .world_mut()
            .spawn((
                Enemy,
                EnemyState::Approaching,
                AgentPos(UVec3::new(5, 5, 0)),
            ))
            .id();

        app.add_systems(Update, recalculate_enemy_paths);
        app.update();

        let pf = app
            .world()
            .get::<Pathfind>(enemy)
            .expect("should have Pathfind");
        let pile_state = app.world().resource::<PileState>();
        assert!(
            pile_state.cells.contains(&pf.goal),
            "goal {:?} should be a pile cell",
            pf.goal
        );
        assert_eq!(pf.mode, Some(PathfindMode::AStar));
    }

    #[test]
    fn recalculate_fleeing_enemy_gets_edge_goal() {
        let mut app = test_app();
        insert_pile(&mut app, 200);
        // insert_pile inserts empty EdgeCells; provide actual edges for this test.
        app.insert_resource(EdgeCells(vec![UVec3::new(0, 0, 0), UVec3::new(39, 0, 0)]));

        let enemy = app
            .world_mut()
            .spawn((Enemy, EnemyState::Fleeing, AgentPos(UVec3::new(38, 1, 0))))
            .id();

        app.add_systems(Update, recalculate_enemy_paths);
        app.update();

        let pf = app
            .world()
            .get::<Pathfind>(enemy)
            .expect("should have Pathfind");
        assert_eq!(pf.goal, UVec3::new(39, 0, 0));
        assert_eq!(pf.mode, Some(PathfindMode::AStar));
    }

    #[test]
    fn recalculate_clears_stale_next_pos_and_path() {
        let mut app = test_app();
        insert_pile(&mut app, 200);

        let enemy = app
            .world_mut()
            .spawn((
                Enemy,
                EnemyState::Approaching,
                AgentPos(UVec3::new(5, 5, 0)),
                NextPos(UVec3::new(6, 5, 0)),
                Path::new(vec![UVec3::new(6, 5, 0), UVec3::new(10, 5, 0)], 5),
            ))
            .id();

        app.add_systems(Update, recalculate_enemy_paths);
        app.update();

        assert!(
            app.world().get::<NextPos>(enemy).is_none(),
            "stale NextPos should be removed"
        );
        assert!(
            app.world().get::<Path>(enemy).is_none(),
            "stale Path should be removed"
        );
        assert!(
            app.world().get::<Pathfind>(enemy).is_some(),
            "new Pathfind should be inserted"
        );
    }

    #[test]
    fn recalculate_multiple_enemies_different_states() {
        let mut app = test_app();
        insert_pile(&mut app, 200);
        app.insert_resource(EdgeCells(vec![UVec3::new(0, 0, 0)]));

        let approaching = app
            .world_mut()
            .spawn((
                Enemy,
                EnemyState::Approaching,
                AgentPos(UVec3::new(5, 5, 0)),
            ))
            .id();
        let fleeing = app
            .world_mut()
            .spawn((Enemy, EnemyState::Fleeing, AgentPos(UVec3::new(1, 1, 0))))
            .id();

        app.add_systems(Update, recalculate_enemy_paths);
        app.update();

        let pile_state = app.world().resource::<PileState>();
        let pf_a = app
            .world()
            .get::<Pathfind>(approaching)
            .expect("approaching should have Pathfind");
        assert!(
            pile_state.cells.contains(&pf_a.goal),
            "approaching goal {:?} should be a pile cell",
            pf_a.goal
        );

        let pf_f = app
            .world()
            .get::<Pathfind>(fleeing)
            .expect("fleeing should have Pathfind");
        assert_eq!(
            pf_f.goal,
            UVec3::new(0, 0, 0),
            "fleeing goal should be nearest edge cell"
        );
    }

    // -----------------------------------------------------------------------
    // stuck_reason
    // -----------------------------------------------------------------------

    fn no_pathing<'w, 's>() -> PathingItem<'w, 's> {
        PathingItem {
            failed: false,
            pathfind: None,
            path: None,
            next_pos: None,
        }
    }

    #[test]
    fn stuck_reason_failed() {
        let pathfind = Pathfind::new(UVec3::new(8, 8, 0));
        let pathing = PathingItem {
            failed: true,
            pathfind: Some(&pathfind),
            ..no_pathing()
        };
        assert_eq!(stuck_reason(&pathing, None), Some(StuckReason::Failed));
    }

    #[test]
    fn stuck_reason_no_route() {
        assert_eq!(
            stuck_reason(&no_pathing(), None),
            Some(StuckReason::NoRoute)
        );
    }

    #[test]
    fn stuck_reason_not_moving_needs_a_route_and_the_time() {
        let next_pos = NextPos(UVec3::new(6, 5, 0));
        let walking = PathingItem {
            next_pos: Some(&next_pos),
            ..no_pathing()
        };
        assert_eq!(stuck_reason(&walking, Some(0.5)), None);
        assert_eq!(
            stuck_reason(&walking, Some(NOT_MOVING_SECS)),
            Some(StuckReason::NotMoving)
        );
        assert_eq!(stuck_reason(&walking, None), None, "time unknown");

        // Waiting for bevy_northstar to find a path is not a route.
        let pathfind = Pathfind::new(UVec3::new(8, 8, 0));
        let empty_path = Path::new(Vec::new(), 0);
        let waiting = PathingItem {
            pathfind: Some(&pathfind),
            path: Some(&empty_path),
            ..no_pathing()
        };
        assert_eq!(stuck_reason(&waiting, Some(60.0)), None);

        let path = Path::new(vec![UVec3::new(7, 5, 0)], 1);
        let with_path = PathingItem {
            pathfind: Some(&pathfind),
            path: Some(&path),
            ..no_pathing()
        };
        assert_eq!(
            stuck_reason(&with_path, Some(60.0)),
            Some(StuckReason::NotMoving)
        );
    }
}

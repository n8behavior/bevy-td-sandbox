//! The Raider's hunt: which tower it attacks, the cell beside the tower it
//! walks to, and what it does when no tower is left.
//!
//! A Raider chooses ([`choose_hunt`]) when it has no target yet, when its
//! target becomes rubble or is gone, when its path fails, and on each
//! `GridChanged`. It never chooses on a timer, which keeps it predictable
//! and cheap. In between, [`hunt_towers`] stops it once it is in range of
//! its target, and marks it `Engaged`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_northstar::prelude::*;

use crate::common::constants::{GridConfig, TILE_SIZE};
use crate::enemy::components::{AttacksTowers, Enemy, EnemyState, Engaged, StealsScrap};
use crate::enemy::systems::CELL_JITTER_RANGE;
use crate::grid::systems::{grid_to_world_cfg, world_to_grid};
use crate::pathfinding::GridChanged;
use crate::pathfinding::systems::Pathing;
use crate::pile::resources::PileState;
use crate::pile::systems::nearest_pile_cell;
use crate::tower::components::{BlocksNav, Tower, TowerHealth, TowerState};

use super::components::{Raider, RaiderTarget};

/// The farthest a Raider stands from the center of a tower when it stands
/// in a side cell of the tower: a tile along one axis, plus the wander
/// offset (`CellJitter`) along both. Its attack range must reach this far.
pub fn side_cell_reach() -> f32 {
    Vec2::new(TILE_SIZE + CELL_JITTER_RANGE, CELL_JITTER_RANGE).length()
}

/// What a Raider does next, from [`choose_hunt`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hunt {
    /// Attack the tower from where it stands: the tower is within range.
    Attack(Entity),
    /// Walk to `cell`, a passable side cell of `tower`, to attack it.
    WalkTo { tower: Entity, cell: UVec3 },
    /// No operational tower is in range or reachable: steal scrap instead.
    Steal,
}

/// Where a Raider is and how far it hits, for [`choose_hunt`].
#[derive(Debug, Clone, Copy)]
pub struct Hunter {
    /// Its `AgentPos`, where its path starts.
    pub cell: UVec3,
    /// Its world position.
    pub pos: Vec2,
    /// Its `AttacksTowers::range`.
    pub range: f32,
}

/// The side cells of `cell`: east, west, north and south of it. A cell
/// beyond the grid's far edges is left to `Grid::is_passable` to reject.
pub fn side_cells(cell: UVec3) -> impl Iterator<Item = UVec3> {
    let cell = cell.as_ivec3();
    [IVec3::X, IVec3::NEG_X, IVec3::Y, IVec3::NEG_Y]
        .into_iter()
        .map(move |dir| cell + dir)
        .filter(|side| side.x >= 0 && side.y >= 0)
        .map(|side| side.as_uvec3())
}

/// The Raider's next hunt, against the operational `towers` (entity and
/// world position).
///
/// Towers are tried from the nearest. A tower within range is attacked
/// from where the Raider stands. Otherwise the Raider can reach a tower
/// when one of its side cells is passable and A* finds a path to it, the
/// check `would_block_all_paths` makes (HPA* misses some paths, #66). The
/// side cells are tried from the nearest, and a tower with no reachable
/// one is skipped. With no tower left, the Raider steals.
pub fn choose_hunt(
    grid: &OrdinalGrid,
    config: &GridConfig,
    hunter: Hunter,
    towers: impl IntoIterator<Item = (Entity, Vec2)>,
) -> Hunt {
    let mut towers: Vec<_> = towers
        .into_iter()
        .map(|(tower, pos)| (hunter.pos.distance(pos), tower, pos))
        .collect();
    towers.sort_by(|a, b| a.0.total_cmp(&b.0));

    for (distance, tower, pos) in towers {
        if distance <= hunter.range {
            return Hunt::Attack(tower);
        }
        let Some(tower_cell) = world_to_grid(pos, config) else {
            continue;
        };
        let tower_cell = tower_cell.as_uvec2().extend(0);
        if let Some(cell) = reachable_side_cell(grid, config, hunter, tower_cell) {
            return Hunt::WalkTo { tower, cell };
        }
    }
    Hunt::Steal
}

/// The nearest passable side cell of `tower_cell` that the Raider can walk
/// to.
fn reachable_side_cell(
    grid: &OrdinalGrid,
    config: &GridConfig,
    hunter: Hunter,
    tower_cell: UVec3,
) -> Option<UVec3> {
    let distance = |cell: UVec3| hunter.pos.distance(grid_to_world_cfg(cell, config));
    let mut cells: Vec<UVec3> = side_cells(tower_cell)
        .filter(|&cell| grid.is_passable(cell))
        .collect();
    cells.sort_by(|&a, &b| distance(a).total_cmp(&distance(b)));
    cells.into_iter().find(|&cell| {
        cell == hunter.cell
            || grid
                .pathfind(&mut PathfindArgs::new(hunter.cell, cell).astar())
                .is_some()
    })
}

/// The Raiders that hunt. One that gave up for scrap has `StealsScrap`, and
/// the shared steal-and-flee code moves it.
type Hunters<'w, 's, D> = Query<'w, 's, D, (With<Raider>, With<Enemy>, Without<StealsScrap>)>;

/// What choosing and starting a hunt reads and writes.
#[derive(SystemParam)]
pub struct Hunting<'w, 's> {
    commands: Commands<'w, 's>,
    /// The towers a Raider can attack, as `attacks_towers_system` does:
    /// those that block paths and have hit points.
    towers: Query<
        'w,
        's,
        (Entity, &'static Transform, &'static TowerState),
        (With<Tower>, With<BlocksNav>, With<TowerHealth>),
    >,
    grid: Query<'w, 's, &'static OrdinalGrid>,
    config: Res<'w, GridConfig>,
    pile: Res<'w, PileState>,
}

impl Hunting<'_, '_> {
    /// The world position of `tower`, if it is still there and operational.
    fn operational_pos(&self, tower: Entity) -> Option<Vec2> {
        let (_, transform, state) = self.towers.get(tower).ok()?;
        state
            .is_operational()
            .then(|| transform.translation.truncate())
    }

    /// Chooses the next hunt of `raider` with [`choose_hunt`], and starts it.
    fn choose_again(&mut self, raider: Entity, hunter: Hunter, target: &mut RaiderTarget) {
        let Ok(grid) = self.grid.single() else {
            return;
        };
        let towers = self
            .towers
            .iter()
            .filter(|(_, _, state)| state.is_operational())
            .map(|(tower, transform, _)| (tower, transform.translation.truncate()));
        let hunt = choose_hunt(grid, &self.config, hunter, towers);
        self.start(raider, hunt, hunter.cell, target);
    }

    /// Starts `hunt` on `raider`, which stands in `from`: sets its target
    /// and its route, and drops what is left of the last one.
    fn start(&mut self, raider: Entity, hunt: Hunt, from: UVec3, target: &mut RaiderTarget) {
        let mut entity = self.commands.entity(raider);
        // A stale path would lead it the old way, and a stale failure would
        // make it choose again.
        entity.remove::<(Path, NextPos, PathfindingFailed)>();
        match hunt {
            Hunt::Attack(tower) => {
                target.0 = Some(tower);
                entity.remove::<Pathfind>().insert(Engaged);
            }
            Hunt::WalkTo { tower, cell } if cell == from => {
                // In the cell, but out of range: step to its center.
                // bevy_northstar drops a `Pathfind` whose goal is the start.
                target.0 = Some(tower);
                entity.remove::<(Pathfind, Engaged)>().insert(NextPos(cell));
            }
            Hunt::WalkTo { tower, cell } => {
                target.0 = Some(tower);
                entity
                    .remove::<Engaged>()
                    .insert(Pathfind::new(cell).mode(PathfindMode::AStar));
            }
            Hunt::Steal => {
                target.0 = None;
                let goal = nearest_pile_cell(from, &self.pile);
                entity.remove::<Engaged>().insert((
                    StealsScrap,
                    EnemyState::Approaching,
                    Pathfind::new(goal).mode(PathfindMode::AStar),
                ));
            }
        }
    }
}

/// Keeps each hunting Raider on its target, every `FixedUpdate` while
/// Defending.
///
/// In range of its target, a Raider stops and is `Engaged`, so the shared
/// `attacks_towers_system` hits from where it stands. On its way, it keeps
/// walking. It chooses again when it has no target (it just spawned), when
/// its target is rubble or gone, when its path failed (the grid changed
/// between the choice and the pathfinding), or when it stands out of range
/// with no route.
pub fn hunt_towers(
    mut raiders: Hunters<(
        Entity,
        &AgentPos,
        &Transform,
        &AttacksTowers,
        &mut RaiderTarget,
        Pathing,
    )>,
    mut hunting: Hunting,
) {
    for (raider, cell, transform, attack, mut target, pathing) in &mut raiders {
        let hunter = Hunter {
            cell: cell.0,
            pos: transform.translation.truncate(),
            range: attack.range,
        };
        let tracked = target
            .0
            .and_then(|tower| Some((tower, hunting.operational_pos(tower)?)));
        if let Some((tower, tower_pos)) = tracked
            && !pathing.failed
        {
            if hunter.pos.distance(tower_pos) <= hunter.range {
                if !pathing.engaged || !pathing.is_idle() {
                    hunting.start(raider, Hunt::Attack(tower), cell.0, &mut target);
                }
                continue;
            }
            if pathing.pathfind.is_some() || pathing.has_route() {
                continue;
            }
        }
        hunting.choose_again(raider, hunter, &mut target);
    }
}

/// On `GridChanged`, each hunting Raider chooses again: a tower may stand
/// on its route or nearer than its target now, and a side cell may have
/// opened or closed.
pub fn retarget_on_grid_change(
    _changed: On<GridChanged>,
    mut raiders: Hunters<(
        Entity,
        &AgentPos,
        &Transform,
        &AttacksTowers,
        &mut RaiderTarget,
    )>,
    mut hunting: Hunting,
) {
    for (raider, cell, transform, attack, mut target) in &mut raiders {
        let hunter = Hunter {
            cell: cell.0,
            pos: transform.translation.truncate(),
            range: attack.range,
        };
        hunting.choose_again(raider, hunter, &mut target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::constants::CHUNK_SIZE;

    /// An open 16 × 16 grid, and its config.
    fn open_grid() -> (OrdinalGrid, GridConfig) {
        let size = 2 * CHUNK_SIZE;
        let settings = GridSettingsBuilder::new_2d(size, size)
            .chunk_size(CHUNK_SIZE)
            .build();
        let mut grid = OrdinalGrid::new(&settings);
        for x in 0..size {
            for y in 0..size {
                grid.set_nav(UVec3::new(x, y, 0), Nav::Passable(1));
            }
        }
        grid.build();
        let config = GridConfig {
            width: size,
            height: size,
            pixel_scale: 1,
        };
        (grid, config)
    }

    fn cell(x: u32, y: u32) -> UVec3 {
        UVec3::new(x, y, 0)
    }

    /// A tower on `at`, whose cell is impassable.
    fn tower(grid: &mut OrdinalGrid, config: &GridConfig, id: u32, at: UVec3) -> (Entity, Vec2) {
        grid.set_nav(at, Nav::Impassable);
        grid.build();
        (
            Entity::from_raw_u32(id).unwrap(),
            grid_to_world_cfg(at, config),
        )
    }

    fn hunter_at(at: UVec3, config: &GridConfig) -> Hunter {
        Hunter {
            cell: at,
            pos: grid_to_world_cfg(at, config),
            range: 30.0,
        }
    }

    #[test]
    fn side_cell_reach_is_within_the_shipped_range() {
        let reach = side_cell_reach();
        assert!((27.0..30.0).contains(&reach), "{reach}");
    }

    #[test]
    fn side_cells_stay_off_negative_coordinates() {
        let sides: Vec<_> = side_cells(cell(0, 5)).collect();
        assert_eq!(sides, vec![cell(1, 5), cell(0, 6), cell(0, 4)]);
    }

    #[test]
    fn walks_to_the_nearest_side_cell_of_the_nearest_tower() {
        let (mut grid, config) = open_grid();
        let near = tower(&mut grid, &config, 1, cell(8, 8));
        let far = tower(&mut grid, &config, 2, cell(13, 3));
        let hunt = choose_hunt(&grid, &config, hunter_at(cell(0, 8), &config), [far, near]);
        assert_eq!(
            hunt,
            Hunt::WalkTo {
                tower: near.0,
                cell: cell(7, 8)
            }
        );
    }

    #[test]
    fn attacks_a_tower_in_range_without_walking() {
        let (mut grid, config) = open_grid();
        let target = tower(&mut grid, &config, 1, cell(8, 8));
        let hunt = choose_hunt(&grid, &config, hunter_at(cell(9, 9), &config), [target]);
        assert_eq!(hunt, Hunt::Attack(target.0));
    }

    #[test]
    fn skips_a_blocked_side_cell() {
        let (mut grid, config) = open_grid();
        let target = tower(&mut grid, &config, 1, cell(8, 8));
        grid.set_nav(cell(7, 8), Nav::Impassable);
        grid.build();
        let hunt = choose_hunt(&grid, &config, hunter_at(cell(0, 8), &config), [target]);
        let Hunt::WalkTo { tower, cell: side } = hunt else {
            panic!("{hunt:?}");
        };
        assert_eq!(tower, target.0);
        assert!([cell(8, 7), cell(8, 9)].contains(&side), "{side}");
    }

    #[test]
    fn skips_a_walled_in_tower() {
        let (mut grid, config) = open_grid();
        let walled = tower(&mut grid, &config, 1, cell(8, 8));
        // A closed ring two cells out: its side cells are passable, but no
        // path reaches them.
        for x in 6..=10 {
            for y in 6..=10 {
                if x == 6 || x == 10 || y == 6 || y == 10 {
                    grid.set_nav(cell(x, y), Nav::Impassable);
                }
            }
        }
        grid.build();
        let open = tower(&mut grid, &config, 2, cell(13, 13));
        let hunt = choose_hunt(
            &grid,
            &config,
            hunter_at(cell(0, 8), &config),
            [walled, open],
        );
        let Hunt::WalkTo { tower, .. } = hunt else {
            panic!("{hunt:?}");
        };
        assert_eq!(tower, open.0);
    }

    #[test]
    fn a_side_cell_it_stands_in_needs_no_path() {
        let (mut grid, config) = open_grid();
        let target = tower(&mut grid, &config, 1, cell(8, 8));
        let hunter = Hunter {
            range: 15.0,
            ..hunter_at(cell(7, 8), &config)
        };
        let hunt = choose_hunt(&grid, &config, hunter, [target]);
        assert_eq!(
            hunt,
            Hunt::WalkTo {
                tower: target.0,
                cell: cell(7, 8)
            }
        );
    }

    #[test]
    fn steals_with_no_tower() {
        let (grid, config) = open_grid();
        let hunt = choose_hunt(&grid, &config, hunter_at(cell(0, 8), &config), []);
        assert_eq!(hunt, Hunt::Steal);
    }
}

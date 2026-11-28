use bevy::prelude::*;
use std::collections::HashSet;
use std::f64::consts::PI;

use crate::common::constants::*;
use crate::grid::components::GridCell;
use crate::states::{GameMode, PlayPhase};
use crate::terrain::components::Terrain;
use crate::tower::components::Tower;

use super::components::PileCell;
use super::events::PileGrew;
use super::resources::{PileGrowth, PileState};

/// The growth total at which the pile's radius reaches `radius` tiles: its
/// area, `π × radius²` tiles, times `SCRAP_PER_TILE`.
pub fn growth_for_radius(radius: u32) -> u32 {
    let area = PI * f64::from(radius * radius);
    (area * f64::from(SCRAP_PER_TILE)).ceil() as u32
}

/// The pile's radius in whole tiles for a growth total, at most
/// `PILE_MAX_RADIUS`.
pub fn pile_radius(total: u32) -> u32 {
    (1..=PILE_MAX_RADIUS)
        .take_while(|&radius| total >= growth_for_radius(radius))
        .count() as u32
}

/// The growth still needed for the pile's next step, or `None` at the cap.
pub fn scrap_to_next_step(total: u32) -> Option<u32> {
    let radius = pile_radius(total);
    (radius < PILE_MAX_RADIUS).then(|| growth_for_radius(radius + 1) - total)
}

/// Compute which grid cells fall within the pile's circular footprint.
pub fn compute_pile_cells(center: UVec3, radius: f32, width: u32, height: u32) -> HashSet<UVec3> {
    let mut cells = HashSet::new();
    let cx = center.x as f32;
    let cy = center.y as f32;
    let r2 = radius * radius;

    let min_x = (cx - radius).floor().max(0.0) as u32;
    let max_x = ((cx + radius).ceil() as u32).min(width.saturating_sub(1));
    let min_y = (cy - radius).floor().max(0.0) as u32;
    let max_y = ((cy + radius).ceil() as u32).min(height.saturating_sub(1));

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            if dx * dx + dy * dy <= r2 {
                cells.insert(UVec3::new(x, y, 0));
            }
        }
    }
    cells
}

/// The cells a pile of `radius` tiles takes at its next step: the ring
/// between `radius` and `radius + 1`. Empty at `PILE_MAX_RADIUS`.
pub fn next_step_cells(center: UVec3, radius: u32, width: u32, height: u32) -> HashSet<UVec3> {
    if radius >= PILE_MAX_RADIUS {
        return HashSet::new();
    }
    let pile = compute_pile_cells(center, radius as f32, width, height);
    compute_pile_cells(center, (radius + 1) as f32, width, height)
        .into_iter()
        .filter(|cell| !pile.contains(cell))
        .collect()
}

/// Whether the pile grows, and shows its next step, in this mode and
/// phase: at any time in Endless, which never leaves Defending, and in
/// Classic only during Building, so the maze never changes under a wave.
pub fn pile_grows_in(mode: GameMode, phase: Option<&PlayPhase>) -> bool {
    match mode {
        GameMode::Endless => true,
        GameMode::Classic => phase == Some(&PlayPhase::Building),
    }
}

/// Run condition: [`pile_grows_in`] for the current mode and phase.
pub fn pile_can_grow(mode: Res<GameMode>, phase: Option<Res<State<PlayPhase>>>) -> bool {
    pile_grows_in(*mode, phase.as_deref().map(State::get))
}

/// Grow the pile to the radius its growth total has reached, and trigger
/// [`PileGrew`] with the cells it took. The pile never shrinks. Runs while
/// [`pile_can_grow`].
pub fn update_pile_state(
    mut commands: Commands,
    growth: Res<PileGrowth>,
    mut pile_state: ResMut<PileState>,
    config: Res<GridConfig>,
) {
    let radius = pile_radius(growth.total).max(pile_state.radius);
    if radius == pile_state.radius && !pile_state.cells.is_empty() {
        return;
    }

    let cells = compute_pile_cells(
        pile_state.center,
        radius as f32,
        config.width,
        config.height,
    );
    let taken: Vec<UVec3> = cells.difference(&pile_state.cells).copied().collect();
    pile_state.cells = cells;
    pile_state.radius = radius;
    if !taken.is_empty() {
        commands.trigger(PileGrew { cells: taken });
    }
}

/// Sync the colors of grid cells to the pile. Pile cells get the
/// `PileCell` marker and `PILE_COLOR`. While the pile can grow, the cells
/// of its next step get `PILE_PREVIEW_COLOR`. Other cells are paper.
pub fn update_pile_visuals(
    mut commands: Commands,
    pile_state: Res<PileState>,
    config: Res<GridConfig>,
    mode: Res<GameMode>,
    phase: Option<Res<State<PlayPhase>>>,
    mut cells: Query<
        (Entity, &GridCell, &mut Sprite, Has<PileCell>),
        (Without<Tower>, Without<Terrain>),
    >,
) {
    let phase_changed = phase.as_ref().is_some_and(|phase| phase.is_changed());
    if !pile_state.is_changed() && !mode.is_changed() && !phase_changed {
        return;
    }

    let next_step = if pile_grows_in(*mode, phase.as_deref().map(State::get)) {
        next_step_cells(
            pile_state.center,
            pile_state.radius,
            config.width,
            config.height,
        )
    } else {
        HashSet::new()
    };

    for (entity, grid_cell, mut sprite, is_pile) in &mut cells {
        if grid_cell.coord.x < 0 || grid_cell.coord.y < 0 {
            debug_assert!(false, "negative grid coord: {:?}", grid_cell.coord);
            continue;
        }
        let coord = UVec3::new(grid_cell.coord.x as u32, grid_cell.coord.y as u32, 0);
        let in_pile = pile_state.cells.contains(&coord);

        if in_pile && !is_pile {
            commands.entity(entity).insert(PileCell);
        } else if !in_pile && is_pile {
            commands.entity(entity).remove::<PileCell>();
        }

        let color = if in_pile {
            PILE_COLOR
        } else if next_step.contains(&coord) {
            PILE_PREVIEW_COLOR
        } else {
            PAPER_COLOR
        };
        if sprite.color != color {
            sprite.color = color;
        }
    }
}

/// Find the nearest pile cell to a given position.
pub fn nearest_pile_cell(pos: UVec3, pile_state: &PileState) -> UVec3 {
    pile_state
        .cells
        .iter()
        .min_by_key(|c| {
            let dx = c.x as i32 - pos.x as i32;
            let dy = c.y as i32 - pos.y as i32;
            (dx * dx + dy * dy) as u32
        })
        .copied()
        .unwrap_or(pile_state.center)
}

/// Find the nearest edge cell to a given position.
pub fn nearest_edge_cell(pos: UVec3, edge_cells: &[UVec3]) -> UVec3 {
    edge_cells
        .iter()
        .min_by_key(|c| {
            let dx = c.x as i32 - pos.x as i32;
            let dy = c.y as i32 - pos.y as i32;
            (dx * dx + dy * dy) as u32
        })
        .copied()
        .unwrap_or(pos)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // -----------------------------------------------------------------------
    // Growth rule: pile_radius, growth_for_radius, scrap_to_next_step
    // -----------------------------------------------------------------------

    #[test]
    fn pile_radius_zero_scrap_returns_zero() {
        assert_eq!(pile_radius(0), 0);
    }

    #[test]
    fn pile_radius_steps_at_943_3770_and_8483() {
        assert_eq!(SCRAP_PER_TILE, 300.0, "the steps below assume 300");
        for (radius, total) in [(1, 943), (2, 3_770), (3, 8_483)] {
            assert_eq!(growth_for_radius(radius), total, "step {radius}");
            assert_eq!(pile_radius(total), radius, "at {total}");
            assert_eq!(pile_radius(total - 1), radius - 1, "just below {total}");
        }
    }

    #[test]
    fn pile_radius_never_exceeds_the_terrain_buffer() {
        for total in [8_483, 50_000, 1_000_000, u32::MAX] {
            let radius = pile_radius(total);
            assert_eq!(radius, PILE_MAX_RADIUS, "at {total}");
            assert!(radius as i32 <= PILE_BUFFER_RADIUS, "at {total}");
        }
    }

    /// Terrain is never generated in the square of `PILE_BUFFER_RADIUS`
    /// around the center, so a pile inside it never covers terrain. Raising
    /// `PILE_MAX_RADIUS` past the buffer fails here.
    #[test]
    fn largest_pile_fits_in_the_terrain_buffer() {
        let center = UVec3::new(20, 16, 0);
        let radius = pile_radius(u32::MAX);
        for cell in compute_pile_cells(center, radius as f32, 40, 32) {
            let dx = (cell.x as i32 - center.x as i32).abs();
            let dy = (cell.y as i32 - center.y as i32).abs();
            assert!(
                dx <= PILE_BUFFER_RADIUS && dy <= PILE_BUFFER_RADIUS,
                "{cell} is outside the terrain buffer: raise PILE_BUFFER_RADIUS with PILE_MAX_RADIUS"
            );
        }
    }

    #[test]
    fn pile_radius_monotonically_increasing() {
        let values: Vec<u32> = vec![0, 10, 100, 500, 1000, 5000, 50000];
        let radii: Vec<u32> = values.iter().map(|&s| pile_radius(s)).collect();
        for w in radii.windows(2) {
            assert!(w[1] >= w[0], "radius should increase: {} >= {}", w[1], w[0]);
        }
    }

    #[test]
    fn scrap_to_next_step_counts_to_the_next_threshold() {
        assert_eq!(scrap_to_next_step(0), Some(943));
        assert_eq!(scrap_to_next_step(STARTING_SCRAP), Some(943 - 250));
        assert_eq!(scrap_to_next_step(ENDLESS_STARTING_SCRAP), Some(543));
        assert_eq!(scrap_to_next_step(942), Some(1));
        assert_eq!(scrap_to_next_step(943), Some(3_770 - 943));
        assert_eq!(scrap_to_next_step(8_482), Some(1));
    }

    #[test]
    fn scrap_to_next_step_is_none_at_the_cap() {
        assert_eq!(scrap_to_next_step(8_483), None);
        assert_eq!(scrap_to_next_step(u32::MAX), None);
    }

    // -----------------------------------------------------------------------
    // next_step_cells
    // -----------------------------------------------------------------------

    #[test]
    fn next_step_cells_is_the_ring_of_the_next_radius() {
        let center = UVec3::new(20, 16, 0);
        // Circles of radius 0, 1, 2, 3 hold 1, 5, 13 and 29 cells.
        for (radius, ring) in [(0, 4), (1, 8), (2, 16)] {
            let next = next_step_cells(center, radius, 40, 32);
            assert_eq!(next.len(), ring, "ring after radius {radius}");
            let pile = compute_pile_cells(center, radius as f32, 40, 32);
            assert!(next.is_disjoint(&pile), "ring after radius {radius}");
            let grown = compute_pile_cells(center, (radius + 1) as f32, 40, 32);
            assert!(next.is_subset(&grown), "ring after radius {radius}");
        }
    }

    #[test]
    fn next_step_cells_is_empty_at_the_cap() {
        let next = next_step_cells(UVec3::new(20, 16, 0), PILE_MAX_RADIUS, 40, 32);
        assert!(next.is_empty());
    }

    // -----------------------------------------------------------------------
    // pile_grows_in
    // -----------------------------------------------------------------------

    #[test]
    fn classic_pile_grows_only_in_building() {
        let classic = GameMode::Classic;
        assert!(pile_grows_in(classic, Some(&PlayPhase::Building)));
        assert!(!pile_grows_in(classic, Some(&PlayPhase::Defending)));
        assert!(!pile_grows_in(classic, None));
    }

    #[test]
    fn endless_pile_grows_at_any_time() {
        let endless = GameMode::Endless;
        assert!(pile_grows_in(endless, Some(&PlayPhase::Building)));
        assert!(pile_grows_in(endless, Some(&PlayPhase::Defending)));
        assert!(pile_grows_in(endless, None));
    }

    // -----------------------------------------------------------------------
    // compute_pile_cells
    // -----------------------------------------------------------------------

    #[test]
    fn compute_pile_cells_radius_zero_returns_center_only() {
        // Radius 0 still includes the center cell itself (0*0 + 0*0 <= 0)
        let cells = compute_pile_cells(UVec3::new(5, 5, 0), 0.0, 10, 10);
        assert_eq!(cells.len(), 1);
        assert!(cells.contains(&UVec3::new(5, 5, 0)));
    }

    #[test]
    fn compute_pile_cells_small_radius_returns_center() {
        let cells = compute_pile_cells(UVec3::new(5, 5, 0), 0.5, 10, 10);
        assert!(cells.contains(&UVec3::new(5, 5, 0)));
        assert_eq!(cells.len(), 1);
    }

    #[test]
    fn compute_pile_cells_grows_with_radius() {
        let small = compute_pile_cells(UVec3::new(10, 10, 0), 1.0, 20, 20);
        let large = compute_pile_cells(UVec3::new(10, 10, 0), 3.0, 20, 20);
        assert!(large.len() > small.len());
    }

    #[test]
    fn compute_pile_cells_clamps_at_grid_boundaries() {
        // Center at corner — cells should not go negative
        let cells = compute_pile_cells(UVec3::new(0, 0, 0), 3.0, 10, 10);
        for cell in &cells {
            assert!(cell.x < 10);
            assert!(cell.y < 10);
        }
    }

    #[test]
    fn compute_pile_cells_all_within_bounds() {
        let cells = compute_pile_cells(UVec3::new(5, 5, 0), 4.0, 8, 8);
        for cell in &cells {
            assert!(cell.x < 8, "x={} out of bounds", cell.x);
            assert!(cell.y < 8, "y={} out of bounds", cell.y);
        }
    }

    // -----------------------------------------------------------------------
    // nearest_pile_cell
    // -----------------------------------------------------------------------

    #[test]
    fn nearest_pile_cell_returns_closest() {
        let mut cells = HashSet::new();
        cells.insert(UVec3::new(0, 0, 0));
        cells.insert(UVec3::new(10, 10, 0));
        cells.insert(UVec3::new(5, 5, 0));
        let state = PileState {
            cells,
            center: UVec3::new(5, 5, 0),
            radius: 5,
        };
        let result = nearest_pile_cell(UVec3::new(4, 4, 0), &state);
        assert_eq!(result, UVec3::new(5, 5, 0));
    }

    #[test]
    fn nearest_pile_cell_empty_returns_center() {
        let state = PileState {
            cells: HashSet::new(),
            center: UVec3::new(20, 16, 0),
            radius: 0,
        };
        let result = nearest_pile_cell(UVec3::new(0, 0, 0), &state);
        assert_eq!(result, UVec3::new(20, 16, 0));
    }

    // -----------------------------------------------------------------------
    // nearest_edge_cell
    // -----------------------------------------------------------------------

    #[test]
    fn nearest_edge_cell_returns_closest() {
        let edges = vec![
            UVec3::new(0, 0, 0),
            UVec3::new(39, 0, 0),
            UVec3::new(0, 31, 0),
        ];
        let result = nearest_edge_cell(UVec3::new(38, 1, 0), &edges);
        assert_eq!(result, UVec3::new(39, 0, 0));
    }

    #[test]
    fn nearest_edge_cell_empty_returns_pos() {
        let result = nearest_edge_cell(UVec3::new(5, 5, 0), &[]);
        assert_eq!(result, UVec3::new(5, 5, 0));
    }
}

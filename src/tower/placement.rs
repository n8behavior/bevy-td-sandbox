use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_northstar::prelude::*;

use crate::common::constants::*;
use crate::common::shapes::Shape;
use crate::enemy::components::SpawnAnimation;
use crate::grid::components::GridCell;
use crate::grid::systems::{grid_to_world_cfg, world_to_grid};
use crate::pathfinding::GridChanged;
use crate::pile::events::PileGrew;
use crate::pile::resources::{PileScrap, PileState};
use crate::pile::spending::Spending;
use crate::records::{TowerPlaced, TowerSold};
use crate::save::restore::PendingLoad;
use crate::states::GameState;
use crate::stats::resources::RunStats;

use crate::terrain::components::Terrain;

use super::components::*;
use super::tuning::TowerTypeRules;
use super::upgrade::InspectedTower;

/// Tracks the currently selected tower blueprint index and placing entity.
#[derive(Resource, Default)]
pub struct SelectedTower {
    pub index: Option<usize>,
    pub entity: Option<Entity>,
}

// ---------------------------------------------------------------------------
// Placement validation helpers
// ---------------------------------------------------------------------------

/// Whether a grid cell passes all basic placement checks (no tower, no terrain,
/// not part of the pile, and affordable).
pub(crate) fn is_cell_buildable(
    occupied: bool,
    is_terrain: bool,
    is_pile: bool,
    can_afford: bool,
) -> bool {
    !occupied && !is_terrain && !is_pile && can_afford
}

/// Whether placing an impassable tower at `cell` would sever all edge→center
/// paths. Temporarily mutates the grid and reverts; grid state is restored on
/// return.
pub fn would_block_all_paths(
    grid: &mut OrdinalGrid,
    cell: UVec3,
    center: UVec3,
    edge_midpoints: &[UVec3],
) -> bool {
    let old_nav = grid.nav(cell);
    grid.set_nav(cell, Nav::Impassable);
    grid.build();

    let blocked = edge_midpoints.iter().any(|edge| {
        grid.pathfind(&mut PathfindArgs::new(*edge, center).astar())
            .is_none()
    });

    // Revert tentative change.
    if let Some(old) = old_nav {
        grid.set_nav(cell, old);
    } else {
        grid.set_nav(cell, Nav::Passable(1));
    }
    grid.build();

    blocked
}

/// Select a tower type by pressing its registered key. Spawns its preview.
pub fn handle_tower_selection(
    mut commands: Commands,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut selected: ResMut<SelectedTower>,
    registry: Res<TowerRegistry>,
    mut inspected: ResMut<InspectedTower>,
) {
    // Check for Escape — deselect.
    if keyboard.just_pressed(KeyCode::Escape) {
        if let Some(entity) = selected.entity.take() {
            commands.entity(entity).despawn();
        }
        selected.index = None;
        return;
    }

    // Check for tower key presses.
    let mut new_index = None;
    for (i, blueprint) in registry.blueprints.iter().enumerate() {
        if keyboard.just_pressed(blueprint.key) {
            new_index = Some(i);
            break;
        }
    }

    let Some(idx) = new_index else { return };

    // If already selecting this type, do nothing.
    if selected.index == Some(idx) {
        return;
    }

    // Clear inspection when entering placement mode.
    inspected.0 = None;

    // Despawn old placing entity.
    if let Some(entity) = selected.entity.take() {
        commands.entity(entity).despawn();
    }

    selected.index = Some(idx);
    selected.entity = Some(spawn_preview(&mut commands, &registry.blueprints[idx]));
}

/// Spawns the placement preview of `blueprint`: a see-through tower, hidden
/// until `update_placing_tower` moves it to the cursor. A click places the
/// preview itself, so the tower keeps the values that `spawn_fn` gave it.
/// A load places one too, for each saved tower ([`PlaceTower`]).
pub fn spawn_preview(commands: &mut Commands, blueprint: &TowerBlueprint) -> Entity {
    let mut preview = commands.spawn((
        Tower,
        TowerState::Placing,
        PlacementValid(false),
        Visibility::Hidden,
        Sprite::from_color(
            blueprint.color.with_alpha(0.5),
            Vec2::splat(TILE_SIZE - 2.0),
        ),
        blueprint.shape,
        Transform::from_translation(Vec3::new(0.0, 0.0, 2.0)),
    ));
    (blueprint.spawn_fn)(&mut preview);
    preview.id()
}

/// Move the placing tower to the cursor and compute placement validity.
pub fn update_placing_tower(
    mut placing: Query<
        (
            Entity,
            &mut Transform,
            &mut PlacementValid,
            &mut Visibility,
            Option<&BlocksNav>,
            &TowerState,
        ),
        With<Tower>,
    >,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    existing_towers: Query<(&GridCell, &TowerState), With<Tower>>,
    terrain_cells: Query<&GridCell, With<Terrain>>,
    mut grid_query: Query<&mut OrdinalGrid>,
    pile_state: Res<PileState>,
    pile_scrap: Res<PileScrap>,
    spending: Spending,
    selected: Res<SelectedTower>,
    registry: Res<TowerRegistry>,
    config: Res<GridConfig>,
) {
    let Ok((_, mut transform, mut valid, mut vis, blocks_nav, tower_state)) = placing.single_mut()
    else {
        return;
    };

    if *tower_state != TowerState::Placing {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Ok((camera, cam_transform)) = cameras.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(cam_transform, cursor_pos) else {
        return;
    };

    let Some(grid_pos) = world_to_grid(world_pos, &config) else {
        valid.0 = false;
        return;
    };

    let cell_uvec = UVec3::new(grid_pos.x as u32, grid_pos.y as u32, 0);
    let snap_pos = grid_to_world_cfg(cell_uvec, &config);
    transform.translation = snap_pos.extend(2.0);
    *vis = Visibility::Inherited;

    // Look up cost from registry.
    let cost = selected
        .index
        .and_then(|i| registry.blueprints.get(i))
        .map(|b| b.cost)
        .unwrap_or(u32::MAX);

    let occupied = existing_towers
        .iter()
        .any(|(c, s)| s.is_placed() && c.coord == grid_pos);
    let is_terrain = terrain_cells.iter().any(|c| c.coord == grid_pos);
    let is_pile = pile_state.cells.contains(&cell_uvec);
    let can_afford = spending.can_afford(&pile_scrap, cost);

    let mut is_valid = is_cell_buildable(occupied, is_terrain, is_pile, can_afford);

    // Path validation for BlocksNav towers.
    if is_valid
        && blocks_nav.is_some()
        && let Ok(mut grid) = grid_query.single_mut()
    {
        let edge_midpoints = [
            UVec3::new(0, config.height / 2, 0),
            UVec3::new(config.width - 1, config.height / 2, 0),
            UVec3::new(config.width / 2, 0, 0),
            UVec3::new(config.width / 2, config.height - 1, 0),
        ];

        if would_block_all_paths(&mut grid, cell_uvec, pile_state.center, &edge_midpoints) {
            is_valid = false;
        }
    }

    valid.0 = is_valid;
}

/// Tint the placing tower green (valid) or red (invalid).
pub fn tint_placing_tower(
    mut placing: Query<(&mut Sprite, &PlacementValid, &TowerState), With<Tower>>,
    selected: Res<SelectedTower>,
    registry: Res<TowerRegistry>,
) {
    let Ok((mut sprite, valid, tower_state)) = placing.single_mut() else {
        return;
    };

    if *tower_state != TowerState::Placing {
        return;
    }

    let base_color = selected
        .index
        .and_then(|i| registry.blueprints.get(i))
        .map(|b| b.color)
        .unwrap_or(Color::WHITE);

    if valid.0 {
        sprite.color = base_color.with_alpha(0.6);
    } else {
        sprite.color = Color::srgba(0.9, 0.3, 0.3, 0.5);
    }
}

/// What turns the preview of a blueprint into a placed tower on its cell.
/// A placement (`confirm_tower_placement`) and a load
/// (`crate::save::restore`) share it, as an entity command on the
/// preview. It blocks the nav cell of a `BlocksNav` tower, makes the tower
/// `Active` and visible on its cell (a load's preview never followed the
/// cursor), despawns its range ring, and inserts its `GridCell`, `TowerId`
/// and `TowerCost`. It spends nothing, counts nothing in `RunStats`,
/// writes no record and triggers no `GridChanged`: a placement does those
/// around it, and a load doesn't.
pub struct PlaceTower {
    id: TowerId,
    /// The `TowerCost` it starts with: the blueprint's cost for a placement,
    /// the saved one for a load.
    cost: u32,
    color: Color,
    shape: Shape,
}

impl PlaceTower {
    /// Places a tower of `blueprint` with the `TowerId` `id`, on its cell,
    /// with the `TowerCost` `cost`.
    pub fn new(blueprint: &TowerBlueprint, id: TowerId, cost: u32) -> Self {
        Self {
            id,
            cost,
            color: blueprint.color,
            shape: blueprint.shape,
        }
    }
}

impl EntityCommand for PlaceTower {
    type Out = ();

    fn apply(self, mut tower: EntityWorldMut) {
        let cell = self.id.cell.as_uvec2().extend(0);
        let position = grid_to_world_cfg(cell, tower.resource::<GridConfig>());
        let blocks_nav = tower.contains::<BlocksNav>();
        let children: Vec<Entity> = tower
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        tower.world_scope(|world| {
            if blocks_nav && let Ok(mut grid) = world.query::<&mut OrdinalGrid>().single_mut(world)
            {
                grid.set_nav(cell, Nav::Impassable);
                grid.build();
            }
            for child in children {
                if world.get::<RangeRing>(child).is_some() {
                    world.despawn(child);
                }
            }
        });
        tower.remove::<PlacementValid>().insert((
            TowerState::Active,
            GridCell {
                coord: self.id.cell,
            },
            self.id,
            TowerCost(self.cost),
            // A new Sprite has no image: insert the shape again with it.
            Sprite::from_color(self.color, Vec2::splat(TILE_SIZE - 2.0)),
            self.shape,
            Transform::from_translation(position.extend(0.5)).with_scale(Vec3::ZERO),
            Visibility::Inherited,
            SpawnAnimation {
                timer: Timer::from_seconds(0.2, TimerMode::Once),
            },
            DespawnOnExit(GameState::Playing),
        ));
    }
}

/// On left-click, commit the selected preview to the grid ([`PlaceTower`]),
/// spend its cost, and write a `TowerPlaced` record with its new `TowerId`.
pub fn confirm_tower_placement(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    placing: Query<(&Transform, &PlacementValid, &TowerState), With<Tower>>,
    mut pile_scrap: ResMut<PileScrap>,
    spending: Spending,
    mut selected: ResMut<SelectedTower>,
    registry: Res<TowerRegistry>,
    config: Res<GridConfig>,
    mut serials: ResMut<TowerSerials>,
    mut stats: Option<ResMut<RunStats>>,
    mut records: MessageWriter<TowerPlaced>,
) {
    if !mouse.just_pressed(MouseButton::Left) {
        return;
    }

    let Some(entity) = selected.entity else {
        return;
    };
    let Ok((transform, valid, tower_state)) = placing.get(entity) else {
        return;
    };

    if *tower_state != TowerState::Placing {
        return;
    }

    if !valid.0 {
        return;
    }

    let Some(idx) = selected.index else { return };
    let Some(blueprint) = registry.blueprints.get(idx) else {
        return;
    };

    // The preview's validity already includes this check; the spend repeats
    // it so that no placement can break the rule.
    if !spending.can_afford(&pile_scrap, blueprint.cost) {
        return;
    }

    let world_pos = transform.translation.truncate();
    let Some(grid_pos) = world_to_grid(world_pos, &config) else {
        return;
    };

    // Deduct cost.
    pile_scrap.amount -= blueprint.cost;

    if let Some(stats) = stats.as_mut() {
        stats.towers_placed += 1;
        stats.scrap_spent += blueprint.cost;
    }

    let id = TowerId {
        kind: blueprint.name,
        serial: serials.next(blueprint.name),
        cell: grid_pos,
    };
    records.write(TowerPlaced {
        tower: id,
        cost: blueprint.cost,
    });
    commands
        .entity(entity)
        .queue(PlaceTower::new(blueprint, id, blueprint.cost));

    debug!("tower placed at ({}, {})", grid_pos.x, grid_pos.y);
    commands.trigger(GridChanged);

    // A new preview for continued placement.
    selected.entity = Some(spawn_preview(&mut commands, blueprint));
}

/// Restart `TowerId` serials from 1 when a run starts, or from the saved
/// serials when it is a load.
pub fn reset_tower_serials(mut serials: ResMut<TowerSerials>, load: Option<Res<PendingLoad>>) {
    *serials = load.map_or_else(TowerSerials::default, |load| load.serials.clone());
}

// ---------------------------------------------------------------------------
// Sell towers
// ---------------------------------------------------------------------------

/// Color of the floating refund over a sold tower.
pub const SELL_TEXT_COLOR: Color = Color::srgb(0.9, 0.8, 0.2);

/// Floating text that rises and fades after selling or upgrading a tower.
#[derive(Component)]
pub struct SellText {
    pub timer: Timer,
}

/// Spawn a floating `text` at `pos`, after a sale, an upgrade or a repair.
/// `animate_sell_text` fades it in every phase of `Playing`; one alive when
/// the run ends goes with it.
pub fn spawn_float_text(commands: &mut Commands, text: String, color: Color, pos: Vec2) {
    commands.spawn((
        Text2d::new(text),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(color),
        Transform::from_translation(pos.extend(10.0)),
        SellText {
            timer: Timer::from_seconds(0.8, TimerMode::Once),
        },
        DespawnOnExit(GameState::Playing),
    ));
}

/// What selling a tower takes. Right-click sales ([`sell_tower`]) and the
/// pile growing over a tower ([`sell_towers_under_pile`]) both sell with it.
#[derive(SystemParam)]
pub struct TowerSales<'w, 's> {
    commands: Commands<'w, 's>,
    towers: Query<
        'w,
        's,
        (
            &'static GridCell,
            &'static TowerCost,
            Has<BlocksNav>,
            &'static TowerState,
            &'static TowerId,
            Option<&'static TowerName>,
        ),
        With<Tower>,
    >,
    grid: Query<'w, 's, &'static mut OrdinalGrid>,
    pile_scrap: ResMut<'w, PileScrap>,
    inspected: ResMut<'w, InspectedTower>,
    stats: Option<ResMut<'w, RunStats>>,
    config: Res<'w, GridConfig>,
    records: MessageWriter<'w, TowerSold>,
    rules: Res<'w, TowerTypeRules>,
}

impl TowerSales<'_, '_> {
    /// Sell a placed tower for `TowerRules::sell_refund_percent` (of its
    /// type) of its `TowerCost`: refund the wallet, write a `TowerSold`
    /// record with its `TowerId`, make its cell passable again if it
    /// blocked paths, stop
    /// inspecting it, despawn it, trigger `GridChanged`, and float the
    /// refund over its cell. Does nothing for an entity that is not a
    /// placed tower.
    pub fn sell(&mut self, tower: Entity) {
        let Ok((cell, cost, blocks_nav, state, id, name)) = self.towers.get(tower) else {
            return;
        };
        if !state.is_placed() {
            return;
        }
        let grid_pos = cell.coord;

        let refund = super::upgrade::sell_refund(self.rules.of_tower(name), cost.0);
        self.pile_scrap.amount += refund;
        self.records.write(TowerSold { tower: *id, refund });

        if let Some(stats) = self.stats.as_mut() {
            stats.towers_sold += 1;
            stats.scrap_refunded += refund;
        }

        let cell_uvec = UVec3::new(grid_pos.x as u32, grid_pos.y as u32, 0);
        let tower_world_pos = grid_to_world_cfg(cell_uvec, &self.config);

        // Restore nav grid if this tower blocked pathing.
        if blocks_nav && let Ok(mut grid) = self.grid.single_mut() {
            grid.set_nav(cell_uvec, Nav::Passable(1));
            grid.build();
        }

        // Clear inspection if this was the inspected tower.
        if self.inspected.0 == Some(tower) {
            self.inspected.0 = None;
        }

        debug!("tower sold at ({}, {})", grid_pos.x, grid_pos.y);
        self.commands.entity(tower).despawn();
        self.commands.trigger(GridChanged);

        spawn_float_text(
            &mut self.commands,
            format!("+{refund}"),
            SELL_TEXT_COLOR,
            tower_world_pos,
        );
    }
}

/// Right-click a placed tower to sell it for 60% of its original cost.
pub fn sell_tower(
    mouse: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    cameras: Query<(&Camera, &GlobalTransform)>,
    towers: Query<(Entity, &GridCell, &TowerState), With<Tower>>,
    config: Res<GridConfig>,
    mut sales: TowerSales,
) {
    if !mouse.just_pressed(MouseButton::Right) {
        return;
    }

    let Ok(window) = windows.single() else { return };
    let Ok((camera, cam_transform)) = cameras.single() else {
        return;
    };
    let Some(cursor_pos) = window.cursor_position() else {
        return;
    };
    let Ok(world_pos) = camera.viewport_to_world_2d(cam_transform, cursor_pos) else {
        return;
    };
    let Some(grid_pos) = world_to_grid(world_pos, &config) else {
        return;
    };

    // Find a placed tower at this grid cell.
    let Some((entity, _, _)) = towers
        .iter()
        .find(|(_, gc, s)| s.is_placed() && gc.coord == grid_pos)
    else {
        return;
    };

    sales.sell(entity);
}

/// When the pile grows over placed towers (active or rubble), sell them for
/// the normal refund.
pub fn sell_towers_under_pile(
    grew: On<PileGrew>,
    towers: Query<(Entity, &GridCell), With<Tower>>,
    mut sales: TowerSales,
) {
    for (entity, cell) in &towers {
        if grew.cells.contains(&cell.coord.as_uvec2().extend(0)) {
            sales.sell(entity);
        }
    }
}

/// Animate the floating texts: rise upward, fade out in the color each one
/// spawned with, then despawn.
pub fn animate_sell_text(
    mut commands: Commands,
    time: Res<Time>,
    mut query: Query<(Entity, &mut Transform, &mut TextColor, &mut SellText)>,
) {
    for (entity, mut transform, mut color, mut sell) in &mut query {
        sell.timer.tick(time.delta());
        let progress = sell.timer.elapsed_secs() / sell.timer.duration().as_secs_f32();

        // Rise upward.
        transform.translation.y += 30.0 * time.delta_secs();

        // Fade out.
        color.0.set_alpha(1.0 - progress);

        if sell.timer.is_finished() {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // -- is_cell_buildable --

    #[test]
    fn buildable_all_clear() {
        assert!(is_cell_buildable(false, false, false, true));
    }

    #[test]
    fn buildable_occupied() {
        assert!(!is_cell_buildable(true, false, false, true));
    }

    #[test]
    fn buildable_terrain() {
        assert!(!is_cell_buildable(false, true, false, true));
    }

    #[test]
    fn buildable_pile() {
        assert!(!is_cell_buildable(false, false, true, true));
    }

    #[test]
    fn buildable_cannot_afford() {
        assert!(!is_cell_buildable(false, false, false, false));
    }

    // -- would_block_all_paths --

    #[test]
    fn open_grid_not_blocked() {
        let settings = bevy_northstar::prelude::GridSettingsBuilder::new_2d(16, 16)
            .chunk_size(8)
            .build();
        let mut grid = OrdinalGrid::new(&settings);
        grid.build();

        let center = UVec3::new(8, 8, 0);
        let edges = [
            UVec3::new(0, 8, 0),
            UVec3::new(15, 8, 0),
            UVec3::new(8, 0, 0),
            UVec3::new(8, 15, 0),
        ];
        assert!(!would_block_all_paths(
            &mut grid,
            UVec3::new(4, 4, 0),
            center,
            &edges
        ));
    }

    #[test]
    fn chokepoint_blocked() {
        let settings = bevy_northstar::prelude::GridSettingsBuilder::new_2d(16, 16)
            .chunk_size(8)
            .build();
        let mut grid = OrdinalGrid::new(&settings);

        // Create a wall across the grid leaving only cell (8, 8) open.
        for x in 0..16 {
            if x != 8 {
                grid.set_nav(UVec3::new(x, 8, 0), Nav::Impassable);
            }
        }
        // Also block diagonals around the gap.
        for x in 0..16 {
            if x != 8 {
                grid.set_nav(UVec3::new(x, 7, 0), Nav::Impassable);
                grid.set_nav(UVec3::new(x, 9, 0), Nav::Impassable);
            }
        }
        grid.build();

        let center = UVec3::new(8, 4, 0);
        let edges = [UVec3::new(8, 15, 0)];
        // Blocking the only gap should block all paths.
        assert!(would_block_all_paths(
            &mut grid,
            UVec3::new(8, 8, 0),
            center,
            &edges
        ));
    }

    #[test]
    fn would_block_reverts_grid() {
        let settings = bevy_northstar::prelude::GridSettingsBuilder::new_2d(16, 16)
            .chunk_size(8)
            .build();
        let mut grid = OrdinalGrid::new(&settings);
        grid.build();

        let cell = UVec3::new(4, 4, 0);
        let nav_before = grid.nav(cell);

        let center = UVec3::new(8, 8, 0);
        let edges = [UVec3::new(0, 8, 0)];
        let _ = would_block_all_paths(&mut grid, cell, center, &edges);

        assert_eq!(grid.nav(cell), nav_before, "grid state should be restored");
    }
}

use bevy::prelude::*;

pub const TILE_SIZE: f32 = 20.0;
pub const MIN_GRID_HEIGHT: u32 = 30;
pub const CHUNK_SIZE: u32 = 8;

pub const STARTING_SCRAP: u32 = 250;
pub const ENDLESS_STARTING_SCRAP: u32 = 400;

pub const SCRAP_DROP_LIFETIME: f32 = 10.0;
/// Scrap drop sprite color (golden yellow).
pub const SCRAP_COLOR: Color = Color::srgb(1.0, 0.85, 0.1);

/// Scrap collection: pull speed for scrap drops (world units/sec).
pub const SCRAP_PULL_SPEED: f32 = 60.0;
/// Scrap Magnet tower: pull speed for enemies (world units/sec at field center).
pub const ENEMY_PULL_SPEED: f32 = 15.0;
/// Distance at which a pulled scrap drop is auto-collected.
pub const MAGNET_COLLECT_RADIUS: f32 = 5.0;
/// Scrap Magnet tower: base engagement range (world units).
pub const SCRAP_MAGNET_RANGE: f32 = 90.0;
/// Pile center collector range (world units).
/// 50% longer than the Scrap Magnet tower so scrap dropped near the pile
/// center is never stranded.
pub const PILE_COLLECTOR_RANGE: f32 = 135.0;
/// Aura color shared by all scrap collectors (blue electromagnetic).
pub const MAGNET_AURA_COLOR: Color = Color::srgba(0.15, 0.35, 0.7, 0.55);

/// Tuning constant: how much of the pile's growth total makes one tile of
/// pile area. Higher = slower growth.
pub const SCRAP_PER_TILE: f32 = 300.0;

/// Largest pile radius in tiles (29 cells). Never more than
/// `PILE_BUFFER_RADIUS`, so the pile never covers terrain.
pub const PILE_MAX_RADIUS: u32 = 3;

#[cfg(not(target_arch = "wasm32"))]
pub const WINDOWED_WIDTH: f32 = 1280.0;
#[cfg(not(target_arch = "wasm32"))]
pub const WINDOWED_HEIGHT: f32 = 720.0;

/// Cell fill — warm sepia paper.
pub const PAPER_COLOR: Color = Color::srgb(0.82, 0.76, 0.66);

/// Fine grid line color (shows through gaps between cells).
pub const GRID_LINE_COLOR: Color = Color::srgb(0.68, 0.62, 0.52);

/// Major grid line color, drawn every MAJOR_GRID_INTERVAL cells.
pub const MAJOR_LINE_COLOR: Color = Color::srgb(0.55, 0.48, 0.38);

/// Major grid line interval in cells.
pub const MAJOR_GRID_INTERVAL: u32 = 5;

/// Gap between cells (fine grid line width in world units).
pub const GRID_LINE_WIDTH: f32 = 1.0;

/// Major grid line thickness in world units.
pub const MAJOR_LINE_WIDTH: f32 = 1.5;

/// Junk pile cell color.
pub const PILE_COLOR: Color = Color::srgb(0.7, 0.55, 0.2);

/// Color of the cells the pile takes at its next growth step.
pub const PILE_PREVIEW_COLOR: Color = Color::srgb(0.78, 0.65, 0.42);

/// Total terrain coverage fraction (~8% of eligible cells).
pub const TERRAIN_COVERAGE: f32 = 0.08;

/// Cluster size range for terrain generation.
pub const TERRAIN_MIN_CLUSTER: u32 = 5;
pub const TERRAIN_MAX_CLUSTER: u32 = 25;

/// Coverage weight per terrain type (sum to 1.0).
pub const RUBBLE_WEIGHT: f32 = 0.45;
pub const PUDDLE_WEIGHT: f32 = 0.30;
pub const RADIOACTIVE_WEIGHT: f32 = 0.25;

/// Terrain base colors.
pub const RUBBLE_COLOR: Color = Color::srgb(0.42, 0.38, 0.32);
pub const PUDDLE_COLOR: Color = Color::srgb(0.25, 0.40, 0.55);
pub const RADIOACTIVE_COLOR: Color = Color::srgb(0.35, 0.55, 0.20);

/// Puddle slow: enemy moves at 70% speed (30% reduction).
pub const PUDDLE_SLOW_FACTOR: f32 = 0.70;

/// Radioactive damage per second.
pub const RADIOACTIVE_DPS: f32 = 8.0;

/// Buffer radius (in tiles) around pile center excluded from terrain generation.
/// At least `PILE_MAX_RADIUS`: raise the two together.
pub const PILE_BUFFER_RADIUS: i32 = 3;

/// Base probability for a frontier cell to join a growing cluster.
pub const CLUSTER_GROWTH_BASE: f32 = 0.85;

/// How much growth probability decays as cluster approaches target size.
/// Effective chance = `CLUSTER_GROWTH_BASE - (current / target) * CLUSTER_GROWTH_DECAY`.
pub const CLUSTER_GROWTH_DECAY: f32 = 0.3;

// ---------------------------------------------------------------------------
// Tower health & degradation
// ---------------------------------------------------------------------------

/// Tower HP = base_cost × this multiplier.
pub const TOWER_HP_COST_MULT: f32 = 3.0;

/// HP tier multipliers (index = tier).
pub const TOWER_HP_TIER_MULT: [f32; 3] = [1.0, 1.4, 2.0];

/// Rubble tower sprite color (dark grey).
pub const RUBBLE_TOWER_COLOR: Color = Color::srgb(0.3, 0.3, 0.3);

/// Repair cost as fraction of base cost (damaged tower → full HP).
pub const REPAIR_COST_FRAC: f32 = 0.3;

/// Repair cost as fraction of base cost (rubble tower → full HP).
pub const REPAIR_RUBBLE_COST_FRAC: f32 = 0.5;

#[derive(Resource)]
pub struct GridConfig {
    pub width: u32,
    pub height: u32,
    pub pixel_scale: u32,
}

impl GridConfig {
    pub fn from_window(screen_w: f32, screen_h: f32) -> Self {
        let pixel_scale = ((screen_h / (MIN_GRID_HEIGHT as f32 * TILE_SIZE)).floor() as u32).max(1);
        let tile_px = TILE_SIZE * pixel_scale as f32;
        // Round down to chunk_size so every cell belongs to a full chunk
        // (bevy_northstar truncates: cells beyond y_chunks*chunk_size are unreachable).
        let width = (screen_w / tile_px).floor() as u32 / CHUNK_SIZE * CHUNK_SIZE;
        let height = (screen_h / tile_px).floor() as u32 / CHUNK_SIZE * CHUNK_SIZE;

        Self {
            width,
            height,
            pixel_scale,
        }
    }

    /// Grid center coordinate.
    pub fn center(&self) -> UVec3 {
        UVec3::new(self.width / 2, self.height / 2, 0)
    }

    /// Whether the cell at (x, y) sits on the grid boundary.
    pub fn is_edge(&self, x: u32, y: u32) -> bool {
        x == 0 || x == self.width - 1 || y == 0 || y == self.height - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_window_produces_chunk_aligned_dimensions() {
        let config = GridConfig::from_window(1280.0, 720.0);
        assert_eq!(config.width % CHUNK_SIZE, 0, "width not chunk-aligned");
        assert_eq!(config.height % CHUNK_SIZE, 0, "height not chunk-aligned");
    }

    #[test]
    fn from_window_minimum_height() {
        // Even a small window should produce at least MIN_GRID_HEIGHT tiles
        // (rounded down to chunk boundary)
        let config = GridConfig::from_window(800.0, 600.0);
        assert!(
            config.height >= MIN_GRID_HEIGHT / CHUNK_SIZE * CHUNK_SIZE,
            "height {} too small",
            config.height
        );
    }

    #[test]
    fn from_window_pixel_scale_at_least_one() {
        let config = GridConfig::from_window(320.0, 240.0);
        assert!(config.pixel_scale >= 1);
    }

    #[test]
    fn center_returns_midpoint() {
        let config = GridConfig {
            width: 40,
            height: 32,
            pixel_scale: 1,
        };
        assert_eq!(config.center(), UVec3::new(20, 16, 0));
    }

    #[test]
    fn is_edge_all_four_edges() {
        let config = GridConfig {
            width: 10,
            height: 8,
            pixel_scale: 1,
        };
        // Left edge (x=0)
        assert!(config.is_edge(0, 4));
        // Right edge (x=width-1)
        assert!(config.is_edge(9, 4));
        // Bottom edge (y=0)
        assert!(config.is_edge(5, 0));
        // Top edge (y=height-1)
        assert!(config.is_edge(5, 7));
    }

    #[test]
    fn is_edge_corners() {
        let config = GridConfig {
            width: 10,
            height: 8,
            pixel_scale: 1,
        };
        assert!(config.is_edge(0, 0));
        assert!(config.is_edge(9, 0));
        assert!(config.is_edge(0, 7));
        assert!(config.is_edge(9, 7));
    }

    #[test]
    fn is_edge_interior() {
        let config = GridConfig {
            width: 10,
            height: 8,
            pixel_scale: 1,
        };
        assert!(!config.is_edge(1, 1));
        assert!(!config.is_edge(5, 4));
        assert!(!config.is_edge(8, 6));
    }

    #[test]
    fn from_window_4k_display() {
        let config = GridConfig::from_window(3840.0, 2160.0);
        assert_eq!(config.width % CHUNK_SIZE, 0);
        assert_eq!(config.height % CHUNK_SIZE, 0);
        assert!(config.pixel_scale >= 2, "4K should have pixel_scale >= 2");
    }

    #[test]
    fn from_window_ultrawide() {
        let config = GridConfig::from_window(3440.0, 1440.0);
        assert_eq!(config.width % CHUNK_SIZE, 0);
        assert_eq!(config.height % CHUNK_SIZE, 0);
        assert!(config.width > config.height);
    }

    #[test]
    fn from_window_dimensions_never_zero() {
        for (w, h) in [
            (640.0, 480.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
            (3840.0, 2160.0),
        ] {
            let config = GridConfig::from_window(w, h);
            assert!(config.width > 0, "width=0 for {w}x{h}");
            assert!(config.height > 0, "height=0 for {w}x{h}");
        }
    }
}

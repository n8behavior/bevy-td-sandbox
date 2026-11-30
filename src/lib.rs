use bevy::asset::AssetMetaCheck;
use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::window::{MonitorSelection, WindowMode};
use bevy_northstar::prelude::*;

pub mod audio;
pub mod camera;
pub mod common;
#[cfg(feature = "dev")]
pub mod dev;
pub mod diagnostics;
pub mod economy;
pub mod endless;
pub mod enemy;
pub mod grid;
pub mod particles;
pub mod pathfinding;
pub mod pile;
pub mod projectile;
pub mod records;
pub mod save;
pub mod shader;
pub mod states;
pub mod stats;
pub mod terrain;
pub mod tower;
pub mod tuning;
pub mod ui;
pub mod wave;

pub mod test_helpers;

use audio::GameAudioPlugin;
use camera::CameraPlugin;
use common::shapes::ShapesPlugin;
use diagnostics::GameDiagnosticsPlugin;
use economy::EconomyPlugin;
use endless::EndlessPlugin;
use enemy::EnemyPlugin;
use grid::GridPlugin;
use particles::ParticlesPlugin;
use pathfinding::PathfindingPlugin;
use pile::PilePlugin;
use projectile::ProjectilePlugin;
use records::RecordsPlugin;
use save::{AutosaveStorePlugin, SavePlugin};
use shader::ShaderPlugin;
use states::{GameMode, GameState};
use stats::StatsPlugin;
use terrain::TerrainPlugin;
use tower::TowerPlugin;
use ui::UIPlugin;
use wave::WavePlugin;

pub fn run() {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Scrap Defence".into(),
                    #[cfg(not(target_arch = "wasm32"))]
                    mode: WindowMode::BorderlessFullscreen(MonitorSelection::Current),
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(ImagePlugin::default_nearest()),
    );
    // Before the game: it loads the autosave as it builds.
    app.add_plugins(AutosaveStorePlugin);
    add_game_plugins(&mut app);
    #[cfg(feature = "dev")]
    app.add_plugins(dev::DevPlugin);
    app.run();
}

/// Adds the game, without dev mode and without the autosave's store
/// (`AutosaveStorePlugin`), to an app that has Bevy's `DefaultPlugins`.
pub fn add_game_plugins(app: &mut App) {
    app.add_plugins(NorthstarPlugin::<OrdinalNeighborhood>::default())
        .init_resource::<GameMode>()
        .init_state::<GameState>()
        .add_sub_state::<states::PlayPhase>()
        .add_plugins((
            ShaderPlugin,
            GameAudioPlugin,
            CameraPlugin,
            GridPlugin,
            PilePlugin,
            TerrainPlugin,
            PathfindingPlugin,
            TowerPlugin,
            EnemyPlugin,
            ProjectilePlugin,
            WavePlugin,
            EndlessPlugin,
            EconomyPlugin,
            StatsPlugin,
            UIPlugin,
        ))
        .add_plugins((
            RecordsPlugin,
            ParticlesPlugin,
            ShapesPlugin,
            GameDiagnosticsPlugin,
            SavePlugin,
        ));
}

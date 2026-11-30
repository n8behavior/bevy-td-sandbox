//! The autosave of a Classic run, and its Load from the main menu (#71).
//!
//! There is one autosave slot, the [`Autosave`] resource. Each time a
//! Classic run enters `PlayPhase::Building`, the first wave included,
//! `write_autosave` puts the run in it ([`run::SavedRun`]). Between waves
//! no enemy, drop or shot is on the field, so that is all a run has. A new
//! Classic run replaces it at its first Building phase, and the end of a
//! Classic run, won or lost, clears it. An Endless run never writes or
//! clears it. A player who quits during a wave loads from the start of
//! that wave.
//!
//! The main menu shows `[L] Load: Wave 5, 340 scrap, 12 towers` while the
//! autosave holds a run, and `L` loads it ([`restore`]).
//!
//! The store is Bevy's `bevy_settings`, which [`AutosaveStorePlugin`] adds
//! to the game's app: `Autosave` is a settings group, in its own file
//! `autosave.toml`. On desktop it is in `{preferences_dir}/{APP_ID}/`; on
//! the web it is the `localStorage` key `{APP_ID}-autosave`. Tests leave
//! the store out and use the resource alone.
//!
//! The file can be edited by hand, so a run is checked before it loads
//! ([`run::SavedRun::load`]). An autosave that can't load is cleared with a
//! warning, as the game starts or when `L` is pressed. bevy_settings reads
//! a file that is not TOML, or a run that does not fit [`run::SavedRun`],
//! as no run.

pub mod restore;
pub mod run;

use bevy::app::{AppExit, OnAppExitSystems};
use bevy::prelude::*;
use bevy::settings::{
    ReflectSettingsGroup, SaveSettings, SaveSettingsSync, SettingsGroup, SettingsPlugin,
};

use crate::states::{GameMode, GameState, PlayPhase};

use restore::{PendingLoad, SaveTracks};
use run::{SaveNames, SavedRun};

/// The game's ID for bevy_settings: its folder on desktop and its
/// `localStorage` key prefix on the web. The same as the Mac bundle's
/// `CFBundleIdentifier` (`deploy/mac/Info.plist`).
pub const APP_ID: &str = "io.github.n8behavior.bevy-td-sandbox";

/// The version of the save format that this build writes and reads. Raise
/// it when the format changes (see [`run`]): an autosave of another
/// version is cleared.
pub const SAVE_VERSION: u32 = 1;

/// The one autosave slot: the Classic run as its last Building phase
/// started, or `None`.
#[derive(Resource, SettingsGroup, Reflect, Default, Clone, Debug, PartialEq)]
#[reflect(Resource, SettingsGroup, Default)]
#[settings_group(group = "autosave", file = "autosave")]
pub struct Autosave {
    /// The [`SAVE_VERSION`] of the build that wrote it. It is 0 when
    /// bevy_settings found no file, or one it could not read.
    pub version: u32,
    /// The run, or `None` when the slot is empty.
    pub run: Option<SavedRun>,
}

impl Autosave {
    /// The autosave with no run.
    pub fn cleared() -> Self {
        Self {
            version: SAVE_VERSION,
            run: None,
        }
    }

    /// The autosave of `run`.
    pub fn of(run: SavedRun) -> Self {
        Self {
            version: SAVE_VERSION,
            run: Some(run),
        }
    }

    /// The load of its run: `Ok(None)` if it has none, and an error that
    /// says why if its run can't load.
    pub fn check(&self, names: &SaveNames) -> Result<Option<PendingLoad>, String> {
        let Some(run) = &self.run else {
            return Ok(None);
        };
        if self.version != SAVE_VERSION {
            return Err(format!(
                "it has version {}, and this build reads version {SAVE_VERSION}",
                self.version
            ));
        }
        run.load(names).map(Some)
    }

    /// The main menu's line for its run, or `None` if it has none: the
    /// wave, the pile's scrap and the towers on the field, rubble included.
    ///
    /// ```
    /// # use bevy_td_sandbox::save::{Autosave, run::SavedRun};
    /// let mut run = SavedRun::default();
    /// run.wave = 4;
    /// run.pile.scrap = 340;
    /// assert_eq!(
    ///     Autosave::of(run).label().as_deref(),
    ///     Some("[L] Load: Wave 5, 340 scrap, 0 towers")
    /// );
    /// assert_eq!(Autosave::cleared().label(), None);
    /// ```
    pub fn label(&self) -> Option<String> {
        let run = self.run.as_ref()?;
        let towers = match run.towers.len() {
            1 => "1 tower".to_string(),
            count => format!("{count} towers"),
        };
        Some(format!(
            "[L] Load: Wave {}, {} scrap, {towers}",
            run.wave + 1,
            run.pile.scrap
        ))
    }
}

/// The checked load of the autosave, or `None` if it has no run, or if it
/// can't load: then it is cleared, with a warning that says why.
fn checked_load(autosave: &mut ResMut<Autosave>, names: &SaveNames) -> Option<PendingLoad> {
    autosave.check(names).unwrap_or_else(|why| {
        warn!("Clearing the autosave, which can't load: {why}");
        autosave.set_if_neq(Autosave::cleared());
        None
    })
}

/// The autosave and the load, without their store.
pub struct SavePlugin;

impl Plugin for SavePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Autosave>()
            .init_resource::<SaveTracks>()
            // The blueprints are registered at `Startup`.
            .add_systems(PostStartup, check_autosave)
            .add_systems(
                OnEnter(GameState::Playing),
                restore::restore_towers
                    .after(crate::grid::systems::spawn_grid_visuals)
                    .after(crate::terrain::systems::generate_terrain)
                    .after(crate::pile::init_pile),
            )
            .add_systems(
                OnEnter(PlayPhase::Building),
                (
                    write_autosave.run_if(resource_equals(GameMode::Classic)),
                    restore::end_load,
                ),
            )
            .add_systems(
                OnEnter(GameState::GameOver),
                clear_autosave.run_if(resource_equals(GameMode::Classic)),
            );
    }
}

/// Keeps the autosave in bevy_settings' store, for the game's app. It
/// registers [`Autosave`] and adds `SettingsPlugin`, which loads the file
/// as it builds, so it goes before the game's plugins. Then it writes the
/// file each time `Autosave` changes, and as the app exits if it changed
/// since.
pub struct AutosaveStorePlugin;

impl Plugin for AutosaveStorePlugin {
    fn build(&self, app: &mut App) {
        // `SettingsPlugin` finds the settings groups in the type registry
        // as it builds.
        app.register_type::<Autosave>()
            .add_plugins(SettingsPlugin::new(APP_ID))
            .add_systems(
                PostUpdate,
                store_autosave.run_if(resource_changed::<Autosave>),
            )
            .add_systems(Last, store_autosave_on_exit.in_set(OnAppExitSystems));
    }
}

/// Writes the changed autosave. bevy_settings writes before the command
/// returns. It runs in the first frame too, and so replaces a file that
/// could not be read, or a run that could not, with the autosave as
/// loaded and checked.
fn store_autosave(mut commands: Commands) {
    commands.queue(SaveSettings::Always);
}

/// As the app exits, writes the autosave if it changed since its last
/// write, as bevy_settings advises.
fn store_autosave_on_exit(mut exits: MessageReader<AppExit>, mut commands: Commands) {
    if exits.read().next().is_some() {
        commands.queue(SaveSettingsSync::IfChanged);
    }
}

/// At startup, clears an autosave that can't load, with a warning that
/// says why. One with no run becomes [`Autosave::cleared`].
fn check_autosave(mut autosave: ResMut<Autosave>, names: SaveNames) {
    if checked_load(&mut autosave, &names).is_none() {
        autosave.set_if_neq(Autosave::cleared());
    }
}

/// On entering the Building phase of a Classic run, the first included,
/// writes the run to the autosave. The wave just played has its record by
/// now (`write_wave_record`, on leaving Defending).
fn write_autosave(world: &mut World) {
    match SavedRun::capture(world) {
        Some(run) => {
            world
                .resource_mut::<Autosave>()
                .set_if_neq(Autosave::of(run));
        }
        None => warn!("No autosave: the run is missing a resource"),
    }
}

/// When a Classic run ends, won or lost, clears the autosave.
fn clear_autosave(mut autosave: ResMut<Autosave>) {
    autosave.set_if_neq(Autosave::cleared());
}

/// Checks the autosave as the player asks to load it, and inserts its
/// [`PendingLoad`] for the run setup. Returns whether a run loads. An
/// autosave that can't load is cleared, with a warning that says why.
pub fn begin_load(
    commands: &mut Commands,
    autosave: &mut ResMut<Autosave>,
    names: &SaveNames,
) -> bool {
    let load = checked_load(autosave, names);
    let loads = load.is_some();
    if let Some(load) = load {
        commands.insert_resource(load);
    }
    loads
}

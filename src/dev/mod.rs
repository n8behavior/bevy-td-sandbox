//! Dev mode: tools for tuning the game, built only with the `dev` feature.
//!
//! Every dev feature lives in this module and hooks into the game from here,
//! with systems and observers on existing components. Each one adds its key
//! to [`keys::DEV_KEYS`] and reports its state through [`DevToggles`].

pub mod indicator;
pub mod keys;
pub mod pathing;

pub use indicator::DevToggles;

use bevy::prelude::*;

pub struct DevPlugin;

impl Plugin for DevPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DevToggles>()
            .add_plugins(pathing::ShowPathingPlugin)
            .add_systems(Startup, indicator::setup_indicator)
            .add_systems(
                Update,
                (
                    indicator::toggle_key_list,
                    indicator::update_indicator.run_if(resource_changed::<DevToggles>),
                )
                    .chain(),
            );
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use bevy::prelude::*;

    use super::DevPlugin;
    use crate::diagnostics::GameDiagnosticsPlugin;
    use crate::test_helpers::test_app;

    /// A headless app with [`DevPlugin`] and keyboard input, after its
    /// first update.
    pub fn dev_app() -> App {
        with_dev(test_app())
    }

    /// Adds keyboard input, [`DevPlugin`], and the [`GameDiagnosticsPlugin`]
    /// that keeps each enemy's `LastStep` as in the game, to `app`, and runs
    /// its first update.
    pub fn with_dev(mut app: App) -> App {
        app.insert_resource(ButtonInput::<KeyCode>::default());
        app.add_plugins((DevPlugin, GameDiagnosticsPlugin));
        app.update();
        app
    }

    /// Presses and releases `key` across one frame.
    pub fn tap(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
    }
}

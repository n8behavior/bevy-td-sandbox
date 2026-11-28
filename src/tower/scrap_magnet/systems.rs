//! Systems specific to the Scrap Magnet tower.

use bevy::prelude::*;

use crate::enemy::components::Enemy;

use super::ScrapMagnet;
use crate::tower::components::{ScrapCollector, Tower, TowerState};
use crate::tower::systems::magnetic_pull;

/// Pull enemies toward dedicated Magnet towers, making them struggle against the field.
/// Only the Magnet tower type (ScrapMagnet) pulls enemies, not all collectors.
/// Each Magnet pulls at its own `pull_speed`, set when it spawned.
pub fn magnetic_pull_enemies(
    magnets: Query<(&Transform, &ScrapMagnet, &ScrapCollector, &TowerState), With<Tower>>,
    mut enemies: Query<&mut Transform, (With<Enemy>, Without<Tower>)>,
    time: Res<Time>,
) {
    for mut enemy_tf in &mut enemies {
        let enemy_pos = enemy_tf.translation.truncate();
        for (mag_tf, magnet, collector, tower_state) in &magnets {
            if !tower_state.is_operational() {
                continue;
            }
            let mag_pos = mag_tf.translation.truncate();
            let dist = mag_pos.distance(enemy_pos);
            if dist <= collector.range && dist > 2.0 {
                let pull = magnetic_pull(
                    enemy_pos,
                    mag_pos,
                    collector.range,
                    magnet.pull_speed,
                    time.delta_secs(),
                );
                enemy_tf.translation += pull.extend(0.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Moves an enemy 30 units from a Magnet with `pull_speed` for one
    /// second, and returns how far it moved toward the Magnet.
    fn pulled_distance(pull_speed: f32) -> f32 {
        // `Time` without `TimePlugin`, so the test sets the delta.
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_systems(Update, magnetic_pull_enemies);
        app.world_mut().spawn((
            Tower,
            TowerState::Active,
            ScrapMagnet { pull_speed },
            ScrapCollector { range: 90.0 },
            Transform::default(),
        ));
        let enemy = app
            .world_mut()
            .spawn((Enemy, Transform::from_xyz(30.0, 0.0, 0.0)))
            .id();

        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs(1));
        app.update();
        30.0 - app.world().get::<Transform>(enemy).unwrap().translation.x
    }

    #[test]
    fn pull_uses_the_speed_on_the_magnet() {
        // At a third of the range, the pull is two thirds of full speed.
        let slow = pulled_distance(15.0);
        let fast = pulled_distance(30.0);
        assert!((slow - 10.0).abs() < 1e-4, "{slow}");
        assert!((fast - 20.0).abs() < 1e-4, "{fast}");
    }
}

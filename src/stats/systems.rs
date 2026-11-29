use bevy::prelude::*;

use crate::endless::resources::EndlessSpawner;
use crate::enemy::components::{EnemyName, StolenScrap};
use crate::enemy::events::{EnemyDied, EnemyEscaped};
use crate::records::{
    DamageDealt, EnemyKilled, ScrapCollected, TowerDamaged, TowerPlaced, TowerSold,
};
use crate::states::GameMode;
use crate::wave::resources::WaveManager;

use super::resources::RunStats;
use super::towers::{RunMoment, ShownWave, TowerRecords};
use super::waves::WaveRecords;

/// Starts a run with zeroed `RunStats`, no tower records and no wave
/// records.
pub fn init_stats(mut commands: Commands, time: Res<Time>) {
    commands.insert_resource(RunStats::new(time.elapsed_secs()));
    commands.insert_resource(TowerRecords::default());
    commands.insert_resource(WaveRecords::default());
}

pub fn track_survival_time(mut stats: ResMut<RunStats>, time: Res<Time>) {
    stats.survival_time_secs = time.elapsed_secs() - stats.start_time;
}

/// Record a kill keyed by the dying enemy's blueprint name.
pub fn on_enemy_died_stats(
    trigger: On<EnemyDied>,
    names: Query<&EnemyName>,
    mut stats: ResMut<RunStats>,
) {
    if let Ok(name) = names.get(trigger.entity) {
        stats.record_kill(name.0);
    }
}

/// Adds the scrap an escaping thief carries off, its `StolenScrap`, to
/// `RunStats::scrap_stolen`.
pub fn on_enemy_escaped_stats(
    escaped: On<EnemyEscaped>,
    stolen: Query<&StolenScrap>,
    mut stats: ResMut<RunStats>,
) {
    if let Ok(stolen) = stolen.get(escaped.entity) {
        stats.scrap_stolen += stolen.0;
    }
}

/// Counts the gameplay records into [`TowerRecords`]. Placements first, so
/// a tower's record exists before anything else of the same frame is
/// counted for it, and sales last.
pub fn count_tower_records(
    mut records: ResMut<TowerRecords>,
    mut placed: MessageReader<TowerPlaced>,
    mut damage: MessageReader<DamageDealt>,
    mut kills: MessageReader<EnemyKilled>,
    mut pickups: MessageReader<ScrapCollected>,
    mut hits: MessageReader<TowerDamaged>,
    mut sold: MessageReader<TowerSold>,
    mode: Res<GameMode>,
    wave: Res<ShownWave>,
    endless: Option<Res<EndlessSpawner>>,
) {
    let now = RunMoment::now(*mode, &wave, endless.as_deref());
    for record in placed.read() {
        records.count_placed(record);
    }
    for hit in damage.read() {
        records.count_damage(hit);
    }
    for kill in kills.read() {
        records.count_kill(kill);
    }
    for pickup in pickups.read() {
        records.count_pickup(pickup, now);
    }
    for hit in hits.read() {
        records.count_hit(hit);
    }
    for sale in sold.read() {
        records.count_sale(sale, now);
    }
}

/// Notes the wave number the HUD shows as a phase starts: [`ShownWave`].
pub fn note_shown_wave(mut shown: ResMut<ShownWave>, waves: Option<Res<WaveManager>>) {
    shown.0 = waves.map(|waves| waves.current_wave + 1);
}

use bevy::prelude::*;

use crate::endless::resources::EndlessSpawner;
use crate::enemy::components::{EnemyName, StolenScrap};
use crate::enemy::events::{EnemyDied, EnemyEscaped, EnemySpawned};
use crate::records::{
    DamageDealt, EnemyKilled, ScrapCollected, TowerDamaged, TowerPlaced, TowerSold,
};
use crate::save::restore::PendingLoad;
use crate::states::GameMode;
use crate::tower::components::TowerId;
use crate::tower::events::TowerBecameRubble;
use crate::wave::resources::WaveManager;

use super::enemies::{EnemyTypeRecords, SpawnedAt};
use super::resources::RunStats;
use super::towers::{RunMoment, ShownWave, TowerRecords};
use super::waves::WaveRecords;

/// Starts a run with zeroed `RunStats`, and no tower, enemy type or wave
/// records. A load starts with the saved ones, on this run's clock: its
/// survival time, and the time as rubble of a tower still rubble, go on
/// from where they were saved.
pub fn init_stats(mut commands: Commands, time: Res<Time>, load: Option<Res<PendingLoad>>) {
    let now = time.elapsed_secs();
    let Some(load) = load else {
        commands.insert_resource(RunStats::new(now));
        commands.insert_resource(TowerRecords::default());
        commands.insert_resource(EnemyTypeRecords::default());
        commands.insert_resource(WaveRecords::default());
        return;
    };
    let start_time = now - load.stats.survival_time_secs;
    let (towers, waves) = load.records_from(start_time);
    commands.insert_resource(RunStats {
        start_time,
        ..load.stats.clone()
    });
    commands.insert_resource(towers);
    commands.insert_resource(load.enemy_records.clone());
    commands.insert_resource(waves);
}

pub fn track_survival_time(mut stats: ResMut<RunStats>, time: Res<Time>) {
    stats.survival_time_secs = time.elapsed_secs() - stats.start_time;
}

/// Counts a spawned enemy in the record of its type, and notes its spawn
/// time on it ([`SpawnedAt`]).
pub fn on_enemy_spawned_stats(
    spawned: On<EnemySpawned>,
    names: Query<&EnemyName>,
    mut enemies: ResMut<EnemyTypeRecords>,
    mut commands: Commands,
    time: Res<Time<Virtual>>,
) {
    let name = names.get(spawned.entity).ok().map(|n| n.0);
    enemies.count_spawn(name);
    commands
        .entity(spawned.entity)
        .insert(SpawnedAt(time.elapsed_secs()));
}

/// Records a kill keyed by the dying enemy's blueprint name, and its time
/// alive in the record of its type.
pub fn on_enemy_died_stats(
    trigger: On<EnemyDied>,
    names: Query<&EnemyName>,
    spawn_times: Query<&SpawnedAt>,
    mut stats: ResMut<RunStats>,
    mut enemies: ResMut<EnemyTypeRecords>,
    time: Res<Time<Virtual>>,
) {
    let name = names.get(trigger.entity).ok().map(|n| n.0);
    if let Some(name) = name {
        stats.record_kill(name);
    }
    if let Ok(spawned_at) = spawn_times.get(trigger.entity) {
        enemies.count_lifetime(name, spawned_at.secs_until(time.elapsed_secs()));
    }
}

/// Adds the scrap an escaping thief carries off, its `StolenScrap`, to
/// `RunStats::scrap_stolen` and to the scrap lost by its type. Its type
/// also counts a leak and its time alive.
pub fn on_enemy_escaped_stats(
    escaped: On<EnemyEscaped>,
    names: Query<&EnemyName>,
    stolen: Query<&StolenScrap>,
    spawn_times: Query<&SpawnedAt>,
    mut stats: ResMut<RunStats>,
    mut enemies: ResMut<EnemyTypeRecords>,
    time: Res<Time<Virtual>>,
) {
    let name = names.get(escaped.entity).ok().map(|n| n.0);
    let stolen = stolen.get(escaped.entity).map_or(0, |stolen| stolen.0);
    stats.scrap_stolen += stolen;
    enemies.count_escape(name, stolen);
    if let Ok(spawned_at) = spawn_times.get(escaped.entity) {
        enemies.count_lifetime(name, spawned_at.secs_until(time.elapsed_secs()));
    }
}

/// Counts the damage of each hit into the record of the type of the enemy
/// hit, under the tower type or the terrain that dealt it.
pub fn count_enemy_type_records(
    mut enemies: ResMut<EnemyTypeRecords>,
    mut damage: MessageReader<DamageDealt>,
) {
    for hit in damage.read() {
        enemies.count_damage(hit);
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
    time: Res<Time>,
) {
    let now = RunMoment::now(*mode, &wave, endless.as_deref());
    let elapsed = time.elapsed_secs();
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
        records.count_sale(sale, now, elapsed);
    }
}

/// Counts a tower turning to rubble into its record: the status, the
/// count, and the start of its time as rubble.
pub fn on_tower_rubble_stats(
    rubble: On<TowerBecameRubble>,
    ids: Query<&TowerId>,
    mut records: ResMut<TowerRecords>,
    time: Res<Time>,
) {
    if let Ok(id) = ids.get(rubble.entity) {
        records.count_rubble(id, time.elapsed_secs());
    }
}

/// On leaving Playing, ends the time as rubble of the towers still rubble,
/// so the report of the run counts it until the end.
pub fn end_tower_records(mut records: ResMut<TowerRecords>, time: Res<Time>) {
    records.end_run(time.elapsed_secs());
}

/// Notes the wave number the HUD shows as a phase starts: [`ShownWave`].
pub fn note_shown_wave(mut shown: ResMut<ShownWave>, waves: Option<Res<WaveManager>>) {
    shown.0 = waves.map(|waves| waves.current_wave + 1);
}

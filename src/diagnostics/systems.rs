use bevy::prelude::*;
use bevy_northstar::prelude::*;

use super::components::LastStep;
use super::resources::{DiagnosticsHistory, KillSource, StuckEntry, WaveDiagnostics, kind_name};
use crate::enemy::components::{Enemy, EnemyName};
use crate::enemy::events::{EnemyEscaped, EnemySpawned};
use crate::pathfinding::GridChanged;
use crate::pathfinding::systems::{Pathing, stuck_reason};
use crate::records::{EnemyKilled, ScrapStolen, TowerPlaced, TowerSold};
use crate::states::GameMode;
use crate::tower::components::TowerId;
use crate::tower::events::{TowerBecameRubble, TowerRepaired};
use crate::wave::resources::WaveManager;

/// How often [`check_stuck`] looks for stuck enemies.
pub const STUCK_CHECK_SECS: f32 = 2.0;

// ---------------------------------------------------------------------------
// LastStep
// ---------------------------------------------------------------------------

/// Inserts a [`LastStep`] on an enemy when it gets its `AgentPos`. Waves
/// spawn in `FixedUpdate`, where `Time` is the fixed clock, so this reads
/// `Time<Virtual>`, as the rest of the stuck check does.
pub fn start_last_step(
    add: On<Add<AgentPos>>,
    mut commands: Commands,
    enemies: Query<&AgentPos, With<Enemy>>,
    time: Res<Time<Virtual>>,
) {
    if let Ok(pos) = enemies.get(add.entity) {
        commands.entity(add.entity).insert(LastStep {
            cell: pos.0,
            at_secs: time.elapsed_secs(),
        });
    }
}

/// Moves an enemy's [`LastStep`] when its `AgentPos` enters another cell.
/// `enemy_movement` writes `AgentPos` on every tick while an enemy walks,
/// mostly with the cell it already has.
pub fn track_last_step(
    mut enemies: Query<(&AgentPos, &mut LastStep), (With<Enemy>, Changed<AgentPos>)>,
    time: Res<Time<Virtual>>,
) {
    for (pos, mut step) in &mut enemies {
        if step.cell != pos.0 {
            *step = LastStep {
                cell: pos.0,
                at_secs: time.elapsed_secs(),
            };
        }
    }
}

// ---------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------

/// Starts a run with an empty window and no history.
pub fn reset_diagnostics(
    mut diagnostics: ResMut<WaveDiagnostics>,
    mut history: ResMut<DiagnosticsHistory>,
) {
    *diagnostics = WaveDiagnostics::default();
    *history = DiagnosticsHistory::default();
}

/// On entering Defending, notes the wave number and the start time. The
/// Classic wave number is read here because `on_wave_complete` advances
/// `WaveManager::current_wave` before the window closes.
pub fn open_window(
    mut diagnostics: ResMut<WaveDiagnostics>,
    mode: Res<GameMode>,
    waves: Option<Res<WaveManager>>,
    time: Res<Time>,
) {
    diagnostics.wave = match *mode {
        GameMode::Classic => waves.map(|waves| waves.current_wave + 1),
        GameMode::Endless => None,
    };
    diagnostics.started_at = Some(time.elapsed_secs());
}

/// On leaving Defending, turns the window into a summary: logs it, pushes
/// it to [`DiagnosticsHistory`], and starts the window over.
pub fn close_window(
    mut diagnostics: ResMut<WaveDiagnostics>,
    mut history: ResMut<DiagnosticsHistory>,
    enemies: Query<Option<&EnemyName>, With<Enemy>>,
    time: Res<Time>,
) {
    let alive = enemies.iter().map(|name| kind_name(name.map(|n| n.0)));
    let summary = diagnostics.close(time.elapsed_secs(), alive);
    info!("{}", summary.summary_line());
    if let Some(line) = summary.stuck_line() {
        warn!("{line}");
    }
    for line in summary.breakdown_lines() {
        debug!("{line}");
    }
    history.waves.push(summary);
}

// ---------------------------------------------------------------------------
// Counting
// ---------------------------------------------------------------------------

/// Counts the kills, the visits to the pile, and the towers placed and sold.
pub fn count_records(
    mut diagnostics: ResMut<WaveDiagnostics>,
    mut kills: MessageReader<EnemyKilled>,
    mut thefts: MessageReader<ScrapStolen>,
    mut placed: MessageReader<TowerPlaced>,
    mut sold: MessageReader<TowerSold>,
) {
    for kill in kills.read() {
        diagnostics.enemy(kill.kind).killed += 1;
        *diagnostics
            .kills
            .entry(kill.killer.map(KillSource::from))
            .or_default() += 1;
    }
    for theft in thefts.read() {
        diagnostics.enemy(theft.kind).reached_pile += 1;
    }
    for record in placed.read() {
        diagnostics.towers.placed.push(record.tower);
    }
    for record in sold.read() {
        diagnostics.towers.sold.push(record.tower);
    }
}

pub fn count_spawn(
    spawned: On<EnemySpawned>,
    names: Query<&EnemyName>,
    mut diagnostics: ResMut<WaveDiagnostics>,
) {
    let name = names.get(spawned.entity).ok().map(|n| n.0);
    diagnostics.enemy(name).spawned += 1;
}

pub fn count_escape(
    escaped: On<EnemyEscaped>,
    names: Query<&EnemyName>,
    mut diagnostics: ResMut<WaveDiagnostics>,
) {
    let name = names.get(escaped.entity).ok().map(|n| n.0);
    diagnostics.enemy(name).escaped += 1;
}

/// Counts each time an enemy enters `PathfindingFailed`.
pub fn count_path_failure(
    add: On<Add<PathfindingFailed>>,
    enemies: Query<Option<&EnemyName>, With<Enemy>>,
    mut diagnostics: ResMut<WaveDiagnostics>,
) {
    if let Ok(name) = enemies.get(add.entity) {
        diagnostics.record_path_failure(add.entity, name.map(|n| n.0));
    }
}

pub fn count_grid_change(_changed: On<GridChanged>, mut diagnostics: ResMut<WaveDiagnostics>) {
    diagnostics.grid_changes += 1;
}

pub fn count_rubble(
    rubble: On<TowerBecameRubble>,
    ids: Query<&TowerId>,
    mut diagnostics: ResMut<WaveDiagnostics>,
) {
    if let Ok(id) = ids.get(rubble.entity) {
        diagnostics.towers.rubble.push(*id);
    }
}

pub fn count_repair(
    repaired: On<TowerRepaired>,
    ids: Query<&TowerId>,
    mut diagnostics: ResMut<WaveDiagnostics>,
) {
    if let Ok(id) = ids.get(repaired.entity) {
        diagnostics.towers.repaired.push(*id);
    }
}

/// Every [`STUCK_CHECK_SECS`] while Defending, records each enemy that the
/// shared stuck rule ([`stuck_reason`]) flags, with the time since its
/// last cell change. Runs in `FixedUpdate`, so `time` is the fixed clock,
/// and `now` the frame's time, the clock of [`LastStep`].
pub fn check_stuck(
    enemies: Query<(Entity, &LastStep, Option<&EnemyName>, Pathing), With<Enemy>>,
    mut diagnostics: ResMut<WaveDiagnostics>,
    time: Res<Time>,
    frame_time: Res<Time<Virtual>>,
    mut timer: Local<Option<Timer>>,
) {
    let timer =
        timer.get_or_insert_with(|| Timer::from_seconds(STUCK_CHECK_SECS, TimerMode::Repeating));
    timer.tick(time.delta());
    if !timer.just_finished() {
        return;
    }

    let now = frame_time.elapsed_secs();
    for (entity, step, name, pathing) in &enemies {
        let secs = step.still_secs(now);
        if let Some(reason) = stuck_reason(&pathing, Some(secs)) {
            diagnostics.record_stuck(StuckEntry {
                entity,
                kind: kind_name(name.map(|n| n.0)),
                cell: step.cell,
                reason,
                secs,
            });
        }
    }
}

use std::fmt;

use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;

use crate::pathfinding::systems::StuckReason;
use crate::records::DamageSource;
use crate::terrain::components::Terrain;
use crate::tower::components::TowerId;

/// The kind of an enemy that has no `EnemyName`. Every spawned enemy has
/// one; a test enemy may not.
pub const UNNAMED: &str = "unnamed";

/// How many stuck enemies a [`WaveSummary`] lists, the longest stuck first.
pub const MAX_STUCK_ENTRIES: usize = 10;

/// The kind of an enemy, from its `EnemyName` or a record's copy of it.
pub fn kind_name(name: Option<&'static str>) -> &'static str {
    name.unwrap_or(UNNAMED)
}

/// What happened to the enemies of one kind in a window.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyCounts {
    pub spawned: u32,
    pub killed: u32,
    /// Visits to the pile (`ScrapStolen`), with or without scrap taken.
    pub reached_pile: u32,
    pub escaped: u32,
    /// Still alive when the window closed.
    pub alive: u32,
    /// Times an enemy entered `PathfindingFailed`.
    pub path_failures: u32,
    /// Enemies that entered `PathfindingFailed` at least once.
    pub failed_enemies: u32,
}

impl EnemyCounts {
    fn add(&mut self, other: &Self) {
        self.spawned += other.spawned;
        self.killed += other.killed;
        self.reached_pile += other.reached_pile;
        self.escaped += other.escaped;
        self.alive += other.alive;
        self.path_failures += other.path_failures;
        self.failed_enemies += other.failed_enemies;
    }
}

/// What a kill is credited to in a [`WaveSummary`]: a tower kind, not one
/// tower, or a terrain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KillSource {
    Tower(&'static str),
    Terrain(Terrain),
}

impl From<DamageSource> for KillSource {
    fn from(source: DamageSource) -> Self {
        match source {
            DamageSource::Tower(id) => Self::Tower(id.kind),
            DamageSource::Terrain(terrain) => Self::Terrain(terrain),
        }
    }
}

impl fmt::Display for KillSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tower(kind) => write!(f, "{kind}"),
            Self::Terrain(terrain) => write!(f, "{terrain:?}"),
        }
    }
}

/// One stuck enemy, at the check that found it stuck the longest for this
/// reason.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StuckEntry {
    pub entity: Entity,
    pub kind: &'static str,
    pub cell: UVec3,
    pub reason: StuckReason,
    /// How long it had stayed in its cell (`LastStep`).
    pub secs: f32,
}

impl fmt::Display for StuckEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} at ({}, {}) {:?} {:.1}s",
            self.kind, self.entity, self.cell.x, self.cell.y, self.reason, self.secs
        )
    }
}

/// The stuck enemies of a window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StuckSummary {
    /// Enemies stuck at least once, for any reason.
    pub enemies: u32,
    /// The longest time stuck, in seconds.
    pub max_secs: f32,
    /// Up to [`MAX_STUCK_ENTRIES`], the longest stuck first. An enemy
    /// stuck for two reasons has an entry for each.
    pub entries: Vec<StuckEntry>,
}

/// What happened to the towers in a window, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TowerChanges {
    pub placed: Vec<TowerId>,
    pub sold: Vec<TowerId>,
    pub rubble: Vec<TowerId>,
    pub repaired: Vec<TowerId>,
}

/// The open window: the counts since the last summary. Dev mode can show
/// it live. `systems::close_window` turns it into a [`WaveSummary`] and
/// starts it over.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct WaveDiagnostics {
    /// The Classic wave number, from 1, set on entering Defending. `None`
    /// in Endless, and before the wave starts.
    pub wave: Option<u32>,
    /// `Time::elapsed_secs` on entering Defending.
    pub started_at: Option<f32>,
    /// Per enemy kind (`EnemyName`).
    pub enemies: HashMap<&'static str, EnemyCounts>,
    /// Kills per source; `None` for a kill with no damage recorded.
    pub kills: HashMap<Option<KillSource>, u32>,
    /// The enemies that entered `PathfindingFailed`.
    pub failed: HashSet<Entity>,
    pub grid_changes: u32,
    /// Each stuck enemy and reason, at its longest.
    pub stuck: HashMap<(Entity, StuckReason), StuckEntry>,
    pub towers: TowerChanges,
}

impl WaveDiagnostics {
    /// The counts of the enemy kind `name`.
    pub fn enemy(&mut self, name: Option<&'static str>) -> &mut EnemyCounts {
        self.enemies.entry(kind_name(name)).or_default()
    }

    /// Counts an enemy entering `PathfindingFailed`.
    pub fn record_path_failure(&mut self, entity: Entity, name: Option<&'static str>) {
        let first = self.failed.insert(entity);
        let counts = self.enemy(name);
        counts.path_failures += 1;
        if first {
            counts.failed_enemies += 1;
        }
    }

    /// Keeps `entry` unless its enemy was already stuck longer for the same
    /// reason.
    pub fn record_stuck(&mut self, entry: StuckEntry) {
        let key = (entry.entity, entry.reason);
        if self
            .stuck
            .get(&key)
            .is_none_or(|kept| kept.secs < entry.secs)
        {
            self.stuck.insert(key, entry);
        }
    }

    /// Closes the window at `now`, with the kind of each enemy still alive.
    /// Returns its summary, and starts the window over.
    pub fn close(
        &mut self,
        now: f32,
        alive: impl IntoIterator<Item = &'static str>,
    ) -> WaveSummary {
        let window = std::mem::take(self);
        let mut enemies = window.enemies;
        for kind in alive {
            enemies.entry(kind).or_default().alive += 1;
        }

        let stuck_enemies: HashSet<Entity> = window.stuck.keys().map(|(e, _)| *e).collect();
        let mut entries: Vec<StuckEntry> = window.stuck.into_values().collect();
        entries.sort_by(|a, b| {
            b.secs
                .total_cmp(&a.secs)
                .then_with(|| a.entity.cmp(&b.entity))
        });
        let max_secs = entries.first().map_or(0.0, |entry| entry.secs);
        entries.truncate(MAX_STUCK_ENTRIES);

        WaveSummary {
            wave: window.wave,
            duration_secs: window.started_at.map_or(0.0, |start| now - start),
            enemies,
            kills: window.kills,
            grid_changes: window.grid_changes,
            stuck: StuckSummary {
                enemies: stuck_enemies.len() as u32,
                max_secs,
                entries,
            },
            towers: window.towers,
        }
    }
}

/// One closed window: a Classic wave, or a whole Endless run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaveSummary {
    /// The Classic wave number, from 1, or `None` in Endless.
    pub wave: Option<u32>,
    /// Seconds from entering Defending to leaving it.
    pub duration_secs: f32,
    /// Per enemy kind (`EnemyName`).
    pub enemies: HashMap<&'static str, EnemyCounts>,
    /// Kills per source; `None` for a kill with no damage recorded.
    pub kills: HashMap<Option<KillSource>, u32>,
    /// `GridChanged` events.
    pub grid_changes: u32,
    pub stuck: StuckSummary,
    pub towers: TowerChanges,
}

impl WaveSummary {
    /// The counts of all enemy kinds together.
    pub fn total(&self) -> EnemyCounts {
        let mut total = EnemyCounts::default();
        for counts in self.enemies.values() {
            total.add(counts);
        }
        total
    }

    /// The share of the spawned enemies that entered `PathfindingFailed`,
    /// from 0 to 1; 0 when none spawned.
    pub fn failure_rate(&self) -> f32 {
        let total = self.total();
        if total.spawned == 0 {
            0.0
        } else {
            total.failed_enemies as f32 / total.spawned as f32
        }
    }

    /// "wave 7", or "endless run".
    pub fn label(&self) -> String {
        match self.wave {
            Some(wave) => format!("wave {wave}"),
            None => "endless run".to_string(),
        }
    }

    /// The `info` line, e.g. `wave 7 (63.2s): 42 spawned, 38 killed, 3
    /// reached pile, 2 escaped, 0 alive; path failures 3 (2/42 enemies,
    /// 5%), 6 grid changes; stuck: 1 (max 12.4s); towers +3 -1, 1 rubble, 1
    /// repaired`.
    pub fn summary_line(&self) -> String {
        let total = self.total();
        let stuck = if self.stuck.enemies == 0 {
            "0".to_string()
        } else {
            format!("{} (max {:.1}s)", self.stuck.enemies, self.stuck.max_secs)
        };
        let towers = &self.towers;
        format!(
            "{} ({:.1}s): {} spawned, {} killed, {} reached pile, {} escaped, {} alive; \
             path failures {} ({}/{} enemies, {:.0}%), {} grid changes; stuck: {stuck}; \
             towers +{} -{}, {} rubble, {} repaired",
            self.label(),
            self.duration_secs,
            total.spawned,
            total.killed,
            total.reached_pile,
            total.escaped,
            total.alive,
            total.path_failures,
            total.failed_enemies,
            total.spawned,
            self.failure_rate() * 100.0,
            self.grid_changes,
            towers.placed.len(),
            towers.sold.len(),
            towers.rubble.len(),
            towers.repaired.len(),
        )
    }

    /// The `warn` line that lists the stuck entries, or `None` when no
    /// enemy was stuck.
    pub fn stuck_line(&self) -> Option<String> {
        if self.stuck.entries.is_empty() {
            return None;
        }
        let entries: Vec<String> = self.stuck.entries.iter().map(|e| e.to_string()).collect();
        Some(format!(
            "{}: stuck enemies: {}",
            self.label(),
            entries.join("; ")
        ))
    }

    /// The `debug` lines: the counts of each enemy kind, the kills per
    /// source and the `TowerId`s.
    pub fn breakdown_lines(&self) -> Vec<String> {
        let label = self.label();
        let mut kinds: Vec<_> = self.enemies.iter().collect();
        kinds.sort_by_key(|(kind, _)| **kind);
        let mut lines: Vec<String> = kinds
            .into_iter()
            .map(|(kind, c)| {
                format!(
                    "{label}: {kind}: {} spawned, {} killed, {} reached pile, {} escaped, \
                     {} alive, {} path failures ({} enemies)",
                    c.spawned,
                    c.killed,
                    c.reached_pile,
                    c.escaped,
                    c.alive,
                    c.path_failures,
                    c.failed_enemies
                )
            })
            .collect();

        let mut kills: Vec<(String, u32)> = self
            .kills
            .iter()
            .map(|(source, count)| {
                let source = source.map_or("nothing".to_string(), |s| s.to_string());
                (source, *count)
            })
            .collect();
        kills.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let kills: Vec<String> = kills
            .into_iter()
            .map(|(source, count)| format!("{source} {count}"))
            .collect();
        lines.push(format!("{label}: kills: {}", kills.join(", ")));

        let ids = |ids: &[TowerId]| -> String {
            let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            ids.join(", ")
        };
        let towers = &self.towers;
        lines.push(format!(
            "{label}: towers placed: {}; sold: {}; rubble: {}; repaired: {}",
            ids(&towers.placed),
            ids(&towers.sold),
            ids(&towers.rubble),
            ids(&towers.repaired)
        ));
        lines
    }
}

/// Every closed window of the run, oldest first.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct DiagnosticsHistory {
    pub waves: Vec<WaveSummary>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entity(index: u32) -> Entity {
        Entity::from_raw_u32(index).unwrap()
    }

    fn entry(index: u32, reason: StuckReason, secs: f32) -> StuckEntry {
        StuckEntry {
            entity: entity(index),
            kind: "Shambler",
            cell: UVec3::new(index, 7, 0),
            reason,
            secs,
        }
    }

    fn tower(serial: u32) -> TowerId {
        TowerId {
            kind: "ScrapGun",
            serial,
            cell: IVec2::new(61, 7),
        }
    }

    /// The example line of #77: wave 7 with 42 enemies.
    fn wave_7() -> WaveSummary {
        let counts =
            |spawned, killed, reached_pile, escaped, path_failures, failed_enemies| EnemyCounts {
                spawned,
                killed,
                reached_pile,
                escaped,
                alive: 0,
                path_failures,
                failed_enemies,
            };
        WaveSummary {
            wave: Some(7),
            duration_secs: 63.24,
            enemies: [
                ("Shambler", counts(30, 27, 2, 1, 3, 2)),
                ("Runner", counts(12, 11, 1, 1, 0, 0)),
            ]
            .into_iter()
            .collect(),
            kills: [
                (Some(KillSource::Tower("ScrapGun")), 30),
                (Some(KillSource::Terrain(Terrain::Radioactive)), 2),
                (Some(KillSource::Tower("Railgun")), 6),
            ]
            .into_iter()
            .collect(),
            grid_changes: 6,
            stuck: StuckSummary {
                enemies: 1,
                max_secs: 12.43,
                entries: vec![entry(12, StuckReason::NotMoving, 12.43)],
            },
            towers: TowerChanges {
                placed: vec![tower(1), tower(2), tower(3)],
                sold: vec![tower(2)],
                rubble: vec![tower(1)],
                repaired: vec![tower(1)],
            },
        }
    }

    #[test]
    fn summary_line_matches_the_example() {
        assert_eq!(
            wave_7().summary_line(),
            "wave 7 (63.2s): 42 spawned, 38 killed, 3 reached pile, 2 escaped, 0 alive; \
             path failures 3 (2/42 enemies, 5%), 6 grid changes; stuck: 1 (max 12.4s); \
             towers +3 -1, 1 rubble, 1 repaired"
        );
    }

    #[test]
    fn an_endless_summary_has_no_wave_number() {
        let summary = WaveSummary::default();
        assert_eq!(
            summary.summary_line(),
            "endless run (0.0s): 0 spawned, 0 killed, 0 reached pile, 0 escaped, 0 alive; \
             path failures 0 (0/0 enemies, 0%), 0 grid changes; stuck: 0; \
             towers +0 -0, 0 rubble, 0 repaired"
        );
        assert_eq!(summary.failure_rate(), 0.0);
        assert_eq!(summary.stuck_line(), None);
    }

    #[test]
    fn stuck_line_lists_the_entries() {
        let e12 = entity(12);
        assert_eq!(
            wave_7().stuck_line().unwrap(),
            format!("wave 7: stuck enemies: Shambler {e12} at (12, 7) NotMoving 12.4s")
        );
    }

    #[test]
    fn breakdown_lines_cover_each_kind_the_kills_and_the_towers() {
        assert_eq!(
            wave_7().breakdown_lines(),
            [
                "wave 7: Runner: 12 spawned, 11 killed, 1 reached pile, 1 escaped, 0 alive, \
                 0 path failures (0 enemies)",
                "wave 7: Shambler: 30 spawned, 27 killed, 2 reached pile, 1 escaped, 0 alive, \
                 3 path failures (2 enemies)",
                "wave 7: kills: ScrapGun 30, Railgun 6, Radioactive 2",
                "wave 7: towers placed: ScrapGun #1 (61, 7), ScrapGun #2 (61, 7), \
                 ScrapGun #3 (61, 7); sold: ScrapGun #2 (61, 7); rubble: ScrapGun #1 (61, 7); \
                 repaired: ScrapGun #1 (61, 7)",
            ]
        );
    }

    #[test]
    fn a_path_failure_counts_each_time_and_each_enemy_once() {
        let mut window = WaveDiagnostics::default();
        window.record_path_failure(entity(1), Some("Runner"));
        window.record_path_failure(entity(1), Some("Runner"));
        window.record_path_failure(entity(2), None);
        let runner = window.enemies["Runner"];
        assert_eq!((runner.path_failures, runner.failed_enemies), (2, 1));
        let unnamed = window.enemies[UNNAMED];
        assert_eq!((unnamed.path_failures, unnamed.failed_enemies), (1, 1));
    }

    #[test]
    fn record_stuck_keeps_the_longest_time_for_each_reason() {
        let mut window = WaveDiagnostics::default();
        window.record_stuck(entry(1, StuckReason::NotMoving, 6.0));
        window.record_stuck(entry(1, StuckReason::NotMoving, 8.0));
        window.record_stuck(entry(1, StuckReason::NotMoving, 5.0));
        window.record_stuck(entry(1, StuckReason::Failed, 1.0));
        assert_eq!(window.stuck.len(), 2);
        assert_eq!(window.stuck[&(entity(1), StuckReason::NotMoving)].secs, 8.0);

        let summary = window.close(0.0, []);
        assert_eq!(summary.stuck.enemies, 1, "one enemy, two reasons");
        assert_eq!(summary.stuck.max_secs, 8.0);
    }

    #[test]
    fn close_lists_the_10_longest_stuck_and_counts_all() {
        let mut window = WaveDiagnostics {
            started_at: Some(10.0),
            ..default()
        };
        for index in 0..12 {
            window.record_stuck(entry(index, StuckReason::NoRoute, index as f32));
        }
        let summary = window.close(25.0, ["Runner", "Runner"]);

        assert_eq!(summary.duration_secs, 15.0);
        assert_eq!(summary.enemies["Runner"].alive, 2);
        assert_eq!(summary.stuck.enemies, 12);
        assert_eq!(summary.stuck.max_secs, 11.0);
        let secs: Vec<f32> = summary.stuck.entries.iter().map(|e| e.secs).collect();
        assert_eq!(secs, [11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0, 4.0, 3.0, 2.0]);
        assert_eq!(window, WaveDiagnostics::default());
    }
}

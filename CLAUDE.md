# Bevy TD Sandbox - AI Assistant Reference

## Project Overview

Post-apocalyptic tower defense game. Open-field mazing, scavenging economy, wave system.

## Tech Stack

- **Bevy 0.20.1** (`2d` + `ui` feature sets, plus `bevy_audio` + `wav`)
- **bevy_northstar 0.8.0** (grid-based A* pathfinding)
- **rand 0.10**

## CRITICAL: Bevy 0.20 API Patterns

**DO NOT** use patterns from older Bevy versions. The following are verified from source.

### Required Components (NOT Bundles)

Bundles are deprecated. Use `#[require(...)]` on Component derive:

```rust
#[derive(Component)]
#[require(Sprite, Transform)]
struct Tower;
```

### Spawning Sprites

```rust
// Colored rectangle (our placeholder art)
commands.spawn(Sprite::from_color(Color::srgb(0.8, 0.2, 0.2), Vec2::new(20.0, 20.0)));

// Sprite automatically requires Transform, Visibility, VisibilityClass, Anchor
```

Each tower and enemy type declares a `Shape` (`src/common/shapes.rs`) in
its blueprint. No two types share one; a test checks the registries.

```rust
registry.blueprints.push(TowerBlueprint {
    name: "ScrapGun",
    color: Color::srgb(0.7, 0.7, 0.3),
    shape: Shape::Square,
    // ...
});
registry.blueprints.push(EnemyBlueprint {
    name: "Runner",
    color: RUNNER_COLOR,
    shape: Shape::Arrowhead, // shapes face +X, where the enemy walks
    // ...
});
```

Placement and `spawn_from_blueprint` insert the blueprint's `Shape`, and an
`Insert<Shape>` observer sets `Sprite.image` to the shape's mask, which the
sprite color tints. Anything else inserts a `Shape` with its sprite:

```rust
commands.spawn((Sprite::from_color(color, size), Shape::Circle));
```

Inserting a whole new `Sprite` drops the image: insert the `Shape` again in
the same bundle. Change `Sprite.color`, not the sprite, for tints.

### Camera

```rust
commands.spawn(Camera2d);
// Camera, OrthographicProjection, Frustum, Transform all auto-added
```

### States & SubStates

```rust
#[derive(States, Default, PartialEq, Eq, Hash, Debug, Clone)]
enum GameState {
    #[default]
    MainMenu,
    Playing,
}

#[derive(SubStates, Clone, PartialEq, Eq, Hash, Debug, Default)]
#[source(GameState = GameState::Playing)]
enum PlayPhase {
    #[default]
    Building,
    Defending,
}

// In app setup:
app.init_state::<GameState>();
app.add_sub_state::<PlayPhase>();
```

### Auto-Despawn on State Exit

```rust
commands.spawn((
    Sprite::from_color(Color::WHITE, Vec2::splat(10.0)),
    DespawnOnExit(GameState::Playing),
));
// NOT StateScoped -- that doesn't exist
```

`NextState::set()` re-runs the transition (and these despawns) even when the
target equals the current state. Use `set_if_different()` to skip that
(the 0.19 name `set_if_neq` no longer exists).

An entity that a system moves or fades takes the `DespawnOnExit` of the
state that system runs in, or it freezes when that state ends (#151). A shot
flies only in `PlayPhase::Defending`: `DespawnOnExit(PlayPhase::Defending)`.
Particles, arcs, floating texts and a dying enemy fade in all of
`GameState::Playing`: `DespawnOnExit(GameState::Playing)`, which
`spawn_from_blueprint` gives every enemy. Leaving `Playing` also exits
`Defending`.

### Events vs Messages

Both exist with different purposes:

**Events** -- Observer-based, immediate, for reactive triggers (NO registration needed):
```rust
#[derive(Event)]
struct EnemyDied { position: Vec2, loot_value: u32 }

// Trigger (no add_event needed! observers auto-register)
commands.trigger(EnemyDied { position, loot_value });

// Register observer
world.add_observer(|trigger: On<EnemyDied>| { /* immediate */ });
```

**Lifecycle observers** put the component inside the event type:
```rust
app.add_observer(|add: On<Add<Tower>>| { /* add.entity */ });  // NOT On<Add, Tower>
```

**EntityEvent** -- Observer event targeted at a specific entity:
```rust
#[derive(EntityEvent)]
struct DamageEvent { amount: f32 }
```

**Messages** -- Buffered, poll-based, for batched per-frame processing:
```rust
#[derive(Message)]
struct GridChanged;

// Must register: app.add_message::<GridChanged>();  (NOT add_event!)

fn write_change(mut writer: MessageWriter<GridChanged>) {
    writer.write(GridChanged);
}

fn read_changes(mut reader: MessageReader<GridChanged>) {
    for _change in reader.read() { /* process */ }
}
```

### Timer API

```rust
timer.tick(time.delta());
timer.is_finished()     // true if elapsed >= duration
timer.just_finished()   // true only on the tick it finishes
timer.elapsed_secs()    // elapsed time as f32
// NO timer.finished() method -- use is_finished()
```

### Tilemaps

Bevy ships `TilemapChunk` (in `bevy_sprite_render`), but this project renders
its grid with individual sprites.

### Text

`TextFont::font_size` is a `FontSize`, not an `f32`:

```rust
TextFont { font_size: FontSize::Px(18.0), ..default() }
```

`TextFont::default()` is `FontSize::Rem(1.)` (20px at the default `RemSize`).

**On-screen text is ASCII.** The game loads no font, so every text uses
Bevy's default font, `FiraMono-subset.ttf`, which has glyphs for ASCII
only. Any other character shows as a missing glyph, on every platform.
Write `LEFT/RIGHT`, not arrows, `x`, not `×`, and `,` or `|`, not `·`.
This holds for each `Text`, `Text2d` and `TextSpan`, dev mode's
included. Logs, comments, docs and test messages may use any character.
The `*_is_ascii` tests in `tests/systems.rs` build each screen of a run
and check its text (`assert_ascii_screen`); a new screen joins them.

### UI Buttons

`bevy::ui::Button` and `Interaction` are deprecated. Use the headless widget,
add `Hovered` yourself, and react to `Activate`:

```rust
use bevy::picking::hover::Hovered;
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

commands.spawn((Button, ActivateOnPress, Hovered::default(), Node::default()));
app.add_observer(|activate: On<Activate>| { /* activate.entity */ });
// Styling: read `Hovered::get()` and `Has<bevy::ui::Pressed>`.
```

Without `ActivateOnPress`, `Activate` fires on release (a completed click).

### Shaders are WESL

Custom shaders are `.wesl` files (naga_oil `#import` is gone):

```wgsl
import bevy_sprite_render::mesh2d::vertex_output::VertexOutput;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> material: MyMaterial;
```

### Resources Are Entities

`#[derive(Resource)]` also implements `Component`, so a type can't be both.
Broad queries (`Query<Entity>`, `Query<()>`, `Query<Option<&T>>`, `EntityRef`)
also match resource entities. Always add a `With<...>` filter (or
`Without<IsResource>`).

`Assets::get_mut` returns an `AssetMut` guard: bind it with `if let Some(mut a) = ...`.

### Cargo Features

`2d` no longer implies `ui` or `audio`; this project enables `ui`,
`bevy_audio` and `wav` explicitly.

## bevy_northstar 0.8 API

### Grid Setup

```rust
let settings = GridSettingsBuilder::new_2d(width, height)
    .chunk_size(8)
    .build();
let grid = CardinalGrid::new(&settings);
commands.spawn(grid);
```

### Cell Navigation

```rust
grid.set_nav(UVec3::new(x, y, 0), Nav::Passable(1));
grid.set_nav(UVec3::new(x, y, 0), Nav::Impassable);
grid.build(); // REQUIRED after modifications
```

### Agent Entities

```rust
commands.spawn((
    AgentPos(UVec3::new(x, y, 0)),
    AgentOfGrid(grid_entity),
    Pathfind::new_2d(goal_x, goal_y),
));
// Plugin auto-inserts NextPos component with next step
```

### Movement Pattern

```rust
fn move_agent(
    mut query: Query<(Entity, &mut AgentPos, &NextPos, &mut Transform)>,
    mut commands: Commands,
) {
    for (entity, mut agent_pos, next_pos, mut transform) in &mut query {
        agent_pos.0 = next_pos.0;
        transform.translation = grid_to_world(next_pos.0);
        commands.entity(entity).remove::<NextPos>();
    }
}
```

### Direct Path Validation (for tower placement)

```rust
let result = grid.pathfind(&mut PathfindArgs::new(start, goal).astar());
if result.is_some() { /* path exists */ }

// Also available:
grid.is_path_viable(start, goal) // -> bool
```

### Type Aliases

- `CardinalGrid` = `Grid<CardinalNeighborhood>` (4-dir)
- `OrdinalGrid` = `Grid<OrdinalNeighborhood>` (8-dir)

## Tuning data

A type's tuning numbers (health, speed, loot, cost, damage, range, ability
values) live in a RON file next to its module, not in Rust constants:
`src/enemy/<name>/stats.ron` and `src/tower/<name>/stats.ron`. Which
components a type has stays in Rust. The machinery is `src/tuning.rs`, plus
`src/tower/tuning.rs` for towers.

- **Hot reload:** with `just run` from the repository root, save the file and
  the game picks up the new values (`embedded_watcher`, `native` feature).
  Web and release builds use the values compiled in.
- **A reload changes only new spawns.** Code reads `Tuned<T>` when it spawns
  something; entities already on the field keep their values. Placed towers
  keep theirs too: upgrades scale their live values, and a placed tower
  carries state (damage taken, cooldowns, `TowerCost`). The tower tables
  below are read at each action instead.
- **Errors:** a mistyped field is an error (`deny_unknown_fields`), and so is
  a value that `validate()` rejects. A bad file on reload is logged with its
  path, line and column, and the old values stay.

To add a file for a new type:

1. Write `stats.ron` next to the module.
2. Add the struct: `#[derive(Asset, TypePath, Deserialize, Clone, Debug, PartialEq)]`
   and `#[serde(deny_unknown_fields)]`, and implement `TuningData::validate`
   (`require_positive` for health, speed, cooldowns and ranges).
3. In the plugin's `build`: `embedded_tuning!(app, MyStats, "stats.ron");`.
   It embeds the file and adds `TuningPlugin::<MyStats>`.
4. Read the values where the type spawns, with a deferred entity command, so
   wave scaling (an `EnemySpawned` observer) still runs after it:
   ```rust
   cmds.queue(|mut entity: EntityWorldMut| {
       let stats = entity.resource::<Tuned<MyStats>>().0.clone();
       entity.insert(Health { current: stats.health, max: stats.health });
   });
   ```
5. Test that the file parses (`tuning::parse`) and that a spawn matches it.
   Tests that load assets use `test_app_with_assets()` (the watcher is off);
   `enemy_app()` and `spawn_enemy()` in `test_helpers.rs` set up enemies.

A tower type also:

- Implements `TowerStats` (`src/tower/tuning.rs`): `NAME` is its blueprint's
  name, and `cost()` its one cost field. The blueprint's `cost`, `BaseCost`
  and HP (`TowerHealth::for_cost`, times the `hp_per_cost` of its type)
  all come from it.
- Has a `#[serde(default)] pub rules: TowerRulesOverride` field, which
  `rules()` returns and `validate` checks with `self.rules.validate()?`
  (see "Shared tower rules" below).
- Adds `TowerStatsPlugin::<MyStats>` after `embedded_tuning!`, and reads
  `Tuned<MyStats>` in its `register` for the blueprint's cost at Startup.
- Shows a reload at once. `TowerStatsPlugin` sets the blueprint's cost
  again. If that tower type is selected, it spawns the placement preview
  again (`placement::spawn_preview`, which every preview goes through), so
  the next click places a tower with the new values. The palette rewrites
  its cost text whenever `TowerRegistry` changes (`refresh_tower_palette`).
- Is tested with `tower_app()`, `spawn_tower()`, `select_tower()` and
  `reload_tuning()` from `test_helpers.rs`.

### Shared tower rules

The rules of every tower are in `src/tower/stats.ron`: `TowerRules`
(`src/tower/tuning.rs`), which `TowerPlugin` loads. They are the tables of
the `Primary` (U) and `Pickup` (M) upgrades, `hp_per_cost`, and the repair
and sell rates. A table that one tower uses alone is in that tower's file:
Chain Lightning's `primary.arc_range`, the Mortar's `reload_upgrade`.

- **A tower type can override them.** The `rules` field of its file
  (`TowerRulesOverride`) has the shape of `TowerRules`, with each field
  optional. A table or rate that it sets replaces the shared one whole,
  for that type alone; the others come from the shared file. Nothing
  merges inside one table. In `scrap_gun/stats.ron`:
  ```ron
  rules: (
      pickup: ( costs: [30, 60, 90] ),
  ),
  ```
  The shipped files override nothing. An optional field is written bare,
  not as `Some(...)` (`tuning::ron_options`).
- **Read the rules of a tower's type**, not `Tuned<TowerRules>`:
  `TowerTypeRules::of_tower` with the tower's `TowerName`, or `of` with a
  blueprint name. A tower without a `TowerName` (a test tower) has the
  shared rules. In `TowerStatsSystems`, `TowerStatsPlugin` sets a type's
  override, and `TowerPlugin` sets the shared rules.
- **An override passes the checks of the shared file.** A tower type's
  `validate` calls `self.rules.validate()`, which names a field as
  `rules.pickup.costs`. A bad file on reload is logged with its path, and
  the old values stay. Each check is of one table or rate, so a valid
  override over a valid shared file is valid.
- **A table applies from the next action, on every tower.** Upgrades,
  repairs, sales and the upgrade panel read the tables when they happen,
  so a reload of the shared file or of a type's file also changes them
  for towers placed before it. `hp_per_cost` is a spawn value: it applies
  to towers placed after it.
- **Upgrades use ratio math** (`live *= new[t + 1] / new[t]`), so a tower
  upgraded after a multiplier change ends between the old curve and the
  new one. To judge a new curve, place a new tower.
- **The number of tiers stays in Rust** (`UpgradeKind::MAX_TIER`), and
  `validate()` checks each table against it: `require_multipliers` (an
  entry per tier, `MAX_TIER + 1`, the first 1.0, each above 0) and
  `require_costs` (an entry per upgrade, `MAX_TIER`).
- **A cost takes its table.** `UpgradeKind::Tuning` is the resource of a
  track's tables: `TowerTypeRules` for U and M, `Tuned<MortarStats>` for
  the Mortar's L. `UpgradeKind::cost(tuning, tower, tier, base_cost)`
  reads the tables of the tower's type (`tower` is its `TowerName`):
  `apply_track_upgrade::<K>` passes `Res<K::Tuning>`, and a panel section
  reads it from the world.
- **The panel shows a reload at once.** `update_upgrade_panel` rebuilds
  when `TowerTypeRules` or `TowerRegistry` changes (a reload of the shared
  file changes the first, and a tower file reload changes both), and the
  next-tier previews (`rebuild_common_stats`, `rebuild_chain_panel_stats`)
  rebuild on a reload of the file they read.
- A test app without `TowerPlugin` that runs upgrades, repairs, sales or
  the panel calls `insert_tower_rules()` (`test_helpers.rs`), which
  inserts `tower_type_rules()`: the shared rules and no override.
  `tower_rules()` gives the shipped values, and `with_rules(file, rules)`
  adds a `rules` field to the text of a tower file.

## Gameplay Records

Gameplay facts follow "Events vs Messages" above:

- **Triggers** are `Event`s / `EntityEvent`s with observers, for what must
  happen now. Example: `ProjectileHit`, with one observer per effect (damage,
  splash, particles, burst). Observer order is arbitrary, so an observer
  never depends on another one's effect.
- **Records** are `Message`s in `src/records/` (`DamageDealt`), registered by
  `RecordsPlugin`. Stats, diagnostics and dev views read them in batches. A
  record copies the stable names it needs (`TowerId`, `EnemyName`), so a
  reader never looks up an entity that may be gone.
- All enemy damage goes through `enemy::damage::damage_enemy`, which lowers
  `Health` and writes `DamageDealt`. A system that damages enemies joins
  `EnemyDamageSystems`. `check_enemy_death` runs after that set.
- The records, and what writes each one:
  - `DamageDealt`: `damage_enemy`, for each hit. A hit that removes health
    also sets the enemy's `LastDamagedBy`, and adds that health to its
    source in the enemy's `DamageLedger`.
  - `EnemyKilled`: `check_enemy_death`. The killer is the `LastDamagedBy`:
    the hit that took the last health, not a later hit at 0 HP. The
    `shares` are the `DamageLedger`'s: each source's health removed over
    the total, so they add up to 1. `TowerRecords` adds them to each
    tower's `kill_points`; diagnostics count the killer.
  - `ScrapCollected`: `scrap_magnet_collect`, with `Collector::Pile` or
    `Collector::Tower(id)`, and the drop's `dropped_by` (the killer).
  - `ScrapStolen`: `enemy_reached_pile`, once per thief, 0 from an empty pile.
  - `TowerDamaged`: `attacks_towers_system`, for each attack on a tower.
  - `TowerPlaced` and `TowerSold`: `confirm_tower_placement` and
    `TowerSales::sell`, the start and the end of a tower's record. A sale
    by right click (`sell_tower`) and one by the pile growing over the
    tower (`sell_towers_under_pile`) both write `TowerSold`.
- `stats::towers::TowerRecords` is what each placed tower did in the run,
  keyed by `TowerId`, and it outlives the tower. `count_tower_records`
  reads the records into it. No record carries an upgrade, a repair, or
  an aura's slow time: `apply_track_upgrade`, `apply_repair` and
  `slow_aura` add those where they happen. A `TowerBecameRubble` observer
  (`on_tower_rubble_stats`) counts rubble, and its time as rubble runs
  until a repair, a sale or the end of the run (`end_tower_records`, on
  leaving Playing). The tower panel shows it (`stats::panel`). Its damage
  dealt, kill points and damage taken are also kept per enemy type
  (`TowerRecord::matchups`, keyed by `EnemyName`).
- `stats::enemies::EnemyTypeRecords` is what happened to each enemy type
  in the run, keyed by `EnemyName`. Observers of `EnemySpawned`,
  `EnemyDied` and `EnemyEscaped` count the spawns (a Boss's split
  included), the leaks, the scrap lost and the time alive, from the
  `SpawnedAt` that an enemy gets on its spawn (on `Time<Virtual>`).
  `count_enemy_type_records` adds the damage of each `DamageDealt` under
  its tower type, or under its terrain apart from the towers. The kills of
  a type are `RunStats::kills`, not counted again.
- `stats::waves::WaveRecords` is what happened in each Classic wave and
  the Building phase before it. `write_wave_record` writes it as the wave
  leaves Defending, after the diagnostics close their window of it, so
  the wave's last frame is counted. It reads the diagnostics' counts of
  enemies and towers instead of counting them again, and takes the scrap,
  upgrades, repairs and per-tower deltas as differences of `RunStats` and
  `TowerRecords` over the round. The summary panel in the next Building
  phase shows it (`stats::summary`).
- `stats::report` builds the rows of the end-of-run tables of towers,
  enemy types and waves from `TowerRecords`, `EnemyTypeRecords` (with
  `RunStats::kills`) and `WaveRecords`, and prints them to the log on
  entering GameOver. The end-of-run screen (`ui::game_over`) only lays
  the rows out, one view at a time (`ReportScreen`).

## Diagnostics

`src/diagnostics/` (`GameDiagnosticsPlugin`, in every build) adds up the
records, some triggers and its own stuck check into `WaveDiagnostics`, the
open window. On `OnExit(PlayPhase::Defending)` the window becomes a
`WaveSummary`: an `info` line, a `warn` line listing the stuck enemies when
there are any, and `debug` lines per enemy kind. The summary goes into
`DiagnosticsHistory`. A Classic run gets one per wave. An Endless run gets
one, at its end.

- There is one stuck rule: `pathfinding::systems::stuck_reason`. Diagnostics,
  `check_stuck_enemies` and dev mode's Show pathing all call it. An enemy
  that stands still on purpose (a Raider in range of its target) carries
  `enemy::components::Engaged`, and the rule never counts it as stuck.
- `diagnostics::LastStep` is each enemy's cell and the time it entered it.
  Read it for "how long has this enemy stood still"; don't keep another
  copy.

## Spending Scrap

The pile (`PileScrap`) is also the wallet. A purchase asks
`pile::spending::Spending::can_afford` before it lowers `PileScrap`, and a
cost display colors its cost from `Spending::spendable`, so a refused
purchase also looks unaffordable. While a Classic wave runs, a purchase must
leave 1 scrap in the pile, so spending alone never loses the run (#103).

## Autosave

`src/save/` saves a Classic run as each Building phase starts, in the
`Autosave` resource, and `L` in the main menu loads it. The store is Bevy's
`bevy_settings`: `AutosaveStorePlugin` (only in `run()`) registers
`Autosave` and adds `SettingsPlugin`, and writes the file when `Autosave`
changes. Tests never add it: they insert `Autosave`.

- `SavedRun` (`save/run.rs`) holds what the run setup can't rebuild, and
  no tuning. It goes to TOML by reflection: strings for names, no
  `Option`, maps with string keys. The format is `SavedRun`, the game
  types it holds by reflection (`Terrain`, `TargetingMode`, `TowerStatus`,
  `Matchup`, `EnemyCounts`, `ScrapFlow`, `TowerCounts`), the blueprint
  names and the `UpgradeKind::LABEL`s: a change to any raises
  `SAVE_VERSION`.
- New run state that a Building phase has (a resource, a record field, a
  tower component) goes in `SavedRun`, and its `OnEnter(GameState::Playing)`
  setup reads `PendingLoad`, as `init_pile` and `init_stats` do. A time on
  the clock (`Time::elapsed_secs`) is saved from the run's start.
- A new upgrade track adds `TrackSavePlugin::<K>` next to its
  `apply_track_upgrade::<K>`. A load writes one `UpgradeApplied<K>` from
  tier 0 per track.
- A tower that a load restores carries `Restored` for its first frame. A
  system that reacts to an upgrade or a change of `TowerState` with an
  effect of play only (a flash, a sound, a trigger that is counted) skips
  a `Restored` tower; `settle_restored_towers` gives it its look.
- Placement and a load share `placement::PlaceTower`.

## Build Commands

```bash
just setup           # bootstrap a fresh clone (system libs, toolchain, git hooks, web tools)
just run             # run the game (dynamic linking for fast recompiles)
just check           # fast compile check
just clippy          # lint check (MUST pass with zero warnings before every commit)
just test            # run all tests (unit, integration, doctests)
just ci              # full CI check (format + clippy + tests)
just doc             # browse local API docs
just web-serve       # local web testing in browser (port 4000)
just release patch   # flight-check and open the release pull request; patch|minor|major (see RELEASING.md)
just release-publish # after its merge: tag the merge commit and create the GitHub release
```

## Dev Mode

- Dev code goes in `src/dev/`, behind `#[cfg(feature = "dev")]`. Only
  `src/lib.rs` refers to it; dev features hook into the game from inside
  `src/dev/`, and report their state through `DevToggles`.
- Dev keys are F-keys only (`F1`–`F10`, `F12`), never a gameplay key. Add
  each one as a row of `DEV_KEYS` in `src/dev/keys.rs`.
- The `no_dev_key_is_a_gameplay_key` test enforces it.

## Zero Warnings Policy

**Both `cargo check` and `cargo clippy` must produce zero warnings before every commit.**

- `clippy::too_many_arguments` and `clippy::type_complexity` are allowed crate-wide in `main.rs` (standard Bevy practice -- ECS systems use dependency injection)
- All other warnings must be fixed, not suppressed
- Remove unused code rather than keeping it "for later"

## Local Docs

After `cargo doc`, authoritative API docs are at:
- `target/doc/bevy/index.html`
- `target/doc/bevy_northstar/index.html`

When uncertain about ANY API, read these docs -- do not guess from training data.

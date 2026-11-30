# Changelog

## v0.10.0

- Keep on-screen text ASCII: the default font has no other glyphs (#169)
- Autosave a Classic run each Building phase, and load it with L (#167)
- Stats phase 2c: towers against enemy types, and an Enemies view in the end-of-run report (#166)
- Stats phase 2b: end-of-run report with tower and wave tables (#164)
- Show a tower's HP with one decimal in the tower panel (#163)


## v0.9.0

- Fix three small faults from #151: text color, shake between runs, a test goal (#160)
- Stats phase 2a: per-wave records and a post-wave summary (#157)
- End a shot in flight with its wave, and short-lived effects with the run (#155)
- Let a tower type's stats.ron override the shared tower rules (#156)
- Kill points: share each kill between the towers that damaged the enemy (#154)
- Rename the Magnet pickup upgrade (M) to Pickup (#153)


## v0.8.0

- Stats phase 1: per-tower records and a stats section in the tower panel (#146)
- Raiders hunt towers: a wave enemy that attacks the maze itself (#145)
- Diagnostics: per-wave summaries of enemies, pathfinding failures, stuck enemies and towers (#144)
- Tuning data, part 3: shared tower rules (upgrade tiers, HP, repair, sell) in RON files (#143)
- End the release pull request with its Issue and Milestone trailers (#142)


## v0.7.0

- Tuning data, part 2: tower stats in RON files that reload while the game runs (#133)
- Give each tower, enemy and projectile its own shape (#129)
- Credit kills, scrap pickups, scrap theft and damage to towers (#131)
- Grow the pile from the scrap collected, not from the wallet (#126)
- Keep the last scrap in the pile while a Classic wave runs (#128)
- Use 999999 as the release issue of the release test and its docs (#138)
- Build Windows, Mac and Linux releases next to the web build (#135)
- Weaken a damaged tower's AoE blast, and fix two GAMEPLAY.md mismatches (#125)
- Skip the empty unit-test binary of src/main.rs (#136)
- Dev mode: Show pathing (F2) draws each enemy's traveled and remaining route (#130)
- Release through a pull request: just release opens it, just release-publish tags its merge (#127)
- Keep only line tables of debug info in the builds of riff sessions (#132)
- Document that Chain Lightning pierces Boss armor, and pin it with a test (#124)
- Give each session a writable cargo home on a shared volume (#122)


## v0.6.0

- Credit every point of enemy damage to its source, with projectile hits through observers (#113)
- Pin the session image built on main in riff.toml (#118)
- CI: cancel in-progress runs only for pull requests, so runs on main finish (#117)
- Add a session image with Rust and Bevy's build libraries (#110)
- Dev mode scaffolding: a dev feature, F-key dev keys, a DEV indicator (#112)
- Tuning data, part 1: enemy stats in RON files that reload while the game runs (#115)
- Name the quit key only in builds that can quit (#111)
- CI: give the Clippy and Test jobs their own Rust cache keys (#107)
- Bring GAMEPLAY.md up to date with the code (#108)
- Keep an enemy's own color when a hit lands during its damage flash (#109)
- Set up riff (#85)
- End a Classic run with a win screen after the last wave
- Remove the Raider enemy until it can be made real (see #82)
- Make `just release` publish step robust to API errors and stale deploys


## v0.5.0

- Update CLAUDE.md API reference for Bevy 0.20
- Update to Bevy 0.20 and bevy_northstar 0.8
- Update to Bevy 0.19 and bevy_northstar 0.7
- Update compatible dependencies and CI actions
- Turn off asset file watching in test apps


## v0.4.1

- Take patch/minor/major for `just release` instead of a version string
- Add release pre-flight checks and keep Cargo.lock in step
- Add `just setup` to bootstrap a fresh clone
- Refactor enemies into self-contained modules (parallel to issue #81)


## v0.4.0

- Step 10: Mortar acceptance scaffold (issue #81 acceptance)
- Step 9: Lifecycle EntityEvents + per-capability ring observers (issue #81)
- Step 8: TowerTier → UpgradeTrack<Primary>; primary upgrade via track machinery (issue #81)
- Step 7: PanelSections registry + targeting/magnet/repair/sell sections (issue #81)
- Step 6: Generic UpgradeKind / UpgradeTrack<K>; migrate Magnet (issue #81)
- Step 5: TowerWantsToFire event + default observer (issue #81)
- Step 4: Delete BaseStats, BaseMagnetRange, BaseArcRange (issue #81)
- Step 3: Tier-scaling via TierChanged message + per-capability scalers (issue #81)
- Step 2: Make Turret/SlowOnHit/ChainLightning authoritative; delete legacy (issue #81)
- Step 1: Add Turret aggregate + TowerColor (issue #81)
- Refactor tower modules to be fully self-contained
- Bump grid from 1.0.0 to 1.0.1 in the cargo group across 1 directory (#80)
- Upgrade actions/checkout v4 → v6 to fix Node.js deprecation warnings
- Use gh run watch with cancelled-run filtering for visible CI output
- Fix: dereference annotated tag to commit SHA for CI lookup
- Use annotated tags for --follow-tags compatibility
- Ship: skip commit when tree is clean (resume case)
- Poll for CI success on SHA instead of watching a specific run
- Fix CI race: single push with --follow-tags
- Quiet git output in release ship recipe
- Release v0.3.5
- Add early release guard, quiet CI output, watch deploy workflow


## v0.3.5

- Add early release guard, quiet CI output, watch deploy workflow


## v0.3.4

- Refactor just release into composable idempotent recipes


## v0.3.3

- Automate release process into single just release command
- Disable Bevy default features to trim unused dependencies


## v0.3.2 — Release Process

### Infrastructure

- **Release flight-check recipe** — `just release vX.Y.Z` validates clean tree, tag, version, changelog, and CI before creating GitHub release.
- **Local web testing** — `just web-serve` serves web build at localhost:4000 for browser testing.
- **Release workflow trigger** — Changed from tag push to GitHub release publish, gating itch.io deploys behind explicit human action.
- **RELEASING.md** — Documented pre-release, cut, and post-release checklists.

## v0.3.1 — WASM Terrain Fix

### Bug Fixes

- **Fixed terrain not generating on WASM/web builds** — `generate_terrain` queried for the `OrdinalGrid` entity before `spawn_nav_grid`'s deferred commands were applied. The single-threaded WASM executor scheduled these without a sync point, causing a silent early return. Fix: added explicit `.after(spawn_nav_grid)` ordering.

## v0.3.0 — Codebase Quality Pass

### Bug Fixes

- **Fixed enemy freeze on mid-game tower placement** (#66) — Enemies froze when towers were placed during the defend phase. Root cause: `recalculate_enemy_paths` wasn't clearing stale path state correctly.
- **Fixed camera pan jump when cursor re-enters window** (#25) — Camera snapped unexpectedly when the mouse pointer moved back into the window.
- **Fixed negative grid coords in pile visual update** (#46) — Guard against underflow when updating pile visuals near grid edges.
- **Fixed leaked particle and AoE burst entities** (#51) — Particle and burst entities were never despawned, accumulating indefinitely.
- **Balanced first boss wave to be winnable** (#13) — Tuned boss wave parameters so the first boss encounter is survivable.
- **Fixed hardcoded sell refund and tier index bounds** (#15) — Sell refund now uses actual tower cost; added bounds check on upgrade tier index.

### UI Polish

- **Targeting legend, ESC quit confirmation, HUD toggle** (#12, #70, #72) — Added a targeting-mode legend overlay, ESC key quit confirmation dialog, and a key to toggle the HUD.

### Refactors

- **Codebase-wide pure-function extraction** — Extracted testable pure functions from ECS systems across every module: enemy, tower, economy, wave, particles, audio, camera, terrain, pathfinding, projectile, shader, grid, stats, UI, endless, and pile.
- **Data-driven enemy stats** (#33) — Consolidated `EnemyType` stats into a single data-driven lookup table.
- **Event-based audio** (#19, #20, #21) — Refactored audio to trigger from events/observers instead of inline system logic.
- **Entity builders in test helpers** (#26) — Builder pattern for spawning test entities, reducing boilerplate.
- **Shared 2D rotation helpers** — Extracted common rotation logic, adopted official Bevy pattern.
- **Named constants, dead code removal, DRY helpers** — Across all modules: magic numbers replaced with named constants, unused code deleted, duplicated helpers consolidated.

### Infrastructure

- **Justfile build system** — Added `just run/check/clippy/test/ci/doc` recipes with dynamic linking for fast recompiles.
- **Upgraded rand 0.9 → 0.10, getrandom 0.3 → 0.4**
- **CI fixes** — Consolidated duplicate workflows, fixed doctest linker errors.
- **README updates** — Added Fedora/Arch Linux prerequisites and tracing tips.

### Testing

- **364 tests** (up from 62) — Unit and integration test coverage added to every module.

## v0.2.2 — Pathing Fix & Event Cleanup

### Bug Fixes

- **Fixed tower placement not changing enemy pathing** (#11) — Enemies walked through towers placed mid-game. Root cause: `recalculate_enemy_paths` inserted a new `Pathfind` but left stale `Path` and `NextPos` components. bevy_northstar's `next_position` system immediately popped the next waypoint from the old path. Fix: remove both `Path` and `NextPos` before re-inserting `Pathfind`.
- **Fixed double tower destruction sound** (#14) — `brute_attack_towers` no longer plays `tower_destroyed`; `on_tower_becomes_rubble` owns it.

### Refactors

- **Simplified enemy lifecycle** — `EnemyState` reduced to just `Approaching | Fleeing`. Removing the `Enemy` component IS the death transition; `DeathAnimation` serves as the implicit corpse marker. `check_wave_complete` uses `enemies.is_empty()` (O(1)) instead of iterating all enemies.
- **Extracted events** — `WaveComplete` event separates detection from outcome handling. `EnemyDied` and `EnemyEscaped` events with observers for sound, particles, and screen shake.
- **Deduplicated targeting** — Shared `best_target_from` function replaces duplicated `find_chain_target` logic.

### Infrastructure

- **62 tests** — added 2 regression tests for #11; net decrease from 68 due to dead-state tests removed when the enemy lifecycle was simplified

## v0.2.1 — State Machines & Game Over Fix

### Refactors

- **Enemy state machine** — Replaced scattered marker components (`EnemyPhase`, `Dead`, `Dying`) with a unified `EnemyState` enum (Approaching, Fleeing, Dying, Dead). Systems use `is_alive()` helper instead of fragile `Without<>` chains. Eliminated 30+ query filters across 11 files.
- **Tower state machine** — Replaced `Placing` and `TowerRubble` markers with a `TowerState` enum (Placing, Active, Rubble). Systems use `is_operational()`/`is_placed()` helpers. Eliminated 22 query filters across 6 files.
- **Removed enemy wandering** — Enemies that reach an empty pile now flee to the edge instead of wandering aimlessly. Removed `SearchWander` component and related systems. Net -159 lines.

### Bug Fixes

- **Fixed game over deadlock** (#10) — Root cause was enemies wandering on an empty pile forever, blocking game over. With wandering removed, every enemy resolves (flees or dies). Game over check: pile=0, no drops, no stolen scrap, no alive enemies, no spawn queue.

### Infrastructure

- **68 tests** (up from 57), covering state machine helpers, game over corner cases, and all existing functionality

## v0.2.0 — Testing Foundation & Game Over Fix

### New Features

- **Per-tower targeting modes** — Closest, Lowest HP, Highest HP, and Furthest Along Path, selectable via a radial menu on each tower (#7)
- **Tower damage & repair** — Brutes now attack towers, degrading their effectiveness. Damaged towers fire slower; destroyed towers become rubble that can be repaired (#8)
- **Magnet upgrades** — Each tower has its own scrap collection radius upgrade path, 3 tiers (#6)
- **Endless mode** — Continuous spawning with scaling difficulty and run stats tracking (#4)
- **Sound & particles** — Procedural audio for all tower types, enemy deaths, and scrap collection. Death particles, boss screen shake, and spawn animations (#5)
- **Terrain types** — Rubble (impassable), puddles (slow), and radioactive zones (damage over time) (#3)

### Bug Fixes

- **Fixed game over deadlock** (#10) — When enemies stole all scrap and the pile emptied, remaining enemies would wander the empty pile forever and game over never triggered. This bug regressed 3 times because there were no tests to catch it. Simplified the bankruptcy check: pile empty + no scrap on ground = game over.
- **Fixed slow effects not applying** (#9) — System execution order wasn't guaranteed, so slow effects from tar pits and puddles sometimes didn't take effect.

### Infrastructure

- **57 tests** covering pile math, grid conversions, tower health, targeting, enemy stats, wave generation, and ECS systems (pile state, wave completion, game over, slow aura, turret targeting)
- **Extracted lib.rs** from binary crate to enable integration testing
- **Test helpers module** with headless app setup, mock sound assets, and pile initialization utilities
- **GitHub Actions CI** running clippy, tests, and format checks on every push and PR

## v0.1.0 — Initial Release

First playable release with core tower defense gameplay: open-field mazing, scavenging economy, wave system, 6 tower types, 4 enemy types, and grid-based pathfinding.

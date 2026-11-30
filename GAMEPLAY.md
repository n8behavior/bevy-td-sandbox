# Scrap Defence - Gameplay Guide

![Scrap Defence](cover-image.png)

A post-apocalyptic tower defense where you defend your scrap pile from waves of mutants on a procedurally generated open field. No fixed paths — you maze the enemies with your towers.

Two game modes are available from the main menu:
- **Classic Mode** (SPACE) — 20 waves with building phases between each
- **Endless Mode** (E) — Continuous survival with escalating difficulty (see [Endless Mode](#endless-mode) below)

A Classic run saves itself between waves, and **L** in the main menu loads it (see [Autosave and Load](#autosave-and-load)).

## The Basics (Classic Mode)

You start with **250 scrap** and a pile in the center of the map, which grows as you collect scrap (see [The Pile](#the-pile)). Enemies spawn from the edges and path toward your pile. If they reach it, they **steal scrap and flee**. If your pile hits zero and there's no scrap left anywhere, it's game over.

The game alternates between two phases:

- **Building** — Plan your maze between waves. Press **Enter** to start the next wave.
- **Defending** — Towers fire automatically. The wave ends once every enemy has spawned, no enemy is left (killed or escaped), and no scrap drop is left (collected or expired).

You can place, sell, upgrade, and repair towers in either phase. Your pile is also your wallet, and a wave that ends with an empty pile loses the run. So during **Defending**, a purchase (placing, upgrading, or repairing a tower) must leave at least **1 scrap** in your pile: spending alone can't lose the run, only enemies can empty your pile. A cost that would take your last scrap shows in red in the tower palette and the upgrade panel, and the purchase is refused. Selling is always allowed, and in Building you can spend down to 0.

There are **20 waves** of increasing difficulty. Clear the last one and the run ends on a **YOU SURVIVED** screen.

## Controls

| Input | Action |
|-------|--------|
| **1-7** | Select tower type |
| **Left Click** | Place selected tower / Inspect placed tower |
| **Left Click** (targeting button) | Set the inspected tower's targeting mode |
| **Right Click** | Sell tower (60% refund) |
| **U** | Upgrade inspected tower |
| **M** | Upgrade pickup tier (inspection) |
| **L** | Upgrade reload (inspected Mortar) |
| **R** | Repair inspected tower |
| **Escape** | Close inspection / Deselect tower |
| **Escape x2** | Quit game (desktop only; confirmation banner appears after first press) |
| **F11** | Toggle fullscreen (desktop only) |
| **Tab** | Toggle HUD panels on/off / Next view (end-of-run screen) |
| **Enter** | Start next wave (Building phase) |
| **L** (main menu) | Load the autosave of a Classic run |
| **Space** | Return to main menu (end-of-run screen) |
| **← / →** | Turn the page of the Towers table (end-of-run screen) |
| **Scroll Wheel** | Zoom in/out |
| **Middle Mouse Drag** | Pan camera |
| **Home** | Reset camera |

## Shape Legend

Each tower and enemy type has its own shape, so you can tell them apart at a glance. The build palette and the wave preview show each type's shape next to its name.

| Tower | Shape |
|-------|-------|
| **Scrap Gun** | Square |
| **Tar Pit** | Ring: the hole says enemies walk through it |
| **Explosive** | Thick plus |
| **Railgun** | Pill: a long barrel that turns to aim |
| **Scrap Magnet** | Horseshoe, open at the top |
| **Chain Lightning** | Diamond |
| **Mortar** | Hexagon |

| Enemy | Shape |
|-------|-------|
| **Shambler** | Circle |
| **Runner** | Arrowhead, pointing where it runs |
| **Brute** | Wedge (a triangle), pointing where it walks |
| **Boss** | Star |
| **Raider** | Crescent, open toward where it walks |

- Every projectile is round. An Explosive shot is larger than a Scrap Gun shot, and a Railgun shot is a long ellipse that flies lengthwise.
- Scrap drops are small gold squares.
- Color shows the rest: a tower brightens with each upgrade tier and darkens as it takes damage. Rubble is grey and keeps its shape, so you can see what you are repairing.

## Towers

Towers block enemy pathing (except Tar Pit), so placement is how you build your maze. You must always leave at least one path from every map edge to your pile.

| # | Tower | Cost | Damage | Range | Fire Rate | Special |
|---|-------|------|--------|-------|-----------|---------|
| 1 | **Scrap Gun** | 50 | 10 | 80 | 1.0s | Reliable all-rounder |
| 2 | **Tar Pit** | 75 | 0 | 70 | Aura | **Slow** — 40% speed at the center, enemies walk through |
| 3 | **Explosive** | 125 | 25 | 100 | 3.3s | **AOE** — 25 damage in a 70-unit blast radius |
| 4 | **Railgun** | 150 | 50 | 160 | 5.0s | Long range sniper |
| 5 | **Scrap Magnet** | 100 | 0 | 90 | Aura | **Pulls enemies + slows** — 50% speed at the center |
| 6 | **Chain Lightning** | 125 | 20 | 90 | 2.0s | **Chain** — arcs between enemies, 70% falloff |
| 7 | **Mortar** | 200 | 35 | 130 | 3.0s reload | **AOE** — 35 damage in a 90-unit blast radius |

**Tar Pit** is unique — it doesn't block pathing, so you can place it directly on enemy routes. It deals no damage.

**Tar Pit** and **Scrap Magnet** slows are strongest at the tower and fade with distance. An enemy right on a Tar Pit moves at 40% of its speed (a 60% slow), and one right on a Magnet at 50%. At the edge of the range the slow fades to nothing.

**Scrap Magnet** deals no damage but pulls enemies toward it and has the widest scrap collection range of any tower (90 units vs 30 for other towers).

**Chain Lightning** arcs between clustered enemies — each bounce does 70% of the previous hit's damage. Arc range increases with upgrades (60 → 80 → 100 units). It pierces armor: every hop deals its full damage to an armored Boss.

**Mortar** is heavy artillery. Its turret cooldown is only 0.5s, but after every shot it reloads for 3.0s, and the cooldown runs out during the reload — so in practice it fires once per reload. Upgrade the reload with **L** (see [Mortar Reload Upgrades](#mortar-reload-upgrades)).

An **AOE** shot (Explosive, Mortar) hits its target for full damage, and the blast hits the other enemies nearby: full blast damage at the point of impact, falling off to zero at the edge of the radius.

All towers automatically collect nearby scrap drops.

## Tower Upgrades

Click a placed tower (when no tower type is selected) to inspect it. Press **U** to upgrade.

Towers have **3 tiers**. Each upgrade boosts stats and brightens the sprite:

| Tier | Damage | Range | Cooldown | Cost |
|------|--------|-------|----------|------|
| 1 (base) | 1.0x | 1.0x | 1.0x | — |
| 2 | 1.4x | 1.1x | 0.85x (~18% more shots) | 100% of base cost |
| 3 | 2.0x | 1.2x | 0.7x (~43% more shots) | 150% of base cost |

Each tier also scales what the tower has of these:

| Tier | AOE Radius | Slow | Tower HP |
|------|------------|------|----------|
| 1 (base) | 1.0x | 1.0x | 1.0x |
| 2 | 1.15x | 0.85x | 1.4x |
| 3 | 1.3x | 0.7x | 2.0x |

The slow multiplier applies to the enemy's speed multiplier, so lower is a stronger slow: a tier-3 Tar Pit holds enemies at its center to 28% speed instead of 40%.

Selling an upgraded tower refunds **60% of total investment** (base cost + all upgrade costs).

## Pickup Upgrades

Every tower has a scrap collection aura that pulls nearby drops. Press **M** while inspecting a tower to upgrade its pickup tier, increasing collection radius independently from stat upgrades.

| Pickup Tier | Cost | Collection Radius |
|-------------|------|-------------------|
| 0 (base) | -- | 30 units |
| 1 | 25 | 45 units (+50%) |
| 2 | 50 | 60 units (+100%) |
| 3 | 75 | 75 units (+150%) |

**Total investment for max pickup: 150 scrap.**

The **Scrap Magnet** tower has built-in max collection (90 units) and no pickup upgrade: its panel shows **PICKUP: MAX**. Its collection range scales with stat upgrades instead.

Pickup upgrade costs are included in the sell refund calculation (60% of total investment).

## Mortar Reload Upgrades

The Mortar has one more upgrade track of its own. Press **L** while inspecting a Mortar to shorten its reload:

| Reload Tier | Cost | Reload |
|-------------|------|--------|
| 0 (base) | -- | 3.0s |
| 1 | 60 | 2.25s (0.75x) |
| 2 | 120 | 1.5s (0.5x) |

Reload upgrade costs are included in the sell refund calculation too.

## Tower Health and Repair

Enemies can wreck your towers. Every tower except the Tar Pit has hit points: **3x its base cost** (a Scrap Gun has 150 HP, a Mortar 600). Stat upgrades raise max HP (see above). The Tar Pit has no HP, so nothing can damage it.

**Brutes** hit the nearest tower within 30 units for **20 damage every 1.5s**. **Raiders** hit it for **25 damage every 1.125s**, also within 30 units.

A damaged tower works less well — its shots hit for less (the blast of an AOE shot too), it fires slower, and its slow is weaker:

| Tower HP | Strength |
|----------|----------|
| Above 50% | Full |
| Above 25%, up to 50% | 0.75x |
| Up to 25% | 0.5x |
| 0 | Rubble — stops working |

The sprite darkens as the tower degrades. At 0 HP the tower turns into grey **rubble**: it stops firing, slowing, and collecting scrap, but it still blocks enemy paths. Rubble can't be upgraded until it's repaired.

Press **R** while inspecting a damaged tower to repair it to full HP:

| Tower State | Repair Cost |
|-------------|-------------|
| Damaged | 30% of base cost |
| Rubble | 50% of base cost |

Repairs don't count toward the sell refund — only the placement and upgrade costs do.

## Targeting Modes

Towers with active targeting (Scrap Gun, Explosive, Railgun, Chain Lightning, Mortar) can be set to one of four targeting priorities. Inspect a tower, then click one of the targeting buttons in its panel.

| Icon | Mode | Behavior |
|------|------|----------|
| **C** | **Closest** | Nearest enemy to the tower |
| **L** | **Lowest HP** | Enemy with least current HP *(default)* |
| **H** | **Highest HP** | Enemy with most current HP |
| **F** | **Furthest Along** | Enemy closest to reaching the pile |

The selected mode is shown as a letter on the tower sprite. Targeting persists across Building and Defending phases.

**Tar Pit** and **Magnet** are aura towers that affect all enemies in range — they have no targeting mode.

For **Chain Lightning**, the targeting mode determines which enemy gets hit first. The chain then arcs to the nearest unhit enemies regardless of mode.

## Tower Stats

The panel of an inspected tower also shows what the tower has done in this run, in three lines below its upgrade line:

```
KILLS 12.4  DMG 840  TAKEN 60
COST 150  RETURN 95  NET -55
PAID OFF: wave 7
```

- **KILLS** are kill points, with one decimal. Each kill is worth 1 point, shared between everything that damaged the enemy, by the health each one took from it. A tower that dealt 50 of a 200 HP enemy's damage gets 0.25, whichever tower gave the killing blow. A Boss regenerates, so its towers deal more than its HP; the points of a Boss kill still add up to 1. Damage from radioactive terrain keeps its share, and no tower gets it. Slowing an enemy earns no points.
- **DMG** is the health the tower took from enemies, after armor, and not the damage past their last HP.
- **TAKEN** is the damage enemies did to the tower. The Tar Pit has no HP, so it shows no TAKEN.
- The Tar Pit and the Scrap Magnet show **SLOWED** in place of KILLS and DMG: the time enemies spent inside their slow aura while the tower worked. Two enemies inside for 1s count 2s. Rubble slows nothing, so it adds no time.
- **COST** is everything spent on the tower: its placement, each upgrade (U, M and L), and each repair.
- **RETURN** is the scrap that reached your pile because of the tower:
  - the drops of the enemies it gave the killing blow, whoever picks them up: your pile, this tower or another tower
  - the drops of other towers' kills that this tower picked up

  A drop that the tower killed and picked up itself counts once. A drop that expires counts for no tower. A sale adds the refund to the tower's return.
- **NET** is RETURN minus COST, in scrap.
- **PAID OFF** shows when NET first reached 0: the wave in Classic, or the run time (mm:ss) in Endless. It stays, even if an upgrade later takes NET below 0 again. Until then it shows **not yet**.

While the panel is open, the lines update twice a second.

## Enemies

| Type | HP | Speed | Loot | Appears |
|------|----|-------|------|---------|
| **Shambler** | 50 | 40 | 10 | Wave 1+ |
| **Runner** | 30 | 80 | 15 | Wave 3+ |
| **Brute** | 150 | 25 | 30 | Wave 6+ |
| **Raider** | 80 | 55 | 25 | Wave 8+ |

**Brutes** attack towers on their way to the pile (see [Tower Health and Repair](#tower-health-and-repair)).

**Raiders** hunt your towers instead of the pile. A Raider walks to the nearest working tower that it can reach (never a Tar Pit, which has no HP), stops beside it, and hits it until it is rubble, then goes for the next one. On its way it also hits the towers it passes, as a Brute does. It picks again when you place or sell a tower, so a new tower closer to it draws it off. When no tower is left that it can reach, it goes for the pile instead: it steals scrap and runs like the others. Waves from 8 on bring 2 Raiders, rising to 5 by wave 19. Keep scrap for repairs (**R**).

Enemies get tougher each wave: **+15% HP** and **+5% speed** per wave. Spawn rate also increases — starting at 1.5s between spawns and dropping by 0.05s each wave, down to 0.6s by wave 19. Boss waves use a 1.0s interval.

### Boss Waves

Every 5th wave (**5, 10, 15, 20**) is a **solo boss wave** — one massive enemy replaces the regular horde.

| Stat | Value |
|------|-------|
| **Base HP** | 350 |
| **Speed** | 20 |
| **Loot** | 150 scrap |
| **Size** | 28 px (largest enemy) |

Every boss has **all three traits**:

| Trait | Effect | Counter |
|-------|--------|---------|
| **Regeneration** | Heals +5 HP/sec | Sustained DPS — don't rely on chip damage |
| **Armor** | -5 damage per projectile or blast hit (minimum 1). Chain Lightning pierces armor, and radioactive terrain ignores it | Chain Lightning and high-damage towers (Railgun, Explosive, Mortar) |
| **Splitting** | Spawns 3 Shamblers on death | Keep defenses up after the boss drops |

Boss HP scales with wave progression like regular enemies (+15% per wave), so the wave-20 boss has nearly 4x the base HP.

When killed, enemies drop scrap on the ground. Drops last **10 seconds** (they blink before expiring), so tower placement near kill zones matters for collection.

If an enemy reaches your pile, it grabs scrap (up to its loot value) and runs for the nearest edge. Kill it before it escapes or that scrap is gone for good.

## The Pile

Your pile sits at the center of the map. It starts as one cell and grows with the junk you haul in, so it takes more ground as the run goes on. Build too close and the pile takes your towers; build too far out and your defenses are stretched.

**What grows it:** your starting scrap plus every scrap drop you collect. Spending, sale refunds and theft don't change its size, so building never shrinks it and letting enemies steal never frees up space. The pile never shrinks.

**How big it gets:** the pile is a circle with one cell of area for every 300 scrap taken in. It grows a whole ring at a time, and stops at radius 3:

| Scrap taken in | Radius | Cells |
|----------------|--------|-------|
| Under 943 | 0 | 1 |
| 943 | 1 | 5 |
| 3,770 | 2 | 13 |
| 8,483 | 3 (largest) | 29 |

A Classic player who collects every drop reaches radius 1 after about wave 6, radius 2 after wave 12, and radius 3 near the end of the run. In Endless, which starts at 400 scrap, the first ring comes after 543 scrap collected. Terrain never spawns within 3 cells of the center, so the pile never covers terrain.

**When it grows:** in Classic, only when a Building phase starts, so your maze never changes under a running wave. In Endless, as soon as the scrap taken in passes a step.

**The preview:** in Classic during Building, and always in Endless, the cells the pile takes next are tinted a lighter pile color, and the HUD shows **Pile grows in N**: the scrap still to collect. Neither shows once the pile is at its largest.

**Towers in its way:** you can't build on the pile. When the pile grows over a tower, working or rubble, the tower is sold for the normal refund (60% of total investment), as if you had right-clicked it.

## Economy Tips

- Right-click a placed tower to sell it for **60% of total investment** — useful for reshaping your maze mid-game.
- Upgrading towers is more scrap-efficient than placing new ones — a max-tier ScrapGun costs 175 total but hits for 2x damage.
- Killing enemies is your only income — don't let drops expire.
- Tower scrap collection auras pull nearby drops automatically. So does your pile, within 135 units of its center.
- Scrap Magnets have 3x the collection range of other towers — great near kill zones.
- The **Pile** number in the HUD is your scrap to spend. Spending it never shrinks the pile. If it empties, you lose.
- Enemies that escape with stolen scrap permanently reduce your total economy.

## Map

The grid is procedurally generated each game with **terrain clusters** covering ~8% of the field, creating natural hazards to play around.

| Terrain | Passable? | Effect | Color |
|---------|-----------|--------|-------|
| **Rubble** | No | Blocks movement and placement | Grey-brown |
| **Puddle** | Yes | 30% slow to enemies | Blue-grey |
| **Radioactive** | Yes | ~8 DPS to enemies | Green |

No towers can be placed on any terrain type. Rubble creates chokepoints like walls. Puddles and radioactive zones are passable — enemies walk through them but suffer the effect. A puddle holds enemies to 70% speed across its whole area — weaker than a Tar Pit at its center (40% speed), but it comes free.

## Endless Mode

Select **Endless Mode** from the main menu by pressing **E**. This is a continuous survival challenge — no waves, no building phases. How long can you last?

### How It Works

- Enemies spawn **continuously** from the start — there are no breaks
- As in Classic, you can **place, sell, upgrade, and repair towers at any time**. Unlike a Classic wave, a purchase may spend your last scrap
- You start with **400 scrap** (1.6x Classic's 250) to build an initial maze
- Spawn rate **accelerates** over time — starting at 1.5s between spawns, dropping to 0.25s

### Difficulty Ramp

Enemy types escalate over time:

| Elapsed Time | Enemies |
|-------------|---------|
| **0:00+** | Shamblers only |
| **1:00+** | Runners mix in (~30%) |
| **2:30+** | Brutes mix in (~15%) |
| **4:00+** | Raiders mix in (~10%, rising to 15%), hunting your towers |
| **5:00+** | Bosses appear (rare, with all three traits) |

Stats scale with elapsed time: every 30 seconds of survival counts as one wave, so enemies gain **+15% HP** and **+5% speed** per 30 seconds — the same per-wave curve as Classic.

## After Each Wave

In Classic, the Building phase after a wave shows a summary of that wave at the top left, below the HUD bar:

```
== WAVE 7 DONE (1:42) ==
Kills 38   Leaked 2 (Runner 2)
Scrap +410 picked up   -350 spent   +30 refunds
Lost: 25 stolen, 15 expired
Pile 240 -> 310
Towers: +2 placed, 1 upgraded, 1 lost, 1 repaired, 0 sold
Top: Railgun #1 820 dmg, ScrapGun #3 400, Explosive #2 380
Idle: Magnet #1, TarPit #2
```

- It counts the wave and the Building phase before it, so what you spend, place and sell between waves shows in the next wave's summary. The time in the title is the wave's alone.
- **Leaked** counts the enemies that escaped, by type. **Lost** is scrap gone for good: **stolen** is what escaping thieves carried off the map, and **expired** the drops that nothing picked up in time.
- **Pile** is your scrap when the Building phase before the wave started, and when the wave ended.
- **Towers:** **upgraded** counts each upgrade bought (U, M or L), **lost** the towers turned to rubble, and **repaired** each repair bought.
- **Top** names the 3 towers that dealt the most damage in that wave. **Idle** names the towers you still have that dealt no damage, picked up no scrap and slowed nothing in that wave: up to 3, then "and N more". A tower is named by its type and number: **ScrapGun #3** is the third Scrap Gun of the run.
- Tab hides it with the other panels, and it goes when the next wave starts. There is none before wave 1, after the last wave or a lost one (the end-of-run screen shows then), or in Endless.

## Autosave and Load

A Classic run saves itself at the start of each Building phase: before wave 1, and after each wave. You can quit at any time and go on later from the main menu.

- There is **one autosave**. A new Classic run replaces it at its first Building phase, and the end of a Classic run, won or lost, clears it. An Endless run never saves, and leaves a Classic autosave alone.
- With an autosave, the main menu shows a **Load** line under the modes, with the wave, the scrap in your pile and the towers on the field (rubble included):

  ```
  [L] Load: Wave 5, 340 scrap, 12 towers
  ```

  Press **L** to load it.
- A load starts at the **Building phase** of the autosave. If you quit during a wave, you start that wave again from its Building phase: the wave is not saved.
- A load brings back the map and its terrain, your pile, the wave, every tower (its type, cell, upgrade tiers, HP, rubble and targeting mode), the run's stats, the records of each tower and each enemy type that the end-of-run report shows, and the summary of the wave before. Selling a loaded tower refunds the same share of what you paid for it and its upgrades as before the save.
- A loaded tower takes the tower values of the game you load it in. With the same version of the game, it is the tower you saved.

The autosave is a file, `autosave.toml`:

| Platform | Where |
|----------|-------|
| **Windows** | `%LocalAppData%\io.github.n8behavior.bevy-td-sandbox\autosave.toml` |
| **macOS** | `~/Library/Preferences/io.github.n8behavior.bevy-td-sandbox/autosave.toml` |
| **Linux** | `~/.config/io.github.n8behavior.bevy-td-sandbox/autosave.toml` (under `$XDG_CONFIG_HOME` when it is set) |
| **Web** | The browser's local storage for the game's site, under the key `io.github.n8behavior.bevy-td-sandbox-autosave`. Clearing the site's data deletes it. |

Delete the file to delete the autosave. An autosave that the game can't load is ignored and cleared, and the main menu shows no Load line: a file edited by hand into an unknown tower, a cell off the map or a tier past the top, a file from another save version, or a file that is not a save.

## End-of-Run Stats

When a run ends, a report screen shows **GAME OVER** when your pile ran dry, or **YOU SURVIVED** when a Classic run cleared all 20 waves. Below the title it shows one view at a time. Press **Tab** to show the next view: Summary → Towers → Enemies → Waves in Classic, Summary → Towers → Enemies in Endless. Each time you enter the screen, it opens on the Summary.

- **Summary:** the run's totals.
  - **Waves Survived** (N / 20) in Classic, or **Survival time** (mm:ss) in Endless
  - **Total kills** broken down by enemy type
  - **Scrap collected** and **scrap spent**
  - **Towers placed** and **towers sold**
- **Towers:** a table of every tower of the run, sold and rubble towers included, the most damage dealt first (towers that dealt the same damage are in the order you placed them). It shows 12 towers a page: **←** and **→** turn the page, and the line below the table says which page it is ("page 2/3"). The columns:
  - **Tower:** its kind, number and cell, e.g. "ScrapGun #3 (61, 7)"
  - **Status:** Active, Rubble or Sold, as the run ended
  - **Cost**, **Return**, **Net** and **Paid off**, as in the tower panel. Paid off is "never" for a tower whose net never reached 0.
  - **Kills:** its kill points, with one decimal
  - **Damage** dealt and damage **Taken**
  - **Best vs:** the enemy type it dealt the most damage to, with that type's share of its damage, e.g. "Brute 70%". It is "-" for a tower that dealt none.
  - **Rubbled:** the times it turned to rubble, and how long it was rubble, e.g. "2 (1:05)". A tower that was still rubble at the end of the run counts until the end.
  - **Repairs:** the repairs bought, of a damaged tower or of rubble
- **Enemies:** a table with a row per enemy type of the run, the type that spawned the most first. The columns:
  - **Enemy:** the type, e.g. "Runner"
  - **Spawned:** the enemies of that type that spawned, the Shamblers that a Boss leaves behind included
  - **Killed** and **Leaked:** the ones killed, and the ones that escaped off the map
  - **Scrap lost:** the scrap its escaping thieves carried off the map
  - **Avg alive:** the average time from spawn to death or escape, e.g. "0:21". Enemies still on the field when the run ended don't count. It is "-" when none died or escaped.
  - **Top tower type:** the tower type that dealt that enemy type the most damage, with its share of all the damage the type took, e.g. "Railgun 64%". Terrain damage (a Radioactive cell) counts in the total, but is no tower type. It is "-" when no tower damaged the type.
- **Waves** (Classic only): a table with a row per wave played, the wave that ended the run included. The columns are the wave, its time, the kills, the enemies that leaked, the scrap picked up and spent, the scrap lost (stolen and expired), the pile at the start of the round and at the end of the wave, and the towers that turned to rubble.

Press **Space** to return to the main menu.

The Towers, Enemies and Waves tables are also printed to the log at `info` level when the run ends, one line per row, so every playtest leaves a record. On the web build they go to the browser console.

## Audio & Visual Feedback

The game provides audio and visual cues for key events:

**Sound Effects** — Each tower that fires (Scrap Gun, Explosive, Railgun, Chain Lightning, Mortar) has a distinct firing sound; the aura towers (Tar Pit, Magnet) are silent. Enemy deaths, scrap drops, and scrap collection all have audio cues, and so do Brute and Raider attacks on towers, destroyed towers, and repairs. In Classic only, boss spawns are announced with a low rumble. Waves start with an alert tone, and a Classic run ends with a defeat sting or a victory sound.

**Screen Shake** — Every blast hit (Explosive, Mortar) causes a brief camera shake. Boss deaths trigger a stronger, longer shake, and Raider deaths a small one.

**Particle Effects** — Projectile impacts produce a burst of small sparks at the hit position. Enemy deaths emit a color-matched particle burst. Scrap drops are accompanied by a sparkle effect.

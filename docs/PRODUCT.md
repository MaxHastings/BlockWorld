# Product requirements

Status: APPROVED — product owner delegated execution Dec 2026; open questions
answered in `docs/DECISIONS.md`. This is the "what and why" document;
`TECHNICAL.md` covers constraints, `ROADMAP.md` covers sequencing.

## Vision

A first-person procedural voxel world that *feels* like classic Minecraft —
specifically the Beta 1.7.3 era: simple, explorable, generous landscapes with
biomes, caves, water, and ores, and no complexity bloat (no mobs, hunger, or
crafting unless we revisit scope).

## Target experience (feel pillars)

Seeded — confirm, cut, or reword:

1. **Discovery:** walking into a new biome or descending into a cave should feel
   like a small event.
2. **Tamperability:** the world is yours to dig into and rebuild; edits persist.
3. **Readability:** surfaces, caves, and water are visually obvious at a glance.
4. **Simplicity:** few controls, no HUD clutter, instant feedback.

## What the game is today (Dec 2026, consolidated)

- Seeded infinite voxel world; fly/walk with gravity, voxel-body collision
  (caves and overhangs walkable), auto-step, and swimming with water exit onto
  beaches
- Break/place blocks (raycast 5.0, face normals from the crossed axis), 10-slot
  hotbar, targeted-block highlight (now a real wireframe), placement guards
  (bedrock, self-entombment)
- Terrain: staged generation — biome-classified columns, sea-level oceans/lakes
  with sandy beaches, cavern-noise caves + carver-worm networks with surface
  entrances (+ rare owner-gated ravines), depth-banded ores, per-biome breakable
  trees (oak/birch/spruce), voxel-gated ground plants
- Light engine: mesh-time skylight + torch block light; dark caves, lit surfaces,
  break particles carrying the light of the broken cell
- Persistence: edit log saved on quit, backup on seed switch, strict load
  validation
- Day/night cycle with sun shadows, sky, stars, moonlight; held-block icon;
  per-vertex ambient occlusion
- Viewpoint save/load, seeds, `--profile` instrumentation
- Known limits: static water cannot be removed (DECISIONS #16), light-window
  truncations at distant sources and diagonal corners, torches solid for
  physics/raycast, no audio yet

## Change log

- Dec 2026 (consolidation Step 9): "What the game is today" refreshed from the
  pre-rebuild state to the consolidated build — biomes, oceans/beaches, caves,
  ores, water, the light engine, persistence, and the real highlight wireframe
  replace the old gaps list; known limits cross-reference DECISIONS.md.
- Dec 2026 (cave-system redesign S2–S6): "What the game is today" cave line
  updated — the 3D-noise caves are now cavern-noise rooms + deterministic
  carver-worm networks with surface entrance openings (+ rare owner-gated
  ravines, pending the owner playtest verdict). The Discovery pillar ("walking
  into a cave") now has a headless walk-in scenario on the owner seed
  (`real_terrain_walk_into_cave_from_entrance`). See
  `docs/design/cave-system.md` and DECISIONS #29–#31.

## Planned feature areas

Sequenced in `ROADMAP.md`: block registry + water rendering → biomes → oceans/
lakes/beaches/swimming → caves + light → ores → persistence → feel polish
(particles, held block, audio, ambient occlusion).

## Scope boundaries (proposed — confirm)

Out of scope: mobs/combat, crafting + inventory UI, hunger, redstone, fluid flow
simulation (static water first), nether/end dimensions, multiplayer, copying
Mojang code or assets (re-implement documented mechanics only; textures original
or CC0).

## Success criteria

Seeded — refine with measurable targets in `TECHNICAL.md`:

- A blindfold-then-eyes-open playtest reads as "classic Minecraft"
- All perf budgets in `TECHNICAL.md` hold on the target machines
- Zero-warning builds and green tests at every merge

## Open questions (walkthrough agenda)

1. Target era: Beta 1.7.3 feel, or earlier/later? (ROADMAP assumes 1.7.3)
2. Breaking: keep instant creative-style, or mining times per material?
3. Water: static bodies only for now — acceptable?
4. Audio: in scope for the polish phase, or skip?
5. Bedrock: breakable or not?
6. Mobs: confirmed out of scope?
7. Persistence expectations: edits-only, or full world snapshots?
8. Platforms: macOS only for now, or Windows parity matters?
9. Single-player only — confirmed?
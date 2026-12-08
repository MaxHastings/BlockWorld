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

## What the game is today (Dec 2026)

- Seeded infinite voxel world, fly/walk with gravity and collision
- Break/place blocks (raycast 5.0), 7-material hotbar, block highlight
- Terrain: heightmap-driven columns with grass/dirt/stone/andesite/snow bands,
  spruce trees, flowers/grass overlays (unbreakable scenery)
- Day/night cycle with sun shadows, sky, stars, moonlight
- Viewpoint save/load, seeds, `--profile` instrumentation
- Known gaps: no water, no caves, no ores, no biomes, edits RAM-only, no audio/
  particles/held block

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
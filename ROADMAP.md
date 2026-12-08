# Roadmap: toward a "Beta 1.7.3-feel" Minecraft world

Goal: make BlockWorld feel like the classic, simple era of Minecraft — specifically
**Beta 1.7.3 (July 2011)**, the last beta and the canonical "simple but still cool"
version: biome-varied surfaces, a sea level with oceans/lakes/beaches, cave systems,
depth-banded ores, per-biome trees and flowers, and a bedrock floor.

This roadmap is deliberately phased: every phase ends with a playable, tested,
committed build. Phases 1–2 are foundation work with little or no visible change;
the world starts transforming in Phase 2b and we never skip a step that later
phases depend on.

Work on each phase follows the pipeline in `docs/PROCESS.md`: requirements
(`docs/PRODUCT.md`, `docs/TECHNICAL.md`) → architecture check → approved design
doc (`docs/design/`) → slices → QA gates + playtest.

## "Exact" old-Minecraft generation: re-implement, don't copy

Using Mojang's actual beta code or textures is off the table: the EULA prohibits
decompiling/reverse-engineering the client, and the assets are copyrighted. What we
*can* do — and what every successful clone does — is re-implement the **documented
mechanics and feel** of beta-era generation from public information. New textures
should be original or CC0. Phase 0 below pins down the reference parameters before
any generator code is written.

Note: this roadmap intentionally supersedes the earlier "terrain look must stay
identical" constraint. Phase 2a is the one step that must keep the current look
byte-identical, as a refactor safety net.

## Current state (consolidated, Dec 2026)

All phases 0–7 are complete, plus the consolidation pass
(`docs/CONSOLIDATION_PLAN.md`). Where we are:

- 64×64 chunks, Y −128..176, per-chunk `ChunkVoxels` (u8 material IDs);
  generation is deterministic per seed and guarded by golden chunk hashes
- Staged generation: column classifier → sea-level-aware surface rules
  (sandy ocean floors, beach bands) → cavern-noise caves + deterministic
  carver-worm networks + surface entrance openings (+ rare owner-gated ravines;
  cave-system redesign `docs/design/cave-system.md`, pending owner playtest) →
  depth-banded ores → per-biome breakable trees (none below sea level or in
  beach bands) → water fill; vegetation is voxel-gated (no plants over digs,
  placed blocks, ocean, or entrance openings)
- Block registry with face classes (solid/liquid/cutout/plant), water
  translucent pass, unbreakable bedrock floor, ores, sand/gravel
- Light engine: mesh-time skylight + torch block light over the mesher's
  five-chunk window; per-vertex light and ambient occlusion; break particles
  carry the real light of the broken cell
- Physics: voxel-body collision (caves and overhangs walkable), auto-step,
  water exit onto beaches, swim invariants
- Raycast face normals derived from the crossed axis; placement guards
  (bedrock, self-entombment); targeted-block highlight wireframe
- Persistence: versioned edit log (`world.bwv`) saved on quit, backup before
  seed switches, material-id validation on load
- 10-slot hotbar, held-block icon, day/night + shadows, viewpoints, seeds,
  profiling; worker perf: mesher ~95 ms/chunk sustained (after the S4a
  column-span scan), voxel generation ~17 ms/chunk (budget in
  `docs/TECHNICAL.md`)

Known limits (see `docs/DECISIONS.md` and `docs/ARCHITECTURE.md` invariants):
static water cannot be removed (#16); light-window truncations for distant
sources and diagonal corners (#18); torches are solid for physics/raycast;
audio deferred (#4).

Explicitly out of scope unless we revisit: mobs/combat, crafting + inventory UI,
hunger, redstone, fluid *flow* simulation (static water bodies first), nether/end,
multiplayer. Extending the hotbar beyond 7 slots is in scope.

## Phase 0 — Reference spike (docs only, ~1 session) — complete

Collect what is publicly documented about beta-era generation and fix our parameters:
biome placement and list, sea level, cave style (large caverns vs. tunnels vs. both),
ore depth bands, tree/plant rules per biome, beach behavior, bedrock.
Output: `docs/GEN_NOTES.md` with a concrete parameter table. No code.
Exit: parameters agreed; open questions below answered.

## Phase 1 — Block registry + water rendering (foundation) — complete

The single biggest infrastructure item: everything after this adds *data*, not plumbing.

- Replace the hardcoded `Material` matches with a block-definition table: per-face
  textures + properties (solid, liquid, plant, cutout, replaceable, wind, shadow
  policy). Mesher, `materials.rs`, shaders, and hotbar consume the table.
- Split chunk meshes into opaque / cutout / translucent buffers; add a translucent
  pass (blend, no depth-write) rendered after opaque.
- Culling rules for liquids: water hides faces against water and opaque blocks,
  draws faces against air.
- Add to the registry: water (source), sand, gravel, bedrock, oak log/leaves,
  birch log/leaves (textures original or CC0).
- Breaking/placing must handle liquids (place source only; breaking water = remove).
Exit: water can be placed and broken in-world and renders as a translucent surface;
chunk build time unchanged; tests green; zero warnings.

## Phase 2 — Staged generation pipeline + biomes — complete

Refactor the monolithic chunk fill into stages, then swap in biome rules.

- **2a (look-identical refactor):** split generation into
  `base_height → biome_map → surface/subsurface rules → decorations`, reproducing
  today's output exactly (verified by voxel-compare test). No visual change.
- **2b (biomes):** implement the biome map (temperature/humidity-style region noise
  per Phase 0 notes) and per-biome surface rules: plains, forest (oak), taiga
  (spruce), birch forest, desert (sand), mountains (rock/snow), ocean floor, snow
  variant of existing bands. Per-biome trees replace the current global spruce
  overlay; trees become breakable voxels (fixes the floating-over-holes artifact).
- Update the `material_map` example to render biome maps; keep determinism tests
  (same seed → identical voxels) and the worker cache/`edits_near` machinery.
Exit: playtest — walk between distinct biomes; terrain still within perf budget
(`docs/TECHNICAL.md` is the single source of budgets; watch the boundary hitch).

## Phase 3 — Sea level: oceans, lakes, beaches, swimming — complete

- Retune base heights so most land sits above sea level with ~20–30% ocean area
  (Phase 0 parameters); add a `SEA_LEVEL` constant.
- Post-generation water fill: air below sea level becomes water (simple rule first;
  "ocean-connected only" flood-fill is a later option if flooded caves look wrong).
- Beaches: sand band where terrain meets water; gravel ocean-floor patches optional.
- Swimming: buoyancy + swim-up in water; underwater screen tint/fog.
Exit: oceans/lakes/beaches exist and look right from the air and underwater;
swimming is usable; no perf cliff.

## Phase 4 — Caves + light engine — complete

Caves without light are unplayable, so they ship together.

- 3D-noise cave carving using the existing `noise` crate: large caverns + tunnels
  (per Phase 0 notes), bedrock floor layer at the world bottom.
- Light engine: skylight (vertical columns + horizontal falloff) and block light
  (flood-fill), stored per voxel (MC-style nibble packing or two u8 layers),
  sampled per-vertex in the mesher; chunk-boundary light sync reuses the
  dirty-marking path.
- Torch: placeable light-source block (small: one material + block-light seeding).
Exit: caves are explorable and dark without torches; no light seams at chunk
borders; worker budget holds (cave carving + light are the cost drivers — measure).

## Phase 5 — Ores and underground richness — complete

- Depth-banded ore veins per Phase 0 notes (coal, iron, gold, lapis, diamond),
  gravel patches in caves; ores are registry entries from Phase 1 (data-only phase).
- Exit: digging down is rewarding; vein density verified via a profile/test hook.

## Phase 6 — World persistence — complete

- Per-chunk edit log (and optionally voxel snapshots) saved to disk, versioned;
  loaded at startup and re-applied after regeneration. Viewpoint files stay
  separate (camera/seed/sun only).
- Exit: build something, quit, relaunch — it's still there.

## Phase 7 — Feel and polish — complete

The "it finally feels like Minecraft" phase:
- Block-break particles; held-block viewmodel (hand + block in corner)
- Audio (needs a backend, e.g. rodio/miniaudio; CC0 or synthesized sources):
  dig/place/step/splash
- Per-vertex ambient occlusion (the iconic MC look)
- Water surface animation (subtle vertex/UV wobble)
- Hotbar extended to 9+ slots for the new materials
Exit: a blindfold-then-eyes-open playtest: does it *feel* like classic MC?

## Cross-cutting rules

- Every phase: `cargo build --release` warning-free, tests green, one playtest
  before declaring done, committed on its own branch → PR.
- Perf budgets are tracked in `docs/TECHNICAL.md` — the single source of truth
  for the worker chunk-build and main-thread hitch targets. Every phase records
  its measured numbers there; the known boundary-crossing hitch is the first
  optimization candidate if later work pushes it over.
- Generation stays deterministic per seed; all randomness from the seeded noise.

## Open questions (answer in Phase 0)

1. Target feel: Beta 1.7.3 (recommended) or an even earlier Alpha for minimalism?
2. Keep instant creative-style breaking, or add mining times per material?
3. Static water bodies only for now — OK? (flowing water is a much bigger system)
4. Audio in Phase 7, or skip sound entirely?
5. Bedrock breakable or not?
6. Mobs confirmed out of scope?
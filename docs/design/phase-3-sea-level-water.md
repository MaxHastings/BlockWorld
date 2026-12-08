# Design: Phase 3 — Sea level: oceans, lakes, beaches, swimming

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 3

## Goal

Fill the world with water at a chosen sea level: oceans and lakes in low terrain,
sandy beaches at the water's edge, and swimming physics with an underwater tint.
The world finally reads as "classic Minecraft" from the air.

## Non-goals

Fluid flow (static sources only, DECISIONS #3), water surface animation, underwater
sky texture, cave-flooding correctness (no caves yet — Phase 4 revises fill-vs-carve
ordering), boats.

## Reference parameters

`docs/GEN_NOTES.md` §1 (sea level candidates; retune constraint ~20–30% ocean),
§4 (water behavior: simple column fill first), DECISIONS #3/#10.

## Player-visible changes

- Water surfaces at sea level across low terrain; beaches are sand
- Walking into shallow water sinks you to the bed; Space swims in deep water
- Underwater view: blue fog, reduced visibility

## Technical approach

- `SEA_LEVEL` constant, chosen from the S1 histogram measurement; constraint:
  ~20–30% of the sampled world below it, land median well above.
- Water fill post-pass in `generate_chunk` after column fill and tree stamping:
  every AIR cell with `y ≤ SEA_LEVEL` in a column becomes Water. Edits replay
  after generation, so dug holes stay dry and placed water persists.
- Beach rule: columns whose height sits in a band around SEA_LEVEL get sand
  surface + shallow sand subsoil instead of grass (grass underwater looks wrong).
- Swimming: `Terrain::is_liquid(wx, wy, wz)` query; in game.rs walk physics, when
  the body is in water: reduced gravity, vertical drag, Space swims up, horizontal
  movement slowed; floor clamp unchanged (water is non-solid, so you rest on the
  bed beneath).
- Underwater: `camera_in_water` uniform (scene.rs) + terrain.wgsl mixes fog toward
  deep blue and shortens visibility when set.
- Ocean floor stays dirt/stone (beta had dirt floors); gravel patches deferred.

## Performance

Fill pass is a bounded per-column scan (no noise) — negligible. Swimming adds one
voxel-class query per physics step — negligible. Underwater fog is a uniform
branch — negligible.

## Test plan

- Water fill determinism (covered by the same-seed determinism test)
- Ocean/lake presence: water voxels at known low coordinates for the chosen seed;
  dry land above sea level at known high coordinates
- Beach: sand surface at a shore coordinate
- `is_liquid` query test
- Playtest: fly over coastlines; swim in a lake; walk into shallows; underwater view

## Slices

- [x] S1: elevation histogram probe → `SEA_LEVEL = 0` chosen (~26.5% of 360k
      sampled columns flood; land median ~40; no base-height retuning needed)
- [x] S2: water fill pass + beach sand rule + tests
- [x] S3: swimming physics + underwater fog/tint + `is_liquid`
- [x] S4: tests + README updates

## Parallelization

All slices are class S (coupled generation/physics/render) → serial, orchestrator-owned.

## Risks and rollback

- Sea level floods too much/too little → histogram-driven choice; retuning base
  heights is the fallback (bigger visual change — would be recorded here)
- Swimming physics feels wrong → playtest tuning; revert the slice if broken
- Underwater fog interacts badly with existing fog → keep the override a simple
  color mix

## Change log

- Dec 2026: initial.
- Dec 2026: S1 complete — histogram over 360k columns (seed 42): 26.5% below
  Y 0, land median ~40 → `SEA_LEVEL = 0`, no retuning. S2 in progress.
- Dec 2026: S2-S4 complete. Water fills every air cell at/below sea level after
  tree stamping (submerged trees keep their blocks); beaches are sand in a
  [-3, +2] band around sea level. Swimming: reduced gravity, hold Space to swim
  up, 0.5x horizontal speed in water; underwater view mixes fog to deep blue and
  shortens visibility. 62 tests green, clean smoke launch. Worker perf re-measured
  at 88.6 ms/chunk over the 25-chunk ring (74.9 before water; budget 100 ms —
  margin is thin; mesher scan optimization is now a prerequisite for Phase 4 caves).
- Dec 2026 (consolidation Step 2.1): sea-level-aware surface rules. The ocean
  floor was grass/dirt below the beach band (finding a). `fill_column`'s material
  decision is centralized in one `surface_rule` (voxels.rs) that is sea-level
  aware: submerged non-rock columns now get a Sand surface + Sand subsoil
  (ocean floor sand→stone, GEN_NOTES §2). Beach band [-3, +2] and desert stay
  sand; rock/snow/above-sea-level grass unchanged; submerged rock stays rock.
  `classify`/`Biome` unchanged (ocean stays a derived band). Golden dry-chunk
  hashes unchanged; ocean-chunk hashes changed intentionally (documented delta).
  New test: no GrassTop/Snow at y ≤ sea level and every submerged non-rock column
  sandy across a 3×3 ocean region (22106 columns). Worker perf 106.4 ms/chunk
  (budget 110). DECISIONS #12.
- Dec 2026 (consolidation Step 2.2): trees excluded below sea level and from
  beach bands. `stamp_trees` skips columns with `height < SEA_LEVEL + 3`, so no
  drowned trunks/canopies (finding a expansion 2) and no beach-band trees
  (GEN_NOTES beach row "none"). Stamping order unchanged (before water fill).
  The old border-tree test's trunk (-73, -66, height -45) was submerged and is
  now excluded, so it was moved to a dry above-band Oak border tree at (62, 31)
  crossing chunk (0,0)→(1,0). New scan test confirms no Log/Leaves at or below
  sea level and none in submerged/beach columns. Worker perf 106.8 ms/chunk.
  DECISIONS #13.
- Dec 2026 (consolidation Step 2.3): vegetation gated on voxel state. Plant
  overlays are emitted only where the topmost solid is GrassTop with open air
  above and the surface is above sea level, so plants no longer float over dug
  holes, render inside placed blocks or tree trunks, or appear on ocean floors /
  desert sand (finding N4). Plant base uses the real surface y. Scenario tests:
  dig/place/sand-surface remove the plant, a fully-submerged chunk has zero
  plants, desert surfaces are sand, and dry meadows still carry plants. Worker
  perf 107.8 ms/chunk. DECISIONS #14.
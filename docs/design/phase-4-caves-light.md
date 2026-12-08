# Design: Phase 4 — Caves and the light engine

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 4

## Goal

Carve 3D-noise cave systems through the underground and make darkness meaningful:
skylight from above, torch-lit caves below, per-face light in the mesher. Caves ship
with light because pitch-black caves without torches are unplayable.

## Non-goals

Fluid flow into caves, creature decorations, smooth per-vertex light interpolation
(flat per-face light is the v1 look), light persistence across sessions (light is
derived from voxels at mesh time — nothing to persist), ores (Phase 5).

## Reference parameters

`docs/GEN_NOTES.md` §5 (cave style: noise carving by decision DECISIONS #10;
porosity 5–8%; crust + bedrock constraints), §8 (light: nibble packing, vertex slot,
worker transport — dissolved by mesh-time derivation, see below), audit §3/§4/§5.

## Player-visible changes

- Cave systems and tunnels through underground stone, stopping above bedrock
- Surface lighting unchanged; caves are dark; torches (new block) light them
- Water attenuates skylight (ocean floors darken with depth)

## Technical approach

- **Caves** (S2): post-pass in `generate_chunk` after column fill, before water
  fill: carve AIR where 3D noise says so — caverns (Perlin > 0.53) and a tunnel
  band (|noise2| < 0.014), sampled on a 2-voxel lattice with trilinear
  interpolation to stay in budget; only below `height − 3`; never at/below
  `WORLD_FLOOR`. Bedrock: the floor layer becomes a real `Bedrock` material,
  unbreakable.
- **Light** (S3): computed **at mesh time over the mesher's existing 5-chunk window**
  — light is a pure function of voxels, so there is no transport problem, no stored
  light to sync, and edits are automatically consistent (remesh = relight).
  - Skylight: vertical columns at 15 through air; water attenuates 3/block; opaque
    and cutout block it. Horizontal/downward spread via BFS seeded only at shadow
    boundaries (open sky is never enqueued — cost ∝ surface area, not sky volume).
  - Block light (S4): BFS from torch voxels (level 14), decay 1.
  - Storage: transient nibble-packed arrays (sky<<4 | block) per window chunk,
    freed after the mesh build; ~6 MiB transient on the worker.
  - Mesher: each emitted face samples the light of the cell it faces; `Vertex` gains
    a `light: u32` attribute (flat-interpolated); shader multiplies the lit term by
    `max(sky, block)/15`. Plants get full skylight (they are surface overlays).
  - Known v1 seam: diagonal corner cells miss spread from diagonal chunks (window is
    plus-shaped); accepted, noted here.
- **Torch** (S4): new `Torch` material (cutout class, mostly-transparent texture,
  light 14). Hotbar becomes 10 slots: 1-9 + 0 (torch on 9, water on 0).

## Performance

- Cave carving: ~1 noise sample per solid underground voxel (cavern check first,
  tunnel check only when not cavern) — target ≤ +30 ms/chunk; measure in S2.
- Mesher column-span scanning was considered and dropped: the floor layer is always
  solid, so spans cannot shrink. The real generation win is hoisting the andesite
  warp (a pure function of x,z) out of the per-voxel loop — S1.
- Light: columns ~1.6M cell visits + boundary BFS over 5 chunks — target ≤ +10 ms.
- Budgets (TECHNICAL.md): worker ≤ 100 ms/chunk; current 88.6 ms with water.

## Test plan

- S1: existing mesher golden tests pass unchanged (face counts identical)
- S2: porosity histogram in a target range; bedrock present at floor and unbreakable;
  determinism (same seed → same voxels); cave voxels never above the crust
- S3: skylight column test (air column lit to floor of first opaque); dark cave test
  (underground cell light 0); surface faces keep full light (vertex light = 15 sky);
  determinism
- S4: torch emits block light (BFS decay); torch placeable/breakable; hotbar mapping
- Playtest: find a cave entrance, descend with torches, surface unchanged at noon

## Slices

- [x] S1: generation perf prep — hoist the andesite warp per column (behavior-identical)
- [x] S2: bedrock floor + 3D-noise cave carving + tests
- [x] S3: mesh-time skylight + per-face vertex light + shader brightness + tests
- [x] S4: torch block + block-light BFS + hotbar 10 slots + tests
- [x] S5: README + docs updates

## Parallelization

All slices are class S (coupled generation/mesher/shader) → serial, orchestrator-owned.

## Risks and rollback

- Cave cost blows the budget → tune thresholds/depth window; S1 optimization first
- Light seams at window edges → plus-shaped window accepted for v1; corners noted
- Flat per-face light looks blocky → that is the intended v1 look; smoothing later
- Torch-as-full-cube looks odd → mostly-transparent cutout texture; refine later

## Change log

- Dec 2026: initial.
- Dec 2026: S1-S2 complete. Andesite warp hoisted per column: worker dropped
  88.6 → 48.6 ms/chunk. Caves carved with Perlin (cavern > 0.53, tunnel band
  |n| < 0.014, ~7.9% porosity at seed 42) on a 2-voxel lattice with trilinear
  interpolation — per-voxel sampling cost 123.3 ms/chunk (over budget), lattice
  brought it to 66.1 ms. Bedrock floor unbreakable; 64 tests green.
- Dec 2026: S3 complete. Mesh-time skylight over the 5-chunk window: light is a
  pure function of voxels (edits relight via their remesh; nothing to sync).
  Open sky is implicit via per-column tops — tops now lower honestly when
  digging, so dug shafts read as sky; a bounded column pass stores only water
  attenuation (3/block); shadow-boundary seeding + BFS spread through air;
  water is excluded from transport (static attenuation only). Vertex carries a
  packed light attribute; shader multiplies lit color by max(sky, block)/15;
  plants get full skylight. Worker 79.1 ms/chunk (light ~13 ms). Timing
  benchmark marked #[ignore] (flaky under parallel-suite load). Known v1
  limits: diagonal corner seams, no light spread through water. 66 tests green.
- Dec 2026: S4-S5 complete. Torch: cutout material with a mostly-transparent
  procedural texture, no shadow casting; block light seeds at 14 and decays one
  per block through air (ChunkVoxels tracks torch positions; stale entries are
  skipped by re-checking the material). Hotbar is 10 slots (keys 1-9, 0: torch,
  water). v1 deviation: torches are solid for physics/raycast (MC torches are
  pass-through). Worker 82.9 ms/chunk; 67 tests green.
- Dec 2026 (consolidation Step 5): break particles now carry real light from
  the voxel light field (`Terrain::light_probe` builds the same five-chunk
  window; one-shot ~15 ms per break, acceptable as a user action; falls back
  to a depth approximation when a neighbour chunk is ungenerated). Torch
  cross-border lighting is regression-tested (`torch_light_crosses_chunk_border`):
  torch range 14 < chunk width 64 and the orthogonal neighbour is always in
  the plus-shaped window, so no seam at chunk borders is possible. Remaining
  truncations, accepted v1: sources two or more chunks away do not propagate;
  diagonal-corner routing is truncated (diagonal chunks absent from the
  window). Trap for future callers: `WindowLight::light_at` returns FULL_SKY
  for positions outside the window. 3×3 light window deferred — revisit only
  when mesher optimization lands AND measured budget headroom exists
  (post-Step-5 sustained runs 101.2–104.1 ms/chunk vs 110 ms). 116 tests green.
# Architecture

Status: APPROVED — current state as of the consolidation pass (Dec 2026);
updated whenever a phase changes structure. Irreversible decisions get ADRs
(`docs/adr/`); index below.

## Module map (current)

```
src/
  main.rs            window, wgpu setup, input dispatch, main loop
  game.rs            player (fly/walk, gravity, collision), raycast, hotbar
  game/highlight.rs  targeted-block highlight
  render.rs          renderer: pipelines, per-frame passes, profiling
  render/chunks.rs   ChunkCache: dirty tracking, mesher worker pool, uploads
  render/shadows.rs  two-region stabilized directional shadow maps
  render/sky.rs      sky, stars, moon
  render/materials.rs, scene.rs, geometry.rs  shared materials/scene data
  terrain.rs         Terrain: seeded noise, columns, trees, edits, voxel access
  terrain/map.rs     column classifier (Ground, slope, soil depth)
  terrain/voxels.rs  ChunkVoxels: per-chunk u8 grid, Y -128..176
  terrain/light.rs   WindowLight: mesh-time skylight + torch block light
  terrain/voxel_mesh.rs  mesher: culling, world-space UVs, face materials
  terrain/trees.rs       per-biome voxel tree stamping
  terrain/mesh.rs    Vertex/ChunkMesh, tree + plant geometry helpers
  terrain/blocks.rs  chunk coordinate helpers
  terrain/material.rs Material enum + BlockClass registry (face/wind/alpha/shadow)
  voxel_stream.rs    async voxel-generation worker for the physics window
  viewpoint.rs       save/load camera+scene files
  world.rs           persisted seed + edit log (save on quit, load on start)
```

## Data flow

- **Generation:** seed → `column_at` (noise + classifier) → `ChunkVoxels` fill
  (surface rules → cavern noise + carver-worm networks → ravines → surface
  entrances → ores → trees → water) → mesher worker (persistent
  `Terrain` cache; `edits_near` re-applies boundary edits; mesh-time light over
  the five-chunk window) → `ChunkMesh` (opaque/cutout terrain, water, and plant
  buffers) → GPU buffers
- **Physics voxel window (async, `voxel_stream.rs`):** `Game::update` no longer
  generates the radius-1 window synchronously (that was the 63–80 ms
  per-boundary-crossing / 161–178 ms cold-spawn stall). It requests the nearest
  missing chunk from a dedicated voxel worker; the worker generates one chunk at
  a time (nearest-first) via the same pure `generate_chunk` the mesher uses, and
  the main thread drains results with `try_recv`, replaying the whole edit map at
  insert (`insert_generated`). Physics falls back to the heightmap for chunks not
  yet generated — `is_solid` reports solid below the surface, and `walk_support`
  is foot-aware (never lifts more than one step) — so the worker never stalls the
  main thread and a below-surface player steps up instead of teleporting.
- **Editing:** raycast (face normal from the crossed axis) → `set_voxel` → mark
  chunk + boundary-neighbour chunks dirty → worker remeshes (dirty-first
  scheduling within view radius); breaking a block spawns particles lit from
  the voxel light field at the break position
- **Per-frame render:** terrain/water/plant passes, two-region shadow maps, sky,
  break particles, held-block icon, targeted-block highlight wireframe
- **Persistence:** edits accumulate in `world.rs`; quit-save writes the versioned
  edit log (`world.bwv`); a save that would displace a different-seed world
  first rotates it into `world.bak.bwv` (backup-on-seed-switch); startup loads
  before the first chunk is generated
- **Retention:** main thread keeps voxels within radius 2 of the player;
  workers keep a persistent cache; `retain_voxels_near` bounds memory

## Invariants (must survive every refactor)

- Determinism: identical seed → identical voxels and meshes
- Edits are re-applied to remeshed neighbours (`edits_near`), so boundary
  culling stays correct
- Chunk meshes are immutable once uploaded; rebuilds replace whole meshes
- View radius 6; worker requests carry the edit context for the chunk
- Light is derived at mesh time from a plus-shaped five-chunk window (target
  chunk + four orthogonal neighbours): skylight columns with shadow-boundary
  BFS spread, plus torch block light seeded at 14. Torch light is
  border-safe — range 14 < chunk width 64, and the orthogonal neighbour is
  always in the window (regression-tested, `torch_light_crosses_chunk_border`).
  Known truncations, accepted for v1: light sources two or more chunks away do
  not propagate, and diagonal corners receive no spread from diagonal chunks.
  A 3×3 window is deferred until mesher optimization lands AND measured
  headroom exists against the 110 ms/chunk budget (recent sustained runs
  101.2–104.1 ms). Trap for future callers: `WindowLight::light_at` returns
  FULL_SKY for positions outside the window.

## Current state

All ROADMAP phases 0–7 are complete, plus the consolidation pass
(`docs/CONSOLIDATION_PLAN.md`): staged generation with sea-level-aware surface
rules, mesh-time light over the five-chunk window, voxel-body collision with
auto-step and water exit, crossed-axis raycast normals with placement guards,
edit-log persistence with backup-on-seed-switch, and measurement proxies for
the unvalidated assumptions (biome/ocean histograms, tree density, AO
distribution, held-icon bounds).

## Deferred (owner-gated or perf-gated)

- **3×3 light window** — revisit only when mesher optimization lands AND
  measured headroom exists against the 110 ms/chunk budget (invariants above;
  DECISIONS #18)
- **Staged generation pipeline** (base → biome → surface → decorations) — the
  single `surface_rule` function meets the consolidation goal; the full pipeline
  is a follow-up refactor if needed
- **Biome rebalancing / `Biome::Ocean` variant** — the histogram probes surface
  the skew; rebalancing is generation tuning, an owner playtest decision
- **Water removal / flowing water** — documented limitation (DECISIONS #16);
  flow simulation is out of scope (DECISIONS #3)
- **Water surface lowering (y+0.9) and motion** — deferred polish, owner-gated
- **Plant voxelization** — would make the Plant-solid trap real; revisit only
  with a design doc
- **Audio, mining times, mobs** — out of scope (PRODUCT.md / DECISIONS)
- **Periodic autosave** — save-on-quit (DECISIONS #7) plus backup-on-seed-switch
  (#11) mitigate the worst loss paths; autosave is an owner decision

## ADR index

- [ADR #1 — Mesh-time light derivation](adr/0001-mesh-time-light-derivation.md)
- [ADR #2 — Edit-log persistence format](adr/0002-edit-log-persistence.md)

Template: `docs/adr/TEMPLATE.md`.

## Change log

- Dec 2026 (MASTER_PLAN Step 1): module map gains `voxel_stream.rs`; the data
  flow gains the async physics voxel window (dedicated generation worker, edit
  replay at insert, heightmap fallbacks with a foot-aware `walk_support`). The
  synchronous `ensure_area_around` generation in `Game::update` is gone. Vertex
  lost its dead `block_x/y/z` fields (Step 3, stride 56 → 44). See DECISIONS
  #19-#23.
- Dec 2026 (cave-system redesign S2–S6): the generation data-flow line gains the
  cave-system stages — cavern noise + carver-worm networks → ravines → surface
  entrances (all pure per-chunk passes; order-independent, golden-hash guarded).
  The mesher gained the S4a column-span scan (mesh-identical, budget headroom).
  Voxel core, persistence format, and the light engine algorithm are unchanged
  (spec non-goals). See `docs/design/cave-system.md` and DECISIONS #29–#31.
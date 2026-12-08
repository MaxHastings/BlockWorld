# Architecture

Status: DRAFT — current state as of the voxel-world merge (PR #1); updated
whenever a phase changes structure. Irreversible decisions get ADRs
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
  terrain/voxel_mesh.rs  mesher: culling, world-space UVs, face materials
  terrain/trees.rs       per-biome voxel tree stamping
  terrain/mesh.rs    Vertex/ChunkMesh, tree + plant geometry helpers
  terrain/blocks.rs  chunk coordinate helpers
  terrain/material.rs Material enum + BlockClass registry (face/wind/alpha/shadow)
  viewpoint.rs       save/load camera+scene files
  world.rs           persisted seed + edit log (save on quit, load on start)
```

## Data flow

- **Generation:** seed → `column_at` (noise + classifier) → `ChunkVoxels` fill →
  mesher worker (persistent `Terrain` cache; `edits_near` re-applies boundary
  edits) → `ChunkMesh` → GPU buffers
- **Editing:** raycast → `set_voxel` → mark chunk + boundary-neighbour chunks
  dirty → worker remeshes (dirty-first scheduling within view radius)
- **Retention:** main thread keeps voxels within radius 2 of the player;
  workers keep a persistent cache; `retain_voxels_near` bounds memory

## Invariants (must survive every refactor)

- Determinism: identical seed → identical voxels and meshes
- Edits are re-applied to remeshed neighbours (`edits_near`), so boundary
  culling stays correct
- Chunk meshes are immutable once uploaded; rebuilds replace whole meshes
- View radius 6; worker requests carry the edit context for the chunk

## Target evolution (by ROADMAP phase)

- Phase 1: block-definition table replaces hardcoded material matches; mesh
  buffers split opaque / cutout / translucent
- Phase 2: generation split into stages (base height → biome map → surface rules
  → decorations)
- Phase 3: sea-level water fill; swimming in player physics
- Phase 4: cave carving; light data per voxel (sky + block light), vertex-sampled
- Phase 6: on-disk persistence (edit log / snapshots)

## ADR index

(None yet. Template: `docs/adr/TEMPLATE.md`. First candidates: block registry
format, light storage format, persistence format.)
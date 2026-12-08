# Design: Phase 2 — Biomes and voxel trees

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 2

## Goal

Replace the implicit altitude/temperature classifier with an explicit biome map, and
make trees breakable voxels placed per biome. The world gains distinct regions
(plains, forest, taiga, desert, mountains) instead of uniform grass-snow-rock bands.

## Non-goals

Water/oceans/beaches (Phase 3), caves/ores (Phases 4-5), plant voxelization (plants
stay overlays), non-tree decorations (cacti, lily pads — later).

## Reference parameters

`docs/GEN_NOTES.md` §2 (biome table + feel-target decision), §3 (terrain shape
unchanged), `docs/research/05-beta-verification.md` (birch-in-Forest / spruce-in-Taiga
confirmed; tree density numbers undocumented — ours are proposed).

## Player-visible changes

- Distinct biomes: plains (open grass), forest (dense oak), taiga (spruce), desert
  (sand over sandstone, no grass), mountains (stone + snow, existing bands reused)
- Trees are real voxels: breakable, support stacking, never float over dug holes
- Oak and birch join spruce in the world

## Technical approach

- `Biome` enum + `biome_at(terrain, wx, wz)` derived from the existing
  `surface_variation` (temperature/moisture) plus elevation: Mountains where the
  current rockline/snowline logic fires; Desert where temperature is high and
  moisture low; Taiga where temperature is low; Forest/Plains split by moisture.
  Ocean biome deferred to Phase 3 (needs sea level).
- Generation staged inside `generate_chunk`:
  `base_height → biome → surface_rule(biome, column) → stamp_decorations`.
  Slice S2 does the extraction with byte-identical output (golden hash test);
  S3/S4 swap in the biome rules.
- Trees as voxels: deterministic per-trunk stamping — trunk cells from `detail_hash`
  on ~5-block cells with jitter; species and density per biome. Canopies may cross
  chunk borders: the stamp is evaluated from the 3×3 chunk neighborhood and each
  chunk writes only the voxels inside itself (no cross-chunk state; every chunk
  computes identical results).
- Delete the overlay tree path (`add_vegetation` → `tree_mesh`); keep the plant
  overlay path (plants remain unbreakable scenery until later).
- Retire `Tree`/`trees_in_region` overlay machinery.

## Performance

- Tree stamping: cell enumeration beyond the chunk edge (hash-only) + voxel
  writes — small next to the existing column fill. The golden test proved S2
  changed nothing.
- Measured after S5: worker chunk build **74.9 ms/chunk** over the 25-chunk ring
  (68.9 ms before trees; budget 100 ms). The 2.03× persistent-cache speedup holds.

## Test plan

- Golden voxel hash across seeds/chunks for S2 (recorded pre-refactor, unchanged after)
- Determinism: same seed → identical voxels (two Terrain instances)
- Biome mapping: known coordinates → expected biome for several seeds; histogram via
  the `material_map` example to confirm desert/taiga actually occur
- Tree tests: trunk cells produce log + leaf voxels in-chunk; a border tree appears
  in both chunks; tree voxels are solid
- Playtest: walk across biome boundaries; break tree blocks; desert is sand; no
  floating trees over holes

## Slices

- [x] S1: golden-hash test infrastructure + recorded baseline (seed 42, chunks (0,0), (3,-2))
- [x] S2: generation stage extraction, byte-identical output (golden passes)
- [x] S3: `Biome` enum + biome map + per-biome surface rules (old S4 merged in):
      desert columns generate sand; histogram tuned so desert ≈ 3.4% of columns
      at seed 42; golden hash replaced by a determinism test when the rules landed
- [x] S4: merged into S3
- [x] S5: voxel trees (oak, birch, spruce) + delete overlay tree path
- [x] S6: tests + README updates

## Parallelization

All slices are class S (coupled generation core) → serial, orchestrator-owned.
Research is already done (`docs/research/05-beta-verification.md`).

## Risks and rollback

- Golden-hash mismatch during S2 → revert the extraction (no behavior change intended)
- Tree-stamp determinism/cost bugs → per-trunk determinism tests; revert S5 slice
- Desert may be too rare (noise range may never hit hot+dry) → measure the biome
  histogram, then tune thresholds

## Change log

- Dec 2026: initial.
- Dec 2026: S1-S3 complete (S4 merged into S3). Biome map live on existing
  temperature/moisture noise; desert sand surface at ~3.4% of columns (seed 42).
  Sandstone deferred (needs a texture); desert subsoil is deep sand.
- Dec 2026: S1-S6 complete. Trees stamped as voxels per biome (forest: oak with
  25% birch; taiga: spruce; plains: sparse oak); the overlay tree path is
  removed (Tree/TreePart/trees_in_region/tree_mesh/cuboid deleted). Border trees
  are coherent across chunks (tested). 58 tests green, clean smoke launch,
  worker 74.9 ms/chunk.
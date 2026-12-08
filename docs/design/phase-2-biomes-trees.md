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

- Tree stamping: 9-chunk trunk enumeration (hash-only) + voxel writes — small next
  to the existing column fill. Golden test proves S2 changes nothing.
- Chunk build time expected unchanged; measured in S5.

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

- [ ] S1: golden-hash test infrastructure + recorded baseline (seed 42, chunks (0,0), (3,-2))
- [ ] S2: generation stage extraction, byte-identical output (golden passes)
- [ ] S3: `Biome` enum + `biome_at` from existing noise
- [ ] S4: per-biome surface/subsurface rules (desert sand + sandstone, etc.)
- [ ] S5: voxel trees (oak, birch, spruce) + delete overlay tree path
- [ ] S6: tests + README updates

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
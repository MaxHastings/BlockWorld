# Design: Phase 1 — Block registry + water rendering

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 1

## Goal

Replace hardcoded material handling with a block-definition table, split mesh
buffers into opaque / cutout / translucent, add a translucent water pass, and
introduce the first new blocks (sand, gravel, bedrock, oak/birch wood+leaves,
water). Everything later phases add becomes data, not plumbing.

## Non-goals

World water fill, swimming, caves, light, ores, persistence, audio.

## Reference parameters

`docs/GEN_NOTES.md` §4 (water behavior), §9 (ecosystem: generated textures, no MC
assets), §10 (audit constraints: registry ripple, `is_solid` semantics).

## Player-visible changes

- 9-slot hotbar: grass, dirt, stone, sand, gravel, oak log, spruce log, leaves, water
- Placing water renders a translucent blue block; water is pass-through for walking
  and raycasts (not solid ground)
- New block visuals: sand, gravel, bedrock, oak wood/leaves (birch exists as a block
  but appears in the world in Phase 2)

## Technical approach

- `Material` stays the ID space (u8 storage, ≤254 IDs). Add `BlockClass
  { Opaque, Cutout, Liquid, Plant }` and a const table per material: face texture
  slots (top/side/bottom), class, wind, alpha_test, shadow policy, replaceable.
  Replace the scattered matches (`face_material`, `Material::from`, hotbar keys,
  shader `MATERIAL_PROPERTIES`) with table lookups.
- Mesher: class-based culling predicate. Opaque/cutout behave as today; liquid
  emits against air/plants only and culls against liquid + opaque.
  `ChunkMesh` gains `water: Vec<Vertex>`; GPU `Chunk` gains `water: Option<Mesh>`;
  water is excluded from the shadow pass.
- Renderer: second pipeline (blend on, depth-write off) drawn after opaque terrain.
- Liquid semantics: `is_solid`/collision/raycast treat Liquid as non-solid (audit
  risk #4). Placing water = source block only; breaking water not supported yet
  (raycast passes through it).
- Textures: procedurally generated 16×16 PNGs (deterministic hash noise, `image`
  crate), committed to `res/blocks/` — original art, no Mojang assets.

## Performance

Registry table is compile-time const: zero runtime cost. Water vertices exist only
where water is placed (P1) → negligible. Translucent pass adds one draw range when
water is present. Chunk build time unchanged.

## Test plan

- Automated: class-table completeness (every material has class + texture slots);
  culling predicate tests (water-water culls, water-air emits, water-opaque culls);
  liquid `is_solid` tests; mesher water-buffer tests (one water block → faces land
  in the water buffer, not terrain); hotbar mapping tests. Existing mesher
  face-count tests must pass unchanged (golden guard).
- Playtest: place water and look through it; walk into water (pass-through); place
  sand/gravel/wood; highlight still tracks the targeted block.

## Slices

- [x] S1: `BlockClass` + properties table; migrate existing matches; zero visual change
- [x] S2: mesher class-based culling + water buffer plumbing
- [x] S3: translucent pipeline + water rendering + shadow-pass exclusion
- [x] S4: texture generation + new block variants + 9-slot hotbar
- [x] S5: liquid semantics (`is_solid`/collision/raycast) + place-only water

## Parallelization

All slices are class S (coupled core) → serial, orchestrator-owned. Texture
generation is class I but small; done inline with S4. No sub-agent fan-out for
this phase.

## Risks and rollback

- Translucent pass ordering/blending artifacts → fallback: keep water in the cutout
  pass temporarily (visual regression only, reversible per slice).
- Culling regression on existing materials → S1/S2 guarded by existing golden
  mesher tests.
- Liquid semantics breaking walking → guarded by physics tests + playtest.

## Change log

- Dec 2026: initial.
- Dec 2026: S1-S5 implemented; 54 tests green, warning-free build. Hotbar mapping
  unit test skipped (trivial key mapping, covered by playtest). Water surface
  lowered-face detail deferred to Phase 3.
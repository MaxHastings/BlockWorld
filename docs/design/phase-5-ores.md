# Design: Phase 5 — Depth-banded ore veins

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 5

## Goal

Make digging down rewarding: coal, iron, gold, lapis, and diamond veins in
depth-banded, deterministic blobs replacing stone — the classic "find diamonds
near the bedrock" hunt.

## Non-goals

Ore placement on the hotbar (world-gen only), mining times/tools (instant
breaking stays, DECISIONS #2), ore vein exposure rules (veins may touch air),
redstone (no redstone mechanics).

## Reference parameters

`docs/GEN_NOTES.md` §6: documented pre-1.18 bands (diamond/redstone Y 1–15,
lapis ~Y 14, gold <Y 32, iron <Y 64, coal <Y 128 in the 0–255 world) mapped to
our Y range with `SEA_LEVEL = 0`; blob mechanics are ours (beta blob counts
were never documented) and get playtest-tuned.

## Player-visible changes

- Ore veins visible in cave walls and when strip-mining
- Diamond sits just above the bedrock floor; coal is the common shallow ore

## Technical approach

- Five materials (CoalOre, IronOre, GoldOre, LapisOre, DiamondOre), Opaque
  class, procedural stone-base textures with colored speckles.
- `place_ores` post-pass in `generate_chunk` after cave carving, before tree
  stamping and water fill: per chunk, per ore, hash-driven blob count and
  positions (splitmix-style mix of the chunk's `detail_hash`), blobs fill
  spheres of stone/andesite only. Bands (Y, with SEA_LEVEL = 0):
  coal −128..24, iron −128..0, gold −128..−24, lapis −128..−48,
  diamond −128..−112. Blob counts/sizes per GEN_NOTES §6 table.
- Determinism: everything derives from the seeded chunk hash; same seed →
  same veins (covered by the determinism test).
- Blobs clipping at chunk borders is accepted (neighbour chunks generate their
  own independent blobs).

## Performance

~25 blobs/chunk × small bounding boxes ≈ a few thousand voxel writes —
negligible next to generation.

## Test plan

- Determinism (existing same-seed test covers ores)
- Band invariants: scan 3×3 chunks; coal exists at seed 42; every iron voxel
  ≤ sea level; every diamond voxel in −128..−112
- Playtest: strip-mine down; find coal early, diamonds near bedrock

## Slices

- [x] S1: ore materials + procedural textures + registry
- [x] S2: `place_ores` post-pass + band table + tests

## Parallelization

All class S → serial, orchestrator-owned.

## Risks and rollback

- Veins too rare/common → counts/sizes are a const table; tune after playtest
- Blobs replacing cave-adjacent stone looks odd → only stone/andesite replaced

## Change log

- Dec 2026: initial.
- Dec 2026: S1-S2 complete. Five ore materials with procedural speckle
  textures; hash-driven blob veins clamped to their depth bands (blob shape may
  not exceed its band). Diamonds sit just above bedrock; coal is the common
  shallow ore. Worker 85.4 ms/chunk; 68 tests green.
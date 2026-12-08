# 0001. Mesh-time light derivation

Status: ACCEPTED
Date: Dec 2026

## Context

Caves ship with the light engine because pitch-black caves are unplayable. Light
could be stored per voxel and synced across chunk borders (Minecraft-style), but
light is a pure function of the voxel grid: skylight columns, water attenuation,
and torch block light all derive from the materials and their arrangement. The
mesher already assembles a plus-shaped five-chunk window per chunk (target + four
orthogonal neighbours) for cross-chunk culling, and the worker keeps a persistent
voxel cache, so neighbours are always available at mesh time. The perf margin
against the 110 ms/chunk budget is thin, ruling out wider windows.

## Decision

Compute light at mesh time over the mesher's existing five-chunk window, and
never store or sync it. Skylight runs as vertical columns at level 15 through
air (water attenuates 3 per block) with shadow-boundary BFS spread; torch block
light is a BFS seeded at 14, decaying one per block through air. Each emitted
face samples the light of the cell it faces into the vertex's packed `light`
attribute (sky high nibble, block low nibble); the shader multiplies the lit term
by max(sky, block)/15. Edits are automatically consistent because a remesh is a
relight.

## Consequences

- No light transport problem, no stored-light sync, nothing to persist — light is
  derived, so remeshing after an edit relights correctly.
- The five-chunk window bounds light sources: torch light is border-safe (range
  14 < chunk width 64, and the orthogonal neighbour is always in the window,
  regression-tested), but sources two or more chunks away and diagonal-corner
  routing truncate. Accepted v1 limits; a 3×3 window is deferred until mesher
  optimization lands AND measured headroom exists (DECISIONS #18).
- Light computation costs ~13 ms/chunk inside the worker build; the transient
  nibble-packed arrays (~6 MiB per window) are freed after the mesh build.
- `WindowLight::light_at` returns FULL_SKY for positions outside the window — a
  known trap for future callers. Break particles avoid it via
  `Terrain::light_probe`, which builds the same window and falls back to a depth
  approximation when a neighbour chunk is ungenerated.

## Alternatives considered

- Stored per-voxel light with chunk-border sync: rejected — transport problem,
  sync complexity, persistence surface, and staleness after edits, for no
  measurable gain since light is a pure function of voxels.
- Whole-world light propagation queues: rejected — cost and memory dwarf the
  mesh-time derivation for a static, edits-rare world.
- 3×3 window now: rejected — the perf margin (~4.6 ms) cannot absorb nine chunks
  of light computation.

## Links

- `docs/design/phase-4-caves-light.md` (S3/S4)
- `docs/ARCHITECTURE.md` invariants (light-window limits)
- `docs/DECISIONS.md` #18 (light-window deferral)
- ROADMAP Phase 4
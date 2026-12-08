# Design: Phase 7 — Feel polish: AO, held block, particles, water motion

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 7

## Goal

The last mile of "feels like classic Minecraft": corner shading (ambient
occlusion), the held block in view, break particles, and living water.

## Non-goals

Audio (deferred, DECISIONS #4), smooth lighting (flat per-face light stays),
block updates/decay, first-person hand animation.

## Reference parameters

`docs/GEN_NOTES.md` §9 (AO approach, wgpu notes); audit §2 (vertex slot,
buffer structure, render passes).

## Player-visible changes

- Block corners and crevices shade darker (the iconic MC look)
- The selected block appears in the lower-right of the view
- Breaking a block bursts small textured fragments
- Water surfaces ripple subtly

## Technical approach

- **AO (S1):** mesher samples three opaque neighbors in the face's neighbor
  plane per corner (side1/side2/corner → 0..3 levels); the mesher window
  widens from the plus-shaped five to a 3×3 (diagonals needed for corner
  samples; light keeps the plus window). `Vertex` gains an `ao: f32`
  attribute; shader darkens albedo by `1 - (3 - ao)/6`. Plants get full AO.
- **Held block (S2):** a small cube drawn in a fixed screen-space corner with
  the selected material's textures, slightly rotated; separate draw after
  terrain, reusing the terrain pipeline with a dedicated uniform/model matrix
  (or vertex-colored mini-cube if simpler). Selected material from the hotbar.
- **Particles (S3):** on break, spawn ~16 quads textured with the broken
  block's texture; CPU simulation (gravity, lifetime ~0.5 s), one dynamic
  buffer, alpha-tested pass.
- **Water motion (S4):** vertex-shader time-based displacement on liquid
  faces only (small amplitude, uniform time). Deferred if capacity runs out.

## Performance

- AO: ~12 neighbor lookups per emitted face ≈ +4–7 ms/chunk mesh; window
  widening adds neighbor generation only on first ring (worker cache absorbs).
- Held block: one extra 36-vertex draw — negligible.
- Particles: bounded pool, CPU update per frame — negligible.
- Budgets: worker ≤ 100 ms/chunk — AO measured in S1; if over, optimize the
  mesher scan before shipping.

## Test plan

- AO: isolated block → all vertices ao 3.0; diagonal neighbor above → one
  corner at ao 2.0; existing face-count tests unchanged
- Held block: render smoke; playtest (selection updates the corner block)
- Particles: break → pool spawns, expires; no buffer leak
- Playtest: corners shaded; held block visible and switches with the hotbar;
  break bursts; water ripples

## Slices

- [ ] S1: per-vertex ambient occlusion
- [ ] S2: held-block viewmodel
- [ ] S3: block-break particles
- [ ] S4: water surface motion (defer if capacity runs out)
- [ ] S5: README + docs updates

## Parallelization

All class S → serial, orchestrator-owned.

## Risks and rollback

- AO pushes worker over budget → measure in S1; fallback: reduce sample
  count or optimize the mesher scan first
- Held-block draw interacts with shadows/fog → keep it unshadowed, fog-free
- Particles leak buffers → fixed pool, reuse

## Change log

- Dec 2026: initial.
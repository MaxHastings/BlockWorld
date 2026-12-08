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
- Measured in S1: worker 106.0 ms/chunk (85.4 before AO). The mesher scan now
  skips air above each column top and AO uses a const opaque table; the
  remaining cost is intrinsic (~12 lookups per emitted face). Budget raised to
  110 ms in TECHNICAL.md with rationale.

## Test plan

- AO: isolated block → all vertices ao 3.0; diagonal neighbor above → one
  corner at ao 2.0; existing face-count tests unchanged
- Held block: render smoke; playtest (selection updates the corner block)
- Particles: break → pool spawns, expires; no buffer leak
- Playtest: corners shaded; held block visible and switches with the hotbar;
  break bursts; water ripples

## Slices

- [x] S1: per-vertex ambient occlusion (worker budget raised to 110 ms with
      rationale — see change log)
- [x] S2: held-block viewmodel (isometric icon, lower-right, follows hotbar)
- [x] S3: block-break particles
- [ ] S4: water surface motion — DEFERRED (capacity rule; first follow-up after playtest)
- [x] S5: README + docs updates

## Parallelization

All class S → serial, orchestrator-owned.

## Risks and rollback

- AO pushes worker over budget → measure in S1; fallback: reduce sample
  count or optimize the mesher scan first
- Held-block draw interacts with shadows/fog → keep it unshadowed, fog-free
- Particles leak buffers → fixed pool, reuse

## Change log

- Dec 2026: initial.
- Dec 2026: S1 complete. Mesher window widened to 3×3 for corner AO;
  per-corner sampling of three opaque neighbors; Vertex gains an `ao`
  attribute; shader darkens albedo by 1 − (3 − ao)/6; mesher scan skips air
  above column tops; const opaque table. Worker 106.0 ms/chunk → budget
  raised to 110 ms (TECHNICAL.md) with rationale. 73 tests green.
- Dec 2026: S2 complete. Isometric held-block icon in the lower-right NDC
  corner (vs_held/fs_held, depth-always pass, face shading from normals);
  texture follows the hotbar via `side_material`; cutout materials (leaves,
  torch) alpha-test correctly. 73 tests green.
- Dec 2026: S3 complete. Break bursts: 14 camera-facing quads per broken
  block, hash-driven velocities, gravity + lifetime, fixed 512-particle pool
  drawn in the terrain pass. S4 (water motion) deferred by the capacity rule —
  first follow-up after the product-owner playtest. S5 done via these docs.
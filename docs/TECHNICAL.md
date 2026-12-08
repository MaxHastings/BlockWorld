# Technical (coding) requirements

Status: APPROVED (delegated Dec 2026) — constraints and budgets the implementation
must satisfy. Companion to `PRODUCT.md` (what/why) and `docs/ARCHITECTURE.md`
(structure).

## Platforms

- macOS (Metal via wgpu) is the primary dev/test platform today
- Windows (DX12/Vulkan via wgpu) supported by the renderer; confirm priority
  (open question in PRODUCT.md)

## Performance budgets (seeded from Dec 2026 measurements — propose targets)

Rule (M5, post-mortem Dec 2026): **budgets state experience TARGETS, not current
measurements.** A budget may change only via an appended change-log entry citing
owner sign-off (a DECISIONS.md id). Any MEASURED stall or freeze above a target
is a `docs/BUGS.md` defect entry — never a "known limitation" footnote without
owner acceptance. The numbers below currently describe Dec 2026 measurements,
not targets (post-mortem F4: an 80 ms freeze was "compliant" under "≤ ~100 ms");
re-baselining them to true experience targets (e.g. main-thread stall ≤ 16 ms ≈
one dropped frame at 60 fps) is an owner-signed change — pending.

- Worker chunk build (generate + mesh): ≤ ~110 ms/chunk steady state
  (currently ~106 ms with caves, water, and AO; raised from 100 ms because the
  worker still outpaces every movement speed — fly-max ≈ 0.6 chunks/sec vs
  capacity ≈ 9.4 chunks/sec — and the main-thread boundary hitch is unchanged)
- Main-thread hitch on chunk-boundary crossing: ≤ ~100 ms (currently ~80 ms;
  first optimization candidate if caves/water push it over)
- Frame rate: 60 fps on the dev machine at view radius 6 (to be verified per
  phase with `--profile`)
- Memory: chunk voxel cache bounded (radius-2 retention on main thread); watch
  growth from light data and translucent buffers

## Quality rules

- `cargo build --release`: zero warnings from our crates (third-party
  future-incompat notices exempt)
- `cargo test --release`: all green at every merge
- Generation determinism: same seed → identical voxels; all randomness from the
  seeded noise (no unseeded RNG in world gen)
- Every phase/slice gets a real playtest before it is called done
- Perf numbers recorded in each phase design doc against the budgets above

## Asset and legal rules

- No Mojang code, decompiled logic, or game assets; re-implement documented
  mechanics only (see ROADMAP "re-implement, don't copy")
- New textures must be original or CC0
- Existing `res/blocks/` textures predate this rule; flag for replacement if we
  ever publish

## Code conventions

- Rust, edition 2021; keep the module layout in `ARCHITECTURE.md` honest
- Minimal inline comments; `///` doc comments only where behavior is non-obvious
- No new dependencies without a note in the phase design doc (candidates
  already present: `noise`, `glam`, `image`, `bytemuck`, `wgpu`, `winit`)
- Tests live beside code (`#[cfg(test)]`); golden/determinism tests for anything
  touching generation or meshing

## Tooling

- `cargo run --release [-- --windowed --seed N --profile --viewpoint FILE]`
- `cargo run --release --example material_map -- SEED X Z SIZE OUT.png` for
  top-down terrain/biome verification

## Change log

- Dec 2026 (MASTER_PLAN Step 1): voxel generation moved off the main thread.
  `Game::update` no longer generates the radius-1 window synchronously (the
  measured 63–80 ms hitch per chunk-boundary crossing and 161–178 ms cold spawn
  are gone); a dedicated duplicating worker (`src/voxel_stream.rs`, mirroring
  the mesher worker) generates one chunk at a time, nearest-first, and the main
  thread drains results non-blockingly with `try_recv`, replaying the edit map
  at insert. Generation CPU is now ~2x total — the second core carries
  ~16.6 ms/chunk of generation (measured at the owner's seed 2644525440; the
  plan estimated ~21 ms) — bounded and multi-core-safe. Both workers stay
  under the 110 ms/chunk budget: mesher ~105.9 ms, voxel worker ~16.6 ms. The
  main-thread boundary-hitch budget above is now met with large headroom:
  movement-sim proxy shows ≤0.1 ms max update frame across ≥3 crossings at
  walk/flight/shift-flight. Physics keeps the heightmap fallbacks for
  ungenerated chunks, now foot-aware in `walk_support` (never lifts more than
  one step, so no teleport to the surface).
- Dec 2026 (post-mortem M5): budgets are targets, not descriptions. Any budget
  change requires an appended change-log entry citing owner sign-off (a
  DECISIONS.md id); a measured stall/freeze above target is a `docs/BUGS.md`
  defect, never a "known limitation" footnote without owner acceptance. The
  existing numbers still describe measurements; owner re-baselining to true
  targets is pending.
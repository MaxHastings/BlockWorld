# Technical (coding) requirements

Status: APPROVED (delegated Dec 2026) — constraints and budgets the implementation
must satisfy. Companion to `PRODUCT.md` (what/why) and `docs/ARCHITECTURE.md`
(structure).

## Platforms

- macOS (Metal via wgpu) is the primary dev/test platform today
- Windows (DX12/Vulkan via wgpu) supported by the renderer; confirm priority
  (open question in PRODUCT.md)

## Performance budgets (seeded from Dec 2026 measurements — propose targets)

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
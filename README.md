# BlockWorld

A small first-person procedural terrain explorer, now built with Rust and wgpu. It generates a diggable voxel landscape from seeded elevation and terrain-region maps and lets you explore in flight or on foot, breaking and placing blocks as you go. The Rust renderer uses Metal on macOS and DirectX 12 or Vulkan on Windows through wgpu.

## Run

Install the [Rust toolchain](https://rustup.rs/), then from this folder run:

```sh
cargo run --release
```

The game opens fullscreen on the primary display. For a regular window:

```sh
cargo run --release -- --windowed
```

Pass `--seed 42` to revisit a landscape. A matching `world.bwv` resumes your block edits. A seed switch saves the world you are leaving to `world.bak.bwv` before switching. F5 saves the camera, seed, and sun position to `viewpoint.bwv`; F9 loads it. Use `--viewpoint FILE` to load and save a named viewpoint file. An explicit `--seed` overrides the seed in that file, so you can compare different landscapes from the same camera coordinates.

Use `--profile` to print chunk generation and upload times. When timestamp queries are supported, it samples full-frame, shadow-generation, and terrain-pass GPU time every 30 frames.

The same commands work on macOS and Windows. The first build downloads dependencies and takes longer. Press Escape to exit.

## Controls

| Key or input | Action |
| --- | --- |
| Mouse | Look around |
| W, A, S, D | Move |
| Left Shift | Fly 10 times faster |
| G | Toggle between flight and walking |
| Space | Jump while walking; hold to swim up in water |
| Left Click | Break the targeted block |
| Right Click | Place the selected block |
| 1-9, 0 | Select block material (grass, dirt, stone, sand, gravel, oak log, spruce log, spruce leaves, torch, water) |
| R | Generate a new landscape |
| F5 / F9 | Save / load the viewpoint file |
| P | Pause or resume the sun and shadow movement |
| Escape | Close the game |

Flight is the default. Walking adds gravity, jumping, and voxel-body collision — you can walk into caves and under overhangs, auto-step over one-block ledges at any height, and climb out of water onto beaches instead of getting stuck at the shore; swimming into a sheer cliff keeps you in the water rather than embedding you in it. Terrain below sea level floods into oceans and lakes with sandy beaches — walk into shallows or hold Space to swim, with a blue-tinted view underwater. Connected carver-worm cave networks honeycomb the underground, with visible surface entrances you can walk into (entrance light shafts admit skylight) and rare ravines cutting the surface down from the land (owner-gated at playtest); away from skylight cave interiors read as a dim silhouette instead of pure black, and a placed torch lights them. Sub-sea caves stay dry below the ocean floor. Surface water is static and does not flood openings. Trees are breakable voxel blocks placed per biome (oak, birch, spruce); ground plants are still unbreakable scenery overlays. Viewpoint files store camera and scene settings.

Known limitations tracked in `docs/BUGS.md`: light is computed over a five-chunk window, so sources two or more chunks away and diagonal corners do not propagate (BUG-001, accepted per DECISIONS #18); water is static and player-placeable (BUG-002, DECISIONS #3), but placed water cannot be broken yet (BUG-003, DECISIONS #16); torches are solid for physics and raycast, so you cannot walk through them (BUG-004, open — owner call pending).

## Project layout

- `src/` contains the Rust game, terrain generator, wgpu renderer, and WGSL shaders. `render/scene.wgsl` shares sky color and lighting data between the terrain and sky shaders.
- `res/blocks/` holds the block and plant textures embedded by the Rust game.
- `Cargo.toml` declares the Rust dependencies.
- `REFACTORING.md` records the architecture review and completed refactoring plan.

The Rust renderer has a 600-second sunrise-to-sunrise cycle. The sun stays above the horizon for 300 seconds, with warm sunrise and sunset, a clear daytime sky, and a moonlit blue night with stars. Directional shadows are rendered from terrain and spruce-tree geometry into two stabilized depth-map regions; alpha-tested leaves use the same cutoff in both passes. Ground plants sway but do not cast shadows. Block textures use per-material mipmaps to reduce distant shimmer while keeping nearest-filtered magnification crisp. Shadow range is bounded and fades toward the horizon and outer region. Moonlight lights terrain without casting shadows. See [SHADOWS.md](SHADOWS.md) for the renderer design and its tradeoffs.

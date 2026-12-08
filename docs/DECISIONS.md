# Decisions

Status: APPROVED — orchestrator defaults, Dec 2026. The product owner delegated
execution ("continue until the north star is complete to playtest"); every item
below is recorded here and can be vetoed at any time.

## Product open questions (from PRODUCT.md)

1. **Target era:** Beta 1.7.3 feel (ROADMAP default).
2. **Breaking:** keep instant creative-style breaking. Mining times deferred.
3. **Water:** static source bodies only. Flow simulation out of scope.
4. **Audio:** deferred until after the north star (kira already selected when added).
5. **Bedrock:** unbreakable floor layer at `WORLD_FLOOR`.
6. **Mobs:** out of scope.
7. **Persistence:** per-chunk edit log (not full voxel snapshots); save-on-quit,
   load before first chunk generation.
8. **Platforms:** macOS primary; Windows parity maintained through wgpu.
9. **Single-player:** confirmed.

## Additional decisions made during execution

10. **Feel target: post-1.8 classic, not literal Beta 1.7.3.** Verification
    (`docs/research/05-beta-verification.md`) shows literal 1.7.3 differed: a
    different biome set (Rainforest, Seasonal Forest, Savanna, Shrubland, Tundra,
    …; no Ocean/River/Mountain biomes), carver/worm-tunnel caves (noise "cheese"
    caves are a 1.17+ feature), and no ravines. We target the classic feel people
    actually remember (post-Adventure-Update, pre-Caves-&-Cliffs): the biome set
    and cave style in GEN_NOTES map cleanly onto our deterministic per-chunk noise
    pipeline. Sea level Y 64 confirmed for beta (63 post-1.8); ours is retuned
    anyway. Birch-in-Forest / spruce-in-Taiga tree rules confirmed. Andesite stays
    (beta never had it, but it is a standing project feature).

## Execution defaults

- Design docs are self-approved by the orchestrator under delegation; the product
  owner reviews artifacts afterwards. Milestone playtests remain the product
  owner's; interim gates are automated (build/test/perf per `docs/QA.md`).
- Sub-agents fan out only for isolated class-R/I work; all coupled (class-S) code
  is owned by the orchestrator per `docs/PROCESS.md`.
- Bug tracking: GitHub Issues not assumed; bugs found in playtests are fixed in
  the current slice or logged here.

## Consolidation decisions (Dec 2026)

11. **Backup-on-seed-switch.** Any operation that would displace the live world
    with a different seed (R regenerate, viewpoint apply with a differing seed)
    or overwrite a differently-seeded `world.bwv` on quit first rotates the
    displaced world into a single rotating backup, `world.bak.bwv`. A missing or
    malformed world file is never backed up and never crashes the save. This
    closes the data-loss path (consolidation finding (b)/N11): the previous
    world's seed and edits always survive a seed switch. Same-seed viewpoint
    applies keep edits and write no backup.

12. **Ocean-floor surface rule.** Submerged non-rock columns (height below
    `SEA_LEVEL`) get a Sand surface and Sand subsoil, so ocean floors read as
    sand→stone per GEN_NOTES §2 instead of the previous grass/dirt. The surface
    decision is centralized in one sea-level-aware `surface_rule` (voxels.rs).
    The beach band `[-3, +2]` and deserts stay sand; rock, snow, and
    above-sea-level grass are unchanged. Submerged rock columns keep their rock
    surface (outcrops stay rock). Gravel ocean-floor patches are deferred.

13. **Tree/beach exclusion.** Trees are never stamped on columns below
    `SEA_LEVEL + 3` — i.e. no trees on submerged columns and none in the beach
    band (GEN_NOTES §2 beach row: "none"). Stamping order is unchanged (before
    water fill), so it is now harmless. This removes drowned trunks/canopies and
    beach-band trees.

14. **Voxel-gated vegetation.** Plant overlays are placed only where the actual
    voxel state allows: the column's topmost solid is GrassTop, the cell above is
    open air, and that surface is above sea level. This keeps plants off dug
    holes, placed blocks, tree trunks, ocean floors, and desert sand (consolidation
    finding N4), while species selection still follows the moisture/meadow rules
    of `column_at`. The plant base uses the real surface y, not the noise column
    height.

15. **Water-exit step allowance.** A swimming player gets a larger step
    allowance — `WATER_STEP_HEIGHT` = 2.5 versus the 1.0 land step — applied to
    both horizontal collision and the floor query, so they can climb out of water
    onto beach-band land (heights up to `SEA_LEVEL + 2`) instead of being stuck at
    the shore (consolidation finding N2). A 4+ block cliff beside deep water stays
    unclimbable. The swim constants themselves (gravity, velocity, sink speed) are
    unchanged.

16. **Placed water cannot be removed (documented limitation).** Water placed
    from the hotbar is permanent: raycasts pass through liquids, so a water
    block cannot be targeted or broken (consolidation finding N10). Phase 1
    documented "breaking water not supported yet" when water was not
    player-placeable; water is now placeable, so the limitation is
    user-visible. Implementing water-breaking would change raycast/placement
    semantics and is an owner call — the default is to document only (Step
    7.2); if the owner wants it later it becomes a follow-up phase. Flow
    simulation stays out of scope (product question 3).

17. **Highlight implementation: line-list wireframe.** The targeted-block
    highlight (finding N3 — the state was tracked every frame but never drawn)
    renders as a 12-edge cube wireframe: a dedicated line-list pipeline with
    `vs_highlight`/`fs_highlight` entry points in `terrain.wgsl`, inflated
    0.005 so the lines sit just outside the block without z-fighting,
    depth-tested (`Less`) without depth write, and excluded from shadows.
    `highlight_vertices` is the countable test seam: empty when inactive,
    24 vertices when active. Alternatives rejected: a solid translucent box
    (overdraw + transparency state, obscures the block) and a shader overlay
    (more plumbing for the same look). The wireframe matches the classic look.

18. **Light-window deferral (3×3 window).** The mesher's light window stays
    plus-shaped — the target chunk plus its four orthogonal neighbours (five
    chunks). Known truncations, accepted for v1: light sources two or more
    chunks away do not propagate, and diagonal corners receive no spread from
    diagonal chunks. Torch light is border-safe (range 14 < chunk width 64, and
    the orthogonal neighbour is always in the window — regression-tested). A
    3×3 window is deferred until mesher optimization lands AND measured
    headroom exists against the 110 ms/chunk budget (recent sustained runs
    101.2–104.1 ms). See ADR #1 and the ARCHITECTURE invariants.
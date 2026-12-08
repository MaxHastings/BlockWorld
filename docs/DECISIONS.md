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

## Master-plan decisions (Dec 2026)

19. **Async voxel generation (MASTER_PLAN Step 1).** Voxel generation moved off
    the main thread to a dedicated *duplicating* worker (`src/voxel_stream.rs`),
    mirroring the mesher worker (`render/chunks.rs`) — one request in flight,
    nearest-first over the radius-1 physics window, results drained with
    `try_recv`, generation-guarded. It does NOT hand off from the mesher worker:
    both call the same pure `generate_chunk`, so determinism and the golden
    hashes are preserved. The worker generates CLEAN voxels; the main thread
    replays the entire edit map at insert (`Terrain::insert_generated`) — no edit
    versioning, idempotent, cheap. Generation CPU is now ~2x total: the second
    core carries ~16.6 ms/chunk (measured, owner seed 2644525440) against the
    mesher's ~105.9 ms — both under the 110 ms budget. `walk_support`'s
    ungenerated-chunk fallback is foot-aware (never returns a support more than
    one step above the feet), so a below-surface player steps up instead of being
    clamped to the surface. This kills the measured 63–80 ms per-boundary-crossing
    and 161–178 ms cold-spawn stalls (finding D1); the movement-sim proxy shows
    ≤0.1 ms max update frame across ≥3 crossings at walk/flight/shift-flight.

20. **Step-climb epsilon + lift-clearance collision model (MASTER_PLAN Step 2a).**
    `STEP_EPSILON` = 1e-3, defined once in `terrain.rs` and shared by
    `can_occupy` and `walk_support`. It widens the step limit so a 1-block step
    climbs at every height even when the feet snap a hair below the true integer
    (`(3.0+1.7)-1.7 = 2.9999998`) — fixing the epsilon-stuck bug at heights 3 and
    63 (finding D2). `can_occupy` computes the candidate lift at the destination:
    the **max support across all destination columns** (the AABB spans up to 2×2),
    capped by the step limit so a tall column's over-limit top is never used — then
    checks the destination body **at the lifted feet level** for solid intersection
    and blocks if it intersects. This climbs 1-block steps everywhere, blocks entry
    into a sheer cliff (the player stays in the water instead of being embedded),
    and still climbs a 2-block beach. `MAX_STEP_HEIGHT` / `WATER_STEP_HEIGHT` are
    unchanged — `STEP_EPSILON` is a numerical tolerance, not a feel constant. A
    blanket epsilon alone was rejected: it makes the 4-block water cliff climbable
    (the player escapes to the top).

21. **Light-floor brightness constant (MASTER_PLAN Step 2b).** `FLOOR_LEVEL` in
    `terrain.wgsl` sets a minimum light level for unlit cells:
    `brightness = max(max(sky, block), FLOOR_LEVEL) / 15.0` (WGSL `max` is binary,
    so nested). `FLOOR_LEVEL` = 1.5 → 10% brightness — a starting point within the
    plan's proposed 1..2 range; the **product owner tunes the exact value at
    playtest** (the visual look is an H-task gate, not headless-verifiable). Lit
    cells are unaffected (max picks sky/block above the floor), so surface and
    torch lighting are unchanged. This keeps caves dark but dimly visible as a
    silhouette instead of pure black (finding D3).

22. **Java implementation retention (MASTER_PLAN Step 3) — OWNER-GATED, PENDING.**
    The pre-rebuild Java implementation (`src/Blockworld/`, `pom.xml`,
    `run-blockworld.command`, `res/textures.png`) is inert (cargo never compiles
    it) but the README documents it as retained-for-reference, so deletion needs
    owner sign-off. **Not deleted in this pass** — flagged for the owner. The dead
    `Vertex` `block_x/y/z` fields (12 wasted bytes/vertex, 21% of the old 56-byte
    stride, never read) WERE removed (Step 3, Vertex-trim half; stride now 44).
    `SPEC_SHEET.md` (untracked, describes a non-existent architecture) is
    untouched — the owner decides delete vs rewrite.

23. **Render/streaming perf (MASTER_PLAN Step 4) — DEFERRED, gated.** Step 4 is
    gated on an H-task `--profile` GPU-frame measurement the executor cannot
    perform headlessly. Not started (no speculative optimization — risking the thin
    mesher budget). Flagged for the orchestrator/owner to measure and decide.

24. **Java implementation deleted (MASTER_PLAN Step 3) — resolves #22.** The owner
    signed off on the retention gate; the pre-rebuild Java implementation
    (`src/Blockworld/`, `pom.xml`, `run-blockworld.command`, `res/textures.png`)
    is deleted. All four were tracked, so they survive in git history. Pre-delete
    verification: nothing in the Rust codebase or examples references
    `res/textures.png`; `res/blocks/` is still embedded by `terrain/material.rs`
    and stays. README project-layout bullets updated accordingly. The stale
    `SPEC_SHEET.md` (untracked, non-existent `BlockStorage`/`ChunkBlocks`
    architecture) was preserved in history in its own commit, then removed —
    recoverable via `git show`.

## Post-mortem process fixes (Dec 2026)

25. **Post-mortem accepted; process fixes M1–M7 applied.** The owner accepted
    `docs/POSTMORTEM.md` (findings F1–F12; ranked menu M1–M7) and delegated
    applying its process fixes. Applied: **M1** — banned "playtest-ready"/
    "complete"/"done" declarations; every handover carries a two-column
    headless/owner coverage table diffed against the QA.md checklist
    (PROCESS.md DoD, QA.md); **M2** — `docs/OWNER_FEEDBACK.md` append-only
    ledger, seeded with the three known playtest verdicts (OF-1..OF-3); no new
    cycle begins without citing one; **M3** — `docs/BUGS.md` defect ledger with
    mandatory disposition, seeded with every open item found (README known
    limitations, MASTER_PLAN deferrals, unfixed post-mortem findings F2/F7/F8,
    the CI failures); **M4** — verification floor (QA.md): feature→test mapping
    with countable draw seams before a cycle starts, full-domain invariant
    sweeps, ≥1 real-owner-world scenario per pillar; **M5** — budgets are
    targets, not descriptions (TECHNICAL.md); a measured stall/freeze is a
    BUGS.md defect, never a "known limitation" footnote without owner
    acceptance; **M6** — critic pass required before any cycle handover
    (PROCESS.md Orchestration); **M7** — declared CI run locally at every
    handover (QA.md), after the cleanup below.

26. **Owner pre-delegation of the selection.** For this run, the owner
    pre-delegated the decision to apply the post-mortem's process fixes
    autonomously — no further owner input. Recorded here per the PROCESS.md
    rule that chat decisions get written into the owning doc.

27. **Owner waiver of owner-touchpoint gates — CURRENT CAVE RUN ONLY.** The
    owner waived the owner-touchpoint gates for the current cave work run
    only: the M2 citation gate (the run starts from the halted state plus
    `docs/POSTMORTEM.md`, not a new owner playtest verdict — recorded in
    `docs/OWNER_FEEDBACK.md`, "Waiver on record") and the owner review
    touchpoint for this run's process changes. The waiver does not generalize:
    every subsequent cycle must cite an OWNER_FEEDBACK entry and pass the
    owner-touchpoint gates.

28. **CI cleanup outcome.** `cargo fmt --all -- --check` was failing (drift
    across 17 files — larger than the post-mortem's 5-site sample); fmt applied
    mechanically in commit `6f23b53`; the check now exits 0. `cargo clippy
    --locked --all-targets -- -D warnings` was failing (25 errors on the test
    target); all tracked-code lints fixed mechanically in commit `b0965d0`:
    range-contains rewrites, is_multiple_of rewrites, iterator rewrites of the
    needless_range_loop sites, as_chunks rewrites, and an unnecessary_unwrap
    restructure — behavior-neutral, proven by the green suite (140 passed, 2
    ignored) at every commit. Four too_many_arguments sites carry documented
    `#[allow]`s (BUG-017, open — the proper fix is a signature refactor). One
    clippy error remains in untracked `examples/cave_probe.rs` (BUG-018, open —
    guardrail forbade touching the file; note `cargo fmt --all` reformatted it
    as an unavoidable side effect, uncommitted, semantics-preserving). One
    transient test failure was observed during the cleanup gate and did not
    reproduce on two reruns (BUG-016, open). fmt passes; clippy passes on all
    tracked code.

29. **Golden chunk hashes re-baselined for the cave redesign (cave-system S2).**
    The carver-worm networks replace the tunnel noise band, so the dry-guard
    chunk hashes at seed 42 ((0, 1), (1, 1)) drift intentionally — caves live
    inside the dry-guard chunks too (spec §7.5 anticipated this: the re-baseline
    lands with S2, not S6, or S2's own tree-green fails). New baseline asserted
    by `golden_chunk_hashes_guard_consolidation`: (0, 1) `0xe8a5d6290b9e9b42`,
    (1, 1) `0xfb8932f6797601c5` (consolidation-era values were
    `0x1efcdb3b90ab489b` / `0x2348c4b0929c2357`). The guard's stale comment
    ("MUST stay identical through Steps 2–7") is reworded to cite this entry;
    after re-pointing it resumes catching unintended drift, so its protective
    purpose holds (the dry-guard precedent survives — the cave deltas are
    asserted at the new baseline with owner-visible acceptance per M3/M5).
    Owner-visible acceptance recorded here; the cave-style decision itself
    remains an owner playtest item (S2 playtest criteria in the design doc).

30. **Golden chunk hashes re-pointed again at cave-system S3, under the #29
    citation.** The S3 entrance pass opens entrances inside the seed-42 dry-guard
    chunks too (spec §7.5: "every later slice that changes generation … re-checks
    the guard and re-points it under the same DECISIONS citation if it drifts"),
    and the S3 reachability tuning raised `CAVE_BREACH_DEPTH` 6 → 12 (candidate
    mass), which also changes seed-42 generation. New baseline asserted by
    `golden_chunk_hashes_guard_consolidation`: (0, 1) `0x5e861d06efeb924a`,
    (1, 1) `0xb5debfd430359667` (S2-era values `0xe8a5d6290b9e9b42` /
    `0xfb8932f6797601c5`; intermediate S3-breach-6 values
    `0x367db0e357a4f925` / `0xfad22ff55c649acc` were never the final committed
    constants). After re-pointing the guard resumes catching unintended drift.
    Owner-visible acceptance recorded here; the entrance-frequency and
    reachability decisions themselves remain owner playtest items (#31 + the S3
    playtest criteria in the design doc).

31. **Reachability concession itemized at cave-system S3 (owner accept/reject).**
    The §7.2 target "cave cells reachable from a surface opening ≥ 15%" is MET on
    the cross-check windows (seed 42: 15.70%; seed 987654: 29.68%) but NOT on the
    owner window: best measured **13.83%** after exhausting the §3.3 entrance
    tuning ladder. Measured tuning attempts on the owner window (all with the
    shallow gate ≥16% and the entrance band passing): `ENTRANCE_MIN_SPACING` 6 → 5
    (13.66%, entrances 223) → back to 6; `CAVE_BREACH_DEPTH` 6 (13.64%) → 8
    (13.76%) → 12 (13.83%, CHOSEN); `SHALLOW_CARVER_FRACTION` 0.6 → 0.75 (13.84%
    at breach 12, 13.87% at breach 8 — no material benefit and a thin shallow
    margin at 16.0%; rejected, the S2 value 0.6 stands). Why unreachable with
    the stated knobs (structural, measured): dry entrances connect only to cave
    components that contain shallow (candidate) cells; ~43.6% of the owner-window
    cave air sits in deep components with NO cell at depth ≤ 12 (no entrance can
    ever touch them), and the owner window's ocean-floor openings (63 of 232)
    connect large networks that the air-reach model cannot count — water blocks
    it, and §4.2 documents that only openings above sea level are reachable by
    swimming. The owner-facing quality metric shows the integration failure mode
    (§7.1 "entrances into shallow pockets / pebbles") is NOT present: entrances
    lead into real networks — mean connected component 28,390 cells, 94.0% of
    entrances into components ≥ 100 cells, mean depth reached 28.1, max 79.
    Per the §7.2 concession mechanics: the owner decides at playtest — accept
    (the bound updates to the recorded number under this citation; the probe check
    stays, downgraded to report) or reject (the slice reverts or the constants are
    re-tuned at the owner's direction). Either way the tree stays green; the
    probe assertion is never deleted or silently weakened. The automated suite
    carries NO failing check for this target (the concession never leaves a
    failing automated check in the tree).

    **Amendment (2026-12-08, orchestrator + re-tune agent — the concession is
    RESCINDED).** The "ladder exhausted" premise recorded above is FALSE. The
    entry is kept unaltered as the record of what was decided then; this
    amendment is the correction, itemized per the post-mortem honesty rule.
    The implementation critic's handover pass (design-doc FINDING 1) re-measured
    the §3.3 rungs the S3 ladder never tried (owner window, SURFACE definition —
    the definition the probe's --gate-reachability gate uses; FINDING 3's
    definition mix is resolved by citing the surface definition throughout):
    breach 16 → 13.91%; breach 20 → 18.88% PASS; breach 24 → 19.10% PASS —
    with entrance density under the cap, depth-8 ≥ 16% PASS, porosity inside
    the 4–8% band, and BETTER entrance quality than breach 12 (mean component
    28,390 → 33,947 cells; entrances into ≥ 100-cell comps 94.0% → 95.4%;
    mean depth 28.1 → 34.3). The re-tune ADOPTED breach 20: it meets the
    ≥ 15% target with margin (18.88%), is the minimal deviation from the S3
    value, and improves cave quality; breach 24 was not chosen (larger
    deviation, no gate-side benefit — the target is met either way). The
    re-tune's own measurement at breach 20 (commit `398aa1c`; all gates green,
    probe exit 0 on all three windows): owner-window reachability 18.88%,
    seed 42 21.89%, seed 987654 35.96% — all ≥ 15% PASS; entrance band
    two-sided gates exit 0 (owner 283 entrances / 0.768%, seed 42 352 /
    0.955%, 987654 347 / 0.941%; cap 1.562% under, floors met);
    seamlessness gates exit 0; pockets 0.19–0.31% (≤ 5%); depth-8 columns
    16.4% (≥ 16% owner window); porosity 7.62% crust / 7.48% surface (owner
    window, inside 4–8%). Consequences: (1) the concession is RESCINDED — the
    S6 owner-playtest list item (7) ("accept 13.83% or reject") is withdrawn
    as a concession; entrance frequency at the breach-20 density remains an
    itemized owner playtest item; (2) the probe's reachability check is
    RESTORED as a real gate — a loud assertion, never downgraded again (the
    §7.2 accept-path downgrade "the probe check stays, downgraded to report"
    applies only to a concession that stands, and this one does not);
    (3) the structural-cause claim above ("~43.6% of cave air in components
    with no cell at depth ≤ 12") is accurate AT breach ≤ 12 only and was
    never a proof of unreachability at deeper rungs — critic FINDING 1 says
    exactly that. The owner may still reject the re-tuned constants at
    playtest (owner-tunable; a rejection reverts or re-tunes per the standing
    mechanics).

32. **Golden chunk hashes re-pointed a third time, at the breach-depth re-tune
    (CAVE_BREACH_DEPTH 12 → 20), under the #29/#30 sequence (spec §7.5).** The
    reachability re-tune adopts `CAVE_BREACH_DEPTH` 20 — a §3.3 tuning rung the
    S3 ladder never tried, measured by the implementation critic (handover
    FINDING 1: breach 16 → 13.91%, 20 → 18.88%, 24 → 19.10% owner-window
    surface reachability) and re-measured in this re-tune (see the #31
    amendment) — which changes generation inside the seed-42 dry-guard chunks:
    the deeper candidate band opens a different, denser set of entrances there.
    New baseline asserted by `golden_chunk_hashes_guard_consolidation`:
    (0, 1) `0xc46c4442b2121c66`, (1, 1) `0xbd01ba06c7953b57` (S3-era values
    `0x5e861d06efeb924a` / `0xb5debfd430359667`; S2-era values
    `0xe8a5d6290b9e9b42` / `0xfb8932f6797601c5`). Re-baselined in the SAME
    commit as the generation change per the §7.5 sequence recorded at #29/#30;
    the guard comment is reworded under this entry, and after re-pointing the
    guard resumes catching unintended drift. Owner-visible acceptance recorded
    here; the entrance-frequency and breach-depth decisions remain owner
    playtest items (the #31 concession is rescinded — see its amendment; the
    owner may still reject the re-tuned constants at playtest).
# QA strategy

Status: DRAFT — gates that run for every slice/phase, plus the manual playtest
protocol. Per-phase checklists live in the phase design doc.

## Automated gates (run for every merge)

```sh
cargo build --release   # must be warning-free for our crates
cargo test --release    # must be all green
```

- One test filter at a time for `--nocapture` runs (tooling constraint)
- Two perf ring benchmarks, both `#[ignore]`d (timing-sensitive under parallel
  load) — run each standalone and compare against `TECHNICAL.md` budgets:
  - Mesher: `profile_worker_persistent_cache_vs_fresh` (`voxel_mesh.rs`) —
    `cargo test --release profile_worker -- --ignored --nocapture`
  - Voxel generation: `profile_voxel_worker_generation` (`voxel_stream.rs`) —
    `cargo test --release profile_voxel_worker -- --ignored --nocapture`

## Handover vocabulary (M1, post-mortem Dec 2026)

- Banned in completion claims (commit messages, doc change logs, handover
  notes): "playtest-ready", "complete", "done" as a declaration about a build.
  The strongest available declaration is **"automated gates green — pending
  owner verification"**.
- Compliance: lint the banned phrases mechanically over the cycle's commit
  messages and new change-log entries at handover (a grep over completion
  claims, not a blanket word ban).

## Coverage table (required at every handover, M1)

Every handover artifact carries a two-column table over the manual playtest
checklist below; no item may be silently dropped — the table is diffed against
this checklist:

| QA.md checklist item | PROVEN headlessly (named test) | OWNER-ONLY (what only eyes judge) |
| --- | --- | --- |
| (every checklist item, one row) | (test name, or "none") | (the eyes-only judgment, or "—") |

"Done" for any slice or phase requires a recorded owner playtest in
`docs/OWNER_FEEDBACK.md`: date, build/commit, verdict, defects.

## Verification floor (required before every handover and at cycle start, M4)

- **(a) Feature→test mapping with countable seams.** Every feature PRODUCT.md
  claims maps to a named test. For rendering features the seam must be a
  countable draw vertex/line count or a draw-prep assertion — **naga syntax
  validity does NOT prove a feature renders** (post-mortem F6: the phantom
  highlight passed every gate with zero draw code).
- **(b) Full-domain invariant sweeps.** Every numeric physics/collision rule
  gets an invariant sweep over its FULL domain — e.g. all heights −100..=100 at
  both timesteps, not lucky samples (post-mortem F5: the stuck set {3, 63}
  slipped past tests using heights 10–14).
- **(c) Real-owner-world scenarios.** At least one scenario per product pillar
  runs against a REAL generated world — the owner's seed 2644525440 + edit log
  counts (the master-plan Step 2c pattern).
- **(d) Checklist coverage.** Every manual playtest checklist item maps to a
  named test or is explicitly marked owner-only.

The feature→test mapping must exist **before a cycle starts**, not be invented
at handover. Compliance (mechanical): the QA.md scenario tables are diffed
against PRODUCT.md's feature list — every feature must appear with a test name
or an owner-only flag; this check is proven to catch the phantom class (it is
how N3 was found).

## Declared CI gates (run locally at every handover, M7)

The repo declares CI in `.github/workflows/build.yml` (fmt + clippy + check +
test). The automated gates above are weaker than the declared standard —
post-mortem F10: the declared CI never gated any cycle, and the tree failed it.
Every handover additionally runs the CI commands locally and pastes the output
into the change log:

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release
cargo test --release
```

A handover with failing CI commands is not a handover — exceptions must be
ledgered in `docs/BUGS.md` with an explicit reason and owner-visible note.
Known state at this writing (Dec 2026): fmt green; clippy green on all
targets — BUG-017 (four documented `#[allow]`s) remains the only ledgered
exception, and BUG-018 is fixed (commit `680c571` adopted
`examples/cave_probe.rs` as a permanent verification tool; its clippy error
was fixed), so clippy exits 0 on `--all-targets`.

## Test categories

| Category | What it protects | Examples |
| --- | --- | --- |
| Unit | voxel get/set, classifier, coordinate math | `terrain.rs`, `blocks.rs` tests |
| Golden/determinism | same seed → identical output | `same_seed_produces_same_voxels`, `golden_chunk_hashes_guard_consolidation` |
| Mesher invariants | face counts, culling, UVs, materials | `voxel_mesh.rs` tests |
| Integration | edit → dirty → remesh → boundary correct; scenario flows | scenario tests below |
| Look-identical refactor guards | voxel-compare before/after | Phase 2a |

## Integration scenario tests (consolidation — present, not planned)

Each item of the consolidation plan's §6 checklist maps to a named, green test:

1. **Swim in ocean** (3.3/3.4): `falling_into_water_engages_swim_physics`,
   `swimmer_climbs_out_onto_a_beach`, `a_deep_water_cliff_stays_unclimbable`,
   `swim_up_speed_is_bounded_by_swim_velocity`, `sink_speed_is_clamped_at_sink_speed`,
   `player_never_sinks_through_the_floor`, `surface_bobbing_is_stable_over_100_seconds`,
   `water_does_not_block_movement`
2. **Torch at chunk border** (5.2): `torch_light_crosses_chunk_border`
3. **Viewpoint + world interaction** (1.1): `same_seed_viewpoint_keeps_edits_without_backup`,
   `viewpoint_different_seed_backs_up_live_world`, `save_with_backup_rotates_differing_seed`,
   `save_with_backup_same_seed_writes_no_backup`, `rotate_aside_keeps_newer_same_seed_backup`,
   `missing_or_corrupt_world_produces_no_backup`
4. **Persistence round-trip** (1.2): `round_trips_seed_and_edits`,
   `invalid_material_ids_are_rejected`, `boundary_material_ids_load`
5. **Particles in a cave** (5.1): `light_probe_surface_bright_underground_dark`,
   `light_probe_underwater_is_attenuated`, `light_probe_near_torch_is_lit`
6. **Held icon over water** (8.3): `held_icon_stays_in_bounds_and_lower_right_quadrant`
   (visually owner-checked)
7. **Walk in a cave** (3.1/3.2): `walking_in_a_cave_rests_on_the_cave_floor`,
   `walking_horizontally_inside_a_cave_works`, `walking_under_an_overhang_works`,
   `a_two_block_wall_blocks`, `a_one_block_step_is_auto_climbed`,
   `falling_from_a_ledge_lands_on_the_ground_below`
8. **Ocean floor composition** (2.1/2.2): `ocean_floors_are_sandy_and_free_of_grass_and_snow`,
   `no_trees_below_sea_level_or_in_beach_bands`, `low_terrain_fills_with_water`
9. **Vegetation vs edits** (2.3): `digging_a_grass_column_removes_its_plant`,
   `placing_a_block_on_grass_removes_its_plant`, `desert_surface_is_sand_and_rejects_plants`,
   `sand_surface_carries_no_plants`, `ocean_floor_chunk_has_no_plants`,
   `dry_meadow_chunks_still_have_plants`
10. **Golden drift** (0.2): `golden_chunk_hashes_guard_consolidation`

## Master-plan scenario tests (Dec 2026)

The master plan's playtest criteria and acceptance gates map to these named,
green headless tests (the owner's GUI playtest remains the final gate):

1. **Lag fixed — async voxel generation (Step 1):**
   `movement_sim_stall_budget_is_met_at_all_three_speeds` (max update frame
   ≤ 10 ms across ≥ 3 chunk-boundary crossings at walk/flight/shift-flight from a
   cold cache; was 63–178 ms), `paced_flight_sim_keeps_frames_cheap_while_the_worker_inserts`
   (real-time-paced: the drain/edit-replay/insert path stays cheap while the
   worker produces), `walking_sim_never_falls_through_and_never_clamps_upward`,
   `shaft_descent_from_cold_cache_never_clamps_to_the_surface` (foot-aware
   fallback — no teleport to the surface), and
   `an_edit_made_while_a_chunk_is_ungenerated_reaches_physics` (≤ 2-frame edit
   window, edit made mid-generation).
2. **Underground fixed — physics collision (Step 2a):**
   `one_block_step_climbs_at_every_height` (epsilon sweep, heights −100..=100 at
   both timesteps; pre-fix stuck at exactly {3, 63}, post-fix 0),
   `a_deep_water_cliff_stays_unclimbable` (sheer-cliff invariant: never enters the
   cliff column, never embedded, never reaches the top),
   `player_never_embedded_in_physics_scenarios` (never-embedded invariant), and
   `swimmer_climbs_out_onto_a_beach` (beach climb-out still works).
3. **Real-terrain underground (Step 2c, owner seed 2644525440):**
   `real_terrain_shoreline_step_climbs` (the owner's shoreline epsilon-stuck spot;
   fails at x = 652.7 with the fix removed — the plan's measured D2 freeze point)
   and `real_terrain_pocket_lands_on_floor` (walk into the dug pocket, land on the
   floor, walk back out).
4. **Caves visible — light floor (Step 2b):**
   `combined_terrain_shadow_shader_is_valid_wgsl` (naga validation of the
   `FLOOR_LEVEL` change). The visual result (dim silhouette, not pure black, and
   not daylit) is an owner playtest gate — not headless-verifiable.
5. **Worker perf ≤ 110 ms/chunk (both workers):**
   `profile_worker_persistent_cache_vs_fresh` (mesher) and
   `profile_voxel_worker_generation` (voxel worker), both `#[ignore]`d and run
   standalone per the automated-gates note above.

## Manual playtest protocol (human gate)

Every phase ends with a playtest by the product owner. Baseline checklist
(extend per phase in its design doc):

- [ ] World loads; frame rate feels smooth; no visual artifacts
- [ ] Fly and walk; gravity/collision behave
- [ ] Break and place blocks; highlight tracks the targeted block
- [ ] Edits at chunk boundaries leave no seams
- [ ] Day/night cycle, shadows, sky behave
- [ ] `--seed` reproduces a landscape; viewpoint save/load works
- [ ] Phase-specific items from the design doc checklist

## Bug tracking (adopted Dec 2026, post-mortem M3)

`docs/BUGS.md` is the append-only defect ledger: id, source (file:line or doc
section), description, disposition ∈ {open, accepted-limitation, fixed(commit)}.
Every audit/plan finding, every owner-reported defect, and every "known
limitation" gets an entry in the cycle it was found. A cycle may not close with
any entry "open" unless the entry cites an owner-visible acceptance (a
DECISIONS.md id or an OWNER_FEEDBACK entry). "Known limitation" in docs requires
a ledger id + owner-visible acceptance note — it is a status requiring owner
acceptance, not a shipping valve. GitHub Issues remain not assumed; the
in-repo ledger replaces the old "Proposal (confirm)".

## Release gate (per phase)

1. Automated gates green
2. Perf within budget (numbers recorded)
3. Playtest checklist passed
4. Docs updated (ROADMAP, ARCHITECTURE, ADRs as applicable)
5. PR merged; milestone tag optional

## Movement timing benchmarks

Run the frame-budget checks individually on an idle machine with the release
profile. Shared CI runners and debug builds can miss the sampling deadlines.
The regular suite checks request scheduling, stale results, and edit replay
through a controlled worker channel as well as the real-terrain scenarios.
It also checks that the mesher produces geometry on a 3×3 window. The mesher
worker benchmark in this document measures throughput separately.

```sh
cargo test --release --locked movement_sim_stall_budget_is_met_at_all_three_speeds -- --ignored --nocapture
cargo test --release --locked paced_flight_sim_keeps_frames_cheap_while_the_worker_inserts -- --ignored --nocapture
```

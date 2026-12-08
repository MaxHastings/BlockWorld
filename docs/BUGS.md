# Defect ledger

Status: APPROVED — append-only ledger of defects, limitations, and deferred
items. Created Dec 2026 per post-mortem M3 (`docs/POSTMORTEM.md` finding F3:
flagged risks and bugs had no ledger and died in prose — the N1/N2 lineage).

## Rules

- Every entry: id, source (file:line or doc section), description, disposition.
- Dispositions: `open`, `accepted-limitation` (must cite owner-visible
  acceptance — a DECISIONS.md id or an OWNER_FEEDBACK entry), or
  `fixed(commit)`.
- Every audit/plan finding, every owner-reported defect, and every "known
  limitation" gets an entry in the cycle it was found.
- A cycle may not close with any entry "open" unless the entry cites an
  owner-visible acceptance. **"Known limitation" in docs requires a ledger id
  + owner-visible acceptance note — it is a status requiring owner acceptance,
  not a shipping valve.**
- Compliance (mechanical): diff findings across `docs/research/*`, plan
  §findings, and README "Known limitations" against ledger ids — every flag
  must map to an entry; gaps are violations. Deferred lists must cite ledger
  ids.

## Entries

### Open

- **BUG-004** — Torches are solid for physics and raycast; you cannot walk
  through them. Source: README.md known limitations. No owner-visible
  acceptance recorded anywhere. Disposition: **open** (owner call: keep as-is
  or make passable).
- **BUG-005** — Render/streaming perf (master-plan Step 4) deferred, gated on
  an H-task `--profile` GPU measurement the executor cannot perform headlessly.
  Source: MASTER_PLAN.md Step 4 + §7; DECISIONS.md #23. Disposition: **open**.
- **BUG-006** — Biome histogram skew: mountains at 55.7% of the sampled
  histogram; rebalancing is an owner playtest decision. Source:
  CONSOLIDATION_PLAN.md N8 (:309); MASTER_PLAN.md §7. Disposition: **open**
  (owner decision pending).
- **BUG-007** — Water surface motion deferred by the capacity rule (phase-7
  S4). Source: docs/design/phase-7-polish.md:72; commit `4178e95` ("defer water
  motion"). Disposition: **open** (first follow-up after playtest).
- **BUG-008** — Periodic autosave absent; save-on-quit (DECISIONS.md #7) plus
  backup-on-seed-switch mitigate the worst loss paths. Source: MASTER_PLAN.md
  §7. Disposition: **open** (autosave is an owner decision).
- **BUG-009** — Governance drift (post-mortem F2): PROCESS.md describes owner
  approval while practice self-approved under delegation, and the waiver was
  never reconciled into PROCESS.md. This run records the current-run waiver in
  DECISIONS.md #27; the standing approval-rule reconciliation remains open.
  Disposition: **open**.
- **BUG-010** — Doc drift has no prevention rule (post-mortem F7): three
  mandatory reconciliations in ~36 hours, all reactive batch cleanup. No
  M1–M7 item covers prevention. Disposition: **open**.
- **BUG-011** — "Design before code" gate is unverifiable from the repo
  (post-mortem F8): phase 3–7 design docs landed in the same commit as their
  implementation. Disposition: **open**.
- **BUG-012** — `cargo fmt --all -- --check` fails on the tree (post-mortem F10
  listed blocks.rs:23, light.rs:66/258/383, mesh.rs:113; the actual drift was
  larger — 17 files). Source: POSTMORTEM.md F10. Disposition: **fixed** —
  `cargo fmt --all` applied mechanically in the CI-cleanup commit of this run;
  `cargo fmt --all -- --check` now exits 0.
- **BUG-013** — `cargo clippy --locked --all-targets -- -D warnings` fails
  (25 errors on the test target; lints across src/ and examples/:
  manual_range_contains, is_multiple_of, too_many_arguments,
  chunks_exact_to_as_chunks, needless_range_loop, unnecessary_unwrap —
  including 1 in untracked examples/cave_probe.rs). Source: POSTMORTEM.md
  F10. Disposition: **fixed for all tracked code** in the CI-cleanup commit of
  this run — every manual_range_contains site in tracked code rewritten to
  range `contains` (13 lint instances across 9 sites), all 7
  manual_is_multiple_of sites to `is_multiple_of`, 2 needless_range_loop sites
  rewritten with iterators, 3 chunks_exact sites to `as_chunks`, and 1
  unnecessary_unwrap restructured to `if let Some`. The pieces that could not
  be mechanically fixed are ledgered separately: BUG-017 (too_many_arguments
  allows) and BUG-018 (cave_probe).
- **BUG-014** — Steep-slope sailing / downhill bounce: walking downhill on
  slopes steeper than 1:1 is a continuous free-fall/bounce. Feel item, owner
  playtest decision; not a defect. Source: MASTER_PLAN.md D2 + §7.
  Disposition: **open** (owner tuning pending).
- **BUG-015** — 3×3 light window deferred until mesher optimization lands AND
  measured headroom exists against the 110 ms/chunk budget. Source:
  DECISIONS.md #18; MASTER_PLAN.md §7. Cave-system S4a restatement (§4.5): BOTH
  gate conditions now hold — the mesher column-span scan landed (S4a) and
  measured headroom exists (quiet sustained runs 91.2-97.7 ms/chunk vs the 110
  budget, 12.3-18.8 ms). The deferral's rationale is EXPIRED — the 3×3 window
  is unblocked — but it is NOT implemented in this run: a 9-chunk light window
  has its own per-chunk cost that could eat the headroom, so the expansion is a
  future-cycle decision with its own measurement. Disposition: **open** (window
  not implemented; gate condition met, recorded in the S4a change log — not
  silently un-deferred).
- **BUG-016** — One transient test failure observed during the CI-cleanup gate
  run (the suite is green on two subsequent full reruns: 140 passed, 2
  ignored). Not reproduced; the candidates are the wall-clock budget tests
  (`movement_sim_stall_budget_is_met_at_all_three_speeds`,
  `paced_flight_sim_keeps_frames_cheap_while_the_worker_inserts` — both assert
  max update frame ≤ 10 ms and are load-sensitive). Disposition: **open** —
  if it recurs, identify the failing test under load first.
  Recurrence (2026-12-08, critic round 1 gate at commit `cbe1b52`): a third
  instance — one of four consecutive full gate runs failed (139 passed / 1
  failed; the failing test was not captured before the rerun), three runs
  green (140 passed, 2 ignored), docs-only change. Same signature; the
  recurrence rule above now applies with a second data point.
- **BUG-017** — `clippy::too_many_arguments` fires at 4 sites:
  `SceneFrame::new` (render/scene.rs), `trilinear` and `place_blob`
  (terrain/voxels.rs), `face_ao` (terrain/voxel_mesh.rs). A proper fix needs a
  signature refactor (struct params) — not mechanical, not forced here; each
  site carries a documented `#[allow]` with a tracking comment. Cave-system S3
  note: `stamp`/`fill_leaves` (terrain/trees.rs) carried a FIFTH undocumented
  `#[allow]` site; the S3 refactor (Species struct + StampCtx methods) removed
  it without a signature-refactor cost — the documented 4 sites are unchanged.
  Implementation-critic note (Dec 2026, handover pass): the ledger UNDERCOUNTS
  the allow sites — `emit_face` (terrain/voxel_mesh.rs) carries a fifth
  undocumented `#[allow]`, added pre-cave-run in the Phase 7 S1 AO commit
  `9a4de693` (the AO params grew the signature past the lint threshold); it is
  not one of the 4 firing sites because it was allowed from birth, but QA.md's
  "four documented `#[allow]`s remain the only ledgered exception" is
  inaccurate — five exist. The code comment is now added (this pass); the
  refactor should cover all five sites. Disposition: **open** (refactor in a
  cycle that touches these functions anyway).
- **BUG-018** — `cargo clippy --locked --all-targets -- -D warnings` still
  fails on the untracked `examples/cave_probe.rs` (manual_range_contains at
  the `wy >= WORLD_FLOOR && wy < WORLD_CEIL` check, ~line 71 after the fmt
  pass). Guardrail: the file must not be touched (a later agent may adopt it);
  note that `cargo fmt --all` reformatted it as an unavoidable side effect of
  the fmt cleanup — semantics-preserving, still untracked, not committed.
  Whoever adopts or deletes the probe must fix or remove the lint.
  Disposition: **fixed(commit `680c571`)** — the probe is ADOPTED as a
  permanent headless cave verification tool (design: `docs/design/cave-system.md`
  S0/S1); the lint is fixed (`(WORLD_FLOOR..WORLD_CEIL).contains(&wy)` at
  `Region::in_bounds`), the header reworded from "TEMPORARY … delete after
  diagnosis", and clippy `--all-targets -D warnings` is fully green. The probe
  was used for the cave-redesign diagnosis at seeds 2644525440/42/987654
  (numbers in `docs/design/cave-system.md` §1).
- **BUG-019** — Mesher sustained benchmark (`profile_worker_persistent_cache_vs_fresh`)
  measured above the 110 ms/chunk budget at cave-system S3: 3 of 9 standalone
  runs over budget (113.2, 115.2, 158.8 ms/chunk; sustained median 98.8, other
  runs 92.3-103.7). Machine load averages were 8-12 during the runs (rustc/Chrome
  contention) — the benchmark is timing-sensitive under parallel load by its own
  documentation, and the over-budget runs did not reproduce on re-run (BUG-016
  discipline: re-run before concluding; only re-run failures are defects). The
  mesher did NOT regress structurally at S3: face count +1.1% (entrances), and
  the sustained median is at/below the historical 101.2-104.1 range (DECISIONS
  #18). Per §6.2 ("trigger = any measured run above 110 ms/chunk — a BUGS.md
  defect per M5, never a footnote") this fires the pre-committed fallback
  ladder. Source: docs/design/cave-system.md §6.2 + S3 change-log entry.
  Disposition: **fixed** — ladder rung 1 landed in the cave-system S4a commit
  (mesher column-span scan; mesh-identical, budget-neutral): post-fix quiet
  sustained runs 91.2-97.7 ms/chunk (headroom 12.3-18.8 ms under the 110
  budget). Residual note: load-spike outliers (up to 158.8 ms/chunk) occurred
  only under machine load averages 8-12 and did not reproduce on quieter
  re-runs (BUG-016 discipline) — environmental contention on this dev machine,
  not a generation/mesher regression; no further ladder rung applies (rung 2
  would trade §7.2 targets for a machine-state issue; rung 3 is forbidden
  without owner sign-off).

### Accepted limitations

- **BUG-001** — Light is computed over a five-chunk window: sources two or more
  chunks away and diagonal corners do not propagate (a torch at a chunk border
  is fine — regression-tested). Source: README.md known limitations;
  DECISIONS.md #18 ("Known truncations, accepted for v1"). Disposition:
  **accepted-limitation** (acceptance: DECISIONS.md #18; the deferred fix is
  BUG-015).
- **BUG-002** — Water is static; no flow simulation. Source: README.md known
  limitations; DECISIONS.md #3 (product question 3: static source bodies only,
  flow out of scope). Disposition: **accepted-limitation** (acceptance:
  DECISIONS.md #3).
- **BUG-003** — Placed water cannot be removed/broken (raycasts pass through
  liquids, so a water block cannot be targeted). Source: README.md known
  limitations; DECISIONS.md #16 (documented default; implementing
  water-breaking is an owner call). Disposition: **accepted-limitation**
  (acceptance: DECISIONS.md #16).

### Consolidation review fixes

- **BUG-016 update** — The paced shift-flight timing test failed in the
  unoptimized parallel CI suite, as did a wall-clock assertion in the
  real-terrain geometry test. Both frame-budget tests now run as standalone
  release benchmarks. The separate mesher throughput benchmark retains the
  stricter per-chunk budget. Normal CI checks the worker contract with
  controlled channels and verifies generated geometry. See QA.md.
- **BUG-020** — Placement above the world ceiling could write an unusable
  edit into the save. Fixed at the placement and edit-log entry points.
- **BUG-021** — A failed backup allowed regeneration or a viewpoint seed
  switch to discard live edits. Quit could replace a newer backup with an
  older primary. An explicit matching startup seed could erase edits.
  Fixed in the startup, seed-switch, and save paths. World files now use
  atomic replacement.
- **BUG-022** — Fixed-distance ray samples could miss blocks at a corner or
  target a heightmap approximation before voxels loaded. Targeting now
  traverses voxel faces in crossing order and tests known blocks.
- **BUG-023** — Jumping could cross cave ceilings, walking could intersect a
  ledge before lifting, and swimming used the wrong cells at negative
  coordinates. Fixed with a ceiling sweep, consistent footprint support,
  and floor-based water sampling.
- **BUG-024** — Edits could leave stale lighting and corner shading in adjacent
  meshes. The mesh cache now invalidates the affected chunks and discards
  results superseded by edits made while a build was in flight.
- **BUG-025** — Ravine footprints could cut submerged columns beside a
  land-only centerline. The ravine pass now clips each column at sea level.
- **BUG-026** — The cave probe aggregated multiple chunk edges into a single
  seam result, could pass on a one-chunk window, and reported an asymmetric
  shaft distance. It now checks individual edges below the crust, validates
  its argument bounds, and measures distance to the shaft box.
- **BUG-027** — Each block break synchronously recomputed the full five-chunk
  light field to shade particles. The particle lookup now searches only paths
  that can reach the edited cell within the light falloff range.

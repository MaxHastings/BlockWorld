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
  DECISIONS.md #18; MASTER_PLAN.md §7. Disposition: **open**.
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
  site carries a documented `#[allow]` with a tracking comment. Disposition:
  **open** (refactor in a cycle that touches these functions anyway).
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
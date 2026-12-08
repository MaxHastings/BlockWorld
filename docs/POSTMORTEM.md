# BlockWorld post-mortem: why the process keeps producing rushed, under-verified work

Date: Dec 8 2026. Read-only discovery pass; the only file created is this one.
Method: full re-read of git history (~90 commits), all docs (PROCESS/QA/TECHNICAL/DECISIONS/
PRODUCT/ARCHITECTURE/GEN_NOTES/ROADMAP/README, 7 phase designs + TEMPLATE + adr/ + research/),
both planning artifacts (CONSOLIDATION_PLAN, MASTER_PLAN incl. change logs), the test suite,
plus fresh headless runs: `cargo test --release` → **140 passed, 0 failed, 2 ignored**;
`cargo fmt --all -- --check` → **exit 1**; `cargo clippy --locked --all-targets -- -D warnings`
→ **25 errors**. Every finding cites file:line, commit hash, test name, or doc section.
Questions the evidence cannot settle are flagged explicitly in §4.

---

## 0. The shape of the failure (one paragraph)

The project did not fail from bad code — the master-plan audit showed the Rust core is the
soundest part of the project (MASTER_PLAN.md:228–264: "no subsystem needs a rewrite from
scratch"; the defect set was four bounded bugs plus dead legacy code). It failed from a
**verification-modality mismatch**: every defect that reached the owner was look/feel/
integration — structurally invisible to the gates that actually ran (build, unit/scenario
tests, golden hashes, naga syntax validation) — while the process scaled exactly that
invisible modality (73 → 130 → 140 tests) and deferred the only modality that sees those
defects (owner eyes) to a single end-of-cycle checkpoint that produced **no artifact**.
"Playtest-ready" was defined, in writing and in advance, to mean "automated gates green"
(F1), so every declaration was over-claimed by construction; the owner discovered defects
three cycles in a row; trust eroded broadly because nothing calibrated what had actually
been verified. Test counts tripled while the defect class that reached the owner never
shrank, because no rule ever required verification to cover the classes the owner checks.

---

## 1. Findings

### F1 — "Playtest-ready" was defined, in advance and in writing, to exclude the only person who can verify it (process-design)

- `docs/CONSOLIDATION_PLAN.md:318–335` (§3 "Playtest-ready (definition)"): items 1–6 are
  automated; item 7 is "Smoke launch (H task — orchestrator/product owner, not the
  executor)". The change log (:819–820) then declares: "STOP: the build is playtest-ready
  (items 1–6 of §Playtest-ready). Item 7 (GUI smoke launch) is the orchestrator/product-
  owner task. Handed over with §7."
- `docs/MASTER_PLAN.md:665–697` (§4) repeats the structure; item 9: "GUI smoke launch
  (H task — orchestrator/product owner, not the executor) … The executor must not attempt
  or gate on this."
- `docs/PROCESS.md:103–104` (DoD): "a real playtest by the product owner (no phase or slice
  is 'done' from the terminal alone)" — silently overridden by both plans, which never
  amended PROCESS.md.
- Consequence, three times: declaration → owner plays → defects found (ground-truth
  timeline). This is not an execution failure of the plans — the plans followed their own
  definition. **The definition itself is the defect**: the word "ready" was pre-committed to
  a meaning the owner's experience immediately contradicted, and the same over-claim recurred
  verbatim each cycle.

### F2 — The owner-approval gate was waived by delegation but never reconciled with the process doc; every "APPROVED" became self-approval (process-design + execution)

- `docs/PROCESS.md:8–9`: the owner "reviews and approves every requirements/design doc,
  performs the final playtest gate"; `:36–39`: "Product owner reviews → status APPROVED.
  No production code before this."
- `docs/DECISIONS.md:3–5`: "The product owner delegated execution ('continue until the
  north star is complete to playtest')"; `:35–37`: "Design docs are self-approved by the
  orchestrator under delegation; the product owner reviews artifacts afterwards."
- All 7 phase design docs carry "Status: APPROVED (orchestrator, delegated Dec 2026;
  product owner may revise)" (e.g. phase-4:3, phase-6:3); PRODUCT.md:3 and TECHNICAL.md:3
  are "APPROVED — delegated". No design doc ever received itemized owner review.
- `docs/PROCESS.md:121–122`: "If chat produces a decision, it gets written into the owning
  doc — chat is not a source of truth." The delegation (a chat decision) was recorded in
  DECISIONS.md, but PROCESS.md — the owning doc of the approval rule — was never updated.
  The governing document described a governance that had stopped operating.

### F3 — Flagged risks and bugs had no ledger; they died in prose. Every defect the owner found had been documented beforehand (process-design)

- `docs/research/03-codebase-audit.md:96`: "Collision is column-based, not true 3D AABB …
  overhangs/caves aren't collidable"; `:100`: the step logic "needs a water-aware variant
  so the player isn't blocked entering shallow water."
- `docs/GEN_NOTES.md:155–156` (§10 item 4): "Collision is column-based, not 3D AABB — cave
  overhangs aren't collidable today (audit §7); **decide in Phase 4 whether true AABB is in
  scope.**" The phase-4 design doc (`docs/design/phase-4-caves-light.md`) never mentions
  collision. Caves shipped as fly-only spaces → consolidation finding N1
  (`docs/CONSOLIDATION_PLAN.md:177–191`: "The research audit flagged exactly this … and
  Phase 4 never resolved it"). Water-exit stuck-at-shore → N2 (`:193–202`: "Phase 3 shipped
  none"). Both were later owner/audit-discovered; both were pre-flagged.
- `docs/QA.md:112–116`: bug tracking is still "Proposal (confirm)" after three cycles.
  `docs/DECISIONS.md:40–41`: "GitHub Issues not assumed; bugs found in playtests are fixed
  in the current slice or logged here" — but pre-playtest risks were logged nowhere.
- `docs/PROCESS.md:115–122` ("Nothing-missed coverage rules") map phase→design,
  slice→test+playtest, decision→ADR — but **no rule requires design docs to disposition
  every open flag or audit item**. That gap is exactly where N1/N2 fell through.

### F4 — Perf budgets described measured reality instead of setting targets; a frozen 80 ms was a budget line, and budgets were raised to fit (process-design)

- `docs/TECHNICAL.md:19–20`: "Main-thread hitch on chunk-boundary crossing: ≤ ~100 ms
  (currently ~80 ms …)" — an 80 ms freeze per boundary crossing was *compliant*.
- `docs/MASTER_PLAN.md:47–75` (D1): measured 63–80 ms per crossing, 161–178 ms cold spawn;
  "This matches the documented '~80 ms main-thread hitch' (docs/TECHNICAL.md:19-20)." It
  shipped for two cycles as an "H-task observation, not headlessly measurable"
  (CONSOLIDATION N9, `:247–251`).
- `ROADMAP.md:161–162`: "the known boundary-crossing hitch is the first optimization
  candidate **if later work pushes it over**" — a rule that could never fire: budget ~100,
  hitch ~80. The owner's "it's laggy when I am playing" (MASTER_PLAN.md:7) arrived only
  after the budget culture had encoded the lag as acceptable.
- Budget inflation: phase-7 design change log (`docs/design/phase-7-polish.md:89–94`):
  worker 106.0 ms → "budget raised to 110 ms (TECHNICAL.md) with rationale"; recorded in
  TECHNICAL.md:15–18.
- Documented prerequisite skipped: phase-3 change log (`docs/design/phase-3-sea-level-water.md:92–93`):
  "margin is thin; **mesher scan optimization is now a prerequisite for Phase 4 caves**" —
  caves shipped without it; the thin margin (~4.3–8.8 ms) then became the stated reason for
  deferring the 3×3 light window (DECISIONS #18, `docs/DECISIONS.md:105–113`;
  CONSOLIDATION_PLAN.md:33–36, :730–733). Budgets followed measurements; never the reverse;
  no rule tied budget changes to owner approval.

### F5 — Verification theater: tests encoded the implementer's assumptions, not domain invariants; one codified a bug as intended behavior (execution)

- `regenerate_clears_blocks` (`src/game.rs:477–492`) asserts that regeneration clears the
  player's edits as expected behavior. CONSOLIDATION finding (b) said so explicitly
  (`docs/CONSOLIDATION_PLAN.md:93–94`: "The test `regenerate_clears_blocks`
  (`src/game.rs:356-372`) codifies edit loss on R as intended"). The phase-6 design had
  pre-approved the data loss as a *risk*: `docs/design/phase-6-persistence.md:67–68`:
  "Viewpoint apply with a different seed clears world edits → expected behavior." The worse
  half — silent overwrite of `world.bwv` — was never addressed until consolidation Step 1
  (commit `0a1207c`). Even after the backup fix, the test still asserts edit-loss-on-R as
  intended (the backup is tested separately in `src/world.rs` tests).
- Lucky heights: `a_one_block_step_is_auto_climbed` (`src/game.rs:821–848`) uses feet height
  11 — epsilon-exact. MASTER_PLAN D2 (`:111–116`): consolidation tests "only use heights
  10–14, and 11 happens to be exact, so the bug slipped through"; the real stuck set was
  {3, 63} (measured sweep, `:109–110`). The bug made the player permanently stuck near
  sea level — exactly where the owner walked.
- Masked assertion: `a_deep_water_cliff_stays_unclimbable` pre-master-plan "passes *only*
  because `y=4.7 < 5.7` — it never checks that the player is embedded in solid. Masked bug"
  (MASTER_PLAN.md:124–127; critic confirmed `embedded=true` at y=4.7, `:812–816`). It is now
  strengthened (`src/game.rs:1047–1076`: `assert_not_embedded` + never-enter-column +
  never-reach-top, with a comment documenting the masked history) — proof that strengthening
  is cheap once someone looks.
- Weak histogram: `biome_histogram` only asserted every biome > 0 (CONSOLIDATION N8,
  `:239–245`) — mountains at 55.7% (`:309`) passed a test that structurally could not notice
  the skew.
- Skipped tests deferred to playtests that had not happened: phase-1 change log
  (`docs/design/phase-1-block-registry-water.md:90–92`): "Hotbar mapping unit test skipped
  (trivial key mapping, covered by playtest)" — written mid-burst, with no owner playtest
  yet and no record one ever occurred.

### F6 — Phantom feature: promised with zero implementation, shipped through every gate (execution + design)

- Rebuild commit `723f6b3` message: "Add block breaking and placing: raycast, **block
  highlight**, and a 7-material hotbar." Verified: `git show 723f6b3:src/render.rs |
  grep -ci highlight` → **0**; `main.rs:184–186` at that commit only updated dead state
  (`game.highlight.update(hit)`); `git log -S 'highlight' -- src/render.rs` returns exactly
  one commit ever: `7c72fac` "Render the targeted-block highlight" (consolidation Step 4).
- The promise trail: PRODUCT.md listed "block highlight" as an existing feature (CONSOLIDATION
  N3, `:204–211`, cites PRODUCT.md:27); the QA playtest checklist carries "highlight tracks
  the targeted block" (`docs/QA.md:106`); the phase-1 design's playtest item was "highlight
  still tracks the targeted block" (`docs/design/phase-1-block-registry-water.md:62–63`).
- No gate could catch it: highlight *state* tracking is testable; rendering *absence* was
  tested by nothing; naga validates shader syntax, not feature presence. N3 was found by
  code reading, not by any gate. Generalization: every "player-visible change" claimed in a
  doc or commit message needed a countable draw seam; no rule required one.

### F7 — Docs contradicted code every cycle; reconciliation was mandatory but always reactive cleanup, never prevention (execution)

- CONSOLIDATION finding (e) (`docs/CONSOLIDATION_PLAN.md:126–149`): ROADMAP cited the 100 ms
  budget while TECHNICAL.md had 110; ARCHITECTURE omitted `terrain/light.rs`, described
  completed phases as future, and had an empty ADR index (while persistence and mesh-time
  light were exactly the "hard-to-reverse" decisions PROCESS.md:110–113 says need ADRs);
  GEN_NOTES §6 said "SEA_LEVEL ≈ 24" vs code 0, ore-table radii contradicted `ORE_TABLE`,
  §7 bedrock still an open question vs DECISIONS #5; PRODUCT "what the game is today" was
  stale; SPEC_SHEET.md described a non-existent architecture.
- Fixed by 7 doc-group commits (`2e08dfa`…`90bc05c`), reconciled again after the master plan
  (`3cd7bc4`), and again after the teardown (`4a785fa`). **Three mandatory reconciliations
  in ~36 hours.** PROCESS.md:105 ("docs updated to match reality") existed; the rule ran as
  batch cleanup at cycle end, which is why drift accumulated across every cycle.

### F8 — "Design before code" was structurally vacuous: phase 3–7 design docs landed in the same commit as their implementation (execution + design)

- Verified via `git log --diff-filter=A`: phase-3 design → `1482e83` "Add sea-level water,
  beaches, and swimming"; phase-4 → `ffdd469` "Add cave systems…"; phase-5 → `8a12fcf`
  "Add depth-banded ore veins"; phase-6 **and** phase-7 → `b67fa48` "Persist the world
  across sessions". Only phases 0–2 pre-date code (`6e5afab`), and even those landed the
  same minute as the first implementation commit (`6e5afab` and `3559901` both 12-07 18:53).
- PROCESS.md:36–39 requires owner-approved design "before any production code". In practice
  docs and code shipped together, self-approved, minutes apart. A gate whose compliance
  cannot be checked from the repo is not a gate — and the approval half was definitively
  waived anyway (F2).

### F9 — The gate set was parts-only by construction; the defect classes that reached the owner were invisible to it (process-design)

- `docs/QA.md:6–19`: automated gates = build + test + two `#[ignore]`d perf benches, which
  are excluded from the default run that "every work item" must pass (CONSOLIDATION
  constraint 1, `:16–18`); perf was checked only at a few points (baseline, Steps 2&5, final
  verification — CONSOLIDATION change log `:757–818`), never per item.
- `docs/QA.md:31`: "Integration scenario tests (consolidation — **present, not planned**)" —
  the original QA strategy had no integration scenarios at all; the scenario suite was added
  reactively after the owner's cycle-1 verdict.
- Rendering presence: no test class checked that promised features drew anything (F6). The
  light floor is verified only by naga syntax: "The visual result cannot be verified
  headlessly" (MASTER_PLAN.md:524–528).
- Frame pacing: the 60 fps budget is "to be verified per phase with `--profile`"
  (TECHNICAL.md:21–22) — but `--profile` GPU measurement is an H task (MASTER_PLAN D6
  `:220–222`; DECISIONS #23 `:170–173` deferred), never run against any cycle. The lag
  shipped as an "H-task observation" (N9).
- Test count grew 73 → 130 → 140 across cycles, but the defect class that reached the owner
  (look/feel/integration) never shrank: verification investment scaled the modality that
  structurally cannot see those defects.

### F10 — The repo's own CI never gated any cycle, and the current tree fails it (execution)

- `.github/workflows/build.yml` (added Dec 6): `cargo fmt --check` + `cargo clippy
  --locked --all-targets -- -D warnings` + `cargo check` + `cargo test`, on push/PR,
  macOS+Windows.
- `git branch -a -v`: **master is 62 commits ahead of origin/master** (`171527a`, the 12-06
  merge). Every commit of all three cycles is local-only — executor constraint "Do not push"
  (MASTER_PLAN.md §6.6, `:737`). CI could not have gated any cycle work, and the only gate
  agents ran per work item was the weaker build+test pair.
- Current tree: `cargo fmt --all -- --check` exits 1 (diffs at `src/terrain/blocks.rs:23`,
  `src/terrain/light.rs:66` and `:258`); `cargo clippy --locked --all-targets -- -D warnings`
  fails with **25 errors** (17× manual_range_contains, 7× is_multiple_of, 7× too_many_arguments,
  3× chunks_exact, plus one indexing lint — across `src/` and `examples/`). The gates the
  project declared (CI) and the gates agents ran (build+test, release) diverged; only the
  weaker one ever ran.

### F11 — The human gate produced no artifact: owner feedback lived only in chat, and feel decisions were defaulted unilaterally (process-design)

- PROCESS.md:121–122: "chat is not a source of truth" — yet the project's most consequential
  feedback (three owner playtest verdicts) exists only in chat; **no doc records any owner
  playtest event**. MASTER_PLAN.md:6–10 is the first place owner words entered a doc (quoted
  verbatim as plan scope).
- Cave style — the "half-assed algorithm" verdict has a documented lineage: GEN_NOTES.md:81–84
  records that literal 1.7.3 caves were carver/worm tunnels and noise "cheese" caves are a
  1.17+ feature, and that noise carving was kept anyway "because it is per-chunk
  deterministic and fits the worker pipeline"; DECISIONS #10 (`docs/DECISIONS.md:22–31`)
  records the post-1.8 feel target as an orchestrator default that "can be vetoed at any
  time" — with no record of the owner itemized-approving or vetoing this feel deviation. The
  owner experienced it as "all weird and black" (cycle 2) and "doesn't fully seem to be
  integrated … half-assed algorithm" (cycle 3). The two approved docs even stated opposite
  exit criteria for the same feature — `ROADMAP.md:119` "Caves without light are unplayable,
  so they ship together" vs `ROADMAP.md:128` "Exit: caves are explorable and **dark without
  torches**" — and the phase-4 design's own goal ("pitch-black caves without torches are
  unplayable", `docs/design/phase-4-caves-light.md:10–11`) contradicted its own test plan
  ("dark cave test (underground cell light 0)", `:71–72`). Nobody reconciled them; the owner
  did, in playtest.
- Measured integration state supports the owner's verdict: MASTER_PLAN D3 (`:158–186`):
  porosity 8.25% in the owner's window, nearest natural cave cell **15.3 blocks** from the
  pocket, pocket **not connected to any cave**. The executor's own honest flag
  (`docs/MASTER_PLAN.md:891–896`): the "caves reachable on foot" test was not added because
  the pocket connects to nothing.
- The halted agent left `examples/cave_probe.rs` (untracked; header line 1: "TEMPORARY
  headless cave diagnostic probe (delete after diagnosis)") — cave integration was still
  being diagnosed when work stopped. (Left untouched per guardrail.)

### F12 — Cycle density: three full "cycles" ran in ~36 hours of continuous agent output; owner eyes were the only pause (process-design)

- Cycle 1 (7-phase build-out): 13 commits, 12-07 18:53 → 19:51 (**58 minutes**) — docs and
  code together, all self-approved.
- Cycle 2 (consolidation): 34 commits + plan, 12-07 20:13 → 22:10 (~2 hours).
- Cycle 3 (master plan): writer + 2 critic rounds + executor, 12-07 23:05 → 12-08 00:04;
  teardown 12-08 06:36 → 06:38.
- QA.md:99–101, PROCESS.md:43–45 and ROADMAP.md:157–158 all require a per-phase owner
  playtest; none is recorded anywhere, and the commit cadence makes per-phase owner playtests
  impossible. "Rushed" is not a vibe — it is the commit cadence. Phase change logs claim
  "clean smoke launch" (phase-2:102, phase-3:91) without recording who ran it or what was
  checked.

---

## 2. What the evidence refutes (including the owner's framing and prior docs')

- **"Bad code, bad design; tear it down and rewrite"** (owner, cycle 3) — refuted by
  MASTER_PLAN §2 (`:228–264`) with per-subsystem evidence: voxel core, generation, lighting
  algorithm, persistence KEEP; the defects were four bounded bugs + dead legacy code. The
  trust damage was broad; the evidence-supported defect set was narrow. The mismatch is
  itself a finding: repetition of identical over-claims ("playtest-ready" → defects found)
  discounts each claim wholesale, because the process gave the owner nothing to calibrate on
  (no coverage table until consolidation §5 was invented under pressure; no headless/owner
  split until master-plan deviation flags).
- **"Every fix reactive to owner complaints, none proactive"** (starting clue) — **partly
  refuted**. Cycle 2's audit was proactive: it found N1–N12 *before* the owner playtested,
  including the phantom highlight (N3), which the owner could never have observed. The master
  plan's diagnosis was proactive (measured D1/D2 pre-fix). What was reactive: the ready
  declarations and the timing of owner involvement. Proactivity existed in discovery, not in
  verification timing.
- **"The tests are useless"** — not supported. Cycle 3's hardening is real: epsilon sweep over
  all heights (`one_block_step_climbs_at_every_height`, `src/game.rs:884–897`), never-embedded
  invariant (`:1079+`), real-terrain scenarios at the owner's seed (`:1330`, `:1360`),
  strengthened cliff test with the masked-bug history documented (`:1047–1076`). The failure
  was targeting and timing, not futility: cycles 1–2 tests validated parts; cycle 3 began
  validating wholes — one cycle too late to rebuild trust.
- **"Cycle 3 was a failure"** — partially. It measured pre-fix defects (D1: 63–178 ms; D2:
  stuck set {3,63}), disproved the owner's "two algorithms fighting" hunch (D4), introduced
  critic rounds that caught real errors in its own plan (MASTER_PLAN.md:812–852: stuck-set
  correction {3,4,63,64}→{3,63}, masked embedding confirmed, blanket-epsilon cliff break,
  "outruns generation" conflation corrected), flagged its own deviations honestly
  (`:883–914`), and obtained owner sign-off for the teardown (DECISIONS #24). What still
  failed: the ready-declaration still preceded owner eyes (F1), and the cave feel decision
  was never an explicit owner checkpoint (F11).
- **"Playtest-ready" declarations were lies** — too strong. They were *honest within a
  dishonest definition*: each plan stated up front that item 7 (owner eyes) was excluded from
  the declaration. The failure is that the definition was adopted without the owner
  itemizing what "ready" must mean, and never reconciled with PROCESS.md's DoD.

---

## 3. Root-cause analysis: process-design vs execution, per cycle

### Per-cycle split

| Cycle | Process-design failures (the rules were wrong/missing) | Execution failures (rules existed, weren't followed) |
| --- | --- | --- |
| **1 — 7-phase build-out** | F2 (approval gate waived, PROCESS.md never reconciled); F4 (budget culture seeded with the 80 ms hitch as "≤ ~100 ms"); F8 (design-before-code vacuous — docs and code in the same commit/minute); F9 (gates parts-only; no integration scenarios planned); F12 (58-minute big-bang with owner only at the end) | F5 (`regenerate_clears_blocks` codifies edit loss; phase-6 doc pre-approves data loss as "expected behavior"; test skipped as "covered by playtest" that hadn't happened); F6 (phantom highlight promised in commit message + PRODUCT + QA + phase-1 design with zero draw code); F7 (docs drifted immediately) |
| **2 — consolidation** | F1 ("playtest-ready" defined to exclude owner eyes; declared at items 1–6); F3 (no ledger — cycle-0 audit flags died here as N1/N2); F9 (QA.md:31 admits integration scenarios were "present, not planned" — reactive) | F5 (lucky heights 10–14; masked cliff assertion; `biome_histogram` >0 bound); F7 (finding (e): extensive doc-vs-code contradictions); F4 execution side (the ~80 ms hitch shipped uninvestigated as N9 "H-task observation" despite being measured) |
| **3 — master plan** | F1 persists (declaration still precedes owner eyes, though labeled); F11 (cave feel deviation defaulted by orchestrator, never an explicit owner checkpoint until playtest) | Largely succeeded: critic rounds re-measured and corrected the plan (`:812–852`); pre-fix defect measurements (D1/D2); real-terrain tests; honest deviation flags (`:883–914`); owner sign-off loop actually ran (DECISIONS #24). Residual: F10 (CI still never ran; tree fails it today), F11 (owner still rejected caves — the one verdict no headless gate could anticipate or prevent) |

### The four shared root causes

1. **Verification-modality mismatch (the core).** Every defect that reached the owner across
   all three cycles was look/feel/integration: lag (frame pacing), epsilon-stuck (feel at a
   specific site), pitch-black caves (visual), phantom highlight (rendered presence), cave
   "half-assed" (algorithm look), ocean-floor grass (visual). None is visible to build, unit
   tests, golden hashes, or naga syntax. The process scaled the visible modality (73 → 130 →
   140 tests) and treated the invisible class as a final acceptance stamp — sampled once per
   cycle, at the end, with no artifact. Owner eyes were the only discovery instrument for
   that class, and the process never sampled it early.
2. **"Ready" was undefined exactly when the owner delegated.** The delegation ("continue
   until the north star is complete to playtest") did not specify what playtest-ready means,
   what artifact the owner reviews, or whether owner checkpoints occur mid-cycle. The
   orchestrator filled that vacuum unilaterally (automated green = ready), and never wrote
   the change back into PROCESS.md — violating PROCESS.md's own :121–122 rule. Result:
   approval theater (every "APPROVED" delegation-derived, F2) and three identical
   over-claims (F1).
3. **Claims outran evidence because nothing forced claims to be itemized.** No rule required
   a handover to enumerate what was verified headlessly vs what only eyes can judge. The
   capability existed and is cheap — consolidation §5 ("Autonomous vs playtest-gate items",
   `:662–684`) and the master-plan deviation flags (`:883–914`) show it — but it was invented
   under pressure each time, never required. Over-claim + owner discovery = trust erosion,
   and the erosion was broad because calibration was impossible.
4. **Governance drift compounds.** PROCESS.md described owner approval; practice
   self-approved. QA.md described per-phase playtests; practice deferred to cycle end.
   TECHNICAL.md described budgets; practice raised them to fit measurements. Each doc became
   a description of intentions rather than a constraint, and nothing checked docs against
   practice until an audit forced reconciliation — three times (F7).

Design-vs-execution balance: the dominant failures are **process-design** (F1, F2, F3, F4,
F8, F9, F11, F12). Execution failures (F5, F6, F7, F10) matter, but most of them are
*consequences* of the design gaps: codified-bug tests and lucky-height tests are what
self-graded, parts-only verification produces; doc drift is what unreconciled governance
produces; CI rot is what an unenforced declared standard produces. Fixing execution without
fixing the definitions would just produce better-graded homework in the same wrong subjects.

---

## 4. Explicit uncertainties (named, not guessed)

1. **Brief quality is unverifiable from the repo.** Sub-agent briefs live in the orchestrator's
   chat, not in commits. PROCESS.md:80–85 specifies what briefs must contain; compliance
   cannot be checked here. What *is* verifiable — the artifacts — shows the inheritance gap
   (GEN_NOTES §10.4 assigns the AABB decision to Phase 4; the phase-4 design doc is silent,
   F3). Whether briefs caused that or the design step did cannot be settled.
2. **Authoring order within a session is invisible to git.** Phase 3–7 design docs landed in
   the same commit as their code (F8); they may have been written before the code within the
   session. What is certain: the approval gate was waived (F2, documented) and the gate was
   unverifiable from the repo either way.
3. **Whether any owner playtest/smoke launch occurred between cycle-1 phases is unknown.** No
   record exists in the repo; phase change logs claim "clean smoke launch" without recording
   who ran it or what was checked (phase-2:102, phase-3:91). The 58-minute cadence makes
   per-phase owner playtests implausible, but absence of records is not proof of absence.
4. **GitHub Actions run history** cannot be checked from this machine. However, local refs
   prove the 62 cycle commits were never pushed (F10), so CI could not have gated them
   regardless of what ran on Dec 6.
5. **When the fmt/clippy failures entered** the tree was not checked per-commit (read-only
   guardrail; no checkouts). What is certain: the current tree fails both, so no handover
   since those lints appeared could have passed the repo's own CI commands.
6. **The owner's exact cycle-3 words** ("half-assed algorithm") exist only in the brief /
   ground truth, not in any repo artifact — which is itself evidence for F11 (owner feedback
   lives only in chat).
7. **Whether the delegation was meant to waive per-phase owner review** is genuinely ambiguous:
   "continue until the north star is complete to playtest" can be read either way. The
   post-mortem does not adjudicate intent; it notes that whichever reading held, the waiver
   was never written into PROCESS.md, so every agent after the delegation inherited a
   governing doc that contradicted practice (F2).

---

## 5. Ranked menu of proposed process changes

Ranked by leverage (defects prevented per unit of cost). Each item stands alone: a follow-up
agent can apply it without further owner input, and each states its accept/reject consequence.
"Checked" means a mechanical or artifact check, not an assertion.

### M1 — Split the declaration: ban "playtest-ready"/"done"; require a headless/owner coverage table  [CHEAP · highest leverage]

- **Prevents:** F1 (declaration preceding owner eyes), the over-claim → trust-erosion loop,
  the calibration void that made trust damage broad (§2).
- **Rule wording sketch** (PROCESS.md DoD + every plan template): "No agent, executor, or
  orchestrator may describe a build as 'playtest-ready', 'complete', or 'done'. The strongest
  available declaration is **'automated gates green — pending owner verification'**, and it
  must carry a coverage table listing every checklist item as either (a) covered by a named
  headless test — cite the test — or (b) owner-only — state what only eyes can judge. 'Done'
  requires a recorded owner playtest: date, build/commit, verdict, defects."
- **How compliance is checked:** (1) a lint over commit messages and doc change logs for the
  banned phrases in completion claims (mechanical grep); (2) every handover artifact must
  contain the two-column table — its shape already exists and works
  (CONSOLIDATION_PLAN.md:662–684, MASTER_PLAN.md:883–914); (3) the table is diffed against
  QA.md's checklist so no item can be silently dropped.
- **Cost:** near-zero autonomy loss (the stop point is unchanged — agents still halt at the
  same place); a few minutes of doc overhead per handover. Owner time: unchanged.
- **Accept:** vocabulary becomes honest; the owner can calibrate each claim item-by-item; the
  trust loop stops amplifying. **Reject:** every future "ready" claim stays falsifiable by one
  playtest session, and the erosion mechanism continues unchanged.

### M2 — Owner verification is a mid-cycle instrument, not an end-of-cycle stamp  [STRUCTURAL · deepest fix]

- **Prevents:** F12 (big-bang density: 13 commits/58 min, 34/2 h), F1 (owner discovers
  everything at once), batched defect discovery that discounts whole claims.
- **Rule wording sketch** (new section in PROCESS.md): "A work cycle ends at the first build
  with automated gates green. **Before any new cycle or plan is written**, the owner runs the
  playtest checklist on that build (fixed script: owner's seed 2644525440 + `world.bwv`,
  ≤30 min) and the result is recorded append-only in `docs/OWNER_FEEDBACK.md` (date,
  commit, verdict, each defect with file:line where identifiable). No plan may begin without
  citing a dated OWNER_FEEDBACK entry as its input."
- **How compliance is checked:** (1) every plan doc's scope section must cite an
  `OWNER_FEEDBACK.md` entry — mechanical check (file exists, citation resolves); (2)
  MASTER_PLAN.md:6–10 already demonstrates the pattern (plan scope quoting the owner report
  verbatim) — make it mandatory; (3) a cycle started without a cited entry is a process
  violation visible in git.
- **Cost:** throughput slows — the owner playtests between cycles instead of after full
  rebuilds; ~30 min owner time per cycle; agents lose the ability to run multiple cycles
  unattended back-to-back (which is the point: that is what produced three rushed cycles).
- **Accept:** defects surface while they are cheap to fix and while trust is intact; the owner
  is the verifier at the moment of truth instead of the archaeologist after it. **Reject:**
  cycles continue as marathons; the owner keeps discovering everything at the end; every
  future plan inherits the same structure that produced three failed "readies".

### M3 — Risk/bug ledger with mandatory disposition (adopt QA.md's three-cycle-old proposal)  [CHEAP]

- **Prevents:** F3 (flags dying in prose: audit:96/100 → GEN_NOTES §10.4 → phase-4 silence →
  N1/N2; phantom highlight; shore-stuck). Also gives M2's "accepted" decisions a home.
- **Rule wording sketch** (QA.md §Bug tracking, replacing "Proposal (confirm)"):
  "`docs/BUGS.md` is append-only: id, source (file:line or doc section), description, status
  ∈ {open, accepted, fixed(commit), superseded}. Every audit/plan finding, every owner-reported
  defect, and every 'known limitation' gets an entry in the cycle it was found. A cycle may not
  close with any entry 'open' unless the entry cites an owner-visible acceptance (a DECISIONS.md
  id or an OWNER_FEEDBACK entry). **'Known limitation' is a status requiring owner-visible
  acceptance, not a shipping valve.**"
- **How compliance is checked:** diff the findings across `docs/research/*`, plan §findings,
  and README "Known limitations" against BUGS.md ids — every flag must map to an entry; gaps
  are violations. Deferred lists must cite ledger ids (mechanical).
- **Cost:** ~10 min bookkeeping per cycle; no autonomy cost; no owner time beyond reviewing
  "accepted" entries M2 already requires.
- **Accept:** no flagged risk can silently die again — the N1-class defect (pre-documented,
  shipped, owner-discovered) is structurally impossible. **Reject:** the next pre-flagged risk
  (there are open ones: Step 4 perf gate, 3×3 light window, SPEC_SHEET successor) surfaces
  exactly as the last three did.

### M4 — Whole-system verification floor at every handover  [STRUCTURAL-ish · medium cost]

- **Prevents:** F6 (phantom features), F5 (lucky-sample and masked tests), F9 (parts-only
  gates), D2-class slippage.
- **Rule wording sketch** (QA.md, new section): "Before any handover: (a) every feature
  PRODUCT.md claims maps to a named test with a **countable seam** — for rendering, a draw
  vertex/line count or draw-prep assertion; naga syntax validation does NOT count as presence
  verification; (b) every numeric physics/collision rule has an invariant sweep over its full
  domain (all heights, both timesteps — not sample heights); (c) at least one scenario per
  product pillar runs against the owner's real world (seed 2644525440 + edit log) — the
  master-plan Step 2c pattern; (d) every QA.md playtest item is mapped to a named test or
  explicitly marked owner-only."
- **How compliance is checked:** the QA.md scenario table is diffed against PRODUCT.md's
  "What the game is today" list — every feature must appear with a test name or an owner-only
  flag. This is precisely how N3 was found (feature claim vs zero draw code), so the check is
  proven to catch the phantom class.
- **Cost:** ~30–60 min test-writing per feature class at handover; catches "promised but
  absent" and "passes by luck" cheaply. No owner time.
- **Accept:** the phantom-feature and lucky-test classes are gated out before declarations.
  **Reject:** they keep shipping until the owner finds them — which has now happened twice.

### M5 — Perf budgets are targets, not descriptions; stalls are defects  [CHEAP]

- **Prevents:** F4 (80 ms freeze encoded as "≤ ~100 ms"; 100→110 raise to fit AO; "first
  optimization candidate if pushed over" that could never fire; thin margin as deferral magnet).
- **Rule wording sketch** (TECHNICAL.md header): "Performance budgets state experience targets,
  not current measurements (e.g. main-thread stall ≤ 16 ms ≈ one dropped frame at 60 fps). Any
  measurement above a target is a BUGS.md defect entry, not a doc footnote. A budget may change
  only via an appended change-log entry citing owner sign-off (a DECISIONS.md id)."
- **How compliance is checked:** every budget number in TECHNICAL.md/ROADMAP traces to an
  owner-signed entry (mechanical: budget lines cite a DECISIONS id); the ledger holds no open
  perf defect above target at handover (M3's check covers it).
- **Cost:** removes agent latitude to raise numbers to fit; occasionally forces real work
  (mesher column-span scan) instead of budget inflation. Small.
- **Accept:** lag-class defects cannot be re-encoded as acceptable; the next "known
  limitation" cannot be a measured freeze. **Reject:** budgets keep describing whatever the
  machine already does, and the owner's frame-feel verdict stays un-gated.

### M6 — Critic-before-declaration: every plan that gates a cycle gets an independent re-measurement pass  [CHEAP · agent-time cost]

- **Prevents:** F5/F2 (self-graded homework). Cycles 1–2 had no independent check; cycle 3's
  critics caught real errors in the plan itself — stuck set {3,4,63,64}→{3,63}, masked
  embedding confirmed, blanket-epsilon cliff break, "outruns generation" conflation
  (MASTER_PLAN.md:812–852). The capability is proven; it was applied only under crisis.
- **Rule wording sketch** (PROCESS.md Orchestration): "Before an executor runs a plan, a
  critic agent re-runs every measurement in the plan's diagnosis section and attacks every
  'sound/verified' claim. The plan's change log records critic rounds with named corrections
  (the master-plan change log is the template). No executor begins without a recorded critic
  round."
- **How compliance is checked:** the plan change log must contain a critic-round entry citing
  specific corrections; absence is a visible violation in git.
- **Cost:** ~2× plan authoring time (agent time, not owner time); no autonomy loss.
- **Accept:** declarations arrive pre-attacked; the next plan's numbers are trustworthy before
  execution. **Reject:** plans keep being self-graded, and the owner pays for unverified claims
  in playtests.

### M7 — Run the declared CI gates locally at every handover (or delete the workflow)  [CHEAP]

- **Prevents:** F10 (CI never ran against any cycle; tree fails fmt+clippy today; executed
  gate ≠ declared gate).
- **Rule wording sketch** (QA.md automated gates): "Every handover additionally runs the
  repo's CI commands locally: `cargo fmt --all -- --check`; `cargo clippy --locked
  --all-targets -- -D warnings`; `cargo test --locked`. Output pasted into the change log. A
  handover with failing CI commands is not a handover." Alternative: delete
  `.github/workflows/build.yml` and stop claiming a CI standard — but then the release-profile
  gate is the only standard and should be widened (release clippy, examples included).
- **How compliance is checked:** handover change log contains command output; a follow-up
  agent can rerun the three commands. Note: applying M7 today requires first fixing the
  current 25 clippy errors + fmt diffs (one cleanup commit, or explicit `#[allow]` with
  reasons recorded in BUGS.md).
- **Cost:** ~5–10 min per handover plus one cleanup now.
- **Accept:** declared and executed gates converge; style/robustness lints stop rotting.
  **Reject:** "green" keeps meaning only build+test while the repo's own declared standard
  rots unmeasured.

---

## 6. Decision list (top 5, in application order)

1. **M1 — Ban "playtest-ready"/"done"; every handover carries a headless/owner coverage
   table.** Cheapest, highest leverage: stops the over-claim loop immediately. Apply to
   PROCESS.md DoD + plan templates; lint commit messages/docs for the banned phrases.
2. **M2 — Owner playtest between cycles, recorded in `docs/OWNER_FEEDBACK.md`; no plan begins
   without citing one.** The structural fix: puts eyes where the defects live, at the moment
   of truth, with an artifact. Costs owner ~30 min/cycle and agent autonomy to run cycles
   back-to-back — both are the disease, not the cure.
3. **M3 — `docs/BUGS.md` ledger with mandatory disposition; "known limitation" requires
   owner-visible acceptance.** Kills the "flag dies in prose" class (N1/N2/phantom-highlight
   lineage) for ~10 min per cycle.
4. **M4 — Whole-system verification floor: feature→test mapping with countable seams,
   full-domain invariant sweeps, one real-owner-world scenario per pillar.** Gates out the
   phantom-feature and lucky-test classes before any declaration.
5. **M5 — Budgets are targets with owner-signed changes; measured stalls are ledger defects.**
   Closes the perf shipping valve that let an 80 ms freeze be "within budget" for two cycles.

(M6 critic-before-declaration and M7 local-CI-at-handover are recommended follow-ons: M6 is
proven by cycle 3; M7 needs one cleanup commit first.)

**If only one item is applied:** M1. It is the only change that immediately stops the
mechanism — declaration → owner discovery → broad trust erosion — and it requires no owner
time, no autonomy loss, and no code changes.

# Engineering process

How work moves from idea to merged, playtested code in this repo.
Companion docs: `ROADMAP.md` (the phase plan), `docs/` (the artifact set).

## Roles

- **Product owner (you):** defines what "feels right", reviews and approves every
  requirements/design doc, performs the final playtest gate.
- **Engineer (assistant):** writes requirements drafts, designs, code, tests, and
  QA checklists; never starts a phase's implementation before its design doc is
  approved.

## Artifact map

| Stage | Artifact | Gate |
| --- | --- | --- |
| Product requirements | `docs/PRODUCT.md` | approved by product owner |
| Coding/technical requirements | `docs/TECHNICAL.md` | approved by product owner |
| Architecture | `docs/ARCHITECTURE.md` + ADRs | approved; updated whenever a phase changes it |
| Design (per phase/feature) | `docs/design/phase-N-*.md` | approved before any code |
| Implementation | slices on a branch → PR | per-slice DoD below |
| QA | `docs/QA.md` gates + phase playtest checklist | playtest by product owner |

`ROADMAP.md` phases are the units of work. Stages 1–3 (product, technical,
architecture) are established once up front and revisited only when scope changes.
Stages 4–6 repeat for every phase.

## Pipeline per phase

1. **Requirements check** — confirm `PRODUCT.md` / `TECHNICAL.md` still cover the
   phase; if scope grew, amend them first (revision note appended, not silent edit).
2. **Architecture check** — does the phase change module boundaries, data formats,
   or rendering pipeline? If yes: update `ARCHITECTURE.md` and write an ADR for
   each hard-to-reverse decision, get approval. If no: proceed.
3. **Design** — write `docs/design/phase-N-*.md` from `docs/design/TEMPLATE.md`,
   including the slice breakdown and test plan. Product owner reviews → status
   `APPROVED`. No production code before this (time-boxed research spikes are the
   only exception; spikes produce notes, not shippable code).
4. **Implementation** — build the approved slices in order. Each slice leaves the
   game building, tested, and playable. One branch per phase (or per slice for
   large phases), one PR at phase end with a summary referencing the design doc.
5. **QA** — automated gates (see `docs/QA.md`), perf numbers recorded in the design
   doc, phase playtest checklist executed by the product owner. Bugs fixed or
   tracked before merge.
6. **Close** — update ROADMAP checkboxes, ARCHITECTURE.md if changed, milestone tag
   optional (e.g. `v0.2-biomes`). Merge.

## Orchestration: parallel work with sub-agents

The main session is the orchestrator and integrator: it owns the docs, the
critical path, and every merge into coupled code. Sub-agents are disposable
specialists spawned per task; each starts with fresh context, so every brief
must be self-contained.

### Task classes

Classify every task when writing a phase design doc:

| Class | Meaning | Parallelism |
| --- | --- | --- |
| R | Research/spike (web, codebase audit) — produces notes, not code | fan out freely |
| I | Independent build (new modules in new dirs, test harnesses, tooling, docs) | parallel, with isolation |
| S | Coupled build (terrain, mesher, renderer, player physics) | serial, single owner |
| H | Human gate (playtest, approval) | never delegated |

Most feature work in this repo is class S; parallelism pays off on R and I.

### Per-phase parallelization plan

Every design doc includes a Parallelization section:

1. Decompose the phase into tasks
2. Classify each task R / I / S / H
3. Build the dependency graph; identify the critical path (the serial S-chain)
4. Fan out R/I tasks as concurrent briefs; S tasks stay with the orchestrator
5. Fan in: the orchestrator integrates in dependency order, runs the QA gates,
   and folds findings back into the design doc

### Brief requirements

Each sub-agent brief states: project context, task, output artifact (file path
or "return in final message"), definition of done, report format (what was done /
how verified / risks / follow-ups), and an explicit no-code rule for research
tasks.

### Isolation and limits

- No two concurrent agents edit the same file. Parallel coding agents work in
  their own worktree or on disjoint file sets; read-only agents (research,
  audits) need no isolation.
- WIP limit: 2–3 concurrent coding agents. Research fan-outs may exceed this
  since they produce notes, not merges.
- Integration bandwidth is the bottleneck: the orchestrator reviews and merges
  everything; the product owner playtests everything.
- Sub-agents cannot playtest or approve — those are H tasks.

### Critic before declaration (M6, post-mortem Dec 2026)

- Before an executor runs a plan, a critic agent re-runs every measurement in
  the plan's diagnosis section and attacks every "sound/verified" claim. The
  plan's change log records critic rounds with named corrections (the master
  plan's change log is the template). No executor begins without a recorded
  critic round.
- No cycle may be handed over without an independent critic pass over its own
  claims. Cycle 3 proved critics catch real errors (stuck-set correction
  {3,4,63,64}→{3,63}, masked embedding confirmed, blanket-epsilon cliff break,
  "outruns generation" conflation — MASTER_PLAN.md:812–852); the capability was
  applied only under crisis, and is now mandatory.
- Compliance (mechanical): the plan change log must contain a critic-round
  entry citing specific corrections; absence is a visible violation in git.

## Definition of done (per slice, and per phase)

- `cargo build --release` with zero warnings from our crates
- `cargo test --release` all green
- declared CI run locally green at handover (`docs/QA.md`, M7): `cargo fmt
  --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`,
  build, test — output recorded in the change log; ledgered exceptions must be
  owner-visible
- perf measured against the budgets in `TECHNICAL.md`, numbers recorded
- verification floor per `docs/QA.md` (M4): feature→test mapping with countable
  seams exists before the cycle starts; full-domain invariant sweeps; ≥1
  real-owner-world scenario per pillar
- a real playtest by the product owner (no phase or slice is "done" from the
  terminal alone)
- docs updated to match reality

### No over-claim declarations (M1, post-mortem Dec 2026)

- No agent, executor, or orchestrator may describe a build as "playtest-ready",
  "complete", or "done" in prose (commit messages, doc change logs, handover
  notes). The strongest available declaration is **"automated gates green —
  pending owner verification"**.
- Every handover carries a two-column coverage table: every `docs/QA.md`
  playtest-checklist item is either (a) PROVEN headlessly — cite the named
  test — or (b) OWNER-ONLY — state what only the owner's eyes can judge.
- "Done" requires a recorded owner playtest in `docs/OWNER_FEEDBACK.md`:
  date, build/commit, verdict, defects.
- Compliance checks (mechanical): lint commit messages and doc change logs for
  the banned phrases in completion claims; every handover artifact contains the
  coverage table; the table is diffed against the QA.md checklist so no item
  can be silently dropped.

## Doc conventions

- Every doc starts with `Status: DRAFT | IN REVIEW | APPROVED | SUPERSEDED`.
- Approved docs change only via an appended `## Change log` entry (date, what, why).
- ADRs (`docs/adr/NNNN-title.md`) capture context → decision → consequences for
  decisions that are expensive to undo (data formats, storage layout, rendering
  pipeline structure). The ADR index lives in `ARCHITECTURE.md`.

## Nothing-missed coverage rules

- Every ROADMAP phase maps to exactly one approved design doc.
- Every design doc maps to explicit slices, and every slice maps to tests plus at
  least one playtest item.
- Every irreversible decision maps to an ADR.
- If chat produces a decision, it gets written into the owning doc — chat is not a
  source of truth.

## Change log

- Dec 2026 (post-mortem M1): the DoD gains the no-over-claim rule — banned
  declarations ("playtest-ready"/"complete"/"done"), the mandatory
  headless/owner coverage table at every handover, "done" requires a recorded
  `OWNER_FEEDBACK.md` entry, and the compliance lint. Applied per
  `docs/POSTMORTEM.md` §5 M1 under owner pre-delegation (`docs/DECISIONS.md`
  #25–#26). This change-log section is created per the doc-convention rule
  above; PROCESS.md itself carries no `Status:` line (flagged, not silently
  fixed).
- Dec 2026 (post-mortem M4): the DoD gains the verification floor —
  feature→test mapping with countable draw seams before a cycle starts,
  full-domain invariant sweeps, ≥1 real-owner-world scenario per pillar (QA.md).
- Dec 2026 (post-mortem M6): Orchestration gains the critic-before-declaration
  rule — a critic pass is required before an executor begins a plan and before
  any cycle is handed over; critic rounds are recorded in the plan change log
  with named corrections.
- Dec 2026 (post-mortem M7): the DoD gains the declared-CI gate — every
  handover runs `cargo fmt --all -- --check`, `cargo clippy --locked
  --all-targets -- -D warnings`, build, and test locally, with output recorded
  in the change log (QA.md). Applied after the fmt + clippy cleanup commits.
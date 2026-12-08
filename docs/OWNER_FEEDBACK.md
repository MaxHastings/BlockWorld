# Owner feedback ledger

Status: APPROVED — append-only record of product-owner playtest events.
Created Dec 2026 per post-mortem M2 (`docs/POSTMORTEM.md` finding F11: owner
feedback lived only in chat, and no doc recorded any playtest event).

## Rules

- Append-only: never edit or delete a past entry; new events append at the
  bottom.
- Every product-owner playtest event is recorded: date, build/commit tested,
  verdict, and itemized observations (each defect with file:line where
  identifiable).
- No new work cycle or plan may begin without citing a dated entry in this
  ledger as its input; the plan's scope section must cite the entry. Compliance
  is checkable from the repo: the file exists and the citation resolves.
- "Done" for any phase or slice requires an entry here: date, build/commit,
  verdict, defects (PROCESS.md DoD, M1).

## Waiver on record

- Dec 2026: the owner waived the citation gate for the current cave work run
  ONLY — that run starts from the halted state plus `docs/POSTMORTEM.md`, not
  from a new owner playtest verdict (recorded in `docs/DECISIONS.md` #27). The
  waiver does not generalize: every subsequent cycle must cite an entry below.

## Entries

### OF-1 — cycle-1 verdict (Dec 7 2026, post build-out)

- Build: 7-phase build-out, head commit `1996a1a` (cycle ran 12-07 18:53 →
  19:51, 13 commits).
- Verdict: "rushed, foundation weak, contradictions".
- Observations: itemized verdict as carried in project history (chat). No repo
  artifact recorded it — itself evidence for post-mortem F11. Entry seeded
  retroactively Dec 8 2026.

### OF-2 — cycle-2 verdict (Dec 7 2026, post-consolidation)

- Build: consolidation, head commit `70c53c5` (cycle ran 12-07 20:13 → 22:10,
  34 commits + plan).
- Verdict: "laggy + weird/black underground".
- Observations (quoted verbatim in `docs/MASTER_PLAN.md:6–10`): (1) "it's laggy
  when I am playing"; (2) "there are no caves … all weird and black … two
  algorithms fighting … the heightmap … doesn't know to subtract"; (3) broad
  distrust: "tear some of this old code down and rewrite from scratch … bad
  code, bad design". Entry seeded retroactively Dec 8 2026.

### OF-3 — cycle-3 verdict (Dec 8 2026, post-master-plan)

- Build: master plan, head commit `3cd7bc4` (cycle ran 12-07 23:05 → 12-08
  00:04; teardown through `550a46d`, 12-08 06:38).
- Verdict: "much better, no more lag; caves half-assed/not integrated".
- Observations: lag resolved (owner-confirmed); caves judged not integrated.
  The "half-assed algorithm" wording exists only in the brief/chat (post-mortem
  §4 uncertainty 6) — no repo artifact. Entry seeded retroactively Dec 8 2026.
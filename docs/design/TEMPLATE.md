# Design: Phase N — <name>

Status: DRAFT | IN REVIEW | APPROVED | SUPERSEDED
Date: <yyyy-mm-dd>
Roadmap phase: <N>

## Goal

<one paragraph: what changes for the player and why>

## Non-goals

<explicitly out of scope for this phase>

## Reference parameters

<values from GEN_NOTES.md / PRODUCT.md decisions this phase implements>

## Player-visible changes

<what the playtest will show; be concrete>

## Technical approach

<module changes, data formats, rendering pipeline deltas; new dependencies noted
here with justification>

## Performance

<expected deltas vs budgets in TECHNICAL.md; what will be measured and how>

## Test plan

- Automated: <unit / golden / mesher / integration tests to add>
- Playtest checklist: <phase-specific items appended to the QA.md baseline>

## Slices

- [ ] Slice 1: <description, expected diff size, verification>
- [ ] Slice 2: ...

## Parallelization

<Task classes per `docs/PROCESS.md`: which tasks fan out to sub-agents (R/I),
which stay serial (S), dependency order for fan-in — or "serial phase, no
parallel work">

## Risks and rollback

<what could go wrong; how to back out (feature flag, revert strategy)>

## Change log

<append-only: date, change, why>
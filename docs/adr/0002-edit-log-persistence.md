# 0002. Edit-log persistence format

Status: ACCEPTED
Date: Dec 2026

## Context

Builds must survive restart. Full voxel snapshots would be large and duplicate
what regeneration already produces; the seed + edit log covers the requirement at
a fraction of the size, and the replay machinery (`edits_near`) already exists for
remeshing. DECISIONS #7 fixes the edit log, save-on-quit, and
load-before-first-generation. Viewpoint files are the format template.

## Decision

Persist the world as a versioned text file (`world.bwv`): a `BlockWorld world 1`
header, a `seed N` line, then one `edit x y z material` line per player edit,
sorted for determinism. Parsing is strict: an unknown header or line is an error;
material ids must be a real material (`< Material::ALL.len()`) or AIR, and y must
be inside the world range — anything else would silently fall back to Stone
(consolidation finding N6, fixed by Step 1.2 validation). `Terrain::restore` sets
the seed first (clearing caches/generation), then swaps in the edit log; the log
is replayed on every chunk generation and re-applied to remeshed neighbours.

Save-on-quit writes the file; a save that would displace a different-seed world
first rotates the existing file into `world.bak.bwv` (backup-on-seed-switch,
DECISIONS #11), so R, a differing-seed viewpoint apply, and a differing-seed
quit-save never lose the previous world. A missing or malformed world file is
skipped (no backup, no crash); `--seed` startup ignores the world file but
rotates a differing persisted world aside first.

## Consequences

- Restart is cheap: parse + HashMap insert before generation, not a snapshot
  read; edits are ~25 bytes each and bounded by the play session.
- Regeneration stays the source of truth for unedited voxels; the edit log stores
  only deltas, so the format stays small and deterministic.
- A crash loses the session (save-on-quit only) — recorded limitation; periodic
  autosave is an owner decision.
- Strict parsing means a corrupt or hand-edited file fails loudly instead of
  silently becoming stone edits.

## Alternatives considered

- Full voxel snapshots: rejected — size, duplication of regeneration, and no
  benefit for a deterministic world.
- Binary format / compression: rejected for v1 — text is diffable, viewpoint-
  style, and edit logs are small; compress later if it matters.
- Multiple world slots: rejected — single-player, one world (DECISIONS #9).

## Links

- `docs/design/phase-6-persistence.md` (S1/S2, Step 1.1 backup)
- `docs/DECISIONS.md` #7, #11
- ROADMAP Phase 6

## Change log

- Dec 2026: World saves and backups write a temporary file and replace the
  destination after the write succeeds. Seed switches stop if the old world
  cannot be backed up. Quit only replaces the primary save, so it cannot roll
  an older primary over a backup from a more recent in-session seed switch.
  Startup with the saved seed resumes its edits, including when supplied
  explicitly. An unreadable or malformed primary stops startup and stays on
  disk for recovery. An ordinary close leaves the session open if saving fails.

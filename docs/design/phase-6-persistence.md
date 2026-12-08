# Design: Phase 6 — World persistence

Status: APPROVED (orchestrator, delegated Dec 2026; product owner may revise)
Date: Dec 2026
Roadmap phase: 6

## Goal

Builds survive restart: the seed and every player edit persist to a versioned
file, loaded before the first chunk is generated.

## Non-goals

Full voxel snapshots (the edit log + regeneration replay covers it), periodic
autosave (save-on-quit only; a crash loses the session — recorded limitation),
multi-world slots, world compression (text format, viewpoint-style).

## Reference parameters

`docs/DECISIONS.md` #7 (edit log, save-on-quit, load-before-first-generation);
audit §6 (replay paths already exist; viewpoint.rs is the format template;
`set_seed` clears edits; edits map is unbounded).

## Player-visible changes

- Quit with Escape or the window button → `world.bwv` written; relaunch → same
  seed, same edits, spawn at origin
- `--seed N` ignores the world file (explicit seed wins)

## Technical approach

- `src/world.rs`: `World { seed, edits }`; text format `BlockWorld world 1` +
  `seed N` + `edit x y z material` lines, sorted for determinism; strict parse
  (header, known lines, material ≤ AIR, y in world range); missing file = None.
- `Terrain::restore(seed, edits)`: set_seed first (clears caches/generation),
  then swap in the edit log; `Terrain::edit_log()` exposes the log.
- `Game::restore_world`: restore + fresh spawn at origin.
- main.rs: load before the loop (only when no `--seed`); save on CloseRequested
  and Escape; corrupt file prints a warning and starts fresh.
- `.gitignore`: `/world.bwv`.

## Performance

Save on quit: one file write (edits × ~25 bytes). Load: parse + HashMap insert
before generation. Neither is in the frame path.

## Test plan

- Round-trip: save → load → seed + edits identical (incl. AIR edits at the floor)
- Missing file → None; bad header → Err
- Determinism/regression: existing generation tests cover replay
- Playtest: dig, place, quit, relaunch — edits present; `--seed` ignores world

## Slices

- [x] S1: world.rs format + parse + tests
- [x] S2: Terrain::restore/edit_log + Game::restore_world + main.rs wiring + gitignore

## Parallelization

All class S → serial, orchestrator-owned.

## Risks and rollback

- Large edit logs make quit slow → edits are bounded by play session; log as a
  known limitation, compress later if it matters
- Viewpoint apply with a different seed clears world edits → expected behavior
  (different seed = new world), documented

## Change log

- Dec 2026: initial.
- Dec 2026 (consolidation Step 1.1): backup-on-seed-switch. `World` gains
  `backup_path`, `save_backup`, `save_with_backup`, and `rotate_aside`. Before
  any seed switch (R, viewpoint apply with a differing seed) or any quit-save
  whose seed differs from the existing `world.bwv`, the displaced world is
  rotated into `world.bak.bwv` first, so the previous world's seed and edits
  survive. Missing/malformed world files are skipped (no backup, no crash); a
  same-seed backup is never overwritten by an older same-seed file. `main.rs`
  wires R and F9 to back up before regenerating/applying, `--seed` startup
  rotates the persisted file aside, and quit-save uses `save_with_backup`.
  `/world.bak.bwv` added to `.gitignore`. 8 scenario tests. DECISIONS #11.
# Consolidation plan

Status: APPROVED (planning artifact; executor executes, product owner playtests)
Date: Dec 2026
Scope: consolidate the 7-phase build-out into one coherent, playtest-ready build.
This is consolidation, not a rewrite: small verifiable fixes first; the one
medium refactor (unified surface rules) is fenced with golden/scenario guards.

Companion docs: `docs/PROCESS.md` (gates), `docs/QA.md` (automated gates),
`docs/TECHNICAL.md` (budgets — single source of truth for perf numbers),
`docs/DECISIONS.md` (record new decisions here), `docs/GEN_NOTES.md`
(generation parameter reference).

## Executor constraints

1. **Process gates**: every work item ends with `cargo build --release`
   warning-free for our crates (third-party future-incompat notices exempt per
   `docs/TECHNICAL.md`) and `cargo test --release` all green. Commit per work
   item. New decisions get appended to `docs/DECISIONS.md`; approved docs only
   change via appended change-log entries (`docs/PROCESS.md`).
2. **No new dependencies.** Everything needed already exists (wgpu 24, winit
   0.30, noise 0.9, glam 0.29, image 0.25, bytemuck; `naga` is a dev-dep used
   for WGSL validation tests).
3. **No visual/feel tuning beyond measurable proxies.** Material choices follow
   `docs/GEN_NOTES.md`; physics constants stay unless a scenario test forces a
   minimal change (record any change in the item's commit + DECISIONS.md). Feel
   tuning happens at the product-owner playtest, after this plan stops.
4. **Headless verification only.** The executor cannot see the game. All
   verification is unit/scenario/probe/perf tests. GUI smoke launch is an H task
   (orchestrator/product owner) — do not attempt it, do not gate on it.
5. **Do not touch `SPEC_SHEET.md`** (untracked, stale — see §Findings N12; flag
   for the owner only).
6. **Perf discipline**: re-measure the worker benchmark after any item that
   touches generation or meshing (Steps 0–2, 5.3 note). Budget: ≤ 110 ms/chunk
   (`docs/TECHNICAL.md`). Current margin is thin (~4.6 ms — see baseline), so
   the 3×3 light-window expansion is explicitly deferred (§Step 5.3).
7. **STOP at playtest-ready** (definition in §Playtest-ready). Do not begin feel
   tuning, new features, or the deferred refactors listed in §Deferred.

---

## 1. Audit findings

Verdicts on the orchestrator audit (a–g), then new findings (N1–N12), then
things checked and found sound. Every claim cites file:line from the Dec 2026
master (`1996a1a`).

### 1.1 Orchestrator findings

**(a) Ocean floors grow grass and trees — CONFIRMED, EXPANDED.**
- `SEA_LEVEL = 0` (`src/terrain.rs:9`). `classify()` in `src/terrain/map.rs:53-100`
  has no sea-level awareness: gentle low-elevation columns classify as
  `Ground::Grass` regardless of flooding.
- `fill_column` (`src/terrain/voxels.rs:167-225`) makes columns sandy only in the
  beach band `height ∈ [SEA_LEVEL-3, SEA_LEVEL+2]` (`:185-188`). Ocean floors
  deeper than 3 blocks below sea level keep **GrassTop + Dirt** surfaces.
- `grep SEA_LEVEL src/terrain/trees.rs src/terrain/map.rs src/terrain/mesh.rs`
  → **zero hits**: tree and plant rules never consult sea level.
- `stamp_trees` (`src/terrain/trees.rs:32-35`) gates only on `slope ≤ 0.5` and
  biome; Forest/Taiga/Plains columns below sea level get trees. Generation order
  (`src/terrain/voxels.rs:159-162`) stamps trees **before** `fill_water`, and
  `fill_water` (`:229-246`) only replaces AIR — so submerged trunks and canopies
  survive as dry blocks surrounded by water.
- **Expansion 1 — underwater plants:** `add_vegetation`
  (`src/terrain/voxel_mesh.rs:462-486`) places plant overlays from the noise
  column at `column.height + 1` with no voxel or sea-level check, and plants get
  `PLANT_LIGHT = FULL_SKY` (`src/terrain/mesh.rs:102`, `src/terrain/light.rs:15`).
  Ocean-floor grass columns therefore carry **full-bright glowing plants on dark
  ocean floors**.
- **Expansion 2 — beach trees:** beach-band columns (height 1..2, dry, sandy
  surface) still classify as Grass-ground Forest/Plains biomes, so trees can be
  stamped **on sandy beaches** (GEN_NOTES §2 beach row: "none").
- **Expansion 3 — desert plants:** `plant_at` (`src/terrain/mesh.rs:61-67`)
  allows sparse plants when `moisture > -0.35`; Desert biome requires
  `moisture < -0.1` (`src/terrain/map.rs:85-86`). The band (-0.35, -0.1) gets
  tall grass/flowers in the desert, contradicting GEN_NOTES §2 ("no grass/plants").
- Expected MC-style behavior (GEN_NOTES §2): ocean floor sand→stone, no trees;
  beaches treeless; deserts plantless.

**(b) Data-loss path — CONFIRMED (critical).**
- `Terrain::set_seed` clears `voxels` **and** `edits` when the seed changes
  (`src/terrain.rs:79-88`).
- Paths that change the seed mid-session: `R` key (`src/game.rs:106-111` →
  `Terrain::regenerate` `src/terrain.rs:61-69`), F9 viewpoint load
  (`src/main.rs:140-148` → `Viewpoint::apply` `src/viewpoint.rs:31-40` →
  `Game::restore_viewpoint` `src/game.rs:66-85` → `set_seed`), startup
  `--viewpoint` with a different seed (`src/main.rs:66-72`), startup `--seed`
  (world file not even loaded, `src/main.rs:58-65`).
- Quit (Escape / window close) saves the **current** world over `world.bwv`
  (`src/main.rs:106-109`, `122-125`; `World::save` `src/world.rs:26-38`) — so
  after any seed switch, the previous world's edits are **permanently overwritten
  with no backup**.
- The test `regenerate_clears_blocks` (`src/game.rs:356-372`) codifies edit loss
  on R as intended. Phase-6 design (`docs/design/phase-6-persistence.md:67-68`)
  documented "viewpoint apply with a different seed clears world edits → expected
  behavior" — but the silent overwrite of the old world file was never addressed.
  A same-seed viewpoint keeps edits (`set_seed` is a no-op), so the loss is
  specifically seed-switching.

**(c) Light truncation — CONFIRMED, with refinement; window expansion deferred.**
- Lighting computes over the plus-shaped 5-chunk window
  (`src/terrain/light.rs:82-98`); seeding only iterates those 5 chunks
  (`:137-164`). Light whose source is ≥ 2 chunks away, or that must route through
  a diagonal chunk, is truncated → boundary seams between differently-lit
  neighbour meshes.
- Latent trap: `WindowLight::light_at` returns `FULL_SKY` for positions outside
  the window (`src/terrain/light.rs:34-37`). Currently unreachable (the mesher
  only queries face-adjacent cells, all orthogonal, `src/terrain/voxel_mesh.rs:396-400`),
  but a footgun for future callers.
- **Torch light is safe across borders**: torch range 14 < chunk width 64, and
  neighbours are always in the window — the "torch at chunk border" playtest item
  works today (add a regression test, Step 5.2).
- Diagonal-corner seams are a **documented accepted v1 limit**
  (`docs/design/phase-4-caves-light.md:51-52, 92`).
- Perf constraint on fixing: light costs ~13 ms over 5 chunks
  (`docs/design/phase-4-caves-light.md:111`); a 3×3 window adds ~8–10 ms.
  Measured worker build is **105.4 ms/chunk vs 110 ms budget** (baseline §2) —
  expansion would exceed budget. **Defer** until the mesher is optimized;
  document precisely instead (Step 5.3).

**(d) Particles render at full skylight — CONFIRMED.**
- Break particles are emitted with `FULL_SKY` light unconditionally
  (`src/render.rs:844-851`, specifically `:849`). Underground/underwater breaks
  produce bright artifacts in pitch-black surroundings.

**(e) Docs contradict code — CONFIRMED, EXPANDED.**
- `ROADMAP.md:96, 151-153` still cite the ~100 ms worker budget;
  `docs/TECHNICAL.md:15-18` raised it to 110 ms.
- `docs/ARCHITECTURE.md`: module map (`:9-29`) omits `terrain/light.rs`;
  "Target evolution" (`:49-57`) describes phases 1–6 as future (they are done);
  ADR index (`:59-62`) is empty although the persistence format and the
  mesh-time-light derivation are exactly the "hard-to-reverse" decisions
  `docs/PROCESS.md:110-113` says need ADRs.
- `docs/GEN_NOTES.md` §6 ore table (`:99-105`) vs `ORE_TABLE`
  (`src/terrain/voxels.rs:372-378`): blob **counts** match (coal 8–14, iron 5–9,
  gold 2–5, lapis 1–4, diamond 1–4), but implemented **radii** give smaller
  blobs than documented: coal Ø6–10 (doc 6–20), iron Ø4–8 (doc 4–12),
  gold Ø4–6 (doc 3–8), lapis Ø2–6 (doc 2–8), diamond Ø2–4 (doc 2–8).
- `docs/GEN_NOTES.md:96` says "relative to `SEA_LEVEL ≈ 24`" — wrong; SEA_LEVEL
  is 0 (§1 and the change log agree; code agrees).
- `docs/GEN_NOTES.md:110-114` still lists bedrock as an open question
  ("Breakable: open question #5"); DECISIONS #5 made it unbreakable, and the code
  implements unbreakable (`src/main.rs:168-178`, `src/terrain/voxels.rs:129-133`).
- `docs/PRODUCT.md:24-33` "What the game is today" is stale (claims no water,
  caves, ores, biomes; lists block highlight as existing — see N3).
- Stale root docs: `SPEC_SHEET.md` (untracked) describes a `BlockStorage`/
  `BlockEdit` architecture that does not exist in the code; `FOUNDATION_REVIEW.md`,
  `REFACTORING.md`, `VISUAL_DIRECTION.md` describe the pre-rebuild world
  (Tree::boxes overlays, etc.). See N12 and Step 9.

**(f) Surface-rule model is an ad-hoc condition stack — CONFIRMED.**
- `fill_column` (`src/terrain/voxels.rs:179-221`) accumulates desert → beach →
  classifier-ground → snowline conditions phase-by-phase with beach band bounds
  hardcoded inline; `classify` (`src/terrain/map.rs:53-100`) decides ground/biome
  with no sea-level input; tree/plant rules re-derive surface intent from the
  noise column a second time (`src/terrain/voxel_mesh.rs:462-486`). There is no
  single place that answers "what does this column's surface look like, given
  biome + sea level + edits". Step 2.1 unifies this with a guarded refactor.

**(g) Unvalidated assumptions — CONFIRMED; measurable proxies defined.**
- Tree densities (`src/terrain/trees.rs:10-11, 26-66`): `MAX_ROLL = 40` on 8×8
  cells → Forest ≈ 40% of cells, Taiga ≈ 30% (`roll < 30`), Plains ≈ 5%
  (`roll < 5`), slope gate 0.5. Never eyeballed; probe in Step 8.1.
- Desert rarity: **measured 3.39%** of 40k columns at seed 42 (baseline §2) —
  matches the phase-2 design claim; keep as histogram print.
- Swim physics constants (`src/game.rs:15-20`: WATER_GRAVITY 5, SWIM_VELOCITY 4,
  SINK_SPEED 3, SWIM_SPEED_FACTOR 0.5): never validated; scenario invariants in
  Step 3.4, feel at playtest.
- AO darkness (`src/terrain.wgsl:181`: `1 - (3 - ao)/6` → darkest corner = 0.5
  brightness): never eyeballed; distribution probe Step 8.2, feel at playtest.
- Held-icon proportions (`src/render.rs:961-991`): NDC bounds testable
  headlessly (Step 8.3); proportions are a playtest item.
- Cave porosity ~7.9%: already range-tested 3–12% (`src/terrain.rs:542-572`).

### 1.2 New findings (missed by the orchestrator audit)

**N1 (critical, playtest blocker) — Walking physics is a 2.5D "column top" model;
caves and overhangs break it.**
- `column_surface` returns the **highest solid** in the column + 1
  (`src/terrain.rs:253-267`); `ground_surface` exposes it (`:273-279`).
- Walking floor clamp: `floor = ground_surface + EYE_HEIGHT` and snap
  (`src/game.rs:204-211`). Underground, the highest solid is the surface (or a
  tree canopy), so toggling G inside a cave **teleports the player to the surface**.
- Horizontal collision `can_occupy` (`src/game.rs:227-236`) blocks movement when
  `ground_surface > feet + MAX_STEP_HEIGHT` — inside a cave or under an overhang
  the column top is always above the feet, so **walking is blocked everywhere
  underground and under any overhang/bridge**.
- The research audit flagged exactly this (`docs/research/03-codebase-audit.md:96,
  107, 151-152`; GEN_NOTES §10 item 4) and Phase 4 never resolved it. Caves ship
  as fly-only spaces; the product pillar "descending into a cave should feel like
  a small event" (PRODUCT.md:18-19) fails on foot.

**N2 (playtest blocker) — You cannot walk out of water onto land.**
- `can_occupy` blocks a destination whose column top exceeds `feet + 1.0`
  (`src/game.rs:230`). A swimming player's feet reach at most ~0.3 above the
  waterline: Space sets `vertical_velocity = SWIM_VELOCITY (4)` only while
  `in_water` (`src/game.rs:194-199`), and once feet leave the water gravity 24
  caps the rise at 4²/(2·24) ≈ 0.33. Beach columns at heights 1..2 (band tops at
  2..3) are therefore unreachable → **the player is stuck at the shore**.
- Research flagged the needed "water-aware variant" (`03-codebase-audit.md:100`);
  Phase 3 shipped none. The integration checklist item "swim in ocean" will hit
  this the moment the owner tries to climb out.

**N3 (phantom feature) — The block highlight is never rendered.**
- `Game::highlight.update(hit)` runs every frame (`src/main.rs:204-206`), but
  `src/render.rs` contains **zero** references to highlight (verified by grep and
  by git history: pre-rebuild `src/render.rs` never drew it either; the rebuild
  commit message `723f6b3` claims "block highlight" was added).
- `PRODUCT.md:27` lists "block highlight" as an existing feature and `QA.md:36`
  has a playtest item "highlight tracks the targeted block" — both would fail.
  `src/game/highlight.rs` is dead state. Step 4 implements the draw.

**N4 — Vegetation overlays ignore the voxel world (root cause shared with (a)).**
- `add_vegetation` (`src/terrain/voxel_mesh.rs:462-486`) places plants from
  `column_at` noise at `column.height + 1` without checking voxel occupancy:
  plants **float over dug holes**, render **inside placed blocks**, can intersect
  **tree trunks**, appear **underwater** (with (a)), and leak into **deserts**
  (with (a) expansion 3). Fixed by the voxel gate in Step 2.3.

**N5 — Raycast face normals are a fractional-position heuristic.**
- `Game::raycast` picks the normal from where the sample point falls inside the
  hit block (`src/game.rs:278-292`, thresholds 0.1/0.9). Diagonal/corner hits get
  wrong normals → placement (`src/main.rs:183-192`, `block_pos + normal`) can
  overwrite the hit block itself, place inside terrain, or place inside the
  player. Also: placement has **no bedrock guard** (bedrock is protected only on
  break, `src/main.rs:168-178`) — a wrong normal can replace bedrock.

**N6 — World file accepts invalid material ids.**
- `World::load` validates only `material > AIR` (`src/world.rs:69`); ids 30..254
  pass and `Material::from` silently falls back to Stone (`src/terrain/material.rs:158`).
  A corrupt/hand-edited `world.bwv` becomes silent stone edits.

**N7 — Torch bookkeeping grows with duplicates.**
- `ChunkVoxels::set` pushes a torch position unconditionally (`src/terrain/voxels.rs:77-79`);
  edit replay and repeated place/break cycles append duplicate entries. Light
  compute re-checks the material (`src/terrain/light.rs:213`) so it is correct but
  does redundant work, and the Vec grows without bound per chunk.

**N8 — Biome histogram is skewed; the test is too weak to notice.**
- Seed 42, 40k columns (baseline §2): mountains **55.7%**, taiga 19.0%, plains
  11.4%, forest 10.5%, desert 3.4%. "Mountains" (any non-grass ground) dominates
  more than half the world — unverified against GEN_NOTES intent.
- `biome_histogram` (`src/terrain.rs:382-403`) only asserts every biome > 0.
  Strengthen with printed fractions + loose ranges (Step 2.4/8.6); the balance
  itself is a playtest observation, not an executor tuning target.

**N9 — Worker perf margin is thin: 105.4 ms/chunk vs 110 ms budget.**
- Measured this audit (baseline §2). Any added generation/mesh work must be
  measured; this is why the light-window expansion (c) and any per-chunk light
  storage are deferred. Main-thread boundary hitch (~80 ms documented,
  `docs/TECHNICAL.md:19-20`) is an H-task observation, not headlessly measurable.

**N10 — Placed water can never be removed.**
- Raycasts pass through water (`is_solid` false for Liquid,
  `src/terrain/voxels.rs:117-121`), so water placed from the hotbar
  (`src/game.rs:122`) is permanent. Phase 1 documented "breaking water not
  supported yet" (`docs/design/phase-1-block-registry-water.md:44-45`), but water
  is now player-placeable. Decision needed: implement water-breaking or document
  the limitation (owner gate; default = document, Step 7.3).

**N11 — `--seed` QA launches silently replace the persisted world.**
- Startup with `--seed` skips loading `world.bwv` (`src/main.rs:58-65`) but quit
  saves the CLI-seed world over it (`:106-109`). Covered by the Step 1.1 backup
  rule (backup before any save that would change the persisted seed).

**N12 — Stale root docs misrepresent the architecture.**
- `SPEC_SHEET.md` (untracked, dated 2026-12-05) describes `BlockStorage`/
  `ChunkBlocks`/`apply_block_edits` — none exist. `FOUNDATION_REVIEW.md`,
  `REFACTORING.md`, `VISUAL_DIRECTION.md` describe the pre-rebuild heightmap/
  overlay world. Risk: a fresh reader (or agent) trusts them. Step 9 marks them
  historical; `SPEC_SHEET.md` is flagged for the owner (untracked — do not touch).

### 1.3 Checked and found sound (no action)

- **Worker vs main-thread cache consistency**: both sides replay edits through
  the same `Terrain` code; `edits_near(coord, 1)` (`src/render/chunks.rs:157`)
  exactly covers the 3×3 meshing window (`src/terrain/voxel_mesh.rs:53-57`);
  worker Terrain rebuilds on generation change (`src/render/chunks.rs:64-67`);
  stale results dropped by generation+radius (`:210-212`). No divergence found.
- **Edit replay vs generation stages**: edits replay **last** in `chunk_voxels`
  (`src/terrain.rs:184-200`) after fill/caves/ores/trees/water, so dug holes stay
  dry and placed water persists; keys are unique so HashMap order is irrelevant.
  Caves never flood (crust = height−3, `src/terrain/voxels.rs:299-300`) — coherent.
- **Render pass ordering**: sky → terrain → particles → water → held, all sane
  (`src/render.rs:752-876`); held uses depth-Always so it is never occluded
  (`:489-495`); water excluded from shadows (`src/render/chunks.rs:106-108`);
  plants/torch/water cast no shadows (`src/terrain/material.rs:115-124`,
  `src/render/geometry.rs:20-28`).
- **is_solid/liquid semantics** are consistent across physics, raycast, and
  culling via `BlockClass` (`src/terrain/voxels.rs:117-127`); torch-as-solid is a
  documented v1 deviation (`docs/design/phase-4-caves-light.md:118-119`). Note:
  Plant class is "solid" per `is_solid_id` but plants are never voxels — a trap
  only if plants are ever voxelized (Deferred).
- **Underwater sky**: sky pixels are only visible through 0.72-alpha water
  surfaces (`src/terrain.wgsl:190-194`); the underwater look is carried by water
  texels + fog (`:186-189`). Playtest observation, not a defect.
- **Border trees** are coherent across chunks (tested, `src/terrain.rs:420-435`).
- **Bedrock** unbreakable on break (`src/main.rs:168-178`).

---

## 2. Measured baseline (Dec 2026, this audit)

| Gate | Result |
| --- | --- |
| `cargo build --release` | zero warnings from our crates (only third-party `block` future-incompat notice — exempt) |
| `cargo test --release` | **73 passed, 0 failed, 1 ignored** (perf bench), 1.46 s |
| Worker perf (`profile_worker -- --ignored`) | persistent cache **105.4 ms/chunk**; fresh-per-request 239.2 ms/chunk; 2.27× (budget 110 ms → margin ~4.6 ms) |
| Biome histogram, seed 42, 40k cols | plains 4563 (11.4%), forest 4183 (10.5%), taiga 7614 (19.0%), desert 1357 (**3.39%**), mountains 22283 (**55.7%**) |
| Ocean fraction (GEN_NOTES change log) | ~26.5% of columns below Y 0 at seed 42 |
| Cave porosity | ~7.9% at seed 42; test range 3–12% |

The executor re-measures the worker benchmark after Steps 0–2 and 5 and records
numbers in this file's change log.

---

## 3. Playtest-ready (definition)

The build is playtest-ready when ALL of the following hold; then STOP and hand
over to the product owner (§7 checklist).

1. `cargo build --release` — zero warnings from our crates.
2. `cargo test --release` — all green: the original 73 tests plus every new test
   added by this plan (including the integration scenario tests in §6).
3. Worker perf: `cargo test --release profile_worker -- --ignored --nocapture`
   ≤ **110 ms/chunk** (TECHNICAL.md); number recorded in the change log below.
4. Determinism: existing same-seed voxel tests green (generation stays pure per seed).
5. Golden guard: the dry-chunk voxel hashes recorded in Step 0.2 are unchanged
   (proves no unintended generation drift).
6. Docs reconciled (Step 9): no doc cites a budget, feature, or architecture the
   code contradicts.
7. **Smoke launch (H task — orchestrator/product owner, not the executor):**
   `cargo run --release -- --windowed --seed 42` starts, renders terrain without
   errors in stderr, and the §6 scenarios are eyeballed once.

---

## 4. Work steps

Order matters where noted; steps 1, 2, 3 are mutually independent and can be
worked in any order, but 1 first is preferred (data safety). Each item is one
commit. "Verify" = automated checks the executor runs headlessly.

### Step 0 — Baseline and golden guards (no behavior change)

**0.1 Record baseline.** Problem: later steps need before/after comparisons.
Fix: append the §2 table numbers (re-measured) to this file's change log.
Files: `docs/CONSOLIDATION_PLAN.md`. Verify: numbers reproduced. Commit:
`Record consolidation baseline`.

**0.2 Golden dry-chunk hashes.** Problem: Steps 2–7 must not drift generation
for dry land. Fix: add a test that hashes voxel bytes (`ChunkVoxels` — expose a
non-test accessor or use the existing determinism pattern) for two chunks that
are **fully above sea level** at seed 42 (executor scans and picks; record the
coordinate + hash in the test). Also record hashes for two ocean chunks with an
expected-change marker comment (they WILL change in Step 2 — the test documents
the intentional delta instead of failing). Files: `src/terrain.rs` tests (or a
small `src/terrain/voxels.rs` test). Verify: test passes pre-change. Commit:
`Add golden chunk-hash guards for consolidation`.

### Step 1 — Data safety: persistence × destructive operations

**1.1 Back up the world before any seed switch.** Problem: finding (b)/N11 —
R, F9, `--viewpoint`, `--seed` switch the seed (clearing edits), and quit
overwrites `world.bwv`, destroying the previous world irrecoverably.
Fix: introduce a single rotating backup: before (i) the R key, (ii) applying a
viewpoint whose target seed differs from the current seed, (iii) startup with
`--seed` or `--viewpoint` when `world.bwv` exists with a different seed, and
(iv) any quit-save whose seed differs from the existing `world.bwv` seed, write
the current/existing world to `world.bak.bwv` first. Implement as a helper in
`src/world.rs` (e.g. `World::save_with_backup` or a `backup_if_seed_differs`
function) + wiring in `src/main.rs`. R is currently handled inside
`Game::key_pressed` (`src/game.rs:106-111`) — either intercept KeyR in
`main.rs` (like F5/F9) or have the game surface "seed changed" so the backup
runs; executor chooses, keeping respawn behavior identical. Same-seed viewpoint
apply must NOT back up and must keep edits. Files: `src/main.rs`, `src/world.rs`,
possibly `src/game.rs`.
Verify (scenario tests, temp paths): edits + R → backup holds old seed+edits,
game edit log empty; viewpoint apply different seed → backup created; same-seed
viewpoint → no backup, edits preserved; quit-save with differing seed → backup;
corrupt/missing world file → no backup, no crash.
Playtest (H): dig blocks, press R, quit, relaunch → new world; `world.bak.bwv`
exists with the old edits. Commit: `Back up the world before seed switches`.

**1.2 Reject invalid material ids in world files.** Problem: N6. Fix: in
`World::load`, accept `material < Material::ALL.len()` or `== AIR` only
(`src/world.rs:69`). Files: `src/world.rs`. Verify: file with material 200 →
Err; 29 → Ok; 255 (AIR) → Ok; round-trip test unchanged. Commit:
`Validate world-file material ids`.

**1.3 Placement guards.** Problem: N5 side-effects — placement can overwrite
bedrock or entomb the player. Fix: in the place handler (`src/main.rs:181-193`),
skip the edit when the target voxel is Bedrock (`voxels::is_bedrock`), and skip
when the target cell intersects the player's occupied column (feet..head at
`game.position`, radius `PLAYER_RADIUS`). Files: `src/main.rs`, maybe a small
`Game::can_place_at` helper in `src/game.rs`. Verify: unit tests — place into
bedrock → voxel unchanged; place into own column → rejected; place into normal
air → works. Commit: `Guard block placement against bedrock and self-entombment`.

Docs: append DECISIONS.md entry (backup-on-seed-switch policy). Change log in
`docs/design/phase-6-persistence.md`.

### Step 2 — Sea-level-aware surface rules (the unified model)

**2.1 One surface-rule decision point.** Problem: findings (a)/N4/(f) — surface
materials are decided by an ad-hoc stack with no sea-level input. Fix (guarded
refactor): extract `fill_column`'s material decision into a single
`surface_rule(column, height) -> (surface_material, soil_material)` (plus a
`sandy` flag) in `src/terrain/voxels.rs` that is sea-level-aware:
- submerged non-rock columns (`height < SEA_LEVEL`) → **Sand surface + Sand
  subsoil** (ocean floor per GEN_NOTES §2 "sand→stone"; gravel patches deferred);
- beach band `[SEA_LEVEL-3, SEA_LEVEL+2]` unchanged (Sand);
- desert unchanged (Sand); rock/snow unchanged; grass/dirt unchanged.
Keep `classify`/`Biome` as-is (ocean stays a derived band, per GEN_NOTES §2's
"Ocean (derived)" framing) — do NOT add a Biome variant in this pass.
Files: `src/terrain/voxels.rs`.
Verify: golden dry-chunk hashes from 0.2 **unchanged**; new tests — no
GrassTop/Snow voxel at `y ≤ SEA_LEVEL` anywhere in 3×3 generated chunks at
seed 42; every submerged non-rock column surface is Sand; determinism tests
green; worker benchmark re-measured (must stay ≤ 110 ms).
Playtest (H): ocean floors read as sand; dry land unchanged. Commit:
`Make surface rules sea-level aware (sandy ocean floors)`.

**2.2 No trees below sea level or on beaches.** Problem: finding (a) expansion 2.
Fix: `stamp_trees` (`src/terrain/trees.rs:32-35`) skips columns with
`height < SEA_LEVEL + 3` — i.e. no trees on submerged columns and none in the
beach band (GEN_NOTES beach row "none"). Keep stamping order (before water fill)
— now harmless. Files: `src/terrain/trees.rs`.
Verify: scan seed 42 ocean-area chunks → no Log/Leaves material at
`y ≤ SEA_LEVEL`; no tree voxels in beach-band columns; existing border-tree
test still passes (if its trunk coordinate falls in the new exclusion band, pick
an equivalent dry, above-band coordinate and update the test — document it).
Commit: `Keep trees out of oceans and beach bands`.

**2.3 Voxel-aware vegetation.** Problem: N4 (+ underwater/desert plants). Fix:
`add_vegetation` (`src/terrain/voxel_mesh.rs:462-486`) places a plant only when
the **actual voxel state** allows it: the column's topmost solid is GrassTop, the
cell above is AIR, and that y is `> SEA_LEVEL`. Species choice keeps the existing
moisture/meadow rules from `column_at`; plant base uses the real surface y (not
`column.height`). The chunk's voxels are available (3×3 generated first by
`build_terrain_faces`). Files: `src/terrain/voxel_mesh.rs`, possibly
`src/terrain/mesh.rs` (pass the real ground y).
Verify: scenario tests — dig a grass column → no plant quads above it; place a
block on grass → no plant; desert column → no plants (Sand surface); ocean-floor
column → no plants; a dry meadow chunk still contains plants (count > 0);
existing mesher tests green. Commit: `Gate vegetation on voxel state`.

**2.4 Histogram probes.** Problem: N8 — weak biome test. Fix: strengthen
`biome_histogram` (`src/terrain.rs:382-403`): print fractions, assert loose
ranges (e.g. each biome > 1%, none > 70% — executor sets bounds from measured
values with headroom), and add an ocean-fraction probe (columns with
`height < SEA_LEVEL` ≈ 26.5% ±5%). Files: `src/terrain.rs` tests. Verify: green.
Commit: `Strengthen biome and ocean-fraction probes`.

Docs: record the ocean-floor rule in DECISIONS.md; change log in
`docs/design/phase-3-sea-level-water.md` (beach/ocean-floor behavior).

### Step 3 — Player physics integrity (scenario-driven)

Risk note: this is the highest-risk step. Fallback if 3.2 proves too entangled:
ship 3.1 (floor query — fixes the teleport) + 3.3 (water exit) and escalate
full AABB collision as a follow-up with the scenario tests as the spec.

**3.1 Support-below-feet floor query.** Problem: N1 — walking floor uses the
column TOP (`src/game.rs:204`, via `ground_surface`), teleporting players to the
surface underground. Fix: add `Terrain::walk_support(x, z, feet_y)` — the top of
the highest solid whose top is `≤ feet_y + MAX_STEP_HEIGHT` (so 1-block steps
lift, ceilings/overhangs above the head are excluded) — and use it for the
walking floor clamp. Keep `ground_surface`/`column_surface` semantics unchanged
for spawn (`src/game.rs:48, 90, 108`) and anything else. Files: `src/terrain.rs`,
`src/game.rs`.
Verify (scenario tests on crafted voxel worlds, cleared-chunk pattern from
`src/terrain/voxel_mesh.rs:495-506`): player in a carved tunnel rests on the
tunnel floor (no teleport); standing on flat ground unchanged; under a 1-block
overhang unchanged; falling from a ledge lands on the ground below. Commit:
`Floor walking physics to the support below the feet`.

**3.2 Voxel-aware horizontal collision.** Problem: N1 — `can_occupy` blocks
caves/overhangs because it compares column tops. Fix: `can_occupy`
(`src/game.rs:227-236`) checks solid voxels intersecting the destination AABB
(radius `PLAYER_RADIUS`, feet..feet+EYE_HEIGHT+small margin); block unless the
blocking cell's top `≤ feet + MAX_STEP_HEIGHT` (preserves 1-block auto-step via
the 3.1 floor lift); cells above the head (overhangs) never block; liquids never
block. Files: `src/game.rs`, possibly a `Terrain::solid_in_aabb` helper.
Verify: walk into a cave entrance ✓; walk under a 1-block overhang ✓; a
2-block wall blocks ✓; a 1-block step auto-climbs ✓; water pass-through ✓;
existing flight tests (`src/game.rs:320-333`) unchanged. Commit:
`Collide walking against voxel bodies, not column tops`.

**3.3 Exit water onto land.** Problem: N2 — shore is impassable. Fix: make a
swimming player able to climb onto beach-band land (heights up to SEA_LEVEL+2):
water-aware step allowance (e.g. a larger `MAX_STEP_HEIGHT` while `in_water`)
and/or buoyancy that brings feet to the waterline so the 3.1/3.2 step logic can
lift onto the beach. Executor chooses the minimal mechanism; any new constant is
recorded in DECISIONS.md. Files: `src/game.rs`.
Verify (headless scenario): build a pool (water at `y ≤ SEA_LEVEL`) beside a
beach column of height +2; simulate holding Space + W toward the beach; assert
the player ends standing on the beach (feet at beach top). Sanity: a 4+-block
cliff beside deep water remains unclimbable. Commit: `Let swimmers climb out onto beaches`.
Playtest (H): swim to shore, climb out; swim in ocean; enter/exit shallows.

**3.4 Swim invariants.** Problem: (g) unvalidated constants. Fix: add invariant
tests only (no constant changes): swim-up rate bounded by SWIM_VELOCITY; sink
clamped at SINK_SPEED; never sinks through the floor; bobbing at the surface is
stable over 100 simulated seconds. Files: `src/game.rs` tests. Commit:
`Add swim-physics invariant tests`.

### Step 4 — Render the block highlight (N3)

Problem: highlight state is tracked every frame but never drawn; PRODUCT.md and
QA.md promise it. Fix: draw the targeted-block outline when
`game.highlight.active`: a small dedicated pipeline (line-list wireframe, or a
slightly inflated darkened cube — executor chooses; line topology preferred for
the classic look), per-frame vertex buffer from `highlight.position`, depth
tested, no shadow participation. Files: `src/render.rs` (+ minimal WGSL if a new
shader entry is needed).
Verify: naga validation test for any new/changed WGSL (extend
`src/render.rs:1003-1019` shader_tests); unit test: active highlight → draw call
with > 0 vertices; inactive → skipped (expose a countable seam, e.g. a method
returning the vertex count or a flag read in a headless draw-prep function).
Playtest (H): outline tracks the targeted block; visible by day, night, and
underwater; no z-fighting flicker. Commit: `Render the targeted-block highlight`.

### Step 5 — Light integration

**5.1 Particles get real light.** Problem: finding (d) — `FULL_SKY` at
`src/render.rs:849`. Fix: add `Terrain::light_probe(wx, wy, wz) -> u8` that
builds a `WindowLight` over the five chunks around the point (main-thread cache;
breaks only happen within raycast reach where chunks are generated) and returns
`light_at`; particle vertices use it instead of `FULL_SKY`. One-shot cost per
break (~15 ms): measure and record; if it proves unacceptable, fall back to a
column-depth skylight approximation — hard requirement either way: **particles
underground must be dark, particles at the surface full-lit, particles near a
torch lit**. Files: `src/terrain/light.rs` (probe), `src/render.rs` (particles).
Verify: unit tests — probe FULL_SKY at surface; 0 deep underground; attenuated
underwater (water columns); lit near a torch; particle vertex light equals probe.
Commit: `Light break particles from the voxel light field`.

**5.2 Torch at chunk border regression test.** Problem: checklist item must be
proven, not assumed. Fix: test that a torch placed at a chunk edge lights cells
in the adjacent chunk through the mesher window (extend `src/terrain/light.rs`
tests with a boundary torch, or an integration test through `build_terrain_faces`
vertex light). Files: `src/terrain/light.rs` tests. Verify: green. Commit:
`Test torch light across chunk borders`.

**5.3 Document light seams; defer the 3×3 window.** Problem: finding (c). Fix
(docs only): in `docs/ARCHITECTURE.md` invariants + `docs/design/phase-4-caves-light.md`
change log, state precisely which cases truncate (source ≥ 2 chunks away;
diagonal-corner routing) and that torch light is border-safe; note the revisit
criteria for a 3×3 light window (mesher optimization landing AND measured budget
headroom — currently 105.4/110 ms). Also note the `light_at` out-of-window
FULL_SKY fallback as a known trap for future callers. Files: docs. Commit:
`Document light-window limits and deferral`.

Playtest (H): break a block underground → particles dark; torch at a chunk
border → light crosses without a seam; note remaining cave seams as known v1.

### Step 6 — Raycast and placement correctness

**6.1 Face normals from the crossed axis.** Problem: N5. Fix: in `Game::raycast`
(`src/game.rs:258-299`), derive the normal from the axis the ray crossed between
the previous and current sample block (compare block coords of successive
samples; the differing axis + direction is the normal) instead of the
fractional-position heuristic. Files: `src/game.rs`.
Verify: unit tests — rays from north/south/east/west/top/bottom offsets onto a
single block return the correct face normal; diagonal approaches return a
sane single-axis normal. Commit: `Derive raycast face normals from the crossed axis`.

**6.2 Placement uses the corrected normal.** Verify: place from a side hit lands
in the adjacent cell, never the hit cell; combined with 1.3 guards. Files:
`src/main.rs` (only if wiring changes). Commit: `Place blocks against the corrected face`.

Playtest (H): build a small structure precisely; no misplaced blocks at corners.

### Step 7 — Robustness odds and ends

**7.1 Bound torch bookkeeping.** Problem: N7. Fix: dedupe torch entries in
`ChunkVoxels::set` (`src/terrain/voxels.rs:77-79`, skip if the position is
already recorded) or prune stale/duplicate entries during light compute. Files:
`src/terrain/voxels.rs`. Verify: place/break the same torch 100× → `torches()`
length bounded; light tests unchanged. Commit: `Bound torch bookkeeping`.

**7.2 Water removal decision (N10).** Default: **document only** — add the
limitation to DECISIONS.md and README known-limitations; implementing
water-breaking changes raycast/placement semantics and is an owner call. If the
owner later wants it, it is a follow-up phase. Files: docs. Commit:
`Document static-water removal limitation`.

### Step 8 — Measurement proxies and the material_map tool

**8.1 Tree-density probe.** Problem: (g). Fix: test counting trunk voxels per
biome over dry land at seed 42 (e.g. logs per 100×100 area split by
`column_at` biome), printed + loose ranges (bounds from measured values with
headroom; expect a drop vs pre-Step-2.2 because submerged trees are gone).
Files: `src/terrain.rs` or `src/terrain/trees.rs` tests. Commit:
`Probe tree densities per biome`.

**8.2 AO distribution probe.** Problem: (g). Fix: mesher test histogramming AO
values over real terrain chunks (fraction of vertices with ao < 3, mean ao),
printed + loose range; the darkness formula (`src/terrain.wgsl:181`) stays —
its look is a playtest item. Files: `src/terrain/voxel_mesh.rs` tests. Commit:
`Probe ambient-occlusion distribution`.

**8.3 Held-icon bounds test.** Problem: (g). Fix: unit test on `held_vertices`
(`src/render.rs:961-979`, pure function): all corners within NDC [-1, 1] for
aspects 1.0, 16:9, 21:9; icon stays in the lower-right quadrant. Files:
`src/render.rs` tests. Commit: `Test held-icon screen bounds`.

**8.4 Extend the material_map example.** Problem: the owner's comparison tool
shows only Ground colors — no biomes, no water. Fix: color by biome, ocean blue
for columns below sea level, beach sand band; keep CLI compatible. Verify: the
example compiles and runs headlessly (`cargo run --release --example
material_map -- 42 0 0 256 out.png` exits 0 and writes a PNG). Files:
`examples/material_map.rs`. Commit: `Show biomes and ocean in material_map`.

### Step 9 — Docs reconciliation

One commit per doc group. Rules: approved docs change only via appended change
log (`docs/PROCESS.md:109-113`); new decisions appended to `docs/DECISIONS.md`.

- **ROADMAP.md**: replace the 100 ms citations (`:96, 151-153`) with a pointer
  to `docs/TECHNICAL.md` as the single source of budgets; mark phases 0–7
  complete; refresh the "Current state" section (it predates the rebuild).
- **ARCHITECTURE.md**: add `terrain/light.rs` to the module map; update data flow
  (mesh-time light over the 5-chunk window, water/plants buffers, particles,
  held icon, backup-on-seed-switch); replace "Target evolution" with current
  state + the Deferred list; write **ADR #1** (mesh-time light derivation, from
  the phase-4 design) and **ADR #2** (edit-log persistence format, from the
  phase-6 design) and index them.
- **GEN_NOTES.md**: fix §6 "SEA_LEVEL ≈ 24" → 0 (`:96`); reconcile the §6 ore
  size table with implemented `ORE_TABLE` radii (record implemented diameters:
  coal Ø6–10, iron Ø4–8, gold Ø4–6, lapis Ø2–6, diamond Ø2–4); §7 bedrock →
  unbreakable per DECISIONS #5; change-log entry.
- **PRODUCT.md**: append a revision note updating "What the game is today"
  (`:24-33`) to the consolidated state (and note the highlight is now real).
- **QA.md**: move "Integration" from planned to present; list the new scenario
  test names; keep the one-filter-per-nocapture rule.
- **DECISIONS.md**: append this plan's decisions (backup-on-seed-switch,
  ocean-floor rule, tree/beach exclusion, voxel-gated vegetation, highlight
  implementation, water-removal deferral, light-window deferral).
- **Stale root docs**: add a one-line `Status: HISTORICAL (pre-rebuild)` note to
  the top of `FOUNDATION_REVIEW.md`, `REFACTORING.md`, `VISUAL_DIRECTION.md`,
  `SHADOWS.md` (verify SHADOWS.md numbers still match code — near split 40 +
  blend half-width 8 = 32..48 ✓). **Do not touch `SPEC_SHEET.md`** (untracked —
  flag for the owner in the final summary).
- **README.md**: update the walking description after Step 3 (auto-step, water
  exit, cave walking); add known limitations (light seams at distant sources,
  static water, no water removal, torches solid).

Commit sketch: `Reconcile docs with the consolidated build` (or split per group).

### Step 10 — Final verification and stop

1. Run the full gate set (§Playtest-ready 1–6); record perf numbers.
2. Execute the §6 integration scenario checklist headlessly (each item maps to
   a named test — ensure all exist and are green).
3. Append the change log below; STOP. Hand over to the product owner with §7.

---

## 5. Autonomous vs playtest-gate items

| Item | Autonomous verification | Playtest gate (human eyes) |
| --- | --- | --- |
| 1.1 backup | scenario tests (temp paths) | world.bak.bwv exists after R + quit |
| 1.2/1.3 world/placement guards | unit tests | placement feels correct |
| 2.1 ocean floors | golden hashes + submerged-material assertions | ocean reads as sand; dry land unchanged |
| 2.2 trees | voxel scans (no logs ≤ SEA_LEVEL) | no drowned trees visible while swimming |
| 2.3 vegetation | scenario tests (no plants over digs/desert/ocean) | meadows still look meadowed |
| 3.1/3.2 physics | scenario tests (cave, overhang, wall, step) | walking in caves feels right |
| 3.3 water exit | headless climb-out scenario | swimming/climbing feels right |
| 4 highlight | naga validation + vertex-count tests | outline tracks block, no flicker |
| 5.1 particle light | probe unit tests | particles dark in caves, lit near torches |
| 5.2 torch border | light test | no seam at the border visually |
| 5.3 seams | docs | owner accepts known v1 limits |
| 6 raycast | normal unit tests | building feels precise |
| 7.1 torches | bounded-growth test | — |
| 8.x probes | printed histograms + loose ranges | biome balance, tree density, AO look, icon proportions, swim feel |
| 9 docs | — | owner reviews DECISIONS/ADR wording |

Feel-tuning items reserved for the owner: swim constants, AO darkness, held-icon
proportions, tree/desert/mountain balance, ocean-floor material look, water
alpha, whether mountains-at-55.7% is too dominant.

---

## 6. Final integration-scenario checklist (headless; each must map to a test)

1. **Swim in ocean**: spawn/fall into a flooded column → in-water physics engages,
   sink clamped, swim-up works, climb-out onto a beach-band column succeeds (3.3).
2. **Torch at chunk border**: torch at a chunk edge lights adjacent-chunk cells
   through the mesher window (5.2).
3. **Viewpoint + world interaction**: same-seed viewpoint keeps edits; different
   seed backs up first; quit after a viewpoint load persists the visible world (1.1).
4. **Persistence round-trip**: dig/place → save → load → edits identical; invalid
   material ids rejected (1.2 + existing world tests).
5. **Particles in a cave**: break underground → particle light is dark; at the
   surface → full; near a torch → lit (5.1).
6. **Held icon over water**: select water; icon draws within NDC bounds for all
   aspects (8.3); visually owner-checked.
7. **Walk in a cave**: floor stays at cave level; horizontal movement works
   inside; 2-block walls block; 1-block steps climb (3.1/3.2).
8. **Ocean floor composition**: no GrassTop/leaves/logs at or below sea level;
   submerged surfaces are Sand (2.1/2.2).
9. **Vegetation vs edits**: no plants over dug holes, inside placed blocks, in
   deserts, or underwater; dry meadows keep plants (2.3).
10. **Golden drift**: dry-chunk hashes unchanged (0.2).

---

## 7. Product-owner playtest checklist (post-handover)

- Ocean: swim — sand floor, no trees/plants, beaches, climb-out, underwater view.
- Caves: walk in with torches; darkness; dim particles; corner AO; known seams
  acceptable?
- Highlight: outline tracks the targeted block in all conditions.
- Editing: place/break precision (especially corners), bedrock safe, boundary
  edits seamless.
- Persistence: dig → quit → relaunch; R → `world.bak.bwv` recovery story.
- Held icon: proportions across window shapes; all 10 materials; over water.
- Biomes: desert plantless; taiga/forest density; mountains dominance (55.7%);
  ocean fraction; `material_map` PNGs at a few seeds.
- Feel: swim constants, AO darkness, water alpha, streaming smoothness,
  boundary-crossing hitch (observe with `--profile`).
- Night: darkness, stars, moon; torches read as light sources.

---

## Deferred (explicitly out of scope for this plan)

- **3×3 light window** (finding c fix): deferred — perf margin ~4.6 ms; revisit
  when the mesher is optimized and budget headroom exists (5.3 revisit criteria).
- **Staged generation pipeline** (base → biome → surface → decorations,
  ARCHITECTURE "target evolution"): Step 2.1's single surface-rule function meets
  the consolidation goal; the full pipeline is a follow-up refactor if needed.
- **Biome::Ocean enum variant / biome rebalancing**: histogram probes surface the
  skew (N8); rebalancing is generation tuning → owner playtest decision.
- **Water removal / flowing water**: N10 documented; flow simulation is out of
  scope per PRODUCT.md/DECISIONS #3.
- **Water surface lowering (y+0.9) and motion**: GEN_NOTES §4 / phase-7 S4 —
  deferred polish, owner-gated.
- **Plant voxelization**: would make the `is_solid_id` Plant-solid trap real;
  revisit only with a design doc.
- **Audio, mining times, mobs**: out of scope per PRODUCT.md/DECISIONS.
- **`SPEC_SHEET.md`**: untracked stale file — owner decides (delete or rewrite);
  executor must not touch it.
- **Periodic autosave**: save-on-quit is DECISIONS #7; backup-on-seed-switch
  (1.1) mitigates the worst loss paths; autosave is an owner decision.

## Change log

- Dec 2026: plan written from a fresh full-codebase audit (all source, shaders,
  docs read; build/test/perf/histograms measured — see §2). Findings (a)–(g)
  verified with refinements; new findings N1–N12; 10 work steps defined.
  Executor appends measured numbers per step here.
- Dec 2026 (Step 0.1): baseline re-measured, all §2 numbers reproduced.
  `cargo build --release` warning-free (only the exempt `block` future-incompat
  notice). `cargo test --release`: 73 passed, 0 failed, 1 ignored (1.2 s).
  Worker perf (`profile_worker -- --ignored --nocapture`, standalone runs):
  persistent cache 104.6 / 105.7 / 106.1 ms/chunk (median 105.7; budget 110 ms,
  margin ~4.3 ms); fresh-per-request 236.7–241.3 ms/chunk; ratio 2.24–2.28×.
  First run read 111.4 ms under a transient load spike (unrelated builds on the
  machine); sustained runs match the 105.4 baseline. Biome histogram, seed 42,
  40k columns: plains 4563 (11.4%), forest 4183 (10.5%), taiga 7614 (19.0%),
  desert 1357 (3.39%), mountains 22283 (55.7%) — identical to §2. Ocean fraction
  re-measured over 360k columns (−300..300): 25.97% below Y 0 (GEN_NOTES logged
  ~26.5% over its own sample window). Cave porosity over chunks (0..2)²: 7.83%
  (§2 logged ~7.9%). No behavior changes; docs-only commit.
- Dec 2026 (Steps 2 and 5 re-measures, recorded together): after Steps 2.1–2.4
  (sea-level surface rules, tree/beach exclusion, voxel-gated vegetation,
  histogram probes) the worker benchmark read 107.8 ms/chunk persistent — within
  the 110 ms budget (also recorded in the phase-3 doc). Steps 3–4 touch no
  generation/meshing, so no re-measure was due. After Step 5 (break particles
  lit via a one-shot `light_probe` — mesher unchanged; torch-border light test),
  two sustained runs read 101.2 / 104.1 ms/chunk persistent and 231.2 / 234.1
  ms/chunk fresh-per-request; ratio 2.25–2.28×. Budget 110 ms, margin ~5.9–8.8 ms.
  Golden dry-chunk hashes unchanged through Steps 1–5 (guard test green in every
  full-suite run). Test suite: 116 passed, 0 failed, 1 ignored.
- Dec 2026 (Steps 6–8): Step 6.1 replaced the raycast fractional-position normal
  heuristic with the crossed-axis face normal (diagonal approaches yield a sane
  single-axis normal; 8 tests). Step 6.2 confirmed the main.rs `hit + normal`
  placement wiring needs no change (scenario test locks it in). Step 7.1 bounded
  torch bookkeeping (dedupe-on-place, remove-on-break; worker re-measured
  104.0 ms/chunk). Step 7.2 documented static-water removal (DECISIONS #16).
  Step 8 added the measurement proxies: tree density per biome (plains 4.8,
  forest 33.1, taiga 17.4 logs/100×100; desert/mountains 0), AO distribution
  (fraction ao<3 = 0.764, mean 1.394 over 3.38M verts), held-icon NDC bounds, and
  the biome/ocean `material_map` example. No generation/meshing regressions;
  golden dry hashes unchanged.
- Dec 2026 (Step 9 — docs reconciliation): 7 doc-group commits. ROADMAP 100 ms
  citations point at TECHNICAL.md, phases 0–7 marked complete, Current state
  refreshed; ARCHITECTURE light.rs in module map, data flow updated, Target
  evolution → Current state + Deferred, ADR #1 (mesh-time light) and #2
  (edit-log persistence) written and indexed; GEN_NOTES §6 sea level fixed to 0
  and ore table reconciled with ORE_TABLE diameters, §7 bedrock unbreakable;
  PRODUCT "what the game is today" refreshed + change log; QA Integration moved
  to present with the §6 scenario-test mapping; DECISIONS #17 (highlight
  wireframe) and #18 (light-window deferral) appended; FOUNDATION_REVIEW /
  REFACTORING / VISUAL_DIRECTION / SHADOWS marked HISTORICAL (SHADOWS numbers
  re-verified against shadows.rs — still match); README walking description and
  known limitations updated. SPEC_SHEET.md untouched (untracked, flagged for the
  owner).
- Dec 2026 (Step 10 — final verification, STOP at playtest-ready): full gate set
  green. `cargo build --release` warning-free for our crates (only the exempt
  `block` future-incompat notice). `cargo test --release`: **130 passed, 0 failed,
  1 ignored**. Determinism (same-seed voxel/height tests) green. Golden dry-chunk
  hashes unchanged through Step 7: chunk (0,1) `0x1efcdb3b90ab489b`, chunk (1,1)
  `0x2348c4b0929c2357` (ocean-chunk prints drift after 2.1 from the intentional
  tree/vegetation removal — unguarded, expected). §6 integration checklist: all
  10 items map to named green tests (QA.md); the one gap — item 1's fall-into-water
  transition — is now covered by `falling_into_water_engages_swim_physics`.
  Worker perf (`profile_worker -- --ignored --nocapture`, standalone): clean
  sustained runs **101.7 / 102.2 ms/chunk** persistent (fresh-per-request
  231.8–246.4 ms/chunk; ratio 2.28–2.41×) — budget 110 ms, margin ~7.8–8.3 ms.
  Under heavy external load (unrelated webpack builds, load avg 10–13) single runs
  spiked to 111.6–126.4 ms — measurement artifacts, the same pattern as the
  baseline's documented 111.4 outlier; sustained clean runs are the record.
  **STOP: the build is playtest-ready (items 1–6 of §Playtest-ready). Item 7
  (GUI smoke launch) is the orchestrator/product-owner task. Handed over with §7.**

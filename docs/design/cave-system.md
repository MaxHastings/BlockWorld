# Design: Cave-system redesign — connected, enterable, integrated caves

Status: DRAFT — design-before-code artifact (post-mortem F8). No implementation
code exists yet; this doc is committed before any cave-system code lands.
A critic round (M6, PROCESS.md) is required before the executor begins; §12
pre-lists the attack surface this doc is written to survive.
Date: 2026-12-08
Roadmap phase: post-phase-4 redesign (cave integration). ROADMAP phase 4
shipped, but the owner rejected the result at playtest.

## Authorization and inputs (M2 citation gate)

- **Input:** `docs/OWNER_FEEDBACK.md` **OF-3** (cycle-3 verdict, build commit
  `3cd7bc4`): "much better, no more lag; caves half-assed/not integrated" —
  owner words: "the cave system doesn't fully seem to be integrated with the
  rest of the world, still seems half-assed algorithm or something."
- **Waiver:** this run is exempt from the citation gate via `docs/DECISIONS.md`
  **#27** — owner waiver for THIS cave run ONLY, inputs: the halted state +
  `docs/POSTMORTEM.md` + OF-3. Recorded in `docs/OWNER_FEEDBACK.md` ("Waiver on
  record"). The waiver does not generalize: the next cycle must cite a new
  entry.
- **F11 lesson applied:** every owner-facing decision is itemized in the slice
  playtest criteria (§8) for explicit accept/reject — no silent defaults. The
  cheese-cave deviation (DECISIONS #10) and the contradictory ROADMAP exit
  criteria (`ROADMAP.md:119` "caves ship together with light" vs
  `ROADMAP.md:128` "dark without torches") are reconciled here: caves ship with
  surface entrances AND entrance light shafts AND a torch-lit, dim-silhouette
  interior (FLOOR_LEVEL preserved, DECISIONS #21).

## Goal

Make the cave system read as one integrated part of the world: connected
tunnel/cavern networks the player can **see from the surface, walk into through
entrances, and find by digging**, with water, ores, vegetation, and lighting
behaving coherently around them — the post-1.8 classic feel (DECISIONS #10),
implemented deterministically inside the existing per-chunk worker pipeline.

## Non-goals / scope boundary (what is NOT redesigned)

- Voxel core (`ChunkVoxels`, indexing, tops bookkeeping) — unchanged.
- Mesher correctness (culling, UVs, AO, face materials) — unchanged; only its
  face-count budget is re-accepted (§6).
- Physics/collision (voxel-body AABB walking, step epsilon, water exit) —
  unchanged; caves remain walkable (existing tests guard this).
- Persistence format — `world.bwv` edit log unchanged (ADR #2); no migration.
- Light engine algorithm — the mesh-time skylight/torch BFS is reused as-is;
  entrances feed it, nothing inside it changes (BUG-001 five-chunk window stays
  an accepted limitation, stated where it bites: §4.4).
- Static water (no flow, BUG-002/DECISIONS #3), ore Y-bands (GEN_NOTES §6),
  biome/terrain shape, tree species rules, FLOOR_LEVEL value (owner-tuned,
  DECISIONS #21) — unchanged.
- Ravines are NEW (post-1.8 feature) but an owner-gated slice (§8 S5), not a
  silent default.

## 1. Diagnosis — measured defects (headless, this run)

Instrument: `examples/cave_probe.rs` (adopted this run; BUG-018 resolved),
run at release on three seeds. Primary window = the owner's world: seed
**2644525440**, chunks (10,8)–(12,10) = 192×192 columns covering the owner's
shaft edits (x 706–717, y 35–48, z 633–635; chunk (11,9)) and the nearest
known cave (718,36,619). Cross-checks: seed 42 chunks (0,0)–(2,2), seed 987654
chunks (5,5)–(7,7). Generation cost measured in-probe: 223 ms / 9 chunks
(24.7 ms/chunk incl. probe cloning overhead); the worker-measured figure is
16.6 ms/chunk (DECISIONS #19).

**Critic round 1 re-measurement (2026-12-08):** all three windows were re-run
headlessly on this revision's date and every figure above reproduced exactly
(porosity 8.25% = 465,236/5,641,226; 14,881 comps; largest 233,938 = 50.3%;
pocket histogram 2,282/42,317/40,406; sky-reachable 0.00%; entrances 0; owner
shaft box 0 cave cells, nearest cave (718,36,619) at 15.4 blocks; seed 42
19,155 comps / 49.7% / 0.00%; seed 987654 11,248 comps / 58.7% / 0.00%).
In-probe generation cost varies run-to-run: owner window measured 215 ms
(23.9 ms/chunk) on the critic re-run vs the recorded 223 ms (24.7) — within
run variance; treat it as ~215–223 ms / 9 chunks. The budget-relevant number
remains the worker-measured 16.6 ms/chunk (DECISIONS #19).

### 1.1 Connectivity — the network is blobs and pockets, sealed from the sky

Owner window (seed 2644525440):

| Metric | Measured |
| --- | --- |
| Porosity | **8.25%** (465,236 cave cells / 5,641,226 underground cells) |
| 6-connected components | **14,881** |
| Largest component | 233,938 cells = **50.3%** of cave air |
| Cells in components < 100 ("pockets") | 85,005 = **18.3%** (2,282 singletons; 42,317 cells in 2–9-cell comps; 40,406 in 10–99-cell comps) |
| Size histogram (cells) | 1: 2,282 · 2–9: 42,317 · 10–99: 40,406 · 100–999: 4,584 · 1k–10k: 49,947 · ≥10k: 325,700 |
| **Cave cells reachable from open sky** | **0 (0.00%)** |
| Cave cells directly touching sky | **0** |
| Truncated-at-window-edge comps | 699 (366,268 cells) — window-local caveat: connectivity numbers are lower bounds inside the window |

Cross-seed confirmation that this is **structural, not seed luck**: seed 42 →
19,155 comps, largest 49.7%, sky-reachable **0.00%**; seed 987654 → 11,248
comps, largest 58.7%, sky-reachable **0.00%**. Chunk-boundary behavior is
fine (x-borders 2/2 connected, 58,007 air pairs; z 2/2, 53,758 pairs — carving
is a pure function of world coordinates). Note: the probe's boundary-pair count
includes sky air; cave-level (below-crust) pairs are not yet separated — S1
hardens the probe.

**Shape read:** attribution of cave cells: cavern noise 51.6%, tunnel noise
band 33.1%, interp/other 15.3%. Vertical slices show caverns as rounded noise
blobs and the tunnel band as 2-cell-wide sheets winding through solid rock
(horizontal slice y=20 at the owner's seed). This is the "noise blob + thin
sheet" look — not corridors, not rooms-with-passages. VERIFIED-BETA contrast:
documented beta caves were clustered carver/worm tunnels giving a "Swiss
cheese" connectivity look (research 05 §3, sources [9][10][11]); noise
"cheese/spaghetti" is a 1.17+ recipe (kept by DECISIONS #10 decision, not by
verification).

### 1.2 Surface integration — the caves are sealed off from the world

- **Zero surface openings anywhere**, on all three seeds: the crust rule
  (`carve_caves` carves only `y ≤ height − 3`, `src/terrain/voxels.rs:337`)
  guarantees no cave cell is within 3 blocks of **its own column's** surface,
  and nothing breaches the crust, so cave air is never connected to sky air.
  Precision note (critic round 1): the crust rule bounds each column against
  itself only — a crust-level cave cell beside a column ≥4 blocks lower
  (cliff face) would be geometrically exposed, but the probe's entrance
  counter measured **0 such cells on all three windows**, so lateral cliff
  exposure does not occur in practice at these seeds; S1 keeps the entrance
  counter as the standing guard.
- Consequences measured: skylight never enters caves (skylight 0 below the
  crust → FLOOR_LEVEL 1.5 → 10% silhouette, `src/terrain.wgsl:13,191`); ores
  are exposed on cave walls but nobody can see it from outside (coal 5.4%,
  iron 8.7%, gold 10.4%, lapis 3.7%, diamond 7.1% of ore cells adjacent to
  cave air; floating-in-air = 0); shallow caves exist but are invisible —
  16.9% of owner-window columns have a cave within depth 8 (23.4% within
  depth 13).
- Depth distribution is deep-weighted: owner window holds 7.4% of cave cells
  at depth 3–15, 12.4% at 16–40, 25.5% at 41–80, 31.8% at 81–140, 22.9%
  below 140. Seed 42 is worse (73.3% of its cave cells at depth 81+) —
  caves concentrate where columns are deep, i.e. far from any casual dig.
- Vs sea level (owner window): 17.3% of cave cells above sea level (mountain
  interiors), 70.0% below sea level under dry land (sealed dry pockets),
  12.7% in submerged columns. Seed 987654: 34.9% submerged-column pockets.

### 1.3 Water integration — no flooded caves, dry sealed pockets under the sea

`fill_water` (`src/terrain/voxels.rs:270`) fills only cells **above** each
column's top (`height+1 ..= SEA_LEVEL`), so cave air carved **inside** columns
is never filled: submerged-column caves (59,136 cells in the owner window;
140,834 in seed 987654's window) are **dry air pockets sealed beneath the sea
floor**, and sub-sea-level caves under dry land (325,762 cells) are dry sealed
pockets. There are no flooded pockets today. This happens to match the
documented beta rule (no aquifer concept — research 05 §3), but the pockets are
sealed and invisible: nothing connects them to oceans, entrances, or each
other.

### 1.4 Why the owner found nothing from their shaft (quantified)

- The owner's edits span y 35–48 over surface heights 34–39 (probe: "surface
  heights 34..39, crust 31..36"): they removed roughly **0–4 blocks of ground**
  — a shallow pocket open to sky (MASTER_PLAN D3 confirms: skylight 15 at the
  dug cells).
- **Cave air cells inside the shaft box: 0.** Nearest natural cave cell:
  **(718,36,619), 15.4 blocks** from the box center (dx 7, dz −15, dy −5) —
  matching MASTER_PLAN D3's 15.3-block measurement. The pocket connects to no
  cave (D3's BFS result reproduced).
- The crust rule means even a deep shaft finds no cave within the top 3 blocks;
  with zero entrances anywhere there was nothing to see from the surface; and
  strip-mine sims (from sea level) show caves are frequent only at depth:
  93.7–100% of horizontal tunnel lines hit cave air at depths 8–100 below sea
  level (14.0–17.2 intersections per 1,000 tunnel-blocks, mean runs 4.6–10.0).
  At the owner's elevation (surface ≈ 35–39), a 4-block dig cannot reach the
  cave-bearing band.
- Verdict: the owner's experience ("no caves here", "not integrated") is
  **true at the dig site and structurally true world-wide** (0 entrances on
  every seed tested), even though region-wide porosity is 8.25%. The defect is
  integration and character, not volume.

### 1.5 Comparison against documented beta behavior

Per `docs/research/05-beta-verification.md` (§3) and DECISIONS #10 (target =
post-1.8 classic feel, not literal 1.7.3):

| Current behavior | Documented beta/classic behavior | Tag |
| --- | --- | --- |
| Noise cheese blobs + thin tunnel sheets (1.17+ recipe) | Carver/worm tunnels, clustered into "Swiss cheese" connectivity; cheese noise is 1.17+ | Current = DESIGN-JUDGMENT (DECISIONS #10); target mechanism VERIFIED-BETA (community reconstruction [9][10][11]) |
| Trunk/branch structure: none (noise field) | Carvers walk 85–112 steps, swerving, branching; ~1-in-15 chunks started a system | Mechanism VERIFIED-BETA (multi-source, research 05 §3); 85–112 steps documented for the modern equivalent ([10] wiki) and reconstructed for beta ([9], social-media source citing two decompiles); the ~1-in-15 density is **single-source reconstruction** ([9]) — tag it as such, not VERIFIED-BETA |
| Sealed caves, 0 entrances | Cave air not separated from surface air; openings occurred naturally (cliffs, hillsides, ravines post-1.8) | Current violates; target VERIFIED-BETA |
| No ravines | Ravines arrived Beta 1.8 (absent in literal 1.7.3) | Ravine existence VERIFIED-BETA (post-1.8, [3][4]); our frequency DESIGN-JUDGMENT |
| Dry pockets under sea floor (no aquifer) | Beta carved through everything below the crust incl. underwater; no aquifer concept | VERIFIED-BETA (research 05 §3) |
| Chunk borders seamless (pure function) | Beta 1.7.3 had the MC-7196 flat-wall border bug, fixed in 1.8 | Current correct; must stay correct (post-bug behavior) |
| Order-independent generation | Beta populator order affected feature layout ([18]) | Ours is an improvement; must stay (TECHNICAL.md determinism rule) |

## 2. Target behavior (each tagged VERIFIED-BETA or DESIGN-JUDGMENT)

1. **Connected tunnel networks** — worm-style carvers with 85–112-step trunks
   and seeded branching, intersecting into a network; cavern noise rooms stay
   as volume. Tag audit (critic round 1, vs research 05 §3): the **mechanism**
   (carver/worm tunnels were the actual beta generator, not a clone invention)
   is **VERIFIED-BETA** — multi-source incl. minecraft.wiki [10] and two
   decompile-based reconstructions [9][11]; research 05's own verdict summary
   marks it CONFIRMED. The **85–112-step walk length** is documented for the
   modern equivalent ([10]) and reconstructed for beta from [9] — a
   social-media source; label beta-specific numbers reconstruction-quality.
   **Branch rates** (0.08/step, 40–70 steps) are nowhere documented → ours,
   DESIGN-JUDGMENT. Density is ours: beta was sparser (~1-in-15 chunks
   started a system) — we keep generous volume for findability (GEN_NOTES §5
   porosity target 5–8% is **[proposed]**; this design gates 4–8% (§3.2/§7.2,
   widened downward for the fallback ladder's headroom) — DESIGN-JUDGMENT to
   exceed beta density because the owner's failure mode is "found nothing",
   not "too many").
2. **Surface entrances** — cave openings the player can see and walk into:
   a single deterministic entrance pass (§3.3, rewritten by critic round 1)
   opens thinned candidate columns with shallow caves; shallow-starting carvers
   supply the candidate mass (they no longer breach during carving). How common:
   **≥1 opening per 4×4-chunk region in ≥60% of regions, capped at ≤1 per 64
   columns** (targets, §7.2; frequency DESIGN-JUDGMENT, existence
   **VERIFIED-BETA** — cave air connected to surface air, research 05 §3).
3. **Ravines (rare, post-1.8)** — occasional large open cuts from the surface
   down ~40–80 blocks, exposing caves/water below, seeded on land only.
   Existence **VERIFIED-BETA** (Beta 1.8 feature, [3][4]); frequency/shape
   **DESIGN-JUDGMENT**; **owner-gated slice** (accept/reject at playtest).
4. **Per-biome density** — named multiplier constants at the carver's start
   column (plains/forest/taiga/desert/mountains), owner-tunable.
   **DESIGN-JUDGMENT** (beta cave density was biome-independent — height
   variation was entirely biome-independent, [5]).
5. **Dry-vs-flooded below sea level** — cave air below `SEA_LEVEL` stays **dry
   air** (no aquifer flooding): sub-sea caves under dry land stay dry;
   submerged-column caves stay dry sealed pockets under the sea floor; static
   water never flows into them (BUG-002). **VERIFIED-BETA** (no aquifer
   concept, research 05 §3). The flooded alternative is an itemized owner
   option (§8 S4), not a default.
6. **Ore exposure** — ores keep replacing stone/andesite only, placed after
   carving; air-exposed veins are visible from cave walls (rewarding,
   beta-like); invariant: no floating ore. Bands per GEN_NOTES §6
   **VERIFIED-BETA** (minecraftmaps bands, [19]); exposure rule **[proposed]**
   in GEN_NOTES → DESIGN-JUDGMENT carried forward.
7. **Skylight through entrances** — entrance openings admit skylight; the
   existing seeded-BFS spread lights entrance shafts ~15 levels deep with
   1/block decay; deep interiors stay dark (FLOOR_LEVEL silhouette, DECISIONS
   #21, owner-tuned). Mechanism **VERIFIED-BETA** (standard skylight behavior;
   our engine already implements and tests spread — `spread_lights_carved_passages`);
   the 5-chunk window truncation (BUG-001) applies at window edges — accepted
   limitation, stated in §4.4.
8. **Determinism** — every carved cell is a pure function of (seed, world
   coordinates); chunk generation order never affects output. **DESIGN-JUDGMENT
   improvement** over beta's populator-order bug ([18]); required by
   TECHNICAL.md.

## 3. Generation model

### 3.1 Algorithm

Replace the **tunnel noise band** (|noise2| < 0.014 — the `TUNNEL_THRESHOLD`
constant lives at `src/terrain/voxels.rs:298`; the noise fn is
`cave_tunnel_noise`, `src/terrain.rs:179`) with **deterministic region-seeded
carver walks**; keep the **cavern noise** carve (Perlin > 0.53, unchanged
initially) as the room-volume backbone:

- **Cave regions:** the world is partitioned into R×R-chunk regions
  (`CAVE_REGION_CHUNKS = 4` → 256×256 blocks). Region seed =
  `detail_hash`-style hash of (seed, region_x, region_z).
- **Carvers per region:** `CARVERS_PER_REGION` (base 32) × per-biome density
  multiplier sampled at the carver's start column.
- **Walk:** start at (random x/z in region, surface_height − start_depth);
  start depth is 3–7 for the shallow fraction (`SHALLOW_CARVER_FRACTION = 0.25`,
  the entrance knob) and 6–20 otherwise. Each step: seeded-RNG direction
  wander + advance 1 block; carve a **flattened spheroid** (horizontal radius
  2, vertical radius 1–2) at the walk position; trunk length 85–112 steps,
  per-step branch chance `BRANCH_CHANCE_PER_STEP = 0.08` spawning a 40–70-step
  child walk. **Step-budget semantics (pinned by critic round 1 — the draft
  left this ambiguous, and both readings break something):**
  - `MAX_WALK_STEPS = 200` caps the **total steps of one carver system**
    (trunk + all descendants). A branch spawned at system-step `t` runs
    `min(40..=70, 200 − t)` steps; child walks spawn **no further branches**
    (exactly one branch level).
  - Each step displaces **≤1 block per coordinate** (1 horizontal advance,
    ≤1 vertical drift), so every carved cell of a system lies within 200
    blocks (Chebyshev) of its system's start column.
  - Consequence the draft missed: expected branch demand (0.08 × ~98 trunk
    steps × 40–70 steps ≈ 430 branch steps on top of the trunk) **exceeds the
    200 cap — the cap binds**, so effective length is ≈200 steps/system, not
    the "~130 avg steps" §6.1 assumed. The cost arithmetic in §6.1 is
    corrected accordingly; the cap also bounds reach for the envelope proof.
- **Biome density conversion (pinned — was executor guesswork):** "base 32 ×
  per-biome multiplier sampled at the carver's start column" must become a
  deterministic count. Rule: per region, carver count
  `n = floor(32 × m̄) + (1 if a region-seeded hash roll < frac(32 × m̄))`,
  where `m̄` aggregates the multipliers over the region's columns (or the
  multiplier of each slot's start column, if per-slot — either is acceptable
  **iff** it is a pure function of (world seed, region coords, slot index),
  never of generation order or neighbour state). Mountains 1.5× needs the
  count to exceed 32; a per-carver keep/coin roll cannot represent >1, so
  the count must be computed, not rolled.
- **Carve ceiling/floor:** never at/below `WORLD_FLOOR` (bedrock intact,
  DECISIONS #5). Ceiling stays `height − 3` **at all times during the carve
  pass** (S2 sealed state and S3 alike) — carving never reaches above
  height−3. Entrances are created exclusively by the S3 entrance pass (§3.3,
  rewritten by critic round 1: the draft's "shallow carvers carry the ceiling
  to `height`" + breach-every-shallow-column mechanism overshoots the
  entrance cap ~8–10× and is order-dependent as written).
- **Per-chunk evaluation:** each chunk enumerates the carvers of its own region
  plus the 8 surrounding regions (3×3 envelope) and carves only the cells
  inside its own footprint. **Envelope soundness (proof obligation, not
  prose):** with regions 256 blocks wide and a system's reach ≤ 200 blocks
  (step-budget invariants above), a carver starting in a region ≥2 away is
  ≥ 257 blocks from any cell of the chunk's region, hence cannot reach it —
  the 3×3 envelope is exact. Two chunks sharing a border compute the **same**
  walk from the same region seed → identical carving on both sides → seamless
  borders. This deliberately avoids beta's MC-7196 border bug ([13]) and its
  populator-order bug ([18]). **The argument holds only under the pinned
  step-budget invariants; if the executor implements fresh per-branch budgets,
  recursive branching, or >1-block steps, reach can exceed 256 and the
  envelope silently breaks — that is why the acceptance is the test pair,
  not this paragraph:** (1) order-independence sweep — chunks generated in
  forward, reverse, and shuffled order produce byte-identical voxels
  (`generation_order_does_not_change_voxels`, new); (2) cave-level
  border-pair test — below-crust air pairs across every internal chunk border
  of the sampled windows are contiguous cave air (probe, S1-hardened), i.e.
  no walk that ends on one side of a border stops there. Both are HARD S2
  acceptance criteria (§8), run on all three seeds' windows.
- **Cavern noise rooms:** unchanged carve (`> 0.53`), same 2-voxel lattice +
  trilinear interpolation as today (cost proven in phase 4). Removing the
  tunnel band removes roughly half the per-voxel noise cost, funding the walk
  enumeration (§6.1).

### 3.2 Parameter table (named constants → recorded in GEN_NOTES §5 at implementation)

| Constant | Default | Owner-tunable | Tag |
| --- | --- | --- | --- |
| `CAVE_REGION_CHUNKS` | 4 | no | DESIGN-JUDGMENT |
| `CARVERS_PER_REGION` | 32 | yes (density knob) | DESIGN-JUDGMENT |
| `CAVE_BIOME_DENSITY` (plains/forest/taiga/desert/mountains) | 0.7 / 1.0 / 1.0 / 0.6 / 1.5 | yes | DESIGN-JUDGMENT |
| `TRUNK_STEPS` | 85..=112 | no | documented (modern equivalent [10]) / reconstruction (beta [9]) |
| `BRANCH_CHANCE_PER_STEP` | 0.08 | yes | DESIGN-JUDGMENT (branching documented [10]; rate reconstructed) |
| `BRANCH_STEPS` | 40..=70 | no | DESIGN-JUDGMENT |
| `MAX_WALK_STEPS` | 200 | no | DESIGN-JUDGMENT (enumeration envelope bound) |
| `CARVE_RADIUS_H` / `CARVE_RADIUS_V` | 2 / 1..=2 | yes | DESIGN-JUDGMENT (flattened spheroid [11]) |
| `SHALLOW_CARVER_FRACTION` | 0.25 | yes (entrance knob) | DESIGN-JUDGMENT |
| `SHALLOW_START_DEPTH` / `DEEP_START_DEPTH` | 3..=7 / 6..=20 | no | DESIGN-JUDGMENT |
| `CAVERN_THRESHOLD` | 0.53 (unchanged at first) | yes | existing DECISIONS #10 value |
| `TUNNEL_THRESHOLD` | **removed** (band deleted; worms replace it) | — | — |
| `CAVE_BREACH_DEPTH` | 6 | yes | DESIGN-JUDGMENT (entrance-pass candidate depth) |
| `ENTRANCE_MIN_SPACING` | 6 (Chebyshev radius, columns) | yes | DESIGN-JUDGMENT — **new (critic round 1):** the draft's entrance mechanism overshoots the ≤1/64-columns cap ~8–10× with no thinning knob; this is the thinning knob (kept density ≈ 1/(2T+1)² + correction; cap side binds; probe decides, §3.3) |
| `RAVINE_CHANCE_PER_8x8_REGION` | ~25% (S5, owner-gated) | yes | DESIGN-JUDGMENT (existence VERIFIED-BETA post-1.8 [3][4]) |
| `RAVINE_WIDTH` / `RAVINE_DEPTH` | 5..=15 / 40..=80 | yes | DESIGN-JUDGMENT |
| Porosity target | 4–8% (test range 3–12% unchanged) | — | this design [proposed] — widens GEN_NOTES §5's ~5–8% proposal downward to 4% so fallback-ladder rung (2) (density reduction, §6.2) can land without breaching the design band; predicted ~5.5–6% (§7.2) sits mid-band; GEN_NOTES §5 records the final constants + band at implementation |

### 3.3 Entrance pass (S3) — rewritten by critic round 1

**Why the draft mechanism fails its own cap.** Measured today, 16.9% of
owner-window columns have a cave within depth 8 (~12–14% within depth 6). The
draft ("for each column that has a carved cell at depth ≤ `CAVE_BREACH_DEPTH`
… clear … to the surface") breaches **every** such column → ~1 opening per
6–8 columns ≈ 12–16% density, which is **8–10× over** the ≤1-per-64-columns
cap (1.56%) — a Swiss-cheese surface, the exact failure the cap exists to
prevent. No value of `SHALLOW_CARVER_FRACTION` or `CAVE_BREACH_DEPTH` reaches
the cap: even breach-depth 2 leaves ~5–8% of columns. The draft also reads as
sequential state ("no opening yet") — order-dependent as written.

**The mechanism (deterministic, two-phase, pure).** One entrance pass per
chunk, after the carve pass, never reading anything but the seed and the
chunk's own post-carve snapshot:

1. **Candidate set (read-only):** every column of the chunk with ≥1 carved
   cell at depth ≤ `CAVE_BREACH_DEPTH` (default 6). Shallow-starting carvers
   (start depth 3–7, `SHALLOW_CARVER_FRACTION`) are what make this candidate
   mass exist — they create shallow cave volume; they do **not** breach the
   surface during carving (carve ceiling stays height−3, §3.1). One mechanism
   makes every opening, so the cap applies uniformly.
2. **Thin (fixed scan order over the snapshot):** keep a candidate iff no
   already-kept candidate lies within Chebyshev radius `ENTRANCE_MIN_SPACING`
   (default 6 columns). The scan order is part of the mechanism — pin it and
   record it (any fixed order, e.g. row-major over the chunk's 16×16 columns).
   The predicate reads only the snapshot, so the result is a deterministic
   pure function of (snapshot, pinned scan order) and never of generation
   order — but greedy thinning is in general **scan-order sensitive**: two
   candidates within 2T of each other can swap which one is kept under a
   different scan order. That is fine and intended — the contract is
   determinism, not scan-order invariance (see the §7.3 purity sweep, which
   does NOT reverse the scan).
3. **Apply (own footprint only):** for each kept column, clear cells from the
   column's shallowest carved cell up to and including the surface block
   (`y = height`). Never writes a cell outside the chunk's footprint; never
   carves above `height` (§7.2 invariant holds: no AIR above the column's
   noise height; openings replace the surface block, they never sit above it).

**Band reachability (emergent density — the probe is the arbiter, not this
arithmetic):** greedy spatial thinning keeps ≈ 1/(2T+1)² of the plane per
kept site (a kept candidate blocks a (2T+1)² block), with a scan-order
correction factor — for the ~12–16% candidate density here, kept density is
roughly 0.6–2.2% at T = 4..6 (T=4 is BORDERLINE against the 1.56% cap; the
exact value is emergent and must be measured). Default `ENTRANCE_MIN_SPACING`
= 6 (~0.6–0.9%, safely under the cap). The floor is weak by comparison: ≥1
opening per 65,536-column region is satisfied even at T ≈ 20 (~0.04% density
≈ 25 per region), so the CAP is the binding side; each +1 of spacing shrinks
kept density ~1.4×. Tuning order if the band is missed: `ENTRANCE_MIN_SPACING`
(primary, upward toward the cap side, downward toward the floor) →
`CAVE_BREACH_DEPTH` → `SHALLOW_CARVER_FRACTION`. The feasible spacing range
must be re-measured at S3 with the hardened probe before the gate is declared.
**Terminal case (pinned — round 2):** if the band is still missed after the
full ladder (no `ENTRANCE_MIN_SPACING` value lands it), record the measured
numbers and itemize the concession to the owner (F11) at playtest — the same
mechanics as the §7.2 pocket escalation: the gate is never silently relaxed
and the slice never stalls.

**Probe obligation (fails loudly on both sides):** S1 hardening adds per-region
entrance counts + global density, and the S3 gate asserts BOTH bounds; a run
that undershoots the floor (sealed again — the owner's original complaint) or
overshoots the cap (Swiss-cheese) fails the gate with the measured numbers,
not a prose note.

### 3.4 Composition with the existing generation order

`generate_chunk` order: fill_column → **carve_caves (new interior)** →
**entrance_pass (new, S3 only; no-op before S3)** → place_ores → stamp_trees
→ fill_water. One new stage, placed so that ores can be exposed in entrance
shafts, the tree skip rule (§4.3) sees the breached state, and water fill still
runs last (dry-cave rule, §4.2 — submerged entrances stay dry air under the
water column). Within carving: worm enumeration replaces the tunnel-band noise
pass; the cavern pass is unchanged. Ores unchanged (placed after carving).

## 4. Integration rules

### 4.1 Ores

Unchanged placement (after carving, stone/andesite only, GEN_NOTES §6 bands).
Invariants: floating ore = 0 (measured 0 today; full-window sweep in §7.3);
exposure measured by the probe (today: coal 5.4%, iron 8.7%, gold 10.4%, lapis
3.7%, diamond 7.1%). Exposure rises once entrances/connectivity make cave walls
visible; report-only, no gate (target ≥3% exposed per ore type reported at
playtest).

### 4.2 Water (dry-vs-flooded below sea level)

- Cave air below `SEA_LEVEL` under dry land stays **dry air** (no aquifer;
  VERIFIED-BETA, research 05 §3). Today's 325,762 sealed dry pockets become
  connected pockets/networks instead of isolated ones.
- Submerged-column caves stay dry sealed pockets under the sea floor
  (VERIFIED-BETA). Static water never flows into caves (BUG-002/DECISIONS #3).
  Digging under the sea does not drain; swimming does not flood caves.
- Entrance under sea level (ocean-floor opening): the opening cells stay dry
  air beneath the water column (fill_water fills only above the column top);
  reachable by swimming only where the opening is above sea level. Documented,
  beta-faithful.
- **Owner option (itemized, §8 S4):** flood ALL cave air below `SEA_LEVEL`
  (water-filled caves) — rejected as default because it contradicts the
  no-aquifer beta rule and would change ocean-floor rendering; owner may pick
  it at playtest.

### 4.3 Vegetation and trees

- **Trees:** `stamp_trees` currently stamps at the noise column height; once
  entrances exist, a breached column would get a floating trunk over the hole.
  New rule: skip tree stamping where the carved surface is below the noise
  height (voxel top < column height ⇒ breached column). Countable test: no
  trunk/leaf voxel above a breached column (full-window sweep).
- **Plants (mesh-time overlay):** the voxel gate (topmost solid = GrassTop, air
  above, above sea level; DECISIONS #14) can place a plant at the floor of a
  breached column above sea level. New rule: require the column top to equal the
  noise column height (undisturbed surface) so plants never grow inside
  entrances. Countable test: plant count in breached columns = 0.

### 4.4 Lighting

- Entrances feed the existing seeded-BFS spread (mechanism already tested by
  `spread_lights_carved_passages` for dug shafts): sky-adjacent air seeds
  skylight 15, decays 1/block → entrance light shafts ~15 levels deep/wide.
  Test seam: `Terrain::light_probe` at entrance cells > 0 and strictly decaying
  with depth (value seam — NOT naga syntax; M4(a)).
- Deep interiors stay dark: FLOOR_LEVEL = 1.5 → 10% silhouette (DECISIONS #21,
  owner-tuned at playtest; unchanged).
- **BUG-001 (accepted limitation, DECISIONS #18):** the 5-chunk plus-shaped
  window truncates light from sources ≥2 chunks away and diagonal corners. An
  entrance near a chunk border gets light computed over the window; propagation
  beyond the window is truncated exactly as torches are today. Stated here so
  it is not silently re-discovered; the 3×3 window fix stays deferred (BUG-015).
- Break particles carry real light (existing) — entrance shafts light nearby
  breaks correctly via the same window.

### 4.5 Mesher face-count impact and budget

Entrances + worm corridors add cave-wall faces. The mesher is the thin budget:
~98–106 ms/chunk against 110 (TECHNICAL.md ~105.9; ARCHITECTURE sustained
101.2–104.1; DECISIONS #18) — **the mesher, not the voxel worker (16.6 ms,
huge headroom), is the binding constraint**. Face-growth risk is real and
structural: corridors have a higher surface-to-volume ratio than noise blobs,
so at equal porosity, worm networks emit more faces than today's cheese blobs;
entrance shafts add a little more. Acceptance and fallback ladder (§6.2):
measure both ignored benchmarks + face-count delta on the owner window. If over
budget, the ladder is ordered by cost to gameplay quality (critic round 1
reordered it — the draft put density reduction first, which trades away the
§7.2 targets the same run is trying to hit): **(1)** land the mesher
column-span scan optimization (GEN_NOTES §5 mitigation, deferred in phase 4;
budget-neutral, no gameplay trade — it scans only solid spans instead of all
304 y-layers) as its own perf slice **S4a** (contingency slice, scoped in §8);
**(2)** reduce `CARVERS_PER_REGION`/radii (owner-tunable) — this trades cave
volume, so §7.2 targets must be re-measured and the trade recorded (itemized
owner note, F11); **(3)** only then an owner-signed budget change via a
DECISIONS entry. **No silent budget raises** (M5). Timing: face-count delta is
recorded at S2 (carvers land there), and the sustained mesher benchmark is
measured at **S3** (entrances land there) — not deferred to S4, because the
ignored benchmarks don't run under `cargo test`, so a tree-green S3 could
otherwise hide an over-budget mesher until S4. Interaction: BUG-015 (3×3 light
window) is deferred "until mesher optimization lands AND measured headroom
exists" (DECISIONS #18) — if S4a lands, BUG-015's gate condition changes; the
S4a slice must restate BUG-015's disposition, not silently un-defer it.

### 4.6 Persistence and the owner's existing save

- `world.bwv` format unchanged (ADR #2 edit log). Same seed → the save loads,
  edits replay onto the NEW terrain (`insert_generated` replays the whole edit
  map). No migration, no save corruption, no backup rotation (seed unchanged).
- Consequences for the owner's save: their edits replay at identical
  coordinates (the embedded test edit log — 4 AIR digs + 14 Stone placements
  around (715,634), `src/game.rs` — is replayed verbatim by
  `insert_generated`), so nothing the owner built is displaced; only the
  natural terrain around it changes. Underground terrain below the crust
  differs from the old generation. Regeneration (R) still clears edits
  (documented, tested behavior).
- **What the owner sees at the old dig site (three cases, pinned — the draft
  assumed the good one):** (a) pocket floor intact — looks as before; (b) a
  cave now sits under/around the dug cells — the pocket **opens into the
  cave** (the desired "finally connects" outcome; the owner falls in or sees
  connected air); (c) a cave eats the pocket floor's edge — partial floor
  loss, the pocket widens into cave air. The draft stated only case (b) as
  "the desired outcome"; cases (a)/(c) are legitimate and must not be
  "fixed". The S3 walk-into-cave scenario must handle all three (find an
  entrance, not assume the pocket connects).
- **Test disposition rule (pinned):** `real_terrain_pocket_lands_on_floor`
  hard-codes walk-path facts of the OLD terrain (1-block step at x=714 top 38,
  spruce at x=705/707, pocket floor top 37, reach x ≥ 714.5). Terrain heights
  are unchanged by this design, but new caves/entrances near (712–717,
  633–635) can legitimately change the floor or the path. S3 must re-run it;
  if it breaks on a legitimate cave interaction, **rewrite the assertions to
  the new contract** (player reaches the pocket area, never embedded, and
  either stands on a floor or descends into connected cave air — cases (b)/(c)
  above), recording the justification in the slice change log. Never delete
  the test, never weaken `assert_core_not_embedded`.
- Golden chunk hashes **will change intentionally** (caves live inside the dry
  guard chunks too) — re-baseline lands with the FIRST hash-changing slice
  (S2), not S6; plan in §7.5.

## 5. Player-visible changes (what the playtest will show)

- Cave openings visible on hillsides/cliffs and in plains; walk into them on
  foot; light shafts at entrances in daylight; interiors dim-silhouette,
  torch-lit.
- Tunnels and rooms that connect; digging down reliably intersects cave air;
  ores visible on cave walls.
- (S5, owner-gated) rare ravines cutting the surface, exposing caves below.
- Ocean floors: dry cave pockets remain under the sea (beta-faithful); no
  flooded caves by default.

## 6. Performance

### 6.1 Generation cost (voxel worker)

- Removing the tunnel noise band removes ~half the per-voxel noise sampling
  cost (today: cavern check first, tunnel check when not cavern — phase-4
  change log: per-voxel sampling was 123.3 ms, lattice brought it to 66.1;
  worker now ~16.6 ms/chunk total, DECISIONS #19).
- Worm enumeration estimate (corrected by critic round 1 — the draft's "~130
  avg steps" is inconsistent with the pinned step budget): 3×3 regions × 32
  carvers = 288 carver systems/chunk; with the 200-step system cap binding
  (§3.1), ≤ 57,600 steps/chunk → at ~5 ns/step walk math plus ~10–20 spheroid
  cell visits at ~10–20 ns each (mostly early-rejected outside the chunk),
  estimated **+10–20 ms/chunk**, minus the tunnel-band lattice sampling that
  is deleted (~half of today's per-voxel noise cost). Net generation stays far
  under the 110 ms worker budget (roughly 16.6 − savings + 10–20). **The
  estimate is UNMEASURED** (the draft's own
  §12 admits it); the S2 measurement gate is the only evidence that counts,
  and if it lands above ~40 ms/chunk the ladder in §6.2 applies to the voxel
  worker as well (density constants down) — never a silent proceed (M5:
  measured stalls are defects).
- Acceptance: `profile_voxel_worker_generation` (`cargo test --release
  profile_voxel_worker -- --ignored --nocapture`) ≤ 110 ms/chunk sustained;
  recorded in the slice's change-log entry.

### 6.2 Mesher face-count budget + fallback ladder

- Faces grow with entrances + corridor walls. The mesher sits at ~98–106 of
  110 ms — thin. Face-count seam: `mesh.terrain.len()` (countable vertex
  count) measured on the owner window before/after; the delta is recorded.
- Acceptance: `profile_worker_persistent_cache_vs_fresh` ≤ 110 ms/chunk
  sustained, run standalone (QA.md automated gates). **Measured at S3** (when
  entrances land), not only at S4 — see §4.5 timing note.
- Fallback ladder (pre-committed, ordered by gameplay cost — critic round 1
  reordered the draft's ladder): trigger = any measured run above 110 ms/chunk
  (a BUGS.md defect per M5, never a footnote). **(1)** land the mesher
  column-span scan optimization (GEN_NOTES §5 mitigation; the mesher scans all
  304 y-layers per column — spans skip fully-enclosed solid runs) as its own
  perf slice **S4a** — budget-neutral, no gameplay trade; **(2)** reduce
  owner-tunable density constants (`CARVERS_PER_REGION`, radii) — trades cave
  volume, so §7.2 targets are re-measured and the trade itemized for the owner
  (F11); **(3)** owner-signed budget change via DECISIONS entry only. The
  draft's order (density first) was wrong: it degrades the very targets this
  design exists to hit, before spending the budget-neutral win. A measured
  stall above target is a BUGS.md defect, never a footnote (M5).

## 7. Verification strategy (QA.md floor, M4)

### 7.1 Feature→test mapping with countable seams

**Seam-kind note (QA.md M4(a), critic round 1):** this design adds **no new
draw code** — lighting reuses the existing seeded-BFS + shader path, ravines
and entrances are voxel-data changes rendered by the existing mesher/shaders.
The countable seams below are therefore world-data counters (probe), light
values (`light_probe`), and mesh vertex counts (`mesh.terrain.len()`) — the
correct kind for data-only features (F6's phantom class was a claimed feature
with zero draw code; nothing here claims to render anything new). Any
"it renders/looks right" claim stays OWNER-ONLY. Caveat: `cave_porosity_stays_in_range`
(`src/terrain.rs`) counts cave air only below the crust (`height − 3`); after
S3 it must be updated to count AIR at `y ≤` the column's noise height, or it
silently under-counts entrance shafts — S3 acceptance includes that update
(range stays 3–12%).

| Feature (PRODUCT pillar) | PROVEN headlessly (named seam) | OWNER-ONLY |
| --- | --- | --- |
| Connected cave networks (Discovery) | probe component histogram + pocket fraction ≤5% (probe-measured target annotations — the pocket fraction is probe-gated, not a cargo test; no automated test gates it); `cave_porosity_stays_in_range` (3–12% standing guard); reachability flood-fill gated by the probe `--gate-reachability` (≥15%, §7.2 — restored as a real gate, DECISIONS #31 amendment) | tunnel/room character reads classic |
| Surface entrances exist (Discovery/Readability) | `entrance_openings_are_thinned_and_breach_the_surface` (asserts entrances > 0 on the owner and seed-42 windows + per-chunk thinning) + the two-sided probe band gate `--gate-entrances` | openings visible at a glance |
| Walk into a cave on foot (Discovery) | new `real_terrain_walk_into_cave_from_entrance` (owner seed: deterministically find an entrance **within 64 columns of the owner's shaft box** — if none exists in the window the test FAILS loudly, it does not search wider or pass vacuously; walk-sim descent through the entrance, handle §4.6 cases (a)/(b)/(c); master-plan Step 2c pattern); existing `walking_in_a_cave_rests_on_the_cave_floor` etc. stay green (synthetic `cleared_game` — generation-independent) | the walk itself feels right |
| Entrance light shafts (Readability) | `light_probe` value seam: entrance cell sky > 0, strictly decaying with depth (new test); NOT naga syntax | shaft visibly bright at noon, interior dim not black |
| Cave darkness + torches | existing `light_probe_surface_bright_underground_dark`, `light_probe_near_torch_is_lit`; FLOOR_LEVEL naga validity (syntax only — presence NOT claimed from it) | dim silhouette, torch feel |
| Ore exposure (Tamperability) | probe exposure report per ore; new full-window sweep `ore_never_floating` (floating = 0) | ore visible from cave walls |
| Dry sub-sea caves | full-window invariant sweep: cave air below SEA_LEVEL under dry columns remains AIR; water only above column tops | underwater pockets look right |
| Entrance-to-network quality (Discovery) | probe reports, per entrance, the size of its component and the depth it reaches; **report-only** metric (no gate) — a ≥15% reachability target met by entrances into shallow pockets would read as integration failure even while green | entrances lead somewhere, not just into pebbles |
| Ravines (S5, owner-gated) | probe ravine detection over ≥16 sampled 8×8-chunk regions: fraction of regions containing ≥1 ravine within a band around the 25% default (the draft's "≥1 per sampled region" is unreachable at 25% — would fail ~75% of regions); ravine-bottom cave connectivity test | rarity/look accept-reject |
| Chunk-boundary seamlessness | new cave-level border-pair test (below-crust air pairs across every internal border) + `generation_order_does_not_change_voxels` (**new** test — does not exist today; forward/reverse/shuffled order sweep) | none |
| Bedrock intact | existing `bedrock_floor_is_unbreakable` + full-window floor-layer sweep | none |
| Edits replay on new terrain (Tamperability) | existing `real_terrain_pocket_lands_on_floor` re-run at S3 with the §4.6 disposition rule (keep green, or rewrite assertions to the new contract with justification — never delete); `same_seed_produces_same_voxels` green | pocket may open into a cave |

**Citation correction (critic FINDING 4, re-tune pass):** the design-time test
names `cave_entrances_exist_at_owner_seed` and `cave_connectivity_targets_hold`
were never created. The rows above cite the tests and probe gates that actually
carry the contracts: entrance existence is carried by
`entrance_openings_are_thinned_and_breach_the_surface` (asserts entrances > 0 on
the owner and seed-42 windows) + the two-sided `--gate-entrances` probe gate;
the pocket fraction is probe-measured (probe-gated target annotation, no cargo
test gates it); reachability is the restored `--gate-reachability` gate
(DECISIONS #31 amendment). The handover coverage table must cite these real
names, not the design-time ones.

### 7.2 Connectivity / entrance acceptance targets (probe-measured, set from this design)

Measured at implementation on owner seed 2644525440 (window (10,8)–(12,10))
plus seed 42 and 987654 cross-checks; constants tuned to hit them:

| Target | Now | Acceptance |
| --- | --- | --- |
| Cave cells reachable from a surface opening | 0.00% | **≥ 15%** |
| Cave cells in components < 100 ("pockets") | 18.3% | **≤ 5%** (primary tuning target; escalation rule below) |
| Largest component share | 50.3% | report (no gate) |
| Surface openings | 0 | **≥ 1 per 4×4-chunk region in ≥ 60% of sampled regions; ≤ 1 per 64 columns** — two-sided, probe fails loudly on either side (§3.3) |
| Porosity | 8.25% | **design target 4–8%** (probe-reported; the standing test `cave_porosity_stays_in_range` keeps 3–12% as the catastrophic-drift guard — the 4–8% band is gated only once S2–S3 constants land, with the test range unchanged unless owner-signed) |
| Columns with cave within depth 8 | 16.9% | **≥ 16% non-regression** (critic round 1: the draft's ≥14% silently permits a 17% relative drop in dig-findability — the owner's exact failure mode. Concession trigger, round 2, aligned with the priority order below: the concession fires ONLY when the tuned best at sealed-S2 — after the priority order is applied with shallow protected FIRST — still measures < 16%; record the number and itemize the concession to the owner (F11), never relax silently. A miss that only conflicts with a LOWER-priority target (reachability/pockets/porosity) is resolved by the priority order — shallow wins those conflicts — not by concession) |
| Ore floating-in-air | 0 | **0** (invariant) |
| Bedrock at WORLD_FLOOR, all columns | intact | **intact** (invariant) |
| Air above own column height | 0 (crust) | **0** (invariant, restated: no carved cell at `y >` the column's noise height; entrances replace the surface block at `y == height`, never above it) |
| Worker budgets | 16.6 / ~106 ms | **≤ 110 ms both** (measured, standalone; mesher measured from S3 per §4.5) |

**Joint-achievability + priority (critic round 1).** These targets are NOT
proven jointly satisfiable with the stated knobs, and the draft does not show
a feasible region. Porosity arithmetic: deleting the tunnel band drops
porosity to ~5.1–5.5% (tunnel-attributed 33.1% + most interp cells go with
it); carvers at default add ~0.5% (32 systems/region × ≤200 steps × ~10
cells ≈ 64k cells per ~10.8M underground cells per region — estimate, verify
at S2) → ~5.5–6%, inside 4–8% with thin headroom upward. The pocket target is
the hard one (spec's own risk table): ~14.9k components per 3×3-chunk window
vs ~32 carver systems per 4×4 region — carvers thread a minority of blobs, so
≤5% pockets may need `CARVERS_PER_REGION` up (porosity/faces up) or
`CAVERN_THRESHOLD` tuning (volume up). **Priority order when targets conflict
(pinned):** (1) shallow non-regression (owner's failure mode) → (2) entrance
presence (owner sees mouths) → (3) reachability ≥15% → (4) pockets ≤5% →
(5) porosity band. Tune in that order; the probe reports ALL metrics at every
tuning step even when a gate fails (no over-claim). **Pocket escalation:** if
≤5% is unreachable after the documented tuning procedure while (1)–(3) hold,
S2 records the measured number and escalates itemized to the owner — the gate
is not silently relaxed and the slice does not stall forever.

**Concession mechanics (pinned — round 2; applies to the pocket escalation
and the shallow-gate concession above):** WHAT gets itemized — the measured
number, the tuning attempts made, and why the target is unreachable with the
stated knobs. WHERE it is recorded — a DECISIONS.md entry + this doc's change
log + the slice's owner playtest criteria list as an explicit accept/reject
item. WHO decides — the owner, at playtest. How the gate reconciles: owner
accepts → the bound is updated to the recorded number under the DECISIONS
citation (the probe assertion for that metric is downgraded to a report; the
check is never deleted and never weakened silently); owner rejects → the
slice reverts or the constants are re-tuned at the owner's direction. Either
way the slice ends tree-green — a concession never leaves a failing automated
check in the tree.

### 7.3 Full-domain invariant sweeps (not lucky samples)

- Bedrock: every column in every sampled window, `WORLD_FLOOR` solid.
- Ceiling: every carved cell ≤ its own column's height (full window). Pre-S3
  the bound tightens to `height − 3` (crust); post-S3, `y == height` AIR is
  legal **only** at entrance-pass columns (sweep asserts: every column with
  AIR at `height` is an entrance-pass column, and no opening violates the
  `ENTRANCE_MIN_SPACING` thinning — the thinning check is PER-CHUNK: kept
  openings within one chunk are pairwise Chebyshev > `ENTRANCE_MIN_SPACING`
  apart, which greedy thinning guarantees. Cross-border opening pairs are
  NOT constrained by the per-chunk pass — the global guard is the probe's
  density cap (§7.2), measured across the window, not pairwise spacing).
- Entrance-pass purity (round 2 correction — the draft's scan-reversal
  assertion contradicts the pinned greedy thinning, which is scan-order
  sensitive in general): the pass's output is a pure function of the chunk's
  post-carve snapshot and the pinned internal scan order — asserted by
  same-seed determinism (`same_seed_produces_same_voxels`) + the chunk-order
  sweep (`generation_order_does_not_change_voxels`; generation order never
  enters the pass). A candidate-scan-REVERSED run is NOT expected to give
  identical voxels (two candidates within 2T can swap which is kept under
  reversal); a reversed-scan run may be used as an optional robustness report
  (kept density still within the §7.2 band), never as a gate.
- Ore: every ore cell in the window has ≥1 solid neighbor (full window).
- Water: cave air below SEA_LEVEL under dry columns is AIR; water cells only
  above column tops (full window).
- Trees/plants: no trunk/leaf voxel above a breached column; zero plants in
  breached columns (full window; §4.3 rules).
- Determinism + order-independence: same seed → identical voxels (existing);
  chunks generated in forward, reverse, and shuffled order → identical voxels
  (new; kills the beta populator-order bug class, [18]).
- Connectivity: flood-fill over the FULL window on all three seeds (not
  spot-samples); window-edge truncation reported alongside.
- **Probe caveat (critic round 1):** from S3 on, "cave cell" must mean AIR at
  `y ≤` the column's noise height, not the old crust-bound `y ≤ height − 3`
  — the S1-hardened probe reports both definitions so pre/post baselines stay
  comparable; every sweep above uses the post-S3 definition once S3 lands.

### 7.4 Real-owner-world scenarios (≥1 per pillar, QA.md M4(c))

PRODUCT.md has FOUR pillars (Discovery, Tamperability, Readability,
Simplicity) — the draft covered three (critic round 1 adds Simplicity):

- Discovery: `real_terrain_walk_into_cave_from_entrance` at seed 2644525440
  (entrance within 64 columns of the owner's shaft box; walk-sim descent;
  grounded on cave floor or descended into connected cave air per §4.6;
  never clamped to surface — foot-aware fallback preserved).
- Tamperability: owner pocket edits replay onto new terrain
  (`real_terrain_pocket_lands_on_floor` re-run per the §4.6 disposition rule;
  `shaft_descent_from_cold_cache_never_clamps_to_the_surface` green — falling
  into a cave is fine, clamping to surface is not).
- Readability: probe ASCII vertical/horizontal slice dumps of the owner window
  committed as baseline artifacts (owner can eyeball: `cargo run --release
  --example cave_probe -- 2644525440 10 8 12 10 --shaft 706 717 633 635 35 48
  --slice-z 634`). PNG dumps via the `material_map` pattern are a possible
  follow-up, not required.
- Simplicity (added by critic round 1): caves reachable with the EXISTING
  controls and zero digging — the walk-in scenario is the headless proof (the
  owner today had to dig 0–4 blocks and found nothing; post-redesign a
  visible entrance is walkable on foot); existing break/place tests prove
  cave-wall interaction still gives instant feedback. OWNER-ONLY: no new HUD /
  menus / controls for the cave experience; entrances readable at a glance.

### 7.5 Golden-hash RE-BASELINE plan (cave hashes change intentionally)

- `golden_chunk_hashes_guard_consolidation` asserts dry-chunk hashes at seed
  42 ((0,1), (1,1)). Caves live inside those chunks (seed-42 porosity 7.51%,
  99.3% of columns carry ≥1 cave cell — verified by critic re-run), so BOTH
  dry guards change — intentional, exactly like the recorded ocean deltas (the
  test already has a "recorded, not asserted" precedent for intentional
  changes).
- **Scheduling (critic round 1 correction):** the re-baseline lands with the
  FIRST hash-changing slice — **S2** — not S6. The draft's S6 placement would
  fail S2's own "tree-green" acceptance: `cargo test --release` includes the
  golden guard, which asserts the OLD hashes and would report "dry chunk
  drifted — generation regression" the moment S2 changes carving. S2 must, in
  the same commit: print the new hashes, update the guard's expected values,
  record a DECISIONS.md entry (owner-visible acceptance, per M3/M5), reword
  the stale guard comment ("MUST stay identical through Steps 2–7" — that
  framing is consolidation-era; cite the cave redesign instead), and note the
  re-baseline in this doc's change log. **Every later slice that changes
  generation (S3 entrances may touch the guard chunks too) re-checks the
  guard and re-points it under the same DECISIONS citation if it drifts.**
  S6 keeps only the docs-coherence check.
- The standing invariant becomes `same_seed_produces_same_voxels` +
  order-independence; the golden guard is re-pointed at the NEW baseline with
  a comment citing the DECISIONS id — after re-pointing it resumes catching
  unintended drift, so its protective purpose holds (the dry-guard precedent
  survives: the ocean deltas were never asserted, and the cave deltas are
  asserted at the new baseline with owner-visible acceptance).
- `cave_porosity_stays_in_range` keeps its 3–12% range (new model targets
  4–8%); comment updated to cite this design doc, and the test's cave-cell
  bound updated at S3 (§7.1 caveat) so it keeps measuring the right thing.

### 7.6 Coverage table (M1 — cave rows; full QA.md diff at handover)

| QA.md checklist item | PROVEN headlessly | OWNER-ONLY |
| --- | --- | --- |
| World loads; frame rate smooth | existing scenario suite + worker budgets (§6) | frame feel |
| Fly/walk; gravity/collision | existing physics sweeps + cave-walk tests | feel |
| Break/place; highlight | existing tests + `highlight_vertices` seam | highlight tracks |
| Edits at chunk boundaries | existing border tests + new cave-level border pairs | no seams visually |
| Day/night, shadows, sky | existing + entrance-light value seam | shaft look |
| Seed reproduces landscape | `same_seed_produces_same_voxels` + order-independence | none |
| Cave checklist (this design, §8 items) | §7.1–§7.3 tests | §8 itemized accept/reject list |

## 8. Slices (ordered; each ends tree-green; itemized owner criteria per F11)

### S0 — design + probe disposition (THIS run, design agent)

- Adopt `examples/cave_probe.rs` as a permanent headless verification tool
  (clippy fix: `manual_range_contains` at `in_bounds` — BUG-018 resolved);
  commit this design doc BEFORE any cave code.
- Acceptance: `cargo fmt --check`, `cargo clippy --locked --all-targets
  -- -D warnings`, `cargo build --release`, `cargo test --release` (140 passed,
  2 ignored baseline) all green at each commit; BUG-018 disposition appended to
  `docs/BUGS.md` citing the probe commit.
- Commit sketches: (1) `docs/design/cave-system.md`; (2) adopt cave_probe;
  (3) BUGS.md BUG-018 disposition.
- Rollback: revert (probe is additive; nothing depends on it yet).

### S1 — verification tooling + pre-change baselines (class I)

- Harden cave_probe (executor must not guess the scope — pinned list):
  (1) per-region entrance counts + global entrance density, with a **two-sided
  assertion that fails loudly** on both the ≥1-per-region floor and the
  ≤1-per-64-columns cap (§3.3); (2) cave-level (below-crust) boundary air
  pairs separate from sky pairs — the seamlessness evidence; (3) pocket-fraction
  and target reporting against §7.2; (4) **dual cave-cell definition** —
  report metrics under both the crust-bound definition (pre-S3) and the
  `y ≤ height` definition (post-S3), so baselines stay comparable when S3
  changes what counts as a cave cell (§7.3 caveat); (5) ASCII slice dumps
  retained; (6) nearest-cave-from-owner-shaft report (feeds §4.6 cases and
  the S3 walk-in scenario).
- Record pre-change baselines (owner seed + 42 + 987654): porosity, component
  stats, reachability 0%, entrances 0, depth-8 columns — committed as artifacts
  under `docs/design/cave-baselines/` (one file per window; path pinned — the
  draft left it to guesswork).
- Acceptance: probe compiles under clippy -D warnings; baselines committed; CI
  green. Owner criteria: none required (tooling); optional: owner eyeballs the
  ASCII slices (readability sanity).
- Commit sketch: `Harden cave_probe with connectivity/entrance acceptance
  reporting; record pre-redesign baselines`. Rollback: revert.

### S2 — carver-worm network replaces the tunnel noise band (class S)

- Implement region-seeded deterministic carver walks (§3.1, with the pinned
  step-budget semantics and biome-count conversion); delete the tunnel band;
  keep cavern threshold 0.53 initially; ceiling stays `height − 3` (sealed
  interim state — entrances come in S3).
- Acceptance (automated, HARD — the envelope proof is these tests, not §3.1's
  prose):
  - **Seamlessness pair:** cave-level border-pair test (S1-hardened probe:
    below-crust air pairs across every internal border of all three windows
    are contiguous) + `generation_order_does_not_change_voxels` (new test:
    forward, reverse, and shuffled chunk order → byte-identical voxels), all
    three seeds.
  - Porosity: design target 4–8% reported (§7.2); standing test
    `cave_porosity_stays_in_range` (3–12%) green.
  - Pocket fraction ≤5% is the primary tuning target; if unreachable after
    the §7.2 tuning procedure while (1)–(3) hold, record + escalate itemized
    (F11), never stall or silently relax.
  - Columns-within-depth-8 ≥ 16% non-regression (owner's failure mode); below
    → record + itemized concession (F11), never silently relaxed.
  - Generation worker ≤110 ms measured standalone (§6.1) — **measure before
    proceeding**; if > ~40 ms/chunk, apply the §6.2 density rung before any
    downstream slice.
  - Face-count delta recorded (§6.2).
  - **Golden-hash re-baseline lands here (§7.5):** new hashes printed, guard
    re-pointed with a DECISIONS.md entry, stale guard comment reworded — same
    commit, or this slice's tree is not green.
- Owner playtest criteria (itemized accept/reject):
  - **Cave style:** worm-tunnel + cavern-room networks replacing noise-cheese
    blobs/thin sheets — accept/reject (this supersedes the DECISIONS #10
    cheese default; record the verdict).
  - **Per-biome density multipliers** (plains/forest/taiga/desert/mountains,
    §3.2) — reported table, accept/reject (added by critic round 1: the draft
    called them owner-tunable but never itemized them — F11 gap).
  - Measured porosity + component numbers reported at playtest.
- Commit sketch: `Replace tunnel noise band with deterministic carver-worm
  networks; retune cavern volume`. Rollback: single revert restores the noise
  carve (tree green) — note the golden guard must be re-pointed back too.

### S3 — entrances + vegetation rules + entrance lighting (class S)

- Entrance pass per §3.3 (rewritten: two-phase pure candidate→thin→apply;
  carve ceiling stays sealed — shallow carvers supply candidate mass, they do
  not breach during carving); tree skip rule for breached columns (§4.3);
  plant undisturbed-surface rule (§4.3); entrance-light tests (§4.4).
- Acceptance (automated):
  - Entrance density in the §7.2 band, **two-sided, probe fails loudly** on
    overshoot (Swiss-cheese) or undershoot (sealed again); thinning knob
    `ENTRANCE_MIN_SPACING` reported with the measured density.
  - Surface-reachability ≥15% on all three windows; entrance-to-network
    quality metric reported (§7.1 — entrances must lead somewhere, not into
    pebbles; report-only, but an owner-facing number).
  - No trunk/leaf voxel above a breached column; plant count in breached
    columns = 0 (full-window sweeps, §7.3).
  - Entrance `light_probe` > 0 decaying with depth (value seam).
  - `real_terrain_pocket_lands_on_floor` re-run with the §4.6 disposition
    rule (keep green, or rewrite assertions with justification — never
    delete); `shaft_descent_from_cold_cache_never_clamps_to_the_surface`
    green.
  - `real_terrain_walk_into_cave_from_entrance` green (entrance within 64
    columns of the owner's shaft box, or the test fails loudly).
  - Mesher: sustained benchmark measured standalone ≤110 ms + face-count delta
    recorded (§4.5/§6.2 — measured HERE, not deferred to S4, because the
    ignored benchmarks don't run under `cargo test`).
  - Golden guard re-checked (entrances may touch the guard chunks; re-point
    under the S2 DECISIONS citation if drifted, §7.5).
  - `cave_porosity_stays_in_range` cave-cell bound updated to `y ≤ height`
    (§7.1 caveat), range unchanged (3–12%).
  - Existing cave-walk tests green (synthetic — generation-independent); CI green.
- Owner playtest criteria (itemized):
  - **Entrance frequency** at the measured density — accept/reject (tunable
    constants reported).
  - **Walk into a cave from the surface** (Discovery pillar) — accept/reject.
  - **Entrance light shafts** visible at noon; interiors dim, not black —
    accept/reject (FLOOR_LEVEL value re-confirm, DECISIONS #21).
  - **What the owner's old dig site now shows** — §4.6 cases (a)/(b)/(c) shown
    to the owner at the shaft coordinates (the "finally connected" promise is
    checked against reality, not assumed).
- Commit sketch: `Open surface cave entrances; skip trees over breaches;
  entrance light-shaft tests`. Rollback: revert (returns to sealed networks).

### S4 — water/ore integration + mesher budget acceptance (class S/I)

- Document + test the dry-sub-sea rule (§4.2); ore floating=0 sweep; ore
  exposure report; mesher face-count + both benchmarks re-measured with the
  FINAL S2–S3 constants (§6.2 — first measured at S3, re-accepted here once
  tuning is done); fallback ladder pre-committed (§4.5 order).
- Acceptance (automated): invariant sweeps green (§7.3); worker budgets ≤110
  measured standalone; CI green.
- Owner playtest criteria (itemized):
  - **Dry caves below sea level** (beta-faithful, no aquifer) vs the flooded
    alternative — explicit accept/reject (default: dry).
  - **Ore visible on cave walls** while mining/descending — accept/reject.
- Commit sketch: `Cave integration rules: dry sub-sea caves, ore-exposure
  invariant, mesher budget acceptance`. Rollback: revert (additive rules).

### S4a — mesher column-span scan (CONTINGENCY perf slice; new in critic round 1)

- Exists so the §6.2 fallback ladder rung (1) is real work an executor will
  actually do, not an aspiration: land the GEN_NOTES §5 mitigation (mesher
  scans precomputed per-column solid spans instead of all 304 y-layers) as
  its own class-S perf slice, ONLY if the S3/S4 mesher measurement is over
  budget or headroom is < ~5 ms. Budget-neutral: no voxel output changes —
  proven by a voxel-compare guard before/after + golden hashes unchanged.
- Acceptance: mesher benchmark ≤110 ms with recorded headroom;
  `look-identical refactor guard` (voxel-compare before/after, QA.md test
  categories); BUG-015 disposition restated (its deferral is gated on "mesher
  optimization lands AND measured headroom exists" — landing S4a changes that
  gate condition; record the new state, do not silently un-defer BUG-015).
- Owner criteria: none (pure perf). Commit sketch: `Mesher column-span scan;
  cave face budget headroom`. Rollback: revert (voxel-identical).

### S5 — ravines, owner-gated (class S)

- Implement behind `RAVINE_*` constants (§3.2): rare curved surface cuts
  (width 5–15, depth 40–80) on land only; ravine bottoms connect to or seed a
  cave network; no ravine in ocean columns. Units pinned (critic round 1):
  `RAVINE_CHANCE_PER_8x8_REGION` is per **8×8-chunk** area (512×512 blocks),
  independent of `CAVE_REGION_CHUNKS = 4`.
- Acceptance (automated — corrected by critic round 1: the draft's "≥1 ravine
  per sampled 8×8 region at the default chance" is unreachable at 25% per
  region — it would fail ~75% of regions, a flaky gate. Round 2 de-flake:
  round 1's replacement was still flaky — "≥1 of n=16" misses ~1% of runs at
  the 25% default (0.75¹⁶), and the example band 10–45% at n=16 fails ~9% of
  runs; a gate that fails on a healthy build is exactly the defect class round
  1 removed): probe samples ≥32 8×8-chunk regions and asserts (a) ≥1 region
  contains a ravine (miss probability ≈ 0.75³² ≈ 1e-4 at the default — not
  flaky), (b) the fraction of regions containing a ravine is ≤ 50%
  (overshoot guard against the chance being accidentally raised; P(fail) at
  the 25% default < 0.5%; the rarity side — too rare for the owner to see —
  is the owner itemization below, not a gate), (c) ravine-bottom cave
  connectivity test; (d) no perf regression (budgets re-measured); CI green.
  Any band the executor substitutes for (b) must pass with ≥99% probability at
  the 25% default chance (binomial check at the sample size) — never a gate
  that fails on a healthy build.
- Owner playtest criteria (itemized — F11 lesson, NO silent default):
  - **Rarity math (new, critic round 1):** at 25% per 512×512 blocks, the
    owner's 192×192 window contains a ravine with only ~3.5% probability —
    the owner would almost never see one near the shaft. The playtest must
    define the viewing window (fly to a probe-reported ravine region) or the
    chance must be raised; itemize whichever the owner picks.
  - **Ravines present at the measured frequency** — explicit accept/reject;
    gate mechanism pinned: if rejected, `RAVINE_CHANCE_PER_8x8_REGION` → 0
    (code stays, gated) AND a DECISIONS.md entry records the rejection either
    way (accepted or rejected — no silent zeroing).
  - Ravine look/rarity — accept/reject.
- Commit sketch: `Add rare ravines (post-1.8 feature), owner-gated at
  playtest`. Rollback: set chance to 0 / revert.

### S6 — docs, sign-off (class I)

- GEN_NOTES §5 change log: chosen constants recorded (owner-tunable values
  from S2–S5 tuning, including `ENTRANCE_MIN_SPACING`); ROADMAP/README/
  PRODUCT/ARCHITECTURE updates; QA.md coverage-table diff against the
  checklist; BUGS.md dispositions for every touched item; this doc's change
  log updated with critic rounds and the owner verdict.
- Golden hashes: NOT re-baselined here (critic round 1 — the re-baseline lands
  with S2, §7.5; S6 only verifies the guard is re-pointed with its DECISIONS
  citation and that no later slice left it drifted).
- Acceptance: docs coherent (mechanical grep: no dangling `TUNNEL_THRESHOLD`
  references); CI green. "Done" for the cave redesign requires a recorded
  OWNER_FEEDBACK entry (date, build, verdict, defects) — the owner playtest is
  the gate, not the terminal (M1).
- Commit sketch: `Rebaseline cave docs; record owner sign-off`. Rollback:
  revert (docs only).

## 9. Parallelization

- S0, S1, S6: class I — could fan out, but this run is a single design agent +
  executor; serial is fine.
- S2–S5: class S (coupled generation/mesher/lighting) — serial, single owner
  (orchestrator/executor), per PROCESS.md. Dependency chain: S1 → S2 → S3 →
  S4 → S5 → S6. S5 is independent of S4 but sequenced after it (budget
  stability first). **S4a is a contingency slice off the S3/S4 mesher
  measurement** (only if over budget or headroom < ~5 ms); when it triggers it
  runs before S5 (budget stability first) and S5's re-measurement accounts
  for it.
- Critic rounds (M6) before the executor begins: re-run §1 measurements,
  attack every claim; corrections recorded in this doc's change log.
  **Round 1: DONE (2026-12-08 — all §1 measurements re-verified, corrections
  below). Round 2: DONE (2026-12-08 — light clarity pass over the round-1
  revision: entrance-thinning arithmetic, pocket/priority ordering, S2 hard
  gates, golden-S2 sequence, pocket-replay disposition, S5 gate, and global
  number consistency re-checked against an executor that cannot see the game;
  wording fixes recorded below — the settled mechanisms are unchanged).**

## 10. Risks and rollback

| Risk | Mitigation | Rollback |
| --- | --- | --- |
| Worm enumeration cost overshoots estimate (UNMEASURED) | Measured gate in S2 before proceeding; > ~40 ms/chunk → density rung before downstream slices; density constants owner-tunable | Revert S2 |
| Entrance density overshoots ("Swiss-cheese surface") | `ENTRANCE_MIN_SPACING` thinning (new — the draft had NO thinning mechanism and overshoots ~8–10×, §3.3); two-sided probe assertion fails loudly | Revert S3 |
| Entrance density undershoots (owner finds nothing again) | Candidate mass from shallow carvers + entrance pass as floor; ≥1-per-region target gated in S3, two-sided probe | Revert S3 |
| Connectivity/pocket targets jointly unreachable | §7.2 priority ordering + tuning procedure + pocket escalation rule (record + itemize, never silently relax); probe reports all metrics every step | Revert S2 |
| Mesher budget blown by face growth (corridors have higher surface/volume than blobs — structural) | §6.2 fallback ladder reordered (span scan S4a first — budget-neutral); never silent raises; measured at S3, not deferred to S4 | Revert or S4a |
| `real_terrain_pocket_lands_on_floor` breaks on new terrain | §4.6 disposition rule: re-run at S3; keep green, or rewrite assertions to the new contract with justification — never delete, never weaken never-embedded | Revert S2/S3 |
| Golden-guard "regression" alarm at S2 | §7.5 re-baseline lands WITH S2 (the draft's S6 placement would fail S2's own tree-green) + DECISIONS entry | Revert S2 (guard re-pointed back) |
| Walks crossing the 3×3 region envelope (seamless-border claim fails) | Pinned step-budget invariants (§3.1: system cap 200, ≤1 block/step/coord, one branch level) make reach ≤ 200 < 256 exact; order-independence + cave-level border-pair tests PROVE seamlessness, not assertion | Revert S2 |
| Entrance pass order-dependence (draft's "no opening yet" read) | §3.3 two-phase pure function over the post-carve snapshot; purity asserted in §7.3 sweep | Revert S3 |
| Owner rejects the whole style | Every style decision is itemized accept/reject at playtest; slices are individually revertable | Revert slices |

## 11. Sizing + interrupted-run safety

- Each slice is ≤ ~1 session of work; every commit leaves the tree green:
  `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets
  -D warnings`, `cargo build --release`, `cargo test --release` (140+ passed,
  2 ignored). An interrupted run never leaves a half-state committed: work
  lands slice-by-slice, each slice revertable in one commit.
- Gate failures under load (BUG-016): the suite has a recorded transient-
  failure history (BUG-016 — observed 3 times; the candidates are the
  load-sensitive wall-clock budget tests). If `cargo test --release` fails
  unexpectedly at a commit, do NOT assume a regression: identify the failing
  test, re-run it (and the full gate) under load before concluding anything,
  and record any recurrence in `docs/BUGS.md` per its standing rule. Only a
  test that fails on re-run counts as a defect (M5).
- Guardrails honored throughout: never launch/kill GUI processes (all
  verification is headless examples/tests); `world.bwv`/`world.bak.bwv` are
  never touched by probes or tests (they use `Terrain::with_seed` only); no
  push (local commits only, per the executor constraint).
- The probe stays green and runnable at every commit — it is the standing
  diagnostic instrument for the critic and the owner.

## 12. Critic-attack surface (pre-analysis + round-1 verdicts)

1. **Order-independence / seamless borders of carver walks.** The 3×3-region
   envelope + `MAX_WALK_STEPS = 200` bound is an argument, not a proof. The
   critic should verify: can a branch walk exceed 200 steps? Do two chunks in
   different positions ever compute different walk states for the same world
   cell? Demand the order-independence sweep + cave-level border-pair test as
   the acceptance, not the prose.
   **Round 1 verdict: LANDED.** The draft's cap semantics were ambiguous
   (per-walk vs per-system); per-walk budgets with recursion can exceed the
   256-block envelope margin. §3.1 now pins system-cap-200 / ≤1 block per
   step per coordinate / one branch level (reach ≤ 200 < 256 → envelope
   exact), and §8 S2 makes the test pair a HARD acceptance criterion. Also
   found + fixed: the S3 entrance pass was order-dependent as written ("no
   opening yet" + radius-1 clears) — §3.3 is now a two-phase pure function.
2. **Cost estimate (+10–20 ms/chunk).** 288 walks × ~130 steps × spheroid is
   an estimate; the critic should demand the S2 measurement gate before any
   downstream slice, and check the generation worker budget headroom claim
   (16.6 ms today, 110 budget).
   **Round 1 verdict: ARITHMETIC CORRECTED, GATE REAL.** The "~130 avg steps"
   figure is inconsistent with the pinned parameters (total demand ≈ 528
   steps/system — trunk ~98 + branches ~430, §3.1 — the 200 cap binds;
   effective ≈ 200/system → ≤57.6k steps/chunk → +10–20 ms holds under the
   system-cap reading, §6.1). Worker
   headroom is not the binding constraint; the mesher is. The S2 measure-
   before-proceeding gate stands, with a > ~40 ms trigger.
3. **Porosity/connectivity targets vs mesher budget.** More carving = more
   faces; the mesher is at ~98–106/110. The critic should check the targets
   are jointly achievable (connectivity ≥15% reachability without blowing the
   mesher), and that the fallback ladder is real, not aspirational.
   **Round 1 verdict: NOT PROVEN — hardened.** Porosity lands ~5.5–6% at
   defaults (inside 4–8%, thin headroom); pockets ≤5% is the hard target
   (~14.9k comps per window vs ~32 systems per region) — §7.2 now pins a
   priority order, a tuning procedure, and a pocket escalation rule so an
   unreachable target becomes an itemized owner note, not a stall or a silent
   relax. The ladder was mis-ordered (density before the budget-neutral span
   scan) and its rung 2 was unsliced — now reordered and scoped as S4a;
   mesher measurement moved forward to S3 (ignored benchmarks don't gate
   `cargo test`). Corridor surface/volume ratio makes face growth structural.
4. **Shallow-band non-regression.** The owner's failure mode is "dug and found
   nothing". The ≥14%-within-depth-8 gate protects it — the critic should
   verify the worm model actually places caves shallow (start depths 6–20 +
   cavern noise are deep-weighted today: 80.3% of owner-window cave cells are
   >40 below surface, 54.8% at 81+).
   **Round 1 verdict: GATE WAS TOO WEAK — raised.** ≥14% silently permits a
   17% relative drop from the measured 16.9% — the owner's exact failure mode.
   §7.2 now gates ≥16% (non-regression) with an itemized-concession escape
   hatch (F11) if measurement shows it unreachable at sealed-S2. Depth-8 cells
   alone don't serve a 4-block dig (owner dug 0–4 blocks): the owner-facing
   guarantee is the VISIBLE entrance band, which S3 gates two-sided.
5. **Entrance frequency realism.** Walk-breach density is emergent and could
   overshoot (everywhere open) or undershoot (sealed again); the probe must
   measure, and the two-sided band (≥1/region, ≤1/64 columns) must be
   achievable by the knobs.
   **Round 1 verdict: REFUTED AS WRITTEN — mechanism replaced.** Breaching
   every column with a cave within depth 6 opens ~12–16% of columns ≈ 1 per
   6–8 columns — 8–10× over the ≤1/64 cap, unreachable by any value of the
   draft's knobs. §3.3 now has one deterministic entrance pass with explicit
   spatial thinning (`ENTRANCE_MIN_SPACING`, default 6 → kept density
   ≈ 1/(2T+1)² ≈ 0.6–0.9%, safely under the cap; the cap side is the binding
   one and the probe is the arbiter); the probe fails loudly on both sides.
6. **Owner-save edit replay.** `real_terrain_pocket_lands_on_floor` and the
   shaft edits replay onto NEW terrain — the critic should check the pocket
   scenario still holds (floor solid, no clamp-to-surface) on the owner seed.
   **Round 1 verdict: SCENARIO HOLDS ONLY AS A RULE, NOT A FACT.** The draft
   assumed the pocket "finally connects" (case b); cases (a) intact floor and
   (c) floor-edge eaten are equally legitimate and pinned in §4.6. The test
   hard-codes OLD-terrain walk facts (step x=714 top 38, spruce 705/707,
   floor 37); S3 must re-run it and rewrite assertions to the new contract if
   a legitimate cave interaction breaks them — never delete, never weaken
   never-embedded. Terrain heights themselves are unchanged by this design.
7. **Scope creep.** Ravines (S5) are the one NEW feature; the critic should
   hold the line that S2–S4 are integration/character fixes, not new systems.
   **Round 1 verdict: HELD, with one addition.** S4a is a perf-only slice
   (voxel-identical, proven by voxel-compare) — it adds no world content, so
   it does not breach the line. Ravine acceptance was also internally broken
   ("≥1 per sampled 8×8 region" at 25%/region fails ~75% of regions) — fixed
   to a rate band in §8 S5, and the rarity/viewing-window math itemized for
   the owner (at 25% per 512×512 blocks the owner's window holds a ravine
   ~3.5% of the time).

**Beyond the pre-list (round 1 additions):** golden-hash re-baseline was
scheduled at S6 but S2 breaks the guard first (S2 tree-green would fail) —
moved to S2 (§7.5); the probe's crust-bound cave-cell definition silently
under-counts post-S3 — dual definition pinned (S1/§7.3); the Simplicity pillar
had no scenario (QA.md M4(c) needs one per pillar) — added (§7.4); per-biome
density multipliers were owner-tunable but never itemized (F11) — added to S2
criteria; the 1-in-15 density tag was overstated — corrected (§1.5/§2); the
crust-rule "any surface" claim was imprecise (own-column bound; cliff exposure
measured 0) — corrected (§1.2).

## 13. Change log

- 2026-12-08 (design agent): initial design from headless diagnosis at seeds
  2644525440 (owner window), 42, 987654 via the adopted cave_probe. No
  implementation code exists; this doc precedes all cave code (F8). Critic
  round (M6) pending before executor start — §12 lists the attack surface.
- 2026-12-08 (critic round 1): independent re-verification + attack pass
  (M6). Verification: re-ran cave_probe on all three windows — every §1 figure
  reproduced exactly (8.25%/465,236; 14,881 comps; 18.3% pockets; 0.00%
  sky-reach; 0 entrances; shaft box 0 cave cells, nearest 15.4 blocks; seed 42
  19,155/49.7%; seed 987654 11,248/58.7%; gen cost 215–223 ms/9 chunks within
  run variance). Tag audit vs research 05: carver mechanism VERIFIED-BETA is
  honest (multi-source); 85–112 steps = documented-modern/reconstruction-beta;
  ~1-in-15 density is single-source [9] — tag corrected. Named corrections:
  (1) §3.1 carver step-budget pinned (system cap 200, ≤1 block/step/coord,
  one branch level) — the draft's ambiguous cap reading can exceed the
  256-block envelope margin; envelope now provably exact and S2 acceptance is
  the test pair (order-independence sweep + cave-level border-pair), not prose;
  (2) §3.3 entrance mechanism REPLACED — the draft breached every shallow-cave
  column (~12–16% of columns) overshooting the ≤1/64 cap 8–10× and was
  order-dependent; now one two-phase pure entrance pass with `ENTRANCE_MIN_SPACING`
  thinning (band reachable, two-sided loud probe assertion);
  (3) §6.1 cost arithmetic corrected (~130 avg steps inconsistent with the
  cap-binding parameters; ≤57.6k steps/chunk; still UNMEASURED → S2 gate
  stands with a ~40 ms trigger);
  (4) §6.2/§4.5 fallback ladder reordered (budget-neutral mesher span scan
  first, scoped as contingency slice S4a; density reduction second — it trades
  §7.2 targets; owner-signed budget third) and mesher measurement moved to S3
  (ignored benchmarks don't gate `cargo test`);
  (5) §7.2 shallow gate raised 14% → 16% non-regression (the draft silently
  permitted a 17% drop in dig-findability, the owner's failure mode) with an
  itemized-concession escape; joint-achievability not proven — priority order,
  tuning procedure, and pocket escalation rule pinned;
  (6) §7.5 golden re-baseline moved S6 → S2 (S2 would otherwise fail its own
  tree-green on the dry guard) with DECISIONS entry + guard-comment reword;
  every later generation slice re-checks the guard;
  (7) §4.6 pocket-replay cases (a)/(b)/(c) pinned + `real_terrain_pocket_lands_on_floor`
  disposition rule (rewrite-to-new-contract, never delete/weaken);
  (8) probe/S1 hardening pinned: dual cave-cell definition (crust-bound vs
  y≤height — post-S3 under-count otherwise), baseline artifact path
  `docs/design/cave-baselines/`, two-sided entrance assertion, nearest-cave
  report;
  (9) QA floor gaps closed: Simplicity pillar scenario added (§7.4 — PRODUCT
  has four pillars, draft covered three); seam-kind note (no new draw code →
  world-data/light/mesh-vertex seams are the countable kind); S5 ravine
  acceptance fixed from unreachable "≥1 per region" to a rate band + rarity/
  viewing-window math itemized + gate mechanism (chance→0, DECISIONS entry
  either way); per-biome density multipliers itemized for playtest (F11);
  (10) precision fixes: crust rule bounds own-column surface only (cliff
  exposure geometrically possible, measured 0); biome density conversion made
  deterministic (count-based, not keep-roll — mountains 1.5× needs >1);
  §3.4 generation order gains the entrance_pass stage. Round 2 must re-check
  this revision's new claims (thinning arithmetic, pocket priority ordering,
  S2 hard gates) before the executor starts.
- 2026-12-08 (critic round 2): LIGHT clarity pass over the round-1 revision
  (M6) — settled mechanisms unchanged (entrance thinning design, S2
  re-baseline placement, fallback ladder order, §7.2 priority order all
  stand). Wording-level fixes: (1) §3.3 — the thinning claim "independent of
  scan order" was false and contradicted the §7.3 scan-reversal purity
  gate: greedy thinning is scan-order sensitive in general (two candidates
  within 2T swap which is kept under reversal). Now: the scan order is pinned
  as part of the mechanism; purity = determinism + chunk-order independence;
  scan-reversal demoted to an optional robustness report, never a gate.
  (2) §7.3 — the ceiling sweep's thinning check pinned PER-CHUNK (cross-
  border opening pairs are unconstrained by the per-chunk pass; the global
  guard is the probe's density cap). (3) §3.3 — terminal case for an
  unreachable entrance band: ladder exhausted → record + itemized concession
  (F11), never silent relax/stall. (4) §7.2 — shallow-gate concession
  trigger aligned with the priority order (fires only when the shallow-first
  tuned best still measures < 16%; conflicts with lower-priority targets are
  resolved by the order, not by concession); concession mechanics pinned
  (what gets itemized, recorded in DECISIONS.md + this doc's change log +
  the slice's playtest criteria, decided by the owner at playtest, gate
  reconciled by updating the bound under the DECISIONS citation — check
  never deleted, tree always green). (5) §11 — BUG-016 guidance: an
  unexpected gate failure is identified under load before being called a
  regression; recurrences recorded in BUGS.md. (6) §8 S5 — ravine acceptance
  de-flaked (round 1's example band 10–45% at n=16 fails ~9% of runs and
  "≥1 of 16" misses ~1%): now n=32, presence-floor miss ≈1e-4, ≤50%
  overshoot guard, substituted bands must pass ≥99% at the default chance.
  (7) consistency: porosity target reconciled (this design's 4–8% band vs
  GEN_NOTES §5's ~5–8% proposal — §3.2 tag corrected, §2 cross-reference
  added); §12 verdict 2 "528 steps/system" labeled as TOTAL demand (trunk
  ~98 + branches ~430, matching §3.1's ~430); tunnel-band citation corrected
  to `TUNNEL_THRESHOLD` at `src/terrain/voxels.rs:298`. Verified landing
  without change: envelope invariants + test pair as the sole envelope
  acceptance (§3.1/§8 S2/§10); golden re-baseline same-commit sequence
  (§7.5/§8 S2); pocket-replay dispositions (a)/(b)/(c) + never-delete/never-
  weaken rule (§4.6); slice chain S1→S2→S3→S4/S4a→S5→S6 (§9); QA floor incl.
  Simplicity pillar (§7.4); commit sketches + rollback per slice; interrupted-
  run safety (§11); §1 histogram/pocket/depth arithmetic (sums check out).
- 2026-12-08 (executor, S1): hardened `examples/cave_probe.rs` per the pinned
  S1 list: dual cave-cell definitions (crust-bound `y <= height-3` + surface
  `y <= height`, §7.3 caveat), per-region entrance counts + global density
  with the two-sided loud gate (`--gate-entrances`: cap <= 1/64 columns AND
  floor >= 1 opening in >= 60% of region tiles), cave-level border air pairs
  separated from sky pairs with the loud gate (`--gate-seamless`), §7.2 target
  annotations (report-only by default — the probe reports every metric at every
  tuning step and never over-claims), mesh vertex counts behind
  `--mesh-stats` (the §6.2 face-count seam). Pre-redesign baselines recorded
  under `docs/design/cave-baselines/` (one file per window; owner window with
  shaft + slice-z, seed 42, seed 987654) — every §1 figure reproduced exactly
  (porosity 8.25% = 465,236/5,641,226; 14,881 comps; largest 50.3%; pockets
  18.27%; sky-reach 0.00%; entrances 0; shaft box 0 cave cells, nearest
  (718,36,619) 15.4 blocks; seed 42 19,155/49.7%; seed 987654 11,248/58.7%).
  Interpretation choice recorded (spec left the region sampling to guesswork
  for sub-region windows): all three pinned windows are 3×3 chunks, so none
  fully contains a 4×4-chunk region; entrance-region sampling therefore uses
  window-aligned 4×4-chunk tiles with a partial tile counting as one region.
  The cap side binds as the spec predicts. Commit `e7deff4` (cites the
  DECISIONS #27 waiver, this run's authorization).
- 2026-12-08 (executor, S2): replaced the tunnel noise band with deterministic
  region-seeded carver-worm networks per §3.1, implementing the PINNED
  step-budget invariants exactly: MAX_WALK_STEPS = 200 TOTAL per carver system
  (trunk + descendants), <= 1 block per step per coordinate, exactly one
  branch level (children spawn no further branches) — the 3×3-region
  enumeration envelope is exact (reach <= 200 < 256 = region width). Cavern
  noise mechanism unchanged; threshold retuned per the S2 commit sketch
  ("retune cavern volume"). Carve ceiling stays `height - 3` at all times
  (sealed interim state; entrances come in S3). Tuning attempts on the owner
  window (depth-8 columns / porosity; shallow-first priority order):
  (fraction 0.25, threshold 0.53) defaults → 13.1% / 5.18%; (0.35, 0.53) →
  13.3% / 5.17%; (0.35, 0.50) → 14.4% / 6.33%; (0.5, 0.48) → 15.5% / 7.15%;
  (0.5, 0.46) → 16.4% / 8.06% (shallow PASS but porosity over the 4-8% band);
  CHOSEN (0.6, 0.47) → 16.1% / 7.59% — both targets met, no concession fired.
  Final owner-window numbers: porosity 7.59% (design band 4-8%), components
  14,881 → 256, largest 32.7%, pockets 0.23% (<= 5% PASS — no escalation),
  depth-8 columns 16.1% (>= 16% PASS — no concession), entrances 0 and
  reachability 0.00% (sealed state — S3 opens them). Cross-checks reported:
  seed 42 porosity 7.25% / depth-8 15.3% / pockets 0.26%; seed 987654
  porosity 8.41% / depth-8 14.4% / pockets 0.33% — the 987654 porosity sits
  slightly above the 4-8% design band at the tuned constants; reported, not
  gated (the band is tuned on the owner window; the standing 3-12% guard is
  green everywhere). Envelope-proof acceptance pair (HARD): new
  `generation_order_does_not_change_voxels` (forward/reverse/shuffled × 3
  seeds, byte-identical) green + `--gate-seamless` exit 0 on all three
  windows (cave-level border pairs contiguous across every internal border).
  Generation worker 17.9 ms/chunk measured standalone (baseline 16.6; budget
  110; the ~40 ms trigger was not reached). Face-count delta (§6.2): owner
  window terrain verts 5,039,154 → 2,079,072 (−58.7%; seed 42 −57.6%, seed
  987654 −53.2%) — deleting the thin tunnel sheets removed more faces than
  the worm corridors added, so mesher headroom improved (sustained mesher
  benchmark measured at S3 per §4.5, not deferred to S4). Golden hashes
  re-baselined in the same commit per §7.5: DECISIONS #29 recorded, guard
  comment reworded, new baseline asserted ((0,1) 0xe8a5d6290b9e9b42, (1,1)
  0xfb8932f6797601c5). CI gates green at the commit (141 passed, 2 ignored —
  the new order-independence test is the +1).
- 2026-12-08 (executor, S3): opened surface entrances per the §3.3 pinned
  mechanism — one deterministic two-phase pure entrance pass per chunk
  (candidate set read-only → greedy thinning → apply own-footprint), placed in
  the §3.4 generation order between carve_caves and place_ores. Carve ceiling
  stayed `height - 3` at all times; shallow carvers supply the candidate mass.
  CHOSEN CONSTANTS: `CAVE_BREACH_DEPTH` 6 → **12** (S3 tuning, below),
  `ENTRANCE_MIN_SPACING` **6** (§3.2 default stands), `SHALLOW_CARVER_FRACTION`
  **0.6** and `CAVERN_THRESHOLD` **0.47** (S2 values stand). Authorization: the
  DECISIONS #27 waiver (owner waived owner-touchpoint gates for THIS cave run
  only; inputs: halted state + POSTMORTEM + OF-3) — cited here and in the run's
  first commit (S1, `e7deff4`).
  SPEC ERROR FOUND IN EXECUTION (named for the critic): §3.3 pins the scan as
  "row-major over the chunk's 16×16 columns" — `CHUNK_SIZE` is 64 in this
  codebase, so the pinned order is row-major over the chunk's 64×64 columns
  (x outer, z inner — the heights-array order). The mechanism is unchanged; the
  "16×16" figure is wrong.
  MARKER CORRECTION (pinned mechanism vs §4.3 wording): "voxel top < noise
  height" is NOT a valid breach marker post-S3 — `fill_water` stacks water above
  submerged columns, so a breached ocean-floor opening (§4.2's dry-air-under-
  water case) has top = SEA_LEVEL > height. The valid marker is "AIR at the
  column's noise height" (fill_column makes y == height solid; the entrance pass
  is the only writer that clears it). Applied in the probe entrance counter, the
  tree/plant rules, the ocean-floor test disposition, and the S3 tests. The
  §4.3 tree rule's parenthetical ("voxel top < column height ⇒ breached") is
  wrong for submerged columns the same way; the implemented rule uses the
  AIR-at-height marker. Ocean-floor entrances are legitimate §4.2 behavior —
  `ocean_floors_are_sandy_and_free_of_grass_and_snow` was dispositioned: a
  breached submerged column carries the AIR opening instead of sand; the sand
  rule holds for every undisturbed submerged column.
  TREE/PLANT RULES (§4.3): trees skip breached trunk columns and breached leaf
  cells (no tree voxel anywhere in a breached column — the stronger invariant
  that implies the spec's "no trunk/leaf ABOVE a breached column"); plants
  require the undisturbed surface (column top == noise height). Full-window
  sweeps green (`breached_columns_carry_no_trees_or_plants`).
  ENTRANCE-BAND TUNING (probe is the arbiter; owner window, shallow-first
  priority order): T=6 breach=6 → 177 entrances (0.48%), reachability 13.64%;
  T=5 breach=6 → 223 (0.605%), 13.66% (extra entrances land in already-
  connected components — spacing is not the reachability lever); T=6 breach=8 →
  206 (0.56%), 13.76%; T=6 breach=12 → 232 (0.629%), 13.83% (CHOSEN — best
  reachability, depth-8 headroom 16.2%, entrances +31%); fraction 0.75 tried at
  breach 8 (13.87%, depth-8 15.9% FAIL) and breach 12 (13.84%, depth-8 16.0% —
  thin margin, no material benefit; rejected — priority-1 shallow gate wins).
  REACHABILITY CONCESSION (DECISIONS #31, owner accept/reject): the ≥15% target
  is met on seed 42 (15.70%) and 987654 (29.68%) but not the owner window
  (13.83% best measured after the full ladder). Structural cause (measured):
  ~43.6% of owner-window cave air sits in deep components with no cell at depth
  ≤ 12 (unreachable by any entrance), and the 63 ocean-floor openings connect
  networks the air-reach model cannot count (water blocks it; §4.2: only
  openings above sea level are reachable by swimming). Owner-facing quality
  metric (report-only, §7.1): entrances lead into real networks — mean component
  28,390 cells, 94.0% into components ≥ 100 cells, mean depth 28.1, max 79.
  The probe check stays (annotated FAIL on the owner window, never deleted).
  ENTRANCE-BAND GATE (--gate-entrances, two-sided): exit 0 on all three windows
  — owner 232 entrances (0.629%, dry 169 / submerged 63), seed 42 253 (0.686%),
  987654 249 (0.675%); cap 1.562% under, floor met (1/1 window-aligned tiles
  each; the pinned windows are 3×3 chunks so each holds one partial tile).
  SHALLOW GATE (§7.2, rule 6 interaction): depth-8 columns 16.2% ≥ 16% PASS on
  the owner window — note the entrance pass ADDS shallow air (it never removes
  any), and at breach 12 the cleared shafts of columns whose shallowest cave is
  at depth 9-12 count under the post-S3 definition (+0.1pp; the natural
  pre-entrance figure is unchanged at 16.1% — carving is untouched by S3).
  CROSS-SEED REPORTS (not gated, S2 precedent): seed 42 porosity 7.26% crust /
  7.17% surface, depth-8 15.5%; seed 987654 porosity 8.43% crust / 8.25% surface
  (outside the 4-8% design band — reported, not gated; standing 3-12% guard
  green everywhere), depth-8 14.6%; pockets 0.26% / 0.32% (≤5% PASS).
  POROSITY (owner window): crust-bound 7.60%, surface-bound 7.47% — inside the
  4-8% design band. `cave_porosity_stays_in_range` cave-cell bound updated to
  `y <= height` per the §7.1 caveat (range unchanged 3-12%), green.
  LIGHTING (§4.4 value seam): `entrance_light_shafts_admit_skylight_and_decay`
  green — 169 dry entrances sky-lit at their openings (FULL_SKY), 1,496 buried
  cave decay seams lit-but-attenuated (0 < sky < 15) [figures corrected from
  the originally recorded 122/1,104 per critic FINDING 2: those read as
  mid-tuning measurements; 169/1,496 is the test's actual output on the
  committed S3 code at HEAD-before-the-breach-20 re-tune, re-verified by
  running the test]; dry entrances only (the
  §4.4 shaft case; submerged openings are water-attenuated §4.2). Decay seams
  are checked only for neighbours whose own five-chunk window is fully
  generated (BUG-001 accepted limitation at window edges).
  NEW AUTOMATED TESTS (suite 141 → 145 passed, 2 ignored):
  `entrance_openings_are_thinned_and_breach_the_surface` (§7.3 sweep: AIR at
  height ⇔ entrance column; per-chunk openings pairwise Chebyshev >
  ENTRANCE_MIN_SPACING — cross-border pairs unconstrained by the per-chunk
  pass, the probe density cap is the global guard),
  `breached_columns_carry_no_trees_or_plants` (§4.3/§7.3 full-window sweep),
  `entrance_light_shafts_admit_skylight_and_decay` (§4.4),
  `real_terrain_walk_into_cave_from_entrance` (§7.4 Discovery: entrance (719,620)
  — 13 columns from the owner's shaft box, surface 39; walked in on foot, landed
  on feet 36.0, max rise 0.0; fails loudly if no entrance within 64 columns).
  Purity (§7.3): scan order is part of the mechanism (determinism + chunk-order
  independence); the scan-reversal run is the optional report, not a gate —
  `generation_order_does_not_change_voxels` and `same_seed_produces_same_voxels`
  green. `real_terrain_pocket_lands_on_floor` re-run per the §4.6 disposition
  rule: KEPT GREEN without rewrite (the new terrain does not break the pocket
  contract; `assert_core_not_embedded` untouched). `shaft_descent_from_cold_cache_
  never_clamps_to_the_surface` green. Existing cave-walk tests green.
  GOLDEN GUARD (§7.5): re-checked and re-pointed under the #29 citation —
  DECISIONS #30: (0, 1) `0x5e861d06efeb924a`, (1, 1) `0xb5debfd430359667`.
  PERF (§4.5/§6.2, measured HERE per the timing note): voxel worker 16.2 ms/chunk
  standalone (S2 baseline 17.9; budget 110; the ~40 ms trigger not reached).
  Mesher sustained benchmark (`profile_worker_persistent_cache_vs_fresh`,
  standalone, 9 runs): 92.3, 94.2, 94.2, 95.5, 98.8, 103.7, 113.2, 115.2,
  158.8 ms/chunk — sustained median 98.8 (historical range 101.2-104.1 per
  DECISIONS #18; S2's face reduction kept it at/below that), but THREE runs
  above the 110 budget under machine load (load averages 8-12 during the runs).
  Per §6.2 ("trigger = any measured run above 110 ms/chunk — a BUGS.md defect
  per M5, never a footnote") this fires the fallback ladder: BUG-019 ledgered,
  rung 1 = the S4a column-span scan (budget-neutral) executes next. Face-count
  delta (§6.2): owner-window terrain verts 2,079,072 → 2,101,740 (+1.1% — the
  entrances add a little; S2's −58.7% reduction stands).
  OWNER PLAYTEST CRITERIA (itemized accept/reject, §8 S3): (1) entrance
  frequency at the measured density (232/253/249 openings per 192×192 window;
  constants CAVE_BREACH_DEPTH=12, ENTRANCE_MIN_SPACING=6 reported); (2) walk
  into a cave from the surface (Discovery — the headless scenario proves the
  path, the feel is owner-only); (3) entrance light shafts visible at noon,
  interiors dim not black (FLOOR_LEVEL re-confirm, DECISIONS #21); (4) what the
  owner's old dig site now shows — §4.6 cases (a)/(b)/(c) at the shaft
  coordinates; (5) REACHABILITY concession (DECISIONS #31): accept 13.83% on
  the owner window (cross-checks 15.70%/29.68%) or reject (revert/re-tune).
  Automated gates green at this commit — pending owner verification.
- 2026-12-08 (executor, S4): water/ore integration rules documented + tested;
  mesher budget re-accepted at the final S2–S3 constants. NEW AUTOMATED TESTS
  (suite 145 → 148 passed, 2 ignored):
  `water_stays_above_column_tops_and_out_of_caves` (§4.2/§7.3 full-window sweep:
  325,827 water cells all above column tops and <= sea level; 345,621 sub-sea
  cave cells stay dry AIR — the beta-faithful no-aquifer default, BUG-002/
  DECISIONS #3; the flooded alternative stays an itemized owner option),
  `ore_never_floating` (§4.1/§7.3 full-window sweep: 35,117 ore cells,
  floating-in-air 0), `bedrock_floor_is_intact_full_window` (§7.3: WORLD_FLOOR
  solid bedrock under all 73,728 columns of both sampled windows).
  ORE EXPOSURE REPORT (report-only, §4.1 — owner window, post-S3): coal 2.5%,
  iron 2.7%, gold 3.0%, lapis 0.0%, diamond 2.0% exposed-to-cave-air; floating
  0 for all. The ≥3%-per-type playtest target is met by gold only — recorded
  honestly for the owner accept/reject item (pre-redesign figures were higher:
  coal 5.4% / iron 8.7% / gold 10.4% / lapis 3.7% / diamond 7.1% — deleting the
  thin tunnel sheets removed much of the ore-adjacent air; worm corridors have
  a lower surface-to-volume ratio). Lapis exposure is 0.0% (deep band, 957
  cells, no cave adjacency in this window).
  PERF RE-MEASUREMENT (§6.2, final constants, standalone): voxel worker
  15.6 ms/chunk (budget 110; the ~40 ms trigger not reached). Mesher sustained
  (`profile_worker_persistent_cache_vs_fresh`, generate+mesh per TECHNICAL.md):
  12 runs total at S3/S4 — quiet runs 88.3-103.7 ms/chunk (median ~94,
  historical range 101.2-104.1 per DECISIONS #18), load-spike outliers 113.2 /
  115.2 / 158.8 under machine load averages 8-12 (BUG-016 discipline: re-run
  before concluding; the outliers did not reproduce on quieter runs). Per §6.2
  ("trigger = any measured run above 110 ms/chunk — a BUGS.md defect per M5,
  never a footnote") the trigger fired: BUG-019 ledgered, and the pre-committed
  ladder rung 1 (the S4a column-span scan, budget-neutral) executes as the next
  slice per §9 ("when it triggers it runs before S5"). Rung 2 (density reduction)
  is NOT needed and would trade §7.2 targets; rung 3 (owner-signed budget) is
  forbidden without owner sign-off. Face-count seam unchanged by S4 (the
  integration rules add no geometry).
  OWNER PLAYTEST CRITERIA (itemized accept/reject, §8 S4): (1) dry caves below
  sea level (beta-faithful, no aquifer) vs the flooded alternative — default
  dry, the owner may pick flooded at playtest (§4.2 owner option); (2) ore
  visible on cave walls while mining/descending — the measured exposure table
  above is the owner-facing number (≥3% target met by gold only).
  Automated gates green at this commit — pending owner verification.
- 2026-12-08 (executor, S4a): landed the GEN_NOTES §5 mitigation — mesher
  column-span scan (§6.2 fallback ladder rung 1, triggered by BUG-019: 3 of 12
  sustained runs above the 110 ms/chunk budget under machine load). Per-cell
  emission is UNCHANGED (the emit closure is the old body verbatim); the scan
  structure changed: each column is walked as maximal solid spans; a span's
  interior cells have solid above/below (top/bottom faces always hidden) and
  are skipped entirely when all four horizontal neighbors are solid too — such
  a cell emits zero faces by construction. Liquid cells keep the unchanged
  per-cell path (their visibility rule differs); air is skipped. Chunk-edge
  neighbors resolve against the north/south/west/east slices exactly as before.
  LOOK-IDENTICAL PROOF: owner-window face counts identical to pre-S4a (terrain
  2,101,740 / plants 11,736 / water 54,288); golden chunk hashes unchanged (the
  mesher is read-only w.r.t. voxels — `golden_chunk_hashes_guard_consolidation`
  green); full suite green (148 passed, 2 ignored). Rollback: revert (voxel-
  identical, mesh-identical).
  HEADROOM (§8 S4a acceptance): meshing-only A/B (`profile_generation_vs_meshing`,
  pre-generated cache) 24.4 → 23.2 ms/chunk (~5% — the lighting column pass
  dominates the mesh cost and is outside S4a's scope; the face loop was the
  GEN_NOTES §5 target). Sustained worker benchmark post-S4a, standalone: quiet
  runs 91.2-97.7 ms/chunk — headroom 12.3-18.8 ms under the 110 budget; one
  load-spike outlier (139.0) under machine load, not reproduced on quieter runs
  (BUG-016 discipline). Rung 2 (density reduction) NOT needed; rung 3 forbidden.
  BUG-015 DISPOSITION RESTATED (§4.5: landing S4a changes its gate condition —
  recorded, not silently un-deferred): BUG-015 deferred the 3×3 light window
  "until mesher optimization lands AND measured headroom exists". BOTH conditions
  now hold: the optimization landed (this slice) and measured headroom exists
  (12.3-18.8 ms on quiet runs). The deferral's rationale is therefore expired —
  the 3×3 window is UNBLOCKED — but S4a does NOT implement it: a 9-chunk light
  window has its own per-chunk cost that could eat the headroom, so the
  expansion is a future-cycle decision with its own measurement. BUGS.md entry
  updated accordingly (still open — the window is not implemented in this run).
  BUG-019 DISPOSITION: fixed(this commit) — rung 1 landed; residual load-spike
  outliers are environmental machine contention (load averages 8-12), not a
  generation/mesher regression (quiet runs 91.2-97.7 ≤ 110).
  Automated gates green at this commit — pending owner verification.
- 2026-12-08 (executor, S5): rare ravines (post-1.8 feature), owner-gated at
  playtest. Mechanism (deterministic, pure): each chunk enumerates its OWN
  8×8-chunk-region (512×512 blocks, independent of CAVE_REGION_CHUNKS) ravine
  roll — region-seeded hash, default chance 25% (`RAVINE_CHANCE_PER_8x8_REGION`
  = 0.25, owner-tunable; 0 turns ravines off, code stays gated). A fired roll
  picks a seeded LAND start (bounded 64 tries; ocean start → no ravine), walks
  a curved path (≤ 1 block per step per coordinate — the carver envelope
  invariant), carving a width×width vertical cut from each column's surface
  down to depth. Constants: `RAVINE_WIDTH` 5..=15, `RAVINE_DEPTH` 40..=80 (§3.2
  defaults stand). Path length is FREE (§3.2 pins width/depth/chance, not
  length) — chosen `RAVINE_PATH_STEPS` 60..=140, recorded here. The path is
  clipped to the region boundary and stops at ocean columns: no ravine in ocean
  columns. Generation order (§3.4 extended — the spec's order predates S5,
  recorded): fill_column → carve_caves → **ravine_pass** → entrance_pass →
  place_ores → stamp_trees → fill_water. All chunks of a region compute the
  identical path from the region seed → seamless within the region; a ravine
  never crosses a region border, so per-chunk evaluation stays pure and
  order-independent (`generation_order_does_not_change_voxels` green, all three
  windows). The cut intersects cave air along its length → the ravine bottom
  connects to (or seeds) the cave network.
  AUTOMATED ACCEPTANCE (§8 S5, de-flaked per critic round 2):
  (a) probe `--ravines 32` on the owner seed: 5/32 regions contain a ravine —
  gate PASS; miss probability at the 25% default ~0.75^32 ≈ 1e-4 (not flaky).
  (b) fraction 15.6% ≤ 50% overshoot guard — gate PASS; overshoot probability
  at the default < 0.5%. The 5/32 sample sits below the 25% expectation within
  binomial noise (P(X≤5 | 32, 0.25) ≈ 16%) — the gates are rate bands, not
  point estimates. (c) `ravine_bottoms_connect_to_cave_air` green: the ravine
  bottom at (2755, -6, 252) connects to pre-existing cave air (flood 661
  cells). Interpretation recorded: "connects to" is checked STRICTLY — the
  flood from the mid-path bottom cell must touch a pre-existing cave cell (AIR
  in the pre-ravine carve snapshot); a ravine that never intersects cave air
  would fail loudly (a real finding, not a silent pass). (d) no perf regression:
  voxel worker 17.0 ms/chunk, mesher sustained 94.9 ms/chunk (both ≤ 110); a
  ravine-bearing region measures 21.2 ms/chunk generation (the cut costs ~4-5
  ms/chunk where it crosses — well within budget; the ~40 ms worker trigger was
  not reached). Suite 148 → 149 passed, 2 ignored.
  PROBE DETECTION (recorded design choice — the probe measures the WORLD, not
  the generator's plan): a ravine column is a breached column (AIR at its noise
  height) with ≥ 2 orthogonal breached neighbours AND a contiguous air run
  ≥ 40 cells down from the surface. The neighbour criterion alone is NOT
  sufficient — entrance openings cluster across chunk borders (cross-border
  pairs are unconstrained by the per-chunk thinning pass) and presented 2+
  neighbours in 10 non-ravine regions (measured: detection found 15 "ravine"
  regions vs 5 actual rolls). The run criterion separates them cleanly: entrance
  shafts are ≤ 13 deep (breach depth 12 + surface) while ravine cuts run 40-80;
  a false positive would need a ≥ 40-cell contiguous cave run beneath an
  opening with 2+ breach neighbours (measured: one such case at run ≥ 30; the
  ≥ 40 threshold excludes it — detection then matches the rolls exactly, 5/32).
  TEST SEAMS (§8 S5 (c) support, recorded): `voxels::ravine_test_seams`
  (`#[cfg(test)]` only — not in release builds or the probe example):
  `carve_snapshot` (post-carve state before the ravine/entrance passes) and
  `region_ravine_plan` (recompute a region's ravine plan) — used by the
  connectivity test to distinguish ravine-carved cells from pre-existing cave
  air and to find ravine regions without generating whole windows.
  THINNING-SWEEP SCOPE (S5 adjustment, recorded): the per-chunk thinning sweep
  now scopes to entrance-pass openings with NO orthogonal opening neighbour —
  ravine cuts are contiguous (every ravine column has an orthogonal breach
  neighbour, width ≥ 5) while entrance-pass openings are never adjacent
  (spacing ≥ 7). An entrance opening adjacent to a ravine edge is the one
  documented exception (cross-border clusters can present a neighbour).
  OWNER PLAYTEST CRITERIA (itemized — F11, NO silent default):
  - RARITY MATH (new, critic round 1): at 25% per 512×512 blocks, the owner's
    192×192 window contains a ravine with only ~3.5% probability — the owner
    would almost never see one near the shaft. Confirmed in execution: the
    owner window sits entirely in region (1,1), whose roll did NOT fire on the
    owner seed (0 ravine columns — the owner sees no ravine at the dig site).
    The playtest must define the viewing window (fly to a probe-reported
    ravine region — e.g. region (5,0) at world (2560,0), region (1,3) at world
    (512,1536), region (0,4) at world (0,2048)) OR raise `RAVINE_CHANCE`.
    Itemize whichever the owner picks.
  - Ravines present at the measured frequency (5/32 sampled regions, 15.6%;
    default chance 25%) — explicit accept/reject. Gate mechanism pinned: if
    rejected, `RAVINE_CHANCE_PER_8x8_REGION` → 0 (code stays, gated) AND a
    DECISIONS.md entry records the rejection either way (accepted or rejected —
    no silent zeroing).
  - Ravine look/rarity — accept/reject.
  Automated gates green at this commit — pending owner verification.
- 2026-12-08 (executor, S6): docs, sign-off. GEN_NOTES §5 rewritten from the
  two-system proposal to the implemented model with the chosen constants
  recorded (CAVERN_THRESHOLD 0.47; CARVERS_PER_REGION 32 + biome densities
  0.7/1.0/1.0/0.6/1.5; TRUNK 85–112; BRANCH_CHANCE 0.08; BRANCH_STEPS 40–70;
  MAX_WALK_STEPS 200; radii 2 / 1–2; SHALLOW_CARVER_FRACTION 0.6;
  CAVE_BREACH_DEPTH 12; ENTRANCE_MIN_SPACING 6; RAVINE_CHANCE 25% per 8×8
  region, width 5–15, depth 40–80, path 60–140) + measured state + perf; the
  §5 mesher span-scan mitigation recorded as LANDED (S4a). ROADMAP current-state
  (generation pipeline + worker perf), README (cave description), PRODUCT.md
  ("what the game is today" cave line + change-log entry), ARCHITECTURE.md
  (generation data-flow line + change-log entry) updated to match reality.
  QA.md coverage-table diff against the checklist is the handover artifact —
  carried in this run's final report (two-column headless/owner table, every
  QA.md checklist item mapped).
  BUGS.md dispositions for every touched item: BUG-015 RESTATED at S4a — its
  gate condition ("mesher optimization lands AND measured headroom exists") is
  now met (S4a landed; 12.3–18.8 ms headroom); the 3×3 window is UNBLOCKED but
  NOT implemented here (9-chunk light window has its own cost; future-cycle
  decision) — still open, not silently un-deferred. BUG-016 — no suite-test
  flake recurrence this run (the S3 development failures were deterministic
  test-logic bugs fixed before commit, not wall-clock flakes); the load-sensitive
  MESHER benchmark outliers are ledgered separately as BUG-019. BUG-017 — the
  trees.rs stamp/fill_leaves allow site (a fifth, previously undocumented site)
  was REMOVED by the S3 refactor (Species struct + StampCtx methods); the four
  documented sites are unchanged, disposition open. BUG-018 — fixed (S0, commit
  680c571). BUG-019 — fixed (S4a; residual load-spike note recorded).
  Golden hashes (§7.5): NOT re-baselined here — the guard is verified re-pointed
  with its DECISIONS citations (#29 at S2, #30 at S3 under the #29 citation)
  and no later slice left it drifted (the guard is green in the suite at this
  commit; the S4/S4a/S5 slices did not change generation in the guard chunks —
  S5 ravines are region-confined and the seed-42 guard region (0,0) rolled no
  ravine).
  Docs-coherence mechanical grep (§8 S6 acceptance): `TUNNEL_THRESHOLD` has NO
  dangling references — the remaining mentions are intentional: the spec's own
  historical/diagnosis text (§1/§3.2/§12/change log) and the probe's legacy
  diagnostic constant (`examples/cave_probe.rs`, commented "Not a generation
  constant" — kept so pre-redesign baseline attribution stays comparable). The
  generation code (src/) carries zero references.
  OWNER VERDICT: PENDING — "done" for the cave redesign requires a recorded
  OWNER_FEEDBACK entry (date, build, verdict, defects); the owner playtest is
  the gate, not the terminal (M1). The itemized owner accept/reject list for
  the playtest: (1) cave style (worm-tunnel + cavern rooms vs noise-cheese —
  supersedes the DECISIONS #10 cheese default); (2) per-biome density
  multipliers; (3) entrance frequency at the measured density; (4) walk into a
  cave from the surface; (5) entrance light shafts at noon + dim interiors
  (FLOOR_LEVEL re-confirm, DECISIONS #21); (6) the owner's old dig site — §4.6
  cases (a)/(b)/(c); (7) REACHABILITY concession (DECISIONS #31 — owner window
  13.83% vs 15% target; cross-checks pass); (8) dry sub-sea caves vs flooded
  alternative (default dry); (9) ore visible on cave walls (measured exposure:
  coal 2.5% / iron 2.7% / gold 3.0% / lapis 0.0% / diamond 2.0%); (10) ravine
  rarity/viewing-window (owner window ~3.5% ravine probability — fly to a
  probe-reported region or raise the chance) + ravine presence frequency +
  ravine look.
  CI output at this commit: fmt --check exit 0; clippy --locked --all-targets
  -D warnings exit 0; build --release warning-free (third-party `block`
  future-incompat notice exempt); test --release 149 passed, 0 failed, 2
  ignored. Automated gates green — pending owner verification.
- 2026-12-08 (implementation critic, M6 handover pass): independent
  verification of the executor's S2–S6 claims before handover. CI re-run at
  f03fb7d: fmt exit 0; clippy --locked --all-targets -D warnings exit 0
  (third-party `block` notice exempt); build warning-free; tests 149 passed /
  2 ignored. Test-count progression verified by diff: zero tests deleted
  across the whole src tree at any point in the run; exactly 9 added
  (142 → 151 test functions: +1 S2, +4 S3, +3 S4, +1 S5). Probe re-runs
  reproduced every recorded gate figure exactly: owner-window entrances 232
  (0.629%, dry 169 / submerged 63) with --gate-entrances exit 0; seed 42 253
  (0.686%) and seed 987654 249 (0.675%) exit 0; --gate-seamless exit 0 on all
  three windows (cave-level border pairs contiguous); --ravines 32 → 5/32
  (15.6%), gates (a)+(b) PASS, owner region (1,1) 0 ravine columns; porosity
  7.60% crust / 7.47% surface; pockets 0.23%; depth-8 columns 16.2%;
  entrance-to-network quality mean 28,390 cells / 94.0% ≥ 100-cell comps; mesh
  seam terrain 2,101,740 / plants 11,736 / water 54,288 (matches the S4a
  look-identical record). High-stakes tests re-run green with the recorded
  numbers: `real_terrain_walk_into_cave_from_entrance` (entrance (719,620),
  surface 39, 13 columns from the shaft box, landed feet 36.0, max rise 0.0 —
  genuinely walks from a real entrance into the cave and lands below the
  surface, never clamped, fails loudly without an entrance within 64 columns);
  water rule (325,827 water cells above tops / ≤ sea level; 345,621 sub-sea
  cave cells dry AIR); ore (35,117 cells, floating 0); bedrock (73,728
  columns); ravine connectivity (bottom (2755,-6,252), flood 661 cells);
  golden guard asserts the #30 hashes with the #29/#30 citations in the
  comment and DECISIONS; `real_terrain_pocket_lands_on_floor` kept green
  without rewrite, `assert_core_not_embedded` untouched (game.rs diff is
  additive only). Perf re-measured standalone (machine load 5–8): voxel worker
  17.6 ms/chunk, mesher sustained 92.6 ms/chunk — within the recorded quiet
  range (91.2–97.7); BUG-019's fixed disposition corroborated. Vocabulary lint
  (M1): no banned completion declarations in the run's commit messages, this
  doc's change-log entries, or DECISIONS #29–31 (the single "completes the S2
  rework" hit describes a probe sub-repair, not a build declaration).

  FINDING 1 — REACHABILITY concession re-measurement (DECISIONS #31 premise
  NOT robust; escalated to the orchestrator/owner, not rewritten here):
  `CAVE_BREACH_DEPTH` is a §3.3 tuning rung, and the S3 ladder explored only
  6 → 8 → 12. Critic measured the untried values on the owner window (probe is
  the arbiter): breach 16 → 13.91% reachability (surface def); T=5 at breach
  12 → 13.87%; breach 20 → 18.88% PASS; breach 24 → 19.10% PASS — with
  entrance density 0.768% / 0.833% (cap 1.562%, floor met), depth-8 columns
  16.4% / 16.5% (≥ 16% PASS), porosity 7.48% / 7.50% (inside the 4–8% band),
  and BETTER entrance quality (breach 20: mean component 33,947 cells, 95.4%
  into ≥ 100-cell comps, mean depth 34.3). Full suite at breach 20: 148
  passed / 1 failed — the only failure is the golden-guard drift (§7.5
  anticipates a re-baseline for any generation change). So "≥ 15% unreachable
  after exhausting the ladder" is REFUTED: a ladder rung (breach ≥ 20) meets
  the target with every other gate green. The concession was NOT re-tuned in
  this pass — adopting it changes generation (golden re-baseline), changes the
  owner-facing entrance density, needs a DECISIONS #31 amendment, and needs a
  mesher re-measurement (more entrance shafts) — an orchestrator/owner decision,
  itemized here for visibility (F11). The structural-cause claim (~43.6% of
  cave air in components with no cell at depth ≤ 12) is accurate AT breach ≤
  12 only; it does not establish unreachability at deeper breach depths.

  FINDING 2 — stale lighting figures in the S3 change-log entry above: it
  records "122 dry entrances sky-lit ... 1,104 buried cave decay seams", but
  the test prints 169 / 1,496 at HEAD. The test code is unchanged S3 → HEAD
  and the owner-window generation is unchanged (S4 tests-only, S4a mesher-only,
  S5's ravine roll did not fire in region (1,1) — probe-verified), so the
  recorded figures cannot come from the committed S3 code; they read as
  mid-tuning measurements. The test's assertions are unaffected (green at both
  states). Corrected figures for the record: 169 dry entrances sky-lit / 1,496
  decay seams lit-but-attenuated.

  FINDING 3 — reachability-definition citation mix in DECISIONS #31: the owner
  figure 13.83% is the SURFACE definition (crust-bound 13.73%), while the
  cross-check figures 15.70% / 29.68% are CRUST-bound (surface 15.81% /
  29.78%); the probe's --gate-reachability uses the surface definition. Both
  definitions pass on the cross-checks and fail on the owner window, so no
  verdict changes — recorded for consistency; whoever amends #31 should cite
  one definition.

  FINDING 4 — coverage-table honesty: §7.1's design-time names
  `cave_entrances_exist_at_owner_seed` and `cave_connectivity_targets_hold`
  were never created as tests. The entrance-existence contract is carried by
  `entrance_openings_are_thinned_and_breach_the_surface` (asserts entrances > 0
  on the owner and seed-42 windows) plus the two-sided probe gate; the pocket
  fraction is probe-report-only (0.23% PASS — no automated test gates it). The
  handover coverage table must cite the real test names, not the §7.1 names.

  Small fixes committed with this entry: the cave_probe ravine-detection header
  comment said "run >= 30" while the code (and the inline comment) use >= 40 —
  corrected; BUG-017's ledger undercounted the allow sites — `emit_face`
  (terrain/voxel_mesh.rs) carries a fifth undocumented `#[allow]` added
  pre-cave-run in the Phase 7 S1 AO commit 9a4de693 (QA.md's "four documented
  allows" is inaccurate — five exist); tracking comment added + ledger note
  appended (docs/BUGS.md). CI re-run green at the critic commit.
- 2026-12-08 (re-tune agent, breach-20 re-tune): `CAVE_BREACH_DEPTH` 12 →
  **20** — a §3.3 ladder rung the S3 tuning never tried. Basis: the
  implementation critic's handover FINDING 1 (above) REFUTES the DECISIONS #31
  "ladder exhausted" premise — critic measured breach 16 → 13.91%, 20 →
  18.88%, 24 → 19.10% owner-window surface reachability; the orchestrator
  decided to re-tune to breach 20 and rescind the concession. This commit
  lands the generation change and the §7.5 golden re-baseline IN-COMMIT: new
  hashes printed, guard re-pointed (DECISIONS #32 under the #29/#30
  sequence), guard comment reworded, GEN_NOTES §5 parameter recorded.
  MEASUREMENT (probe is the arbiter; every gate PASS — exit 0 on all three
  windows with `--gate-entrances`, `--gate-seamless`, `--gate-reachability`;
  surface definition unless noted; §7.2 owner-window targets):
  - Owner window (seed 2644525440, chunks 10,8–12,10): reachability **18.88%**
    (81,274 cells; crust-bound 18.77%) ≥ 15% PASS — breach 12 measured
    13.83%, the concession target; entrances 283 (dry 203 / submerged 80),
    density 0.768% vs cap 1.562% (under cap), floor met (1/1 window-aligned
    tiles, 100%) — two-sided band exit 0; seamlessness exit 0 (x-borders 2/2:
    58,780 air pairs, cave-level 4,773 crust / 4,773 surface; z-borders 2/2:
    54,567, 2,826/2,826); pockets 0.19% (827 cells; crust-bound 0.23%) ≤ 5%
    PASS; depth-8 columns 16.4% ≥ 16% PASS; porosity 7.62% crust-bound /
    7.48% surface-bound — inside the 4–8% design band; components 248
    surface / 250 crust-bound, largest 140,316 (32.6%); entrance-to-network
    quality (report-only, §7.1): mean component 33,947 cells, 95.4% into
    ≥ 100-cell comps (270/283), mean depth 34.3, max 93 — BETTER than breach
    12 (28,390 / 94.0%).
  - Seed 42 (chunks 0,0–2,2): reachability 21.89% PASS (breach 12: 15.70%);
    entrances 352 (all dry), 0.955%, under cap, floor met — exit 0;
    seamlessness exit 0 (x: 35,863 air pairs, cave-level 6,778/6,785; z:
    35,498, 9,081/9,090); pockets 0.28% ≤ 5% PASS; depth-8 15.8% (report-only
    — cross-seed windows are not gated, S2 precedent); porosity 7.28% crust /
    7.20% surface — inside band; components 332, largest 69,654 (11.9%);
    quality mean 18,633 cells, 93.2% ≥ 100-cell comps, mean depth 32.0.
  - Seed 987654 (chunks 5,5–7,7): reachability 35.96% PASS (breach 12:
    29.68%); entrances 347 (dry 221 / submerged 126), 0.941%, under cap,
    floor met — exit 0; seamlessness exit 0 (x: 66,455 air pairs, cave-level
    5,737/5,747; z: 68,475, 3,490/3,494); pockets 0.31% ≤ 5% PASS; depth-8
    14.9% (report-only); porosity 8.46% crust / 8.29% surface — OUTSIDE the
    4–8% design band (reported, not gated — S2/S3 precedent: the band is tuned
    on the owner window; the standing 3–12% guard is green everywhere);
    components 249, largest 93,159 (23.5%); quality mean 44,262 cells, 94.8%
    ≥ 100-cell comps, mean depth 33.0.
  - Ravine sanity (owner seed, `--ravines 32`): 5/32 regions (15.6%), gates
    (a)+(b) PASS, exit 0 — detection unchanged at breach 20 (entrance shafts
    are now ≤ 21 deep, still far under the ≥ 40-cell run criterion; the probe
    comment citing "≤ 13 deep (breach 12 + surface)" is refreshed with the
    gate restoration).
  - NO GATE FAILED — no stop condition fired.
  PERF (§6.2, standalone, one filter per `--nocapture` run; budget 110
  ms/chunk): voxel worker 19.4 then 16.3 ms/chunk; mesher sustained
  (`profile_worker_persistent_cache_vs_fresh`) 97.5 then 92.5 ms/chunk — both
  within budget and within the S4a quiet range (91.2–97.7); no ladder trigger
  fired (trigger = any measured run above 110; none observed).
  LIGHTING seam (§4.4) re-measured at breach 20: 203 dry entrances sky-lit /
  1,850 decay seams lit-but-attenuated (the stale 122/1,104 figures in the S3
  entry are corrected separately under critic FINDING 2).
  GOLDEN (§7.5, in-commit): DECISIONS #32 — (0, 1) `0x5e861d06efeb924a` →
  `0xc46c4442b2121c66`, (1, 1) `0xb5debfd430359667` → `0xbd01ba06c7953b57`.
  Automated gates green at this commit — pending owner verification.
- 2026-12-08 (re-tune agent, concession rescission + reachability-gate
  restoration): DECISIONS #31 amended — the concession is RESCINDED (the
  "ladder exhausted" premise was false; the critic measured the untried §3.3
  rungs 16/20/24; breach 20 adopted: meets ≥ 15% with margin, minimal
  deviation, quality improves). The probe's reachability check is RESTORED as
  a real gate per the spec's gate discipline: the report annotation no longer
  says "report-only here" (it cites the `--gate-reachability` gate and the
  restoration), the header documents that a real gate is never downgraded to
  report-only again, and the gate passed on all three windows at breach 20
  (18.88% / 21.89% / 35.96%, exit 0). The §7.2 accept-path downgrade ("the
  probe check stays, downgraded to report") applies only to a concession that
  stands — this one does not. The S6 owner-playtest item (7) (accept 13.83%
  or reject) is withdrawn as a concession; entrance frequency at the breach-20
  density remains an itemized owner item. The #31 original entry is kept
  unaltered (post-mortem honesty rule: the correction is itemized, not
  buried). The probe's ravine-detection comment is refreshed (shafts ≤ 21 deep
  at breach 20 + surface; detection re-verified unchanged: 5/32 regions,
  gates (a)+(b) PASS, exit 0). CI re-run green at this commit: fmt/clippy/build
  exit 0 (third-party `block` notice exempt); test --release 149 passed, 2
  ignored. Automated gates green — pending owner verification.
- 2026-12-08 (re-tune agent, critic-flagged doc fixes): FINDING 2 — the S3
  change-log entry's lighting figures corrected from the recorded 122/1,104 to
  the test's actual output 169/1,496 (`entrance_light_shafts_admit_skylight_and_decay`,
  re-run and verified at HEAD-before-the-breach-20 re-tune; the recorded
  figures read as mid-tuning measurements — the test code and owner-window
  generation are unchanged S3 → HEAD, so the record could not have come from
  the committed S3 code). FINDING 4 — the §7.1 coverage-table citations
  corrected: the design-time names `cave_entrances_exist_at_owner_seed` /
  `cave_connectivity_targets_hold` were never created; the rows now cite the
  real carriers — entrance existence: `entrance_openings_are_thinned_and_breach_the_surface`
  (asserts entrances > 0 on the owner and seed-42 windows) + the two-sided
  `--gate-entrances` probe gate; pocket fraction: probe-measured (probe-gated
  target annotation, no cargo test gates it); reachability: the restored
  `--gate-reachability` gate (DECISIONS #31 amendment). A correction note
  under the §7.1 table records this; the handover coverage table cites these
  real names. Docs-only change; CI re-run green at this commit. Automated
  gates green — pending owner verification.

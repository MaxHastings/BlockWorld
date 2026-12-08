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
  guarantees no cave cell is within 3 blocks of any surface, and nothing
  breaches the crust, so cave air is never connected to sky air.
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
| Trunk/branch structure: none (noise field) | Carvers walk 85–112 steps, swerving, branching; ~1-in-15 chunks started a system | VERIFIED-BETA (community reconstruction) |
| Sealed caves, 0 entrances | Cave air not separated from surface air; openings occurred naturally (cliffs, hillsides, ravines post-1.8) | Current violates; target VERIFIED-BETA |
| No ravines | Ravines arrived Beta 1.8 (absent in literal 1.7.3) | Ravine existence VERIFIED-BETA (post-1.8, [3][4]); our frequency DESIGN-JUDGMENT |
| Dry pockets under sea floor (no aquifer) | Beta carved through everything below the crust incl. underwater; no aquifer concept | VERIFIED-BETA (research 05 §3) |
| Chunk borders seamless (pure function) | Beta 1.7.3 had the MC-7196 flat-wall border bug, fixed in 1.8 | Current correct; must stay correct (post-bug behavior) |
| Order-independent generation | Beta populator order affected feature layout ([18]) | Ours is an improvement; must stay (TECHNICAL.md determinism rule) |

## 2. Target behavior (each tagged VERIFIED-BETA or DESIGN-JUDGMENT)

1. **Connected tunnel networks** — worm-style carvers with 85–112-step trunks
   and seeded branching, intersecting into a network; cavern noise rooms stay
   as volume. **VERIFIED-BETA** (mechanism + walk lengths: community
   reconstruction, research 05 §3 [9][10][11]; exact branch rates are
   reconstruction-quality). Density is ours: beta was sparser (~1-in-15 chunks
   started a system) — we keep generous volume for findability (GEN_NOTES §5
   porosity target 5–8% is **[proposed]**; DESIGN-JUDGMENT to exceed beta
   density because the owner's failure mode is "found nothing", not "too many").
2. **Surface entrances** — cave openings the player can see and walk into:
   shallow-starting worms breach the surface, plus a deterministic
   guaranteed-entrance pass over columns with shallow caves. How common:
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

Replace the **tunnel noise band** (|noise2| < 0.014, `src/terrain.rs:179`) with
**deterministic region-seeded carver walks**; keep the **cavern noise** carve
(Perlin > 0.53, unchanged initially) as the room-volume backbone:

- **Cave regions:** the world is partitioned into R×R-chunk regions
  (`CAVE_REGION_CHUNKS = 4` → 256×256 blocks). Region seed =
  `detail_hash`-style hash of (seed, region_x, region_z).
- **Carvers per region:** `CARVERS_PER_REGION` (base 32) × per-biome density
  multiplier sampled at the carver's start column.
- **Walk:** start at (random x/z in region, surface_height − start_depth);
  start depth is 3–7 for the shallow fraction (`SHALLOW_CARVER_FRACTION = 0.25`,
  the entrance knob) and 6–20 otherwise. Each step: seeded-RNG direction
  wander + advance 1 block; carve a **flattened spheroid** (horizontal radius
  2, vertical radius 1–2) at the walk position; trunk length 85–112 steps
  (VERIFIED-BETA), per-step branch chance `BRANCH_CHANCE_PER_STEP = 0.08`
  spawning a 40–70-step child walk, total steps capped `MAX_WALK_STEPS = 200`.
- **Carve ceiling/floor:** never at/below `WORLD_FLOOR` (bedrock intact,
  DECISIONS #5). Ceiling: `height − 3` in S2 (sealed interim state); raised to
  `height` (can remove the surface block → entrance) in S3 for shallow carvers,
  plus the guaranteed-entrance pass (§3.3).
- **Per-chunk evaluation:** each chunk enumerates the carvers of its own region
  plus the 8 surrounding regions (3×3 envelope — sufficient because any walk
  intersecting the chunk starts within `MAX_WALK_STEPS ≈ 200` blocks, and the
  envelope covers ≥256 blocks of reach) and carves only the cells inside its
  own footprint. Two chunks sharing a border compute the **same** walk from the
  same region seed → identical carving on both sides → seamless borders, and
  generation order never matters (each chunk's output is a pure function of
  the seed). This deliberately avoids beta's MC-7196 border bug ([13]) and its
  populator-order bug ([18]).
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
| `TRUNK_STEPS` | 85..=112 | no | VERIFIED-BETA [9][10] |
| `BRANCH_CHANCE_PER_STEP` | 0.08 | yes | DESIGN-JUDGMENT (branching documented [10]; rate reconstructed) |
| `BRANCH_STEPS` | 40..=70 | no | DESIGN-JUDGMENT |
| `MAX_WALK_STEPS` | 200 | no | DESIGN-JUDGMENT (enumeration envelope bound) |
| `CARVE_RADIUS_H` / `CARVE_RADIUS_V` | 2 / 1..=2 | yes | DESIGN-JUDGMENT (flattened spheroid [11]) |
| `SHALLOW_CARVER_FRACTION` | 0.25 | yes (entrance knob) | DESIGN-JUDGMENT |
| `SHALLOW_START_DEPTH` / `DEEP_START_DEPTH` | 3..=7 / 6..=20 | no | DESIGN-JUDGMENT |
| `CAVERN_THRESHOLD` | 0.53 (unchanged at first) | yes | existing DECISIONS #10 value |
| `TUNNEL_THRESHOLD` | **removed** (band deleted; worms replace it) | — | — |
| `CAVE_BREACH_DEPTH` | 6 | yes | DESIGN-JUDGMENT (guaranteed-entrance pass) |
| `RAVINE_CHANCE_PER_8x8_REGION` | ~25% (S5, owner-gated) | yes | DESIGN-JUDGMENT (existence VERIFIED-BETA post-1.8 [3][4]) |
| `RAVINE_WIDTH` / `RAVINE_DEPTH` | 5..=15 / 40..=80 | yes | DESIGN-JUDGMENT |
| Porosity target | 4–8% (test range 3–12% unchanged) | — | GEN_NOTES §5 [proposed] |

### 3.3 Entrance pass (S3)

After carving, for each column that has a carved cell at depth ≤
`CAVE_BREACH_DEPTH` and no opening yet, clear cells from the top of the shallow
cave up to the surface in a radius-1 neighborhood (deterministic: no RNG, pure
function of the column's own carved state). Shallow-starting worms breach
naturally by carrying the ceiling to `height`. Entrance density is then tuned
by `SHALLOW_CARVER_FRACTION` + `CAVE_BREACH_DEPTH` against the §7.2 targets; the
upper bound (≤1 per 64 columns) prevents a Swiss-cheese surface.

### 3.4 Composition with the existing generation order

`generate_chunk` order is preserved: fill_column → **carve_caves (new interior)**
→ place_ores → stamp_trees → fill_water. Ordering changes: none at the stage
level. Within carving: worm enumeration replaces the tunnel-band noise pass;
the cavern pass is unchanged. Trees gain a skip rule for breached columns
(§4.3). Water fill is unchanged (dry-cave rule, §4.2). Ores unchanged (placed
after carving, so cave walls can expose them).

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
101.2–104.1; DECISIONS #18). Acceptance and fallback ladder (§6.2): measure
both ignored benchmarks + face-count delta on the owner window; if over budget:
(1) reduce `CARVERS_PER_REGION`/radii (owner-tunable constants), (2) land the
mesher column-span scan optimization (GEN_NOTES §5 mitigation, deferred in
phase 4) as its own perf slice, (3) only then an owner-signed budget change via
a DECISIONS entry. **No silent budget raises** (M5).

### 4.6 Persistence and the owner's existing save

- `world.bwv` format unchanged (ADR #2 edit log). Same seed → the save loads,
  edits replay onto the NEW terrain (`insert_generated` replays the whole edit
  map). No migration, no save corruption, no backup rotation (seed unchanged).
- Consequences for the owner's save: their shaft edits replay; the pocket may
  now intersect a cave or sit near a new entrance (the dig site finally
  connects — the desired outcome). Underground terrain differs from the old
  generation below the crust; the owner only ever saw the pocket, so nothing
  they built is displaced. Regeneration (R) still clears edits (documented,
  tested behavior).
- Golden chunk hashes **will change intentionally** (caves live inside the dry
  guard chunks too) — re-baseline plan in §7.5.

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
- Worm enumeration estimate: 3×3 regions × 32 carvers = 288 walks/chunk,
  ~130 avg steps each, flattened-spheroid cells mostly early-rejected outside
  the chunk → estimated **+10–20 ms/chunk** (walk math ~5 ns/step; spheroid
  visits ~10–20 ns each). Net generation ≈ 12–26 ms/chunk — far under the
  110 ms worker budget, but the estimate must be **measured in S2 before the
  slice proceeds** (M5: measured stalls are defects).
- Acceptance: `profile_voxel_worker_generation` (`cargo test --release
  profile_voxel_worker -- --ignored --nocapture`) ≤ 110 ms/chunk sustained;
  recorded in the slice's change-log entry.

### 6.2 Mesher face-count budget + fallback ladder

- Faces grow with entrances + corridor walls. The mesher sits at ~98–106 of
  110 ms — thin. Face-count seam: `mesh.terrain.len()` (countable vertex
  count) measured on the owner window before/after; the delta is recorded.
- Acceptance: `profile_worker_persistent_cache_vs_fresh` ≤ 110 ms/chunk
  sustained, run standalone (QA.md automated gates).
- Fallback ladder (pre-committed, in order): (1) reduce owner-tunable density
  constants; (2) land the mesher column-span scan optimization (GEN_NOTES §5
  mitigation; the mesher scans all 304 y-layers per column — spans skip
  fully-enclosed solid runs) as its own perf slice; (3) owner-signed budget
  change via DECISIONS entry only. A measured stall above target is a BUGS.md
  defect, never a footnote (M5).

## 7. Verification strategy (QA.md floor, M4)

### 7.1 Feature→test mapping with countable seams

| Feature (PRODUCT pillar) | PROVEN headlessly (named seam) | OWNER-ONLY |
| --- | --- | --- |
| Connected cave networks (Discovery) | probe component histogram + pocket fraction ≤5%; `cave_porosity_stays_in_range` (3–12%); new `cave_connectivity_targets_hold` (flood-fill counts) | tunnel/room character reads classic |
| Surface entrances exist (Discovery/Readability) | probe entrance counter > 0; new `cave_entrances_exist_at_owner_seed` (countable: ≥1 opening in owner window) | openings visible at a glance |
| Walk into a cave on foot (Discovery) | new `real_terrain_walk_into_cave_from_entrance` (owner seed: find entrance near shaft region, walk-sim descent, rests on cave floor — master-plan Step 2c pattern); existing `walking_in_a_cave_rests_on_the_cave_floor` etc. stay green | the walk itself feels right |
| Entrance light shafts (Readability) | `light_probe` value seam: entrance cell sky > 0, strictly decaying with depth (new test); NOT naga syntax | shaft visibly bright at noon, interior dim not black |
| Cave darkness + torches | existing `light_probe_surface_bright_underground_dark`, `light_probe_near_torch_is_lit`; FLOOR_LEVEL naga validity (syntax only — presence NOT claimed from it) | dim silhouette, torch feel |
| Ore exposure (Tamperability) | probe exposure report per ore; new full-window sweep `ore_never_floating` (floating = 0) | ore visible from cave walls |
| Dry sub-sea caves | full-window invariant sweep: cave air below SEA_LEVEL under dry columns remains AIR; water only above column tops | underwater pockets look right |
| Ravines (S5, owner-gated) | probe ravine detection (≥1 per sampled 8×8 region); ravine-bottom cave connectivity test | rarity/look accept-reject |
| Chunk-boundary seamlessness | new cave-level border-pair test (below-crust air pairs across every internal border) + `generation_order_does_not_change_voxels` (order-independence sweep) | none |
| Bedrock intact | existing `bedrock_floor_is_unbreakable` + full-window floor-layer sweep | none |
| Edits replay on new terrain (Tamperability) | existing `real_terrain_pocket_lands_on_floor` stays green on new terrain; `same_seed_produces_same_voxels` green | pocket may open into a cave |

### 7.2 Connectivity / entrance acceptance targets (probe-measured, set from this design)

Measured at implementation on owner seed 2644525440 (window (10,8)–(12,10))
plus seed 42 and 987654 cross-checks; constants tuned to hit them:

| Target | Now | Acceptance |
| --- | --- | --- |
| Cave cells reachable from a surface opening | 0.00% | **≥ 15%** |
| Cave cells in components < 100 ("pockets") | 18.3% | **≤ 5%** |
| Largest component share | 50.3% | report (no gate) |
| Surface openings | 0 | **≥ 1 per 4×4-chunk region in ≥ 60% of sampled regions; ≤ 1 per 64 columns** |
| Porosity | 8.25% | **4–8%** (test range 3–12% unchanged) |
| Columns with cave within depth 8 | 16.9% | **≥ 14%** (non-regression: digging must still find caves) |
| Ore floating-in-air | 0 | **0** (invariant) |
| Bedrock at WORLD_FLOOR, all columns | intact | **intact** (invariant) |
| Cave cells above own column height | 0 (crust) | **0** (invariant; entrances remove the surface block, never air above it) |
| Worker budgets | 16.6 / ~106 ms | **≤ 110 ms both** (measured, standalone) |

### 7.3 Full-domain invariant sweeps (not lucky samples)

- Bedrock: every column in every sampled window, `WORLD_FLOOR` solid.
- Ceiling: every carved cell ≤ its own column's height (full window).
- Ore: every ore cell in the window has ≥1 solid neighbor (full window).
- Water: cave air below SEA_LEVEL under dry columns is AIR; water cells only
  above column tops (full window).
- Determinism + order-independence: same seed → identical voxels (existing);
  chunks generated in forward, reverse, and shuffled order → identical voxels
  (new; kills the beta populator-order bug class, [18]).
- Connectivity: flood-fill over the FULL window on all three seeds (not
  spot-samples); window-edge truncation reported alongside.

### 7.4 Real-owner-world scenarios (≥1 per pillar, QA.md M4(c))

- Discovery: `real_terrain_walk_into_cave_from_entrance` at seed 2644525440
  (entrance near the owner's shaft region; walk-sim descent; grounded on cave
  floor; never clamped to surface — foot-aware fallback preserved).
- Tamperability: owner pocket edits replay onto new terrain
  (`real_terrain_pocket_lands_on_floor` green; `shaft_descent_from_cold_cache_never_clamps_to_the_surface` green).
- Readability: probe ASCII vertical/horizontal slice dumps of the owner window
  committed as baseline artifacts (owner can eyeball: `cargo run --release
  --example cave_probe -- 2644525440 10 8 12 10 --shaft 706 717 633 635 35 48
  --slice-z 634`). PNG dumps via the `material_map` pattern are a possible
  follow-up, not required.

### 7.5 Golden-hash RE-BASELINE plan (cave hashes change intentionally)

- `golden_chunk_hashes_guard_consolidation` asserts dry-chunk hashes at seed
  42 ((0,1), (1,1)). Caves live inside those chunks, so BOTH dry guards change
  — intentional, exactly like the recorded ocean deltas (the test already has
  a "recorded, not asserted" precedent for intentional changes).
- At implementation: print the new hashes, record them in the test + a
  DECISIONS.md entry (owner-visible acceptance, per M3/M5 rules), and note the
  re-baseline in this doc's change log. The standing invariant becomes
  `same_seed_produces_same_voxels` + order-independence; the golden guard is
  re-pointed at the NEW baseline with a comment citing the DECISIONS id.
- `cave_porosity_stays_in_range` keeps its 3–12% range (new model targets
  4–8%); comment updated to cite this design doc.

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

- Harden cave_probe: per-region entrance counts; cave-level (below-crust)
  boundary air pairs separate from sky pairs; pocket-fraction and target
  reporting against §7.2; ASCII slice dumps retained.
- Record pre-change baselines (owner seed + 42 + 987654): porosity, component
  stats, reachability 0%, entrances 0 — committed as artifacts.
- Acceptance: probe compiles under clippy -D warnings; baselines committed; CI
  green. Owner criteria: none required (tooling); optional: owner eyeballs the
  ASCII slices (readability sanity).
- Commit sketch: `Harden cave_probe with connectivity/entrance acceptance
  reporting; record pre-redesign baselines`. Rollback: revert.

### S2 — carver-worm network replaces the tunnel noise band (class S)

- Implement region-seeded deterministic carver walks (§3.1); delete the tunnel
  band; keep cavern threshold 0.53 initially; ceiling stays `height − 3`
  (sealed interim state — entrances come in S3).
- Acceptance (automated): porosity 4–8% (`cave_porosity_stays_in_range`);
  determinism + order-independence green; pocket fraction ≤5% (probe, tune
  `CARVERS_PER_REGION`/radii); columns-within-depth-8 ≥ 14% (non-regression);
  generation worker ≤110 ms measured (§6.1) — **measure before proceeding**;
  face-count delta recorded (§6.2).
- Owner playtest criteria (itemized accept/reject):
  - **Cave style:** worm-tunnel + cavern-room networks replacing noise-cheese
    blobs/thin sheets — accept/reject (this supersedes the DECISIONS #10
    cheese default; record the verdict).
  - Measured porosity + component numbers reported at playtest.
- Commit sketch: `Replace tunnel noise band with deterministic carver-worm
  networks; retune cavern volume`. Rollback: single revert restores the noise
  carve (tree green).

### S3 — entrances + vegetation rules + entrance lighting (class S)

- Ceiling → `height` for shallow carvers; guaranteed-entrance pass (§3.3);
  tree skip rule for breached columns (§4.3); plant undisturbed-surface rule
  (§4.3); entrance-light tests (§4.4).
- Acceptance (automated): entrance density in §7.2 band (≥1 per 4×4 region in
  ≥60% of regions, ≤1 per 64 columns); surface-reachability ≥15%; no trunk/leaf
  voxel above a breached column (full-window sweep); plant count in breached
  columns = 0; entrance `light_probe` > 0 decaying with depth; existing
  cave-walk tests green; CI green.
- Owner playtest criteria (itemized):
  - **Entrance frequency** at the measured density — accept/reject (tunable
    constants reported).
  - **Walk into a cave from the surface** (Discovery pillar) — accept/reject.
  - **Entrance light shafts** visible at noon; interiors dim, not black —
    accept/reject (FLOOR_LEVEL value re-confirm, DECISIONS #21).
- Commit sketch: `Open surface cave entrances; skip trees over breaches;
  entrance light-shaft tests`. Rollback: revert (returns to sealed networks).

### S4 — water/ore integration + mesher budget acceptance (class S/I)

- Document + test the dry-sub-sea rule (§4.2); ore floating=0 sweep; ore
  exposure report; mesher face-count + both benchmarks measured (§6.2);
  fallback ladder pre-committed.
- Acceptance (automated): invariant sweeps green (§7.3); worker budgets ≤110
  measured standalone; CI green.
- Owner playtest criteria (itemized):
  - **Dry caves below sea level** (beta-faithful, no aquifer) vs the flooded
    alternative — explicit accept/reject (default: dry).
  - **Ore visible on cave walls** while mining/descending — accept/reject.
- Commit sketch: `Cave integration rules: dry sub-sea caves, ore-exposure
  invariant, mesher budget acceptance`. Rollback: revert (additive rules).

### S5 — ravines, owner-gated (class S)

- Implement behind `RAVINE_*` constants (§3.2): rare curved surface cuts
  (width 5–15, depth 40–80) on land only; ravine bottoms connect to or seed a
  cave network; no ravine in ocean columns.
- Acceptance (automated): probe detects ≥1 ravine per sampled 8×8 region at
  the default chance; ravine-bottom connectivity test; no perf regression
  (budgets re-measured); CI green.
- Owner playtest criteria (itemized — F11 lesson, NO silent default):
  - **Ravines present at the measured frequency** — explicit accept/reject;
    if rejected, the constants disable them (code stays, gated).
  - Ravine look/rarity — accept/reject.
- Commit sketch: `Add rare ravines (post-1.8 feature), owner-gated at
  playtest`. Rollback: set chance to 0 / revert.

### S6 — docs, re-baseline, sign-off (class I)

- GEN_NOTES §5 change log: chosen constants recorded (owner-tunable values
  from S2–S5 tuning); ROADMAP/README/PRODUCT/ARCHITECTURE updates; QA.md
  coverage-table diff against the checklist; BUGS.md dispositions for every
  touched item; golden-hash re-baseline + DECISIONS entry (§7.5); this doc's
  change log updated with critic rounds and the owner verdict.
- Acceptance: docs coherent (mechanical grep: no dangling `TUNNEL_THRESHOLD`
  references); CI green. "Done" for the cave redesign requires a recorded
  OWNER_FEEDBACK entry (date, build, verdict, defects) — the owner playtest is
  the gate, not the terminal (M1).
- Commit sketch: `Rebaseline cave docs and golden hashes; record owner
  sign-off`. Rollback: revert (docs only).

## 9. Parallelization

- S0, S1, S6: class I — could fan out, but this run is a single design agent +
  executor; serial is fine.
- S2–S5: class S (coupled generation/mesher/lighting) — serial, single owner
  (orchestrator/executor), per PROCESS.md. Dependency chain: S1 → S2 → S3 →
  S4 → S5 → S6. S5 is independent of S4 but sequenced after it (budget
  stability first).
- Critic round (M6) before the executor begins: re-run §1 measurements, attack
  every claim; corrections recorded in this doc's change log.

## 10. Risks and rollback

| Risk | Mitigation | Rollback |
| --- | --- | --- |
| Worm enumeration cost overshoots estimate | Measured gate in S2 before proceeding; density constants are owner-tunable | Revert S2 |
| Entrance density overshoots ("Swiss-cheese surface") | Upper bound ≤1/64 columns; `SHALLOW_CARVER_FRACTION`/`CAVE_BREACH_DEPTH` knobs; probe measures | Revert S3 |
| Entrance density undershoots (owner finds nothing again) | Guaranteed-entrance pass as floor; ≥1-per-region target gated in S3 | Revert S3 |
| Connectivity targets unreachable by tuning | Report honestly (no over-claim); tune carver count/length first; pocket target is the hard one | Revert S2 |
| Mesher budget blown by face growth | §6.2 fallback ladder, in order; never silent raises | Revert or density reduction |
| `real_terrain_pocket_lands_on_floor` breaks on new terrain | New terrain changes the pocket's surroundings; keep the test green or update it with justification in the slice change log | Revert S2/S3 |
| Golden-guard "regression" alarm | §7.5 re-baseline pattern exists (ocean-delta precedent) + DECISIONS entry | — |
| Walks crossing the 3×3 region envelope (seamless-border claim fails) | `MAX_WALK_STEPS = 200` bounds reach < 256-block envelope margin; order-independence + cave-level border-pair tests PROVE seamlessness, not assertion | Revert S2 |
| Owner rejects the whole style | Every style decision is itemized accept/reject at playtest; slices are individually revertable | Revert slices |

## 11. Sizing + interrupted-run safety

- Each slice is ≤ ~1 session of work; every commit leaves the tree green:
  `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets
  -D warnings`, `cargo build --release`, `cargo test --release` (140+ passed,
  2 ignored). An interrupted run never leaves a half-state committed: work
  lands slice-by-slice, each slice revertable in one commit.
- Guardrails honored throughout: never launch/kill GUI processes (all
  verification is headless examples/tests); `world.bwv`/`world.bak.bwv` are
  never touched by probes or tests (they use `Terrain::with_seed` only); no
  push (local commits only, per the executor constraint).
- The probe stays green and runnable at every commit — it is the standing
  diagnostic instrument for the critic and the owner.

## 12. Critic-attack surface (pre-analysis — attack these hardest)

1. **Order-independence / seamless borders of carver walks.** The 3×3-region
   envelope + `MAX_WALK_STEPS = 200` bound is an argument, not a proof. The
   critic should verify: can a branch walk exceed 200 steps? Do two chunks in
   different positions ever compute different walk states for the same world
   cell? Demand the order-independence sweep + cave-level border-pair test as
   the acceptance, not the prose.
2. **Cost estimate (+10–20 ms/chunk).** 288 walks × ~130 steps × spheroid is
   an estimate; the critic should demand the S2 measurement gate before any
   downstream slice, and check the generation worker budget headroom claim
   (16.6 ms today, 110 budget).
3. **Porosity/connectivity targets vs mesher budget.** More carving = more
   faces; the mesher is at ~98–106/110. The critic should check the targets
   are jointly achievable (connectivity ≥15% reachability without blowing the
   mesher), and that the fallback ladder is real, not aspirational.
4. **Shallow-band non-regression.** The owner's failure mode is "dug and found
   nothing". The ≥14%-within-depth-8 gate protects it — the critic should
   verify the worm model actually places caves shallow (start depths 6–20 +
   cavern noise are deep-weighted today: 80.3% of owner-window cave cells are
   >40 below surface, 54.8% at 81+).
5. **Entrance frequency realism.** Walk-breach density is emergent and could
   overshoot (everywhere open) or undershoot (sealed again); the probe must
   measure, and the two-sided band (≥1/region, ≤1/64 columns) must be
   achievable by the knobs.
6. **Owner-save edit replay.** `real_terrain_pocket_lands_on_floor` and the
   shaft edits replay onto NEW terrain — the critic should check the pocket
   scenario still holds (floor solid, no clamp-to-surface) on the owner seed.
7. **Scope creep.** Ravines (S5) are the one NEW feature; the critic should
   hold the line that S2–S4 are integration/character fixes, not new systems.

## 13. Change log

- 2026-12-08 (design agent): initial design from headless diagnosis at seeds
  2644525440 (owner window), 42, 987654 via the adopted cave_probe. No
  implementation code exists; this doc precedes all cave code (F8). Critic
  round (M6) pending before executor start — §12 lists the attack surface.

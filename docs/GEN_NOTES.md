# GEN_NOTES — generation parameters for the "Beta 1.7.3-feel" world

Status: APPROVED (delegated Dec 2026; `[proposed]` items tuned per phase, recorded
in the change log)
Date: Dec 2026
Sources: codebase audit (`docs/research/03-codebase-audit.md`), web research Dec 2026
(minecraft.wiki, minecraftmaps.com ore-distribution, gamedev.stackexchange, r/gamedev,
Caveworm repo, crates.io API), prior project knowledge.
Confidence tags: **[documented]** cited public source · **[community]** fan consensus/
reconstruction, verify before implementing · **[proposed]** our tunable suggestion ·
**[estimate]** from the audit, measure before trusting.

Legal: re-implement documented mechanics only; no Mojang code or assets.

## 1. World constants and sea level

- Grid: 64×64 chunks, Y −128..176 (`WORLD_FLOOR=-128`, `WORLD_HEIGHT=304`).
- Beta-era sea level: ~Y 64 in the 0–255 world **[community]**. Ours: measured
  histogram (seed 42, 360k columns) puts ~26.5% of terrain below Y 0 →
  **`SEA_LEVEL = 0`** chosen; no base-height retuning needed (land median ~40).
- Current elevations span −119..158; deep valleys become lakes/oceans once flooded —
  desirable, but distribution must be retuned (Phase 3) **[documented: ROADMAP Phase 3]**.

## 2. Biomes

Beta-era biome set per community reconstructions **[community — verify in Phase 2 design]**:
Ocean, Plains, Desert, Mountains, Forest, Taiga, Swampland, River, Jungle, Mushroom
Fields, plus snow variants. Core set we implement first **[proposed]**:

| Biome | Surface | Subsurface | Trees | Notes |
| --- | --- | --- | --- | --- |
| Ocean | sand / gravel patches | sand→stone | none | floor varies with depth |
| Plains | grass | dirt (3) | sparse oak | gentle relief |
| Forest | grass | dirt (3) | dense oak + some birch | |
| Taiga | grass | dirt (2) | spruce-dominant | existing spruce rules |
| Desert | sand | sandstone (3–4) | cacti (optional) | no grass/plants |
| Mountains | stone on steep slopes, snow above snowline | stone | sparse spruce | reuses existing rockline/snowline logic |
| Beach (derived) | sand | sand | none | band near sea level |
| River/lake (derived) | — | — | — | water-fill feature, not a placement biome |

Placement: temperature + humidity noise → biome ID thresholds, plus a continentality
term. We already generate `(moisture, temperature)` in `surface_variation`
(`src/terrain.rs`) — the biome map is a cheap extension of existing noise, faithful to
the beta-era spirit (temperature/humidity-driven) and to modern MC's parameter system
**[proposed]**. Determinism via existing seeded noise + `detail_hash`.

**Feel-target decision (Dec 2026, DECISIONS.md #10):** the verified literal 1.7.3 set
(Rainforest, Seasonal Forest, Forest, Swampland, Savanna, Shrubland, Taiga, Desert,
Plains, Tundra — `docs/research/05-beta-verification.md`) is NOT what we implement.
We target the post-1.8 classic feel people remember: the table above. Tree rules
(birch in Forest, spruce in Taiga) are confirmed by the verification report.

## 3. Terrain shape

Keep the existing 4-octave Perlin `shape_at` as the base (its look is liked), add
per-biome amplitude/offset modifiers: plains flatter, mountains taller, ocean floors
deeper **[proposed]**. This supersedes the old "terrain look identical" constraint
(ROADMAP Phase 2b).

## 4. Water behavior

- Static source bodies only (open question #3 in PRODUCT.md) **[proposed]**.
- Fill rule: after cave carving, fill AIR below `SEA_LEVEL` per column (simple rule
  first; flooded coastal caves are acceptable and MC-like; "ocean-connected only"
  flood-fill is a later refinement if it looks wrong) **[proposed]**.
- Water surface face slightly lowered (top at y+0.9) like MC **[proposed]**.
- Rendering: translucent pass, blends, no depth-write, excluded from shadow pass
  (audit §2) **[documented: audit]**.

## 5. Caves

- Community consensus: Minecraft caves are scaled 3D Perlin-noise carving ("cheese"
  caves; large cheese caves documented since pre-Classic on minecraft.wiki); tunnel/
  worm variants exist in clone implementations (Caveworm: simplex worms; CIS 460:
  Perlin-worm walks) **[community + documented sources]**.
- Implemented approach (cave-system redesign, `docs/design/cave-system.md`, S2–S5 —
  supersedes the two-system proposal below; DECISIONS #10 feel target stands):
  1. **Cavern noise rooms** — the volume backbone: Perlin `cave_cavern_noise` >
     `CAVERN_THRESHOLD` on the 2-voxel lattice with trilinear interpolation
     (mechanism unchanged since Phase 4; threshold retuned 0.53 → **0.47** at S2).
  2. **Carver-worm networks** (S2) — deterministic region-seeded walks replacing
     the former tunnel noise band (`TUNNEL_THRESHOLD` deleted): 4×4-chunk cave
     regions, `CARVERS_PER_REGION` = 32 × per-biome density (plains/forest/taiga/
     desert/mountains = 0.7/1.0/1.0/0.6/1.5, owner-tunable), trunk 85–112 steps,
     `BRANCH_CHANCE_PER_STEP` = 0.08 (branches 40–70 steps, exactly one branch
     level), `MAX_WALK_STEPS` = 200 total per system (the envelope bound),
     flattened spheroid carve (horizontal radius 2, vertical radius 1–2),
     `SHALLOW_CARVER_FRACTION` = 0.6 (start depth 3–7) / deep 0.4 (start 6–20).
  3. **Surface entrances** (S3) — one deterministic two-phase pure entrance pass
     per chunk: candidates = columns with a carved cell at depth ≤
     `CAVE_BREACH_DEPTH` (tuned 6 → 12 at S3 → **20** in the reachability re-tune, DECISIONS #31
      amendment / #32); greedy thinning at
     `ENTRANCE_MIN_SPACING` = **6** (Chebyshev radius, owner-tunable); apply =
     clear from the column's shallowest carved cell up to and including the
     surface block. Two-sided band gate (probe `--gate-entrances`): ≤ 1 opening
     per 64 columns AND ≥ 1 opening per 4×4-chunk region tile in ≥ 60% of tiles.
  4. **Ravines** (S5, owner-gated at playtest) — rare curved surface cuts per
     8×8-chunk region (512×512 blocks): `RAVINE_CHANCE_PER_8x8_REGION` = 25%
     (owner-tunable; 0 = off, code stays gated), `RAVINE_WIDTH` 5–15,
     `RAVINE_DEPTH` 40–80, path length 60–140 steps (free choice, recorded),
     land only, region-confined; the cut intersects cave air along its length so
     the bottom connects to (or seeds) the cave network.
- Constraints honored: carve ceiling `height − 3` at all times during the carve
  pass (the S2 sealed state); entrances/ravines replace the surface block at
  `y == height`, never above it; bedrock floor intact; static water never enters
  caves (no aquifer — sub-sea caves stay dry sealed pockets, beta-faithful).
- Measured state at the breach-20 re-tune (owner window, seed 2644525440):
  porosity 7.62% crust-bound / 7.48% surface-bound (design target 4–8%;
  standing test guard 3–12%); depth-8 columns 16.4% (≥ 16% non-regression);
  pockets 0.19% (≤ 5%); entrances 283 per 192×192 window (0.768%, cap 1.562%);
  reachability 18.88% surface-definition (≥ 15% target met with margin — the S3
  owner-window concession is RESCINDED, DECISIONS #31 amendment; cross-checks
  seed 42 21.89% / seed 987654 35.96%, both pass).
- Cost (measured at the breach-20 re-tune): voxel worker 16.3–19.4 ms/chunk;
  mesher sustained 92.5–97.5 ms/chunk after the S4a column-span scan (S5-era
  figures 17.0 / 94.9). Both ≤ 110 ms budgets (`docs/TECHNICAL.md`).
- Mitigation **landed** (S4a): the mesher scans per-column solid spans instead of
  all y-layers — interior cells with all-solid horizontal neighbors emit nothing
  and are skipped. Mesh-identical (face counts unchanged); the pre-redesign
  estimate below is superseded by the measurement above.
- Historical proposal (pre-redesign, kept for context): two systems carved in
  `generate_chunk` post-pass — caverns (noise > T1) + tunnels (second 3D noise
  band, |noise2| < T2); worm walks were deferred. Superseded by the carver-worm
  networks + entrance pass above (the tunnel band was deleted at S2).
- Historical cost estimate (pre-redesign, **[estimate: audit]**, superseded by
  measurement): +20–50 ms/chunk carving, +15–40% faces in carved regions. The
  measured outcome differed: deleting the thin tunnel sheets removed more faces
  than the worm corridors added (owner-window terrain verts −58.7% at S2; the
  S3 entrances added +1.1% back).

## 6. Ores

Documented pre-1.18 distribution (0–255 world, minecraftmaps.com "Ore Distribution by
Version") **[documented]**: "diamond and redstone in Y 1–15, lapis around Y 14, gold
below Y 32, iron below Y 64, coal everywhere below Y 128." Beta-era veins were random
per-chunk blobs **[community]**.

Our mapping to Y −128..176 (bedrock at −128), relative to `SEA_LEVEL = 0`
(chosen in Phase 3 from the elevation histogram; the earlier `SEA_LEVEL ≈ 24`
draft was superseded) — table reconciled with the implemented `ORE_TABLE`
(`src/terrain/voxels.rs`), sizes as implemented blob diameters:

| Ore | Band (Y) | Blobs/chunk | Implemented size |
| --- | --- | --- | --- |
| Coal | −128 .. SEA+24 | 8–14 | Ø6–10 |
| Iron | −128 .. SEA | 5–9 | Ø4–8 |
| Gold | −128 .. SEA−24 | 2–5 | Ø4–6 |
| Lapis | −128 .. SEA−48 | 1–4 | Ø2–6 |
| Diamond | −128 .. SEA−112 | 1–4 | Ø2–4 |

Replace stone/andesite only; allow air-exposed veins (visible ore = rewarding, beta-like).
Redstone omitted (no redstone mechanics in scope).

## 7. Bedrock

`WORLD_FLOOR` layer is a real `Bedrock` material and is **unbreakable** —
DECISIONS #5 (PRODUCT.md open question #5 answered: unbreakable floor layer at
`WORLD_FLOOR`). Implemented in `fill_column`; `is_bedrock` guards both breaking
and placement (consolidation Step 1.3). The optional MC-style noise fringe
0–3 layers above the floor is not implemented **[proposed, deferred]**.

## 8. Lighting

- Algorithm (standard voxel approach, MC-like): skylight = vertical columns at level 15
  through air, horizontal BFS falloff; block light = torches at 14, BFS decay 1.
  **[knowledge — standard technique]**
- Storage: two u8 layers would triple chunk memory (~89 MiB main / ~175 MiB worker,
  audit §4) **[estimate: audit]** → recommend MC-style nibble packing (sky 4 bits +
  block 4 bits per voxel, +1.19 MiB/chunk) **[proposed — ADR #1 candidate]**.
- Vertex attribute: `Vertex` has 12 unbound trailing bytes today (audit §2) — a free
  slot for light/AO data **[documented: audit]**.
- Worker transport gap: `BuildRequest` carries only voxel edits; light edits (digging,
  torches) need recompute-after-replay or light-in-request semantics — largest
  architectural change (audit risk #1) **[documented: audit]**.
- Night: skylight levels should dim with the day/night cycle — design decision in
  Phase 4 **[proposed]**.

## 9. Ecosystem recommendations

| Choice | Recommendation | Evidence |
| --- | --- | --- |
| Audio backend | **kira** 0.12.6 (native voice mixing, game-oriented); fallback rodio 0.23.0 | both released Oct 2026, actively maintained, MIT/Apache, cpal-based **[documented: crates.io API]** |
| SFX sources | procedural synthesis (zzfx-style) or CC0 packs — never MC assets | avoids asset licensing entirely **[proposed]** |
| Ambient occlusion | per-vertex AO from 3-neighbor corner sampling (side1/side2/corner → 0–3 occlusion), computed in `emit_face` using the 5-chunk window already held by the mesher | standard voxel technique; boundary-safe given existing neighbor access **[knowledge + audit §2]** |
| Textures | generate our own 16×16 set (procedural noise for stone/dirt/sand; hand-tuned grass/ore/log/leaves) — CC0 by authorship; vet CC0 packs on OpenGameArt/itch.io as alternates | legal rule in TECHNICAL.md; existing `res/blocks/` textures flagged for replacement |
| 3D noise | `noise` crate 0.9: Simplex/OpenSimplex 3D with manual octave accumulation (same pattern as existing `shape_at`); Perlin acceptable for caves (community says MC-era used Perlin-like noise) | dependency already present **[knowledge + community]** |

## 10. Implementation constraints (from audit)

See `docs/research/03-codebase-audit.md` for the full memo. Top items:
1. Block registry is the critical path — material matches are hardcoded in ≥3 places
   plus shader-generated material properties (audit risk #3).
2. `is_solid` treats any non-AIR as solid opaque — water/plant voxels require auditing
   every predicate (physics, collision, raycast, culling) (audit risk #4).
3. Worker budget (~69 ms/chunk today, ~80 ms boundary hitch) may not survive caves —
   mesher scan optimization may be a prerequisite (audit risk #2).
4. Collision is column-based, not 3D AABB — cave overhangs aren't collidable today
   (audit §7); decide in Phase 4 whether true AABB is in scope.
5. Persistence hooks already exist (`set_voxel` record + replay paths + viewpoint.rs
   format template); missing: save-on-quit hook, load-before-first-generation ordering,
   bounded edits map (audit §6).
6. Trees/plants are mesh-time overlays, not voxels — Phase 2b moves them into
   generation as breakable voxels (audit §1).

## 11. Verification plan

- Phase 2 design: cross-check biome placement rules against fan reverse-engineering
  write-ups (raise **[community]** items to documented where possible).
- Every **[proposed]** parameter gets playtest tuning in its phase; chosen values are
  recorded here via the change log.
- Sea level / ocean fraction / ore density verified with the `material_map` example
  and `--profile` during Phases 3–5.

## Change log

- Dec 2026: initial synthesis (Phase 0 spike; three web-research sub-agents were
  cancelled — research absorbed by the orchestrator via direct web search).
- Dec 2026: beta-verification findings folded in (DECISIONS.md #10): feel target is
  post-1.8 classic, not literal 1.7.3; cave style kept as noise carving by decision.
- Dec 2026: `SEA_LEVEL = 0` chosen from the elevation histogram (Phase 3 S1);
  ~26.5% ocean at seed 42, no base-height retuning needed.
- Dec 2026 (consolidation Step 9): §6 mapping fixed to `SEA_LEVEL = 0` (the
  `≈ 24` draft was superseded) and the ore table reconciled with the implemented
  `ORE_TABLE` — recorded diameters: coal Ø6–10, iron Ø4–8, gold Ø4–6, lapis
  Ø2–6, diamond Ø2–4. §7 bedrock is unbreakable per DECISIONS #5 (the noise
  fringe stays deferred).- Dec 2026 (cave-system redesign S2–S6): §5 rewritten from the two-system
  proposal to the implemented model — cavern noise rooms (threshold retuned
  0.53 → 0.47 at S2) + carver-worm networks (S2, replacing the deleted tunnel
  noise band) + surface entrance pass (S3, `CAVE_BREACH_DEPTH` tuned 6 → 12,
  `ENTRANCE_MIN_SPACING` = 6) + owner-gated ravines (S5, chance 25% per 8×8
  region, width 5–15, depth 40–80, path 60–140). Chosen constants recorded per
  the spec §8 S6 task; measured state + perf recorded; the GEN_NOTES §5 mesher
  span-scan mitigation LANDED at S4a (mesh-identical). Reachability concession
  on the owner window itemized in DECISIONS #31 (owner accept/reject at
  playtest). The pre-redesign proposal and cost estimate are kept as historical
  context; DECISIONS #10 (post-1.8 classic feel) stands.
- Dec 2026 (reachability re-tune, breach 20): `CAVE_BREACH_DEPTH` 12 → **20** —
  a §3.3 ladder rung the S3 tuning never tried (implementation-critic handover:
  breach 16 → 13.91%, 20 → 18.88%, 24 → 19.10% owner-window surface
  reachability; the "ladder exhausted" premise of DECISIONS #31 was false).
  The S3 owner-window reachability concession (13.83% vs ≥ 15%) is RESCINDED:
  at breach 20 the owner window measures 18.88% surface-definition (cross-checks
  seed 42 21.89% / seed 987654 35.96%), entrance density 0.768% / 0.955% /
  0.941% (cap 1.562%, floors met), pockets ≤ 0.31%, depth-8 columns 16.4%
  (owner window), porosity 7.62% crust / 7.48% surface (owner window, inside
  the 4–8% band) — all gates green on all three windows. Golden hashes
  re-baselined in-commit (DECISIONS #32, #29/#30 sequence); the probe's
  reachability check is restored as a real gate (DECISIONS #31 amendment).
  Automated gates green — pending owner verification.

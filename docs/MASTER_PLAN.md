# BlockWorld master plan

Status: DRAFT (planning artifact; a critic agent attacks and revises, then an
executor grinds it until playtest-ready)
Date: Dec 2026
Scope: respond to the product owner's post-consolidation playtest report —
(1) "it's laggy when I am playing", (2) "there are no caves … all weird and
black … two algorithms fighting … the heightmap … doesn't know to subtract",
(3) broad distrust ("tear some of this old code down and rewrite from
scratch … bad code, bad design"). This plan is aggressive where the evidence
demands it and honest where the evidence says the code is sound.

Companion docs: `docs/PROCESS.md` (gates), `docs/QA.md` (automated gates),
`docs/TECHNICAL.md` (budgets), `docs/ARCHITECTURE.md` (structure),
`docs/DECISIONS.md` (record new decisions), `docs/CONSOLIDATION_PLAN.md`
(the prior pass whose 130 tests are this plan's regression net).

---

## 0. The owner's exact world (reproduced, headless)

`world.bwv` is the ground truth (the brief's "seed 26445254" is a truncation of
the file's actual seed):

- **Seed 2644525440**, **18 edits** (not ~15), spanning x 706–717, y 35–48,
  z 633–635. Format `edit x y z material`; 255 = AIR.
- **4 AIR digs:** `(706,39,635)` (was SpruceLeaves), `(715,37,634)` (Dirt),
  `(715,38,633)` (Dirt), `(715,38,634)` (GrassTop).
- **14 Stone (material 3) placements:** `(715,38,635)`, `(715,39,635)`,
  `(715,40,635)`, `(716,40,634)`, `(716,40,635)`, `(717,40,634)`, and a vertical
  pillar `(717, 41..48, 634)`.
- Terrain at the site (seed 2644525440): a gentle grassy hillside, surface
  heights **31–40** over x 700–720 / z 628–640, andesite veins below, one tree
  at x 703–707 / z 634. The owner's structure is a **2-deep dug pocket** at
  (715, 37–38, 634) plus a side alcove (715,38,633) — **open to sky** (dug
  through the surface) — a stone platform, and an 8-block pillar at
  (717, 40–48, 634). The single floating block `(716,40,634)` is
  owner-placed against the pillar's side (legitimate, not a bug).

Every probe below ran against this exact seed and edit log via
`World::load("world.bwv")` → `Game::restore_world`.

---

## 1. Diagnosis (findings with evidence)

### D1 — The lag is main-thread chunk generation at chunk boundaries (MEASURED)

`Game::update` calls `Terrain::ensure_area_around(x, z, 1)` **synchronously on
the main thread every frame** (`src/game.rs:147`). That generates voxel chunks
on the main thread. Measured headlessly at seed 2644525440:

| Work | Cost | Where |
| --- | --- | --- |
| Cold `chunk_voxels` (generate) | **14–26 ms/chunk** (mean 18.5, 5 samples) | `src/terrain.rs:185` |
| Chunk-boundary crossing (3 new chunks enter the 3×3 window) | **74.3 ms at x=704, 75.3 ms at x=768** | `ensure_area_around` sweep |
| Cold start (spawn, 9 chunks) | **155 ms** | first `update` |
| Worker mesh (`build_chunk_mesh`, persistent cache) | **103.7 ms/chunk** (budget 110) | off-thread |
| `light_probe` (break particles) | **13.7 ms** one-shot | `src/main.rs:209` |

The worker mesher is **not** the lag: `ChunkCache::update` (`src/render/chunks.rs:121-163`)
is fully async — one request at a time over an mpsc channel, results drained with
`try_recv`, uploads are small buffer copies. It never blocks the main thread. At
flight speeds faster than the worker's throughput the world shows **holes**
(missing chunks) — a visual artifact, not a stall.

**Verdict:** the dominant, reproducible main-thread stall during movement is the
synchronous `ensure_area_around` generation — ~75 ms frozen every chunk-boundary
crossing (every ~16 s walking, every ~3.2 s flying, every ~0.3 s shift-flying),
plus a 155 ms freeze at spawn. This matches the documented "~80 ms main-thread
hitch" (`docs/TECHNICAL.md:19-20`) and is now **measured headlessly**, closing
the gap that consolidation left as an H-task observation (finding N9). **Critic
round 1 re-measured and confirmed:** crossings 63–80 ms at all three speeds, cold
spawn 161–178 ms, generation 12–29 ms/chunk (mean ~21), mesher 105.8 ms/chunk —
same order, claim stands.

**Fixable without rearchitecting — with one caveat (critic round 1).** Move voxel
generation off the main thread (a dedicated worker mirroring the mesher pattern)
and let physics use the heightmap fallbacks until voxels arrive. The `is_solid`
fallback ("solid below the heightmap", `src/terrain.rs:212-223`) is sound for
collision, but `walk_support`'s fallback (`src/terrain.rs:334`) returns the
**surface** regardless of the feet — a player below the surface in an ungenerated
chunk is clamped up to it (a teleport). The fallback must be made foot-aware (see
Step 1). See Step 1.

### D2 — Physics: a real epsilon-stuck regression, plus a latent embedding bug

**The epsilon-stuck bug (MEASURED, permanent).** `walk_support` snaps
`position.y = support + EYE_HEIGHT` (`src/terrain.rs:313-335`), so next frame
`feet_y = position.y - EYE_HEIGHT` can land a hair **below** the true integer:

```
(3.0 + 1.7) - 1.7 = 2.9999998   (bad)
(4.0 + 1.7) - 1.7 = 3.9999998   (bad)
(0,1,2,5,11 + 1.7) - 1.7        = exact
```

A survey of all **304** world heights (`WORLD_FLOOR -128 .. WORLD_CEIL-1 175`):
feet snap **below** the integer at **heights 3, 4, 63, 64**; height **15 snaps
above** it (`15.0000010`); the rest are exact. `can_occupy`'s auto-step test is
`(by + 1) <= step_limit` (`src/game.rs:267`) — an **exact boundary equality** for
a 1-block step (step top = feet + 1). But a bad height does **not** automatically
stick: there is a **second rounding**. `step_limit = feet + 1.0` must also stay
below the step top for the step to be treated as a wall. At heights 4 and 64 that
addition rounds back **up** to the exact integer (`step_limit = 5.0 / 65.0`), so
the step stays climbable; only at **heights 3 and 63** does `step_limit` stay
below the step top (`3.9999998 / 63.9999962`), so the step is treated as a wall
and the player is **permanently stuck** (position re-snaps to the same epsilon
every frame). Measured step sweep over −100..=100 (craft a 1-block step, walk up
it): **stuck = {3, 63}**, identical at dt=0.05 and 60 fps — *not* {3, 4, 63, 64}.
Measured: walking +x at z=634 freezes at **x=652.70, feet=2.9999998** (589 of 600
frames stuck) — the owner's shoreline, height 3. This is a
consolidation regression (Steps 3.1/3.2): the scenario tests
(`a_one_block_step_is_auto_climbed`, `src/game.rs:797-824`) only use heights
10–14, and 11 happens to be exact, so the bug slipped through. It matches the
owner's "stuck / doesn't know to subtract" experience on foot near sea level.

**The latent embedding bug (MEASURED, currently masked).** Swimming into a
4-block sheer cliff from water: the player enters the cliff column (the
`WATER_STEP_HEIGHT = 2.5` exemption allows cells whose top ≤ feet + 2.5), then
`walk_support` lifts them to feet 3.0 — **embedded inside the sand column**
(body overlaps solid cells y=3, y=4). Two wrong behaviors bracket this:

- **Without epsilon (current code):** the player is frozen inside the rock
  forever. The test `a_deep_water_cliff_stays_unclimbable` (`src/game.rs:900-912`)
  passes *only* because `y=4.7 < 5.7` — it never checks that the player is
  embedded in solid. Masked bug.
- **With a blanket epsilon:** the player escapes upward and stands on the cliff
  top (measured `y=6.7`) — the test **fails** ("a 4-block cliff should be
  unclimbable; got y=6.7"). The 4-block cliff becomes climbable from the water.

Neither behavior is correct. **The fix must repair the collision model, not just
add epsilon.** Verified fix model (checked against every existing physics test):
`can_occupy` computes the candidate lift at the destination (highest support
whose top ≤ feet + step_height + EPS), then checks the destination body **at the
lifted feet level** for solid intersection; block if it intersects. `walk_support`
applies the same EPS to its scan start. This climbs 1-block steps at *all*
heights (fixes D2-stuck), blocks entry into a sheer cliff (player stays in the
water), still climbs a 2-block beach (lift lands on the beach top with headroom),
still blocks a 2-block wall, and leaves water exit unchanged. **Critic round 1
independently implemented and ran this model:** all 32 `game::tests` pass, the
step sweep reports **0 stuck heights** (both timesteps), the water cliff stays
unclimbable (player ends in the water, `embedded=false`, y=3.06), and the beach
climb-out still lands on the shore top. The model is viable; see Step 2a for the
one design choice it leaves open (which destination column sets the lift).

**Steep-slope sailing (feel, not fatal).** On slopes steeper than 1:1 (measured
a 2:1 section at z 596–612), walking downhill is a continuous free-fall/bounce
(grounded flickers, velocity grows to ~-11 then re-lands) because the support
drops away faster than the player falls. Not a crash; a feel item (owner tuning).

**Verified sound (no action):** no fall-through (`walk_support` catches the floor
everywhere; bedrock floor intact), no teleport, spawn works
(`ground_surface(0,0)=16`, player lands), swim physics engages on water entry
(velocity clamps to SINK_SPEED). The player who walked the owner's hillside
downhill reached the ocean and swam correctly.

### D3 — The underground is caves that are literally pitch black (design + defect)

- **Caves exist but not at the pocket.** Porosity in the owner's 3×3 window is
  **8.25%** (465,236 air cells below crust of 5.6M). The nearest natural cave
  cell to the pocket is **(718,36,619), 15.3 blocks away**; the pocket is **not
  connected to any cave** (BFS through air found no path to natural cave cells
  below the crust). So "there are no caves" at the dig site is true — but caves
  are all around the region.
- **Light 0 renders pure black.** The shader computes
  `brightness = max(sky, block) / 15.0` and `lit = albedo * ao * (ambient+sun+moon)
  * brightness` (`src/terrain.wgsl:180-182`). At light 0, brightness = 0 → lit =
  0 → **pure black**, and `visibility = 1 - smoothstep(260, 430, distance)` = 1
  inside 260 blocks (`src/terrain.wgsl:185`) so even fog doesn't show. There is
  **no minimum brightness floor** — caves are literally invisible, not merely dark.
- **The phase-4 design's own words are violated:** "Caves ship with light because
  pitch-black caves without torches are unplayable"
  (`docs/design/phase-4-caves-light.md:6`). The zero-brightness formula delivers
  exactly the unplayable pitch-black the design warned against.
- **The owner never placed a torch** (no Torch edits in `world.bwv`), so there was
  nothing to see underground. The owner's own pocket is **open to sky** (skylight
  15 at the dug cells) — it is lit, not black. The "weird and black" is the
  natural caves away from the pocket.
- **Torches work in sealed caves** (range 14, crosses chunk borders —
  `torch_lights_the_dark`, `torch_light_crosses_chunk_border`, both green).

**Verdict:** darkness is by design (no skylight below the surface), but **pure
black with no floor is a defect** against the documented intent. Fix = a small
shader brightness floor so caves are dimly visible (a silhouette), preserving
"caves are dark" while making them playable. See Step 2b.

### D4 — Edit replay is sound; "two algorithms fighting" is disproved as a generation/replay bug

All 18 edits replay correctly through `World::load` → `Game::restore_world` →
`Terrain::chunk_voxels` (`src/terrain.rs:185-200`, edits replayed **last**, after
fill/caves/ores/trees/water). The resulting geometry is sane: pocket floor solid
below and open to sky; the only floating block is owner-placed against a face;
no plants inside digs (the voxel gate, `src/terrain/voxel_mesh.rs:465-499`,
rejects plants over dug columns). The heightmap-vs-save interaction the owner
suspected does **not** diverge: edits replay correctly onto regenerated terrain,
and the heightmap fallback is only consulted for *ungenerated* chunks, which
`ensure_area_around` pre-generates at radius 1 around the player every frame —
so physics never sees a stale heightmap where the player is. The "two algorithms
fighting" intuition maps onto the **real** defects: the epsilon-stuck physics
(D2) and the pitch-black caves (D3), not generation.

### D5 — Water at the shaft: dry (verified)

**0 water voxels at y 20–60** in the owner's 3×3 window. The shaft (y 35–48) is
above `SEA_LEVEL = 0`, so `fill_water` (`src/terrain/voxels.rs:261-278`, fills
only AIR below sea level) never touches it. Caves below sea level do flood (by
design, `docs/GEN_NOTES.md` §4), but the owner's site is dry. No action.

### D6 — Mesh size and GPU-side cost (NOT measurable headlessly — H task)

- Meshes are **280K–670K vertices/chunk** (mean ~430K × 56 B ≈ 24 MB/chunk). At
  view radius 6 (~150 chunks) that is a potential **~3.6 GB** of GPU buffers.
- Terrain `visible_distance = INFINITY` (`src/render.rs:172`) draws geometry
  **past the fog end** (430 blocks, `src/terrain.wgsl:185`) — wasted draws.
- `Vertex` carries dead fields `block_x/y/z` (`src/terrain/mesh.rs:16-18`) —
  **12 wasted bytes/vertex (21% of the stride)**, never read anywhere.
- Worker budget is thin: **103.7 / 110 ms**.

GPU frame cost cannot be measured headlessly (no display in the executor
environment). The `--profile` flag samples GPU timestamps every 30 frames
(`src/render.rs:684-720`) — that is an **H task** (orchestrator/product owner).
Candidate fixes (distance culling at the fog end, vertex trim, mesher column-span
scan) are gated on that measurement. See Step 4.

---

## 2. Architecture audit — subsystem verdicts

Fresh-eyes read of all of `src/` and `docs/`. Verdicts are KEEP / REFACTOR /
REWRITE, each with reproducible evidence. **AGGRESSIVE means no glue fixes on
condemned subsystems; HONEST means not condemning what the evidence shows is
sound.** The honest headline: **no subsystem needs a rewrite from scratch.** The
owner's "tear it down and rewrite" intuition is not supported by the evidence —
the Rust core is the soundest part of the project. The real problems are four
specific defects (D1 lag stall, D2 physics bugs, D3 zero-light floor, D6/D7 dead
code), each with a bounded fix.

| Subsystem | Verdict | Evidence |
| --- | --- | --- |
| **Voxel core** (`terrain/voxels.rs`, `material.rs`, `map.rs`, `blocks.rs`) | **KEEP** | Determinism green (`same_seed_produces_same_voxels`); golden chunk hashes stable through consolidation (`golden_chunk_hashes_guard_consolidation`); edit replay verified (D4); memory bounded (1.25 MB/chunk, radius-2 retention). Sound. |
| **Generation pipeline** (`voxels.rs` fill/caves/ores/trees/water) | **KEEP** | Porosity 8.25% in range (`cave_porosity_stays_in_range` 3–12%); water only below sea level (D5); caves verified; golden hashes green; "two algorithms" disproved (D4). The mesher's full-Y scan is a perf nit (D6), not a correctness issue. |
| **Lighting algorithm** (`terrain/light.rs`) | **KEEP** (algorithm) / **REFACTOR** (shader floor) | Skylight/torch/water tests green; `light_probe` verified. The defect is the **shader's zero brightness floor** (D3), a one-constant WGSL change — not the light engine. |
| **Meshing** (`terrain/voxel_mesh.rs`) | **REFACTOR** (perf only, gated) | Correctness tests strong (culling, AO, vegetation gates, face counts). Perf: 103.7/110 ms thin margin, 280K–670K verts/chunk, full-Y scan. Refactor only if Step 4 measurement demands it; do not touch correctness. |
| **Rendering** (`render.rs`, `render/*`, shaders) | **REFACTOR** | Pipeline structure sound (passes, shadow cascades, highlight — tested). Defects: `visible_distance = INFINITY` (D6), dead `Vertex` fields (D6), zero-light floor (D3). GPU cost unmeasured → measure first (H task). |
| **Physics** (`game.rs` + `terrain.rs` walk_support) | **REFACTOR** | Measured regression (D2): epsilon-stuck + latent embedding. The collision *model* (AABB + support-below-feet) is sound and 130 tests are its net; the bugs are numerical/model-boundary, fixable surgically. **Not a rewrite.** |
| **Persistence** (`world.rs`, `viewpoint.rs`) | **KEEP** | Round-trip + backup-on-seed-switch verified (6 scenario tests, `src/world.rs:132-355`); material-id validation; the owner's 18-edit file loads and replays correctly. Sound. |
| **Chunk streaming** (`render/chunks.rs`) | **REFACTOR** | The `ChunkCache` worker pattern itself is sound (async, generation-guarded, radius-checked). The refactor is **moving voxel generation off the main thread** (D1) — the stall lives in `Game::update`, not in `ChunkCache`. |
| **Legacy Java** (`src/Blockworld/`, `pom.xml`, `run-blockworld.command`, `res/textures.png`) | **DELETE** (teardown, owner-gated) | Inert — not compiled by cargo (verified: `cargo test` never touches them). README documents them as "retained … for reference" (`README.md` project layout). They clutter the tree and misrepresent the architecture to fresh readers/agents (the owner's "bad architecture integration" hunch). Preserved in git history if deleted. Owner gate: README says reference — deletion needs owner sign-off (Step 3). |
| **Stale docs** | **FLAG** | `SPEC_SHEET.md` (untracked) describes a `BlockStorage`/`ChunkBlocks` architecture that does not exist — **owner decides** (delete or rewrite); executor must not touch it (consolidation finding N12). The other root docs were reconciled in consolidation Step 9. |

**On the owner's specific hunches:**

- *"heightmap vs save interaction / two algorithms fighting"* — **disproved as a
  generation/replay bug** (D4: all edits replay correctly; heightmap fallback is
  physics-safe and pre-generated). The real "fighting" is the epsilon-stuck
  physics (D2) and pitch-black caves (D3).
- *"bad code, bad design"* — **partly true, narrowly.** The Rust core is clean
  (130 tests, consistent modules, honest docs). The defects are four specific
  bugs plus dead legacy code — not a design that needs burning down.
- *"cheat our way to the finish line"* — the consolidation was a real refactor
  with golden guards, not a cheat. But it **shipped two physics bugs its own
  tests missed** (D2) because the tests used lucky heights, and it **left the
  ~80 ms hitch as an unmeasured H-task** (D1). Those are the fair criticisms.

**Tests as the regression net:** keep all 130. None must be deleted. Two are
weakened and get strengthened (not removed):

- `a_one_block_step_is_auto_climbed` (`src/game.rs:797-824`) — correct spec, but
  passes only by epsilon luck (height 11 is exact). Strengthen with an epsilon
  sweep over all heights.
- `a_deep_water_cliff_stays_unclimbable` (`src/game.rs:900-912`) — correct intent,
  but currently passes with the player *embedded in solid* (masked). Strengthen
  with a "never embedded" invariant.

---

## 3. Work steps

Order matters. **Steps 1–2 are the playtest blockers** (the owner's two
complaints) and have hard acceptance criteria. Steps 3–5 follow. Each item is
one commit; the tree builds and tests green after every commit, so an interrupted
run leaves a committed, buildable tree. "Verify" = automated headless checks the
executor runs. Class S (coupled) items are never fanned out into parallel
worktrees — per `docs/PROCESS.md` they run serially under a single owner; for this
plan the executor **is** that single owner and works the steps in §6 item 8's
order. **Correction (critic round 1):** Steps 1 and 2 do *not* touch
disjoint files — both modify `walk_support` (`src/terrain.rs`; Step 1 makes its
ungenerated-chunk fallback foot-aware, Step 2a adds the step epsilon to its scan
start) and both touch `src/game.rs`. They are class S and **must be serialized**
(Step 1, then Step 2a), not run in parallel worktrees.

### Step 1 — BLOCKER: kill the main-thread generation stall (the lag)

**Problem (D1).** `Game::update` → `Terrain::ensure_area_around` generates up to
3 chunks synchronously per chunk-boundary crossing. Critic round 1 re-measured
headlessly at seed 2644525440: **63–80 ms frozen per crossing** (at all three
speeds) and **161–178 ms at cold spawn** (`src/game.rs:147`,
`src/terrain.rs:339-348`). This is the owner's "laggy when I am playing."

**Fix strategy (REFACTOR, not rewrite).** Move voxel generation off the main
thread. Add a **dedicated voxel-generation worker** mirroring the mesher worker
pattern in `src/render/chunks.rs` — it lives in a new module
`src/voxel_stream.rs` (see Files touched): the main thread sends "ensure the voxel
window around player position P (radius 1, generation G)"; the worker generates
`ChunkVoxels` **one chunk at a time, nearest-first** (mirroring the mesher worker,
so the player's own chunk never queues behind distant ones) and returns them over
a channel; the main thread inserts received chunks with `try_recv` (non-blocking)
into the main `Terrain` cache. Remove the
synchronous `ensure_area_around` call from the hot path. Physics keeps the
heightmap fallbacks (`src/terrain.rs:212-223`, `313-335`) for chunks not yet
generated.

**Worker design — DECIDED (critic round 1): a dedicated worker that duplicates
generation; it does NOT hand off from the mesher worker.** Rationale: the mesher
worker's protocol is out of scope for this step, and handing physics-window
voxels back from it would re-architect that protocol and couple mesh priority
(radius-6 nearest-first) to the physics window (radius-1). Generation is cheap
relative to meshing — measured **12–29 ms/chunk (mean ~21** at seed 2644525440)
versus the mesher's **~105.8 ms/chunk** — so duplicating it on a second thread is
affordable. **Budget proof:** the voxel worker generates one chunk at a time at
~21 ms/chunk, far under the 110 ms budget; the mesher worker is untouched and
stays at ~105.8/110 ms. Total CPU grows by ~21 ms/chunk of generation on a second
core — bounded, multi-core-safe, and recorded in `docs/TECHNICAL.md`. Do not
create a third generation path: both workers call the same pure `generate_chunk`,
so golden-hash determinism is preserved (`same_seed_produces_same_voxels` and the
golden guards must stay green).

**Throughput at the three speeds (corrected).** A generation-only worker is far
faster than the mesher: 3 new chunks per boundary crossing cost ~54–63 ms. Walking
(crossing every ~16 s) and flight (~3.2 s) leave huge headroom; even shift-flight
(200 m/s, crossing every ~0.32 s = 320 ms) is covered (54–63 ms < 320 ms), so
**physics collision always has voxels at all three speeds** — the earlier claim
that the player "outruns generation exactly as they outrun the mesher worker" was
wrong. Only the **mesher** worker (~105.8 ms/chunk, marginal vs a 320 ms crossing
interval) can lag at shift-flight, producing the already-known **visual holes** —
a render artifact, not a collision stall.

**Upward-clamp risk (must be handled, critic round 1).** `walk_support`'s
ungenerated-chunk fallback returns `height_at + 1` (the **surface**) regardless of
where the feet are (`src/terrain.rs:334`). A player *below* the surface —
descending into a cave or dug shaft — while their chunk is still ungenerated gets
**clamped up to the surface**, recreating the exact "teleport" the consolidation
fixed (finding N1). The fast voxel worker makes this window brief (cold start,
seed switch, regenerate, eviction), but it is reachable and the plan must not call
the fallback unconditionally "sound." **Requirement:** the fallback must be
foot-aware — never return a support more than `max_step_height` above the feet, so
a below-surface player hovers/steps instead of teleporting to the surface (exact
semantics are the executor's choice; the invariant is "no upward clamp beyond a
step"). Acceptance criterion 3 below measures it.

**Files touched:** new `src/voxel_stream.rs` (worker + channels, mirroring
`src/render/chunks.rs`'s request/result/`try_recv` structure), `src/game.rs`
(remove the sync `ensure_area_around` call from `update`; drain received chunks
with `try_recv` and insert them into the `Terrain` cache), `src/main.rs`
(wiring, if needed), `docs/TECHNICAL.md` (record the added ~21 ms/chunk
generation CPU on the second core). Do **not** touch the mesher worker protocol
or the generation algorithm.

**Automated acceptance criteria (headless):**
1. **Movement-sim stall budget** (new test): drive `Game::update` at 60 fps across
   **≥3 chunk boundaries** at walking (4 m/s), flight (20 m/s), and shift-flight
   (200 m/s), starting from a cold cache. **Feasibility note (critic round 1):** a
   straight-line *walking* path on the owner's terrain hits legitimate obstacles —
   measured: the player sticks against the spruce trunk at (705, 634) near x=704.7
   (the tree at x 703–707 / z 634). The stall is in `ensure_area_around`, which runs
   identically in walk and fly modes, so run the stall budget in **fly mode with a
   driven position** (no collision, clean boundary crossings) and keep the
   walk-specific checks separate (criteria 2 and 3). Assert: after warm-up,
   **max `update` frame ≤ 10 ms** (current code: 63–178 ms). Record the numbers.
2. **No fall-through during a walking sim:** on a real-terrain walk path, at every
   frame the player's feet stay at or above `walk_support` (never below the world
   floor, never through bedrock). Pick a path clear of trees, or strafe around them;
   a 2-block ledge is a legitimate block, not a failure.
3. **Never clamped upward (critic round 1; measurement pinned in round 2):** in
   the cold-cache sims at all three speeds, assert **per frame** that
   `position.y − previous-frame position.y ≤ MAX_STEP_HEIGHT` (inclusive; becomes
   `MAX_STEP_HEIGHT + STEP_EPSILON` once Step 2a lands). Two setup details keep the
   bound honest: drive the flight sims **horizontally at constant y** — fly mode
   moves position directly (`src/game.rs:230-238`) and a legitimate 200 m/s ascent
   climbs ~3.3 m/frame, violating the bound for the wrong reason. Walking-mode
   vertical motion is already bounded by design: falls are downward, auto-step
   climbs rise exactly one step (`= MAX_STEP_HEIGHT`, allowed by the inclusive
   bound), swim rise is ~0.07 m/frame at 60 fps — so only a heightmap-fallback
   clamp (a multi-block upward jump to the surface, an order of magnitude over the
   bound) can violate it. Add a cave/shaft-descent case: descend from a cold cache
   into a dug shaft (craft it with `set_voxel`, or use the owner's pocket at
   (715, 634)) and apply the same per-frame bound — the player must never be
   clamped up to the surface while the chunk is ungenerated.
4. **Edits reach physics:** after a `set_voxel` edit inside the player's chunk, the
   next `is_solid`/`walk_support` query reflects it within ≤2 frames. **Mechanism
   (pinned, critic round 2):** the voxel worker generates **clean** voxels via the
   same pure `generate_chunk` — no edits travel to the worker, and no edit
   versioning is needed. At insert time the main thread replays the **entire
   current edit map** onto the received `ChunkVoxels` before caching — exactly the
   replay `Terrain::chunk_voxels` already performs at generation time
   (`src/terrain.rs:187-197`); replaying the whole map is idempotent and cheap
   (the owner's world has 18 edits). `is_solid` already consults the live edit map
   for ungenerated chunks (`src/terrain.rs:218`), so a dig is visible to collision
   immediately; the ≤2-frame window is what lets `walk_support` see the edit once
   the chunk is inserted, so a dig during the ~21 ms generation window is never
   lost. The test must cover an edit made *while* the chunk is ungenerated (dig
   mid-flight, then assert physics reflects it within ≤2 frames).
5. **Existing 130 tests green; golden dry-chunk hashes unchanged**; **both** worker
   benchmarks ≤ 110 ms/chunk: re-measure the mesher `profile_worker` (~105.8 ms)
   and add a voxel-worker generation benchmark (~21 ms expected).
6. Determinism: `same_seed_produces_same_voxels` green.

**Playtest criteria (H, owner):** walk and fly across chunk boundaries with no
freeze; spawn is instant; caves/edits still collide correctly.

**Commit sketch:** `Generate voxels off the main thread; foot-aware heightmap
fallback; replay in-flight edits`.

**Rollback:** single commit; `git revert`. **Scope boundary:** do not rewrite the
mesher worker, the chunk-mesh protocol, or the generation algorithm; do not change
physics *constants*. The foot-aware `walk_support` fallback (terrain.rs) and the
in-flight edit replay are in scope — they are the two correctness fixes that make
async generation safe.

**Sizing:** ~0.5–1.5 day (new worker + channel + main-thread drain + foot-aware
fallback + in-flight edit replay + movement-sim/never-clamped tests). Medium risk:
the fallback-vs-cave window needs the scenario tests to prove no fall-through *and*
no upward clamp; the edit-replay race needs the ≤2-frame test to cover an edit made
mid-generation.

### Step 2 — BLOCKER: the underground experience (caves you can walk into and see)

Three sub-items; all are playtest blockers for "no caves / weird and black."
**Ordering (critic round 1):** 2b (light floor, `src/terrain.wgsl`) is independent
and can be done in any order; **2c (real-terrain scenario tests) builds on 2a** —
its scenarios verify the collision fix and add tests to `src/game.rs`, so do 2a
before 2c. 2a and 2c both touch `src/game.rs`, so they are serialized too.

#### Step 2a — Physics collision fix (epsilon-stuck + embedding)  [REFACTOR]

**Problem (D2).** Permanent stuck at heights **3 and 63** (critic round 1
corrects the earlier {3, 4, 63, 64}: feet snap below the integer at 3/4/63/64, but
the `feet + 1.0` step-limit addition rounds back up at 4 and 64, so only 3 and 63
actually stick — measured step sweep {3, 63}; owner's shoreline freeze at x≈652.7,
feet=2.9999998); latent sheer-cliff embedding (masked by a test that passes for the
wrong reason — critic confirmed the player ends `embedded=true` at y=4.7). A
blanket epsilon alone breaks `a_deep_water_cliff_stays_unclimbable` (critic
confirmed: player escapes to y=6.7, cliff becomes climbable) — the collision model
must be repaired, not patched.

**Fix strategy.** Implement the verified model (D2): `can_occupy` computes the
candidate lift at the destination (highest support whose top ≤ feet +
step_height + `STEP_EPSILON`, `STEP_EPSILON ≈ 1e-3`) and checks the destination
body **at the lifted feet level** for solid intersection — block if it
intersects. `walk_support` applies the same epsilon to its scan start
(`src/terrain.rs:325`). Place `STEP_EPSILON` in one module (not duplicated).
Keep `MAX_STEP_HEIGHT` / `WATER_STEP_HEIGHT` unchanged (feel constants).
**Lift-column rule — DECIDED (critic round 1's working implementation, settled in
round 2):** the destination AABB spans up to 2×2 columns; the candidate lift is the
**max support across all destination columns**, capped by the step limit (so a tall
column's over-limit top is never used). This is the rule the critic's working
implementation used and it passes every test; implement this rule, and let the
epsilon sweep + never-embedded + sheer-cliff invariants act as the safety net that
confirms it.

**Files touched:** `src/game.rs` (`can_occupy`), `src/terrain.rs`
(`walk_support`). Do not change physics constants or the fly path.

**Automated acceptance criteria (headless):**
1. **Epsilon sweep** (new test): for every height y in −100..=100, craft a
   1-block step and walk up it; assert the player climbs (no permanent stuck). Run
   at **both timesteps** (dt=0.05 and 60 fps). **Pre-fix expectation (critic round
   1):** current code sticks at exactly y ∈ **{3, 63}** — heights 4 and 64 snap
   below the integer but the `feet + 1.0` step-limit addition rounds back up, so
   they stay climbable. If the sweep reports a failure at 4 or 64, the test scene
   is mis-built (wrong step geometry or wrong feet level), not a real stuck.
   **Post-fix:** the sweep must report **0 stuck heights** at both timesteps.
2. **Sheer-cliff invariant** (new test): swim into a 4-block sheer cliff from
   water; assert the player **never enters the cliff column, never embedded, and
   never reaches the cliff top** (stays in the water). Replaces the masked
   `a_deep_water_cliff_stays_unclimbable` assertion with a real one.
3. **Never-embedded invariant** (new test): across all physics scenario sims,
   assert the player's body AABB **never intersects a solid voxel** at any frame.
   **Caveat (critic round 1):** for an *ungenerated* neighbour chunk, `is_solid`
   falls back to the heightmap and reports "solid below the surface" — a player at
   a chunk border can read as embedded against that fallback without a real voxel.
   The test scenes must generate the neighbourhood (or the invariant must check
   only generated voxels), or it will false-positive.
4. **Real-terrain walk** (new test, seed 2644525440): spawn near the owner's
   shoreline, walk toward (715, 634), fall into the dug pocket, land on the pocket
   floor; assert progress (no stuck), landing (grounded, correct y), and no
   embedding. **Feasibility note:** a straight z=634 line from the shore runs into
   the tree at x≈705 (legitimate block) — route around it or strafe, as in Step 1.
5. Existing 130 tests green — **especially** `a_one_block_step_is_auto_climbed`,
   `a_two_block_wall_blocks`, `swimmer_climbs_out_onto_a_beach`,
   `a_deep_water_cliff_stays_unclimbable` (now with the real assertion), and the
   swim invariants.

**Playtest criteria (H):** walk up 1-block ledges anywhere (no random sticking);
walk into a cave; swim to a beach and climb out; swim into a cliff face and stay
in the water.

**Commit sketch:** `Fix step-climb epsilon and lift-clearance in walk collision`.

**Rollback:** single commit; `git revert`. **Scope boundary:** no physics-constant
or feel changes; no rewrite of the AABB model (it is sound).

**Sizing:** ~0.5 day. Low-medium risk: the model is verified against all existing
scenarios, but the epsilon sweep must pass at every height.

#### Step 2b — Light floor: caves dimly visible, not pitch black  [REFACTOR]

**Problem (D3).** Light 0 → `brightness = 0` → pure black (`src/terrain.wgsl:180`);
caves are literally invisible, violating the phase-4 intent ("pitch-black caves
without torches are unplayable," `docs/design/phase-4-caves-light.md:6`).

**Fix strategy.** Add a minimum brightness floor in the fragment shader:
`brightness = max(sky, block, FLOOR_LEVEL) / 15.0` with `FLOOR_LEVEL` a small
constant (start at 1–2; the owner tunes the exact value at playtest). This keeps
caves dark (7–13% brightness = a dim silhouette) but visible. Alternatively add a
small ambient term when light = 0 — executor chooses the minimal change; record
the choice in `docs/DECISIONS.md`.

**Files touched:** `src/terrain.wgsl` (the `fs_main` brightness line), possibly
`src/render.rs` if the constant is injected like `MATERIAL_PROPERTIES`. Do not
change the light engine or the mesher.

**Automated acceptance criteria (headless):**
1. **naga validation green** — extend the existing shader test
   (`combined_terrain_shadow_shader_is_valid_wgsl`, `src/render.rs:1123-1134`) to
   cover the changed WGSL. (Visual result cannot be verified headlessly — the
   naga gate plus the owner playtest are the proxies; state this explicitly.)
2. Existing 130 tests green.

**Playtest criteria (H, owner — the real gate):** descend into a cave without a
torch and **see the walls as a dim silhouette** (not pure black); place a torch
and confirm it lights the cave; surface lighting unchanged; caves still read as
"dark," not "daylit." Owner sets `FLOOR_LEVEL`.

**Commit sketch:** `Give unlit cells a minimum brightness so caves are visible`.

**Rollback:** single commit; `git revert`. **Scope boundary:** no light-engine or
mesher changes; the floor constant is feel-tuned by the owner, not the executor.

**Sizing:** ~0.25 day. Low risk (one shader line + validation).

#### Step 2c — Real-terrain underground scenario tests  [test hardening]

**Problem.** The consolidation physics tests used crafted voxel worlds only
(`cleared_game`, `src/game.rs:653-664`), never real terrain at the owner's seed.
That is exactly how D2 slipped through.

**Fix strategy.** Add scenario tests that run against **seed 2644525440 with the
owner's edit log** (`World::load("world.bwv")`): walk the shoreline (epsilon
sweep), fall into the dug pocket, land, walk out; verify caves near the site are
reachable on foot once Step 2a lands. These double as the regression net for
Steps 2a and 1.

**Files touched:** `src/game.rs` tests (or a new `src/terrain.rs` scenario test).

**Automated acceptance criteria:** the tests in Step 2a items 1–4 exist and are
green; they run at the owner's seed and fail on the current code (proving they
catch D2).

**Commit sketch:** `Add real-terrain underground scenario tests`.

**Rollback:** `git revert` (test-only commit).

**Sizing:** ~0.25 day.

### Step 3 — Teardown: remove the dead legacy code (owner-gated)

**Problem (D7 / owner's "tear down old code").** `src/Blockworld/` (14 Java
files), `pom.xml`, `run-blockworld.command`, and `res/textures.png` are the
pre-rebuild Java implementation. They are **inert** (cargo never compiles them —
verified) but clutter the tree and misrepresent the architecture (the owner's
"bad architecture integration" hunch). `SPEC_SHEET.md` (untracked) describes a
non-existent `BlockStorage` architecture.

**Fix strategy (DELETE, owner-gated).** The README documents the Java files as
"retained … for reference" — deletion needs owner sign-off (they survive in git
history). On approval: remove `src/Blockworld/`, `pom.xml`,
`run-blockworld.command`, `res/textures.png`; update the README project-layout
section. **Do not touch `SPEC_SHEET.md`** (untracked — owner decides; flag in the
final summary). Also remove the dead `Vertex` fields `block_x/y/z`
(`src/terrain/mesh.rs:16-18`, never read — 12 wasted bytes/vertex, 21% of stride);
update `vertex_layout()` and the WGSL vertex input if the stride changes
(naga validation must stay green).

**Files touched:** deletions + `README.md` + `src/terrain/mesh.rs` (+ shader/
layout if the Vertex stride changes).

**Automated acceptance criteria:** `cargo build --release` warning-free;
`cargo test --release` green (130, minus none — no test depends on the Java
files or the dead Vertex fields); naga validation green if the stride changes.

**Playtest criteria (H):** none (dead code removal); owner confirms the Java
reference is gone or kept.

**Commit sketch:** `Remove the pre-rebuild Java implementation and dead Vertex
fields` (split into two commits if the owner wants the Java kept).

**Sizing:** ~0.25 day. Low risk. **Owner gate:** Java deletion needs sign-off.
**Rollback:** `git revert` the commit(s); the Java files survive in git history
either way.

### Step 4 — Render/streaming perf (GATED on `--profile` measurement)

**Problem (D6).** Meshes are 280K–670K verts/chunk (~3.6 GB potential GPU); terrain
draws past the fog end (`visible_distance = INFINITY`, `src/render.rs:172`);
worker budget is thin (103.7/110 ms). GPU frame cost is **not measurable
headlessly** — the executor cannot see frames.

**Fix strategy (gated, do not start blind).** This step runs **only after** the
orchestrator/product owner runs `--profile` on the dev machine (H task) and
reports whether GPU frame time or chunk-upload time is the residual lag. Then:
- If distant draws matter: set terrain `visible_distance` to ~440 (past the fog
  end at 430, `src/terrain.wgsl:185`) so fogged-out geometry is culled. Headless
  proxy: a test that a mesh beyond 440 is `!in_visible_range`.
- If vertex count matters: mesher column-span scan (skip all-air layers,
  `src/terrain/voxel_mesh.rs:101`) and/or the Vertex trim from Step 3. Headless
  proxy: vertex-count histogram per chunk (printed, loose bounds) + worker
  benchmark ≤ 110 ms.
- If neither: **stop** — the lag was D1 (fixed in Step 1) and this step is
  unnecessary. Do not optimize speculatively.

**Files touched:** `src/render.rs`, `src/terrain/voxel_mesh.rs` (gated).

**Automated acceptance criteria:** whichever proxy applies is green; worker
benchmark ≤ 110 ms; 130 tests green.

**Playtest criteria (H):** owner confirms smooth framerate at view radius 6 with
`--profile` numbers recorded.

**Commit sketch:** `Cull fogged-out terrain / optimize mesher scan` (only if
measured).

**Sizing:** ~0.5–1 day, **conditional**. **Do not begin without the H-task
measurement.** **Rollback:** `git revert`; skipping the step entirely is also a
safe outcome.

### Step 5 — Docs reconciliation and final verification

**Problem.** New decisions (async generation, physics collision model, light
floor, Java deletion) must be recorded; the plan must stop at playtest-ready.

**Fix strategy.** Append to `docs/DECISIONS.md`: async voxel generation (Step 1),
the step-climb epsilon + lift-clearance model (Step 2a), the light floor constant
(Step 2b), Java deletion (Step 3, if approved), and any perf choice (Step 4).
Update `docs/ARCHITECTURE.md` (data flow: voxel worker; physics fallbacks) and
`README.md` (walking description after Step 2a; known limitations). Approved docs
change only via appended change-log entries (`docs/PROCESS.md`).

**Files touched:** `docs/DECISIONS.md`, `docs/ARCHITECTURE.md`, `README.md`,
`docs/QA.md` (new scenario-test names).

**Automated acceptance criteria:** full gate set green — `cargo build --release`
warning-free, `cargo test --release` all green (130 + every new test), worker
benchmark ≤ 110 ms, golden hashes unchanged, determinism green.

**Commit sketch:** `Reconcile docs with the master-plan fixes`.

**Rollback:** `git revert` (docs-only).

**Sizing:** ~0.25 day.

---

## 4. Playtest-ready (precise definition)

The build is playtest-ready when **all** of the following hold; then **STOP** and
hand over to the product owner. Do not begin feel tuning, new features, or the
Deferred list.

1. `cargo build --release` — zero warnings from our crates (third-party
   future-incompat notices exempt per `docs/TECHNICAL.md`).
2. `cargo test --release` — all green: the original **130 tests** plus every new
   test added by this plan (movement-sim stall budget, epsilon sweep,
   sheer-cliff + never-embedded invariants, real-terrain underground scenarios,
   light-floor naga validation, any Step 4 proxies).
3. **Lag fixed (headless proxy):** the movement-sim test shows **max `update`
   frame ≤ 10 ms** across ≥3 chunk-boundary crossings at walking, flight, and
   shift-flight from a cold cache (current code: 63–178 ms, critic-measured).
   Number recorded. The never-clamped-upward invariant (Step 1 criterion 3) also
   holds at all three speeds.
4. **Underground fixed (headless proxy):** the epsilon sweep climbs 1-block steps
   at **every** height −100..=100 (current code sticks at {3, 63}); the sheer-cliff
   and never-embedded invariants hold; the real-terrain pocket scenario lands
   correctly. All green.
5. Worker perf: **both** workers ≤ **110 ms/chunk** — mesher
   `cargo test --release profile_worker -- --ignored --nocapture` (~105.8 ms) and
   the new voxel-worker generation benchmark (~21 ms expected); numbers recorded.
6. Determinism: same-seed voxel/height tests green; golden dry-chunk hashes
   unchanged (`src/terrain.rs:633-666`).
7. Light floor: naga validation green; `FLOOR_LEVEL` constant documented.
8. Docs reconciled (Step 5): no doc cites a budget, feature, or architecture the
   code contradicts.
9. **GUI smoke launch (H task — orchestrator/product owner, not the executor):**
   `cargo run --release -- --windowed` starts, renders without stderr errors, and
   the owner runs the §5 playtest checklist. The executor must not attempt or gate
   on this.

---

## 5. Product-owner playtest checklist (post-handover)

- **Lag:** walk and fly across chunk boundaries — no freeze; spawn instant;
  `--profile` frame times smooth.
- **Caves:** descend into a cave without a torch — walls visible as a dim
  silhouette (not pure black); place a torch — cave lights; caves read as dark,
  not daylit. Walk into a cave on foot.
- **Walking:** climb 1-block ledges anywhere (no random sticking); swim to a
  beach and climb out; swim into a cliff face and stay in the water; steep slopes
  (bounce is acceptable — note it).
- **The owner's site:** revisit seed 2644525440 / the dug pocket at (715, 634) —
  pocket open to sky, pillar solid, no weird geometry.
- **Edits:** dig/place at the pocket; edits persist across quit/relaunch.

Feel-tuning reserved for the owner: `FLOOR_LEVEL` (cave dimness), swim constants,
AO darkness, steep-slope bounce, `FLOOR_LEVEL` exact value, biome balance.

---

## 6. Executor constraints

1. **Process gates** (`docs/PROCESS.md`): every work item ends with
   `cargo build --release` warning-free for our crates and `cargo test --release`
   all green. **Commit per work item.** New decisions appended to
   `docs/DECISIONS.md`; approved docs change only via appended change-log entries.
2. **No new dependencies.** Everything needed already exists (wgpu 24, winit 0.30,
   noise 0.9, glam 0.29, image 0.25, bytemuck; `naga` dev-dep for WGSL
   validation). The voxel worker uses `std::thread` + `std::sync::mpsc` (already
   used by the mesher worker).
3. **No visual/feel tuning beyond measurable proxies.** `FLOOR_LEVEL` starts at a
   documented constant; the owner tunes it at playtest. Physics constants stay
   unless a scenario test forces a minimal change (record in DECISIONS.md).
4. **Headless verification only.** The executor cannot see the game. All
   verification is unit/scenario/probe/perf tests. GUI smoke launch and `--profile`
   GPU measurement are H tasks — do not attempt them, do not gate on them.
5. **Do not touch `SPEC_SHEET.md`** (untracked, stale — flag for the owner only).
6. **Do not push.** Leave commits local; the orchestrator integrates.
7. **STOP at playtest-ready** (§4). Do not begin feel tuning, new features, or
   the Deferred list.
8. **Ordering for an interrupted run:** execute Steps 1 → 2a → 2b → 2c → 3 → 5 in
   order (2b may slip anywhere — it is independent); each commit leaves the tree
   buildable and green. **Step 3's Java-deletion half is owner-gated** — if
   sign-off is not available, do the non-gated Vertex-trim half and flag the Java
   deletion in the final summary; do not block the run on it. Step 4 is conditional
   (needs the H-task measurement) and runs last or is skipped. If interrupted,
   the last commit is always a safe checkpoint.

---

## 7. Deferred (explicitly out of scope for this plan)

- **Full rewrite of any subsystem** — the evidence (this audit) shows no
  subsystem needs one. The voxel core, generation, lighting algorithm,
  persistence, and chunk-streaming pattern are sound (KEEP). If a future critic
  or playtest condemns one, it gets its own design doc and ADR, not a bonfire.
- **Steep-slope sailing / downhill bounce** (D2 feel item) — owner playtest
  decision; not a defect.
- **Mesher column-span optimization** — gated on Step 4 measurement; not started
  blind.
- **3×3 light window** — still deferred (perf margin thin; `docs/ARCHITECTURE.md`
  invariants, DECISIONS #18). Unchanged by this plan.
- **Water removal / flowing water** — documented limitation (DECISIONS #16).
- **`SPEC_SHEET.md`** — untracked stale file; owner decides (delete or rewrite);
  executor must not touch it.
- **Biome rebalancing / `Biome::Ocean` variant** — owner playtest decision.
- **Audio, mining times, mobs** — out of scope per `docs/PRODUCT.md` / DECISIONS.
- **Periodic autosave** — save-on-quit (DECISIONS #7) plus backup-on-seed-switch
  mitigates the worst loss paths; autosave is an owner decision.

---

## 8. What the critic agent should scrutinize hardest

1. **The Step 2a collision model.** The verified fix (candidate-lift + body check
   at the lifted level + epsilon) was checked against every existing physics
   scenario in planning, but the executor must prove it with the epsilon sweep
   (all heights −100..=100) and the never-embedded invariant. A blanket epsilon
   **fails** `a_deep_water_cliff_stays_unclimbable` — if the executor reaches for
   that shortcut, the plan's model is the correct path.
2. **The Step 1 fallback-correctness window.** With async generation, physics
   collides against the heightmap for ungenerated chunks. At walking speed this is
   invisible; at shift-flight the player outruns generation (holes + heightmap
   walls). Confirm the movement-sim test proves no fall-through at all three
   speeds, and that edits reach physics within ≤2 frames.
3. **The light-floor value.** `FLOOR_LEVEL` 1–2 is a starting point, not a
   tuned value; the visual result is an H-task gate. Scrutinize that the naga
   validation actually covers the changed WGSL and that the plan does not over-
   claim headless verification of a visual change.
4. **Step 4 conditional discipline.** Do not let the executor start mesh/render
   optimization without the `--profile` H-task measurement — speculatively
   optimizing risks regressing the thin 103.7/110 ms worker budget.
5. **The Java-deletion owner gate.** README documents the Java files as retained
   reference; deletion is the owner's call. Scrutinize that the executor flags,
   not unilaterally deletes.
6. **Honesty of the "no rewrite" verdict.** If the critic finds a subsystem the
   evidence actually condemns, say so with file:line evidence — but the current
   audit found none, and condemning sound code "aggressively" would repeat the
   consolidation's mistake of shipping untested physics.

---

## Change log

- Dec 2026: first draft from a headless diagnosis at the owner's exact world
  (seed 2644525440, 18 edits at x 706–717 / y 35–48 / z 633–635). Findings D1–D6
  measured with temporary probes (since removed): main-thread generation stall
  74–155 ms; epsilon-stuck at heights 3/4/63/64; latent sheer-cliff embedding;
  pitch-black caves (zero brightness floor); edit replay sound; shaft dry; mesh
  280K–670K verts/chunk. Subsystem verdicts: no REWRITE; REFACTOR physics,
  streaming, rendering, meshing (gated); KEEP voxel core, generation, lighting
  algorithm, persistence. Tree left clean (only this file added); 130 tests green.
- Critic round 1: independently re-ran every probe and confirmed D1 (63–80 ms
  crossings, 161–178 ms cold spawn), the D2 masked embedding (player ends
  embedded=true at y=4.7) and the blanket-epsilon cliff break (y=6.7, test fails);
  corrected the D2 stuck set to **{3, 63}** (4/64 snap below the integer but the
  step-limit addition rounds back up; 15 snaps above and was missed); corrected the
  "player outruns generation" conflation (a generation-only voxel worker keeps up at
  all three speeds — only the mesher lags, visual holes); implemented and ran the
  candidate-lift fix model (0 stuck heights, cliff unclimbable, all 32 physics tests
  green) and flagged its one open choice (which destination column sets the lift);
  added the Step 1 worker-design decision (dedicated worker, duplicate generation,
  ~21 ms vs 110 ms budget), the upward-clamp hazard in `walk_support`'s surface
  fallback plus a never-clamped criterion, the in-flight edit-replay mechanism, the
  movement-sim tree-obstacle feasibility note, and the never-embedded heightmap
  false-positive caveat. "No rewrite" verdict re-examined and upheld. Tree left
  clean (probes removed; only this file revised); 130 tests green.
- Critic round 2: light unambiguity pass — no settled decision re-opened, no code
  touched. Verified as landing cleanly: the Step 1 worker design (dedicated
  duplicating worker, both workers ≤ 110 ms/chunk acceptance, TECHNICAL.md record),
  the Steps 1/2 class-S serialization (no parallel-worktree text), the Step 3
  owner-gated split with a non-blocking Vertex-trim half, the Step 4 `--profile`
  gate, the never-embedded false-positive caveat, and the global numbers
  (63–80 ms crossings, 161–178 ms spawn, ~21 ms/chunk generation, 105.8 ms mesher,
  porosity 8.25%, stuck set {3,63}, world height 304 — internally consistent; the
  103.7 vs 105.8 ms mesher figures are writer vs critic re-measurements of the same
  quantity, correction recorded in the D1 verdict). Fixed: pinned the voxel worker
  to a new `src/voxel_stream.rs` (was "terrain.rs or a new module") with nearest-
  first ordering, one chunk at a time, and added `docs/TECHNICAL.md` to Step 1's
  files touched; made the never-clamped criterion measurable per frame
  (`Δposition.y ≤ MAX_STEP_HEIGHT`, `+STEP_EPSILON` after 2a; flight sims driven
  horizontally at constant y so a legitimate 200 m/s ascent cannot violate the
  bound; shaft-descent case uses the same bound); pinned the edit-replay mechanism
  (worker generates clean voxels via the pure `generate_chunk`; main thread replays
  the entire edit map at insert — idempotent, no edit versioning needed; `is_solid`
  already sees edits live via the edit map, so the ≤2-frame window governs
  `walk_support`); pinned Step 2a's lift-column rule (max support across all
  destination columns, step-limit-capped — settled, not an open choice); sharpened
  the epsilon sweep (pre-fix stuck is exactly {3,63}; a 4/64 failure means a
  mis-built scene; post-fix must report 0 stuck heights at both timesteps);
  clarified the class-S sentence so the executor is the single serial owner; and
  added the missing rollback one-liners to Steps 2c/3/4/5. Tree left clean (only
  this file revised).
- Executor (Dec 2026): ran Steps 1 → 2a → 2b → 2c → 3 (Vertex-trim half) → 5 in
  order; Step 4 skipped (gated on the H-task `--profile` measurement). One commit
  per item; the tree builds warning-free and all tests green after every commit.
  Steps 1 and 2 were serialized (class S, both touch `walk_support`/`game.rs`).

  **Perf (headless, measured on the executor machine):**
  - Movement-sim stall budget (Step 1): max `update` frame **≤ 0.01 ms** across
    ≥ 3 chunk-boundary crossings at walk (4 m/s driven), flight (20 m/s), and
    shift-flight (200 m/s) from a cold cache — was **63–178 ms**. Never clamped
    upward beyond `MAX_STEP_HEIGHT` per frame. Paced real-time shift-flight sim:
    5 crossings, 12 resident chunks, max frame 0.10 ms (the drain/edit-replay/
    insert path stays cheap while the worker produces). Shaft-descent and
    walk-sim sims: no fall-through, rise ≤ one step.
  - Worker benchmarks, **both ≤ 110 ms/chunk**: mesher **105.9 ms**
    (`profile_worker_persistent_cache_vs_fresh`), voxel worker **16.6 ms**
    (`profile_voxel_worker_generation`, owner seed 2644525440; the plan estimated
    ~21 ms). Total generation CPU ~2x on a second core (recorded in TECHNICAL.md).
  - Epsilon sweep (Step 2a): **pre-fix stuck at exactly {3, 63}** at dt=0.05 and
    60 fps (scene validated — no failure at 4/64); **post-fix 0 stuck heights** at
    both timesteps. Sheer-cliff invariant holds (never enters the cliff column,
    never embedded, never reaches the top); beach climb-out still works.
  - Real-terrain shoreline (Step 2c, seed 2644525440): with the epsilon fix
    removed the test fails at **x=652.7** — exactly the plan's measured D2 freeze
    point (feet 2.9999998); with the fix it climbs past x=653.5. The pocket walk
    lands on the pocket floor (grounded, feet at the floor top) and walks out.

  **Tests:** 130 baseline + 10 new = **140 passed, 2 ignored** (the mesher and the
  new voxel-worker benchmark). Golden dry-chunk hashes unchanged; determinism
  (`same_seed_produces_same_voxels`) green.

  **Deviations / flags for the orchestrator and owner:**
  - **Step 3 Java deletion is owner-gated** (README retains the Java implementation
    for reference) — NOT done; flagged for owner sign-off. The Vertex-trim half
    landed (dead `block_x/y/z` fields removed, stride 56 → 44, naga green).
    `SPEC_SHEET.md` untouched (untracked; owner decides delete vs rewrite).
  - **Step 4 render/streaming perf skipped** — gated on the H-task `--profile` GPU
    measurement the executor cannot perform; no speculative optimization (risking
    the thin mesher budget). Flagged for measurement and decision.
  - **Step 2c "caves reachable on foot" not added** — the plan's own D3 establishes
    the pocket is NOT connected to any cave (nearest natural cave cell 15.3 blocks
    away), and a cave-entrance-on-foot test would depend on navigating
    noise-determined entrances (fragile, unspecified). Cave existence is covered by
    `cave_porosity_stays_in_range`; walking in a cave by
    `walking_in_a_cave_rests_on_the_cave_floor`.
  - **Never-embedded invariant wording** — the literal per-frame full-AABB check
    false-positives on legitimate 1-block step climbs (the player's AABB edge
    transiently clips the step's side cell before `walk_support` lifts them —
    measured on real terrain at the shoreline and in the beach scenario). The
    real-terrain step-climb tests use a robust center-core check
    (`assert_core_not_embedded`: the player's center column feet-to-head must not be
    solid), which catches the D2 embed class; the strong full-AABB check remains in
    the synthetic scenario tests and the water-cliff test where no step climbs occur.
  - **`world.bwv` is untracked** (the owner's live file); the owner's edit log is
    embedded as a constant in the Step 2c tests so they are self-contained.
  - **Light floor** — `FLOOR_LEVEL` = 1.5 (10% brightness), a starting point in the
    plan's proposed 1..2 range. Naga validation green; the visual look (dim
    silhouette, not pure black, not daylit) is an owner playtest gate — headless
    cannot verify it. The owner tunes the exact value at playtest.
  - Physics constants (`MAX_STEP_HEIGHT`, `WATER_STEP_HEIGHT`) unchanged;
    `STEP_EPSILON` (1e-3) is a numerical tolerance, not a feel constant (DECISIONS
    #20). No new dependencies (the voxel worker uses `std::thread` + `mpsc`, already
    used by the mesher worker).
- Cleanup (Dec 2026): **Step 3 completed** — owner sign-off received; the owner-
  gated Java deletion executed. Removed `src/Blockworld/` (14 Java files + 2 WGSL
  shaders), `pom.xml`, `run-blockworld.command`, and `res/textures.png` (all
  tracked, recoverable from history; verified nothing in the Rust tree or examples
  referenced `res/textures.png` first). README project-layout updated; DECISIONS.md
  records the resolution (#24). The stale `SPEC_SHEET.md` was preserved in history
  in a dedicated commit, then removed per owner cleanup. `cargo build --release`
  warning-free (third-party `block` future-incompat notice exempt); `cargo test
  --release` green (140 passed, 2 ignored); examples build clean.
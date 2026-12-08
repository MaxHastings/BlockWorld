Status: DRAFT

# 05 — Beta-generation claim verification (Beta 1.7.3 vs public sources)

Date: Dec 2026 · Research-only subagent; no other files modified.
Scope: verify the community claims recorded in `docs/GEN_NOTES.md` about beta-era
generation against public sources (minecraft.wiki history pages, fan wikis,
r/GoldenAgeMinecraft / legacy-mode communities, modding-community reconstructions).

**Framing fact that drives most verdicts.** "Beta 1.7.3" is a real, specific version:
released **July 8, 2011**, a bug-fix release, and the **last version before the Beta 1.8
"Adventure Update"** (Sept 15, 2011) and before official pre-releases. It is the last
version with the *old, pre-1.8 terrain generator*. (Sources [1], [2].)

Beta 1.8 **overhauled world generation**: added Extreme Hills / River / Ocean biomes,
ravines, strongholds, villages, mineshafts; dropped Savanna / Shrubland / Rainforest /
Seasonal Forest / Tundra; lowered sea level 64→63; **removed beaches**; made terrain
height biome-dependent. (Sources [3], [4].)

Consequence: several GEN_NOTES "beta-era" claims actually describe the **post-1.8 / 1.x**
world, not Beta 1.7.3. Verdicts below are against **Beta 1.7.3** specifically; where a
claim matches post-1.8, that is called out.

## Verdict summary

| # | GEN_NOTES claim | Verdict | One-line correction |
|---|---|---|---|
| 1 | Biome list {Ocean, Plains, Desert, Mountains, Forest, Taiga, Swampland, River, Jungle, Mushroom Fields + snow variants} | **REFUTED** (list) · mechanism partly confirmed | Beta 1.7.3 had 10 Overworld biomes: Rainforest, Seasonal Forest, Forest, Swampland, Savanna, Shrubland, Taiga, Desert, Plains, Tundra. No Ocean/River/Mountain/Jungle/Mushroom/Beach biomes. Placement = temperature+humidity noise, no continentality. |
| 2 | Sea level ~Y 64 in the 0–255 world | **CONFIRMED** (sea level) · **corrected** (world height) | Sea level was exactly Y=64 through 1.7.3; but the Beta world was 128 tall (Y 0–127). The "0–255 world" arrived with release 1.2.1. Beaches = sand+gravel bands at sea level, any biome. |
| 3 | Caves = scaled 3D Perlin "cheese" carving; worms only in clones; ravines? | **REFUTED** (mechanism) · **CONFIRMED** (tunnels/worms were the actual beta mechanism) · **REFUTED** (ravines in 1.7.3) | Beta 1.7.3 caves were carver/worm random-walk tunnels (MapGenCaves), not 3D Perlin noise. Noise "cheese/spaghetti/noodle" caves are a 1.17 feature. Ravines arrived in Beta 1.8. |
| 4 | Tree species/density per biome (oak, birch, spruce) | **CONFIRMED** (species rules) · **UNCLEAR** (exact densities) | Oak default (1-in-10 large); birch only in Forest; spruce in Taiga replacing oak (both added Beta 1.2). Per-biome trees-per-chunk values not publicly documented. |
| 5 | Ore veins = random per-chunk blobs; Y bands | **CONFIRMED** (mechanism + bands) · **UNCLEAR** (exact beta blob counts/sizes) | Blobs confirmed by wiki history; quoted Y bands match minecraftmaps.com verbatim. Beta-specific per-chunk counts/sizes are not cleanly documented. |

## 1. Biome list and placement (GEN_NOTES §2)

**Claim (GEN_NOTES §2):** "Beta-era biome set per community reconstructions: Ocean,
Plains, Desert, Mountains, Forest, Taiga, Swampland, River, Jungle, Mushroom Fields,
plus snow variants." Placement: "temperature + humidity noise → biome ID thresholds,
plus a continentality term."

**Verdict: REFUTED as a Beta 1.7.3 list. The placement mechanism is partly confirmed.**

The claimed list is the **post-Beta-1.8 / 1.x** biome set, not Beta 1.7.3:

- Ocean, River, Extreme Hills ("Mountains") became biomes only in **Beta 1.8**.
- Jungle became a biome in **release 1.2.1** (12w03a); Mushroom Island in **Beta 1.9
  Prerelease**; Beach biome in **release 1.1** (12w01a). None existed in 1.7.3.
- Before Beta 1.8, oceans/beaches/lakes were **terrain features, not biomes**, and there
  were **no rivers at all** in beta (lakes existed since Alpha 1.2.6).
- "Mountains" were not a biome: height variation was **entirely biome-independent** —
  cliffs/mountains could generate up to nearly Y 128 *in any biome*, modulated only by
  the biome's rainfall. (Source [5].)

**Correct Beta 1.7.3 Overworld biome set (10 biomes)** (Source [5]; the wiki has an image
of "the biome graph used in Beta 1.7.3"):

| Biome | Generation condition (per wiki reconstruction) |
|---|---|
| Rainforest | temp > 97%, rainfall > 90% |
| Seasonal Forest | temp ≥ 97%, rainfall 45–90% (oak only, lower canopy density) |
| Forest | temp 50–97%, rainfall ≥ 35% (only biome where birch spawns) |
| Swampland | temp < 70%, rainfall > 50% |
| Savanna | temp 50–95%, rainfall < 20% |
| Shrubland | temp 50–97%, rainfall < 35% |
| Taiga | temp 10–50%, rainfall > 20% (snowy; spruce) |
| Desert | temp > 95%, rainfall < 20% |
| Plains | temp > 97%, rainfall 20–45% (very tall grass, very rare trees) |
| Tundra | temp < 50%, rainfall < 20% (snowy, barren) |

Plus **Hell** (Nether) and two **unused** code biomes (Ice Desert, Sky — the Sky
dimension's biome). The wiki page states there were "13 biome types: 10 in the Overworld,
1 in the Nether, and 2 unused." (Source [5].) These thresholds are the wiki's
characterization; the actual game did a lookup on Notch's 2D temperature×humidity "biome
graph," so edges are smooth and biomes were small (sometimes smaller than a chunk).

**Placement mechanism — what is confirmed:**

- Biomes were placed by **two noise-generated scalars: temperature and rainfall/humidity**,
  "allowing for fully smooth transitions from biome to biome and preventing cold and warm
  biomes from generating next to one another. The specific biome was determined by where
  the combination of temperature and rainfall put it." (Source [5].) So: **noise-based
  parameter lookup, not spatial grids, not per-biome continentality.**
- The modding community (Cursed Legacy API, built specifically on Beta 1.7.3) confirms:
  "The Beta 1.7.3 biome generator uses temperature and humidity values to place biomes.
  Normally, the humidity is modified by the temperature via the expression
  `humidity = temperature * humidity`." (Source [6].)
- Grass/foliage **colors** were derived from the same temperature/humidity values (via
  `grasscolor.png` / `foliagecolor.png`), not from biome IDs — one biome could show a range
  of grass shades. (Source [5].)
- **No continentality term** — that is a 1.18+ multi-parameter invention. GEN_NOTES'
  "plus a continentality term" is not beta-faithful (fine as a design choice, but not
  "beta-era").

**Implication for BlockWorld §2:** the proposed core set (Ocean, Plains, Desert,
Mountains, Forest, Taiga, Desert-cacti, Beach-derived, River/lake-derived) is a
post-1.8 design. If the goal is true 1.7.3 feel, the equivalent set would be the 10
biomes above, with ocean/beach as *terrain features* (below sea level / near-shore
material rules), lakes as features, and **no rivers**. Note the wiki also records that in
beta, tall grass generated essentially only in Plains and Rainforest, and snow could
appear on cold-forest/swampland hilltops without regenerating. (Source [5].)

## 2. Sea level, world height, coastlines/beaches (GEN_NOTES §1, §2, §4)

**Claim (GEN_NOTES §1):** "Beta-era sea level: ~Y 64 in the 0–255 world [community]."

**Verdict: CONFIRMED for sea level (exactly Y=64); CORRECTED for the world height.**

- Sea level history (Source [3], World generation/History): lowered **65 → 64** in Infdev
  `20100327`; it **stayed 64 through all of Beta 1.0–1.7.3**; lowered **64 → 63** in
  **Beta 1.8**. So for Beta 1.7.3 the sea level was exactly **Y=64**, not "~64".
- **World height correction:** during Beta the world was **128 blocks tall (Y 0–127)** with
  a build limit of 127 (minecraft.wiki Altitude/Height-limit pages: Beta 1.6 Test Build 3
  note "solid blocks can no longer be placed on layer 127"; release **1.2.1 / 12w07a**
  "height limit was doubled from 127 to 255"). (Sources [7], [8].) Terrain capped near
  Y 128 — the pre-1.8 biome page says mountains could reach "nearly 128 on the y-axis in
  any biome." (Source [5].) The **"0–255 world" is anachronistic for 1.7.3** — it began with
  release 1.2.1 (2012). Community sources that describe the whole pre-1.18 era as
  "0–255" (e.g. minecraftmaps.com) are loosely grouping eras; ore bands are anchored to
  the world floor (Y 0/bedrock), so they read the same in a 0–127 world.
- Consequence for GEN_NOTES §1's retuning: the historical ratio was sea level at ~50% of
  world height (64 of 128). BlockWorld's proposal (sea ≈16–32 in a −128..176 world) keeps
  a similar ~47–53% proportion, so the *feel* target is consistent even though the absolute
  numbers differ. (Design note, not a verification issue.)

**Coastlines / beaches (what happened at the shore)** — Source [5], "Terrain features"
section of Biome/Before Beta 1.8:

- Beaches were **generated next to oceans or lakes and covered all nearby low-lying
  shorelines**; they **could be found in any biome** (they were not a biome).
- **Two varieties: sand and gravel.** Sand beaches had **sandstone below the sand** and
  occasional **clay** patches; gravel beaches had no such subsurface band (and could hide
  caverns right underneath — the famous "404 challenge" seed exploited this).
- The beach/ocean-floor material was chosen **per X-Z coordinate** by the same algorithm
  (sand vs dirt vs gravel), and the surface was replaced with that material when the
  highest terrain block was at/just above sea level.
- **Ocean floors were almost always dirt**, sometimes gravel — *not* the sand/gravel/clay
  patchwork of post-1.8 oceans ("The lakebed was almost always consistently dirt").
  Sand/gravel/clay **disks** and proper ocean biomes arrived in Beta 1.8.
- **Every ocean water tile was a spring** (infinite water source) — relevant to GEN_NOTES
  §4's "static source bodies" choice: beta oceans were effectively infinite sources.
- Players frequently spawned on beaches (spawn logic sought sand).
- Beaches were **removed entirely in Beta 1.8**, returned as a sand-only biome in release
  1.1, and stone/gravel "stone shore" came in 1.7.2.

**Rivers:** none in beta. (Lakes — water and lava — generated since Alpha 1.2.6; Source
[3].) GEN_NOTES' "River/lake (derived)" row is fine for lakes only; a river *biome* is
post-1.8.

## 3. Caves (GEN_NOTES §5)

**Claim (GEN_NOTES §5):** "Community consensus: Minecraft caves are scaled 3D
Perlin-noise carving ('cheese' caves; large cheese caves documented since pre-Classic on
minecraft.wiki); tunnel/worm variants exist in clone implementations."

**Verdict: REFUTED as a description of Beta 1.7.3's mechanism. CONFIRMED that
tunnel/worm carving was the actual beta mechanism (not merely a clone invention).
REFUTED for ravines in 1.7.3.**

What the public sources show:

- **Beta 1.7.3 caves were carver ("worm") tunnels, carved subtractively after terrain.**
  A reconstruction by "How It Spawns" citing two decompiles of the Beta 1.7.3 server jar
  (`MapGenCaves`) describes: each chunk rolled once, **~1 in 15 chunks started a cave
  system**; a hit released carvers that **walk step-by-step, swerving and carving, stopping
  after 85–112 steps**. (Source [9].) The minecraft.wiki carver-cave description gives the
  same **85–112 block** trunk/branch lengths for the modern equivalent. (Source [10].)
- The **"Swiss cheese" look is real but older terminology for clustered carvers**: the
  wiki's cave history records that in Infdev `20100616-1808` caves became "so clustered
  that a cave could be described as 'Swiss cheese'" — i.e., the cheese appearance came from
  clustered/branching carvers, not from a 3D Perlin field. (Source [10].)
- **The formal noise-based "cheese / spaghetti / noodle" caves are a 1.17 feature**
  (snapshot 21w06a, "Revamped cave generation by adding cheese caves, spaghetti caves…"),
  generated *additively* from 3D Perlin noise as part of base terrain. They did **not**
  exist in the beta era. (Sources [10], [3].)
- **Tunnels/worms**: the GEN_NOTES frames worm-style carving as something found "in clone
  implementations" — in fact **worm/carver tunneling was what vanilla beta did**. The
  clones (Caveworm, CIS 460, OldGenerator-style reimplementations) are reconstructing the
  historical mechanism, not inventing an alternative. A code-level community account is
  blunt: "This is not how Minecraft generates its cave systems (at least up until v1.17)…
  The only 'noise' used for cave generation is java.util.Random" — random-walk carving with
  flattened-spheroid cross-sections. (Source [11].) Note the residual disagreement: a
  minority of community comments still claim "scaled 3D Perlin noise" for old caves
  (Source [12]); the decompile-based accounts above outweigh it, but the honest label for
  the *algorithm details* (exact step distribution, branching rules) is community
  reconstruction.
- **Ravines did not exist in Beta 1.7.3.** They were added in **Beta 1.8** together with
  strongholds, villages and mineshafts. (Sources [3], [4].) Community mods explicitly
  "backported ravine code from Beta 1.8.1 into Beta 1.7.3" because 1.7.3 lacked them.
  (Source [13].)
- Known beta quirk relevant to implementation: Beta 1.7.3 had a **cave chunk-border bug**
  (flat walls "cutting off" caves at chunk borders, MC-7196), fixed in Beta 1.8. (Source
  [13].)

**Implication for BlockWorld §5:** the proposed "caverns = 3D simplex threshold + tunnels =
second noise band" is essentially the **1.17+** recipe. If the target is 1.7.3 feel, the
historically faithful option is carver/worm random-walk tunnels (which GEN_NOTES already
lists as "deferred"); a noise-cheese pass is a modern-MC ingredient, though it will still
*feel* beta-ish if kept sparse and below the surface crust. Also: beta caves carved
**through everything below the crust including underwater** (no aquifer concept), and
cave air was not separated from surface air.

## 4. Tree species and density per biome (GEN_NOTES §2 table)

**Claim (implicit in GEN_NOTES §2 table):** Plains = sparse oak; Forest = dense oak + some
birch; Taiga = spruce-dominant; oak/birch/spruce are the era's species.

**Verdict: CONFIRMED for species rules; UNCLEAR for exact per-biome density numbers.**

- **Only three tree species existed in Beta 1.7.3: oak, birch, spruce.** Birch and spruce
  were added in **Beta 1.2**: "birch trees generate in forests and spruce to generate in
  taiga **in place of oak trees**." (Sources [5], [14].) The Tree page confirms: Beta 1.2
  — "Birch and spruce trees introduced… **Oaks no longer generate in taigas**." (Source
  [14].)
- **Birch: Forest only.** "Forests are one of the only biomes where birch trees can
  spawn." (Source [5].)
- **Spruce: Taiga** (replacing oak). (Sources [5], [14].)
- **Large ("fancy") oaks:** the default tree feature generated oak with a **1-in-10 chance
  of a large oak** — `var1.nextInt(10) == 0 ? new WorldGenBigTree() : new WorldGenTrees()`
  in `BiomeGenBase` (Alpha 1.2.0 → Beta 1.7.3). (Sources [15], [6].) The Cursed Legacy
  docs state the same: "The default implementation generates oak trees, with one in ten
  trees being large oaks." (Source [6].)
- **Density mechanism:** trees were placed **per chunk** by the biome's decorator using a
  **trees-per-chunk** value; the modding docs confirm a per-biome "trees per chunk"
  property and mention "the extra tree that vanilla places in 1/10 chunks." (Source [6].)
  A later-era modding account describes the same pattern: a `treesPerChunk` field with "a
  1/10 chance per chunk of adding 1 to this value," which is how treeless biomes (Extreme
  Hills, Ocean, River — post-1.8 names) got their rare trees. (Source [16].)
- **Plains:** "The occasional trees do exist, though **very rarely**." (Source [5].) A
  Beta 1.7.3 biome-improvement mod notes it "made trees actually generate" in plains —
  consistent with vanilla plains being nearly treeless. (Source [17].)
- **Exact per-biome density values (trees/chunk for Forest, Taiga, etc.) are not
  documented in the public sources found** → UNCLEAR. The qualitative ordering
  (Forest dense ≫ Taiga moderate ≫ Plains ~nil) matches all descriptions, but no
  authoritative numbers were located. BlockWorld should treat its own density table as
  [proposed], not [documented].
- Minor ambiguity: the wiki's Taiga entry says "Spruce **and pine** trees," and Cursed
  Legacy lists five vanilla tree features including a `PineTree` ("lollipop" spruce-wood
  shape). Whether beta taiga visibly mixed two spruce shapes is not resolved by the
  sources found → UNCLEAR.
- Implementation note: in beta, trees/ores/etc. were placed by chunk **populators** when a
  chunk was first populated, and (due to a seeding bug) placement depended on **chunk
  generation order** — seeds did not reproduce feature layout exactly across orders.
  (Source [18].) BlockWorld's determinism-by-`detail_hash` approach is a deliberate
  improvement over this bug, which is fine.

## 5. Ore veins (GEN_NOTES §6)

**Claim (GEN_NOTES §6):** pre-1.18 Y bands "diamond and redstone in Y 1–15, lapis around
Y 14, gold below Y 32, iron below Y 64, coal everywhere below Y 128" (cited to
minecraftmaps.com); "Beta-era veins were random per-chunk blobs [community]."

**Verdict: CONFIRMED (bands quoted verbatim from the cited source; blob mechanism
confirmed by wiki history). UNCLEAR for exact beta per-chunk blob counts/sizes.**

- **Bands:** minecraftmaps.com's ore-distribution page states, for "1.17.1 and earlier":
  "the classic layout. World height ran from Y 0 to Y 255 and almost everything was
  uniform: **diamond and redstone in Y 1-15, lapis around Y 14, gold below Y 32, iron
  below Y 64, coal everywhere below Y 128.** Y 11 was the universal mining level."
  (Source [19].) The GEN_NOTES quote matches this verbatim. (Caveat from §2: during beta
  the world was 0–127, so "coal below Y 128" meant "everywhere"; bands are floor-anchored
  and read identically in both worlds.)
- **Blob mechanism:** wiki world-gen history confirms ore **blobs** throughout beta:
  blobs introduced Infdev `20100325-1545` ("Ore now generates in blobs, and their rarity
  now changes with altitude"); before `20100617-1531` ore was "generated with a random
  amount of blobs regardless of the type of ore"; **Beta 1.2 added lapis lazuli blobs** and
  (per the Ore page history) "increased the sizes of iron and diamond ore blobs"; **Beta 1.6
  Test Build 3**: "the frequency of ore blobs no longer varies per quadrant of the world."
  (Sources [3], [20].) So "random per-chunk blobs" is correct.
- **Beta-era measurements** (r/GoldenAgeMinecraft investigation of beta ore rates):
  starting points were drawn **uniformly across each ore's range** — e.g. **0–31 for gold,
  0–15 for diamond, lapis triangular**; observed peaks: gold+lapis ≈ Y 20, diamond ≈ Y 14,
  redstone ≈ Y 15; coal and iron rate was stationary with depth. (Source [21].) This
  corroborates the bands. Note: that post also found **no evidence** that Beta 1.2 changed
  ore *rates*, mildly contradicting the wiki's "increased blob sizes" note — treat the
  wiki line as low-confidence.
- **Exact per-chunk blob counts and sizes for beta specifically are not cleanly
  documented** in the public sources found → UNCLEAR. The nearest well-documented figures
  are from the **post-1.8** era (ore generation was unchanged from Beta 1.8 through 1.6.4,
  per an MCEdit-based community analysis): coal ≈ 20 attempts/chunk, veins size 1–17,
  Y 0–127; dirt 10/chunk size 1–33; measured diamond ≈ 3.1 blocks/chunk. (Source [22].)
  A Forge-config table (later version) lists coal 20/16, iron 20/8, gold 2/8, redstone 8/7,
  diamond 1/7, lapis normal-distribution/6 — useful as a sanity anchor, **not** beta-verified.
  (Source [23].) GEN_NOTES' own blob table (coal 8–14/chunk, etc.) is therefore correctly
  tagged [proposed]; nothing public pins beta counts.
- Small correction for §6: "Replace stone/andesite only" — **andesite/diorite/granite did
  not exist in beta** (added 14w02a, 1.8); beta ores replaced stone only.

## Sources

1. https://minecraft.wiki/w/B1.7.3 — Beta 1.7.3 release page (July 8, 2011; bug-fix release).
2. https://minecraft.fandom.com/wiki/Java_Edition_Beta_1.7.3 — trivia: "last version to
   feature the old pre-Beta 1.8 terrain generator"; MCUpdate Tumblr cite for the date.
3. https://minecraft.wiki/w/World_generation/History — timeline: sea level 65→64 (Infdev
   20100327) and 64→63 (Beta 1.8); Beta 1.8 biome/structure overhaul; ore-blob history;
   lakes (Alpha 1.2.6); birch/spruce/lapis (Beta 1.2); Beta 1.6 quadrant fix.
4. https://minecraft.wiki/w/Biome/Before_Beta_1.8 — pre-1.8 biome system: 13 biome types,
   temperature+rainfall placement, biome-independent height, beaches/ocean-floor rules,
   "biome graph used in Beta 1.7.3" image, per-biome generation conditions.
5. (same page as [4]; cited per-section above.)
6. https://minecraft-cursed-legacy.github.io/wiki/biome.html — Cursed Legacy API docs
   (Beta 1.7.3 modding): temperature×humidity placement (`humidity = temperature *
   humidity`), trees-per-chunk, 1-in-10 large oaks, tree feature list.
7. https://minecraft.wiki/w/Altitude (aka /w/Height_limit) — build limit 127 during Beta;
   doubled 127→255 in release 1.2.1 (12w07a).
8. https://minecraft.wiki/w/Ocean — modern sea level Y=63 and the "64 to 63" decrease note.
9. https://www.instagram.com/reel/DfNjPxvjx6H — "How It Spawns" reconstruction of Beta
   1.7.3 `MapGenCaves`: 1-in-15 chunks start caves; carvers walk 85–112 steps (cites two
   decompiles of the 1.7.3 server jar). Social-media source, but internally consistent
   with [10] and [11].
10. https://minecraft.wiki/w/Cave — carver-cave description (85–112 block trunks/branches);
    history: "Swiss cheese" clustering (Infdev 20100616-1808); 1.17/21w06a noise-cave
    overhaul (cheese/spaghetti/noodle).
11. https://www.reddit.com/r/VoxelGameDev/comments/1g298dr/question_about_perlin_wormsworm_caves —
    code-level account: pre-1.17 cave carving uses only java.util.Random (random-walk
    spheroid carving), not Perlin noise.
12. https://www.reddit.com/r/gamedev/comments/8b609p/how_did_minecraft_generate_its_caves —
    minority "scaled 3D Perlin noise" claims (recorded for balance).
13. https://www.minecraftforum.net/forums/mapping-and-modding-java-edition/minecraft-mods/mods-discussion/2485365-beta-1-7-3-mods-archive?page=2 —
    1.7.3 mod archive: ravines backported *from* 1.8.1 (i.e. absent in 1.7.3); MC-7196
    cave chunk-border bug fixed in 1.8.
14. https://minecraft.wiki/w/Tree — Beta 1.2: birch/spruce introduced; "Oaks no longer
    generate in taigas."
15. https://vgfacts.com/game/minecraftjavaedition/page-4?sortby=1&dir=2 — quotes
    BiomeGenBase tree-selection code (`nextInt(10) == 0 ? WorldGenBigTree : WorldGenTrees`)
    for Alpha 1.2.0–Beta 1.7.3. (Decompiled-code reference — see legal note.)
16. https://www.minecraftforum.net/forums/mapping-and-modding-java-edition/minecraft-mods/modification-development/2891157-how-do-i-add-custom-trees-to-my-biome —
    treesPerChunk decorator + 1/10-chunk extra tree mechanic (later-era version).
17. https://www.reddit.com/r/GoldenAgeMinecraft/comments/1u84fwc/improving_the_beta_173_biomes —
    beta-1.7.3 biome improvement mod notes (plains trees, taiga snow).
18. https://github.com/Spottedleaf/OldGenerator (mirror: https://modrinth.com/project/dYh1viUA) —
    beta 1.7.3 worldgen reimplementation; documents the populator chunk-order seeding bug.
    (Decompiled-code reference — see legal note.)
19. https://www.minecraftmaps.com/tools/ore-distribution — "1.17.1 and earlier" classic
    ore bands (quoted verbatim in GEN_NOTES §6).
20. https://minecraft.fandom.com/wiki/Ore — history: Beta 1.2 lapis added, iron/diamond blob
    sizes increased.
21. https://www.reddit.com/r/GoldenAgeMinecraft/comments/18siuak/the_minecraftwiki_states_that_beta_12_increased —
    beta ore-rate measurements: uniform start ranges (gold 0–31, diamond 0–15, lapis
    triangular), peaks gold/lapis ≈Y20, diamond ≈Y14, redstone ≈Y15.
22. https://www.minecraftforum.net/forums/mapping-and-modding-java-edition/recent-updates-and-snapshots/3027218-diamond-and-ore-spawn-rates-in-1-16-update-for —
    MCEdit analysis: "ore generation was unchanged from Beta 1.8 to 1.6.4"; coal 20/chunk
    size 1–17 Y0–127; diamond ≈3.1/chunk measured.
23. https://github.com/noahc3/oreconfig — later-version ore config table (sanity anchor only).

## Legal note (cross-reference to GEN_NOTES "Legal" line)

Sources [15], [18] and the decompiles behind [9] derive from Mojang's copyrighted code.
The *mechanics* they document (1-in-10 large oaks, carver walk lengths, populator order
dependence) are also attested by fan-wiki/community sources ([4], [5], [6], [10], [11],
[13], [21]), so BlockWorld can implement from the community-documented mechanics without
consulting decompiled code. Flagged here so the orchestrator can keep the "no Mojang code"
rule intact.

## Open items handed back to the orchestrator

1. **Phase 2 design decision:** confirm the target era. If "Beta 1.7.3 feel" is literal,
   GEN_NOTES §2's biome list and §5's noise-cave plan should be revised toward the pre-1.8
   model (10 climate biomes; beaches/oceans as terrain features; carver tunnels; no rivers,
   no ravines). If the target is "post-1.8 classic (1.0–1.7) feel," most GEN_NOTES claims
   stand as-is except sea level (63, not 64) and world height (0–255 valid from 1.2.1).
2. **Promote/demote tags:** §2 biome list should move from [community] to **refuted-corrected**
   (this doc §1); §5 blob counts stay [proposed] (no public beta numbers); §5 cave claim
   should be reworded (carvers were the historical mechanism).
3. **Unclear items to revisit if better sources surface:** exact beta trees-per-chunk values;
   exact beta ore blob counts/sizes; whether beta taiga mixed two spruce shapes.
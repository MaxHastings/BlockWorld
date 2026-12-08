use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use noise::{NoiseFn, Perlin};

pub const CHUNK_SIZE: i32 = 64;
pub const VIEW_RADIUS: i32 = 6;
/// Water surfaces here; terrain below it floods into oceans and lakes.
pub const SEA_LEVEL: i32 = 0;
/// Numerical tolerance on step climbs (master plan Step 2a / finding D2).
/// `walk_support` snaps `position.y = support + EYE_HEIGHT`, so the feet can
/// land a hair below the true integer (e.g. `(3.0 + 1.7) - 1.7 = 2.9999998`).
/// The step-limit comparison then treats a 1-block step as a wall at exactly
/// heights 3 and 63 — a permanent stuck. This epsilon widens the step limit so
/// the climb succeeds at every height. It is a numerical tolerance, not a feel
/// constant: physics constants (`MAX_STEP_HEIGHT`, `WATER_STEP_HEIGHT`) are
/// unchanged. Placed here (not game.rs) so horizontal stepping and floor support
/// share one definition.
pub const STEP_EPSILON: f32 = 1e-3;
#[path = "terrain/blocks.rs"]
pub mod blocks;
#[path = "terrain/light.rs"]
pub mod light;
#[path = "terrain/map.rs"]
pub mod map;
#[path = "terrain/material.rs"]
pub mod material;
#[path = "terrain/mesh.rs"]
pub mod mesh;
#[path = "terrain/trees.rs"]
pub mod trees;
#[path = "terrain/voxel_mesh.rs"]
pub mod voxel_mesh;
#[path = "terrain/voxels.rs"]
pub mod voxels;

#[derive(Clone)]
pub struct Terrain {
    seed: u32,
    noise: Perlin,
    cave_noise: Perlin,
    generation: u64,
    voxels: HashMap<(i32, i32), voxels::ChunkVoxels>,
    /// Player edits keyed by world coordinates. These survive chunk
    /// regeneration and are replayed onto freshly generated voxel chunks.
    edits: HashMap<(i32, i32, i32), u8>,
}

#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub elevation: f32,
    pub region: f32,
}

impl Terrain {
    pub fn new() -> Self {
        Self::with_seed(random_seed())
    }

    pub fn with_seed(seed: u32) -> Self {
        Self {
            seed,
            noise: Perlin::new(seed),
            cave_noise: Perlin::new(seed.wrapping_add(12345)),
            generation: 0,
            voxels: HashMap::new(),
            edits: HashMap::new(),
        }
    }

    pub fn regenerate(&mut self) {
        let next = random_seed();
        let seed = if next == self.seed {
            next.wrapping_add(1)
        } else {
            next
        };
        self.set_seed(seed);
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    pub fn set_seed(&mut self, seed: u32) {
        if self.seed != seed {
            self.seed = seed;
            self.noise = Perlin::new(seed);
            self.cave_noise = Perlin::new(seed.wrapping_add(12345));
            self.generation = self.generation.wrapping_add(1);
            self.voxels.clear();
            self.edits.clear();
        }
    }

    /// Restore a persisted world: seed first (clears caches), then the edit log.
    pub fn restore(&mut self, seed: u32, edits: HashMap<(i32, i32, i32), u8>) {
        self.set_seed(seed);
        self.edits = edits;
        self.voxels.clear();
    }

    /// The player edit log, for persistence.
    pub fn edit_log(&self) -> &HashMap<(i32, i32, i32), u8> {
        &self.edits
    }

    pub fn elevation_at(&self, x: i32, z: i32) -> f32 {
        self.shape_at(x, z).elevation
    }

    pub(crate) fn shape_at(&self, x: i32, z: i32) -> Shape {
        let sample = |scale: f64, dx: f64, dz: f64| {
            self.noise
                .get([x as f64 / scale + dx, z as f64 / scale + dz]) as f32
        };
        let region = self.region_at(x, z);
        let broad = sample(256.0, 0.0, 0.0) * 105.0;
        let ridges = (1.0 - sample(115.0, 31.0, -17.0).abs()) * 38.0 * region;
        let elevation = broad
            + ridges
            + sample(64.0, 0.0, 0.0) * 12.0
            + sample(18.0, 0.0, 0.0) * (2.0 + region * 3.0)
            + sample(5.0, 0.0, 0.0) * (0.7 + region);
        Shape { elevation, region }
    }

    fn region_at(&self, x: i32, z: i32) -> f32 {
        let value = self
            .noise
            .get([x as f64 / 360.0 + 91.0, z as f64 / 360.0 - 53.0]) as f32;
        smoothstep(-0.3, 0.4, value)
    }

    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        self.elevation_at(x, z).round() as i32
    }

    pub fn surface_variation(&self, x: i32, z: i32) -> (f32, f32) {
        let sample = |scale: f64, dx: f64, dz: f64| {
            self.noise
                .get([x as f64 / scale + dx, z as f64 / scale + dz]) as f32
        };
        (sample(110.0, 43.0, -77.0), sample(170.0, -131.0, 67.0))
    }

    pub fn andesite_at(&self, x: i32, y: i32, z: i32) -> bool {
        self.andesite_at_warp(x, y, z, self.andesite_warp(x, z))
    }

    /// The slow horizontal warp bends broad rock patches around the cliff.
    /// Including height keeps a tall wall from inheriting one column color;
    /// the warp itself is a pure function of (x, z), so column loops hoist it.
    pub fn andesite_warp(&self, x: i32, z: i32) -> f64 {
        self.noise
            .get([x as f64 / 88.0 + 211.0, z as f64 / 88.0 + 389.0])
            * 7.0
    }

    pub fn andesite_at_warp(&self, x: i32, y: i32, z: i32, warp: f64) -> bool {
        self.noise.get([
            x as f64 / 34.0 + 503.0,
            (y as f64 + warp) / 20.0 - 207.0,
            z as f64 / 34.0 + 139.0,
        ]) > 0.15
    }

    /// Raw cavern noise; caves carve where it exceeds the threshold.
    pub fn cave_cavern_noise(&self, x: i32, y: i32, z: i32) -> f64 {
        self.cave_noise
            .get([x as f64 / 42.0, y as f64 / 30.0, z as f64 / 42.0])
    }

    pub fn detail_hash(&self, x: i32, z: i32) -> u32 {
        let mut value =
            self.seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (z as u32).wrapping_mul(0x85ebca6b);
        value ^= value >> 16;
        value = value.wrapping_mul(0x7feb352d);
        value ^= value >> 15;
        value = value.wrapping_mul(0x846ca68b);
        value ^ (value >> 16)
    }

    /// Get or generate voxel data for a chunk, replaying any player edits.
    pub fn chunk_voxels(&mut self, chunk_x: i32, chunk_z: i32) -> &mut voxels::ChunkVoxels {
        if !self.voxels.contains_key(&(chunk_x, chunk_z)) {
            let voxels = voxels::generate_chunk(self, chunk_x, chunk_z);
            self.insert_generated(chunk_x, chunk_z, voxels);
        }
        self.voxels.get_mut(&(chunk_x, chunk_z)).unwrap()
    }

    /// Insert a freshly generated (clean) chunk into the cache, replaying the
    /// entire edit map onto it first. The voxel worker generates clean voxels
    /// — no edits travel to it — so replay happens here at insert; replaying
    /// the whole map is idempotent and cheap, and an edit made while the chunk
    /// was generating is never lost (master plan Step 1).
    pub fn insert_generated(&mut self, chunk_x: i32, chunk_z: i32, mut chunk: voxels::ChunkVoxels) {
        let origin_x = chunk_x * CHUNK_SIZE;
        let origin_z = chunk_z * CHUNK_SIZE;
        for (&(wx, wy, wz), &material) in &self.edits {
            if (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE)) == (chunk_x, chunk_z) {
                chunk.set(wx - origin_x, wy, wz - origin_z, material);
            }
        }
        self.voxels.insert((chunk_x, chunk_z), chunk);
    }

    /// Get immutable reference to chunk voxels (does not generate).
    pub fn get_voxels(&self, chunk_x: i32, chunk_z: i32) -> Option<&voxels::ChunkVoxels> {
        self.voxels.get(&(chunk_x, chunk_z))
    }

    /// Check if a world position is solid.
    ///
    /// Falls back to the pre-edit heightmap when the chunk has not been
    /// generated yet, so collision and raycasts stay sane at the edge of
    /// the loaded area instead of letting the player fall through.
    pub fn is_solid(&self, wx: i32, wy: i32, wz: i32) -> bool {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let (lx, lz) = (wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE));

        if let Some(voxels) = self.get_voxels(cx, cz) {
            voxels.is_solid(lx, wy, lz)
        } else if let Some(&material) = self.edits.get(&(wx, wy, wz)) {
            voxels::is_solid_id(material)
        } else {
            wy >= voxels::WORLD_FLOOR && wy <= self.height_at(wx, wz)
        }
    }

    /// Check if a world position holds a liquid.
    pub fn is_liquid(&self, wx: i32, wy: i32, wz: i32) -> bool {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let (lx, lz) = (wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE));

        if let Some(voxels) = self.get_voxels(cx, cz) {
            voxels.is_liquid(lx, wy, lz)
        } else if let Some(&material) = self.edits.get(&(wx, wy, wz)) {
            voxels::is_liquid_id(material)
        } else {
            false
        }
    }

    /// Material ID at a world position; AIR when nothing is known there.
    pub fn voxel_at(&self, wx: i32, wy: i32, wz: i32) -> u8 {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        if let Some(voxels) = self.get_voxels(cx, cz) {
            voxels.get(wx.rem_euclid(CHUNK_SIZE), wy, wz.rem_euclid(CHUNK_SIZE))
        } else if let Some(&material) = self.edits.get(&(wx, wy, wz)) {
            material
        } else {
            voxels::AIR
        }
    }

    /// Packed light (skylight high nibble, block light low nibble) from
    /// nearby loaded voxels. If the target chunk is still streaming, use
    /// the heightmap to estimate whether the cell is in open sky.
    pub fn light_probe(&self, wx: i32, wy: i32, wz: i32) -> u8 {
        light::probe((wx, wy, wz), |cx, cz| self.get_voxels(cx, cz)).unwrap_or_else(|| {
            if wy > self.height_at(wx, wz) {
                light::FULL_SKY
            } else {
                0
            }
        })
    }

    /// Top walkable surface (first air Y above the highest solid block) for
    /// a block column. Returns None only if the column is entirely air.
    pub fn column_surface(&self, wx: i32, wz: i32) -> Option<i32> {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let lz = wz.rem_euclid(CHUNK_SIZE);
        let lx = wx.rem_euclid(CHUNK_SIZE);
        if let Some(voxels) = self.get_voxels(cx, cz) {
            for y in (voxels::WORLD_FLOOR..voxels::WORLD_CEIL).rev() {
                if voxels.is_solid(lx, y, lz) {
                    return Some(y + 1);
                }
            }
            None
        } else {
            Some(self.height_at(wx, wz) + 1)
        }
    }

    /// Walkable surface height (feet level) at a world position, from voxel
    /// data when the chunk is generated. Blocks span [i, i+1), so the top of
    /// the highest solid block at height y is y+1; an all-air column reports
    /// the world floor so the player falls.
    pub fn ground_surface(&self, x: f32, z: f32) -> f32 {
        let wx = x.floor() as i32;
        let wz = z.floor() as i32;
        self.column_surface(wx, wz)
            .map(|y| y as f32)
            .unwrap_or(voxels::WORLD_FLOOR as f32)
    }

    /// Top of the highest solid in a block column whose top face is at or
    /// below `step_limit` — the support a walking player can stand on or step
    /// onto in that column. Ceilings and overhangs above the limit are excluded.
    /// Returns the world floor when nothing qualifies. Shared by `walk_support`
    /// and the candidate-lift computation (master plan Step 2a).
    ///
    /// Ungenerated chunk: fall back to the heightmap column top, capped by the
    /// step limit — never report a support above the limit, so a player below
    /// the surface (cave or dug shaft while the chunk is still generating)
    /// steps up gradually instead of being clamped up to the surface
    /// (master plan Step 1 / finding D1).
    pub fn column_support(&self, wx: i32, wz: i32, step_limit: f32) -> f32 {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        if let Some(voxels) = self.get_voxels(cx, cz) {
            let lx = wx.rem_euclid(CHUNK_SIZE);
            let lz = wz.rem_euclid(CHUNK_SIZE);
            // Scan downward from the highest candidate block. Capping the start
            // by the column top keeps the scan short near the feet instead of
            // descending from a high surface.
            let column_top = voxels.top(lx, lz);
            let start_y = (step_limit - 1.0).floor().min(column_top as f32) as i32;
            for y in (voxels::WORLD_FLOOR..=start_y).rev() {
                if voxels.is_solid(lx, y, lz) {
                    return (y + 1) as f32;
                }
            }
            return voxels::WORLD_FLOOR as f32;
        }
        let surface = (self.height_at(wx, wz) + 1) as f32;
        surface.min(step_limit)
    }

    /// Top of the highest support below the feet that the player can stand on
    /// or step onto: the top face of the highest solid whose top is at or below
    /// `feet_y + max_step_height`. Ceilings and overhangs above that limit are
    /// excluded, so walking underground rests on the cave floor instead of being
    /// teleported to the surface (consolidation finding N1 / Step 3.1). A
    /// one-block step lifts the player; `ground_surface`/`column_surface` keep
    /// their column-top semantics for spawn. Returns the world floor when
    /// nothing supports the feet.
    ///
    /// The step epsilon keeps a 1-block step climbable even when the feet snap
    /// a hair below the true integer (master plan Step 2a / finding D2).
    #[cfg(test)]
    pub fn walk_support(&self, x: f32, z: f32, feet_y: f32, max_step_height: f32) -> f32 {
        let wx = x.floor() as i32;
        let wz = z.floor() as i32;
        self.column_support(wx, wz, feet_y + max_step_height + STEP_EPSILON)
    }

    /// Drop cached voxel chunks more than `radius` chunks away from
    /// (chunk_x, chunk_z), keeping the edit map intact. The mesher worker uses
    /// this to keep its persistent voxel cache from growing without bound as
    /// the player explores; evicted chunks are regenerated on demand (with
    /// their edits replayed) if they are ever needed again.
    pub fn retain_voxels_near(&mut self, chunk_x: i32, chunk_z: i32, radius: i32) {
        self.voxels.retain(|&(cx, cz), _| {
            (cx - chunk_x).abs() <= radius && (cz - chunk_z).abs() <= radius
        });
    }

    /// Record a player edit and apply it to the chunk if already generated.
    pub fn set_voxel(&mut self, wx: i32, wy: i32, wz: i32, material: u8) {
        if !(voxels::WORLD_FLOOR..voxels::WORLD_CEIL).contains(&wy) {
            return;
        }
        self.edits.insert((wx, wy, wz), material);
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let (lx, lz) = (wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE));
        if let Some(voxels) = self.voxels.get_mut(&(cx, cz)) {
            voxels.set(lx, wy, lz, material);
        }
    }

    /// Apply a batch of edits, replaying them onto the edit map and onto any
    /// chunk that is already cached. The mesher worker keeps a persistent
    /// voxel cache across requests, so an edit that lands in an already
    /// generated chunk must update those voxels directly — not just the map —
    /// or the rebuild would mesh stale data. Edits in not-yet-generated chunks
    /// are picked up when those chunks are created (see `chunk_voxels`).
    pub fn apply_edits(&mut self, edits: &[((i32, i32, i32), u8)]) {
        for &(position, material) in edits {
            self.set_voxel(position.0, position.1, position.2, material);
        }
    }

    /// Collect all edits within `radius` chunks of (chunk_x, chunk_z).
    pub fn edits_near(
        &self,
        chunk_x: i32,
        chunk_z: i32,
        radius: i32,
    ) -> Vec<((i32, i32, i32), u8)> {
        self.edits
            .iter()
            .filter(|entry| {
                let &(wx, _, wz) = entry.0;
                let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
                (cx - chunk_x).abs() <= radius && (cz - chunk_z).abs() <= radius
            })
            .map(|entry| (*entry.0, *entry.1))
            .collect()
    }
}

fn smoothstep(a: f32, b: f32, value: f32) -> f32 {
    let t = ((value - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn random_seed() -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    (nanos as u32) ^ ((nanos >> 32) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_produces_same_heights() {
        let a = Terrain::with_seed(42);
        let b = Terrain::with_seed(42);
        for (x, z) in [(-65, -1), (0, 0), (63, 64), (512, -345)] {
            assert_eq!(a.height_at(x, z), b.height_at(x, z));
        }
    }

    #[test]
    fn same_seed_produces_same_voxels() {
        let mut a = Terrain::with_seed(42);
        let mut b = Terrain::with_seed(42);
        for (cx, cz) in [(0, 0), (3, -2)] {
            a.chunk_voxels(cx, cz);
            b.chunk_voxels(cx, cz);
            assert_eq!(
                a.get_voxels(cx, cz).unwrap().as_bytes(),
                b.get_voxels(cx, cz).unwrap().as_bytes(),
                "chunk ({cx}, {cz}) differs between same-seed terrains"
            );
        }
    }

    /// Cave-system S2 hard acceptance — envelope-proof test pair, half 1:
    /// chunks generated in forward, reverse, and shuffled order produce
    /// byte-identical voxels on all three sampled windows (owner seed
    /// 2644525440, seed 42, seed 987654). Generation order never affects
    /// output — this kills the beta populator-order bug class and is the
    /// standing guard for the carver envelope (TECHNICAL.md determinism
    /// rule). The seamlessness half is the probe's cave-level border-pair
    /// check (`--gate-seamless`).
    #[test]
    fn generation_order_does_not_change_voxels() {
        let windows: [(u32, i32, i32, i32, i32); 3] = [
            (2644525440, 10, 8, 12, 10),
            (42, 0, 0, 2, 2),
            (987654, 5, 5, 7, 7),
        ];
        for &(seed, cx0, cz0, cx1, cz1) in &windows {
            let coords: Vec<(i32, i32)> = (cx0..=cx1)
                .flat_map(|cx| (cz0..=cz1).map(move |cz| (cx, cz)))
                .collect();
            let mut forward = Terrain::with_seed(seed);
            for &(cx, cz) in &coords {
                forward.chunk_voxels(cx, cz);
            }
            let mut reverse = Terrain::with_seed(seed);
            for &(cx, cz) in coords.iter().rev() {
                reverse.chunk_voxels(cx, cz);
            }
            let mut shuffled = coords.clone();
            shuffled.sort_by_key(|&(cx, cz)| forward.detail_hash(cx, cz));
            let mut shuffled_terrain = Terrain::with_seed(seed);
            for &(cx, cz) in &shuffled {
                shuffled_terrain.chunk_voxels(cx, cz);
            }
            for &(cx, cz) in &coords {
                let reference = forward.get_voxels(cx, cz).unwrap().as_bytes();
                assert_eq!(
                    reference,
                    reverse.get_voxels(cx, cz).unwrap().as_bytes(),
                    "seed {seed} chunk ({cx}, {cz}): reverse-order generation differs"
                );
                assert_eq!(
                    reference,
                    shuffled_terrain.get_voxels(cx, cz).unwrap().as_bytes(),
                    "seed {seed} chunk ({cx}, {cz}): shuffled-order generation differs"
                );
            }
        }
    }

    /// Biome and ocean-fraction histogram probe (consolidation Step 2.4 / finding
    /// N8). Prints fractions and asserts loose ranges with headroom over the
    /// measured seed-42 values, so it catches catastrophic drift but not tuning
    /// (biome balance is a playtest observation, not an executor target).
    #[test]
    fn biome_histogram() {
        let terrain = Terrain::with_seed(42);
        let mut plains = 0_u32;
        let mut forest = 0;
        let mut taiga = 0;
        let mut desert = 0;
        let mut mountains = 0;
        let biome_total = 200_u32 * 200;
        for x in -100..100 {
            for z in -100..100 {
                match map::column_at(&terrain, x, z).biome {
                    map::Biome::Plains => plains += 1,
                    map::Biome::Forest => forest += 1,
                    map::Biome::Taiga => taiga += 1,
                    map::Biome::Desert => desert += 1,
                    map::Biome::Mountains => mountains += 1,
                }
            }
        }
        let frac = |count: u32, total: u32| count as f64 / total as f64;
        println!(
            "BIOMES plains={plains} ({:.1}%) forest={forest} ({:.1}%) taiga={taiga} ({:.1}%) desert={desert} ({:.1}%) mountains={mountains} ({:.1}%)",
            frac(plains, biome_total) * 100.0,
            frac(forest, biome_total) * 100.0,
            frac(taiga, biome_total) * 100.0,
            frac(desert, biome_total) * 100.0,
            frac(mountains, biome_total) * 100.0
        );

        // Each biome present and none dominant (measured: desert ~3.4% is the
        // floor, mountains ~55.7% the ceiling; bounds add headroom).
        let fractions = [
            ("plains", frac(plains, biome_total)),
            ("forest", frac(forest, biome_total)),
            ("taiga", frac(taiga, biome_total)),
            ("desert", frac(desert, biome_total)),
            ("mountains", frac(mountains, biome_total)),
        ];
        for (name, fraction) in fractions {
            assert!(fraction > 0.01, "{name} fraction {fraction:.3} below 1%");
            assert!(fraction < 0.70, "{name} fraction {fraction:.3} above 70%");
        }

        // Ocean-fraction probe over a 360k-column window (matching the GEN_NOTES
        // histogram) — the global ratio is ~26.5%; the origin 40k window is
        // ocean-heavy, so a wide window is needed for the global figure.
        let mut ocean = 0_u32;
        let ocean_total = 600_u32 * 600;
        for x in -300..300 {
            for z in -300..300 {
                if terrain.height_at(x, z) < SEA_LEVEL {
                    ocean += 1;
                }
            }
        }
        let ocean_fraction = frac(ocean, ocean_total);
        println!(
            "OCEAN {ocean} ({:.1}%) of columns below sea level",
            ocean_fraction * 100.0
        );
        assert!(
            (0.215..=0.315).contains(&ocean_fraction),
            "ocean fraction {ocean_fraction:.3} outside 26.5% ±5%"
        );
    }

    /// Tree-density probe (consolidation Step 8.1 / finding (g)): counts trunk
    /// log voxels per biome over seed-42 dry land and reports logs per 100×100
    /// columns. Since Step 2.2 no trees exist below `SEA_LEVEL + 3`, so the
    /// counts are dry-land densities only (a drop vs the pre-2.2 world, where
    /// submerged columns also carried trees). Prints the measured values and
    /// asserts loose ranges with headroom — density balance is a playtest
    /// observation, not an executor tuning target.
    #[test]
    fn tree_density_per_biome() {
        let mut terrain = Terrain::with_seed(42);
        // Chunks (-2..2)² cover world columns [-128, 128)² — 16 chunks.
        for cx in -2..2 {
            for cz in -2..2 {
                terrain.chunk_voxels(cx, cz);
            }
        }

        let biome_index = |b: map::Biome| match b {
            map::Biome::Plains => 0,
            map::Biome::Forest => 1,
            map::Biome::Taiga => 2,
            map::Biome::Desert => 3,
            map::Biome::Mountains => 4,
        };
        let names = ["plains", "forest", "taiga", "desert", "mountains"];
        let mut area = [0_u64; 5];
        let mut logs = [0_u64; 5];

        // Denominator: biome area over the whole region.
        for wx in -128..128 {
            for wz in -128..128 {
                area[biome_index(map::column_at(&terrain, wx, wz).biome)] += 1;
            }
        }

        // Numerator: every trunk log voxel in the generated chunks, attributed
        // to the biome of its own column (LogTop variants are never stamped by
        // trees.rs, so the three Log ids are exactly the trunks).
        let is_trunk = |id: u8| {
            id == material::Material::OakLog as u8
                || id == material::Material::BirchLog as u8
                || id == material::Material::SpruceLog as u8
        };
        for cx in -2..2 {
            for cz in -2..2 {
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                let bytes = voxels.as_bytes();
                for (i, &byte) in bytes.iter().enumerate() {
                    if !is_trunk(byte) {
                        continue;
                    }
                    // blocks layout: ((x * CHUNK_SIZE + z) * WORLD_HEIGHT + (y - WORLD_FLOOR))
                    let xz = i / voxels::WORLD_HEIGHT as usize;
                    let wx = cx * CHUNK_SIZE + (xz / CHUNK_SIZE as usize) as i32;
                    let wz = cz * CHUNK_SIZE + (xz % CHUNK_SIZE as usize) as i32;
                    logs[biome_index(map::column_at(&terrain, wx, wz).biome)] += 1;
                }
            }
        }

        for (i, name) in names.iter().enumerate() {
            let density = if area[i] > 0 {
                logs[i] as f64 * 10_000.0 / area[i] as f64
            } else {
                0.0
            };
            println!(
                "TREES {name}: {} logs over {} columns = {:.1} per 100x100",
                logs[i], area[i], density
            );
        }

        // Structural: trees are never stamped in desert or mountain columns.
        assert_eq!(logs[3], 0, "desert columns must carry no tree logs");
        assert_eq!(logs[4], 0, "mountain columns must carry no tree logs");

        // Loose density bounds with headroom over the measured seed-42 values
        // (plains 4.8, forest 33.1, taiga 17.4 per 100x100; the origin window
        // is mountain-heavy and the >0.5 slope filter removes ~75% of
        // tree-eligible cells, so absolute density is low — balance is a
        // playtest observation, not an executor target). Bounds catch
        // catastrophic drift only: zero trees or an order-of-magnitude blowup.
        let density = |i: usize| {
            if area[i] > 0 {
                logs[i] as f64 * 10_000.0 / area[i] as f64
            } else {
                0.0
            }
        };
        assert!(
            (1.0..=60.0).contains(&density(0)),
            "plains density {:.1} outside 4.8 headroom bounds",
            density(0)
        );
        assert!(
            (5.0..=200.0).contains(&density(1)),
            "forest density {:.1} outside 33.1 headroom bounds",
            density(1)
        );
        assert!(
            (3.0..=150.0).contains(&density(2)),
            "taiga density {:.1} outside 17.4 headroom bounds",
            density(2)
        );
    }

    /// FNV-1a 64 over a chunk's raw voxel bytes — the consolidation golden hash.
    fn fnv1a_64(bytes: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for &byte in bytes {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    /// Golden chunk-hash guards for the consolidation refactor (Steps 2–7),
    /// re-pointed for the cave redesign (docs/design/cave-system.md §7.5).
    ///
    /// Dry chunks (0, 1) and (1, 1) sit fully above sea level (seed-42
    /// minimum column heights 78 and 111), so no consolidation surface rule
    /// touches them. Their hashes were re-baselined at cave-system S2
    /// (DECISIONS #29): the carver-worm networks change generation inside
    /// these chunks intentionally, exactly like the recorded ocean deltas.
    /// Cave-system S3 re-points them again under the same citation (DECISIONS
    /// #30): the entrance pass opens entrances inside the guard chunks too.
    /// The breach-depth re-tune (12 → 20, DECISIONS #31 amendment / #32)
    /// re-points them once more under the #29/#30 sequence: deeper candidate
    /// depth changes the entrance pass inside the guard chunks too. The guard
    /// now asserts the NEW baseline and resumes catching unintended drift; any
    /// further drift is a generation regression and the executor must stop and
    /// investigate.
    ///
    /// Ocean chunks (-3, 3) and (-2, 3) contain submerged columns and
    /// changed in Step 2.1 (sandy ocean floors); their pre-change hashes are
    /// recorded for the change log but are deliberately NOT asserted.
    #[test]
    fn golden_chunk_hashes_guard_consolidation() {
        let mut terrain = Terrain::with_seed(42);

        // Dry guards: strict, asserted at the cave-redesign baseline.
        let dry = [
            ((0, 1), 0xc46c4442b2121c66u64),
            ((1, 1), 0xbd01ba06c7953b57u64),
        ];
        for &((cx, cz), expected) in &dry {
            terrain.chunk_voxels(cx, cz);
            let voxels = terrain.get_voxels(cx, cz).unwrap();
            let hash = fnv1a_64(voxels.as_bytes());
            println!("dry chunk ({cx}, {cz}) hash {hash:#018x}");
            assert_eq!(
                hash, expected,
                "dry chunk ({cx}, {cz}) drifted — generation regression"
            );
        }

        // Ocean deltas: recorded for the change log, not asserted (Step 2.1
        // changes them intentionally). Print so the executor can record drift.
        let ocean = [
            ((-3, 3), 0x65baf742ef3e1cc6u64), // EXPECTED CHANGE in Step 2.1
            ((-2, 3), 0x518fe37010aa6166u64), // EXPECTED CHANGE in Step 2.1
        ];
        for &((cx, cz), recorded) in &ocean {
            terrain.chunk_voxels(cx, cz);
            let voxels = terrain.get_voxels(cx, cz).unwrap();
            println!(
                "ocean chunk ({cx}, {cz}) hash {:#018x} (recorded {recorded:#018x}; Step 2.1 will change it)",
                fnv1a_64(voxels.as_bytes())
            );
        }
    }

    #[test]
    fn trees_are_breakable_voxels() {
        let mut terrain = Terrain::with_seed(42);
        // Oak trunk at (45, 5), ground 51, entirely inside chunk (0, 0).
        terrain.chunk_voxels(0, 0);
        assert!(terrain.is_solid(45, 52, 5));
        let voxels = terrain.get_voxels(0, 0).unwrap();
        assert_eq!(voxels.get(45, 52, 5), material::Material::OakLog as u8);
        let canopy = (43..=47)
            .flat_map(|x| (3..=7).map(move |z| (x, z)))
            .flat_map(|(x, z)| (51..=60).map(move |y| (x, y, z)))
            .any(|(x, y, z)| voxels.get(x, y, z) == material::Material::OakLeaves as u8);
        assert!(canopy, "oak canopy should contain leaves");
    }

    #[test]
    fn border_trees_appear_in_both_chunks() {
        let mut terrain = Terrain::with_seed(42);
        // Oak trunk at world (62, 31): local x 62 in chunk (0, 0), one block
        // from the x border; the canopy reaches two blocks past it into chunk
        // (1, 0). Dry and above the beach band. (The previous trunk at
        // (-73, -66) was submerged at height -45 and is now excluded by the
        // sea-level tree rule — consolidation Step 2.2.)
        terrain.chunk_voxels(0, 0);
        terrain.chunk_voxels(1, 0);
        let west = terrain.get_voxels(0, 0).unwrap();
        let east = terrain.get_voxels(1, 0).unwrap();
        assert_eq!(west.get(62, 66, 31), material::Material::OakLog as u8);
        let crossing = (66..=72)
            .flat_map(|y| (28..=35).map(move |z| (y, z)))
            .any(|(y, z)| east.get(0, y, z) == material::Material::OakLeaves as u8);
        assert!(crossing, "canopy should cross the chunk border");
    }

    #[test]
    fn low_terrain_fills_with_water() {
        let mut terrain = Terrain::with_seed(42);
        let mut low = None;
        'scan: for x in -100..100 {
            for z in -100..100 {
                if terrain.height_at(x, z) < -20 {
                    low = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (lx, lz) = low.expect("seed 42 should have terrain below sea level");
        let (cx, cz) = (lx.div_euclid(CHUNK_SIZE), lz.div_euclid(CHUNK_SIZE));
        terrain.chunk_voxels(cx, cz);
        let voxels = terrain.get_voxels(cx, cz).unwrap();
        let (lxs, lzs) = (lx.rem_euclid(CHUNK_SIZE), lz.rem_euclid(CHUNK_SIZE));
        let height = terrain.height_at(lx, lz);
        assert_eq!(
            voxels.get(lxs, SEA_LEVEL, lzs),
            material::Material::Water as u8
        );
        assert_eq!(
            voxels.get(lxs, height + 1, lzs),
            material::Material::Water as u8
        );
    }

    /// Ocean floors are sandy (consolidation Step 2.1 / finding a): no GrassTop
    /// or Snow at or below sea level anywhere, and every submerged non-rock
    /// column has a Sand surface. Scans the 3×3 chunk region around a fully
    /// submerged ocean chunk at seed 42. Cave-system S3 disposition (§4.2):
    /// ocean-floor entrances are legitimate — a breached submerged column
    /// (entrance opening) has AIR at its surface height instead of sand; the
    /// sand rule holds for every undisturbed submerged column, and the opening
    /// invariant is asserted for the breached ones.
    #[test]
    fn ocean_floors_are_sandy_and_free_of_grass_and_snow() {
        let mut terrain = Terrain::with_seed(42);
        let center_x = -3;
        let center_z = 3;
        let mut submerged_checked = 0;
        let mut breached_checked = 0;
        for cx in (center_x - 1)..=(center_x + 1) {
            for cz in (center_z - 1)..=(center_z + 1) {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                let origin_x = cx * CHUNK_SIZE;
                let origin_z = cz * CHUNK_SIZE;
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = origin_x + x;
                        let wz = origin_z + z;
                        let column = map::column_at(&terrain, wx, wz);
                        let height = column
                            .height
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        let rock = matches!(column.ground, map::Ground::Rock { .. });
                        let top = SEA_LEVEL.min(height);
                        for y in voxels::WORLD_FLOOR..=top {
                            let found = voxels.get(x, y, z);
                            assert_ne!(
                                found,
                                material::Material::GrassTop as u8,
                                "GrassTop at ({wx}, {wz}) y={y} <= sea level"
                            );
                            assert_ne!(
                                found,
                                material::Material::Snow as u8,
                                "Snow at ({wx}, {wz}) y={y} <= sea level"
                            );
                        }
                        if height < SEA_LEVEL && !rock {
                            submerged_checked += 1;
                            // Cave-system S3 disposition (§4.2): ocean-floor
                            // entrances are legitimate — the entrance pass
                            // clears the sand surface block of candidate
                            // columns, so a breached submerged column has AIR
                            // at y=height (the opening, dry air under the water
                            // column) instead of sand. The sand rule holds for
                            // every undisturbed submerged column.
                            if voxels.get(x, height, z) == voxels::AIR {
                                breached_checked += 1;
                            } else {
                                assert_eq!(
                                    voxels.get(x, height, z),
                                    material::Material::Sand as u8,
                                    "submerged column ({wx}, {wz}) surface at y={height} is not sand"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(
            submerged_checked > 0,
            "test region should contain submerged columns"
        );
        println!(
            "ocean-floor check: {submerged_checked} submerged columns sandy; {breached_checked} breached (entrance openings); no GrassTop/Snow <= sea level"
        );
    }

    /// Helper: a terrain with the plus-shaped five-chunk window around chunk
    /// (0, 0) generated and chunk (0, 0) cleared, so light_probe tests craft an
    /// exact voxel scene (consolidation Step 5.1).
    fn crafted_light_terrain() -> Terrain {
        let mut terrain = Terrain::with_seed(42);
        for &(cx, cz) in &[(0, 0), (0, -1), (0, 1), (-1, 0), (1, 0)] {
            terrain.chunk_voxels(cx, cz);
        }
        let voxels = terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in voxels::WORLD_FLOOR..voxels::WORLD_CEIL {
                    voxels.set(x, y, z, voxels::AIR);
                }
            }
        }
        terrain
    }

    #[test]
    fn light_probe_surface_bright_underground_dark() {
        let mut terrain = crafted_light_terrain();
        let voxels = terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in voxels::WORLD_FLOOR..=0 {
                    voxels.set(x, y, z, material::Material::Stone as u8);
                }
            }
        }
        // Open sky above the surface is full light; deep bedrock is dark.
        assert_eq!(terrain.light_probe(32, 5, 32), light::FULL_SKY);
        assert_eq!(terrain.light_probe(32, -50, 32), 0);
    }

    #[test]
    fn light_probe_underwater_is_attenuated() {
        let mut terrain = crafted_light_terrain();
        let voxels = terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in voxels::WORLD_FLOOR..=-20 {
                    voxels.set(x, y, z, material::Material::Stone as u8);
                }
                for y in -19..=0 {
                    voxels.set(x, y, z, material::Material::Water as u8);
                }
            }
        }
        let light = terrain.light_probe(32, 0, 32);
        assert!(
            (light >> 4) < 15,
            "water should attenuate skylight, got {}",
            light >> 4
        );
    }

    #[test]
    fn light_probe_near_torch_is_lit() {
        let mut terrain = crafted_light_terrain();
        let voxels = terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in voxels::WORLD_FLOOR..=20 {
                    voxels.set(x, y, z, material::Material::Stone as u8);
                }
            }
        }
        // Carve a buried room and put a torch in it.
        for x in 8..14 {
            for z in 8..14 {
                for y in 10..13 {
                    voxels.set(x, y, z, voxels::AIR);
                }
            }
        }
        voxels.set(10, 10, 10, material::Material::Torch as u8);
        let light = terrain.light_probe(11, 10, 10);
        assert!(
            light & 0xF > 0,
            "a torch should light nearby cells, got {}",
            light & 0xF
        );
    }

    #[test]
    fn single_cell_light_matches_the_mesh_flood_across_a_chunk_edge() {
        let mut terrain = crafted_light_terrain();
        for x in (CHUNK_SIZE - 4)..(CHUNK_SIZE + 4) {
            for z in 25..30 {
                for y in 148..153 {
                    let chunk = terrain.chunk_voxels(x.div_euclid(CHUNK_SIZE), 0);
                    let material = if y == 152 {
                        material::Material::Stone as u8
                    } else {
                        voxels::AIR
                    };
                    chunk.set(x.rem_euclid(CHUNK_SIZE), y, z, material);
                }
            }
        }
        terrain.set_voxel(CHUNK_SIZE, 150, 27, material::Material::Torch as u8);
        let get = |cx, cz| terrain.get_voxels(cx, cz).unwrap();
        let mesh_light = light::compute(
            get(0, 0),
            get(0, -1),
            get(0, 1),
            get(-1, 0),
            get(1, 0),
            0,
            0,
        );
        let target = (CHUNK_SIZE - 1, 150, 27);
        let expected = mesh_light.light_at(target.0, target.1, target.2);
        assert!(expected & 0xf > 0);
        assert_eq!(terrain.light_probe(target.0, target.1, target.2), expected);
    }

    /// No trees below sea level or in beach bands (consolidation Step 2.2 /
    /// finding a expansion 2). Scans the ocean area around a fully submerged
    /// chunk: no Log/Leaves voxels at or below sea level anywhere, and no tree
    /// voxels at all in submerged or beach-band columns (height < SEA_LEVEL + 3).
    #[test]
    fn no_trees_below_sea_level_or_in_beach_bands() {
        let mut terrain = Terrain::with_seed(42);
        let center_x = -3;
        let center_z = 3;
        let tree_ids = [
            material::Material::SpruceLog as u8,
            material::Material::OakLog as u8,
            material::Material::BirchLog as u8,
            material::Material::SpruceLeaves as u8,
            material::Material::OakLeaves as u8,
            material::Material::BirchLeaves as u8,
        ];
        let mut excluded_columns = 0;
        for cx in (center_x - 1)..=(center_x + 1) {
            for cz in (center_z - 1)..=(center_z + 1) {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                let origin_x = cx * CHUNK_SIZE;
                let origin_z = cz * CHUNK_SIZE;
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = origin_x + x;
                        let wz = origin_z + z;
                        let height = terrain
                            .height_at(wx, wz)
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        let below = SEA_LEVEL.min(height);
                        for y in voxels::WORLD_FLOOR..=below {
                            assert!(
                                !tree_ids.contains(&voxels.get(x, y, z)),
                                "tree voxel at y={y} <= sea level in ({wx}, {wz})"
                            );
                        }
                        if height < SEA_LEVEL + 3 {
                            excluded_columns += 1;
                            for y in (below + 1)..voxels::WORLD_CEIL {
                                assert!(
                                    !tree_ids.contains(&voxels.get(x, y, z)),
                                    "tree voxel in submerged/beach column ({wx}, {wz}) height {height}"
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(
            excluded_columns > 0,
            "test region should contain submerged/beach columns"
        );
        println!("no-tree check: {excluded_columns} submerged/beach columns tree-free");
    }

    #[test]
    fn high_terrain_stays_dry() {
        let mut terrain = Terrain::with_seed(42);
        let mut high = None;
        'scan: for x in -100..100 {
            for z in -100..100 {
                if terrain.height_at(x, z) > 50 {
                    high = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (hx, hz) = high.expect("seed 42 should have terrain above sea level");
        let (cx, cz) = (hx.div_euclid(CHUNK_SIZE), hz.div_euclid(CHUNK_SIZE));
        terrain.chunk_voxels(cx, cz);
        let voxels = terrain.get_voxels(cx, cz).unwrap();
        assert_ne!(
            voxels.get(
                hx.rem_euclid(CHUNK_SIZE),
                SEA_LEVEL,
                hz.rem_euclid(CHUNK_SIZE)
            ),
            material::Material::Water as u8
        );
    }

    #[test]
    fn shores_are_sandy() {
        let mut terrain = Terrain::with_seed(42);
        let mut shore = None;
        'scan: for x in -150..150 {
            for z in -150..150 {
                let column = map::column_at(&terrain, x, z);
                if column.height >= SEA_LEVEL - 3
                    && column.height <= SEA_LEVEL + 2
                    && matches!(column.ground, map::Ground::Grass { .. })
                {
                    shore = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (sx, sz) = shore.expect("seed 42 should have a grassy shore near sea level");
        let (cx, cz) = (sx.div_euclid(CHUNK_SIZE), sz.div_euclid(CHUNK_SIZE));
        terrain.chunk_voxels(cx, cz);
        let voxels = terrain.get_voxels(cx, cz).unwrap();
        let height = terrain.height_at(sx, sz);
        assert_eq!(
            voxels.get(sx.rem_euclid(CHUNK_SIZE), height, sz.rem_euclid(CHUNK_SIZE)),
            material::Material::Sand as u8
        );
    }

    #[test]
    fn liquid_queries() {
        let mut terrain = Terrain::with_seed(42);
        let mut low = None;
        'scan: for x in -100..100 {
            for z in -100..100 {
                if terrain.height_at(x, z) < -20 {
                    low = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (lx, lz) = low.expect("seed 42 should have terrain below sea level");
        terrain.chunk_voxels(lx.div_euclid(CHUNK_SIZE), lz.div_euclid(CHUNK_SIZE));
        assert!(terrain.is_liquid(lx, SEA_LEVEL, lz));
        assert!(!terrain.is_liquid(lx, SEA_LEVEL + 10, lz));
        assert!(!terrain.is_liquid(lx, terrain.height_at(lx, lz) - 1, lz));

        let mut high = None;
        'scan: for x in -100..100 {
            for z in -100..100 {
                if terrain.height_at(x, z) > 50 {
                    high = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (hx, hz) = high.expect("seed 42 should have terrain above sea level");
        terrain.chunk_voxels(hx.div_euclid(CHUNK_SIZE), hz.div_euclid(CHUNK_SIZE));
        let above = terrain.height_at(hx, hz) + 1;
        terrain.set_voxel(hx, above, hz, material::Material::Water as u8);
        assert!(terrain.is_liquid(hx, above, hz));
    }

    #[test]
    fn cave_porosity_stays_in_range() {
        let mut terrain = Terrain::with_seed(42);
        let mut carved = 0_u64;
        let mut solid = 0_u64;
        for cx in 0..2 {
            for cz in 0..2 {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let height = terrain.height_at(cx * CHUNK_SIZE + x, cz * CHUNK_SIZE + z);
                        // Cave-system S3 (§7.1 caveat): the cave-cell bound is
                        // AIR at y <= the column's noise height — entrance
                        // openings count. The crust-bound (height - 3)
                        // definition would silently under-count them.
                        let bound = height.min(voxels::WORLD_CEIL - 1);
                        for y in (voxels::WORLD_FLOOR + 1)..=bound {
                            if voxels.get(x, y, z) == voxels::AIR {
                                carved += 1;
                            } else {
                                solid += 1;
                            }
                        }
                    }
                }
            }
        }
        let porosity = carved as f64 / (carved + solid) as f64 * 100.0;
        // Surface-bound porosity ~8% at seed 42; the range is the standing
        // catastrophic-drift guard (design target 4-8% per
        // docs/design/cave-system.md §7.2, gated by the probe, not here).
        assert!(
            (3.0..=12.0).contains(&porosity),
            "cave porosity {porosity:.2}% out of range"
        );
    }

    /// Cave-system S3 sweep (§7.3), S5-adjusted: a column is breached when
    /// its surface cell (y == the noise height) is AIR — fill_column makes it
    /// solid and the ravine/entrance passes are the only writers that clear it,
    /// so no opening ever sits above the surface block. (The marker is NOT
    /// "top < height": fill_water stacks water above submerged columns, so a
    /// breached ocean-floor opening — §4.2's dry-air-under-water case — has
    /// top = SEA_LEVEL > height.) The per-chunk thinning guarantee applies to
    /// ENTRANCE-PASS openings: kept openings within one chunk are pairwise
    /// Chebyshev more than ENTRANCE_MIN_SPACING apart. Ravine cuts are
    /// contiguous wide breaches (every ravine column has an orthogonal breach
    /// neighbor — width >= RAVINE_WIDTH_LO = 5), while entrance-pass openings
    /// are never adjacent to another opening (spacing >= 7) — so the thinning
    /// check scopes to openings with NO orthogonal opening neighbor, which is
    /// exactly the entrance-pass set under the pinned constants (an entrance
    /// opening adjacent to a ravine edge is the one documented exception).
    /// Cross-border opening pairs are unconstrained by the per-chunk pass;
    /// the global guard is the probe's density cap, §7.2. Checked on the owner
    /// window and the seed-42 window; fails loudly if either window has no
    /// entrances.
    #[test]
    fn entrance_openings_are_thinned_and_breach_the_surface() {
        let windows: [(u32, i32, i32, i32, i32); 2] =
            [(2644525440, 10, 8, 12, 10), (42, 0, 0, 2, 2)];
        for &(seed, cx0, cz0, cx1, cz1) in &windows {
            let mut terrain = Terrain::with_seed(seed);
            let mut entrances = 0usize;
            for cx in cx0..=cx1 {
                for cz in cz0..=cz1 {
                    terrain.chunk_voxels(cx, cz);
                    let voxels = terrain.get_voxels(cx, cz).unwrap();
                    let mut openings: Vec<(i32, i32)> = Vec::new();
                    for x in 0..CHUNK_SIZE {
                        for z in 0..CHUNK_SIZE {
                            let wx = cx * CHUNK_SIZE + x;
                            let wz = cz * CHUNK_SIZE + z;
                            let height = terrain
                                .height_at(wx, wz)
                                .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                            if voxels.get(x, height, z) == voxels::AIR {
                                entrances += 1;
                                openings.push((wx, wz));
                            }
                        }
                    }
                    // Thinning check scoped to entrance-pass openings: those
                    // with no orthogonal opening neighbor (ravine cuts are
                    // contiguous, so every ravine column has one — see doc).
                    let opening_set: std::collections::HashSet<(i32, i32)> =
                        openings.iter().copied().collect();
                    let isolated: Vec<(i32, i32)> = openings
                        .iter()
                        .copied()
                        .filter(|&(ox, oz)| {
                            !opening_set.contains(&(ox + 1, oz))
                                && !opening_set.contains(&(ox - 1, oz))
                                && !opening_set.contains(&(ox, oz + 1))
                                && !opening_set.contains(&(ox, oz - 1))
                        })
                        .collect();
                    for i in 0..isolated.len() {
                        for j in (i + 1)..isolated.len() {
                            let distance = (isolated[i].0 - isolated[j].0)
                                .abs()
                                .max((isolated[i].1 - isolated[j].1).abs());
                            assert!(
                                distance > voxels::ENTRANCE_MIN_SPACING,
                                "seed {seed}: entrance openings ({}, {}) and ({}, {}) in one chunk are only {distance} apart (ENTRANCE_MIN_SPACING = {})",
                                isolated[i].0,
                                isolated[i].1,
                                isolated[j].0,
                                isolated[j].1,
                                voxels::ENTRANCE_MIN_SPACING
                            );
                        }
                    }
                }
            }
            assert!(
                entrances > 0,
                "seed {seed} window chunks ({cx0},{cz0})-({cx1},{cz1}) should contain entrance openings"
            );
            println!(
                "seed {seed}: {entrances} breached openings (entrance-pass + ravine cuts) in chunks ({cx0},{cz0})-({cx1},{cz1})"
            );
        }
    }

    /// Cave-system S3 tree/plant sweep (§4.3/§7.3): no trunk or leaf voxel in
    /// any breached column (the tree skip rule), and zero plant overlays in
    /// breached columns (the undisturbed-surface rule — plants only grow where
    /// the column top equals the noise height). Breach marker: AIR at the
    /// column's noise height (water stacking above submerged columns keeps
    /// "top < height" wrong there). Full-window sweeps on the owner window.
    #[test]
    fn breached_columns_carry_no_trees_or_plants() {
        let mut terrain = Terrain::with_seed(2644525440);
        let tree_ids = [
            material::Material::SpruceLog as u8,
            material::Material::OakLog as u8,
            material::Material::BirchLog as u8,
            material::Material::SpruceLeaves as u8,
            material::Material::OakLeaves as u8,
            material::Material::BirchLeaves as u8,
        ];
        let mut breached = 0usize;
        for cx in 10..=12 {
            for cz in 8..=10 {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = cx * CHUNK_SIZE + x;
                        let wz = cz * CHUNK_SIZE + z;
                        let height = terrain
                            .height_at(wx, wz)
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        if voxels.get(x, height, z) != voxels::AIR {
                            continue;
                        }
                        breached += 1;
                        for y in voxels::WORLD_FLOOR..voxels::WORLD_CEIL {
                            assert!(
                                !tree_ids.contains(&voxels.get(x, y, z)),
                                "tree voxel at ({wx}, {y}, {wz}) in breached column"
                            );
                        }
                    }
                }
            }
        }
        assert!(breached > 0, "owner window should contain breached columns");

        // Plants are mesh-time overlays. A plant quad spans up to ~1 block past
        // its column center, so per-vertex mapping mis-attributes quads that
        // straddle a breached column; group the vertices into quads (6 each)
        // and map each quad to its center column instead. Each plant emits
        // exactly two quads (12 vertices), so the slice is a multiple of 6.
        let mut plant_quads_in_breached = 0usize;
        for cx in 10..=12 {
            for cz in 8..=10 {
                let mesh = voxel_mesh::build_chunk_mesh(&mut terrain, cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for quad in mesh.plants.as_chunks::<6>().0 {
                    let mut min_x = f32::MAX;
                    let mut max_x = f32::MIN;
                    let mut min_z = f32::MAX;
                    let mut max_z = f32::MIN;
                    for vertex in quad {
                        min_x = min_x.min(vertex.position[0]);
                        max_x = max_x.max(vertex.position[0]);
                        min_z = min_z.min(vertex.position[2]);
                        max_z = max_z.max(vertex.position[2]);
                    }
                    let wx = ((min_x + max_x) / 2.0).floor() as i32;
                    let wz = ((min_z + max_z) / 2.0).floor() as i32;
                    let (pcx, pcz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
                    if (pcx, pcz) != (cx, cz) {
                        continue;
                    }
                    let lx = wx.rem_euclid(CHUNK_SIZE);
                    let lz = wz.rem_euclid(CHUNK_SIZE);
                    let height = terrain
                        .height_at(wx, wz)
                        .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                    if voxels.get(lx, height, lz) == voxels::AIR {
                        plant_quads_in_breached += 1;
                    }
                }
            }
        }
        assert_eq!(
            plant_quads_in_breached, 0,
            "plants must never grow in breached columns (entrance openings)"
        );
        println!(
            "breached-column sweep: {breached} breached columns tree-free and plant-free on the owner window"
        );
    }

    /// Cave-system S3 entrance lighting (§4.4 value seam — NOT naga syntax):
    /// the entrance opening admits skylight (light_probe == FULL_SKY at the
    /// opening cell), and light reaches the connected cave with decay — a cave
    /// air cell buried beside an entrance shaft cell is lit but attenuated
    /// (0 < sky < 15). Real terrain on the owner seed, dry entrances only
    /// (submerged openings keep dry air under the water column with
    /// water-attenuated light — §4.2 — and are not the §4.4 shaft case).
    /// Fails loudly if the window has no dry entrances or no entrance with a
    /// buried cave neighbor. The plus-shaped five-chunk window truncation
    /// (BUG-001) is an accepted limitation: decay seams are only checked for
    /// neighbours inside the light window (same chunk or the four orthogonal
    /// neighbours).
    #[test]
    fn entrance_light_shafts_admit_skylight_and_decay() {
        let mut terrain = Terrain::with_seed(2644525440);
        // The owner window plus one chunk margin, so light_probe's plus-shaped
        // five-chunk window is complete for entrances near the border.
        for cx in 9..=13 {
            for cz in 7..=11 {
                terrain.chunk_voxels(cx, cz);
            }
        }
        let neighbors: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];
        let mut entrances = 0usize;
        let mut decay_seams = 0usize;
        for cx in 10..=12 {
            for cz in 8..=10 {
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = cx * CHUNK_SIZE + x;
                        let wz = cz * CHUNK_SIZE + z;
                        let height = terrain
                            .height_at(wx, wz)
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        if height < SEA_LEVEL || voxels.get(x, height, z) != voxels::AIR {
                            continue; // submerged opening or not an entrance
                        }
                        entrances += 1;
                        let opening = terrain.light_probe(wx, height, wz);
                        assert_eq!(
                            opening,
                            light::FULL_SKY,
                            "entrance opening ({wx}, {wz}) at y={height} must be sky-lit"
                        );
                        // Walk the contiguous air run down from the opening
                        // (the entrance shaft); every shaft cell is sky-lit.
                        // Buried cave-air neighbours of the run are lit by the
                        // entrance but attenuated (skylight spreads 1/block).
                        let mut y = height;
                        while y > voxels::WORLD_FLOOR && voxels.get(x, y, z) == voxels::AIR {
                            for &(dx, dy, dz) in &neighbors {
                                let nx = wx + dx;
                                let ny = y + dy;
                                let nz = wz + dz;
                                let (ncx, ncz) =
                                    (nx.div_euclid(CHUNK_SIZE), nz.div_euclid(CHUNK_SIZE));
                                // Light-window guard (BUG-001): only neighbours
                                // the five-chunk window actually contains, and
                                // only chunks whose OWN plus-window is fully
                                // generated (the owner window itself, margin
                                // 9..13 x 7..11 around it) — a cell in a margin
                                // chunk would fall back to the depth approx.
                                if (ncx, ncz) != (cx, cz)
                                    && (ncx, ncz) != (cx, cz - 1)
                                    && (ncx, ncz) != (cx, cz + 1)
                                    && (ncx, ncz) != (cx - 1, cz)
                                    && (ncx, ncz) != (cx + 1, cz)
                                {
                                    continue;
                                }
                                if !(10..=12).contains(&ncx) || !(8..=10).contains(&ncz) {
                                    continue;
                                }
                                let Some(nv) = terrain.get_voxels(ncx, ncz) else {
                                    continue;
                                };
                                let (nlx, nlz) =
                                    (nx.rem_euclid(CHUNK_SIZE), nz.rem_euclid(CHUNK_SIZE));
                                if nv.get(nlx, ny, nlz) != voxels::AIR || ny >= nv.top(nlx, nlz) {
                                    continue; // sky or solid, not a buried cave cell
                                }
                                let sky = terrain.light_probe(nx, ny, nz) >> 4;
                                assert!(
                                    (1..=14).contains(&sky),
                                    "buried cave cell ({nx}, {ny}, {nz}) beside entrance ({wx}, {wz}) should be lit-but-attenuated, got sky {sky}"
                                );
                                decay_seams += 1;
                            }
                            y -= 1;
                        }
                    }
                }
            }
        }
        assert!(
            entrances > 0,
            "owner window should contain dry entrance openings"
        );
        assert!(
            decay_seams > 0,
            "at least one entrance should light a buried cave cell beside its shaft"
        );
        println!(
            "entrance light: {entrances} dry entrances sky-lit at their openings; {decay_seams} buried cave decay seams lit-but-attenuated"
        );
    }

    /// Cave-system S4 (§4.2/§7.3): the dry-sub-sea rule — static water never
    /// flows into caves (BUG-002/DECISIONS #3); fill_water fills only ABOVE each
    /// column top. Full-window sweep on the owner window: every water cell sits
    /// above its column's noise height and at/below SEA_LEVEL; every cave cell
    /// (AIR at y <= height) at or below sea level therefore stays dry AIR —
    /// sub-sea caves under dry land and submerged-column caves stay dry sealed
    /// pockets (the beta-faithful default; the flooded alternative is an
    /// itemized owner option, §8 S4).
    #[test]
    fn water_stays_above_column_tops_and_out_of_caves() {
        let mut terrain = Terrain::with_seed(2644525440);
        let mut water_cells = 0usize;
        let mut subsea_cave_cells = 0usize;
        for cx in 10..=12 {
            for cz in 8..=10 {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = cx * CHUNK_SIZE + x;
                        let wz = cz * CHUNK_SIZE + z;
                        let height = terrain
                            .height_at(wx, wz)
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        for y in (voxels::WORLD_FLOOR + 1)..voxels::WORLD_CEIL {
                            let found = voxels.get(x, y, z);
                            if found == material::Material::Water as u8 {
                                water_cells += 1;
                                assert!(
                                    y > height,
                                    "water at ({wx}, {y}, {wz}) must sit above the column top ({height}) — water never enters caves"
                                );
                                assert!(
                                    y <= SEA_LEVEL,
                                    "water at ({wx}, {y}, {wz}) sits above sea level"
                                );
                            }
                            if y <= SEA_LEVEL && y <= height && found == voxels::AIR {
                                subsea_cave_cells += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(water_cells > 0, "owner window should contain ocean water");
        assert!(
            subsea_cave_cells > 0,
            "owner window should contain sub-sea cave air (non-vacuous sweep)"
        );
        println!(
            "water rule: {water_cells} water cells all above column tops and <= sea level; {subsea_cave_cells} sub-sea cave cells dry AIR"
        );
    }

    /// Cave-system S4 (§4.1/§7.3): ore invariant — floating-in-air = 0. Every
    /// ore cell in the window has >= 1 solid neighbor. Full-window sweep on the
    /// owner window (one-chunk margin generated so edge cells have real voxel
    /// neighbors).
    #[test]
    fn ore_never_floating() {
        let mut terrain = Terrain::with_seed(2644525440);
        for cx in 9..=13 {
            for cz in 7..=11 {
                terrain.chunk_voxels(cx, cz);
            }
        }
        let ore_ids = [
            material::Material::CoalOre as u8,
            material::Material::IronOre as u8,
            material::Material::GoldOre as u8,
            material::Material::LapisOre as u8,
            material::Material::DiamondOre as u8,
        ];
        let neighbors: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];
        let mut ore_cells = 0usize;
        let mut floating = 0usize;
        for cx in 10..=12 {
            for cz in 8..=10 {
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        for y in (voxels::WORLD_FLOOR + 1)..voxels::WORLD_CEIL {
                            if !ore_ids.contains(&voxels.get(x, y, z)) {
                                continue;
                            }
                            ore_cells += 1;
                            let wx = cx * CHUNK_SIZE + x;
                            let wz = cz * CHUNK_SIZE + z;
                            let mut solid_n = 0usize;
                            for &(dx, dy, dz) in &neighbors {
                                let (nx, ny, nz) = (wx + dx, y + dy, wz + dz);
                                let (ncx, ncz) =
                                    (nx.div_euclid(CHUNK_SIZE), nz.div_euclid(CHUNK_SIZE));
                                let Some(nv) = terrain.get_voxels(ncx, ncz) else {
                                    continue;
                                };
                                let (nlx, nlz) =
                                    (nx.rem_euclid(CHUNK_SIZE), nz.rem_euclid(CHUNK_SIZE));
                                if voxels::is_solid_id(nv.get(nlx, ny, nlz)) {
                                    solid_n += 1;
                                }
                            }
                            if solid_n == 0 {
                                floating += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(ore_cells > 0, "owner window should contain ore");
        assert_eq!(
            floating, 0,
            "{floating} ore cells float in air (invariant: 0)"
        );
        println!("ore invariant: {ore_cells} ore cells, floating-in-air 0 (owner window)");
    }

    /// Cave-system S5 (§8 S5 (c)): ravine-bottom cave connectivity. Samples
    /// regions deterministically until one has a ravine (at the 25% default,
    /// the miss probability over 32 regions is ~0.75^32 ≈ 1e-4 — not flaky),
    /// then floods the final air from the mid-path ravine bottom cell and
    /// requires the component to contain a pre-existing cave cell (AIR in the
    /// pre-ravine carve snapshot, below its own column's surface): the ravine
    /// bottom connects to the cave network, not a dead-end shaft.
    /// Interpretation recorded in the change log: "connects to" is checked
    /// strictly — the flood must touch pre-existing cave air; a ravine that
    /// never intersects cave air fails loudly (it would be a real finding).
    #[test]
    fn ravine_bottoms_connect_to_cave_air() {
        let terrain = Terrain::with_seed(2644525440);
        let neighbors: [(i32, i32, i32); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];
        let mut ravines_checked = 0usize;
        for region_index in 0..32 {
            let rx = region_index % 6;
            let rz = region_index / 6;
            let Some((path, _width, depth)) =
                voxels::ravine_test_seams::region_ravine_plan(&terrain, rx, rz)
            else {
                continue;
            };
            // Mid-path column: interior of the cut, not the tip.
            let &(px, pz) = &path[path.len() / 2];
            let (cx, cz) = (px.div_euclid(CHUNK_SIZE), pz.div_euclid(CHUNK_SIZE));
            let mut generated = terrain.clone();
            for dx in -1..=1 {
                for dz in -1..=1 {
                    generated.chunk_voxels(cx + dx, cz + dz);
                }
            }
            let voxels = generated.get_voxels(cx, cz).unwrap();
            let lx = px.rem_euclid(CHUNK_SIZE);
            let lz = pz.rem_euclid(CHUNK_SIZE);
            let height = generated
                .height_at(px, pz)
                .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
            let bottom_y = (height - depth).max(voxels::WORLD_FLOOR + 1);
            assert_eq!(
                voxels.get(lx, bottom_y, lz),
                voxels::AIR,
                "the ravine bottom cell ({px}, {bottom_y}, {pz}) must be carved"
            );
            // Pre-ravine snapshots for the 3x3 window (cave air = snapshot AIR).
            let mut snapshots = std::collections::HashMap::new();
            for dx in -1..=1 {
                for dz in -1..=1 {
                    snapshots.insert(
                        (cx + dx, cz + dz),
                        voxels::ravine_test_seams::carve_snapshot(&generated, cx + dx, cz + dz),
                    );
                }
            }
            // Flood the final air from the bottom cell; a visited cell that is
            // pre-existing cave air (snapshot AIR, below its own column's
            // surface) proves the connection.
            let mut visited = std::collections::HashSet::new();
            let mut queue = std::collections::VecDeque::new();
            visited.insert((px, bottom_y, pz));
            queue.push_back((px, bottom_y, pz));
            let mut connected = false;
            let mut visited_count = 0usize;
            while let Some((x, y, z)) = queue.pop_front() {
                visited_count += 1;
                if visited_count > 300_000 {
                    break;
                }
                let height_own = generated
                    .height_at(x, z)
                    .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                if y <= height_own {
                    let (ncx, ncz) = (x.div_euclid(CHUNK_SIZE), z.div_euclid(CHUNK_SIZE));
                    if let Some(snapshot) = snapshots.get(&(ncx, ncz)) {
                        let (nlx, nlz) = (x.rem_euclid(CHUNK_SIZE), z.rem_euclid(CHUNK_SIZE));
                        if snapshot.get(nlx, y, nlz) == voxels::AIR {
                            connected = true;
                            break;
                        }
                    }
                }
                for &(dx, dy, dz) in &neighbors {
                    let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                    if ny <= voxels::WORLD_FLOOR || ny > generated.height_at(nx, nz) {
                        continue;
                    }
                    let (ncx, ncz) = (nx.div_euclid(CHUNK_SIZE), nz.div_euclid(CHUNK_SIZE));
                    if !snapshots.contains_key(&(ncx, ncz)) || visited.contains(&(nx, ny, nz)) {
                        continue;
                    }
                    let v = generated.get_voxels(ncx, ncz).unwrap();
                    let (nlx, nlz) = (nx.rem_euclid(CHUNK_SIZE), nz.rem_euclid(CHUNK_SIZE));
                    if v.get(nlx, ny, nlz) == voxels::AIR {
                        visited.insert((nx, ny, nz));
                        queue.push_back((nx, ny, nz));
                    }
                }
            }
            ravines_checked += 1;
            assert!(
                connected,
                "the ravine bottom at ({px}, {bottom_y}, {pz}) does not connect to pre-existing cave air (flood visited {visited_count} cells)"
            );
            println!(
                "ravine connectivity: bottom ({px}, {bottom_y}, {pz}) connects to cave air (flood {visited_count} cells)"
            );
            break; // one ravine is the S5 (c) acceptance subject
        }
        assert!(
            ravines_checked > 0,
            "no sampled region contains a ravine — the S5 ravine pass is not firing (chance 25% per 8x8 region)"
        );
    }

    /// Cave-system S4 (§7.3): bedrock intact — the voxels::WORLD_FLOOR layer is solid
    /// bedrock in every column of every sampled window (full-domain sweep).
    #[test]
    fn bedrock_floor_is_intact_full_window() {
        let windows: [(u32, i32, i32, i32, i32); 2] =
            [(2644525440, 10, 8, 12, 10), (42, 0, 0, 2, 2)];
        for &(seed, cx0, cz0, cx1, cz1) in &windows {
            let mut terrain = Terrain::with_seed(seed);
            let mut columns = 0usize;
            for cx in cx0..=cx1 {
                for cz in cz0..=cz1 {
                    terrain.chunk_voxels(cx, cz);
                    let voxels = terrain.get_voxels(cx, cz).unwrap();
                    for x in 0..CHUNK_SIZE {
                        for z in 0..CHUNK_SIZE {
                            columns += 1;
                            let found = voxels.get(x, voxels::WORLD_FLOOR, z);
                            assert_eq!(
                                found,
                                material::Material::Bedrock as u8,
                                "seed {seed}: bedrock missing at ({}, {}) — y={}",
                                cx * CHUNK_SIZE + x,
                                cz * CHUNK_SIZE + z,
                                voxels::WORLD_FLOOR
                            );
                        }
                    }
                }
            }
            println!("seed {seed}: bedrock intact under {columns} columns");
        }
    }

    #[test]
    fn bedrock_floor_is_unbreakable() {
        let mut terrain = Terrain::with_seed(42);
        terrain.chunk_voxels(0, 0);
        let floor_material = terrain.voxel_at(0, voxels::WORLD_FLOOR, 0);
        assert_eq!(floor_material, material::Material::Bedrock as u8);
        assert!(voxels::is_bedrock(floor_material));
        assert!(terrain.is_solid(0, voxels::WORLD_FLOOR, 0));
    }

    #[test]
    fn ore_bands_hold_and_coal_generates() {
        let mut terrain = Terrain::with_seed(42);
        let coal_id = crate::terrain::material::Material::CoalOre as u8;
        let iron_id = crate::terrain::material::Material::IronOre as u8;
        let diamond_id = crate::terrain::material::Material::DiamondOre as u8;
        let mut coal = 0_u32;
        for cx in -1..=1 {
            for cz in -1..=1 {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        for y in voxels::WORLD_FLOOR..voxels::WORLD_CEIL {
                            let found = voxels.get(x, y, z);
                            if found == coal_id {
                                coal += 1;
                                assert!((voxels::WORLD_FLOOR..=SEA_LEVEL + 24).contains(&y));
                            } else if found == iron_id {
                                assert!(y <= SEA_LEVEL);
                            } else if found == diamond_id {
                                assert!((voxels::WORLD_FLOOR..=SEA_LEVEL - 112).contains(&y));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            coal > 0,
            "seed 42 should generate coal in the shallow bands"
        );
    }

    #[test]
    fn water_is_not_solid() {
        let mut terrain = Terrain::with_seed(42);
        terrain.chunk_voxels(0, 0);
        let surface = terrain.column_surface(0, 0).expect("terrain has ground");
        terrain.set_voxel(
            0,
            surface,
            0,
            crate::terrain::material::Material::Water as u8,
        );
        assert!(!terrain.is_solid(0, surface, 0));
        assert!(terrain.is_solid(0, surface - 1, 0));
    }

    #[test]
    fn regeneration_invalidates_chunk_generation() {
        let mut terrain = Terrain::with_seed(42);
        assert_eq!(terrain.generation(), 0);
        terrain.regenerate();
        assert_eq!(terrain.generation(), 1);
        assert_ne!(terrain.seed, 42);
    }

    #[test]
    fn apply_edits_updates_existing_voxel_chunks() {
        let mut terrain = Terrain::with_seed(42);
        terrain.chunk_voxels(0, 0);
        let surface = terrain.column_surface(0, 0).expect("terrain has ground");
        let dig_y = surface - 1;
        assert!(terrain.is_solid(0, dig_y, 0));

        terrain.apply_edits(&[((0, dig_y, 0), voxels::AIR)]);

        // The cached chunk's voxel must reflect the dig, not just the edit map.
        assert!(!terrain.is_solid(0, dig_y, 0));
        let chunk = terrain.get_voxels(0, 0).unwrap();
        assert_eq!(chunk.get(0, dig_y, 0), voxels::AIR);
    }

    #[test]
    fn apply_edits_records_edits_for_ungenerated_chunks() {
        let mut terrain = Terrain::with_seed(42);
        // Chunk (5,5) covers world x,z in 320..384 and has not been generated.
        // The world floor layer is always solid, so digging through it gives a
        // deterministic before/after regardless of the surface height.
        terrain.apply_edits(&[((320, voxels::WORLD_FLOOR, 320), voxels::AIR)]);

        terrain.chunk_voxels(5, 5);
        assert!(
            !terrain.is_solid(320, voxels::WORLD_FLOOR, 320),
            "edit recorded before generation must be replayed onto the chunk"
        );
    }

    #[test]
    fn retain_voxels_near_evicts_distant_chunks() {
        let mut terrain = Terrain::with_seed(42);
        terrain.chunk_voxels(0, 0);
        terrain.chunk_voxels(3, 0); // Chebyshev distance 3 -> kept at radius 3
        terrain.chunk_voxels(4, 0); // distance 4 -> evicted
        terrain.chunk_voxels(10, 10);

        terrain.retain_voxels_near(0, 0, 3);

        assert!(terrain.get_voxels(0, 0).is_some(), "center chunk retained");
        assert!(
            terrain.get_voxels(3, 0).is_some(),
            "boundary chunk retained"
        );
        assert!(
            terrain.get_voxels(4, 0).is_none(),
            "chunk past radius evicted"
        );
        assert!(
            terrain.get_voxels(10, 10).is_none(),
            "distant chunk evicted"
        );
    }

    #[test]
    fn evicted_chunk_regenerates_with_edits() {
        let mut terrain = Terrain::with_seed(42);
        // World (640,640) is chunk (10,10), local (0,0).
        terrain.chunk_voxels(10, 10);
        let surface = terrain
            .column_surface(640, 640)
            .expect("terrain has ground");
        let dig_y = surface - 1;
        terrain.set_voxel(640, dig_y, 640, voxels::AIR);
        assert!(!terrain.is_solid(640, dig_y, 640));

        // Evict the chunk, then regenerate it: the dig must survive via the map.
        terrain.retain_voxels_near(0, 0, 3);
        assert!(terrain.get_voxels(10, 10).is_none());
        terrain.chunk_voxels(10, 10);
        assert!(
            !terrain.is_solid(640, dig_y, 640),
            "edit must survive chunk eviction and regeneration"
        );
    }
}

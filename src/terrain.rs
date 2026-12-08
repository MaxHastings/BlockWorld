use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use noise::{NoiseFn, Perlin};

pub const CHUNK_SIZE: i32 = 64;
pub const VIEW_RADIUS: i32 = 6;
#[path = "terrain/blocks.rs"]
pub mod blocks;
#[path = "terrain/map.rs"]
pub mod map;
#[path = "terrain/material.rs"]
pub mod material;
#[path = "terrain/mesh.rs"]
pub mod mesh;
#[path = "terrain/voxels.rs"]
pub mod voxels;
#[path = "terrain/voxel_mesh.rs"]
pub mod voxel_mesh;

#[derive(Clone)]
pub struct Terrain {
    seed: u32,
    noise: Perlin,
    generation: u64,
    voxels: HashMap<(i32, i32), voxels::ChunkVoxels>,
    /// Player edits keyed by world coordinates. These survive chunk
    /// regeneration and are replayed onto freshly generated voxel chunks.
    edits: HashMap<(i32, i32, i32), u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tree {
    pub x: i32,
    pub z: i32,
    pub ground: i32,
    pub trunk_height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreePart {
    Trunk,
    Leaves,
}

#[derive(Clone, Copy, Debug)]
pub struct TreeBox {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub part: TreePart,
}

impl Tree {
    /// Bounding boxes in world space. Blocks span [x, x+1], so the trunk
    /// occupies the column starting at (x, z) and the ground surface sits
    /// one block above the column height.
    pub fn boxes(self) -> [TreeBox; 4] {
        let x = self.x as f32;
        let z = self.z as f32;
        let ground = self.ground as f32 + 1.0;
        let trunk_top = ground + self.trunk_height as f32;
        [
            TreeBox {
                min: [x, ground, z],
                max: [x + 1.0, trunk_top, z + 1.0],
                part: TreePart::Trunk,
            },
            TreeBox {
                min: [x - 2.0, trunk_top - 2.0, z - 2.0],
                max: [x + 3.0, trunk_top - 1.0, z + 3.0],
                part: TreePart::Leaves,
            },
            TreeBox {
                min: [x - 1.0, trunk_top - 1.0, z - 1.0],
                max: [x + 2.0, trunk_top + 1.0, z + 2.0],
                part: TreePart::Leaves,
            },
            TreeBox {
                min: [x, trunk_top + 1.0, z],
                max: [x + 1.0, trunk_top + 2.0, z + 1.0],
                part: TreePart::Leaves,
            },
        ]
    }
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
            self.generation = self.generation.wrapping_add(1);
            self.voxels.clear();
            self.edits.clear();
        }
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
        // The slow horizontal warp bends broad rock patches around the cliff.
        // Including height keeps a tall wall from inheriting one column color.
        let warp = self
            .noise
            .get([x as f64 / 88.0 + 211.0, z as f64 / 88.0 + 389.0])
            * 7.0;
        self.noise.get([
            x as f64 / 34.0 + 503.0,
            (y as f64 + warp) / 20.0 - 207.0,
            z as f64 / 34.0 + 139.0,
        ]) > 0.15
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

    pub fn trees_in_region(&self, min_x: i32, min_z: i32, max_x: i32, max_z: i32) -> Vec<Tree> {
        const SPACING: i32 = 20;
        let mut trees = Vec::new();
        for cell_z in (min_z.div_euclid(SPACING))..=(max_z.div_euclid(SPACING)) {
            for cell_x in (min_x.div_euclid(SPACING))..=(max_x.div_euclid(SPACING)) {
                let hash = self.detail_hash(cell_x, cell_z);
                let x = cell_x * SPACING + 4 + ((hash >> 4) % 12) as i32;
                let z = cell_z * SPACING + 4 + ((hash >> 12) % 12) as i32;
                if x < min_x || x >= max_x || z < min_z || z >= max_z || hash.is_multiple_of(3) {
                    continue;
                }
                let column = map::column_at(self, x, z);
                let grove = self.surface_variation(x, z).0;
                if !column.ground.is_grass()
                    || column.slope > 0.35
                    || column.elevation > 65.0
                    || column.elevation < -55.0
                    || grove < 0.02
                    || hash.is_multiple_of(5)
                {
                    continue;
                }
                trees.push(Tree {
                    x,
                    z,
                    ground: column.height,
                    trunk_height: 4 + ((hash >> 24) % 3) as i32,
                });
            }
        }
        trees
    }

    /// Get or generate voxel data for a chunk, replaying any player edits.
    pub fn chunk_voxels(&mut self, chunk_x: i32, chunk_z: i32) -> &mut voxels::ChunkVoxels {
        if !self.voxels.contains_key(&(chunk_x, chunk_z)) {
            let mut voxels = voxels::generate_chunk(self, chunk_x, chunk_z);
            let origin_x = chunk_x * CHUNK_SIZE;
            let origin_z = chunk_z * CHUNK_SIZE;
            for (&(wx, wy, wz), &material) in &self.edits {
                let lx = wx - origin_x;
                let lz = wz - origin_z;
                if (0..CHUNK_SIZE).contains(&lx) && (0..CHUNK_SIZE).contains(&lz) {
                    voxels.set(lx, wy, lz, material);
                }
            }
            self.voxels.insert((chunk_x, chunk_z), voxels);
        }
        self.voxels.get_mut(&(chunk_x, chunk_z)).unwrap()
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

    /// Generate voxel chunks around a world position so nearby collision and
    /// raycasts never hit an ungenerated fallback.
    pub fn ensure_area_around(&mut self, x: f32, z: f32, radius: i32) {
        let center_x = x.floor() as i32;
        let center_z = z.floor() as i32;
        let (cx, cz) = (center_x.div_euclid(CHUNK_SIZE), center_z.div_euclid(CHUNK_SIZE));
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                self.chunk_voxels(cx + dx, cz + dz);
            }
        }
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
    pub fn edits_near(&self, chunk_x: i32, chunk_z: i32, radius: i32) -> Vec<((i32, i32, i32), u8)> {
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
    fn golden_voxel_hash_baseline() {
        let terrain = Terrain::with_seed(42);
        for (chunk_x, chunk_z) in [(0, 0), (3, -2)] {
            terrain.chunk_voxels(chunk_x, chunk_z);
            let voxels = terrain.get_voxels(chunk_x, chunk_z).unwrap();
            let mut hash = 0xcbf29ce484222325_u64;
            for &byte in voxels.as_bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(0x100000001b3);
            }
            println!("GOLDEN {chunk_x},{chunk_z} {hash:#018x}");
        }
    }

    #[test]
    fn water_is_not_solid() {
        let mut terrain = Terrain::with_seed(42);
        terrain.chunk_voxels(0, 0);
        let surface = terrain.column_surface(0, 0).expect("terrain has ground");
        terrain.set_voxel(0, surface, 0, crate::terrain::material::Material::Water as u8);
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
        assert!(terrain.get_voxels(3, 0).is_some(), "boundary chunk retained");
        assert!(terrain.get_voxels(4, 0).is_none(), "chunk past radius evicted");
        assert!(terrain.get_voxels(10, 10).is_none(), "distant chunk evicted");
    }

    #[test]
    fn evicted_chunk_regenerates_with_edits() {
        let mut terrain = Terrain::with_seed(42);
        // World (640,640) is chunk (10,10), local (0,0).
        terrain.chunk_voxels(10, 10);
        let surface = terrain.column_surface(640, 640).expect("terrain has ground");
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

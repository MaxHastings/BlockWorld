//! Voxel world data: each chunk owns a 3D grid of material IDs.
//! The world IS the voxels; there's no heightmap overlay.

use super::map::Column;
use super::material::{BlockClass, Material};
use super::{Terrain, CHUNK_SIZE, SEA_LEVEL};

/// Lowest world Y the voxel grid covers. Terrain generates down to -119,
/// so the floor sits below that with margin.
pub const WORLD_FLOOR: i32 = -128;
/// Number of Y layers in the grid. Covers the scanned elevation range
/// (-119..=158) with headroom for other seeds.
pub const WORLD_HEIGHT: i32 = 304;
/// One above the highest representable Y.
pub const WORLD_CEIL: i32 = WORLD_FLOOR + WORLD_HEIGHT;

/// Air is represented by this material ID (not a real Material variant).
pub const AIR: u8 = u8::MAX;

/// Voxel data for a single chunk.
/// Indexed as: blocks[x][z][y] where x,z in 0..CHUNK_SIZE, y in WORLD_FLOOR..WORLD_CEIL.
#[derive(Clone)]
pub struct ChunkVoxels {
    blocks: Vec<u8>,
}

impl ChunkVoxels {
    /// Create a new chunk filled with air.
    pub fn new() -> Self {
        let size = (CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT) as usize;
        Self {
            blocks: vec![AIR; size],
        }
    }

    /// Get the material at world Y (local x,z).
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if x < 0 || x >= CHUNK_SIZE || y < WORLD_FLOOR || y >= WORLD_CEIL || z < 0 || z >= CHUNK_SIZE
        {
            return AIR;
        }
        let index = self.index(x, y, z);
        self.blocks[index]
    }

    /// Set the material at world Y (local x,z).
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, material: u8) {
        if x < 0 || x >= CHUNK_SIZE || y < WORLD_FLOOR || y >= WORLD_CEIL || z < 0 || z >= CHUNK_SIZE
        {
            return;
        }
        let index = self.index(x, y, z);
        self.blocks[index] = material;
    }

    /// Check if a position is solid (not air, not liquid).
    #[inline]
    pub fn is_solid(&self, x: i32, y: i32, z: i32) -> bool {
        is_solid_id(self.get(x, y, z))
    }

    /// Check if a position holds a liquid.
    #[inline]
    pub fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool {
        is_liquid_id(self.get(x, y, z))
    }

    /// Raw voxel bytes for hashing (persistence will use this too).
    #[cfg(test)]
    pub fn as_bytes(&self) -> &[u8] {
        &self.blocks
    }

    #[inline]
    fn index(&self, x: i32, y: i32, z: i32) -> usize {
        ((x * CHUNK_SIZE + z) * WORLD_HEIGHT + (y - WORLD_FLOOR)) as usize
    }
}

/// A material ID is solid when it is neither air nor a liquid.
#[inline]
pub fn is_solid_id(material: u8) -> bool {
    material != AIR && Material::from(material as u32).class() != BlockClass::Liquid
}

/// A material ID is a liquid (water).
#[inline]
pub fn is_liquid_id(material: u8) -> bool {
    material != AIR && Material::from(material as u32).class() == BlockClass::Liquid
}

/// Generate voxel data for a chunk from terrain noise.
///
/// Materials follow the same rules as the old heightmap mesher:
/// - surface block: grass top, snow, or exposed rock (andesite/stone)
/// - grass columns carry their soil depth in dirt before the rock line
/// - everything below is stone, veined with andesite
/// - the world floor layer is always solid so holes have a bottom
pub fn generate_chunk(terrain: &Terrain, chunk_x: i32, chunk_z: i32) -> ChunkVoxels {
    use super::map::column_at;

    let mut voxels = ChunkVoxels::new();
    let mut heights = [0_i32; (CHUNK_SIZE * CHUNK_SIZE) as usize];
    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;

    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let wx = origin_x + x;
            let wz = origin_z + z;
            let column = column_at(terrain, wx, wz);
            heights[(x * CHUNK_SIZE + z) as usize] =
                fill_column(&mut voxels, terrain, x, z, wx, wz, &column);
        }
    }
    super::trees::stamp_trees(terrain, &mut voxels, chunk_x, chunk_z);
    fill_water(&mut voxels, &heights);

    voxels
}

fn fill_column(
    voxels: &mut ChunkVoxels,
    terrain: &Terrain,
    x: i32,
    z: i32,
    wx: i32,
    wz: i32,
    column: &Column,
) -> i32 {
    use super::map::{Biome, Ground};

    let height = column.height.clamp(WORLD_FLOOR, WORLD_CEIL - 1);
    let (soil_depth, rock) = match column.ground {
        Ground::Grass { soil_depth } => (soil_depth as i32, false),
        Ground::Snow => (0, false),
        Ground::Rock { .. } => (0, true),
    };
    let desert = column.biome == Biome::Desert && !rock;
    let beach = !rock
        && !desert
        && height >= SEA_LEVEL - 3
        && height <= SEA_LEVEL + 2;
    let sandy = desert || beach;

    for y in WORLD_FLOOR..=height {
        let material = if y == WORLD_FLOOR {
            Material::Stone as u8
        } else if y == height {
            if sandy {
                Material::Sand as u8
            } else {
                match column.ground {
                    Ground::Grass { .. } => Material::GrassTop as u8,
                    Ground::Snow => Material::Snow as u8,
                    Ground::Rock { .. } => {
                        if terrain.andesite_at(wx, y, wz) {
                            Material::Andesite as u8
                        } else {
                            Material::Stone as u8
                        }
                    }
                }
            }
        } else if !rock && y > height - soil_depth {
            if sandy {
                Material::Sand as u8
            } else {
                Material::Dirt as u8
            }
        } else if terrain.andesite_at(wx, y, wz) {
            Material::Andesite as u8
        } else {
            Material::Stone as u8
        };
        voxels.set(x, y, z, material);
    }
    height
}

/// Fill every air cell at or below sea level so low terrain becomes ocean and
/// lakes. Runs after tree stamping so trunks and canopies survive submersion.
fn fill_water(
    voxels: &mut ChunkVoxels,
    heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
) {
    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let height = heights[(x * CHUNK_SIZE + z) as usize];
            if height >= SEA_LEVEL {
                continue;
            }
            for y in (height + 1)..=SEA_LEVEL {
                if voxels.get(x, y, z) == AIR {
                    voxels.set(x, y, z, Material::Water as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_chunk_is_all_air() {
        let voxels = ChunkVoxels::new();
        assert!(!voxels.is_solid(0, 0, 0));
        assert!(!voxels.is_solid(32, 48, 32));
        assert_eq!(voxels.get(10, 10, 10), AIR);
    }

    #[test]
    fn set_and_get_roundtrip() {
        let mut voxels = ChunkVoxels::new();
        voxels.set(5, 10, 15, Material::Stone as u8);
        assert_eq!(voxels.get(5, 10, 15), Material::Stone as u8);
        assert!(voxels.is_solid(5, 10, 15));
    }

    #[test]
    fn out_of_bounds_returns_air() {
        let voxels = ChunkVoxels::new();
        assert_eq!(voxels.get(-1, 0, 0), AIR);
        assert_eq!(voxels.get(0, WORLD_CEIL, 0), AIR);
        assert_eq!(voxels.get(0, WORLD_FLOOR - 1, 0), AIR);
        assert_eq!(voxels.get(0, 0, CHUNK_SIZE), AIR);
    }

    #[test]
    fn generated_chunk_has_terrain() {
        let terrain = Terrain::with_seed(42);
        let voxels = generate_chunk(&terrain, 0, 0);

        let mut solid_count = 0;
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..WORLD_CEIL {
                    if voxels.is_solid(x, y, z) {
                        solid_count += 1;
                    }
                }
            }
        }
        assert!(solid_count > 0, "Generated chunk should have terrain");
    }

    #[test]
    fn generated_columns_reach_the_world_floor() {
        let terrain = Terrain::with_seed(42);
        let voxels = generate_chunk(&terrain, 0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                assert!(
                    voxels.is_solid(x, WORLD_FLOOR, z),
                    "bedrock missing at ({x}, {z})"
                );
            }
        }
    }

    #[test]
    fn terrain_heights_fit_inside_the_voxel_world() {
        let terrain = Terrain::with_seed(42);
        for x in (-512..512).step_by(7) {
            for z in (-512..512).step_by(7) {
                let h = terrain.height_at(x, z);
                assert!(
                    h >= WORLD_FLOOR && h < WORLD_CEIL,
                    "height {h} at ({x}, {z}) outside voxel world"
                );
            }
        }
    }
}
//! Per-biome tree placement, stamped into chunk voxels at generation time.
//! Trees are real blocks: breakable, and computed identically from every
//! neighbouring chunk that can see them, so border trees stay coherent.

use super::map::{column_at, Biome};
use super::material::Material;
use super::voxels::{ChunkVoxels, AIR, WORLD_CEIL, WORLD_FLOOR};
use super::{Terrain, CHUNK_SIZE, SEA_LEVEL};

const SPACING: i32 = 8;
const MAX_ROLL: u32 = 40;

/// The four per-species stamp facts (log/leaves materials, trunk height,
/// coniferous taper) — grouped so `stamp` stays under the
/// `too_many_arguments` threshold (BUGS.md BUG-017 family).
struct Species {
    log: Material,
    leaves: Material,
    trunk_height: i32,
    coniferous: bool,
}

/// Per-chunk stamp context: the terrain (noise heights for the breach rule),
/// the voxel grid, and the chunk origin.
struct StampCtx<'a> {
    terrain: &'a Terrain,
    voxels: &'a mut ChunkVoxels,
    origin_x: i32,
    origin_z: i32,
}

pub fn stamp_trees(terrain: &Terrain, voxels: &mut ChunkVoxels, chunk_x: i32, chunk_z: i32) {
    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;
    // Canopies reach two blocks past the trunk, so sample cells beyond the
    // chunk edge; out-of-chunk writes are ignored by ChunkVoxels::set.
    let first_cell_x = (origin_x - 4).div_euclid(SPACING);
    let last_cell_x = (origin_x + CHUNK_SIZE + 3).div_euclid(SPACING);
    let first_cell_z = (origin_z - 4).div_euclid(SPACING);
    let last_cell_z = (origin_z + CHUNK_SIZE + 3).div_euclid(SPACING);

    let mut ctx = StampCtx {
        terrain,
        voxels,
        origin_x,
        origin_z,
    };
    for cell_z in first_cell_z..=last_cell_z {
        for cell_x in first_cell_x..=last_cell_x {
            let hash = terrain.detail_hash(cell_x, cell_z);
            let roll = hash % 100;
            if roll >= MAX_ROLL {
                continue;
            }
            let tx = cell_x * SPACING + ((hash >> 4) % SPACING as u32) as i32;
            let tz = cell_z * SPACING + ((hash >> 12) % SPACING as u32) as i32;
            let column = column_at(terrain, tx, tz);
            if column.slope > 0.5 {
                continue;
            }
            // No trees below sea level (submerged columns) and none in the beach
            // band (GEN_NOTES §2 beach row: "none"). The band tops out at
            // SEA_LEVEL + 2, so anything below SEA_LEVEL + 3 is excluded.
            if column.height < SEA_LEVEL + 3 {
                continue;
            }
            let species = match column.biome {
                Biome::Forest => {
                    if (hash >> 20) % 100 < 25 {
                        Species {
                            log: Material::BirchLog,
                            leaves: Material::BirchLeaves,
                            trunk_height: 5 + ((hash >> 28) % 2) as i32,
                            coniferous: false,
                        }
                    } else {
                        Species {
                            log: Material::OakLog,
                            leaves: Material::OakLeaves,
                            trunk_height: 4 + ((hash >> 28) % 3) as i32,
                            coniferous: false,
                        }
                    }
                }
                Biome::Taiga if roll < 30 => Species {
                    log: Material::SpruceLog,
                    leaves: Material::SpruceLeaves,
                    trunk_height: 5 + ((hash >> 28) % 3) as i32,
                    coniferous: true,
                },
                Biome::Plains if roll < 5 => Species {
                    log: Material::OakLog,
                    leaves: Material::OakLeaves,
                    trunk_height: 4 + ((hash >> 28) % 3) as i32,
                    coniferous: false,
                },
                _ => continue,
            };
            ctx.stamp(tx, tz, column.height, species);
        }
    }
}

impl<'a> StampCtx<'a> {
    /// Cave-system S3 breach marker (§3.3/§4.3): a column is breached when
    /// its surface cell (y == the noise height) is AIR — fill_column makes it
    /// solid and the entrance pass is the only writer that clears it. NOT
    /// "top < height": fill_water stacks water above submerged columns, so a
    /// breached ocean-floor opening has top = SEA_LEVEL > height (§4.2).
    fn is_breached(&self, lx: i32, lz: i32, wx: i32, wz: i32) -> bool {
        let height = self
            .terrain
            .height_at(wx, wz)
            .clamp(WORLD_FLOOR, WORLD_CEIL - 1);
        self.voxels.get(lx, height, lz) == AIR
    }

    fn stamp(&mut self, tx: i32, tz: i32, ground: i32, species: Species) {
        let lx = tx - self.origin_x;
        let lz = tz - self.origin_z;
        // Cave-system S3 tree skip rule (§4.3): a breached column (entrance
        // opening) carries no trunk — the surface block is gone, so a trunk
        // stamped here would float over the hole. Trunk columns outside this
        // chunk are stamped as no-ops by ChunkVoxels::set, so only in-chunk
        // columns need the check.
        if (0..CHUNK_SIZE).contains(&lx)
            && (0..CHUNK_SIZE).contains(&lz)
            && self.is_breached(lx, lz, tx, tz)
        {
            return;
        }
        let top = ground + species.trunk_height;
        for y in (ground + 1)..=top {
            self.voxels.set(lx, y, lz, species.log as u8);
        }
        if species.coniferous {
            // Tapered skirt: wide low, narrow high.
            for (dy, half) in [(-3, 2), (-2, 2), (-1, 1), (0, 1)] {
                self.fill_leaves(lx, lz, top + dy, half, species.leaves);
            }
        } else {
            self.fill_leaves(lx, lz, top - 1, 2, species.leaves);
            self.fill_leaves(lx, lz, top, 2, species.leaves);
            self.fill_leaves(lx, lz, top + 1, 1, species.leaves);
        }
    }

    fn fill_leaves(&mut self, lx: i32, lz: i32, y: i32, half: i32, leaves: Material) {
        for dx in -half..=half {
            for dz in -half..=half {
                let cx = lx + dx;
                let cz = lz + dz;
                if !(0..CHUNK_SIZE).contains(&cx) || !(0..CHUNK_SIZE).contains(&cz) {
                    continue;
                }
                // Cave-system S3 (§4.3): no tree voxel in a breached column —
                // canopies never float over an entrance opening.
                if self.is_breached(cx, cz, self.origin_x + cx, self.origin_z + cz) {
                    continue;
                }
                if self.voxels.get(cx, y, cz) == AIR {
                    self.voxels.set(cx, y, cz, leaves as u8);
                }
            }
        }
    }
}

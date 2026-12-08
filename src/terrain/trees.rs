//! Per-biome tree placement, stamped into chunk voxels at generation time.
//! Trees are real blocks: breakable, and computed identically from every
//! neighbouring chunk that can see them, so border trees stay coherent.

use super::map::{column_at, Biome};
use super::material::Material;
use super::voxels::{ChunkVoxels, AIR};
use super::{Terrain, CHUNK_SIZE, SEA_LEVEL};

const SPACING: i32 = 8;
const MAX_ROLL: u32 = 40;

pub fn stamp_trees(terrain: &Terrain, voxels: &mut ChunkVoxels, chunk_x: i32, chunk_z: i32) {
    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;
    // Canopies reach two blocks past the trunk, so sample cells beyond the
    // chunk edge; out-of-chunk writes are ignored by ChunkVoxels::set.
    let first_cell_x = (origin_x - 4).div_euclid(SPACING);
    let last_cell_x = (origin_x + CHUNK_SIZE + 3).div_euclid(SPACING);
    let first_cell_z = (origin_z - 4).div_euclid(SPACING);
    let last_cell_z = (origin_z + CHUNK_SIZE + 3).div_euclid(SPACING);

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
            let (log, leaves, trunk_height, coniferous) = match column.biome {
                Biome::Forest => {
                    if (hash >> 20) % 100 < 25 {
                        (
                            Material::BirchLog,
                            Material::BirchLeaves,
                            5 + ((hash >> 28) % 2) as i32,
                            false,
                        )
                    } else {
                        (
                            Material::OakLog,
                            Material::OakLeaves,
                            4 + ((hash >> 28) % 3) as i32,
                            false,
                        )
                    }
                }
                Biome::Taiga if roll < 30 => (
                    Material::SpruceLog,
                    Material::SpruceLeaves,
                    5 + ((hash >> 28) % 3) as i32,
                    true,
                ),
                Biome::Plains if roll < 5 => (
                    Material::OakLog,
                    Material::OakLeaves,
                    4 + ((hash >> 28) % 3) as i32,
                    false,
                ),
                _ => continue,
            };
            stamp(
                voxels,
                origin_x,
                origin_z,
                tx,
                tz,
                column.height,
                log,
                leaves,
                trunk_height,
                coniferous,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stamp(
    voxels: &mut ChunkVoxels,
    origin_x: i32,
    origin_z: i32,
    tx: i32,
    tz: i32,
    ground: i32,
    log: Material,
    leaves: Material,
    trunk_height: i32,
    coniferous: bool,
) {
    let lx = tx - origin_x;
    let lz = tz - origin_z;
    let top = ground + trunk_height;
    for y in (ground + 1)..=top {
        voxels.set(lx, y, lz, log as u8);
    }
    if coniferous {
        // Tapered skirt: wide low, narrow high.
        for (dy, half) in [(-3, 2), (-2, 2), (-1, 1), (0, 1)] {
            fill_leaves(voxels, lx, lz, top + dy, half, leaves);
        }
    } else {
        fill_leaves(voxels, lx, lz, top - 1, 2, leaves);
        fill_leaves(voxels, lx, lz, top, 2, leaves);
        fill_leaves(voxels, lx, lz, top + 1, 1, leaves);
    }
}

fn fill_leaves(voxels: &mut ChunkVoxels, lx: i32, lz: i32, y: i32, half: i32, leaves: Material) {
    for dx in -half..=half {
        for dz in -half..=half {
            if voxels.get(lx + dx, y, lz + dz) == AIR {
                voxels.set(lx + dx, y, lz + dz, leaves as u8);
            }
        }
    }
}

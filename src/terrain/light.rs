//! Mesh-time lighting over the mesher's five-chunk window. Light is a pure
//! function of the voxels, so every edit is relit by the remesh it triggers.
//! Packed bytes: skylight in the high nibble, block light in the low nibble.

use std::collections::VecDeque;

use super::material::{BlockClass, Material};
use super::voxels::{ChunkVoxels, AIR, WORLD_CEIL, WORLD_FLOOR, WORLD_HEIGHT};
use super::CHUNK_SIZE;

/// Full skylight in packed form.
pub const FULL_SKY: u8 = 15 << 4;

/// Packed full-sky light for surface plant overlays.
pub const PLANT_LIGHT: u32 = FULL_SKY as u32;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

pub struct WindowLight<'a> {
    chunks: [&'a ChunkVoxels; 5],
    coords: [(i32, i32); 5],
    lights: [Vec<u8>; 5],
}

impl<'a> WindowLight<'a> {
    /// Packed light at a world position (sky high nibble, block low nibble).
    pub fn light_at(&self, wx: i32, wy: i32, wz: i32) -> u8 {
        let Some((ci, lx, lz)) = self.locate(wx, wz) else {
            return FULL_SKY;
        };
        if wy >= WORLD_CEIL {
            return FULL_SKY;
        }
        if wy < WORLD_FLOOR {
            return 0;
        }
        let chunk = self.chunks[ci];
        if chunk.get(lx, wy, lz) == AIR && wy >= chunk.top(lx, lz) {
            return FULL_SKY;
        }
        self.lights[ci][voxel_index(lx, wy, lz)]
    }

    /// Effective skylight level (0..=15), or None outside the window.
    fn sky_at(&self, wx: i32, wy: i32, wz: i32) -> Option<u8> {
        let (ci, lx, lz) = self.locate(wx, wz)?;
        if wy >= WORLD_CEIL {
            return Some(15);
        }
        if wy < WORLD_FLOOR {
            return Some(0);
        }
        let chunk = self.chunks[ci];
        if chunk.get(lx, wy, lz) == AIR && wy >= chunk.top(lx, lz) {
            return Some(15);
        }
        Some(self.lights[ci][voxel_index(lx, wy, lz)] >> 4)
    }

    fn locate(&self, wx: i32, wz: i32) -> Option<(usize, i32, i32)> {
        let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let ci = self
            .coords
            .iter()
            .position(|&coordinate| coordinate == (cx, cz))?;
        Some((ci, wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE)))
    }
}

fn column_index(x: i32, z: i32) -> usize {
    (x * CHUNK_SIZE + z) as usize
}

fn voxel_index(x: i32, y: i32, z: i32) -> usize {
    column_index(x, z) * WORLD_HEIGHT as usize + (y - WORLD_FLOOR) as usize
}

/// Sample a single cell by searching backwards through the same air paths
/// used by the mesh light flood. Every step costs one level, so sources more
/// than 14 steps away cannot contribute.
pub fn probe<'a>(
    position: (i32, i32, i32),
    chunk_at: impl Fn(i32, i32) -> Option<&'a ChunkVoxels>,
) -> Option<u8> {
    let (x, y, z) = position;
    let (cx, cz) = (x.div_euclid(CHUNK_SIZE), z.div_euclid(CHUNK_SIZE));
    let chunk = chunk_at(cx, cz)?;
    if y >= WORLD_CEIL {
        return Some(FULL_SKY);
    }
    if y < WORLD_FLOOR {
        return Some(0);
    }
    let (lx, lz) = (x.rem_euclid(CHUNK_SIZE), z.rem_euclid(CHUNK_SIZE));
    let material = chunk.get(lx, y, lz);
    let top = chunk.top(lx, lz);
    if material == Material::Torch as u8 {
        return Some(14);
    }
    if super::voxels::is_liquid_id(material) {
        let mut level = 15u8;
        for layer in (y..=top).rev() {
            let id = chunk.get(lx, layer, lz);
            if super::voxels::is_liquid_id(id) {
                level = level.saturating_sub(3);
            } else if id != AIR {
                return Some(0);
            }
            if level == 0 {
                break;
            }
        }
        return Some(level << 4);
    }
    if material != AIR {
        return Some(0);
    }
    if y >= top {
        return Some(FULL_SKY);
    }

    const RADIUS: i32 = 14;
    const SIDE: usize = (RADIUS as usize * 2) + 1;
    let mut visited = [false; SIDE * SIDE * SIDE];
    let index = |dx: i32, dy: i32, dz: i32| {
        ((dx + RADIUS) as usize * SIDE + (dy + RADIUS) as usize) * SIDE + (dz + RADIUS) as usize
    };
    visited[index(0, 0, 0)] = true;
    let mut queue = VecDeque::from([(0, 0, 0, 0u8)]);
    let mut sky = 0;
    let mut block = 0;
    while let Some((dx, dy, dz, distance)) = queue.pop_front() {
        let next_distance = distance + 1;
        if next_distance > RADIUS as u8
            || (sky >= 15 - next_distance && block >= 14 - next_distance)
        {
            break;
        }

        for (sx, sy, sz) in NEIGHBORS {
            let (ox, oy, oz) = (dx + sx, dy + sy, dz + sz);
            let id = index(ox, oy, oz);
            if std::mem::replace(&mut visited[id], true) {
                continue;
            }

            let (Some(wx), Some(wz)) = (x.checked_add(ox), z.checked_add(oz)) else {
                continue;
            };
            let wy = y + oy;
            let (ncx, ncz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
            if (cx - ncx).abs() + (cz - ncz).abs() > 1 || wy < WORLD_FLOOR {
                continue;
            }
            let Some(neighbor) = chunk_at(ncx, ncz) else {
                continue;
            };
            let (nx, nz) = (wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE));
            let id = neighbor.get(nx, wy, nz);
            if id == Material::Torch as u8 {
                block = block.max(14 - next_distance);
            }
            if id == AIR {
                if wy >= neighbor.top(nx, nz) {
                    sky = sky.max(15 - next_distance);
                }
                queue.push_back((ox, oy, oz, next_distance));
            }
        }
    }
    Some((sky << 4) | block)
}

pub fn compute<'a>(
    target: &'a ChunkVoxels,
    north: &'a ChunkVoxels,
    south: &'a ChunkVoxels,
    west: &'a ChunkVoxels,
    east: &'a ChunkVoxels,
    chunk_x: i32,
    chunk_z: i32,
) -> WindowLight<'a> {
    let chunks = [target, north, south, west, east];
    let coords = [
        (chunk_x, chunk_z),
        (chunk_x, chunk_z - 1),
        (chunk_x, chunk_z + 1),
        (chunk_x - 1, chunk_z),
        (chunk_x + 1, chunk_z),
    ];
    let per_chunk = (CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT) as usize;
    let mut lights: [Vec<u8>; 5] = std::array::from_fn(|_| vec![0u8; per_chunk]);

    // Column pass: descending skylight. Open sky above each column's top needs
    // no storage (light_at answers it implicitly), so only water attenuates and
    // stores; everything below the first blocker stays dark by default.
    for (light, chunk) in lights.iter_mut().zip(chunks) {
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let top = chunk.top(x, z);
                let mut level = 15u8;
                for y in (WORLD_FLOOR..=top).rev() {
                    let material = chunk.get(x, y, z);
                    if material == AIR {
                        continue;
                    }
                    if Material::from(material as u32).class() != BlockClass::Liquid {
                        break;
                    }
                    level = level.saturating_sub(3);
                    if level == 0 {
                        break;
                    }
                    light[voxel_index(x, y, z)] = level << 4;
                }
            }
        }
    }

    let mut window = WindowLight {
        chunks,
        coords,
        lights,
    };

    // Seed the spread at dark transparent cells that touch a brighter lit
    // neighbor: cave entrances, dug shafts, overhang shadows.
    let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
    for ci in 0..5 {
        let (cx, cz) = coords[ci];
        let chunk = chunks[ci];
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let top = chunk.top(x, z);
                for y in (WORLD_FLOOR..=top).rev() {
                    let stored = window.lights[ci][voxel_index(x, y, z)];
                    if stored >> 4 >= 15 {
                        continue;
                    }
                    if chunk.get(x, y, z) != AIR {
                        continue;
                    }
                    for (dx, dy, dz) in NEIGHBORS {
                        let nx = cx * CHUNK_SIZE + x + dx;
                        let ny = y + dy;
                        let nz = cz * CHUNK_SIZE + z + dz;
                        if let Some(n_sky) = window.sky_at(nx, ny, nz) {
                            if n_sky >= 2 && (n_sky as i32) > (stored >> 4) as i32 + 1 {
                                queue.push_back((nx, ny, nz));
                            }
                        }
                    }
                }
            }
        }
    }

    // Flood the seeded light downward and sideways, one level per block.
    while let Some((wx, wy, wz)) = queue.pop_front() {
        let Some((ci, lx, lz)) = window.locate(wx, wz) else {
            continue;
        };
        if window.chunks[ci].get(lx, wy, lz) != AIR {
            continue;
        }
        let Some(level) = window.sky_at(wx, wy, wz) else {
            continue;
        };
        if (level as i32) < 2 {
            continue;
        }
        for (dx, dy, dz) in NEIGHBORS {
            let nx = wx + dx;
            let ny = wy + dy;
            let nz = wz + dz;
            let Some((ci, lx, lz)) = window.locate(nx, nz) else {
                continue;
            };
            if !(WORLD_FLOOR..WORLD_CEIL).contains(&ny) {
                continue;
            }
            let material = window.chunks[ci].get(lx, ny, lz);
            if material != AIR {
                continue;
            }
            let n_sky = if material == AIR && ny >= window.chunks[ci].top(lx, lz) {
                15
            } else {
                window.lights[ci][voxel_index(lx, ny, lz)] >> 4
            };
            if (n_sky as i32) < (level as i32) - 1 {
                let index = voxel_index(lx, ny, lz);
                window.lights[ci][index] = ((level - 1) << 4) | (window.lights[ci][index] & 0xF);
                queue.push_back((nx, ny, nz));
            }
        }
    }

    // Block light: torches seed level 14 and decay one per block through air.
    let mut block_queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
    for ci in 0..5 {
        let (cx, cz) = coords[ci];
        let chunk = chunks[ci];
        for &(tx, ty, tz) in chunk.torches() {
            if chunk.get(tx, ty, tz) == Material::Torch as u8 {
                window.lights[ci][voxel_index(tx, ty, tz)] |= 14;
                block_queue.push_back((cx * CHUNK_SIZE + tx, ty, cz * CHUNK_SIZE + tz));
            }
        }
    }
    while let Some((wx, wy, wz)) = block_queue.pop_front() {
        let Some((ci, lx, lz)) = window.locate(wx, wz) else {
            continue;
        };
        let level = (window.lights[ci][voxel_index(lx, wy, lz)] & 0xF) as i32;
        if level < 2 {
            continue;
        }
        for (dx, dy, dz) in NEIGHBORS {
            let nx = wx + dx;
            let ny = wy + dy;
            let nz = wz + dz;
            let Some((nci, nlx, nlz)) = window.locate(nx, nz) else {
                continue;
            };
            if !(WORLD_FLOOR..WORLD_CEIL).contains(&ny) {
                continue;
            }
            if window.chunks[nci].get(nlx, ny, nlz) != AIR {
                continue;
            }
            let index = voxel_index(nlx, ny, nlz);
            let n_block = (window.lights[nci][index] & 0xF) as i32;
            if n_block < level - 1 {
                window.lights[nci][index] =
                    (window.lights[nci][index] & !0xFu8) | ((level - 1) as u8);
                block_queue.push_back((nx, ny, nz));
            }
        }
    }

    window
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::material::Material;
    use crate::terrain::voxels::{ChunkVoxels, AIR, WORLD_FLOOR};
    use crate::terrain::CHUNK_SIZE;

    fn empty_window() -> [ChunkVoxels; 4] {
        [
            ChunkVoxels::new(),
            ChunkVoxels::new(),
            ChunkVoxels::new(),
            ChunkVoxels::new(),
        ]
    }

    #[test]
    fn open_sky_and_dark_underground() {
        let mut ground = ChunkVoxels::new();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..=0 {
                    ground.set(x, y, z, Material::Stone as u8);
                }
            }
        }
        let [north, south, west, east] = empty_window();
        let light = compute(&ground, &north, &south, &west, &east, 0, 0);
        assert_eq!(light.light_at(10, 5, 10), FULL_SKY);
        assert_eq!(light.light_at(10, -50, 10), 0);
    }

    #[test]
    fn water_attenuates_skylight() {
        let mut ground = ChunkVoxels::new();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..=-10 {
                    ground.set(x, y, z, Material::Stone as u8);
                }
                for y in -9..=0 {
                    ground.set(x, y, z, Material::Water as u8);
                }
            }
        }
        let [north, south, west, east] = empty_window();
        let light = compute(&ground, &north, &south, &west, &east, 0, 0);
        assert_eq!(light.light_at(10, 5, 10), FULL_SKY);
        assert_eq!(light.light_at(10, 0, 10), 12u8 << 4);
        assert_eq!(light.light_at(10, -4, 10), 0);
    }

    #[test]
    fn spread_lights_carved_passages() {
        let mut ground = ChunkVoxels::new();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..=0 {
                    ground.set(x, y, z, Material::Stone as u8);
                }
            }
        }
        // Vertical shaft at (5, 5) from the surface down to y=-5, then a
        // horizontal tunnel at y=-5 from x=5 to x=12.
        for y in (-5..=0).rev() {
            ground.set(5, y, 5, AIR);
        }
        for x in 5..=12 {
            ground.set(x, -5, 5, AIR);
        }
        let [north, south, west, east] = empty_window();
        let light = compute(&ground, &north, &south, &west, &east, 0, 0);
        assert_eq!(light.light_at(5, 0, 5), FULL_SKY);
        assert_eq!(light.light_at(5, -3, 5), FULL_SKY);
        assert_eq!(light.light_at(8, -5, 5) >> 4, 12);
        assert_eq!(light.light_at(12, -5, 5) >> 4, 8);
        assert_eq!(light.light_at(20, -5, 5), 0);
    }

    #[test]
    fn torch_lights_the_dark() {
        let mut ground = ChunkVoxels::new();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..=0 {
                    ground.set(x, y, z, Material::Stone as u8);
                }
            }
        }
        // A small cave at y=-5 with a torch in its west end.
        for x in 5..=8 {
            ground.set(x, -5, 5, AIR);
        }
        ground.set(5, -5, 5, Material::Torch as u8);
        let [north, south, west, east] = empty_window();
        let light = compute(&ground, &north, &south, &west, &east, 0, 0);
        assert_eq!(light.light_at(5, -5, 5) & 0xF, 14);
        assert_eq!(light.light_at(6, -5, 5) & 0xF, 13);
        assert_eq!(light.light_at(8, -5, 5) & 0xF, 11);
        assert_eq!(light.light_at(20, -5, 5) & 0xF, 0);
    }

    #[test]
    fn torch_light_crosses_chunk_border() {
        // A torch at the target chunk's east edge must light cells in the east
        // neighbour chunk through the mesher's plus-shaped window (consolidation
        // Step 5.2 / finding c): torch range 14 < chunk width 64, and the
        // orthogonal neighbour is always in the window.
        let mut target = ChunkVoxels::new();
        let mut east = ChunkVoxels::new();
        let north = ChunkVoxels::new();
        let south = ChunkVoxels::new();
        let west = ChunkVoxels::new();
        buried_stone_with_tunnel(&mut target);
        buried_stone_with_tunnel(&mut east);
        target.set(CHUNK_SIZE - 1, 10, 10, Material::Torch as u8);
        let light = compute(&target, &north, &south, &west, &east, 0, 0);
        assert!(
            light.light_at(CHUNK_SIZE + 1, 10, 10) & 0xF > 0,
            "torch light should cross the chunk border into the east chunk"
        );
    }

    /// Solid stone from the world floor to y=20 with a one-block tunnel carved
    /// at y=10, z=10 across the whole chunk, so block light can travel through.
    fn buried_stone_with_tunnel(chunk: &mut ChunkVoxels) {
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..=20 {
                    chunk.set(x, y, z, Material::Stone as u8);
                }
            }
        }
        for x in 0..CHUNK_SIZE {
            chunk.set(x, 10, 10, AIR);
        }
    }
}

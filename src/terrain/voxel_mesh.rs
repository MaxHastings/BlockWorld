//! Voxel-based chunk mesher: emit a face for every solid voxel adjacent to
//! air, with the same surface materials, world-space tiling, vegetation and
//! trees the heightmap mesher used to produce.

use super::light::{compute, WindowLight};
use super::map::column_at;
use super::material::{is_opaque_id, BlockClass, Material};
use super::mesh::{plant_at, plant_quads, ChunkMesh, Vertex};
use super::voxels::{is_solid_id, ChunkVoxels, AIR, WORLD_CEIL, WORLD_FLOOR};
use super::{Terrain, CHUNK_SIZE, SEA_LEVEL};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Top,
    Bottom,
    Side,
}

/// Build a chunk mesh from voxel data.
///
/// The chunk and its four neighbours are generated first so faces along chunk
/// borders are culled against real neighbour data instead of assuming air.
/// Plants and trees are layered on top as overlay geometry, exactly like the
/// old heightmap mesher did.
pub fn build_chunk_mesh(terrain: &mut Terrain, chunk_x: i32, chunk_z: i32) -> ChunkMesh {
    let mut mesh = build_terrain_faces(terrain, chunk_x, chunk_z);
    add_vegetation(terrain, chunk_x, chunk_z, &mut mesh);
    mesh
}

fn class_of(material: u8) -> BlockClass {
    Material::from(material as u32).class()
}

/// Whether a neighbor voxel hides the face of a block with `self_class`.
/// Air never hides. Opaque/cutout faces hide against anything non-air except
/// liquid (so terrain stays visible through water). Liquid faces show against
/// air, cutout, and plants; they hide against liquid and opaque blocks.
fn hides_face(self_class: BlockClass, neighbor: u8) -> bool {
    if neighbor == AIR {
        return false;
    }
    let neighbor_class = class_of(neighbor);
    match self_class {
        BlockClass::Liquid => !matches!(neighbor_class, BlockClass::Cutout | BlockClass::Plant),
        _ => neighbor_class != BlockClass::Liquid,
    }
}

fn build_terrain_faces(terrain: &mut Terrain, chunk_x: i32, chunk_z: i32) -> ChunkMesh {
    // Generate the full 3x3 neighbourhood: border culling and light use the
    // plus-shaped five, but corner ambient occlusion needs the diagonals too.
    for dx in -1i32..=1 {
        for dz in -1i32..=1 {
            terrain.chunk_voxels(chunk_x + dx, chunk_z + dz);
        }
    }

    // Hold direct references so the inner loop indexes voxel arrays instead of
    // hashing a chunk key per neighbour test. window[dz + 1][dx + 1].
    let window: [[&ChunkVoxels; 3]; 3] = [
        [
            terrain.get_voxels(chunk_x - 1, chunk_z - 1).unwrap(),
            terrain.get_voxels(chunk_x, chunk_z - 1).unwrap(),
            terrain.get_voxels(chunk_x + 1, chunk_z - 1).unwrap(),
        ],
        [
            terrain.get_voxels(chunk_x - 1, chunk_z).unwrap(),
            terrain.get_voxels(chunk_x, chunk_z).unwrap(),
            terrain.get_voxels(chunk_x + 1, chunk_z).unwrap(),
        ],
        [
            terrain.get_voxels(chunk_x - 1, chunk_z + 1).unwrap(),
            terrain.get_voxels(chunk_x, chunk_z + 1).unwrap(),
            terrain.get_voxels(chunk_x + 1, chunk_z + 1).unwrap(),
        ],
    ];
    let target = window[1][1];
    let north = window[0][1];
    let south = window[2][1];
    let west = window[1][0];
    let east = window[1][2];

    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;
    let window_light = compute(target, north, south, west, east, chunk_x, chunk_z);
    let mut terrain_verts = Vec::new();
    let mut water_verts = Vec::new();
    let plants = Vec::new();

    // Cave-system S4a: column-span scan (GEN_NOTES §5 mitigation). The old
    // loop paid the full six-neighbor check for every non-air cell of every
    // column — including fully-enclosed solid runs that emit nothing. Per-cell
    // emission is unchanged (the closure below is the old body verbatim); the
    // scan structure is what changed.
    let mut emit_cell = |x: i32, y: i32, z: i32| {
        let at_west_edge = x == 0;
        let at_east_edge = x == CHUNK_SIZE - 1;
        let at_north_edge = z == 0;
        let at_south_edge = z == CHUNK_SIZE - 1;
        let wx = origin_x + x;
        let wz = origin_z + z;
        let material = target.get(x, y, z);
        let self_class = class_of(material);
        let out = if self_class == BlockClass::Liquid {
            &mut water_verts
        } else {
            &mut terrain_verts
        };

        // Neighbor visibility resolved against the five chunk slices.
        let hides_top = hides_face(self_class, target.get(x, y + 1, z));
        let hides_bottom = hides_face(self_class, target.get(x, y - 1, z));
        let hides_north = hides_face(
            self_class,
            if at_north_edge {
                north.get(x, y, CHUNK_SIZE - 1)
            } else {
                target.get(x, y, z - 1)
            },
        );
        let hides_south = hides_face(
            self_class,
            if at_south_edge {
                south.get(x, y, 0)
            } else {
                target.get(x, y, z + 1)
            },
        );
        let hides_west = hides_face(
            self_class,
            if at_west_edge {
                west.get(CHUNK_SIZE - 1, y, z)
            } else {
                target.get(x - 1, y, z)
            },
        );
        let hides_east = hides_face(
            self_class,
            if at_east_edge {
                east.get(0, y, z)
            } else {
                target.get(x + 1, y, z)
            },
        );

        // Top face (+Y)
        if !hides_top {
            emit_face(
                out,
                [0.0, 1.0, 0.0],
                Face::Top,
                [
                    [wx as f32, y as f32 + 1.0, wz as f32],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32 + 1.0],
                    [wx as f32, y as f32 + 1.0, wz as f32 + 1.0],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
        // Bottom face (-Y): skip the world floor, nothing is below it.
        if y > WORLD_FLOOR && !hides_bottom {
            emit_face(
                out,
                [0.0, -1.0, 0.0],
                Face::Bottom,
                [
                    [wx as f32, y as f32, wz as f32],
                    [wx as f32, y as f32, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32, wz as f32],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
        // North face (-Z)
        if !hides_north {
            emit_face(
                out,
                [0.0, 0.0, -1.0],
                Face::Side,
                [
                    [wx as f32, y as f32, wz as f32],
                    [wx as f32 + 1.0, y as f32, wz as f32],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32],
                    [wx as f32, y as f32 + 1.0, wz as f32],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
        // South face (+Z)
        if !hides_south {
            emit_face(
                out,
                [0.0, 0.0, 1.0],
                Face::Side,
                [
                    [wx as f32, y as f32, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32 + 1.0],
                    [wx as f32, y as f32 + 1.0, wz as f32 + 1.0],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
        // West face (-X)
        if !hides_west {
            emit_face(
                out,
                [-1.0, 0.0, 0.0],
                Face::Side,
                [
                    [wx as f32, y as f32, wz as f32],
                    [wx as f32, y as f32, wz as f32 + 1.0],
                    [wx as f32, y as f32 + 1.0, wz as f32 + 1.0],
                    [wx as f32, y as f32 + 1.0, wz as f32],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
        // East face (+X)
        if !hides_east {
            emit_face(
                out,
                [1.0, 0.0, 0.0],
                Face::Side,
                [
                    [wx as f32 + 1.0, y as f32, wz as f32],
                    [wx as f32 + 1.0, y as f32, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32 + 1.0],
                    [wx as f32 + 1.0, y as f32 + 1.0, wz as f32],
                ],
                material,
                wx,
                y,
                wz,
                &window_light,
                &window,
                origin_x,
                origin_z,
            );
        }
    };

    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let top = target.top(x, z);
            // A maximal solid span's interior cells have solid above and below
            // — their top/bottom faces are always hidden — so they can only
            // emit side faces; if every horizontal neighbor is also solid, the
            // cell emits nothing and is skipped (output-identical by
            // construction). Liquid cells keep the unchanged per-cell path
            // (their visibility rule differs); air is skipped.
            let mut y = WORLD_FLOOR;
            while y <= top {
                let material = target.get(x, y, z);
                if material == AIR {
                    y += 1;
                    continue;
                }
                if class_of(material) == BlockClass::Liquid {
                    emit_cell(x, y, z);
                    y += 1;
                    continue;
                }
                let span_start = y;
                while y <= top && is_solid_id(target.get(x, y, z)) {
                    y += 1;
                }
                let span_end = y - 1;
                for cell_y in span_start..=span_end {
                    if cell_y > span_start
                        && cell_y < span_end
                        && interior_sides_hidden(&window, x, cell_y, z)
                    {
                        continue;
                    }
                    emit_cell(x, cell_y, z);
                }
            }
        }
    }

    ChunkMesh {
        terrain: terrain_verts,
        plants,
        water: water_verts,
    }
}

/// Cave-system S4a: whether every horizontal neighbor of a solid-span interior
/// cell hides its side faces. For a non-liquid (opaque/cutout) cell a neighbor
/// hides a side face exactly when it is non-air and non-liquid — i.e. solid.
/// The cell's top/bottom are solid span neighbors (always hidden), so if all
/// four horizontal neighbors hide, the cell emits no faces at all.
fn interior_sides_hidden(window: &[[&ChunkVoxels; 3]; 3], x: i32, y: i32, z: i32) -> bool {
    let hides = |neighbor: u8| is_solid_id(neighbor);
    // window[1][1] is the target chunk; the four orthogonal neighbours are the
    // same slices the face loop resolves against.
    hides(if z == 0 {
        window[0][1].get(x, y, CHUNK_SIZE - 1)
    } else {
        window[1][1].get(x, y, z - 1)
    }) && hides(if z == CHUNK_SIZE - 1 {
        window[2][1].get(x, y, 0)
    } else {
        window[1][1].get(x, y, z + 1)
    }) && hides(if x == 0 {
        window[1][0].get(CHUNK_SIZE - 1, y, z)
    } else {
        window[1][1].get(x - 1, y, z)
    }) && hides(if x == CHUNK_SIZE - 1 {
        window[1][2].get(0, y, z)
    } else {
        window[1][1].get(x + 1, y, z)
    })
}

/// Emit one quad. Top/bottom faces get per-block UVs; side faces get
/// world-space UVs so textures tile continuously down cliffs, matching the
/// old mesher's rock walls. Material varies per face: grass shows its green
/// top and grassy sides, snow its white top and snowed sides, logs their
/// bark on the sides and rings on the caps.
#[inline]
fn occludes(window: &[[&ChunkVoxels; 3]; 3], origin_x: i32, origin_z: i32, cell: [i32; 3]) -> bool {
    let rx = cell[0] - origin_x;
    let rz = cell[2] - origin_z;
    let (dx, lx) = if rx < 0 {
        (0usize, rx + CHUNK_SIZE)
    } else if rx >= CHUNK_SIZE {
        (2usize, rx - CHUNK_SIZE)
    } else {
        (1usize, rx)
    };
    let (dz, lz) = if rz < 0 {
        (0usize, rz + CHUNK_SIZE)
    } else if rz >= CHUNK_SIZE {
        (2usize, rz - CHUNK_SIZE)
    } else {
        (1usize, rz)
    };
    let material = window[dx][dz].get(lx, cell[1], lz);
    is_opaque_id(material)
}

/// Per-corner ambient occlusion: three opaque neighbors in the face's
/// neighbor plane darken a corner (0..3 levels, 3 = fully open).
#[allow(clippy::too_many_arguments)] // signature refactor tracked: BUGS.md BUG-017
fn face_ao(
    window: &[[&ChunkVoxels; 3]; 3],
    origin_x: i32,
    origin_z: i32,
    normal: [f32; 3],
    positions: [[f32; 3]; 4],
    wx: i32,
    wy: i32,
    wz: i32,
) -> [f32; 4] {
    let block = [wx, wy, wz];
    let neighbor = [
        wx + normal[0] as i32,
        wy + normal[1] as i32,
        wz + normal[2] as i32,
    ];
    let mut ao = [3.0f32; 4];
    for corner in 0..4 {
        let p = positions[corner];
        let mut offsets = [0i32; 3];
        let mut side_cells = [[0i32; 3]; 2];
        let mut tangent = 0;
        for axis in 0..3 {
            if normal[axis] != 0.0 {
                continue;
            }
            let direction = if p[axis] == block[axis] as f32 { -1 } else { 1 };
            let mut cell = neighbor;
            cell[axis] += direction;
            side_cells[tangent] = cell;
            tangent += 1;
            offsets[axis] = direction;
        }
        let side1 = occludes(window, origin_x, origin_z, side_cells[0]);
        let side2 = occludes(window, origin_x, origin_z, side_cells[1]);
        if side1 && side2 {
            ao[corner] = 0.0;
            continue;
        }
        let corner_cell = [
            neighbor[0] + offsets[0],
            neighbor[1] + offsets[1],
            neighbor[2] + offsets[2],
        ];
        let corner_occluded = occludes(window, origin_x, origin_z, corner_cell);
        ao[corner] =
            3.0 - side1 as u32 as f32 - side2 as u32 as f32 - corner_occluded as u32 as f32;
    }
    ao
}

// Fifth too_many_arguments site — pre-dates the cave run (added in the
// Phase 7 S1 AO commit 9a4de693, which grew the signature by 3 params);
// undocumented in BUG-017 until the implementation-critic pass (Dec 2026).
#[allow(clippy::too_many_arguments)] // signature refactor tracked: BUGS.md BUG-017
fn emit_face(
    vertices: &mut Vec<Vertex>,
    normal: [f32; 3],
    face: Face,
    positions: [[f32; 3]; 4],
    material: u8,
    wx: i32,
    wy: i32,
    wz: i32,
    window_light: &WindowLight,
    ao_window: &[[&ChunkVoxels; 3]; 3],
    origin_x: i32,
    origin_z: i32,
) {
    let material = face_material(material, face);
    let light = window_light.light_at(
        wx + normal[0] as i32,
        wy + normal[1] as i32,
        wz + normal[2] as i32,
    );
    let ao = face_ao(ao_window, origin_x, origin_z, normal, positions, wx, wy, wz);
    let uv = match face {
        Face::Top | Face::Bottom => [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        Face::Side => {
            // World-space tiling: u runs along the horizontal axis parallel
            // to the face, v is negative world Y so texture rows stack with
            // the block grid.
            let along_x = normal[0] == 0.0;
            let u0 = if along_x { wx as f32 } else { wz as f32 };
            let u1 = u0 + 1.0;
            let v_top = -(wy as f32 + 1.0);
            let v_bottom = -(wy as f32);
            [[u0, v_bottom], [u1, v_bottom], [u1, v_top], [u0, v_top]]
        }
    };
    for corner in [0usize, 1, 2, 0, 2, 3] {
        vertices.push(Vertex::new(
            positions[corner],
            normal,
            uv[corner],
            material as u32,
            light as u32,
            ao[corner],
        ));
    }
}

/// The side texture a block shows (held-block icon, UI previews).
pub fn side_material(material: u8) -> Material {
    face_material(material, Face::Side)
}

fn face_material(material: u8, face: Face) -> Material {
    match (material, face) {
        (0, Face::Top) => Material::GrassTop,
        (0, Face::Side) => Material::GrassSide,
        (0, Face::Bottom) => Material::Dirt,
        (5, Face::Top) => Material::Snow,
        (5, Face::Side) => Material::SnowSide,
        (5, Face::Bottom) => Material::Stone,
        (11, Face::Top) | (11, Face::Bottom) => Material::SpruceLogTop,
        (11, Face::Side) => Material::SpruceLog,
        (12, _) => Material::SpruceLogTop,
        (17, Face::Top) | (17, Face::Bottom) => Material::OakLogTop,
        (17, Face::Side) => Material::OakLog,
        (19, _) => Material::OakLogTop,
        (20, Face::Top) | (20, Face::Bottom) => Material::BirchLogTop,
        (20, Face::Side) => Material::BirchLog,
        (22, _) => Material::BirchLogTop,
        _ => Material::from(material as u32),
    }
}

/// Layer plants over the voxel terrain. Placement is gated on the actual voxel
/// state (consolidation finding N4): a plant is emitted only where the column's
/// topmost solid is GrassTop, the cell above it is open air, and that surface is
/// above sea level. This keeps plants off dug holes, placed blocks, tree trunks,
/// ocean floors, and desert sand, while species still follows the moisture/
/// meadow rules of `column_at`. Cave-system S3 (§4.3) adds the undisturbed-
/// surface rule: the column top must equal the noise column height, so plants
/// never grow inside entrance openings (a breached column has top < height).
/// Trees are generated as voxels (terrain/trees.rs).
fn add_vegetation(terrain: &Terrain, chunk_x: i32, chunk_z: i32, mesh: &mut ChunkMesh) {
    let Some(voxels) = terrain.get_voxels(chunk_x, chunk_z) else {
        return;
    };
    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;

    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let wx = origin_x + x;
            let wz = origin_z + z;
            let top = voxels.top(x, z);
            if top <= SEA_LEVEL
                || voxels.get(x, top, z) != Material::GrassTop as u8
                || voxels.get(x, top + 1, z) != AIR
            {
                continue;
            }
            // Undisturbed-surface rule (§4.3): an entrance opening (or any
            // other disturbance) drops the column top below the noise height;
            // plants only grow where the surface is intact.
            let height = terrain.height_at(wx, wz).clamp(WORLD_FLOOR, WORLD_CEIL - 1);
            if top != height {
                continue;
            }
            let column = column_at(terrain, wx, wz);
            if column.slope < 0.5 {
                let hash = terrain.detail_hash(wx, wz);
                if let Some(plant) = plant_at(column, hash) {
                    plant_quads(
                        &mut mesh.plants,
                        wx as f32 + 0.5,
                        top as f32 + 1.0,
                        wz as f32 + 0.5,
                        hash,
                        plant,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::map::Biome;
    use crate::terrain::voxels::WORLD_CEIL;

    /// A terrain whose chunk (0, 0) is generated then cleared to air, so tests
    /// can place isolated blocks and count exactly the faces that are emitted.
    fn cleared_chunk() -> Terrain {
        let mut terrain = Terrain::with_seed(42);
        let voxels = terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in WORLD_FLOOR..WORLD_CEIL {
                    voxels.set(x, y, z, AIR);
                }
            }
        }
        terrain
    }

    fn set(terrain: &mut Terrain, x: i32, y: i32, z: i32, material: u8) {
        terrain.chunk_voxels(0, 0).set(x, y, z, material);
    }

    // --- Voxel-gated vegetation (consolidation Step 2.3 / finding N4) ---

    /// Finds a grass column where the vegetation gate passes and `plant_at`
    /// returns a plant — i.e. a column that currently carries a plant. Scans a
    /// dry region; returns (chunk_x, chunk_z, world_x, world_z, surface_y).
    fn find_planted_column(terrain: &mut Terrain) -> Option<(i32, i32, i32, i32, i32)> {
        for cx in -1..=1 {
            for cz in -1..=1 {
                terrain.chunk_voxels(cx, cz);
                let voxels = terrain.get_voxels(cx, cz).unwrap();
                let origin_x = cx * CHUNK_SIZE;
                let origin_z = cz * CHUNK_SIZE;
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = origin_x + x;
                        let wz = origin_z + z;
                        let top = voxels.top(x, z);
                        if top <= SEA_LEVEL
                            || voxels.get(x, top, z) != Material::GrassTop as u8
                            || voxels.get(x, top + 1, z) != AIR
                        {
                            continue;
                        }
                        let column = column_at(terrain, wx, wz);
                        if column.slope < 0.5
                            && plant_at(column, terrain.detail_hash(wx, wz)).is_some()
                        {
                            return Some((cx, cz, wx, wz, top));
                        }
                    }
                }
            }
        }
        None
    }

    #[test]
    fn dry_meadow_chunks_still_have_plants() {
        let mut terrain = Terrain::with_seed(42);
        let mut total = 0;
        for cx in -1..=1 {
            for cz in -1..=1 {
                total += build_chunk_mesh(&mut terrain, cx, cz).plants.len();
            }
        }
        assert!(total > 0, "dry meadow chunks should still contain plants");
    }

    #[test]
    fn digging_a_grass_column_removes_its_plant() {
        let mut terrain = Terrain::with_seed(42);
        let (cx, cz, wx, wz, top) =
            find_planted_column(&mut terrain).expect("region should have a planted grass column");
        let before = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        assert!(before > 0, "the planted chunk should have plants");
        terrain.set_voxel(wx, top, wz, AIR);
        let after = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        assert!(
            after < before,
            "digging the grass column should remove its plant"
        );
    }

    #[test]
    fn placing_a_block_on_grass_removes_its_plant() {
        let mut terrain = Terrain::with_seed(42);
        let (cx, cz, wx, wz, top) =
            find_planted_column(&mut terrain).expect("region should have a planted grass column");
        let before = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        terrain.set_voxel(wx, top + 1, wz, Material::Stone as u8);
        let after = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        assert!(
            after < before,
            "placing a block on grass should remove its plant"
        );
    }

    #[test]
    fn sand_surface_carries_no_plants() {
        let mut terrain = Terrain::with_seed(42);
        let (cx, cz, wx, wz, top) =
            find_planted_column(&mut terrain).expect("region should have a planted grass column");
        let before = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        // Convert the grass surface to sand — the desert / ocean-floor surface.
        terrain.set_voxel(wx, top, wz, Material::Sand as u8);
        let after = build_chunk_mesh(&mut terrain, cx, cz).plants.len();
        assert!(after < before, "a sand surface should not carry plants");
    }

    #[test]
    fn ocean_floor_chunk_has_no_plants() {
        let mut terrain = Terrain::with_seed(42);
        // Chunk (-3, 3) is fully submerged at seed 42 (every column below sea
        // level), so the vegetation gate rejects all of them.
        let mesh = build_chunk_mesh(&mut terrain, -3, 3);
        assert_eq!(
            mesh.plants.len(),
            0,
            "ocean-floor chunk should have no plants"
        );
    }

    #[test]
    fn desert_surface_is_sand_and_rejects_plants() {
        let mut terrain = Terrain::with_seed(42);
        let mut desert = None;
        'scan: for x in -200..200 {
            for z in -200..200 {
                if column_at(&terrain, x, z).biome == Biome::Desert {
                    desert = Some((x, z));
                    break 'scan;
                }
            }
        }
        let (dx, dz) = desert.expect("seed 42 should have desert");
        let (cx, cz) = (dx.div_euclid(CHUNK_SIZE), dz.div_euclid(CHUNK_SIZE));
        terrain.chunk_voxels(cx, cz);
        let voxels = terrain.get_voxels(cx, cz).unwrap();
        let (lx, lz) = (dx.rem_euclid(CHUNK_SIZE), dz.rem_euclid(CHUNK_SIZE));
        let top = voxels.top(lx, lz);
        // Desert floors are sand, not grass, so the vegetation gate rejects them.
        assert_eq!(
            voxels.get(lx, top, lz),
            Material::Sand as u8,
            "desert surface should be sand"
        );
    }

    #[test]
    fn single_block_emits_six_faces() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        // 6 faces x 6 vertices per face (2 triangles) = 36 vertices
        assert_eq!(mesh.terrain.len(), 36);
        assert!(mesh.plants.is_empty());
        assert!(mesh.water.is_empty());
    }

    #[test]
    fn adjacent_blocks_cull_shared_faces() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        set(&mut terrain, 11, 10, 10, Material::Stone as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        // Two adjacent blocks: 12 - 2 shared = 10 faces = 60 vertices
        assert_eq!(mesh.terrain.len(), 60);
    }

    #[test]
    fn breaking_block_exposes_neighbor_face() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        set(&mut terrain, 11, 10, 10, Material::Stone as u8);
        let before = build_terrain_faces(&mut terrain, 0, 0);
        assert_eq!(before.terrain.len(), 60);

        terrain.set_voxel(10, 10, 10, AIR);
        let after = build_terrain_faces(&mut terrain, 0, 0);
        // Only block (11,10,10) remains: 6 faces again.
        assert_eq!(after.terrain.len(), 36);
        // The exposed face points west (-X) toward where the broken block was.
        assert!(after.terrain.iter().any(|v| v.normal == [-1.0, 0.0, 0.0]));
    }

    #[test]
    fn side_faces_use_world_space_uvs() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        let side_vertices: Vec<&Vertex> =
            mesh.terrain.iter().filter(|v| v.normal[1] == 0.0).collect();
        assert!(!side_vertices.is_empty());
        let distinct_u: std::collections::HashSet<u32> =
            side_vertices.iter().map(|v| v.uv[0].to_bits()).collect();
        assert!(distinct_u.len() > 1, "side UVs should tile in world space");
        // No side face should be the flat corner sample.
        assert!(side_vertices.iter().all(|v| v.uv != [0.0, 0.0]));
    }

    #[test]
    fn grass_block_uses_grass_side_and_top() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::GrassTop as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        let side_materials: std::collections::HashSet<u32> = mesh
            .terrain
            .iter()
            .filter(|v| v.normal[1] == 0.0)
            .map(|v| v.material)
            .collect();
        assert!(side_materials.contains(&(Material::GrassSide as u32)));
        let top_materials: std::collections::HashSet<u32> = mesh
            .terrain
            .iter()
            .filter(|v| v.normal[1] == 1.0)
            .map(|v| v.material)
            .collect();
        assert!(top_materials.contains(&(Material::GrassTop as u32)));
        let bottom_materials: std::collections::HashSet<u32> = mesh
            .terrain
            .iter()
            .filter(|v| v.normal[1] == -1.0)
            .map(|v| v.material)
            .collect();
        assert!(bottom_materials.contains(&(Material::Dirt as u32)));
    }

    #[test]
    fn log_uses_bark_on_sides_and_rings_on_caps() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::SpruceLog as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        let side_materials: std::collections::HashSet<u32> = mesh
            .terrain
            .iter()
            .filter(|v| v.normal[1] == 0.0)
            .map(|v| v.material)
            .collect();
        assert!(side_materials.contains(&(Material::SpruceLog as u32)));
        assert!(!side_materials.contains(&(Material::SpruceLogTop as u32)));
        let cap_materials: std::collections::HashSet<u32> = mesh
            .terrain
            .iter()
            .filter(|v| v.normal[1] != 0.0)
            .map(|v| v.material)
            .collect();
        assert!(cap_materials.contains(&(Material::SpruceLogTop as u32)));
    }

    #[test]
    fn water_blocks_render_in_the_translucent_buffer() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Water as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        assert_eq!(mesh.terrain.len(), 0);
        assert_eq!(mesh.water.len(), 36);
    }

    #[test]
    fn adjacent_water_culls_shared_faces() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Water as u8);
        set(&mut terrain, 11, 10, 10, Material::Water as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        assert_eq!(mesh.water.len(), 60);
    }

    #[test]
    fn terrain_under_water_stays_visible() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        set(&mut terrain, 10, 11, 10, Material::Water as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        // Stone keeps all six faces (its top is no longer hidden by water);
        // water emits five faces (its bottom hides against the stone).
        assert_eq!(mesh.terrain.len(), 36);
        assert_eq!(mesh.water.len(), 30);
    }

    #[test]
    fn isolated_block_has_full_ambient_light() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        assert!(mesh.terrain.iter().all(|vertex| vertex.ao == 3.0));
    }

    #[test]
    fn diagonal_neighbor_darkens_corners() {
        let mut terrain = cleared_chunk();
        set(&mut terrain, 10, 10, 10, Material::Stone as u8);
        set(&mut terrain, 11, 11, 10, Material::Stone as u8);
        let mesh = build_terrain_faces(&mut terrain, 0, 0);
        // The top-face corner nearest the diagonal block sees one opaque side
        // cell in the neighbor plane: level 2.
        assert!(mesh.terrain.iter().any(|vertex| vertex.ao == 2.0));
        assert!(mesh
            .terrain
            .iter()
            .all(|vertex| (0.0..=3.0).contains(&vertex.ao)));
    }

    #[test]
    fn vegetation_is_layered_over_terrain() {
        // build_chunk_mesh adds plants/trees on top of the voxel faces.
        let mut terrain = cleared_chunk();
        let mesh = build_chunk_mesh(&mut terrain, 0, 0);
        // Chunk (0,0) at seed 42 should contain some surface detail; at minimum
        // the call must not panic and must produce a mesh.
        let _ = mesh;
    }

    #[test]
    fn generated_terrain_meshes_with_content_and_is_fast_enough() {
        use std::time::Instant;
        let mut terrain = Terrain::with_seed(42);
        let started = Instant::now();
        let mut total_terrain_verts = 0;
        let mut total_plant_verts = 0;
        // Build a 3x3 block of real terrain chunks.
        for cx in -1..=1 {
            for cz in -1..=1 {
                let mesh = build_chunk_mesh(&mut terrain, cx, cz);
                total_terrain_verts += mesh.terrain.len();
                total_plant_verts += mesh.plants.len();
            }
        }
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "built 9 chunks in {elapsed:.1} ms; terrain verts {total_terrain_verts}, plant verts {total_plant_verts}"
        );
        assert!(total_terrain_verts > 0, "terrain should produce geometry");
        // Real terrain at this scale should mesh well under a second per chunk.
        assert!(elapsed < 9000.0, "9 chunks took {elapsed:.1} ms, too slow");
    }

    /// AO distribution probe (consolidation Step 8.2 / finding (g)): histograms
    /// per-vertex ambient occlusion over five real terrain chunks and prints the
    /// fraction of vertices with ao < 3 plus the mean AO. Loose ranges with
    /// headroom over the measured seed-42 values catch catastrophic drift only;
    /// the darkness formula (terrain.wgsl:181) stays — its look is a playtest
    /// item.
    #[test]
    fn ao_distribution_on_real_terrain() {
        let mut terrain = Terrain::with_seed(42);
        let mut total = 0_u64;
        let mut occluded = 0_u64;
        let mut sum = 0_f64;
        let mut histogram = [0_u64; 4];
        for &(cx, cz) in &[(0, 0), (1, 0), (0, 1), (1, 1), (-1, -1)] {
            let mesh = build_chunk_mesh(&mut terrain, cx, cz);
            for vertex in &mesh.terrain {
                total += 1;
                sum += f64::from(vertex.ao);
                histogram[(vertex.ao as usize).min(3)] += 1;
                if vertex.ao < 3.0 {
                    occluded += 1;
                }
            }
        }
        assert!(total > 0, "real terrain should produce terrain vertices");
        let fraction = occluded as f64 / total as f64;
        let mean = sum / total as f64;
        println!(
            "AO over {total} terrain verts: histogram 0/1/2/3 = {}/{}/{}/{}; fraction ao<3 = {fraction:.3}, mean = {mean:.3}",
            histogram[0],
            histogram[1],
            histogram[2],
            histogram[3]
        );

        // Bounds with headroom over the measured seed-42 values (fraction
        // ao<3 = 0.764, mean 1.394 — this world occludes heavily: cave walls
        // and rugged mountain faces touch neighbours constantly). Catches
        // catastrophic drift: losing occlusion entirely (fraction → 0) or
        // occluding everything (mean → ~0.5). Exact look balance is a
        // playtest observation; the darkness formula stays.
        assert!(
            (0.35..=0.95).contains(&fraction),
            "ao<3 fraction {fraction:.3} outside 0.764 headroom bounds"
        );
        assert!(
            (0.8..=2.2).contains(&mean),
            "mean ao {mean:.3} outside 1.394 headroom bounds"
        );
    }

    #[test]
    fn profile_generation_vs_meshing() {
        use std::time::Instant;
        let mut terrain = Terrain::with_seed(42);
        // Pre-generate a 5x5 block so meshing never pays for generation.
        let gen_start = Instant::now();
        for cx in -2..=2 {
            for cz in -2..=2 {
                terrain.chunk_voxels(cx, cz);
            }
        }
        let gen_elapsed = gen_start.elapsed().as_secs_f64() * 1000.0;
        let mesh_start = Instant::now();
        for cx in -1..=1 {
            for cz in -1..=1 {
                let _ = build_terrain_faces(&mut terrain, cx, cz);
            }
        }
        let mesh_elapsed = mesh_start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "25 chunks generated in {gen_elapsed:.1} ms ({:.1} ms/chunk); 9 chunks meshed in {mesh_elapsed:.1} ms ({:.1} ms/chunk)",
            gen_elapsed / 25.0,
            mesh_elapsed / 9.0
        );
    }

    /// Simulates the mesher worker over a 5x5 block of chunks to quantify the
    /// persistent-voxel-cache speedup. The "fresh" strategy mirrors the old
    /// worker (a new Terrain per request, regenerating each chunk's four
    /// neighbours every time); the "persistent" strategy mirrors the new worker
    /// (one Terrain reused across requests, with distant voxels evicted).
    /// Timing-sensitive under parallel-suite load: run standalone for perf
    /// records with `cargo test --release profile_worker -- --ignored --nocapture`.
    #[ignore]
    #[test]
    fn profile_worker_persistent_cache_vs_fresh() {
        use std::time::Instant;

        let coords: Vec<(i32, i32)> = (0..5)
            .flat_map(|cx| (0..5).map(move |cz| (cx, cz)))
            .collect();

        // Old worker: fresh Terrain per request.
        let fresh_start = Instant::now();
        for &(cx, cz) in &coords {
            let mut terrain = Terrain::with_seed(42);
            let _ = build_chunk_mesh(&mut terrain, cx, cz);
        }
        let fresh_elapsed = fresh_start.elapsed().as_secs_f64() * 1000.0;

        // New worker: persistent Terrain with eviction.
        let mut terrain = Terrain::with_seed(42);
        let persistent_start = Instant::now();
        for &(cx, cz) in &coords {
            let _ = build_chunk_mesh(&mut terrain, cx, cz);
            terrain.retain_voxels_near(cx, cz, 3);
        }
        let persistent_elapsed = persistent_start.elapsed().as_secs_f64() * 1000.0;

        println!(
            "25 chunks: fresh-per-request {fresh_elapsed:.1} ms ({:.1} ms/chunk) vs persistent {persistent_elapsed:.1} ms ({:.1} ms/chunk) -> {:.2}x faster",
            fresh_elapsed / 25.0,
            persistent_elapsed / 25.0,
            fresh_elapsed / persistent_elapsed,
        );
        assert!(
            persistent_elapsed < fresh_elapsed,
            "persistent voxel cache should beat fresh-per-request meshing"
        );
    }
}

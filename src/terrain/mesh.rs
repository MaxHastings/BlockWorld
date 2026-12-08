use bytemuck::{Pod, Zeroable};

use super::light::PLANT_LIGHT;
use super::map::{Column, Ground};
use super::material::Material;

/// One mesh vertex: 44 bytes. The dead `block_x/y/z` fields (12 bytes, 21% of
/// the old 56-byte stride) were never read by any shader or code and are removed
/// (master plan Step 3). The vertex attribute locations 0-5 map to the six
/// fields below; `vertex_layout()` derives the stride from `size_of::<Vertex>()`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub material: u32,
    pub light: u32,
    pub ao: f32,
}

impl Vertex {
    pub fn new(
        position: [f32; 3],
        normal: [f32; 3],
        uv: [f32; 2],
        material: u32,
        light: u32,
        ao: f32,
    ) -> Self {
        Self {
            position,
            normal,
            uv,
            material,
            light,
            ao,
        }
    }
}

pub struct ChunkMesh {
    pub terrain: Vec<Vertex>,
    pub plants: Vec<Vertex>,
    pub water: Vec<Vertex>,
}

pub(crate) fn plant_at(column: Column, hash: u32) -> Option<Material> {
    let roll = hash % 1000;
    let meadow = column.moisture > -0.1 && column.region < 0.55;
    match column.ground {
        Ground::Grass { .. } if meadow => match roll {
            0..=13 => Some(Material::Dandelion),
            14..=27 => Some(Material::OxeyeDaisy),
            28..=41 => Some(Material::Cornflower),
            42..=290 => Some(Material::TallGrass),
            _ => None,
        },
        Ground::Grass { .. } if column.moisture > -0.35 => match roll {
            0..=5 => Some(Material::Dandelion),
            6..=11 => Some(Material::OxeyeDaisy),
            12..=17 => Some(Material::Cornflower),
            18..=125 => Some(Material::TallGrass),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn plant_quads(
    vertices: &mut Vec<Vertex>,
    x: f32,
    ground: f32,
    z: f32,
    hash: u32,
    material: Material,
) {
    let offset_x = ((hash >> 8 & 255) as f32 / 255.0 - 0.5) * 0.30;
    let offset_z = ((hash >> 16 & 255) as f32 / 255.0 - 0.5) * 0.30;
    let center_x = x + offset_x;
    let center_z = z + offset_z;
    let size = if material == Material::TallGrass {
        0.85
    } else {
        0.72
    };
    let half = size * 0.45;
    for (dx, dz) in [(half, half), (half, -half)] {
        quad(
            vertices,
            [0.0, 1.0, 0.0],
            [
                [center_x - dx, ground + size, center_z - dz],
                [center_x + dx, ground + size, center_z + dz],
                [center_x + dx, ground, center_z + dz],
                [center_x - dx, ground, center_z - dz],
            ],
            [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            material,
            PLANT_LIGHT,
            3.0,
        );
    }
}

fn quad(
    vertices: &mut Vec<Vertex>,
    normal: [f32; 3],
    positions: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    material: Material,
    light: u32,
    ao: f32,
) {
    for i in [0, 1, 2, 0, 2, 3] {
        vertices.push(Vertex::new(
            positions[i],
            normal,
            uv[i],
            material as u32,
            light,
            ao,
        ));
    }
}

use bytemuck::{Pod, Zeroable};

use super::map::{Column, Ground};
use super::material::Material;
use super::{Tree, TreePart};

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub material: u32,
    pub block_x: i32,
    pub block_y: i32,
    pub block_z: i32,
}

impl Vertex {
    pub fn new(position: [f32; 3], normal: [f32; 3], uv: [f32; 2], material: u32) -> Self {
        Self {
            position,
            normal,
            uv,
            material,
            block_x: 0,
            block_y: 0,
            block_z: 0,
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
        );
    }
}

pub(crate) fn tree_mesh(vertices: &mut Vec<Vertex>, tree: Tree) {
    for part in tree.boxes() {
        let (side, top) = match part.part {
            TreePart::Trunk => (Material::SpruceLog, Material::SpruceLogTop),
            TreePart::Leaves => (Material::SpruceLeaves, Material::SpruceLeaves),
        };
        cuboid(vertices, part.min, part.max, side, top);
    }
}

fn cuboid(vertices: &mut Vec<Vertex>, min: [f32; 3], max: [f32; 3], side: Material, top: Material) {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    let top_uv = [
        [0.0, 0.0],
        [x1 - x0, 0.0],
        [x1 - x0, z1 - z0],
        [0.0, z1 - z0],
    ];
    quad(
        vertices,
        [0.0, 1.0, 0.0],
        [[x1, y1, z1], [x0, y1, z1], [x0, y1, z0], [x1, y1, z0]],
        top_uv,
        top,
    );
    quad(
        vertices,
        [0.0, -1.0, 0.0],
        [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
        top_uv,
        side,
    );
    for (normal, a, b, length) in [
        ([1.0, 0.0, 0.0], [x1, z1], [x1, z0], z1 - z0),
        ([-1.0, 0.0, 0.0], [x0, z0], [x0, z1], z1 - z0),
        ([0.0, 0.0, 1.0], [x0, z1], [x1, z1], x1 - x0),
        ([0.0, 0.0, -1.0], [x1, z0], [x0, z0], x1 - x0),
    ] {
        quad(
            vertices,
            normal,
            [
                [a[0], y1, a[1]],
                [b[0], y1, b[1]],
                [b[0], y0, b[1]],
                [a[0], y0, a[1]],
            ],
            [[0.0, 0.0], [length, 0.0], [length, y1 - y0], [0.0, y1 - y0]],
            side,
        );
    }
}

fn quad(
    vertices: &mut Vec<Vertex>,
    normal: [f32; 3],
    positions: [[f32; 3]; 4],
    uv: [[f32; 2]; 4],
    material: Material,
) {
    for i in [0, 1, 2, 0, 2, 3] {
        vertices.push(Vertex::new(positions[i], normal, uv[i], material as u32));
    }
}
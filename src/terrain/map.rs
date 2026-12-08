//! Shared, world-coordinate terrain decisions for meshing and vegetation.
//! The halo lets every chunk compute the same slope at its borders.

use super::{Shape, Terrain};

// A wider slope describes the landform, while the nearby slope still controls
// plants and shallow soil. Using only nearby heights made cliff cover flicker
// between grass and rock from block to block.
const HALO: i32 = 12;
const NEAR_SPAN: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Grass { soil_depth: u8 },
    Rock { andesite: bool },
    Snow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Biome {
    Plains,
    Forest,
    Taiga,
    Desert,
    Mountains,
}

#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub height: i32,
    pub region: f32,
    pub slope: f32,
    pub moisture: f32,
    pub ground: Ground,
    pub biome: Biome,
}

pub fn column_at(terrain: &Terrain, x: i32, z: i32) -> Column {
    let shape = terrain.shape_at(x, z);
    let elevation = |dx, dz| terrain.elevation_at(x + dx, z + dz);
    let slope = slope_from(NEAR_SPAN, elevation);
    let landform_slope = slope_from(HALO, elevation);
    classify(terrain, x, z, shape, slope, landform_slope)
}

fn slope_from(span: i32, mut elevation: impl FnMut(i32, i32) -> f32) -> f32 {
    let width = (span * 2) as f32;
    let dx = (elevation(span, 0) - elevation(-span, 0)) / width;
    let dz = (elevation(0, span) - elevation(0, -span)) / width;
    (dx * dx + dz * dz).sqrt()
}

fn classify(
    terrain: &Terrain,
    x: i32,
    z: i32,
    shape: Shape,
    slope: f32,
    landform_slope: f32,
) -> Column {
    let Shape { elevation, region } = shape;
    let (moisture, temperature) = terrain.surface_variation(x, z);
    let snowline = 89.0 + temperature * 11.0 - region * 6.0;
    let rockline = 81.0 + moisture * 13.0;
    let steepness = landform_slope * 0.8 + slope * 0.2;
    let exposed = steepness > 0.95 + moisture * 0.10 || elevation > rockline;
    // Snow collects across the summit but leaves the steepest faces exposed.
    let snow_limit = snowline + (landform_slope - 0.8).max(0.0) * 18.0;
    let ground = if elevation > snow_limit {
        Ground::Snow
    } else if exposed {
        Ground::Rock {
            andesite: terrain.andesite_at(x, elevation.round() as i32, z),
        }
    } else {
        let depth = (3.5 + moisture - slope * 1.8 - landform_slope * 0.7)
            .round()
            .clamp(1.0, 4.0) as u8;
        Ground::Grass { soil_depth: depth }
    };
    let biome = if !matches!(ground, Ground::Grass { .. }) {
        Biome::Mountains
    } else if temperature < -0.3 {
        Biome::Taiga
    } else if temperature > 0.2 && moisture < -0.1 {
        Biome::Desert
    } else if moisture > 0.1 {
        Biome::Forest
    } else {
        Biome::Plains
    };
    Column {
        height: elevation.round() as i32,
        region,
        slope,
        moisture,
        ground,
        biome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_cover_follows_landform_and_altitude() {
        let terrain = Terrain::with_seed(42);
        let shape = |elevation| Shape {
            elevation,
            region: 0.5,
        };
        assert!(matches!(
            classify(&terrain, 0, 0, shape(20.0), 0.1, 0.1).ground,
            Ground::Grass { .. }
        ));
        assert!(matches!(
            classify(&terrain, 0, 0, shape(20.0), 1.5, 1.5).ground,
            Ground::Rock { .. }
        ));
        assert_eq!(
            classify(&terrain, 0, 0, shape(150.0), 0.5, 0.5).ground,
            Ground::Snow
        );
    }
}

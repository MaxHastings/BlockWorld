//! Render a top-down surface map for comparing terrain rules at a fixed seed.
//! Colors follow what the player actually sees from above: ocean blue below
//! sea level, the sand beach band around it, and per-biome land colors —
//! mirroring the game's surface rules (consolidation Step 8.4).
//! Usage: cargo run --release --example material_map -- SEED X Z SIZE OUTPUT.png

#[allow(dead_code)]
#[path = "../src/terrain.rs"]
mod terrain;

use image::{Rgb, RgbImage};
use terrain::map::{column_at, Biome, Column, Ground};
use terrain::{Terrain, SEA_LEVEL};

const OCEAN: [u8; 3] = [44, 92, 152];
const SAND: [u8; 3] = [222, 206, 150];
const PLAINS_GRASS: [u8; 3] = [83, 132, 48];
const FOREST_GRASS: [u8; 3] = [54, 102, 38];
const TAIGA_GRASS: [u8; 3] = [74, 108, 82];
const STONE: [u8; 3] = [113, 116, 116];
const ANDESITE: [u8; 3] = [143, 139, 132];
const SNOW: [u8; 3] = [238, 241, 238];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 6 {
        return Err("usage: material_map SEED X Z SIZE OUTPUT.png".into());
    }
    let seed: u32 = args[1].parse()?;
    let center_x: i32 = args[2].parse()?;
    let center_z: i32 = args[3].parse()?;
    let size: u32 = args[4].parse()?;
    if size == 0 || size > 2048 {
        return Err("SIZE must be between 1 and 2048".into());
    }
    let terrain = Terrain::with_seed(seed);
    let mut image = RgbImage::new(size, size);
    let min_x = center_x - size as i32 / 2;
    let min_z = center_z - size as i32 / 2;
    for dx in 0..size as i32 {
        for dz in 0..size as i32 {
            let column = column_at(&terrain, min_x + dx, min_z + dz);
            let base = surface_color(&column);
            // Land keeps the relief shading; the ocean surface is flat at
            // sea level, so it stays a uniform blue.
            let shade = if column.height < SEA_LEVEL {
                1.0
            } else {
                (0.82 + column.height as f32 * 0.0015).clamp(0.65, 1.1)
            };
            let color = base.map(|channel| (channel as f32 * shade).min(255.0) as u8);
            image.put_pixel(dx as u32, dz as u32, Rgb(color));
        }
    }
    image.save(&args[5])?;
    Ok(())
}

/// The map color for a column, mirroring the game's surface rules
/// (`terrain::voxels::surface_rule`) and the water fill: everything below
/// sea level reads as the ocean surface, the sand beach band surrounds it,
/// and dry land is colored per biome (desert and beach are sand, matching
/// the Sand surface material the game renders).
fn surface_color(column: &Column) -> [u8; 3] {
    let rock = matches!(column.ground, Ground::Rock { .. });
    let desert = column.biome == Biome::Desert && !rock;
    if column.height < SEA_LEVEL {
        return OCEAN;
    }
    let beach =
        !rock && !desert && column.height >= SEA_LEVEL - 3 && column.height <= SEA_LEVEL + 2;
    if beach {
        return SAND;
    }
    match column.biome {
        Biome::Desert => SAND,
        Biome::Plains => PLAINS_GRASS,
        Biome::Forest => FOREST_GRASS,
        Biome::Taiga => TAIGA_GRASS,
        Biome::Mountains => match column.ground {
            Ground::Rock { andesite: false } => STONE,
            Ground::Rock { andesite: true } => ANDESITE,
            Ground::Snow => SNOW,
            // Unreachable: the Mountains biome is only assigned to non-grass ground.
            Ground::Grass { .. } => PLAINS_GRASS,
        },
    }
}

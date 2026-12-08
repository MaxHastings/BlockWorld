//! Generates the original 16x16 block textures for the voxel world.
//! All art is procedural (hash-noise); no Mojang assets are used or copied.
//! Usage: cargo run --release --example gen_block_textures
use image::{Rgba, RgbaImage};

const SIZE: u32 = 16;

fn hash(x: u32, y: u32, seed: u32) -> u32 {
    let mut z =
        x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
    z = (z ^ (z >> 13)).wrapping_mul(1274126177);
    z ^ (z >> 16)
}

fn jitter(x: u32, y: u32, seed: u32, spread: u32) -> i32 {
    (hash(x, y, seed) % (2 * spread + 1)) as i32 - spread as i32
}

fn shade(base: [u8; 3], delta: i32) -> [u8; 3] {
    [
        (base[0] as i32 + delta).clamp(0, 255) as u8,
        (base[1] as i32 + delta).clamp(0, 255) as u8,
        (base[2] as i32 + delta).clamp(0, 255) as u8,
    ]
}

fn noisy(base: [u8; 3], seed: u32, spread: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let [r, g, b] = shade(base, jitter(x, y, seed, spread));
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Vertical bark grain: per-column brightness plus streaks.
fn log_side(base: [u8; 3], streak: [u8; 3], seed: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let column = (hash(x, 7, seed) % 12) as i32 - 6;
            let delta = column + jitter(x, y, seed, 3);
            let color = if hash(x, y, seed).is_multiple_of(7) {
                streak
            } else {
                shade(base, delta)
            };
            image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
        }
    }
    image
}

/// Concentric rings around the block center.
fn log_top(base: [u8; 3], ring: [u8; 3], seed: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    let center = SIZE as f32 / 2.0 - 0.5;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let color = if ((distance / 2.0) as u32).is_multiple_of(2) {
                base
            } else {
                ring
            };
            let [r, g, b] = shade(color, jitter(x, y, seed, 2));
            image.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
    image
}

/// Mottled leaves with transparent holes (alpha-tested cutout).
fn leaves(base: [u8; 3], seed: u32, hole_chance: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            if hash(x, y, seed) % 100 < hole_chance {
                image.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            } else {
                let [r, g, b] = shade(base, jitter(x, y, seed + 1, 8));
                image.put_pixel(x, y, Rgba([r, g, b, 255]));
            }
        }
    }
    image
}

/// Pale bark with sparse dark lenticels.
fn birch_side(seed: u32) -> RgbaImage {
    let base = [216, 213, 204];
    let dark = [62, 60, 55];
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let lenticel =
                hash(x / 2, y, seed).is_multiple_of(6) && hash(x, y, seed + 3).is_multiple_of(3);
            let color = if lenticel {
                dark
            } else {
                shade(base, jitter(x, y, seed, 4))
            };
            image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
        }
    }
    image
}

/// Mostly-transparent torch: a stick with a flame tip (alpha-tested cutout).
fn torch(seed: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut color = [0u8; 3];
            let mut alpha = 0u8;
            if (7..=8).contains(&x) && y >= 8 {
                color = if hash(x, y, seed).is_multiple_of(4) {
                    [104, 76, 44]
                } else {
                    [128, 96, 56]
                };
                alpha = 255;
            } else if (6..=9).contains(&x) && (4..=8).contains(&y) {
                let d = (x as i32 - 7).abs() + (y as i32 - 6).abs();
                if d <= 3 {
                    color = if d <= 1 {
                        [255, 240, 150]
                    } else {
                        [255, 150, 40]
                    };
                    alpha = 255;
                }
            }
            image.put_pixel(x, y, Rgba([color[0], color[1], color[2], alpha]));
        }
    }
    image
}

/// Stone base with colored speckles.
fn ore(base: [u8; 3], speck: [u8; 3], seed: u32) -> RgbaImage {
    let mut image = RgbaImage::new(SIZE, SIZE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let color = if hash(x, y, seed) % 100 < 18 {
                speck
            } else {
                shade(base, jitter(x, y, seed + 5, 6))
            };
            image.put_pixel(x, y, Rgba([color[0], color[1], color[2], 255]));
        }
    }
    image
}

fn main() {
    let textures: [(&str, RgbaImage); 16] = [
        ("sand", noisy([219, 211, 160], 11, 6)),
        ("gravel", noisy([136, 132, 127], 22, 14)),
        ("bedrock", noisy([88, 88, 92], 33, 18)),
        ("log_oak", log_side([109, 85, 50], [86, 66, 38], 44)),
        ("log_oak_top", log_top([171, 137, 81], [122, 97, 56], 55)),
        ("leaves_oak_cutout", leaves([86, 124, 42], 66, 10)),
        ("log_birch", birch_side(77)),
        (
            "log_birch_top",
            log_top([216, 213, 204], [178, 168, 148], 88),
        ),
        ("leaves_birch_cutout", leaves([124, 152, 62], 99, 10)),
        ("water", noisy([52, 108, 190], 110, 4)),
        ("torch", torch(121)),
        ("coal_ore", ore([128, 128, 130], [32, 32, 34], 131)),
        ("iron_ore", ore([128, 128, 130], [196, 146, 116], 132)),
        ("gold_ore", ore([128, 128, 130], [232, 192, 64], 133)),
        ("lapis_ore", ore([128, 128, 130], [52, 86, 180], 134)),
        ("diamond_ore", ore([128, 128, 130], [120, 222, 222], 135)),
    ];
    for (name, image) in textures {
        let path = format!("res/blocks/{name}.png");
        image
            .save(&path)
            .unwrap_or_else(|error| panic!("{path}: {error}"));
        println!("wrote {path}");
    }
}

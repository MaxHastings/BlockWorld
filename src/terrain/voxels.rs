//! Voxel world data: each chunk owns a 3D grid of material IDs.
//! The world IS the voxels; there's no heightmap overlay.

use super::map::{column_at, Biome, Column, Ground};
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
    /// Highest non-air Y per column; air cells at or above it read as open sky.
    tops: [i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
    /// Local positions of live torch voxels. `set` dedupes placements and
    /// removes entries on breaks/replacements (Step 7.1 / N7), so the list
    /// never grows with replayed edits; light compute still re-checks the
    /// material as a safety net.
    torches: Vec<(i32, i32, i32)>,
}

impl ChunkVoxels {
    /// Create a new chunk filled with air.
    pub fn new() -> Self {
        let size = (CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT) as usize;
        Self {
            blocks: vec![AIR; size],
            tops: [WORLD_FLOOR; (CHUNK_SIZE * CHUNK_SIZE) as usize],
            torches: Vec::new(),
        }
    }

    /// Get the material at world Y (local x,z).
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> u8 {
        if !(0..CHUNK_SIZE).contains(&x)
            || !(WORLD_FLOOR..WORLD_CEIL).contains(&y)
            || !(0..CHUNK_SIZE).contains(&z)
        {
            return AIR;
        }
        let index = self.index(x, y, z);
        self.blocks[index]
    }

    /// Set the material at world Y (local x,z).
    #[inline]
    pub fn set(&mut self, x: i32, y: i32, z: i32, material: u8) {
        if !(0..CHUNK_SIZE).contains(&x)
            || !(WORLD_FLOOR..WORLD_CEIL).contains(&y)
            || !(0..CHUNK_SIZE).contains(&z)
        {
            return;
        }
        let index = self.index(x, y, z);
        self.blocks[index] = material;
        let column = (x * CHUNK_SIZE + z) as usize;
        if material != AIR {
            if y > self.tops[column] {
                self.tops[column] = y;
            }
        } else if y == self.tops[column] {
            // Digging the column top exposes the next solid below; open shafts
            // must read as sky, so track the top honestly.
            let mut lower = y - 1;
            while lower > WORLD_FLOOR && self.blocks[self.index(x, lower, z)] == AIR {
                lower -= 1;
            }
            self.tops[column] = lower.max(WORLD_FLOOR);
        }
        // Torch bookkeeping (consolidation Step 7.1 / N7): the list holds only
        // live torch positions. Placing dedupes, so edit replay and repeated
        // place/break cycles cannot grow it; breaking (or replacing) a torch
        // removes its entry. The is_empty guard keeps generation — which never
        // places torches — branch-free beyond the material compare.
        if material == Material::Torch as u8 {
            if !self.torches.contains(&(x, y, z)) {
                self.torches.push((x, y, z));
            }
        } else if !self.torches.is_empty() {
            self.torches
                .retain(|&(tx, ty, tz)| (tx, ty, tz) != (x, y, z));
        }
    }

    /// Highest non-air Y in the column (WORLD_FLOOR when the column is all air).
    #[inline]
    pub fn top(&self, x: i32, z: i32) -> i32 {
        self.tops[(x * CHUNK_SIZE + z) as usize]
    }

    /// Local positions of live torch voxels (breaks remove their entries).
    pub fn torches(&self) -> &[(i32, i32, i32)] {
        &self.torches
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

/// The world floor layer is unbreakable bedrock.
#[inline]
pub fn is_bedrock(material: u8) -> bool {
    material == Material::Bedrock as u8
}

/// Generate voxel data for a chunk from terrain noise.
///
/// Materials follow the same rules as the old heightmap mesher:
/// - surface block: grass top, snow, or exposed rock (andesite/stone)
/// - grass columns carry their soil depth in dirt before the rock line
/// - everything below is stone, veined with andesite
/// - the world floor layer is always solid so holes have a bottom
pub fn generate_chunk(terrain: &Terrain, chunk_x: i32, chunk_z: i32) -> ChunkVoxels {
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
    carve_caves(&mut voxels, terrain, chunk_x, chunk_z, &heights);
    ravine_pass(&mut voxels, terrain, chunk_x, chunk_z, &heights);
    entrance_pass(&mut voxels, &heights);
    place_ores(&mut voxels, terrain, chunk_x, chunk_z);
    super::trees::stamp_trees(terrain, &mut voxels, chunk_x, chunk_z);
    fill_water(&mut voxels, &heights);

    voxels
}

/// What a column's surface and subsoil look like (see `surface_rule`).
#[derive(Clone, Copy)]
struct SurfaceRule {
    /// Top block material (placed at `y == height`).
    surface: Material,
    /// Subsoil material for the band below the surface.
    soil: Material,
}

/// The single surface-rule decision point: what a column's top block and
/// subsoil are, given biome, sea level, and height (consolidation finding f).
///
/// Sea-level aware. Sandy columns — desert, the beach band around sea level,
/// and submerged non-rock ocean floors — get a sand surface and sand subsoil,
/// matching GEN_NOTES §2's ocean "sand→stone" surface. Everything else keeps
/// its classified ground: grass over dirt, snow, or exposed rock. Rock columns
/// report their base stone here; the caller swaps in andesite where the warp
/// noise says so. Gravel ocean-floor patches are deferred.
fn surface_rule(column: &Column, height: i32) -> SurfaceRule {
    let rock = matches!(column.ground, Ground::Rock { .. });
    let desert = column.biome == Biome::Desert && !rock;
    let beach = !rock && !desert && (SEA_LEVEL - 3..=SEA_LEVEL + 2).contains(&height);
    let submerged = height < SEA_LEVEL;
    let sandy = desert || beach || (submerged && !rock);

    let surface = if sandy {
        Material::Sand
    } else {
        match column.ground {
            Ground::Grass { .. } => Material::GrassTop,
            Ground::Snow => Material::Snow,
            Ground::Rock { .. } => Material::Stone,
        }
    };
    let soil = if sandy {
        Material::Sand
    } else {
        Material::Dirt
    };
    SurfaceRule { surface, soil }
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
    let height = column.height.clamp(WORLD_FLOOR, WORLD_CEIL - 1);
    let rock = matches!(column.ground, Ground::Rock { .. });
    let soil_depth = match column.ground {
        Ground::Grass { soil_depth } => soil_depth as i32,
        _ => 0,
    };
    let rule = surface_rule(column, height);
    let andesite_warp = terrain.andesite_warp(wx, wz);

    for y in WORLD_FLOOR..=height {
        let material = if y == WORLD_FLOOR {
            Material::Bedrock as u8
        } else if y == height {
            if rock {
                if terrain.andesite_at_warp(wx, y, wz, andesite_warp) {
                    Material::Andesite as u8
                } else {
                    Material::Stone as u8
                }
            } else {
                rule.surface as u8
            }
        } else if !rock && y > height - soil_depth {
            rule.soil as u8
        } else if terrain.andesite_at_warp(wx, y, wz, andesite_warp) {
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
fn fill_water(voxels: &mut ChunkVoxels, heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize]) {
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

/// Carve cave systems through the underground, keeping the surface crust and
/// the bedrock floor intact. Two passes (cave-system S2, §3.4):
/// 1. Cavern noise — unchanged carve (> 0.53) on the 2-voxel lattice with
///    trilinear interpolation, the room-volume backbone.
/// 2. Carver-worm networks — deterministic region-seeded walks replacing the
///    former tunnel noise band (§3.1); the crust ceiling (height - 3) holds
///    at all times during the carve pass.
fn carve_caves(
    voxels: &mut ChunkVoxels,
    terrain: &Terrain,
    chunk_x: i32,
    chunk_z: i32,
    heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
) {
    const CAVERN_THRESHOLD: f64 = 0.47;

    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;
    let top = heights
        .iter()
        .map(|height| height - 3)
        .max()
        .unwrap_or(WORLD_FLOOR)
        .min(WORLD_CEIL - 1);
    if top <= WORLD_FLOOR {
        return;
    }

    let lattice_x = (CHUNK_SIZE / 2 + 1) as usize;
    let lattice_z = lattice_x;
    let lattice_y = ((top - WORLD_FLOOR) / 2 + 1) as usize;
    let layer = lattice_x * lattice_z;
    let mut caverns = vec![0.0f64; layer * lattice_y];
    for k in 0..lattice_y {
        let wy = WORLD_FLOOR + 2 * k as i32;
        for j in 0..lattice_z {
            let wz = origin_z + 2 * j as i32;
            for i in 0..lattice_x {
                let wx = origin_x + 2 * i as i32;
                let index = k * layer + j * lattice_x + i;
                caverns[index] = terrain.cave_cavern_noise(wx, wy, wz);
            }
        }
    }

    for x in 0..CHUNK_SIZE {
        let fx = (x % 2) as f64 / 2.0;
        let i = (x / 2) as usize;
        for z in 0..CHUNK_SIZE {
            let fz = (z % 2) as f64 / 2.0;
            let j = (z / 2) as usize;
            let crust = (heights[(x * CHUNK_SIZE + z) as usize] - 3).min(WORLD_CEIL - 1);
            for y in (WORLD_FLOOR + 1)..=crust {
                if voxels.get(x, y, z) == AIR {
                    continue;
                }
                let fy = ((y - WORLD_FLOOR) % 2) as f64 / 2.0;
                let k = ((y - WORLD_FLOOR) / 2) as usize;
                let k_next = (k + 1).min(lattice_y - 1);
                let base = k * layer + j * lattice_x + i;
                let upper = k_next * layer + j * lattice_x + i;
                let cavern = trilinear(
                    caverns[base],
                    caverns[base + 1],
                    caverns[base + lattice_x],
                    caverns[base + lattice_x + 1],
                    caverns[upper],
                    caverns[upper + 1],
                    caverns[upper + lattice_x],
                    caverns[upper + lattice_x + 1],
                    fx,
                    fy,
                    fz,
                );
                if cavern > CAVERN_THRESHOLD {
                    voxels.set(x, y, z, AIR);
                }
            }
        }
    }

    carve_carvers(voxels, terrain, chunk_x, chunk_z, heights);
}

// --- Cave-system S2: deterministic region-seeded carver-worm networks ---
// (docs/design/cave-system.md §3.1/§3.2; chosen constants are recorded in
// GEN_NOTES §5 at S6). Every carved cell is a pure function of (seed, world
// coordinates): chunk generation order never affects output.
//
// STEP-BUDGET INVARIANTS ARE PINNED by the spec (critic rounds 1-2):
// MAX_WALK_STEPS = 200 caps the TOTAL steps of one carver system (trunk +
// all descendants), each step displaces <= 1 block per coordinate, and
// branching is exactly one level (children spawn no further branches).
// Together they bound a system's reach to <= 200 blocks (Chebyshev) of its
// start column, which makes the 3x3-region enumeration envelope exact
// (200 < 256 = region width). Do NOT implement fresh per-branch budgets,
// recursive branching, or > 1-block steps — the envelope silently breaks.
// The acceptance is the test pair (order-independence sweep + cave-level
// border-pair probe check), not this prose.

const CAVE_REGION_CHUNKS: i32 = 4;
const CARVERS_PER_REGION: f64 = 32.0;
/// Per-biome density multipliers; order: plains/forest/taiga/desert/mountains.
const BIOME_CAVE_DENSITY: [f64; 5] = [0.7, 1.0, 1.0, 0.6, 1.5];
const TRUNK_STEPS_LO: i32 = 85;
const TRUNK_STEPS_HI: i32 = 112;
const BRANCH_CHANCE_PER_STEP: f64 = 0.08;
const BRANCH_STEPS_LO: i32 = 40;
const BRANCH_STEPS_HI: i32 = 70;
/// TOTAL steps of one carver system (trunk + all descendants) — the
/// enumeration-envelope bound.
const MAX_WALK_STEPS: i32 = 200;
const CARVE_RADIUS_H: i32 = 2;
const CARVE_RADIUS_V_LO: i32 = 1;
const CARVE_RADIUS_V_HI: i32 = 2;
/// S3 tuning: the §3.2 default 0.6 stands. 0.75 measured depth-8 columns at
/// 15.9% (< 16% shallow gate) on the owner window — a priority-1 conflict,
/// resolved by the §7.2 priority order (shallow wins), not by concession.
const SHALLOW_CARVER_FRACTION: f64 = 0.6;
const SHALLOW_START_DEPTH_LO: i32 = 3;
const SHALLOW_START_DEPTH_HI: i32 = 7;
const DEEP_START_DEPTH_LO: i32 = 6;
const DEEP_START_DEPTH_HI: i32 = 20;

fn cave_biome_index(biome: Biome) -> usize {
    match biome {
        Biome::Plains => 0,
        Biome::Forest => 1,
        Biome::Taiga => 2,
        Biome::Desert => 3,
        Biome::Mountains => 4,
    }
}

/// Region seed: a detail_hash-style mix of (world seed, region coords), so
/// every chunk enumerating the same region computes identical carvers.
fn cave_region_seed(seed: u32, rx: i32, rz: i32) -> u32 {
    let mut value =
        seed ^ (rx as u32).wrapping_mul(0x9e3779b9) ^ (rz as u32).wrapping_mul(0x85ebca6b);
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846ca68b);
    value ^ (value >> 16)
}

/// Seeded walk RNG (splitmix64): deterministic, no unseeded randomness in
/// world generation (TECHNICAL.md quality rules).
struct WalkRng(u64);

impl WalkRng {
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        (z ^ (z >> 31)) as u32
    }

    /// Uniform float in [0, 1).
    fn next_f64(&mut self) -> f64 {
        (self.next_u32() >> 8) as f64 / ((1u32 << 24) as f64)
    }

    /// Uniform integer in lo..=hi.
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        let span = (hi - lo + 1) as u32;
        lo + (self.next_u32() % span) as i32
    }
}

struct CarverWalk {
    x: i32,
    z: i32,
    y: f32,
    theta: f64,
    steps_left: i32,
    rng: WalkRng,
}

/// Everything a carver walk needs while carving one chunk.
struct CarveChunk<'a> {
    voxels: &'a mut ChunkVoxels,
    heights: &'a [i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
    origin_x: i32,
    origin_z: i32,
}

/// Deterministic carver count for one region (the pinned biome-density
/// conversion): floor(32 * m_bar) + a region-seeded coin for the fraction,
/// where m_bar aggregates the biome multipliers over deterministic sample
/// columns of the region. A pure function of (world seed, region coords) —
/// never of generation order or neighbour state; a per-carver keep/coin roll
/// cannot represent mountains 1.5x > 1, so the count is computed, not rolled.
fn region_carver_count(terrain: &Terrain, region_seed: u32, rx: i32, rz: i32) -> u32 {
    const SAMPLES: u32 = 16;
    let region_w = CAVE_REGION_CHUNKS * CHUNK_SIZE;
    let mut sum = 0.0f64;
    for s in 0..SAMPLES {
        let h = ore_mix(region_seed, s, 7777);
        let sx = rx * region_w + (h % region_w as u32) as i32;
        let sz = rz * region_w + ((h >> 8) % region_w as u32) as i32;
        let column = column_at(terrain, sx, sz);
        sum += BIOME_CAVE_DENSITY[cave_biome_index(column.biome)];
    }
    let scaled = CARVERS_PER_REGION * (sum / SAMPLES as f64);
    let base = scaled.floor() as u32;
    let frac = scaled - scaled.floor();
    let roll = (ore_mix(region_seed, 0, 9999) % 1000) as f64 / 1000.0;
    base + u32::from(roll < frac)
}

/// Carve every carver system whose 3x3-region envelope touches this chunk,
/// writing only cells inside this chunk's footprint. Envelope soundness:
/// regions are 256 blocks wide and a system's reach is <= MAX_WALK_STEPS =
/// 200 blocks (pinned step-budget invariants), so a carver starting >= 2
/// regions away cannot reach this chunk — the 3x3 envelope is exact. Two
/// chunks sharing a border compute the same walk from the same region seed,
/// so carving is seamless across borders (avoids beta's MC-7196 border bug).
fn carve_carvers(
    voxels: &mut ChunkVoxels,
    terrain: &Terrain,
    chunk_x: i32,
    chunk_z: i32,
    heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
) {
    let rx0 = chunk_x.div_euclid(CAVE_REGION_CHUNKS);
    let rz0 = chunk_z.div_euclid(CAVE_REGION_CHUNKS);
    let mut ctx = CarveChunk {
        voxels,
        heights,
        origin_x: chunk_x * CHUNK_SIZE,
        origin_z: chunk_z * CHUNK_SIZE,
    };
    for drx in -1..=1 {
        for drz in -1..=1 {
            let rx = rx0 + drx;
            let rz = rz0 + drz;
            let region_seed = cave_region_seed(terrain.seed(), rx, rz);
            let count = region_carver_count(terrain, region_seed, rx, rz);
            for slot in 0..count {
                run_carver_system(&mut ctx, terrain, region_seed, slot, rx, rz);
            }
        }
    }
}

/// One carver system: trunk walk + seeded branches under the pinned
/// system-cap semantics (MAX_WALK_STEPS total steps, one branch level,
/// children spawn no further branches). Carve order is immaterial (AIR
/// writes are idempotent); the walk sequence itself is deterministic.
fn run_carver_system(
    ctx: &mut CarveChunk,
    terrain: &Terrain,
    region_seed: u32,
    slot: u32,
    rx: i32,
    rz: i32,
) {
    let region_w = CAVE_REGION_CHUNKS * CHUNK_SIZE;
    let h = ore_mix(region_seed, slot, 1234);
    let sx = rx * region_w + (h % region_w as u32) as i32;
    let sz = rz * region_w + ((h >> 8) % region_w as u32) as i32;
    let mut rng = WalkRng(ore_mix(region_seed, slot.wrapping_add(1), 0x51ab) as u64);
    let shallow = rng.next_f64() < SHALLOW_CARVER_FRACTION;
    let start_depth = if shallow {
        rng.range(SHALLOW_START_DEPTH_LO, SHALLOW_START_DEPTH_HI)
    } else {
        rng.range(DEEP_START_DEPTH_LO, DEEP_START_DEPTH_HI)
    };
    let surface = terrain.height_at(sx, sz).clamp(WORLD_FLOOR, WORLD_CEIL - 1);
    let mut trunk = CarverWalk {
        x: sx,
        z: sz,
        y: surface as f32 - start_depth as f32,
        theta: rng.next_f64() * std::f64::consts::TAU,
        steps_left: rng.range(TRUNK_STEPS_LO, TRUNK_STEPS_HI),
        rng,
    };
    let mut steps_used = 0i32;
    let mut children: Vec<CarverWalk> = Vec::new();
    loop {
        while trunk.steps_left > 0 && steps_used < MAX_WALK_STEPS {
            advance(&mut trunk);
            steps_used += 1;
            let vr = CARVE_RADIUS_V_LO
                + i32::from(trunk.rng.next_f64() < 0.35) * (CARVE_RADIUS_V_HI - CARVE_RADIUS_V_LO);
            carve_at(ctx, trunk.x, trunk.y, trunk.z, vr);
            if steps_used < MAX_WALK_STEPS && trunk.rng.next_f64() < BRANCH_CHANCE_PER_STEP {
                let budget = trunk
                    .rng
                    .range(BRANCH_STEPS_LO, BRANCH_STEPS_HI)
                    .min(MAX_WALK_STEPS - steps_used);
                if budget > 0 {
                    let child_seed =
                        trunk.rng.next_u32() as u64 | ((trunk.rng.next_u32() as u64) << 32);
                    children.push(CarverWalk {
                        x: trunk.x,
                        z: trunk.z,
                        y: trunk.y,
                        theta: trunk.theta + (trunk.rng.next_f64() - 0.5) * std::f64::consts::PI,
                        steps_left: budget,
                        rng: WalkRng(child_seed),
                    });
                }
            }
        }
        if children.is_empty() {
            break;
        }
        for mut child in children.drain(..) {
            while child.steps_left > 0 && steps_used < MAX_WALK_STEPS {
                advance(&mut child);
                steps_used += 1;
                let vr = CARVE_RADIUS_V_LO
                    + i32::from(child.rng.next_f64() < 0.35)
                        * (CARVE_RADIUS_V_HI - CARVE_RADIUS_V_LO);
                carve_at(ctx, child.x, child.y, child.z, vr);
            }
        }
    }
}

/// One walk step: seeded heading wander, <= 1 block advance per horizontal
/// coordinate, <= 1 block vertical drift — the pinned envelope invariants.
/// Never wanders below the bedrock layer; the carve-time crust clamp keeps
/// every carved cell under its own column's height - 3.
fn advance(walk: &mut CarverWalk) {
    walk.theta += (walk.rng.next_f64() - 0.5) * 1.2;
    walk.x += walk.theta.cos().round() as i32;
    walk.z += walk.theta.sin().round() as i32;
    let drift = walk.rng.next_f64();
    walk.y += if drift < 0.33 {
        -1.0
    } else if drift < 0.66 {
        0.0
    } else {
        1.0
    };
    walk.y = walk.y.max((WORLD_FLOOR + 2) as f32);
}

/// Carve the flattened spheroid (horizontal radius 2, vertical radius
/// CARVE_RADIUS_V_LO..=CARVE_RADIUS_V_HI) at a walk position, clipped to
/// this chunk's footprint, above the bedrock floor, and below each column's
/// crust (height - 3 — the ceiling holds at all times during the carve
/// pass, S2 sealed state and S3 alike).
fn carve_at(ctx: &mut CarveChunk, wx: i32, wy: f32, wz: i32, vr: i32) {
    let y = wy.round() as i32;
    let lx0 = (wx - CARVE_RADIUS_H - ctx.origin_x).max(0);
    let lx1 = (wx + CARVE_RADIUS_H - ctx.origin_x).min(CHUNK_SIZE - 1);
    let lz0 = (wz - CARVE_RADIUS_H - ctx.origin_z).max(0);
    let lz1 = (wz + CARVE_RADIUS_H - ctx.origin_z).min(CHUNK_SIZE - 1);
    if lx0 > lx1 || lz0 > lz1 {
        return;
    }
    let rh2 = (CARVE_RADIUS_H * CARVE_RADIUS_H) as f64;
    let rv2 = (vr * vr) as f64;
    for lx in lx0..=lx1 {
        let dx = ctx.origin_x + lx - wx;
        for lz in lz0..=lz1 {
            let dz = ctx.origin_z + lz - wz;
            let horiz = (dx * dx + dz * dz) as f64;
            if horiz > rh2 {
                continue;
            }
            let height = ctx.heights[(lx * CHUNK_SIZE + lz) as usize];
            let crust = (height - 3).min(WORLD_CEIL - 1);
            let dy_lo = (-vr).max(WORLD_FLOOR + 1 - y);
            let dy_hi = vr.min(crust - y);
            for dy in dy_lo..=dy_hi {
                if horiz / rh2 + (dy * dy) as f64 / rv2 > 1.0 {
                    continue;
                }
                let cell_y = y + dy;
                if ctx.voxels.get(lx, cell_y, lz) != AIR {
                    ctx.voxels.set(lx, cell_y, lz, AIR);
                }
            }
        }
    }
}

// --- Cave-system S3: the entrance pass (§3.3, rewritten by critic round 1) ---
//
// One deterministic, two-phase, PURE function of the chunk's post-carve
// snapshot and the pinned scan order — never of generation order or neighbour
// state. Carving itself never breaches the surface (the ceiling stays
// height - 3 at all times); shallow-starting carvers supply the candidate
// mass, and this pass is the ONLY mechanism that makes openings, so the cap
// applies uniformly. Greedy thinning is scan-order sensitive in general —
// that is intended: the contract is determinism, not scan-order invariance
// (spec §7.3 purity = same-seed determinism + chunk-order independence;
// scan-reversal is an optional report, never a gate).

/// Candidate depth: a column is an entrance candidate when it has >= 1 carved
/// cell at depth <= CAVE_BREACH_DEPTH. S3 tuning: the §3.2 default 6 measured
/// reachability 13.64% (< 15% gate) on the owner window; raised to 8, then 12
/// (13.83% — still under the gate; the concession was itemized, DECISIONS #31).
/// Re-tune (DECISIONS #31 amendment, #32): 12 → 20 — the implementation critic
/// measured the untried §3.3 rungs (16: 13.91%, 20: 18.88%, 24: 19.10% owner-
/// window surface reachability); 20 meets the ≥ 15% gate with margin, is the
/// minimal deviation from the S3 value, and improves entrance quality (mean
/// connected component 28,390 → 33,947 cells; entrances into ≥ 100-cell
/// comps 94.0% → 95.4%). Shallow-starting carvers supply the candidate mass;
/// carving itself never breaches (ceiling stays height - 3).
const CAVE_BREACH_DEPTH: i32 = 20;
/// Thinning knob (§3.2/§3.3): a kept candidate blocks every column within
/// Chebyshev radius ENTRANCE_MIN_SPACING. The probe is the arbiter of the
/// resulting density against the §7.2 two-sided band; the §3.2 default 6
/// stands (T=5 measured: reachability unchanged at 13.66%, density 0.605% —
/// extra entrances land in already-connected components; see spec change log).
pub(crate) const ENTRANCE_MIN_SPACING: i32 = 6;

fn entrance_pass(voxels: &mut ChunkVoxels, heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize]) {
    // Phase 1 — candidate set (read-only snapshot scan). Pinned scan order:
    // row-major, x outer then z inner (the heights-array order). A column is
    // a candidate iff it has a carved cell at depth <= CAVE_BREACH_DEPTH; the
    // shallowest carved cell (highest AIR in the candidate band) is what the
    // opening connects down into.
    let mut candidates: Vec<(i32, i32, i32)> = Vec::new();
    for x in 0..CHUNK_SIZE {
        for z in 0..CHUNK_SIZE {
            let height = heights[(x * CHUNK_SIZE + z) as usize];
            let crust = (height - 3).min(WORLD_CEIL - 1);
            let breach_lo = (height - CAVE_BREACH_DEPTH).max(WORLD_FLOOR + 1);
            if breach_lo > crust {
                continue;
            }
            let mut shallowest = None;
            for y in (breach_lo..=crust).rev() {
                if voxels.get(x, y, z) == AIR {
                    shallowest = Some(y);
                    break;
                }
            }
            if let Some(y) = shallowest {
                candidates.push((x, z, y));
            }
        }
    }

    // Phase 2 — thin over the pinned scan order (the predicate reads only the
    // kept list, never voxels, so applying inline is identical to applying
    // after; the result is a pure function of the snapshot + scan order).
    // Phase 3 — apply (own footprint only): clear each kept column from its
    // shallowest carved cell up to and INCLUDING the surface block (y ==
    // height). Never above height: the opening replaces the surface block,
    // it never sits above it.
    let mut kept: Vec<(i32, i32, i32)> = Vec::new();
    for (x, z, shallowest) in candidates {
        let isolated = kept
            .iter()
            .all(|&(kx, kz, _)| (x - kx).abs().max((z - kz).abs()) > ENTRANCE_MIN_SPACING);
        if !isolated {
            continue;
        }
        kept.push((x, z, shallowest));
        let height = heights[(x * CHUNK_SIZE + z) as usize];
        for y in shallowest..=height {
            if voxels.get(x, y, z) != AIR {
                voxels.set(x, y, z, AIR);
            }
        }
    }
}

// --- Cave-system S5: ravines (§3.2/§8 S5) — rare post-1.8 surface cuts,
// owner-gated at playtest. Default chance 25% per 8x8-chunk region
// (512x512 blocks, independent of CAVE_REGION_CHUNKS); setting
// RAVINE_CHANCE to 0 turns ravines off (code stays, gated) — the owner may
// accept or reject either way, with a DECISIONS entry recorded either way.
//
// Mechanism (deterministic, pure): each chunk enumerates its OWN 8x8-region
// ravine roll (region-seeded hash). If the region rolls a ravine, a seeded
// land start walks a curved path (<= 1 block per step per coordinate — the
// same envelope invariant as the carvers), carving a width x width vertical
// cut from each column's surface down to depth. The cut intersects cave air
// along its length, so the ravine bottom connects to (or seeds) the cave
// network. The path is clipped to the region boundary and stops at ocean
// columns: no ravine in ocean columns. All chunks of a region compute the
// IDENTICAL path from the region seed, so carving is seamless within the
// region; neighbouring regions enumerate their own roll (a ravine never
// crosses a region border), so per-chunk evaluation stays pure and
// order-independent (TECHNICAL.md determinism rule).

const RAVINE_REGION_CHUNKS: i32 = 8;
/// Per 8x8-chunk region (§3.2, owner-tunable; 0 = ravines off).
const RAVINE_CHANCE: f64 = 0.25;
const RAVINE_WIDTH_LO: i32 = 5;
const RAVINE_WIDTH_HI: i32 = 15;
const RAVINE_DEPTH_LO: i32 = 40;
const RAVINE_DEPTH_HI: i32 = 80;
/// Path length is free (§3.2 pins width/depth/chance, not length) — the
/// chosen values are recorded in the spec change log.
const RAVINE_PATH_STEPS_LO: i32 = 60;
const RAVINE_PATH_STEPS_HI: i32 = 140;
/// Bounded search for a land start (an ocean start means no ravine this region).
const RAVINE_START_TRIES: u32 = 64;

/// One region's ravine: path columns + carved width/depth. A pure function
/// of (world seed, region coords) — never of generation order.
struct RavinePlan {
    path: Vec<(i32, i32)>,
    width: i32,
    depth: i32,
}

/// Region seed for the ravine roll — a different mix from cave_region_seed
/// so the two feature rolls do not correlate.
fn ravine_region_seed(seed: u32, rx: i32, rz: i32) -> u32 {
    let mut value =
        seed ^ (rx as u32).wrapping_mul(0x9e3779b1) ^ (rz as u32).wrapping_mul(0x85ebca77);
    value ^= value >> 17;
    value = value.wrapping_mul(0xc2b2ae35);
    value ^= value >> 13;
    value = value.wrapping_mul(0x27d4eb2f);
    value ^ (value >> 16)
}

fn ravine_plan(terrain: &Terrain, rx: i32, rz: i32) -> Option<RavinePlan> {
    let region_seed = ravine_region_seed(terrain.seed(), rx, rz);
    let roll = (ore_mix(region_seed, 0, 4242) % 1000) as f64 / 1000.0;
    if roll >= RAVINE_CHANCE {
        return None;
    }
    let region_w = RAVINE_REGION_CHUNKS * CHUNK_SIZE;
    let region_x0 = rx * region_w;
    let region_z0 = rz * region_w;
    // Seeded land start (bounded tries).
    let mut start = None;
    for try_index in 0..RAVINE_START_TRIES {
        let h = ore_mix(region_seed, 1 + try_index, 909);
        let sx = region_x0 + (h % region_w as u32) as i32;
        let sz = region_z0 + ((h >> 8) % region_w as u32) as i32;
        if terrain.height_at(sx, sz) >= SEA_LEVEL {
            start = Some((sx, sz));
            break;
        }
    }
    let (mut x, mut z) = start?;
    let mut rng = WalkRng(ore_mix(region_seed, 2, 0x51ab) as u64);
    let width = rng.range(RAVINE_WIDTH_LO, RAVINE_WIDTH_HI);
    let depth = rng.range(RAVINE_DEPTH_LO, RAVINE_DEPTH_HI);
    let steps = rng.range(RAVINE_PATH_STEPS_LO, RAVINE_PATH_STEPS_HI);
    let mut theta = rng.next_f64() * std::f64::consts::TAU;
    let mut path: Vec<(i32, i32)> = Vec::new();
    for _ in 0..steps {
        if terrain.height_at(x, z) < SEA_LEVEL {
            break; // no ravine in ocean columns
        }
        if x < region_x0 || x >= region_x0 + region_w || z < region_z0 || z >= region_z0 + region_w
        {
            break; // confined to the region
        }
        path.push((x, z));
        theta += (rng.next_f64() - 0.5) * 0.9;
        x += theta.cos().round() as i32;
        z += theta.sin().round() as i32;
    }
    if path.is_empty() {
        return None;
    }
    Some(RavinePlan { path, width, depth })
}

fn ravine_pass(
    voxels: &mut ChunkVoxels,
    terrain: &Terrain,
    chunk_x: i32,
    chunk_z: i32,
    heights: &[i32; (CHUNK_SIZE * CHUNK_SIZE) as usize],
) {
    let rx = chunk_x.div_euclid(RAVINE_REGION_CHUNKS);
    let rz = chunk_z.div_euclid(RAVINE_REGION_CHUNKS);
    let Some(plan) = ravine_plan(terrain, rx, rz) else {
        return;
    };
    let origin_x = chunk_x * CHUNK_SIZE;
    let origin_z = chunk_z * CHUNK_SIZE;
    let half = plan.width / 2;
    for &(px, pz) in &plan.path {
        // Carve the width x width vertical cut at this path column, clipped
        // to this chunk's footprint (every chunk of the region carves only
        // its own cells — all compute the identical path, so borders are
        // seamless). Each footprint column is cut from its own surface
        // (y == height) down to height - depth: never above the surface,
        // never into the bedrock floor layer.
        let lx0 = (px - half - origin_x).max(0);
        let lx1 = (px + half - origin_x).min(CHUNK_SIZE - 1);
        let lz0 = (pz - half - origin_z).max(0);
        let lz1 = (pz + half - origin_z).min(CHUNK_SIZE - 1);
        for lx in lx0..=lx1 {
            for lz in lz0..=lz1 {
                let col_height = heights[(lx * CHUNK_SIZE + lz) as usize];
                if col_height < SEA_LEVEL {
                    continue;
                }
                let bottom = (col_height - plan.depth).max(WORLD_FLOOR + 1);
                for y in bottom..=col_height {
                    if voxels.get(lx, y, lz) != AIR {
                        voxels.set(lx, y, lz, AIR);
                    }
                }
            }
        }
    }
}

/// Cave-system S5 test seams (§8 S5 acceptance (c)): regenerate a chunk's
/// post-carve state (fill_column + carve_caves — the state before the
/// ravine/entrance passes) and recompute a region's ravine plan. Pure; used
/// by tests to distinguish ravine-carved cells from pre-existing cave air
/// and to find ravine regions without generating whole windows.
#[cfg(test)]
pub mod ravine_test_seams {
    use super::*;

    pub fn carve_snapshot(terrain: &Terrain, chunk_x: i32, chunk_z: i32) -> ChunkVoxels {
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
        carve_caves(&mut voxels, terrain, chunk_x, chunk_z, &heights);
        voxels
    }

    /// A region's ravine plan: (path columns, width, depth).
    pub type RegionRavinePlan = (Vec<(i32, i32)>, i32, i32);

    pub fn region_ravine_plan(terrain: &Terrain, rx: i32, rz: i32) -> Option<RegionRavinePlan> {
        ravine_plan(terrain, rx, rz).map(|plan| (plan.path, plan.width, plan.depth))
    }
}

#[allow(clippy::too_many_arguments)] // signature refactor tracked: BUGS.md BUG-017
fn trilinear(
    c000: f64,
    c100: f64,
    c010: f64,
    c110: f64,
    c001: f64,
    c101: f64,
    c011: f64,
    c111: f64,
    fx: f64,
    fy: f64,
    fz: f64,
) -> f64 {
    let x0 = c000 + (c100 - c000) * fx;
    let x1 = c010 + (c110 - c010) * fx;
    let x2 = c001 + (c101 - c001) * fx;
    let x3 = c011 + (c111 - c011) * fx;
    let y0 = x0 + (x1 - x0) * fy;
    let y1 = x2 + (x3 - x2) * fy;
    y0 + (y1 - y0) * fz
}

/// Depth bands and blob statistics per ore: (material, band_lo, band_hi,
/// blobs, blob_span, radius, radius_span). Bands follow GEN_NOTES §6 mapped
/// to our Y range with SEA_LEVEL = 0.
const ORE_TABLE: [(u8, i32, i32, u32, u32, u32, u32); 5] = [
    (Material::CoalOre as u8, -128, SEA_LEVEL + 24, 8, 7, 3, 3),
    (Material::IronOre as u8, -128, SEA_LEVEL, 5, 5, 2, 3),
    (Material::GoldOre as u8, -128, SEA_LEVEL - 24, 2, 4, 2, 2),
    (Material::LapisOre as u8, -128, SEA_LEVEL - 48, 1, 4, 1, 3),
    (
        Material::DiamondOre as u8,
        -128,
        SEA_LEVEL - 112,
        1,
        4,
        1,
        2,
    ),
];

fn ore_mix(base: u32, ore: u32, blob: u32) -> u32 {
    let mut z = base.wrapping_mul(0x9E3779B1)
        ^ ore.wrapping_mul(0x85EBCA6B)
        ^ blob.wrapping_mul(0xC2B2AE35);
    z ^= z >> 15;
    z = z.wrapping_mul(0x2545F491);
    z ^= z >> 13;
    z
}

/// Depth-banded ore veins: deterministic hash-driven blobs replacing stone.
fn place_ores(voxels: &mut ChunkVoxels, terrain: &Terrain, chunk_x: i32, chunk_z: i32) {
    let base = terrain.detail_hash(chunk_x, chunk_z);
    for (
        ore_index,
        &(material, band_lo, band_hi, blob_base, blob_span, radius_base, radius_span),
    ) in ORE_TABLE.iter().enumerate()
    {
        let blob_count = blob_base + ore_mix(base, ore_index as u32, 999) % blob_span;
        for blob in 0..blob_count {
            let h = ore_mix(base, ore_index as u32, blob);
            let lx = (h % CHUNK_SIZE as u32) as i32;
            let lz = ((h >> 8) % CHUNK_SIZE as u32) as i32;
            let span = (band_hi - band_lo + 1) as u32;
            let y = band_lo + ((h >> 16) % span) as i32;
            let radius = radius_base + ore_mix(base, ore_index as u32, blob + 500) % radius_span;
            place_blob(voxels, lx, y, lz, radius as i32, material, band_lo, band_hi);
        }
    }
}

#[allow(clippy::too_many_arguments)] // signature refactor tracked: BUGS.md BUG-017
fn place_blob(
    voxels: &mut ChunkVoxels,
    lx: i32,
    y: i32,
    lz: i32,
    radius: i32,
    material: u8,
    band_lo: i32,
    band_hi: i32,
) {
    let reach = radius as f32;
    for dy in -radius..=radius {
        let vy = y + dy;
        if vy < band_lo || vy > band_hi {
            continue;
        }
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                if (dx * dx + dy * dy + dz * dz) as f32 > reach * reach {
                    continue;
                }
                let current = voxels.get(lx + dx, vy, lz + dz);
                if current == Material::Stone as u8 || current == Material::Andesite as u8 {
                    voxels.set(lx + dx, vy, lz + dz, material);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ravine_footprint_does_not_cut_submerged_columns() {
        let terrain = Terrain::with_seed(2644525440);
        let (rx, rz) = (5, 0);
        let plan = ravine_plan(&terrain, rx, rz).expect("fixture has a ravine");
        let (px, pz) = plan.path[0];
        let (cx, cz) = (px.div_euclid(CHUNK_SIZE), pz.div_euclid(CHUNK_SIZE));
        let x = px.rem_euclid(CHUNK_SIZE);
        let z = pz.rem_euclid(CHUNK_SIZE);
        let neighboring_x = if x + 1 < CHUNK_SIZE { x + 1 } else { x - 1 };
        let sea_floor = SEA_LEVEL - 1;
        let mut heights = [sea_floor; (CHUNK_SIZE * CHUNK_SIZE) as usize];
        heights[(x * CHUNK_SIZE + z) as usize] = SEA_LEVEL;
        let mut voxels = ChunkVoxels::new();
        voxels.set(x, SEA_LEVEL, z, Material::Stone as u8);
        voxels.set(neighboring_x, sea_floor, z, Material::Sand as u8);

        ravine_pass(&mut voxels, &terrain, cx, cz, &heights);

        assert_eq!(voxels.get(x, SEA_LEVEL, z), AIR);
        assert_eq!(
            voxels.get(neighboring_x, sea_floor, z),
            Material::Sand as u8
        );
    }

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
    fn torch_bookkeeping_stays_bounded_across_place_break_cycles() {
        let mut voxels = ChunkVoxels::new();
        // 100 place/break cycles at the same position — the pattern edit
        // replay and impatient players produce (N7): the list must not grow.
        for _ in 0..100 {
            voxels.set(10, 10, 10, Material::Torch as u8);
            voxels.set(10, 10, 10, AIR);
        }
        assert!(
            voxels.torches().is_empty(),
            "the final break removed the entry"
        );

        // Placing twice at the same position records exactly one entry.
        voxels.set(10, 10, 10, Material::Torch as u8);
        voxels.set(10, 10, 10, Material::Torch as u8);
        assert_eq!(voxels.torches().len(), 1);

        // Replacing a torch with another material removes its entry.
        voxels.set(10, 10, 10, Material::Stone as u8);
        assert!(voxels.torches().is_empty());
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
                    (WORLD_FLOOR..WORLD_CEIL).contains(&h),
                    "height {h} at ({x}, {z}) outside voxel world"
                );
            }
        }
    }
}

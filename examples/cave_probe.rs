//! Headless cave diagnostic probe (design/spec verification tool).
//! Adopted as a permanent instrument by docs/design/cave-system.md S0/S1.
//! Usage:
//!   cargo run --release --example cave_probe -- SEED CX0 CZ0 CX1 CZ1 \
//!       [--shaft X0 X1 Z0 Z1 Y0 Y1] [--slice-z Z] [--slice-y Y] \
//!       [--mesh-stats] [--gate-entrances] [--gate-seamless]
//! Window = chunks (CX0,CZ0)..=(CX1,CZ1) inclusive.
//!
//! Default mode is report-only (exit 0) — it prints every metric at every
//! step, including the §7.2 targets with PASS/FAIL annotations, so tuning
//! steps never over-claim. The gate flags fail loudly (exit 1) with the
//! measured numbers, per the S3/S2 acceptance pins:
//!   --gate-entrances  two-sided entrance band (§3.3/§7.2): density cap
//!                     <= 1 opening per 64 columns AND floor >= 1 opening in
//!                     >= 60% of the window's 4x4-chunk region tiles. Fails
//!                     on BOTH sides: undershoot (sealed again) and overshoot
//!                     (Swiss-cheese surface).
//!   --gate-reachability  surface-definition cave cells reachable from open
//!                     sky >= 15% (S3 gate, §7.2/§8). RESTORED as a real gate
//!                     after the DECISIONS #31 concession was rescinded at
//!                     breach 20 (owner window 18.88% surface def.); a real
//!                     gate is never downgraded to report-only again.
//!   --ravines N         S5 ravine sampling: sample N 8x8-chunk regions
//!                     (deterministic offsets from the world origin), detect
//!                     ravine cuts (wide contiguous surface breaches), and
//!                     gate (a) >= 1 region contains a ravine and (b) the
//!                     fraction of regions with a ravine <= 50% (overshoot
//!                     guard). At the 25% default chance the (a) miss
//!                     probability is ~0.75^N (~1e-4 at N=32) and the (b)
//!                     overshoot probability is < 0.5% — de-flaked per §8 S5.
//!   --gate-seamless   cave-level (below-crust) air pairs across every
//!                     internal chunk border are contiguous — the S2
//!                     seamlessness acceptance side (order-independence is
//!                     proven by `generation_order_does_not_change_voxels`).
//!
//! Cave-cell definitions (S1 dual-definition pin, §7.3 caveat): every metric
//! is reported under both the crust-bound definition (y <= height - 3, the
//! pre-S3 meaning) and the surface definition (y <= height, the post-S3
//! meaning once entrance openings exist), so pre/post baselines stay
//! comparable. Pre-S3 the two are identical; post-S3 the surface numbers
//! include entrance shafts.

#[allow(dead_code)]
#[path = "../src/terrain.rs"]
mod terrain;

use noise::NoiseFn;
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use terrain::map::{column_at, Biome};
use terrain::material::Material;
use terrain::voxel_mesh::build_chunk_mesh;
use terrain::voxels::{ChunkVoxels, WORLD_CEIL, WORLD_FLOOR, WORLD_HEIGHT};
use terrain::{Terrain, CHUNK_SIZE, SEA_LEVEL};

const S_SOLID: u8 = 0;
const S_AIR: u8 = 1;
const S_WATER: u8 = 2;

const CAVERN_THRESHOLD: f64 = 0.53;
// Legacy diagnostic threshold: the tunnel band was removed from generation
// by cave-system S2. The noise fn is kept in src/terrain.rs only so this
// probe can still attribute cells against the pre-redesign baseline. Not a
// generation constant.
const TUNNEL_THRESHOLD: f64 = 0.014;

// Entrance-band constants (docs/design/cave-system.md §3.2/§3.3). The probe
// measures; the generation constants live in src/terrain/voxels.rs.
const ENTRANCE_REGION_CHUNKS: i32 = 4;
const ENTRANCE_CAP_COLUMNS: usize = 64;
const ENTRANCE_FLOOR_FRACTION: f64 = 0.60;

// §7.2 acceptance targets (report-only annotations by default; the entrance
// band is gated via --gate-entrances and reachability via --gate-reachability
// — restored as a real gate, DECISIONS #31 amendment).
const TARGET_REACHABILITY_PCT: f64 = 15.0;
const TARGET_POCKET_FRACTION_PCT: f64 = 5.0;
const TARGET_SHALLOW8_PCT: f64 = 16.0;
const DESIGN_POROSITY_BAND: (f64, f64) = (4.0, 8.0);

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

/// Cave-cell definition (§7.3 caveat): Crust = the pre-S3 crust-bound
/// meaning (y <= height - 3); Surface = the post-S3 meaning (y <= the
/// column's noise height, entrance openings included).
#[derive(Clone, Copy, PartialEq, Eq)]
enum CaveDef {
    Crust,
    Surface,
}

impl CaveDef {
    fn name(self) -> &'static str {
        match self {
            CaveDef::Crust => "crust-bound (y <= height-3)",
            CaveDef::Surface => "surface (y <= height)",
        }
    }

    /// Highest y that counts as cave air for this definition in column c.
    fn limit(&self, region: &Region, c: usize) -> i32 {
        match self {
            CaveDef::Crust => region.crusts[c],
            CaveDef::Surface => region.heights[c],
        }
    }
}

struct Region {
    wx0: i32,
    wz0: i32,
    w: usize,
    d: usize,
    h: usize,
    grid: Vec<u8>,
    heights: Vec<i32>,
    crusts: Vec<i32>,
    biomes: Vec<Biome>,
    tops: Vec<i32>,
    visited: Vec<u8>,
}

impl Region {
    fn idx(&self, wx: i32, wy: i32, wz: i32) -> usize {
        ((wx - self.wx0) as usize * self.d + (wz - self.wz0) as usize) * self.h
            + (wy - WORLD_FLOOR) as usize
    }
    fn col(&self, wx: i32, wz: i32) -> usize {
        (wx - self.wx0) as usize * self.d + (wz - self.wz0) as usize
    }
    fn in_window(&self, wx: i32, wz: i32) -> bool {
        wx >= self.wx0
            && wx < self.wx0 + self.w as i32
            && wz >= self.wz0
            && wz < self.wz0 + self.d as i32
    }
    /// Decode a flat grid index back to world coords.
    fn decode(&self, id: usize) -> (i32, i32, i32) {
        let wy = WORLD_FLOOR + (id % self.h) as i32;
        let rest = id / self.h;
        let wz = self.wz0 + (rest % self.d) as i32;
        let wx = self.wx0 + (rest / self.d) as i32;
        (wx, wy, wz)
    }
    fn in_bounds(&self, wx: i32, wy: i32, wz: i32) -> bool {
        self.in_window(wx, wz) && (WORLD_FLOOR..WORLD_CEIL).contains(&wy)
    }
}

fn biome_index(b: Biome) -> usize {
    match b {
        Biome::Plains => 0,
        Biome::Forest => 1,
        Biome::Taiga => 2,
        Biome::Desert => 3,
        Biome::Mountains => 4,
    }
}

fn biome_name(b: usize) -> &'static str {
    ["plains", "forest", "taiga", "desert", "mountains"][b]
}

fn depth_bucket(depth: i32) -> usize {
    if depth <= 15 {
        0
    } else if depth <= 40 {
        1
    } else if depth <= 80 {
        2
    } else if depth <= 140 {
        3
    } else {
        4
    }
}

fn top_of(chunks: &HashMap<(i32, i32), ChunkVoxels>, terrain: &Terrain, wx: i32, wz: i32) -> i32 {
    let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
    match chunks.get(&(cx, cz)) {
        Some(v) => v.top(wx.rem_euclid(CHUNK_SIZE), wz.rem_euclid(CHUNK_SIZE)),
        None => terrain.height_at(wx, wz),
    }
}

fn chunk_at(chunks: &HashMap<(i32, i32), ChunkVoxels>, wx: i32, wy: i32, wz: i32) -> u8 {
    let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
    match chunks.get(&(cx, cz)) {
        Some(v) => v.get(wx.rem_euclid(CHUNK_SIZE), wy, wz.rem_euclid(CHUNK_SIZE)),
        None => u8::MAX,
    }
}

fn cave_cell(region: &Region, wx: i32, wy: i32, wz: i32) -> bool {
    let c = region.col(wx, wz);
    wy >= WORLD_FLOOR && wy <= region.crusts[c] && region.grid[region.idx(wx, wy, wz)] == S_AIR
}

/// Flood-fill result for one cave-cell definition. `comp_of` maps every grid
/// cell to its component index (-1 when the cell is not cave air);
/// `comp_min_y` is the deepest (lowest) Y per component — the entrance-to-
/// network quality report (§7.1) reads both.
struct Conn {
    sizes: Vec<usize>,
    seeds: Vec<usize>,
    truncated_count: usize,
    truncated_cells: usize,
    pocket_cells: usize,
    hist: [usize; 6],
    comp_of: Vec<i32>,
    comp_min_y: Vec<i32>,
}

/// 6-connected components of cave air under `def`, over the window bounded by
/// (wx0, wz0)..=(wx_end, wz_end). Components touching the window edge are
/// reported as truncated (connectivity inside the window is a lower bound).
fn flood_components(
    region: &mut Region,
    def: CaveDef,
    wx0: i32,
    wz0: i32,
    wx_end: i32,
    wz_end: i32,
) -> Conn {
    let (w, d, h) = (region.w, region.d, region.h);
    region.visited = vec![0; w * d * h];
    let mut comp_of: Vec<i32> = vec![-1; w * d * h];
    let mut comp_sizes: Vec<usize> = Vec::new();
    let mut comp_seeds: Vec<usize> = Vec::new();
    let mut comp_min_y: Vec<i32> = Vec::new();
    let mut truncated: Vec<bool> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let c = region.col(wx, wz);
            let limit = def.limit(region, c);
            for wy in (WORLD_FLOOR + 1)..=limit {
                if wy > region.heights[c] {
                    break;
                }
                let id = region.idx(wx, wy, wz);
                if region.grid[id] != S_AIR || region.visited[id] != 0 {
                    continue;
                }
                let comp = comp_sizes.len();
                comp_sizes.push(0);
                comp_seeds.push(id);
                comp_min_y.push(WORLD_CEIL);
                truncated.push(false);
                region.visited[id] = 1;
                comp_of[id] = comp as i32;
                queue.clear();
                queue.push_back(id);
                let mut size = 0usize;
                while let Some(cur) = queue.pop_front() {
                    size += 1;
                    let (px, py, pz) = region.decode(cur);
                    comp_min_y[comp] = comp_min_y[comp].min(py);
                    if px == wx0 || px == wx_end || pz == wz0 || pz == wz_end {
                        truncated[comp] = true;
                    }
                    for &(dx, dy, dz) in &NEIGHBORS {
                        let nx = px + dx;
                        let ny = py + dy;
                        let nz = pz + dz;
                        if !region.in_window(nx, nz) {
                            continue;
                        }
                        let nc = region.col(nx, nz);
                        if ny <= WORLD_FLOOR || ny > def.limit(region, nc) {
                            continue;
                        }
                        let nid = region.idx(nx, ny, nz);
                        if region.grid[nid] == S_AIR && region.visited[nid] == 0 {
                            region.visited[nid] = 1;
                            comp_of[nid] = comp as i32;
                            queue.push_back(nid);
                        }
                    }
                }
                comp_sizes[comp] = size;
            }
        }
    }
    let mut hist = [0usize; 6];
    let mut pocket_cells = 0usize;
    for &s in &comp_sizes {
        let bucket = if s == 1 {
            0
        } else if s < 10 {
            1
        } else if s < 100 {
            2
        } else if s < 1_000 {
            3
        } else if s < 10_000 {
            4
        } else {
            5
        };
        hist[bucket] += s;
        if s < 100 {
            pocket_cells += s;
        }
    }
    let truncated_count = truncated.iter().filter(|&&t| t).count();
    let truncated_cells: usize = comp_sizes
        .iter()
        .zip(truncated.iter())
        .filter(|(_, &t)| t)
        .map(|(&s, _)| s)
        .sum();
    Conn {
        sizes: comp_sizes,
        seeds: comp_seeds,
        truncated_count,
        truncated_cells,
        pocket_cells,
        hist,
        comp_of,
        comp_min_y,
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        eprintln!(
            "usage: cave_probe SEED CX0 CZ0 CX1 CZ1 [--shaft X0 X1 Z0 Z1 Y0 Y1] [--slice-z Z] [--slice-y Y] [--mesh-stats] [--gate-entrances] [--gate-seamless] [--gate-reachability] [--ravines N]"
        );
        std::process::exit(2);
    }
    let seed: u32 = args[1].parse().unwrap();
    let cx0: i32 = args[2].parse().unwrap();
    let cz0: i32 = args[3].parse().unwrap();
    let cx1: i32 = args[4].parse().unwrap();
    let cz1: i32 = args[5].parse().unwrap();

    let mut shaft: Option<(i32, i32, i32, i32, i32, i32)> = None;
    let mut slice_z: Option<i32> = None;
    let mut slice_y: Option<i32> = None;
    let mut mesh_stats = false;
    let mut gate_entrances = false;
    let mut gate_seamless = false;
    let mut gate_reachability = false;
    let mut ravines_n: usize = 0;
    let mut i = 6;
    while i < args.len() {
        match args[i].as_str() {
            "--shaft" => {
                shaft = Some((
                    args[i + 1].parse().unwrap(),
                    args[i + 2].parse().unwrap(),
                    args[i + 3].parse().unwrap(),
                    args[i + 4].parse().unwrap(),
                    args[i + 5].parse().unwrap(),
                    args[i + 6].parse().unwrap(),
                ));
                i += 7;
            }
            "--slice-z" => {
                slice_z = Some(args[i + 1].parse().unwrap());
                i += 2;
            }
            "--slice-y" => {
                slice_y = Some(args[i + 1].parse().unwrap());
                i += 2;
            }
            "--mesh-stats" => {
                mesh_stats = true;
                i += 1;
            }
            "--gate-entrances" => {
                gate_entrances = true;
                i += 1;
            }
            "--gate-seamless" => {
                gate_seamless = true;
                i += 1;
            }
            "--gate-reachability" => {
                gate_reachability = true;
                i += 1;
            }
            "--ravines" => {
                ravines_n = args[i + 1].parse().unwrap();
                i += 2;
            }
            other => {
                eprintln!("unknown arg {other}");
                std::process::exit(2);
            }
        }
    }

    let mut terrain = Terrain::with_seed(seed);
    // Legacy tunnel-band noise (removed from generation by cave-system S2).
    // Sampled here with the same seed derivation and coordinates the
    // pre-redesign generator used, so baseline attribution stays comparable;
    // src/terrain.rs no longer carries the fn (it is dead crate-side).
    let legacy_cave_noise = noise::Perlin::new(seed.wrapping_add(12345));
    let tunnel_noise_at = |wx: i32, wy: i32, wz: i32| -> f64 {
        legacy_cave_noise.get([
            wx as f64 / 65.0 + 311.0,
            wy as f64 / 45.0 - 173.0,
            wz as f64 / 65.0 + 97.0,
        ])
    };
    let mut chunks: HashMap<(i32, i32), ChunkVoxels> = HashMap::new();
    let gen_start = Instant::now();
    for cx in cx0..=cx1 {
        for cz in cz0..=cz1 {
            chunks.insert((cx, cz), terrain.chunk_voxels(cx, cz).clone());
        }
    }
    let gen_ms = gen_start.elapsed().as_secs_f64() * 1000.0;
    let chunk_count = chunks.len();

    let wx0 = cx0 * CHUNK_SIZE;
    let wz0 = cz0 * CHUNK_SIZE;
    let w = ((cx1 - cx0 + 1) * CHUNK_SIZE) as usize;
    let d = ((cz1 - cz0 + 1) * CHUNK_SIZE) as usize;
    let h = WORLD_HEIGHT as usize;
    let wx_end = wx0 + w as i32 - 1;
    let wz_end = wz0 + d as i32 - 1;
    let mut region = Region {
        wx0,
        wz0,
        w,
        d,
        h,
        grid: vec![S_SOLID; w * d * h],
        heights: vec![0; w * d],
        crusts: vec![0; w * d],
        biomes: vec![Biome::Plains; w * d],
        tops: vec![0; w * d],
        visited: vec![0; w * d * h],
    };

    // Fill grid + column metadata.
    for &(cx, cz) in chunks.keys() {
        let voxels = &chunks[&(cx, cz)];
        let ox = cx * CHUNK_SIZE;
        let oz = cz * CHUNK_SIZE;
        for lx in 0..CHUNK_SIZE {
            for lz in 0..CHUNK_SIZE {
                let wx = ox + lx;
                let wz = oz + lz;
                let column = column_at(&terrain, wx, wz);
                let height = column.height.clamp(WORLD_FLOOR, WORLD_CEIL - 1);
                let c = region.col(wx, wz);
                region.heights[c] = height;
                region.crusts[c] = (height - 3).min(WORLD_CEIL - 1);
                region.biomes[c] = column.biome;
                region.tops[c] = voxels.top(lx, lz);
                for wy in WORLD_FLOOR..WORLD_CEIL {
                    let m = voxels.get(lx, wy, lz);
                    let id = region.idx(wx, wy, wz);
                    region.grid[id] = if m == u8::MAX {
                        S_AIR
                    } else if m == Material::Water as u8 {
                        S_WATER
                    } else {
                        S_SOLID
                    };
                }
            }
        }
    }

    println!("=== CAVE PROBE seed {seed} chunks ({cx0},{cz0})-({cx1},{cz1}) ===");
    println!(
        "REGION world x {}..{} z {}..{} ({}x{} columns, {} chunks, gen {:.0} ms = {:.1} ms/chunk)",
        wx0,
        wx_end,
        wz0,
        wz_end,
        w,
        d,
        chunk_count,
        gen_ms,
        gen_ms / chunk_count as f64
    );

    // ---- Noise distribution stats ----
    let mut cavern_sum = 0.0f64;
    let mut cavern_sq = 0.0f64;
    let mut tunnel_sum = 0.0f64;
    let mut tunnel_sq = 0.0f64;
    let mut cavern_hits = 0usize;
    let mut tunnel_hits = 0usize;
    let mut noise_samples = 0usize;
    for wx in (wx0..=wx_end).step_by(4) {
        for wz in (wz0..=wz_end).step_by(4) {
            for wy in (WORLD_FLOOR + 1..=60).step_by(8) {
                let c = terrain.cave_cavern_noise(wx, wy, wz);
                let t = tunnel_noise_at(wx, wy, wz);
                cavern_sum += c;
                cavern_sq += c * c;
                tunnel_sum += t;
                tunnel_sq += t * t;
                if c > CAVERN_THRESHOLD {
                    cavern_hits += 1;
                }
                if t.abs() < TUNNEL_THRESHOLD {
                    tunnel_hits += 1;
                }
                noise_samples += 1;
            }
        }
    }
    let mean_sd = |sum: f64, sq: f64, n: usize| -> (f64, f64) {
        let m = sum / n as f64;
        (m, (sq / n as f64 - m * m).max(0.0).sqrt())
    };
    let (cm, cs) = mean_sd(cavern_sum, cavern_sq, noise_samples);
    let (tm, ts) = mean_sd(tunnel_sum, tunnel_sq, noise_samples);
    println!(
        "NOISE cavern: mean {cm:.3} sd {cs:.3} frac>0.53 {:.3}% | tunnel(legacy diag): mean {tm:.3} sd {ts:.3} frac|n|<0.014 {:.3}% (samples {noise_samples}, y {}..60)",
        cavern_hits as f64 / noise_samples as f64 * 100.0,
        tunnel_hits as f64 / noise_samples as f64 * 100.0,
        WORLD_FLOOR + 1
    );

    // ---- Cave cell scan (dual definition, S1 pin) ----
    struct Scan {
        cave_total: usize,
        underground_total: usize,
        attrib_cavern: usize,
        attrib_tunnel: usize,
        attrib_other: usize,
        depth_buckets: [usize; 5],
        cave_above_sea: usize,
        cave_below_sea_dryland: usize,
        cave_below_sea_submerged: usize,
        biome_cave: [usize; 5],
        biome_under: [usize; 5],
        columns_with_cave: usize,
        columns_shallow_cave: usize,
        columns_cave_within_13: usize,
    }

    let scan = |def: CaveDef, attribute: bool| -> Scan {
        let mut out = Scan {
            cave_total: 0,
            underground_total: 0,
            attrib_cavern: 0,
            attrib_tunnel: 0,
            attrib_other: 0,
            depth_buckets: [0; 5],
            cave_above_sea: 0,
            cave_below_sea_dryland: 0,
            cave_below_sea_submerged: 0,
            biome_cave: [0; 5],
            biome_under: [0; 5],
            columns_with_cave: 0,
            columns_shallow_cave: 0,
            columns_cave_within_13: 0,
        };
        for wx in wx0..=wx_end {
            for wz in wz0..=wz_end {
                let c = region.col(wx, wz);
                let height = region.heights[c];
                let limit = def.limit(&region, c);
                let b = biome_index(region.biomes[c]);
                let mut col_caves = 0usize;
                let mut col_shallow = false;
                let mut col_within_13 = false;
                for wy in (WORLD_FLOOR + 1)..=limit {
                    if wy > height {
                        break;
                    }
                    out.underground_total += 1;
                    out.biome_under[b] += 1;
                    if region.grid[region.idx(wx, wy, wz)] == S_AIR {
                        out.cave_total += 1;
                        out.biome_cave[b] += 1;
                        col_caves += 1;
                        let depth = height - wy;
                        out.depth_buckets[depth_bucket(depth)] += 1;
                        if wy > SEA_LEVEL {
                            out.cave_above_sea += 1;
                        } else if height >= SEA_LEVEL {
                            out.cave_below_sea_dryland += 1;
                        } else {
                            out.cave_below_sea_submerged += 1;
                        }
                        if depth <= 8 {
                            col_shallow = true;
                        }
                        if depth <= 13 {
                            col_within_13 = true;
                        }
                        if attribute {
                            let cavern = terrain.cave_cavern_noise(wx, wy, wz);
                            let tunnel = tunnel_noise_at(wx, wy, wz);
                            if cavern > CAVERN_THRESHOLD {
                                out.attrib_cavern += 1;
                            } else if tunnel.abs() < TUNNEL_THRESHOLD {
                                out.attrib_tunnel += 1;
                            } else {
                                out.attrib_other += 1;
                            }
                        }
                    }
                }
                if col_caves > 0 {
                    out.columns_with_cave += 1;
                }
                if col_shallow {
                    out.columns_shallow_cave += 1;
                }
                if col_within_13 {
                    out.columns_cave_within_13 += 1;
                }
            }
        }
        out
    };

    let total_cols = w * d;
    let mut cave_totals = [0usize; 2];
    for (def, attribute) in [(CaveDef::Crust, true), (CaveDef::Surface, false)] {
        let s = scan(def, attribute);
        cave_totals[def as usize] = s.cave_total;
        let porosity = s.cave_total as f64 / s.underground_total.max(1) as f64 * 100.0;
        println!(
            "POROSITY [{}] {porosity:.2}% ({} cave cells / {} underground cells){}",
            def.name(),
            s.cave_total,
            s.underground_total,
            if (DESIGN_POROSITY_BAND.0..=DESIGN_POROSITY_BAND.1).contains(&porosity) {
                " — inside design band 4-8%"
            } else {
                " — OUTSIDE design band 4-8%"
            }
        );
        for b in 0..5 {
            if s.biome_under[b] > 0 {
                println!(
                    "  biome {:<9} porosity {:.2}% ({} cave / {} underground)",
                    biome_name(b),
                    s.biome_cave[b] as f64 / s.biome_under[b] as f64 * 100.0,
                    s.biome_cave[b],
                    s.biome_under[b]
                );
            }
        }
        println!(
            "  depth bands below surface: 3-15 {} | 16-40 {} | 41-80 {} | 81-140 {} | >140 {}",
            s.depth_buckets[0],
            s.depth_buckets[1],
            s.depth_buckets[2],
            s.depth_buckets[3],
            s.depth_buckets[4]
        );
        println!(
            "  vs sea level: above {} | below(sea-level+dry cols) {} | below(submerged cols, sealed pockets) {}",
            s.cave_above_sea, s.cave_below_sea_dryland, s.cave_below_sea_submerged
        );
        if attribute {
            println!(
                "  attribution: cavern {} ({:.1}%) | tunnel(legacy diag) {} ({:.1}%) | other/carver {} ({:.1}%)",
                s.attrib_cavern,
                s.attrib_cavern as f64 / s.cave_total.max(1) as f64 * 100.0,
                s.attrib_tunnel,
                s.attrib_tunnel as f64 / s.cave_total.max(1) as f64 * 100.0,
                s.attrib_other,
                s.attrib_other as f64 / s.cave_total.max(1) as f64 * 100.0
            );
        }
        let with_cave_pct = s.columns_with_cave as f64 / total_cols as f64 * 100.0;
        let shallow8_pct = s.columns_shallow_cave as f64 / total_cols as f64 * 100.0;
        let within13_pct = s.columns_cave_within_13 as f64 / total_cols as f64 * 100.0;
        let shallow8_mark = if shallow8_pct >= TARGET_SHALLOW8_PCT {
            "PASS"
        } else {
            "FAIL"
        };
        println!(
            "COLUMNS [{}] with >=1 cave cell: {} ({with_cave_pct:.1}%) | within depth 8: {} ({shallow8_pct:.1}%) — target >= {TARGET_SHALLOW8_PCT}% [{shallow8_mark}, S2 non-regression, report-only] | within depth 13: {} ({within13_pct:.1}%)",
            def.name(),
            s.columns_with_cave,
            s.columns_shallow_cave,
            s.columns_cave_within_13
        );
    }

    // ---- Connectivity: 6-connected components of cave air (dual definition) ----
    let mut surface_conn: Option<Conn> = None;
    for def in [CaveDef::Crust, CaveDef::Surface] {
        let conn = flood_components(&mut region, def, wx0, wz0, wx_end, wz_end);
        let mut sizes = conn.sizes.clone();
        sizes.sort_unstable();
        sizes.reverse();
        let largest = sizes.first().copied().unwrap_or(0);
        let cave_total = cave_totals[def as usize];
        let largest_pct = largest as f64 / cave_total.max(1) as f64 * 100.0;
        let pocket_pct = conn.pocket_cells as f64 / cave_total.max(1) as f64 * 100.0;
        println!("CONNECTIVITY [{}]:", def.name());
        println!(
            "  components: {} | largest: {} ({largest_pct:.1}% of cave cells) | truncated-at-window-edge: {} comps ({} cells)",
            conn.sizes.len(),
            largest,
            conn.truncated_count,
            conn.truncated_cells
        );
        println!(
            "  top-10 component sizes: {:?}",
            &sizes[..sizes.len().min(10)]
        );
        println!(
            "  size histogram (cells): singleton {} | 2-9 {} | 10-99 {} | 100-999 {} | 1k-10k {} | >=10k {}",
            conn.hist[0], conn.hist[1], conn.hist[2], conn.hist[3], conn.hist[4], conn.hist[5]
        );
        let pocket_mark = if pocket_pct <= TARGET_POCKET_FRACTION_PCT {
            "PASS"
        } else {
            "FAIL"
        };
        println!(
            "  pocket fraction (components < 100 cells): {} cells ({pocket_pct:.2}%) — target <= {TARGET_POCKET_FRACTION_PCT}% [{pocket_mark}, S2 tuning, report-only]",
            conn.pocket_cells
        );
        if def == CaveDef::Crust {
            // Attribute the largest component's cells (network composition).
            if let Some((biggest, _)) = conn.sizes.iter().enumerate().max_by_key(|&(_, &s)| s) {
                let seed = conn.seeds[biggest];
                region.visited = vec![0; w * d * h];
                let mut queue: VecDeque<usize> = VecDeque::new();
                queue.push_back(seed);
                region.visited[seed] = 1;
                let mut c_cav = 0usize;
                let mut c_tun = 0usize;
                let mut c_oth = 0usize;
                while let Some(cur) = queue.pop_front() {
                    let (px, py, pz) = region.decode(cur);
                    let cavern = terrain.cave_cavern_noise(px, py, pz);
                    let tunnel = tunnel_noise_at(px, py, pz);
                    if cavern > CAVERN_THRESHOLD {
                        c_cav += 1;
                    } else if tunnel.abs() < TUNNEL_THRESHOLD {
                        c_tun += 1;
                    } else {
                        c_oth += 1;
                    }
                    for &(dx, dy, dz) in &NEIGHBORS {
                        let nx = px + dx;
                        let ny = py + dy;
                        let nz = pz + dz;
                        if !region.in_window(nx, nz) {
                            continue;
                        }
                        let nc = region.col(nx, nz);
                        if ny <= WORLD_FLOOR || ny > region.crusts[nc] {
                            continue;
                        }
                        let nid = region.idx(nx, ny, nz);
                        if region.grid[nid] == S_AIR && region.visited[nid] == 0 {
                            region.visited[nid] = 1;
                            queue.push_back(nid);
                        }
                    }
                }
                let big_total = conn.sizes[biggest];
                println!(
                    "  largest component composition: cavern {} ({:.1}%) | tunnel(legacy diag) {} ({:.1}%) | other {} ({:.1}%)",
                    c_cav,
                    c_cav as f64 / big_total as f64 * 100.0,
                    c_tun,
                    c_tun as f64 / big_total as f64 * 100.0,
                    c_oth,
                    c_oth as f64 / big_total as f64 * 100.0
                );
            }
        }
        if def == CaveDef::Surface {
            surface_conn = Some(conn);
        }
    }

    // ---- Surface reachability: BFS from sky through all air (one flood,
    //      counted per cave-cell definition) ----
    let mut gate_failures: Vec<String> = Vec::new();
    region.visited = vec![0; w * d * h];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let top = top_of(&chunks, &terrain, wx, wz);
            for wy in (top + 1)..WORLD_CEIL {
                let id = region.idx(wx, wy, wz);
                if region.grid[id] == S_AIR && region.visited[id] == 0 {
                    region.visited[id] = 1;
                    queue.push_back(id);
                }
            }
        }
    }
    while let Some(cur) = queue.pop_front() {
        let (px, py, pz) = region.decode(cur);
        for &(dx, dy, dz) in &NEIGHBORS {
            let nx = px + dx;
            let ny = py + dy;
            let nz = pz + dz;
            if !region.in_bounds(nx, ny, nz) {
                continue;
            }
            let nid = region.idx(nx, ny, nz);
            if region.grid[nid] == S_AIR && region.visited[nid] == 0 {
                region.visited[nid] = 1;
                queue.push_back(nid);
            }
        }
    }
    for def in [CaveDef::Crust, CaveDef::Surface] {
        let mut sky_reached_caves = 0usize;
        let mut entrance_cells = 0usize;
        for wx in wx0..=wx_end {
            for wz in wz0..=wz_end {
                let c = region.col(wx, wz);
                let limit = def.limit(&region, c);
                for wy in (WORLD_FLOOR + 1)..=limit {
                    if wy > region.heights[c] {
                        break;
                    }
                    let id = region.idx(wx, wy, wz);
                    if region.grid[id] != S_AIR {
                        continue;
                    }
                    if region.visited[id] == 1 {
                        sky_reached_caves += 1;
                    }
                    for &(dx, dy, dz) in &NEIGHBORS {
                        let nx = wx + dx;
                        let ny = wy + dy;
                        let nz = wz + dz;
                        if !region.in_bounds(nx, ny, nz) {
                            continue;
                        }
                        let ntop = top_of(&chunks, &terrain, nx, nz);
                        if ny > ntop && region.grid[region.idx(nx, ny, nz)] == S_AIR {
                            entrance_cells += 1;
                            break;
                        }
                    }
                }
            }
        }
        let reach_pct = sky_reached_caves as f64 / cave_totals[def as usize].max(1) as f64 * 100.0;
        let reach_mark = if reach_pct >= TARGET_REACHABILITY_PCT {
            "PASS"
        } else {
            "FAIL"
        };
        println!("SURFACE INTEGRATION [{}]:", def.name());
        println!(
            "  cave cells reachable from open sky: {sky_reached_caves} ({reach_pct:.2}%) — target >= {TARGET_REACHABILITY_PCT}% [{reach_mark}, S3 gate via --gate-reachability; restored as a real gate, DECISIONS #31 amendment]",
        );
        println!("  cave cells directly touching sky: {entrance_cells}");
        if gate_reachability && def == CaveDef::Surface && reach_pct < TARGET_REACHABILITY_PCT {
            gate_failures.push(format!(
                "surface reachability {reach_pct:.2}% below the {TARGET_REACHABILITY_PCT}% target (S3 gate, §7.2)"
            ));
        }
    }

    // ---- Chunk-boundary continuity (cave-level pairs separated from sky
    //      pairs — the S2 seamlessness evidence; the order-independence half
    //      is `generation_order_does_not_change_voxels`) ----
    struct BorderAgg {
        air_pairs: usize,
        cave_crust_pairs: usize,
        cave_surface_pairs: usize,
        sky_pairs: usize,
        borders_connected_surface: usize,
    }
    let mut x_agg = BorderAgg {
        air_pairs: 0,
        cave_crust_pairs: 0,
        cave_surface_pairs: 0,
        sky_pairs: 0,
        borders_connected_surface: 0,
    };
    let mut z_agg = BorderAgg {
        air_pairs: 0,
        cave_crust_pairs: 0,
        cave_surface_pairs: 0,
        sky_pairs: 0,
        borders_connected_surface: 0,
    };
    let mut worst_surface = usize::MAX;
    let mut worst_where = String::new();
    for cx in (cx0 + 1)..=cx1 {
        let bx = cx * CHUNK_SIZE;
        let mut pairs = 0usize;
        for wz in wz0..=wz_end {
            let cl = region.col(bx - 1, wz);
            let cr = region.col(bx, wz);
            for wy in (WORLD_FLOOR + 1)..WORLD_CEIL {
                if region.grid[region.idx(bx - 1, wy, wz)] == S_AIR
                    && region.grid[region.idx(bx, wy, wz)] == S_AIR
                {
                    x_agg.air_pairs += 1;
                    if wy <= region.crusts[cl] && wy <= region.crusts[cr] {
                        x_agg.cave_crust_pairs += 1;
                    }
                    if wy <= region.heights[cl] && wy <= region.heights[cr] {
                        x_agg.cave_surface_pairs += 1;
                        pairs += 1;
                    }
                    let top_pair = region.tops[cl].max(region.tops[cr]);
                    if wy > top_pair {
                        x_agg.sky_pairs += 1;
                    }
                }
            }
        }
        if pairs > 0 {
            x_agg.borders_connected_surface += 1;
        }
        if pairs < worst_surface {
            worst_surface = pairs;
            worst_where = format!(
                "x-border between chunks ({}, {}) and ({}, {})",
                cx - 1,
                cz0,
                cx,
                cz0
            );
        }
    }
    for cz in (cz0 + 1)..=cz1 {
        let bz = cz * CHUNK_SIZE;
        let mut pairs = 0usize;
        for wx in wx0..=wx_end {
            let cl = region.col(wx, bz - 1);
            let cr = region.col(wx, bz);
            for wy in (WORLD_FLOOR + 1)..WORLD_CEIL {
                if region.grid[region.idx(wx, wy, bz - 1)] == S_AIR
                    && region.grid[region.idx(wx, wy, bz)] == S_AIR
                {
                    z_agg.air_pairs += 1;
                    if wy <= region.crusts[cl] && wy <= region.crusts[cr] {
                        z_agg.cave_crust_pairs += 1;
                    }
                    if wy <= region.heights[cl] && wy <= region.heights[cr] {
                        z_agg.cave_surface_pairs += 1;
                        pairs += 1;
                    }
                    let top_pair = region.tops[cl].max(region.tops[cr]);
                    if wy > top_pair {
                        z_agg.sky_pairs += 1;
                    }
                }
            }
        }
        if pairs > 0 {
            z_agg.borders_connected_surface += 1;
        }
        if pairs < worst_surface {
            worst_surface = pairs;
            worst_where = format!(
                "z-border between chunks ({cx0}, {}) and ({cx0}, {})",
                cz - 1,
                cz
            );
        }
    }
    let x_borders_total = (cx1 - cx0) as usize;
    let z_borders_total = (cz1 - cz0) as usize;
    println!("CHUNK BORDERS (cave-level pairs separated from sky pairs):");
    println!(
        "  x-borders: {} internal | air pairs {} | cave-level(crust) {} | cave-level(surface) {} | sky {} | surface-connected {}/{}",
        x_borders_total,
        x_agg.air_pairs,
        x_agg.cave_crust_pairs,
        x_agg.cave_surface_pairs,
        x_agg.sky_pairs,
        x_agg.borders_connected_surface,
        x_borders_total
    );
    println!(
        "  z-borders: {} internal | air pairs {} | cave-level(crust) {} | cave-level(surface) {} | sky {} | surface-connected {}/{}",
        z_borders_total,
        z_agg.air_pairs,
        z_agg.cave_crust_pairs,
        z_agg.cave_surface_pairs,
        z_agg.sky_pairs,
        z_agg.borders_connected_surface,
        z_borders_total
    );

    // ---- Entrance (breached-column) counts: per 4x4-chunk region tile +
    //      global density (S1 hardening). A column counts as an entrance when
    //      its surface cell (y == the noise height) is AIR — the entrance pass
    //      is the only writer that clears the surface block. (The pre-S3
    //      marker "voxel top < noise height" is wrong post-S3 for ocean-floor
    //      openings: fill_water stacks water above a breached submerged
    //      column, so its top is SEA_LEVEL > height — §4.2. Pre-S3 both
    //      markers give 0 everywhere.) Gate runs behind --gate-entrances
    //      (two-sided, loud). ----
    let tiles_x = ((cx1 - cx0 + 1) + ENTRANCE_REGION_CHUNKS - 1) / ENTRANCE_REGION_CHUNKS;
    let tiles_z = ((cz1 - cz0 + 1) + ENTRANCE_REGION_CHUNKS - 1) / ENTRANCE_REGION_CHUNKS;
    let mut tile_counts = vec![0usize; (tiles_x * tiles_z) as usize];
    let mut entrance_columns = 0usize;
    let mut entrances_dry = 0usize;
    let mut entrances_submerged = 0usize;
    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let c = region.col(wx, wz);
            if region.grid[region.idx(wx, region.heights[c], wz)] == S_AIR {
                entrance_columns += 1;
                if region.heights[c] >= SEA_LEVEL {
                    entrances_dry += 1;
                } else {
                    entrances_submerged += 1;
                }
                let tx = ((wx - wx0) / (ENTRANCE_REGION_CHUNKS * CHUNK_SIZE)) as usize;
                let tz = ((wz - wz0) / (ENTRANCE_REGION_CHUNKS * CHUNK_SIZE)) as usize;
                tile_counts[tx * tiles_z as usize + tz] += 1;
            }
        }
    }
    let tiles_total = tile_counts.len();
    let tiles_with = tile_counts.iter().filter(|&&n| n > 0).count();
    let density_pct = entrance_columns as f64 / total_cols as f64 * 100.0;
    let cap_pct = 100.0 / ENTRANCE_CAP_COLUMNS as f64;
    let floor_fraction = tiles_with as f64 / tiles_total.max(1) as f64;
    println!("ENTRANCES (breached columns: AIR at the column's noise height):");
    println!(
        "  entrance columns: {entrance_columns} (dry {entrances_dry} / submerged ocean-floor {entrances_submerged}) | density {density_pct:.3}% of {total_cols} columns | cap {cap_pct:.3}% (1 per {ENTRANCE_CAP_COLUMNS} columns) [{}]",
        if density_pct <= cap_pct {
            "under cap"
        } else {
            "OVER CAP"
        }
    );
    println!(
        "  4x4-chunk region tiles: {tiles_total} sampled (window-aligned; a partial tile counts as one region) | tiles with >=1 entrance: {tiles_with} ({:.1}%) | floor: >= 60% [{}]",
        floor_fraction * 100.0,
        if floor_fraction >= ENTRANCE_FLOOR_FRACTION {
            "meets floor"
        } else {
            "BELOW FLOOR"
        }
    );
    let tiles_z_us = tiles_z as usize;
    for (i, &n) in tile_counts.iter().enumerate() {
        let tx = (i / tiles_z_us) as i32;
        let tz = (i % tiles_z_us) as i32;
        println!(
            "    tile ({tx},{tz}) at chunks ({}, {}): {n} entrances",
            cx0 + tx * ENTRANCE_REGION_CHUNKS,
            cz0 + tz * ENTRANCE_REGION_CHUNKS
        );
    }

    // ---- Entrance-to-network quality (report-only, §7.1): per entrance, the
    //      size of the component its opening connects to and the depth it
    //      reaches (deepest cell below the entrance's surface height). An
    //      entrance whose component is a small pocket reads as an integration
    //      failure even while the band gate is green — this is the owner-facing
    //      number that would expose it. ----
    if let Some(conn) = &surface_conn {
        let mut count = 0usize;
        let mut total_size = 0usize;
        let mut into_big = 0usize;
        let mut depth_sum = 0i64;
        let mut depth_max = 0i32;
        for wx in wx0..=wx_end {
            for wz in wz0..=wz_end {
                let c = region.col(wx, wz);
                let height = region.heights[c];
                let id = region.idx(wx, height, wz);
                if region.grid[id] != S_AIR {
                    continue;
                }
                count += 1;
                let comp = conn.comp_of[id];
                if comp < 0 {
                    continue;
                }
                let comp = comp as usize;
                let size = conn.sizes[comp];
                total_size += size;
                if size >= 100 {
                    into_big += 1;
                }
                let depth = height - conn.comp_min_y[comp];
                depth_sum += depth as i64;
                depth_max = depth_max.max(depth);
            }
        }
        if count > 0 {
            println!(
                "ENTRANCE-TO-NETWORK QUALITY (report-only, §7.1): {count} entrances | mean connected component {:.0} cells | entrances into components >= 100 cells: {into_big} ({:.1}%) | depth reached below the entrance surface: mean {:.1}, max {depth_max}",
                total_size as f64 / count as f64,
                into_big as f64 / count as f64 * 100.0,
                depth_sum as f64 / count as f64
            );
        }
    }

    if gate_entrances {
        if density_pct > cap_pct {
            gate_failures.push(format!(
                "entrance density {density_pct:.3}% exceeds the 1-per-{ENTRANCE_CAP_COLUMNS}-columns cap ({cap_pct:.3}%) — Swiss-cheese overshoot"
            ));
        }
        if floor_fraction < ENTRANCE_FLOOR_FRACTION {
            gate_failures.push(format!(
                "entrance floor missed: {tiles_with}/{tiles_total} tiles have >=1 entrance ({:.1}%), need >= {:.0}% — sealed undershoot",
                floor_fraction * 100.0,
                ENTRANCE_FLOOR_FRACTION * 100.0
            ));
        }
    }
    if gate_seamless && worst_surface != usize::MAX && worst_surface == 0 {
        gate_failures.push(format!(
            "seamlessness: a chunk border has 0 cave-level(surface) air pairs ({worst_where}) — carving stops at the border"
        ));
    }

    // ---- Shaft analysis ----
    if let Some((sx0, sx1, sz0, sz1, sy0, sy1)) = shaft {
        let mut heights_in = Vec::new();
        let mut cave_cells_in_box = 0usize;
        let mut sky_cells_in_box = 0usize;
        for wx in sx0..=sx1 {
            for wz in sz0..=sz1 {
                if !region.in_window(wx, wz) {
                    continue;
                }
                let c = region.col(wx, wz);
                heights_in.push(region.heights[c]);
                for wy in sy0..=sy1 {
                    if !region.in_bounds(wx, wy, wz) {
                        continue;
                    }
                    if region.grid[region.idx(wx, wy, wz)] == S_AIR {
                        if wy <= region.crusts[c] {
                            cave_cells_in_box += 1;
                        } else {
                            sky_cells_in_box += 1;
                        }
                    }
                }
            }
        }
        let hmin = heights_in.iter().min().copied().unwrap_or(0);
        let hmax = heights_in.iter().max().copied().unwrap_or(0);
        let cx_mid = (sx0 + sx1) as f64 / 2.0;
        let cz_mid = (sz0 + sz1) as f64 / 2.0;
        let cy_mid = (sy0 + sy1) as f64 / 2.0;
        let mut best = f64::MAX;
        let mut best_pos = (0i32, 0i32, 0i32);
        for wx in wx0..=wx_end {
            for wz in wz0..=wz_end {
                let c = region.col(wx, wz);
                let crust = region.crusts[c];
                for wy in (WORLD_FLOOR + 1)..=crust {
                    if wy > region.heights[c] {
                        break;
                    }
                    if region.grid[region.idx(wx, wy, wz)] != S_AIR {
                        continue;
                    }
                    let dx = (wx as f64 - cx_mid)
                        .max(sx0 as f64 - wx as f64)
                        .max(wx as f64 - sx1 as f64)
                        .max(0.0);
                    let dz = (wz as f64 - cz_mid)
                        .max(sz0 as f64 - wz as f64)
                        .max(wz as f64 - sz1 as f64)
                        .max(0.0);
                    let dy = (wy as f64 - cy_mid)
                        .max(sy0 as f64 - wy as f64)
                        .max(wy as f64 - sy1 as f64)
                        .max(0.0);
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    if dist < best {
                        best = dist;
                        best_pos = (wx, wy, wz);
                    }
                }
            }
        }
        println!("SHAFT x {sx0}..{sx1} y {sy0}..{sy1} z {sz0}..{sz1}:");
        let crust_lo = hmin - 3;
        let crust_hi = hmax - 3;
        println!(
            "  surface heights {hmin}..{hmax} (crust {crust_lo}..{crust_hi}); cave air cells inside box: {cave_cells_in_box}; sky air inside box: {sky_cells_in_box}"
        );
        println!(
            "  nearest cave cell: ({},{},{}) — {best:.1} blocks from box center (dx {} dz {} dy {})",
            best_pos.0, best_pos.1, best_pos.2, best_pos.0 - cx_mid as i32, best_pos.2 - cz_mid as i32, best_pos.1 - cy_mid as i32
        );
    }

    // ---- Strip-mine simulation (crust-bound definition, unchanged) ----
    println!("STRIP-MINE SIM (2x2 horizontal tunnel along x, per depth):");
    for depth in [8i32, 20, 40, 70, 100] {
        let y = SEA_LEVEL - depth;
        if y <= WORLD_FLOOR {
            continue;
        }
        let hit_at = |wx: i32, wz2: i32| -> bool {
            cave_cell(&region, wx, y, wz2)
                || cave_cell(&region, wx, y + 1, wz2)
                || cave_cell(&region, wx, y, wz2 + 1)
                || cave_cell(&region, wx, y + 1, wz2 + 1)
        };
        let mut lines_hit = 0usize;
        let mut intersections = 0usize;
        let mut run_total = 0usize;
        for wz in wz0..=wz_end - 1 {
            let mut in_run = false;
            let mut run_len = 0usize;
            let mut line_hit = false;
            for wx in wx0..=wx_end {
                if hit_at(wx, wz) {
                    line_hit = true;
                    if in_run {
                        run_len += 1;
                    } else {
                        in_run = true;
                        run_len = 1;
                    }
                } else if in_run {
                    in_run = false;
                    intersections += 1;
                    run_total += run_len;
                }
            }
            if in_run {
                intersections += 1;
                run_total += run_len;
            }
            if line_hit {
                lines_hit += 1;
            }
        }
        let lines_total = (d - 1) as usize;
        println!(
            "  y={y} (depth {depth}): lines with >=1 hit {lines_hit}/{lines_total} ({:.1}%) | intersections {} | mean run {:.1} | intersections per 1000 tunnel-blocks {:.1}",
            lines_hit as f64 / lines_total as f64 * 100.0,
            intersections,
            run_total as f64 / intersections.max(1) as f64,
            intersections as f64 * 1000.0 / (w as f64 * lines_total as f64)
        );
    }

    // ---- Ore exposure ----
    let ore_ids = [
        ("coal", Material::CoalOre as u8),
        ("iron", Material::IronOre as u8),
        ("gold", Material::GoldOre as u8),
        ("lapis", Material::LapisOre as u8),
        ("diamond", Material::DiamondOre as u8),
    ];
    println!("ORES (exposure on cave walls):");
    for (name, id) in ore_ids {
        let mut total = 0usize;
        let mut exposed = 0usize;
        let mut floating = 0usize;
        for wx in (wx0 + 1)..(wx_end - 1) {
            for wz in (wz0 + 1)..(wz_end - 1) {
                for wy in (WORLD_FLOOR + 1)..(WORLD_CEIL - 1) {
                    if chunk_at(&chunks, wx, wy, wz) != id {
                        continue;
                    }
                    total += 1;
                    let mut air_n = 0usize;
                    let mut solid_n = 0usize;
                    for &(dx, dy, dz) in &NEIGHBORS {
                        match region.grid[region.idx(wx + dx, wy + dy, wz + dz)] {
                            S_AIR => air_n += 1,
                            S_SOLID => solid_n += 1,
                            _ => {}
                        }
                    }
                    if air_n > 0 {
                        exposed += 1;
                    }
                    if solid_n == 0 {
                        floating += 1;
                    }
                }
            }
        }
        println!(
            "  {name}: total {total} | exposed-to-cave-air {exposed} ({:.1}%) | floating-in-air {floating}",
            exposed as f64 / total.max(1) as f64 * 100.0
        );
    }

    // ---- Mesh face-count seam (§6.2): vertex counts over the window ----
    if mesh_stats {
        let mut terrain_verts = 0usize;
        let mut plant_verts = 0usize;
        let mut water_verts = 0usize;
        for cx in cx0..=cx1 {
            for cz in cz0..=cz1 {
                let mesh = build_chunk_mesh(&mut terrain, cx, cz);
                terrain_verts += mesh.terrain.len();
                plant_verts += mesh.plants.len();
                water_verts += mesh.water.len();
            }
        }
        println!(
            "MESH VERTICES over {chunk_count} chunks (face-count seam, §6.2): terrain {terrain_verts} | plants {plant_verts} | water {water_verts}"
        );
    }

    // ---- ASCII dumps ----
    if let Some(sz) = slice_z {
        let x_start = shaft.map(|s| s.0 - 40).unwrap_or(wx0).max(wx0);
        let x_end = shaft.map(|s| s.1 + 40).unwrap_or(x_start + 120).min(wx_end);
        let y_top = shaft.map(|s| s.5 + 12).unwrap_or(60).min(WORLD_CEIL - 1);
        let y_bot = shaft
            .map(|s| s.4 - 12)
            .unwrap_or(y_top - 40)
            .max(WORLD_FLOOR);
        println!("VERTICAL SLICE z={sz} x {x_start}..{x_end} y {y_bot}..{y_top} ('#'=solid '.'=cave '~'=water ' '=sky 'S'=shaft box):");
        for wy in (y_bot..=y_top).rev() {
            let mut line = String::new();
            for wx in x_start..=x_end {
                if let Some((sx0, sx1, sz0, sz1, sy0, sy1)) = shaft {
                    if wx >= sx0 && wx <= sx1 && sz >= sz0 && sz <= sz1 && wy >= sy0 && wy <= sy1 {
                        line.push('S');
                        continue;
                    }
                }
                match region.grid[region.idx(wx, wy, sz)] {
                    S_AIR => {
                        let top = top_of(&chunks, &terrain, wx, sz);
                        line.push(if wy > top { ' ' } else { '.' });
                    }
                    S_WATER => line.push('~'),
                    _ => line.push('#'),
                }
            }
            println!("{wy:>4} {line}");
        }
    }
    if let Some(sy) = slice_y {
        println!("HORIZONTAL SLICE y={sy} ('#'=solid '.'=cave '~'=water ' '=sky):");
        let step_x = (w / 120).max(1);
        let step_z = (d / 60).max(1);
        for wz in (wz0..=wz_end).step_by(step_z) {
            let mut line = String::new();
            for wx in (wx0..=wx_end).step_by(step_x) {
                match region.grid[region.idx(wx, sy, wz)] {
                    S_AIR => {
                        let top = top_of(&chunks, &terrain, wx, wz);
                        line.push(if sy > top { ' ' } else { '.' });
                    }
                    S_WATER => line.push('~'),
                    _ => line.push('#'),
                }
            }
            println!("{line}");
        }
    }

    // ---- S5 ravine sampling (--ravines N, §8 S5 acceptance (a)/(b)) ----
    // Deterministic region offsets from the world origin: region i ->
    // (rx, rz) = (i % side, i / side), side = ceil(sqrt(N)). A ravine column
    // is a breached column (AIR at its noise height) with >= 2 orthogonal
    // breached neighbours AND a contiguous air run >= 40 cells down from the
    // surface. The neighbour criterion alone is NOT sufficient: entrance
    // openings cluster across chunk borders (cross-border pairs are
    // unconstrained by the per-chunk thinning pass) and can present 2+
    // orthogonal breach neighbours. The run criterion separates them cleanly:
    // entrance shafts are <= 13 deep (breach depth 12 + surface) while ravine
    // cuts run 40-80 (RAVINE_DEPTH_LO..=HI), and every ravine column (width
    // >= 5, tips included) has >= 2 orthogonal ravine neighbours.
    if ravines_n > 0 {
        const RAVINE_REGION_CHUNKS: i32 = 8;
        let region_w = RAVINE_REGION_CHUNKS * CHUNK_SIZE;
        let side = ((ravines_n as f64).sqrt().ceil()) as usize;
        let mut regions_with_ravine = 0usize;
        let mut total_ravine_columns = 0usize;
        println!(
            "RAVINES (--ravines {ravines_n}, 8x8-chunk regions, deterministic offsets from the origin):"
        );
        for region_index in 0..ravines_n {
            let rx = (region_index % side) as i32;
            let rz = (region_index / side) as i32;
            let mut region_terrain = Terrain::with_seed(seed);
            let x0 = rx * region_w;
            let z0 = rz * region_w;
            for cx in (x0 / CHUNK_SIZE)..((x0 + region_w) / CHUNK_SIZE) {
                for cz in (z0 / CHUNK_SIZE)..((z0 + region_w) / CHUNK_SIZE) {
                    region_terrain.chunk_voxels(cx, cz);
                }
            }
            // Column breaches: AIR at the column's noise height.
            let mut breach = vec![false; (region_w * region_w) as usize];
            for lx in 0..region_w {
                for lz in 0..region_w {
                    let wx = x0 + lx;
                    let wz = z0 + lz;
                    let height = region_terrain.height_at(wx, wz);
                    let (cx, cz) = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
                    let v = region_terrain.get_voxels(cx, cz).unwrap();
                    breach[(lx * region_w + lz) as usize] =
                        v.get(wx.rem_euclid(CHUNK_SIZE), height, wz.rem_euclid(CHUNK_SIZE))
                            == u8::MAX;
                }
            }
            let mut ravine_columns = 0usize;
            for lx in 0..region_w {
                for lz in 0..region_w {
                    let idx = (lx * region_w + lz) as usize;
                    if !breach[idx] {
                        continue;
                    }
                    let mut orthogonal = 0usize;
                    for &(dx, dz) in &[(1i32, 0), (-1, 0), (0, 1), (0, -1)] {
                        let nlx = lx + dx;
                        let nlz = lz + dz;
                        if nlx < 0 || nlz < 0 || nlx >= region_w || nlz >= region_w {
                            continue;
                        }
                        if breach[(nlx * region_w + nlz) as usize] {
                            orthogonal += 1;
                        }
                    }
                    if orthogonal < 2 {
                        continue;
                    }
                    // Run criterion: a contiguous air run >= 40 cells down from
                    // the surface. Entrance shafts are <= 21 deep (breach depth
                    // 20 + surface); ravines cut 40-80 (RAVINE_DEPTH_LO..=HI).
                    // Combined with the neighbour criterion this excludes
                    // cross-border entrance clusters and openings over deep
                    // caves (a false positive would need a >= 40-cell contiguous
                    // cave run beneath an opening with 2+ breach neighbours).
                    let (cx, cz) = (
                        (x0 + lx).div_euclid(CHUNK_SIZE),
                        (z0 + lz).div_euclid(CHUNK_SIZE),
                    );
                    let v = region_terrain.get_voxels(cx, cz).unwrap();
                    let (lx_local, lz_local) = (
                        (x0 + lx).rem_euclid(CHUNK_SIZE),
                        (z0 + lz).rem_euclid(CHUNK_SIZE),
                    );
                    let height = region_terrain.height_at(x0 + lx, z0 + lz);
                    let mut run = 0usize;
                    let mut y = height;
                    while y > WORLD_FLOOR && v.get(lx_local, y, lz_local) == u8::MAX {
                        run += 1;
                        y -= 1;
                    }
                    if run >= 40 {
                        ravine_columns += 1;
                    }
                }
            }
            if ravine_columns > 0 {
                regions_with_ravine += 1;
            }
            total_ravine_columns += ravine_columns;
            println!("  region ({rx},{rz}) at world ({x0},{z0}): {ravine_columns} ravine columns");
        }
        let fraction = regions_with_ravine as f64 / ravines_n as f64;
        println!(
            "  regions with a ravine: {regions_with_ravine}/{ravines_n} ({:.1}%) | total ravine columns {total_ravine_columns}",
            fraction * 100.0
        );
        println!(
            "  gate (a): >= 1 region contains a ravine [{}] — miss probability at the 25% default ~0.75^{ravines_n} (~1e-4 at N=32)",
            if regions_with_ravine >= 1 { "PASS" } else { "FAIL" }
        );
        println!(
            "  gate (b): fraction <= 50% (overshoot guard) [{}] — overshoot probability at the 25% default < 0.5%",
            if fraction <= 0.50 { "PASS" } else { "FAIL" }
        );
        if regions_with_ravine < 1 {
            gate_failures.push(format!(
                "ravine gate (a): 0 of {ravines_n} sampled 8x8 regions contain a ravine — the S5 ravine pass is not firing (default chance 25%)"
            ));
        }
        if fraction > 0.50 {
            gate_failures.push(format!(
                "ravine gate (b): {regions_with_ravine}/{ravines_n} regions contain a ravine ({:.1}%) — overshoot guard (<= 50%) breached",
                fraction * 100.0
            ));
        }
    }

    // ---- Gate exits (loud failure with measured numbers; report-only by
    //      default so tuning steps never over-claim) ----
    if !gate_failures.is_empty() {
        for failure in &gate_failures {
            eprintln!("GATE FAIL: {failure}");
        }
        std::process::exit(1);
    }
}

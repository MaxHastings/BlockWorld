//! Headless cave diagnostic probe (design/spec verification tool).
//! Usage:
//!   cargo run --release --example cave_probe -- SEED CX0 CZ0 CX1 CZ1 \
//!       [--shaft X0 X1 Z0 Z1 Y0 Y1] [--slice-z Z] [--slice-y Y]
//! Window = chunks (CX0,CZ0)..=(CX1,CZ1) inclusive.

#[allow(dead_code)]
#[path = "../src/terrain.rs"]
mod terrain;

use std::collections::{HashMap, VecDeque};
use std::time::Instant;

use terrain::map::{column_at, Biome};
use terrain::material::Material;
use terrain::voxels::{ChunkVoxels, WORLD_CEIL, WORLD_FLOOR, WORLD_HEIGHT};
use terrain::{Terrain, CHUNK_SIZE, SEA_LEVEL};

const S_SOLID: u8 = 0;
const S_AIR: u8 = 1;
const S_WATER: u8 = 2;

const CAVERN_THRESHOLD: f64 = 0.53;
const TUNNEL_THRESHOLD: f64 = 0.014;

const NEIGHBORS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 6 {
        eprintln!("usage: cave_probe SEED CX0 CZ0 CX1 CZ1 [--shaft X0 X1 Z0 Z1 Y0 Y1] [--slice-z Z] [--slice-y Y]");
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
            other => {
                eprintln!("unknown arg {other}");
                std::process::exit(2);
            }
        }
    }

    let mut terrain = Terrain::with_seed(seed);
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
                let t = terrain.cave_tunnel_noise(wx, wy, wz);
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
        "NOISE cavern: mean {cm:.3} sd {cs:.3} frac>0.53 {:.3}% | tunnel: mean {tm:.3} sd {ts:.3} frac|n|<0.014 {:.3}% (samples {noise_samples}, y {}..60)",
        cavern_hits as f64 / noise_samples as f64 * 100.0,
        tunnel_hits as f64 / noise_samples as f64 * 100.0,
        WORLD_FLOOR + 1
    );

    // ---- Cave cell scan ----
    let mut cave_total = 0usize;
    let mut underground_total = 0usize;
    let mut attrib_cavern = 0usize;
    let mut attrib_tunnel = 0usize;
    let mut attrib_other = 0usize;
    let mut depth_buckets = [0usize; 5];
    let mut cave_above_sea = 0usize;
    let mut cave_below_sea_dryland = 0usize;
    let mut cave_below_sea_submerged = 0usize;
    let mut biome_cave = [0usize; 5];
    let mut biome_under = [0usize; 5];
    let mut columns_with_cave = 0usize;
    let mut columns_shallow_cave = 0usize;
    let mut columns_cave_within_13 = 0usize;

    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let c = region.col(wx, wz);
            let height = region.heights[c];
            let crust = region.crusts[c];
            let b = biome_index(region.biomes[c]);
            let mut col_caves = 0usize;
            let mut col_shallow = false;
            let mut col_within_13 = false;
            for wy in (WORLD_FLOOR + 1)..=crust {
                if wy > height {
                    break;
                }
                underground_total += 1;
                biome_under[b] += 1;
                if region.grid[region.idx(wx, wy, wz)] == S_AIR {
                    cave_total += 1;
                    biome_cave[b] += 1;
                    col_caves += 1;
                    let depth = height - wy;
                    depth_buckets[depth_bucket(depth)] += 1;
                    if wy > SEA_LEVEL {
                        cave_above_sea += 1;
                    } else if height >= SEA_LEVEL {
                        cave_below_sea_dryland += 1;
                    } else {
                        cave_below_sea_submerged += 1;
                    }
                    if depth <= 8 {
                        col_shallow = true;
                    }
                    if depth <= 13 {
                        col_within_13 = true;
                    }
                    let cavern = terrain.cave_cavern_noise(wx, wy, wz);
                    let tunnel = terrain.cave_tunnel_noise(wx, wy, wz);
                    if cavern > CAVERN_THRESHOLD {
                        attrib_cavern += 1;
                    } else if tunnel.abs() < TUNNEL_THRESHOLD {
                        attrib_tunnel += 1;
                    } else {
                        attrib_other += 1;
                    }
                }
            }
            if col_caves > 0 {
                columns_with_cave += 1;
            }
            if col_shallow {
                columns_shallow_cave += 1;
            }
            if col_within_13 {
                columns_cave_within_13 += 1;
            }
        }
    }

    let porosity = cave_total as f64 / underground_total.max(1) as f64 * 100.0;
    println!(
        "POROSITY {porosity:.2}% ({cave_total} cave cells / {underground_total} underground cells)"
    );
    for b in 0..5 {
        if biome_under[b] > 0 {
            println!(
                "  biome {:<9} porosity {:.2}% ({} cave / {} underground)",
                biome_name(b),
                biome_cave[b] as f64 / biome_under[b] as f64 * 100.0,
                biome_cave[b],
                biome_under[b]
            );
        }
    }
    println!(
        "  depth bands below surface: 3-15 {} | 16-40 {} | 41-80 {} | 81-140 {} | >140 {}",
        depth_buckets[0], depth_buckets[1], depth_buckets[2], depth_buckets[3], depth_buckets[4]
    );
    println!(
        "  vs sea level: above {} | below(sea-level+dry cols) {} | below(submerged cols, sealed pockets) {}",
        cave_above_sea, cave_below_sea_dryland, cave_below_sea_submerged
    );
    println!(
        "  attribution: cavern {} ({:.1}%) | tunnel {} ({:.1}%) | other/interp {} ({:.1}%)",
        attrib_cavern,
        attrib_cavern as f64 / cave_total.max(1) as f64 * 100.0,
        attrib_tunnel,
        attrib_tunnel as f64 / cave_total.max(1) as f64 * 100.0,
        attrib_other,
        attrib_other as f64 / cave_total.max(1) as f64 * 100.0
    );
    let total_cols = w * d;
    println!(
        "COLUMNS with >=1 cave cell: {columns_with_cave} ({:.1}%) | within depth 8: {columns_shallow_cave} ({:.1}%) | within depth 13: {columns_cave_within_13} ({:.1}%)",
        columns_with_cave as f64 / total_cols as f64 * 100.0,
        columns_shallow_cave as f64 / total_cols as f64 * 100.0,
        columns_cave_within_13 as f64 / total_cols as f64 * 100.0
    );

    // ---- Connectivity: 6-connected components of cave air ----
    region.visited = vec![0; w * d * h];
    let mut comp_sizes: Vec<usize> = Vec::new();
    let mut comp_seeds: Vec<usize> = Vec::new();
    let mut truncated: Vec<bool> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let c = region.col(wx, wz);
            let crust = region.crusts[c];
            for wy in (WORLD_FLOOR + 1)..=crust {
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
                truncated.push(false);
                region.visited[id] = 1;
                queue.clear();
                queue.push_back(id);
                let mut size = 0usize;
                while let Some(cur) = queue.pop_front() {
                    size += 1;
                    let (px, py, pz) = region.decode(cur);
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
                        if ny <= WORLD_FLOOR || ny > region.crusts[nc] || ny > region.heights[nc] {
                            continue;
                        }
                        let nid = region.idx(nx, ny, nz);
                        if region.grid[nid] == S_AIR && region.visited[nid] == 0 {
                            region.visited[nid] = 1;
                            queue.push_back(nid);
                        }
                    }
                }
                comp_sizes[comp] = size;
            }
        }
    }

    let mut sizes = comp_sizes.clone();
    sizes.sort_unstable();
    sizes.reverse();
    let mut hist = [0usize; 6];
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
    }
    let largest = sizes.first().copied().unwrap_or(0);
    let truncated_count = truncated.iter().filter(|&&t| t).count();
    let truncated_cells: usize = comp_sizes
        .iter()
        .zip(truncated.iter())
        .filter(|(_, &t)| t)
        .map(|(&s, _)| s)
        .sum();
    println!("CONNECTIVITY (6-connected cave air):");
    println!(
        "  components: {} | largest: {} ({:.1}% of cave cells) | truncated-at-window-edge: {} comps ({} cells)",
        comp_sizes.len(),
        largest,
        largest as f64 / cave_total.max(1) as f64 * 100.0,
        truncated_count,
        truncated_cells
    );
    println!(
        "  top-10 component sizes: {:?}",
        &sizes[..sizes.len().min(10)]
    );
    // Attribute the largest component's cells (network composition).
    if let Some((biggest, _)) = comp_sizes.iter().enumerate().max_by_key(|&(_, &s)| s) {
        let seed = comp_seeds[biggest];
        region.visited = vec![0; w * d * h];
        queue.clear();
        queue.push_back(seed);
        region.visited[seed] = 1;
        let mut c_cav = 0usize;
        let mut c_tun = 0usize;
        let mut c_oth = 0usize;
        while let Some(cur) = queue.pop_front() {
            let (px, py, pz) = region.decode(cur);
            let cavern = terrain.cave_cavern_noise(px, py, pz);
            let tunnel = terrain.cave_tunnel_noise(px, py, pz);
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
                if ny <= WORLD_FLOOR || ny > region.crusts[nc] || ny > region.heights[nc] {
                    continue;
                }
                let nid = region.idx(nx, ny, nz);
                if region.grid[nid] == S_AIR && region.visited[nid] == 0 {
                    region.visited[nid] = 1;
                    queue.push_back(nid);
                }
            }
        }
        let big_total = comp_sizes[biggest];
        println!(
            "  largest component composition: cavern {} ({:.1}%) | tunnel {} ({:.1}%) | other {} ({:.1}%)",
            c_cav,
            c_cav as f64 / big_total as f64 * 100.0,
            c_tun,
            c_tun as f64 / big_total as f64 * 100.0,
            c_oth,
            c_oth as f64 / big_total as f64 * 100.0
        );
    }
    println!(
        "  size histogram (cells): singleton {} | 2-9 {} | 10-99 {} | 100-999 {} | 1k-10k {} | >=10k {}",
        hist[0], hist[1], hist[2], hist[3], hist[4], hist[5]
    );

    // ---- Surface reachability: BFS from sky through all air ----
    region.visited = vec![0; w * d * h];
    queue.clear();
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
    let mut sky_reached_caves = 0usize;
    let mut entrance_cells = 0usize;
    for wx in wx0..=wx_end {
        for wz in wz0..=wz_end {
            let c = region.col(wx, wz);
            let crust = region.crusts[c];
            for wy in (WORLD_FLOOR + 1)..=crust {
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
    println!("SURFACE INTEGRATION:");
    println!(
        "  cave cells reachable from open sky: {sky_reached_caves} ({:.2}%) | cave cells directly touching sky: {entrance_cells}",
        sky_reached_caves as f64 / cave_total.max(1) as f64 * 100.0
    );

    // ---- Chunk-boundary continuity ----
    let mut x_borders_connected = 0usize;
    let mut z_borders_connected = 0usize;
    let mut x_pairs = 0usize;
    let mut z_pairs = 0usize;
    for cx in (cx0 + 1)..=cx1 {
        let bx = cx * CHUNK_SIZE;
        let mut connected = false;
        for wz in wz0..=wz_end {
            for wy in (WORLD_FLOOR + 1)..WORLD_CEIL {
                if region.grid[region.idx(bx - 1, wy, wz)] == S_AIR
                    && region.grid[region.idx(bx, wy, wz)] == S_AIR
                {
                    x_pairs += 1;
                    connected = true;
                }
            }
        }
        if connected {
            x_borders_connected += 1;
        }
    }
    for cz in (cz0 + 1)..=cz1 {
        let bz = cz * CHUNK_SIZE;
        let mut connected = false;
        for wx in wx0..=wx_end {
            for wy in (WORLD_FLOOR + 1)..WORLD_CEIL {
                if region.grid[region.idx(wx, wy, bz - 1)] == S_AIR
                    && region.grid[region.idx(wx, wy, bz)] == S_AIR
                {
                    z_pairs += 1;
                    connected = true;
                }
            }
        }
        if connected {
            z_borders_connected += 1;
        }
    }
    println!(
        "CHUNK BORDERS: x-borders connected {}/{} ({x_pairs} air pairs) | z-borders {}/{} ({z_pairs} pairs)",
        x_borders_connected,
        (cx1 - cx0) as usize,
        z_borders_connected,
        (cz1 - cz0) as usize
    );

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

    // ---- Strip-mine simulation ----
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
}

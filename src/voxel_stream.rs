//! Asynchronous voxel generation for the physics window (master plan Step 1).
//!
//! `Game::update` used to generate the radius-1 voxel window synchronously on
//! the main thread — 63-80 ms frozen per chunk-boundary crossing and 161-178 ms
//! at cold spawn (finding D1). This module mirrors the mesher worker pattern
//! (`render/chunks.rs`): one request in flight at a time, results drained with
//! `try_recv`, generation-guarded.
//!
//! The worker duplicates generation — it does NOT hand off from the mesher
//! worker (decided in master plan Step 1): both call the same pure
//! `generate_chunk`, so determinism and the golden hashes are preserved. The
//! worker generates CLEAN voxels; the main thread replays the entire edit map
//! at insert (`Terrain::insert_generated`), so no edits travel to the worker
//! and no edit versioning is needed. Generation is cheap relative to meshing
//! (~21 ms/chunk vs ~105.8 ms), so the second thread is affordable; total CPU
//! grows by roughly 2x generation, bounded on a second core (docs/TECHNICAL.md).

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::terrain::{voxels, Terrain, CHUNK_SIZE};

/// Physics window radius: collision (PLAYER_RADIUS 0.28) and raycasts (reach
/// 5.0) only touch the player's chunk and its immediate neighbours.
pub const PHYSICS_WINDOW_RADIUS: i32 = 1;

struct GenRequest {
    seed: u32,
    generation: u64,
    coordinate: (i32, i32),
}

struct GenResult {
    generation: u64,
    coordinate: (i32, i32),
    voxels: voxels::ChunkVoxels,
}

pub struct VoxelStream {
    requests: Sender<GenRequest>,
    results: Receiver<GenResult>,
    busy: bool,
}

impl VoxelStream {
    pub fn new() -> Self {
        let (requests, request_receiver) = mpsc::channel::<GenRequest>();
        let (result_sender, results) = mpsc::channel::<GenResult>();
        thread::Builder::new()
            .name("voxel generator".into())
            .spawn(move || {
                // One Terrain persists across requests and is rebuilt when the
                // world's generation (seed) changes. generate_chunk is pure and
                // caches nothing, so the worker needs no eviction.
                let mut worker_terrain: Option<Terrain> = None;
                let mut worker_generation = u64::MAX;
                while let Ok(request) = request_receiver.recv() {
                    if worker_terrain.is_none() || worker_generation != request.generation {
                        worker_terrain = Some(Terrain::with_seed(request.seed));
                        worker_generation = request.generation;
                    }
                    let terrain = worker_terrain.as_mut().expect("worker terrain initialised");
                    let chunk =
                        voxels::generate_chunk(terrain, request.coordinate.0, request.coordinate.1);
                    if result_sender
                        .send(GenResult {
                            generation: request.generation,
                            coordinate: request.coordinate,
                            voxels: chunk,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .expect("voxel worker thread failed to spawn");
        Self {
            requests,
            results,
            busy: false,
        }
    }

    /// Insert completed chunks into the terrain cache (non-blocking). Results
    /// from a stale generation are discarded. The entire edit map is replayed
    /// at insert, so edits made while a chunk was generating survive.
    pub fn drain(&mut self, terrain: &mut Terrain) {
        while let Ok(result) = self.results.try_recv() {
            self.busy = false;
            if result.generation != terrain.generation() {
                continue;
            }
            terrain.insert_generated(result.coordinate.0, result.coordinate.1, result.voxels);
        }
    }

    /// Request the nearest missing chunk of the physics window around (x, z).
    /// One request at a time: positions left behind never queue. Nearest-first
    /// keeps the player's own chunk ahead of distant ones.
    pub fn request(&mut self, terrain: &Terrain, x: f32, z: f32) {
        if self.busy {
            return;
        }
        let center = (
            (x.floor() as i32).div_euclid(CHUNK_SIZE),
            (z.floor() as i32).div_euclid(CHUNK_SIZE),
        );
        if let Some(coordinate) = nearest_missing(center, |coordinate| {
            terrain.get_voxels(coordinate.0, coordinate.1).is_some()
        }) {
            self.requests
                .send(GenRequest {
                    seed: terrain.seed(),
                    generation: terrain.generation(),
                    coordinate,
                })
                .expect("voxel worker stopped");
            self.busy = true;
        }
    }
}

fn nearest_missing(center: (i32, i32), loaded: impl Fn((i32, i32)) -> bool) -> Option<(i32, i32)> {
    let mut next = None;
    for dx in -PHYSICS_WINDOW_RADIUS..=PHYSICS_WINDOW_RADIUS {
        for dz in -PHYSICS_WINDOW_RADIUS..=PHYSICS_WINDOW_RADIUS {
            let distance = dx * dx + dz * dz;
            let coordinate = (center.0 + dx, center.1 + dz);
            if !loaded(coordinate) && next.is_none_or(|(_, best)| distance < best) {
                next = Some((coordinate, distance));
            }
        }
    }
    next.map(|(coordinate, _)| coordinate)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Voxel-worker generation benchmark (master plan Step 1 acceptance 5):
    /// the worker generates one chunk at a time at ~21 ms/chunk at the owner's
    /// seed — both workers must stay under the 110 ms/chunk budget. Mirrors the
    /// mesher's `profile_worker` timing note: timing-sensitive under parallel
    /// load, run standalone with
    /// `cargo test --release profile_voxel_worker -- --ignored --nocapture`.
    #[ignore]
    #[test]
    fn profile_voxel_worker_generation() {
        use std::time::Instant;

        const OWNER_SEED: u32 = 2644525440;
        let terrain = Terrain::with_seed(OWNER_SEED);
        let coords: Vec<(i32, i32)> = (0..5)
            .flat_map(|cx| (0..5).map(move |cz| (cx, cz)))
            .collect();
        let started = Instant::now();
        for &(cx, cz) in &coords {
            let chunk = voxels::generate_chunk(&terrain, cx, cz);
            std::hint::black_box(&chunk);
        }
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "voxel worker: 25 chunks generated in {elapsed:.1} ms ({:.1} ms/chunk); budget 110 ms",
            elapsed / 25.0
        );
        assert!(
            elapsed / 25.0 < 110.0,
            "voxel generation {:.1} ms/chunk exceeds the 110 ms budget",
            elapsed / 25.0
        );
    }

    #[test]
    fn pending_and_stale_results_do_not_block_or_replace_current_voxels() {
        let (requests, incoming) = mpsc::channel();
        let (completed, results) = mpsc::channel();
        let mut stream = VoxelStream {
            requests,
            results,
            busy: false,
        };
        let mut terrain = Terrain::with_seed(42);

        stream.request(&terrain, 0.5, 0.5);
        let stale = incoming.try_recv().unwrap();
        stream.drain(&mut terrain);
        stream.request(&terrain, 0.5, 0.5);
        assert!(
            incoming.try_recv().is_err(),
            "only one request may be in flight"
        );

        terrain.set_seed(77);
        completed
            .send(GenResult {
                generation: stale.generation,
                coordinate: stale.coordinate,
                voxels: voxels::ChunkVoxels::new(),
            })
            .unwrap();
        stream.drain(&mut terrain);
        assert!(terrain.get_voxels(0, 0).is_none());

        stream.request(&terrain, 0.5, 0.5);
        let current = incoming.try_recv().unwrap();
        assert_eq!(current.seed, 77);
        assert_eq!(current.generation, terrain.generation());
        terrain.set_voxel(0, 12, 0, crate::terrain::material::Material::Stone as u8);
        completed
            .send(GenResult {
                generation: current.generation,
                coordinate: current.coordinate,
                voxels: voxels::ChunkVoxels::new(),
            })
            .unwrap();
        stream.drain(&mut terrain);
        assert_eq!(
            terrain.get_voxels(0, 0).unwrap().get(0, 12, 0),
            crate::terrain::material::Material::Stone as u8
        );
    }

    #[test]
    fn nearest_missing_is_center_then_neighbour() {
        assert_eq!(nearest_missing((3, -2), |_| false), Some((3, -2)));
        assert_eq!(
            nearest_missing((3, -2), |key| key == (3, -2)),
            Some((2, -2))
        );
        assert_eq!(nearest_missing((3, -2), |_| true), None);
    }
}

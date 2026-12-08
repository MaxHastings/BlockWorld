use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Instant;

use glam::Vec3;

#[cfg(test)]
use super::geometry::Bounds;
use super::geometry::Mesh;

use crate::terrain::blocks::world_to_chunk_public;
use crate::terrain::mesh::{ChunkMesh, Vertex};
use crate::terrain::voxel_mesh::build_chunk_mesh;
use crate::terrain::{Terrain, CHUNK_SIZE, VIEW_RADIUS};

struct Chunk {
    surface: Mesh,
    plants: Option<Mesh>,
    water: Option<Mesh>,
}

pub struct ChunkCache {
    generation: u64,
    chunks: HashMap<(i32, i32), Chunk>,
    dirty_chunks: HashSet<(i32, i32)>,
    requests: Sender<BuildRequest>,
    results: Receiver<BuildResult>,
    in_flight: Option<(i32, i32)>,
    profile: bool,
}

/// Everything the mesher worker needs to rebuild one chunk without sharing the
/// main thread's cached voxels. The worker reconstructs the terrain from the
/// seed and replays the player edits that fall near the chunk.
struct BuildRequest {
    seed: u32,
    generation: u64,
    coordinate: (i32, i32),
    edits: Vec<((i32, i32, i32), u8)>,
}

struct BuildResult {
    generation: u64,
    coordinate: (i32, i32),
    mesh: ChunkMesh,
    build_ms: f64,
}

impl ChunkCache {
    pub fn new(profile: bool) -> std::io::Result<Self> {
        let (requests, request_receiver) = mpsc::channel::<BuildRequest>();
        let (result_sender, results) = mpsc::channel::<BuildResult>();
        thread::Builder::new()
            .name("terrain mesher".into())
            .spawn(move || {
                // One Terrain persists across requests so the neighbour chunks
                // generated for border culling are reused instead of being
                // regenerated for every chunk meshed. It is rebuilt only when
                // the world's generation (seed) changes.
                let mut worker_terrain: Option<Terrain> = None;
                let mut worker_generation = u64::MAX;
                while let Ok(request) = request_receiver.recv() {
                    let started = Instant::now();
                    if worker_terrain.is_none() || worker_generation != request.generation {
                        worker_terrain = Some(Terrain::with_seed(request.seed));
                        worker_generation = request.generation;
                    }
                    let terrain = worker_terrain.as_mut().expect("worker terrain initialised");
                    terrain.apply_edits(&request.edits);
                    let mesh =
                        build_chunk_mesh(terrain, request.coordinate.0, request.coordinate.1);
                    // Keep the persistent cache bounded around the region being
                    // meshed; distant chunks regenerate on demand if revisited.
                    terrain.retain_voxels_near(request.coordinate.0, request.coordinate.1, 3);
                    if result_sender
                        .send(BuildResult {
                            generation: request.generation,
                            coordinate: request.coordinate,
                            mesh,
                            build_ms: started.elapsed().as_secs_f64() * 1000.0,
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self {
            generation: 0,
            chunks: HashMap::new(),
            dirty_chunks: HashSet::new(),
            requests,
            results,
            in_flight: None,
            profile,
        })
    }

    pub(super) fn meshes(&self) -> impl Iterator<Item = &Mesh> {
        self.chunks
            .values()
            .flat_map(|chunk| std::iter::once(&chunk.surface).chain(chunk.plants.iter()))
    }

    /// Translucent water buffers, drawn after opaque terrain.
    pub(super) fn water_meshes(&self) -> impl Iterator<Item = &Mesh> {
        self.chunks
            .values()
            .filter_map(|chunk| chunk.water.as_ref())
    }

    pub fn mark_block_edited(&mut self, x: i32, z: i32) {
        for coordinate in affected_chunks(x, z) {
            if self.chunks.contains_key(&coordinate) || self.in_flight == Some(coordinate) {
                self.dirty_chunks.insert(coordinate);
            }
        }
    }

    /// Largest conservative horizontal disk with no holes in chunk residency.
    /// Missing chunks reduce coverage before their absent casters can be seen.
    pub(super) fn resident_radius(&self, camera: Vec3) -> f32 {
        resident_radius(camera, |coordinate| self.chunks.contains_key(&coordinate))
    }

    pub fn update(&mut self, device: &wgpu::Device, terrain: &Terrain, x: f32, z: f32) {
        if self.generation != terrain.generation() {
            self.chunks.clear();
            self.dirty_chunks.clear();
            self.generation = terrain.generation();
        }

        let center = (chunk_coordinate(x), chunk_coordinate(z));
        self.chunks
            .retain(|&coordinate, _| within_radius(coordinate, center, VIEW_RADIUS + 1));

        while let Ok(result) = self.results.try_recv() {
            self.in_flight = None;
            if result_is_current(&result, self.generation, center, &self.dirty_chunks) {
                self.upload(device, result);
            }
        }

        self.dirty_chunks.retain(|&coordinate| {
            self.in_flight == Some(coordinate) || within_radius(coordinate, center, VIEW_RADIUS + 1)
        });

        // One request at a time avoids a queue of chunks for positions left behind.
        if self.in_flight.is_none() {
            let dirty_coordinate = self
                .dirty_chunks
                .iter()
                .copied()
                .min_by_key(|&coordinate| (distance_squared(coordinate, center), coordinate));

            let coordinate = dirty_coordinate.or_else(|| {
                nearest_missing(center, VIEW_RADIUS, |coordinate| {
                    self.chunks.contains_key(&coordinate)
                })
            });

            if let Some(coordinate) = coordinate {
                self.dirty_chunks.remove(&coordinate);
                let request = BuildRequest {
                    seed: terrain.seed(),
                    generation: terrain.generation(),
                    coordinate,
                    edits: terrain.edits_near(coordinate.0, coordinate.1, 1),
                };
                self.requests.send(request).expect("terrain mesher stopped");
                self.in_flight = Some(coordinate);
            }
        }
    }

    fn upload(&mut self, device: &wgpu::Device, result: BuildResult) {
        let started = Instant::now();
        let build_ms = result.build_ms;
        let coordinate = result.coordinate;
        let bytes =
            (result.mesh.terrain.len() + result.mesh.plants.len() + result.mesh.water.len())
                * std::mem::size_of::<Vertex>();
        let surface = Mesh::upload(device, &result.mesh.terrain, f32::INFINITY);
        let plants = (!result.mesh.plants.is_empty())
            .then(|| Mesh::upload(device, &result.mesh.plants, 160.0));
        let water = (!result.mesh.water.is_empty())
            .then(|| Mesh::upload(device, &result.mesh.water, f32::INFINITY));
        self.chunks.insert(
            result.coordinate,
            Chunk {
                surface,
                plants,
                water,
            },
        );
        if self.profile {
            eprintln!("profile chunk {coordinate:?}: generate {build_ms:.2} ms, upload {:.2} ms, {bytes} bytes", started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

fn resident_radius(camera: Vec3, loaded: impl Fn((i32, i32)) -> bool) -> f32 {
    let center = (chunk_coordinate(camera.x), chunk_coordinate(camera.z));
    let mut radius = (VIEW_RADIUS as f32 - std::f32::consts::SQRT_2) * CHUNK_SIZE as f32 - 1.0;
    for dx in -VIEW_RADIUS..=VIEW_RADIUS {
        for dz in -VIEW_RADIUS..=VIEW_RADIUS {
            let coordinate = (center.0 + dx, center.1 + dz);
            if loaded(coordinate) {
                continue;
            }
            let min_x = (coordinate.0 * CHUNK_SIZE) as f32 - 0.5;
            let min_z = (coordinate.1 * CHUNK_SIZE) as f32 - 0.5;
            let x = camera.x.clamp(min_x, min_x + CHUNK_SIZE as f32);
            let z = camera.z.clamp(min_z, min_z + CHUNK_SIZE as f32);
            radius = radius.min(((camera.x - x).powi(2) + (camera.z - z).powi(2)).sqrt());
        }
    }
    radius
}

/// Cardinal meshes read this chunk's lighting, even for interior edits.
/// Corner AO also reads the diagonal voxel at a shared chunk corner.
fn affected_chunks(x: i32, z: i32) -> impl Iterator<Item = (i32, i32)> {
    let (cx, cz) = world_to_chunk_public(x, z);
    let x = x.rem_euclid(CHUNK_SIZE);
    let z = z.rem_euclid(CHUNK_SIZE);
    (-1..=1).flat_map(move |dx| {
        (-1..=1).filter_map(move |dz| {
            let shares_x_edge = (dx == -1 && x == 0) || (dx == 1 && x == CHUNK_SIZE - 1);
            let shares_z_edge = (dz == -1 && z == 0) || (dz == 1 && z == CHUNK_SIZE - 1);
            (dx == 0 || dz == 0 || (shares_x_edge && shares_z_edge)).then_some((cx + dx, cz + dz))
        })
    })
}

fn result_is_current(
    result: &BuildResult,
    generation: u64,
    center: (i32, i32),
    dirty: &HashSet<(i32, i32)>,
) -> bool {
    result.generation == generation
        && within_radius(result.coordinate, center, VIEW_RADIUS + 1)
        && !dirty.contains(&result.coordinate)
}

pub fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32, 4 => Uint32, 5 => Float32];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    }
}

fn chunk_coordinate(position: f32) -> i32 {
    (position.floor() as i32).div_euclid(CHUNK_SIZE)
}

fn within_radius(coordinate: (i32, i32), center: (i32, i32), radius: i32) -> bool {
    distance_squared(coordinate, center) <= i64::from(radius).pow(2)
}

fn distance_squared(coordinate: (i32, i32), center: (i32, i32)) -> i64 {
    let dx = i64::from(coordinate.0) - i64::from(center.0);
    let dz = i64::from(coordinate.1) - i64::from(center.1);
    dx * dx + dz * dz
}

fn nearest_missing(
    center: (i32, i32),
    radius: i32,
    loaded: impl Fn((i32, i32)) -> bool,
) -> Option<(i32, i32)> {
    let mut next = None;
    for dx in -radius..=radius {
        for dz in -radius..=radius {
            let distance = dx * dx + dz * dz;
            if distance > radius * radius {
                continue;
            }
            let coordinate = (center.0 + dx, center.1 + dz);
            if !loaded(coordinate) && next.is_none_or(|(_, best_distance)| distance < best_distance)
            {
                next = Some((coordinate, distance));
            }
        }
    }
    next.map(|(coordinate, _)| coordinate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    #[test]
    fn shadow_residency_accounts_for_holes_and_negative_coordinates() {
        for camera in [Vec3::ZERO, Vec3::new(-128.25, 80.0, -0.75)] {
            assert_eq!(resident_radius(camera, |_| false), 0.0);
            let complete = resident_radius(camera, |_| true);
            assert!(
                complete
                    >= super::super::shadows::SHADOW_DISTANCE
                        + super::super::shadows::CASTER_RESERVE
            );
        }
        // A missing chunk starts at x=127.5, independent of camera altitude.
        let radius = resident_radius(Vec3::new(0.0, 500.0, 0.0), |key| key != (2, 0));
        assert_eq!(radius, 127.5);
    }

    #[test]
    fn negative_world_coordinates_use_euclidean_chunks() {
        assert_eq!(chunk_coordinate(-0.01), -1);
        assert_eq!(chunk_coordinate(-64.0), -1);
        assert_eq!(chunk_coordinate(-64.01), -2);
        assert_eq!(chunk_coordinate(63.99), 0);
        assert_eq!(chunk_coordinate(64.0), 1);
    }

    #[test]
    fn nearest_chunk_is_center_then_neighbor() {
        assert_eq!(nearest_missing((3, -2), 1, |_| false), Some((3, -2)));
        assert_eq!(
            nearest_missing((3, -2), 1, |key| key == (3, -2)),
            Some((2, -2))
        );
        assert_eq!(nearest_missing((3, -2), 0, |key| key == (3, -2)), None);
        assert!(within_radius((4, -2), (3, -2), 1));
        assert!(!within_radius((4, -1), (3, -2), 1));
    }

    #[test]
    fn completed_work_from_old_world_or_position_is_discarded() {
        let result = BuildResult {
            generation: 2,
            coordinate: (0, 0),
            mesh: ChunkMesh {
                terrain: Vec::new(),
                plants: Vec::new(),
                water: Vec::new(),
            },
            build_ms: 0.0,
        };
        let dirty = HashSet::new();
        assert!(result_is_current(&result, 2, (0, 0), &dirty));
        assert!(!result_is_current(&result, 3, (0, 0), &dirty));
        assert!(result_is_current(&result, 2, (VIEW_RADIUS + 1, 0), &dirty));
        assert!(!result_is_current(&result, 2, (VIEW_RADIUS + 2, 0), &dirty));
        assert!(!result_is_current(
            &result,
            2,
            (0, 0),
            &HashSet::from([(0, 0)])
        ));
    }

    #[test]
    fn edit_refreshes_light_neighbors_and_shared_corner_ao() {
        assert_eq!(
            affected_chunks(10, 10).collect::<HashSet<_>>(),
            HashSet::from([(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)])
        );
        assert_eq!(
            affected_chunks(-1, 0).collect::<HashSet<_>>(),
            HashSet::from([(-1, 0), (-2, 0), (0, 0), (-1, -1), (-1, 1), (0, -1)])
        );
    }

    #[test]
    fn frustum_rejects_chunks_behind_camera() {
        let view_projection = Mat4::perspective_rh(70.0_f32.to_radians(), 1.0, 0.05, 1000.0)
            * Mat4::look_to_rh(Vec3::ZERO, -Vec3::Z, Vec3::Y);
        let ahead = Bounds {
            min: Vec3::new(-2.0, -2.0, -20.0),
            max: Vec3::new(2.0, 2.0, -16.0),
        };
        let behind = Bounds {
            min: Vec3::new(-2.0, -2.0, 16.0),
            max: Vec3::new(2.0, 2.0, 20.0),
        };
        assert!(ahead.visible(view_projection));
        assert!(!behind.visible(view_projection));
    }
}

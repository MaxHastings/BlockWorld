use std::collections::{HashMap, HashSet};

use glam::Vec3;
use winit::keyboard::KeyCode;

use crate::terrain::{voxels, Terrain, CHUNK_SIZE};

pub mod highlight;
pub use highlight::BlockHighlight;

pub const DAY_LENGTH_SECONDS: f32 = 600.0;
const EYE_HEIGHT: f32 = 1.7;
const PLAYER_RADIUS: f32 = 0.28;
const MAX_STEP_HEIGHT: f32 = 1.0;
const GRAVITY: f32 = 24.0;
const JUMP_VELOCITY: f32 = 8.5;
const WATER_GRAVITY: f32 = 5.0;
const SWIM_VELOCITY: f32 = 4.0;
const SINK_SPEED: f32 = 3.0;
const SWIM_SPEED_FACTOR: f32 = 0.5;

pub struct Game {
    pub terrain: Terrain,
    pub highlight: BlockHighlight,
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub walking: bool,
    pub day_seconds: f32,
    pub sky_seconds: f32,
    pub time_paused: bool,
    pub keys: HashSet<KeyCode>,
    pub selected_material: u32,
    vertical_velocity: f32,
    grounded: bool,
}

impl Game {
    pub fn new() -> Self {
        Self::with_terrain(Terrain::new())
    }

    pub fn with_seed(seed: u32) -> Self {
        Self::with_terrain(Terrain::with_seed(seed))
    }

    fn with_terrain(terrain: Terrain) -> Self {
        let position = Vec3::new(0.0, terrain.ground_surface(0.0, 0.0) + 8.0, 0.0);
        Self {
            terrain,
            highlight: BlockHighlight::new(),
            position,
            yaw: 0.0,
            pitch: 0.0,
            walking: false,
            day_seconds: 0.0,
            sky_seconds: 0.0,
            time_paused: false,
            keys: HashSet::new(),
            selected_material: 3, // Default to stone
            vertical_velocity: 0.0,
            grounded: false,
        }
    }

    pub fn restore_viewpoint(
        &mut self,
        seed: u32,
        position: Vec3,
        yaw: f32,
        pitch: f32,
        day_seconds: f32,
        sky_seconds: f32,
    ) {
        self.terrain.set_seed(seed);
        self.position = position;
        self.yaw = yaw;
        self.pitch = pitch;
        self.day_seconds = day_seconds;
        self.sky_seconds = sky_seconds;
        self.time_paused = true;
        self.walking = false;
        self.vertical_velocity = 0.0;
        self.grounded = false;
    }

    /// Restore a persisted world: seed, edit log, and a fresh spawn.
    pub fn restore_world(&mut self, seed: u32, edits: HashMap<(i32, i32, i32), u8>) {
        self.terrain.restore(seed, edits);
        self.position = Vec3::new(0.0, self.terrain.ground_surface(0.0, 0.0) + 8.0, 0.0);
        self.vertical_velocity = 0.0;
        self.grounded = false;
    }

    pub fn key_pressed(&mut self, key: KeyCode) {
        match key {
            KeyCode::KeyG => {
                self.walking = !self.walking;
                self.vertical_velocity = 0.0;
                self.grounded = false;
            }
            KeyCode::Space if self.walking && self.grounded => {
                self.vertical_velocity = JUMP_VELOCITY;
                self.grounded = false;
            }
            KeyCode::KeyR => {
                self.terrain.regenerate();
                self.position = Vec3::new(0.0, self.terrain.ground_surface(0.0, 0.0) + 8.0, 0.0);
                self.vertical_velocity = 0.0;
                self.grounded = false;
            }
            KeyCode::KeyP => self.time_paused = !self.time_paused,
            KeyCode::Digit1 => self.selected_material = 0, // GrassTop
            KeyCode::Digit2 => self.selected_material = 2, // Dirt
            KeyCode::Digit3 => self.selected_material = 3, // Stone
            KeyCode::Digit4 => self.selected_material = 14, // Sand
            KeyCode::Digit5 => self.selected_material = 15, // Gravel
            KeyCode::Digit6 => self.selected_material = 17, // OakLog
            KeyCode::Digit7 => self.selected_material = 11, // SpruceLog
            KeyCode::Digit8 => self.selected_material = 13, // SpruceLeaves
            KeyCode::Digit9 => self.selected_material = 24, // Torch
            KeyCode::Digit0 => self.selected_material = 23, // Water
            _ => {}
        }
    }

    pub fn mouse_motion(&mut self, dx: f64, dy: f64) {
        const SENSITIVITY: f32 = 0.12;
        self.yaw += dx as f32 * SENSITIVITY;
        self.pitch = (self.pitch - dy as f32 * SENSITIVITY).clamp(-89.0, 89.0);
    }

    pub fn update(&mut self, seconds: f32) {
        if !self.time_paused {
            self.day_seconds = (self.day_seconds + seconds.max(0.0)) % DAY_LENGTH_SECONDS;
            self.sky_seconds += seconds.max(0.0);
        }
        let dt = seconds.min(0.05);
        // Keep voxel data around the player generated so collision and
        // raycasts reflect edits (and never fall through ungenerated chunks).
        self.terrain.ensure_area_around(self.position.x, self.position.z, 1);
        // Evict voxel chunks far from the player so the main-thread cache stays
        // bounded as the player explores instead of growing without limit.
        // Collision (PLAYER_RADIUS 0.28) and raycasts (reach 5.0) only ever
        // touch the player's chunk and immediate neighbours, so a radius-2
        // window is a safe superset of what collision and raycasting need.
        let px = self.position.x.floor() as i32;
        let pz = self.position.z.floor() as i32;
        let (pcx, pcz) = (px.div_euclid(CHUNK_SIZE), pz.div_euclid(CHUNK_SIZE));
        self.terrain.retain_voxels_near(pcx, pcz, 2);
        let forward_input = self.axis(KeyCode::KeyW, KeyCode::KeyS);
        let strafe_input = self.axis(KeyCode::KeyD, KeyCode::KeyA);
        let yaw = self.yaw.to_radians();
        let pitch = self.pitch.to_radians();
        let forward = Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        );
        let right = Vec3::new(yaw.cos(), 0.0, yaw.sin());

        if self.walking {
            let feet_y = self.position.y - EYE_HEIGHT;
            let in_water = self.terrain.is_liquid(
                self.position.x as i32,
                feet_y as i32,
                self.position.z as i32,
            ) || self.terrain.is_liquid(
                self.position.x as i32,
                self.position.y as i32,
                self.position.z as i32,
            );
            let horizontal = (Vec3::new(forward.x, 0.0, forward.z) * forward_input
                + right * strafe_input)
                .normalize_or_zero();
            let speed_factor = if in_water { SWIM_SPEED_FACTOR } else { 1.0 };
            let movement = horizontal * (4.0 * speed_factor * dt);
            if self.can_occupy(
                self.position.x + movement.x,
                self.position.z + movement.z,
                feet_y,
            ) {
                self.position.x += movement.x;
                self.position.z += movement.z;
            } else {
                if self.can_occupy(self.position.x + movement.x, self.position.z, feet_y) {
                    self.position.x += movement.x;
                }
                if self.can_occupy(self.position.x, self.position.z + movement.z, feet_y) {
                    self.position.z += movement.z;
                }
            }

            if in_water {
                self.vertical_velocity -= WATER_GRAVITY * dt;
                if self.keys.contains(&KeyCode::Space) {
                    self.vertical_velocity = SWIM_VELOCITY;
                }
                self.vertical_velocity = self.vertical_velocity.clamp(-SINK_SPEED, SWIM_VELOCITY);
            } else {
                self.vertical_velocity -= GRAVITY * dt;
            }
            self.position.y += self.vertical_velocity * dt;
            // Floor is the support below the feet (within step height), not the
            // column top, so caves and overhangs don't teleport the player up.
            let feet_y = self.position.y - EYE_HEIGHT;
            let floor =
                self.terrain.walk_support(self.position.x, self.position.z, feet_y, MAX_STEP_HEIGHT)
                    + EYE_HEIGHT;
            if self.position.y <= floor {
                self.position.y = floor;
                self.vertical_velocity = 0.0;
                self.grounded = true;
            } else {
                self.grounded = false;
            }
        } else {
            let speed = if self.keys.contains(&KeyCode::ShiftLeft) {
                10.0
            } else {
                1.0
            };
            let movement = (forward * forward_input + right * strafe_input).normalize_or_zero();
            self.position += movement * speed * (20.0 * dt);
        }
    }

    fn axis(&self, positive: KeyCode, negative: KeyCode) -> f32 {
        (self.keys.contains(&positive) as i32 - self.keys.contains(&negative) as i32) as f32
    }

    fn can_occupy(&self, x: f32, z: f32, feet_y: f32) -> bool {
        for dx in [-PLAYER_RADIUS, 0.0, PLAYER_RADIUS] {
            for dz in [-PLAYER_RADIUS, 0.0, PLAYER_RADIUS] {
                if self.terrain.ground_surface(x + dx, z + dz) > feet_y + MAX_STEP_HEIGHT {
                    return false;
                }
            }
        }
        true
    }

    /// Whether the camera is currently submerged.
    pub fn camera_in_water(&self) -> bool {
        self.terrain.is_liquid(
            self.position.x as i32,
            self.position.y as i32,
            self.position.z as i32,
        )
    }

    pub fn forward(&self) -> Vec3 {
        let yaw = self.yaw.to_radians();
        let pitch = self.pitch.to_radians();
        Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        )
    }

    /// Raycast from camera position in look direction, returns hit block position and face normal.
    pub fn raycast(&self, max_distance: f32) -> Option<(Vec3, Vec3)> {
        let origin = self.position;
        let direction = self.forward().normalize();
        
        // Step along ray in small increments
        let step_size = 0.1;
        let steps = (max_distance / step_size) as i32;
        
        for i in 0..steps {
            let t = i as f32 * step_size;
            let point = origin + direction * t;
            
            // Convert to block coordinates (floor to get block index)
            let bx = point.x.floor() as i32;
            let by = point.y.floor() as i32;
            let bz = point.z.floor() as i32;
            
            // Check if this block position is solid
            if self.is_block_solid(bx, by, bz) {
                // Calculate face normal based on which face we hit
                let local = point - Vec3::new(bx as f32, by as f32, bz as f32);
                
                let normal = if local.x < 0.1 {
                    Vec3::new(-1.0, 0.0, 0.0)
                } else if local.x > 0.9 {
                    Vec3::new(1.0, 0.0, 0.0)
                } else if local.y < 0.1 {
                    Vec3::new(0.0, -1.0, 0.0)
                } else if local.y > 0.9 {
                    Vec3::new(0.0, 1.0, 0.0)
                } else if local.z < 0.1 {
                    Vec3::new(0.0, 0.0, -1.0)
                } else {
                    Vec3::new(0.0, 0.0, 1.0)
                };
                
                return Some((Vec3::new(bx as f32, by as f32, bz as f32), normal));
            }
        }
        
        None
    }

    /// Check if a block position is solid (queries voxel world).
    fn is_block_solid(&self, x: i32, y: i32, z: i32) -> bool {
        self.terrain.is_solid(x, y, z)
    }

    /// Whether a block may be placed at this voxel position. Placement is
    /// rejected when the target is the unbreakable bedrock floor or when the
    /// cell intersects the player's occupied column (feet..head at the current
    /// position, radius `PLAYER_RADIUS`), so placing can never overwrite
    /// bedrock or entomb the player.
    pub fn can_place_at(&self, x: i32, y: i32, z: i32) -> bool {
        if voxels::is_bedrock(self.terrain.voxel_at(x, y, z)) {
            return false;
        }
        let feet = self.position.y - EYE_HEIGHT;
        let head = self.position.y;
        let bx = x as f32;
        let by = y as f32;
        let bz = z as f32;
        let overlaps_x =
            self.position.x - PLAYER_RADIUS < bx + 1.0 && bx < self.position.x + PLAYER_RADIUS;
        let overlaps_z =
            self.position.z - PLAYER_RADIUS < bz + 1.0 && bz < self.position.z + PLAYER_RADIUS;
        let overlaps_y = feet < by + 1.0 && by < head;
        !(overlaps_x && overlaps_y && overlaps_z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::terrain::material::Material;

    #[test]
    fn day_clock_wraps_after_ten_minutes() {
        let mut game = Game::new();
        game.update(300.0);
        assert_eq!(game.day_seconds, 300.0);
        game.update(300.0);
        assert_eq!(game.day_seconds, 0.0);
    }

    #[test]
    fn diagonal_flight_has_the_same_speed_as_straight_flight() {
        let mut game = Game::with_seed(42);
        let start = game.position;
        game.keys.insert(KeyCode::KeyW);
        game.update(0.05);
        let straight = game.position.distance(start);

        game.position = start;
        game.keys.insert(KeyCode::KeyD);
        game.update(0.05);
        let diagonal = game.position.distance(start);
        assert!((straight - diagonal).abs() < 0.00001);
    }

    #[test]
    fn block_storage_integration() {
        let mut game = Game::with_seed(42);
        
        // Place a block at world coordinates using voxels
        use crate::terrain::material::Material;
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);
        
        // Should be retrievable
        assert!(game.terrain.is_solid(10, 5, 10));
        
        // Raycast should detect it if looking at it
        game.position = Vec3::new(10.5, 6.0, 12.0);
        game.yaw = 0.0;
        game.pitch = -45.0;
        
        let hit = game.raycast(10.0);
        // Should hit something (terrain or the placed block)
        assert!(hit.is_some());
    }

    #[test]
    fn regenerate_clears_blocks() {
        let mut game = Game::with_seed(42);

        use crate::terrain::material::Material;
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);
        // The player edit is recorded while the world is stable.
        assert_eq!(game.terrain.edits_near(0, 0, 1).len(), 1);

        // Regenerate terrain with a fresh seed.
        game.key_pressed(KeyCode::KeyR);

        // Player edits belong to the old world and must not leak into the new
        // one (is_solid now falls back to the heightmap for ungenerated
        // chunks, so the edit store is the source of truth for edits).
        assert!(game.terrain.edits_near(0, 0, 1).is_empty());
    }

    // --- Placement guards (consolidation Step 1.3 / finding N5) ---

    #[test]
    fn placement_into_bedrock_is_rejected_and_leaves_the_voxel() {
        let mut game = Game::with_seed(42);
        game.terrain.chunk_voxels(0, 0);
        let floor = voxels::WORLD_FLOOR;
        assert_eq!(game.terrain.voxel_at(0, floor, 0), crate::terrain::material::Material::Bedrock as u8);
        // Mirror main.rs: only place when can_place_at allows it.
        if game.can_place_at(0, floor, 0) {
            game.terrain.set_voxel(0, floor, 0, crate::terrain::material::Material::Stone as u8);
        }
        assert_eq!(game.terrain.voxel_at(0, floor, 0), crate::terrain::material::Material::Bedrock as u8);
    }

    #[test]
    fn placement_into_the_own_column_is_rejected() {
        let mut game = Game::with_seed(42);
        game.position = Vec3::new(10.5, 50.0, 10.5);
        let feet = game.position.y - EYE_HEIGHT;
        let by = feet.floor() as i32;
        assert!(!game.can_place_at(10, by, 10));
    }

    #[test]
    fn placement_into_open_air_is_allowed() {
        let mut game = Game::with_seed(42);
        game.terrain.chunk_voxels(0, 0);
        game.position = Vec3::new(10.5, 50.0, 10.5);
        assert_eq!(game.terrain.voxel_at(40, 170, 40), voxels::AIR);
        assert!(game.can_place_at(40, 170, 40));
    }

    // --- Walking-physics floor scenarios (consolidation Step 3.1 / finding N1) ---

    /// A game whose chunk (0, 0) is generated then cleared to air, so tests can
    /// craft isolated floors, ceilings, and overhangs and see exactly what the
    /// walking physics observes.
    fn cleared_game() -> Game {
        let mut game = Game::with_seed(42);
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in voxels::WORLD_FLOOR..voxels::WORLD_CEIL {
                    voxels.set(x, y, z, voxels::AIR);
                }
            }
        }
        game
    }

    fn solid_layer(game: &mut Game, y: i32) {
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                voxels.set(x, y, z, Material::Stone as u8);
            }
        }
    }

    #[test]
    fn walking_in_a_cave_rests_on_the_cave_floor() {
        let mut game = cleared_game();
        // A cave: solid floor at y=10 and a ceiling at y=14. The column top is
        // the ceiling, but the feet must rest on the floor below, not teleport up.
        solid_layer(&mut game, 10);
        solid_layer(&mut game, 14);
        game.walking = true;
        game.position = Vec3::new(0.5, 12.7, 0.5); // feet at 11.0
        game.update(0.05);
        assert!(game.grounded, "player should be grounded on the cave floor");
        assert!(
            (game.position.y - 12.7).abs() < 0.1,
            "player should rest on the cave floor, not the surface; got y={}",
            game.position.y
        );
    }

    #[test]
    fn standing_on_flat_ground_is_unchanged() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        game.walking = true;
        game.position = Vec3::new(0.5, 12.7, 0.5); // feet at 11.0 = floor top
        game.update(0.05);
        assert!(game.grounded);
        assert!(
            (game.position.y - 12.7).abs() < 0.1,
            "flat-ground standing unchanged; got y={}",
            game.position.y
        );
    }

    #[test]
    fn walking_under_an_overhang_is_unchanged() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        // An overhang above the head: it must neither lift nor block the player.
        solid_layer(&mut game, 13);
        game.walking = true;
        game.position = Vec3::new(0.5, 12.7, 0.5);
        game.update(0.05);
        assert!(game.grounded);
        assert!(
            (game.position.y - 12.7).abs() < 0.1,
            "an overhang should not change standing; got y={}",
            game.position.y
        );
    }

    #[test]
    fn falling_from_a_ledge_lands_on_the_ground_below() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        game.walking = true;
        game.position = Vec3::new(0.5, 30.0, 0.5); // high above the floor
        game.vertical_velocity = 0.0;
        for _ in 0..200 {
            game.update(0.05);
        }
        assert!(game.grounded, "player should land on the ground");
        assert!(
            (game.position.y - 12.7).abs() < 0.1,
            "player should land on the ground below; got y={}",
            game.position.y
        );
    }
}

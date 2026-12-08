use std::collections::{HashMap, HashSet};

use glam::Vec3;
use winit::keyboard::KeyCode;

use crate::terrain::{voxels, Terrain, CHUNK_SIZE};
use crate::voxel_stream::VoxelStream;

pub mod highlight;
pub use highlight::BlockHighlight;

pub const DAY_LENGTH_SECONDS: f32 = 600.0;
const EYE_HEIGHT: f32 = 1.7;
const PLAYER_RADIUS: f32 = 0.28;
const MAX_STEP_HEIGHT: f32 = 1.0;
/// Step allowance while swimming: lets a player climb out of water onto
/// beach-band land (heights up to SEA_LEVEL + 2) instead of being stuck at the
/// shore (consolidation finding N2 / Step 3.3).
const WATER_STEP_HEIGHT: f32 = 2.5;
/// Small vertical padding on the walking collision AABB above the head.
const COLLISION_MARGIN: f32 = 0.1;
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
    voxel_stream: VoxelStream,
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
            voxel_stream: VoxelStream::new(),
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
        // Voxel streaming replaces the synchronous ensure_area_around (master
        // plan Step 1): drain completed chunks — the edit map is replayed at
        // insert — then request the nearest missing chunk of the radius-1
        // physics window. Physics falls back to the heightmap for chunks not
        // yet generated (foot-aware in walk_support, never lifting more than a
        // step), so the worker never stalls the main thread.
        self.voxel_stream.drain(&mut self.terrain);
        self.voxel_stream
            .request(&self.terrain, self.position.x, self.position.z);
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
            // A swimming player gets a larger step allowance so they can climb
            // out of water onto beach-band land instead of being stuck at the
            // shore (consolidation finding N2 / Step 3.3).
            let step_height = if in_water {
                WATER_STEP_HEIGHT
            } else {
                MAX_STEP_HEIGHT
            };
            let movement = horizontal * (4.0 * speed_factor * dt);
            if self.can_occupy(
                self.position.x + movement.x,
                self.position.z + movement.z,
                feet_y,
                step_height,
            ) {
                self.position.x += movement.x;
                self.position.z += movement.z;
            } else {
                if self.can_occupy(
                    self.position.x + movement.x,
                    self.position.z,
                    feet_y,
                    step_height,
                ) {
                    self.position.x += movement.x;
                }
                if self.can_occupy(
                    self.position.x,
                    self.position.z + movement.z,
                    feet_y,
                    step_height,
                ) {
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
            // The feet level is the pre-gravity one captured above: gravity drops
            // the feet a fraction below the support each frame, which would push
            // a one-block step's top past the step limit and make the climb fail.
            let floor =
                self.terrain
                    .walk_support(self.position.x, self.position.z, feet_y, step_height)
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

    /// Whether the player's body (horizontal radius `PLAYER_RADIUS`, vertical
    /// `feet_y .. feet_y + EYE_HEIGHT`) can occupy the destination. Collides
    /// against actual solid voxels, not column tops, so caves and overhangs are
    /// walkable (consolidation finding N1 / Step 3.2). Liquids and air never
    /// block. `step_height` is the land step or the larger water step while
    /// swimming (Step 3.3).
    ///
    /// Candidate-lift model (master plan Step 2a / finding D2): compute the
    /// candidate lift at the destination — the highest support across all
    /// destination columns, capped by the step limit (a tall column's
    /// over-limit top is never used) — then check the destination body at the
    /// lifted feet level for solid intersection; block if it intersects. This
    /// climbs 1-block steps at every height (the epsilon-stuck fix), blocks
    /// entry into a sheer cliff (the player stays in the water instead of being
    /// embedded), and still climbs a 2-block beach (the lift lands on the beach
    /// top with headroom).
    fn can_occupy(&self, x: f32, z: f32, feet_y: f32, step_height: f32) -> bool {
        let step_limit = feet_y + step_height + crate::terrain::STEP_EPSILON;
        let min_bx = (x - PLAYER_RADIUS).floor() as i32;
        let max_bx = (x + PLAYER_RADIUS).floor() as i32;
        let min_bz = (z - PLAYER_RADIUS).floor() as i32;
        let max_bz = (z + PLAYER_RADIUS).floor() as i32;

        // Candidate lift: max support across all destination columns, never
        // below the current feet (a step only lifts; drops are walk_support's).
        let mut lift = feet_y;
        for bx in min_bx..=max_bx {
            for bz in min_bz..=max_bz {
                lift = lift.max(self.terrain.column_support(bx, bz, step_limit));
            }
        }

        // Body check at the lifted feet level: any solid cell the lifted body
        // would intersect blocks the move.
        let head = lift + EYE_HEIGHT;
        let min_by = lift.floor() as i32;
        let max_by = (head + COLLISION_MARGIN).floor() as i32;
        for bx in min_bx..=max_bx {
            for bz in min_bz..=max_bz {
                for by in min_by..=max_by {
                    if self.terrain.is_solid(bx, by, bz) {
                        return false;
                    }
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

    /// Raycast from camera position in look direction, returns hit block
    /// position and face normal. The normal comes from the block face the ray
    /// crossed between successive samples (consolidation Step 6.1 / finding
    /// N5): the changed axis plus the movement direction is the face, so
    /// diagonal approaches yield a sane single-axis normal and placement can
    /// never target the hit block itself.
    pub fn raycast(&self, max_distance: f32) -> Option<(Vec3, Vec3)> {
        let origin = self.position;
        let direction = self.forward().normalize();

        // Step along the ray in small increments. Blocks are 1.0 wide and each
        // step moves at most 0.1 per axis, so no block is skipped.
        let step_size = 0.1;
        let steps = (max_distance / step_size) as i32;

        let mut prev = (
            origin.x.floor() as i32,
            origin.y.floor() as i32,
            origin.z.floor() as i32,
        );

        for i in 0..steps {
            let t = i as f32 * step_size;
            let point = origin + direction * t;
            let cur = (
                point.x.floor() as i32,
                point.y.floor() as i32,
                point.z.floor() as i32,
            );

            if cur != prev {
                // The ray crossed a block face between samples: the face is
                // the plane between prev and cur, and the normal points back
                // along the movement. When one step clipped a corner and two
                // axes changed, the latest crossing is the entry face.
                let mut normal = Vec3::new(0.0, 0.0, 0.0);
                let mut latest = f32::NEG_INFINITY;
                for axis in 0..3 {
                    let (delta, cur_c, origin_c, dir_c) = match axis {
                        0 => (cur.0 - prev.0, cur.0, origin.x, direction.x),
                        1 => (cur.1 - prev.1, cur.1, origin.y, direction.y),
                        _ => (cur.2 - prev.2, cur.2, origin.z, direction.z),
                    };
                    if delta == 0 {
                        continue; // axis did not change; no face crossed
                    }
                    // Moving positive crosses the plane at the cur-side edge;
                    // moving negative crosses at the prev-side edge.
                    let boundary = if delta > 0 {
                        cur_c as f32
                    } else {
                        cur_c as f32 + 1.0
                    };
                    let crossing = (boundary - origin_c) / dir_c;
                    if crossing > latest {
                        latest = crossing;
                        let sign = if delta > 0 { -1.0 } else { 1.0 };
                        normal = match axis {
                            0 => Vec3::new(sign, 0.0, 0.0),
                            1 => Vec3::new(0.0, sign, 0.0),
                            _ => Vec3::new(0.0, 0.0, sign),
                        };
                    }
                }

                if self.is_block_solid(cur.0, cur.1, cur.2) {
                    return Some((Vec3::new(cur.0 as f32, cur.1 as f32, cur.2 as f32), normal));
                }
            }

            prev = cur;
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
    use std::time::Instant;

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
        assert_eq!(
            game.terrain.voxel_at(0, floor, 0),
            crate::terrain::material::Material::Bedrock as u8
        );
        // Mirror main.rs: only place when can_place_at allows it.
        if game.can_place_at(0, floor, 0) {
            game.terrain
                .set_voxel(0, floor, 0, crate::terrain::material::Material::Stone as u8);
        }
        assert_eq!(
            game.terrain.voxel_at(0, floor, 0),
            crate::terrain::material::Material::Bedrock as u8
        );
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

    // --- Raycast face normals (consolidation Step 6.1 / finding N5) ---

    /// A cleared game with a single isolated stone block at (32, 30, 32), so
    /// raycasts observe exactly one hit target. All cameras stay inside
    /// chunk (0, 0).
    fn raycast_scene() -> Game {
        let mut game = cleared_game();
        game.terrain.set_voxel(32, 30, 32, Material::Stone as u8);
        game
    }

    fn assert_single_axis(normal: Vec3) {
        let non_zero = (normal.x.abs() > 0.5) as u8
            + (normal.y.abs() > 0.5) as u8
            + (normal.z.abs() > 0.5) as u8;
        assert_eq!(non_zero, 1, "normal must be a single axis, got {normal:?}");
    }

    #[test]
    fn ray_from_the_plus_z_side_hits_the_plus_z_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(32.5, 30.5, 35.5);
        game.yaw = 0.0; // forward = -z
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(0.0, 0.0, 1.0));
    }

    #[test]
    fn ray_from_the_minus_z_side_hits_the_minus_z_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(32.5, 30.5, 29.5);
        game.yaw = 180.0; // forward = +z
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(0.0, 0.0, -1.0));
    }

    #[test]
    fn ray_from_the_plus_x_side_hits_the_plus_x_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(35.5, 30.5, 32.5);
        game.yaw = -90.0; // forward = -x
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn ray_from_the_minus_x_side_hits_the_minus_x_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(29.5, 30.5, 32.5);
        game.yaw = 90.0; // forward = +x
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(-1.0, 0.0, 0.0));
    }

    #[test]
    fn ray_from_above_hits_the_top_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(32.5, 33.5, 32.5);
        game.yaw = 0.0;
        game.pitch = -90.0; // forward = -y
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(0.0, 1.0, 0.0));
    }

    #[test]
    fn ray_from_below_hits_the_bottom_face() {
        let mut game = raycast_scene();
        game.position = Vec3::new(32.5, 27.5, 32.5);
        game.yaw = 0.0;
        game.pitch = 90.0; // forward = +y
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(0.0, -1.0, 0.0));
    }

    #[test]
    fn diagonal_approach_returns_a_sane_single_axis_normal() {
        let mut game = raycast_scene();
        // Exact 45-degree corner approach in xz: the ray clips the block's
        // corner, so one 0.1 step changes two axes. The normal must still be
        // a single axis and placement must land on an adjacent air cell.
        game.position = Vec3::new(35.5, 30.5, 35.5);
        game.yaw = -45.0;
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_single_axis(normal);
        let target = hit + normal;
        assert_ne!(target, hit, "placement must never target the hit block");
        assert_eq!(
            game.terrain
                .voxel_at(target.x as i32, target.y as i32, target.z as i32),
            voxels::AIR
        );
    }

    #[test]
    fn diagonal_approach_normal_is_the_face_crossed_last() {
        let mut game = raycast_scene();
        // Aim at (32.9, 30.5, 32.9) from (35.5, 30.5, 35.6): the ray crosses
        // the x=33 plane a hair before the z=33 plane, but both crossings land
        // in the same 0.1 step, and the z crossing is the one that actually
        // enters the target block — the normal must be +z.
        game.position = Vec3::new(35.5, 30.5, 35.6);
        game.yaw = (-2.6f32).atan2(2.7f32).to_degrees();
        game.pitch = 0.0;
        let (hit, normal) = game.raycast(10.0).expect("ray should hit the block");
        assert_eq!(hit, Vec3::new(32.0, 30.0, 32.0));
        assert_eq!(normal, Vec3::new(0.0, 0.0, 1.0));
    }

    // --- Placement against the corrected face (Step 6.2) ---

    #[test]
    fn side_hit_places_in_the_adjacent_cell_not_the_hit_cell() {
        let mut game = raycast_scene();
        game.position = Vec3::new(35.5, 30.5, 32.5);
        game.yaw = -90.0; // forward = -x
        game.pitch = 0.0;
        let (block_pos, normal) = game.raycast(5.0).expect("ray should hit the block");

        // Mirror main.rs exactly: target = hit + normal, guarded by can_place_at.
        let bx = (block_pos.x + normal.x) as i32;
        let by = (block_pos.y + normal.y) as i32;
        let bz = (block_pos.z + normal.z) as i32;
        assert_ne!(
            Vec3::new(bx as f32, by as f32, bz as f32),
            block_pos,
            "placement must never target the hit cell"
        );
        assert!(
            game.can_place_at(bx, by, bz),
            "the adjacent air cell is placeable"
        );
        game.terrain.set_voxel(bx, by, bz, Material::Stone as u8);

        // The adjacent cell now holds the block; the hit cell and the cell
        // behind it are untouched.
        assert_eq!(game.terrain.voxel_at(bx, by, bz), Material::Stone as u8);
        assert_eq!(game.terrain.voxel_at(32, 30, 32), Material::Stone as u8);
        assert_eq!(game.terrain.voxel_at(31, 30, 32), voxels::AIR);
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

    // --- Voxel-body horizontal collision (consolidation Step 3.2 / finding N1) ---

    #[test]
    fn walking_horizontally_inside_a_cave_works() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10); // floor
        solid_layer(&mut game, 14); // ceiling, above the head
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5);
        game.keys.insert(KeyCode::KeyW);
        game.update(0.05);
        assert!(
            game.position.z < 32.5,
            "player should walk inside the cave, not be blocked by the column top"
        );
    }

    #[test]
    fn walking_under_an_overhang_works() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10); // ground
        solid_layer(&mut game, 13); // overhang above the head
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5);
        game.keys.insert(KeyCode::KeyW);
        game.update(0.05);
        assert!(
            game.position.z < 32.5,
            "player should walk under the overhang, not be blocked by it"
        );
    }

    #[test]
    fn a_two_block_wall_blocks() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10); // floor
                                    // A 2-block-tall wall across the path at z=30.
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            voxels.set(x, 11, 30, Material::Stone as u8);
            voxels.set(x, 12, 30, Material::Stone as u8);
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 31.4); // just short of the wall
        game.keys.insert(KeyCode::KeyW);
        game.update(0.05);
        assert!(
            game.position.z > 31.0,
            "a 2-block wall should block; got z={}",
            game.position.z
        );
    }

    #[test]
    fn a_one_block_step_is_auto_climbed() {
        let mut game = cleared_game();
        let voxels = game.terrain.chunk_voxels(0, 0);
        // Lower ground (z >= 31) at y=10; higher ground (z < 31) at y=11, a
        // one-block step up.
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let floor_y = if z >= 31 { 10 } else { 11 };
                voxels.set(x, floor_y, z, Material::Stone as u8);
            }
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 33.0); // feet 11, lower ground
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..40 {
            game.update(0.05);
        }
        assert!(
            game.position.z < 31.0,
            "player should cross onto the higher ground; got z={}",
            game.position.z
        );
        assert!(
            (game.position.y - 13.7).abs() < 0.2,
            "player should stand at the higher ground level; got y={}",
            game.position.y
        );
    }

    /// Epsilon sweep (master plan Step 2a acceptance 1): for every height in
    /// -100..=100, craft a 1-block step and walk up it; collect the heights
    /// where the player is permanently stuck. Pre-fix the stuck set is exactly
    /// {3, 63} — heights 4/64 also snap the feet below the integer, but the
    /// feet+1.0 step-limit addition rounds back up, so they stay climbable (a
    /// failure at 4/64 would mean a mis-built scene, not a real stuck).
    /// Post-fix: 0 stuck heights at both timesteps.
    fn stuck_step_heights(dt: f32, frames: u32) -> Vec<i32> {
        let mut stuck = Vec::new();
        for h in -100..=100 {
            let mut game = cleared_game();
            let voxels = game.terrain.chunk_voxels(0, 0);
            // Lower ground (z >= 31) with top h; higher ground (z < 31) with
            // top h + 1 — a one-block step up at every height.
            for x in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    let floor_y = if z >= 31 { h - 1 } else { h };
                    voxels.set(x, floor_y, z, Material::Stone as u8);
                }
            }
            game.walking = true;
            game.position = Vec3::new(32.5, h as f32 + EYE_HEIGHT, 33.0); // feet h
            game.keys.insert(KeyCode::KeyW);
            for _ in 0..frames {
                game.update(dt);
            }
            if game.position.z >= 31.0 {
                stuck.push(h);
            }
        }
        stuck
    }

    #[test]
    fn one_block_step_climbs_at_every_height() {
        let clamped = stuck_step_heights(0.05, 40);
        let fps60 = stuck_step_heights(1.0 / 60.0, 120);
        println!("stuck heights at dt=0.05: {clamped:?}");
        println!("stuck heights at 60 fps: {fps60:?}");
        assert!(
            clamped.is_empty(),
            "permanently stuck at dt=0.05 for heights {clamped:?}"
        );
        assert!(
            fps60.is_empty(),
            "permanently stuck at 60 fps for heights {fps60:?}"
        );
    }

    #[test]
    fn water_does_not_block_movement() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10); // floor
                                    // Fill the space above the floor with water (a liquid, never solid).
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in 11..=13 {
                    voxels.set(x, y, z, Material::Water as u8);
                }
            }
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5);
        game.keys.insert(KeyCode::KeyW);
        game.update(0.05);
        assert!(
            game.position.z < 32.5,
            "water should not block movement; got z={}",
            game.position.z
        );
    }

    // --- Water exit (consolidation Step 3.3 / finding N2) ---

    /// A cleared chunk shaped as a pool beside a shore column: a stone bed at
    /// y=-10, water filling y in -9..=0 for x < 32, and sand for x >= 32 up to
    /// `shore_top` (the shore's topmost sand block). The player starts in the
    /// pool near the shore, facing it, holding Space + W.
    fn pool_and_shore(shore_top: i32) -> Game {
        let mut game = cleared_game();
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                voxels.set(x, -10, z, Material::Stone as u8);
                if x < 32 {
                    for y in -9..=0 {
                        voxels.set(x, y, z, Material::Water as u8);
                    }
                } else {
                    for y in -9..=shore_top {
                        voxels.set(x, y, z, Material::Sand as u8);
                    }
                }
            }
        }
        game.walking = true;
        game.position = Vec3::new(30.5, 1.2, 32.5); // feet at -0.5, in the pool
        game.yaw = 90.0; // W swims toward +x, the shore
        game.pitch = 0.0;
        game.keys.insert(KeyCode::Space);
        game.keys.insert(KeyCode::KeyW);
        game
    }

    /// Assert the player's body AABB (radius `PLAYER_RADIUS`, vertical
    /// `feet .. head`) never intersects a solid voxel (master plan Step 2a
    /// criterion 3). Only GENERATED chunks are checked: for an ungenerated
    /// neighbour, `is_solid` falls back to the heightmap and reports "solid
    /// below the surface", which would false-positive at a chunk border with no
    /// real voxel. The body is shrunk by `EMBED_TOLERANCE` so the epsilon foot
    /// sliver (feet landing a hair below the integer, e.g. 2.9999998) does not
    /// false-positive against the solid support cell directly below.
    fn assert_not_embedded(game: &Game) {
        const EMBED_TOLERANCE: f32 = 1e-3;
        let feet = game.position.y - EYE_HEIGHT;
        let head = game.position.y;
        let min_bx = (game.position.x - PLAYER_RADIUS + EMBED_TOLERANCE).floor() as i32;
        let max_bx = (game.position.x + PLAYER_RADIUS - EMBED_TOLERANCE).floor() as i32;
        let min_bz = (game.position.z - PLAYER_RADIUS + EMBED_TOLERANCE).floor() as i32;
        let max_bz = (game.position.z + PLAYER_RADIUS - EMBED_TOLERANCE).floor() as i32;
        let min_by = (feet + EMBED_TOLERANCE).floor() as i32;
        let max_by = (head - EMBED_TOLERANCE).floor() as i32;
        for bx in min_bx..=max_bx {
            for bz in min_bz..=max_bz {
                let (cx, cz) = (bx.div_euclid(CHUNK_SIZE), bz.div_euclid(CHUNK_SIZE));
                if let Some(voxels) = game.terrain.get_voxels(cx, cz) {
                    let lx = bx.rem_euclid(CHUNK_SIZE);
                    let lz = bz.rem_euclid(CHUNK_SIZE);
                    for by in min_by..=max_by {
                        assert!(
                            !voxels.is_solid(lx, by, lz),
                            "player embedded in solid at ({bx}, {by}, {bz}); position {:?}",
                            game.position
                        );
                    }
                }
            }
        }
    }

    /// Robust never-embedded check for sims that include 1-block step climbs:
    /// the voxels at the player's core (center-xz column, feet-to-head range)
    /// must not be solid. Only generated chunks are checked (the heightmap
    /// fallback for ungenerated neighbours would false-positive at a border).
    ///
    /// Why the core and not the full AABB: a player legitimately climbing a
    /// 1-block step has their AABB edge transiently clip the step's side cell
    /// for a frame before `walk_support` lifts them onto it — measured on real
    /// terrain (shoreline x=652.9 clipping the step at x=653) and in the beach
    /// scenario. The full-AABB check false-positives on that benign clip. The
    /// player's core stays in the open column during a climb, so checking it is
    /// the meaningful "is the player inside solid" test, and it still catches
    /// the D2 embed class (the player lifted into a solid column, core inside
    /// it). The feet sliver is excluded by the tolerance (feet can land a hair
    /// below the integer, e.g. 2.9999998, against the solid support below).
    fn assert_core_not_embedded(game: &Game) {
        const EMBED_TOLERANCE: f32 = 1e-3;
        let feet = game.position.y - EYE_HEIGHT;
        let head = game.position.y;
        let bx = game.position.x.floor() as i32;
        let bz = game.position.z.floor() as i32;
        let min_by = (feet + EMBED_TOLERANCE).floor() as i32;
        let max_by = (head - EMBED_TOLERANCE).floor() as i32;
        let (cx, cz) = (bx.div_euclid(CHUNK_SIZE), bz.div_euclid(CHUNK_SIZE));
        if let Some(voxels) = game.terrain.get_voxels(cx, cz) {
            let lx = bx.rem_euclid(CHUNK_SIZE);
            let lz = bz.rem_euclid(CHUNK_SIZE);
            for by in min_by..=max_by {
                assert!(
                    !voxels.is_solid(lx, by, lz),
                    "player core embedded in solid at ({bx}, {by}, {bz}); position {:?}",
                    game.position
                );
            }
        }
    }

    #[test]
    fn swimmer_climbs_out_onto_a_beach() {
        let mut game = pool_and_shore(2); // shore top face at 3
        for _ in 0..300 {
            game.update(0.05);
        }
        assert!(
            game.position.x > 32.0,
            "player should reach the shore; got x={}",
            game.position.x
        );
        assert!(
            (game.position.y - (3.0 + EYE_HEIGHT)).abs() < 0.3,
            "player should stand on the shore top; got y={}",
            game.position.y
        );
    }

    #[test]
    fn a_deep_water_cliff_stays_unclimbable() {
        let mut game = pool_and_shore(4); // cliff top face at 5, 4 above the pool
        for frame in 0..300 {
            game.update(0.05);
            // Never-embedded invariant (master plan Step 2a criterion 3): the
            // masked pre-fix bug left the player embedded in the sand column
            // (feet 3.0, body overlapping solid cells y=3 and y=4) while the
            // old assertion only checked y < 5.7 and never saw it.
            assert_not_embedded(&game);
            // Never enter the cliff column: the player's AABB stays clear of
            // the cliff face at x=32.
            assert!(
                game.position.x + PLAYER_RADIUS <= 32.0 + 1e-3,
                "frame {frame}: player entered the cliff column; x={}",
                game.position.x
            );
        }
        // Never reach the cliff top (top face 5): the player stays in the water.
        assert!(
            game.position.y - EYE_HEIGHT < 5.0,
            "player reached the cliff top; feet={}",
            game.position.y - EYE_HEIGHT
        );
        // The player cannot scale a 4-block cliff; they stay in the water.
        assert!(
            game.position.y < 4.0 + EYE_HEIGHT,
            "a 4-block cliff should be unclimbable; got y={}",
            game.position.y
        );
    }

    #[test]
    fn player_never_embedded_in_physics_scenarios() {
        // Master plan Step 2a criterion 3: across physics scenario sims, the
        // player's body AABB never intersects a solid voxel at any frame. Only
        // generated voxels are checked — the heightmap fallback for ungenerated
        // neighbours reports "solid below the surface" and would false-positive
        // at a chunk border (the plan's caveat).
        //
        // Scope: step climbing and beach climb-out have an inherent 1-2 frame
        // AABB edge clip during the lift (the player's box edge reaches the
        // ledge / beach column before walk_support lifts them clear). Those sims
        // are verified not to be stuck by their outcome assertions
        // (a_one_block_step_is_auto_climbed, swimmer_climbs_out_onto_a_beach),
        // so they are not run under this strict per-frame full-AABB check. The
        // scenarios below keep the player clear of solid columns.

        // Flat ground: walk across a flat floor.
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5);
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..120 {
            game.update(0.05);
            assert_not_embedded(&game);
        }

        // Cave: floor at 10, ceiling at 14 (above the head); walk inside.
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        solid_layer(&mut game, 14);
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5);
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..120 {
            game.update(0.05);
            assert_not_embedded(&game);
        }

        // Two-block wall: walk into it; blocked, never embedded.
        let mut game = cleared_game();
        solid_layer(&mut game, 10);
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            voxels.set(x, 11, 30, Material::Stone as u8);
            voxels.set(x, 12, 30, Material::Stone as u8);
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 31.4);
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..120 {
            game.update(0.05);
            assert_not_embedded(&game);
        }

        // Water cliff: swim into a 4-block cliff; stay in the water.
        let mut game = pool_and_shore(4);
        for _ in 0..200 {
            game.update(0.05);
            assert_not_embedded(&game);
        }
    }

    // --- Swim-physics invariants (consolidation Step 3.4 / finding g) ---
    // Tests only; the swim constants themselves are unchanged.

    /// A game in a deep water column: a stone bed at y=-30 and water filling
    /// y in -29..=water_top, with the player placed at `feet_y`.
    fn deep_pool(feet_y: f32, water_top: i32) -> Game {
        let mut game = cleared_game();
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                voxels.set(x, -30, z, Material::Stone as u8);
                for y in -29..=water_top {
                    voxels.set(x, y, z, Material::Water as u8);
                }
            }
        }
        game.walking = true;
        game.position = Vec3::new(32.5, feet_y + EYE_HEIGHT, 32.5);
        game
    }

    #[test]
    fn swim_up_speed_is_bounded_by_swim_velocity() {
        let mut game = deep_pool(-10.0, 20);
        game.keys.insert(KeyCode::Space);
        let before = game.position.y;
        game.update(0.05);
        let rise = game.position.y - before;
        assert!(rise > 0.0, "player should rise while swimming up");
        assert!(
            rise <= SWIM_VELOCITY * 0.05 + 0.001,
            "swim-up rise {rise} exceeds SWIM_VELOCITY * dt"
        );
    }

    #[test]
    fn sink_speed_is_clamped_at_sink_speed() {
        let mut game = deep_pool(-10.0, 20);
        // Sink until the vertical velocity reaches the clamp.
        for _ in 0..60 {
            game.update(0.05);
        }
        let before = game.position.y;
        game.update(0.05);
        let sink = before - game.position.y;
        assert!(sink > 0.0, "player should sink");
        assert!(
            sink <= SINK_SPEED * 0.05 + 0.001,
            "sink rate {sink} exceeds SINK_SPEED * dt"
        );
    }

    #[test]
    fn player_never_sinks_through_the_floor() {
        let mut game = cleared_game();
        solid_layer(&mut game, 10); // bed
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                voxels.set(x, 11, z, Material::Water as u8); // shallow water over the bed
            }
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 12.7, 32.5); // feet at 11, in shallow water
        for _ in 0..200 {
            game.update(0.05);
        }
        assert!(
            game.position.y >= 12.7 - 0.1,
            "player sank through the floor; got y={}",
            game.position.y
        );
    }

    #[test]
    fn surface_bobbing_is_stable_over_100_seconds() {
        // Waterline at y=1 (water fills y <= 0); the player starts just below it.
        let mut game = deep_pool(-0.5, 0);
        game.keys.insert(KeyCode::Space);
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for _ in 0..2000 {
            game.update(0.05);
            min_y = min_y.min(game.position.y);
            max_y = max_y.max(game.position.y);
        }
        // The player bobs around the surface (waterline y=1, eyes ~2.7). They
        // must not sink toward the bed (-30) or fly away: bounded bobbing.
        assert!(
            max_y - min_y < 5.0,
            "bobbing unstable; range {}",
            max_y - min_y
        );
        assert!(min_y > -5.0, "player sank too deep; min_y={}", min_y);
        assert!(max_y < 10.0, "player flew too high; max_y={}", max_y);
    }

    #[test]
    fn falling_into_water_engages_swim_physics() {
        // Water fills y in -29..=10 (surface block at y=10) over a stone bed at
        // -30; the player starts in air above it and falls in — the §6 item-1
        // transition "fall into a flooded column -> in-water physics engages".
        let mut game = cleared_game();
        let voxels = game.terrain.chunk_voxels(0, 0);
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                voxels.set(x, -30, z, Material::Stone as u8);
                for y in -29..=10 {
                    voxels.set(x, y, z, Material::Water as u8);
                }
            }
        }
        game.walking = true;
        game.position = Vec3::new(32.5, 20.0 + EYE_HEIGHT, 32.5); // feet at 20, in air
        assert!(
            !game.camera_in_water(),
            "player starts above the water in air"
        );

        // Fall until the camera enters the water.
        let mut entered = false;
        for _ in 0..200 {
            game.update(0.05);
            if game.camera_in_water() {
                entered = true;
                break;
            }
        }
        assert!(
            entered,
            "a player falling into a flooded column should enter the water"
        );

        // In-water physics is engaged: the vertical velocity is held within the
        // swim clamps (water gravity + sink/swim limits), not land free-fall.
        assert!(game.camera_in_water());
        assert!(
            game.vertical_velocity >= -SINK_SPEED - 0.001
                && game.vertical_velocity <= SWIM_VELOCITY + 0.001,
            "in-water velocity should stay within the swim clamps; got {}",
            game.vertical_velocity
        );
    }

    // --- Owner's world (master plan Step 2c) ---

    const OWNER_SEED: u32 = 2644525440;

    /// The owner's persisted edit log (world.bwv — untracked, the owner's live
    /// file): 4 AIR digs and 14 Stone placements around the dug pocket at
    /// (715, 634). Embedded so the scenario tests are self-contained and do not
    /// depend on the live file being present.
    fn owner_edits() -> HashMap<(i32, i32, i32), u8> {
        let mut edits = HashMap::new();
        edits.insert((706, 39, 635), voxels::AIR);
        edits.insert((715, 37, 634), voxels::AIR);
        edits.insert((715, 38, 633), voxels::AIR);
        edits.insert((715, 38, 634), voxels::AIR);
        for &(x, y, z) in &[
            (715, 38, 635),
            (715, 39, 635),
            (715, 40, 635),
            (716, 40, 634),
            (716, 40, 635),
            (717, 40, 634),
            (717, 41, 634),
            (717, 42, 634),
            (717, 43, 634),
            (717, 44, 634),
            (717, 45, 634),
            (717, 46, 634),
            (717, 47, 634),
            (717, 48, 634),
        ] {
            edits.insert((x, y, z), Material::Stone as u8);
        }
        edits
    }

    fn owner_game() -> Game {
        let mut game = Game::with_seed(OWNER_SEED);
        game.restore_world(OWNER_SEED, owner_edits());
        game
    }

    /// Generate the 3x3 chunk neighborhood around a world position so the
    /// scenario physics has real voxels (not the heightmap fallback) and the
    /// never-embedded check has no ungenerated-neighbour false positives.
    fn generate_nearby(game: &mut Game, center_x: f32, center_z: f32) {
        let cx = (center_x.floor() as i32).div_euclid(CHUNK_SIZE);
        let cz = (center_z.floor() as i32).div_euclid(CHUNK_SIZE);
        for dx in -1..=1 {
            for dz in -1..=1 {
                game.terrain.chunk_voxels(cx + dx, cz + dz);
            }
        }
    }

    #[test]
    fn real_terrain_shoreline_step_climbs() {
        // Master plan Step 2a criterion 4 / Step 2c: the owner's shoreline at
        // seed 2644525440 is where the epsilon-stuck bug froze the player
        // (x≈652.7, feet 2.9999998, height 3) walking +x along z=634. The
        // terrain there rises one block at x=653 (height 2 -> 3). Post-fix the
        // 1-block step at height 3 climbs; pre-fix it is a permanent wall.
        let mut game = owner_game();
        generate_nearby(&mut game, 652.5, 634.5);
        game.walking = true;
        // x=652 is height 2 (top 3); spawn on it — feet 3, the epsilon-stuck
        // height.
        let surface = game.terrain.ground_surface(652.5, 634.5);
        game.position = Vec3::new(652.5, surface + EYE_HEIGHT, 634.5);
        game.yaw = 90.0; // forward = +x
        game.pitch = 0.0;
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..40 {
            game.update(0.05);
            // Core check: the player climbs 1-block steps here, and the full
            // AABB transiently clips the step's side cell during the lift.
            assert_core_not_embedded(&game);
        }
        assert!(
            game.position.x > 653.5,
            "player should climb the height-3 step past x=653.5 (epsilon-stuck regression); got x={}",
            game.position.x
        );
    }

    #[test]
    fn real_terrain_pocket_lands_on_floor() {
        // Master plan Step 2c: walk from the hillside into the owner's dug
        // pocket at (715, 634), land on the pocket floor, no embedding. The
        // pocket is open to sky (dug through the surface); its floor top is 37.
        // Spawned east of the spruce trunk at (705, 634) so the legitimate tree
        // obstacle is not in the path (the plan's feasibility note).
        let mut game = owner_game();
        generate_nearby(&mut game, 712.5, 634.5);
        game.walking = true;
        let surface = game.terrain.ground_surface(712.5, 634.5);
        game.position = Vec3::new(712.5, surface + EYE_HEIGHT, 634.5);
        game.yaw = 90.0; // forward = +x, toward the pocket
        game.pitch = 0.0;
        game.keys.insert(KeyCode::KeyW);
        for _ in 0..60 {
            game.update(0.05);
            // Core check: the walk includes a 1-block step-up (x=714) before
            // the pocket, and the full AABB transiently clips the step's side.
            assert_core_not_embedded(&game);
        }
        // The player reached the pocket and is grounded on its floor.
        assert!(
            game.position.x >= 714.5,
            "player should reach the pocket at (715, 634); got x={}",
            game.position.x
        );
        assert!(game.grounded, "player should be grounded in the pocket");
        let pocket_floor = game
            .terrain
            .column_surface(715, 634)
            .expect("pocket has a floor") as f32;
        assert!(
            (game.position.y - EYE_HEIGHT - pocket_floor).abs() < 0.3,
            "player should stand on the pocket floor (top {pocket_floor}); got feet={}",
            game.position.y - EYE_HEIGHT
        );
        // Walk out: turn around and head back west. The pocket's west edge
        // (x=714, top 38) is a 1-block step above the pocket floor, so the
        // player climbs out — not trapped. (30 frames stays east of the spruce
        // canopy at x=707, so the legitimate tree is not in this path.)
        game.yaw = -90.0; // forward = -x
        for _ in 0..30 {
            game.update(0.05);
            assert_core_not_embedded(&game);
        }
        assert!(
            game.position.x < 714.0,
            "player should walk back out of the pocket; got x={}",
            game.position.x
        );
    }

    /// Cave-system S3 Discovery scenario (§7.4): walk into a cave through a
    /// surface entrance on the owner's seed. Deterministically find an
    /// entrance within 64 columns of the owner's shaft box (x 706..717,
    /// z 633..635) — if none exists in the sampled window the test FAILS
    /// loudly (no wider search, no vacuous pass) — then steer the player to
    /// it on foot and descend through the opening. The scan runs on clean
    /// generation (no owner edits) so the entrance found is a natural one;
    /// the owner's dug pocket is covered by `real_terrain_pocket_lands_on_floor`.
    /// §4.6 cases (a)/(b)/(c) are handled by the contract, not assumed: the
    /// player is grounded below the entrance surface (cave floor) or descends
    /// into connected cave air; never clamped to the surface, never embedded.
    #[test]
    fn real_terrain_walk_into_cave_from_entrance() {
        let mut game = Game::with_seed(OWNER_SEED);
        // Generate the owner window so the entrance scan sees real voxels.
        for cx in 10..=12 {
            for cz in 8..=10 {
                game.terrain.chunk_voxels(cx, cz);
            }
        }
        // Deterministic entrance scan (row-major over the window): the
        // entrance nearest the owner's shaft box, Chebyshev distance. Breach
        // marker: AIR at the column's noise height (the entrance pass is the
        // only writer that clears the surface block).
        let mut best: Option<(i32, i32)> = None;
        let mut best_distance = i32::MAX;
        for cx in 10..=12 {
            for cz in 8..=10 {
                let voxels = game.terrain.get_voxels(cx, cz).unwrap();
                for x in 0..CHUNK_SIZE {
                    for z in 0..CHUNK_SIZE {
                        let wx = cx * CHUNK_SIZE + x;
                        let wz = cz * CHUNK_SIZE + z;
                        let height = game
                            .terrain
                            .height_at(wx, wz)
                            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                        if voxels.get(x, height, z) != voxels::AIR {
                            continue;
                        }
                        let dx = (706 - wx).max(0).max(wx - 717);
                        let dz = (633 - wz).max(0).max(wz - 635);
                        let distance = dx.max(dz);
                        if distance < best_distance {
                            best_distance = distance;
                            best = Some((wx, wz));
                        }
                    }
                }
            }
        }
        let (ex, ez) = best.expect(
            "no entrance in the owner window — the S3 entrance pass must open one near the owner's shaft box",
        );
        assert!(
            best_distance <= 64,
            "nearest entrance is {best_distance} columns from the owner's shaft box (> 64) at ({ex}, {ez})"
        );
        let height = game
            .terrain
            .height_at(ex, ez)
            .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);

        // Spawn on the first undisturbed column within 6 of the entrance
        // (a breached spawn column would put the player inside a cave before
        // the walk even starts). Prefer +x, then -x, +z, -z.
        let mut spawn: Option<(i32, i32)> = None;
        for distance in 1..=6 {
            for &(ox, oz) in &[(distance, 0), (-distance, 0), (0, distance), (0, -distance)] {
                let (sx, sz) = (ex + ox, ez + oz);
                let (scx, scz) = (sx.div_euclid(CHUNK_SIZE), sz.div_euclid(CHUNK_SIZE));
                if !(10..=12).contains(&scx) || !(8..=10).contains(&scz) {
                    continue;
                }
                let voxels = game.terrain.get_voxels(scx, scz).unwrap();
                let height_s = game
                    .terrain
                    .height_at(sx, sz)
                    .clamp(voxels::WORLD_FLOOR, voxels::WORLD_CEIL - 1);
                if voxels.get(
                    sx.rem_euclid(CHUNK_SIZE),
                    height_s,
                    sz.rem_euclid(CHUNK_SIZE),
                ) != voxels::AIR
                {
                    spawn = Some((sx, sz));
                    break;
                }
            }
            if spawn.is_some() {
                break;
            }
        }
        let (sx, sz) =
            spawn.expect("the entrance should have an undisturbed spawn column within 6");
        generate_nearby(&mut game, (sx + 1) as f32, (sz + 1) as f32);

        let surface = game
            .terrain
            .ground_surface(sx as f32 + 0.5, sz as f32 + 0.5);
        game.walking = true;
        game.position = Vec3::new(sx as f32 + 0.5, surface + EYE_HEIGHT, sz as f32 + 0.5);
        game.yaw = 0.0;
        game.pitch = 0.0;
        game.keys.insert(KeyCode::KeyW);
        let mut prev_y = game.position.y;
        let mut max_rise = 0.0_f32;
        let mut descended = false;
        for frame in 0..800 {
            // Steer at the entrance column center each frame
            // (forward = (sin yaw, 0, -cos yaw)).
            let dx = (ex as f32 + 0.5) - game.position.x;
            let dz = (ez as f32 + 0.5) - game.position.z;
            game.yaw = dx.atan2(-dz).to_degrees();
            game.update(0.05);
            assert_core_not_embedded(&game);
            let rise = game.position.y - prev_y;
            prev_y = game.position.y;
            assert!(
                rise <= RISE_BOUND,
                "frame {frame}: clamped upward by {rise:.4} — falling into a cave is fine, clamping to the surface is not"
            );
            max_rise = max_rise.max(rise);
            let feet = game.position.y - EYE_HEIGHT;
            let over_entrance =
                game.position.x.floor() as i32 == ex && game.position.z.floor() as i32 == ez;
            if over_entrance && feet < height as f32 {
                descended = true;
            }
            if descended && game.grounded {
                break;
            }
        }
        assert!(
            descended,
            "the player should descend through the entrance at ({ex}, {ez}); ended at {:?}",
            game.position
        );
        assert!(
            game.grounded,
            "the player should land in the cave below the entrance; ended at {:?}",
            game.position
        );
        let feet = game.position.y - EYE_HEIGHT;
        assert!(
            feet < height as f32,
            "the player must end below the entrance surface ({height}), not clamped to it; feet={feet}"
        );
        println!(
            "walk-into-cave: entrance ({ex}, {ez}) surface {height}, {best_distance} columns from the shaft box; landed on feet {feet:.2}; max rise {max_rise:.4}"
        );
    }

    // --- Async voxel streaming (master plan Step 1 / finding D1) ---

    const SIM_DT: f32 = 1.0 / 60.0;
    /// Float tolerance on the per-frame rise bound. The bound itself is
    /// `MAX_STEP_HEIGHT + STEP_EPSILON` (master plan Step 1 criterion 3,
    /// widened once Step 2a lands): a one-step lift is exact in the physics,
    /// and f32 rounding of the snap can exceed it by ~1 ulp. This is pure
    /// float noise headroom on top of that bound.
    const RISE_TOLERANCE: f32 = 1e-4;
    const RISE_BOUND: f32 = MAX_STEP_HEIGHT + crate::terrain::STEP_EPSILON + RISE_TOLERANCE;

    /// Drives `Game::update` at 60 fps from a cold cache across ≥3 chunk
    /// boundaries at the given speed, flying horizontally at constant y (no
    /// collision, no legitimate ascent — the upward bound stays honest).
    /// Returns (max update-frame ms after warm-up, max per-frame upward rise,
    /// boundary crossings).
    fn flight_stall_sim(speed: f32) -> (f32, f32, u32) {
        let mut game = Game::with_seed(42);
        game.position = Vec3::new(0.0, 200.0, 0.0);
        let mut max_frame = 0.0_f32;
        let mut max_rise = 0.0_f32;
        let mut prev_y = game.position.y;
        let mut crossings = 0_u32;
        let mut last_chunk = 0_i32;
        let frames = ((256.0 / speed) / SIM_DT).ceil() as u32 + 60;
        for frame in 0..frames {
            game.position.x += speed * SIM_DT;
            let started = Instant::now();
            game.update(SIM_DT);
            let frame_ms = started.elapsed().as_secs_f64() as f32 * 1000.0;
            let rise = game.position.y - prev_y;
            prev_y = game.position.y;
            let chunk = (game.position.x.floor() as i32).div_euclid(CHUNK_SIZE);
            if chunk != last_chunk {
                crossings += 1;
                last_chunk = chunk;
            }
            if frame >= 10 {
                max_frame = max_frame.max(frame_ms);
                max_rise = max_rise.max(rise);
            }
        }
        (max_frame, max_rise, crossings)
    }

    #[test]
    fn movement_sim_stall_budget_is_met_at_all_three_speeds() {
        // Master plan Step 1 acceptance 1 + 3. D1: the synchronous generator
        // froze 63-80 ms per crossing and 161-178 ms at cold spawn. Streaming
        // moves generation off-thread; the main-thread update frame must stay
        // ≤ 10 ms at the walk (4 m/s driven), flight (20 m/s), and shift-flight
        // (200 m/s) regimes, and never clamp upward beyond one step — a
        // constant-y flight only rises via a fallback clamp, which would be an
        // order of magnitude over the bound.
        for &(label, speed) in &[("walk", 4.0), ("flight", 20.0), ("shift-flight", 200.0)] {
            let (max_frame, max_rise, crossings) = flight_stall_sim(speed);
            assert!(
                crossings >= 3,
                "{label}: sim should cross ≥3 chunk boundaries; got {crossings}"
            );
            println!(
                "{label} sim ({speed} m/s): {crossings} crossings, max update frame {max_frame:.2} ms, max rise {max_rise:.4}"
            );
            assert!(
                max_frame <= 10.0,
                "{label}: max update frame {max_frame:.2} ms exceeds the 10 ms budget"
            );
            assert!(
                max_rise <= RISE_BOUND,
                "{label}: clamped upward by {max_rise:.4} (> MAX_STEP_HEIGHT)"
            );
        }
    }

    #[test]
    fn walking_sim_never_falls_through_and_never_clamps_upward() {
        // Master plan Step 1 acceptance 2 + 3 (walk-mode): on real terrain,
        // at every frame the feet stay at or above walk_support (never below
        // the world floor, never through bedrock), and the upward rise never
        // exceeds one step. The sim runs fast-forwarded, so it exercises both
        // regimes: the heightmap fallback for chunks the worker has not yet
        // produced, and real voxels once they arrive.
        let mut game = Game::with_seed(42);
        game.walking = true;
        game.yaw = 90.0; // walk +x
        game.keys.insert(KeyCode::KeyW);
        let mut prev_y = game.position.y;
        let mut max_rise = 0.0_f32;
        for frame in 0..2000 {
            let feet_prev = game.position.y - EYE_HEIGHT;
            game.update(SIM_DT);
            let support = game.terrain.walk_support(
                game.position.x,
                game.position.z,
                feet_prev,
                MAX_STEP_HEIGHT,
            );
            assert!(
                game.position.y + 0.001 >= support + EYE_HEIGHT,
                "frame {frame}: feet fell through the support at ({:.1}, {:.1}); y={} support={}",
                game.position.x,
                game.position.z,
                game.position.y,
                support
            );
            let rise = game.position.y - prev_y;
            prev_y = game.position.y;
            assert!(
                rise <= RISE_BOUND,
                "frame {frame}: clamped upward by {rise:.4} (> MAX_STEP_HEIGHT)"
            );
            max_rise = max_rise.max(rise);
        }
        // Progress is not asserted: a tree trunk or 2-block ledge is a
        // legitimate block (master plan Step 1 criterion 2), not a failure.
        println!(
            "walk sim: max rise {max_rise:.4}; walked {:.1} blocks; chunk (0,0) generated: {}; ended at ({:.1}, {:.1}, {:.1})",
            game.position.x,
            game.terrain.get_voxels(0, 0).is_some(),
            game.position.x,
            game.position.y,
            game.position.z
        );
    }

    #[test]
    fn shaft_descent_from_cold_cache_never_clamps_to_the_surface() {
        // Master plan Step 1 acceptance 3 (cave/shaft case): from a cold
        // cache the player stands below the surface inside a dug shaft while
        // the chunk is still ungenerated. The foot-aware fallback must lift at
        // most one step per frame — never clamp the player up to the surface.
        // Pre-fix (unconditional surface fallback) the first frame clamps the
        // player up by the full depth.
        let mut game = Game::with_seed(42);
        let height = game.terrain.height_at(0, 0);
        // Dig a 6-cell shaft at (0, 0); the chunk is ungenerated, so the edit
        // map is the source of truth until the worker's chunk arrives.
        for y in (height - 5)..=height {
            game.terrain.set_voxel(0, y, 0, voxels::AIR);
        }
        game.walking = true;
        // Feet 4 blocks below the surface, inside the dug shaft.
        game.position = Vec3::new(0.5, (height - 4) as f32 + EYE_HEIGHT, 0.5);
        let mut prev_y = game.position.y;
        let mut max_rise = 0.0_f32;
        // The loop runs faster than real time and the worker needs ~21 ms of
        // wall time per chunk, so sleep periodically to give it room; a bare
        // spin can outrun generation. Generous frame cap keeps it bounded.
        let mut frame = 0_u64;
        loop {
            game.update(SIM_DT);
            let rise = game.position.y - prev_y;
            prev_y = game.position.y;
            assert!(
                rise <= RISE_BOUND,
                "frame {frame}: clamped upward by {rise:.4} — the heightmap fallback must not teleport to the surface"
            );
            max_rise = max_rise.max(rise);
            if game.terrain.get_voxels(0, 0).is_some() && game.grounded {
                break;
            }
            frame += 1;
            assert!(frame < 2_000_000, "the player never landed in the shaft");
            if frame.is_multiple_of(10_000) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        assert!(
            game.terrain.get_voxels(0, 0).is_some(),
            "the worker should generate the player's chunk"
        );
        assert!(
            game.grounded,
            "the player should land in the shaft; y={}",
            game.position.y
        );
        assert!(
            game.position.y <= (height + 1) as f32 + EYE_HEIGHT + 0.001,
            "the player must end at or below the surface, not clamped above it; y={}",
            game.position.y
        );
        println!(
            "shaft sim: max rise {max_rise:.4}; landed at y={:.2} (surface {})",
            game.position.y,
            height + 1
        );
    }

    #[test]
    fn an_edit_made_while_a_chunk_is_ungenerated_reaches_physics() {
        // Master plan Step 1 acceptance 4: dig while the chunk is ungenerated
        // (mid-flight); is_solid sees it immediately via the edit map, and
        // walk_support must reflect it within ≤2 frames of the chunk insert —
        // the whole edit map is replayed at insert, so the dig is never lost.
        let mut game = Game::with_seed(42);
        game.walking = true;
        let surface = game.terrain.height_at(0, 0) + 1; // heightmap feet level
        game.position = Vec3::new(0.5, surface as f32 + EYE_HEIGHT, 0.5);
        // Dig the surface block of the player's column while chunk (0, 0) is
        // still ungenerated.
        game.terrain.set_voxel(0, surface - 1, 0, voxels::AIR);
        assert!(
            !game.terrain.is_solid(0, surface - 1, 0),
            "is_solid must see the edit immediately via the edit map"
        );

        let mut inserted_frame = None;
        let mut reflected_frame = None;
        let mut frame = 0_u64;
        loop {
            game.update(SIM_DT);
            if game.terrain.get_voxels(0, 0).is_some() && inserted_frame.is_none() {
                inserted_frame = Some(frame);
            }
            if inserted_frame.is_some() && reflected_frame.is_none() {
                // Probe walk_support from just above the dug cell (feet
                // surface - 0.6, so the scan start reaches the dug level):
                // with the dig replayed the support is the solid under the
                // dig (surface - 1); a lost dig would still report the
                // full surface.
                let probe_feet = surface as f32 - 0.6;
                let support = game
                    .terrain
                    .walk_support(0.5, 0.5, probe_feet, MAX_STEP_HEIGHT);
                if support <= (surface - 1) as f32 + 1e-3 {
                    reflected_frame = Some(frame);
                    break;
                }
            }
            frame += 1;
            assert!(frame < 2_000_000, "the chunk never arrived");
            if frame.is_multiple_of(10_000) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        let inserted = inserted_frame.expect("the worker should generate chunk (0, 0)");
        let reflected = reflected_frame.expect("walk_support must reflect the dig after insert");
        assert!(
            reflected <= inserted + 2,
            "dig reached physics {} frames after insert (budget ≤2)",
            reflected - inserted
        );
        assert_eq!(
            game.terrain.voxel_at(0, surface - 1, 0),
            voxels::AIR,
            "the dig made while ungenerated must survive into the generated chunk"
        );
        println!(
            "edit sim: inserted at frame {inserted}, reflected at frame {reflected} (≤2-frame budget)"
        );
    }

    #[test]
    fn paced_flight_sim_keeps_frames_cheap_while_the_worker_inserts() {
        // Real-time-paced shift-flight: proves the main-thread insert path
        // (drain → edit replay → cache) stays ≤ 10 ms while the worker is
        // actually producing chunks — the fast-forward sims can outrun the
        // worker, this one cannot.
        let mut game = Game::with_seed(2644525440);
        game.position = Vec3::new(0.0, 200.0, 0.0);
        let speed = 200.0;
        let mut max_frame = 0.0_f32;
        let mut crossings = 0_u32;
        let mut last_chunk = 0_i32;
        let mut inserts = 0_u32;
        let frames = ((256.0 / speed) / SIM_DT).ceil() as u32 + 20;
        let wall_started = Instant::now();
        for _ in 0..frames {
            game.position.x += speed * SIM_DT;
            let started = Instant::now();
            game.update(SIM_DT);
            max_frame = max_frame.max(started.elapsed().as_secs_f64() as f32 * 1000.0);
            let chunk = (game.position.x.floor() as i32).div_euclid(CHUNK_SIZE);
            if chunk != last_chunk {
                crossings += 1;
                last_chunk = chunk;
            }
            // Count chunks the worker produced into the radius-2 cache.
            let px = game.position.x.floor() as i32;
            let pz = game.position.z.floor() as i32;
            let (pcx, pcz) = (px.div_euclid(CHUNK_SIZE), pz.div_euclid(CHUNK_SIZE));
            let resident = (-2..=2)
                .flat_map(|dx| (-2..=2).map(move |dz| (pcx + dx, pcz + dz)))
                .filter(|coordinate| {
                    game.terrain
                        .get_voxels(coordinate.0, coordinate.1)
                        .is_some()
                })
                .count() as u32;
            inserts = inserts.max(resident);
            // Pace to 60 fps wall time. Spin (not sleep): sleep overshoots
            // badly on loaded machines, and the spin self-corrects — once the
            // deadline passes, the next frame starts immediately.
            let deadline = started + std::time::Duration::from_secs_f64(SIM_DT as f64);
            while Instant::now() < deadline {
                std::hint::spin_loop();
            }
        }
        println!(
            "paced shift-flight: {frames} frames in {:.1} ms wall, {crossings} crossings, {inserts} resident chunks, max update frame {max_frame:.2} ms",
            wall_started.elapsed().as_secs_f64() * 1000.0
        );
        assert!(
            crossings >= 3,
            "need ≥3 boundary crossings; got {crossings}"
        );
        assert!(
            inserts >= 3,
            "the worker should be producing chunks; got {inserts}"
        );
        assert!(
            max_frame <= 10.0,
            "max update frame {max_frame:.2} ms exceeds the 10 ms budget"
        );
    }
}

//! Persisted world: the seed and the player edit log, in a versioned text
//! file with the viewpoint format's strict parsing.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::game::Game;
use crate::terrain::material::Material;
use crate::terrain::voxels;

const HEADER: &str = "BlockWorld world 1";

pub struct World {
    pub seed: u32,
    pub edits: HashMap<(i32, i32, i32), u8>,
}

impl World {
    pub fn from_game(game: &Game) -> Self {
        Self {
            seed: game.terrain.seed(),
            edits: game.terrain.edit_log().clone(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let mut contents = String::from(HEADER);
        contents.push_str(&format!("\nseed {}\n", self.seed));
        let mut edits: Vec<(&(i32, i32, i32), &u8)> = self.edits.iter().collect();
        edits.sort();
        for ((x, y, z), material) in edits {
            contents.push_str(&format!("edit {x} {y} {z} {material}\n"));
        }
        fs::write(path, contents).map_err(|error| error.to_string())
    }

    /// The rotating backup path for a world file: `world.bwv` → `world.bak.bwv`.
    pub fn backup_path(path: &Path) -> PathBuf {
        let mut name = path.file_stem().unwrap_or_default().to_os_string();
        name.push(".bak.bwv");
        path.with_file_name(name)
    }

    /// Write this world to the rotating backup file, replacing any previous
    /// backup. Used before a seed switch displaces the live world (R, viewpoint
    /// apply), so the displaced seed and edits survive.
    pub fn save_backup(&self, path: &Path) -> Result<(), String> {
        self.save(&Self::backup_path(path))
    }

    /// Save this world to `path`, first rotating the existing file into the
    /// backup when it holds a different seed. Quit-saves use this so a seed
    /// switch never silently destroys the previous persisted world.
    pub fn save_with_backup(&self, path: &Path) -> Result<(), String> {
        Self::rotate_aside(path, self.seed)?;
        self.save(path)
    }

    /// Rotate the world persisted at `path` into the backup file when it holds
    /// a seed other than `next_seed` — the session is about to run a different
    /// world whose save would overwrite the file. A missing or malformed world
    /// file has nothing safely to preserve: no backup, no error. Skips when the
    /// backup already holds a world with the same seed as `path` (it was
    /// written later, at a seed switch, and carries at least the file's state).
    /// Returns whether a backup was written.
    pub fn rotate_aside(path: &Path, next_seed: u32) -> Result<bool, String> {
        let existing = match World::load(path) {
            Ok(Some(world)) if world.seed != next_seed => world,
            _ => return Ok(false),
        };
        let backup = Self::backup_path(path);
        if let Ok(Some(current)) = World::load(&backup) {
            if current.seed == existing.seed {
                return Ok(false);
            }
        }
        fs::copy(path, &backup)
            .map_err(|error| format!("Cannot back up {}: {error}", path.display()))?;
        Ok(true)
    }

    pub fn load(path: &Path) -> Result<Option<World>, String> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.to_string()),
        };
        let mut lines = contents.lines();
        if lines.next() != Some(HEADER) {
            return Err(format!("{} is not a BlockWorld world file", path.display()));
        }
        let mut seed = None;
        let mut edits = HashMap::new();
        for line in lines {
            let mut fields = line.split(' ');
            match fields.next() {
                Some("seed") => {
                    seed = Some(
                        fields
                            .next()
                            .and_then(|value| value.parse().ok())
                            .ok_or("bad seed")?,
                    );
                }
                Some("edit") => {
                    let x = fields
                        .next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("bad edit x")?;
                    let y = fields
                        .next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("bad edit y")?;
                    let z = fields
                        .next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("bad edit z")?;
                    let material = fields
                        .next()
                        .and_then(|v| v.parse().ok())
                        .ok_or("bad material")?;
                    // Only real material ids (0..Material::ALL.len()) and AIR are
                    // valid; anything else would silently fall back to Stone.
                    let known_material =
                        material == voxels::AIR || u32::from(material) < Material::ALL.len() as u32;
                    if !known_material || !(voxels::WORLD_FLOOR..voxels::WORLD_CEIL).contains(&y) {
                        return Err("edit out of range".to_string());
                    }
                    edits.insert((x, y, z), material);
                }
                _ => return Err(format!("unknown world line: {line}")),
            }
        }
        let seed = seed.ok_or("world file has no seed")?;
        Ok(Some(World { seed, edits }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_seed_and_edits() {
        let mut edits = HashMap::new();
        edits.insert((10, 20, 30), 3_u8);
        edits.insert((-5, voxels::WORLD_FLOOR, 7), voxels::AIR);
        let world = World { seed: 42, edits };
        let path = std::env::temp_dir().join("blockworld-test-world.bwv");
        world.save(&path).unwrap();
        let loaded = World::load(&path).unwrap().expect("file exists");
        assert_eq!(loaded.seed, 42);
        assert_eq!(loaded.edits, world.edits);
        fs::remove_file(&path).ok();
    }

    #[test]
    fn missing_file_is_none() {
        let path = std::env::temp_dir().join("blockworld-test-missing-world.bwv");
        assert!(World::load(&path).unwrap().is_none());
    }

    #[test]
    fn bad_header_is_rejected() {
        let path = std::env::temp_dir().join("blockworld-test-bad-world.bwv");
        fs::write(&path, "not a world\n").unwrap();
        assert!(World::load(&path).is_err());
        fs::remove_file(&path).ok();
    }

    // --- Material-id validation (consolidation Step 1.2 / finding N6) ---

    #[test]
    fn invalid_material_ids_are_rejected() {
        // 200 is not a real material id (valid: 0..29 and AIR=255); it would
        // silently fall back to Stone, so the file must be rejected.
        let path = std::env::temp_dir().join("blockworld-test-material-200.bwv");
        fs::write(&path, "BlockWorld world 1\nseed 42\nedit 10 5 10 200\n").unwrap();
        assert!(World::load(&path).is_err());
        fs::remove_file(&path).ok();
    }

    #[test]
    fn boundary_material_ids_load() {
        // 29 is the last real material id (DiamondOre).
        let path = std::env::temp_dir().join("blockworld-test-material-29.bwv");
        fs::write(&path, "BlockWorld world 1\nseed 42\nedit 10 5 10 29\n").unwrap();
        let loaded = World::load(&path).unwrap().expect("file exists");
        assert_eq!(loaded.edits.get(&(10, 5, 10)), Some(&29_u8));
        fs::remove_file(&path).ok();

        // AIR (255) is valid — a dug-out block.
        let air = std::env::temp_dir().join("blockworld-test-material-air.bwv");
        fs::write(&air, "BlockWorld world 1\nseed 42\nedit 10 5 10 255\n").unwrap();
        let loaded_air = World::load(&air).unwrap().expect("file exists");
        assert_eq!(loaded_air.edits.get(&(10, 5, 10)), Some(&voxels::AIR));
        fs::remove_file(&air).ok();
    }

    // --- Backup-on-seed-switch scenario tests (consolidation Step 1.1) ---

    use crate::terrain::material::Material;
    use winit::keyboard::KeyCode;

    fn scenario_paths(name: &str) -> (PathBuf, PathBuf) {
        let path = std::env::temp_dir().join(format!("blockworld-test-{name}.bwv"));
        let backup = World::backup_path(&path);
        (path, backup)
    }

    fn cleanup(path: &Path, backup: &Path) {
        fs::remove_file(path).ok();
        fs::remove_file(backup).ok();
    }

    /// Mirrors the KeyR wiring in main.rs: back up the live world, then
    /// regenerate. The backup must hold the old seed and edits; the game's
    /// edit log must be empty afterwards.
    #[test]
    fn regenerate_backs_up_the_live_world() {
        let (path, backup) = scenario_paths("regenerate-backup");
        let mut game = Game::with_seed(42);
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);

        World::from_game(&game).save_backup(&path).unwrap();
        game.key_pressed(KeyCode::KeyR);

        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(backed.seed, 42);
        assert_eq!(
            backed.edits.get(&(10, 5, 10)),
            Some(&(Material::Stone as u8))
        );
        assert_ne!(game.terrain.seed(), 42);
        assert!(game.terrain.edit_log().is_empty());
        cleanup(&path, &backup);
    }

    /// Mirrors the F9/startup viewpoint wiring: a viewpoint whose target seed
    /// differs backs up the live world before apply clears its edits.
    #[test]
    fn viewpoint_different_seed_backs_up_live_world() {
        let (path, backup) = scenario_paths("viewpoint-different-seed");
        let mut game = Game::with_seed(42);
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);
        let viewpoint = crate::viewpoint::Viewpoint::from_game(&Game::with_seed(77));

        assert_ne!(viewpoint.target_seed(None), game.terrain.seed());
        World::from_game(&game).save_backup(&path).unwrap();
        viewpoint.apply(&mut game, None);

        assert_eq!(game.terrain.seed(), 77);
        assert!(game.terrain.edit_log().is_empty());
        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(backed.seed, 42);
        assert_eq!(
            backed.edits.get(&(10, 5, 10)),
            Some(&(Material::Stone as u8))
        );
        cleanup(&path, &backup);
    }

    /// A same-seed viewpoint must not back up and must preserve edits.
    #[test]
    fn same_seed_viewpoint_keeps_edits_without_backup() {
        let (path, backup) = scenario_paths("viewpoint-same-seed");
        let mut game = Game::with_seed(42);
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);
        let viewpoint = crate::viewpoint::Viewpoint::from_game(&game);

        assert_eq!(viewpoint.target_seed(None), game.terrain.seed());
        viewpoint.apply(&mut game, None);

        assert_eq!(game.terrain.seed(), 42);
        assert_eq!(
            game.terrain.edit_log().get(&(10, 5, 10)),
            Some(&(Material::Stone as u8))
        );
        assert!(
            !backup.exists(),
            "same-seed viewpoint must not write a backup"
        );
        cleanup(&path, &backup);
    }

    /// Quit-save with a differing seed rotates the existing file into the
    /// backup before overwriting it.
    #[test]
    fn save_with_backup_rotates_differing_seed() {
        let (path, backup) = scenario_paths("save-rotates");
        let mut edits = HashMap::new();
        edits.insert((10, 5, 10), Material::Stone as u8);
        World {
            seed: 42,
            edits: edits.clone(),
        }
        .save(&path)
        .unwrap();

        World {
            seed: 77,
            edits: HashMap::new(),
        }
        .save_with_backup(&path)
        .unwrap();

        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(backed.seed, 42);
        assert_eq!(backed.edits, edits);
        let current = World::load(&path).unwrap().expect("file exists");
        assert_eq!(current.seed, 77);
        cleanup(&path, &backup);
    }

    /// A same-seed quit-save writes no backup (nothing is displaced).
    #[test]
    fn save_with_backup_same_seed_writes_no_backup() {
        let (path, backup) = scenario_paths("save-same-seed");
        let world = World {
            seed: 42,
            edits: HashMap::new(),
        };
        world.save(&path).unwrap();

        world.save_with_backup(&path).unwrap();

        assert!(!backup.exists());
        cleanup(&path, &backup);
    }

    /// A missing or corrupt world file produces no backup and no crash.
    #[test]
    fn missing_or_corrupt_world_produces_no_backup() {
        let (path, backup) = scenario_paths("save-corrupt");
        let world = World {
            seed: 77,
            edits: HashMap::new(),
        };

        // Missing file: nothing to back up, save proceeds.
        world.save_with_backup(&path).unwrap();
        assert!(!backup.exists());
        assert!(World::load(&path).unwrap().is_some());
        fs::remove_file(&path).ok();

        // Corrupt file: not a valid world, nothing safely to preserve.
        fs::write(&path, "not a world\n").unwrap();
        world.save_with_backup(&path).unwrap();
        assert!(!backup.exists());
        assert_eq!(World::load(&path).unwrap().expect("file exists").seed, 77);
        cleanup(&path, &backup);
    }

    /// Startup with --seed rotates the persisted world aside when its seed
    /// differs from the session seed.
    #[test]
    fn startup_seed_switch_rotates_persisted_world() {
        let (path, backup) = scenario_paths("startup-rotate");
        let mut edits = HashMap::new();
        edits.insert((10, 5, 10), Material::Stone as u8);
        World {
            seed: 42,
            edits: edits.clone(),
        }
        .save(&path)
        .unwrap();

        assert!(World::rotate_aside(&path, 77).unwrap());

        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(backed.seed, 42);
        assert_eq!(backed.edits, edits);
        cleanup(&path, &backup);
    }

    /// Rotation skips when the backup already holds the same seed as the file:
    /// that backup was written later (at a seed switch) and carries at least
    /// the file's state, so overwriting it with the older file would lose data.
    #[test]
    fn rotate_aside_keeps_newer_same_seed_backup() {
        let (path, backup) = scenario_paths("rotate-same-seed");
        let mut rich = HashMap::new();
        rich.insert((10, 5, 10), Material::Stone as u8);
        World {
            seed: 42,
            edits: rich,
        }
        .save(&backup)
        .unwrap();
        World {
            seed: 42,
            edits: HashMap::new(),
        }
        .save(&path)
        .unwrap();

        assert!(!World::rotate_aside(&path, 77).unwrap());

        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(
            backed.edits.len(),
            1,
            "richer same-seed backup must survive"
        );
        cleanup(&path, &backup);
    }
}

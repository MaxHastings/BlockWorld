//! Persisted world: the seed and the player edit log, in a versioned text
//! file with the viewpoint format's strict parsing.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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
        write_atomic(path, contents.as_bytes())
            .map_err(|error| format!("Cannot save {}: {error}", path.display()))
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

    /// Resume the saved world when it matches the requested seed. Otherwise
    /// preserve it before the session starts on a new seed.
    pub fn load_for_seed(path: &Path, seed: Option<u32>) -> Result<Option<Self>, String> {
        let Some(existing) = Self::load(path)? else {
            return Ok(None);
        };
        if seed.is_some_and(|requested| requested != existing.seed) {
            let backup_path = Self::backup_path(path);
            let newer_backup = Self::load(&backup_path)
                .ok()
                .flatten()
                .is_some_and(|backup| {
                    backup.seed == existing.seed && is_newer_than(&backup_path, path)
                });
            if !newer_backup {
                existing.save_backup(path)?;
            }
            return Ok(None);
        }
        Ok(Some(existing))
    }

    pub fn load(path: &Path) -> Result<Option<World>, String> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Cannot read {}: {error}", path.display())),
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
                Some("seed") if seed.is_none() && edits.is_empty() => {
                    seed = Some(
                        fields
                            .next()
                            .and_then(|value| value.parse().ok())
                            .ok_or("bad seed")?,
                    );
                }
                Some("edit") if seed.is_some() => {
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
                _ => return Err(format!("unexpected world line: {line}")),
            }
            if fields.next().is_some() {
                return Err(format!("extra fields in world line: {line}"));
            }
        }
        let seed = seed.ok_or("world file has no seed")?;
        Ok(Some(World { seed, edits }))
    }
}

fn is_newer_than(path: &Path, other: &Path) -> bool {
    let modified = |path: &Path| fs::metadata(path).and_then(|metadata| metadata.modified());
    matches!((modified(path), modified(other)), (Ok(a), Ok(b)) if a > b)
}

/// Replace the destination only after the full file is on disk. The temporary
/// file is created alongside the destination so rename stays on one filesystem.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let (temporary, mut file) = loop {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let temporary = path.with_file_name(format!(".blockworld-{}-{id}.tmp", std::process::id()));
        match fs::File::create_new(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&temporary, path));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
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
        let path = test_path("world");
        world.save(&path).unwrap();
        let loaded = World::load(&path).unwrap().expect("file exists");
        assert_eq!(loaded.seed, 42);
        assert_eq!(loaded.edits, world.edits);
        fs::remove_file(&path).ok();
    }

    #[test]
    fn missing_file_is_none() {
        let path = test_path("missing-world");
        assert!(World::load(&path).unwrap().is_none());
    }

    #[test]
    fn bad_header_is_rejected() {
        let path = test_path("bad-world");
        fs::write(&path, "not a world\n").unwrap();
        assert!(World::load(&path).is_err());
        fs::remove_file(&path).ok();
    }

    // --- Material-id validation (consolidation Step 1.2 / finding N6) ---

    #[test]
    fn invalid_material_ids_are_rejected() {
        // 200 is not a real material id (valid: 0..29 and AIR=255); it would
        // silently fall back to Stone, so the file must be rejected.
        let path = test_path("material-200");
        fs::write(&path, "BlockWorld world 1\nseed 42\nedit 10 5 10 200\n").unwrap();
        assert!(World::load(&path).is_err());
        fs::remove_file(&path).ok();
    }

    #[test]
    fn boundary_material_ids_load() {
        // 29 is the last real material id (DiamondOre).
        let path = test_path("material-29");
        fs::write(&path, "BlockWorld world 1\nseed 42\nedit 10 5 10 29\n").unwrap();
        let loaded = World::load(&path).unwrap().expect("file exists");
        assert_eq!(loaded.edits.get(&(10, 5, 10)), Some(&29_u8));
        fs::remove_file(&path).ok();

        // AIR (255) is valid — a dug-out block.
        let air = test_path("material-air");
        fs::write(&air, "BlockWorld world 1\nseed 42\nedit 10 5 10 255\n").unwrap();
        let loaded_air = World::load(&air).unwrap().expect("file exists");
        assert_eq!(loaded_air.edits.get(&(10, 5, 10)), Some(&voxels::AIR));
        fs::remove_file(&air).ok();
    }

    // --- Backup-on-seed-switch scenario tests (consolidation Step 1.1) ---

    use crate::terrain::material::Material;
    use winit::keyboard::KeyCode;

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("blockworld-test-{}-{name}.bwv", std::process::id()))
    }

    fn scenario_paths(name: &str) -> (PathBuf, PathBuf) {
        let path = test_path(name);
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

    #[test]
    fn quit_after_two_seed_switches_keeps_the_most_recent_live_backup() {
        let (path, backup) = scenario_paths("save-after-two-switches");
        let mut game = Game::with_seed(42);
        World::from_game(&game).save(&path).unwrap();
        let second = crate::viewpoint::Viewpoint::from_game(&Game::with_seed(77));
        crate::apply_viewpoint(&mut game, second, None, &path).unwrap();
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);

        let third = crate::viewpoint::Viewpoint::from_game(&Game::with_seed(99));
        crate::apply_viewpoint(&mut game, third, None, &path).unwrap();
        World::from_game(&game).save(&path).unwrap();

        let backed = World::load(&backup).unwrap().unwrap();
        assert_eq!(backed.seed, 77);
        assert_eq!(backed.edits[&(10, 5, 10)], Material::Stone as u8);
        assert_eq!(World::load(&path).unwrap().unwrap().seed, 99);
        cleanup(&path, &backup);
    }

    #[test]
    fn backup_failure_aborts_live_seed_switch() {
        let (path, backup) = scenario_paths("backup-failure");
        fs::create_dir(&backup).unwrap();
        let mut game = Game::with_seed(42);
        game.terrain.set_voxel(10, 5, 10, Material::Stone as u8);
        let viewpoint = crate::viewpoint::Viewpoint::from_game(&Game::with_seed(77));

        assert!(crate::apply_viewpoint(&mut game, viewpoint, None, &path).is_err());
        assert_eq!(game.terrain.seed(), 42);
        assert_eq!(game.terrain.edit_log()[&(10, 5, 10)], Material::Stone as u8);
        fs::remove_dir(&backup).unwrap();
    }

    #[test]
    fn malformed_primary_is_preserved() {
        let (path, backup) = scenario_paths("save-corrupt");
        let malformed = "BlockWorld world 1\nseed 42\nedit 10 5 10 200\n";
        fs::write(&path, malformed).unwrap();
        assert!(World::load_for_seed(&path, Some(77)).is_err());
        assert!(!backup.exists());
        assert_eq!(fs::read_to_string(&path).unwrap(), malformed);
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

        assert!(World::load_for_seed(&path, Some(77)).unwrap().is_none());

        let backed = World::load(&backup).unwrap().expect("backup exists");
        assert_eq!(backed.seed, 42);
        assert_eq!(backed.edits, edits);
        cleanup(&path, &backup);
    }

    #[test]
    fn explicit_matching_seed_resumes_the_edit_log() {
        let (path, backup) = scenario_paths("resume-seed");
        let edits = HashMap::from([((10, 5, 10), Material::Stone as u8)]);
        World {
            seed: 42,
            edits: edits.clone(),
        }
        .save(&path)
        .unwrap();

        let restored = World::load_for_seed(&path, Some(42)).unwrap().unwrap();

        assert_eq!(restored.edits, edits);
        assert!(!backup.exists());
        cleanup(&path, &backup);
    }

    #[test]
    fn startup_preserves_a_newer_live_backup_of_the_same_seed() {
        let (path, backup) = scenario_paths("preserve-live-backup");
        World {
            seed: 42,
            edits: HashMap::new(),
        }
        .save(&path)
        .unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let edits = HashMap::from([((10, 5, 10), Material::Stone as u8)]);
        World {
            seed: 42,
            edits: edits.clone(),
        }
        .save(&backup)
        .unwrap();

        assert!(World::load_for_seed(&path, Some(77)).unwrap().is_none());
        assert_eq!(World::load(&backup).unwrap().unwrap().edits, edits);
        cleanup(&path, &backup);
    }

    #[test]
    fn startup_rotation_preserves_the_primary_even_with_a_same_seed_backup() {
        let (path, backup) = scenario_paths("rotate-same-seed");
        World {
            seed: 42,
            edits: HashMap::new(),
        }
        .save(&backup)
        .unwrap();
        let edits = HashMap::from([((10, 5, 10), Material::Stone as u8)]);
        World {
            seed: 42,
            edits: edits.clone(),
        }
        .save(&path)
        .unwrap();

        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        fs::File::options()
            .write(true)
            .open(&backup)
            .unwrap()
            .set_modified(old)
            .unwrap();

        assert!(World::load_for_seed(&path, Some(77)).unwrap().is_none());
        assert_eq!(World::load(&backup).unwrap().unwrap().edits, edits);
        cleanup(&path, &backup);
    }
}

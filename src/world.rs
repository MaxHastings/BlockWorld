//! Persisted world: the seed and the player edit log, in a versioned text
//! file with the viewpoint format's strict parsing.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::game::Game;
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
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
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
                    let x = fields.next().and_then(|v| v.parse().ok()).ok_or("bad edit x")?;
                    let y = fields.next().and_then(|v| v.parse().ok()).ok_or("bad edit y")?;
                    let z = fields.next().and_then(|v| v.parse().ok()).ok_or("bad edit z")?;
                    let material =
                        fields.next().and_then(|v| v.parse().ok()).ok_or("bad material")?;
                    if material > voxels::AIR || y < voxels::WORLD_FLOOR || y >= voxels::WORLD_CEIL
                    {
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
}
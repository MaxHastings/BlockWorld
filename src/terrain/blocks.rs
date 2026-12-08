use super::CHUNK_SIZE;

/// Convert world coordinates to chunk coordinates.
fn world_to_chunk(x: i32, z: i32) -> (i32, i32) {
    (x.div_euclid(CHUNK_SIZE), z.div_euclid(CHUNK_SIZE))
}

/// Public helper to convert world coordinates to chunk coordinates.
pub fn world_to_chunk_public(x: i32, z: i32) -> (i32, i32) {
    world_to_chunk(x, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_world_to_chunk() {
        assert_eq!(world_to_chunk(0, 0), (0, 0));
        assert_eq!(world_to_chunk(63, 63), (0, 0));
        assert_eq!(world_to_chunk(64, 64), (1, 1));
        assert_eq!(world_to_chunk(-1, -1), (-1, -1));
        assert_eq!(world_to_chunk(127, 128), (1, 2));
    }
}

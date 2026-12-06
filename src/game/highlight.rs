//! Simple block highlighting for the targeted block.

use glam::Vec3;

/// Represents a highlighted block position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockHighlight {
    pub position: Vec3,
    pub active: bool,
}

impl BlockHighlight {
    pub fn new() -> Self {
        Self {
            position: Vec3::ZERO,
            active: false,
        }
    }

    /// Update the highlight based on raycast result.
    pub fn update(&mut self, hit: Option<(Vec3, Vec3)>) {
        if let Some((pos, _normal)) = hit {
            self.position = pos;
            self.active = true;
        } else {
            self.active = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_highlight_update() {
        let mut highlight = BlockHighlight::new();
        assert!(!highlight.active);
        
        highlight.update(Some((Vec3::new(5.0, 10.0, 3.0), Vec3::Y)));
        assert!(highlight.active);
        assert_eq!(highlight.position, Vec3::new(5.0, 10.0, 3.0));
        
        highlight.update(None);
        assert!(!highlight.active);
    }
}
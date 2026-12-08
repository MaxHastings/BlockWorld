# BlockWorld Technical Specification Sheet

**Version:** 0.1.0  
**Date:** 2026-12-05  
**Status:** Active Development - Core Systems Complete, Gameplay Features In Progress

---

## Executive Summary

BlockWorld is a first-person procedural terrain explorer built in Rust with wgpu rendering. The project has evolved from a simple terrain viewer into a Minecraft-style voxel game with block editing capabilities. The current implementation provides a solid foundation with working block placement, raycasting, and sparse edit storage, but lacks complete breaking mechanics and UI systems for full gameplay.

**Current State:** Playable for block placement; breaking and selection UI incomplete.

---

## System Architecture

### High-Level Data Flow

```
┌─────────────────────────────────────────────────────────────┐
│                         main.rs                              │
│  Event Loop → Input Handling → Game Update → Render          │
└─────────────────────────────────────────────────────────────┘
                            ↓
┌─────────────────────────────────────────────────────────────┐
│                      game.rs                                 │
│  • Player state (position, rotation, mode)                   │
│  • Raycasting system                                         │
│  • Block highlight tracking                                  │
│  • Input processing (keyboard, mouse)                        │
└─────────────────────────────────────────────────────────────┘
                            ↓
┌─────────────────────────────────────────────────────────────┐
│                   terrain/blocks.rs                          │
│  • BlockStorage: Global edit registry                        │
│  • ChunkBlocks: Per-chunk sparse HashMap                     │
│  • BlockEdit: Placed(material_id) | Removed                  │
└─────────────────────────────────────────────────────────────┘
                            ↓
┌─────────────────────────────────────────────────────────────┐
│                   render/chunks.rs                           │
│  • ChunkCache: GPU resource management                       │
│  • Worker thread: Async mesh generation                      │
│  • BuildRequest: (terrain, blocks, coordinate)               │
└─────────────────────────────────────────────────────────────┘
                            ↓
┌─────────────────────────────────────────────────────────────┐
│                   terrain/mesh.rs                            │
│  • build_chunk(): Base terrain mesh                          │
│  • apply_block_edits(): Overlay player modifications         │
│  • add_placed_block(): Generate cube geometry                │
└─────────────────────────────────────────────────────────────┘
                            ↓
┌─────────────────────────────────────────────────────────────┐
│                      render.rs                               │
│  • wgpu pipeline setup                                       │
│  • Terrain, shadow, and sky rendering                        │
│  • Uniform updates and draw calls                            │
└─────────────────────────────────────────────────────────────┘
```

### Module Responsibilities

| Module | Responsibility | Key Types |
|--------|---------------|-----------|
| `main.rs` | Event loop, window management, input dispatch | `EventLoop`, `Window` |
| `game.rs` | Player state, raycasting, input logic | `Game`, `BlockHighlight` |
| `terrain.rs` | Procedural terrain generation | `Terrain`, `Tree` |
| `terrain/blocks.rs` | Block edit storage | `BlockStorage`, `ChunkBlocks`, `BlockEdit` |
| `terrain/map.rs` | Terrain classification (ground types) | `TerrainMap`, `Column`, `Ground` |
| `terrain/material.rs` | Material definitions and textures | `Material`, `TEXTURES` |
| `terrain/mesh.rs` | Chunk mesh generation | `ChunkMesh`, `Vertex`, `build_chunk()` |
| `render.rs` | wgpu renderer, pipeline setup | `Renderer` |
| `render/chunks.rs` | GPU chunk cache, async worker | `ChunkCache`, `BuildRequest` |
| `render/scene.rs` | Camera, lighting, sky calculations | `SceneFrame`, `Uniforms` |

---

## Core Data Structures

### Block Storage System

```rust
// Global registry of all block modifications
pub struct BlockStorage {
    chunks: HashMap<(i32, i32), ChunkBlocks>  // (chunk_x, chunk_z) → edits
}

// Per-chunk sparse storage
pub struct ChunkBlocks {
    edits: HashMap<(i32, i32, i32), BlockEdit>  // (local_x, local_y, local_z) → edit
}

// Individual block modification
pub enum BlockEdit {
    Placed(u32),    // Material ID from Material enum
    Removed,        // Block was broken (placeholder - not yet implemented)
}
```

**Design Rationale:**
- Sparse representation avoids storing empty space
- Chunk-based organization matches mesh generation boundaries
- World coordinates converted to chunk/local via `div_euclid` and `rem_euclid`

### Game State

```rust
pub struct Game {
    pub terrain: Terrain,              // Procedural generator
    pub blocks: BlockStorage,          // Player edits
    pub highlight: BlockHighlight,     // Targeted block tracking
    pub position: Vec3,                // Camera position
    pub yaw: f32,                      // Horizontal rotation (degrees)
    pub pitch: f32,                    // Vertical rotation (degrees)
    pub walking: bool,                 // Flight vs. walk mode
    pub day_seconds: f32,              // Time of day (0-600s cycle)
    pub sky_seconds: f32,              // Sky animation clock
    pub time_paused: bool,             // Sun movement toggle
    pub keys: HashSet<KeyCode>,        // Currently pressed keys
    vertical_velocity: f32,            // For walking physics
    grounded: bool,                    // On ground flag
}
```

### Raycast Result

```rust
// Returned by Game::raycast()
Option<(Vec3, Vec3)>
//      ↑         ↑
//  block_pos  face_normal
```

- `block_pos`: World coordinates of hit block (floored to integer grid)
- `face_normal`: Which face was hit (±X, ±Y, ±Z unit vectors)

---

## Implemented Features

### ✅ Complete and Working

#### 1. Procedural Terrain Generation
- **File:** `terrain.rs`, `terrain/map.rs`
- Perlin noise-based elevation with region blending
- Ground classification: grass, rock, snow based on slope and altitude
- Tree placement with deterministic seeding
- Chunk size: 64×64 blocks, view radius: 6 chunks

#### 2. Block Placement System
- **Files:** `terrain/blocks.rs`, `terrain/mesh.rs`
- Right-click places stone block (material ID 3) on targeted face
- Full cube geometry with all 6 faces rendered
- Edits stored in sparse HashMap per chunk
- Worker thread integration for async mesh building

#### 3. Raycasting
- **File:** `game.rs`
- Step-based ray marching (0.1 unit increments)
- Max distance: 5 blocks
- Detects both terrain and placed blocks
- Returns block position and face normal for placement

#### 4. Input Handling
- **Files:** `main.rs`, `game.rs`
- Mouse look with configurable sensitivity
- WASD movement (flight or walking mode)
- Left-click: break (stores edit, doesn't remove geometry yet)
- Right-click: place block
- G: toggle fly/walk, R: regenerate terrain, P: pause sun

#### 5. Rendering Pipeline
- **File:** `render.rs`
- wgpu with Metal backend (macOS) or DX12/Vulkan (Windows)
- Terrain mesh rendering with texture arrays
- Directional shadows with cascade shadow maps
- Day/night cycle with dynamic sky color
- Alpha-tested foliage and wind animation

#### 6. Chunk Management
- **File:** `render/chunks.rs`
- Async worker thread for mesh generation
- One chunk at a time to avoid queue buildup
- Automatic cleanup of chunks outside view radius
- Generation counter invalidates stale results

---

## Partial/Incomplete Features

### ⚠️ Started But Not Functional

#### 1. Block Breaking
- **Status:** Edit stored, geometry not removed
- **File:** `terrain/mesh.rs` - `remove_block_faces()` is placeholder
- **Problem:** Need to track which vertices belong to which blocks during initial mesh build
- **Impact:** Left-click stores `BlockEdit::Removed` but block remains visible

#### 2. Block Highlight Visualization
- **Status:** Tracking works, no visual rendering
- **File:** `game/highlight.rs` - tracks position and active state
- **Missing:** Wireframe or outline rendering pass for targeted block
- **Impact:** Player can't see which block is targeted (only console feedback)

#### 3. Multiple Block Types
- **Status:** Material ID system exists, only stone placeable
- **File:** `main.rs` - hardcoded `BlockEdit::Placed(3)` on right-click
- **Missing:** Hotbar UI and number key selection
- **Impact:** Can only place stone blocks

#### 4. Chunk Invalidation on Edit
- **Status:** Edits applied during initial build, no runtime updates
- **File:** `render/chunks.rs` - no mechanism to mark chunks dirty
- **Missing:** Force chunk rebuild when block placed/broken
- **Impact:** Placed blocks appear only after chunk regenerates (on camera move)

---

## Technical Debt & Refactoring Opportunities

### High Priority

1. **Vertex Ownership Tracking**
   - **Problem:** Can't remove faces for broken blocks without knowing which vertices belong to them
   - **Solution:** Add block position metadata to `Vertex` struct or maintain separate index
   - **Effort:** Medium (requires mesh builder refactor)

2. **Chunk Dirty Flag System**
   - **Problem:** No way to trigger rebuild when edits occur
   - **Solution:** Add `dirty_chunks: HashSet<(i32, i32)>` to `ChunkCache`, check in update loop
   - **Effort:** Low (straightforward addition)

3. **Material Selection UI**
   - **Problem:** Hardcoded material ID in input handler
   - **Solution:** Add `selected_material: u32` to `Game`, handle number keys 1-9
   - **Effort:** Low (simple state + key binding)

### Medium Priority

4. **Raycast Performance**
   - **Problem:** Step-based ray marching is O(distance/step_size)
   - **Solution:** Use DDA algorithm for exact voxel traversal
   - **Effort:** Medium (algorithm change, but well-documented)

5. **Block Highlight Rendering**
   - **Problem:** No visual feedback for targeted block
   - **Solution:** Add wireframe cube rendering pass with depth test disabled
   - **Effort:** Medium (new pipeline + geometry)

6. **Persistence System**
   - **Problem:** Block edits lost on restart
   - **Solution:** Serialize `BlockStorage` to JSON/binary file, load on startup
   - **Effort:** Low (serialization is straightforward)

### Low Priority

7. **Collision Physics for Placed Blocks**
   - **Problem:** Walking collision only checks terrain heightmap
   - **Solution:** Extend `can_occupy()` to check `BlockStorage` for solid blocks
   - **Effort:** Medium (requires 3D collision detection)

8. **Water/Lava Fluid Simulation**
   - **Problem:** No fluid blocks
   - **Solution:** Add fluid physics system with flow propagation
   - **Effort:** High (complex simulation, out of scope for MVP)

---

## Recommended Implementation Roadmap

### Phase 1: Complete Core Editing (Week 1-2)

**Goal:** Make block breaking work and add visual feedback

1. **Add vertex ownership tracking** to mesh builder
   - Store block position with each vertex or face group
   - Enable face removal for broken blocks

2. **Implement chunk dirty system**
   - Mark chunks as dirty when edits occur
   - Force rebuild in next update cycle

3. **Add block highlight rendering**
   - Wireframe cube around targeted block
   - Use existing depth buffer, disable depth write

4. **Add material selection**
   - Number keys 1-9 for different materials
   - Visual indicator in HUD (text overlay)

**Deliverable:** Fully functional place/break with visual feedback

### Phase 2: Polish & Persistence (Week 3)

**Goal:** Make it feel like a complete game

1. **Add world persistence**
   - Save/load block edits to file
   - Integrate with existing viewpoint system

2. **Improve collision physics**
   - Check placed blocks in walking mode
   - Prevent placing blocks inside player

3. **Optimize raycasting**
   - Replace step-based with DDA algorithm
   - Add distance limit parameter

4. **Add sound effects** (optional)
   - Place/break audio feedback
   - Footstep sounds for walking

**Deliverable:** Polished, persistent block editing experience

### Phase 3: Extended Features (Future)

**Goal:** Expand beyond MVP

1. **Biome-specific blocks** (sand, gravel, wood types)
2. **Crafting system** (simple 2x2 grid)
3. **Inventory system** (collect broken blocks)
4. **Multiplayer support** (networked block updates)
5. **Cave generation** (3D noise for underground spaces)
6. **Water/lava fluids** (flow simulation)

---

## Performance Characteristics

### Current Metrics (Estimated)

| Operation | Time | Notes |
|-----------|------|-------|
| Chunk mesh build (base) | ~5-10ms | 64×64 chunk, no edits |
| Chunk mesh build (with edits) | +0.1ms per edit | Linear scaling |
| Raycast (5 blocks) | ~0.05ms | 50 steps × collision check |
| Block placement | <1ms | Storage + input handling |
| Frame rate (no edits) | 60+ FPS | Depends on GPU |
| Frame rate (many edits) | 55-60 FPS | Mesh rebuild overhead |

### Bottlenecks

1. **Chunk mesh generation** - Dominates CPU time during exploration
   - Mitigation: Async worker thread, one chunk at a time
   
2. **GPU upload** - Transferring vertex buffers
   - Mitigation: Batch uploads, reuse buffers where possible

3. **Raycast step size** - Smaller steps = more accurate but slower
   - Current: 0.1 units (50 steps for 5 blocks)
   - Optimization: DDA algorithm would reduce to ~5-10 steps

---

## Testing Coverage

### Unit Tests: 38 passing

**Coverage Areas:**
- ✅ Coordinate conversion (world ↔ chunk/local)
- ✅ Block storage operations (set, get, remove)
- ✅ Terrain generation determinism
- ✅ Mesh building for various terrain types
- ✅ Viewpoint save/load
- ✅ Shader compilation validation

**Missing Tests:**
- ❌ Raycasting accuracy
- ❌ Block placement integration
- ❌ Chunk rebuild on edit
- ❌ Collision physics with placed blocks

---

## Dependencies

### Core Dependencies

```toml
[dependencies]
bytemuck = "1.21"      # GPU buffer casting
glam = "0.29"          # Vector math
image = "0.25"         # Texture loading
noise = "0.9"          # Perlin noise generation
pollster = "0.4"       # Async blocking helper
wgpu = "24"            # Graphics abstraction
winit = "0.30"         # Window/input handling
```

### Dev Dependencies

```toml
[dev-dependencies]
naga = "24"            # WGSL shader validation
```

**Total Dependency Size:** ~50MB compiled  
**Build Time (clean):** ~2-3 minutes on M1 Mac  
**Build Time (incremental):** ~5-10 seconds

---

## Known Issues & Limitations

### Critical

1. **Broken blocks don't disappear** - Geometry remains visible
   - Workaround: None (requires vertex ownership refactor)
   - Impact: High (breaks core gameplay loop)

2. **No visual feedback for targeted block** - Player can't see what they'll edit
   - Workaround: Console messages show coordinates
   - Impact: Medium (reduces usability)

### Moderate

3. **Only stone blocks placeable** - No material selection
   - Workaround: Hardcode different IDs in source
   - Impact: Low (easy to fix with UI)

4. **Edits don't trigger immediate rebuild** - Must move camera to see changes
   - Workaround: Press R to regenerate (clears edits!)
   - Impact: Medium (confusing UX)

### Minor

5. **Raycast can miss thin geometry** - Step size may skip blocks
   - Workaround: Increase step frequency (slower)
   - Impact: Low (rare in practice)

6. **No collision with placed blocks** - Can walk through them
   - Workaround: None
   - Impact: Low (doesn't break gameplay, just unrealistic)

---

## Future Vision

### Short-Term (1-2 months)

- Complete block editing loop (place + break)
- Multiple block types with selection UI
- World persistence (save/load edits)
- Polished UX with visual feedback

### Medium-Term (3-6 months)

- Inventory system (collect blocks)
- Simple crafting (combine materials)
- Cave generation (underground exploration)
- Better collision physics

### Long-Term (6+ months)

- Multiplayer support
- Fluid simulation (water, lava)
- Mob AI and creatures
- Redstone-like mechanics
- Modding API

---

## Conclusion

BlockWorld has a solid foundation with working block placement, raycasting, and sparse edit storage. The core architecture is sound and extensible. The main gaps are in completing the breaking mechanic and adding UI systems for full gameplay.

**Recommended Next Steps:**
1. Implement vertex ownership tracking to enable block breaking
2. Add chunk dirty system for immediate visual feedback
3. Create material selection UI with number keys
4. Add block highlight rendering

With these additions, BlockWorld will transition from a "tech demo" to a genuinely playable Minecraft-like experience.

---

**Document Status:** Complete  
**Last Updated:** 2026-12-05  
**Author:** AI Analysis of Codebase  
**For Questions:** See inline code comments or README.md

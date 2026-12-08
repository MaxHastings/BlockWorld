# QA strategy

Status: DRAFT — gates that run for every slice/phase, plus the manual playtest
protocol. Per-phase checklists live in the phase design doc.

## Automated gates (run for every merge)

```sh
cargo build --release   # must be warning-free for our crates
cargo test --release    # must be all green
```

- One test filter at a time for `--nocapture` runs (tooling constraint)
- Perf ring benchmark (`profile_worker_persistent_cache_vs_fresh` in `voxel_mesh.rs`,
  `#[ignore]`d — timing-sensitive under parallel load) run standalone:
  `cargo test --release profile_worker -- --ignored --nocapture`; record in the
  phase design doc and compare against `TECHNICAL.md` budgets

## Test categories

| Category | What it protects | Examples |
| --- | --- | --- |
| Unit | voxel get/set, classifier, coordinate math | `terrain.rs`, `blocks.rs` tests |
| Golden/determinism | same seed → identical output | `same_seed_produces_same_voxels`, `golden_chunk_hashes_guard_consolidation` |
| Mesher invariants | face counts, culling, UVs, materials | `voxel_mesh.rs` tests |
| Integration | edit → dirty → remesh → boundary correct; scenario flows | scenario tests below |
| Look-identical refactor guards | voxel-compare before/after | Phase 2a |

## Integration scenario tests (consolidation — present, not planned)

Each item of the consolidation plan's §6 checklist maps to a named, green test:

1. **Swim in ocean** (3.3/3.4): `falling_into_water_engages_swim_physics`,
   `swimmer_climbs_out_onto_a_beach`, `a_deep_water_cliff_stays_unclimbable`,
   `swim_up_speed_is_bounded_by_swim_velocity`, `sink_speed_is_clamped_at_sink_speed`,
   `player_never_sinks_through_the_floor`, `surface_bobbing_is_stable_over_100_seconds`,
   `water_does_not_block_movement`
2. **Torch at chunk border** (5.2): `torch_light_crosses_chunk_border`
3. **Viewpoint + world interaction** (1.1): `same_seed_viewpoint_keeps_edits_without_backup`,
   `viewpoint_different_seed_backs_up_live_world`, `save_with_backup_rotates_differing_seed`,
   `save_with_backup_same_seed_writes_no_backup`, `rotate_aside_keeps_newer_same_seed_backup`,
   `missing_or_corrupt_world_produces_no_backup`
4. **Persistence round-trip** (1.2): `round_trips_seed_and_edits`,
   `invalid_material_ids_are_rejected`, `boundary_material_ids_load`
5. **Particles in a cave** (5.1): `light_probe_surface_bright_underground_dark`,
   `light_probe_underwater_is_attenuated`, `light_probe_near_torch_is_lit`
6. **Held icon over water** (8.3): `held_icon_stays_in_bounds_and_lower_right_quadrant`
   (visually owner-checked)
7. **Walk in a cave** (3.1/3.2): `walking_in_a_cave_rests_on_the_cave_floor`,
   `walking_horizontally_inside_a_cave_works`, `walking_under_an_overhang_works`,
   `a_two_block_wall_blocks`, `a_one_block_step_is_auto_climbed`,
   `falling_from_a_ledge_lands_on_the_ground_below`
8. **Ocean floor composition** (2.1/2.2): `ocean_floors_are_sandy_and_free_of_grass_and_snow`,
   `no_trees_below_sea_level_or_in_beach_bands`, `low_terrain_fills_with_water`
9. **Vegetation vs edits** (2.3): `digging_a_grass_column_removes_its_plant`,
   `placing_a_block_on_grass_removes_its_plant`, `desert_surface_is_sand_and_rejects_plants`,
   `sand_surface_carries_no_plants`, `ocean_floor_chunk_has_no_plants`,
   `dry_meadow_chunks_still_have_plants`
10. **Golden drift** (0.2): `golden_chunk_hashes_guard_consolidation`

## Manual playtest protocol (human gate)

Every phase ends with a playtest by the product owner. Baseline checklist
(extend per phase in its design doc):

- [ ] World loads; frame rate feels smooth; no visual artifacts
- [ ] Fly and walk; gravity/collision behave
- [ ] Break and place blocks; highlight tracks the targeted block
- [ ] Edits at chunk boundaries leave no seams
- [ ] Day/night cycle, shadows, sky behave
- [ ] `--seed` reproduces a landscape; viewpoint save/load works
- [ ] Phase-specific items from the design doc checklist

## Bug tracking

Proposal (confirm): GitHub Issues on the repo for anything not fixed in the
current slice; light labels (`bug`, `perf`, `feel`). Alternative: in-repo
`BUGS.md` if we prefer zero external tooling.

## Release gate (per phase)

1. Automated gates green
2. Perf within budget (numbers recorded)
3. Playtest checklist passed
4. Docs updated (ROADMAP, ARCHITECTURE, ADRs as applicable)
5. PR merged; milestone tag optional
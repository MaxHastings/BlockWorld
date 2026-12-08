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
| Golden/determinism | same seed → identical output | planned for generation phases |
| Mesher invariants | face counts, culling, UVs, materials | `voxel_mesh.rs` tests |
| Integration | edit → dirty → remesh → boundary correct | planned for edit/persistence phases |
| Look-identical refactor guards | voxel-compare before/after | Phase 2a |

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
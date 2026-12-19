# Test Plan

## How to run (Windows)

```bash
source scripts/win-env.sh
cargo test -p rnote-compose -p rnote-engine
```

The UI crate is built through meson (see PLATFORM_SUPPORT.md).

## Current suites

| Suite | Location | Tests | Covers |
|---|---|---|---|
| Smoothing | `rnote-compose/src/penpath/smoothing.rs` | 13 | reference formula parameters, input sanitisation, identity at 0, endpoints kept, jitter reduction, straight lines stay straight, maximum smoothing tends to a straight line, zoom invariance, pressure smoothing, degenerate inputs (empty, single, zero length), incremental = batch, tail continuity, duplicate inputs |
| Smoothed builder | `rnote-compose/src/builders/penpathsmoothedbuilder.rs` | 1 | every element emitted exactly once; emits while drawing; endpoints |
| Brush integration | `rnote-engine/src/pens/brush.rs` | 1 | `Engine`, pen events, `Brush` with the Smoothed builder, the stored `BrushStroke` |
| Camera (upstream) | `rnote-engine/src/camera.rs` | 2 | |

## Planned categories (from the specification)

- File-format round trips and migrations (each `maj0min*` upgrade path); corrupt and truncated files.
- Undo/redo: record → undo → redo restores identical stores.
- Camera: rotation round trip (doc ↔ surface), culling with a rotated viewport.
- Golden images for brush determinism (render to PNG, compare against a tolerance).
- Property-based tests (`proptest`) for smoothing and geometry, if the dependency is approved.
- Fuzzing the `.rnote` and `.xopp` parsers.

## Manual checks

- Windows 10 19045: the app starts after `meson install` (launch check, 15 s, no errors apart from upstream GTK min-size warnings).
- Drawing with the Smoothed builder has not yet been checked by hand on a device. **Not verified.**

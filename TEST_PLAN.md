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
| Camera | `rnote-engine/src/camera.rs` | 10 | upstream transform/viewport; angle normalisation; rotation keeps the viewport centre fixed; doc ↔ surface round trip and distance preservation under rotation; rotated viewport contains every visible corner; pan deltas follow the screen; focal-point pinning; snapping; serde with and without `rotation` |
| Raw input on brush strokes | `rnote-engine/src/strokes/brushstroke.rs` | 8 | raw input set/validated, transformed with the stroke, re-smoothing, sub-stroke slicing |
| Brush config | `rnote-engine/src/pens/pensconfig/brushconfig.rs` | 1 | smoothness step, clamping, builder switch only on increase |
| Engine: smoothing | `rnote-engine/src/tests/smoothing.rs` | 5 | raw input kept by Smoothed only; selection re-smoothing is undoable; raw input survives an `.rnote` round trip; eraser split keeps raw slices |
| Engine: camera rotation | `rnote-engine/src/tests/camera_rotation.rs` | 3 | rotation about a pivot keeps it fixed; snapping; rotation survives an `.rnote` round trip |

## Planned categories (from the specification)

- File-format round trips and migrations (each `maj0min*` upgrade path); corrupt and truncated files.
- Undo/redo: record → undo → redo restores identical stores.
- Golden images for brush determinism (render to PNG, compare against a tolerance).
- Property-based tests (`proptest`) for smoothing and geometry, if the dependency is approved.
- Fuzzing the `.rnote` and `.xopp` parsers.

## Manual checks

- Windows 10 19045: the app starts after `meson install` (launch check, 15 s, no errors apart from upstream GTK min-size warnings).
- Drawing with the Smoothed builder has not yet been checked by hand on a device. **Not verified.**
- Two-finger rotation has not been tried on a touchscreen (none available). **Not verified.**
- Windows 10 19045, after the repeat-node background change: a screenshot of a new document shows the dot pattern rendered and aligned. Extreme zoom levels (2 %, 6400 %) have not been looked at. **Not verified.**

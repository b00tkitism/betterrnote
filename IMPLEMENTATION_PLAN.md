# Implementation Plan

The phases follow the master specification, in order of what depends on what. Each step ends with fmt, clippy, the tests, a meson build and a launch check on Windows.

## Phase 0: Audit and baseline (done)

- Upstream pinned at `8f2c599d`. Build environment set up: MSYS2 UCRT64 and the `stable-x86_64-pc-windows-gnu` toolchain (see BUILDING-WINDOWS notes in PLATFORM_SUPPORT.md).
- Baseline: everything builds; the existing tests pass (2 passed, 1 ignored).
- Audit recorded in FEATURE_PARITY.md; reference map in docs/reference/concepts-engine.md.

## Phase 1: Core engine (current)

1. **SMO-001/002/004:** Gaussian smoothing builder. **Done and tested.**
2. **STR-002:** keep the raw input on `BrushStroke`, with a file-format migration and round-trip tests.
3. **SMO-003 / STR-005:** re-smooth the selected strokes from their raw input (undoable).
4. **CAN-006/007/008:** camera rotation, the two-finger rotate gesture, reset rotation, and rotation snapping near 0°. Reference first: `input-CanvasPinchGesture`.
5. **CAN-004:** configurable zoom limits; precision tests at large coordinates.
6. **TST-001:** history (undo/redo) tests and file-format round-trip tests.

## Phase 2: Brushes and rendering

- **INP-006 / STR-003:** tilt and azimuth through the whole pipeline.
- **BRU-004:** stamp brush renderer and brush parameter model. Reference: `StampStrokeRenderer`, `PencilStrokeRenderer`, grain shaders.
- **BRU-005:** brush presets. **STR-006:** editable pressure curve.
- **PERF-001:** benchmark harness before any change to the renderer.

## Phase 3: Layers and editing

- **LAY-001/002:** layer model and panel. **TRF-005:** z-order. **TRF-003:** flip.
- **NUD-001:** nudge. **SLC-001:** slice. **ERS-002:** exact partial erase. **MSK-001:** masks.

## Phase 4: Precision

Shape guides, shape recognition, snapping, perspective grids, measurement.

## Phase 5: Interface

Tool wheel, colour wheel, eyedropper, palettes, selection inspector.

## Phases 6–9

Gallery, object library, PSD/DXF, the platform extraction study, sync, optimisation (as in the specification).

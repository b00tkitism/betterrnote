# Tasks

The highest-priority unblocked task comes first.

| ID | Task | Feature | Status |
|---|---|---|---|
| T-000 | Pin the reference Concepts version | — | DONE (2026.12.2.0 x64; IDA binaries match the installed package by SHA-256, see docs/reference/concepts-engine.md) |
| T-001 | Gaussian smoothing algorithm and incremental smoother | SMO-001/002/004 | TESTED |
| T-002 | `PenPathSmoothedBuilder`, `PenPathBuilderType::Smoothed`, `BrushConfig::smoothness`, UI row | SMO-001 | TESTED (engine integration test; launch check passes; drawing not yet checked by hand) |
| T-003 | Raw input samples on `BrushStroke` (optional serde field, no migration needed) | STR-002 | TESTED |
| T-004 | Re-smooth selection from raw input | SMO-003 | TESTED |
| T-005 | Camera rotation (engine) | CAN-006 | TESTED |
| T-006 | Two-finger rotate gesture and reset rotation | CAN-007/008 | IMPLEMENTED (no touch device to test) |
| T-007 | Trace where the GaussianParameter `scale` is set in the reference (confirm it is the zoom) | SMO-001 | PARTIAL: confirmed it is stored per stroke (matches `RawInput::zoom`); the writer is behind unresolved virtual calls |
| T-008 | History and file round-trip tests | TST-001 | TESTED (undo/redo, redo discard, trash undo, round trip, corrupt/truncated files, six older-format files) |
| T-009 | Benchmark harness (stroke generation, rendering, load/save) | PERF-001 | IMPLEMENTED (first results recorded; 100k-stroke run still to do) |
| T-010 | Smoothness increase/decrease shortcuts | SMO-005 | IMPLEMENTED (unit-tested config step; shortcut not tried by hand) |
| T-011 | Stacking order of the selection | SEL | TESTED |
| T-013 | Flip selection; zoom to fit drawing/selection | TRF-003, CAN-009 | TESTED in the engine (7 tests); UI entries not tried by hand |
| T-014 | Nudge tool | NUD-001 | TESTED in the engine (pull and push, 19 tests), not tried by hand. Open: touch tolerance |
| T-015 | Slice tool with exact stroke splitting | SLC-001, STR-008 | TESTED in the engine (17 tests), not tried by hand. Open: cut-point highlights, exact cut in the eraser's split mode |
| T-016 | Width and opacity of the selection | STR-004 | TESTED in the engine (6 tests), sliders not tried by hand. Open: brush type replacement |
| T-017 | Group / ungroup, invert selection, align, distribute | STR-009, TRF-006, TRF-007, SEL-003 | TESTED in the engine (8 tests), buttons not tried by hand |
| T-018 | Colour picker tool | COL-003 | TESTED in the engine (1 test), not tried by hand. Open: sampling rendered pixels |
| T-019 | Atomic save, tap undo/redo, shift-click deselect | DOC-003, INP-008, SEL-004 | Tests pass; tap gesture not tried on a touchscreen, saving not tried by hand |
| T-020 | Shape recognition | PRC-003 | TESTED (11 tests), not tried by hand. Open: triangle snapping, multi-stroke shapes |
| T-021 | Key-point snapping and shape guides | PRC-005, PRC-002 | TESTED in the engine (15 tests), not tried by hand. Open: arc / angle guides, guide rotation, snapping while moving a selection |
| T-022 | Measurements of the selection | MEA-002 | TESTED in the engine (4 tests), popover not tried by hand. Open: live labels, drawing scale |
| T-023 | Minimum pressure width and tapered ends | STR-006, STR-007 | TESTED by rendering (3 tests), not tried by hand. Open: freely editable curve |
| T-024 | Natural (stamp) brushes with presets | BRU-004, BRU-005, REN-010 | TESTED in compose and engine (11 tests), sample picture checked by eye, not tried by hand in the app. Open: watercolour, textures, user presets |
| T-025 | Saved views and configurable undo limit | CAN-010, HIS-002 | TESTED in the engine (5 tests), menu and setting not tried by hand |
| T-026 | DXF export | IO-005 | TESTED (6 tests) and read back with ezdxf; dialog not tried by hand, not opened in a CAD program |
| T-027 | Non-destructive masks | MSK-001, REN-009 | TESTED through the export path (10 tests); the screen path and the UI were not tried by hand. Open: editing single masks |
| T-028 | Tool wheel with eight tool slots | UI-001 | TESTED in the engine (10 tests) and the UI (4 tests); the wheel was checked in a screenshot of the app window (Concepts layout, light in both themes), its clicks, drags and the colour wheel were not tried by hand. Open: rotation, bar form, tool list per slot |
| T-029 | Artboard | CAN-011, CAN-009 | TESTED in the engine (7 tests + pdf checked with pypdf); settings group and Ctrl+7 not tried by hand. Open: dragging its edges, custom presets, grid confined to it |
| T-012 | User layers: model, engine operations, rendering/export, panel | LAY-001, LAY-002, LAY-004 | TESTED in the engine (14 tests); panel IMPLEMENTED, not tried by hand. Open: drag-to-reorder, thumbnails, blend modes, automatic layering mode |

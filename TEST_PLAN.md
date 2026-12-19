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
| Element sample data | `rnote-compose/src/penpath/element.rs` | 7 | element stays 32 bytes; tilt/time absent by default and not written; serde round trip; older elements load; clamping; tilt rotates with the element; speed |
| Engine: history and files | `rnote-engine/src/tests/history_and_files.rs` | 7 | tilt and time recorded for the Simple and Smoothed builders and kept through save/load; undo/redo restores every step; a new action discards redo; trashing a selection is undoable; `.rnote` round trip; empty, garbage, truncated and bit-flipped files are rejected or loaded without a panic; the six upstream sample files (v0.5.5 to v0.15.0) load, re-save within 0.2 units and are stable on a second save |
| Engine: benchmarks | `rnote-engine/src/tests/bench.rs` | 4 (ignored) | see PERFORMANCE.md |
| Engine: stacking order | `rnote-engine/src/tests/z_order.rs` | 7 | drawing order; to front/back; several strokes keep their relative order; forward/backward step over overlapping strokes; step without overlap; undo/redo and save/load; nothing selected |
| Engine: camera rotation | `rnote-engine/src/tests/camera_rotation.rs` | 3 | rotation about a pivot keeps it fixed; snapping; rotation survives an `.rnote` round trip |
| Engine: layers | `rnote-engine/src/tests/layers.rs` | 14 | one layer by default; strokes go to the active layer; layer order decides stacking; hidden layers are not drawn, selected or erased; locked layers are drawn but not selected, erased or split; drawing never lands on a hidden or locked layer; removing a layer (not the last); merge down keeps stacking; duplicate; move selection to a layer; select layer contents; undo/redo of layer changes; opacity clamping and slider drags as one undo step; save/load; older files get a single layer |
| Engine: flip and fit | `rnote-engine/src/tests/flip_and_fit.rs` | 7 | flip mirrors about the selection centre and keeps the stroke width; flipping twice restores; vertical flip with undo/redo; save/load of a flipped stroke; nothing selected; fitted bounds are inside the view, centred and fill 90 % at four rotations and three aspect ratios; fit zoom respects the zoom limits and an unsized view; content and selection bounds |
| Nudge math | `rnote-compose/src/penpath/nudge.rs` | 8 | σ from the tool size; grabbed point moves fully, weights fall off monotonically and symmetrically; path ends stay in place; far points are not moved; grabbing between two points moves the grabbed position exactly; grabbing an end; degenerate inputs; nearest position on a polyline |
| Engine: nudge tool | `rnote-engine/src/tests/nudge.rs` | 11 | a pull bends the stroke, follows the pen and keeps both ends; one pull is one undo step; cancel restores; only a stroke under the pen is grabbed (nearest wins); locked and hidden layers are not grabbed; reach follows tool size and zoom; a nudged smoothed stroke keeps its shape when re-smoothed and survives save/load; push moves a stroke ahead of the tool onto the circle's edge and is one undo step; a fast push does not jump over the stroke; cancel restores; push only moves the first stroke it touches |
| Slice math | `rnote-compose/src/penpath/slice.rs` | 7 | a cut across a line leaves two pieces ending at the capsule, pressure interpolated; untouched paths and invalid input; cutting an end or everything; whole segments inside are removed; a path crossing twice gives three pieces; cubic and quadratic curves are cut exactly and the pieces stay on the original curve; a thin cut through a very long segment is not missed |
| Engine: slice tool | `rnote-engine/src/tests/slice.rs` | 10 | exact split at the tool width; one cut over two strokes is one undo step; cancel restores; pressing without moving cuts nothing; a fast movement does not skip strokes; pieces keep layer and stacking order; locked and hidden layers are not cut; cutting a whole stroke away removes it; the width is on screen (zoom); pieces of a smoothed stroke can be re-smoothed and saved |
| UI: renderer preference | `env.rs` (1) | the setting maps to GSK_RENDERER, unknown values keep the platform default |
| Engine: artboard | `document/artboard.rs` (3), `tests/artboard.rs` (4 + 1 ignored pdf sample writer `RNOTE_ARTBOARD_PDF`) | centre kept on resize/flip, limits, presets in both orientations, outside parts, placed in the view, to the view, export cut to it, saved and loaded |
| Engine: stepping the tool in use | `tests/tool_slots.rs` (1 more) | size steps are proportional and undo each other, opacity steps by tenths and is clamped, other slots are not touched, tools without size/colour are left alone |
| UI: tool wheel and colour wheel | `toolwheel.rs` (2), `colorwheel.rs` (2) | regions of the wheel, short sizes; HSL round trip through RGB, hex written and read |
| Engine: tool properties | `pens/pensconfig/toolslots.rs` (2 more) | colour goes to one pen only and to all styles of the brush; size, opacity and smoothing with their limits |
| Engine: tool slots | `pens/pensconfig/toolslots.rs` (3), `tests/tool_slots.rs` (5) | default tools, capture/apply, repair of bad slots, switching changes what is drawn, a slot keeps its settings, the active slot follows a tool picked elsewhere, reset, saved with the settings and read from older settings |
| Engine: masks | `rnote-engine/src/tests/masks.rs`, `engine/rendering.rs` (`mask_runs_tests`) | 8 + 2 (+1 ignored: writes a sample Svg) | renders the export and checks pixels: a mask hides the ink under it and deletes nothing; later ink is not hidden; only its own layer; half-opaque masks hide half; clearing brings the ink back and can be undone; not selectable, not in outline exports; saving and loading; Svg uses mask elements and no filters; strokes are divided into runs at the masks |
| Engine: DXF export | `rnote-engine/src/tests/dxf_export.rs` | 2 (+1 ignored: writes a sample file) | polylines in millimetres on their layers; hidden layers left out, export through `export_doc`. By hand once: sample read with ezdxf 1.4.5, audit without errors |
| DXF writer | `rnote-engine/src/dxf.rs` | 4 | sections and end of file; polylines with y up, closed flag, layer table, colour; valid layer names and colours; outlines that can not be drawn are left out |
| Engine: saved views and undo limit | `rnote-engine/src/tests/saved_views_and_history_limit.rs` | 5 | a saved view brings back position, zoom and rotation; naming, renaming, removing; saved with the document and bad values are harmless; the history holds as many steps as set; lowering the limit drops the oldest steps and the limit stays in range |
| Engine: natural brush | `rnote-engine/src/tests/stamp_brush.rs` | 5 (+1 ignored: writes a sample picture) | strokes get the stamp style and their own seed; ink along the whole path and the same picture every time, for all presets; the last segments render on their own; saving and loading; presets keep the colour |
| Stamp style | `rnote-compose/src/style/stamp/mod.rs` | 6 | even steps along the path; pressure changes size and opacity; a path drawn in parts has the same stamps as the whole; scatter is bounded and seeded; a dot is one stamp and bad values are handled; presets keep colour and seed |
| Solid brush rendering | `rnote-engine/src/tests/shape_recognition.rs` (`solid_rendering`) | 3 | renders strokes and measures the ink: minimum width at low pressure; tapered ends get thinner and the middle keeps its width; a part of a stroke that is still drawn tapers only at its start |
| Engine: measurements | `rnote-engine/src/tests/measurements.rs` | 4 | length of a stroke in millimetres; a closed stroke has an area; several strokes add up; independent of zoom and rotation |
| Engine: key-point snapping | `rnote-engine/src/tests/snapping.rs` | 5 | a line snaps to the ends of a stroke; the end snaps too, the middle of a stroke does not; can be turned off; distance is on screen, hidden layers ignored; key points of shapes |
| Engine: shape guides | `rnote-engine/src/tests/guides.rs` | 5 | strokes follow a line guide; follow an ellipse guide, free without one; choosing a guide; the guide tool drags handles and moves the guide; saved with the document |
| Guide geometry | `rnote-engine/src/guide.rs` | 5 | projection onto line, rectangle and ellipse guides; handles; a new guide is centred in the view |
| Engine: shape recognition | `rnote-engine/src/tests/shape_recognition.rs` | 4 | a drawn circle is replaced (both builders), no raw input kept; off by default and one undo step; non-shapes stay as drawn; saved and loaded |
| Shape recognition math | `rnote-compose/src/penpath/recognize.rs` | 7 | line; wobbly rectangle gets right angles; near-square becomes a square; triangle, and a kite is left alone; circle and rotated ellipse; scribbles, stars, tiny and broken input are not recognized; outlines are closed |
| Atomic file write | `rnote-engine/src/utils.rs` | 2 | writes and replaces without leftovers; a failed write leaves the old file untouched |
| Multi-finger taps | `rnote-engine/src/taps.rs` | 4 | two and three finger taps; one finger is no tap; moving, slow or late fingers are no tap; cancelled and odd sequences, clock wrap-around |
| Engine: groups, invert, align, distribute | `rnote-engine/src/tests/selection_groups.rs` | 8 | selecting one stroke of a group selects the group; ungroup and undo; a group needs two strokes and absorbs older groups; groups are saved, duplicates form their own group; inverting the selection; aligning to edges and centre; a group is aligned as a whole; distributing makes the gaps equal |
| Engine: selection properties | `rnote-engine/src/tests/selection_properties.rs` | 6 | width of the selection changes without changing the path, bounds grow, undo/redo; width limits and invalid values; opacity keeps the colour and is clamped; a slider drag is one undo step; nothing selected or same value changes nothing; saved and loaded |

## Planned categories (from the specification)

- Golden images for brush determinism (render to PNG, compare against a tolerance).
- Property-based tests (`proptest`) for smoothing and geometry, if the dependency is approved.
- Fuzzing the `.rnote` and `.xopp` parsers.

## Manual checks

- Windows 10 19045: the app starts after `meson install` (launch check, 15 s, no errors apart from upstream GTK min-size warnings).
- Drawing with the Smoothed builder has not yet been checked by hand on a device. **Not verified.**
- Two-finger rotation has not been tried on a touchscreen (none available). **Not verified.**
- The layers panel (header bar) has been built and the app starts with it, but its buttons, rename field and opacity slider have not been clicked through. Layer opacity on screen has not been looked at. **Not verified.**
- The two-finger / three-finger tap gestures have not been tried on a touchscreen (none available). **Not verified.**
- Saving through the new atomic write has not been tried from the running app. **Not verified.**
- The slice tool has not been used by hand. **Not verified.**
- The nudge tool has not been used by hand: the feel of the pull and its cursor circle are unchecked. **Not verified.**
- Pen tilt has not been read from a real pen (none available); only the storage and file path are tested. **Not verified.**
- Windows 10 19045, after the repeat-node background change: a screenshot of a new document shows the dot pattern rendered and aligned. Extreme zoom levels (2 %, 6400 %) have not been looked at. **Not verified.**

## Findings from tests

- The `.rnote` format rounds numbers to three decimals on save (upstream behaviour). A document loaded from an older, full-precision file therefore shifts slightly on its first save: up to 0.0005 units for coordinates, and up to about 0.1 units for images, because their scale factor is rounded too. A second save changes nothing. The same rounding applies to the new fields (raw input, view rotation: 0.001 rad ≈ 0.06°).

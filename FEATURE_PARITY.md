# Feature Parity Matrix — Rnote → Concepts Pro

Baseline: upstream Rnote `8f2c599d1a8111b7b47cb4276012bb534309f3ab` (2026-12-17, "feat: add quickly accessible zoom buttons (#1924)").
Reference: Concepts for Windows. The binaries `TopHatch.Concepts.dll` and `TopHatch.Concepts.Core.dll` (native C++ "FluidEngine", namespace `th::`) were inspected in IDA.
The reference version string couldn't be read from the binary (IDA reports `binary_version: unknown`), so it still needs pinning (see TASKS.md T-000).
iPadOS behaviour comes from the public manual at https://www.concepts.app/en/manual.
Reference findings are summarised in [docs/reference/concepts-engine.md](docs/reference/concepts-engine.md).

Status values: `NOT_STARTED`, `PARTIAL`, `IN_PROGRESS`, `IMPLEMENTED`, `TESTED`, `VERIFIED`, `BLOCKED`.
- **"Upstream"** marks functionality that already existed in Rnote at the baseline, with its status as audited.
- **`TESTED`** means there are automated tests.
- **`VERIFIED`** additionally requires manual verification on a device; nothing has reached it yet.
- **Priority:** P0 = foundational, P1 = core parity, P2 = important, P3 = nice to have.
- **Platforms:** "Desktop" = the platforms the GTK4 frontend runs on (Linux, Windows, macOS). Only Windows (MSYS2 UCRT64) has been built in this effort so far.

The completion percentages at the end are counted from the rows of this table; they are not estimates.

## 1. Canvas & camera

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| CAN-001 | Infinite canvas, all directions | IMPLEMENTED (upstream) | `document/layout.rs` `Layout::Infinite` | none | P0 | Strokes can be drawn at any coordinate; doc expands around content |
| CAN-002 | Pan (unrestricted) | IMPLEMENTED (upstream) | `rnote-ui/src/canvaswrapper.rs` drag gestures, `camera.rs` | none | P0 | Pan in all directions with touch/mouse/trackpad |
| CAN-003 | Smooth zoom, zoom to cursor/focal point | IMPLEMENTED (upstream) | `canvaswrapper.rs` ctrl+scroll, `GestureZoom`; `Camera::zoom_w_timeout` | review smoothness vs reference pinch | P0 | Zoom keeps the point under the cursor / pinch centre fixed |
| CAN-004 | Configurable zoom limits / extreme zoom | PARTIAL | range widened to 2 %–6400 % (`Camera::ZOOM_MIN=0.02`, `ZOOM_MAX=64`); background drawn as one `gsk::RepeatNode` (cost no longer grows with the number of visible tiles), pattern hidden below 6 px on screen, tile bitmap capped at 2048 px. Stroke bitmaps were already clipped to the viewport. The reference keeps `minZoom`/`maxZoom` in its managed layer; values not recovered | user-configurable limits; jitter measurement at high zoom / large coordinates (CAN-005); benchmark low-zoom stroke rendering | P1 | Zoom 0.01..100 without visible jitter |
| CAN-005 | Large-coordinate precision (floating origin) | NOT_STARTED | f64 doc coords; cairo uses f64 | measure jitter at 1e6..1e9; render relative to viewport origin | P2 | No visible jitter at 1e7 coordinates |
| CAN-006 | Free canvas rotation | TESTED | **new**: `Camera::rotation` (radians, serialized with default 0, saved in `.rnote`), rotation about the viewport centre in `transform()` and `transform_for_gtk_snapshot()`, rotated viewport = AABB of the rotated visible rect (culling), rotation-aware `transform_bounds`/`transform_inv_bounds`, pan deltas mapped through the rotation (`surface_delta_to_offset_delta`), zoom tools keep the focal point (`offset_for_doc_pos_at_surface_pos`) | known gaps: offset clamping in fixed-size layouts uses unrotated bounds; cached stroke bitmaps are resampled when rotated (slight blur until a rotation-aware re-render) | P0 | Canvas rotates freely; drawing/selection/export unaffected (world coordinates) |
| CAN-007 | Two-finger rotation, combined pan+zoom+rotate | IMPLEMENTED | **new**: `GestureRotate` grouped with `GestureZoom` in `canvaswrapper.rs`; one handler pins the document point under the starting centroid to the current centroid while zoom and angle follow the fingers (like the reference `CanvasPinchGesture` update, which sets translation, rotation and scale together and uses a constant rotation when rotation is disabled). Setting `canvas-rotation` turns rotation off | not tested on a touch device (none available) | P0 | Simultaneous pan/zoom/rotate about gesture centroid |
| CAN-008 | Reset rotation / reset zoom | IMPLEMENTED | `zoom-reset`; **new** `win.reset-canvas-rotation` (Ctrl+Alt+0, canvas menu); rotation snapping to multiples of 90° at the end of a pinch when within 5° (setting `canvas-rotation-snap`, cf. the reference `canvasRotationSnapEnabled`; the reference threshold was not found, 5° is our choice) | — | P1 | Actions reset camera state, undo not affected |
| CAN-009 | Fit drawing / selection / artboard to viewport | TESTED | `zoom-fit-width`, zoom to fit the drawing (Ctrl+9), the selection (Ctrl+8) and the artboard (Ctrl+7, canvas menu and artboard settings), rotation-aware with a 10 % margin (reference: `ZoomToFit`, `ZoomToSelection`) |  | P1 | Bounds fill viewport with margin |
| CAN-010 | Saved viewports / bookmarks | TESTED | `Document::viewports` (`SavedViewport`: name, centre, zoom, rotation; saved with the file), `Engine::{save_viewport, go_to_viewport, rename_viewport, remove_viewport, clear_viewports}`; canvas menu → Saved Views (save, go to, remove all). Not in the reference (its Bookmarks are saved tool slider values); own design. 3 tests; menu not tried by hand | renaming and removing a single view from the menu (engine has both) | P2 | Bookmarks persist in file, restore exact camera |
| CAN-011 | Artboards (multiple, custom size, orientation) | TESTED | one artboard per drawing as in the reference (`document/artboard.rs`, saved with the drawing): 19 presets (paper at 96 dpi, screens, social); settings group (`settingspanel/artboard.rs`) with Infinite / 1024×768 / A4 / 1080p and a list of the others, width and height, flip, fit to view, show; set to preset keeping the orientation; outside dimmed and a thin frame on screen; exports and printing cut to it (pdf pages get its size, checked with pypdf). 10 tests; settings not tried by hand | dragging its edges on the canvas, custom presets, grid confined to it | P1 | Create/resize/rotate artboards; export each |
| CAN-012 | Canvas backgrounds, paper textures, transparent | PARTIAL | `document/background.rs` colour + pattern | paper textures (procedural), transparent export option exists | P2 | Choose colour/texture; export with/without |
| CAN-013 | Fullscreen / distraction-free / presentation | PARTIAL | fullscreen action exists in UI | distraction-free hides all chrome; presentation mode | P2 | Toggle hides UI, canvas still usable |
| CAN-014 | Persistent camera state | IMPLEMENTED (upstream) | `engine/snapshot.rs` camera | none | P1 | Reopen restores view |
| CAN-015 | Smooth camera animations | NOT_STARTED | — | animated transitions for fit/reset | P3 | Transitions ≤ 250 ms, interruptible |
| CAN-016 | High-DPI rendering | IMPLEMENTED (upstream) | `Camera::scale_factor`, `image_scale()` | verify fractional scaling on Windows | P1 | Crisp at 100/150/200 % |

## 2. Rendering

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| REN-001 | Variable-width vector stroke rendering | IMPLEMENTED (upstream) | `rnote-compose/src/style/smooth`, piet-cairo | none | P0 | Pressure → width |
| REN-002 | Per-stroke raster cache, regen on zoom | IMPLEMENTED (upstream) | `store/render_comp.rs`, `engine/mod.rs` | none | P0 | |
| REN-003 | Viewport culling + spatial index | IMPLEMENTED (upstream) | `store/keytree.rs` (rstar) | must handle rotated viewport (CAN-006) | P0 | |
| REN-004 | Background (threaded) rendering | IMPLEMENTED (upstream) | rayon tasks `regenerate_rendering_*_threaded` | none | P0 | |
| REN-005 | Incremental rendering while drawing | IMPLEMENTED (upstream) | `append_rendering_last_segments` | none | P0 | |
| REN-006 | GPU-accelerated stroke rendering (wgpu/Vello) | NOT_STARTED | GTK GSK renders cached textures | benchmark first (PERFORMANCE.md); evaluate Vello | P2 | Only after benchmark shows need |
| REN-007 | Tile / multi-resolution caches, LOD | PARTIAL | background pattern LOD (hidden below 6 px on screen) and a single repeat node | stroke LOD, evaluate after benchmarks | P2 | 100k-stroke benchmark ≥ 60 FPS pan |
| REN-008 | Blend modes (stroke/layer) | PARTIAL | highlighter pass uses a separate blend | general blend modes per layer | P2 | Multiply/screen/etc. per layer, exported correctly |
| REN-009 | Non-destructive masks | PARTIAL | masks in the screen renderer, the cairo exports and the Svg export, see MSK-001 | see MSK-001; no performance measurement | P2 | |
| REN-010 | Brush textures (stamp/grain shaders) | PARTIAL | `style/textured` dot texture (upstream); **new**: stamp renderer with procedural grain and soft tips (BRU-004) | grain textures locked to the paper (reference `lockGrainPosition`, `GrainTexture`), GPU shaders | P1 | Pencil/charcoal look generated from stroke data |
| REN-011 | Deterministic rendering | PARTIAL | textured style seeded (`seed`) | golden-image tests | P1 | Same input → identical pixels |
| REN-012 | GPU device-loss recovery / software fallback | NOT_STARTED | GSK handles renderer choice (`env.rs` sets vulkan / dcomp) | document behaviour | P3 | |

## 3. Editable stroke model

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| STR-001 | Unique stroke ID, drawing order | IMPLEMENTED (upstream) | slotmap `StrokeKey`, `ChronoComponent` | stable persistent IDs across save/load | P1 | |
| STR-002 | Original input samples retained | TESTED | **new**: `BrushStroke::raw_input: Option<RawInput>` (raw elements, smoothness, start zoom), set by the Smoothed builder, sliced by the eraser, transformed with the stroke; optional serde field, so older files load unchanged | timestamps (STR-003) | P0 | Raw input survives save/load; re-smoothing reproducible |
| STR-003 | Tilt, azimuth, velocity, timestamps per sample | IMPLEMENTED | **new**: `Element` stores an optional tilt (x/y, −1..1) and the time since stroke start (ms), packed into 8 bytes (element is 32 bytes); `tilt()`, `azimuth()`, `time()`, `speed_to()`. The brush records the time; the UI reads GDK `Xtilt`/`Ytilt` (incl. motion history) and turns them into canvas directions when the view is rotated. Optional serde fields, older files load unchanged. Kept by the Simple, Curved and Smoothed builders and in the raw input | not checked with a real pen (none available); the Modeled builder drops it; nothing renders from tilt yet (needs stamp brushes, REN-010) | P1 | Values round-trip through file |
| STR-004 | Post-drawing brush / colour / width / opacity change | PARTIAL | selection colour change (upstream); **new**: width and opacity of the selection (`Engine::change_selection_stroke_width`, `change_selection_opacity`), sliders in the selector popover, undoable, one drag is one undo step, path unchanged. 6 tests; sliders not tried by hand | replacing the brush type of existing strokes | P1 | Undoable, preserves geometry |
| STR-005 | Post-drawing smoothing change | TESTED | **new**: `Engine::change_selection_smoothness` (undoable, slider drags coalesce into one history entry), selector popover with a smoothness slider | — | P1 | Changing smoothness on selection regenerates path from raw input |
| STR-006 | Pressure curves (configurable) | PARTIAL | `PressureCurve` enum (6 fixed curves, upstream); **new**: minimum width at no pressure (`SmoothOptions::pressure_min`, brush page), so the curve spreads over a chosen width range. 1 rendering test; not tried by hand | a freely editable curve (reference `input-PressureFunction.h`) | P1 | |
| STR-007 | Tapering, caps, joins | TESTED | `LineCap::{Straight, Rounded}` (upstream); **new**: tapered start and end of solid brush strokes (`SmoothOptions::taper_start` / `taper_end`, brush page), also while the stroke is drawn (`PenPath::draw_composed_part`). Not found in the reference (own addition). 2 rendering tests; not tried by hand | — | P2 | |
| STR-008 | Stroke splitting at exact intersection | TESTED | `slice_path` splits line, quadratic and cubic segments at the exact crossing (used by the slice tool, SLC-001). The eraser's split mode still removes whole segments | — | P1 | |
| STR-009 | Stroke grouping | TESTED | groups stored per stroke (`ChronoComponent::group`), `Engine::group_selection` / `ungroup_selection` (Ctrl+G, Ctrl+Shift+G); selecting one member selects the group; duplicates form a new group; saved; undoable. Reference has `GroupSelection` / `UngroupSelection`. 4 tests; buttons not tried by hand | nested groups; groups are lost on copy and paste | P2 | |

## 4. Input (stylus/touch)

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| INP-001 | Mouse/touch/pen input, pressure | IMPLEMENTED (upstream) | `rnote-ui/src/canvas/input.rs` | none | P0 | |
| INP-002 | Coalesced events | IMPLEMENTED (upstream) | `event.history()` | none | P0 | |
| INP-003 | Eraser-end detection | IMPLEMENTED (upstream) | `DeviceToolType::Eraser` → `PenMode::Eraser` | none | P0 | |
| INP-004 | Barrel buttons / shortcuts | IMPLEMENTED (upstream) | `pens/shortcuts.rs` | more actions (smoothness ±, undo) as in reference (`secondaryButtonActionSmoothness` etc.) | P1 | |
| INP-005 | Touch drawing toggle / finger navigation | IMPLEMENTED (upstream) | `touch-drawing` setting | none | P1 | |
| INP-006 | Tilt / azimuth reading | IMPLEMENTED | GDK `Xtilt`/`Ytilt` read in `canvas/input.rs`, rotated into canvas space, stored in `Element` and saved. Storage and file path are tested; not read from a real pen | brushes that use tilt | P1 | Values in `Element`, capability-detected |
| INP-007 | Hover preview | PARTIAL | `PenEvent::Proximity` handled | brush outline preview | P2 | |
| INP-008 | Two-finger undo / three-finger redo | IMPLEMENTED | `rnote_engine::taps::MultiFingerTapDetector` (4 tests) and a touch event controller on the canvas: a two-finger tap undoes, a three-finger tap redoes. Reference: `MultiFingerTapGesture`, `twoFingerTapOption` / `threeFingerTapOption` / `fourFingerTapOption`. **Not tried on a touchscreen** | configurable actions; thresholds (350 ms, 20 px) are own choices | P1 | |
| INP-009 | Palm rejection, touch suppression while pen | PARTIAL | `reject_pointer_input` | suppress touch for N ms after pen contact | P1 | |
| INP-010 | Predicted input / prediction correction | PARTIAL | `PenPathModeledBuilder` prediction (ink-stroke-modeler) | — | P2 | |
| INP-011 | Long-press colour pick / selection | PARTIAL | long-press → context menu | configurable | P2 | |
| INP-012 | Apple Pencil, S Pen, Surface, Wacom specifics | BLOCKED | — | needs device + platform frontends (PLAT-*) | P2 | Device testing required |
| INP-013 | Finger action choice (nothing, active tool, pan, select, …) | PARTIAL | touch drawing toggle | the other actions | P2 | reference: `FingerActionKind`, `CanvasSettingsTouchInputFingerAction` |
| INP-014 | Zoom snap and rotation snap for two fingers | PARTIAL | rotation snap | zoom snap to 100 %/fit | P2 | reference: `CanvasSettingsTouchInputTwoFingers` |
| INP-015 | Draw and hold to straighten / recognise | NOT_STARTED | shape recognition on release | hold timer while drawing | P2 | reference: `CanvasSettingsTouchInputDrawAndHold`, `DrawAndHoldActivationTime` |
| INP-016 | Configurable multi-finger taps (2/3/4 fingers) | PARTIAL | two-finger undo, three-finger redo, fixed | choice of action per tap kind | P2 | reference: `CanvasSettingsTouchInputMultiTap(Kind/Option)` |

## 5. Brush engine

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| BRU-001 | Pen (fixed/dynamic width) | IMPLEMENTED (upstream) | `BrushStyle::Solid` | — | P0 | |
| BRU-002 | Marker / highlighter | IMPLEMENTED (upstream) | `BrushStyle::Marker` | — | P0 | |
| BRU-003 | Textured (dots) | IMPLEMENTED (upstream) | `BrushStyle::Textured` | — | P1 | |
| BRU-004 | Stamp-based natural brushes (pencil, charcoal, airbrush, watercolor…) | PARTIAL | **new**: stamp style (`rnote-compose/src/style/stamp`, `Style::Stamp`, `BrushStyle::Stamp`): stamps at fixed steps along the path with spacing, scatter, flow, and size / opacity following pressure; grain tip (pencil, charcoal) and soft tip (airbrush). Vector, so strokes stay editable and sharp at any zoom; drawn in parts while drawing with the same result as whole. Parameter names follow the reference model (`minShapeSpacing`, `minShapeScatter`, `sizeVariancePressure`, `opacityVariancePressure`, `grainScale`); own code and procedural tips. 6 compose + 5 engine tests, sample picture checked by eye; not tried by hand in the app | watercolour; variance by speed and tilt; stamp rotation; image tips and grain textures; live preview of the unfinished end uses stamp positions of its own | P1 | Each brush deterministic from stroke data |
| BRU-005 | Brush presets, categories, favourites, packs | PARTIAL | `StampPreset` (pencil, charcoal, airbrush) for the natural brush, chosen on the brush page; the choice and the adjusted values are saved with the settings | user-made presets, categories, favourites, packs | P2 | |
| BRU-006 | Fill tool / filled freehand shape | PARTIAL | shapes support fill; brush fill no | filled brush stroke | P2 | |
| BRU-007 | Dotted / dashed strokes | PARTIAL | `LineStyle::Dotted` | dashed | P3 | |

## 6. Smoothing & stabilization

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| SMO-001 | Adjustable 0–100 % smoothing (Gaussian, reference algorithm) | TESTED | **new**: `rnote-compose/src/penpath/smoothing.rs`, `builders/penpathsmoothedbuilder.rs`, `PenPathBuilderType::Smoothed`, `BrushConfig::smoothness`, UI row in `brushpage.ui` | manual tuning on device | P0 | σ = (1/(1−s)−1)·30 px / zoom; sample spacing min(5 px, σ); kernel ±3σ; endpoints kept; smoothness constant in screen space; stable prefix committed while drawing; high values → near-straight line |
| SMO-002 | Real-time smoothing without lag | TESTED | incremental smoother commits elements > 3σ behind the pen; tail previewed | latency measurement (PERF-*) | P0 | Preview follows pen with no added latency |
| SMO-003 | Post-drawing smoothing | TESTED | see STR-005; `BrushStroke::resmooth` | — | P1 | |
| SMO-004 | Pressure smoothing | TESTED | pressure averaged by the same kernel | — | P1 | |
| SMO-005 | Smoothness shortcuts (increase/decrease) | IMPLEMENTED | **new**: `win.brush-smoothness-increase/decrease` (Alt+] / Alt+[), `BrushConfig::step_smoothness` (10 % steps; increasing switches to the Smoothed builder), toast with the new value. The reference has `ActiveToolSmoothnessIncrement/Decrement`; its step size was not found, 10 % is our choice | — | P2 | |
| SMO-006 | Visvalingam simplification | NOT_STARTED | — | reference has `VisvalingamSmoother` | P2 | |
| SMO-007 | Physics/modeled smoothing | IMPLEMENTED (upstream) | `PenPathModeledBuilder` (ink-stroke-modeler) | — | P1 | |

## 7. Selection

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| SEL-001 | Lasso / rectangle / single / intersecting-path | IMPLEMENTED (upstream) | `pens/selector/`, `SelectorStyle` | — | P0 | |
| SEL-002 | Select all / deselect | IMPLEMENTED (upstream) | engine actions | — | P0 | |
| SEL-003 | Invert selection, select by layer/brush/colour/type | TESTED | invert selection, select layer contents (LAY-001), and `Engine::select_similar`: add all strokes of the same colour or the same kind (brush stroke, shape, text, image) to the selection; buttons in the selector arrange popover. 2 tests; buttons not tried by hand | select by brush style | P2 | |
| SEL-004 | Additive/subtractive selection | TESTED | Shift-click adds a stroke to the selection (upstream) and now also takes a selected one out, groups stay together. 1 test | — | P2 | |
| SEL-005 | Selection inspector / mixed properties | NOT_STARTED | — | UI panel | P2 | |
| SEL-006 | Restore the last selection | NOT_STARTED | — | remember keys of the last selection | P3 | reference: `shortcutSelctionRestore` |
| SEL-007 | Lock / unlock single objects | NOT_STARTED | layer lock only | lock flag per stroke, skipped by selection and erasers | P2 | reference: `shortcutSelectionLock/Unlock` |

## 8. Transformations

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| TRF-001 | Move / rotate / resize (aspect lock) | IMPLEMENTED (upstream) | `pens/selector/` `ModifyState` | — | P0 | |
| TRF-002 | Copy / cut / paste / duplicate | IMPLEMENTED (upstream) | `engine/strokecontent.rs` | paste-in-place | P0 | |
| TRF-003 | Flip H/V | TESTED | `Engine::flip_selection` mirrors about the selection centre (reference: `FlipHorizontally`, `FlipVertically`); text is moved but stays readable; undoable. Ctrl+Shift+H / Ctrl+Alt+H and the arrange popover; buttons not tried by hand | — | P1 | |
| TRF-004 | Numeric transform entry, skew | NOT_STARTED | — | | P2 | |
| TRF-005 | Z-order (front/back/forward/backward) | TESTED | **new**: `StrokeStore::change_z_order` + `Engine::change_selection_z_order` (within the stroke's layer, relative order of several strokes kept, one step goes over the next *overlapping* stroke), actions `win.selection-to-front/forward/backward/to-back` (Ctrl+Shift+] / Ctrl+] / Ctrl+[ / Ctrl+Shift+[), "Stacking Order" popover on the selector page. Selecting a stroke no longer moves it to the top (upstream did that on every select/deselect) | buttons and shortcuts not tried by hand | P1 | Undoable, persists |
| TRF-006 | Align / distribute | TESTED | `Engine::align_selection` (6 alignments) and `distribute_selection` (equal gaps), groups move as a whole, in the selector arrange popover. Not found in the reference (own addition). 3 tests; buttons not tried by hand | — | P2 | |
| TRF-007 | Group / ungroup | TESTED | see STR-009 | — | P2 | |

## 9. Nudge, slice, eraser, masks

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| NUD-001 | Nudge tool (vector deformation) | TESTED | Pull and push, from the reference formulas (`rnote_compose::penpath::nudge`, `pens/tools/nudge.rs`). **Pull**: grab within 10 px, Gaussian falloff along the stroke with σ = (size/2)/0.3, ends pinned, steeper when an end is grabbed. **Push**: start next to strokes; the first stroke inside the tool circle is moved to its edge, in steps of half the radius. Size 4–400 px on the Tools page. Undoable; raw input follows. 8 + 11 tests; not tried by hand | 15 px tolerance for touch (the pen event carries no input type); brush strokes only | P1 | Radius, strength, falloff; modifies geometry; undoable |
| SLC-001 | Slice tool (exact path split) | TESTED | Slice tool on the Tools page (`rnote_compose::penpath::slice`, `pens/tools/slice.rs`, `StrokeStore::slice_strokes`), modelled on the reference: each pen movement sweeps a capsule (radius = size/2) and crossed strokes are replaced by the remaining pieces, cut exactly where they enter and leave it (lines and Béziers). Pieces keep style, layer, stacking order, interpolated pressure and their part of the raw input. One cut is one undo step. Size 1–200 px. 7 + 10 tests; not tried by hand | the reference's cut-point highlights (fade after 0.3 s); shapes and text are not cut | P1 | Split at intersection, properties preserved |
| ERS-001 | Whole-stroke eraser | IMPLEMENTED (upstream) | `EraserStyle::TrashCollidingStrokes` | — | P0 | |
| ERS-002 | Partial eraser | TESTED | split mode cuts brush strokes exactly at the edge of the eraser (`slice_path_with_box`, stroke width taken into account); pieces keep raw input and stacking order. 2 tests | — | P1 | |
| MSK-001 | Soft/hard masking eraser (non-destructive) | PARTIAL | **new**: mask strokes (`BrushStroke::mask`): drawn with any brush when Mask is on (brush page), they hide the ink that was drawn before them on their layer and delete nothing. Hard masks with the solid brush, soft ones with the airbrush, partial ones through the opacity of the colour. `Engine::clear_masks` (canvas menu → Clear All Masks), undoable; saved with the file. Applied on screen (nested mask nodes), in PNG/PDF export (cairo) and in Svg export (`<mask>` elements). Follows the reference model (`eraser_strokes`, `HardEraser` / `SoftEraser`, `RenderCache - Eraser Mask`, `clear-all-masks`); own code. 10 tests incl. pixel checks of the export path; Svg checked by eye with librsvg. **The screen path was not tried by hand** | selecting, moving and deleting single masks; masks on the highlighter layer; masks are lost in Xopp export; many masks on one layer nest deeply on screen (not measured) | P2 | |

## 10. Layers

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| LAY-001 | User layers create/delete/rename/reorder | TESTED | `store::Layers` (id, name, order, active layer) saved in the document and in every history entry; strokes map to it through `StrokeLayer::UserLayer(id)`; layers panel in the header bar. 14 engine tests; the panel has not been tried by hand | drag-to-reorder, layer thumbnails | P0 | Unlimited layers persisted; undoable |
| LAY-002 | Visibility / lock / opacity | TESTED | hidden layers are skipped by drawing, selection, eraser and export; locked layers are drawn but can not be selected or erased; opacity applies to the layer as a group on screen and in export. Drawing never lands on a hidden or locked layer | — | P0 | |
| LAY-003 | Auto layering by brush type | PARTIAL | marker → Highlighter layer | reference "automatic layering" | P2 | |
| LAY-004 | Merge / duplicate / thumbnails / blend modes | PARTIAL | merge down, duplicate, select layer contents and move selection to layer are implemented and tested (the reference menu: Duplicate, Delete, MergeLayer, SelectLayerContents) | thumbnails, blend modes | P2 | |
| LAY-005 | Next/previous layer shortcuts, layering mode toggle | NOT_STARTED | active layer chosen in the panel | | P2 | reference: `shortcutLayerNext/Prev`, `shortcutToggleLayeringMode` |

## 11. Precision

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| PRC-001 | Shape tools (line, rect, ellipse, polyline, polygon, bezier, arrow) | IMPLEMENTED (upstream) | `rnote-compose/src/builders/` | rounded rect, triangle, arc | P1 | |
| PRC-002 | Shape guides (draw along guide) | PARTIAL | line, rectangle and ellipse guides (`rnote_engine::guide`): chosen on the Tools page, shown on the canvas with handles, moved and resized with the Guide tool; brush strokes are drawn along the guide; saved with the document. Reference: `ShapeGuideKind`, `*ShapeGuideDrawTool`. 5 + 5 tests; not tried by hand | arc and angle guides; rotating rectangle / ellipse guides; measurements on the guide; pinch and double-tap gestures; guide changes are not undoable | P1 | |
| PRC-003 | Shape recognition | TESTED | "Recognize Shapes" switch on the brush page (`rnote_compose::penpath::recognize`, `BrushStroke::recognized_shape`): a finished stroke that looks like a line, triangle, rectangle (square) or ellipse (circle) is replaced by that shape, in the same brush. From the reference (`Input/ShapeRecognition`, `IdealReplacement`): rectangle corner tolerance 1/9 turn, circle radii ratio 0.7–1.3. 7 + 4 tests; not tried by hand | the reference's classifier (own one is used), its triangle snapping (right-angle, isosceles, equilateral), multi-stroke shapes, the undo-to-original notification | P2 | |
| PRC-004 | Snap to grid | IMPLEMENTED (upstream) | `Document::snap_position` | — | P1 | |
| PRC-005 | Snap to points/endpoints/angles/objects | PARTIAL | **new**: the shape tool snaps to key points of strokes within 12 px (`snap::snap_position`, `StrokeStore::key_point_near`, `Shape::key_points`): ends of brush strokes; ends, corners, side centres and centres of shapes; corners of text and images. Menu toggle "Snap to Points of Strokes" (on by default, needs Snap Positions). Reference has `SnapToGrid`, `SnapToKeyPoints`, `snapToStrokePoints`. 5 tests; not tried by hand | snapping while moving a selection; a visible snap indicator; angle snapping exists only as the shape tool's constraints | P1 | |
| PRC-006 | Grid types (square, dots, lines, isometric) | IMPLEMENTED (upstream) | `PatternStyle` | triangular grid | P1 | |
| PRC-007 | Perspective grids (1/2/3-point) | TESTED | **new**: `rnote-engine/src/perspective.rs` (`PerspectiveGrid`, the 19 presets with the reference vanishing-point positions, density default 30, lines every half turn / density starting half a step from the horizon, horizon through the first two points, ring of radius 5 at each point), drawn under the strokes (`draw_perspective_grid_to_gtk_snapshot`); brush strokes snap to the line towards the nearest vanishing point (one point: also horizontal/vertical; two point: also the vertical of the horizon) once the pen has moved 8 px; the guide tool drags vanishing points or the whole grid; settings group (points, preset, density, line weight, colour, opacity, snap, confine to artboard). Reference: `Perspective{1,2,3}PointGrid`, `GridPerspectiveProperties` | horizon angle handle for one point grids, tap-and-hold on a vanishing point to edit (the reference's `VanishingPointLongPressGesture`), pinch on a vanishing point | P2 | |
| PRC-008 | Grid spacing/colour/rotation/origin | PARTIAL | spacing, colour | rotation, origin, major/minor | P2 | |

## 12. Measurement

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| MEA-001 | Drawing scale + units | PARTIAL | document format has physical units for pages | scale ratio, unit conversion | P2 | Measurements invariant to zoom/rotation |
| MEA-002 | Live length/angle/area measurements | PARTIAL | `Engine::selection_measurements`: size of the selection, length of the selected strokes and shapes, and the enclosed area of a single closed one, in millimetres on paper; shown in the selector's stroke popover. Independent of zoom and rotation. 4 tests; popover not tried by hand | live labels on the canvas while drawing (reference `MeasureElement`, `MeasurementLabel`), angles, other units | P2 | |

## 13. Colour

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| COL-001 | Colour picker + alpha | IMPLEMENTED (upstream) | `rnote-ui/src/colorpicker/` + `gtk::ColorDialog` | — | P0 | |
| COL-002 | Colour wheel, HSV/HSL/RGB/hex panel | IMPLEMENTED | colour panel of the tool wheel (`colorwheel.rs`), made for stylus and mouse: large saturation/brightness field, tall hue bar, opacity bar with checkerboard, 24-colour palette and the 8 recent colours as one-tap swatches, hex entry, colour changes while dragging; the colour goes to the tool in use only (`PensConfig::set_tool_stroke_color`) | recent colours are not kept between sessions; COPIC-style named marker palette left out (a vendor palette) | P1 | |
| COL-003 | Eyedropper | TESTED | colour picker tool on the Tools page (`pens/tools/colorpicker.rs`): shows a ring in the colour under the pen and makes it the stroke colour on release. Takes the colour of the topmost stroke (else the background). Reference has `ColorPickerTool` (`Input/Picker`). 1 test; not tried by hand | sampling the rendered pixel (images, blended colours); shortcut | P1 | |
| COL-004 | Palettes (create/edit/import/export) | PARTIAL | 9 setter slots | palette model | P2 | |

## 14. Interface

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| UI-001 | Radial tool wheel | TESTED | `ToolSlots` (8 slots, each a tool with its own colour, size, opacity and smoothing, saved with the settings), `Engine::activate_tool_slot`; wheel drawn like the reference: wedges with each tool in its colour and its size, the wedge in use filled with its colour, hub with size (top), smoothing (left), opacity (right) changed by dragging sideways or scrolling, colour in the centre opening the colour wheel, undo/redo in the gap; hover highlight, press feedback and cursors for mouse and stylus; Alt+1…8, Ctrl+Shift+Space shows it at the pointer | rotation to the active tool, bar form, tool list per slot; clicks and drags not tried by hand | P1 | All slots drive real engine state |
| UI-002 | Light/dark/system theme | IMPLEMENTED (upstream) | libadwaita | — | P1 | |
| UI-003 | Configurable shortcuts | PARTIAL | fixed GTK accelerators + pen shortcuts | | P2 | |
| UI-004 | Status indicators (zoom/rotation/layer) | PARTIAL | zoom buttons | rotation, layer | P2 | |
| UI-005 | Localization infrastructure | IMPLEMENTED (upstream) | gettext `po/` | — | P1 | |
| UI-006 | Quick clear menu (clear layer, all, masks) | PARTIAL | clear document, clear masks | one menu | P2 | reference: `QuickClearElement`, `shortcutShowQuickclearMenu` |
| UI-007 | Shortcuts that step the size and opacity of the tool in use; shortcut for the colour wheel | TESTED | `Engine::step_active_tool_width/opacity` (size ×1.15 per step, opacity by tenths, tool in use only); Alt+= / Alt+- and Alt+' / Alt+; ; Alt+C opens the colour wheel; listed in the shortcuts window |  | P1 | reference: `shortcutActiveToolSize/Opacity Increment/Decrement`, `shortcutToggleColorWheel` |
| UI-008 | Hide the interface / show it again | PARTIAL | fullscreen, sidebar toggle | one toggle that hides all overlays | P2 | reference: `shortcutToggleInterface` |
| UI-009 | Lessons / interactive tutorials | NOT_STARTED | — | | P3 | reference: `LessonElement` |
| UI-010 | Precision menu (grid, snap, measure, guides in one place) | PARTIAL | the items are spread over the canvas menu and the tools page | one panel | P2 | reference: `PrecisionElement`, `shortcutTogglePrecision` |

## 15. Object library, text, images

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| LIB-001 | Object library (save selection, insert, packs) | NOT_STARTED | — | | P2 | |
| TXT-001 | Text objects (font, size, colour, multiline) | IMPLEMENTED (upstream) | `pens/typewriter`, `TextStroke` | rotation, callouts | P1 | |
| IMG-001 | Bitmap/SVG/PDF import | IMPLEMENTED (upstream) | `engine/import.rs` | WebP | P1 | |
| IMG-002 | Image opacity / crop / lock | NOT_STARTED | — | | P2 | |

## 16. Import / export

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| IO-001 | Native format, versioned migrations | IMPLEMENTED (upstream) | `fileformats/rnoteformat/` | add raw-input fields with migration | P0 | Old files load unchanged |
| IO-002 | Export SVG / PDF / PNG / JPEG | IMPLEMENTED (upstream) | `engine/export.rs` | DPI presets, transparent bg option | P1 | |
| IO-003 | Xopp import/export | IMPLEMENTED (upstream) | `fileformats/xoppformat.rs` | — | P3 | |
| IO-004 | PSD (layered) export | NOT_STARTED | — | needs LAY-001 | P2 | |
| IO-005 | DXF export | TESTED | `rnote-engine/src/dxf.rs` (R12 ASCII writer) and `Engine::export_doc_as_dxf`: outlines of brush strokes and shapes as polylines in millimetres, y up, on the layers of the document, with the nearest indexed colour; export dialog and `rnote-cli` (`.dxf`). 4 + 2 tests; a sample file was read by the ezdxf library with 0 audit errors. Dialog not tried by hand; not opened in a CAD program | stroke widths, fills, text, images, true colours, curves as splines | P2 | |
| IO-006 | Print | IMPLEMENTED (upstream) | `print-doc` action | actual-scale printing | P2 | |

## 17. Documents / gallery

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| DOC-001 | Workspace browser, tabs, autosave | IMPLEMENTED (upstream) | `rnote-ui/src/workspacebrowser/` | — | P1 | |
| DOC-002 | Thumbnail gallery | NOT_STARTED | CLI `thumbnail` command exists | gallery view | P2 | |
| DOC-003 | Atomic writes / crash recovery | PARTIAL | **new**: saving writes a temporary file and renames it over the document (`rnote_engine::utils::write_file_atomic`), before it truncated the document and wrote in place. 2 tests of the function; saving from the app not tried by hand | autosave / recovery of unsaved work after a crash | P1 | |
| DOC-004 | Recently deleted drawings (restore) | NOT_STARTED | — | trash folder in the browser | P2 | reference: gallery "Recently Deleted" |

## 18. Undo/redo

| ID | Feature | Status | Existing implementation | Required work | Pri | Acceptance criteria |
|---|---|---|---|---|---|---|
| HIS-001 | Undo/redo (structural sharing) | IMPLEMENTED (upstream) | `store/mod.rs` `HistoryEntry`, `HISTORY_MAX_LEN=100` | history tests | P0 | |
| HIS-002 | Configurable history limit | TESTED | `EngineConfig::history_limit` (10–1000 steps, default 99), applied before every recorded step; Settings → Undo Steps. Not in the reference. 2 tests; setting not tried by hand | — | P3 | |

## 19. Platforms, sync, performance, testing

| ID | Feature | Status | Notes | Pri |
|---|---|---|---|---|
| PLAT-001 | Windows build (MSYS2 UCRT64) | IMPLEMENTED | built and launched on Windows 10 19045. Fixed `build-aux/cargo_build.py`, which called the shell utilities `env` and `cp`, so it runs on Windows | P0 |
| PLAT-002 | Linux / macOS | IMPLEMENTED (upstream) | not rebuilt in this effort (no host available) | P0 |
| PLAT-003 | Android / iPadOS / iOS / ChromeOS | BLOCKED | needs an engine extraction plus a new frontend, mobile SDKs and devices (see PLATFORM_SUPPORT.md) | P2 |
| SYN-001 | Offline-first sync (WebDAV/S3) | NOT_STARTED | optional | P3 |
| PERF-001 | Benchmarks (stroke gen, render, load/save) | PARTIAL | harness in `rnote-engine/src/tests/bench.rs` with first results in PERFORMANCE.md (1,000 strokes). Missing: 100k-stroke document, frame times in the app | P1 |
| TST-001 | Automated test suite | IN_PROGRESS | baseline: 3 tests. Now: 228 (50 compose, 178 engine) plus 4 benchmarks. Covers undo/redo, `.rnote` round trips, corrupt files and loading the six older-format sample files | P0 |

## Completion by area (counted from the rows above)

Done = IMPLEMENTED, TESTED or VERIFIED. Partial = PARTIAL or IN_PROGRESS. Rows marked BLOCKED count toward the total but not toward done.

| Area | Rows | Done | Partial | % done |
|---|---|---|---|---|
| Canvas | 16 | 11 | 3 | 69 % |
| Rendering | 12 | 5 | 5 | 42 % |
| Stroke model | 9 | 7 | 2 | 78 % |
| Input | 16 | 7 | 7 | 44 % |
| Brushes | 7 | 3 | 4 | 43 % |
| Smoothing | 7 | 6 | 0 | 86 % |
| Selection | 7 | 4 | 0 | 57 % |
| Transformations | 7 | 6 | 0 | 86 % |
| Nudge/Slice/Eraser/Masks | 5 | 4 | 1 | 80 % |
| Layers | 5 | 2 | 2 | 40 % |
| Precision | 8 | 5 | 3 | 63 % |
| Measurement | 2 | 0 | 2 | 0 % |
| Colour | 4 | 3 | 1 | 75 % |
| Interface | 10 | 4 | 5 | 40 % |
| Library/Text/Images | 4 | 2 | 0 | 50 % |
| Import/Export | 6 | 5 | 0 | 83 % |
| Documents | 4 | 1 | 1 | 25 % |
| Undo/redo | 2 | 2 | 0 | 100 % |
| Platforms | 3 | 2 | 0 | 67 % |
| Sync | 1 | 0 | 0 | 0 % |
| Performance | 1 | 0 | 1 | 0 % |
| Testing | 1 | 0 | 1 | 0 % |
| **All** | **137** | **79** | **38** | **58 %** |

These are coarse, feature-group rows. Many rows stand for several of the specification's sub-bullets, so the percentages overstate how complete the full specification is. The rows will be split up as each area is worked on.

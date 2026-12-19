# Concepts reference notes (behavioural)

These notes record behaviour seen in the Concepts for Windows binaries (`TopHatch.Concepts.dll` and `TopHatch.Concepts.Core.dll`), read with IDA.
They describe *what* the reference does: algorithms, formulas and parameters.
No reference code, assets, icons or data are copied into this project. Every implementation here is written from scratch.

## Pinned reference version

Concepts for Windows, MSIX package `TopHatchInc.Concepts` **2026.12.2.0** (x64), checked 2026-12-18.
The binaries loaded in IDA are byte-identical to the installed package (SHA-256):

| File | SHA-256 |
|---|---|
| `TopHatch.Concepts.Core.dll` | `5cd30999fe255c5e6c193a4f820c96c4310534661eb76388c59b7567bbcf2a43` |
| `TopHatch.Concepts.dll` | `1adaccdecd97417cb7a1ba7f2f3a81febe66f83d5306ac6e09216ecf062dbae7` |

`TopHatch.Concepts.Core.dll` is the native engine. `TopHatch.Concepts.dll` is the .NET (AOT-compiled) app layer; settings such as `minZoom`/`maxZoom` live there as managed metadata, and their values are not readable from the native code.

## Engine layout

Concepts Core is a native C++ engine called "FluidEngine" (namespace `th::`) with a WinRT/XAML UI binding.
Assertion strings carry the source paths, which show how the engine is split into modules:

- `Drawing/Stroke`: stroke data (`drawing-stroke-Data`), properties, path builder/reader, point accumulation, versions.
  - Smoothing: `Smoothing/Gaussian/{GaussianParameter, GaussianPointFilter, GaussianSmootherV1, GaussianSmootherV2}` and `Smoothing/Visvalingam/VisvalingamSmoother`.
- `Drawing/Tree`: document tree with `Layer`, `Leaf/StrokeItem` and `MeasurementLabel` nodes, plus visitors.
- `Drawing/ToolDatabase`: tool presets, `CustomBrush`, layer assignment per tool.
- `Drawing/{Artboard, Grid, Measurement, Palette, Detached, Metadata, Resources}`.
- `Input/Router/Tool`: one router per tool: Draw, Nudge, Picker, Rotate, Slice, Text, Zoom.
- `Input/Recognizer`: gesture arbitration (`Arbiter`, `Scheduler`, `StateMachine`, `TouchFilter`) and recognisers (Tap, LongPress, Pan, Pinch, ToolPan, SelectionHandleDrag, ShapeGuideHandleDrag).
- `Input/Gesture`: canvas pinch, multi-finger tap, artboard, grid, measurement, picker, selection, shape-guide gestures.
- `Input/Draw`: `ActiveStrokeTool`, `StrokeBuilder`, grid draw tools (square, isometric, triangle paths), shape-guide draw tools (angle, rectangle, …).
- `Input/{Nudge, Slice}`: `input-nudge-Tool`, `input-nudge-Adjustment`, `input-slice-Tool`, `input-slice-Events`.
- `Input/ShapeRecognition` and `Input/Touch` (`input-PressureFunction`, `TouchSample`).
- `Renderer/Stroke`: Stamp, CustomStamp, CommonStamp, Pencil and Fill stroke renderers; a watercolor `Mixer`; legacy and modern stroke metrics; grain/reveal shader configs.

## SMOOTH-001: Gaussian smoother V2

Source: `drawing-stroke-GaussianSmootherV2.inl.h` and `drawing-stroke-GaussianParameter.h`.
Functions: `sub_1803F2040` (incremental update), `sub_1803F51D0` (resampling), `sub_1803F8660` (open-path filter), `sub_1803F6B60` (closed-path filter), `sub_1803F2960` (sample distance), `sub_1803F44A0` (standard deviation).

- **Parameters:** `{ int version; float smoothness; bool closed; float scale; }`.
  - Version 1 remaps smoothness as `s' = 0.9 · log2(s + 1)`; version 2 uses `s` directly.
  - The tool setting `defaultSmoothness` is clamped to `[0, 1]`.
- **Standard deviation:** `σ = (1/(1 − s') − 1) · 30 / scale`.
- **Sample distance:** `d = min(5 / scale, σ)`.
- **Passthrough:** if smoothness is 0 or `d < 0.001`, the input is returned unchanged.
- **Resampling:** the input is resampled at uniform arc length `d`.
  - Each point carries 7 floats (28 bytes): position, pressure and further attributes, all smoothed.
  - For an open path, the final raw point is appended as a last sample when the path ends between sample positions.
- **Filtering:** each *input* point is replaced by the Gaussian-weighted average of the samples within `ceil(3σ / d)` samples on either side of its own arc-length position.
  - Open paths: kernel weight that falls before the first or after the last sample goes to the first or last sample.
  - Closed paths wrap around (modulo).
- **Endpoints:** the first output point is the raw first point, and the last output point is the raw last point.
- **Incremental behaviour:** only points whose arc length is more than `3σ` before the current end are committed. The tail is recomputed on each update.

Implemented in `crates/rnote-compose/src/penpath/smoothing.rs`.
Deviations:
- Samples are interpolated directly at `center ± k·d`, without a stored resampled ring; for open paths this gives the same result.
- `scale` is taken to be the camera zoom when the stroke was drawn (logical screen pixels per document unit). Traced so far (T-007):
  - `sub_1803F1C90` (smoother update) calls `sub_1803F1950`, which compares the cached parameters with the **stroke's own stored properties** and rebuilds them (`sub_1803F23F0` / `sub_1803F2480`) when they differ: version ← stroke `+44`, smoothness ← a field that depends on the stroke kind byte (`+20`, `+28` or `+40`), closed ← stroke byte `+58`, **scale ← stroke float `+48`** (`sub_1803F1880`).
  - So the scale is persisted per stroke, not read from the live camera. Re-smoothing an existing stroke uses its stored scale, which is what `RawInput::zoom` does here.
  - Which value is written to stroke `+48` when a stroke starts was not established: `ActiveStrokeTool`'s constructor (`sub_1807DED40`) obtains its builder through several virtual calls (`sub_1807EA1B0`) that cannot be resolved statically. Using the zoom at stroke start remains an assumption, consistent with the formula (σ and d are divided by it, so smoothing stays constant on screen).
- Smoothness is clamped to 0.995 so σ stays finite.
- The per-tool default smoothness lives in the tool database, not in the binary. Rnote's default is 0.25 for now.

## LAY-001: layers (app DLL type metadata)

- `LayerState` is `{ GUID id; LayerType type; string name; LayerAppearance appearance; float opacity; 4 × bool }`. Properties seen for the flags: `IsActive`, `ContainsSelection`, `IsLocked`, and visibility.
- `LayeringMode` is `{ Automatic, Manual }` (`ToggleLayeringMode`).
- `CanvasLayersElement` operations: `CreateLayer`, `RenameLayer`, `ReorderLayer`, `MoveLayer`, `ActivateLayer`, `ToggleLayerVisible`, `ToggleLayerFocus`, `ScrubLayer`, `MoveSelectionToLayer`, `Begin/Update/EndOpacityEdit`, `LoadLayerThumbnail`.
- Layer menu actions: `Duplicate`, `Delete`, `MergeLayer`, `SelectLayerContents`, `ToggleLayerVisibility`, `SetLayerOpacity`.
- Used for Rnote: the same set of fields and operations, and opacity edits bracketed as one undo step. **Not taken from the reference** (not found, own choices): what merge does to stacking (merged strokes go on top of the lower layer), where a new layer is inserted (above the active one), default names, and what happens when the active layer is hidden or locked. Automatic layering mode, layer focus, scrubbing and thumbnails are not implemented.

## TRF-003 / CAN-009: flip and zoom to fit

- App DLL: selection commands `FlipHorizontally`, `FlipVertically` (buttons `btnFlipHorizontal`, `btnFlipVertical`); view commands `ZoomToFit`, `ZoomToSelection`. Core: settings keys `shortcutZoomToFit`, `shortcutZoomToSelection`.
- Only the existence and names of the commands were taken. The pivot (selection centre), the 10 % margin and the key bindings are own choices; the reference's default keys are in its settings database, not in the binaries.

## NUD-001: nudge tool (Core, `Input/Nudge`)

Classes: `nudge::Tool`, `nudge::PullTool`, `nudge::PushTool`, `drawing::NudgeSettings`, `canvas::NudgeModel`.

- **Start** (`sub_180938D30`): radius = tool size × 0.5; falloff parameter = radius / 0.3. A stroke is looked for under the pointer with a tolerance of 10 (15 for touch). Found → `PullTool`, not found → `PushTool`.
- **Pull, weights** (`sub_180939AC0`, `sub_18093A7B0`, `sub_18093A680`): from the grabbed position (a fractional point index) the stroke is walked in both directions, accumulating distance along it, while the weight is ≥ 0.0001. With σ = the falloff parameter, d = distance along the stroke and L = distance to the stroke end on that side (∞ if not reached):
  - `w(d) = exp(−d²/2σ²) − (d/L)³ · exp(−L²/2σ²)`, so the weight is exactly 0 at the stroke end.
  - When the grab is at one end of the stroke, the Gaussian is shifted by σ and renormalised: `g(x) = exp(−(σ+x)²/2σ²) / exp(−1/2)`.
- **Pull, grab between two points** (`sub_18093A580`): with t = fraction from the nearer point (≤ 0.5) and ℓ = their distance: `far = max(t ≤ 0.3 ? 0 : (t − 0.3)·5, w((1 − t)·ℓ))`, `near = (1 − far·t)/(1 − t)`. The grabbed position therefore moves exactly with the pointer.
- **Pull, update** (`sub_18093CBB0`, `sub_180938650`, `sub_180937F00`): every point = original point + weight × (pointer − start), computed in screen space from the stroke as it was at the start.
- **Push, update** (`sub_18093CC40`): the pointer movement is split into steps of at most radius × 0.5, each applied by `sub_18093B9B0`.
- **Push, step** (`sub_18093B9B0`): the first stroke found within the radius is kept for the whole gesture. With N the point of that stroke nearest to the pointer P: nothing happens if |N − P| ≥ radius. Otherwise the direction is N − P (the movement direction if they coincide), reversed when the angle between N − P and N − P_previous is more than a quarter turn (the pointer crossed the stroke). A pull adjustment is built at N with the same σ and applied with the delta (P + radius · direction) − N, which puts N on the edge of the circle.
- Rnote: pull and push are implemented with these formulas. Own choices: the default size (40 px; the reference keeps it in its settings), how Bézier control points follow (interpolated from the two anchors), and pulling the retained raw input at the matching place.

## SLC-001: slice tool (Core, `Input/Slice`)

- **Update** (`sub_180946A70`): runs only when the pointer has moved. It builds a capsule from the previous to the new pointer position with radius = tool size × 0.5 (`sub_18093FCD0`), queries the strokes around the midpoint of the movement, and intersects each with the capsule (`sub_1809490F0`). A stroke that is hit is replaced in the drawing tree by its remaining pieces at the same position (`sub_180943150`, with index-path shifts for the following items).
- **Highlights**: the cut points are kept as `SliceHighlightPoint { position, time }`; points older than 0.3 s, and points inside the current capsule, are dropped.
- **End** (`sub_1809453F0`) commits the cut, **cancel** (`sub_180942C80`) reverts it.
- Rnote: the same capsule sweep and in-place replacement. Own choices: the default size (6 px), how the cut is computed (bisection on the distance to the capsule; exact for lines by convexity, sampled at half the radius for Béziers) and the handling of raw input. The highlights are not implemented.

## STR-009 / TRF-007: groups

- App DLL commands `GroupSelection`, `UngroupSelection`, `SelectAll`, `DeselectAll`; Core settings `shortcutSelectionGroup`, `shortcutSelectionUngroup` and undo labels "group items" / "ungroup items". Groups are `GroupLayerItem` nodes in the drawing tree.
- No align, distribute or invert-selection command was found in either binary (only `AlignToGrid`). Rnote has them as own additions.
- Rnote: a flat group id per stroke instead of tree nodes, so groups can not be nested.

## PRC-003: shape recognition (Core, `Input/ShapeRecognition`)

- Stages seen in the log strings: strokes are collected, a "narrow-phase" classifies them (`sub_1805DC920`, not analysed; an ML path exists behind `mlRecognitionEnabled`), then `IdealReplacement` snaps the result: `trySnapToRightAngleTriangle`, `trySnapToIsoscelesTriangle`, `trySnapToEquilateralTriangle`, `trySnapToSquare`, `trySnapToRectangle`, and circle.
- Rectangle (`sub_1805E0730`): accepted when the corner angles are within 1/9 turn (40°) of a right angle; every corner is then set to exactly 1/4 turn and the shape is moved back so that its centroid is unchanged.
- Circle (`sub_1805DF910`): when the two radii are within 0.7–1.3 of each other, both become their mean. The outline is generated as 360 points. Rotation is snapped with steps of 1/18 and 1/24 turn (details not worked out).
- Rnote: own classifier (closed/open test, corner finding by Ramer–Douglas–Peucker, ellipse fit), the two thresholds above are taken over. The square range (0.85–1/0.85) is an own choice; triangles are not snapped.

## PRC-002 / PRC-005: shape guides and snapping (names only, behaviour not decompiled)

- Guides: `ShapeGuideKind` with states `LineShapeGuideState`, `ArcShapeGuideState`, `AngleShapeGuideState`, `EllipseShapeGuideState`, `RectangleShapeGuideState`; draw tools `Line/Arc/Angle/Ellipse…ShapeGuideDrawTool`; gestures `ShapeGuidePan`, `ShapeGuidePinch`, `ShapeGuideHandle`, `ShapeGuideDoubleTap`, `ShapeGuideDismissTap`; settings `shapeGuideRatioPreserved`, shortcuts `shortcutToggleShapeGuideArc/Line/Square/Circle/Angle`; status bar edits for length, angle, bounds, rotation.
- Snapping: app options `SnapToGrid`, `SnapToKeyPoints`, separate states for snapping while drawing and while editing; Core `snapToStrokePoints`, `SnapPointsRenderer`, `SelectionTransformSnapDelegate`.
- Rnote: three axis-aligned guides and point snapping in the shape tool; distances (12 px snap, 16 px handle grab) and the projection rules are own choices.

## Other leads (not yet analysed)

- Smoothness shortcuts: `shortcutActiveToolSmoothnessIncrement` and `…Decrement`.
- Stylus button actions: `secondaryButtonActionSmoothness`, `tertiaryButtonActionSmoothness`, `eraserActionSmoothness`.
- Nudge: `Maybe<NudgeState>`.
- Slice: `Maybe<SliceState>` and `vector<SliceHighlightPoint>`.

## STR-003: touch samples

Source: `input-TouchSample.inl.h` (`sub_1807A8640`).

- A sample is 32 bytes: position and time in the first 16, then pressure (float, `+16`) with a "has pressure" flag (`+20`), then two floats (`+24`, `+28`) that are either both valid or both `FLT_MAX` (asserted). They are taken to be the pen tilt/orientation pair.
- **Pressure response:** when pressure is enabled, `p' = (clamp(p³, −0.03, 0.9) + 0.03) / 0.93`, then clamped to a caller-supplied [min, max]. When pressure is disabled the value and its flag are cleared.
- When tilt is disabled both tilt floats are set to `FLT_MAX`.
- Here: `Element` keeps tilt as an optional pair and the time since stroke start. The cubic pressure response is not implemented; Rnote has its own `PressureCurve` options (STR-006).

## Custom (stamp) brushes

Found in the Core DLL (strings only; no function was analysed):

- Renderers: `StampStrokeRenderer`, `CommonStampStrokeRenderer`, `CustomStampStrokeRenderer`, with shader configs
  `CustomStampStrokeRegular`, `CustomStampStrokeGrain`, `CustomStampStrokeReveal*`; watercolour has its own
  (`WatercolorStrokeStamp`, `WatercolorStrokeBlend`).
- Stroke metrics classes: `CustomStampStrokeMetrics_NoPressure`, `_Pressure`, `_PressureAndTilt`.
- Brush parameters (serialized names): `brushType`, `shapeTextures`, `grainTexture`, `textureHash`,
  `lockGrainPosition`, `grainScale`, `grainRotation`, `sizeVarianceSpeed`, `sizeVariancePressure`,
  `spacingVarianceSpeed`, `spacingVariancePressure`, `spacingVarianceTilt`, `opacityVarianceSpeed`,
  `opacityVariancePressure`, `opacityVarianceTilt`, `minShapeSpacing`, `maxShapeSpacing`, `minShapeScatter`,
  `maxShapeScatter`, `minRotation`, `maxRotation`.

What we took from it: the model (stamps along the path with spacing, scatter, and size / opacity that follow the
pressure, plus a grain). What we did not take: any code, texture or shader. Our tips are procedural, our stamps
are vector shapes, and the spacing is constant, so that a path has the same stamps however it is drawn.

## Masks (non-destructive erasers)

Found in the Core DLL (strings only; no function was analysed):

- Eraser brushes: `HardEraser`, `SoftEraser` (`BRUSH_ERASER`, `BRUSH_SOFT_ERASER`), with the settings
  `eraserActionThickness`, `eraserActionOpacity`, `eraserActionSmoothness`.
- Eraser strokes are stored like other strokes (`eraser_strokes`, `EraserStroke`, `HardEraserStroke`,
  `SoftEraserStrokeRenderer`) and rendered into a mask per layer (`RenderCache - Eraser Mask`,
  `layer (depth %zu) with eraser`).
- Mask kinds `SoftMask`, `HardMask`; a command `clear-all-masks` ("Show Clear All Masks").

What we took from it: erasing as strokes that mask their layer, hard and soft, with an opacity, and a command that
removes all masks. Ours are ordinary brush strokes with a flag, so any brush can mask.

## UI-001: tool wheel and tool slots

Names only; no code or assets were taken.

- App DLL: `ToolWheelData` / `DefaultToolWheelData`, `ToolBarData` (the wheel can be swapped for a bar),
  `ToolWheelMode`, `ToolWheelChecked`, `ToolSlotState`, `ShowToolWheelAtStylus`, `ConfigureActiveTool`,
  `ActiveToolType`, `toolWheelBounds`.
- Core DLL: `shortcutActivateToolslot1` … `8` (eight slots), `setActiveSlot`, `RotateWheelToActiveTool`,
  `ToolSlotEditImpl`, `ToolSlotAction`, `ToggleColorWheel`, and the message "no slot state for temporary tool %s"
  (a temporary tool, such as one held with a key, has no slot of its own).

What follows from this, and what Rnote does:

- The wheel is a view of eight slots. Each slot keeps its own tool with its own settings → `ToolSlots` /
  `ToolSlot` in `pens/pensconfig/toolslots.rs`, `Engine::activate_tool_slot`.
- Picking the active slot again configures the tool → clicking the active slot opens the settings of the pen.
- The wheel can be called to the stylus → `win.tool-wheel-here` shows it around the pointer.
- Shortcuts for the slots → Alt+1 … Alt+8.
- A temporary tool has no slot state → the pen style override is not stored in a slot.

Not done: rotating the wheel to the active tool, the bar form, choosing a tool for a slot from a list in the
wheel itself (a slot takes whatever tool is picked while it is active), the colour wheel in the centre.

Hub and colour (Core strings): a slot is `Properties(tool, color, opacity, thickness, smoothness)`; there are shortcuts
`shortcutActiveToolOpacityIncrement/Decrement` and `Toggle100Smoothing`, and a `ColorWheelElement` with modes named in
the app DLL (`HSL`, `RGB`). Rnote's hub shows the same four properties of the tool in use, and the colour belongs to
the tool in use only.

## Inventory of the reference (for the matrix)

Read from the string tables, names only.

- Commands (Core, `shortcut…`, 67): reset transform/zoom/rotation, zoom to fit/selection, select all/clear/restore,
  group/ungroup, lock/unlock, delete, duplicate, copy/cut/paste, export/import/quick-clear/print menus, save as, gallery,
  workspace and brush settings, fullscreen, colour wheel, layers, precision, objects, interface, size/opacity/smoothness
  of the active tool up/down, tool slots 1–8, picker mode, colour picker, grid, snap, measurement, shape guides (arc,
  line, square, circle, angle), next/previous layer, layering mode, pan, rotate, zoom, eraser, select, undo, redo, zoom
  in/out, new file.
- Settings (app, `CanvasSettings…`): Canvas (background, orientation reset, rotates with device), Grid (type, editing,
  customization: colour kind, dimension), Artboard (presets), Measurements (drawing scale, units), Stylus (pressure
  response, preferences, auxiliary action map, eraser action, sliders, toggles), Touch input (finger action, two
  fingers, tap and hold, draw and hold, multi-tap kinds and options, sliders, toggles).
- Canvas panels (Core, `…Element@canvas@ui`): Precision, Settings, ToolBar, Library, StatusBar, SelectionMenu, ColorWheel,
  ContextMenu, Import, Layers, Lesson, PDFPicker, Palettes, Picker, QuickClear, TextEdit, ToolPopUp.

Each item is a row in `FEATURE_PARITY.md`; the rows added from this list name their reference.

# Concepts reference notes (behavioural)

These notes record behaviour seen in the Concepts for Windows binaries (`TopHatch.Concepts.dll` and `TopHatch.Concepts.Core.dll`), read with IDA.
They describe *what* the reference does: algorithms, formulas and parameters.
No reference code, assets, icons or data are copied into this project. Every implementation here is written from scratch.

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
- `scale` is taken to be the camera zoom (logical screen pixels per document unit). This is an assumption: the code that sets that field has not been traced yet.
- Smoothness is clamped to 0.995 so σ stays finite.
- The per-tool default smoothness lives in the tool database, not in the binary. Rnote's default is 0.25 for now.

## Other leads (not yet analysed)

- Smoothness shortcuts: `shortcutActiveToolSmoothnessIncrement` and `…Decrement`.
- Stylus button actions: `secondaryButtonActionSmoothness`, `tertiaryButtonActionSmoothness`, `eraserActionSmoothness`.
- Nudge: `Maybe<NudgeState>`.
- Slice: `Maybe<SliceState>` and `vector<SliceHighlightPoint>`.

# Architecture

This fork keeps Rnote's crate structure. New functionality goes into whichever existing crate fits it.
New crates are only added when a boundary is clearly needed, for example to make the engine usable outside GTK (see PLATFORM_SUPPORT.md).

## Crates

| Crate | Role | UI-toolkit dependencies |
|---|---|---|
| `rnote-compose` | Geometry primitives, pen paths, builders (state machines that turn pen events into shapes and segments), styles and composers, **stroke smoothing** | piet / piet-cairo, used for drawing |
| `rnote-engine` | Document, camera, `StrokeStore` (slotmap with component maps, rstar spatial index, undo history), pens, rendering caches, import/export, file formats | cairo, glib/gio, librsvg; GTK only behind the `ui` feature |
| `rnote-ui` | GTK4/libadwaita frontend: canvas widget, input mapping, sidebars, dialogs, workspace browser | GTK4, libadwaita |
| `rnote-cli` | Headless import, export, thumbnails and file tests | — |

## Key data flow: drawing a brush stroke

1. `rnote-ui/src/canvas/input.rs` turns GDK events, including coalesced history, into `PenEvent`s carrying an `Element { pos, pressure }`.
2. `Engine::handle_pen_event` passes the event to `PenHolder`, then on to the `Brush` pen (`rnote-engine/src/pens/brush.rs`).
3. On `Down`, `Brush` inserts a new `BrushStroke` and creates a path builder according to `BrushConfig::builder_type`:
   - `Simple`: raw line segments.
   - `Curved`: curve fitting.
   - `Modeled`: ink-stroke-modeler physics.
   - `Smoothed` **(new)**: the Concepts-style Gaussian smoother, using `BrushConfig::smoothness` and the camera zoom.
4. The builder emits `Segment`s, which are appended to the stroke and rendered incrementally (`append_rendering_last_segments`). While drawing, the not-yet-committed tail is drawn by `Buildable::draw_styled`.
5. On `Up`, the stroke geometry is finalised, its rendering is regenerated on a thread, and a history entry is recorded.

## Smoothing design (`rnote-compose/src/penpath/smoothing.rs`)

- **`GaussianSmoothing`:** pure parameters (smoothness, zoom), giving σ, sample distance and kernel radius.
- **`IncrementalGaussianSmoother`:**
  - Keeps the raw input and its cumulative arc lengths.
  - `take_stable()` returns the newly finalised elements.
  - `take_remaining()` finishes the stroke.
  - `unstable_tail()` supplies the preview.
  - An element is final once its whole kernel window lies inside the input received so far, so committed output never changes.
- Cost per input event is O(window · log n), where window = 2·ceil(3σ/d) + 1.

## Planned changes (see IMPLEMENTATION_PLAN.md)

- **Raw input on strokes (STR-002):** `BrushStroke` gets an optional `raw: Vec<Element>` (serde default), so smoothing and brushes can be recomputed later. This needs a file-format migration entry in `fileformats/rnoteformat`.
- **Camera rotation (CAN-006):**
  - `Camera` gains `rotation: f64`; `transform()` becomes translate · rotate · scale.
  - `viewport()` returns the AABB of the rotated view rectangle, used for culling.
  - The GTK snapshot transform and input mapping use the full affine transform.
- **Layers (LAY-001):** a document-level layer list (id, name, visible, locked, opacity, blend). `ChronoComponent.layer` maps strokes to layers, and draw, hit-test and export filter on visibility and lock.

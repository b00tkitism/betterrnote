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

## Camera rotation (CAN-006, implemented)

- `Camera::rotation` (radians, normalised to (−π, π]) is saved with the view. `transform()` is rotation about the viewport centre · translate(−offset) · scale.
- `viewport()`, `transform_bounds()` and `transform_inv_bounds()` return the AABB of the rotated rectangle, which is what culling uses.
- The GTK snapshot transform, pan deltas, the zoom focal point and pen tilt all go through the full transform.
- Known gaps: offset clamping in fixed-size layouts ignores the rotation, and cached stroke bitmaps are resampled while rotated.

## Layers (LAY-001/002, implemented)

- `store::Layers` is an ordered list of `Layer { id, name, visible, locked, opacity }` (bottom to top) plus the active layer and the next free id. It lives in `StrokeStore` behind an `Arc`, is part of every `HistoryEntry` and of `EngineSnapshot` (serde default, so older files get one layer with id 0, which is where their strokes already are).
- A stroke refers to its layer by id through `ChronoComponent.layer = StrokeLayer::UserLayer(id)`. Ids never change, so reordering layers touches no stroke. `keys_sorted_chrono` maps the id to the layer's position when sorting. Images, document content and the highlighter keep their fixed automatic layers.
- `insert_stroke` puts strokes for a user layer on the active layer, or the topmost layer that accepts strokes, or a new layer if none does.
- `stroke_keys_as_rendered*` skip hidden layers, which covers drawing, selection, erasing and export in one place. `set_selected` and the eraser refuse locked layers.
- Opacity is applied per run of consecutive strokes of one layer: `push_opacity` on screen, `push_group`/`paint_with_alpha` in Cairo export. Highlighter strokes are outside user layers and are not affected.
- Loading runs `Layers::sanitize` and `repair_stroke_layers`, so a damaged file can't leave strokes on a layer that doesn't exist.

## Planned changes (see IMPLEMENTATION_PLAN.md)

- **Raw input on strokes (STR-002):** `BrushStroke` gets an optional `raw: Vec<Element>` (serde default), so smoothing and brushes can be recomputed later. This needs a file-format migration entry in `fileformats/rnoteformat`.

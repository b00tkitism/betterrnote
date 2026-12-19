# Changelog (fork)

Changes on top of upstream Rnote `8f2c599d`.

## Unreleased

### Added
- **Perspective grids** with one, two or three vanishing points and the reference application's 19 presets (Centered, 1/2 Narrow, Side Ultrawide, 3/4 Ultrawide Below, …). Each vanishing point has a fan of lines (density 30 by default) and the horizon goes through the first two. With **Snap Strokes** on, brush strokes follow the line towards the nearest vanishing point, or the vertical. Drag vanishing points, or the whole grid, with the guide tool. Settings: Settings → Perspective Grid (preset, density, line weight, colour, opacity, confine to artboard). Saved with the document.
  - Code: `rnote_engine::perspective`, `Document::perspective`, `Engine::set_perspective_preset`, `settingspanel/perspective.rs`.
- A **Smoothed** path-modelling option for the brush, with an adjustable **Smoothness** (0–100 %). It is a Gaussian smoother that works along the stroke's length, modelled on the reference application: the effect is the same at any zoom, stroke ends are kept, and high values straighten strokes. Smoothing runs in real time: parts of the stroke that can't change anymore are committed while you draw, and the rest is previewed.
  - Code: `rnote_compose::penpath::smoothing`, `rnote_compose::builders::PenPathSmoothedBuilder`, `PenPathBuilderType::Smoothed`, `BrushConfig::smoothness`.
- Smoothed brush strokes keep their **raw input** (the unsmoothed samples, the smoothness and the zoom they were drawn at). It is saved in `.rnote` files as an optional field, so older files and older versions are unaffected.
- **Change the smoothness of selected strokes** after drawing, from a slider in the selector's popover. The path is regenerated from the raw input; it is undoable, and one drag of the slider is one undo step.
- **Canvas rotation.** Rotate with two fingers together with pinch-zoom and pan; the rotation snaps to 0°/90°/180°/270° within 5°. Reset with *Reset Canvas Rotation* (Ctrl+Alt+0). Both rotation and snapping can be switched off in the canvas menu. The rotation is saved with the document view.
- **Smoothness shortcuts**: Alt+] and Alt+[ change the brush smoothness in 10 % steps (increasing turns on Smoothed path modelling).
- **Pen tilt and timing are recorded** with each stroke point (when the pen reports tilt) and saved in `.rnote` files. Nothing draws differently yet; this is the data stamp-style brushes will need.
- **Stacking order**: bring the selection to the front, one step forward, one step backward or to the back (Ctrl+Shift+], Ctrl+], Ctrl+[, Ctrl+Shift+[, or the new button on the selector page). Undoable and saved with the document.
- **Layers.** A layers panel in the header bar: add, delete, rename (double-click the name), reorder, show/hide, lock, set opacity, duplicate, merge with the layer below, select a layer's contents and move the selection to a layer. New strokes go to the active layer. Hidden layers are not drawn, exported, selected or erased; locked layers are drawn but can't be changed. Everything is undoable and saved in `.rnote` files; older files open with a single layer.
  - Code: `rnote_engine::store::layer_comp` (`Layers`, `Layer`), `Engine::layer_*`, `rnote-ui/src/layersmenu.rs`.
- **Nudge tool** (Tools page): press on a brush stroke and drag to reshape it. The grabbed part follows the pen, the effect fades along the stroke and the stroke's ends stay put. Press next to a stroke instead and the tool's circle pushes the first stroke it touches. The size is set on the Tools page. Modelled on the reference application's pull and push behaviour.
- **Slice tool** (Tools page): drag across brush strokes to cut them. Strokes are split exactly where the cut crosses them and what is under the cut is removed; the width of the cut is set on the Tools page. The pieces keep their style, layer and place in the stacking order.
- **Width and opacity of selected strokes** can be changed after drawing, from the selector's stroke popover (next to smoothness).
- **Eraser (split mode)** now cuts strokes exactly at the edge of the eraser instead of removing whole path segments.
- **Group and ungroup** the selection (Ctrl+G, Ctrl+Shift+G): grouped strokes are selected together. **Invert selection**, **align** (left, centre, right, top, middle, bottom) and **distribute** (equal gaps) are in the selector's arrange popover.
- **Colour picker tool** (Tools page): press on the canvas to take the colour of the stroke under the pen as the stroke colour.
- **Safer saving**: documents are written to a temporary file that then replaces the old one, so a crash or full disk while saving no longer destroys the document.
- **Two-finger tap undoes, three-finger tap redoes** (touchscreens). Shift-click on a selected stroke takes it out of the selection.
- **Shape recognition** (brush page, off by default): strokes that look like a line, triangle, rectangle or ellipse are replaced by the clean shape when the pen is lifted.
- **Shape guides** (Tools page): show a line, rectangle or ellipse guide on the canvas; brush strokes are drawn along it. The Guide tool moves and resizes it.
- **Snap to points of strokes**: the shape tool snaps to the ends of strokes and to the corners and centres of shapes (canvas menu, together with Snap Positions).
- **Measurements**: the selector's stroke popover shows the size of the selection, the length of the selected strokes and the area of a closed one, in millimetres.
- **Solid brush**: a minimum width at light pressure, and tapered stroke ends (start and end lengths), on the brush page.
- **Select same colour / same kind**: adds all strokes that share the colour or the kind of the selection (selector arrange popover).
- **Natural brushes**: a new brush style made of stamps, with pencil, charcoal and airbrush presets and flow, spacing and scatter settings (brush page).
- **Saved views**: save the current position, zoom and rotation with the document and come back to it (canvas menu → Saved Views).
- **Undo steps**: the number of steps that can be undone is a setting (10–1000).
- **DXF export**: the outlines of the drawing as a DXF file for CAD programs, in millimetres and with the layers of the document (export dialog and command line).
- **Masks**: with Mask on, the brush hides ink instead of adding it, without deleting anything; Clear All Masks brings everything back.
- **Tool wheel**: a round overlay with eight tool slots around the current colour. Each slot remembers its tool with all its settings (kind of brush, width, colour, shape, eraser, …). Alt+1 … Alt+8 switch slots, Ctrl+Shift+Space shows the wheel at the pointer, clicking the active slot opens its settings. The canvas menu hides the wheel or resets the slots.
- **Tool wheel, Concepts layout; colour per tool**: the wheel shows every slot in its colour with its size, fills the slot in use, and its hub sets size, smoothing and opacity by dragging or scrolling. Tapping the colour opens a colour wheel (HSL, RGB, opacity, hex). A colour now goes to the tool in use only, as in Concepts, instead of to every tool.
- **Tool shortcuts**: Alt+= / Alt+- make the tool in use larger or smaller, Alt+' / Alt+; more or less opaque, Alt+C opens the colour wheel. The matrix gained 13 rows from a full inventory of the reference (all 67 commands, the settings tree and the 17 canvas panels).
- **Smoother wheel and a better colour panel**: the tool wheel no longer reloads a style sheet for the whole display on every refresh (that restyled the whole window and could make it flicker); its icons and sizes are drawn directly. The colour panel is now a large saturation/brightness field with a tall hue bar, an opacity bar, palette and recent swatches and hex. Artboard model, export and printing in the engine.
- **Artboard settings**: the settings panel has an Artboard group like the reference: Infinite, 1024×768, A4, 1080p and a list of paper, screen and social sizes, width and height, flip, fit to view. Ctrl+7 zooms to the artboard.
- **Renderer setting**: Settings → General → Renderer chooses how the window is drawn (Automatic, Vulkan, OpenGL), read at startup. On Windows the automatic choice stays Vulkan; OpenGL is there for screens where Vulkan flickers or shows black frames.
- **Flip the selection** horizontally or vertically (Ctrl+Shift+H, Ctrl+Alt+H, or the arrange button on the selector page). Text moves to its mirrored place but stays readable.
- **Zoom to fit** the whole drawing (Ctrl+9) or the selection (Ctrl+8), from the canvas menu. Works with a rotated canvas.
- **Wider zoom range**: 2 % to 6400 % (was 20 %–600 %).
- Unit tests for smoothing and the smoothed builder, and an engine-level brush integration test.
- Engine tests for raw input, re-smoothing (including undo), eraser splitting, camera rotation and `.rnote` round trips.
- Project documents: feature parity matrix, architecture, plan, tasks, test plan, performance, platform support, license compliance.
- `scripts/win-env.sh`, for building the engine crates against MSYS2 UCRT64.

### Changed
- Selecting or deselecting strokes no longer moves them on top of everything else. Upstream did this on every selection; the stacking order now only changes when you ask for it.
- The background pattern is drawn with a single repeat node instead of one texture node per tile, is hidden once it is smaller than 6 px on screen, and its tile bitmap is capped at 2048 px.

### Fixed
- `build-aux/cargo_build.py` failed on Windows (MSYS2 UCRT64 Python) because it called `env` and `cp` through `cmd.exe`. It now calls cargo directly and copies with Python.

// Imports
use super::PenBehaviour;
use super::PenStyle;
use super::pensconfig::BrushConfig;
use super::pensconfig::brushconfig::BrushStyle;
use crate::engine::{EngineView, EngineViewMut};
use crate::store::StrokeKey;
use crate::store::chrono_comp::StrokeLayer;
use crate::strokes::BrushStroke;
use crate::strokes::Stroke;
use crate::strokes::brushstroke::RawInput;
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use piet::RenderContext;
use rnote_compose::Constraints;
use rnote_compose::Style;
use rnote_compose::builders::buildable::{Buildable, BuilderCreator, BuilderProgress};
use rnote_compose::builders::{
    PenPathBuilderType, PenPathCurvedBuilder, PenPathModeledBuilder, PenPathSimpleBuilder,
    PenPathSmoothedBuilder,
};
use rnote_compose::eventresult::{EventPropagation, EventResult};
use rnote_compose::penevent::{PenEvent, PenProgress};
use rnote_compose::penpath::{Element, Segment};
use std::time::Instant;

// There is one state per pen, so the size of the drawing variant does not matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
enum BrushState {
    Idle,
    Drawing {
        path_builder: Box<dyn Buildable<Emit = Segment>>,
        current_stroke_key: StrokeKey,
        preview_style: Style,
        /// The camera zoom when the stroke was started.
        start_zoom: f64,
        /// When the stroke was started. Element times are relative to it.
        start_time: Instant,
    },
}

/// How a stroke is snapped to the perspective grid.
#[derive(Debug, Clone, Copy, Default)]
enum PerspectiveSnap {
    /// Not snapped.
    #[default]
    Off,
    /// The stroke started here and has not moved far enough to tell its direction.
    Pending { start: p2d::math::Vector2 },
    /// The stroke is drawn along the line through the start with the direction.
    Along {
        start: p2d::math::Vector2,
        dir: p2d::math::Vector2,
    },
}

impl PerspectiveSnap {
    /// How far the pen must move before the direction of the stroke is chosen, in surface coordinates.
    const DIRECTION_DIST: f64 = 8.0;

    /// The position snapped to the grid, updating the state.
    fn snap(
        &mut self,
        pos: p2d::math::Vector2,
        grid: &crate::perspective::PerspectiveGrid,
        total_zoom: f64,
    ) -> p2d::math::Vector2 {
        match *self {
            Self::Off => pos,
            Self::Pending { start } => {
                if (pos - start).length() * total_zoom < Self::DIRECTION_DIST {
                    return start;
                }
                match grid.nearest_snap_direction(start, pos - start) {
                    Some(dir) => {
                        *self = Self::Along { start, dir };
                        start + dir * (pos - start).dot(dir)
                    }
                    None => start,
                }
            }
            Self::Along { start, dir } => start + dir * (pos - start).dot(dir),
        }
    }
}

#[derive(Debug)]
pub struct Brush {
    state: BrushState,
    perspective_snap: PerspectiveSnap,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            state: BrushState::Idle,
            perspective_snap: PerspectiveSnap::Off,
        }
    }
}

impl PenBehaviour for Brush {
    fn init(&mut self, _engine_view: &EngineView) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn deinit(&mut self) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn style(&self) -> PenStyle {
        PenStyle::Brush
    }

    fn update_state(&mut self, _engine_view: &mut EngineViewMut) -> WidgetFlags {
        WidgetFlags::default()
    }

    fn handle_event(
        &mut self,
        event: PenEvent,
        now: Instant,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();

        // With a shape guide shown, strokes are drawn along it.
        let mut event = event;
        if let Some(guide) = engine_view.document.guide
            && let PenEvent::Down { element, .. } | PenEvent::Up { element, .. } = &mut event
        {
            element.pos = guide.project(element.pos);
        } else if let PenEvent::Down { element, .. } | PenEvent::Up { element, .. } = &mut event {
            // With a perspective grid that snaps, strokes are drawn along its lines.
            match engine_view.document.perspective.as_ref() {
                Some(grid) if grid.snap => {
                    if matches!(self.state, BrushState::Idle) {
                        self.perspective_snap = PerspectiveSnap::Pending { start: element.pos };
                    }
                    element.pos = self.perspective_snap.snap(
                        element.pos,
                        grid,
                        engine_view.camera.total_zoom(),
                    );
                }
                _ => self.perspective_snap = PerspectiveSnap::Off,
            }
        }

        let event_result = match (&mut self.state, event) {
            (BrushState::Idle, PenEvent::Down { mut element, .. }) => {
                element.set_time(Some(std::time::Duration::ZERO));
                if !element.filter_by_bounds(
                    engine_view
                        .document
                        .bounds()
                        .loosened(Self::INPUT_OVERSHOOT),
                ) {
                    #[cfg(feature = "ui")]
                    {
                        if engine_view.config.pens_config.brush_config.style == BrushStyle::Marker {
                            play_marker_sound(engine_view);
                        } else {
                            trigger_brush_sound(engine_view);
                        }
                    }

                    engine_view
                        .config
                        .pens_config
                        .brush_config
                        .new_style_seeds();

                    let preview_style = Self::get_preview_style(&engine_view.as_im());
                    let mut brushstroke = BrushStroke::new(element, preview_style.clone());
                    brushstroke.mask = engine_view.config.pens_config.brush_config.mask;
                    let brushstroke = Stroke::BrushStroke(brushstroke);

                    // Strokes for a user layer go to the active layer.
                    let layer = engine_view
                        .config
                        .pens_config
                        .brush_config
                        .layer_for_current_options();
                    let current_stroke_key = engine_view.store.insert_stroke(
                        brushstroke,
                        (!matches!(layer, StrokeLayer::UserLayer(_))).then_some(layer),
                    );

                    engine_view.store.regenerate_rendering_for_stroke(
                        current_stroke_key,
                        engine_view.camera.viewport(),
                        engine_view.camera.image_scale(),
                    );

                    self.state = BrushState::Drawing {
                        path_builder: new_builder(
                            &engine_view.config.pens_config.brush_config,
                            element,
                            engine_view.camera.total_zoom(),
                            now,
                        ),
                        current_stroke_key,
                        preview_style,
                        start_zoom: engine_view.camera.total_zoom(),
                        start_time: now,
                    };

                    EventResult {
                        handled: true,
                        propagate: EventPropagation::Stop,
                        progress: PenProgress::InProgress,
                    }
                } else {
                    EventResult {
                        handled: false,
                        propagate: EventPropagation::Proceed,
                        progress: PenProgress::Idle,
                    }
                }
            }
            (BrushState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (
                BrushState::Drawing {
                    current_stroke_key, ..
                },
                PenEvent::Cancel,
            ) => {
                if let Some(Stroke::BrushStroke(brushstroke)) =
                    engine_view.store.get_stroke_mut(*current_stroke_key)
                {
                    brushstroke.style = engine_view
                        .config
                        .pens_config
                        .brush_config
                        .style_for_current_options();
                }

                // Finish up the last stroke
                engine_view
                    .store
                    .update_geometry_for_stroke(*current_stroke_key);
                engine_view.store.regenerate_rendering_for_stroke_threaded(
                    engine_view.tasks_tx.clone(),
                    *current_stroke_key,
                    engine_view.camera.viewport(),
                    engine_view.camera.image_scale(),
                );
                widget_flags |= engine_view
                    .document
                    .resize_autoexpand(engine_view.store, engine_view.camera);

                self.state = BrushState::Idle;

                widget_flags |= engine_view.store.record(Instant::now());
                widget_flags.store_modified = true;

                EventResult {
                    handled: true,
                    propagate: EventPropagation::Stop,
                    progress: PenProgress::Finished,
                }
            }
            (
                BrushState::Drawing {
                    path_builder,
                    current_stroke_key,
                    start_zoom,
                    start_time,
                    ..
                },
                mut pen_event,
            ) => {
                // Record when each sample arrived, relative to the start of the stroke.
                if let PenEvent::Down { element, .. } | PenEvent::Up { element, .. } =
                    &mut pen_event
                {
                    element.set_time(Some(now.saturating_duration_since(*start_time)));
                }
                let builder_result =
                    path_builder.handle_event(pen_event, now, Constraints::default());
                let handled = builder_result.handled;
                let propagate = builder_result.propagate;

                let progress = match builder_result.progress {
                    BuilderProgress::InProgress => {
                        #[cfg(feature = "ui")]
                        {
                            if engine_view.config.pens_config.brush_config.style
                                != BrushStyle::Marker
                            {
                                trigger_brush_sound(engine_view);
                            }
                        }

                        PenProgress::InProgress
                    }
                    BuilderProgress::EmitContinue(segments) => {
                        #[cfg(feature = "ui")]
                        {
                            if engine_view.config.pens_config.brush_config.style
                                != BrushStyle::Marker
                            {
                                trigger_brush_sound(engine_view);
                            }
                        }

                        let n_segments = segments.len();

                        if n_segments != 0 {
                            if let Some(Stroke::BrushStroke(brushstroke)) =
                                engine_view.store.get_stroke_mut(*current_stroke_key)
                            {
                                brushstroke.extend_w_segments(segments);
                                widget_flags.store_modified = true;
                            }

                            engine_view.store.append_rendering_last_segments(
                                engine_view.tasks_tx.clone(),
                                *current_stroke_key,
                                n_segments,
                                engine_view.camera.viewport(),
                                engine_view.camera.image_scale(),
                            );
                        }

                        PenProgress::InProgress
                    }
                    BuilderProgress::Finished(segments) => {
                        let n_segments = segments.len();

                        if n_segments != 0 {
                            if let Some(Stroke::BrushStroke(brushstroke)) =
                                engine_view.store.get_stroke_mut(*current_stroke_key)
                            {
                                brushstroke.extend_w_segments(segments);
                                widget_flags.store_modified = true;
                            }

                            engine_view.store.append_rendering_last_segments(
                                engine_view.tasks_tx.clone(),
                                *current_stroke_key,
                                n_segments,
                                engine_view.camera.viewport(),
                                engine_view.camera.image_scale(),
                            );
                        }

                        if let Some(Stroke::BrushStroke(brushstroke)) =
                            engine_view.store.get_stroke_mut(*current_stroke_key)
                        {
                            brushstroke.style = engine_view
                                .config
                                .pens_config
                                .brush_config
                                .style_for_current_options();

                            // Retain the raw input so that the processing can be changed later.
                            if let Some(raw_elements) = path_builder.raw_elements() {
                                let raw_input = RawInput {
                                    elements: raw_elements.to_vec(),
                                    smoothness: engine_view
                                        .config
                                        .pens_config
                                        .brush_config
                                        .smoothness,
                                    zoom: *start_zoom,
                                };
                                if let Err(e) = brushstroke.set_raw_input(raw_input) {
                                    tracing::warn!(
                                        "Could not retain raw input of brush stroke, Err: {e:?}"
                                    );
                                }
                            }

                            // A stroke that was meant to be a shape is replaced by that shape.
                            if engine_view
                                .config
                                .pens_config
                                .brush_config
                                .shape_recognition
                                && !brushstroke.mask
                                && let Some(shape) = brushstroke.recognized_shape()
                            {
                                *brushstroke = shape;
                            }
                        }

                        // Finish up the last stroke
                        engine_view
                            .store
                            .update_geometry_for_stroke(*current_stroke_key);
                        engine_view.store.regenerate_rendering_for_stroke_threaded(
                            engine_view.tasks_tx.clone(),
                            *current_stroke_key,
                            engine_view.camera.viewport(),
                            engine_view.camera.image_scale(),
                        );
                        widget_flags |= engine_view
                            .document
                            .resize_autoexpand(engine_view.store, engine_view.camera);

                        self.state = BrushState::Idle;

                        widget_flags |= engine_view.store.record(Instant::now());
                        widget_flags.store_modified = true;

                        PenProgress::Finished
                    }
                };

                EventResult {
                    handled,
                    propagate,
                    progress,
                }
            }
        };

        (event_result, widget_flags)
    }
}

impl DrawableOnDoc for Brush {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        match &self.state {
            BrushState::Idle => None,
            BrushState::Drawing { path_builder, .. } => {
                path_builder.bounds(&style, engine_view.camera.zoom())
            }
        }
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;

        match &self.state {
            BrushState::Idle => {}
            BrushState::Drawing {
                path_builder,
                preview_style,
                ..
            } => {
                // A mask is not drawn itself: the stroke in the store already hides what is under it.
                if engine_view.config.pens_config.brush_config.mask {
                    cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
                    return Ok(());
                }
                match engine_view.config.pens_config.brush_config.style {
                    BrushStyle::Marker => {
                        // Don't draw the marker, as the pen would render on top of other strokes, while the stroke itself would render underneath them.
                    }
                    BrushStyle::Solid | BrushStyle::Textured | BrushStyle::Stamp => {
                        path_builder.draw_styled(
                            cx,
                            preview_style,
                            engine_view.camera.total_zoom(),
                        );
                    }
                }
            }
        }

        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

impl Brush {
    const INPUT_OVERSHOOT: f64 = 30.0;

    fn get_preview_style(engine_view: &EngineView) -> Style {
        let mut style = engine_view
            .config
            .pens_config
            .brush_config
            .style_for_current_options();

        if let Some(mut stroke_color) = style.stroke_color() {
            stroke_color.a = 1.0;
            style.set_stroke_color(stroke_color);
        }

        style
    }
}

#[cfg(feature = "ui")]
fn play_marker_sound(engine_view: &mut EngineViewMut) {
    if let Some(audioplayer) = engine_view.audioplayer {
        audioplayer.play_random_marker_sound();
    }
}

#[cfg(feature = "ui")]
fn trigger_brush_sound(engine_view: &mut EngineViewMut) {
    if let Some(audioplayer) = engine_view.audioplayer.as_mut() {
        audioplayer.trigger_random_brush_sound();
    }
}

fn new_builder(
    brush_config: &BrushConfig,
    element: Element,
    zoom: f64,
    now: Instant,
) -> Box<dyn Buildable<Emit = Segment>> {
    match brush_config.builder_type {
        PenPathBuilderType::Simple => Box::new(PenPathSimpleBuilder::start(element, now)),
        PenPathBuilderType::Curved => Box::new(PenPathCurvedBuilder::start(element, now)),
        PenPathBuilderType::Modeled => Box::new(PenPathModeledBuilder::start(element, now)),
        PenPathBuilderType::Smoothed => Box::new(PenPathSmoothedBuilder::start(
            element,
            brush_config.smoothness,
            zoom,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::pens::PenStyle;
    use p2d::math::Vector2;
    use std::collections::HashSet;

    fn down(x: f64, y: f64) -> PenEvent {
        PenEvent::Down {
            element: Element::new(Vector2::new(x, y), 0.5),
            modifier_keys: HashSet::new(),
        }
    }

    fn draw_zigzag(builder_type: PenPathBuilderType, smoothness: f64) -> Vec<Element> {
        let mut engine = Engine::default();
        {
            let mut config = engine.config.write();
            config.pens_config.brush_config.builder_type = builder_type;
            config.pens_config.brush_config.smoothness = smoothness;
        }
        let _ = engine.change_pen_style(PenStyle::Brush);
        let now = Instant::now();
        for i in 0..200 {
            let y = 100.0 + if i % 2 == 0 { 0.0 } else { 4.0 };
            let _ = engine.handle_pen_event(down(100.0 + i as f64 * 2.0, y), None, now);
        }
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: Element::new(Vector2::new(500.0, 100.0), 0.5),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );

        let keys = engine.store.stroke_keys_unordered();
        assert_eq!(keys.len(), 1, "exactly one stroke should be created");
        match engine.store.get_stroke_ref(keys[0]) {
            Some(Stroke::BrushStroke(brushstroke)) => brushstroke.path.clone().into_elements(),
            other => panic!("expected a brush stroke, got {other:?}"),
        }
    }

    #[test]
    fn smoothed_builder_creates_smoothed_stroke() {
        let raw = draw_zigzag(PenPathBuilderType::Smoothed, 0.0);
        let smoothed = draw_zigzag(PenPathBuilderType::Smoothed, 0.5);
        // With zero smoothness the raw input is kept.
        assert_eq!(raw.len(), 201);
        assert_eq!(smoothed.len(), raw.len());
        // Endpoints are kept, the interior jitter is reduced.
        assert_eq!(smoothed.first(), raw.first());
        assert_eq!(smoothed.last(), raw.last());
        let jitter = |els: &[Element]| {
            els[50..150]
                .iter()
                .map(|e| (e.pos.y - 102.0).abs())
                .fold(0.0, f64::max)
        };
        assert!(jitter(&smoothed) < jitter(&raw) * 0.25);
    }
}

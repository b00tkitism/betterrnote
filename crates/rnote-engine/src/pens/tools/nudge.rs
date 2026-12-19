// Imports
use crate::engine::{EngineView, EngineViewMut};
use crate::store::StrokeKey;
use crate::strokes::{BrushStroke, Stroke};
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use piet::RenderContext;
use rnote_compose::eventresult::EventPropagation;
use rnote_compose::penevent::PenProgress;
use rnote_compose::penpath::nudge;
use rnote_compose::{EventResult, PenEvent, color};
use std::time::Instant;

#[derive(Debug, Clone, Default)]
enum NudgeState {
    #[default]
    Idle,
    /// The pen went down next to the strokes: a stroke that gets inside the tool circle is pushed along.
    Pushing {
        /// The pushed stroke, and how it was before, once one was found.
        pushed: Option<(StrokeKey, Box<BrushStroke>)>,
        /// The previous pen position.
        last: Vector2,
    },
    /// A stroke is pulled.
    Pulling {
        key: StrokeKey,
        /// The stroke as it was when it was grabbed. Every update starts again from it.
        original: Box<BrushStroke>,
        start: Vector2,
        weights: NudgeWeights,
    },
}

/// The weights of a grabbed brush stroke, for its path and for its retained raw input.
#[derive(Debug, Clone, Default)]
pub(crate) struct NudgeWeights {
    pub(crate) path: Vec<f64>,
    pub(crate) raw: Vec<f64>,
    /// The grabbed position on the path.
    pub(crate) grabbed: Vector2,
}

/// Reshapes brush strokes.
///
/// - Pull: when the pen goes down on a stroke, the grabbed part follows the pen, the rest of the stroke
///   follows less the farther along the stroke it is, and the ends of the stroke stay in place.
/// - Push: when the pen goes down next to the strokes, the tool circle pushes the first stroke it touches.
#[derive(Debug, Clone, Default)]
pub(super) struct NudgeTool {
    state: NudgeState,
    /// The latest pen position, for the cursor.
    pos: Option<Vector2>,
}

impl NudgeTool {
    /// How close to a stroke the pen has to be to grab it, in surface coordinates.
    pub(crate) const GRAB_TOLERANCE: f64 = 10.0;
    const CURSOR_STROKE_WIDTH: f64 = 1.5;
    const DARK_COLOR: piet::Color = color::GNOME_DARKS[3].with_a8(200);
    const LIGHT_COLOR: piet::Color = color::GNOME_BRIGHTS[1].with_a8(200);

    /// The radius of the tool and the reach of its falloff, in document coordinates.
    fn radius_and_sigma(engine_view: &EngineViewMut) -> (f64, f64) {
        let total_zoom = engine_view.camera.total_zoom();
        let size = engine_view
            .config
            .pens_config
            .tools_config
            .nudge_tool_config
            .size();
        (
            size * 0.5 / total_zoom,
            nudge::sigma_for_size(size) / total_zoom,
        )
    }

    /// One step of pushing with the tool circle at `pos`, coming from `prev`.
    ///
    /// The place of the stroke nearest to the centre of the circle is moved out to its edge,
    /// and the rest of the stroke follows as when it is pulled there.
    /// Returns whether the stroke was changed.
    fn push_step(
        engine_view: &mut EngineViewMut,
        pushed: &mut Option<(StrokeKey, Box<BrushStroke>)>,
        pos: Vector2,
        prev: Vector2,
    ) -> bool {
        let (radius, sigma) = Self::radius_and_sigma(engine_view);
        if pushed.is_none() {
            // The first stroke that gets inside the circle is the one that is pushed.
            *pushed = Self::grab_within(engine_view, pos, radius, false).and_then(|(key, _)| {
                match engine_view.store.get_stroke_ref(key) {
                    Some(Stroke::BrushStroke(b)) => Some((key, Box::new(b.clone()))),
                    _ => None,
                }
            });
        }
        let Some((key, _)) = pushed else {
            return false;
        };
        let Some(Stroke::BrushStroke(brushstroke)) = engine_view.store.get_stroke_mut(*key) else {
            return false;
        };
        let Some((dist, weights)) = brushstroke.nudge_grab(pos, sigma) else {
            return false;
        };
        if dist >= radius {
            return false;
        }
        let nearest = weights.grabbed;
        let mut dir = nearest - pos;
        if dir.length_squared() == 0.0 {
            dir = pos - prev;
        } else if dir.dot(nearest - prev) < 0.0 {
            // The pen went across the stroke: it stays ahead of the pen instead of jumping behind it.
            dir = -dir;
        }
        let Some(dir) = dir.try_normalize() else {
            return false;
        };
        brushstroke.nudge(&weights, pos + dir * radius - nearest);
        true
    }

    /// The brush stroke nearest to `pos` that can be grabbed, with its weights.
    fn grab(engine_view: &EngineViewMut, pos: Vector2) -> Option<(StrokeKey, NudgeWeights)> {
        let tolerance = Self::GRAB_TOLERANCE / engine_view.camera.total_zoom();
        Self::grab_within(engine_view, pos, tolerance, true)
    }

    /// The brush stroke nearest to `pos` and not farther away than `tolerance`, with its weights.
    ///
    /// With `from_outline` the distance is measured from the outline of the strokes, else from their paths.
    fn grab_within(
        engine_view: &EngineViewMut,
        pos: Vector2,
        tolerance: f64,
        from_outline: bool,
    ) -> Option<(StrokeKey, NudgeWeights)> {
        let (_, sigma) = Self::radius_and_sigma(engine_view);

        engine_view
            .store
            .stroke_keys_as_rendered_intersecting_bounds(Aabb::from_half_extents(
                pos,
                Vector2::splat(tolerance),
            ))
            .into_iter()
            .filter(|&key| !engine_view.store.layer_locked(key))
            .filter_map(|key| {
                let Stroke::BrushStroke(brushstroke) = engine_view.store.get_stroke_ref(key)?
                else {
                    return None;
                };
                let (dist, weights) = brushstroke.nudge_grab(pos, sigma)?;
                let dist = if from_outline {
                    (dist - brushstroke.style.stroke_width() * 0.5).max(0.0)
                } else {
                    dist
                };
                (dist <= tolerance).then_some((key, dist, weights))
            })
            // The nearest stroke wins, the topmost one among equally near ones.
            .fold(
                None,
                |best: Option<(StrokeKey, f64, NudgeWeights)>, c| match best {
                    Some(b) if b.1 < c.1 => Some(b),
                    _ => Some(c),
                },
            )
            .map(|(key, _, weights)| (key, weights))
    }

    /// Replaces the grabbed stroke by the original moved by `delta`.
    fn apply(
        engine_view: &mut EngineViewMut,
        key: StrokeKey,
        original: &BrushStroke,
        weights: &NudgeWeights,
        delta: Vector2,
    ) {
        let mut nudged = original.clone();
        nudged.nudge(weights, delta);
        if let Some(stroke) = engine_view.store.get_stroke_mut(key) {
            *stroke = Stroke::BrushStroke(nudged);
        }
        engine_view.store.update_geometry_for_stroke(key);
        engine_view.store.regenerate_rendering_for_stroke(
            key,
            engine_view.camera.viewport(),
            engine_view.camera.image_scale(),
        );
    }

    pub(super) fn handle_event(
        &mut self,
        event: PenEvent,
        now: Instant,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();
        let in_progress = EventResult {
            handled: true,
            propagate: EventPropagation::Stop,
            progress: PenProgress::InProgress,
        };
        let finished = EventResult {
            handled: true,
            propagate: EventPropagation::Stop,
            progress: PenProgress::Finished,
        };

        let result = match (&mut self.state, event) {
            (NudgeState::Idle, PenEvent::Down { element, .. }) => {
                self.pos = Some(element.pos);
                self.state = match Self::grab(engine_view, element.pos) {
                    Some((key, weights)) => match engine_view.store.get_stroke_ref(key) {
                        Some(Stroke::BrushStroke(original)) => NudgeState::Pulling {
                            key,
                            original: Box::new(original.clone()),
                            start: element.pos,
                            weights,
                        },
                        _ => NudgeState::Idle,
                    },
                    None => NudgeState::Pushing {
                        pushed: None,
                        last: element.pos,
                    },
                };
                widget_flags.redraw = true;
                in_progress
            }
            (NudgeState::Idle, PenEvent::Proximity { element, .. }) => {
                self.pos = Some(element.pos);
                widget_flags.redraw = true;
                EventResult {
                    handled: true,
                    propagate: EventPropagation::Proceed,
                    progress: PenProgress::Idle,
                }
            }
            (NudgeState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (
                NudgeState::Pushing { pushed, last },
                event @ (PenEvent::Down { .. } | PenEvent::Up { .. }),
            ) => {
                let (pos, is_up) = match event {
                    PenEvent::Down { element, .. } => (element.pos, false),
                    PenEvent::Up { element, .. } => (element.pos, true),
                    _ => unreachable!(),
                };
                self.pos = Some(pos);
                // The movement is taken in steps of at most half the radius, so that fast movements
                // do not jump over a stroke.
                let (radius, _) = Self::radius_and_sigma(engine_view);
                let steps = ((pos - *last).length() / (radius * 0.5))
                    .ceil()
                    .clamp(1.0, 256.0);
                let mut changed = false;
                let mut prev = *last;
                for i in 1..=(steps as usize) {
                    let step_pos = last.lerp(pos, i as f64 / steps);
                    changed |= Self::push_step(engine_view, pushed, step_pos, prev);
                    prev = step_pos;
                }
                *last = pos;
                if let Some((key, _)) = pushed
                    && changed
                {
                    engine_view.store.update_geometry_for_stroke(*key);
                    engine_view.store.regenerate_rendering_for_stroke(
                        *key,
                        engine_view.camera.viewport(),
                        engine_view.camera.image_scale(),
                    );
                    widget_flags.store_modified = true;
                }
                widget_flags.redraw = true;
                if is_up {
                    if pushed.is_some() {
                        widget_flags |= engine_view.store.record(now);
                        widget_flags |= engine_view
                            .document
                            .resize_autoexpand(engine_view.store, engine_view.camera);
                    }
                    self.state = NudgeState::Idle;
                    finished
                } else {
                    in_progress
                }
            }
            (NudgeState::Pushing { pushed, .. }, PenEvent::Cancel) => {
                if let Some((key, original)) = pushed {
                    Self::apply(
                        engine_view,
                        *key,
                        original,
                        &NudgeWeights::default(),
                        Vector2::ZERO,
                    );
                }
                self.state = NudgeState::Idle;
                widget_flags.redraw = true;
                finished
            }
            (
                NudgeState::Pulling {
                    key,
                    original,
                    start,
                    weights,
                },
                PenEvent::Down { element, .. },
            ) => {
                self.pos = Some(element.pos);
                Self::apply(engine_view, *key, original, weights, element.pos - *start);
                widget_flags.redraw = true;
                widget_flags.store_modified = true;
                in_progress
            }
            (
                NudgeState::Pulling {
                    key,
                    original,
                    start,
                    weights,
                },
                PenEvent::Up { element, .. },
            ) => {
                self.pos = Some(element.pos);
                let delta = element.pos - *start;
                Self::apply(engine_view, *key, original, weights, delta);
                if delta != Vector2::ZERO {
                    widget_flags |= engine_view.store.record(now);
                    widget_flags.store_modified = true;
                }
                widget_flags |= engine_view
                    .document
                    .resize_autoexpand(engine_view.store, engine_view.camera);
                widget_flags.redraw = true;
                self.state = NudgeState::Idle;
                finished
            }
            (NudgeState::Pulling { key, original, .. }, PenEvent::Cancel) => {
                Self::apply(
                    engine_view,
                    *key,
                    original,
                    &NudgeWeights::default(),
                    Vector2::ZERO,
                );
                widget_flags.redraw = true;
                self.state = NudgeState::Idle;
                finished
            }
            (NudgeState::Pushing { .. } | NudgeState::Pulling { .. }, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::InProgress,
            },
        };

        (result, widget_flags)
    }

    fn cursor_radius(engine_view: &EngineView) -> f64 {
        engine_view
            .config
            .pens_config
            .tools_config
            .nudge_tool_config
            .size()
            * 0.5
            / engine_view.camera.total_zoom()
    }
}

impl DrawableOnDoc for NudgeTool {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let pos = self.pos?;
        let radius = Self::cursor_radius(engine_view)
            + Self::CURSOR_STROKE_WIDTH * 2.0 / engine_view.camera.total_zoom();
        Some(Aabb::from_half_extents(pos, Vector2::splat(radius)))
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        let Some(pos) = self.pos else {
            return Ok(());
        };
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let total_zoom = engine_view.camera.total_zoom();
        let circle = kurbo::Circle::new((pos.x, pos.y), Self::cursor_radius(engine_view));
        cx.stroke(
            circle,
            &Self::LIGHT_COLOR,
            Self::CURSOR_STROKE_WIDTH * 2.0 / total_zoom,
        );
        cx.stroke(
            circle,
            &Self::DARK_COLOR,
            Self::CURSOR_STROKE_WIDTH / total_zoom,
        );
        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

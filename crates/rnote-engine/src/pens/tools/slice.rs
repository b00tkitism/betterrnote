// Imports
use crate::engine::{EngineView, EngineViewMut};
use crate::store::HistoryEntry;
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use piet::RenderContext;
use rnote_compose::eventresult::EventPropagation;
use rnote_compose::penevent::PenProgress;
use rnote_compose::{EventResult, PenEvent, color};
use std::time::Instant;

#[derive(Debug, Clone, Default)]
enum SliceState {
    #[default]
    Idle,
    Slicing {
        /// The previous pen position.
        last: Vector2,
        /// The strokes as they were when the pen went down, to restore them when the cut is cancelled.
        before: Box<HistoryEntry>,
        /// Whether anything was cut.
        changed: bool,
    },
}

/// Cuts brush strokes: the pen sweeps a line with the width of the tool, strokes it crosses
/// are split there, and what is under the line is removed.
#[derive(Debug, Clone, Default)]
pub(super) struct SliceTool {
    state: SliceState,
    /// The latest pen position, for the cursor.
    pos: Option<Vector2>,
}

impl SliceTool {
    const CURSOR_STROKE_WIDTH: f64 = 1.5;
    const DARK_COLOR: piet::Color = color::GNOME_DARKS[3].with_a8(200);
    const LIGHT_COLOR: piet::Color = color::GNOME_BRIGHTS[1].with_a8(200);

    fn radius(engine_view: &EngineView) -> f64 {
        engine_view
            .config
            .pens_config
            .tools_config
            .slice_tool_config
            .size()
            * 0.5
            / engine_view.camera.total_zoom()
    }

    /// Cuts along the line from `from` to `to`. Returns whether anything was cut.
    fn cut(engine_view: &mut EngineViewMut, from: Vector2, to: Vector2) -> bool {
        let radius = engine_view
            .config
            .pens_config
            .tools_config
            .slice_tool_config
            .size()
            * 0.5
            / engine_view.camera.total_zoom();
        let changed_keys = engine_view.store.slice_strokes(from, to, radius);
        engine_view.store.regenerate_rendering_for_strokes(
            &changed_keys,
            engine_view.camera.viewport(),
            engine_view.camera.image_scale(),
        );
        !changed_keys.is_empty()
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
            (SliceState::Idle, PenEvent::Down { element, .. }) => {
                self.pos = Some(element.pos);
                // Nothing is cut until the pen moves.
                self.state = SliceState::Slicing {
                    last: element.pos,
                    before: Box::new(engine_view.store.create_history_entry()),
                    changed: false,
                };
                widget_flags.redraw = true;
                in_progress
            }
            (SliceState::Idle, PenEvent::Proximity { element, .. }) => {
                self.pos = Some(element.pos);
                widget_flags.redraw = true;
                EventResult {
                    handled: true,
                    propagate: EventPropagation::Proceed,
                    progress: PenProgress::Idle,
                }
            }
            (SliceState::Idle, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::Idle,
            },
            (
                SliceState::Slicing { last, changed, .. },
                event @ (PenEvent::Down { .. } | PenEvent::Up { .. }),
            ) => {
                let (pos, is_up) = match event {
                    PenEvent::Down { element, .. } => (element.pos, false),
                    PenEvent::Up { element, .. } => (element.pos, true),
                    _ => unreachable!(),
                };
                self.pos = Some(pos);
                if pos != *last {
                    if Self::cut(engine_view, *last, pos) {
                        *changed = true;
                        widget_flags.store_modified = true;
                    }
                    *last = pos;
                }
                widget_flags.redraw = true;
                if is_up {
                    if *changed {
                        widget_flags |= engine_view.store.record(now);
                        widget_flags |= engine_view
                            .document
                            .resize_autoexpand(engine_view.store, engine_view.camera);
                    }
                    self.state = SliceState::Idle;
                    finished
                } else {
                    in_progress
                }
            }
            (
                SliceState::Slicing {
                    before, changed, ..
                },
                PenEvent::Cancel,
            ) => {
                if *changed {
                    engine_view.store.restore_history_entry((**before).clone());
                    engine_view.store.regenerate_rendering_in_viewport_threaded(
                        engine_view.tasks_tx.clone(),
                        false,
                        engine_view.camera.viewport(),
                        engine_view.camera.image_scale(),
                    );
                }
                self.state = SliceState::Idle;
                widget_flags.redraw = true;
                finished
            }
            (SliceState::Slicing { .. }, _) => EventResult {
                handled: false,
                propagate: EventPropagation::Proceed,
                progress: PenProgress::InProgress,
            },
        };

        (result, widget_flags)
    }
}

impl DrawableOnDoc for SliceTool {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let pos = self.pos?;
        // The cursor is at least a few pixels large, so that a thin tool can still be seen.
        let total_zoom = engine_view.camera.total_zoom();
        let radius = Self::radius(engine_view).max(3.0 / total_zoom)
            + Self::CURSOR_STROKE_WIDTH * 2.0 / total_zoom;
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
        let circle = kurbo::Circle::new(
            (pos.x, pos.y),
            Self::radius(engine_view).max(3.0 / total_zoom),
        );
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

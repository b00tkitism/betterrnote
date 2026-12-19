// Imports
use crate::engine::{EngineView, EngineViewMut};
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::eventresult::EventPropagation;
use rnote_compose::penevent::PenProgress;
use rnote_compose::{EventResult, PenEvent};

#[derive(Debug, Clone, Copy, Default)]
enum GuideToolState {
    #[default]
    Idle,
    /// A handle of the guide is dragged.
    Handle(usize),
    /// The whole guide is dragged, the pen was last here.
    Move(Vector2),
}

/// Moves and resizes the shape guide: drag a handle to change it, drag anywhere else to move it.
#[derive(Debug, Clone, Default)]
pub(super) struct GuideTool {
    state: GuideToolState,
}

impl GuideTool {
    /// How near the pen must be to a handle to grab it, in surface coordinates.
    const HANDLE_GRAB_DIST: f64 = 16.0;

    pub(super) fn handle_event(
        &mut self,
        event: PenEvent,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();
        let result = |handled, progress| EventResult {
            handled,
            propagate: if handled {
                EventPropagation::Stop
            } else {
                EventPropagation::Proceed
            },
            progress,
        };
        let Some(guide) = engine_view.document.guide.as_mut() else {
            self.state = GuideToolState::Idle;
            return (result(false, PenProgress::Idle), widget_flags);
        };

        let event_result = match (self.state, event) {
            (GuideToolState::Idle, PenEvent::Down { element, .. }) => {
                let grab_dist = Self::HANDLE_GRAB_DIST / engine_view.camera.total_zoom();
                let handle = guide
                    .handles()
                    .into_iter()
                    .enumerate()
                    .map(|(index, handle)| (index, (handle - element.pos).length()))
                    .filter(|(_, dist)| *dist <= grab_dist)
                    .min_by(|a, b| a.1.total_cmp(&b.1));
                self.state = match handle {
                    Some((index, _)) => GuideToolState::Handle(index),
                    None => GuideToolState::Move(element.pos),
                };
                result(true, PenProgress::InProgress)
            }
            (GuideToolState::Idle, _) => result(false, PenProgress::Idle),
            (state, event @ (PenEvent::Down { .. } | PenEvent::Up { .. })) => {
                let (pos, is_up) = match event {
                    PenEvent::Down { element, .. } => (element.pos, false),
                    PenEvent::Up { element, .. } => (element.pos, true),
                    _ => unreachable!(),
                };
                match state {
                    GuideToolState::Handle(index) => guide.move_handle(index, pos),
                    GuideToolState::Move(last) => {
                        guide.translate(pos - last);
                        self.state = GuideToolState::Move(pos);
                    }
                    GuideToolState::Idle => {}
                }
                widget_flags.redraw = true;
                // The guide is part of the document.
                widget_flags.store_modified = true;
                if is_up {
                    self.state = GuideToolState::Idle;
                    result(true, PenProgress::Finished)
                } else {
                    result(true, PenProgress::InProgress)
                }
            }
            (_, PenEvent::Cancel) => {
                self.state = GuideToolState::Idle;
                result(true, PenProgress::Finished)
            }
            (_, _) => result(false, PenProgress::InProgress),
        };
        (event_result, widget_flags)
    }
}

impl DrawableOnDoc for GuideTool {
    fn bounds_on_doc(&self, _engine_view: &EngineView) -> Option<Aabb> {
        // The guide and its handles are drawn by the pen holder, for every pen.
        None
    }

    fn draw_on_doc(
        &self,
        _cx: &mut piet_cairo::CairoRenderContext,
        _engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

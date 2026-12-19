// Imports
use crate::engine::{EngineView, EngineViewMut};
use crate::{DrawableOnDoc, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use piet::RenderContext;
use rnote_compose::eventresult::EventPropagation;
use rnote_compose::penevent::PenProgress;
use rnote_compose::{Color, EventResult, PenEvent, color};

/// Picks the colour of what is under the pen: of the topmost stroke there, else of the background.
///
/// The colour is reported through [WidgetFlags::picked_color] when the pen is lifted.
#[derive(Debug, Clone, Default)]
pub(super) struct ColorPickerTool {
    /// The pen position and the colour under it.
    current: Option<(Vector2, Color)>,
    down: bool,
}

impl ColorPickerTool {
    /// The radius of the preview ring in surface coordinates.
    const RING_RADIUS: f64 = 18.0;
    const RING_WIDTH: f64 = 8.0;
    const OUTLINE_WIDTH: f64 = 1.0;
    const OUTLINE_COLOR: piet::Color = color::GNOME_DARKS[3].with_a8(200);

    pub(super) fn handle_event(
        &mut self,
        event: PenEvent,
        engine_view: &mut EngineViewMut,
    ) -> (EventResult<PenProgress>, WidgetFlags) {
        let mut widget_flags = WidgetFlags::default();
        let track = |tool: &mut Self, pos: Vector2| {
            let color = engine_view
                .store
                .color_at(pos, engine_view.camera.viewport())
                .unwrap_or(engine_view.document.config.background.color);
            tool.current = Some((pos, color));
            color
        };

        let (handled, progress) = match event {
            PenEvent::Down { element, .. } => {
                track(self, element.pos);
                self.down = true;
                (true, PenProgress::InProgress)
            }
            PenEvent::Up { element, .. } => {
                let was_down = std::mem::take(&mut self.down);
                let color = track(self, element.pos);
                if was_down {
                    widget_flags.picked_color = Some(color.into());
                }
                (true, PenProgress::Finished)
            }
            PenEvent::Proximity { element, .. } => {
                track(self, element.pos);
                self.down = false;
                (true, PenProgress::Idle)
            }
            PenEvent::Cancel => {
                self.down = false;
                self.current = None;
                (true, PenProgress::Finished)
            }
            PenEvent::KeyPressed { .. } | PenEvent::Text { .. } => {
                let progress = if self.down {
                    PenProgress::InProgress
                } else {
                    PenProgress::Idle
                };
                (false, progress)
            }
        };
        widget_flags.redraw = handled;

        (
            EventResult {
                handled,
                propagate: if self.down || progress == PenProgress::Finished {
                    EventPropagation::Stop
                } else {
                    EventPropagation::Proceed
                },
                progress,
            },
            widget_flags,
        )
    }
}

impl DrawableOnDoc for ColorPickerTool {
    fn bounds_on_doc(&self, engine_view: &EngineView) -> Option<Aabb> {
        let (pos, _) = self.current?;
        let radius = (Self::RING_RADIUS + Self::RING_WIDTH) / engine_view.camera.total_zoom();
        Some(Aabb::from_half_extents(pos, Vector2::splat(radius)))
    }

    fn draw_on_doc(
        &self,
        cx: &mut piet_cairo::CairoRenderContext,
        engine_view: &EngineView,
    ) -> anyhow::Result<()> {
        let Some((pos, color)) = self.current else {
            return Ok(());
        };
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        let total_zoom = engine_view.camera.total_zoom();
        let ring = kurbo::Circle::new((pos.x, pos.y), Self::RING_RADIUS / total_zoom);
        // A ring in the colour that would be picked, with an outline so that it is visible on any background.
        cx.stroke(
            ring,
            &Self::OUTLINE_COLOR,
            (Self::RING_WIDTH + 2.0 * Self::OUTLINE_WIDTH) / total_zoom,
        );
        cx.stroke(
            ring,
            &piet::Color::from(Color { a: 1.0, ..color }),
            Self::RING_WIDTH / total_zoom,
        );
        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

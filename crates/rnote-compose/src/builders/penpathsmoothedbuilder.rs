// Imports
use super::buildable::{Buildable, BuilderProgress};
use crate::eventresult::EventPropagation;
use crate::penpath::smoothing::{GaussianSmoothing, IncrementalGaussianSmoother};
use crate::penpath::{Element, Segment};
use crate::style::Composer;
use crate::{Constraints, EventResult, PenEvent, PenPath, Style};
use p2d::bounding_volume::Aabb;
use piet::RenderContext;
use std::time::Instant;

/// Pen path builder that applies arc-length Gaussian smoothing while drawing.
///
/// Elements are committed as soon as their smoothed position can not change anymore,
/// the not-yet-stable tail is only drawn as a preview.
#[derive(Debug, Clone)]
pub struct PenPathSmoothedBuilder {
    smoother: IncrementalGaussianSmoother,
    /// Whether the start element (which the caller already has) was skipped when emitting.
    start_skipped: bool,
}

impl PenPathSmoothedBuilder {
    /// Start a new builder.
    ///
    /// The start element is expected to be already part of the path the emitted segments get appended to.
    /// `zoom` is the camera zoom when the stroke is started, so that the smoothing strength is constant in screen space.
    pub fn start(element: Element, smoothness: f64, zoom: f64) -> Self {
        let mut smoother =
            IncrementalGaussianSmoother::new(GaussianSmoothing::new(smoothness, zoom));
        smoother.push(element);
        Self {
            smoother,
            start_skipped: false,
        }
    }

    /// The raw, unsmoothed input elements received so far.
    pub fn raw_elements(&self) -> &[Element] {
        self.smoother.raw_elements()
    }

    fn segments_from(&mut self, elements: Vec<Element>) -> Vec<Segment> {
        let mut elements = elements.into_iter();
        if !self.start_skipped && elements.next().is_some() {
            // The start element is already part of the path.
            self.start_skipped = true;
        }
        elements.map(|end| Segment::LineTo { end }).collect()
    }

    fn preview_path(&self) -> Option<PenPath> {
        PenPath::try_from_elements(self.smoother.unstable_tail())
    }
}

impl Buildable for PenPathSmoothedBuilder {
    type Emit = Segment;

    fn handle_event(
        &mut self,
        event: PenEvent,
        _now: Instant,
        _constraints: Constraints,
    ) -> EventResult<BuilderProgress<Self::Emit>> {
        let progress = match event {
            PenEvent::Down { element, .. } => {
                self.smoother.push(element);
                let stable = self.smoother.take_stable();
                let segments = self.segments_from(stable);
                if segments.is_empty() {
                    BuilderProgress::InProgress
                } else {
                    BuilderProgress::EmitContinue(segments)
                }
            }
            PenEvent::Up { element, .. } => {
                self.smoother.push(element);
                let remaining = self.smoother.take_remaining();
                BuilderProgress::Finished(self.segments_from(remaining))
            }
            PenEvent::Proximity { .. } | PenEvent::KeyPressed { .. } | PenEvent::Text { .. } => {
                BuilderProgress::InProgress
            }
            PenEvent::Cancel => {
                // Keep what was drawn so far, finished with the smoothed remaining elements.
                let remaining = self.smoother.take_remaining();
                BuilderProgress::Finished(self.segments_from(remaining))
            }
        };

        EventResult {
            handled: true,
            propagate: EventPropagation::Stop,
            progress,
        }
    }

    fn bounds(&self, style: &Style, _zoom: f64) -> Option<Aabb> {
        Some(self.preview_path()?.composed_bounds(style))
    }

    fn draw_styled(&self, cx: &mut piet_cairo::CairoRenderContext, style: &Style, _zoom: f64) {
        cx.save().unwrap();
        if let Some(pen_path) = self.preview_path() {
            pen_path.draw_composed(cx, style);
        }
        cx.restore().unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::penevent::ModifierKey;
    use p2d::math::Vector2;
    use std::collections::HashSet;

    fn down(x: f64, y: f64) -> PenEvent {
        PenEvent::Down {
            element: Element::new(Vector2::new(x, y), 0.5),
            modifier_keys: HashSet::<ModifierKey>::new(),
        }
    }

    #[test]
    fn emits_all_elements_exactly_once() {
        let start = Element::new(Vector2::new(0.0, 0.0), 0.5);
        let mut builder = PenPathSmoothedBuilder::start(start, 0.4, 1.0);
        let mut path = PenPath::new(start);
        let now = Instant::now();
        let mut emitted_while_drawing = false;
        for i in 1..400 {
            let y = if i % 2 == 0 { 0.0 } else { 2.0 };
            match builder
                .handle_event(down(i as f64, y), now, Constraints::default())
                .progress
            {
                BuilderProgress::EmitContinue(segs) => {
                    emitted_while_drawing = true;
                    path.extend(segs)
                }
                BuilderProgress::InProgress => {}
                BuilderProgress::Finished(_) => panic!("finished early"),
            }
        }
        let up = PenEvent::Up {
            element: Element::new(Vector2::new(400.0, 0.0), 0.5),
            modifier_keys: HashSet::new(),
        };
        match builder
            .handle_event(up, now, Constraints::default())
            .progress
        {
            BuilderProgress::Finished(segs) => path.extend(segs),
            _ => panic!("expected finished"),
        }
        assert!(emitted_while_drawing);
        let elements = path.into_elements();
        assert_eq!(elements.len(), builder.raw_elements().len());
        assert_eq!(elements[0], start);
        assert_eq!(elements.last().unwrap().pos, Vector2::new(400.0, 0.0));
    }
}

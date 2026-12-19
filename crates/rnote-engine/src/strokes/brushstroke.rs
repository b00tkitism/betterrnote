// Imports
use super::Content;
use super::content::GeneratedContentImages;
use crate::Drawable;
use crate::Image;
use crate::strokes::content;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use rnote_compose::Transformable;
use rnote_compose::ext::AabbExt;
use rnote_compose::penpath::smoothing::GaussianSmoothing;
use rnote_compose::penpath::{Element, Segment};
use rnote_compose::shapes::Shapeable;
use rnote_compose::style::Composer;
use rnote_compose::{PenPath, Style};
use serde::{Deserialize, Serialize};
use tracing::error;

/// The unprocessed input of a brush stroke, kept so that the processing (e.g. smoothing) can be changed later.
///
/// Invariant: `elements` has exactly as many elements as the path of the owning stroke
/// (the start element and one per segment), element `i` of the path was produced from raw element `i`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "raw_input")]
pub struct RawInput {
    /// The raw input elements.
    #[serde(rename = "elements")]
    pub elements: Vec<Element>,
    /// The smoothness that was applied to the raw elements to produce the path.
    #[serde(rename = "smoothness")]
    pub smoothness: f64,
    /// The zoom at which the smoothing was computed, so that re-smoothing reproduces the screen space strength.
    /// It is adjusted when the stroke is scaled.
    #[serde(rename = "zoom")]
    pub zoom: f64,
}

impl Default for RawInput {
    fn default() -> Self {
        Self {
            elements: vec![],
            smoothness: 0.0,
            zoom: 1.0,
        }
    }
}

impl RawInput {
    /// The smoothed elements for the given smoothness.
    pub fn smoothed(&self, smoothness: f64) -> Vec<Element> {
        GaussianSmoothing::new(smoothness, self.zoom).smooth(&self.elements)
    }

    /// A raw input containing the elements in the given range, with the same processing parameters.
    fn slice(&self, range: std::ops::Range<usize>) -> Option<Self> {
        Some(Self {
            elements: self.elements.get(range)?.to_vec(),
            smoothness: self.smoothness,
            zoom: self.zoom,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "brushstroke")]
pub struct BrushStroke {
    #[serde(rename = "path")]
    pub path: PenPath,
    #[serde(default, rename = "style")]
    pub style: Style,
    /// The raw input, if it was retained.
    ///
    /// Optional so that older documents (and strokes created from other sources) load fine,
    /// and skipped when absent so that documents without it stay byte-compatible with older versions.
    #[serde(default, rename = "raw_input", skip_serializing_if = "Option::is_none")]
    raw_input: Option<RawInput>,
    /// Whether the stroke is a mask: it then is not drawn itself, but hides what was drawn before it on its layer.
    ///
    /// Nothing is deleted by a mask. Removing the mask brings the ink back.
    #[serde(default, rename = "mask", skip_serializing_if = "std::ops::Not::not")]
    pub mask: bool,
    // since the path can have many hitboxes, we store them here and update them when the stroke geometry changes
    #[serde(skip)]
    hitboxes: Vec<Aabb>,
}

impl BrushStroke {
    /// The stroke as the shape it looks like (a line, triangle, rectangle or ellipse), if it does.
    ///
    /// The shape has the style of the stroke and its mean pressure. It has no raw input: the shape is not what was drawn.
    pub(crate) fn recognized_shape(&self) -> Option<Self> {
        let elements = std::iter::once(self.path.start)
            .chain(self.path.segments.iter().map(|s| s.end()))
            .collect::<Vec<Element>>();
        let points = elements.iter().map(|e| e.pos).collect::<Vec<Vector2>>();
        let shape = rnote_compose::penpath::recognize::recognize(&points)?;
        let pressure = elements.iter().map(|e| e.pressure).sum::<f64>() / elements.len() as f64;
        let path = PenPath::try_from_elements(
            shape
                .outline()
                .into_iter()
                .map(|pos| Element::new(pos, pressure)),
        )?;
        Some(Self::from_penpath(path, self.style.clone()))
    }

    /// Cuts away the part of the stroke that is nearer than `radius` to the line from `a` to `b`.
    ///
    /// Returns `None` when the stroke is not touched, else the pieces that remain (none, when all of it is cut away).
    pub(crate) fn slice(&self, a: Vector2, b: Vector2, radius: f64) -> Option<Vec<Self>> {
        use rnote_compose::penpath::slice::slice_path;
        self.slice_with(|path| slice_path(path, a, b, radius))
    }

    /// Cuts away the part of the stroke that is under the box, taking the width of the stroke into account.
    ///
    /// Returns the same as [Self::slice].
    pub(crate) fn slice_with_box(&self, bounds: Aabb) -> Option<Vec<Self>> {
        use rnote_compose::penpath::slice::slice_path_with_box;
        let margin = self.style.stroke_width() * 0.5;
        self.slice_with(|path| slice_path_with_box(path, bounds.mins, bounds.maxs, margin))
    }

    fn slice_with(&self, cut: impl Fn(&PenPath) -> Option<Vec<PenPath>>) -> Option<Vec<Self>> {
        let paths = cut(&self.path)?;
        // The raw input is cut the same way. It is kept when that gives a piece for every piece of the path.
        let raw_pieces: Option<Vec<RawInput>> = self.raw_input.as_ref().and_then(|raw| {
            let raw_path = PenPath::try_from_elements(raw.elements.iter().copied())?;
            let pieces = match cut(&raw_path) {
                Some(pieces) => pieces,
                None => vec![raw_path],
            };
            (pieces.len() == paths.len()).then(|| {
                pieces
                    .into_iter()
                    .map(|piece| RawInput {
                        elements: std::iter::once(piece.start)
                            .chain(piece.segments.iter().map(|s| s.end()))
                            .collect(),
                        smoothness: raw.smoothness,
                        zoom: raw.zoom,
                    })
                    .collect()
            })
        });
        let mut raw_pieces = raw_pieces.map(|pieces| pieces.into_iter());
        Some(
            paths
                .into_iter()
                .map(|path| {
                    let mut piece = Self::from_penpath(path, self.style.clone());
                    piece.raw_input = raw_pieces.as_mut().and_then(|pieces| pieces.next());
                    piece
                })
                .collect(),
        )
    }

    /// Grabs the stroke at the position on it nearest to `pos`, for nudging.
    ///
    /// Returns the distance of that position to `pos`, and the weights to pass to [`Self::nudge`].
    /// `sigma` is the reach of the falloff along the stroke, in document coordinates.
    pub(crate) fn nudge_grab(
        &self,
        pos: Vector2,
        sigma: f64,
    ) -> Option<(f64, crate::pens::tools::NudgeWeights)> {
        use rnote_compose::penpath::nudge;

        let anchors = self.path.anchors();
        let (grab, dist) = nudge::nearest_on_polyline(&anchors, pos)?;
        let path = nudge::pull_weights(&anchors, grab, sigma);
        let grabbed = anchors[(grab.floor() as usize).min(anchors.len() - 1)].lerp(
            anchors[(grab.ceil() as usize).min(anchors.len() - 1)],
            grab.fract(),
        );
        // The raw input is pulled at the place nearest to the one grabbed on the path, so that
        // smoothing the stroke again later gives the nudged shape.
        let raw = self
            .raw_input
            .as_ref()
            .and_then(|raw| {
                let points = raw.elements.iter().map(|e| e.pos).collect::<Vec<_>>();
                let (raw_grab, _) = nudge::nearest_on_polyline(&points, grabbed)?;
                Some(nudge::pull_weights(&points, raw_grab, sigma))
            })
            .unwrap_or_default();
        Some((
            dist,
            crate::pens::tools::NudgeWeights { path, raw, grabbed },
        ))
    }

    /// Moves every point of the stroke by its weight times `delta`. The geometry then needs to be updated.
    pub(crate) fn nudge(&mut self, weights: &crate::pens::tools::NudgeWeights, delta: Vector2) {
        self.path.displace_anchors(&weights.path, delta);
        if let Some(raw) = &mut self.raw_input {
            for (element, weight) in raw.elements.iter_mut().zip(&weights.raw) {
                element.pos += delta * *weight;
            }
        }
    }
}

impl Content for BrushStroke {
    fn gen_images(
        &self,
        viewport: Aabb,
        image_scale: f64,
    ) -> Result<GeneratedContentImages, anyhow::Error> {
        /// The threshold of the image size on either axis.
        /// When below it the stroke is rendered as a single image
        const IMAGES_SIZE_THRESHOLD: f64 = 1000.0;
        /// The threshold of the stroke width in relation to either bound axis.
        /// When above it the stroke is rendered as a single image
        const IMAGES_STROKE_WIDTH_BOUNDS_THRESHOLD: f64 = 0.2;

        let bounds = self.bounds();
        let partial = !viewport.contains(&bounds);
        let Some(bounds) = viewport.intersection(&bounds) else {
            return Ok(GeneratedContentImages::Partial {
                images: vec![],
                viewport,
            });
        };
        let bounds_extents = bounds.extents();

        let image_size_condition = bounds_extents[0] < IMAGES_SIZE_THRESHOLD / image_scale
            && bounds_extents[1] < IMAGES_SIZE_THRESHOLD / image_scale;

        let stroke_width_condition = self.style.stroke_width()
            > IMAGES_STROKE_WIDTH_BOUNDS_THRESHOLD * bounds_extents[0]
            || self.style.stroke_width() > IMAGES_STROKE_WIDTH_BOUNDS_THRESHOLD * bounds_extents[1];

        let stroke_opacity_condition = self.style.stroke_color().is_some_and(|color| color.a < 1.0);

        // if these conditions evaluate true the stroke is rendered as a single image
        let images = if image_size_condition || stroke_width_condition || stroke_opacity_condition {
            // generate a single image when bounds are smaller than threshold
            match &self.style {
                Style::Smooth(options) => {
                    let image = Image::gen_with_piet(
                        |piet_cx| {
                            self.path.draw_composed(piet_cx, options);
                            Ok(())
                        },
                        bounds,
                        image_scale,
                    );

                    match image {
                        Ok(image) => vec![image],
                        Err(e) => {
                            error!("Generating images for brushstroke failed , Err: {e:?}");
                            vec![]
                        }
                    }
                }
                Style::Rough(_options) => {
                    // Unsupported
                    vec![]
                }
                Style::Textured(options) => {
                    let image = Image::gen_with_piet(
                        |piet_cx| {
                            self.path.draw_composed(piet_cx, options);
                            Ok(())
                        },
                        bounds,
                        image_scale,
                    );

                    match image {
                        Ok(image) => vec![image],
                        Err(e) => {
                            error!("Generating images for brushstroke failed , Err: {e:?}");
                            vec![]
                        }
                    }
                }
                Style::Stamp(options) => {
                    let image = Image::gen_with_piet(
                        |piet_cx| {
                            self.path.draw_composed(piet_cx, options);
                            Ok(())
                        },
                        bounds,
                        image_scale,
                    );

                    match image {
                        Ok(image) => vec![image],
                        Err(e) => {
                            error!("Generating images for brushstroke failed , Err: {e:?}");
                            vec![]
                        }
                    }
                }
            }
        } else {
            match &self.style {
                Style::Smooth(options) => {
                    let mut images = Vec::with_capacity(self.path.segments.len());

                    let mut prev = self.path.start;
                    for seg in self.path.segments.iter() {
                        let seg_path = PenPath::new_w_segments(prev, [*seg]);
                        let image = Image::gen_with_piet(
                            |piet_cx| {
                                seg_path.draw_composed(piet_cx, options);
                                Ok(())
                            },
                            seg_path.composed_bounds(options),
                            image_scale,
                        );
                        match image {
                            Ok(image) => images.push(image),
                            Err(e) => {
                                error!("generating images for brushstroke failed , Err: {e:?}");
                            }
                        }

                        prev = seg.end();
                    }

                    images
                }
                Style::Rough(_) => {
                    // Unsupported
                    vec![]
                }
                Style::Textured(options) => {
                    let mut options = options.clone();
                    let mut images = Vec::with_capacity(self.path.segments.len());

                    let mut prev = self.path.start;
                    for seg in self.path.segments.iter() {
                        let seg_path = PenPath::new_w_segments(prev, [*seg]);
                        let image = Image::gen_with_piet(
                            |piet_cx| {
                                seg_path.draw_composed(piet_cx, &options);
                                Ok(())
                            },
                            seg_path.composed_bounds(&options),
                            image_scale,
                        );
                        match image {
                            Ok(image) => images.push(image),
                            Err(e) => {
                                error!("generating images for brushstroke failed , Err: {e:?}");
                            }
                        }

                        options.advance_seed();

                        prev = seg.end();
                    }

                    images
                }
                Style::Stamp(options) => {
                    let mut images = Vec::with_capacity(self.path.segments.len());

                    // The length of the path before the segment: the stamps continue where the last segment ended.
                    let mut offset = 0.0;
                    let mut prev = self.path.start;
                    for seg in self.path.segments.iter() {
                        let seg_path = PenPath::new_w_segments(prev, [*seg]);
                        let image = Image::gen_with_piet(
                            |piet_cx| {
                                seg_path.draw_stamped_part(piet_cx, options, offset);
                                Ok(())
                            },
                            seg_path.composed_bounds(options),
                            image_scale,
                        );
                        match image {
                            Ok(image) => images.push(image),
                            Err(e) => {
                                error!("generating images for brushstroke failed , Err: {e:?}");
                            }
                        }

                        offset += rnote_compose::style::stamp::followed_length(prev, &[*seg]);
                        prev = seg.end();
                    }

                    images
                }
            }
        };

        if partial {
            Ok(GeneratedContentImages::Partial { images, viewport })
        } else {
            Ok(GeneratedContentImages::Full(images))
        }
    }

    fn draw_highlight(
        &self,
        cx: &mut impl piet::RenderContext,
        total_zoom: f64,
    ) -> anyhow::Result<()> {
        const PATH_HIGHLIGHT_MIN_STROKE_WIDTH: f64 = 5.0;
        const DRAW_BOUNDS_THRESHOLD_AREA: f64 = 10_u32.pow(2) as f64;

        let bounds = self.bounds();

        if bounds.scale(total_zoom).volume() < DRAW_BOUNDS_THRESHOLD_AREA {
            cx.fill(bounds.to_kurbo_rect(), &content::CONTENT_HIGHLIGHT_COLOR);
        } else {
            cx.stroke_styled(
                self.outline_path(),
                &content::CONTENT_HIGHLIGHT_COLOR,
                (PATH_HIGHLIGHT_MIN_STROKE_WIDTH / total_zoom)
                    .max(self.style.stroke_width() + 3.0 / total_zoom),
                &piet::StrokeStyle::new()
                    .line_join(piet::LineJoin::Round)
                    .line_cap(piet::LineCap::Round),
            );
        }
        Ok(())
    }

    fn update_geometry(&mut self) {
        self.hitboxes = self.gen_hitboxes_int();
    }
}

impl Drawable for BrushStroke {
    fn draw(&self, cx: &mut impl piet::RenderContext, _image_scale: f64) -> anyhow::Result<()> {
        cx.save().map_err(|e| anyhow::anyhow!("{e:?}"))?;

        match &self.style {
            Style::Smooth(options) => self.path.draw_composed(cx, options),
            Style::Rough(_) => {
                // Rough style currently unsupported for pen paths
                unimplemented!()
            }
            Style::Textured(options) => self.path.draw_composed(cx, options),
            Style::Stamp(options) => self.path.draw_composed(cx, options),
        };

        cx.restore().map_err(|e| anyhow::anyhow!("{e:?}"))?;
        Ok(())
    }
}

impl Shapeable for BrushStroke {
    fn bounds(&self) -> Aabb {
        match &self.style {
            Style::Smooth(options) => self.path.composed_bounds(options),
            Style::Rough(_options) => unimplemented!(),
            Style::Textured(options) => self.path.composed_bounds(options),
            Style::Stamp(options) => self.path.composed_bounds(options),
        }
    }

    fn hitboxes(&self) -> Vec<Aabb> {
        self.hitboxes.clone()
    }

    fn outline_path(&self) -> kurbo::BezPath {
        self.path.outline_path()
    }
}

impl Transformable for BrushStroke {
    fn translate(&mut self, offset: Vector2) {
        self.path.translate(offset);
        if let Some(raw) = &mut self.raw_input {
            raw.elements.iter_mut().for_each(|e| e.translate(offset));
        }
    }
    fn rotate(&mut self, angle: f64, center: Vector2) {
        self.path.rotate(angle, center);
        if let Some(raw) = &mut self.raw_input {
            raw.elements
                .iter_mut()
                .for_each(|e| e.rotate(angle, center));
        }
    }
    fn scale(&mut self, scale: Vector2) {
        self.path.scale(scale);
        if let Some(raw) = &mut self.raw_input {
            raw.elements.iter_mut().for_each(|e| e.scale(scale));
            // The smoothing strength scales with the stroke, which is equivalent to a smaller zoom.
            let scale_scalar = (scale[0] * scale[1]).abs().sqrt();
            if scale_scalar > 0.0 && scale_scalar.is_finite() {
                raw.zoom /= scale_scalar;
            }
        }
        // Using the geometric mean behaves the best when scaling non-uniformly.
        // The absolute value, because mirroring is a negative scale.
        let scale_scalar = (scale[0] * scale[1]).abs().sqrt();
        self.style
            .set_stroke_width(self.style.stroke_width() * scale_scalar);
    }
}

impl BrushStroke {
    pub fn new(start: Element, style: Style) -> Self {
        let path = PenPath::new(start);

        Self::from_penpath(path, style)
    }

    /// Construct from the given pen path and style.
    pub fn from_penpath(path: PenPath, style: Style) -> Self {
        let mut new_brushstroke = Self {
            path,
            style,
            raw_input: None,
            mask: false,
            hitboxes: vec![],
        };
        new_brushstroke.update_geometry();

        new_brushstroke
    }

    pub fn push_segment(&mut self, segment: Segment) {
        self.path.segments.push(segment);
    }

    pub fn extend_w_segments(&mut self, segments: impl IntoIterator<Item = Segment>) {
        self.path.extend(segments);
    }

    /// Replace the current path with the given new one. the new path must not be empty.
    ///
    /// The raw input is dropped, because it does not correspond to the new path anymore.
    pub fn replace_path(&mut self, path: PenPath) {
        self.path = path;
        self.raw_input = None;
        self.update_geometry();
    }

    /// The number of elements of the path (the start element and the end of every segment).
    pub fn n_path_elements(&self) -> usize {
        self.path.segments.len() + 1
    }

    /// The retained raw input, if any.
    pub fn raw_input(&self) -> Option<&RawInput> {
        self.raw_input.as_ref()
    }

    /// Set the raw input that produced the current path.
    ///
    /// Returns an error and leaves the stroke unchanged when the number of raw elements does not match the path.
    pub fn set_raw_input(&mut self, raw_input: RawInput) -> anyhow::Result<()> {
        if raw_input.elements.len() != self.n_path_elements() {
            return Err(anyhow::anyhow!(
                "raw input element count {} does not match path element count {}",
                raw_input.elements.len(),
                self.n_path_elements()
            ));
        }
        self.raw_input = Some(raw_input);
        Ok(())
    }

    /// A new stroke with only the path elements in `range` (indices into the path elements),
    /// together with the matching part of the raw input.
    ///
    /// Returns `None` when the range contains fewer than two elements or is out of bounds.
    pub fn sub_stroke(&self, range: std::ops::Range<usize>) -> Option<Self> {
        if range.end > self.n_path_elements() || range.len() < 2 {
            return None;
        }
        let start = if range.start == 0 {
            self.path.start
        } else {
            self.path.segments[range.start - 1].end()
        };
        let segments = self.path.segments[range.start..range.end - 1]
            .iter()
            .copied();
        let mut sub =
            Self::from_penpath(PenPath::new_w_segments(start, segments), self.style.clone());
        if let Some(raw) = self
            .raw_input
            .as_ref()
            .filter(|raw| raw.elements.len() == self.n_path_elements())
        {
            sub.raw_input = raw.slice(range);
        }
        Some(sub)
    }

    /// Regenerate the path from the raw input with a new smoothness.
    ///
    /// Returns false (and leaves the stroke unchanged) if no raw input was retained.
    pub fn resmooth(&mut self, smoothness: f64) -> bool {
        let Some(raw) = self.raw_input.as_mut() else {
            return false;
        };
        let Some(path) = PenPath::try_from_elements(raw.smoothed(smoothness)) else {
            return false;
        };
        raw.smoothness = GaussianSmoothing::new(smoothness, raw.zoom).smoothness();
        self.path = path;
        self.update_geometry();
        true
    }

    // internal method generating the current hitboxes.
    fn gen_hitboxes_int(&self) -> Vec<Aabb> {
        let stroke_width = self.style.stroke_width();

        self.path
            .hitboxes()
            .into_iter()
            .map(|hb| hb.loosened(stroke_width * 0.5))
            .collect()
    }

    pub fn gen_image_for_last_segments(
        &self,
        n_last_segments: usize,
        image_scale: f64,
    ) -> Result<Option<Image>, anyhow::Error> {
        let image = match &self.style {
            Style::Smooth(options) => {
                let path_len = self.path.segments.len();

                let start_el = self
                    .path
                    .segments
                    .get(path_len.saturating_sub(n_last_segments).saturating_sub(1))
                    .map(|s| s.end())
                    .unwrap_or(self.path.start);

                let range_path = PenPath::new_w_segments(
                    start_el,
                    self.path.segments[path_len.saturating_sub(n_last_segments)..]
                        .iter()
                        .copied(),
                );

                // The length of the path before this part, for a tapered start. Only the beginning matters.
                let mut offset = 0.0;
                if options.taper_start > 0.0 {
                    let mut prev = self.path.start.pos;
                    for segment in &self.path.segments[..path_len.saturating_sub(n_last_segments)] {
                        offset += (segment.end().pos - prev).length();
                        prev = segment.end().pos;
                        if offset >= options.taper_start {
                            break;
                        }
                    }
                }

                let image = Image::gen_with_piet(
                    |piet_cx| {
                        // The stroke is still being drawn: it has no end yet.
                        range_path.draw_composed_part(piet_cx, options, offset, false);
                        Ok(())
                    },
                    range_path.composed_bounds(options),
                    image_scale,
                )?;

                Some(image)
            }
            Style::Rough(_) => None,
            Style::Textured(options) => {
                let mut options = options.clone();
                let path_len = self.path.segments.len();

                (0..path_len.saturating_sub(n_last_segments)).for_each(|_| {
                    options.advance_seed();
                });

                let start_el = self
                    .path
                    .segments
                    .get(path_len.saturating_sub(n_last_segments).saturating_sub(1))
                    .map(|s| s.end())
                    .unwrap_or(self.path.start);

                let range_path = PenPath::new_w_segments(
                    start_el,
                    self.path.segments[path_len.saturating_sub(n_last_segments)..]
                        .iter()
                        .copied(),
                );

                let image = Image::gen_with_piet(
                    |piet_cx| {
                        range_path.draw_composed(piet_cx, &options);
                        Ok(())
                    },
                    range_path.composed_bounds(&options),
                    image_scale,
                )?;

                Some(image)
            }
            Style::Stamp(options) => {
                let first = self.path.segments.len().saturating_sub(n_last_segments);
                let start_el = first
                    .checked_sub(1)
                    .and_then(|i| self.path.segments.get(i))
                    .map(|s| s.end())
                    .unwrap_or(self.path.start);
                let range_path =
                    PenPath::new_w_segments(start_el, self.path.segments[first..].iter().copied());
                // The stamps continue where the part before ended.
                let offset = rnote_compose::style::stamp::followed_length(
                    self.path.start,
                    &self.path.segments[..first],
                );

                let image = Image::gen_with_piet(
                    |piet_cx| {
                        range_path.draw_stamped_part(piet_cx, options, offset);
                        Ok(())
                    },
                    range_path.composed_bounds(options),
                    image_scale,
                )?;

                Some(image)
            }
        };

        Ok(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;
    use rnote_compose::style::smooth::SmoothOptions;

    fn zigzag(n: usize) -> Vec<Element> {
        (0..n)
            .map(|i| {
                Element::new(
                    Vector2::new(i as f64 * 2.0, if i % 2 == 0 { 0.0 } else { 3.0 }),
                    0.5,
                )
            })
            .collect()
    }

    fn stroke_with_raw(n: usize, smoothness: f64) -> BrushStroke {
        let raw = RawInput {
            elements: zigzag(n),
            smoothness,
            zoom: 1.0,
        };
        let path = PenPath::try_from_elements(raw.smoothed(smoothness)).unwrap();
        let mut stroke = BrushStroke::from_penpath(path, Style::Smooth(SmoothOptions::default()));
        stroke.set_raw_input(raw).unwrap();
        stroke
    }

    #[test]
    fn set_raw_input_validates_count() {
        let mut stroke = BrushStroke::from_penpath(
            PenPath::try_from_elements(zigzag(10)).unwrap(),
            Style::default(),
        );
        let raw = RawInput {
            elements: zigzag(9),
            ..Default::default()
        };
        assert!(stroke.set_raw_input(raw).is_err());
        assert!(stroke.raw_input().is_none());
    }

    #[test]
    fn serde_round_trip_keeps_raw_input() {
        let stroke = stroke_with_raw(30, 0.4);
        let json = serde_json::to_string(&stroke).unwrap();
        let loaded: BrushStroke = serde_json::from_str(&json).unwrap();
        let (a, b) = (stroke.raw_input().unwrap(), loaded.raw_input().unwrap());
        assert_eq!(a.elements.len(), b.elements.len());
        assert_relative_eq!(a.smoothness, b.smoothness);
        assert_relative_eq!(a.zoom, b.zoom);
        for (a, b) in a.elements.iter().zip(&b.elements) {
            // Element positions are serialized with three decimal places.
            assert_relative_eq!(a.pos, b.pos, epsilon = 1e-3);
        }
    }

    #[test]
    fn strokes_without_raw_input_serialize_as_before() {
        let stroke = BrushStroke::from_penpath(
            PenPath::try_from_elements(zigzag(5)).unwrap(),
            Style::default(),
        );
        let json = serde_json::to_value(&stroke).unwrap();
        assert!(json.get("raw_input").is_none());
        // And documents written before the field existed load fine.
        let loaded: BrushStroke = serde_json::from_value(json).unwrap();
        assert!(loaded.raw_input().is_none());
    }

    #[test]
    fn transforms_apply_to_raw_input() {
        let mut stroke = stroke_with_raw(50, 0.4);
        stroke.translate(Vector2::new(10.0, -5.0));
        stroke.rotate(0.3, Vector2::new(1.0, 2.0));
        stroke.scale(Vector2::new(2.0, 2.0));
        let raw = stroke.raw_input().unwrap().clone();
        assert_relative_eq!(raw.zoom, 0.5);
        // Re-smoothing with the same smoothness reproduces the transformed path.
        let before = stroke.path.clone().into_elements();
        assert!(stroke.resmooth(0.4));
        let after = stroke.path.clone().into_elements();
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(&after) {
            assert_relative_eq!(a.pos, b.pos, epsilon = 1e-6);
        }
    }

    #[test]
    fn resmooth_changes_path_and_keeps_raw() {
        let mut stroke = stroke_with_raw(100, 0.0);
        let raw_before = stroke.raw_input().unwrap().clone();
        assert!(stroke.resmooth(0.6));
        assert_relative_eq!(stroke.raw_input().unwrap().smoothness, 0.6);
        assert_eq!(stroke.raw_input().unwrap().elements, raw_before.elements);
        assert_ne!(stroke.path.clone().into_elements(), raw_before.elements);
        // Back to zero reproduces the raw input.
        assert!(stroke.resmooth(0.0));
        assert_eq!(stroke.path.clone().into_elements(), raw_before.elements);
    }

    #[test]
    fn resmooth_without_raw_input_is_noop() {
        let mut stroke = BrushStroke::from_penpath(
            PenPath::try_from_elements(zigzag(5)).unwrap(),
            Style::default(),
        );
        assert!(!stroke.resmooth(0.5));
    }

    #[test]
    fn sub_stroke_slices_raw_input() {
        let stroke = stroke_with_raw(20, 0.3);
        let sub = stroke.sub_stroke(5..12).unwrap();
        let elements = stroke.path.clone().into_elements();
        assert_eq!(sub.path.clone().into_elements(), elements[5..12].to_vec());
        assert_eq!(
            sub.raw_input().unwrap().elements,
            stroke.raw_input().unwrap().elements[5..12].to_vec()
        );
        assert!(stroke.sub_stroke(5..6).is_none());
        assert!(stroke.sub_stroke(15..21).is_none());
    }

    #[test]
    fn replace_path_drops_raw_input() {
        let mut stroke = stroke_with_raw(20, 0.3);
        stroke.replace_path(PenPath::try_from_elements(zigzag(4)).unwrap());
        assert!(stroke.raw_input().is_none());
    }
}

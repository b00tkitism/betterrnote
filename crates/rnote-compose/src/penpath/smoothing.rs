//! Arc-length Gaussian stroke smoothing.
//!
//! The behaviour follows the stroke smoothing of the reference application (see `FEATURE_PARITY.md`, `SMOOTH-001`):
//!
//! - The smoothness `s` in `[0, 1)` maps to a Gaussian standard deviation in *screen space*:
//!   `sigma = (1 / (1 - s) - 1) * 30px`, converted to document units by dividing through the zoom.
//!   Because the deviation grows hyperbolically, `s -> 1` approaches a straight line between the stroke endpoints.
//! - The input polyline is sampled at uniform arc-length spacing `d = min(5px, sigma)`.
//! - Every input element is replaced by the Gaussian-weighted average (position and pressure) of the samples
//!   within `±3 sigma` of its own arc length.
//!   Samples that fall before the start or after the end are clamped onto the endpoints.
//! - The first and the last element of a (finished) stroke are kept unmodified, so the stroke keeps its extent.
//! - Elements more than `3 sigma` (arc length) away from the current end of an in-progress stroke can not change anymore
//!   when more input arrives. They are "stable" and can be committed while drawing, which keeps the latency low.
//!
//! The original input is never modified, so the smoothing can be recomputed with different parameters later.

// Imports
use super::Element;
use p2d::math::Vector2;

/// Smoothing values at or below this threshold disable smoothing entirely.
const SMOOTHNESS_EPSILON: f64 = 1e-3;
/// The maximum effective smoothness. Values closer to 1.0 would produce numerically unbounded deviations.
pub const SMOOTHNESS_MAX: f64 = 0.995;
/// Screen space pixels of standard deviation per unit of `1 / (1 - s) - 1`.
const SIGMA_SCREEN_PX_FACTOR: f64 = 30.0;
/// Maximum screen space distance between two arc-length samples.
const SAMPLE_DISTANCE_SCREEN_PX: f64 = 5.0;
/// Standard deviation below which smoothing is a no-op (in screen pixels).
const SIGMA_MIN_SCREEN_PX: f64 = 1e-3;
/// The Gaussian kernel is truncated after this many standard deviations.
const KERNEL_EXTENT_SIGMAS: f64 = 3.0;

/// Parameters of the Gaussian stroke smoother.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GaussianSmoothing {
    /// Smoothness in range [0.0, 1.0). Clamped to [0.0, SMOOTHNESS_MAX].
    smoothness: f64,
    /// The zoom (screen pixels per document unit) that the smoothing should be computed for.
    zoom: f64,
}

impl GaussianSmoothing {
    /// New smoothing parameters.
    ///
    /// `smoothness` is clamped to `[0.0, SMOOTHNESS_MAX]`, a non-finite or non-positive zoom falls back to 1.0.
    pub fn new(smoothness: f64, zoom: f64) -> Self {
        let smoothness = if smoothness.is_finite() {
            smoothness.clamp(0.0, SMOOTHNESS_MAX)
        } else {
            0.0
        };
        let zoom = if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        };
        Self { smoothness, zoom }
    }

    /// The clamped smoothness.
    pub fn smoothness(&self) -> f64 {
        self.smoothness
    }

    /// The standard deviation of the Gaussian kernel, in document coordinates.
    pub fn sigma(&self) -> f64 {
        (1.0 / (1.0 - self.smoothness) - 1.0) * SIGMA_SCREEN_PX_FACTOR / self.zoom
    }

    /// The arc-length distance between two samples, in document coordinates.
    pub fn sample_distance(&self) -> f64 {
        (SAMPLE_DISTANCE_SCREEN_PX / self.zoom).min(self.sigma())
    }

    /// Whether smoothing has any effect with the current parameters.
    pub fn is_active(&self) -> bool {
        self.smoothness > SMOOTHNESS_EPSILON && self.sigma() * self.zoom >= SIGMA_MIN_SCREEN_PX
    }

    /// Number of samples on each side of an element that contribute to its smoothed result.
    fn kernel_half_samples(&self) -> i64 {
        (self.sigma() * KERNEL_EXTENT_SIGMAS / self.sample_distance()).ceil() as i64
    }

    /// The arc-length radius around an element that influences its smoothed result.
    pub fn kernel_radius(&self) -> f64 {
        self.kernel_half_samples() as f64 * self.sample_distance()
    }

    /// Smooth a complete stroke in one go.
    pub fn smooth(&self, elements: &[Element]) -> Vec<Element> {
        let arc = ArcLengths::new(elements);
        let last = elements.len().saturating_sub(1);
        (0..elements.len())
            .map(|i| {
                if i == last {
                    elements[i]
                } else {
                    self.smooth_element(elements, &arc, i)
                }
            })
            .collect()
    }

    /// The smoothed element at index `i`, given the precomputed arc lengths of `elements`.
    ///
    /// The first element is never modified. The last element is only kept by the callers once the stroke is finished,
    /// because while drawing it is not yet known which element will be the last one.
    fn smooth_element(&self, elements: &[Element], arc: &ArcLengths, i: usize) -> Element {
        if i == 0 || !self.is_active() || elements.len() <= 2 {
            return elements[i];
        }
        let sigma = self.sigma();
        let d = self.sample_distance();
        let n = self.kernel_half_samples();
        let center = arc.lengths[i];
        let inv_two_sigma_sq = 1.0 / (2.0 * sigma * sigma);

        let mut total_weight = 0.0;
        let mut pos_sum = Vector2::ZERO;
        let mut pressure_sum = 0.0;
        for k in -n..=n {
            let offset = k as f64 * d;
            let weight = (-(offset * offset) * inv_two_sigma_sq).exp();
            // Samples outside the stroke are clamped onto its endpoints.
            let sample = arc.sample(elements, center + offset);
            total_weight += weight;
            pos_sum += sample.pos * weight;
            pressure_sum += sample.pressure * weight;
        }
        if total_weight <= 0.0 || !total_weight.is_finite() {
            return elements[i];
        }
        // Tilt and time belong to the input sample, they are kept as recorded.
        Element::new(pos_sum / total_weight, pressure_sum / total_weight)
            .with_sample_data_of(&elements[i])
    }
}

/// Cumulative arc lengths of a sequence of elements.
#[derive(Debug, Clone, Default)]
struct ArcLengths {
    lengths: Vec<f64>,
}

impl ArcLengths {
    fn new(elements: &[Element]) -> Self {
        let mut arc = Self {
            lengths: Vec::with_capacity(elements.len()),
        };
        arc.extend(elements);
        arc
    }

    /// Extend the arc lengths up to the length of `elements`.
    fn extend(&mut self, elements: &[Element]) {
        for i in self.lengths.len()..elements.len() {
            let length = if i == 0 {
                0.0
            } else {
                self.lengths[i - 1] + (elements[i].pos - elements[i - 1].pos).length()
            };
            self.lengths.push(length);
        }
    }

    fn total(&self) -> f64 {
        self.lengths.last().copied().unwrap_or(0.0)
    }

    /// Linearly interpolates the polyline at arc length `s`, clamped to the endpoints.
    fn sample(&self, elements: &[Element], s: f64) -> Element {
        let last = elements.len() - 1;
        if s <= 0.0 {
            return elements[0];
        }
        if s >= self.lengths[last] {
            return elements[last];
        }
        // First index with a cumulative length > s. Always in 1..=last due to the checks above.
        let upper = self.lengths.partition_point(|&l| l <= s).clamp(1, last);
        let lower = upper - 1;
        let seg_len = self.lengths[upper] - self.lengths[lower];
        if seg_len <= f64::EPSILON {
            return elements[upper];
        }
        let t = (s - self.lengths[lower]) / seg_len;
        let (a, b) = (elements[lower], elements[upper]);
        Element::new(
            a.pos + (b.pos - a.pos) * t,
            a.pressure + (b.pressure - a.pressure) * t,
        )
    }
}

/// Incrementally smooths a stroke while it is being drawn.
///
/// Raw elements are pushed as they arrive. Elements whose smoothed result can not change anymore are reported
/// through [`IncrementalGaussianSmoother::take_stable`], the remaining tail can be previewed with
/// [`IncrementalGaussianSmoother::unstable_tail`].
#[derive(Debug, Clone)]
pub struct IncrementalGaussianSmoother {
    params: GaussianSmoothing,
    raw: Vec<Element>,
    arc: ArcLengths,
    /// Number of smoothed elements that were already taken as stable.
    n_taken: usize,
}

impl IncrementalGaussianSmoother {
    /// A new incremental smoother.
    pub fn new(params: GaussianSmoothing) -> Self {
        Self {
            params,
            raw: Vec::new(),
            arc: ArcLengths::default(),
            n_taken: 0,
        }
    }

    /// The smoothing parameters.
    pub fn params(&self) -> GaussianSmoothing {
        self.params
    }

    /// The raw, unmodified input elements.
    pub fn raw_elements(&self) -> &[Element] {
        &self.raw
    }

    /// Push a new raw input element.
    pub fn push(&mut self, element: Element) {
        // Consecutive duplicates do not add any information but would produce zero-length segments.
        // They are dropped (instead of e.g. updating the pressure), because modifying already pushed elements
        // could change results that were already reported as stable.
        if let Some(last) = self.raw.last()
            && last.pos == element.pos
        {
            return;
        }
        self.raw.push(element);
        self.arc.extend(&self.raw);
    }

    /// Number of leading elements whose smoothed result is final.
    fn n_stable(&self) -> usize {
        if self.raw.is_empty() {
            return 0;
        }
        if !self.params.is_active() {
            return self.raw.len();
        }
        let stable_until = self.arc.total() - self.params.kernel_radius();
        // Elements strictly before `stable_until` are not influenced by the clamped end anymore.
        self.arc.lengths.partition_point(|&l| l < stable_until)
    }

    /// Takes the smoothed elements that became stable since the last call.
    pub fn take_stable(&mut self) -> Vec<Element> {
        let n_stable = self.n_stable();
        let stable = (self.n_taken..n_stable)
            .map(|i| self.params.smooth_element(&self.raw, &self.arc, i))
            .collect();
        self.n_taken = self.n_taken.max(n_stable);
        stable
    }

    /// Takes all remaining smoothed elements, treating the stroke as finished.
    pub fn take_remaining(&mut self) -> Vec<Element> {
        let last = self.raw.len().saturating_sub(1);
        let remaining = (self.n_taken..self.raw.len())
            .map(|i| {
                if i == last {
                    self.raw[i]
                } else {
                    self.params.smooth_element(&self.raw, &self.arc, i)
                }
            })
            .collect();
        self.n_taken = self.raw.len();
        remaining
    }

    /// The current smoothed result of the elements that are not yet stable, including the last taken element
    /// (if any) so a preview connects to the committed part.
    ///
    /// The tail ends at the current raw input position, like the finished stroke will.
    pub fn unstable_tail(&self) -> Vec<Element> {
        let start = self.n_taken.saturating_sub(1);
        let last = self.raw.len().saturating_sub(1);
        (start..self.raw.len())
            .map(|i| {
                if i == last {
                    self.raw[i]
                } else {
                    self.params.smooth_element(&self.raw, &self.arc, i)
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    fn el(x: f64, y: f64) -> Element {
        Element::new(Vector2::new(x, y), 0.5)
    }

    fn zigzag(n: usize) -> Vec<Element> {
        (0..n)
            .map(|i| el(i as f64 * 2.0, if i % 2 == 0 { 0.0 } else { 3.0 }))
            .collect()
    }

    #[test]
    fn parameters_match_reference_formula() {
        let p = GaussianSmoothing::new(0.5, 1.0);
        assert_relative_eq!(p.sigma(), 30.0);
        assert_relative_eq!(p.sample_distance(), 5.0);

        // Zoom converts screen space into document space.
        let p = GaussianSmoothing::new(0.5, 2.0);
        assert_relative_eq!(p.sigma(), 15.0);
        assert_relative_eq!(p.sample_distance(), 2.5);

        // Small sigmas limit the sample distance.
        let p = GaussianSmoothing::new(0.05, 1.0);
        assert_relative_eq!(p.sample_distance(), p.sigma());
    }

    #[test]
    fn invalid_parameters_are_sanitized() {
        let p = GaussianSmoothing::new(f64::NAN, -3.0);
        assert_eq!(p.smoothness(), 0.0);
        assert!(!p.is_active());
        let p = GaussianSmoothing::new(2.0, f64::INFINITY);
        assert_eq!(p.smoothness(), SMOOTHNESS_MAX);
        assert!(p.sigma().is_finite());
    }

    #[test]
    fn zero_smoothness_is_identity() {
        let input = zigzag(20);
        let out = GaussianSmoothing::new(0.0, 1.0).smooth(&input);
        assert_eq!(input, out);
    }

    #[test]
    fn preserves_element_count_and_endpoints() {
        let input = zigzag(50);
        let out = GaussianSmoothing::new(0.6, 1.0).smooth(&input);
        assert_eq!(out.len(), input.len());
        assert_eq!(out[0], input[0]);
        assert_eq!(out[49], input[49]);
        // Interior elements are modified.
        assert_ne!(out[25], input[25]);
    }

    #[test]
    fn reduces_jitter() {
        let input = zigzag(200);
        let out = GaussianSmoothing::new(0.3, 1.0).smooth(&input);
        let amplitude = |els: &[Element]| {
            els[50..150]
                .iter()
                .map(|e| (e.pos.y - 1.5).abs())
                .fold(0.0, f64::max)
        };
        assert!(amplitude(&out) < amplitude(&input) * 0.2);
    }

    #[test]
    fn straight_lines_stay_straight() {
        let input: Vec<Element> = (0..100).map(|i| el(i as f64, i as f64 * 0.5)).collect();
        let out = GaussianSmoothing::new(0.8, 1.0).smooth(&input);
        for e in out {
            assert_relative_eq!(e.pos.y, e.pos.x * 0.5, epsilon = 1e-9);
        }
    }

    #[test]
    fn max_smoothness_approaches_line_between_endpoints() {
        // An arc - with maximum smoothing it should collapse close to the chord.
        let input: Vec<Element> = (0..=100)
            .map(|i| {
                let a = std::f64::consts::PI * i as f64 / 100.0;
                el(100.0 * a.cos(), 30.0 * a.sin())
            })
            .collect();
        let out = GaussianSmoothing::new(1.0, 1.0).smooth(&input);
        let max_dev = out.iter().map(|e| e.pos.y.abs()).fold(0.0, f64::max);
        assert_eq!(out[0], input[0]);
        assert_eq!(out[100], input[100]);
        assert!(max_dev < 2.0, "max deviation from chord: {max_dev}");
    }

    #[test]
    fn smoothing_is_zoom_invariant_in_screen_space() {
        let input = zigzag(100);
        let scaled: Vec<Element> = input
            .iter()
            .map(|e| Element::new(e.pos * 0.5, e.pressure))
            .collect();
        let a = GaussianSmoothing::new(0.4, 1.0).smooth(&input);
        let b = GaussianSmoothing::new(0.4, 2.0).smooth(&scaled);
        for (a, b) in a.iter().zip(b.iter()) {
            assert_relative_eq!(a.pos * 0.5, b.pos, epsilon = 1e-9);
        }
    }

    #[test]
    fn pressure_is_smoothed() {
        let input: Vec<Element> = (0..100)
            .map(|i| {
                Element::new(
                    Vector2::new(i as f64, 0.0),
                    if i % 2 == 0 { 0.2 } else { 0.8 },
                )
            })
            .collect();
        let out = GaussianSmoothing::new(0.3, 1.0).smooth(&input);
        for e in &out[20..80] {
            assert_relative_eq!(e.pressure, 0.5, epsilon = 0.05);
        }
    }

    #[test]
    fn degenerate_inputs() {
        let p = GaussianSmoothing::new(0.5, 1.0);
        assert!(p.smooth(&[]).is_empty());
        assert_eq!(p.smooth(&[el(1.0, 1.0)]), vec![el(1.0, 1.0)]);
        // All elements at the same position (zero length stroke).
        let same = vec![el(3.0, 3.0); 5];
        for e in p.smooth(&same) {
            assert_relative_eq!(e.pos, Vector2::new(3.0, 3.0), epsilon = 1e-9);
        }
    }

    #[test]
    fn incremental_matches_batch() {
        let input = zigzag(300);
        let params = GaussianSmoothing::new(0.4, 1.0);
        let batch = params.smooth(&input);

        let mut inc = IncrementalGaussianSmoother::new(params);
        let mut out = Vec::new();
        let mut saw_stable_while_drawing = false;
        for e in &input {
            inc.push(*e);
            let stable = inc.take_stable();
            saw_stable_while_drawing |= !stable.is_empty();
            out.extend(stable);
        }
        assert!(saw_stable_while_drawing);
        out.extend(inc.take_remaining());
        assert_eq!(out.len(), batch.len());
        for (a, b) in out.iter().zip(batch.iter()) {
            assert_relative_eq!(a.pos, b.pos, epsilon = 1e-9);
            assert_relative_eq!(a.pressure, b.pressure, epsilon = 1e-9);
        }
    }

    #[test]
    fn incremental_tail_connects_to_committed_part() {
        let params = GaussianSmoothing::new(0.4, 1.0);
        let mut inc = IncrementalGaussianSmoother::new(params);
        let mut last_taken = None;
        for e in zigzag(200) {
            inc.push(e);
            if let Some(l) = inc.take_stable().last() {
                last_taken = Some(*l);
            }
        }
        let tail = inc.unstable_tail();
        assert_eq!(tail.first().copied(), last_taken);
    }

    #[test]
    fn incremental_skips_duplicates() {
        let mut inc = IncrementalGaussianSmoother::new(GaussianSmoothing::new(0.5, 1.0));
        inc.push(el(0.0, 0.0));
        inc.push(el(0.0, 0.0));
        inc.push(Element::new(Vector2::new(0.0, 0.0), 0.9));
        assert_eq!(inc.raw_elements().len(), 1);
        assert_eq!(inc.raw_elements()[0].pressure, 0.5);
    }
}

//! The stamp style: a pen path drawn as a row of stamps, for natural looking brushes (pencil, charcoal, airbrush).
//!
//! The stamps sit at fixed steps along the path. Everything that is random about a stamp is derived from the seed
//! and the index of the stamp, so that a path looks the same however it is drawn: whole, or part by part while
//! it is being drawn.

// Imports
use super::Composer;
use crate::penpath::{Element, Segment};
use crate::shapes::{Line, Shapeable};
use crate::{Color, PenPath};
use kurbo::Shape;
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use serde::{Deserialize, Serialize};

/// The shape of a single stamp.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    num_derive::FromPrimitive,
    num_derive::ToPrimitive,
)]
#[serde(rename = "stamp_tip")]
pub enum StampTip {
    /// Grains spread over the area of the stamp.
    #[default]
    #[serde(rename = "grain")]
    Grain = 0,
    /// A round stamp that fades out towards its edge.
    #[serde(rename = "soft")]
    Soft,
}

/// A set of values for the stamp style.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    num_derive::FromPrimitive,
    num_derive::ToPrimitive,
)]
#[serde(rename = "stamp_preset")]
pub enum StampPreset {
    /// A fine, grainy line that gets darker with pressure.
    #[default]
    #[serde(rename = "pencil")]
    Pencil = 0,
    /// A wide, rough line.
    #[serde(rename = "charcoal")]
    Charcoal,
    /// A wide, soft spray that builds up slowly.
    #[serde(rename = "airbrush")]
    Airbrush,
}

impl TryFrom<u32> for StampPreset {
    type Error = anyhow::Error;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        num_traits::FromPrimitive::from_u32(value).ok_or_else(|| {
            anyhow::anyhow!("StampPreset try_from::<u32>() for value {value} failed")
        })
    }
}

/// Options for pen paths that are drawn in the stamp style.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "stamp_options")]
pub struct StampOptions {
    /// The seed everything random about the stamps is derived from.
    #[serde(rename = "seed")]
    pub seed: Option<u64>,
    /// Stroke width: the diameter of a stamp at full pressure.
    #[serde(rename = "stroke_width", with = "crate::serialize::f64_dp3")]
    pub stroke_width: f64,
    /// Stroke color. When set to None, the stroke is not drawn.
    #[serde(rename = "stroke_color")]
    pub stroke_color: Option<Color>,
    /// The shape of a stamp.
    #[serde(rename = "tip")]
    pub tip: StampTip,
    /// The distance between stamps, as a fraction of the stroke width.
    #[serde(rename = "spacing", with = "crate::serialize::f64_dp3")]
    pub spacing: f64,
    /// How far stamps are moved away from the path at random, as a fraction of the stroke width.
    #[serde(rename = "scatter", with = "crate::serialize::f64_dp3")]
    pub scatter: f64,
    /// The opacity of a single stamp at full pressure, in the range [0.0, 1.0].
    #[serde(rename = "flow", with = "crate::serialize::f64_dp3")]
    pub flow: f64,
    /// How much the size of the stamps follows the pressure, in the range [0.0, 1.0].
    #[serde(rename = "size_variance_pressure", with = "crate::serialize::f64_dp3")]
    pub size_variance_pressure: f64,
    /// How much the opacity of the stamps follows the pressure, in the range [0.0, 1.0].
    #[serde(
        rename = "opacity_variance_pressure",
        with = "crate::serialize::f64_dp3"
    )]
    pub opacity_variance_pressure: f64,
    /// The radius of a grain of the grain tip.
    #[serde(rename = "grain_scale", with = "crate::serialize::f64_dp3")]
    pub grain_scale: f64,
    /// The number of grains of a stamp of the grain tip, per unit of its radius.
    #[serde(rename = "grain_density", with = "crate::serialize::f64_dp3")]
    pub grain_density: f64,
}

impl Default for StampOptions {
    fn default() -> Self {
        let mut options = Self {
            seed: None,
            stroke_width: 4.0,
            stroke_color: Some(Color::BLACK),
            tip: StampTip::Grain,
            spacing: 0.15,
            scatter: 0.0,
            flow: 0.5,
            size_variance_pressure: 0.0,
            opacity_variance_pressure: 0.0,
            grain_scale: 0.5,
            grain_density: 2.0,
        };
        options.apply_preset(StampPreset::default());
        options
    }
}

impl StampOptions {
    /// The smallest spacing.
    pub const SPACING_MIN: f64 = 0.02;
    /// The largest spacing.
    pub const SPACING_MAX: f64 = 2.0;
    /// The largest scatter.
    pub const SCATTER_MAX: f64 = 2.0;
    /// The largest number of grains of a single stamp.
    const GRAINS_MAX: usize = 64;
    /// The number of steps of the fade of a soft stamp.
    const SOFT_STOPS: usize = 8;

    /// Sets everything but the seed and the colour to the values of the preset.
    pub fn apply_preset(&mut self, preset: StampPreset) {
        match preset {
            StampPreset::Pencil => {
                self.stroke_width = 4.0;
                self.tip = StampTip::Grain;
                self.spacing = 0.15;
                self.scatter = 0.1;
                self.flow = 0.55;
                self.size_variance_pressure = 0.3;
                self.opacity_variance_pressure = 0.8;
                self.grain_scale = 0.45;
                self.grain_density = 3.5;
            }
            StampPreset::Charcoal => {
                self.stroke_width = 16.0;
                self.tip = StampTip::Grain;
                self.spacing = 0.12;
                self.scatter = 0.25;
                self.flow = 0.35;
                self.size_variance_pressure = 0.5;
                self.opacity_variance_pressure = 0.6;
                self.grain_scale = 1.4;
                self.grain_density = 3.0;
            }
            StampPreset::Airbrush => {
                self.stroke_width = 30.0;
                self.tip = StampTip::Soft;
                self.spacing = 0.06;
                self.scatter = 0.0;
                self.flow = 0.06;
                self.size_variance_pressure = 0.2;
                self.opacity_variance_pressure = 0.9;
                self.grain_scale = 0.5;
                self.grain_density = 2.0;
            }
        }
    }

    /// Advances the seed.
    pub fn advance_seed(&mut self) {
        self.seed = self.seed.map(crate::utils::seed_advance)
    }

    /// The distance between stamps.
    fn step(&self) -> f64 {
        let spacing = if self.spacing.is_finite() {
            self.spacing.clamp(Self::SPACING_MIN, Self::SPACING_MAX)
        } else {
            Self::SPACING_MIN
        };
        // Never so small that a path needs an endless number of stamps.
        (spacing * self.stroke_width).max(0.05)
    }

    /// How far a stamp can reach away from the path.
    fn reach(&self) -> f64 {
        let scatter = unit_or(self.scatter / Self::SCATTER_MAX, 0.0) * Self::SCATTER_MAX;
        self.stroke_width.max(0.0) * (0.5 + scatter) + self.grain_scale.max(0.0) * 1.5
    }
}

/// The value clamped to the range [0.0, 1.0], or the fallback when it is not a number.
fn unit_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        fallback
    }
}

/// A single stamp of a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamp {
    /// The index of the stamp, counted from the start of the whole path.
    pub index: u64,
    /// The center, with the scatter applied.
    pub pos: Vector2,
    /// The radius.
    pub radius: f64,
    /// The opacity, in the range [0.0, 1.0].
    pub opacity: f64,
}

/// A small random number generator (SplitMix64) that is seeded per stamp.
struct StampRng(u64);

impl StampRng {
    fn new(seed: Option<u64>, index: u64) -> Self {
        let mut rng = Self(seed.unwrap_or(0) ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // Mix, so that neighbouring indices are not alike.
        rng.next();
        rng
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A value in the range [0.0, 1.0).
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A point of the disc with the given radius around the origin, every part of its area equally likely.
    fn in_disc(&mut self, radius: f64) -> Vector2 {
        let distance = radius * self.unit().sqrt();
        let angle = self.unit() * std::f64::consts::TAU;
        Vector2::new(angle.cos(), angle.sin()) * distance
    }
}

/// The lines a path is followed along, each with the pressure at its start and at its end.
fn pressure_lines(start: Element, segments: &[Segment]) -> Vec<(Line, f64, f64)> {
    /// The number of lines a curved segment is divided into.
    const CURVE_STEPS: usize = 12;

    let mut lines = Vec::with_capacity(segments.len());
    let mut prev = start;
    for segment in segments {
        let end = segment.end();
        match segment {
            Segment::LineTo { .. } => lines.push((
                Line {
                    start: prev.pos,
                    end: end.pos,
                },
                prev.pressure,
                end.pressure,
            )),
            Segment::QuadBezTo { .. } | Segment::CubBezTo { .. } => {
                let point = |t: f64| -> Vector2 {
                    match segment {
                        Segment::QuadBezTo { cp, .. } => {
                            prev.pos.lerp(*cp, t).lerp(cp.lerp(end.pos, t), t)
                        }
                        Segment::CubBezTo { cp1, cp2, .. } => {
                            let (a, b, c) = (
                                prev.pos.lerp(*cp1, t),
                                cp1.lerp(*cp2, t),
                                cp2.lerp(end.pos, t),
                            );
                            a.lerp(b, t).lerp(b.lerp(c, t), t)
                        }
                        Segment::LineTo { .. } => prev.pos.lerp(end.pos, t),
                    }
                };
                let pressure =
                    |t: f64| -> f64 { prev.pressure + (end.pressure - prev.pressure) * t };
                for i in 0..CURVE_STEPS {
                    let (t0, t1) = (
                        i as f64 / CURVE_STEPS as f64,
                        (i + 1) as f64 / CURVE_STEPS as f64,
                    );
                    lines.push((
                        Line {
                            start: point(t0),
                            end: point(t1),
                        },
                        pressure(t0),
                        pressure(t1),
                    ));
                }
            }
        }
        prev = end;
    }
    lines
}

/// The length of a path as the stamps follow it.
///
/// It is the `offset` of the part of a path that comes after these segments, see [`stamps`].
pub fn followed_length(start: Element, segments: &[Segment]) -> f64 {
    // Added up in the same order as in `stamps`, so that the result is the same to the last bit.
    let mut length = 0.0;
    for (line, _, _) in pressure_lines(start, segments) {
        length += (line.end - line.start).length();
    }
    length
}

/// The stamps of a path, or of a part of one: `offset` is the length of the path before this part.
pub fn stamps(path: &PenPath, options: &StampOptions, offset: f64) -> Vec<Stamp> {
    let step = options.step();
    let full_radius = options.stroke_width.max(0.0) * 0.5;
    let size_variance = unit_or(options.size_variance_pressure, 0.0);
    let opacity_variance = unit_or(options.opacity_variance_pressure, 0.0);
    let flow = unit_or(options.flow, 1.0);
    let scatter = unit_or(options.scatter / StampOptions::SCATTER_MAX, 0.0)
        * StampOptions::SCATTER_MAX
        * options.stroke_width.max(0.0);

    let stamp_at = |index: u64, pos: Vector2, pressure: f64| -> Stamp {
        let pressure = unit_or(pressure, 1.0);
        let mut rng = StampRng::new(options.seed, index);
        Stamp {
            index,
            pos: pos + rng.in_disc(scatter),
            radius: full_radius * (1.0 - size_variance + size_variance * pressure),
            opacity: flow * (1.0 - opacity_variance + opacity_variance * pressure),
        }
    };

    let mut stamps = Vec::new();
    let mut pos = offset;
    for (line, pressure_start, pressure_end) in pressure_lines(path.start, &path.segments) {
        let length = (line.end - line.start).length();
        if length > 0.0 {
            let mut index = (pos / step).ceil().max(0.0) as u64;
            while (index as f64) * step < pos + length {
                let t = (((index as f64) * step - pos) / length).clamp(0.0, 1.0);
                stamps.push(stamp_at(
                    index,
                    line.start.lerp(line.end, t),
                    pressure_start + (pressure_end - pressure_start) * t,
                ));
                index += 1;
            }
        }
        pos += length;
    }
    // A path without any length is a single dot.
    if stamps.is_empty() && offset == 0.0 && pos == 0.0 {
        stamps.push(stamp_at(0, path.start.pos, path.start.pressure));
    }
    stamps
}

/// Draws the stamps.
fn draw_stamps(cx: &mut impl piet::RenderContext, stamps: &[Stamp], options: &StampOptions) {
    let Some(color) = options.stroke_color else {
        return;
    };
    let with_opacity = |opacity: f64| -> piet::Color {
        piet::Color::from(Color {
            a: color.a * opacity,
            ..color
        })
    };

    for stamp in stamps {
        if stamp.radius <= 0.0 || stamp.opacity <= 0.0 {
            continue;
        }
        match options.tip {
            StampTip::Soft => {
                // Fades out smoothly from the center to the edge.
                let stops: Vec<piet::GradientStop> = (0..=StampOptions::SOFT_STOPS)
                    .map(|i| {
                        let t = i as f64 / StampOptions::SOFT_STOPS as f64;
                        let falloff = 0.5 * (1.0 + (std::f64::consts::PI * t).cos());
                        piet::GradientStop {
                            pos: t as f32,
                            color: with_opacity(stamp.opacity * falloff),
                        }
                    })
                    .collect();
                let center = kurbo::Point::new(stamp.pos.x, stamp.pos.y);
                let circle = kurbo::Circle::new(center, stamp.radius);
                match cx.gradient(piet::FixedGradient::Radial(piet::FixedRadialGradient {
                    center,
                    origin_offset: kurbo::Vec2::ZERO,
                    radius: stamp.radius,
                    stops,
                })) {
                    Ok(brush) => cx.fill(circle, &brush),
                    // Without gradients: a flat stamp with about the same amount of ink.
                    Err(_) => cx.fill(circle, &with_opacity(stamp.opacity * 0.3)),
                }
            }
            StampTip::Grain => {
                // Other values than those of the scatter.
                let mut rng = StampRng::new(options.seed, stamp.index ^ 0x5DEE_CE66_D000_0000);
                let grain_scale = if options.grain_scale.is_finite() {
                    options.grain_scale.clamp(0.05, 50.0)
                } else {
                    0.5
                };
                let density = if options.grain_density.is_finite() {
                    options.grain_density.max(0.0)
                } else {
                    1.0
                };
                let grains =
                    ((density * stamp.radius).round() as usize).clamp(1, StampOptions::GRAINS_MAX);
                let mut path = kurbo::BezPath::new();
                for _ in 0..grains {
                    // More grains towards the center than at the edge.
                    let center = stamp.pos + rng.in_disc(stamp.radius) * rng.unit().sqrt();
                    let radius = grain_scale * (0.6 + 0.6 * rng.unit());
                    path.extend(kurbo::Circle::new((center.x, center.y), radius).to_path(0.1));
                }
                cx.fill(path, &with_opacity(stamp.opacity));
            }
        }
    }
}

impl PenPath {
    /// Draws the path in the stamp style as a part of a longer one: `offset` is the length of the path before this
    /// part, see [`followed_length`].
    pub fn draw_stamped_part(
        &self,
        cx: &mut impl piet::RenderContext,
        options: &StampOptions,
        offset: f64,
    ) {
        draw_stamps(cx, &stamps(self, options, offset), options);
    }
}

impl Composer<StampOptions> for PenPath {
    fn composed_bounds(&self, options: &StampOptions) -> Aabb {
        self.bounds().loosened(options.reach())
    }

    fn draw_composed(&self, cx: &mut impl piet::RenderContext, options: &StampOptions) {
        self.draw_stamped_part(cx, options, 0.0);
    }
}

impl Composer<StampOptions> for Line {
    fn composed_bounds(&self, options: &StampOptions) -> Aabb {
        self.bounds().loosened(options.reach())
    }

    fn draw_composed(&self, cx: &mut impl piet::RenderContext, options: &StampOptions) {
        let mut path = PenPath::new(Element::new(self.start, 1.0));
        path.segments.push(Segment::LineTo {
            end: Element::new(self.end, 1.0),
        });
        path.draw_stamped_part(cx, options, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path of `n` lines from x = 0 to `length`, with the pressure rising from 0 to 1.
    fn path(n: usize, length: f64) -> PenPath {
        let mut path = PenPath::new(Element::new(Vector2::new(0.0, 0.0), 0.0));
        path.segments.extend((1..=n).map(|i| {
            let t = i as f64 / n as f64;
            Segment::LineTo {
                end: Element::new(Vector2::new(length * t, 0.0), t),
            }
        }));
        path
    }

    fn options() -> StampOptions {
        StampOptions {
            seed: Some(7),
            stroke_width: 10.0,
            spacing: 0.2,
            scatter: 0.0,
            flow: 0.5,
            size_variance_pressure: 0.0,
            opacity_variance_pressure: 0.0,
            ..Default::default()
        }
    }

    #[test]
    fn stamps_sit_at_even_steps_along_the_path() {
        let stamps = stamps(&path(7, 100.0), &options(), 0.0);
        // A step of 2 over a length of 100: at 0, 2, ..., 98.
        assert_eq!(stamps.len(), 50);
        for (i, stamp) in stamps.iter().enumerate() {
            assert_eq!(stamp.index, i as u64);
            assert!((stamp.pos.x - 2.0 * i as f64).abs() < 1e-9, "{stamp:?}");
            assert_eq!(stamp.pos.y, 0.0);
            assert_eq!(stamp.radius, 5.0);
            assert_eq!(stamp.opacity, 0.5);
        }
    }

    #[test]
    fn pressure_changes_size_and_opacity_as_much_as_the_variances_say() {
        let mut options = options();
        options.size_variance_pressure = 0.5;
        options.opacity_variance_pressure = 1.0;
        let stamps = stamps(&path(10, 100.0), &options, 0.0);
        // No pressure at the start: half the size, no opacity.
        assert_eq!(stamps[0].radius, 2.5);
        assert_eq!(stamps[0].opacity, 0.0);
        // Half the pressure in the middle.
        assert!((stamps[25].radius - 3.75).abs() < 1e-9);
        assert!((stamps[25].opacity - 0.25).abs() < 1e-9);
        // They grow along the path.
        assert!(
            stamps
                .windows(2)
                .all(|pair| pair[0].radius <= pair[1].radius)
        );
    }

    #[test]
    fn a_path_drawn_in_parts_has_the_same_stamps_as_the_whole() {
        let mut options = options();
        options.scatter = 0.4;
        options.spacing = 0.13;
        // Lengths that are not multiples of the step, and curves.
        let mut whole = path(9, 77.7);
        whole.segments.push(Segment::QuadBezTo {
            cp: Vector2::new(90.0, 30.0),
            end: Element::new(Vector2::new(120.0, 10.0), 0.4),
        });
        whole.segments.push(Segment::CubBezTo {
            cp1: Vector2::new(130.0, -20.0),
            cp2: Vector2::new(150.0, 40.0),
            end: Element::new(Vector2::new(170.0, 0.0), 0.9),
        });
        let expected = stamps(&whole, &options, 0.0);

        for part_len in [1, 2, 4] {
            let mut in_parts = Vec::new();
            let mut done = 0;
            while done < whole.segments.len() {
                let until = (done + part_len).min(whole.segments.len());
                let start = if done == 0 {
                    whole.start
                } else {
                    whole.segments[done - 1].end()
                };
                let part =
                    PenPath::new_w_segments(start, whole.segments[done..until].iter().copied());
                let offset = followed_length(whole.start, &whole.segments[..done]);
                in_parts.extend(stamps(&part, &options, offset));
                done = until;
            }
            assert_eq!(in_parts, expected, "in parts of {part_len}");
        }
    }

    #[test]
    fn scatter_moves_stamps_no_further_than_allowed_and_the_seed_decides_where() {
        let mut options = options();
        options.scatter = 0.5;
        let a = stamps(&path(5, 100.0), &options, 0.0);
        assert!(a.iter().any(|stamp| stamp.pos.y.abs() > 0.5));
        for (i, stamp) in a.iter().enumerate() {
            let on_path = Vector2::new(2.0 * i as f64, 0.0);
            assert!((stamp.pos - on_path).length() <= 5.0 + 1e-9);
        }
        // The same seed gives the same stamps, another seed other ones.
        assert_eq!(a, stamps(&path(5, 100.0), &options, 0.0));
        options.seed = Some(8);
        assert_ne!(a, stamps(&path(5, 100.0), &options, 0.0));
    }

    #[test]
    fn a_dot_is_one_stamp_and_bad_values_do_not_break_anything() {
        let dot = PenPath::new(Element::new(Vector2::new(3.0, 4.0), 1.0));
        let dot_stamps = stamps(&dot, &options(), 0.0);
        assert_eq!(dot_stamps.len(), 1);
        assert_eq!(dot_stamps[0].pos, Vector2::new(3.0, 4.0));

        let options = StampOptions {
            spacing: f64::NAN,
            scatter: f64::INFINITY,
            flow: f64::NAN,
            size_variance_pressure: -3.0,
            opacity_variance_pressure: f64::NAN,
            stroke_width: 10.0,
            ..Default::default()
        };
        let stamps = stamps(&path(3, 10.0), &options, 0.0);
        assert!(!stamps.is_empty() && stamps.len() <= 201);
        for stamp in stamps {
            assert!(stamp.pos.x.is_finite() && stamp.pos.y.is_finite());
            assert!(stamp.radius.is_finite() && (0.0..=1.0).contains(&stamp.opacity));
        }
        assert!(path(3, 10.0).composed_bounds(&options).maxs.x.is_finite());
    }

    #[test]
    fn presets_keep_the_colour_and_the_seed() {
        let mut options = StampOptions {
            seed: Some(3),
            stroke_color: Some(Color::new(0.2, 0.4, 0.6, 1.0)),
            ..Default::default()
        };
        for preset in [
            StampPreset::Airbrush,
            StampPreset::Charcoal,
            StampPreset::Pencil,
        ] {
            options.apply_preset(preset);
            assert_eq!(options.seed, Some(3));
            assert_eq!(options.stroke_color, Some(Color::new(0.2, 0.4, 0.6, 1.0)));
        }
        assert_eq!(options.tip, StampTip::Grain);
        options.apply_preset(StampPreset::Airbrush);
        assert_eq!(options.tip, StampTip::Soft);
    }
}

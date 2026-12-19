// Imports
use crate::store::chrono_comp::StrokeLayer;
use rand::{RngExt, SeedableRng};
use rnote_compose::Style;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::style::PressureCurve;
use rnote_compose::style::smooth::SmoothOptions;
use rnote_compose::style::stamp::{StampOptions, StampPreset};
use rnote_compose::style::textured::TexturedOptions;
use serde::{Deserialize, Serialize};

#[derive(
    Debug,
    Copy,
    Clone,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    num_derive::FromPrimitive,
    num_derive::ToPrimitive,
)]
#[serde(rename = "brush_style")]
pub enum BrushStyle {
    #[serde(rename = "marker")]
    Marker = 0,
    #[serde(rename = "solid")]
    Solid,
    #[serde(rename = "textured")]
    Textured,
    /// A natural brush made of stamps: pencil, charcoal, airbrush.
    #[serde(rename = "stamp")]
    Stamp,
}

impl Default for BrushStyle {
    fn default() -> Self {
        Self::Solid
    }
}

impl TryFrom<u32> for BrushStyle {
    type Error = anyhow::Error;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        num_traits::FromPrimitive::from_u32(value).ok_or_else(|| {
            anyhow::anyhow!("BrushStyle try_from::<u32>() for value {} failed", value)
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "marker_options")]
pub struct MarkerOptions(SmoothOptions);

impl Default for MarkerOptions {
    fn default() -> Self {
        let mut options = SmoothOptions::default();
        options.pressure_curve = PressureCurve::Const;
        options.stroke_width = 12.0;

        Self(options)
    }
}

impl std::ops::Deref for MarkerOptions {
    type Target = SmoothOptions;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for MarkerOptions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "solid_options")]
pub struct SolidOptions(SmoothOptions);

impl Default for SolidOptions {
    fn default() -> Self {
        Self(SmoothOptions::default())
    }
}

impl std::ops::Deref for SolidOptions {
    type Target = SmoothOptions;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for SolidOptions {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename = "brush_config")]
pub struct BrushConfig {
    #[serde(rename = "builder_type")]
    pub builder_type: PenPathBuilderType,
    /// Smoothness used by the smoothed builder type, in range [0.0, 1.0].
    #[serde(rename = "smoothness")]
    pub smoothness: f64,
    /// Whether finished strokes that look like a line, triangle, rectangle or ellipse are replaced by that shape.
    #[serde(rename = "shape_recognition")]
    pub shape_recognition: bool,
    /// Whether strokes are drawn as masks: they hide the ink on their layer instead of adding to it.
    #[serde(rename = "mask")]
    pub mask: bool,
    #[serde(rename = "style")]
    pub style: BrushStyle,
    #[serde(rename = "marker_options")]
    pub marker_options: MarkerOptions,
    #[serde(rename = "solid_options")]
    pub solid_options: SolidOptions,
    #[serde(rename = "textured_options")]
    pub textured_options: TexturedOptions,
    /// The preset the stamp options were last set from.
    #[serde(rename = "stamp_preset")]
    pub stamp_preset: StampPreset,
    #[serde(rename = "stamp_options")]
    pub stamp_options: StampOptions,
}

impl Default for BrushConfig {
    fn default() -> Self {
        Self {
            builder_type: PenPathBuilderType::default(),
            smoothness: Self::SMOOTHNESS_DEFAULT,
            shape_recognition: false,
            mask: false,
            style: BrushStyle::default(),
            marker_options: MarkerOptions::default(),
            solid_options: SolidOptions::default(),
            textured_options: TexturedOptions::default(),
            stamp_preset: StampPreset::default(),
            stamp_options: StampOptions::default(),
        }
    }
}

impl BrushConfig {
    pub const STROKE_WIDTH_MIN: f64 = 0.1;
    pub const STROKE_WIDTH_MAX: f64 = 500.0;
    pub const SMOOTHNESS_MIN: f64 = 0.0;
    pub const SMOOTHNESS_MAX: f64 = 1.0;
    pub const SMOOTHNESS_DEFAULT: f64 = 0.25;
    /// Step of the smoothness increase/decrease shortcuts.
    pub const SMOOTHNESS_STEP: f64 = 0.1;

    /// Steps the smoothness up (`steps > 0`) or down, clamped to the allowed range.
    ///
    /// Increasing the smoothness switches the brush to the smoothed builder, so that the change has an effect.
    /// Returns the new smoothness.
    pub fn step_smoothness(&mut self, steps: i32) -> f64 {
        let stepped = self.smoothness + f64::from(steps) * Self::SMOOTHNESS_STEP;
        // Round to the step grid, to not accumulate floating point errors.
        let stepped = (stepped / Self::SMOOTHNESS_STEP).round() * Self::SMOOTHNESS_STEP;
        self.smoothness = stepped.clamp(Self::SMOOTHNESS_MIN, Self::SMOOTHNESS_MAX);
        if steps > 0 {
            self.builder_type = PenPathBuilderType::Smoothed;
        }
        self.smoothness
    }

    /// Sets the stamp brush to a preset. The colour is kept.
    pub fn apply_stamp_preset(&mut self, preset: StampPreset) {
        self.stamp_preset = preset;
        self.stamp_options.apply_preset(preset);
    }

    pub(crate) fn layer_for_current_options(&self) -> StrokeLayer {
        // Masks work on the layers of the user.
        if self.mask {
            return StrokeLayer::UserLayer(0);
        }
        match &self.style {
            BrushStyle::Marker => StrokeLayer::Highlighter,
            BrushStyle::Solid | BrushStyle::Textured | BrushStyle::Stamp => {
                StrokeLayer::UserLayer(0)
            }
        }
    }

    /// A new seed for new shapes
    pub(crate) fn new_style_seeds(&mut self) {
        let seed = Some(rand_pcg::Pcg64::from_rng(&mut rand::rng()).random());
        self.textured_options.seed = seed;
        self.stamp_options.seed = seed;
    }

    pub(crate) fn style_for_current_options(&self) -> Style {
        match &self.style {
            BrushStyle::Marker => {
                let MarkerOptions(options) = self.marker_options.clone();

                Style::Smooth(options)
            }
            BrushStyle::Solid => {
                let SolidOptions(options) = self.solid_options.clone();

                Style::Smooth(options)
            }
            BrushStyle::Textured => {
                let options = self.textured_options.clone();

                Style::Textured(options)
            }
            BrushStyle::Stamp => Style::Stamp(self.stamp_options.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_smoothness_clamps_and_enables_smoothing() {
        let mut config = BrushConfig {
            builder_type: PenPathBuilderType::Simple,
            smoothness: 0.25,
            ..Default::default()
        };
        assert!((config.step_smoothness(1) - 0.3).abs() < 1e-12);
        assert_eq!(config.builder_type, PenPathBuilderType::Smoothed);
        assert!((config.step_smoothness(-1) - 0.2).abs() < 1e-12);
        assert_eq!(config.step_smoothness(100), BrushConfig::SMOOTHNESS_MAX);
        assert_eq!(config.step_smoothness(-100), BrushConfig::SMOOTHNESS_MIN);

        // Decreasing never changes the builder.
        config.builder_type = PenPathBuilderType::Simple;
        config.step_smoothness(-1);
        assert_eq!(config.builder_type, PenPathBuilderType::Simple);
    }
}

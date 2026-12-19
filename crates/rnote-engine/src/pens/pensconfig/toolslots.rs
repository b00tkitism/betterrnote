//! Tool slots: a fixed number of places that each hold a tool with all its settings.
//!
//! Switching to another slot puts away the current tool as it is, and takes out the one of the other slot as it
//! was left. They are what a tool wheel shows.

use super::{
    BrushConfig, EraserConfig, PensConfig, SelectorConfig, ShaperConfig, ToolsConfig,
    TypewriterConfig, brushconfig::BrushStyle, shaperconfig::ShaperStyle,
};
use crate::pens::PenStyle;
use rnote_compose::Color;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::style::stamp::StampPreset;
use serde::{Deserialize, Serialize};

/// A tool with all its settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename = "tool_slot")]
pub struct ToolSlot {
    /// The pen that is used.
    #[serde(rename = "pen_style")]
    pub pen_style: PenStyle,
    #[serde(rename = "brush_config")]
    pub brush_config: BrushConfig,
    #[serde(rename = "shaper_config")]
    pub shaper_config: ShaperConfig,
    #[serde(rename = "typewriter_config")]
    pub typewriter_config: TypewriterConfig,
    #[serde(rename = "eraser_config")]
    pub eraser_config: EraserConfig,
    #[serde(rename = "selector_config")]
    pub selector_config: SelectorConfig,
    #[serde(rename = "tools_config")]
    pub tools_config: ToolsConfig,
}

/// What kind of tool a slot holds, to show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSlotKind {
    Marker,
    Pen,
    TexturedPen,
    Pencil,
    Charcoal,
    Airbrush,
    /// A brush that hides ink instead of adding it.
    Mask,
    Shaper,
    Typewriter,
    Eraser,
    Selector,
    Tools,
}

impl ToolSlot {
    /// The slot for a pen with the settings as they are.
    pub fn capture(pens_config: &PensConfig, pen_style: PenStyle) -> Self {
        Self {
            pen_style,
            brush_config: pens_config.brush_config.clone(),
            shaper_config: pens_config.shaper_config.clone(),
            typewriter_config: pens_config.typewriter_config.clone(),
            eraser_config: pens_config.eraser_config.clone(),
            selector_config: pens_config.selector_config.clone(),
            tools_config: pens_config.tools_config.clone(),
        }
    }

    /// Makes the settings those of the slot. The pen itself is changed by the engine.
    pub fn apply(&self, pens_config: &mut PensConfig) {
        pens_config.brush_config = self.brush_config.clone();
        pens_config.shaper_config = self.shaper_config.clone();
        pens_config.typewriter_config = self.typewriter_config.clone();
        pens_config.eraser_config = self.eraser_config.clone();
        pens_config.selector_config = self.selector_config.clone();
        pens_config.tools_config = self.tools_config.clone();
    }

    /// What kind of tool the slot holds.
    pub fn kind(&self) -> ToolSlotKind {
        match self.pen_style {
            PenStyle::Brush if self.brush_config.mask => ToolSlotKind::Mask,
            PenStyle::Brush => match self.brush_config.style {
                BrushStyle::Marker => ToolSlotKind::Marker,
                BrushStyle::Solid => ToolSlotKind::Pen,
                BrushStyle::Textured => ToolSlotKind::TexturedPen,
                BrushStyle::Stamp => match self.brush_config.stamp_preset {
                    StampPreset::Pencil => ToolSlotKind::Pencil,
                    StampPreset::Charcoal => ToolSlotKind::Charcoal,
                    StampPreset::Airbrush => ToolSlotKind::Airbrush,
                },
            },
            PenStyle::Shaper => ToolSlotKind::Shaper,
            PenStyle::Typewriter => ToolSlotKind::Typewriter,
            PenStyle::Eraser => ToolSlotKind::Eraser,
            PenStyle::Selector => ToolSlotKind::Selector,
            PenStyle::Tools => ToolSlotKind::Tools,
        }
    }

    /// The colour the tool draws with, if it draws.
    pub fn color(&self) -> Option<Color> {
        match self.pen_style {
            PenStyle::Brush if self.brush_config.mask => None,
            _ => tool_color(
                self.pen_style,
                &self.brush_config,
                &self.shaper_config,
                &self.typewriter_config,
            ),
        }
    }

    /// The size of the tool: the width of the line, of the eraser, or the size of the font.
    pub fn width(&self) -> Option<f64> {
        tool_width(
            self.pen_style,
            &self.brush_config,
            &self.shaper_config,
            &self.typewriter_config,
            &self.eraser_config,
        )
    }

    /// The opacity of the colour of the tool.
    pub fn opacity(&self) -> Option<f64> {
        self.color().map(|color| color.a)
    }

    /// How much the lines of the tool are smoothed, if they can be.
    pub fn smoothness(&self) -> Option<f64> {
        tool_smoothness(self.pen_style, &self.brush_config)
    }

    /// A slot with a brush.
    fn brush(configure: impl FnOnce(&mut BrushConfig)) -> Self {
        let mut slot = Self {
            pen_style: PenStyle::Brush,
            ..Default::default()
        };
        configure(&mut slot.brush_config);
        slot
    }

    /// A slot with another pen than the brush.
    fn pen(pen_style: PenStyle) -> Self {
        Self {
            pen_style,
            ..Default::default()
        }
    }
}

fn tool_color(
    pen_style: PenStyle,
    brush: &BrushConfig,
    shaper: &ShaperConfig,
    typewriter: &TypewriterConfig,
) -> Option<Color> {
    match pen_style {
        PenStyle::Brush => brush.style_for_current_options().stroke_color(),
        PenStyle::Shaper => match shaper.style {
            ShaperStyle::Smooth => shaper.smooth_options.stroke_color,
            ShaperStyle::Rough => shaper.rough_options.stroke_color,
        },
        PenStyle::Typewriter => Some(typewriter.text_style.color),
        PenStyle::Eraser | PenStyle::Selector | PenStyle::Tools => None,
    }
}

fn tool_width(
    pen_style: PenStyle,
    brush: &BrushConfig,
    shaper: &ShaperConfig,
    typewriter: &TypewriterConfig,
    eraser: &EraserConfig,
) -> Option<f64> {
    match pen_style {
        PenStyle::Brush => Some(brush.style_for_current_options().stroke_width()),
        PenStyle::Shaper => Some(match shaper.style {
            ShaperStyle::Smooth => shaper.smooth_options.stroke_width,
            ShaperStyle::Rough => shaper.rough_options.stroke_width,
        }),
        PenStyle::Typewriter => Some(typewriter.text_style.font_size),
        PenStyle::Eraser => Some(eraser.width),
        PenStyle::Selector | PenStyle::Tools => None,
    }
}

fn tool_smoothness(pen_style: PenStyle, brush: &BrushConfig) -> Option<f64> {
    match pen_style {
        // Smoothing has an effect only with the smoothed builder.
        PenStyle::Brush => Some(if brush.builder_type == PenPathBuilderType::Smoothed {
            brush.smoothness
        } else {
            0.0
        }),
        _ => None,
    }
}

/// The properties of the tool of a pen: what a tool slot holds besides the tool itself.
impl PensConfig {
    /// The colour the tool of the pen draws with.
    pub fn tool_color(&self, pen_style: PenStyle) -> Option<Color> {
        tool_color(
            pen_style,
            &self.brush_config,
            &self.shaper_config,
            &self.typewriter_config,
        )
    }

    /// Sets the colour of the tool of the pen only; the tools of the other pens keep theirs.
    ///
    /// A brush keeps one colour for all its styles, a shape tool for both of its styles.
    pub fn set_tool_stroke_color(&mut self, pen_style: PenStyle, color: Color) {
        match pen_style {
            PenStyle::Brush => {
                let brush = &mut self.brush_config;
                brush.marker_options.stroke_color = Some(color);
                brush.solid_options.stroke_color = Some(color);
                brush.textured_options.stroke_color = Some(color);
                brush.stamp_options.stroke_color = Some(color);
            }
            PenStyle::Shaper => {
                self.shaper_config.smooth_options.stroke_color = Some(color);
                self.shaper_config.rough_options.stroke_color = Some(color);
            }
            PenStyle::Typewriter => self.typewriter_config.text_style.color = color,
            PenStyle::Eraser | PenStyle::Selector | PenStyle::Tools => {}
        }
    }

    /// Sets the fill colour of the tool of the pen only.
    pub fn set_tool_fill_color(&mut self, pen_style: PenStyle, color: Color) {
        match pen_style {
            PenStyle::Brush => {
                self.brush_config.marker_options.fill_color = Some(color);
                self.brush_config.solid_options.fill_color = Some(color);
            }
            PenStyle::Shaper => {
                self.shaper_config.smooth_options.fill_color = Some(color);
                self.shaper_config.rough_options.fill_color = Some(color);
            }
            PenStyle::Typewriter | PenStyle::Eraser | PenStyle::Selector | PenStyle::Tools => {}
        }
    }

    /// The size of the tool of the pen.
    pub fn tool_width(&self, pen_style: PenStyle) -> Option<f64> {
        tool_width(
            pen_style,
            &self.brush_config,
            &self.shaper_config,
            &self.typewriter_config,
            &self.eraser_config,
        )
    }

    /// Sets the size of the tool of the pen, within its limits. Returns the size it got.
    pub fn set_tool_width(&mut self, pen_style: PenStyle, width: f64) -> Option<f64> {
        match pen_style {
            PenStyle::Brush => {
                let width =
                    width.clamp(BrushConfig::STROKE_WIDTH_MIN, BrushConfig::STROKE_WIDTH_MAX);
                let brush = &mut self.brush_config;
                match brush.style {
                    BrushStyle::Marker => brush.marker_options.stroke_width = width,
                    BrushStyle::Solid => brush.solid_options.stroke_width = width,
                    BrushStyle::Textured => brush.textured_options.stroke_width = width,
                    BrushStyle::Stamp => brush.stamp_options.stroke_width = width,
                }
                Some(width)
            }
            PenStyle::Shaper => {
                let width = width.clamp(
                    ShaperConfig::STROKE_WIDTH_MIN,
                    ShaperConfig::STROKE_WIDTH_MAX,
                );
                match self.shaper_config.style {
                    ShaperStyle::Smooth => self.shaper_config.smooth_options.stroke_width = width,
                    ShaperStyle::Rough => self.shaper_config.rough_options.stroke_width = width,
                }
                Some(width)
            }
            PenStyle::Typewriter => {
                let width = width.clamp(1.0, 1000.0);
                self.typewriter_config.text_style.font_size = width;
                Some(width)
            }
            PenStyle::Eraser => {
                let width = width.clamp(EraserConfig::WIDTH_MIN, EraserConfig::WIDTH_MAX);
                self.eraser_config.width = width;
                Some(width)
            }
            PenStyle::Selector | PenStyle::Tools => None,
        }
    }

    /// Sets the opacity of the colour of the tool of the pen. Returns the opacity it got.
    pub fn set_tool_opacity(&mut self, pen_style: PenStyle, opacity: f64) -> Option<f64> {
        let mut color = self.tool_color(pen_style)?;
        // Not fully transparent: the tool would draw nothing.
        color.a = opacity.clamp(0.01, 1.0);
        self.set_tool_stroke_color(pen_style, color);
        Some(color.a)
    }

    /// How much the lines of the tool of the pen are smoothed.
    pub fn tool_smoothness(&self, pen_style: PenStyle) -> Option<f64> {
        tool_smoothness(pen_style, &self.brush_config)
    }

    /// Sets how much the lines of the tool of the pen are smoothed. Returns the smoothness it got.
    ///
    /// Any smoothing switches the brush to the smoothed builder, none switches it back to the plain one.
    pub fn set_tool_smoothness(&mut self, pen_style: PenStyle, smoothness: f64) -> Option<f64> {
        if pen_style != PenStyle::Brush {
            return None;
        }
        let brush = &mut self.brush_config;
        let smoothness = smoothness.clamp(BrushConfig::SMOOTHNESS_MIN, BrushConfig::SMOOTHNESS_MAX);
        if smoothness > 0.0 {
            brush.smoothness = smoothness;
            brush.builder_type = PenPathBuilderType::Smoothed;
        } else if brush.builder_type == PenPathBuilderType::Smoothed {
            brush.builder_type = PenPathBuilderType::Simple;
        }
        Some(smoothness)
    }
}

/// The tool slots.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "tool_slots")]
pub struct ToolSlots {
    /// The slots. Always [`Self::COUNT`] of them after [`Self::sanitize`].
    #[serde(rename = "slots")]
    pub slots: Vec<ToolSlot>,
    /// The index of the slot whose tool is in use.
    #[serde(rename = "active")]
    pub active: usize,
}

impl Default for ToolSlots {
    fn default() -> Self {
        Self {
            slots: Self::default_slots(),
            active: 0,
        }
    }
}

impl ToolSlots {
    /// The number of slots.
    pub const COUNT: usize = 8;

    /// The tools the slots start with.
    pub fn default_slots() -> Vec<ToolSlot> {
        vec![
            ToolSlot::brush(|brush| brush.style = BrushStyle::Solid),
            ToolSlot::brush(|brush| {
                brush.style = BrushStyle::Stamp;
                brush.apply_stamp_preset(StampPreset::Pencil);
            }),
            ToolSlot::brush(|brush| brush.style = BrushStyle::Marker),
            ToolSlot::brush(|brush| {
                brush.style = BrushStyle::Stamp;
                brush.apply_stamp_preset(StampPreset::Airbrush);
            }),
            ToolSlot::pen(PenStyle::Shaper),
            ToolSlot::pen(PenStyle::Eraser),
            ToolSlot::pen(PenStyle::Selector),
            ToolSlot::pen(PenStyle::Tools),
        ]
    }

    /// Makes sure that there are exactly [`Self::COUNT`] slots and that the active one is among them.
    pub fn sanitize(&mut self) {
        if self.slots.len() != Self::COUNT {
            let defaults = Self::default_slots();
            self.slots.truncate(Self::COUNT);
            let have = self.slots.len();
            self.slots.extend(defaults.into_iter().skip(have));
        }
        if self.active >= Self::COUNT {
            self.active = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_slots_hold_different_tools() {
        let slots = ToolSlots::default();
        assert_eq!(slots.slots.len(), ToolSlots::COUNT);
        let kinds: Vec<ToolSlotKind> = slots.slots.iter().map(ToolSlot::kind).collect();
        assert_eq!(
            kinds,
            [
                ToolSlotKind::Pen,
                ToolSlotKind::Pencil,
                ToolSlotKind::Marker,
                ToolSlotKind::Airbrush,
                ToolSlotKind::Shaper,
                ToolSlotKind::Eraser,
                ToolSlotKind::Selector,
                ToolSlotKind::Tools,
            ]
        );
        // Drawing tools have a colour, the others do not.
        assert!(slots.slots[0].color().is_some());
        assert!(slots.slots[5].color().is_none());
    }

    #[test]
    fn a_slot_brings_back_the_settings_it_was_captured_with() {
        let mut pens_config = PensConfig::default();
        pens_config.brush_config.style = BrushStyle::Stamp;
        pens_config
            .brush_config
            .apply_stamp_preset(StampPreset::Charcoal);
        pens_config.brush_config.stamp_options.stroke_width = 33.0;
        pens_config.eraser_config.width = 77.0;
        let slot = ToolSlot::capture(&pens_config, PenStyle::Brush);
        assert_eq!(slot.kind(), ToolSlotKind::Charcoal);

        let mut other = PensConfig::default();
        slot.apply(&mut other);
        assert_eq!(other.brush_config.style, BrushStyle::Stamp);
        assert_eq!(other.brush_config.stamp_options.stroke_width, 33.0);
        assert_eq!(other.eraser_config.width, 77.0);

        // A masking brush is its own kind and has no colour.
        pens_config.brush_config.mask = true;
        let slot = ToolSlot::capture(&pens_config, PenStyle::Brush);
        assert_eq!(slot.kind(), ToolSlotKind::Mask);
        assert_eq!(slot.color(), None);
    }

    #[test]
    fn a_colour_goes_to_the_tool_of_one_pen_only() {
        let mut pens_config = PensConfig::default();
        let red = Color::new(0.8, 0.1, 0.2, 1.0);
        pens_config.set_tool_stroke_color(PenStyle::Shaper, red);
        assert_eq!(pens_config.tool_color(PenStyle::Shaper), Some(red));
        assert_ne!(pens_config.tool_color(PenStyle::Brush), Some(red));
        assert_ne!(pens_config.tool_color(PenStyle::Typewriter), Some(red));

        // All styles of the brush share it, so that the colour stays when the style is changed.
        pens_config.set_tool_stroke_color(PenStyle::Brush, red);
        for style in [
            BrushStyle::Marker,
            BrushStyle::Solid,
            BrushStyle::Textured,
            BrushStyle::Stamp,
        ] {
            pens_config.brush_config.style = style;
            assert_eq!(pens_config.tool_color(PenStyle::Brush), Some(red));
        }
    }

    #[test]
    fn size_opacity_and_smoothness_of_a_tool() {
        let mut pens_config = PensConfig::default();
        pens_config.brush_config.style = BrushStyle::Marker;
        assert_eq!(
            pens_config.set_tool_width(PenStyle::Brush, 12.0),
            Some(12.0)
        );
        assert_eq!(pens_config.tool_width(PenStyle::Brush), Some(12.0));
        // Only the style in use changes.
        pens_config.brush_config.style = BrushStyle::Solid;
        assert_ne!(pens_config.tool_width(PenStyle::Brush), Some(12.0));
        // Limits.
        assert_eq!(
            pens_config.set_tool_width(PenStyle::Eraser, 10_000.0),
            Some(EraserConfig::WIDTH_MAX)
        );
        assert_eq!(pens_config.set_tool_width(PenStyle::Selector, 3.0), None);

        assert_eq!(
            pens_config.set_tool_opacity(PenStyle::Brush, 0.4),
            Some(0.4)
        );
        assert_eq!(
            pens_config.tool_color(PenStyle::Brush).map(|c| c.a),
            Some(0.4)
        );
        assert_eq!(
            pens_config.set_tool_opacity(PenStyle::Brush, 0.0),
            Some(0.01)
        );
        assert_eq!(pens_config.set_tool_opacity(PenStyle::Eraser, 0.5), None);

        // Smoothing turns the smoothed builder on and off.
        assert_eq!(
            pens_config.set_tool_smoothness(PenStyle::Brush, 0.6),
            Some(0.6)
        );
        assert_eq!(
            pens_config.brush_config.builder_type,
            PenPathBuilderType::Smoothed
        );
        assert_eq!(pens_config.tool_smoothness(PenStyle::Brush), Some(0.6));
        assert_eq!(
            pens_config.set_tool_smoothness(PenStyle::Brush, -1.0),
            Some(0.0)
        );
        assert_eq!(
            pens_config.brush_config.builder_type,
            PenPathBuilderType::Simple
        );
        assert_eq!(pens_config.tool_smoothness(PenStyle::Brush), Some(0.0));
        assert_eq!(pens_config.tool_smoothness(PenStyle::Shaper), None);
    }

    #[test]
    fn slots_that_make_no_sense_are_repaired() {
        let mut slots = ToolSlots {
            slots: vec![ToolSlot::pen(PenStyle::Tools); 3],
            active: 12,
        };
        slots.sanitize();
        assert_eq!(slots.slots.len(), ToolSlots::COUNT);
        assert_eq!(slots.active, 0);
        // What was there is kept, the rest is filled with the defaults for those places.
        assert_eq!(slots.slots[2].kind(), ToolSlotKind::Tools);
        assert_eq!(slots.slots[3].kind(), ToolSlotKind::Airbrush);

        let mut slots = ToolSlots {
            slots: vec![ToolSlot::default(); 20],
            active: 7,
        };
        slots.sanitize();
        assert_eq!(slots.slots.len(), ToolSlots::COUNT);
        assert_eq!(slots.active, 7);
    }
}

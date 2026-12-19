//! Tool slots: a fixed number of places that each hold a tool with all its settings.
//!
//! Switching to another slot puts away the current tool as it is, and takes out the one of the other slot as it
//! was left. They are what a tool wheel shows.

use super::{
    BrushConfig, EraserConfig, PensConfig, SelectorConfig, ShaperConfig, ToolsConfig,
    TypewriterConfig, brushconfig::BrushStyle,
};
use crate::pens::PenStyle;
use rnote_compose::Color;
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
            PenStyle::Brush => self.brush_config.style_for_current_options().stroke_color(),
            PenStyle::Shaper => self.shaper_config.smooth_options.stroke_color,
            PenStyle::Typewriter => Some(self.typewriter_config.text_style.color),
            PenStyle::Eraser | PenStyle::Selector | PenStyle::Tools => None,
        }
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

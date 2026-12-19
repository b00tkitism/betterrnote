// Imports
use serde::{Deserialize, Serialize};

#[derive(
    Debug,
    Clone,
    Copy,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    num_derive::FromPrimitive,
    num_derive::ToPrimitive,
)]
#[serde(rename = "tool_style")]
pub enum ToolStyle {
    #[serde(rename = "verticalspace")]
    VerticalSpace,
    #[serde(rename = "offsetcamera")]
    OffsetCamera,
    #[serde(rename = "zoom")]
    Zoom,
    #[serde(rename = "laser")]
    Laser,
    /// Pulls on strokes to reshape them.
    #[serde(rename = "nudge")]
    Nudge,
    /// Cuts strokes.
    #[serde(rename = "slice")]
    Slice,
    /// Picks a colour from the canvas.
    #[serde(rename = "color_picker")]
    ColorPicker,
    /// Moves and resizes the shape guide.
    #[serde(rename = "guide")]
    Guide,
}

impl Default for ToolStyle {
    fn default() -> Self {
        Self::VerticalSpace
    }
}

impl TryFrom<u32> for ToolStyle {
    type Error = anyhow::Error;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        num_traits::FromPrimitive::from_u32(value).ok_or_else(|| {
            anyhow::anyhow!("ToolStyle try_from::<u32>() for value {} failed", value)
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename = "verticalspace_tool_config")]
pub struct VerticalSpaceToolConfig {
    /// horizontal limit
    pub limit_movement_horizontal_borders: bool,
    /// vertical limit
    pub limit_movement_vertical_borders: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "nudge_tool_config")]
pub struct NudgeToolConfig {
    /// The diameter of the tool in surface coordinates. The falloff along the stroke scales with it.
    #[serde(rename = "size")]
    size: f64,
}

impl Default for NudgeToolConfig {
    fn default() -> Self {
        Self {
            size: Self::SIZE_DEFAULT,
        }
    }
}

impl NudgeToolConfig {
    pub const SIZE_MIN: f64 = 4.0;
    pub const SIZE_MAX: f64 = 400.0;
    pub const SIZE_DEFAULT: f64 = 40.0;

    pub fn size(&self) -> f64 {
        if self.size.is_finite() {
            self.size.clamp(Self::SIZE_MIN, Self::SIZE_MAX)
        } else {
            Self::SIZE_DEFAULT
        }
    }

    pub fn set_size(&mut self, size: f64) {
        if size.is_finite() {
            self.size = size.clamp(Self::SIZE_MIN, Self::SIZE_MAX);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "slice_tool_config")]
pub struct SliceToolConfig {
    /// The width of the cut in surface coordinates.
    #[serde(rename = "size")]
    size: f64,
}

impl Default for SliceToolConfig {
    fn default() -> Self {
        Self {
            size: Self::SIZE_DEFAULT,
        }
    }
}

impl SliceToolConfig {
    pub const SIZE_MIN: f64 = 1.0;
    pub const SIZE_MAX: f64 = 200.0;
    pub const SIZE_DEFAULT: f64 = 6.0;

    pub fn size(&self) -> f64 {
        if self.size.is_finite() {
            self.size.clamp(Self::SIZE_MIN, Self::SIZE_MAX)
        } else {
            Self::SIZE_DEFAULT
        }
    }

    pub fn set_size(&mut self, size: f64) {
        if size.is_finite() {
            self.size = size.clamp(Self::SIZE_MIN, Self::SIZE_MAX);
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename = "tools_config")]
pub struct ToolsConfig {
    #[serde(rename = "style")]
    pub style: ToolStyle,
    pub verticalspace_tool_config: VerticalSpaceToolConfig,
    #[serde(rename = "nudge_tool_config")]
    pub nudge_tool_config: NudgeToolConfig,
    #[serde(rename = "slice_tool_config")]
    pub slice_tool_config: SliceToolConfig,
}

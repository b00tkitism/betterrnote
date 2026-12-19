// Imports
use super::{ExportPrefs, ImportPrefs};
use crate::pens::PensConfig;
use crate::pens::pensconfig::ToolSlots;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Shared engine configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "engine_config")]
pub struct EngineConfig {
    #[serde(rename = "pens_config")]
    pub pens_config: PensConfig,
    #[serde(rename = "import_prefs")]
    pub import_prefs: ImportPrefs,
    #[serde(rename = "export_prefs")]
    pub export_prefs: ExportPrefs,
    #[serde(rename = "pen_sounds")]
    pub pen_sounds: bool,
    #[serde(rename = "optimize_epd")]
    pub optimize_epd: bool,
    #[serde(rename = "snap_positions")]
    pub snap_positions: bool,
    /// Whether positions also snap to the key points of strokes (ends, corners, centres), when snapping is enabled.
    #[serde(rename = "snap_key_points")]
    pub snap_key_points: bool,
    /// How many steps can be undone.
    #[serde(rename = "history_limit")]
    pub history_limit: usize,
    /// The tools of the tool wheel.
    #[serde(rename = "tool_slots")]
    pub tool_slots: ToolSlots,
    #[serde(skip)]
    pub visual_debug: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            pens_config: PensConfig::default(),
            import_prefs: ImportPrefs::default(),
            export_prefs: ExportPrefs::default(),
            pen_sounds: false,
            optimize_epd: false,
            snap_positions: false,
            // Only has an effect when snapping is enabled.
            snap_key_points: true,
            history_limit: Self::HISTORY_LIMIT_DEFAULT,
            tool_slots: ToolSlots::default(),
            visual_debug: false,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EngineConfigShared(pub(crate) Arc<RwLock<EngineConfig>>);

impl From<EngineConfig> for EngineConfigShared {
    fn from(value: EngineConfig) -> Self {
        Self(Arc::new(RwLock::new(value)))
    }
}

impl Clone for EngineConfigShared {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl EngineConfigShared {
    pub fn read(&self) -> RwLockReadGuard<'_, EngineConfig> {
        self.0.read().unwrap()
    }

    pub fn write(&self) -> RwLockWriteGuard<'_, EngineConfig> {
        self.0.write().unwrap()
    }

    pub fn load_values(&self, config: EngineConfig) {
        let mut write = self.write();
        write.pens_config = config.pens_config;
        write.import_prefs = config.import_prefs;
        write.export_prefs = config.export_prefs;
        write.pen_sounds = config.pen_sounds;
        write.optimize_epd = config.optimize_epd;
        write.snap_positions = config.snap_positions;
        write.snap_key_points = config.snap_key_points;
        write.history_limit = config.history_limit;
        write.tool_slots = config.tool_slots;
        write.tool_slots.sanitize();
        write.visual_debug = config.visual_debug;
    }
}

impl EngineConfig {
    /// The fewest steps that can be undone.
    pub const HISTORY_LIMIT_MIN: usize = 10;
    /// The most steps that can be undone.
    pub const HISTORY_LIMIT_MAX: usize = 1000;
    /// The steps that can be undone unless set otherwise.
    pub const HISTORY_LIMIT_DEFAULT: usize = 99;
}

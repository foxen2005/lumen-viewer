//! The five options the original viewer keeps, re-implemented as a small JSON file.
//!
//! Names and defaults come from the settings constructor at 0x434a90 (see MECHANICS.md).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Every field carries its own default, so a settings file written by an older or newer
/// build — or edited by hand and left one key short — loses only the key it is missing.
/// Without this, serde rejects the whole file, `load` falls back to the defaults and the
/// `save` that follows overwrites all five choices with them.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Wheel zooms (true) or walks the folder (false). Ctrl always means the other one.
    pub mouse_wheel_zoom: bool,
    /// Dark translucent sheet over the desktop instead of an opaque window.
    pub transparent_background: bool,
    /// The floating bar hides itself after a moment and comes back near the pointer.
    pub auto_hide_actionbar: bool,
    /// Open covering the whole screen.
    pub fullscreen_startup: bool,
    /// Kept for completeness; this build does not apply display profiles yet.
    pub color_management: bool,
}

impl Default for Settings {
    fn default() -> Self {
        // Defaults read from the constructor: the first four register with 1, the last with 0.
        Self {
            mouse_wheel_zoom: true,
            transparent_background: true,
            auto_hide_actionbar: true,
            fullscreen_startup: true,
            color_management: false,
        }
    }
}

impl Settings {
    pub fn path() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("LumenViewer").join("settings.json"))
    }

    pub fn load() -> Self {
        let Some(p) = Self::path() else {
            return Self::default();
        };
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(p) = Self::path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, text);
        }
    }
}

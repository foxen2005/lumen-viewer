//! The folders the home screen offers: the ones you pinned and the ones you were in.
//!
//! This is deliberately not a photo library. Nothing is indexed, no thumbnails are
//! cached on disk and no background process watches anything: the file is a short list
//! of paths, and the folders themselves are read only when they are shown. A folder
//! that was renamed or unplugged simply stops appearing.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// How many recent folders are kept. Enough to cover a few days of work, short enough
/// that the home screen never turns into a list to scroll through.
const MAX_RECENT: usize = 12;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Places {
    /// Folders you chose to keep, in your own order.
    #[serde(default)]
    pub pinned: Vec<PathBuf>,
    /// Folders you opened, most recent first.
    #[serde(default)]
    pub recent: Vec<PathBuf>,
}

impl Places {
    fn path() -> Option<PathBuf> {
        crate::settings::Settings::path().map(|p| p.with_file_name("places.json"))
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

    /// Record a visit. The most recent folder goes first and never appears twice.
    pub fn visited(&mut self, folder: &Path) {
        let folder = folder.to_path_buf();
        self.recent.retain(|p| p != &folder);
        self.recent.insert(0, folder);
        self.recent.truncate(MAX_RECENT);
        self.save();
    }

    pub fn is_pinned(&self, folder: &Path) -> bool {
        self.pinned.iter().any(|p| p == folder)
    }

    pub fn toggle_pin(&mut self, folder: &Path) {
        if self.is_pinned(folder) {
            self.pinned.retain(|p| p != folder);
        } else {
            self.pinned.push(folder.to_path_buf());
        }
        self.save();
    }

    pub fn forget(&mut self, folder: &Path) {
        self.recent.retain(|p| p != folder);
        self.save();
    }

    /// Pinned and recent folders that still exist, pinned first, without repeats.
    pub fn listing(&self) -> Vec<Entry> {
        let mut out: Vec<Entry> = Vec::new();
        for folder in &self.pinned {
            if folder.is_dir() {
                out.push(Entry {
                    path: folder.clone(),
                    pinned: true,
                });
            }
        }
        for folder in &self.recent {
            if folder.is_dir() && !out.iter().any(|e| &e.path == folder) {
                out.push(Entry {
                    path: folder.clone(),
                    pinned: false,
                });
            }
        }
        out
    }
}

pub struct Entry {
    pub path: PathBuf,
    pub pinned: bool,
}

/// Windows' own picture places, offered when there is nothing else to show yet.
pub fn well_known() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(home) = home {
        for (label, folder) in [
            ("Imágenes", "Pictures"),
            ("Escritorio", "Desktop"),
            ("Descargas", "Downloads"),
        ] {
            let path = home.join(folder);
            if path.is_dir() {
                out.push((label, path));
            }
        }
    }
    out
}

/// A folder's short name, falling back to the whole path for a drive root.
pub fn label_for(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

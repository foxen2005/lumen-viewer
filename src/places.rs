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

    /// One spelling per folder.
    ///
    /// The same folder can arrive written more than one way — `canonicalize` hands back
    /// `\\?\C:\…` on Windows while the Explorer passes `C:\…` — and two spellings would
    /// become two entries in the list for the same place.
    fn normalise(folder: &Path) -> PathBuf {
        PathBuf::from(display_path(folder))
    }

    /// Record a visit. The most recent folder goes first and never appears twice.
    pub fn visited(&mut self, folder: &Path) {
        let folder = Self::normalise(folder);
        self.recent.retain(|p| p != &folder);
        self.recent.insert(0, folder);
        self.recent.truncate(MAX_RECENT);
        self.save();
    }

    pub fn is_pinned(&self, folder: &Path) -> bool {
        let folder = Self::normalise(folder);
        self.pinned.iter().any(|p| p == &folder)
    }

    pub fn toggle_pin(&mut self, folder: &Path) {
        let folder = Self::normalise(folder);
        if self.is_pinned(&folder) {
            self.pinned.retain(|p| p != &folder);
        } else {
            self.pinned.push(folder);
        }
        self.save();
    }

    pub fn forget(&mut self, folder: &Path) {
        let folder = Self::normalise(folder);
        self.recent.retain(|p| p != &folder);
        self.save();
    }

    /// Pinned and recent folders that still exist, pinned first, without repeats.
    /// A folder that was renamed or unplugged simply stops being offered.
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

/// Windows' own picture places. Worked out once: these cannot appear or disappear while
/// the program is running, and the launcher asks for them on every frame it draws.
pub fn well_known() -> &'static [(&'static str, PathBuf)] {
    static PLACES: std::sync::LazyLock<Vec<(&'static str, PathBuf)>> =
        std::sync::LazyLock::new(|| {
            let Some(home) = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
            else {
                return Vec::new();
            };
            [
                ("Imágenes", "Pictures"),
                ("Escritorio", "Desktop"),
                ("Descargas", "Downloads"),
            ]
            .into_iter()
            .filter_map(|(label, folder)| {
                let path = home.join(folder);
                path.is_dir().then_some((label, path))
            })
            .collect()
        });
    &PLACES
}

/// A folder's short name, falling back to the whole path for a drive root.
pub fn label_for(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| display_path(path))
}

/// A path as a person expects to read it. Windows hands back `\\?\C:\…` from
/// `canonicalize`, and that prefix means nothing to anyone looking at the screen.
pub fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\UNC\") {
        Some(rest) => format!(r"\\{rest}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(),
    }
}

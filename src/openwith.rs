//! "Open with": handing the photo on screen to another program.
//!
//! Nothing here is hard-coded to one machine. The list is read out of the Windows
//! registry **when the menu is opened, on whatever computer is running the viewer**, from
//! the same places Explorer itself reads:
//!
//! * `HKCU\…\Explorer\FileExts\<ext>\OpenWithList` — the programs this person has
//!   actually opened files of this kind with, most recent first.
//! * `HKCR\<ext>\OpenWithProgids` and the per-user list — the programs registered as
//!   being able to handle the kind.
//!
//! Each candidate is resolved to a real executable through
//! `HKCR\Applications\<exe>\shell\open\command`, then through `App Paths`. A machine
//! without Photoshop simply never shows Photoshop. When nothing is found, or when what
//! is wanted is not in the list, the last entry hands over to Windows' own
//! "Open with" dialog, which is always right and never needs maintaining.

use std::path::PathBuf;
// Only the stubs below name `Path`; on Windows the real functions live in
// `windows_impl` and import it themselves.
#[cfg(not(windows))]
use std::path::Path;

/// A program that can be handed the photo.
pub struct App {
    /// What to show in the menu.
    pub name: String,
    /// The executable to run, with the photo as its one argument.
    pub program: PathBuf,
}

#[cfg(not(windows))]
pub fn suggestions(_path: &Path) -> Vec<App> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn open_with(_app: &App, _path: &Path) -> Result<(), String> {
    Err("Abrir con solo está disponible en Windows.".to_string())
}

#[cfg(not(windows))]
pub fn choose_other(_path: &Path) -> Result<(), String> {
    Err("Abrir con solo está disponible en Windows.".to_string())
}

#[cfg(windows)]
pub use windows_impl::{choose_other, open_with, suggestions};

#[cfg(windows)]
mod windows_impl {
    use super::App;
    use std::path::{Path, PathBuf};
    use windows_registry::{CLASSES_ROOT, CURRENT_USER, LOCAL_MACHINE};

    /// At most this many programs, so the menu stays a menu.
    const MAX_APPS: usize = 8;

    pub fn suggestions(path: &Path) -> Vec<App> {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return Vec::new();
        };
        let ext = format!(".{}", ext.to_ascii_lowercase());
        let ours = std::env::current_exe().ok();

        let mut found: Vec<App> = Vec::new();
        for exe in candidate_executables(&ext) {
            let Some(program) = resolve(&exe) else {
                continue;
            };
            // Offering to open the photo in this very viewer helps nobody.
            if let Some(ours) = &ours
                && same_file(&program, ours)
            {
                continue;
            }
            if found.iter().any(|a| same_file(&a.program, &program)) {
                continue;
            }
            found.push(App {
                name: friendly_name(&exe, &program),
                program,
            });
            if found.len() >= MAX_APPS {
                break;
            }
        }
        found
    }

    /// Executable names Windows associates with this kind of file.
    ///
    /// The `OpenWithList` slots are named `a`, `b`, `c`… and read in that order, which
    /// is the order they were registered in, not most-recently-used. The real recency
    /// order lives in that key's `MRUList` value; it is not read, so do not promise it.
    fn candidate_executables(ext: &str) -> Vec<String> {
        let mut names = Vec::new();

        // What this person has used before, by registration order (a, b, c…).
        let used = format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}\OpenWithList"
        );
        if let Ok(key) = CURRENT_USER.open(&used) {
            let mut slots: Vec<(String, String)> = key
                .values()
                .map(|values| {
                    values
                        .filter_map(|(name, value)| {
                            let text = value.try_into().ok()?;
                            Some((name, text))
                        })
                        .filter(|(name, _)| name.len() == 1)
                        .collect()
                })
                .unwrap_or_default();
            slots.sort_by(|a, b| a.0.cmp(&b.0));
            names.extend(slots.into_iter().map(|(_, exe)| exe));
        }

        // Then anything else registered for the kind, through its progids.
        for root in [
            CLASSES_ROOT.open(format!(r"{ext}\OpenWithProgids")),
            CURRENT_USER.open(format!(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\{ext}\OpenWithProgids"
            )),
        ]
        .into_iter()
        .flatten()
        {
            let Ok(values) = root.values() else { continue };
            for (progid, _) in values {
                if let Some(exe) = progid_executable(&progid) {
                    names.push(exe);
                }
            }
        }

        names
    }

    /// The executable a progid's open command runs, e.g. `Photoshop.Image.26`.
    fn progid_executable(progid: &str) -> Option<String> {
        let command = CLASSES_ROOT
            .open(format!(r"{progid}\shell\open\command"))
            .ok()?
            .get_string("")
            .ok()?;
        let program = first_argument(&command)?;
        Path::new(&program)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    }

    /// An executable name turned into a path on this machine, or `None` if it is not
    /// installed here.
    fn resolve(exe: &str) -> Option<PathBuf> {
        // The application's own registered open command is the most reliable.
        if let Ok(key) = CLASSES_ROOT.open(format!(r"Applications\{exe}\shell\open\command"))
            && let Ok(command) = key.get_string("")
            && let Some(program) = first_argument(&command)
        {
            let program = PathBuf::from(program);
            if program.is_file() {
                return Some(program);
            }
        }
        // Otherwise where Windows says that executable lives.
        for root in [CURRENT_USER, LOCAL_MACHINE] {
            let path = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
            if let Ok(key) = root.open(&path)
                && let Ok(value) = key.get_string("")
            {
                let program = PathBuf::from(value.trim_matches('"'));
                if program.is_file() {
                    return Some(program);
                }
            }
        }
        None
    }

    fn friendly_name(exe: &str, program: &Path) -> String {
        if let Ok(key) = CLASSES_ROOT.open(format!(r"Applications\{exe}"))
            && let Ok(name) = key.get_string("FriendlyAppName")
            && !name.is_empty()
            && !name.starts_with('@')
        {
            return name;
        }
        // Fall back to the file's own name, tidied: "photocraft" -> "Photocraft".
        let stem = program
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| exe.to_string());
        let mut chars = stem.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => stem,
        }
    }

    /// The program out of a `"C:\…\app.exe" "%1"` command line.
    fn first_argument(command: &str) -> Option<String> {
        let command = command.trim();
        if let Some(rest) = command.strip_prefix('"') {
            return rest.split('"').next().map(|s| s.to_string());
        }
        // Unquoted: everything up to the first switch or placeholder. `%1` is the
        // common one — `C:\Windows\System32\foo.exe %1` — and leaving it in made the
        // path fail `is_file()`, so the program silently vanished from the menu.
        let cut = [" %", " /", " -"]
            .iter()
            .filter_map(|marker| command.find(marker))
            .min();
        Some(match cut {
            Some(at) => command[..at].to_string(),
            None => command.to_string(),
        })
    }

    fn same_file(a: &Path, b: &Path) -> bool {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    }

    pub fn open_with(app: &App, path: &Path) -> Result<(), String> {
        std::process::Command::new(&app.program)
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("No se pudo abrir con {}: {e}", app.name))
    }

    /// Windows' own picker, for when the wanted program is not in the list.
    pub fn choose_other(path: &Path) -> Result<(), String> {
        std::process::Command::new("rundll32.exe")
            .arg("shell32.dll,OpenAs_RunDLL")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("No se pudo abrir el diálogo de Windows: {e}"))
    }
}

//! "Open in Lumen Viewer" on the right-click menu of a folder.
//!
//! Everything goes under `HKEY_CURRENT_USER\Software\Classes`, so no administrator
//! rights are needed and nothing is changed for other people using the computer.
//!
//! Two entries, because Explorer treats them as different places:
//!
//! * `Directory\shell` — right-clicking a folder's own icon. Explorer substitutes the
//!   clicked folder for `%1`.
//! * `Directory\Background\shell` — right-clicking the empty space *inside* a folder.
//!   Here `%1` is empty and the path arrives as **`%V`**. Using `%1` for both is the
//!   usual way this feature ends up launching with no argument at all.
//!
//! On Windows 11 these are classic entries, so they appear under "Show more options"
//! (or Shift+F10) rather than in the short menu. Getting into the short menu needs the
//! app packaged with a sparse MSIX and an `IExplorerCommand` COM handler; that is a
//! different piece of work and is deliberately not done here.

/// The key name used under both `shell` parents. Also what `unregister` removes.
const ENTRY: &str = "LumenViewer.OpenFolder";

const LABEL: &str = "Abrir en Lumen Viewer";

#[cfg(not(windows))]
pub fn register() -> Result<(), String> {
    Err("El menú contextual solo existe en Windows.".to_string())
}

#[cfg(not(windows))]
pub fn unregister() -> Result<(), String> {
    Err("El menú contextual solo existe en Windows.".to_string())
}

#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}

#[cfg(windows)]
mod windows_impl {
    use super::{ENTRY, LABEL};
    use windows_registry::CURRENT_USER;

    /// Where the entry goes, and what Explorer substitutes there.
    /// `Directory\shell\…` gets `%1`; `Directory\Background\shell\…` gets `%V`.
    ///
    /// A table of borrowed strings rather than built ones: `is_registered` is called
    /// while the launcher is on screen, and it had been allocating two paths each time.
    const PLACES: [(&str, &str); 2] = [
        (r"Software\Classes\Directory\shell", "%1"),
        (r"Software\Classes\Directory\Background\shell", "%V"),
    ];

    fn key_path(parent: &str) -> String {
        format!(r"{parent}\{ENTRY}")
    }

    fn exe_path() -> Result<String, String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("No se pudo averiguar la ruta del programa: {e}"))?;
        Ok(exe.to_string_lossy().into_owned())
    }

    pub fn register() -> Result<(), String> {
        let exe = exe_path()?;
        for (parent, argument) in PLACES {
            let path = key_path(parent);
            let key = CURRENT_USER
                .create(&path)
                .map_err(|e| format!("No se pudo crear {path}: {e}"))?;
            key.set_string("", LABEL)
                .map_err(|e| format!("No se pudo escribir el texto del menú: {e}"))?;
            // Explorer takes the icon from the executable itself.
            key.set_string("Icon", &exe)
                .map_err(|e| format!("No se pudo escribir el icono: {e}"))?;

            let command = CURRENT_USER
                .create(format!(r"{path}\command"))
                .map_err(|e| format!("No se pudo crear {path}\\command: {e}"))?;
            command
                .set_string("", format!("\"{exe}\" \"{argument}\""))
                .map_err(|e| format!("No se pudo escribir el comando: {e}"))?;
        }
        Ok(())
    }

    /// Takes both entries away, leaving nothing behind in the registry. An entry that
    /// is already gone is not an error: uninstalling twice must still succeed.
    pub fn unregister() -> Result<(), String> {
        let mut failures = Vec::new();
        for (parent, _) in PLACES {
            let path = key_path(parent);
            if let Err(e) = CURRENT_USER.remove_tree(&path)
                && CURRENT_USER.open(&path).is_ok()
            {
                failures.push(format!("{path}: {e}"));
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }

    pub fn is_registered() -> bool {
        PLACES.iter().all(|(parent, _)| {
            CURRENT_USER
                .open(format!(r"{}\command", key_path(parent)))
                .is_ok()
        })
    }
}

#[cfg(windows)]
pub use windows_impl::{is_registered, register, unregister};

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

/// Where this program lives, as a string for the registry.
#[cfg(windows)]
fn exe_path() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("No se pudo averiguar la ruta del programa: {e}"))?;
    Ok(exe.to_string_lossy().into_owned())
}

#[cfg(windows)]
mod windows_impl {
    use super::{ENTRY, LABEL, exe_path};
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

// ---------------------------------------------------------------------------
// File associations
// ---------------------------------------------------------------------------

/// The kinds of file offered to Windows. Ordinary photographs first, then the ones that
/// need a decoder of their own.
///
/// This is deliberately a list and not every extension the viewer can open: registering
/// a kind tells Windows the program is a reasonable choice for it, and offering to open
/// a `.jxr` nobody has is noise in the "Open with" menu.
pub fn registered_extensions() -> Vec<String> {
    const PHOTOS: [&str; 8] = ["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff"];
    PHOTOS
        .iter()
        .chain(crate::formats::PSD.iter())
        .chain(crate::formats::ILLUSTRATOR.iter())
        .chain(crate::formats::RAW.iter())
        .chain(["heic", "heif", "avif"].iter())
        .map(|e| format!(".{e}"))
        .collect()
}

#[cfg(not(windows))]
pub fn register_app() -> Result<(), String> {
    Err("Las asociaciones de archivo solo existen en Windows.".to_string())
}

#[cfg(not(windows))]
pub fn unregister_app() -> Result<(), String> {
    Err("Las asociaciones de archivo solo existen en Windows.".to_string())
}

#[cfg(windows)]
pub use windows_assoc::{register_app, unregister_app};

/// Telling Windows this program can open photographs.
///
/// Three registrations, each doing a different job, all under `HKEY_CURRENT_USER` so no
/// administrator rights are needed:
///
/// * a **ProgId**, `LumenViewer.Image` — the thing that knows how to open the file, with
///   its command and its icon;
/// * **`Applications\lumen_viewer.exe`** and each kind's `OpenWithProgids` — what puts
///   the program in Explorer's "Open with" list;
/// * **Capabilities** and `RegisteredApplications` — what puts it in Windows' own
///   Default apps settings, which is where a person goes to make it *the* viewer.
///
/// Windows will not make a program the default on its own behalf, by design. This makes
/// it offered and choosable; the choice stays the person's.
#[cfg(windows)]
mod windows_assoc {
    use super::{exe_path, registered_extensions};
    use windows_registry::CURRENT_USER;

    const PROGID: &str = "LumenViewer.Image";
    const APP_EXE: &str = "lumen_viewer.exe";
    const APP_NAME: &str = "Lumen Viewer";
    const CAPABILITIES: &str = r"Software\LumenViewer\Capabilities";

    pub fn register_app() -> Result<(), String> {
        let exe = exe_path()?;
        let open_command = format!("\"{exe}\" \"%1\"");

        let set = |path: &str, name: &str, value: &str| -> Result<(), String> {
            CURRENT_USER
                .create(path)
                .map_err(|e| format!("No se pudo crear {path}: {e}"))?
                .set_string(name, value)
                .map_err(|e| format!("No se pudo escribir {path}\\{name}: {e}"))
        };

        // 1. What opens the file.
        let progid = format!(r"Software\Classes\{PROGID}");
        set(&progid, "", "Imagen")?;
        set(
            &format!(r"{progid}\DefaultIcon"),
            "",
            &format!("\"{exe}\",0"),
        )?;
        set(&format!(r"{progid}\shell\open\command"), "", &open_command)?;

        // 2. What puts it in Explorer's "Open with".
        let app = format!(r"Software\Classes\Applications\{APP_EXE}");
        set(&app, "FriendlyAppName", APP_NAME)?;
        set(&format!(r"{app}\shell\open\command"), "", &open_command)?;

        let supported = format!(r"{app}\SupportedTypes");
        for ext in registered_extensions() {
            set(&supported, &ext, "")?;
            set(
                &format!(r"Software\Classes\{ext}\OpenWithProgids"),
                PROGID,
                "",
            )?;
        }

        // 3. What puts it in Windows' Default apps.
        set(CAPABILITIES, "ApplicationName", APP_NAME)?;
        set(
            CAPABILITIES,
            "ApplicationDescription",
            "Visor de fotos rápido para Windows",
        )?;
        let associations = format!(r"{CAPABILITIES}\FileAssociations");
        for ext in registered_extensions() {
            set(&associations, &ext, PROGID)?;
        }
        set(r"Software\RegisteredApplications", APP_NAME, CAPABILITIES)?;

        Ok(())
    }

    /// Undo all of it. Anything already gone is not an error: uninstalling twice, or
    /// after a hand-made cleanup, still has to succeed.
    pub fn unregister_app() -> Result<(), String> {
        let mut failures = Vec::new();
        let mut drop_tree = |path: String| {
            if CURRENT_USER.remove_tree(&path).is_err() && CURRENT_USER.open(&path).is_ok() {
                failures.push(path);
            }
        };

        drop_tree(format!(r"Software\Classes\{PROGID}"));
        drop_tree(format!(r"Software\Classes\Applications\{APP_EXE}"));
        drop_tree(r"Software\LumenViewer".to_string());

        // `open` asks for read access only, and taking a value out needs write: the
        // first version of this used it and every removal below failed silently, leaving
        // the program listed in Windows' Default apps after it had been uninstalled.
        let for_writing = |path: String| CURRENT_USER.options().read().write().open(path).ok();

        // The kinds themselves belong to Windows: only this program's own entry goes.
        for ext in registered_extensions() {
            let path = format!(r"Software\Classes\{ext}\OpenWithProgids");
            let Some(key) = for_writing(path.clone()) else {
                continue; // Never registered for this kind, or already gone.
            };
            if key.remove_value(PROGID).is_err() && key.get_value(PROGID).is_ok() {
                failures.push(path);
            }
        }

        let registered = r"Software\RegisteredApplications";
        if let Some(key) = for_writing(registered.to_string()) {
            if key.remove_value(APP_NAME).is_err() && key.get_value(APP_NAME).is_ok() {
                failures.push(registered.to_string());
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }
}

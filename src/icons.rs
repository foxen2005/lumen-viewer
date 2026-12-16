//! The pictures on the action bar.
//!
//! These are Lordicon icons, family `wired`, style `flat`, from the free part of the
//! catalogue. They are baked into the executable rather than fetched: the links the API
//! hands out expire within minutes, and its guidelines say as much — host them yourself.
//! Which icon is which is written down in `assets/icons/ORIGEN.json`.
//!
//! They were rasterised to 72 px, three times the size they are drawn at, so they stay
//! sharp on a dense screen. Lordicon's own files are Lottie animations; nothing animates
//! here, these are stills.
//!
//! Two things the catalogue does not have: a cross for "close" and anything for "full
//! screen" (that one is an arrow leaving a box, the nearest thing there is). The cross is
//! still drawn by hand in `draw_icon`, which is also the fallback for anything missing.
//!
//! Using them carries conditions, which `ATTRIBUTION` and the settings panel honour:
//! credit Lordicon in the application, and report each icon in use to the API. The API
//! token is not here and must never be: it belongs to whoever builds, not to the build.

use crate::Action;
use eframe::egui;
use std::collections::HashMap;

/// Shown in the settings panel. Required by the free plan's terms.
pub const ATTRIBUTION: &str = "Iconos de Lordicon — lordicon.com";

/// Each picture, next to the button it belongs to.
const SHEET: &[(Action, &[u8])] = &[
    (Action::Prev, include_bytes!("../assets/icons/prev.png")),
    (Action::Next, include_bytes!("../assets/icons/next.png")),
    (
        Action::ZoomOut,
        include_bytes!("../assets/icons/zoom_out.png"),
    ),
    (
        Action::ZoomIn,
        include_bytes!("../assets/icons/zoom_in.png"),
    ),
    (
        Action::ActualSize,
        include_bytes!("../assets/icons/actual.png"),
    ),
    (
        Action::RotateCcw,
        include_bytes!("../assets/icons/rot_ccw.png"),
    ),
    (
        Action::RotateCw,
        include_bytes!("../assets/icons/rot_cw.png"),
    ),
    (Action::Delete, include_bytes!("../assets/icons/delete.png")),
    (
        Action::OpenWith,
        include_bytes!("../assets/icons/open_with.png"),
    ),
    (
        Action::Settings,
        include_bytes!("../assets/icons/settings.png"),
    ),
    (
        Action::Fullscreen,
        include_bytes!("../assets/icons/fullscreen.png"),
    ),
];

/// The pictures, decoded once and kept as textures.
///
/// A button with no picture — the cross, the separators — is remembered as `None` so the
/// decode is not attempted again on every frame that draws the bar.
#[derive(Default)]
pub struct Icons {
    textures: HashMap<Action, Option<egui::TextureHandle>>,
}

impl Icons {
    pub fn get(&mut self, ctx: &egui::Context, action: Action) -> Option<egui::TextureHandle> {
        if let Some(found) = self.textures.get(&action) {
            return found.clone();
        }
        let texture = SHEET
            .iter()
            .find(|(which, _)| *which == action)
            .and_then(|(_, bytes)| decode(ctx, action, bytes));
        self.textures.insert(action, texture.clone());
        texture
    }
}

fn decode(ctx: &egui::Context, action: Action, bytes: &[u8]) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let colour = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture(
        format!("icon:{action:?}"),
        colour,
        egui::TextureOptions::LINEAR,
    ))
}

/// The application's own icon, for the window: the task bar, Alt+Tab and the corner of
/// a framed window. The one on the executable itself is a different thing, put there at
/// build time by `build.rs`; this is the one the running window carries.
pub fn window_icon() -> egui::IconData {
    const PNG: &[u8] = include_bytes!("../assets/icons/app_icon_512.png");
    match image::load_from_memory_with_format(PNG, image::ImageFormat::Png) {
        Ok(img) => {
            let rgba = img.into_rgba8();
            let (width, height) = (rgba.width(), rgba.height());
            egui::IconData {
                rgba: rgba.into_raw(),
                width,
                height,
            }
        }
        // A window with no icon is better than no window.
        Err(_) => egui::IconData {
            rgba: Vec::new(),
            width: 0,
            height: 0,
        },
    }
}

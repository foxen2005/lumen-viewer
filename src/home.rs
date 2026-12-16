//! The screen you get when the viewer is opened on its own, with no photo.
//!
//! It is a launcher, not a library. It keeps a short list of folders (see `places.rs`),
//! shows what is inside the one you picked, and hands a photo to the viewer. There is no
//! catalogue, no index and no background scanning: the folder is read when it is opened
//! and the thumbnails live in memory, capped, for as long as the window does.

use crate::loader;
use crate::places::{self, Entry, Places};
use eframe::egui;
use egui::{Color32, RichText, Vec2};
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Longest side of a thumbnail, in pixels.
const THUMB: u32 = 200;
/// How wide a cell is on screen, thumbnail plus its padding and caption.
const CELL: f32 = 150.0;
const CELL_GAP: f32 = 10.0;
const CELL_CAPTION: f32 = 20.0;

/// Most thumbnails kept as graphics-card textures at one time. Each is 200×200 RGBA,
/// about 160 KB, so this is roughly 50 MB. Without a cap, scrolling a folder of 5,000
/// photos would hand the graphics card every one of them and never give any back.
const MAX_THUMBS: usize = 320;
/// A thumbnail not drawn for this many frames is a candidate to be dropped, so that
/// scrolling back up does not throw away what is just off the top of the window.
const THUMB_GRACE: u64 = 120;

/// Longest name shown under a thumbnail.
const CAPTION_CHARS: usize = 20;

/// What the home screen wants the application to do next.
pub enum HomeAction {
    /// Open this photo in the viewer.
    OpenPhoto(PathBuf),
    /// Show pixels that came from the clipboard and have no file behind them.
    ShowLoose(Box<loader::Photo>),
    /// Show the settings panel.
    OpenSettings,
    /// Close the window.
    Quit,
}

/// A thumbnail's one state, rather than three containers that have to agree.
enum Thumb {
    Pending,
    Ready {
        texture: egui::TextureHandle,
        /// Frame it was last drawn on, so the oldest can be dropped first.
        last_drawn: u64,
    },
    Failed,
}

/// One photo in the grid: its path, and the caption as it will be painted. The caption
/// is built once when the folder is read, not per frame per visible cell.
struct Cell {
    path: PathBuf,
    caption: String,
}

pub struct Home {
    pub places: Places,
    /// The folder being shown, and the photos in it.
    folder: Option<PathBuf>,
    entries: Vec<Cell>,
    thumbs: HashMap<PathBuf, Thumb>,
    /// Bumped on every folder change. A result tagged with an older one belongs to a
    /// folder nobody is looking at any more and is thrown away rather than uploaded.
    generation: u64,
    frame: u64,
    requests: Sender<(u64, PathBuf)>,
    results: Receiver<(u64, PathBuf, Option<RgbaImage>)>,
    /// `Places::listing` asks the filesystem whether each folder still exists, so it is
    /// kept rather than rebuilt for every frame the launcher is on screen.
    listing: Vec<Entry>,
    /// Whether the context-menu entry is installed. Looked up once, then kept in step
    /// from what register/unregister returned, instead of reading the registry a frame.
    shell_registered: Option<bool>,
    /// A message shown under the title.
    notice: Option<String>,
}

impl Home {
    pub fn new() -> Self {
        let (req_tx, req_rx) = channel::<(u64, PathBuf)>();
        let (res_tx, res_rx) = channel::<(u64, PathBuf, Option<RgbaImage>)>();

        // One worker is enough: thumbnails are only ever wanted for what is on screen,
        // and decoding them in order keeps the folder appearing top to bottom.
        std::thread::spawn(move || {
            while let Ok((generation, path)) = req_rx.recv() {
                let thumb = loader::load(&path).ok().map(|photo| {
                    let longest = photo.width.max(photo.height).max(1);
                    let factor = THUMB as f32 / longest as f32;
                    if factor >= 1.0 {
                        photo.rgba
                    } else {
                        let w = ((photo.width as f32 * factor).round() as u32).max(1);
                        let h = ((photo.height as f32 * factor).round() as u32).max(1);
                        loader::quality_resize(&photo.rgba, w, h)
                    }
                });
                if res_tx.send((generation, path, thumb)).is_err() {
                    break;
                }
            }
        });

        let places = Places::load();
        let listing = places.listing();
        Self {
            places,
            folder: None,
            entries: Vec::new(),
            thumbs: HashMap::new(),
            generation: 0,
            frame: 0,
            requests: req_tx,
            results: res_rx,
            listing,
            shell_registered: None,
            notice: None,
        }
    }

    /// Show a folder's photos. Also records the visit.
    pub fn open_folder(&mut self, folder: &Path) {
        if !folder.is_dir() {
            self.notice = Some(format!("Ya no existe: {}", folder.display()));
            return;
        }
        self.entries = loader::photos_in(folder)
            .into_iter()
            .map(|path| Cell {
                caption: ellipsize(&places::label_for(&path), CAPTION_CHARS),
                path,
            })
            .collect();
        self.folder = Some(folder.to_path_buf());
        self.places.visited(folder);
        self.listing = self.places.listing();
        // Thumbnails of the previous folder are of no use now, and the worker may still
        // be decoding some of them: the new generation makes those results land nowhere.
        self.thumbs.clear();
        self.generation += 1;
        self.notice = None;
    }

    /// Leave a line for the person under the title.
    pub fn report(&mut self, message: String) {
        self.notice = Some(message);
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok((generation, path, thumb)) = self.results.try_recv() {
            if generation != self.generation {
                continue;
            }
            let state = match thumb {
                Some(rgba) => {
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    Thumb::Ready {
                        texture: ctx.load_texture(
                            path.to_string_lossy().into_owned(),
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                        last_drawn: self.frame,
                    }
                }
                None => Thumb::Failed,
            };
            self.thumbs.insert(path, state);
        }
    }

    /// Ask for a thumbnail once, the first time its cell is actually on screen.
    fn want_thumb(&mut self, path: &Path) {
        if self.thumbs.contains_key(path) {
            return;
        }
        self.thumbs.insert(path.to_path_buf(), Thumb::Pending);
        let _ = self.requests.send((self.generation, path.to_path_buf()));
    }

    fn anything_decoding(&self) -> bool {
        self.thumbs.values().any(|t| matches!(t, Thumb::Pending))
    }

    /// Give back the textures nobody has looked at for a while, once there are more of
    /// them than `MAX_THUMBS`. Dropping the entry entirely means the thumbnail is simply
    /// asked for again if the person scrolls back.
    fn evict(&mut self) {
        if self.thumbs.len() <= MAX_THUMBS {
            return;
        }
        let cutoff = self.frame.saturating_sub(THUMB_GRACE);
        let mut stale: Vec<(u64, PathBuf)> = self
            .thumbs
            .iter()
            .filter_map(|(path, thumb)| match thumb {
                Thumb::Ready { last_drawn, .. } if *last_drawn < cutoff => {
                    Some((*last_drawn, path.clone()))
                }
                _ => None,
            })
            .collect();
        // Oldest first, so the most recently seen survive.
        stale.sort_by_key(|(last_drawn, _)| *last_drawn);
        let excess = self.thumbs.len() - MAX_THUMBS;
        for (_, path) in stale.into_iter().take(excess) {
            self.thumbs.remove(&path);
        }
    }

    // -----------------------------------------------------------------------

    pub fn draw(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> Option<HomeAction> {
        self.frame += 1;
        self.pump(ctx);
        // Only keep the frames coming while thumbnails are still arriving; once the
        // folder is drawn the window can sit still like any other application.
        if self.anything_decoding() {
            ctx.request_repaint();
        }
        let mut action = None;

        // Anything dropped on the window: a folder opens, a photo opens straight away.
        if let Some(dropped) = self.take_dropped(ctx) {
            if dropped.is_dir() {
                self.open_folder(&dropped);
            } else if loader::is_supported(&dropped) {
                return Some(HomeAction::OpenPhoto(dropped));
            } else {
                self.notice = Some(format!(
                    "{} no es un formato que este visor abra.",
                    places::label_for(&dropped)
                ));
            }
        }

        if ctx.input(|i| i.key_pressed(egui::Key::V) && i.modifiers.ctrl) {
            action = self.paste();
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.folder.is_some() {
                self.folder = None;
                self.entries.clear();
            } else {
                return Some(HomeAction::Quit);
            }
        }

        egui::Panel::top("home_header")
            .exact_size(64.0)
            .frame(panel_frame())
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(crate::APP_NAME)
                            .size(20.0)
                            .color(Color32::from_rgb(235, 235, 235)),
                    );
                    if let Some(folder) = self.folder.as_deref() {
                        ui.label(RichText::new("·").color(Color32::from_gray(90)));
                        ui.label(
                            RichText::new(places::display_path(folder))
                                .size(13.0)
                                .color(Color32::from_gray(150)),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(8.0);
                        if ui.button("Ajustes").clicked() {
                            action = Some(HomeAction::OpenSettings);
                        }
                        if ui.button("Abrir carpeta…").clicked()
                            && let Some(folder) = pick_folder()
                        {
                            self.open_folder(&folder);
                        }
                        if ui
                            .button("Pegar")
                            .on_hover_text("Ver lo que haya en el portapapeles (Ctrl+V)")
                            .clicked()
                        {
                            action = self.paste();
                        }
                    });
                });
            });

        egui::Panel::left("home_places")
            .exact_size(240.0)
            .resizable(false)
            .frame(panel_frame())
            .show(ui, |ui| self.draw_places(ui));

        egui::CentralPanel::default()
            .frame(panel_frame())
            .show(ui, |ui| {
                if let Some(message) = self.notice.clone() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(message).color(Color32::from_rgb(230, 180, 110)));
                }
                if self.folder.is_some() {
                    if let Some(path) = self.draw_grid(ui) {
                        action = Some(HomeAction::OpenPhoto(path));
                    }
                } else {
                    self.draw_empty(ui);
                }
            });

        self.evict();
        action
    }

    fn draw_places(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);
        ui.label(
            RichText::new("CARPETAS")
                .size(11.0)
                .color(Color32::from_gray(120)),
        );
        ui.add_space(6.0);

        if self.listing.is_empty() {
            ui.label(
                RichText::new("Todavía ninguna.")
                    .size(12.0)
                    .color(Color32::from_gray(100)),
            );
        }

        let mut open: Option<PathBuf> = None;
        let mut pin: Option<PathBuf> = None;
        let mut forget: Option<PathBuf> = None;
        let current = self.folder.clone();

        egui::ScrollArea::vertical()
            .id_salt("places_scroll")
            .show(ui, |ui| {
                for entry in &self.listing {
                    ui.horizontal(|ui| {
                        let star = if entry.pinned { "★" } else { "☆" };
                        if ui
                            .add(egui::Button::new(star).frame(false))
                            .on_hover_text(if entry.pinned {
                                "Quitar de fijadas"
                            } else {
                                "Fijar"
                            })
                            .clicked()
                        {
                            pin = Some(entry.path.clone());
                        }
                        let selected = current.as_deref() == Some(entry.path.as_path());
                        if ui
                            .selectable_label(
                                selected,
                                RichText::new(places::label_for(&entry.path)).size(13.0),
                            )
                            .on_hover_text(places::display_path(&entry.path))
                            .clicked()
                        {
                            open = Some(entry.path.clone());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if !entry.pinned
                                && ui
                                    .add(egui::Button::new("×").frame(false))
                                    .on_hover_text("Quitar de recientes")
                                    .clicked()
                            {
                                forget = Some(entry.path.clone());
                            }
                        });
                    });
                }

                let well_known = places::well_known();
                if !well_known.is_empty() {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("EN ESTE EQUIPO")
                            .size(11.0)
                            .color(Color32::from_gray(120)),
                    );
                    ui.add_space(6.0);
                    for (label, path) in well_known {
                        let selected = current.as_deref() == Some(path.as_path());
                        if ui
                            .selectable_label(selected, RichText::new(*label).size(13.0))
                            .clicked()
                        {
                            open = Some(path.clone());
                        }
                    }
                }
            });

        if let Some(path) = pin {
            self.places.toggle_pin(&path);
            self.listing = self.places.listing();
        }
        if let Some(path) = forget {
            self.places.forget(&path);
            self.listing = self.places.listing();
        }
        if let Some(path) = open {
            self.open_folder(&path);
        }
    }

    fn draw_empty(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.3);
            ui.label(
                RichText::new("Elige una carpeta, o suelta aquí una foto o una carpeta.")
                    .size(15.0)
                    .color(Color32::from_gray(140)),
            );
            ui.add_space(18.0);

            #[cfg(windows)]
            {
                let registered = *self
                    .shell_registered
                    .get_or_insert_with(crate::shell::is_registered);
                let text = if registered {
                    "Quitar «Abrir en Lumen Viewer» del menú de carpetas"
                } else {
                    "Añadir «Abrir en Lumen Viewer» al menú de carpetas"
                };
                if ui.button(text).clicked() {
                    let outcome = if registered {
                        crate::shell::unregister()
                            .map(|_| (false, "Quitado del menú contextual.".to_string()))
                    } else {
                        crate::shell::register().map(|_| {
                            (
                                true,
                                "Añadido. En Windows 11 aparece dentro de «Mostrar más opciones»."
                                    .to_string(),
                            )
                        })
                    };
                    self.notice = Some(match outcome {
                        Ok((now_registered, message)) => {
                            self.shell_registered = Some(now_registered);
                            message
                        }
                        Err(e) => format!("No se pudo cambiar el menú: {e}"),
                    });
                }
            }
        });
    }

    /// The thumbnail grid. Returns the photo that was clicked, if any.
    fn draw_grid(&mut self, ui: &mut egui::Ui) -> Option<PathBuf> {
        if self.entries.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No hay fotos en esta carpeta.").color(Color32::from_gray(130)));
            return None;
        }

        let columns = ((ui.available_width() + CELL_GAP) / (CELL + CELL_GAP))
            .floor()
            .max(1.0) as usize;
        let rows = self.entries.len().div_ceil(columns);
        let row_height = CELL + CELL_CAPTION + CELL_GAP;

        let mut chosen = None;
        // The list is only read here, so it is moved out and put back rather than copied
        // every frame: a folder of 5,000 photos was allocating 5,000 paths per frame.
        let entries = std::mem::take(&mut self.entries);

        egui::ScrollArea::vertical()
            .id_salt("grid_scroll")
            .auto_shrink([false, false])
            // Only the rows on screen are laid out at all. Allocating a rect and an id
            // for all 5,000 cells to draw the forty that are visible is most of the cost
            // of a big folder.
            .show_rows(ui, row_height, rows, |ui, row_range| {
                for row in row_range {
                    ui.horizontal(|ui| {
                        for column in 0..columns {
                            let Some(cell) = entries.get(row * columns + column) else {
                                break;
                            };
                            if self.draw_cell(ui, cell) {
                                chosen = Some(cell.path.clone());
                            }
                        }
                    });
                }
            });

        self.entries = entries;
        chosen
    }

    /// One cell: the picture once it is ready, its name underneath. Returns true if clicked.
    fn draw_cell(&mut self, ui: &mut egui::Ui, cell: &Cell) -> bool {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(CELL, CELL + CELL_CAPTION), egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            return false;
        }
        self.want_thumb(&cell.path);

        let painter = ui.painter();
        let picture = egui::Rect::from_min_size(rect.min, Vec2::splat(CELL));
        if response.hovered() {
            painter.rect_filled(rect, 4.0, Color32::from_white_alpha(14));
        }

        let frame = self.frame;
        match self.thumbs.get_mut(&cell.path) {
            Some(Thumb::Ready {
                texture,
                last_drawn,
            }) => {
                *last_drawn = frame;
                let size = texture.resolution_vec2();
                let factor = (CELL / size.x).min(CELL / size.y);
                let at = egui::Rect::from_center_size(
                    picture.center(),
                    Vec2::new(size.x * factor, size.y * factor),
                );
                painter.image(
                    texture.id(),
                    at,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            other => {
                let shade = if matches!(other, Some(Thumb::Failed)) {
                    Color32::from_rgb(60, 32, 32)
                } else {
                    Color32::from_white_alpha(10)
                };
                painter.rect_filled(picture.shrink(10.0), 3.0, shade);
            }
        }

        painter.text(
            egui::pos2(picture.center().x, rect.max.y - 9.0),
            egui::Align2::CENTER_CENTER,
            &cell.caption,
            egui::FontId::proportional(11.0),
            Color32::from_gray(165),
        );

        response.clicked()
    }

    /// Whatever is on the clipboard: a copied file, or a screenshot's pixels.
    /// Returns `None` when there was nothing usable, leaving a message behind.
    fn paste(&mut self) -> Option<HomeAction> {
        match crate::clipboard::read() {
            Ok(crate::clipboard::Pasted::File(path)) => Some(HomeAction::OpenPhoto(path)),
            Ok(crate::clipboard::Pasted::Image(img)) => Some(HomeAction::ShowLoose(Box::new(
                loader::Photo::from_dynamic(img),
            ))),
            Err(message) => {
                self.notice = Some(message);
                None
            }
        }
    }

    /// The first thing dropped on the window this frame.
    fn take_dropped(&self, ctx: &egui::Context) -> Option<PathBuf> {
        ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()))
    }
}

// ---------------------------------------------------------------------------

fn panel_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgb(20, 20, 22))
        .inner_margin(egui::Margin::symmetric(10, 4))
}

fn ellipsize(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let keep: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{keep}…")
}

/// Ask Windows for a folder. Without a picker available the home screen still works
/// through the list, drag and drop and the context menu.
#[cfg(windows)]
fn pick_folder() -> Option<PathBuf> {
    use std::os::windows::process::CommandExt;
    // PowerShell's own folder dialog, so no extra dependency is pulled in for one button.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         if ($d.ShowDialog() -eq 'OK') { [Console]::Out.Write($d.SelectedPath) }";
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

#[cfg(not(windows))]
fn pick_folder() -> Option<PathBuf> {
    None
}

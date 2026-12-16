//! The strip of small pictures above the bar: the folder you are in, at a glance.
//!
//! The original has no such thing — its viewer shows one photo and nothing else, and the
//! row of thumbnails people remember belonged to the organiser. This is an addition, so
//! it is built to stay out of the way: it appears and hides with the action bar, it only
//! decodes the few pictures actually on screen, and it never touches the disk for a
//! photo the main viewer has already read.

use crate::loader::{self, Photo};
use eframe::egui;
use egui::{Color32, Rect, Stroke, StrokeKind, Vec2};
use image::RgbaImage;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Height of the strip, and the longest side of the pictures in it.
pub const STRIP_HEIGHT: f32 = 64.0;
const CELL: f32 = 56.0;
const GAP: f32 = 4.0;
/// Pixels asked of the decoder, a little over the drawn size so it stays sharp.
const THUMB: u32 = 128;
/// Most pictures kept at once. The strip only ever shows a couple of dozen.
const MAX_KEPT: usize = 160;

enum Slide {
    Pending,
    Ready(egui::TextureHandle),
    Failed,
}

pub struct Strip {
    slides: HashMap<PathBuf, Slide>,
    requests: Sender<PathBuf>,
    results: Receiver<(PathBuf, Option<RgbaImage>)>,
    /// How far along the strip is scrolled, in pixels.
    offset: f32,
    /// True while `offset` is still easing towards where it should be.
    sliding: bool,
}

impl Strip {
    pub fn new() -> Self {
        let (req_tx, req_rx) = channel::<PathBuf>();
        let (res_tx, res_rx) = channel::<(PathBuf, Option<RgbaImage>)>();
        std::thread::spawn(move || {
            while let Ok(path) = req_rx.recv() {
                let small = loader::load(&path).ok().map(|photo| shrink(&photo));
                if res_tx.send((path, small)).is_err() {
                    break;
                }
            }
        });
        Self {
            slides: HashMap::new(),
            requests: req_tx,
            results: res_rx,
            offset: 0.0,
            sliding: false,
        }
    }

    /// Forget everything: a different folder, or one whose contents changed.
    pub fn clear(&mut self) {
        self.slides.clear();
        self.offset = 0.0;
        self.sliding = false;
    }

    /// Whether the strip still has work that needs another frame: a thumbnail on its
    /// way, or the slide to the photo that is open. Without the second, stepping through
    /// a folder with the arrow keys left the strip stopped part-way whenever the bar was
    /// not already asking for frames of its own.
    pub fn waiting(&self) -> bool {
        self.slides.values().any(|s| matches!(s, Slide::Pending)) || self.sliding
    }

    fn pump(&mut self, ctx: &egui::Context) {
        while let Ok((path, small)) = self.results.try_recv() {
            let slide = match small {
                Some(rgba) => {
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    Slide::Ready(ctx.load_texture(
                        format!("strip:{}", path.to_string_lossy()),
                        image,
                        egui::TextureOptions::LINEAR,
                    ))
                }
                None => Slide::Failed,
            };
            self.slides.insert(path, slide);
        }
        // Over the cap, give back the pictures already decoded and keep the ones still
        // in flight: clearing the lot threw away the `Pending` markers too, so every
        // visible thumbnail was queued and decoded a second time.
        if self.slides.len() > MAX_KEPT {
            self.slides
                .retain(|_, slide| matches!(slide, Slide::Pending));
        }
    }

    /// Ask for one picture, at most once.
    fn want(&mut self, path: &Path) {
        if self.slides.contains_key(path) {
            return;
        }
        self.slides.insert(path.to_path_buf(), Slide::Pending);
        let _ = self.requests.send(path.to_path_buf());
    }

    /// Draw the strip and say which photo was clicked, if any.
    ///
    /// `index` is the photo being shown, so it can be marked and kept in view.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        area: Rect,
        files: &[PathBuf],
        index: usize,
        fade: f32,
        interactive: bool,
    ) -> Option<usize> {
        self.pump(ctx);
        if files.len() < 2 {
            return None; // Nothing to move between.
        }

        let painter = ui.painter().clone();
        painter.rect_filled(area, 0.0, Color32::from_black_alpha((120.0 * fade) as u8));

        let step = CELL + GAP;
        // Keep the open photo centred, so moving through the folder slides the strip
        // under a fixed marker rather than making the eye chase it.
        let wanted = index as f32 * step + CELL * 0.5 - area.width() * 0.5;
        let widest = (files.len() as f32 * step - area.width()).max(0.0);
        let target = wanted.clamp(0.0, widest);
        // Ease towards it so a key press does not snap the whole strip across.
        self.offset += (target - self.offset) * 0.25;
        self.sliding = (target - self.offset).abs() >= 0.5;
        if !self.sliding {
            self.offset = target;
        }

        let first = ((self.offset / step).floor() as usize).min(files.len().saturating_sub(1));
        let visible = (area.width() / step).ceil() as usize + 2;
        let mut chosen = None;

        for i in first..(first + visible).min(files.len()) {
            let x = area.left() + i as f32 * step - self.offset;
            let cell = Rect::from_min_size(
                egui::pos2(x, area.center().y - CELL * 0.5),
                Vec2::splat(CELL),
            );
            if !area.intersects(cell) {
                continue;
            }
            self.want(&files[i]);

            if interactive {
                let response = ui.interact(
                    cell,
                    egui::Id::unique(("lumen-strip", i)),
                    egui::Sense::click(),
                );
                if response.clicked() {
                    chosen = Some(i);
                }
                if response.hovered() {
                    painter.rect_filled(cell, 3.0, Color32::from_white_alpha((40.0 * fade) as u8));
                }
            }

            match self.slides.get(&files[i]) {
                Some(Slide::Ready(texture)) => {
                    let size = texture.resolution_vec2();
                    let factor = (CELL / size.x).min(CELL / size.y);
                    let at = Rect::from_center_size(
                        cell.center(),
                        Vec2::new(size.x * factor, size.y * factor),
                    );
                    painter.image(
                        texture.id(),
                        at,
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::from_white_alpha((255.0 * fade) as u8),
                    );
                }
                Some(Slide::Failed) => {
                    painter.rect_filled(
                        cell.shrink(8.0),
                        2.0,
                        Color32::from_rgba_unmultiplied(70, 38, 38, (180.0 * fade) as u8),
                    );
                }
                _ => {
                    painter.rect_filled(
                        cell.shrink(8.0),
                        2.0,
                        Color32::from_white_alpha((14.0 * fade) as u8),
                    );
                }
            }

            // The one on screen gets a ring; the rest are dimmed a little so it stands
            // out without the strip turning into a row of highlights.
            if i == index {
                painter.rect_stroke(
                    cell,
                    3.0,
                    Stroke::new(2.0, Color32::from_white_alpha((235.0 * fade) as u8)),
                    StrokeKind::Outside,
                );
            } else {
                painter.rect_filled(cell, 3.0, Color32::from_black_alpha((70.0 * fade) as u8));
            }
        }

        chosen
    }
}

fn shrink(photo: &Photo) -> RgbaImage {
    let longest = photo.width.max(photo.height).max(1);
    let factor = THUMB as f32 / longest as f32;
    if factor >= 1.0 {
        return photo.rgba.clone();
    }
    let w = ((photo.width as f32 * factor).round() as u32).max(1);
    let h = ((photo.height as f32 * factor).round() as u32).max(1);
    loader::quality_resize(&photo.rgba, w, h)
}

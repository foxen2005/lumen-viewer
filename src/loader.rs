//! Reading photos: the folder list, decoding, EXIF orientation and quality downscaling.

use image::{DynamicImage, RgbaImage, imageops::FilterType};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// Photographs, as the original's own extension table carries them (0x758f40 / 0x759ce0).
pub const SUPPORTED: [&str; 8] = ["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff"];

pub fn is_supported(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let ext = ext.to_ascii_lowercase();
            SUPPORTED.contains(&ext.as_str())
                || crate::formats::family_of(path).is_some()
                || crate::wic::handles(path)
        }
        None => false,
    }
}

pub struct Photo {
    pub rgba: RgbaImage,
    pub width: u32,
    pub height: u32,
}

impl Photo {
    pub fn from_dynamic(img: DynamicImage) -> Self {
        let rgba = img.into_rgba8();
        let (width, height) = (rgba.width(), rgba.height());
        Self {
            rgba,
            width,
            height,
        }
    }
}

/// Every readable photo in the folder of `start`, sorted by name (case-insensitive).
pub fn folder_list(start: &Path) -> Vec<PathBuf> {
    let Some(dir) = start.parent() else {
        return vec![start.to_path_buf()];
    };
    let mut files: Vec<PathBuf> = match std::fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_supported(p))
            .collect(),
        Err(_) => vec![start.to_path_buf()],
    };
    files.sort_by_key(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_lowercase()
    });
    if files.is_empty() {
        files.push(start.to_path_buf());
    }
    files
}

/// EXIF orientation tag, 1..8, defaulting to 1 when there is none.
pub fn exif_orientation(path: &Path) -> u32 {
    let Ok(file) = std::fs::File::open(path) else {
        return 1;
    };
    let mut reader = std::io::BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return 1;
    };
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1)
}

pub fn apply_orientation(img: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

pub fn load(path: &Path) -> Result<Photo, String> {
    // Photoshop, Illustrator and camera raw each need their own way in; everything
    // else is a photograph the `image` crate opens directly.
    if let Some(family) = crate::formats::family_of(path) {
        return crate::formats::load(path, family);
    }
    if crate::wic::handles(path) {
        return crate::wic::load(path);
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let img = reader.decode().map_err(|e| e.to_string())?;
    let img = apply_orientation(img, exif_orientation(path));
    Ok(Photo::from_dynamic(img))
}

/// Downscale with a good filter. Very large reductions go through a cheap halving pass
/// first, so a 24 MP photo still lands on screen quickly without turning into aliasing.
pub fn quality_resize(src: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let width = width.max(1);
    let height = height.max(1);
    if src.width() == width && src.height() == height {
        return src.clone();
    }
    if src.width() / width >= 4 {
        let mid_w = (width * 2).min(src.width());
        let mid_h = (height * 2).min(src.height());
        let staged = image::imageops::resize(src, mid_w, mid_h, FilterType::Triangle);
        return image::imageops::resize(&staged, width, height, FilterType::CatmullRom);
    }
    image::imageops::resize(src, width, height, FilterType::CatmullRom)
}

/// A worker thread that decodes photos so the window never waits on a disk read.
/// It is what makes the next and previous photo appear at once.
pub struct Preloader {
    requests: Sender<PathBuf>,
    results: Receiver<(PathBuf, Result<Arc<Photo>, String>)>,
}

impl Preloader {
    pub fn new() -> Self {
        let (req_tx, req_rx) = channel::<PathBuf>();
        let (res_tx, res_rx) = channel::<(PathBuf, Result<Arc<Photo>, String>)>();
        std::thread::spawn(move || {
            while let Ok(path) = req_rx.recv() {
                let outcome = load(&path).map(Arc::new);
                if res_tx.send((path, outcome)).is_err() {
                    break;
                }
            }
        });
        Self {
            requests: req_tx,
            results: res_rx,
        }
    }

    pub fn request(&self, path: PathBuf) {
        let _ = self.requests.send(path);
    }

    pub fn poll(&self) -> Option<(PathBuf, Result<Arc<Photo>, String>)> {
        self.results.try_recv().ok()
    }
}

/// A stand-in photo for `--screenshot` when no file was given: simple shapes and a
/// gradient, so nothing of anyone else's artwork is needed.
pub fn placeholder_photo(width: u32, height: u32) -> Photo {
    let mut rgba = RgbaImage::new(width, height);
    let (fw, fh) = (width as f32, height as f32);
    for (x, y, px) in rgba.enumerate_pixels_mut() {
        let u = x as f32 / fw;
        let v = y as f32 / fh;
        let r = (40.0 + 150.0 * u) as u8;
        let g = (70.0 + 120.0 * v) as u8;
        let b = (150.0 + 90.0 * (1.0 - u * v)) as u8;
        *px = image::Rgba([r, g, b, 255]);
    }
    // A horizon and a sun, drawn with plain arithmetic.
    let horizon = (height as f32 * 0.68) as u32;
    for y in horizon..height {
        let t = (y - horizon) as f32 / (height - horizon).max(1) as f32;
        for x in 0..width {
            let u = x as f32 / fw;
            let px = rgba.get_pixel_mut(x, y);
            let r = (120.0 + 70.0 * t + 20.0 * u) as u8;
            let g = (95.0 + 60.0 * t) as u8;
            let b = (70.0 + 40.0 * (1.0 - t)) as u8;
            *px = image::Rgba([r, g, b, 255]);
        }
    }
    let (cx, cy, rad) = (fw * 0.3, fh * 0.32, fh * 0.12);
    for y in 0..height {
        for x in 0..width {
            let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
            if d < rad {
                *rgba.get_pixel_mut(x, y) = image::Rgba([255, 226, 150, 255]);
            }
        }
    }
    Photo {
        width,
        height,
        rgba,
    }
}

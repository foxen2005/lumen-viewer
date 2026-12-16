//! Reading photos: the folder list, decoding, EXIF orientation and quality downscaling.

use image::{DynamicImage, RgbaImage, imageops::FilterType};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

/// One way of turning a file into a picture.
///
/// Everything the viewer can open is one of these plus the `image` crate, which is the
/// fallback for ordinary photographs. Keeping the extensions, the function and the EXIF
/// rule in a single row is what stops the three from drifting apart: adding a format is
/// one entry here, not an extension table in one module, a variant in a second and a
/// `match` arm in a third.
pub struct Decoder {
    /// Lower-case extensions this one claims.
    pub extensions: &'static [&'static str],
    pub decode: fn(&Path) -> Result<DynamicImage, String>,
    /// Whether the result still needs the file's EXIF rotation applied. A Photoshop
    /// composite and an Illustrator page are already the right way up; a camera's
    /// embedded preview is not.
    pub honours_exif: bool,
}

/// Checked in order, before the `image` crate gets a look in. Order matters only where
/// two rows could claim the same extension, and none do.
static DECODERS: &[Decoder] = &[
    Decoder {
        extensions: &crate::formats::PSD,
        decode: crate::formats::psd_composite,
        honours_exif: false,
    },
    Decoder {
        extensions: &crate::formats::ILLUSTRATOR,
        decode: crate::formats::illustrator_first_page,
        honours_exif: false,
    },
    Decoder {
        extensions: &crate::formats::RAW,
        decode: crate::formats::raw_embedded_preview,
        honours_exif: true,
    },
    Decoder {
        extensions: &crate::wic::WIC_FORMATS,
        decode: crate::wic::decode,
        honours_exif: true,
    },
];

/// The extension, lower-cased once, so the tables below are not each re-lowering it.
fn extension_of(path: &Path) -> Option<String> {
    Some(path.extension()?.to_str()?.to_ascii_lowercase())
}

fn decoder_for(path: &Path) -> Option<&'static Decoder> {
    let ext = extension_of(path)?;
    DECODERS
        .iter()
        .find(|d| d.extensions.contains(&ext.as_str()))
}

/// Whether this file is worth offering at all: one of the decoders above claims it, or
/// the `image` crate recognises the extension. Asking `image` beats keeping a list of
/// its formats, which only drifts as the crate gains more.
pub fn is_supported(path: &Path) -> bool {
    if path.extension().is_none() {
        return false;
    }
    decoder_for(path).is_some() || image::ImageFormat::from_path(path).is_ok()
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

/// Every readable photo in a folder, sorted by name, case ignored.
///
/// This is the one place that order is decided. The viewer walks this list with the
/// arrow keys and the launcher lays the same list out as a grid; two copies of the rule
/// would eventually disagree about what "next" means.
pub fn photos_in(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        // `read_dir` already knows whether this is a file, so asking the filesystem
        // again with `is_file()` would be one extra syscall per entry.
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| is_supported(p))
        .collect();
    // Cached, so the lower-cased name is built once per file instead of once per
    // comparison: a 5,000-photo folder is tens of thousands of comparisons.
    files.sort_by_cached_key(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_lowercase()
    });
    files
}

/// The photos beside `start`, for walking the folder a photo was opened from. The photo
/// itself is the answer when its folder cannot be read or holds nothing else.
pub fn folder_list(start: &Path) -> Vec<PathBuf> {
    let files = match start.parent() {
        Some(dir) => photos_in(dir),
        None => Vec::new(),
    };
    if files.is_empty() {
        return vec![start.to_path_buf()];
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

/// Read a file into a picture. This is the only place a `Photo` is built, and the only
/// place EXIF rotation is applied, so a new decoder cannot forget either.
pub fn load(path: &Path) -> Result<Photo, String> {
    let (img, honours_exif) = match decoder_for(path) {
        Some(decoder) => ((decoder.decode)(path)?, decoder.honours_exif),
        None => (decode_with_image_crate(path)?, true),
    };
    let img = if honours_exif {
        apply_orientation(img, exif_orientation(path))
    } else {
        img
    };
    Ok(Photo::from_dynamic(img))
}

/// Read a file *small*, for the strip of pictures, without paying for the whole thing.
///
/// Decoding a 24 MP photograph to draw it 56 pixels wide is most of why the strip used
/// to crawl. Almost every file already carries a small version of itself, so that is
/// taken when it is there and big enough:
///
/// * a photograph from a camera or a phone keeps a thumbnail inside its EXIF block,
///   usually 160 px — already the right size, and it costs a few hundred microseconds;
/// * a raw file has a thumbnail of its own, far smaller than the full-size preview the
///   viewer proper uses;
/// * a Photoshop document has the preview written into its image resources.
///
/// Only when none of those is there does this fall back to reading the whole file.
pub fn load_preview(path: &Path, max_side: u32) -> Result<Photo, String> {
    if let Some(small) = exif_thumbnail(path, max_side) {
        return Ok(Photo::from_dynamic(small));
    }
    if let Some(small) = crate::formats::small_preview(path, max_side) {
        return Ok(Photo::from_dynamic(small));
    }
    load(path)
}

/// The thumbnail a camera stored in the file's EXIF block, if it is there and no smaller
/// than what is being asked for. Its offset is counted from the start of the TIFF block,
/// which is exactly what `Exif::buf` hands back.
fn exif_thumbnail(path: &Path, max_side: u32) -> Option<DynamicImage> {
    // Only these ever carry one. Opening a PNG to look for an EXIF thumbnail is pure
    // loss — measured at about 5 % on a folder of them — so it is not attempted.
    const CARRIES_EXIF: [&str; 4] = ["jpg", "jpeg", "tif", "tiff"];
    let ext = extension_of(path)?;
    if !CARRIES_EXIF.contains(&ext.as_str()) && !crate::formats::RAW.contains(&ext.as_str()) {
        return None;
    }

    let file = std::fs::File::open(path).ok()?;
    let mut reader = std::io::BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;

    let offset = exif
        .get_field(exif::Tag::JPEGInterchangeFormat, exif::In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;
    let length = exif
        .get_field(exif::Tag::JPEGInterchangeFormatLength, exif::In::THUMBNAIL)?
        .value
        .get_uint(0)? as usize;

    let bytes = exif.buf().get(offset..offset.checked_add(length)?)?;
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).ok()?;
    if img.width().max(img.height()) < max_side {
        return None; // Too coarse to draw at the size wanted; read the file properly.
    }
    Some(apply_orientation(img, exif_orientation(path)))
}

/// The fallback: ordinary photographs, JPEG through TIFF.
fn decode_with_image_crate(path: &Path) -> Result<DynamicImage, String> {
    let reader = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    reader.decode().map_err(|e| e.to_string())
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

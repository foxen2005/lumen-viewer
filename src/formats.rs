//! Flat, read-only views of files the `image` crate cannot open on its own:
//! Photoshop documents, Illustrator artwork and camera raw.
//!
//! None of these is edited or re-saved. Each one is reduced to a single picture,
//! the way the file itself already stores it:
//!
//! * **PSD / PSB** — Photoshop writes a flattened composite of the whole document
//!   alongside the layers whenever "Maximize compatibility" is on. That composite is
//!   what is shown; layers are never rendered. With that option off there is no
//!   composite in the file and nothing can be shown.
//! * **AI** — an Illustrator file saved with "Create PDF Compatible File" *is* a PDF,
//!   so its first page is rendered with PDFium. Without that option, or in older
//!   PostScript-era files, there is no PDF inside and the file cannot be shown.
//! * **Camera raw** — the full-size JPEG the camera embedded is used, not a
//!   demosaic of the sensor data. It carries the camera's own colour and is what
//!   makes a 45 MP raw open at once instead of after a second of processing.

use image::DynamicImage;
use std::path::Path;

/// Photoshop documents.
pub const PSD: [&str; 2] = ["psd", "psb"];
/// Illustrator artwork.
pub const ILLUSTRATOR: [&str; 1] = ["ai"];
/// Camera raw, as carried by the decoders rawler ships.
pub const RAW: [&str; 14] = [
    "cr2", "cr3", "crw", // Canon
    "nef", "nrw", // Nikon
    "arw", "srf", "sr2", // Sony
    "raf", // Fujifilm
    "orf", // Olympus
    "rw2", // Panasonic
    "pef", // Pentax
    "dng", // Adobe / Leica / drones
    "iiq", // Phase One
];

/// A small version of one of these files, when the file already holds one, for drawing
/// at thumbnail size. `None` means there is no shortcut and the whole thing must be read.
///
/// A raw file keeps a thumbnail as well as the full-size preview the viewer proper uses,
/// and a Photoshop document keeps one in its image resources — taking either is orders of
/// magnitude cheaper than the real decode. Illustrator has no such shortcut: its preview
/// has to be rendered.
pub fn small_preview(path: &Path, max_side: u32) -> Option<DynamicImage> {
    match family_of(path)? {
        Family::Raw => {
            use rawler::decoders::RawDecodeParams;
            use rawler::rawsource::RawSource;
            let source = RawSource::new(path).ok()?;
            let decoder = rawler::get_decoder(&source).ok()?;
            let params = RawDecodeParams::default();
            let img = decoder.thumbnail_image(&source, &params).ok()??;
            (img.width().max(img.height()) >= max_side).then(|| {
                crate::loader::apply_orientation(img, crate::loader::exif_orientation(path))
            })
        }
        Family::Psd => {
            // Only the head of the file: the preview lives in the image resources, which
            // sit right after the header, long before the layers and the composite.
            // Reading the whole document to find it made this slower than the real
            // decode on a 20 MB file, which is the opposite of the point.
            let bytes = read_head_through_resources(path)?;
            let img = embedded_thumbnail(&bytes)?;
            (img.width().max(img.height()) >= max_side).then_some(img)
        }
        Family::Illustrator => None,
    }
}

/// Which family an extension belongs to, for the shortcut above. The decoder table in
/// `loader` is what decides how a file is actually read.
#[derive(Clone, Copy)]
enum Family {
    Psd,
    Illustrator,
    Raw,
}

fn family_of(path: &Path) -> Option<Family> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let ext = ext.as_str();
    if PSD.contains(&ext) {
        Some(Family::Psd)
    } else if ILLUSTRATOR.contains(&ext) {
        Some(Family::Illustrator)
    } else if RAW.contains(&ext) {
        Some(Family::Raw)
    } else {
        None
    }
}

// Each of the three below is one row of `loader::DECODERS`, which is what decides when
// it is called and whether its result still needs the EXIF rotation.

// ---------------------------------------------------------------------------
// Photoshop
// ---------------------------------------------------------------------------

/// Refuse a Photoshop file this big rather than try. `read_psd` works on a slice, so the
/// whole document has to be in memory before anything can be skipped; a 6 GB PSB would
/// otherwise take the machine down instead of saying no.
const PSD_SIZE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;

pub fn psd_composite(path: &Path) -> Result<DynamicImage, String> {
    if let Ok(meta) = std::fs::metadata(path)
        && meta.len() > PSD_SIZE_LIMIT
    {
        return Err(format!(
            "Este documento de Photoshop pesa {:.1} GB. Para mostrarlo habría que \
                 cargarlo entero en memoria, así que este visor no lo intenta.",
            meta.len() as f64 / 1_073_741_824.0
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;

    // Only the composite is wanted, so the layers are skipped: a 2 GB layered file
    // then costs about as much as the flat picture it contains.
    let options = ag_psd::psd::ReadOptions {
        skip_layer_image_data: Some(true),
        skip_linked_files_data: Some(true),
        ..Default::default()
    };

    let doc = match ag_psd::read_psd(&bytes, &options) {
        Ok(doc) => doc,
        // A document this reader will not take at all — CMYK, Lab and duotone are the
        // common ones, and most print work is CMYK. Photoshop stores a small RGB
        // preview inside every file it writes, whatever the colour mode, so there is
        // still something to show. It is a preview, and the caption says so.
        Err(why) => {
            return embedded_thumbnail(&bytes)
                .ok_or_else(|| format!("Photoshop: no se pudo leer el documento ({why:?})"));
        }
    };

    match doc.canvas.or(doc.image_data) {
        Some(pixels) => rgba_from_parts(pixels.width, pixels.height, pixels.data, "Photoshop"),
        // No flattened composite in the file. The preview is the last resort here too.
        None => embedded_thumbnail(&bytes).ok_or_else(|| {
            "Este PSD no trae la composición aplanada. Photoshop solo la guarda con \
             «Maximizar compatibilidad» activado; sin ella el archivo únicamente contiene \
             capas sueltas y no hay nada que mostrar."
                .to_string()
        }),
    }
}

/// The RGB preview Photoshop writes into every document, as image resource 1036 (or
/// 1033 in files from Photoshop 4). It is small — a couple of hundred pixels — but it
/// is there even when the document itself cannot be read.
///
/// The file's layout, in order: a 26-byte header, then colour mode data and then the
/// image resources, each section preceded by its length. Each resource is `8BIM`, a
/// two-byte id, a Pascal-style name padded to an even length, and its data, also padded.
/// Just enough of a Photoshop file to hold its image resources: the 26-byte header, the
/// colour mode block and the resources themselves, each preceded by its length. For a
/// 20 MB document that is a few tens of kilobytes instead of all of it.
fn read_head_through_resources(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;

    /// A sanity bound. Real resource blocks are tiny; anything claiming more than this
    /// is either not a Photoshop file or not worth reading for a thumbnail.
    const RESOURCES_LIMIT: usize = 32 * 1024 * 1024;

    let mut file = std::fs::File::open(path).ok()?;

    let mut header = [0u8; 30]; // 26-byte header plus the colour mode length
    file.read_exact(&mut header).ok()?;
    if &header[0..4] != b"8BPS" {
        return None;
    }
    let colour_mode_length = u32::from_be_bytes(header[26..30].try_into().ok()?) as usize;

    let mut skipped = vec![0u8; colour_mode_length];
    file.read_exact(&mut skipped).ok()?;

    let mut resources_length = [0u8; 4];
    file.read_exact(&mut resources_length).ok()?;
    let resources_length = u32::from_be_bytes(resources_length) as usize;
    if resources_length > RESOURCES_LIMIT {
        return None;
    }
    let mut resources = vec![0u8; resources_length];
    file.read_exact(&mut resources).ok()?;

    // Rebuilt in the layout `embedded_thumbnail` walks, so it needs no second version.
    let mut head = Vec::with_capacity(30 + colour_mode_length + 4 + resources_length);
    head.extend_from_slice(&header);
    head.extend_from_slice(&skipped);
    head.extend_from_slice(&(resources_length as u32).to_be_bytes());
    head.extend_from_slice(&resources);
    Some(head)
}

fn embedded_thumbnail(bytes: &[u8]) -> Option<DynamicImage> {
    fn u32_at(bytes: &[u8], at: usize) -> Option<usize> {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(four) as usize)
    }

    let colour_mode_length = u32_at(bytes, 26)?;
    let resources_at = 26 + 4 + colour_mode_length;
    let resources_length = u32_at(bytes, resources_at)?;
    let mut at = resources_at + 4;
    let end = (at + resources_length).min(bytes.len());

    while at + 12 <= end {
        if &bytes.get(at..at + 4)? != b"8BIM" {
            return None; // Out of step with the file; guessing further is not useful.
        }
        let id = u16::from_be_bytes(bytes.get(at + 4..at + 6)?.try_into().ok()?);
        // The name is a length byte plus that many bytes, the pair padded to even.
        let name_length = *bytes.get(at + 6)? as usize;
        let name_span = (1 + name_length).next_multiple_of(2);
        let size_at = at + 6 + name_span;
        let size = u32_at(bytes, size_at)?;
        let data_at = size_at + 4;

        // 1036 is the modern thumbnail, 1033 the Photoshop 4 one; both start with the
        // same 28-byte descriptor, and format 1 means the rest is a JPEG.
        if (id == 1036 || id == 1033) && size > 28 {
            let format = u32_at(bytes, data_at)?;
            if format == 1 {
                let jpeg = bytes.get(data_at + 28..data_at + size)?;
                return image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg).ok();
            }
        }

        at = data_at + size.next_multiple_of(2);
    }
    None
}

// ---------------------------------------------------------------------------
// Illustrator
// ---------------------------------------------------------------------------

/// How wide an .ai page is rendered. Illustrator art is vector, so this is a choice,
/// not a property of the file; it is generous enough to zoom into a little.
const AI_RENDER_WIDTH: i32 = 2000;

/// PDFium, bound once. `None` means the library is not on this machine, which is a
/// settled fact for the life of the process: there is no point asking again per file.
fn pdfium() -> Option<&'static pdfium_render::prelude::Pdfium> {
    use pdfium_render::prelude::Pdfium;
    use std::sync::OnceLock;
    static PDFIUM: OnceLock<Option<Pdfium>> = OnceLock::new();
    PDFIUM
        .get_or_init(|| {
            // Beside the executable first, so the viewer can be carried around as a
            // folder; then whatever the system already has.
            let beside_exe = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
                .and_then(|dir| {
                    Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir)).ok()
                });
            beside_exe
                .or_else(|| Pdfium::bind_to_system_library().ok())
                .map(Pdfium::new)
        })
        .as_ref()
}

pub fn illustrator_first_page(path: &Path) -> Result<DynamicImage, String> {
    use pdfium_render::prelude::*;

    // Loading the library means a DLL load and symbol resolution, so it is done once
    // for the life of the process rather than once per file: thumbnailing a folder of
    // Illustrator artwork used to pay for it on every one.
    let pdfium = pdfium().ok_or_else(|| {
        "Para abrir archivos .ai hace falta pdfium.dll junto al ejecutable. \
         Los .ai son PDF por dentro y se dibujan con esa biblioteca."
            .to_string()
    })?;

    let document = pdfium.load_pdf_from_file(path, None).map_err(|_| {
        "Illustrator: este .ai no trae PDF dentro. Illustrator solo lo incluye con \
         «Crear archivo PDF compatible» activado; los .ai antiguos basados en PostScript \
         tampoco lo traen."
            .to_string()
    })?;

    let page = document
        .pages()
        .first()
        .map_err(|_| "Illustrator: el archivo no tiene ninguna página.".to_string())?;

    let config = PdfRenderConfig::new().set_target_width(AI_RENDER_WIDTH);
    let rendered = page
        .render_with_config(&config)
        .map_err(|e| format!("Illustrator: no se pudo dibujar la página ({e:?})"))?;

    rendered
        .as_image()
        .map_err(|e| format!("Illustrator: no se pudo convertir la página ({e:?})"))
}

// ---------------------------------------------------------------------------
// Camera raw
// ---------------------------------------------------------------------------

pub fn raw_embedded_preview(path: &Path) -> Result<DynamicImage, String> {
    use rawler::decoders::RawDecodeParams;
    use rawler::rawsource::RawSource;

    let source = RawSource::new(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    let decoder = rawler::get_decoder(&source)
        .map_err(|e| format!("RAW: cámara o formato no reconocido ({e})"))?;
    let params = RawDecodeParams::default();

    // The camera writes more than one picture into a raw file: a full-size JPEG, a
    // smaller preview and a thumbnail. Take the largest that is actually there, and stop
    // at the first that works — decoding all three would throw away the reason for using
    // the embedded picture in the first place.
    if let Ok(Some(img)) = decoder.full_image(&source, &params) {
        return Ok(img);
    }
    if let Ok(Some(img)) = decoder.preview_image(&source, &params) {
        return Ok(img);
    }
    if let Ok(Some(img)) = decoder.thumbnail_image(&source, &params) {
        return Ok(img);
    }

    Err(
        "RAW: este archivo no trae ninguna vista previa incrustada, y revelar los datos \
         del sensor no es algo que haga un visor."
            .to_string(),
    )
}

// ---------------------------------------------------------------------------

/// Turn a width, a height and RGBA8 bytes into a picture, checking that the three agree.
fn rgba_from_parts(
    width: u32,
    height: u32,
    mut data: Vec<u8>,
    what: &str,
) -> Result<DynamicImage, String> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| format!("{what}: medidas imposibles ({width}×{height})"))?;
    if data.len() < expected {
        return Err(format!(
            "{what}: la imagen viene incompleta ({} bytes para {width}×{height})",
            data.len()
        ));
    }
    data.truncate(expected);
    let buffer = image::RgbaImage::from_raw(width, height, data)
        .ok_or_else(|| format!("{what}: no se pudo armar la imagen"))?;
    Ok(DynamicImage::ImageRgba8(buffer))
}

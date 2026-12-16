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

use crate::loader::Photo;
use image::DynamicImage;
use std::path::Path;

/// Extensions handled here, each with the family it belongs to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Psd,
    Illustrator,
    Raw,
}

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

/// Which family an extension belongs to, if any.
pub fn family_of(path: &Path) -> Option<Family> {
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

/// Decode one of these files into a picture, or say plainly why it cannot be shown.
pub fn load(path: &Path, family: Family) -> Result<Photo, String> {
    let img = match family {
        Family::Psd => psd_composite(path),
        Family::Illustrator => illustrator_first_page(path),
        // A raw file carries EXIF like any photograph, and the preview the camera
        // embedded is stored unrotated, so the tag still has to be honoured.
        Family::Raw => raw_embedded_preview(path).map(|img| {
            crate::loader::apply_orientation(img, crate::loader::exif_orientation(path))
        }),
    }?;
    Ok(Photo::from_dynamic(img))
}

// ---------------------------------------------------------------------------
// Photoshop
// ---------------------------------------------------------------------------

/// Refuse a Photoshop file this big rather than try. `read_psd` works on a slice, so the
/// whole document has to be in memory before anything can be skipped; a 6 GB PSB would
/// otherwise take the machine down instead of saying no.
const PSD_SIZE_LIMIT: u64 = 4 * 1024 * 1024 * 1024;

fn psd_composite(path: &Path) -> Result<DynamicImage, String> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > PSD_SIZE_LIMIT {
            return Err(format!(
                "Este documento de Photoshop pesa {:.1} GB. Para mostrarlo habría que \
                 cargarlo entero en memoria, así que este visor no lo intenta.",
                meta.len() as f64 / 1_073_741_824.0
            ));
        }
    }
    let bytes = std::fs::read(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;

    // Only the composite is wanted, so the layers are skipped: a 2 GB layered file
    // then costs about as much as the flat picture it contains.
    let options = ag_psd::psd::ReadOptions {
        skip_layer_image_data: Some(true),
        skip_linked_files_data: Some(true),
        ..Default::default()
    };

    let doc = ag_psd::read_psd(&bytes, &options)
        .map_err(|e| format!("Photoshop: no se pudo leer el documento ({e:?})"))?;

    let pixels = doc.canvas.or(doc.image_data).ok_or_else(|| {
        "Este PSD no trae la composición aplanada. Photoshop solo la guarda con \
         «Maximizar compatibilidad» activado; sin ella el archivo únicamente contiene \
         capas sueltas y no hay nada que mostrar."
            .to_string()
    })?;

    rgba_from_parts(pixels.width, pixels.height, pixels.data, "Photoshop")
}

// ---------------------------------------------------------------------------
// Illustrator
// ---------------------------------------------------------------------------

/// How wide an .ai page is rendered. Illustrator art is vector, so this is a choice,
/// not a property of the file; it is generous enough to zoom into a little.
const AI_RENDER_WIDTH: i32 = 2000;

fn illustrator_first_page(path: &Path) -> Result<DynamicImage, String> {
    use pdfium_render::prelude::*;

    // pdfium.dll next to the executable wins, so the viewer can be carried around as a
    // folder; otherwise whatever the system already has is used.
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
        .and_then(|dir| {
            Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir)).ok()
        });

    let bindings = match beside_exe {
        Some(bindings) => bindings,
        None => Pdfium::bind_to_system_library().map_err(|_| {
            "Para abrir archivos .ai hace falta pdfium.dll junto al ejecutable. \
             Los .ai son PDF por dentro y se dibujan con esa biblioteca."
                .to_string()
        })?,
    };

    let pdfium = Pdfium::new(bindings);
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

fn raw_embedded_preview(path: &Path) -> Result<DynamicImage, String> {
    use rawler::decoders::RawDecodeParams;
    use rawler::rawsource::RawSource;

    let source = RawSource::new(path).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    let decoder = rawler::get_decoder(&source)
        .map_err(|e| format!("RAW: cámara o formato no reconocido ({e})"))?;
    let params = RawDecodeParams::default();

    // The camera writes more than one picture into a raw file: a full-size JPEG, a
    // smaller preview and a thumbnail. Take the largest that is actually there — and
    // stop at the first one that works, or the point of using the embedded picture is
    // lost to decoding the other two as well.
    type Attempt<'a> = &'a dyn Fn() -> rawler::Result<Option<DynamicImage>>;
    let attempts: [Attempt; 3] = [
        &|| decoder.full_image(&source, &params),
        &|| decoder.preview_image(&source, &params),
        &|| decoder.thumbnail_image(&source, &params),
    ];
    for attempt in attempts {
        if let Ok(Some(img)) = attempt() {
            return Ok(img);
        }
    }

    Err("RAW: este archivo no trae ninguna vista previa incrustada, y revelar los datos \
         del sensor no es algo que haga un visor."
        .to_string())
}

// ---------------------------------------------------------------------------

/// Turn a width, a height and RGBA8 bytes into a picture, checking that the three agree.
fn rgba_from_parts(
    width: u32,
    height: u32,
    data: Vec<u8>,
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
    let mut data = data;
    data.truncate(expected);
    let buffer = image::RgbaImage::from_raw(width, height, data)
        .ok_or_else(|| format!("{what}: no se pudo armar la imagen"))?;
    Ok(DynamicImage::ImageRgba8(buffer))
}

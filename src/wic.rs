//! HEIC and AVIF through Windows' own imaging component (WIC).
//!
//! Why WIC and not a bundled decoder: libheif is a C library that would have to be
//! compiled and shipped, and AVIF support in pure Rust is still thin. Windows already
//! decodes both — HEIC once the HEVC Image Extension is installed, AVIF on Windows 11 —
//! so the work is handed to the system and the executable stays a single file.
//!
//! The cost is honest and worth stating: on a machine without those codecs the file
//! cannot be opened, and the message below says exactly that instead of failing vaguely.

use crate::loader::Photo;
use image::{DynamicImage, RgbaImage};
use std::path::Path;

/// Extensions WIC is asked for. Everything else keeps going through `image`.
pub const WIC_FORMATS: [&str; 5] = ["heic", "heif", "hif", "avif", "jxr"];

pub fn handles(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => WIC_FORMATS.contains(&ext.to_ascii_lowercase().as_str()),
        None => false,
    }
}

#[cfg(not(windows))]
pub fn load(_path: &Path) -> Result<Photo, String> {
    Err("HEIC y AVIF solo se abren en Windows en esta versión.".to_string())
}

#[cfg(windows)]
pub fn load(path: &Path) -> Result<Photo, String> {
    let img = decode(path)?;
    // HEIC from a phone is nearly always rotated by tag rather than by pixels.
    let img = crate::loader::apply_orientation(img, crate::loader::exif_orientation(path));
    Ok(Photo::from_dynamic(img))
}

#[cfg(windows)]
fn decode(path: &Path) -> Result<DynamicImage, String> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::core::HSTRING;

    let wide = HSTRING::from(path.as_os_str());

    unsafe {
        // Ignore the result: a thread already initialised for another model is fine,
        // and WIC is happy either way.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("WIC no está disponible en este sistema ({e})"))?;

        let decoder = factory
            .CreateDecoderFromFilename(
                &wide,
                None,
                windows::Win32::Foundation::GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|_| missing_codec_message(path))?;

        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("No se pudo leer la primera imagen del archivo ({e})"))?;

        // Whatever the file's own pixel layout is — 10-bit HEIC, YUV, CMYK — WIC
        // converts it to plain 8-bit RGBA for us.
        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("WIC: no se pudo crear el conversor ({e})"))?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .map_err(|e| format!("WIC: no se pudo convertir a RGBA ({e})"))?;

        let (mut width, mut height) = (0u32, 0u32);
        converter
            .GetSize(&mut width, &mut height)
            .map_err(|e| format!("WIC: no se pudo leer el tamaño ({e})"))?;
        if width == 0 || height == 0 {
            return Err("WIC: la imagen no tiene tamaño.".to_string());
        }

        let stride = width
            .checked_mul(4)
            .ok_or_else(|| format!("WIC: imagen demasiado ancha ({width})"))?;
        let total = (stride as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| format!("WIC: imagen demasiado grande ({width}×{height})"))?;

        let mut pixels = vec![0u8; total];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .map_err(|e| format!("WIC: no se pudieron copiar los píxeles ({e})"))?;

        let buffer = RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "WIC: no se pudo armar la imagen.".to_string())?;
        Ok(DynamicImage::ImageRgba8(buffer))
    }
}

#[cfg(windows)]
fn missing_codec_message(path: &Path) -> String {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "heic" | "heif" | "hif" => "Windows no trae el códec HEIC de fábrica. Se abre instalando \
             la «Extensión de imagen HEVC» desde la Microsoft Store; después este archivo \
             funciona sin cambiar nada aquí."
            .to_string(),
        "avif" => "Windows no puede decodificar este AVIF. En Windows 10 hace falta la \
             «Extensión de imagen AV1» de la Microsoft Store."
            .to_string(),
        _ => "Windows no tiene un decodificador para este formato.".to_string(),
    }
}

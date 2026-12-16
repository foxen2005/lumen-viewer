//! Viewing what is on the clipboard: a screenshot, or a file copied in Explorer.
//!
//! Two things can usefully be pasted into a photo viewer, and Windows offers them as
//! two different clipboard formats:
//!
//! * **`CF_HDROP`** — files copied in Explorer. The first one that this viewer can read
//!   is opened like any other photo, so it keeps its folder and its neighbours.
//! * **`CF_DIB`** — a bare bitmap, which is what the Snipping Tool, Print Screen and
//!   most "copy image" commands leave behind. There is no file, so it is shown on its own.
//!
//! Only uncompressed 24- and 32-bit bitmaps are decoded here. That covers what Windows
//! itself puts on the clipboard; anything stranger is refused by name rather than
//! guessed at.

use image::{DynamicImage, RgbaImage};
use std::path::PathBuf;

/// What was found on the clipboard.
pub enum Pasted {
    /// A file on disk, to be opened the usual way.
    File(PathBuf),
    /// Loose pixels, with nowhere to go back to.
    Image(DynamicImage),
}

#[cfg(not(windows))]
pub fn read() -> Result<Pasted, String> {
    Err("Pegar desde el portapapeles solo está disponible en Windows.".to_string())
}

#[cfg(windows)]
pub fn read() -> Result<Pasted, String> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::DataExchange::{CloseClipboard, OpenClipboard};

    unsafe {
        OpenClipboard(Some(HWND(std::ptr::null_mut())))
            .map_err(|_| "Otro programa tiene el portapapeles ocupado.".to_string())?;
    }
    // Whatever happens below, the clipboard has to be handed back.
    let outcome = unsafe { read_while_open() };
    unsafe {
        let _ = CloseClipboard();
    }
    outcome
}

#[cfg(windows)]
unsafe fn read_while_open() -> Result<Pasted, String> {
    use windows::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable};
    use windows::Win32::System::Ole::{CF_DIB, CF_HDROP};

    // A copied file is better than a copy of its pixels: it keeps the folder it lives in.
    if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_ok() {
        let handle = unsafe { GetClipboardData(CF_HDROP.0 as u32) }
            .map_err(|_| "No se pudo leer el archivo copiado.".to_string())?;
        if let Some(path) = unsafe { first_readable_file(handle) } {
            return Ok(Pasted::File(path));
        }
    }

    if unsafe { IsClipboardFormatAvailable(CF_DIB.0 as u32) }.is_ok() {
        let handle = unsafe { GetClipboardData(CF_DIB.0 as u32) }
            .map_err(|_| "No se pudo leer la imagen copiada.".to_string())?;
        return unsafe { dib_to_image(handle) }.map(Pasted::Image);
    }

    Err("No hay ninguna imagen ni ningún archivo en el portapapeles.".to_string())
}

/// The first copied file this viewer knows how to open.
#[cfg(windows)]
unsafe fn first_readable_file(handle: windows::Win32::Foundation::HANDLE) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

    let drop = HDROP(handle.0);
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    for i in 0..count {
        // Ask for the length, then for the characters.
        let length = unsafe { DragQueryFileW(drop, i, None) };
        if length == 0 {
            continue;
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let written = unsafe { DragQueryFileW(drop, i, Some(&mut buffer)) };
        if written == 0 {
            continue;
        }
        buffer.truncate(written as usize);
        let path = PathBuf::from(String::from_utf16_lossy(&buffer));
        if path.is_file() && crate::loader::is_supported(&path) {
            return Some(path);
        }
    }
    None
}

/// A device-independent bitmap, as the clipboard stores it: a header, then the pixels.
#[cfg(windows)]
unsafe fn dib_to_image(handle: windows::Win32::Foundation::HANDLE) -> Result<DynamicImage, String> {
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    let global = windows::Win32::Foundation::HGLOBAL(handle.0);
    let size = unsafe { GlobalSize(global) };
    let base = unsafe { GlobalLock(global) } as *const u8;
    if base.is_null() {
        return Err("No se pudo abrir la imagen del portapapeles.".to_string());
    }
    // Locked here, unlocked below whatever the reading decides.
    let result = unsafe { read_dib(base, size) };
    let _ = unsafe { GlobalUnlock(global) };
    result
}

/// Read a locked device-independent bitmap. Split out from the locking above so the
/// pixel work is not buried inside a closure at two extra levels of indentation.
///
/// # Safety
/// `base` must point at `size` readable bytes, locked for the duration of the call.
#[cfg(windows)]
unsafe fn read_dib(base: *const u8, size: usize) -> Result<DynamicImage, String> {
    use windows::Win32::Graphics::Gdi::{BI_BITFIELDS, BI_RGB, BITMAPINFOHEADER};
    {
        let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
        if size < header_size {
            return Err("La imagen del portapapeles está truncada.".to_string());
        }
        let header = unsafe { &*(base as *const BITMAPINFOHEADER) };

        let width = header.biWidth;
        // A negative height means the rows are already stored top to bottom.
        let top_down = header.biHeight < 0;
        let height = header.biHeight.abs();
        if width <= 0 || height <= 0 {
            return Err("La imagen del portapapeles no tiene tamaño.".to_string());
        }

        let bpp = header.biBitCount;
        if bpp != 24 && bpp != 32 {
            return Err(format!(
                "El portapapeles trae una imagen de {bpp} bits por píxel, que este visor no \
                 convierte. Vuelve a copiarla desde un programa de imágenes."
            ));
        }
        let compression = header.biCompression;
        if compression != BI_RGB.0 && compression != BI_BITFIELDS.0 {
            return Err(
                "El portapapeles trae una imagen comprimida que este visor no abre.".to_string(),
            );
        }

        // The pixels start after the header, after any colour masks, then after the
        // palette. The three channel masks only sit *outside* the header in the original
        // 40-byte form: a BITMAPV4HEADER (108) or BITMAPV5HEADER (124) — what browsers
        // and screenshot tools commonly put on the clipboard — already counts them in
        // `biSize`. Adding 12 unconditionally pushed the first row three pixels along
        // and skewed the whole picture.
        let declared = header.biSize as usize;
        let mut offset = declared;
        if compression == BI_BITFIELDS.0 && declared <= header_size {
            offset += 12;
        }
        offset += header.biClrUsed as usize * 4;

        let (width_u, height_u) = (width as u32, height as u32);
        let channels = (bpp / 8) as usize;
        // Every row of a DIB is padded out to a multiple of four bytes.
        let stride = ((width_u as usize * channels) + 3) & !3;
        let needed = offset
            .checked_add(stride * height_u as usize)
            .ok_or_else(|| "Imagen del portapapeles imposible.".to_string())?;
        if size < needed {
            return Err("La imagen del portapapeles está incompleta.".to_string());
        }

        let pixels =
            unsafe { std::slice::from_raw_parts(base.add(offset), stride * height_u as usize) };
        let mut rgba = RgbaImage::new(width_u, height_u);

        for y in 0..height_u {
            let source_row = if top_down { y } else { height_u - 1 - y };
            let row = &pixels[source_row as usize * stride..][..width_u as usize * channels];
            for x in 0..width_u as usize {
                let px = &row[x * channels..x * channels + channels];
                // Windows stores these as blue, green, red.
                let alpha = if channels == 4 { px[3] } else { 255 };
                rgba.put_pixel(x as u32, y, image::Rgba([px[2], px[1], px[0], alpha]));
            }
        }

        // A 32-bit DIB often carries a zero alpha channel that nobody filled in; taken
        // literally the picture would be invisible, so treat it as opaque.
        if channels == 4 && rgba.pixels().all(|p| p.0[3] == 0) {
            for pixel in rgba.pixels_mut() {
                pixel.0[3] = 255;
            }
        }

        Ok(DynamicImage::ImageRgba8(rgba))
    }
}

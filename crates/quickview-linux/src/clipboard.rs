use arboard::{Clipboard, ImageData};
use std::borrow::Cow;

/// Copies RGBA8 pixels directly to the system clipboard (Wayland/X11).
pub fn copy_image_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    let img = ImageData {
        width: width as usize,
        height: height as usize,
        bytes: Cow::Borrowed(rgba),
    };
    cb.set_image(img).map_err(|e| e.to_string())
}

/// Copies UTF-8 text (e.g., file path or EXIF coordinates) to the system clipboard.
pub fn copy_text(text: &str) -> Result<(), String> {
    let mut cb = Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_text(text.to_string()).map_err(|e| e.to_string())
}

use crate::decode::{DecodedFrame, QuickViewError};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

/// Non-destructive orientation transform applied on top of a decoded image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EditTransform {
    /// Clockwise 90-degree turns modulo 4 (0, 1, 2, 3).
    pub quarter_turns: u8,
    pub flip_h: bool,
    pub flip_v: bool,
}

impl EditTransform {
    pub fn is_identity(self) -> bool {
        self.quarter_turns.is_multiple_of(4) && !self.flip_h && !self.flip_v
    }

    pub fn rotate_cw(&mut self) {
        self.quarter_turns = (self.quarter_turns + 1) % 4;
    }

    pub fn rotate_ccw(&mut self) {
        self.quarter_turns = (self.quarter_turns + 3) % 4;
    }

    pub fn toggle_flip_h(&mut self) {
        self.flip_h = !self.flip_h;
    }

    pub fn toggle_flip_v(&mut self) {
        self.flip_v = !self.flip_v;
    }

    pub fn transformed_dimensions(self, w: u32, h: u32) -> (u32, u32) {
        if self.quarter_turns % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }
}

/// Normalized `[0.0, 1.0]` crop region in the transformed image's coordinate space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CropRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            x: 0.08,
            y: 0.08,
            w: 0.84,
            h: 0.84,
        }
    }
}

impl CropRect {
    pub fn full() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }

    pub fn clamped(self) -> Self {
        let min_size = 0.02;
        let w = self.w.clamp(min_size, 1.0);
        let h = self.h.clamp(min_size, 1.0);
        let x = self.x.clamp(0.0, 1.0 - w);
        let y = self.y.clamp(0.0, 1.0 - h);
        Self { x, y, w, h }
    }

    pub fn to_pixels(self, img_w: u32, img_h: u32) -> (u32, u32, u32, u32) {
        let c = self.clamped();
        let px = (c.x * img_w as f32).round() as u32;
        let py = (c.y * img_h as f32).round() as u32;
        let pw = ((c.w * img_w as f32).round() as u32)
            .max(1)
            .min(img_w.saturating_sub(px).max(1));
        let ph = ((c.h * img_h as f32).round() as u32)
            .max(1)
            .min(img_h.saturating_sub(py).max(1));
        (
            px.min(img_w.saturating_sub(1)),
            py.min(img_h.saturating_sub(1)),
            pw,
            ph,
        )
    }

    pub fn fitted_to_aspect(aspect: AspectPreset, img_w: u32, img_h: u32) -> Self {
        let Some(target_ratio) = aspect.ratio(img_w, img_h) else {
            return Self::default();
        };
        let img_ratio = (img_w.max(1) as f32) / (img_h.max(1) as f32);
        let (w, h) = if target_ratio > img_ratio {
            (0.86, (0.86 * img_ratio / target_ratio).clamp(0.08, 0.86))
        } else {
            ((0.86 * target_ratio / img_ratio).clamp(0.08, 0.86), 0.86)
        };
        Self {
            x: (1.0 - w) * 0.5,
            y: (1.0 - h) * 0.5,
            w,
            h,
        }
        .clamped()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectPreset {
    Free,
    Original,
    Square,
    Wide16x9,
    Classic4x3,
    Photo3x2,
}

impl AspectPreset {
    pub const ALL: &[Self] = &[
        Self::Free,
        Self::Original,
        Self::Square,
        Self::Wide16x9,
        Self::Classic4x3,
        Self::Photo3x2,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Free => "Free",
            Self::Original => "Original",
            Self::Square => "1:1",
            Self::Wide16x9 => "16:9",
            Self::Classic4x3 => "4:3",
            Self::Photo3x2 => "3:2",
        }
    }

    pub fn ratio(self, img_w: u32, img_h: u32) -> Option<f32> {
        match self {
            Self::Free => None,
            Self::Original => Some(img_w.max(1) as f32 / img_h.max(1) as f32),
            Self::Square => Some(1.0),
            Self::Wide16x9 => Some(16.0 / 9.0),
            Self::Classic4x3 => Some(4.0 / 3.0),
            Self::Photo3x2 => Some(3.0 / 2.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    Jpeg,
    WebP,
    Bmp,
    Tiff,
    Qoi,
}

impl ExportFormat {
    pub fn from_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => Self::Jpeg,
            Some("webp") => Self::WebP,
            Some("bmp") => Self::Bmp,
            Some("tif" | "tiff") => Self::Tiff,
            Some("qoi") => Self::Qoi,
            _ => Self::Png,
        }
    }
}

/// Applies rotate/flip and optional crop to a decoded RGBA8 frame, returning a new RGBA8 image.
pub fn apply_transform_and_crop(
    frame: &DecodedFrame,
    transform: EditTransform,
    crop: Option<CropRect>,
) -> Result<RgbaImage, QuickViewError> {
    let base = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.to_vec())
        .ok_or(QuickViewError::Unsupported)?;
    let mut dyn_img = DynamicImage::ImageRgba8(base);

    match transform.quarter_turns % 4 {
        1 => dyn_img = dyn_img.rotate90(),
        2 => dyn_img = dyn_img.rotate180(),
        3 => dyn_img = dyn_img.rotate270(),
        _ => {}
    }
    if transform.flip_h {
        dyn_img = dyn_img.fliph();
    }
    if transform.flip_v {
        dyn_img = dyn_img.flipv();
    }

    if let Some(rect) = crop {
        let (x, y, w, h) = rect.to_pixels(dyn_img.width(), dyn_img.height());
        dyn_img = dyn_img.crop_imm(x, y, w, h);
    }

    Ok(dyn_img.into_rgba8())
}

/// Atomically encodes `rgba` to `dest` (writing a sibling temp file first, then renaming).
pub fn save_edited_image(rgba: &RgbaImage, dest: &Path) -> Result<(), QuickViewError> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let fmt = ExportFormat::from_path(dest);
    let tmp_name = format!(
        ".{}.quickview-{}.tmp",
        dest.file_name().and_then(|n| n.to_str()).unwrap_or("image"),
        std::process::id()
    );
    let tmp_path = dest.with_file_name(tmp_name);

    let write_res: Result<(), QuickViewError> = (|| {
        match fmt {
            ExportFormat::Jpeg => {
                let rgb = DynamicImage::ImageRgba8(rgba.clone()).into_rgb8();
                let f = File::create(&tmp_path)?;
                let mut enc = JpegEncoder::new_with_quality(BufWriter::new(f), 92);
                enc.encode_image(&rgb)?;
            }
            ExportFormat::Png => {
                rgba.save_with_format(&tmp_path, ImageFormat::Png)?;
            }
            ExportFormat::WebP => {
                rgba.save_with_format(&tmp_path, ImageFormat::WebP)?;
            }
            ExportFormat::Bmp => {
                rgba.save_with_format(&tmp_path, ImageFormat::Bmp)?;
            }
            ExportFormat::Tiff => {
                rgba.save_with_format(&tmp_path, ImageFormat::Tiff)?;
            }
            ExportFormat::Qoi => {
                rgba.save_with_format(&tmp_path, ImageFormat::Qoi)?;
            }
        }
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }

    std::fs::rename(&tmp_path, dest)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rotates_crops_and_saves_atomically() {
        let mut raw = vec![0u8; 40 * 20 * 4];
        for px in raw.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[20, 140, 230, 255]);
        }
        let frame = DecodedFrame {
            rgba: Arc::from(raw.into_boxed_slice()),
            width: 40,
            height: 20,
            delay_ms: 0,
        };
        let mut tr = EditTransform::default();
        tr.rotate_cw();
        let crop = CropRect {
            x: 0.25,
            y: 0.25,
            w: 0.5,
            h: 0.5,
        };
        let out = apply_transform_and_crop(&frame, tr, Some(crop)).unwrap();
        assert_eq!(out.dimensions(), (10, 20));

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("quickview-edit-{nanos}"));
        let dest = dir.join("edited.jpg");
        save_edited_image(&out, &dest).unwrap();
        assert!(dest.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

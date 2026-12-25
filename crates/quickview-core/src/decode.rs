use crate::formats::{format_display_name, is_svg_path};
use flate2::read::GzDecoder;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use thiserror::Error;

const MAX_ANIMATION_FRAMES: usize = 240;
const SVG_DEFAULT_RENDER_MAX_DIM: u32 = 2048;

#[derive(Debug, Error)]
pub enum QuickViewError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image decode error: {0}")]
    Image(#[from] image::ImageError),
    #[error("SVG render error: {0}")]
    Svg(String),
    #[error("Unsupported image format")]
    Unsupported,
    #[error("Task join error: {0}")]
    TaskJoin(String),
}

#[derive(Debug, Clone)]
pub struct DecodedFrame {
    pub rgba: Arc<[u8]>,
    pub width: u32,
    pub height: u32,
    pub delay_ms: u32,
}

#[derive(Debug, Clone)]
pub struct Histogram {
    pub r: [f32; 64],
    pub g: [f32; 64],
    pub b: [f32; 64],
    pub luma: [f32; 64],
}

impl Default for Histogram {
    fn default() -> Self {
        Self {
            r: [0.0; 64],
            g: [0.0; 64],
            b: [0.0; 64],
            luma: [0.0; 64],
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub path: PathBuf,
    pub frames: Vec<DecodedFrame>,
    pub intrinsic_width: u32,
    pub intrinsic_height: u32,
    pub format_label: String,
    pub color_space: String,
    pub is_vector: bool,
    pub histogram: Histogram,
}

impl DecodedImage {
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn first_frame(&self) -> &DecodedFrame {
        &self.frames[0]
    }
}

fn shared_svg_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    Arc::clone(FONTDB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    }))
}

/// Decodes a static raster image, animated GIF/WebP, or SVG/SVGZ synchronously.
pub fn decode_image_sync(path: &Path) -> Result<DecodedImage, QuickViewError> {
    if is_svg_path(path) {
        return decode_svg(path, SVG_DEFAULT_RENDER_MAX_DIM);
    }

    let ext_lower = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    // Animated GIF
    if ext_lower == "gif"
        && let Ok(anim) = decode_animated_gif(path)
    {
        return Ok(anim);
    }

    // Animated WebP
    if ext_lower == "webp"
        && let Ok(Some(anim)) = decode_animated_webp(path)
    {
        return Ok(anim);
    }

    let (img, color_space) = decode_static_raster(path)?;
    let rgba_img = img.into_rgba8();
    let (width, height) = rgba_img.dimensions();
    let raw = rgba_img.into_raw();
    let histogram = compute_histogram(&raw);

    Ok(DecodedImage {
        path: path.to_path_buf(),
        frames: vec![DecodedFrame {
            rgba: Arc::from(raw.into_boxed_slice()),
            width,
            height,
            delay_ms: 0,
        }],
        intrinsic_width: width,
        intrinsic_height: height,
        format_label: format_display_name(path).to_string(),
        color_space,
        is_vector: false,
        histogram,
    })
}

fn decode_static_raster(path: &Path) -> Result<(DynamicImage, String), QuickViewError> {
    let try_decoder = || -> Result<(DynamicImage, String), image::ImageError> {
        let mut decoder = ImageReader::open(path)?
            .with_guessed_format()?
            .into_decoder()?;
        let color_space = format!("{:?}", decoder.color_type());
        let orientation = decoder
            .orientation()
            .unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut img = DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        Ok((img, color_space))
    };

    match try_decoder() {
        Ok(ok) => Ok(ok),
        Err(first_err) => {
            if let Ok(reader) = ImageReader::open(path)
                && let Ok(img) = reader
                    .with_guessed_format()
                    .map_err(image::ImageError::IoError)
                    .and_then(ImageReader::decode)
            {
                let color = format!("{:?}", img.color());
                return Ok((img, color));
            }
            Err(QuickViewError::Image(first_err))
        }
    }
}

fn decode_animated_gif(path: &Path) -> Result<DecodedImage, QuickViewError> {
    let file = File::open(path)?;
    let decoder = GifDecoder::new(BufReader::new(file))?;
    let (w, h) = decoder.dimensions();
    let raw_frames = decoder.into_frames();
    let mut frames = Vec::new();
    for frame_res in raw_frames.take(MAX_ANIMATION_FRAMES) {
        let frame = frame_res?;
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = num.checked_div(den).unwrap_or(100).clamp(16, 10_000);
        let buf = frame.into_buffer();
        let (fw, fh) = buf.dimensions();
        frames.push(DecodedFrame {
            rgba: Arc::from(buf.into_raw().into_boxed_slice()),
            width: fw,
            height: fh,
            delay_ms,
        });
    }
    if frames.is_empty() {
        return Err(QuickViewError::Unsupported);
    }
    let histogram = compute_histogram(&frames[0].rgba);
    let label = if frames.len() > 1 {
        format!("GIF ({} frames)", frames.len())
    } else {
        "GIF".to_string()
    };
    Ok(DecodedImage {
        path: path.to_path_buf(),
        frames,
        intrinsic_width: w,
        intrinsic_height: h,
        format_label: label,
        color_space: "Rgba8".to_string(),
        is_vector: false,
        histogram,
    })
}

fn decode_animated_webp(path: &Path) -> Result<Option<DecodedImage>, QuickViewError> {
    let file = File::open(path)?;
    let decoder = WebPDecoder::new(BufReader::new(file))?;
    if !decoder.has_animation() {
        return Ok(None);
    }
    let (w, h) = decoder.dimensions();
    let raw_frames = decoder.into_frames();
    let mut frames = Vec::new();
    for frame_res in raw_frames.take(MAX_ANIMATION_FRAMES) {
        let frame = frame_res?;
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = num.checked_div(den).unwrap_or(66).clamp(16, 10_000);
        let buf = frame.into_buffer();
        let (fw, fh) = buf.dimensions();
        frames.push(DecodedFrame {
            rgba: Arc::from(buf.into_raw().into_boxed_slice()),
            width: fw,
            height: fh,
            delay_ms,
        });
    }
    if frames.is_empty() {
        return Ok(None);
    }
    let histogram = compute_histogram(&frames[0].rgba);
    let label = format!("WebP ({} frames)", frames.len());
    Ok(Some(DecodedImage {
        path: path.to_path_buf(),
        frames,
        intrinsic_width: w,
        intrinsic_height: h,
        format_label: label,
        color_space: "Rgba8".to_string(),
        is_vector: false,
        histogram,
    }))
}

fn decode_svg(path: &Path, max_dim: u32) -> Result<DecodedImage, QuickViewError> {
    let raw = std::fs::read(path)?;
    let xml = if raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b {
        let mut dec = GzDecoder::new(&raw[..]);
        let mut out = Vec::new();
        dec.read_to_end(&mut out)?;
        out
    } else {
        raw
    };

    let opt = resvg::usvg::Options {
        resources_dir: path.parent().map(Path::to_path_buf),
        fontdb: shared_svg_fontdb(),
        ..resvg::usvg::Options::default()
    };
    let tree =
        resvg::usvg::Tree::from_data(&xml, &opt).map_err(|e| QuickViewError::Svg(e.to_string()))?;
    let sz = tree.size();
    let src_w = sz.width().max(1.0);
    let src_h = sz.height().max(1.0);

    // Render vector artwork cleanly at high resolution (min 1024px long edge so tiny icons stay razor-sharp).
    let target_long = src_w.max(src_h).clamp(1024.0, max_dim as f32);
    let scale = (target_long / src_w).min(target_long / src_h);
    let out_w = (src_w * scale).round().clamp(1.0, max_dim as f32) as u32;
    let out_h = (src_h * scale).round().clamp(1.0, max_dim as f32) as u32;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(out_w, out_h)
        .ok_or_else(|| QuickViewError::Svg("Failed to allocate SVG pixmap".into()))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(out_w as f32 / src_w, out_h as f32 / src_h),
        &mut pixmap.as_mut(),
    );

    // Un-premultiply alpha from tiny-skia's premultiplied RGBA into straight RGBA8 for Iced/export.
    let mut straight = pixmap.take();
    for px in straight.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = 255.0 / a as f32;
            px[0] = ((px[0] as f32 * af).min(255.0)) as u8;
            px[1] = ((px[1] as f32 * af).min(255.0)) as u8;
            px[2] = ((px[2] as f32 * af).min(255.0)) as u8;
        }
    }

    let histogram = compute_histogram(&straight);
    Ok(DecodedImage {
        path: path.to_path_buf(),
        frames: vec![DecodedFrame {
            rgba: Arc::from(straight.into_boxed_slice()),
            width: out_w,
            height: out_h,
            delay_ms: 0,
        }],
        intrinsic_width: src_w.round().max(1.0) as u32,
        intrinsic_height: src_h.round().max(1.0) as u32,
        format_label: format_display_name(path).to_string(),
        color_space: "SVG Vector".to_string(),
        is_vector: true,
        histogram,
    })
}

pub fn compute_histogram(rgba: &[u8]) -> Histogram {
    let mut r = [0u32; 64];
    let mut g = [0u32; 64];
    let mut b = [0u32; 64];
    let mut luma = [0u32; 64];

    // Sample stride keeps even 50MP photos < 1 ms.
    let total_pixels = rgba.len() / 4;
    let stride = (total_pixels / 120_000).max(1);
    for px in rgba.as_chunks::<4>().0.iter().step_by(stride) {
        if px[3] < 8 {
            continue;
        }
        let rb = (px[0] >> 2) as usize;
        let gb = (px[1] >> 2) as usize;
        let bb = (px[2] >> 2) as usize;
        let y = ((77u32 * px[0] as u32 + 150u32 * px[1] as u32 + 29u32 * px[2] as u32) >> 10)
            .min(63) as usize;
        r[rb] += 1;
        g[gb] += 1;
        b[bb] += 1;
        luma[y] += 1;
    }

    let max_val = r
        .iter()
        .chain(g.iter())
        .chain(b.iter())
        .chain(luma.iter())
        .copied()
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let mut out = Histogram::default();
    for i in 0..64 {
        out.r[i] = r[i] as f32 / max_val;
        out.g[i] = g[i] as f32 / max_val;
        out.b[i] = b[i] as f32 / max_val;
        out.luma[i] = luma[i] as f32 / max_val;
    }
    out
}

/// Encodes raw RGBA8 pixels directly to PNG on disk.
pub fn save_rgba_png(
    path: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), QuickViewError> {
    let img = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or(QuickViewError::Unsupported)?;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    img.save_with_format(path, ImageFormat::Png)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("quickview-dec-{label}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn decodes_png_webp_and_svg_with_histogram() {
        let root = tmp_dir("formats");

        let png = root.join("pic.png");
        RgbaImage::from_pixel(120, 80, Rgba([40, 120, 220, 255]))
            .save(&png)
            .unwrap();
        let d_png = decode_image_sync(&png).unwrap();
        assert_eq!((d_png.intrinsic_width, d_png.intrinsic_height), (120, 80));
        assert!(!d_png.is_animated());

        let webp = root.join("banner.webp");
        RgbaImage::from_pixel(160, 90, Rgba([220, 90, 60, 200]))
            .save_with_format(&webp, ImageFormat::WebP)
            .unwrap();
        let d_webp = decode_image_sync(&webp).unwrap();
        assert_eq!((d_webp.intrinsic_width, d_webp.intrinsic_height), (160, 90));

        let svg = root.join("logo.svg");
        std::fs::write(
            &svg,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50"><rect width="100" height="50" fill="#3584e4"/></svg>"##,
        )
        .unwrap();
        let d_svg = decode_image_sync(&svg).unwrap();
        assert!(d_svg.is_vector);
        assert_eq!((d_svg.intrinsic_width, d_svg.intrinsic_height), (100, 50));
        assert!(d_svg.first_frame().width >= 1024);

        let _ = std::fs::remove_dir_all(&root);
    }
}

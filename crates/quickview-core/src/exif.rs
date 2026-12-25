use crate::formats::format_display_name;
use chrono::{DateTime, Local};
use exif::{In, Reader as ExifReader, Tag, Value};
use humansize::{DECIMAL, format_size};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifSummary {
    pub originally_created: Option<String>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub focal_length: Option<String>,
    pub aperture: Option<String>,
    pub shutter_speed: Option<String>,
    pub iso: Option<String>,
    pub gps: Option<String>,
}

impl ExifSummary {
    pub fn is_empty(&self) -> bool {
        self.originally_created.is_none()
            && self.camera.is_none()
            && self.lens.is_none()
            && self.focal_length.is_none()
            && self.aperture.is_none()
            && self.shutter_speed.is_none()
            && self.iso.is_none()
            && self.gps.is_none()
    }
}

#[derive(Debug, Clone)]
pub struct ImageMetadata {
    pub path: PathBuf,
    pub file_name: String,
    pub folder_name: String,
    pub folder_path: PathBuf,
    pub format: String,
    pub file_size_bytes: u64,
    pub file_size_human: String,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub exif: ExifSummary,
}

pub fn read_image_metadata(path: &Path) -> ImageMetadata {
    let meta = std::fs::metadata(path).ok();
    let file_size_bytes = meta.as_ref().map_or(0, std::fs::Metadata::len);
    let file_size_human = format_size(file_size_bytes, DECIMAL);
    let created = meta
        .as_ref()
        .and_then(|m| m.created().ok())
        .map(format_timestamp);
    let modified = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .map(format_timestamp);

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let folder_path = path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("/"));
    let folder_name = folder_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| folder_path.display().to_string());

    let exif = parse_exif(path).unwrap_or_default();

    ImageMetadata {
        path: path.to_path_buf(),
        file_name,
        folder_name,
        folder_path,
        format: format_display_name(path).to_string(),
        file_size_bytes,
        file_size_human,
        created,
        modified,
        exif,
    }
}

fn format_timestamp(ts: SystemTime) -> String {
    let dt: DateTime<Local> = ts.into();
    dt.format("%m/%d/%Y %I:%M:%S %p").to_string()
}

fn parse_exif(path: &Path) -> Option<ExifSummary> {
    let file = File::open(path).ok()?;
    let mut buf = BufReader::new(file);
    let exif = ExifReader::new().read_from_container(&mut buf).ok()?;

    let field_text = |tag: Tag| -> Option<String> {
        exif.get_field(tag, In::PRIMARY).map(|f| {
            f.display_value()
                .with_unit(&exif)
                .to_string()
                .trim_matches('"')
                .trim()
                .to_string()
        })
    };

    let make = field_text(Tag::Make).filter(|s| !s.is_empty());
    let model = field_text(Tag::Model).filter(|s| !s.is_empty());
    let camera = match (make, model) {
        (Some(mk), Some(md)) => {
            if md
                .to_ascii_lowercase()
                .starts_with(&mk.to_ascii_lowercase())
            {
                Some(md)
            } else {
                Some(format!("{mk} {md}"))
            }
        }
        (None, Some(md)) => Some(md),
        (Some(mk), None) => Some(mk),
        (None, None) => None,
    };

    let originally_created = field_text(Tag::DateTimeOriginal)
        .or_else(|| field_text(Tag::DateTimeDigitized))
        .or_else(|| field_text(Tag::DateTime))
        .map(|raw| format_exif_datetime(&raw));

    let lens = field_text(Tag::LensModel).filter(|s| !s.is_empty());
    let focal_length = field_text(Tag::FocalLength).filter(|s| !s.is_empty());
    let aperture = field_text(Tag::FNumber).filter(|s| !s.is_empty());
    let shutter_speed = field_text(Tag::ExposureTime).filter(|s| !s.is_empty());
    let iso = field_text(Tag::PhotographicSensitivity)
        .filter(|s| !s.is_empty())
        .map(|s| format!("ISO {s}"));
    let gps = parse_gps(&exif);

    Some(ExifSummary {
        originally_created,
        camera,
        lens,
        focal_length,
        aperture,
        shutter_speed,
        iso,
        gps,
    })
}

fn format_exif_datetime(raw: &str) -> String {
    // EXIF dates look like "2025-09-22 13:35:47" or "2025:09:22 13:35:47"
    let normalized = raw.replace(':', "-");
    let parts: Vec<&str> = normalized.split_whitespace().collect();
    if parts.len() >= 2 {
        let d: Vec<&str> = parts[0].split('-').collect();
        let t_raw = raw.split_whitespace().nth(1).unwrap_or("");
        if d.len() == 3 {
            let t_parts: Vec<&str> = t_raw.split(':').collect();
            if t_parts.len() == 3
                && let Ok(h24) = t_parts[0].parse::<u32>()
            {
                let (h12, ampm) = match h24 {
                    0 => (12, "AM"),
                    1..=11 => (h24, "AM"),
                    12 => (12, "PM"),
                    _ => (h24 - 12, "PM"),
                };
                return format!(
                    "{}/{}/{} {:02}:{}:{} {}",
                    d[1], d[2], d[0], h12, t_parts[1], t_parts[2], ampm
                );
            }
        }
    }
    raw.to_string()
}

fn parse_gps(exif: &exif::Exif) -> Option<String> {
    let lat = rational_dms_to_deg(exif.get_field(Tag::GPSLatitude, In::PRIMARY)?)?;
    let lon = rational_dms_to_deg(exif.get_field(Tag::GPSLongitude, In::PRIMARY)?)?;
    let lat_ref = exif
        .get_field(Tag::GPSLatitudeRef, In::PRIMARY)
        .map(|f| f.display_value().to_string())
        .unwrap_or_default();
    let lon_ref = exif
        .get_field(Tag::GPSLongitudeRef, In::PRIMARY)
        .map(|f| f.display_value().to_string())
        .unwrap_or_default();
    let lat_signed = if lat_ref.contains('S') { -lat } else { lat };
    let lon_signed = if lon_ref.contains('W') { -lon } else { lon };
    Some(format!("{lat_signed:.5}, {lon_signed:.5}"))
}

fn rational_dms_to_deg(field: &exif::Field) -> Option<f64> {
    if let Value::Rational(ref v) = field.value
        && v.len() >= 3
    {
        let deg = v[0].to_f64();
        let min = v[1].to_f64();
        let sec = v[2].to_f64();
        if deg.is_finite() && min.is_finite() && sec.is_finite() {
            return Some(deg + min / 60.0 + sec / 3600.0);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_exif_datetime_into_friendly_display() {
        assert_eq!(
            format_exif_datetime("2025:09:22 13:35:47"),
            "09/22/2025 01:35:47 PM"
        );
        assert_eq!(
            format_exif_datetime("2025-09-22 00:05:09"),
            "09/22/2025 12:05:09 AM"
        );
    }
}

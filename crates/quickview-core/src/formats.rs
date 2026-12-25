use std::path::{Path, PathBuf};

/// File extensions supported by QuickView.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "svg", "svgz", "bmp", "ico", "tif", "tiff", "qoi", "tga",
    "pnm", "ppm", "pgm", "pbm", "hdr",
];

/// Desktop MIME types registered by QuickView.
pub const SUPPORTED_MIME_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/svg+xml",
    "image/svg+xml-compressed",
    "image/bmp",
    "image/x-ms-bmp",
    "image/x-icon",
    "image/vnd.microsoft.icon",
    "image/tiff",
    "image/qoi",
    "image/x-tga",
    "image/x-portable-anymap",
    "image/x-portable-pixmap",
    "image/x-portable-graymap",
    "image/x-portable-bitmap",
    "image/vnd.radiance",
];

pub fn is_image_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_EXTENSIONS.contains(&lower.as_str())
}

pub fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "svg" | "svgz"))
}

pub fn format_display_name(path: &Path) -> &'static str {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return "Image";
    };
    match ext.to_ascii_lowercase().as_str() {
        "png" => "PNG",
        "jpg" | "jpeg" => "JPEG",
        "webp" => "WebP",
        "gif" => "GIF",
        "svg" => "SVG",
        "svgz" => "SVGZ",
        "bmp" => "BMP",
        "ico" => "ICO",
        "tif" | "tiff" => "TIFF",
        "qoi" => "QOI",
        "tga" => "TGA",
        "pnm" | "ppm" | "pgm" | "pbm" => "PNM",
        "hdr" => "HDR",
        _ => "Image",
    }
}

/// Scans `dir` for all supported image files sorted naturally (e.g., `img2.png` before `img10.png`).
pub fn scan_directory_images(dir: &Path, include_hidden: bool) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items: Vec<PathBuf> = rd
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name();
            let name_str = name.to_string_lossy();
            if !include_hidden && name_str.starts_with('.') {
                return None;
            }
            if is_image_path(&path) && path.is_file() {
                Some(path)
            } else {
                None
            }
        })
        .collect();

    items.sort_by(|a, b| {
        let an = a
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        let bn = b
            .file_name()
            .map(|s| s.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        natord::compare(&an, &bn)
    });
    items
}

/// Natural-sorted image sequence within the active directory with wraparound navigation.
#[derive(Debug, Clone, Default)]
pub struct ImagePlaylist {
    pub directory: Option<PathBuf>,
    pub items: Vec<PathBuf>,
    pub index: usize,
}

impl ImagePlaylist {
    /// Builds a playlist centered on `target` (either a single image file or a directory).
    pub fn open(target: &Path) -> Self {
        let canonical = std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf());
        if canonical.is_dir() {
            let items = scan_directory_images(&canonical, false);
            return Self {
                directory: Some(canonical),
                items,
                index: 0,
            };
        }

        let Some(parent) = canonical.parent().map(Path::to_path_buf) else {
            return Self {
                directory: None,
                items: vec![canonical],
                index: 0,
            };
        };

        let include_hidden = canonical
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let mut items = scan_directory_images(&parent, include_hidden);
        let idx = items
            .iter()
            .position(|p| p == &canonical)
            .unwrap_or_else(|| {
                items.push(canonical.clone());
                items.len() - 1
            });

        Self {
            directory: Some(parent),
            items,
            index: idx,
        }
    }

    pub fn current(&self) -> Option<&Path> {
        self.items.get(self.index).map(PathBuf::as_path)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn step(&mut self, delta: isize) -> Option<&Path> {
        if self.items.is_empty() {
            return None;
        }
        let len = self.items.len() as isize;
        self.index = ((self.index as isize + delta).rem_euclid(len)) as usize;
        self.current()
    }

    pub fn jump_first(&mut self) -> Option<&Path> {
        if self.items.is_empty() {
            return None;
        }
        self.index = 0;
        self.current()
    }

    pub fn jump_last(&mut self) -> Option<&Path> {
        if self.items.is_empty() {
            return None;
        }
        self.index = self.items.len() - 1;
        self.current()
    }

    /// Returns neighboring paths around the current index for background preloading.
    pub fn neighbors(&self, radius: usize) -> Vec<PathBuf> {
        if self.items.len() <= 1 || radius == 0 {
            return Vec::new();
        }
        let len = self.items.len();
        let mut out = Vec::with_capacity(radius * 2);
        for d in 1..=radius {
            let next = (self.index + d) % len;
            if next != self.index && !out.contains(&self.items[next]) {
                out.push(self.items[next].clone());
            }
            let prev = (self.index + len - (d % len)) % len;
            if prev != self.index && !out.contains(&self.items[prev]) {
                out.push(self.items[prev].clone());
            }
        }
        out
    }

    /// Removes `path` from the playlist (e.g. after moving to Trash) and advances cleanly.
    pub fn remove_path(&mut self, path: &Path) -> Option<PathBuf> {
        if let Some(pos) = self.items.iter().position(|p| p == path) {
            self.items.remove(pos);
            if self.items.is_empty() {
                self.index = 0;
                return None;
            }
            if self.index >= self.items.len() {
                self.index = self.items.len() - 1;
            }
        }
        self.current().map(Path::to_path_buf)
    }

    /// Rescans the active directory while preserving focus on the current file if it still exists.
    pub fn rescan(&mut self) {
        let Some(dir) = self.directory.clone() else {
            return;
        };
        let prev = self.current().map(Path::to_path_buf);
        let include_hidden = prev
            .as_ref()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let items = scan_directory_images(&dir, include_hidden);
        if items.is_empty() {
            self.items.clear();
            self.index = 0;
            return;
        }
        self.index = prev
            .as_ref()
            .and_then(|p| items.iter().position(|x| x == p))
            .unwrap_or_else(|| self.index.min(items.len() - 1));
        self.items = items;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("quickview-fmt-{label}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn natural_sorts_playlist_and_computes_wraparound_neighbors() {
        let root = tmp_dir("playlist");
        for name in ["img10.png", "img2.webp", "img1.svg", "notes.txt"] {
            std::fs::write(root.join(name), b"x").unwrap();
        }

        let mut pl = ImagePlaylist::open(&root.join("img2.webp"));
        assert_eq!(pl.len(), 3);
        assert_eq!(pl.index, 1);
        assert!(pl.current().unwrap().ends_with("img2.webp"));

        let neighbors = pl.neighbors(1);
        assert_eq!(neighbors.len(), 2);
        assert!(neighbors[0].ends_with("img10.png"));
        assert!(neighbors[1].ends_with("img1.svg"));

        assert!(pl.step(1).unwrap().ends_with("img10.png"));
        assert!(pl.step(1).unwrap().ends_with("img1.svg"));
        assert!(pl.step(-1).unwrap().ends_with("img10.png"));

        let _ = std::fs::remove_dir_all(&root);
    }
}

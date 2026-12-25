pub mod cache;
pub mod config;
pub mod decode;
pub mod edit;
pub mod exif;
pub mod formats;

pub use cache::{ImageCache, PreloadHandle};
pub use config::{AppConfig, ThemePreference, load_config, save_config};
pub use decode::{
    DecodedFrame, DecodedImage, Histogram, QuickViewError, decode_image_sync, save_rgba_png,
};
pub use edit::{
    AspectPreset, CropRect, EditTransform, ExportFormat, apply_transform_and_crop,
    save_edited_image,
};
pub use exif::{ExifSummary, ImageMetadata, read_image_metadata};
pub use formats::{
    ImagePlaylist, SUPPORTED_EXTENSIONS, SUPPORTED_MIME_TYPES, format_display_name, is_image_path,
    is_svg_path, scan_directory_images,
};

mod app;
mod ui_icons;
mod ui_theme;
mod view;
mod viewport;
mod wayland_activation;

use app::{LaunchOptions, QuickView};
use clap::Parser;
use iced::{Size, window};
use quickview_linux::desktop::file_uri_to_path;
use std::path::PathBuf;

/// QuickView — A lightning-fast, pure-Rust, GPU-accelerated Linux image viewer
#[derive(Debug, Parser)]
#[command(name = "quickview", version, about)]
struct Cli {
    /// Image file, URI (`file://...`), or directory to open
    #[arg(value_name = "PATH")]
    path: Option<String>,

    /// Start in fullscreen mode
    #[arg(short, long)]
    fullscreen: bool,

    /// Show the properties & EXIF inspector sidebar on launch
    #[arg(short, long)]
    info: bool,

    /// Set QuickView as the current user's default image viewer for all supported formats
    #[arg(long)]
    set_default: bool,

    /// Internal: capture a window screenshot PNG after initial render and exit
    #[arg(long, value_name = "PNG", hide = true)]
    screenshot: Option<PathBuf>,

    /// Internal: start in interactive crop mode (for demo / screenshot capture)
    #[arg(long, hide = true)]
    crop: bool,
}

fn main() -> iced::Result {
    let cli = Cli::parse();
    if cli.set_default {
        if let Err(err) = set_as_default_image_viewer() {
            eprintln!("quickview --set-default error: {err}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let activation_token = wayland_activation::env_activation_token();
    let initial_target = cli.path.as_deref().map(resolve_cli_path);

    let launch = LaunchOptions {
        initial_target,
        start_fullscreen: cli.fullscreen,
        open_info: cli.info.then_some(true),
        start_crop: cli.crop,
        activation_token,
        screenshot_out: cli.screenshot,
    };

    iced::application(
        move || QuickView::boot(launch.clone()),
        QuickView::update,
        QuickView::view,
    )
    .title(QuickView::title)
    .theme(QuickView::theme)
    .subscription(QuickView::subscription)
    .window(quickview_window_settings(Size::new(1180.0, 760.0)))
    .run()
}

fn set_as_default_image_viewer() -> Result<(), String> {
    let mimes = [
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
    let status = std::process::Command::new("xdg-mime")
        .arg("default")
        .arg("org.morebrackets.QuickView.desktop")
        .args(mimes)
        .status()
        .map_err(|e| format!("run xdg-mime: {e}"))?;
    if !status.success() {
        return Err(format!("xdg-mime exited with {status}"));
    }
    println!(
        "QuickView configured as your default image viewer for {} image MIME types.",
        mimes.len()
    );
    Ok(())
}

fn quickview_window_settings(size: Size) -> window::Settings {
    let mut settings = window::Settings {
        size,
        ..window::Settings::default()
    };
    #[cfg(target_os = "linux")]
    {
        settings.platform_specific.application_id = "org.morebrackets.QuickView".to_string();
    }
    settings
}

fn resolve_cli_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed.to_ascii_lowercase().starts_with("file://")
        && let Some(p) = file_uri_to_path(trimmed)
    {
        return p;
    }
    if let Some(rest) = trimmed.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        return home.join(rest);
    }
    PathBuf::from(trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_file_uris_passed_by_desktop_launchers() {
        assert_eq!(
            resolve_cli_path("file:///tmp/My%20Pictures/photo.webp"),
            PathBuf::from("/tmp/My Pictures/photo.webp")
        );
        assert_eq!(
            resolve_cli_path("/tmp/plain.svg"),
            PathBuf::from("/tmp/plain.svg")
        );
    }
}

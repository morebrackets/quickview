# QuickView

A lightning-fast, pure-Rust, GPU-accelerated Linux image viewer designed as a sleek drop-in replacement for the default desktop Image Viewer.

Built with [Iced 0.14](https://iced.rs/) (`wgpu` GPU rendering + `tiny-skia` software fallback, native Wayland & X11) with zero C/GTK runtime dependencies.

![QuickView Inspector & Viewer](docs/screenshot.png)

<details>
<summary>Interactive Crop & Edit Mode</summary>

![QuickView Crop Mode](docs/screenshot-crop.png)

</details>

## Highlights

- **Instant Zero-Delay Browsing:** Bounded LRU decoded-image cache with background Tokio neighbor preloading (`[-2, -1, +1, +2]`) makes stepping through folders with `Left`/`Right` or mouse Back/Forward buttons feel instantaneous.
- **Broad Pure-Rust Format Support:** PNG, JPEG (with EXIF orientation), WebP (static & animated), GIF (static & animated with Play/Pause `Space` and frame stepping `,`/`.`), SVG & gzip-compressed SVGZ via `resvg` with system fonts, BMP, ICO, TIFF, QOI, TGA, PNM, and HDR.
- **Smooth GPU Viewport:** Cursor-anchored scroll-wheel zoom (`5%`–`2000%`), drag-to-pan, double-click Fit ↔ `100%`, middle-click reset Fit, automatic nearest-neighbor crisp pixel inspection at `>= 300%`, and toggleable transparency checkerboard (`T`).
- **Properties, EXIF & RGB Histogram Sidebar (`I`):** Clean rounded inspector cards showing Folder (with one-click *Show in Folder* via `org.freedesktop.FileManager1`), Image Size & Megapixels, Format, File Size, Created/Modified timestamps, pure-Rust EXIF (`Originally Created`, Camera, Lens, Focal Length, Aperture, Shutter Speed, ISO, copyable GPS coordinates), and a live 64-bin RGB + Luminance histogram.
- **Fast Non-Destructive Rotate, Flip & Interactive Crop (`C`):** Rotate 90° (`[`/`]`), Flip H/V (`H`/`V`), interactive 8-handle rule-of-thirds crop box with aspect presets (`Free`, `Original`, `1:1`, `16:9`, `4:3`, `3:2`), and atomic Save (`Ctrl+S`) / Save As (`Ctrl+Shift+S` via XDG FileChooser portal) to PNG, JPEG, WebP, BMP, TIFF, or QOI.
- **Native Linux Desktop Polish:** Copy Image (`Ctrl+C`) directly to Wayland/X11 clipboard, Set as Wallpaper, Move to Trash (`Delete`) with instant Undo (`Ctrl+Z`), Slideshow (`F5`), Fullscreen (`F11`), live directory watching (`notify`), drag-and-drop file opening, native Wayland `xdg_activation_v1` startup token consumption (no stuck busy cursor), and Dark/Light themes.

## Footprint & Measurements

Measured on Ubuntu 26.04 LTS (`x86_64`, default release build with LTO + strip):

| Metric | QuickView |
|---|---|
| Compressed `.deb` download | **3.96 MiB** (`11.5 MiB` installed binary) |
| Linked shared libraries (`ldd`) | **3** (`libc`, `libm`, `libgcc_s` — vs. 132 on GNOME Loupe) |
| 4K JPEG (`3840×2160`) RSS (`tiny-skia` / `wgpu` GPU) | **137 MiB** / **310 MiB** (includes Vulkan GPU driver pages) |
| Process launch (`--version` avg) | **1.3 ms** |

## Workspace Layout

```text
crates/
├── quickview-core/   # Format detection, natural-sorted playlist, decoder (raster/GIF/WebP/SVG), EXIF, histogram, LRU preloader, crop/edit/export
├── quickview-linux/  # Wayland/X11 clipboard, FileManager1 Show in Folder, XDG FileChooser/Wallpaper/Settings portals, Trash + restore
└── quickview/        # Iced 0.14 GPU desktop binary + custom ImageViewport & Crop widget
packaging/            # .desktop entry, SVG icon, AppStream metainfo
scripts/              # One-command user installer & default MIME registration
```

## Install via APT (Ubuntu / Debian)

Available for Ubuntu 24.04 LTS+, 25.x, 26.04 LTS+, and Debian 13+ (`amd64`) via the signed [MoreBrackets APT repository](https://morebrackets.github.io/apt/) (GPG fingerprint: `313C BACF A5C7 679F 8FE0 B8C2 FA52 F9BB D7C4 337A`):

```bash
# 1. Add the MoreBrackets archive signing keyring once
curl -fsSL https://morebrackets.github.io/apt/morebrackets-archive-keyring.gpg \
  | sudo tee /usr/share/keyrings/morebrackets-archive-keyring.gpg >/dev/null

# 2. Add the APT repository (DEB822 format)
cat <<'EOF' | sudo tee /etc/apt/sources.list.d/morebrackets.sources >/dev/null
Types: deb
URIs: https://morebrackets.github.io/apt
Suites: stable
Components: main
Signed-By: /usr/share/keyrings/morebrackets-archive-keyring.gpg
EOF

# 3. Install QuickView (and optionally QuickFM from the same repo)
sudo apt update && sudo apt install quickview

# 4. Optional: set QuickView as your default image viewer
quickview --set-default
```

Updates arrive automatically with `sudo apt update && sudo apt upgrade`. You can also download standalone `.deb` packages directly from [GitHub Releases](https://github.com/morebrackets/quickview/releases).

## Build from Source

```bash
# Default release build (GPU-accelerated wgpu + tiny-skia fallback)
cargo run --release -- /path/to/photo.png

# Minimal software-only build (tiny-skia only, no wgpu)
cargo run --release --no-default-features -- /path/to/photo.png

# Install for the current user & set as default viewer for all image MIME types
./scripts/install.sh

# Run formatting, Clippy, and workspace tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Key Shortcuts

| Shortcut | Action |
|---|---|
| `Left` / `Right` / Mouse Back & Forward | Previous / Next image in folder |
| `Home` / `End` | First / Last image in folder |
| Scroll / `+` / `-` | Smooth cursor-anchored zoom in / out |
| `0` / `1` / Double-click | Fit to Window / Actual Size (`100%`) / Toggle |
| `I` | Toggle Properties, EXIF & Histogram sidebar |
| `C` | Toggle Interactive Crop & Edit mode (`Enter` to apply) |
| `[` / `]` (or `R`) / `H` / `V` | Rotate Left / Rotate Right / Flip Horizontal / Flip Vertical |
| `Ctrl+S` / `Ctrl+Shift+S` | Save / Save As (via native XDG FileChooser portal) |
| `Ctrl+O` / `Ctrl+C` | Open Image / Copy Image pixels to clipboard |
| `F11` (or `F`) / `F5` | Toggle Fullscreen / Slideshow |
| `Space` / `,` / `.` | Play/Pause animated GIF/WebP (or slideshow) / Step frame |
| `T` | Toggle transparency checkerboard |
| `Delete` / `Ctrl+Z` | Move to Trash / Undo Trash |
| `Escape` / `Ctrl+Q` | Exit crop / fullscreen / quit |

## Publishing a New Release to APT

1. Bump `version` in `Cargo.toml`, commit, and push `main`.
2. Tag and push the release:
   ```bash
   git tag -a v1.0.1 -m "QuickView v1.0.1"
   git push origin v1.0.1
   ```
   GitHub Actions ([release.yml](.github/workflows/release.yml)) builds an `ubuntu-24.04` `.deb` package and attaches it to the GitHub Release.
3. Republish the signed APT repository immediately (or let its daily scheduled sync pick it up automatically):
   ```bash
   gh workflow run publish-apt.yml -R morebrackets/apt
   ```
   *(Optional: add a fine-grained GitHub PAT with `Contents: Read & Write` on `morebrackets/apt` as repository secret `APT_DISPATCH_TOKEN` so tagged releases automatically trigger `publish-apt.yml` right away.)*

## License

Released into the public domain under [The Unlicense](LICENSE). Do anything you want with it—zero requirements.

use crate::view::view_app;
use crate::viewport::{ViewportEvent, ViewportState};
use crate::wayland_activation;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::image;
use iced::{Element, Event, Subscription, Task, Theme, event, mouse, time, window};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use quickview_core::{
    AppConfig, AspectPreset, CropRect, DecodedFrame, DecodedImage, EditTransform, ImageCache,
    ImageMetadata, ImagePlaylist, ThemePreference, apply_transform_and_crop, load_config,
    read_image_metadata, save_config, save_edited_image, save_rgba_png,
};
use quickview_linux::{
    PortalTheme, copy_image_rgba, copy_text, move_to_trash, open_file_dialog, query_portal_theme,
    restore_from_trash, save_file_dialog, set_wallpaper, show_in_folder,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub initial_target: Option<PathBuf>,
    pub start_fullscreen: bool,
    pub open_info: Option<bool>,
    pub start_crop: bool,
    pub activation_token: Option<String>,
    pub screenshot_out: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum Message {
    WindowOpened(window::Id),
    TakeScreenshot,
    ScreenshotCaptured(window::Screenshot),
    PortalThemeLoaded(Option<PortalTheme>),
    ImageLoaded {
        request_id: u64,
        path: PathBuf,
        result: Result<(Arc<DecodedImage>, Box<ImageMetadata>), String>,
    },
    Viewport(ViewportEvent),
    NextImage,
    PrevImage,
    FirstImage,
    LastImage,
    ZoomIn,
    ZoomOut,
    ZoomActual,
    ZoomFit,
    ToggleZoomMenu,
    ToggleMainMenu,
    DismissMenus,
    ToggleInfoSidebar,
    ToggleFullscreen,
    ToggleCheckerboard,
    ToggleTheme,
    ToggleSlideshow,
    SlideshowTick,
    AnimationTick,
    ToggleAnimationPlay,
    StepFrame(isize),
    RotateCw,
    RotateCcw,
    FlipH,
    FlipV,
    ToggleCropMode,
    SetCropAspect(AspectPreset),
    ApplyCropInMemory,
    ResetEdits,
    SaveOverwrite,
    SaveAsDialog,
    SaveAsChosen(Result<Option<PathBuf>, String>),
    SaveFinished {
        dest: PathBuf,
        result: Result<(), String>,
    },
    OpenFileDialog,
    OpenFileChosen(Result<Option<PathBuf>, String>),
    ExternalFileDropped(PathBuf),
    CopyImage,
    CopyPath,
    CopyText(String),
    ShowInFolder,
    SetWallpaper,
    MoveToTrash,
    TrashFinished {
        path: PathBuf,
        result: Result<(), String>,
    },
    UndoTrash,
    UndoTrashFinished {
        path: PathBuf,
        result: Result<(), String>,
    },
    ActionNotice(Result<String, String>),
    ClearNotice,
    DirWatchEvent(PathBuf),
    DirectoryWatchReady(mpsc::UnboundedSender<Option<PathBuf>>),
    KeyPressed(Key, Modifiers),
}

pub struct QuickView {
    pub config: AppConfig,
    pub dark_mode: bool,
    pub fullscreen: bool,
    pub playlist: ImagePlaylist,
    pub cache: ImageCache,
    pub current: Option<Arc<DecodedImage>>,
    pub metadata: Option<ImageMetadata>,
    /// Transformed display frames (rebuilt only when `transform` or `current` changes).
    pub display_frames: Vec<(image::Handle, u32, u32)>,
    pub raw_display_frame: Option<DecodedFrame>,
    pub frame_index: usize,
    pub animation_playing: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub viewport: ViewportState,
    pub transform: EditTransform,
    pub crop_mode: bool,
    pub crop_rect: CropRect,
    pub crop_aspect: AspectPreset,
    pub has_unsaved_edits: bool,
    pub main_menu_open: bool,
    pub zoom_menu_open: bool,
    pub slideshow_active: bool,
    pub status_notice: Option<String>,
    pub last_trashed: Option<PathBuf>,
    request_id: u64,
    pending_activation_token: Option<String>,
    screenshot_out: Option<PathBuf>,
    pending_start_crop: bool,
    watch_tx: Option<mpsc::UnboundedSender<Option<PathBuf>>>,
}

impl QuickView {
    pub fn boot(launch: LaunchOptions) -> (Self, Task<Message>) {
        let mut config = load_config();
        if let Some(open_info) = launch.open_info {
            config.info_sidebar_open = open_info;
        }
        let dark_mode = !matches!(config.theme, ThemePreference::Light);
        let playlist = match &launch.initial_target {
            Some(p) => ImagePlaylist::open(p),
            None => ImagePlaylist::default(),
        };

        let mut app = Self {
            config,
            dark_mode,
            fullscreen: launch.start_fullscreen,
            playlist,
            cache: ImageCache::default(),
            current: None,
            metadata: None,
            display_frames: Vec::new(),
            raw_display_frame: None,
            frame_index: 0,
            animation_playing: true,
            loading: false,
            error: None,
            viewport: ViewportState::default(),
            transform: EditTransform::default(),
            crop_mode: false,
            crop_rect: CropRect::default(),
            crop_aspect: AspectPreset::Free,
            has_unsaved_edits: false,
            main_menu_open: false,
            zoom_menu_open: false,
            slideshow_active: false,
            status_notice: None,
            last_trashed: None,
            request_id: 0,
            pending_activation_token: launch.activation_token,
            screenshot_out: launch.screenshot_out,
            pending_start_crop: launch.start_crop,
            watch_tx: None,
        };

        let mut tasks = Vec::new();
        if app.playlist.current().is_some() {
            tasks.push(app.load_current_image());
        }
        if app.config.theme == ThemePreference::System {
            tasks.push(Task::perform(
                query_portal_theme(),
                Message::PortalThemeLoaded,
            ));
        }
        if app.fullscreen {
            tasks.push(window::oldest().then(|id| {
                id.map(|wid| window::set_mode(wid, window::Mode::Fullscreen))
                    .unwrap_or_else(Task::none)
            }));
        }
        if app.pending_activation_token.is_some() {
            tasks.push(window::oldest().then(|id| {
                id.map(|wid| Task::done(Message::WindowOpened(wid)))
                    .unwrap_or_else(Task::none)
            }));
        }
        if app.screenshot_out.is_some() {
            tasks.push(Task::perform(
                async {
                    tokio::time::sleep(Duration::from_millis(750)).await;
                },
                |()| Message::TakeScreenshot,
            ));
        }

        (app, Task::batch(tasks))
    }

    pub fn title(&self) -> String {
        match &self.metadata {
            Some(m) => {
                let dirty = if self.has_unsaved_edits { "• " } else { "" };
                format!("{dirty}{} — QuickView", m.file_name)
            }
            None => "QuickView".to_string(),
        }
    }

    pub fn theme(&self) -> Theme {
        if self.dark_mode {
            Theme::Dark
        } else {
            Theme::Light
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        view_app(self)
    }

    pub fn current_dimensions(&self) -> (u32, u32) {
        if let Some((_, w, h)) = self.display_frames.get(self.frame_index) {
            (*w, *h)
        } else if let Some(img) = &self.current {
            self.transform
                .transformed_dimensions(img.intrinsic_width, img.intrinsic_height)
        } else {
            (0, 0)
        }
    }

    pub fn current_zoom_percent(&self) -> u32 {
        let (w, h) = self.current_dimensions();
        let z = self
            .viewport
            .effective_zoom(self.viewport.last_bounds, w, h);
        (z * 100.0).round().max(1.0) as u32
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let events = event::listen_with(|evt, _status, id| match evt {
            Event::Window(window::Event::Opened { .. }) => Some(Message::WindowOpened(id)),
            Event::Window(window::Event::FileDropped(path)) => {
                Some(Message::ExternalFileDropped(path))
            }
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Back | mouse::Button::Other(8),
            )) => Some(Message::PrevImage),
            Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Forward | mouse::Button::Other(9),
            )) => Some(Message::NextImage),
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                Some(Message::KeyPressed(key, modifiers))
            }
            _ => None,
        });

        let mut subs = vec![events];

        // Directory watcher (paused during screenshot mode)
        if self.screenshot_out.is_none() {
            subs.push(Subscription::run(dir_watch_stream));
        }

        // Animated GIF / WebP playback timer (zero CPU when static or paused)
        if self.animation_playing
            && !self.crop_mode
            && let Some(img) = &self.current
            && img.is_animated()
        {
            let delay = img
                .frames
                .get(self.frame_index)
                .map_or(66, |f| f.delay_ms)
                .max(16) as u64;
            subs.push(time::every(Duration::from_millis(delay)).map(|_| Message::AnimationTick));
        }

        // Slideshow timer
        if self.slideshow_active && self.playlist.len() > 1 && !self.crop_mode {
            let secs = self.config.slideshow_seconds.max(1);
            subs.push(time::every(Duration::from_secs(secs)).map(|_| Message::SlideshowTick));
        }

        Subscription::batch(subs)
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::WindowOpened(id) => {
                if let Some(token) = self.pending_activation_token.take() {
                    let act = window::run(id, move |win| {
                        let _ = wayland_activation::activate_window_with_token(win, &token);
                    })
                    .discard();
                    return Task::batch([act, window::gain_focus(id)]);
                }
                Task::none()
            }

            Message::TakeScreenshot => window::oldest().then(|id| {
                id.map(|wid| window::screenshot(wid).map(Message::ScreenshotCaptured))
                    .unwrap_or_else(Task::none)
            }),

            Message::ScreenshotCaptured(shot) => {
                if let Some(out) = self.screenshot_out.take() {
                    let _ = save_rgba_png(&out, shot.size.width, shot.size.height, &shot.rgba);
                }
                iced::exit()
            }

            Message::PortalThemeLoaded(maybe) => {
                if let Some(t) = maybe {
                    self.dark_mode = t == PortalTheme::Dark;
                }
                Task::none()
            }

            Message::DirectoryWatchReady(tx) => {
                self.watch_tx = Some(tx);
                self.sync_watch_dir();
                Task::none()
            }

            Message::DirWatchEvent(changed_dir) => {
                if self.playlist.directory.as_ref() == Some(&changed_dir) {
                    let prev_path = self.playlist.current().map(PathBuf::from);
                    self.playlist.rescan();
                    if self.playlist.current().map(PathBuf::from) != prev_path {
                        return self.load_current_image();
                    }
                }
                Task::none()
            }

            Message::ImageLoaded {
                request_id,
                path,
                result,
            } => {
                if request_id != self.request_id {
                    return Task::none();
                }
                self.loading = false;
                match result {
                    Ok((decoded, meta)) => {
                        self.error = None;
                        let (iw, ih) = (decoded.intrinsic_width, decoded.intrinsic_height);
                        self.current = Some(decoded);
                        self.metadata = Some(*meta);
                        self.transform = EditTransform::default();
                        if self.pending_start_crop {
                            self.pending_start_crop = false;
                            self.crop_mode = true;
                            self.crop_aspect = AspectPreset::Wide16x9;
                            self.crop_rect = CropRect::fitted_to_aspect(self.crop_aspect, iw, ih);
                        } else {
                            self.crop_mode = false;
                        }
                        self.has_unsaved_edits = false;
                        self.frame_index = 0;
                        self.animation_playing = true;
                        self.viewport.reset_fit();
                        self.rebuild_display_handles();
                        self.cache.preload_neighbors(self.playlist.neighbors(2));
                    }
                    Err(e) => {
                        self.current = None;
                        self.display_frames.clear();
                        self.raw_display_frame = None;
                        self.error = Some(format!("Unable to open {}: {e}", path.display()));
                    }
                }
                Task::none()
            }

            Message::Viewport(ev) => {
                let (w, h) = self.current_dimensions();
                match ev {
                    ViewportEvent::BoundsChanged(size) => {
                        self.viewport.last_bounds = size;
                        self.viewport.clamp_pan(size, w, h);
                    }
                    ViewportEvent::ZoomAt {
                        factor,
                        cursor,
                        bounds,
                    } => {
                        self.main_menu_open = false;
                        self.zoom_menu_open = false;
                        self.viewport
                            .zoom_around_point(factor, cursor, bounds, w, h);
                    }
                    ViewportEvent::PanDelta { delta, bounds } => {
                        if !self.viewport.fit_to_window {
                            self.viewport.pan.x += delta.x;
                            self.viewport.pan.y += delta.y;
                            self.viewport.clamp_pan(bounds, w, h);
                        }
                    }
                    ViewportEvent::ToggleFitActual => {
                        if self.viewport.fit_to_window {
                            self.viewport.set_zoom_centered(1.0);
                        } else {
                            self.viewport.reset_fit();
                        }
                    }
                    ViewportEvent::ResetFit => {
                        self.viewport.reset_fit();
                    }
                    ViewportEvent::CropChanged(rect) => {
                        self.crop_rect = rect.clamped();
                    }
                }
                Task::none()
            }

            Message::NextImage => {
                self.close_popovers();
                if self.playlist.step(1).is_some() {
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::PrevImage => {
                self.close_popovers();
                if self.playlist.step(-1).is_some() {
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::FirstImage => {
                self.close_popovers();
                if self.playlist.jump_first().is_some() {
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::LastImage => {
                self.close_popovers();
                if self.playlist.jump_last().is_some() {
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::ZoomIn => {
                let (w, h) = self.current_dimensions();
                let cur = self
                    .viewport
                    .effective_zoom(self.viewport.last_bounds, w, h);
                self.viewport.set_zoom_centered(cur * 1.25);
                Task::none()
            }

            Message::ZoomOut => {
                let (w, h) = self.current_dimensions();
                let cur = self
                    .viewport
                    .effective_zoom(self.viewport.last_bounds, w, h);
                self.viewport.set_zoom_centered(cur / 1.25);
                Task::none()
            }

            Message::ZoomActual => {
                self.zoom_menu_open = false;
                self.viewport.set_zoom_centered(1.0);
                self.viewport.pan = iced::Vector::ZERO;
                Task::none()
            }

            Message::ZoomFit => {
                self.zoom_menu_open = false;
                self.viewport.reset_fit();
                Task::none()
            }

            Message::ToggleZoomMenu => {
                self.main_menu_open = false;
                self.zoom_menu_open = !self.zoom_menu_open;
                Task::none()
            }

            Message::ToggleMainMenu => {
                self.zoom_menu_open = false;
                self.main_menu_open = !self.main_menu_open;
                Task::none()
            }

            Message::DismissMenus => {
                self.close_popovers();
                Task::none()
            }

            Message::ToggleInfoSidebar => {
                self.close_popovers();
                self.config.info_sidebar_open = !self.config.info_sidebar_open;
                save_config(&self.config);
                Task::none()
            }

            Message::ToggleFullscreen => {
                self.close_popovers();
                self.fullscreen = !self.fullscreen;
                let mode = if self.fullscreen {
                    window::Mode::Fullscreen
                } else {
                    window::Mode::Windowed
                };
                window::oldest().then(move |id| {
                    id.map(|wid| window::set_mode(wid, mode))
                        .unwrap_or_else(Task::none)
                })
            }

            Message::ToggleCheckerboard => {
                self.close_popovers();
                self.config.show_checkerboard = !self.config.show_checkerboard;
                save_config(&self.config);
                Task::none()
            }

            Message::ToggleTheme => {
                self.close_popovers();
                self.dark_mode = !self.dark_mode;
                self.config.theme = if self.dark_mode {
                    ThemePreference::Dark
                } else {
                    ThemePreference::Light
                };
                save_config(&self.config);
                Task::none()
            }

            Message::ToggleSlideshow => {
                self.close_popovers();
                self.slideshow_active = !self.slideshow_active;
                self.set_notice(if self.slideshow_active {
                    "Slideshow started (Space to pause)"
                } else {
                    "Slideshow paused"
                })
            }

            Message::SlideshowTick => {
                if self.slideshow_active && self.playlist.step(1).is_some() {
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::AnimationTick => {
                if let Some(img) = &self.current
                    && img.is_animated()
                {
                    self.frame_index = (self.frame_index + 1) % self.display_frames.len().max(1);
                }
                Task::none()
            }

            Message::ToggleAnimationPlay => {
                if let Some(img) = &self.current
                    && img.is_animated()
                {
                    self.animation_playing = !self.animation_playing;
                    return Task::none();
                }
                if self.slideshow_active {
                    self.slideshow_active = false;
                    return self.set_notice("Slideshow paused");
                }
                Task::none()
            }

            Message::StepFrame(delta) => {
                if let Some(img) = &self.current
                    && img.is_animated()
                    && !self.display_frames.is_empty()
                {
                    self.animation_playing = false;
                    let len = self.display_frames.len() as isize;
                    self.frame_index =
                        ((self.frame_index as isize + delta).rem_euclid(len)) as usize;
                }
                Task::none()
            }

            Message::RotateCw => {
                self.close_popovers();
                if self.current.is_some() {
                    self.transform.rotate_cw();
                    self.has_unsaved_edits = true;
                    self.rebuild_display_handles();
                    self.viewport.reset_fit();
                }
                Task::none()
            }

            Message::RotateCcw => {
                self.close_popovers();
                if self.current.is_some() {
                    self.transform.rotate_ccw();
                    self.has_unsaved_edits = true;
                    self.rebuild_display_handles();
                    self.viewport.reset_fit();
                }
                Task::none()
            }

            Message::FlipH => {
                self.close_popovers();
                if self.current.is_some() {
                    self.transform.toggle_flip_h();
                    self.has_unsaved_edits = true;
                    self.rebuild_display_handles();
                }
                Task::none()
            }

            Message::FlipV => {
                self.close_popovers();
                if self.current.is_some() {
                    self.transform.toggle_flip_v();
                    self.has_unsaved_edits = true;
                    self.rebuild_display_handles();
                }
                Task::none()
            }

            Message::ToggleCropMode => {
                self.close_popovers();
                if self.current.is_none() {
                    return Task::none();
                }
                self.crop_mode = !self.crop_mode;
                if self.crop_mode {
                    self.viewport.reset_fit();
                    self.crop_aspect = AspectPreset::Free;
                    self.crop_rect = CropRect::default();
                }
                Task::none()
            }

            Message::SetCropAspect(aspect) => {
                self.crop_aspect = aspect;
                let (w, h) = self.current_dimensions();
                self.crop_rect = CropRect::fitted_to_aspect(aspect, w, h);
                Task::none()
            }

            Message::ApplyCropInMemory => {
                let Some(frame) = self.active_transformed_frame() else {
                    return Task::none();
                };
                match apply_transform_and_crop(
                    &frame,
                    EditTransform::default(),
                    Some(self.crop_rect),
                ) {
                    Ok(cropped) => {
                        let (cw, ch) = cropped.dimensions();
                        let raw = cropped.into_raw();
                        let hist = quickview_core::decode::compute_histogram(&raw);
                        let arc_bytes: Arc<[u8]> = Arc::from(raw.into_boxed_slice());
                        let path = self
                            .current
                            .as_ref()
                            .map(|c| c.path.clone())
                            .unwrap_or_default();
                        let fmt = self
                            .current
                            .as_ref()
                            .map(|c| c.format_label.clone())
                            .unwrap_or_else(|| "PNG".to_string());
                        self.current = Some(Arc::new(DecodedImage {
                            path,
                            frames: vec![DecodedFrame {
                                rgba: arc_bytes,
                                width: cw,
                                height: ch,
                                delay_ms: 0,
                            }],
                            intrinsic_width: cw,
                            intrinsic_height: ch,
                            format_label: fmt,
                            color_space: "Rgba8".to_string(),
                            is_vector: false,
                            histogram: hist,
                        }));
                        self.transform = EditTransform::default();
                        self.crop_mode = false;
                        self.has_unsaved_edits = true;
                        self.frame_index = 0;
                        self.viewport.reset_fit();
                        self.rebuild_display_handles();
                        self.set_notice(format!("Cropped to {cw} × {ch} — press Ctrl+S to save"))
                    }
                    Err(e) => self.set_notice(format!("Crop failed: {e}")),
                }
            }

            Message::ResetEdits => {
                self.close_popovers();
                self.crop_mode = false;
                self.transform = EditTransform::default();
                self.has_unsaved_edits = false;
                if let Some(p) = self.playlist.current().map(PathBuf::from) {
                    self.cache.invalidate(&p);
                    return self.load_current_image();
                }
                Task::none()
            }

            Message::SaveOverwrite => {
                self.close_popovers();
                let Some(dest) = self.playlist.current().map(PathBuf::from) else {
                    return Task::none();
                };
                if quickview_core::is_svg_path(&dest) {
                    return self.update(Message::SaveAsDialog);
                }
                self.save_to_destination(dest)
            }

            Message::SaveAsDialog => {
                self.close_popovers();
                let Some(cur) = self.playlist.current().map(PathBuf::from) else {
                    return Task::none();
                };
                let dir = cur.parent().map(std::path::Path::to_path_buf);
                let stem = cur
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "image".to_string());
                let ext = cur
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase)
                    .filter(|e| {
                        matches!(
                            e.as_str(),
                            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tiff" | "qoi"
                        )
                    })
                    .unwrap_or_else(|| "png".to_string());
                let suggested = format!("{stem}-edited.{ext}");
                Task::perform(save_file_dialog(dir, suggested), Message::SaveAsChosen)
            }

            Message::SaveAsChosen(res) => match res {
                Ok(Some(dest)) => self.save_to_destination(dest),
                Ok(None) => Task::none(),
                Err(e) => self.set_notice(format!("Save dialog error: {e}")),
            },

            Message::SaveFinished { dest, result } => match result {
                Ok(()) => {
                    self.has_unsaved_edits = false;
                    self.crop_mode = false;
                    self.cache.invalidate(&dest);
                    let name = dest
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| dest.display().to_string());
                    self.playlist = ImagePlaylist::open(&dest);
                    let reload = self.load_current_image();
                    let notice = self.set_notice(format!("Saved {name}"));
                    Task::batch([reload, notice])
                }
                Err(e) => self.set_notice(format!("Save failed: {e}")),
            },

            Message::OpenFileDialog => {
                self.close_popovers();
                let dir = self.playlist.directory.clone();
                Task::perform(open_file_dialog(dir), Message::OpenFileChosen)
            }

            Message::OpenFileChosen(res) => match res {
                Ok(Some(path)) => self.open_path(path),
                Ok(None) => Task::none(),
                Err(e) => self.set_notice(format!("Open dialog error: {e}")),
            },

            Message::ExternalFileDropped(path) => self.open_path(path),

            Message::CopyImage => {
                self.close_popovers();
                let Some(frame) = self.active_transformed_frame() else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            copy_image_rgba(frame.width, frame.height, &frame.rgba)
                                .map(|()| "Copied image to clipboard".to_string())
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::ActionNotice,
                )
            }

            Message::CopyPath => {
                self.close_popovers();
                let Some(p) = self.playlist.current().map(|p| p.display().to_string()) else {
                    return Task::none();
                };
                self.update(Message::CopyText(p))
            }

            Message::CopyText(text) => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || {
                        copy_text(&text).map(|()| "Copied to clipboard".to_string())
                    })
                    .await
                    .map_err(|e| e.to_string())?
                },
                Message::ActionNotice,
            ),

            Message::ShowInFolder => {
                self.close_popovers();
                let Some(path) = self.playlist.current().map(PathBuf::from) else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        show_in_folder(path)
                            .await
                            .map(|()| "Opened folder".to_string())
                    },
                    Message::ActionNotice,
                )
            }

            Message::SetWallpaper => {
                self.close_popovers();
                let Some(path) = self.playlist.current().map(PathBuf::from) else {
                    return Task::none();
                };
                Task::perform(
                    async move {
                        set_wallpaper(path)
                            .await
                            .map(|()| "Wallpaper updated".to_string())
                    },
                    Message::ActionNotice,
                )
            }

            Message::MoveToTrash => {
                self.close_popovers();
                let Some(path) = self.playlist.current().map(PathBuf::from) else {
                    return Task::none();
                };
                let p_clone = path.clone();
                Task::perform(async move { move_to_trash(p_clone).await }, move |result| {
                    Message::TrashFinished {
                        path: path.clone(),
                        result,
                    }
                })
            }

            Message::TrashFinished { path, result } => match result {
                Ok(()) => {
                    self.cache.invalidate(&path);
                    self.last_trashed = Some(path.clone());
                    let next = self.playlist.remove_path(&path);
                    let load = if next.is_some() {
                        self.load_current_image()
                    } else {
                        self.current = None;
                        self.metadata = None;
                        self.display_frames.clear();
                        self.raw_display_frame = None;
                        Task::none()
                    };
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let notice = self.set_notice(format!("Moved {name} to Trash"));
                    Task::batch([load, notice])
                }
                Err(e) => self.set_notice(format!("Trash error: {e}")),
            },

            Message::UndoTrash => {
                let Some(path) = self.last_trashed.take() else {
                    return Task::none();
                };
                let p_clone = path.clone();
                Task::perform(
                    async move { restore_from_trash(p_clone).await },
                    move |result| Message::UndoTrashFinished {
                        path: path.clone(),
                        result,
                    },
                )
            }

            Message::UndoTrashFinished { path, result } => match result {
                Ok(()) => {
                    let open = self.open_path(path);
                    let notice = self.set_notice("Restored from Trash");
                    Task::batch([open, notice])
                }
                Err(e) => self.set_notice(format!("Restore failed: {e}")),
            },

            Message::ActionNotice(res) => match res {
                Ok(msg) => self.set_notice(msg),
                Err(err) => self.set_notice(format!("Error: {err}")),
            },

            Message::ClearNotice => {
                self.status_notice = None;
                Task::none()
            }

            Message::KeyPressed(key, mods) => self.handle_key(key, mods),
        }
    }

    fn open_path(&mut self, path: PathBuf) -> Task<Message> {
        self.close_popovers();
        self.playlist = ImagePlaylist::open(&path);
        self.sync_watch_dir();
        self.load_current_image()
    }

    fn load_current_image(&mut self) -> Task<Message> {
        let Some(path) = self.playlist.current().map(PathBuf::from) else {
            self.current = None;
            self.metadata = None;
            self.display_frames.clear();
            self.raw_display_frame = None;
            return Task::none();
        };

        self.request_id += 1;
        let req_id = self.request_id;

        // Instant 0 ms path when the adjacent preloader already decoded this image!
        if let Some(cached) = self.cache.get(&path) {
            let meta = Box::new(read_image_metadata(&path));
            return Task::done(Message::ImageLoaded {
                request_id: req_id,
                path,
                result: Ok((cached, meta)),
            });
        }

        self.loading = true;
        self.error = None;
        let cache = self.cache.clone();
        let p_clone = path.clone();
        Task::perform(
            async move {
                let decoded = cache
                    .load_or_decode(p_clone.clone())
                    .await
                    .map_err(|e| e.to_string())?;
                let meta_path = p_clone.clone();
                let meta = tokio::task::spawn_blocking(move || read_image_metadata(&meta_path))
                    .await
                    .map_err(|e| e.to_string())?;
                Ok((decoded, Box::new(meta)))
            },
            move |result| Message::ImageLoaded {
                request_id: req_id,
                path: path.clone(),
                result,
            },
        )
    }

    fn rebuild_display_handles(&mut self) {
        self.display_frames.clear();
        self.raw_display_frame = None;
        let Some(img) = &self.current else {
            return;
        };

        if self.transform.is_identity() {
            for f in &img.frames {
                let handle = image::Handle::from_rgba(f.width, f.height, f.rgba.to_vec());
                self.display_frames.push((handle, f.width, f.height));
            }
            if let Some(first) = img.frames.first() {
                self.raw_display_frame = Some(first.clone());
            }
        } else {
            for (idx, f) in img.frames.iter().enumerate() {
                if let Ok(rgba_img) = apply_transform_and_crop(f, self.transform, None) {
                    let (w, h) = rgba_img.dimensions();
                    let raw = rgba_img.into_raw();
                    let handle = image::Handle::from_rgba(w, h, raw.clone());
                    if idx == 0 {
                        self.raw_display_frame = Some(DecodedFrame {
                            rgba: Arc::from(raw.into_boxed_slice()),
                            width: w,
                            height: h,
                            delay_ms: f.delay_ms,
                        });
                    }
                    self.display_frames.push((handle, w, h));
                }
            }
        }
        if self.frame_index >= self.display_frames.len() {
            self.frame_index = 0;
        }
    }

    fn active_transformed_frame(&self) -> Option<DecodedFrame> {
        let img = self.current.as_ref()?;
        let base = img
            .frames
            .get(self.frame_index)
            .or_else(|| img.frames.first())?;
        if self.transform.is_identity() {
            return Some(base.clone());
        }
        let rgba_img = apply_transform_and_crop(base, self.transform, None).ok()?;
        let (w, h) = rgba_img.dimensions();
        Some(DecodedFrame {
            rgba: Arc::from(rgba_img.into_raw().into_boxed_slice()),
            width: w,
            height: h,
            delay_ms: base.delay_ms,
        })
    }

    fn save_to_destination(&mut self, dest: PathBuf) -> Task<Message> {
        let Some(frame) = self.active_transformed_frame() else {
            return Task::none();
        };
        let crop = self.crop_mode.then_some(self.crop_rect);
        let dest_clone = dest.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let out = apply_transform_and_crop(&frame, EditTransform::default(), crop)
                        .map_err(|e| e.to_string())?;
                    save_edited_image(&out, &dest_clone).map_err(|e| e.to_string())
                })
                .await
                .map_err(|e| e.to_string())?
            },
            move |result| Message::SaveFinished {
                dest: dest.clone(),
                result,
            },
        )
    }

    fn set_notice(&mut self, msg: impl Into<String>) -> Task<Message> {
        self.status_notice = Some(msg.into());
        Task::perform(
            async {
                tokio::time::sleep(Duration::from_secs(3)).await;
            },
            |()| Message::ClearNotice,
        )
    }

    fn close_popovers(&mut self) {
        self.main_menu_open = false;
        self.zoom_menu_open = false;
    }

    fn sync_watch_dir(&self) {
        if let Some(tx) = &self.watch_tx {
            let _ = tx.send(self.playlist.directory.clone());
        }
    }

    fn handle_key(&mut self, key: Key, mods: Modifiers) -> Task<Message> {
        if mods.control() {
            return match key.as_ref() {
                Key::Character("o") => self.update(Message::OpenFileDialog),
                Key::Character("s") if mods.shift() => self.update(Message::SaveAsDialog),
                Key::Character("s") => self.update(Message::SaveOverwrite),
                Key::Character("c") => self.update(Message::CopyImage),
                Key::Character("z") if self.last_trashed.is_some() => {
                    self.update(Message::UndoTrash)
                }
                Key::Character("0") => self.update(Message::ZoomFit),
                Key::Character("1") => self.update(Message::ZoomActual),
                Key::Character("+" | "=") => self.update(Message::ZoomIn),
                Key::Character("-") => self.update(Message::ZoomOut),
                Key::Character("q" | "w") => iced::exit(),
                _ => Task::none(),
            };
        }

        match key.as_ref() {
            Key::Named(Named::Escape) => {
                if self.main_menu_open || self.zoom_menu_open {
                    self.close_popovers();
                    Task::none()
                } else if self.crop_mode {
                    self.crop_mode = false;
                    Task::none()
                } else if self.fullscreen {
                    self.update(Message::ToggleFullscreen)
                } else {
                    iced::exit()
                }
            }
            Key::Named(Named::ArrowRight) => self.update(Message::NextImage),
            Key::Named(Named::ArrowLeft) => self.update(Message::PrevImage),
            Key::Named(Named::Home) => self.update(Message::FirstImage),
            Key::Named(Named::End) => self.update(Message::LastImage),
            Key::Named(Named::F11) => self.update(Message::ToggleFullscreen),
            Key::Named(Named::F5) => self.update(Message::ToggleSlideshow),
            Key::Named(Named::Delete) => self.update(Message::MoveToTrash),
            Key::Named(Named::Space) => self.update(Message::ToggleAnimationPlay),
            Key::Named(Named::Enter) if self.crop_mode => self.update(Message::ApplyCropInMemory),
            Key::Character("f") => self.update(Message::ToggleFullscreen),
            Key::Character("i") => self.update(Message::ToggleInfoSidebar),
            Key::Character("c") => self.update(Message::ToggleCropMode),
            Key::Character("t") => self.update(Message::ToggleCheckerboard),
            Key::Character("+" | "=") => self.update(Message::ZoomIn),
            Key::Character("-") => self.update(Message::ZoomOut),
            Key::Character("0") => self.update(Message::ZoomFit),
            Key::Character("1") => self.update(Message::ZoomActual),
            Key::Character("]" | "r") => self.update(Message::RotateCw),
            Key::Character("[") => self.update(Message::RotateCcw),
            Key::Character("h") => self.update(Message::FlipH),
            Key::Character("v") => self.update(Message::FlipV),
            Key::Character(".") => self.update(Message::StepFrame(1)),
            Key::Character(",") => self.update(Message::StepFrame(-1)),
            _ => Task::none(),
        }
    }
}

fn dir_watch_stream() -> impl iced::futures::Stream<Item = Message> {
    use iced::futures::SinkExt;

    iced::stream::channel(32, async |mut output| {
        let (dir_tx, mut dir_rx) = mpsc::unbounded_channel::<Option<PathBuf>>();
        let (ev_tx, mut ev_rx) = mpsc::unbounded_channel::<PathBuf>();
        let _ = output.send(Message::DirectoryWatchReady(dir_tx)).await;

        let ev_tx_cb = ev_tx.clone();
        let mut watcher: Option<RecommendedWatcher> =
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(event) = res
                    && matches!(
                        event.kind,
                        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(_)
                    )
                    && let Some(parent) = event.paths.first().and_then(|p| p.parent())
                {
                    let _ = ev_tx_cb.send(parent.to_path_buf());
                }
            })
            .ok();
        let mut watched: Option<PathBuf> = None;

        loop {
            tokio::select! {
                Some(next_dir) = dir_rx.recv() => {
                    if let Some(w) = &mut watcher {
                        if let Some(old) = watched.take() {
                            let _ = w.unwatch(&old);
                        }
                        if let Some(dir) = next_dir
                            && w.watch(&dir, RecursiveMode::NonRecursive).is_ok()
                        {
                            watched = Some(dir);
                        }
                    }
                }
                Some(changed) = ev_rx.recv() => {
                    if output.send(Message::DirWatchEvent(changed)).await.is_err() {
                        break;
                    }
                }
                else => break,
            }
        }
    })
}

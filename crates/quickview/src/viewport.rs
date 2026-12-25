use crate::ui_theme::Palette;
use iced::advanced::image as adv_image;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{Tree, Widget, tree};
use iced::advanced::{Clipboard, Shell};
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::image;
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Shadow, Size, Theme,
    Vector, mouse,
};
use quickview_core::{AspectPreset, CropRect, Histogram};
use std::time::{Duration, Instant};

/// Zoom and pan state for the interactive image viewport.
#[derive(Debug, Clone, Copy)]
pub struct ViewportState {
    pub fit_to_window: bool,
    pub zoom: f32,
    pub pan: Vector,
    pub last_bounds: Size,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            fit_to_window: true,
            zoom: 1.0,
            pan: Vector::ZERO,
            last_bounds: Size::new(960.0, 640.0),
        }
    }
}

impl ViewportState {
    pub fn reset_fit(&mut self) {
        self.fit_to_window = true;
        self.pan = Vector::ZERO;
    }

    pub fn effective_zoom(&self, bounds: Size, img_w: u32, img_h: u32) -> f32 {
        if self.fit_to_window {
            fit_scale(bounds, img_w, img_h)
        } else {
            self.zoom.clamp(0.05, 20.0)
        }
    }

    pub fn set_zoom_centered(&mut self, new_zoom: f32) {
        self.fit_to_window = false;
        self.zoom = new_zoom.clamp(0.05, 20.0);
    }

    pub fn zoom_around_point(
        &mut self,
        factor: f32,
        cursor: Point,
        bounds: Rectangle,
        img_w: u32,
        img_h: u32,
    ) {
        let old_zoom = self.effective_zoom(bounds.size(), img_w, img_h);
        let new_zoom = (old_zoom * factor).clamp(0.05, 20.0);
        if (new_zoom - old_zoom).abs() < 1e-5 {
            return;
        }
        let center = Point::new(
            bounds.x + bounds.width * 0.5,
            bounds.y + bounds.height * 0.5,
        );
        let rel_x = cursor.x - center.x - self.pan.x;
        let rel_y = cursor.y - center.y - self.pan.y;
        let ratio = new_zoom / old_zoom;
        self.fit_to_window = false;
        self.zoom = new_zoom;
        self.pan = Vector::new(
            self.pan.x + rel_x * (1.0 - ratio),
            self.pan.y + rel_y * (1.0 - ratio),
        );
        self.clamp_pan(bounds.size(), img_w, img_h);
    }

    pub fn clamp_pan(&mut self, bounds: Size, img_w: u32, img_h: u32) {
        if self.fit_to_window {
            self.pan = Vector::ZERO;
            return;
        }
        let z = self.effective_zoom(bounds, img_w, img_h);
        let disp_w = img_w as f32 * z;
        let disp_h = img_h as f32 * z;
        let max_x = ((disp_w - bounds.width) * 0.5).max(0.0) + 48.0;
        let max_y = ((disp_h - bounds.height) * 0.5).max(0.0) + 48.0;
        if disp_w <= bounds.width {
            self.pan.x = 0.0;
        } else {
            self.pan.x = self.pan.x.clamp(-max_x, max_x);
        }
        if disp_h <= bounds.height {
            self.pan.y = 0.0;
        } else {
            self.pan.y = self.pan.y.clamp(-max_y, max_y);
        }
    }
}

pub fn fit_scale(bounds: Size, img_w: u32, img_h: u32) -> f32 {
    if img_w == 0 || img_h == 0 || bounds.width <= 1.0 || bounds.height <= 1.0 {
        return 1.0;
    }
    let pad = 16.0;
    let avail_w = (bounds.width - pad).max(32.0);
    let avail_h = (bounds.height - pad).max(32.0);
    let sx = avail_w / img_w as f32;
    let sy = avail_h / img_h as f32;
    // Don't upscale tiny raster images above 100% in Fit mode? Scale cleanly up to fit nicely,
    // capped at 1.0 for raster unless image is small (< 256px) or vector.
    sx.min(sy).clamp(0.02, 4.0)
}

#[derive(Debug, Clone)]
pub enum ViewportEvent {
    ZoomAt {
        factor: f32,
        cursor: Point,
        bounds: Rectangle,
    },
    PanDelta {
        delta: Vector,
        bounds: Size,
    },
    ToggleFitActual,
    ResetFit,
    BoundsChanged(Size),
    CropChanged(CropRect),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CropHandle {
    Move,
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

#[derive(Default)]
struct InteractionState {
    dragging_pan: bool,
    last_cursor: Option<Point>,
    last_click: Option<(Instant, Point)>,
    crop_drag: Option<(CropHandle, Point, CropRect)>,
    hover_handle: Option<CropHandle>,
}

/// Custom GPU-accelerated image viewer widget supporting smooth zoom, pan, transparency
/// checkerboard, and interactive 8-handle crop overlay.
pub struct ImageViewport<Message> {
    handle: image::Handle,
    img_w: u32,
    img_h: u32,
    state: ViewportState,
    show_checkerboard: bool,
    crop: Option<(CropRect, AspectPreset)>,
    on_event: Box<dyn Fn(ViewportEvent) -> Message>,
}

impl<Message> ImageViewport<Message> {
    pub fn new(
        handle: image::Handle,
        img_w: u32,
        img_h: u32,
        state: ViewportState,
        show_checkerboard: bool,
        crop: Option<(CropRect, AspectPreset)>,
        on_event: impl Fn(ViewportEvent) -> Message + 'static,
    ) -> Self {
        Self {
            handle,
            img_w: img_w.max(1),
            img_h: img_h.max(1),
            state,
            show_checkerboard,
            crop,
            on_event: Box::new(on_event),
        }
    }

    fn image_rect(&self, bounds: Rectangle) -> Rectangle {
        let z = self
            .state
            .effective_zoom(bounds.size(), self.img_w, self.img_h);
        let w = self.img_w as f32 * z;
        let h = self.img_h as f32 * z;
        let x = bounds.x + (bounds.width - w) * 0.5 + self.state.pan.x;
        let y = bounds.y + (bounds.height - h) * 0.5 + self.state.pan.y;
        Rectangle {
            x,
            y,
            width: w,
            height: h,
        }
    }
}

fn crop_screen_rect(img_rect: Rectangle, crop: CropRect) -> Rectangle {
    let c = crop.clamped();
    Rectangle {
        x: img_rect.x + c.x * img_rect.width,
        y: img_rect.y + c.y * img_rect.height,
        width: c.w * img_rect.width,
        height: c.h * img_rect.height,
    }
}

fn hit_test_crop_handle(cursor: Point, rect: Rectangle) -> Option<CropHandle> {
    let r = 12.0;
    let near = |px: f32, py: f32| (cursor.x - px).abs() <= r && (cursor.y - py).abs() <= r;
    let left = rect.x;
    let right = rect.x + rect.width;
    let top = rect.y;
    let bottom = rect.y + rect.height;
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;

    if near(left, top) {
        return Some(CropHandle::TopLeft);
    }
    if near(right, top) {
        return Some(CropHandle::TopRight);
    }
    if near(right, bottom) {
        return Some(CropHandle::BottomRight);
    }
    if near(left, bottom) {
        return Some(CropHandle::BottomLeft);
    }
    if near(cx, top) {
        return Some(CropHandle::Top);
    }
    if near(cx, bottom) {
        return Some(CropHandle::Bottom);
    }
    if near(left, cy) {
        return Some(CropHandle::Left);
    }
    if near(right, cy) {
        return Some(CropHandle::Right);
    }
    if rect.contains(cursor) {
        return Some(CropHandle::Move);
    }
    None
}

fn apply_crop_drag(
    handle: CropHandle,
    start: CropRect,
    dx_norm: f32,
    dy_norm: f32,
    aspect: AspectPreset,
    img_w: u32,
    img_h: u32,
) -> CropRect {
    let min_dim = 0.04;
    let mut x1 = start.x;
    let mut y1 = start.y;
    let mut x2 = start.x + start.w;
    let mut y2 = start.y + start.h;

    match handle {
        CropHandle::Move => {
            let nx = (start.x + dx_norm).clamp(0.0, 1.0 - start.w);
            let ny = (start.y + dy_norm).clamp(0.0, 1.0 - start.h);
            return CropRect {
                x: nx,
                y: ny,
                w: start.w,
                h: start.h,
            };
        }
        CropHandle::TopLeft => {
            x1 = (x1 + dx_norm).clamp(0.0, x2 - min_dim);
            y1 = (y1 + dy_norm).clamp(0.0, y2 - min_dim);
        }
        CropHandle::TopRight => {
            x2 = (x2 + dx_norm).clamp(x1 + min_dim, 1.0);
            y1 = (y1 + dy_norm).clamp(0.0, y2 - min_dim);
        }
        CropHandle::BottomRight => {
            x2 = (x2 + dx_norm).clamp(x1 + min_dim, 1.0);
            y2 = (y2 + dy_norm).clamp(y1 + min_dim, 1.0);
        }
        CropHandle::BottomLeft => {
            x1 = (x1 + dx_norm).clamp(0.0, x2 - min_dim);
            y2 = (y2 + dy_norm).clamp(y1 + min_dim, 1.0);
        }
        CropHandle::Top => {
            y1 = (y1 + dy_norm).clamp(0.0, y2 - min_dim);
        }
        CropHandle::Bottom => {
            y2 = (y2 + dy_norm).clamp(y1 + min_dim, 1.0);
        }
        CropHandle::Left => {
            x1 = (x1 + dx_norm).clamp(0.0, x2 - min_dim);
        }
        CropHandle::Right => {
            x2 = (x2 + dx_norm).clamp(x1 + min_dim, 1.0);
        }
    }

    let mut w = (x2 - x1).max(min_dim);
    let mut h = (y2 - y1).max(min_dim);

    if let Some(target_ratio) = aspect.ratio(img_w, img_h) {
        let img_ratio = img_w.max(1) as f32 / img_h.max(1) as f32;
        // w_norm * img_w / (h_norm * img_h) = target_ratio => w_norm / h_norm = target_ratio / img_ratio
        let norm_ratio = target_ratio / img_ratio;
        match handle {
            CropHandle::Top | CropHandle::Bottom => {
                w = (h * norm_ratio).clamp(min_dim, 1.0);
                h = (w / norm_ratio).clamp(min_dim, 1.0);
                let cx = (x1 + x2) * 0.5;
                x1 = (cx - w * 0.5).clamp(0.0, 1.0 - w);
                if handle == CropHandle::Top {
                    y1 = (y2 - h).max(0.0);
                }
            }
            _ => {
                h = (w / norm_ratio).clamp(min_dim, 1.0);
                w = (h * norm_ratio).clamp(min_dim, 1.0);
                if matches!(
                    handle,
                    CropHandle::TopLeft | CropHandle::BottomLeft | CropHandle::Left
                ) {
                    x1 = (x2 - w).max(0.0);
                }
                if matches!(handle, CropHandle::TopLeft | CropHandle::TopRight) {
                    y1 = (y2 - h).max(0.0);
                }
            }
        }
    }

    CropRect { x: x1, y: y1, w, h }.clamped()
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for ImageViewport<Message>
where
    Renderer: renderer::Renderer + adv_image::Renderer<Handle = image::Handle>,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<InteractionState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(InteractionState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let st = tree.state.downcast_mut::<InteractionState>();

        if (bounds.width - self.state.last_bounds.width).abs() > 2.0
            || (bounds.height - self.state.last_bounds.height).abs() > 2.0
        {
            shell.publish((self.on_event)(ViewportEvent::BoundsChanged(bounds.size())));
        }

        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                if let Some(pos) = cursor.position_in(bounds) {
                    let screen_pt = Point::new(bounds.x + pos.x, bounds.y + pos.y);
                    let dy = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => *y,
                        mouse::ScrollDelta::Pixels { y, .. } => *y / 36.0,
                    };
                    if dy.abs() > 0.001 {
                        let factor = (1.14_f32).powf(dy.clamp(-4.0, 4.0));
                        shell.publish((self.on_event)(ViewportEvent::ZoomAt {
                            factor,
                            cursor: screen_pt,
                            bounds,
                        }));
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                if cursor.is_over(bounds) {
                    shell.publish((self.on_event)(ViewportEvent::ResetFit));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    let img_rect = self.image_rect(bounds);
                    if let Some((crop, _)) = self.crop {
                        let screen_crop = crop_screen_rect(img_rect, crop);
                        if let Some(handle) = hit_test_crop_handle(pos, screen_crop) {
                            st.crop_drag = Some((handle, pos, crop));
                            shell.capture_event();
                            return;
                        }
                    }

                    // Double-click toggles Fit <-> 100%
                    let now = Instant::now();
                    if let Some((prev_t, prev_pt)) = st.last_click
                        && now.duration_since(prev_t) <= Duration::from_millis(320)
                        && (pos.x - prev_pt.x).abs() < 6.0
                        && (pos.y - prev_pt.y).abs() < 6.0
                        && self.crop.is_none()
                    {
                        st.last_click = None;
                        st.dragging_pan = false;
                        shell.publish((self.on_event)(ViewportEvent::ToggleFitActual));
                        shell.capture_event();
                        return;
                    }
                    st.last_click = Some((now, pos));
                    st.dragging_pan = true;
                    st.last_cursor = Some(pos);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if st.crop_drag.take().is_some() || st.dragging_pan {
                    st.dragging_pan = false;
                    st.last_cursor = None;
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let img_rect = self.image_rect(bounds);
                if let Some((handle, start_pt, start_crop)) = st.crop_drag {
                    if let Some((_, aspect)) = self.crop
                        && img_rect.width > 1.0
                        && img_rect.height > 1.0
                    {
                        let dx = (position.x - start_pt.x) / img_rect.width;
                        let dy = (position.y - start_pt.y) / img_rect.height;
                        let next = apply_crop_drag(
                            handle, start_crop, dx, dy, aspect, self.img_w, self.img_h,
                        );
                        shell.publish((self.on_event)(ViewportEvent::CropChanged(next)));
                        shell.capture_event();
                    }
                    return;
                }

                if st.dragging_pan {
                    if let Some(prev) = st.last_cursor {
                        let delta = Vector::new(position.x - prev.x, position.y - prev.y);
                        if delta.x.abs() > 0.1 || delta.y.abs() > 0.1 {
                            shell.publish((self.on_event)(ViewportEvent::PanDelta {
                                delta,
                                bounds: bounds.size(),
                            }));
                        }
                    }
                    st.last_cursor = Some(*position);
                    shell.capture_event();
                    return;
                }

                if let Some((crop, _)) = self.crop
                    && bounds.contains(*position)
                {
                    let screen_crop = crop_screen_rect(img_rect, crop);
                    st.hover_handle = hit_test_crop_handle(*position, screen_crop);
                } else {
                    st.hover_handle = None;
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        let st = tree.state.downcast_ref::<InteractionState>();
        if let Some((h, _, _)) = st.crop_drag {
            return handle_cursor(h);
        }
        if let Some(h) = st.hover_handle {
            return handle_cursor(h);
        }
        if st.dragging_pan {
            return mouse::Interaction::Grabbing;
        }
        if !self.state.fit_to_window {
            return mouse::Interaction::Grab;
        }
        mouse::Interaction::default()
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let pal = Palette::from_theme(theme);
        let img_rect = self.image_rect(bounds);
        let z = self
            .state
            .effective_zoom(bounds.size(), self.img_w, self.img_h);

        renderer.with_layer(bounds, |renderer| {
            // 1. Optional subtle transparency checkerboard clipped to the image rectangle
            if self.show_checkerboard
                && let Some(vis) = img_rect.intersection(&bounds)
            {
                renderer.fill_quad(
                    Quad {
                        bounds: vis,
                        border: Border::default(),
                        shadow: Shadow::default(),
                        snap: true,
                    },
                    Background::Color(pal.checker_a),
                );
                let tile = 14.0_f32;
                let cols = ((vis.width / tile).ceil() as i32).min(240);
                let rows = ((vis.height / tile).ceil() as i32).min(240);
                for r in 0..rows {
                    for c in 0..cols {
                        if (r + c) % 2 == 0 {
                            continue;
                        }
                        let x = vis.x + c as f32 * tile;
                        let y = vis.y + r as f32 * tile;
                        let w = tile.min(vis.x + vis.width - x);
                        let h = tile.min(vis.y + vis.height - y);
                        if w > 0.0 && h > 0.0 {
                            renderer.fill_quad(
                                Quad {
                                    bounds: Rectangle {
                                        x,
                                        y,
                                        width: w,
                                        height: h,
                                    },
                                    border: Border::default(),
                                    shadow: Shadow::default(),
                                    snap: true,
                                },
                                Background::Color(pal.checker_b),
                            );
                        }
                    }
                }
            }

            // 2. GPU image draw (Nearest neighbor at >= 300% for crisp pixel inspection)
            let filter = if z >= 3.0 {
                adv_image::FilterMethod::Nearest
            } else {
                adv_image::FilterMethod::Linear
            };
            renderer.draw_image(
                adv_image::Image::new(self.handle.clone())
                    .filter_method(filter)
                    .snap(z >= 2.0),
                img_rect,
                bounds,
            );

            // 3. Interactive Crop overlay (in a higher layer so quads draw ON TOP of the GPU image!)
            if let Some((crop, _)) = self.crop {
                renderer.with_layer(bounds, |renderer| {
                    let cr = crop_screen_rect(img_rect, crop);
                    let scrim = Color::from_rgba8(0, 0, 0, 0.58);
                    let quad_fill = |renderer: &mut Renderer, r: Rectangle, color: Color| {
                        if r.width > 0.0 && r.height > 0.0 {
                            renderer.fill_quad(
                                Quad {
                                    bounds: r,
                                    border: Border::default(),
                                    shadow: Shadow::default(),
                                    snap: true,
                                },
                                Background::Color(color),
                            );
                        }
                    };

                    // 4 surrounding scrim rects around crop box
                    quad_fill(
                        renderer,
                        Rectangle {
                            x: img_rect.x,
                            y: img_rect.y,
                            width: img_rect.width,
                            height: (cr.y - img_rect.y).max(0.0),
                        },
                        scrim,
                    );
                    quad_fill(
                        renderer,
                        Rectangle {
                            x: img_rect.x,
                            y: cr.y + cr.height,
                            width: img_rect.width,
                            height: (img_rect.y + img_rect.height - (cr.y + cr.height)).max(0.0),
                        },
                        scrim,
                    );
                    quad_fill(
                        renderer,
                        Rectangle {
                            x: img_rect.x,
                            y: cr.y,
                            width: (cr.x - img_rect.x).max(0.0),
                            height: cr.height,
                        },
                        scrim,
                    );
                    quad_fill(
                        renderer,
                        Rectangle {
                            x: cr.x + cr.width,
                            y: cr.y,
                            width: (img_rect.x + img_rect.width - (cr.x + cr.width)).max(0.0),
                            height: cr.height,
                        },
                        scrim,
                    );

                    // Rule-of-thirds interior lines
                    let grid_col = Color::from_rgba8(255, 255, 255, 0.38);
                    for i in 1..=2 {
                        let frac = i as f32 / 3.0;
                        quad_fill(
                            renderer,
                            Rectangle {
                                x: cr.x + cr.width * frac,
                                y: cr.y,
                                width: 1.0,
                                height: cr.height,
                            },
                            grid_col,
                        );
                        quad_fill(
                            renderer,
                            Rectangle {
                                x: cr.x,
                                y: cr.y + cr.height * frac,
                                width: cr.width,
                                height: 1.0,
                            },
                            grid_col,
                        );
                    }

                    // Crisp outer crop border
                    renderer.fill_quad(
                        Quad {
                            bounds: cr,
                            border: Border {
                                color: Color::WHITE,
                                width: 2.0,
                                radius: 0.0.into(),
                            },
                            shadow: Shadow::default(),
                            snap: true,
                        },
                        Background::Color(Color::TRANSPARENT),
                    );

                    // 8 draggable handles
                    let hs = 11.0;
                    let half = hs * 0.5;
                    let pts = [
                        (cr.x, cr.y),
                        (cr.x + cr.width * 0.5, cr.y),
                        (cr.x + cr.width, cr.y),
                        (cr.x + cr.width, cr.y + cr.height * 0.5),
                        (cr.x + cr.width, cr.y + cr.height),
                        (cr.x + cr.width * 0.5, cr.y + cr.height),
                        (cr.x, cr.y + cr.height),
                        (cr.x, cr.y + cr.height * 0.5),
                    ];
                    for (hx, hy) in pts {
                        renderer.fill_quad(
                            Quad {
                                bounds: Rectangle {
                                    x: hx - half,
                                    y: hy - half,
                                    width: hs,
                                    height: hs,
                                },
                                border: Border {
                                    color: pal.accent,
                                    width: 1.8,
                                    radius: 3.0.into(),
                                },
                                shadow: Shadow::default(),
                                snap: true,
                            },
                            Background::Color(Color::WHITE),
                        );
                    }
                });
            }
        });
    }
}

fn handle_cursor(handle: CropHandle) -> mouse::Interaction {
    match handle {
        CropHandle::Move => mouse::Interaction::Grabbing,
        CropHandle::TopLeft | CropHandle::BottomRight => mouse::Interaction::ResizingDiagonallyDown,
        CropHandle::TopRight | CropHandle::BottomLeft => mouse::Interaction::ResizingDiagonallyUp,
        CropHandle::Top | CropHandle::Bottom => mouse::Interaction::ResizingVertically,
        CropHandle::Left | CropHandle::Right => mouse::Interaction::ResizingHorizontally,
    }
}

impl<'a, Message: 'a> From<ImageViewport<Message>> for Element<'a, Message> {
    fn from(widget: ImageViewport<Message>) -> Self {
        Self::new(widget)
    }
}

/// Compact RGB + Luminance histogram widget for the Inspector sidebar.
pub fn histogram_view<'a, Message: 'a>(hist: &'a Histogram) -> Element<'a, Message> {
    Canvas::new(HistogramProgram { hist })
        .width(Length::Fill)
        .height(Length::Fixed(64.0))
        .into()
}

struct HistogramProgram<'a> {
    hist: &'a Histogram,
}

impl<Message> canvas::Program<Message> for HistogramProgram<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let step = w / 63.0;

        let draw_channel = |frame: &mut Frame, bins: &[f32; 64], fill: Color, stroke: Color| {
            let area = Path::new(|b| {
                b.move_to(Point::new(0.0, h));
                for (i, &val) in bins.iter().enumerate() {
                    let x = i as f32 * step;
                    let y = h - val.clamp(0.0, 1.0) * (h - 4.0);
                    b.line_to(Point::new(x, y));
                }
                b.line_to(Point::new(w, h));
                b.close();
            });
            frame.fill(&area, fill);

            let line = Path::new(|b| {
                for (i, &val) in bins.iter().enumerate() {
                    let x = i as f32 * step;
                    let y = h - val.clamp(0.0, 1.0) * (h - 4.0);
                    if i == 0 {
                        b.move_to(Point::new(x, y));
                    } else {
                        b.line_to(Point::new(x, y));
                    }
                }
            });
            frame.stroke(&line, Stroke::default().with_color(stroke).with_width(1.2));
        };

        let is_dark = theme.extended_palette().is_dark;
        let luma_fill = if is_dark {
            Color::from_rgba8(255, 255, 255, 0.10)
        } else {
            Color::from_rgba8(0, 0, 0, 0.08)
        };
        let luma_stroke = if is_dark {
            Color::from_rgba8(255, 255, 255, 0.35)
        } else {
            Color::from_rgba8(0, 0, 0, 0.30)
        };
        draw_channel(&mut frame, &self.hist.luma, luma_fill, luma_stroke);
        draw_channel(
            &mut frame,
            &self.hist.r,
            Color::from_rgba8(239, 68, 68, 0.24),
            Color::from_rgba8(248, 113, 113, 0.80),
        );
        draw_channel(
            &mut frame,
            &self.hist.g,
            Color::from_rgba8(34, 197, 94, 0.22),
            Color::from_rgba8(74, 222, 128, 0.80),
        );
        draw_channel(
            &mut frame,
            &self.hist.b,
            Color::from_rgba8(59, 130, 246, 0.24),
            Color::from_rgba8(96, 165, 250, 0.85),
        );

        vec![frame.into_geometry()]
    }
}

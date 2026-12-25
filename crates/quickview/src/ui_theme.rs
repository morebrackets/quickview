use iced::widget::{button, container, rule};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub canvas_bg: Color,
    pub header_bg: Color,
    pub sidebar_bg: Color,
    pub card_bg: Color,
    pub card_border: Color,
    pub pill_bg: Color,
    pub pill_border: Color,
    pub hover_bg: Color,
    pub active_bg: Color,
    pub accent: Color,
    pub danger: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub hairline: Color,
    pub checker_a: Color,
    pub checker_b: Color,
}

impl Palette {
    pub fn from_theme(theme: &Theme) -> Self {
        let is_dark = theme.extended_palette().is_dark;
        if is_dark {
            Self {
                canvas_bg: Color::from_rgb8(24, 24, 28),
                header_bg: Color::from_rgb8(32, 32, 37),
                sidebar_bg: Color::from_rgb8(30, 30, 35),
                card_bg: Color::from_rgb8(43, 43, 50),
                card_border: Color::from_rgba8(255, 255, 255, 0.08),
                pill_bg: Color::from_rgba8(28, 28, 34, 0.88),
                pill_border: Color::from_rgba8(255, 255, 255, 0.12),
                hover_bg: Color::from_rgba8(255, 255, 255, 0.09),
                active_bg: Color::from_rgba8(255, 255, 255, 0.16),
                accent: Color::from_rgb8(53, 132, 228),
                danger: Color::from_rgb8(224, 62, 62),
                text_primary: Color::from_rgb8(242, 242, 246),
                text_secondary: Color::from_rgb8(178, 178, 188),
                text_muted: Color::from_rgb8(136, 136, 148),
                hairline: Color::from_rgba8(255, 255, 255, 0.08),
                checker_a: Color::from_rgb8(42, 42, 48),
                checker_b: Color::from_rgb8(54, 54, 62),
            }
        } else {
            Self {
                canvas_bg: Color::from_rgb8(240, 240, 244),
                header_bg: Color::from_rgb8(248, 248, 250),
                sidebar_bg: Color::from_rgb8(245, 245, 248),
                card_bg: Color::from_rgb8(255, 255, 255),
                card_border: Color::from_rgba8(0, 0, 0, 0.08),
                pill_bg: Color::from_rgba8(255, 255, 255, 0.90),
                pill_border: Color::from_rgba8(0, 0, 0, 0.12),
                hover_bg: Color::from_rgba8(0, 0, 0, 0.06),
                active_bg: Color::from_rgba8(0, 0, 0, 0.11),
                accent: Color::from_rgb8(28, 113, 216),
                danger: Color::from_rgb8(198, 40, 40),
                text_primary: Color::from_rgb8(26, 26, 32),
                text_secondary: Color::from_rgb8(88, 88, 98),
                text_muted: Color::from_rgb8(122, 122, 134),
                hairline: Color::from_rgba8(0, 0, 0, 0.09),
                checker_a: Color::from_rgb8(224, 224, 230),
                checker_b: Color::from_rgb8(240, 240, 244),
            }
        }
    }
}

pub fn header_bar(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.header_bg)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn canvas_surface(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.canvas_bg)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn sidebar_surface(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.sidebar_bg)),
        text_color: Some(p.text_primary),
        ..Default::default()
    }
}

pub fn inspector_card(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.card_bg)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn floating_pill(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.pill_bg)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.pill_border,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.35),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn popover_menu(theme: &Theme) -> container::Style {
    let p = Palette::from_theme(theme);
    container::Style {
        background: Some(Background::Color(p.header_bg)),
        text_color: Some(p.text_primary),
        border: Border {
            color: p.pill_border,
            width: 1.0,
            radius: 12.0.into(),
        },
        shadow: Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.42),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    }
}

pub fn hairline_rule(theme: &Theme) -> rule::Style {
    let p = Palette::from_theme(theme);
    rule::Style {
        color: p.hairline,
        radius: 0.0.into(),
        fill_mode: rule::FillMode::Full,
        snap: true,
    }
}

pub fn icon_btn(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let p = Palette::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(if active {
            p.active_bg
        } else {
            p.hover_bg
        })),
        button::Status::Pressed => Some(Background::Color(p.active_bg)),
        _ => active.then_some(Background::Color(p.active_bg)),
    };
    button::Style {
        background: bg,
        text_color: p.text_primary,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn pill_action_btn(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let p = Palette::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(if active {
            p.accent
        } else {
            p.hover_bg
        })),
        button::Status::Pressed => Some(Background::Color(p.active_bg)),
        _ => active.then_some(Background::Color(p.accent)),
    };
    button::Style {
        background: bg,
        text_color: if active { Color::WHITE } else { p.text_primary },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_btn(theme: &Theme, status: button::Status) -> button::Style {
    let p = Palette::from_theme(theme);
    let base = p.accent;
    let bg = match status {
        button::Status::Hovered => Color {
            r: (base.r * 1.08).min(1.0),
            g: (base.g * 1.08).min(1.0),
            b: (base.b * 1.08).min(1.0),
            a: 1.0,
        },
        button::Status::Pressed => Color {
            r: base.r * 0.9,
            g: base.g * 0.9,
            b: base.b * 0.9,
            a: 1.0,
        },
        _ => base,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: Color::WHITE,
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn menu_row_btn(theme: &Theme, status: button::Status, destructive: bool) -> button::Style {
    let p = Palette::from_theme(theme);
    let bg = match status {
        button::Status::Hovered => Some(Background::Color(p.hover_bg)),
        button::Status::Pressed => Some(Background::Color(p.active_bg)),
        _ => None,
    };
    button::Style {
        background: bg,
        text_color: if destructive {
            p.danger
        } else {
            p.text_primary
        },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

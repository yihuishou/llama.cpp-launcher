#![allow(dead_code)]

use egui::{
    epaint::{Mesh, Vertex},
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Pos2, Rect, Stroke,
};

pub const DESIGN_W: f32 = 1301.0;
pub const DESIGN_H: f32 = 830.0;
pub const SIDEBAR_W: f32 = 250.0;
pub const CARD_X: f32 = 300.0;
pub const CARD_W: f32 = 831.0;
pub const ANCHOR_CENTER_X: f32 = 733.0;
pub const SCROLLBAR_X: f32 = 1149.0;
pub const RAIL_X: f32 = 1182.0;
pub const RAIL_W: f32 = 84.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccentTheme {
    Crimson,
    OceanBlue,
    Emerald,
    Amber,
    Violet,
    Cyan,
}

impl AccentTheme {
    pub const ALL: [Self; 6] = [
        Self::Crimson,
        Self::OceanBlue,
        Self::Emerald,
        Self::Amber,
        Self::Violet,
        Self::Cyan,
    ];

    pub fn from_hex(hex: &str) -> Self {
        let lower = hex.trim().to_ascii_lowercase();
        match lower.as_str() {
            "#ff2d55" | "#e6324b" | "#d13438" | "crimson" => Self::Crimson,
            "#2f80ff" | "#005fb8" | "#0078d4" | "ocean" => Self::OceanBlue,
            "#10b981" | "#107c10" | "emerald" => Self::Emerald,
            "#f59e0b" | "#ca5010" | "amber" => Self::Amber,
            "#9b51e0" | "#744da9" | "#8764b8" | "violet" => Self::Violet,
            "#06b6d4" | "#038387" | "cyan" => Self::Cyan,
            _ => {
                // 也支持旧版 settings_panel 8 色中的相近色调
                if lower.contains("8e562e") {
                    Self::Amber
                } else {
                    Self::Crimson
                }
            }
        }
    }

    pub fn hex(self) -> &'static str {
        match self {
            Self::Crimson => "#FF2D55",
            Self::OceanBlue => "#2F80FF",
            Self::Emerald => "#10B981",
            Self::Amber => "#F59E0B",
            Self::Violet => "#9B51E0",
            Self::Cyan => "#06B6D4",
        }
    }

    pub fn name(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Crimson, true) => "绯红玫瑰 (默认)",
            (Self::Crimson, false) => "Crimson Rose",
            (Self::OceanBlue, true) => "深海蔚蓝",
            (Self::OceanBlue, false) => "Ocean Blue",
            (Self::Emerald, true) => "翡翠苍绿",
            (Self::Emerald, false) => "Emerald",
            (Self::Amber, true) => "琥珀炽橙",
            (Self::Amber, false) => "Amber Glow",
            (Self::Violet, true) => "极光紫罗兰",
            (Self::Violet, false) => "Aurora Violet",
            (Self::Cyan, true) => "冰川青蓝",
            (Self::Cyan, false) => "Glacier Cyan",
        }
    }

    pub fn primary(self) -> Color32 {
        match self {
            Self::Crimson => Color32::from_rgb(0xFF, 0x2D, 0x55),
            Self::OceanBlue => Color32::from_rgb(0x2F, 0x80, 0xFF),
            Self::Emerald => Color32::from_rgb(0x10, 0xB9, 0x81),
            Self::Amber => Color32::from_rgb(0xF5, 0x9E, 0x0B),
            Self::Violet => Color32::from_rgb(0x9B, 0x51, 0xE0),
            Self::Cyan => Color32::from_rgb(0x06, 0xB6, 0xD4),
        }
    }

    pub fn pill_dark(self) -> Color32 {
        match self {
            Self::Crimson => Color32::from_rgb(0x77, 0x23, 0x34),
            Self::OceanBlue => Color32::from_rgb(0x1D, 0x42, 0x7A),
            Self::Emerald => Color32::from_rgb(0x15, 0x57, 0x40),
            Self::Amber => Color32::from_rgb(0x75, 0x4A, 0x10),
            Self::Violet => Color32::from_rgb(0x4E, 0x2A, 0x73),
            Self::Cyan => Color32::from_rgb(0x12, 0x54, 0x62),
        }
    }

    pub fn launch_control(self) -> Color32 {
        match self {
            Self::Crimson => Color32::from_rgb(0x4F, 0x28, 0x31),
            Self::OceanBlue => Color32::from_rgb(0x23, 0x36, 0x52),
            Self::Emerald => Color32::from_rgb(0x1E, 0x3D, 0x33),
            Self::Amber => Color32::from_rgb(0x4C, 0x38, 0x1D),
            Self::Violet => Color32::from_rgb(0x3B, 0x28, 0x4E),
            Self::Cyan => Color32::from_rgb(0x1C, 0x3A, 0x44),
        }
    }

    pub fn launch_glow_top(self) -> Color32 {
        match self {
            Self::Crimson => Color32::from_rgb(0x30, 0x13, 0x18),
            Self::OceanBlue => Color32::from_rgb(0x12, 0x22, 0x3A),
            Self::Emerald => Color32::from_rgb(0x10, 0x2B, 0x22),
            Self::Amber => Color32::from_rgb(0x32, 0x20, 0x10),
            Self::Violet => Color32::from_rgb(0x26, 0x15, 0x36),
            Self::Cyan => Color32::from_rgb(0x10, 0x28, 0x30),
        }
    }

    pub fn launch_glow_peak(self) -> Color32 {
        match self {
            Self::Crimson => Color32::from_rgb(0x47, 0x19, 0x22),
            Self::OceanBlue => Color32::from_rgb(0x19, 0x31, 0x54),
            Self::Emerald => Color32::from_rgb(0x16, 0x3F, 0x31),
            Self::Amber => Color32::from_rgb(0x49, 0x2D, 0x14),
            Self::Violet => Color32::from_rgb(0x38, 0x1E, 0x50),
            Self::Cyan => Color32::from_rgb(0x15, 0x3A, 0x47),
        }
    }
}

pub fn parse_hex(hex: &str) -> Color32 {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    AccentTheme::Crimson.primary()
}

pub fn accent_color(hex: &str) -> Color32 {
    parse_hex(hex)
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub accent: Color32,
    pub pill_dark: Color32,
    pub launch_control: Color32,
    pub glow_top: Color32,
    pub glow_peak: Color32,

    pub bg_window: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_input: Color32,
    pub bg_hover: Color32,

    pub border_sidebar: Color32,
    pub border_input: Color32,
    pub border_toggle: Color32,
    pub border_rail: Color32,
    pub border_help: Color32,

    pub text_primary: Color32,
    pub text_soft: Color32,
    pub text_muted: Color32,
    pub text_dim: Color32,
    pub knob: Color32,
    pub cpp_orange: Color32,
    pub danger_red: Color32,
    pub warn_yellow: Color32,
    pub ok_green: Color32,
}

impl Palette {
    pub fn from_config(dark: bool, accent_hex: &str) -> Self {
        let theme = AccentTheme::from_hex(accent_hex);
        let accent = if accent_hex.trim().is_empty() {
            theme.primary()
        } else {
            parse_hex(accent_hex)
        };
        if dark {
            Self {
                dark: true,
                accent,
                pill_dark: theme.pill_dark(),
                launch_control: theme.launch_control(),
                glow_top: theme.launch_glow_top(),
                glow_peak: theme.launch_glow_peak(),
                bg_window: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                bg_sidebar: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                bg_card: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                bg_input: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                bg_hover: Color32::from_rgb(0x36, 0x36, 0x3A),
                border_sidebar: Color32::from_rgba_unmultiplied(255, 255, 255, 46),
                border_input: Color32::from_rgba_unmultiplied(255, 255, 255, 102),
                border_toggle: Color32::from_rgba_unmultiplied(255, 255, 255, 92),
                border_rail: Color32::from_rgb(0x46, 0x46, 0x46),
                border_help: Color32::from_rgba_unmultiplied(255, 255, 255, 100),
                text_primary: Color32::WHITE,
                text_soft: Color32::from_rgba_unmultiplied(255, 255, 255, 230),
                text_muted: Color32::from_rgba_unmultiplied(255, 255, 255, 132),
                text_dim: Color32::from_rgb(0x8E, 0x8E, 0x93),
                knob: Color32::from_rgb(0xD9, 0xD9, 0xD9),
                cpp_orange: Color32::from_rgb(0xEE, 0x6C, 0x1E),
                danger_red: Color32::from_rgb(0xE2, 0x00, 0x00),
                warn_yellow: Color32::from_rgb(0xF5, 0xB8, 0x41),
                ok_green: Color32::from_rgb(0x34, 0xC7, 0x59),
            }
        } else {
            let mix_tint = |base: Color32, tint: Color32, k: f32| -> Color32 {
                let c = |a: u8, b: u8| -> u8 {
                    ((a as f32) * (1.0 - k) + (b as f32) * k)
                        .round()
                        .clamp(0.0, 255.0) as u8
                };
                Color32::from_rgb(
                    c(base.r(), tint.r()),
                    c(base.g(), tint.g()),
                    c(base.b(), tint.b()),
                )
            };
            Self {
                dark: false,
                accent,
                pill_dark: mix_tint(Color32::WHITE, accent, 0.20),
                launch_control: mix_tint(Color32::from_rgb(0xEC, 0xEC, 0xF1), accent, 0.12),
                glow_top: mix_tint(Color32::WHITE, accent, 0.14),
                glow_peak: mix_tint(Color32::WHITE, accent, 0.26),
                bg_window: Color32::from_rgb(0xF3, 0xF3, 0xF6),
                bg_sidebar: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                bg_card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                bg_input: Color32::from_rgb(0xF2, 0xF2, 0xF7),
                bg_hover: Color32::from_rgb(0xE5, 0xE5, 0xEA),
                border_sidebar: Color32::from_rgba_unmultiplied(0, 0, 0, 28),
                border_input: Color32::from_rgba_unmultiplied(0, 0, 0, 56),
                border_toggle: Color32::from_rgba_unmultiplied(0, 0, 0, 64),
                border_rail: Color32::from_rgb(0xD1, 0xD1, 0xD6),
                border_help: Color32::from_rgba_unmultiplied(0, 0, 0, 90),
                text_primary: Color32::from_rgb(0x1C, 0x1C, 0x1E),
                text_soft: Color32::from_rgb(0x2C, 0x2C, 0x2E),
                text_muted: Color32::from_rgb(0x63, 0x63, 0x66),
                text_dim: Color32::from_rgb(0x8E, 0x8E, 0x93),
                knob: Color32::WHITE,
                cpp_orange: Color32::from_rgb(0xEE, 0x6C, 0x1E),
                danger_red: Color32::from_rgb(0xD7, 0x00, 0x15),
                warn_yellow: Color32::from_rgb(0xD9, 0x77, 0x06),
                ok_green: Color32::from_rgb(0x16, 0xA3, 0x4A),
            }
        }
    }

    /// 强调胶囊（`pill_dark` 背景）上的高对比前景色：深色模式纯白，浅色模式深墨色
    pub fn pill_text(&self) -> Color32 {
        if self.dark {
            Color32::WHITE
        } else {
            self.text_primary
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "noto_sc".to_owned(),
        std::sync::Arc::new(FontData::from_static(include_bytes!(
            "../assets/NotoSansSC-Regular.ttf"
        ))),
    );
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        list.insert(0, "noto_sc".to_owned());
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.push("noto_sc".to_owned());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, dark: bool, accent: Color32) {
    let theme = if dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let mut style = (*ctx.style_of(theme)).clone();
    style.visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    if dark {
        style.visuals.panel_fill = Color32::from_rgb(0x1C, 0x1C, 0x1E);
        style.visuals.window_fill = Color32::from_rgb(0x2C, 0x2C, 0x2E);
        style.visuals.widgets.noninteractive.bg_fill = Color32::from_rgb(0x2C, 0x2C, 0x2E);
        style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::WHITE);
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(0x1C, 0x1C, 0x1E);
    } else {
        style.visuals.panel_fill = Color32::from_rgb(0xF3, 0xF3, 0xF6);
        style.visuals.window_fill = Color32::WHITE;
        style.visuals.widgets.noninteractive.bg_fill = Color32::WHITE;
        style.visuals.widgets.noninteractive.fg_stroke =
            Stroke::new(1.0, Color32::from_rgb(0x1C, 0x1C, 0x1E));
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(0xF2, 0xF2, 0xF7);
    }
    style.visuals.widgets.inactive.corner_radius = CornerRadius::same(11);
    style.visuals.widgets.hovered.corner_radius = CornerRadius::same(11);
    style.visuals.widgets.active.corner_radius = CornerRadius::same(11);
    style.visuals.selection.bg_fill =
        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 95);
    style.visuals.selection.stroke = Stroke::new(1.0, accent);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    ctx.set_style_of(theme, style);
    ctx.set_theme(theme);
}

/// 垂直线性渐变矩形绘制（纯顶点网格，无显存纹理开销）
pub fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, stops: &[(f32, Color32)]) {
    if stops.len() < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut mesh = Mesh::default();
    for (idx, &(frac, col)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * frac.clamp(0.0, 1.0);
        let v_base = (idx * 2) as u32;
        mesh.vertices.push(Vertex {
            pos: Pos2::new(rect.left(), y),
            uv: Pos2::ZERO,
            color: col,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(rect.right(), y),
            uv: Pos2::ZERO,
            color: col,
        });
        if idx > 0 {
            let p0 = v_base - 2;
            let p1 = v_base - 1;
            let c0 = v_base;
            let c1 = v_base + 1;
            mesh.indices.extend_from_slice(&[p0, p1, c1, p0, c1, c0]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

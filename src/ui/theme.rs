//! Colours and fonts. The palette matches Prism so both apps feel like siblings.

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Accent {
    Mono,
    Indigo,
    #[default]
    Blue,
    Teal,
    Green,
    Orange,
    Red,
    Pink,
    Purple,
}

impl Accent {
    pub const ALL: [Accent; 9] = [
        Accent::Mono,
        Accent::Indigo,
        Accent::Blue,
        Accent::Teal,
        Accent::Green,
        Accent::Orange,
        Accent::Red,
        Accent::Pink,
        Accent::Purple,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Accent::Mono => "Mono",
            Accent::Indigo => "Indigo",
            Accent::Blue => "Blue",
            Accent::Teal => "Teal",
            Accent::Green => "Green",
            Accent::Orange => "Orange",
            Accent::Red => "Red",
            Accent::Pink => "Pink",
            Accent::Purple => "Purple",
        }
    }

    pub fn color(self, dark: bool) -> Color32 {
        let (light, darkc) = match self {
            Accent::Mono => (0x000000, 0xFFFFFF),
            Accent::Indigo => (0x5856D6, 0x5E5CE6),
            Accent::Blue => (0x007AFF, 0x0A84FF),
            Accent::Teal => (0x30B0C7, 0x40C8E0),
            Accent::Green => (0x34C759, 0x30D158),
            Accent::Orange => (0xFF9500, 0xFF9F0A),
            Accent::Red => (0xFF3B30, 0xFF453A),
            Accent::Pink => (0xFF2D55, 0xFF375F),
            Accent::Purple => (0xAF52DE, 0xBF5AF2),
        };
        hex(if dark { darkc } else { light })
    }
}

pub const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const SPECTRUM: [Color32; 7] = [
    hex(0xFF3B30),
    hex(0xFF9500),
    hex(0xFFCC00),
    hex(0x34C759),
    hex(0x007AFF),
    hex(0x5856D6),
    hex(0xAF52DE),
];

pub const SUCCESS: Color32 = hex(0x30D158);
pub const DANGER: Color32 = hex(0xFF453A);
pub const WARNING: Color32 = hex(0xFF9500);

fn luminance(c: Color32) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
}

pub fn on_color(bg: Color32) -> Color32 {
    if luminance(bg) > 0.5 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn is_dark_color(c: Color32) -> bool {
    luminance(c) < 0.08
}

fn rgb_to_hsl(c: Color32) -> (f32, f32, f32) {
    let r = c.r() as f32 / 255.0;
    let g = c.g() as f32 / 255.0;
    let b = c.b() as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> Color32 {
    if s == 0.0 {
        let v = (l * 255.0).round() as u8;
        return Color32::from_rgb(v, v, v);
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0))
}

/// The darker "lip" under chunky buttons, same formula as Prism.
pub fn lip(c: Color32) -> Color32 {
    let (h, s, l) = rgb_to_hsl(c);
    if l < 0.2 {
        return hsl_to_rgb(h, s, l + 0.28);
    }
    hsl_to_rgb(h, (s * 0.95).clamp(0.0, 1.0), (l - 0.14).clamp(0.0, 1.0))
}

pub fn lighten(c: Color32, amount: f32) -> Color32 {
    let (h, s, l) = rgb_to_hsl(c);
    hsl_to_rgb(h, s, (l + amount).clamp(0.0, 1.0))
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.0) as u8)
}

/// Every colour the UI needs, resolved for light or dark mode.
#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub accent: Color32,
    pub accent_lip: Color32,
    pub accent_highlight: Color32,
    pub on_accent: Color32,
    pub background: Color32,
    pub secondary_background: Color32,
    pub card: Color32,
    pub card_border: Color32,
    pub card_lip: Color32,
    pub label: Color32,
    pub secondary_label: Color32,
    pub grey: Color32,
    pub grey4: Color32,
    pub grey5: Color32,
    pub viewport: Color32,
}

impl Palette {
    pub fn new(accent: Accent, dark: bool) -> Self {
        let a = accent.color(dark);
        let on = on_color(a);
        Self {
            dark,
            accent: a,
            accent_lip: lip(a),
            accent_highlight: mix(a, on, 0.28),
            on_accent: on,
            background: if dark { hex(0x000000) } else { hex(0xFFFFFF) },
            secondary_background: if dark { hex(0x1C1C1E) } else { hex(0xF2F2F7) },
            card: if dark { hex(0x111113) } else { hex(0xFFFFFF) },
            card_border: if dark { hex(0x2C2C2E) } else { hex(0xE5E5EA) },
            card_lip: if dark { hex(0x242426) } else { hex(0xD8D8DD) },
            label: if dark { hex(0xFFFFFF) } else { hex(0x000000) },
            secondary_label: if dark {
                Color32::from_rgba_unmultiplied(235, 235, 245, 153)
            } else {
                Color32::from_rgba_unmultiplied(60, 60, 67, 153)
            },
            grey: hex(0x8E8E93),
            grey4: if dark { hex(0x3A3A3C) } else { hex(0xD1D1D6) },
            grey5: if dark { hex(0x2C2C2E) } else { hex(0xE5E5EA) },
            viewport: if dark { hex(0x0B0B0D) } else { hex(0xF2F2F7) },
        }
    }

    pub fn soft_accent(&self) -> Color32 {
        mix(self.card, self.accent, 0.14)
    }
}

pub const REGULAR: &str = "nunito";
pub const BOLD: &str = "nunito-bold";
pub const HEAVY: &str = "nunito-heavy";

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut chain = vec![name.to_owned()];
        // Keep egui's own fonts behind ours for symbols and emoji.
        chain.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(name.into()), chain);
    };
    add(&mut fonts, REGULAR, include_bytes!("../../assets/fonts/Nunito-400.ttf"));
    add(&mut fonts, BOLD, include_bytes!("../../assets/fonts/Nunito-700.ttf"));
    add(&mut fonts, HEAVY, include_bytes!("../../assets/fonts/Nunito-800.ttf"));
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, REGULAR.to_owned());
    ctx.set_fonts(fonts);
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(REGULAR.into()))
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}
pub fn heavy(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEAVY.into()))
}

/// Make the stock egui widgets (text fields, sliders, scroll bars) match.
pub fn apply_style(ctx: &egui::Context, p: &Palette) {
    let mut visuals = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.background;
    visuals.window_fill = p.card;
    visuals.window_stroke = egui::Stroke::new(2.0_f32, p.card_border);
    visuals.window_corner_radius = 20.0.into();
    visuals.menu_corner_radius = 14.0.into();
    visuals.extreme_bg_color = p.secondary_background;
    visuals.faint_bg_color = p.secondary_background;
    visuals.selection.bg_fill = with_alpha(p.accent, 0.35);
    visuals.selection.stroke = egui::Stroke::new(1.5_f32, p.accent);
    visuals.hyperlink_color = p.accent;
    visuals.override_text_color = Some(p.label);
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
        &mut visuals.widgets.noninteractive,
    ] {
        w.corner_radius = 10.0.into();
    }
    visuals.widgets.inactive.bg_fill = p.secondary_background;
    visuals.widgets.inactive.weak_bg_fill = p.secondary_background;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.5_f32, p.card_border);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.5_f32, p.accent);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(2.0_f32, p.accent);
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, p.card_border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, p.secondary_label);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 120 } else { 40 }),
    };
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.text_styles.insert(egui::TextStyle::Body, regular(15.0));
        s.text_styles.insert(egui::TextStyle::Button, bold(15.0));
        s.text_styles.insert(egui::TextStyle::Small, regular(12.0));
        s.text_styles.insert(egui::TextStyle::Heading, heavy(22.0));
    });
}

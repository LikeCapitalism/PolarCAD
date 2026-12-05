//! The chunky, tactile widgets from Prism, rebuilt for egui.

use super::icons::{self, Icon};
use super::theme::{self, Palette};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, Galley, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ChunkyStyle {
    Filled,
    Outline,
    Plain,
}

pub struct Chunky<'a> {
    label: &'a str,
    style: ChunkyStyle,
    enabled: bool,
    color: Option<Color32>,
    icon: Option<Icon>,
    height: f32,
    width: Option<f32>,
}

pub fn chunky(label: &str) -> Chunky<'_> {
    Chunky {
        label,
        style: ChunkyStyle::Filled,
        enabled: true,
        color: None,
        icon: None,
        height: 54.0,
        width: None,
    }
}

impl<'a> Chunky<'a> {
    pub fn outline(mut self) -> Self {
        self.style = ChunkyStyle::Outline;
        self
    }
    pub fn plain(mut self) -> Self {
        self.style = ChunkyStyle::Plain;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = Some(c);
        self
    }
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn small(mut self) -> Self {
        self.height = 38.0;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn show(self, ui: &mut Ui, p: &Palette) -> Response {
        let lip_h = if self.height < 50.0 { 3.0 } else { 4.0 };
        let radius = if self.height < 50.0 { 12.0 } else { 16.0 };
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let sense = if self.enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(width, self.height + lip_h), sense);

        let (fill, lip, text, border) = match self.style {
            ChunkyStyle::Filled if self.enabled => {
                let f = self.color.unwrap_or(p.accent);
                (f, theme::lip(f), theme::on_color(f), None)
            }
            ChunkyStyle::Filled => (p.grey5, p.grey4, p.grey, None),
            ChunkyStyle::Outline => (
                p.card,
                p.card_lip,
                if self.enabled { self.color.unwrap_or(p.accent) } else { p.grey },
                Some(p.card_border),
            ),
            ChunkyStyle::Plain => (
                Color32::TRANSPARENT,
                Color32::TRANSPARENT,
                if self.enabled { self.color.unwrap_or(p.accent) } else { p.grey },
                None,
            ),
        };

        if ui.is_rect_visible(rect) {
            let down = self.enabled && response.is_pointer_button_down_on();
            let offset = if down { lip_h } else { 0.0 };
            let painter = ui.painter();
            let lip_rect = Rect::from_min_max(pos2(rect.min.x, rect.min.y + lip_h), rect.max);
            painter.rect_filled(lip_rect, radius, lip);
            let face = Rect::from_min_size(
                pos2(rect.min.x, rect.min.y + offset),
                vec2(rect.width(), self.height),
            );
            let hover = self.enabled && response.hovered() && self.style == ChunkyStyle::Filled;
            painter.rect_filled(face, radius, if hover { theme::lighten(fill, 0.03) } else { fill });
            if let Some(b) = border {
                painter.rect_stroke(face, radius, Stroke::new(2.0_f32, b), StrokeKind::Inside);
            }
            let font = if self.height < 50.0 { theme::heavy(15.0) } else { theme::heavy(17.0) };
            let galley = painter.layout_no_wrap(self.label.to_owned(), font, text);
            let icon_w = match (self.icon, self.label.is_empty()) {
                (None, _) => 0.0,
                (Some(_), true) => 18.0,
                (Some(_), false) => 26.0,
            };
            let start = face.center().x - (galley.size().x + icon_w) / 2.0;
            if let Some(icon) = self.icon {
                let r = Rect::from_center_size(pos2(start + 9.0, face.center().y), vec2(18.0, 18.0));
                icons::paint(painter, r, icon, text);
            }
            painter.galley(pos2(start + icon_w, face.center().y - galley.size().y / 2.0), galley, text);
        }
        if self.enabled {
            response.clone().on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            response
        }
    }
}

/// A rounded square with a tinted background and a symbol in it.
pub fn glyph(ui: &mut Ui, icon: Icon, color: Color32, size: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    paint_glyph(ui.painter(), rect, icon, color);
    response
}

pub fn paint_glyph(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    painter.rect_filled(rect, rect.width() * 0.27, theme::with_alpha(color, 0.16));
    icons::paint(painter, Rect::from_center_size(rect.center(), rect.size() * 0.55), icon, color);
}

pub enum Leading {
    None,
    Glyph(Icon, Color32),
    Bars(u8),
    Swatch(Color32),
}

pub enum Trailing<'a> {
    None,
    Pill(&'a str),
    Check,
    Chevron,
}

pub struct OptionCard<'a> {
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub leading: Leading,
    pub trailing: Trailing<'a>,
    pub selected: bool,
}

impl<'a> OptionCard<'a> {
    pub fn new(title: &'a str) -> Self {
        Self {
            title,
            subtitle: None,
            leading: Leading::None,
            trailing: Trailing::None,
            selected: false,
        }
    }
    pub fn subtitle(mut self, s: &'a str) -> Self {
        self.subtitle = Some(s);
        self
    }
    pub fn glyph(mut self, icon: Icon, color: Color32) -> Self {
        self.leading = Leading::Glyph(icon, color);
        self
    }
    pub fn bars(mut self, level: u8) -> Self {
        self.leading = Leading::Bars(level);
        self
    }
    pub fn swatch(mut self, c: Color32) -> Self {
        self.leading = Leading::Swatch(c);
        self
    }
    pub fn pill(mut self, label: &'a str) -> Self {
        self.trailing = Trailing::Pill(label);
        self
    }
    pub fn check(mut self) -> Self {
        self.trailing = Trailing::Check;
        self
    }
    pub fn chevron(mut self) -> Self {
        self.trailing = Trailing::Chevron;
        self
    }
    pub fn selected(mut self, on: bool) -> Self {
        self.selected = on;
        self
    }

    pub fn show(self, ui: &mut Ui, p: &Palette) -> Response {
        const LIP: f32 = 3.0;
        let width = ui.available_width();
        let has_lead = !matches!(self.leading, Leading::None);
        let pill_w = match self.trailing {
            Trailing::Pill(label) => {
                ui.fonts(|f| f.layout_no_wrap(label.to_owned(), theme::heavy(12.0), p.accent))
                    .size()
                    .x
                    + 16.0
                    + 12.0
            }
            Trailing::Check | Trailing::Chevron => 34.0,
            Trailing::None => 0.0,
        };
        let text_w = (width - 32.0 - if has_lead { 58.0 } else { 0.0 } - pill_w).max(40.0);
        let title_color = if self.selected { p.accent } else { p.label };
        let title: Arc<Galley> = ui.fonts(|f| {
            f.layout(self.title.to_owned(), theme::bold(17.0), title_color, text_w)
        });
        let sub: Option<Arc<Galley>> = self.subtitle.map(|s| {
            ui.fonts(|f| f.layout(s.to_owned(), theme::regular(14.0), p.secondary_label, text_w))
        });
        let text_h = title.size().y + sub.as_ref().map(|g| g.size().y + 2.0).unwrap_or(0.0);
        let inner_h = text_h.max(if has_lead { 44.0 } else { 0.0 });
        let height = inner_h + 28.0;

        let (rect, response) = ui.allocate_exact_size(vec2(width, height + LIP), Sense::click());
        if ui.is_rect_visible(rect) {
            let down = response.is_pointer_button_down_on();
            let off = if down { LIP } else { 0.0 };
            let face = Rect::from_min_size(pos2(rect.min.x, rect.min.y + off), vec2(width, height));
            let (border, fill, lip) = if self.selected {
                (p.accent, p.soft_accent(), p.accent)
            } else if response.hovered() {
                (theme::mix(p.card_border, p.accent, 0.35), p.card, p.card_lip)
            } else {
                (p.card_border, p.card, p.card_lip)
            };
            let painter = ui.painter();
            painter.rect_filled(face.translate(vec2(0.0, LIP - off)), 16.0, lip);
            painter.rect_filled(face, 16.0, fill);
            painter.rect_stroke(face, 16.0, Stroke::new(2.0_f32, border), StrokeKind::Inside);

            let mut x = face.min.x + 16.0;
            let cy = face.center().y;
            match self.leading {
                Leading::Glyph(icon, color) => {
                    paint_glyph(painter, Rect::from_center_size(pos2(x + 22.0, cy), vec2(44.0, 44.0)), icon, color);
                    x += 58.0;
                }
                Leading::Bars(level) => {
                    let color = if self.selected { p.accent } else { p.grey };
                    for i in 1..=4u8 {
                        let h = 8.0 + i as f32 * 6.0;
                        let bx = x + 8.0 + (i as f32 - 1.0) * 9.0;
                        let r = Rect::from_min_max(pos2(bx, cy + 16.0 - h), pos2(bx + 6.0, cy + 16.0));
                        painter.rect_filled(r, 3.0, if i <= level { color } else { p.grey4 });
                    }
                    x += 58.0;
                }
                Leading::Swatch(c) => {
                    let r = Rect::from_center_size(pos2(x + 22.0, cy), vec2(40.0, 40.0));
                    painter.rect_filled(r.translate(vec2(0.0, 3.0)), 12.0, theme::lip(c));
                    painter.rect_filled(r, 12.0, c);
                    x += 58.0;
                }
                Leading::None => {}
            }
            let ty = cy - text_h / 2.0;
            painter.galley(pos2(x, ty), title.clone(), p.label);
            if let Some(sub) = sub {
                painter.galley(pos2(x, ty + title.size().y + 2.0), sub, p.secondary_label);
            }
            let right = face.max.x - 14.0;
            match self.trailing {
                Trailing::Pill(label) => pill(painter, pos2(right, cy), label, p.accent, Align2::RIGHT_CENTER),
                Trailing::Check if self.selected => {
                    painter.circle_filled(pos2(right - 11.0, cy), 11.0, p.accent);
                    check_mark(painter, pos2(right - 11.0, cy), 6.0, p.on_accent);
                }
                Trailing::Check => {
                    painter.circle_stroke(pos2(right - 11.0, cy), 10.0, Stroke::new(2.0_f32, p.grey4));
                }
                Trailing::Chevron => {
                    let c = pos2(right - 8.0, cy);
                    painter.line_segment([c + vec2(-4.0, -6.0), c], Stroke::new(2.5_f32, p.grey));
                    painter.line_segment([c, c + vec2(-4.0, 6.0)], Stroke::new(2.5_f32, p.grey));
                }
                Trailing::None => {}
            }
        }
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    }
}

pub fn check_mark(painter: &egui::Painter, c: egui::Pos2, s: f32, color: Color32) {
    painter.add(Shape::line(
        vec![c + vec2(-s, 0.0), c + vec2(-s * 0.3, s * 0.7), c + vec2(s, -s * 0.7)],
        Stroke::new(s * 0.45, color),
    ));
}

pub fn pill(painter: &egui::Painter, at: egui::Pos2, label: &str, color: Color32, align: Align2) {
    let galley = painter.layout_no_wrap(label.to_owned(), theme::heavy(12.0), color);
    let size = galley.size() + vec2(16.0, 8.0);
    let rect = align.anchor_size(at, size);
    painter.rect_filled(rect, CornerRadius::same(255), theme::with_alpha(color, 0.14));
    painter.galley(rect.min + vec2(8.0, 4.0), galley, color);
}

/// Prism's speech bubble with a tail pointing left at the mascot.
pub fn speech_bubble(ui: &mut Ui, p: &Palette, text: &str) -> Response {
    const TAIL: f32 = 10.0;
    let width = ui.available_width();
    let galley = ui.fonts(|f| {
        f.layout(text.to_owned(), theme::bold(17.0), p.label, (width - TAIL - 42.0).max(60.0))
    });
    let h = galley.size().y + 28.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    let body = Rect::from_min_max(pos2(rect.min.x + TAIL, rect.min.y), rect.max);
    let painter = ui.painter();
    let mid = rect.min.y + (h / 2.0).clamp(18.0, 30.0);
    let tail = vec![
        pos2(body.min.x + 1.0, mid - 9.0),
        pos2(rect.min.x, mid),
        pos2(body.min.x + 1.0, mid + 9.0),
    ];
    painter.rect_filled(body, 16.0, p.card);
    painter.rect_stroke(body, 16.0, Stroke::new(2.0_f32, p.card_border), StrokeKind::Inside);
    painter.add(Shape::convex_polygon(tail.clone(), p.card, Stroke::NONE));
    painter.add(Shape::line(tail, Stroke::new(2.0_f32, p.card_border)));
    painter.rect_filled(
        Rect::from_min_size(pos2(body.min.x - 0.5, mid - 8.0), vec2(4.0, 16.0)),
        0.0,
        p.card,
    );
    painter.galley(pos2(body.min.x + 16.0, rect.min.y + 14.0), galley, p.label);
    response
}

/// The chunky progress bar from Prism's onboarding.
pub fn progress_track(ui: &mut Ui, p: &Palette, id: egui::Id, value: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let v = ui.ctx().animate_value_with_time(id, value.clamp(0.0, 1.0), 0.45);
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, p.grey5);
    if v > 0.001 {
        let w = (rect.width() * v).max(16.0);
        let bar = Rect::from_min_size(rect.min, vec2(w, 16.0));
        painter.rect_filled(bar, 8.0, p.accent);
        if w > 20.0 {
            let shine = Rect::from_min_size(rect.min + vec2(8.0, 4.0), vec2(w - 16.0, 4.0));
            painter.rect_filled(shine, 2.0, p.accent_highlight);
        }
    }
}

/// Coloured summary tile from Prism's finale screen.
pub fn stat_tile(ui: &mut Ui, p: &Palette, label: &str, value: &str, icon: Icon, color: Color32, appear: f32) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 96.0), Sense::hover());
    let t = appear.clamp(0.0, 1.0);
    // Ease out with a little overshoot, then shrink from the centre.
    let ease = 1.0 + 2.70158 * (t - 1.0).powi(3) + 1.70158 * (t - 1.0).powi(2);
    let scale = 0.6 + 0.4 * ease;
    let r = Rect::from_center_size(rect.center(), rect.size() * scale);
    let alpha = t;
    let fade = |c: Color32| theme::with_alpha(c, alpha * (c.a() as f32 / 255.0));
    let painter = ui.painter();
    painter.rect_filled(r, 16.0, fade(color));
    painter.text(
        pos2(r.center().x, r.min.y + 14.0 * scale),
        Align2::CENTER_CENTER,
        label.to_uppercase(),
        theme::heavy(12.0 * scale),
        fade(theme::on_color(color)),
    );
    let inner = Rect::from_min_max(pos2(r.min.x + 2.0, r.min.y + 28.0 * scale), r.max - vec2(2.0, 2.0));
    painter.rect_filled(inner, 14.0, fade(p.card));
    icons::paint(
        painter,
        Rect::from_center_size(pos2(inner.center().x, inner.min.y + 20.0 * scale), vec2(20.0, 20.0) * scale),
        icon,
        fade(color),
    );
    painter.text(
        pos2(inner.center().x, inner.min.y + 44.0 * scale),
        Align2::CENTER_CENTER,
        value,
        theme::heavy(15.0 * scale),
        fade(color),
    );
}

/// A bordered card container, like Prism's security card.
pub fn card<R>(ui: &mut Ui, p: &Palette, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(2.0_f32, p.card_border))
        .corner_radius(20.0)
        .inner_margin(18.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn caption(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(egui::RichText::new(text).font(theme::regular(15.0)).color(p.secondary_label));
}

/// Text field styled like Prism's: tall, rounded, with a 2px border.
pub fn text_field(ui: &mut Ui, p: &Palette, value: &mut String, hint: &str, password: bool) -> Response {
    egui::Frame::new()
        .fill(p.secondary_background)
        .stroke(Stroke::new(2.0_f32, p.card_border))
        .corner_radius(14.0)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(value)
                    .hint_text(hint)
                    .password(password)
                    .font(theme::regular(17.0))
                    .frame(false)
                    .desired_width(f32::INFINITY),
            )
        })
        .inner
}

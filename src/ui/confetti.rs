//! The confetti burst from Prism's finale screen.

use super::theme::{self, SPECTRUM};
use egui::{pos2, vec2, Rect, Shape, Stroke};

struct Piece {
    color: egui::Color32,
    angle: f32,
    speed: f32,
    spin: f32,
    size: f32,
    round: bool,
    drift: f32,
}

pub struct Confetti {
    pieces: Vec<Piece>,
    start: Option<f64>,
}

const DURATION: f64 = 2.6;

impl Confetti {
    pub fn new(count: usize) -> Self {
        // Small xorshift so the burst looks random without another dependency.
        let mut state: u32 = 0x9E37_79B9;
        let mut rand = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as f32 / u32::MAX as f32
        };
        let pieces = (0..count)
            .map(|i| Piece {
                color: SPECTRUM[i % SPECTRUM.len()],
                angle: -std::f32::consts::FRAC_PI_2 + (rand() - 0.5) * std::f32::consts::PI * 0.9,
                speed: 0.55 + rand() * 0.7,
                spin: (rand() - 0.5) * 14.0,
                size: 6.0 + rand() * 6.0,
                round: rand() > 0.5,
                drift: (rand() - 0.5) * 0.3,
            })
            .collect();
        Self { pieces, start: None }
    }

    pub fn restart(&mut self) {
        self.start = None;
    }

    pub fn paint(&mut self, ctx: &egui::Context, rect: Rect) {
        let now = ctx.input(|i| i.time);
        let start = *self.start.get_or_insert(now);
        let t = ((now - start) / DURATION) as f32;
        if t >= 1.0 {
            return;
        }
        ctx.request_repaint();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("confetti")));
        let origin = pos2(rect.center().x, rect.min.y + rect.height() * 0.42);
        let reach = rect.width().min(rect.height()) * 0.9;
        for p in &self.pieces {
            let vel = vec2(p.angle.cos(), p.angle.sin()) * p.speed * reach;
            let gravity = vec2(p.drift * reach, reach * 1.25) * t * t;
            let pos = origin + vel * t + gravity;
            let color = theme::with_alpha(p.color, 1.0 - t);
            if p.round {
                painter.circle_filled(pos, p.size / 2.0, color);
            } else {
                let rot = p.spin * t;
                let (s, c) = rot.sin_cos();
                let hw = p.size / 2.0;
                let hh = p.size * 0.45 / 2.0;
                let corners = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)]
                    .map(|(x, y)| pos + vec2(x * c - y * s, x * s + y * c))
                    .to_vec();
                painter.add(Shape::convex_polygon(corners, color, Stroke::NONE));
            }
        }
    }
}

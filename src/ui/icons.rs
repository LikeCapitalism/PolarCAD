//! Small vector icons drawn with the painter, so they look the same on
//! every platform and do not depend on emoji fonts.

use super::mascot::{self, Mood, Pose};
use egui::{pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Printer,
    Cube,
    Lock,
    Unlock,
    Tool,
    Gift,
    Bulb,
    Star,
    Sparkles,
    Globe,
    Tag,
    Chart,
    Palette,
    Gear,
    Eye,
    EyeOff,
    Undo,
    Redo,
    Bear,
}

fn arc(c: Pos2, r: f32, from: f32, to: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|i| {
            let a = from + (to - from) * i as f32 / n as f32;
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect()
}

fn rounded(r: Rect, rad: f32) -> Vec<Pos2> {
    let mut pts = Vec::new();
    let corners = [
        (pos2(r.max.x - rad, r.min.y + rad), -PI / 2.0),
        (pos2(r.max.x - rad, r.max.y - rad), 0.0),
        (pos2(r.min.x + rad, r.max.y - rad), PI / 2.0),
        (pos2(r.min.x + rad, r.min.y + rad), PI),
    ];
    for (c, start) in corners {
        pts.extend(arc(c, rad, start, start + PI / 2.0, 6));
    }
    pts
}

/// Draw `icon` filling `rect` (a square works best).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let w = (s * 0.1).max(1.4);
    let stroke = Stroke::new(w, color);
    let p = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    let line = |pts: Vec<Pos2>| {
        painter.add(Shape::line(pts.clone(), stroke));
        // Round the ends.
        if let (Some(a), Some(b)) = (pts.first(), pts.last()) {
            painter.circle_filled(*a, w / 2.0, color);
            painter.circle_filled(*b, w / 2.0, color);
        }
    };
    let fill = |pts: Vec<Pos2>| {
        painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
    };

    match icon {
        Icon::Printer => {
            let frame = Rect::from_min_max(p(-0.4, -0.4), p(0.4, 0.4));
            painter.add(Shape::closed_line(rounded(frame, s * 0.1), stroke));
            line(vec![p(-0.4, -0.12), p(0.4, -0.12)]);
            fill(vec![p(-0.1, -0.12), p(0.1, -0.12), p(0.0, 0.06)]);
            painter.rect_filled(Rect::from_min_max(p(-0.26, 0.2), p(0.26, 0.27)), s * 0.03, color);
        }
        Icon::Cube => {
            let top = p(0.0, -0.42);
            let l = p(-0.38, -0.2);
            let r = p(0.38, -0.2);
            let m = p(0.0, 0.02);
            let bl = p(-0.38, 0.22);
            let br = p(0.38, 0.22);
            let b = p(0.0, 0.44);
            painter.add(Shape::closed_line(vec![top, r, br, b, bl, l], stroke));
            line(vec![l, m, r]);
            line(vec![m, b]);
        }
        Icon::Lock | Icon::Unlock => {
            painter.rect_filled(Rect::from_min_max(p(-0.32, -0.05), p(0.32, 0.4)), s * 0.08, color);
            let (cx, end) = if icon == Icon::Lock { (0.0, 0.0) } else { (0.2, -0.25) };
            let mut pts = arc(p(cx, -0.17), s * 0.2, PI, TAU, 12);
            pts.insert(0, p(cx - 0.2, -0.05));
            if icon == Icon::Lock {
                pts.push(p(cx + 0.2, -0.05));
            } else {
                pts.push(p(cx + 0.2, end));
            }
            line(pts);
        }
        Icon::Tool => {
            line(vec![p(-0.32, 0.32), p(0.1, -0.1)]);
            painter.add(Shape::closed_line(arc(p(0.18, -0.18), s * 0.17, 0.0, TAU, 20), stroke));
        }
        Icon::Gift => {
            painter.rect_filled(Rect::from_min_max(p(-0.36, -0.12), p(0.36, 0.4)), s * 0.06, color);
            painter.rect_filled(Rect::from_min_max(p(-0.42, -0.26), p(0.42, -0.08)), s * 0.05, color);
            let gap = Color32::from_black_alpha(90);
            painter.rect_filled(Rect::from_min_max(p(-0.05, -0.26), p(0.05, 0.4)), 0.0, gap);
            painter.add(Shape::closed_line(arc(p(-0.12, -0.34), s * 0.1, 0.0, TAU, 14), Stroke::new(w * 0.8, color)));
            painter.add(Shape::closed_line(arc(p(0.12, -0.34), s * 0.1, 0.0, TAU, 14), Stroke::new(w * 0.8, color)));
        }
        Icon::Bulb => {
            painter.circle_filled(p(0.0, -0.1), s * 0.28, color);
            fill(vec![p(-0.18, 0.06), p(0.18, 0.06), p(0.12, 0.26), p(-0.12, 0.26)]);
            line(vec![p(-0.11, 0.36), p(0.11, 0.36)]);
        }
        Icon::Star => {
            let outer = s * 0.44;
            let inner = s * 0.19;
            let pt = |i: usize, r: f32| {
                let a = -PI / 2.0 + i as f32 * TAU / 10.0;
                pos2(c.x + r * a.cos(), c.y + 0.03 * s + r * a.sin())
            };
            let core: Vec<Pos2> = (0..5).map(|i| pt(i * 2 + 1, inner)).collect();
            fill(core);
            for i in 0..5 {
                fill(vec![pt(i * 2 + 9, inner), pt(i * 2, outer), pt(i * 2 + 1, inner)]);
            }
        }
        Icon::Sparkles => {
            let spark = |cx: f32, cy: f32, r: f32| {
                fill(vec![p(cx, cy - r), p(cx + r * 0.22, cy), p(cx, cy + r), p(cx - r * 0.22, cy)]);
                fill(vec![p(cx - r, cy), p(cx, cy - r * 0.22), p(cx + r, cy), p(cx, cy + r * 0.22)]);
            };
            spark(-0.08, 0.06, 0.36);
            spark(0.28, -0.26, 0.16);
        }
        Icon::Globe => {
            painter.circle_stroke(c, s * 0.4, stroke);
            let lens: Vec<Pos2> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * TAU;
                    pos2(c.x + s * 0.17 * a.cos(), c.y + s * 0.4 * a.sin())
                })
                .collect();
            painter.add(Shape::closed_line(lens, Stroke::new(w * 0.8, color)));
            line(vec![p(-0.4, 0.0), p(0.4, 0.0)]);
        }
        Icon::Tag => {
            let pts = vec![p(-0.38, -0.22), p(0.12, -0.22), p(0.4, 0.0), p(0.12, 0.22), p(-0.38, 0.22)];
            painter.add(Shape::closed_line(pts, stroke));
            painter.circle_filled(p(0.08, 0.0), s * 0.06, color);
        }
        Icon::Chart => {
            for (i, h) in [0.35f32, 0.6, 0.85].iter().enumerate() {
                let x = -0.32 + i as f32 * 0.25;
                painter.rect_filled(Rect::from_min_max(p(x, 0.4 - h * 0.8), p(x + 0.16, 0.4)), s * 0.04, color);
            }
        }
        Icon::Palette => {
            painter.circle_stroke(c, s * 0.38, stroke);
            for (x, y) in [(-0.14, -0.16), (0.1, -0.2), (0.2, 0.02)] {
                painter.circle_filled(p(x, y), s * 0.07, color);
            }
            painter.circle_filled(p(-0.1, 0.16), s * 0.1, color);
        }
        Icon::Gear => {
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let (sn, cs) = a.sin_cos();
                let t = |r: f32, d: f32| pos2(c.x + (cs * r - sn * d) * s, c.y + (sn * r + cs * d) * s);
                fill(vec![t(0.26, -0.08), t(0.44, -0.07), t(0.44, 0.07), t(0.26, 0.08)]);
            }
            painter.circle_stroke(c, s * 0.25, Stroke::new(w * 1.4, color));
            painter.circle_stroke(c, s * 0.08, Stroke::new(w, color));
        }
        Icon::Eye | Icon::EyeOff => {
            let mut top: Vec<Pos2> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    pos2(c.x + (t - 0.5) * 0.84 * s, c.y - (t * PI).sin() * 0.26 * s)
                })
                .collect();
            let bottom: Vec<Pos2> = (0..=16)
                .rev()
                .map(|i| {
                    let t = i as f32 / 16.0;
                    pos2(c.x + (t - 0.5) * 0.84 * s, c.y + (t * PI).sin() * 0.26 * s)
                })
                .collect();
            top.extend(bottom);
            painter.add(Shape::closed_line(top, stroke));
            painter.circle_filled(c, s * 0.12, color);
            if icon == Icon::EyeOff {
                line(vec![p(-0.36, -0.36), p(0.36, 0.36)]);
            }
        }
        Icon::Undo | Icon::Redo => {
            let flip = if icon == Icon::Undo { 1.0 } else { -1.0 };
            let q = |x: f32, y: f32| p(x * flip, y);
            let pts: Vec<Pos2> = arc(c, s * 0.26, -PI / 2.0, PI / 2.0, 14)
                .into_iter()
                .map(|v| pos2(c.x + (v.x - c.x) * flip, v.y + 0.06 * s))
                .collect();
            let mut path = vec![q(-0.08, 0.32)];
            path.extend(pts.into_iter().rev());
            path.push(q(-0.2, -0.2));
            line(path);
            fill(vec![q(-0.38, -0.2), q(-0.14, -0.38), q(-0.14, -0.02)]);
        }
        Icon::Bear => {
            let pose = Pose { mood: Mood::Happy, blink: 0.0, look: [0.0, 0.0], scarf: color, shadow: false };
            mascot::paint_prims(painter, rect.expand(s * 0.15), 0.0, &mascot::shapes(&pose));
        }
    }
}

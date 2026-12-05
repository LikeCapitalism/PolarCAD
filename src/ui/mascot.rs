//! Nuk, the PolarCAD polar bear.
//!
//! The bear is described once as a list of simple shapes in a 0..1 square.
//! The same list is drawn by egui inside the app and by tiny-skia for the
//! app icon, so the two never drift apart.

use egui::{Color32, Pos2, Rect, Shape, Stroke};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Happy,
    Excited,
    Curious,
    Wink,
    Cool,
    Sad,
    Love,
}

#[derive(Clone, Copy)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    const fn rgb(v: u32) -> Self {
        Rgba([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
    }
    const fn hexa(v: u32, a: u8) -> Self {
        Rgba([(v >> 16) as u8, (v >> 8) as u8, v as u8, a])
    }
    fn from32(c: Color32) -> Self {
        let [r, g, b, a] = c.to_srgba_unmultiplied();
        Rgba([r, g, b, a])
    }
    fn to32(self) -> Color32 {
        let [r, g, b, a] = self.0;
        Color32::from_rgba_unmultiplied(r, g, b, a)
    }
}

pub enum Prim {
    Ellipse {
        c: [f32; 2],
        r: [f32; 2],
        fill: Option<Rgba>,
        stroke: Option<(f32, Rgba)>,
    },
    /// Fills are only used on convex outlines so egui can draw them directly.
    Path {
        pts: Vec<[f32; 2]>,
        closed: bool,
        fill: Option<Rgba>,
        stroke: Option<(f32, Rgba)>,
    },
}

pub struct Pose {
    pub mood: Mood,
    /// 0 = eyes open, 1 = eyes shut.
    pub blink: f32,
    /// Look direction for the pupils, roughly -1..1 on each axis.
    pub look: [f32; 2],
    pub scarf: Color32,
    pub shadow: bool,
}

const FUR: Rgba = Rgba::rgb(0xFFFFFF);
const FUR_SHADE: Rgba = Rgba::rgb(0xDCE3EC);
const OUTLINE: Rgba = Rgba::rgb(0xC9D1DC);
const INNER_EAR: Rgba = Rgba::rgb(0xF4C9D4);
const MUZZLE: Rgba = Rgba::rgb(0xF6F2EC);
const INK: Rgba = Rgba::rgb(0x1C1C1E);
const WHITE: Rgba = Rgba::rgb(0xFFFFFF);
const CHEEK: Rgba = Rgba::hexa(0xFF6B8B, 120);
const HEART: Rgba = Rgba::rgb(0xFF2D55);
const GLASS: Rgba = Rgba::rgb(0x0B0B0D);

fn ellipse(c: [f32; 2], r: [f32; 2], fill: Rgba) -> Prim {
    Prim::Ellipse { c, r, fill: Some(fill), stroke: None }
}

fn quad(a: [f32; 2], ctrl: [f32; 2], b: [f32; 2]) -> Vec<[f32; 2]> {
    (0..=16)
        .map(|i| {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            [
                u * u * a[0] + 2.0 * u * t * ctrl[0] + t * t * b[0],
                u * u * a[1] + 2.0 * u * t * ctrl[1] + t * t * b[1],
            ]
        })
        .collect()
}

fn line(pts: Vec<[f32; 2]>, width: f32, color: Rgba) -> Vec<Prim> {
    // Round caps, drawn as dots so both renderers agree.
    let first = pts[0];
    let last = *pts.last().unwrap();
    vec![
        Prim::Path { pts, closed: false, fill: None, stroke: Some((width, color)) },
        ellipse(first, [width / 2.0; 2], color),
        ellipse(last, [width / 2.0; 2], color),
    ]
}

fn rounded_rect(min: [f32; 2], max: [f32; 2], r: f32) -> Vec<[f32; 2]> {
    let mut pts = Vec::new();
    let corners = [
        ([max[0] - r, min[1] + r], -PI / 2.0),
        ([max[0] - r, max[1] - r], 0.0),
        ([min[0] + r, max[1] - r], PI / 2.0),
        ([min[0] + r, min[1] + r], PI),
    ];
    for (c, start) in corners {
        for i in 0..=16 {
            let a = start + (i as f32 / 16.0) * PI / 2.0;
            pts.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
        }
    }
    pts
}

fn heart(c: [f32; 2], size: f32) -> Vec<Prim> {
    let r = size * 0.3;
    vec![
        ellipse([c[0] - r * 0.95, c[1] - r * 0.3], [r, r], HEART),
        ellipse([c[0] + r * 0.95, c[1] - r * 0.3], [r, r], HEART),
        Prim::Path {
            pts: vec![
                [c[0] - r * 1.9, c[1] - r * 0.05],
                [c[0] + r * 1.9, c[1] - r * 0.05],
                [c[0], c[1] + size * 0.62],
            ],
            closed: true,
            fill: Some(HEART),
            stroke: None,
        },
        ellipse([c[0] - r * 1.15, c[1] - r * 0.6], [r * 0.28; 2], Rgba::hexa(0xFFFFFF, 200)),
    ]
}

/// The whole bear for one frame.
pub fn shapes(pose: &Pose) -> Vec<Prim> {
    let mut out = Vec::new();
    let scarf = Rgba::from32(pose.scarf);
    let scarf_dark = Rgba::from32(crate::ui::theme::lip(pose.scarf));
    let scarf_light = Rgba::from32(crate::ui::theme::lighten(pose.scarf, 0.18));

    if pose.shadow {
        out.push(ellipse([0.5, 0.965], [0.3, 0.03], Rgba::hexa(0x000000, 34)));
    }

    // Ears sit behind the head.
    for x in [0.255, 0.745] {
        out.push(Prim::Ellipse {
            c: [x, 0.24],
            r: [0.115, 0.115],
            fill: Some(FUR),
            stroke: Some((0.014, OUTLINE)),
        });
        out.push(ellipse([x, 0.25], [0.062, 0.062], INNER_EAR));
    }

    // Head: a shaded base and a lighter top layer give it some volume.
    out.push(Prim::Ellipse {
        c: [0.5, 0.52],
        r: [0.385, 0.335],
        fill: Some(FUR_SHADE),
        stroke: Some((0.014, OUTLINE)),
    });
    out.push(ellipse([0.485, 0.5], [0.36, 0.3], FUR));

    // Scarf: a thick band hugging the bottom of the head, with a knot and
    // a tail hanging down on the right.
    out.extend(line(quad([0.2, 0.775], [0.5, 0.95], [0.8, 0.775]), 0.105, scarf));
    out.extend(line(quad([0.25, 0.775], [0.5, 0.905], [0.75, 0.775]), 0.02, scarf_light));
    out.push(Prim::Path {
        pts: rounded_rect([0.6, 0.84], [0.715, 0.99], 0.04),
        closed: true,
        fill: Some(scarf_dark),
        stroke: None,
    });
    out.extend(line(vec![[0.625, 0.94], [0.69, 0.94]], 0.016, scarf_light));
    out.push(ellipse([0.655, 0.855], [0.055, 0.05], scarf));

    // Cheeks and muzzle.
    out.push(ellipse([0.275, 0.6], [0.055, 0.032], CHEEK));
    out.push(ellipse([0.725, 0.6], [0.055, 0.032], CHEEK));
    out.push(ellipse([0.5, 0.635], [0.15, 0.11], MUZZLE));

    // Eyes.
    let eyes = [[0.365, 0.46], [0.635, 0.46]];
    match pose.mood {
        Mood::Cool => {
            for e in eyes {
                out.push(Prim::Path {
                    pts: rounded_rect([e[0] - 0.09, e[1] - 0.055], [e[0] + 0.09, e[1] + 0.055], 0.03),
                    closed: true,
                    fill: Some(GLASS),
                    stroke: None,
                });
            }
            out.extend(line(vec![[0.45, 0.45], [0.55, 0.45]], 0.02, GLASS));
            out.push(Prim::Path {
                pts: rounded_rect([0.3, 0.428], [0.345, 0.446], 0.009),
                closed: true,
                fill: Some(Rgba::hexa(0xFFFFFF, 150)),
                stroke: None,
            });
        }
        Mood::Love => {
            for e in eyes {
                out.extend(heart(e, 0.13));
            }
        }
        _ => {
            for (i, e) in eyes.into_iter().enumerate() {
                let closed = pose.mood == Mood::Excited || (pose.mood == Mood::Wink && i == 1);
                eye(&mut out, e, if closed { 1.0 } else { pose.blink }, closed, pose);
            }
        }
    }

    // Nose.
    out.push(Prim::Path {
        pts: rounded_rect([0.448, 0.565], [0.552, 0.62], 0.026),
        closed: true,
        fill: Some(INK),
        stroke: None,
    });
    out.push(ellipse([0.478, 0.578], [0.018, 0.009], Rgba::hexa(0xFFFFFF, 170)));

    mouth(&mut out, pose.mood);
    out
}

fn eye(out: &mut Vec<Prim>, c: [f32; 2], blink: f32, closed: bool, pose: &Pose) {
    let w = 0.058;
    let h = 0.068;
    if closed || blink > 0.85 {
        out.extend(line(
            quad([c[0] - w * 0.9, c[1] + 0.008], [c[0], c[1] - h * 1.1], [c[0] + w * 0.9, c[1] + 0.008]),
            0.026,
            INK,
        ));
        return;
    }
    let open = (1.0 - blink).clamp(0.1, 1.0);
    out.push(Prim::Ellipse {
        c,
        r: [w, h * open],
        fill: Some(WHITE),
        stroke: Some((0.009, OUTLINE)),
    });
    if open < 0.3 {
        return;
    }
    let look = match pose.mood {
        Mood::Curious => [0.012, -0.012],
        _ => [pose.look[0] * 0.012, pose.look[1] * 0.01],
    };
    let pc = [c[0] + look[0], c[1] + look[1] + h * 0.08];
    out.push(ellipse(pc, [w * 0.62, h * 0.66 * open], INK));
    out.push(ellipse([pc[0] - w * 0.2, pc[1] - h * 0.25], [w * 0.2, w * 0.2], WHITE));
}

fn mouth(out: &mut Vec<Prim>, mood: Mood) {
    let top = [0.5, 0.62];
    match mood {
        Mood::Happy | Mood::Wink | Mood::Love | Mood::Cool => {
            out.extend(line(quad(top, [0.5, 0.665], [0.445, 0.665]), 0.018, INK));
            out.extend(line(quad(top, [0.5, 0.665], [0.555, 0.665]), 0.018, INK));
            out.extend(line(quad([0.445, 0.665], [0.42, 0.665], [0.415, 0.645]), 0.018, INK));
            out.extend(line(quad([0.555, 0.665], [0.58, 0.665], [0.585, 0.645]), 0.018, INK));
        }
        Mood::Excited => {
            out.extend(line(vec![top, [0.5, 0.645]], 0.018, INK));
            let mut pts = quad([0.43, 0.645], [0.5, 0.75], [0.57, 0.645]);
            pts.push([0.43, 0.645]);
            out.push(Prim::Path { pts, closed: true, fill: Some(INK), stroke: None });
            out.push(ellipse([0.5, 0.685], [0.03, 0.016], Rgba::rgb(0xFF6B8B)));
        }
        Mood::Curious => {
            out.extend(line(vec![top, [0.5, 0.64]], 0.018, INK));
            out.push(ellipse([0.505, 0.67], [0.022, 0.024], INK));
        }
        Mood::Sad => {
            out.extend(line(vec![top, [0.5, 0.64]], 0.018, INK));
            out.extend(line(quad([0.45, 0.685], [0.5, 0.64], [0.55, 0.685]), 0.018, INK));
        }
    }
}

// ---------------------------------------------------------------- egui

/// Animation state the app keeps per mascot on screen.
pub struct Animator {
    seed: f32,
}

impl Default for Animator {
    fn default() -> Self {
        Self { seed: 0.37 }
    }
}

impl Animator {
    /// Draw Nuk into `rect` and keep the animation running.
    pub fn paint(&self, ui: &egui::Ui, rect: Rect, mood: Mood, scarf: Color32) {
        let t = ui.input(|i| i.time) as f32;
        let reduce = false;
        let bob = if reduce { 0.0 } else { (t * PI * 2.0 / 2.4).sin() * 0.025 };
        let hop = if mood == Mood::Excited {
            ((t * PI * 2.0 / 1.1).sin().abs()) * 0.07
        } else {
            0.0
        };
        // Blink for ~160ms every few seconds, at a slightly uneven rhythm.
        let cycle = 3.4 + (self.seed * 7.0).sin() * 0.6;
        let phase = (t + self.seed * 10.0) % cycle;
        let blink = if phase < 0.16 { (phase / 0.08 - 1.0).abs().mul_add(-1.0, 1.0) } else { 0.0 };
        let look = [(t * 0.35).sin() * 0.6, (t * 0.27).cos() * 0.3];

        let pose = Pose { mood, blink, look, scarf, shadow: false };
        let lift = (bob + hop) * rect.height();

        // Ground shadow stays put while the bear bobs.
        let shadow_scale = 1.0 - (lift.abs() / rect.height()) * 1.4;
        paint_prims(
            ui.painter(),
            rect,
            0.0,
            &[ellipse([0.5, 0.965], [0.3 * shadow_scale, 0.03], Rgba::hexa(0x000000, 34))],
        );
        paint_prims(ui.painter(), rect, lift, &shapes(&pose));
        ui.ctx().request_repaint();
    }
}

fn ellipse_points(c: Pos2, rx: f32, ry: f32) -> Vec<Pos2> {
    let n = ((rx.max(ry) * 0.9) as usize).clamp(16, 64);
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * PI * 2.0;
            Pos2::new(c.x + rx * a.cos(), c.y + ry * a.sin())
        })
        .collect()
}

pub fn paint_prims(painter: &egui::Painter, rect: Rect, lift: f32, prims: &[Prim]) {
    let s = rect.width().min(rect.height());
    let origin = rect.center() - egui::vec2(s / 2.0, s / 2.0);
    let map = |p: [f32; 2]| Pos2::new(origin.x + p[0] * s, origin.y + p[1] * s - lift);
    for prim in prims {
        match prim {
            Prim::Ellipse { c, r, fill, stroke } => {
                let pts = ellipse_points(map(*c), r[0] * s, r[1] * s);
                let stroke = stroke
                    .map(|(w, c)| Stroke::new(w * s, c.to32()))
                    .unwrap_or(Stroke::NONE);
                painter.add(Shape::convex_polygon(
                    pts,
                    fill.map(|f| f.to32()).unwrap_or(Color32::TRANSPARENT),
                    stroke,
                ));
            }
            Prim::Path { pts, closed, fill, stroke } => {
                let pts: Vec<Pos2> = pts.iter().map(|p| map(*p)).collect();
                let stroke = stroke
                    .map(|(w, c)| Stroke::new(w * s, c.to32()))
                    .unwrap_or(Stroke::NONE);
                if let Some(f) = fill {
                    painter.add(Shape::convex_polygon(pts, f.to32(), stroke));
                } else if *closed {
                    painter.add(Shape::closed_line(pts, stroke));
                } else {
                    painter.add(Shape::line(pts, stroke));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- tiny-skia

pub fn render_skia(pixmap: &mut tiny_skia::Pixmap, x: f32, y: f32, size: f32, prims: &[Prim]) {
    use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Transform};
    let map = |p: [f32; 2]| (x + p[0] * size, y + p[1] * size);
    let paint_of = |c: Rgba| {
        let mut paint = Paint::default();
        let [r, g, b, a] = c.0;
        paint.set_color_rgba8(r, g, b, a);
        paint.anti_alias = true;
        paint
    };
    let stroke_of = |w: f32| tiny_skia::Stroke {
        width: w * size,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    for prim in prims {
        let (path, fill, stroke) = match prim {
            Prim::Ellipse { c, r, fill, stroke } => {
                let (cx, cy) = map(*c);
                let rect = tiny_skia::Rect::from_xywh(
                    cx - r[0] * size,
                    cy - r[1] * size,
                    r[0] * size * 2.0,
                    r[1] * size * 2.0,
                );
                let Some(path) = rect.and_then(PathBuilder::from_oval) else { continue };
                (path, *fill, *stroke)
            }
            Prim::Path { pts, closed, fill, stroke } => {
                let mut pb = PathBuilder::new();
                for (i, p) in pts.iter().enumerate() {
                    let (px, py) = map(*p);
                    if i == 0 {
                        pb.move_to(px, py);
                    } else {
                        pb.line_to(px, py);
                    }
                }
                if *closed || fill.is_some() {
                    pb.close();
                }
                let Some(path) = pb.finish() else { continue };
                (path, *fill, *stroke)
            }
        };
        if let Some(f) = fill {
            pixmap.fill_path(&path, &paint_of(f), FillRule::Winding, Transform::identity(), None);
        }
        if let Some((w, c)) = stroke {
            pixmap.stroke_path(&path, &paint_of(c), &stroke_of(w), Transform::identity(), None);
        }
    }
}

/// The app icon: Nuk on a black rounded square, the same frame Prism uses.
/// `macos_inset` leaves the transparent margin macOS expects around icons.
pub fn render_icon(size: u32, scarf: Color32, macos_inset: bool) -> tiny_skia::Pixmap {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
    let mut pixmap = Pixmap::new(size, size).expect("icon size");
    let s = size as f32;
    let (inset, radius) = if macos_inset { (s * 0.098, s * 0.185) } else { (0.0, 0.0) };
    let tile = s - inset * 2.0;

    let mut bg = Paint::default();
    bg.set_color_rgba8(0, 0, 0, 255);
    bg.anti_alias = true;
    let rect = if radius > 0.0 {
        let pts = rounded_rect([inset / s, inset / s], [(s - inset) / s, (s - inset) / s], radius / s);
        let mut pb = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 {
                pb.move_to(p[0] * s, p[1] * s);
            } else {
                pb.line_to(p[0] * s, p[1] * s);
            }
        }
        pb.close();
        pb.finish().unwrap()
    } else {
        PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, s, s).unwrap())
    };
    if macos_inset {
        // Soft drop shadow under the tile like the system icons.
        let mut shadow = Paint::default();
        shadow.set_color_rgba8(0, 0, 0, 40);
        shadow.anti_alias = true;
        pixmap.fill_path(&rect, &shadow, FillRule::Winding, Transform::from_translate(0.0, s * 0.01), None);
    }
    pixmap.fill_path(&rect, &bg, FillRule::Winding, Transform::identity(), None);

    let pose = Pose { mood: Mood::Happy, blink: 0.0, look: [0.0, 0.0], scarf, shadow: false };
    let bear = tile * 0.74;
    render_skia(
        &mut pixmap,
        inset + (tile - bear) / 2.0,
        inset + (tile - bear) / 2.0 + tile * 0.01,
        bear,
        &shapes(&pose),
    );
    pixmap
}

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
    /// Soft volume shading over an ellipse. Only the icon renderer draws
    /// it; the small in-app bear stays flat like Prism's mascot.
    Shade { c: [f32; 2], r: [f32; 2] },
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
        out.push(Prim::Shade { c: [x, 0.24], r: [0.108, 0.108] });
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
    out.push(Prim::Shade { c: [0.5, 0.52], r: [0.378, 0.328] });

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
            Prim::Shade { .. } => {}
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
            Prim::Shade { c, r } => {
                let (cx, cy) = map(*c);
                let (rx, ry) = (r[0] * size, r[1] * size);
                let Some(path) = tiny_skia::Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0).and_then(PathBuilder::from_oval) else {
                    continue;
                };
                // Light from the top left: clear there, cool blue-grey toward
                // the bottom right edge.
                let shader = tiny_skia::RadialGradient::new(
                    tiny_skia::Point::from_xy(cx - rx * 0.35, cy - ry * 0.45),
                    tiny_skia::Point::from_xy(cx - rx * 0.2, cy - ry * 0.25),
                    rx.max(ry) * 1.45,
                    vec![
                        tiny_skia::GradientStop::new(0.0, tiny_skia::Color::from_rgba8(255, 255, 255, 0)),
                        tiny_skia::GradientStop::new(0.55, tiny_skia::Color::from_rgba8(200, 215, 235, 0)),
                        tiny_skia::GradientStop::new(1.0, tiny_skia::Color::from_rgba8(120, 150, 195, 120)),
                    ],
                    tiny_skia::SpreadMode::Pad,
                    Transform::identity(),
                );
                if let Some(shader) = shader {
                    let paint = Paint { shader, anti_alias: true, ..Default::default() };
                    pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                }
                continue;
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

/// Apple's continuous-corner rounded square ("squircle"), as points.
fn squircle(x: f32, y: f32, size: f32) -> Vec<(f32, f32)> {
    let n = 4.2f32;
    let h = size / 2.0;
    let (cx, cy) = (x + h, y + h);
    (0..360)
        .map(|i| {
            let a = i as f32 / 360.0 * std::f32::consts::TAU;
            let (sn, cs) = a.sin_cos();
            let px = cs.abs().powf(2.0 / n) * cs.signum();
            let py = sn.abs().powf(2.0 / n) * sn.signum();
            (cx + px * h, cy + py * h)
        })
        .collect()
}

fn path_of(points: &[(f32, f32)]) -> tiny_skia::Path {
    let mut pb = tiny_skia::PathBuilder::new();
    for (i, (px, py)) in points.iter().enumerate() {
        if i == 0 {
            pb.move_to(*px, *py);
        } else {
            pb.line_to(*px, *py);
        }
    }
    pb.close();
    pb.finish().expect("icon path")
}

/// The app icon in the macOS style: an arctic-sky squircle with Nuk sitting
/// on an ice floe. `macos_inset` leaves the transparent margin and drop
/// shadow macOS expects; without it the art fills the whole square.
pub fn render_icon(size: u32, scarf: Color32, macos_inset: bool) -> tiny_skia::Pixmap {
    use tiny_skia::{
        Color, FillRule, GradientStop, LinearGradient, Mask, Paint, PathBuilder, Pixmap, Point,
        RadialGradient, SpreadMode, Transform,
    };
    let mut pixmap = Pixmap::new(size, size).expect("icon size");
    let s = size as f32;
    let inset = if macos_inset { s * 100.0 / 1024.0 } else { 0.0 };
    let tile = s - inset * 2.0;
    let (x0, y0) = (inset, inset);
    let at = |fx: f32, fy: f32| Point::from_xy(x0 + fx * tile, y0 + fy * tile);
    let shape = if macos_inset {
        path_of(&squircle(x0, y0, tile))
    } else {
        PathBuilder::from_rect(tiny_skia::Rect::from_xywh(0.0, 0.0, s, s).unwrap())
    };
    let shader_paint = |shader| Paint { shader, anti_alias: true, ..Default::default() };
    let stops = |v: &[(f32, [u8; 4])]| -> Vec<GradientStop> {
        v.iter().map(|(p, c)| GradientStop::new(*p, Color::from_rgba8(c[0], c[1], c[2], c[3]))).collect()
    };

    // Drop shadow: a few soft layers below the tile.
    if macos_inset {
        for i in 0..10 {
            let dy = 0.002 + i as f32 * 0.0025;
            let alpha = 7u8;
            let mut paint = Paint::default();
            paint.set_color_rgba8(10, 30, 70, alpha);
            paint.anti_alias = true;
            let grow = 1.0 + dy * 0.6;
            let t = Transform::from_translate(s / 2.0, s / 2.0 + dy * s)
                .pre_scale(grow, grow)
                .pre_translate(-s / 2.0, -s / 2.0);
            pixmap.fill_path(&shape, &paint, FillRule::Winding, t, None);
        }
    }

    let mut mask = Mask::new(size, size).expect("mask");
    mask.fill_path(&shape, FillRule::Winding, true, Transform::identity());

    // Arctic sky.
    let sky = LinearGradient::new(
        at(0.5, 0.0),
        at(0.5, 1.0),
        stops(&[(0.0, [124, 205, 255, 255]), (0.55, [52, 140, 240, 255]), (1.0, [22, 84, 200, 255])]),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    pixmap.fill_path(&shape, &shader_paint(sky), FillRule::Winding, Transform::identity(), None);

    // Glow behind the bear.
    let glow = RadialGradient::new(
        at(0.5, 0.42),
        at(0.5, 0.42),
        tile * 0.5,
        stops(&[(0.0, [255, 255, 255, 90]), (1.0, [255, 255, 255, 0])]),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    pixmap.fill_path(&shape, &shader_paint(glow), FillRule::Winding, Transform::identity(), Some(&mask));

    // A few snowflakes.
    for (fx, fy, r) in [(0.16, 0.2, 0.012), (0.27, 0.11, 0.008), (0.82, 0.17, 0.014), (0.88, 0.33, 0.009), (0.12, 0.42, 0.009), (0.7, 0.08, 0.007)] {
        let mut paint = Paint::default();
        paint.set_color_rgba8(255, 255, 255, 200);
        paint.anti_alias = true;
        let c = at(fx, fy);
        if let Some(dot) = PathBuilder::from_circle(c.x, c.y, r * tile) {
            pixmap.fill_path(&dot, &paint, FillRule::Winding, Transform::identity(), Some(&mask));
        }
    }

    // Ice floe the bear sits on.
    let floe_top = 0.76;
    if let Some(floe) = tiny_skia::Rect::from_xywh(x0 - tile * 0.2, y0 + tile * floe_top, tile * 1.4, tile * 0.6).and_then(PathBuilder::from_oval) {
        let ice = LinearGradient::new(
            at(0.5, floe_top),
            at(0.5, 1.0),
            stops(&[(0.0, [255, 255, 255, 255]), (0.25, [226, 242, 255, 255]), (1.0, [170, 210, 245, 255])]),
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        pixmap.fill_path(&floe, &shader_paint(ice), FillRule::Winding, Transform::identity(), Some(&mask));
    }

    // Soft contact shadow under the bear.
    for (w, alpha) in [(0.24, 22u8), (0.2, 30), (0.16, 40)] {
        let c = at(0.5, floe_top + 0.04);
        if let Some(oval) = tiny_skia::Rect::from_xywh(c.x - w * tile, c.y - 0.035 * tile, w * 2.0 * tile, 0.07 * tile).and_then(PathBuilder::from_oval) {
            let mut paint = Paint::default();
            paint.set_color_rgba8(30, 70, 130, alpha);
            paint.anti_alias = true;
            pixmap.fill_path(&oval, &paint, FillRule::Winding, Transform::identity(), Some(&mask));
        }
    }

    // Nuk.
    let pose = Pose { mood: Mood::Happy, blink: 0.0, look: [0.0, 0.0], scarf, shadow: false };
    let bear = tile * 0.72;
    render_skia(&mut pixmap, x0 + (tile - bear) / 2.0, y0 + tile * 0.115, bear, &shapes(&pose));

    // Glassy highlight across the top and a fine edge, like system icons.
    let shine = LinearGradient::new(
        at(0.5, 0.0),
        at(0.5, 0.5),
        stops(&[(0.0, [255, 255, 255, 60]), (1.0, [255, 255, 255, 0])]),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    pixmap.fill_path(&shape, &shader_paint(shine), FillRule::Winding, Transform::identity(), None);
    if macos_inset {
        let mut edge = Paint::default();
        edge.set_color_rgba8(255, 255, 255, 70);
        edge.anti_alias = true;
        let stroke = tiny_skia::Stroke { width: s * 0.004, ..Default::default() };
        pixmap.stroke_path(&shape, &edge, &stroke, Transform::identity(), Some(&mask));
    }
    pixmap
}

/// The scarf colour used in the app icon.
pub const ICON_SCARF: Color32 = Color32::from_rgb(0xFF, 0x3B, 0x30);

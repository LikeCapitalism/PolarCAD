//! The 3D view: an orbit camera, a shaded software renderer drawn through
//! egui, picking, and dragging objects across the build plate.

use super::document::{Document, Object};
use super::mesh::Mesh;
use crate::ui::theme::{self, Palette};
use egui::{epaint, pos2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui};
use glam::{Mat4, Vec3, Vec4};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov: f32,
}

impl Camera {
    pub fn home(plate: f32) -> Self {
        Self {
            target: Vec3::new(0.0, 0.0, 10.0),
            yaw: -60f32.to_radians(),
            pitch: 32f32.to_radians(),
            distance: plate * 1.75,
            fov: 35f32.to_radians(),
        }
    }

    pub fn eye(&self) -> Vec3 {
        self.target
            + self.distance
                * Vec3::new(
                    self.pitch.cos() * self.yaw.cos(),
                    self.pitch.cos() * self.yaw.sin(),
                    self.pitch.sin(),
                )
    }

    fn view(&self) -> Mat4 {
        let up = if self.pitch.cos().abs() < 1e-3 { Vec3::Y } else { Vec3::Z };
        Mat4::look_at_rh(self.eye(), self.target, up)
    }

    fn proj(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov, aspect, 1.0, 20_000.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Home,
    Top,
    Front,
    Side,
}

struct RenderMesh {
    source: Object,
    /// The holes this mesh was cut with, to know when to cut again.
    holes: Vec<Object>,
    mesh: Mesh,
    /// Per-corner normals, smoothed across soft edges only.
    normals: Vec<[Vec3; 3]>,
    bounds: (Vec3, Vec3),
    /// Bounds before the object's transform, for the resize handles.
    local_bounds: (Vec3, Vec3),
}

fn build_render_mesh(obj: &Object, doc: &Document, holes: Vec<Object>) -> RenderMesh {
    let local = obj.shape.mesh();
    let local_bounds = local.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    let mesh = if obj.hole { local.transformed(&obj.transform.matrix()) } else { doc.solid_mesh(obj) };
    let face: Vec<Vec3> = mesh
        .triangles
        .iter()
        .map(|t| {
            let [a, b, c] = mesh.tri_points(t);
            (b - a).cross(c - a)
        })
        .collect();
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); mesh.positions.len()];
    for (fi, t) in mesh.triangles.iter().enumerate() {
        for v in t {
            around[*v as usize].push(fi);
        }
    }
    let cos_limit = 40f32.to_radians().cos();
    let normals = mesh
        .triangles
        .iter()
        .enumerate()
        .map(|(fi, t)| {
            let n0 = face[fi].normalize_or_zero();
            t.map(|v| {
                let mut sum = Vec3::ZERO;
                for &other in &around[v as usize] {
                    let n = face[other];
                    if n.normalize_or_zero().dot(n0) >= cos_limit {
                        sum += n;
                    }
                }
                let s = sum.normalize_or_zero();
                if s == Vec3::ZERO { n0 } else { s }
            })
        })
        .collect();
    let bounds = mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO));
    RenderMesh { source: obj.clone(), holes, mesh, normals, bounds, local_bounds }
}

/// A resize handle on one side of the object being resized.
#[derive(Clone, Copy)]
struct Handle {
    axis: usize,
    world: Vec3,
    /// Unit direction the handle moves in, in world space.
    dir: Vec3,
    /// World millimetres per local unit along that direction.
    scale: f32,
    /// Size of the shape along this axis, in local units.
    extent: f32,
}

struct ResizeDrag {
    id: u64,
    handle: Handle,
    start_t: f32,
}

/// One frame of a handle drag. `world_delta` is how far the handle moved
/// in millimetres, snapped to 0.5 mm.
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    pub id: u64,
    pub axis: usize,
    pub world_delta: f32,
    pub dir: Vec3,
    pub scale: f32,
    pub extent: f32,
}

struct MoveDrag {
    id: u64,
    start_hit: Vec3,
    start_pos: Vec3,
    start_bounds: (Vec3, Vec3),
}

pub struct Viewport {
    pub camera: Camera,
    cache: HashMap<u64, RenderMesh>,
    moving: Option<MoveDrag>,
    resizing: Option<ResizeDrag>,
    hovered_handle: Option<usize>,
    /// Grid step for moving objects, in mm. 0 turns the grid off.
    pub snap_grid: f32,
    /// Snap lines to draw this frame: (axis, coordinate).
    guides: Vec<(usize, f32)>,
    hovered: Option<u64>,
    animate_to: Option<Camera>,
}

#[derive(Default)]
pub struct ViewEvents {
    /// Some(None) means the user clicked empty space.
    pub select: Option<Option<u64>>,
    pub move_started: bool,
    pub moved: Option<(u64, Vec3)>,
    pub move_finished: bool,
    /// The user double-clicked a shape (or empty space, with None).
    pub edit: Option<Option<u64>>,
    pub resize_started: bool,
    pub resize: Option<Resize>,
    pub resize_finished: bool,
}

impl Viewport {
    pub fn new(plate: f32) -> Self {
        Self {
            camera: Camera::home(plate),
            cache: HashMap::new(),
            moving: None,
            resizing: None,
            hovered_handle: None,
            snap_grid: 1.0,
            guides: Vec::new(),
            hovered: None,
            animate_to: None,
        }
    }

    pub fn preset(&mut self, preset: ViewPreset, plate: f32) {
        let mut c = Camera::home(plate);
        match preset {
            ViewPreset::Home => {}
            ViewPreset::Top => {
                c.pitch = 89.9f32.to_radians();
                c.yaw = -90f32.to_radians();
            }
            ViewPreset::Front => {
                c.pitch = 8f32.to_radians();
                c.yaw = -90f32.to_radians();
            }
            ViewPreset::Side => {
                c.pitch = 8f32.to_radians();
                c.yaw = 0.0;
            }
        }
        self.animate_to = Some(c);
    }

    /// Point the camera at whatever is on the plate.
    pub fn frame(&mut self, doc: &Document, plate: f32) {
        let mut lo = Vec3::splat(f32::MAX);
        let mut hi = Vec3::splat(f32::MIN);
        for o in doc.objects.iter().filter(|o| o.visible) {
            if let Some((a, b)) = o.world_mesh().bounds() {
                lo = lo.min(a);
                hi = hi.max(b);
            }
        }
        let mut c = self.camera;
        if lo.x > hi.x {
            c = Camera::home(plate);
        } else {
            c.target = (lo + hi) / 2.0;
            let radius = (hi - lo).length() / 2.0;
            c.distance = (radius / (c.fov / 2.0).sin()).max(40.0) * 1.15;
        }
        self.animate_to = Some(c);
    }

    fn step_animation(&mut self, ui: &Ui) {
        let Some(goal) = self.animate_to else { return };
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let k = 1.0 - (-dt * 12.0).exp();
        let c = &mut self.camera;
        c.target = c.target.lerp(goal.target, k);
        c.distance += (goal.distance - c.distance) * k;
        c.pitch += (goal.pitch - c.pitch) * k;
        let mut dy = goal.yaw - c.yaw;
        while dy > std::f32::consts::PI {
            dy -= std::f32::consts::TAU;
        }
        while dy < -std::f32::consts::PI {
            dy += std::f32::consts::TAU;
        }
        c.yaw += dy * k;
        if (c.target - goal.target).length() < 0.05
            && (c.distance - goal.distance).abs() < 0.05
            && (c.pitch - goal.pitch).abs() < 0.001
            && dy.abs() < 0.001
        {
            *c = goal;
            self.animate_to = None;
        }
        ui.ctx().request_repaint();
    }

    fn sync_cache(&mut self, doc: &Document) {
        self.cache.retain(|id, _| doc.get(*id).is_some());
        let holes: Vec<Object> = doc.holes().into_iter().cloned().collect();
        for obj in &doc.objects {
            let stale = self
                .cache
                .get(&obj.id)
                .map(|r| r.source != *obj || (!obj.hole && r.holes != holes))
                .unwrap_or(true);
            if stale {
                let h = if obj.hole { Vec::new() } else { holes.clone() };
                self.cache.insert(obj.id, build_render_mesh(obj, doc, h));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        doc: &Document,
        selected: Option<u64>,
        resize_target: Option<u64>,
        plate: (f32, f32, f32),
        p: &Palette,
    ) -> ViewEvents {
        let mut events = ViewEvents::default();
        self.step_animation(ui);
        self.sync_cache(doc);

        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let aspect = rect.width() / rect.height().max(1.0);
        let view_proj = self.camera.proj(aspect) * self.camera.view();
        let inv = view_proj.inverse();

        let ray_at = |pos: Pos2| -> (Vec3, Vec3) {
            let nx = (pos.x - rect.center().x) / (rect.width() / 2.0);
            let ny = -(pos.y - rect.center().y) / (rect.height() / 2.0);
            let a = inv * Vec4::new(nx, ny, 0.0, 1.0);
            let b = inv * Vec4::new(nx, ny, 1.0, 1.0);
            let a = a.truncate() / a.w;
            let b = b.truncate() / b.w;
            (a, (b - a).normalize())
        };

        // ---- input
        let pointer = response.hover_pos();
        let handles = resize_target.map(|id| self.handles(doc, id)).unwrap_or_default();
        let handle_at = |pos: Pos2| -> Option<usize> {
            handles
                .iter()
                .enumerate()
                .filter_map(|(i, h)| project_point(&view_proj, rect, h.world).map(|(sp, _)| (i, sp.distance(pos))))
                .filter(|(_, d)| *d < 14.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i)
        };
        self.hovered_handle = if self.resizing.is_some() { self.hovered_handle } else { pointer.and_then(handle_at) };
        self.hovered = None;
        if let (Some(pos), None, None) = (pointer, &self.moving, self.hovered_handle) {
            let (o, d) = ray_at(pos);
            self.hovered = self.pick(doc, o, d).map(|(id, _)| id);
        }

        let shift = ui.input(|i| i.modifiers.shift);
        // Handles win over the shape underneath them.
        if response.drag_started_by(egui::PointerButton::Primary) {
            if let (Some(pos), Some(id)) = (response.interact_pointer_pos(), resize_target) {
                if let Some(i) = handle_at(pos) {
                    let h = handles[i];
                    let (o, d) = ray_at(pos);
                    self.resizing = Some(ResizeDrag { id, handle: h, start_t: closest_on_axis(h.world, h.dir, o, d) });
                    self.hovered_handle = Some(i);
                    events.resize_started = true;
                }
            }
        }
        if let Some(drag) = &self.resizing {
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(pos) = response.interact_pointer_pos() {
                    let (o, d) = ray_at(pos);
                    let t = closest_on_axis(drag.handle.world, drag.handle.dir, o, d);
                    let h = drag.handle;
                    events.resize = Some(Resize {
                        id: drag.id,
                        axis: h.axis,
                        world_delta: ((t - drag.start_t) * 2.0).round() / 2.0,
                        dir: h.dir,
                        scale: h.scale,
                        extent: h.extent,
                    });
                }
            }
            if response.drag_stopped() {
                self.resizing = None;
                events.resize_finished = true;
            }
        } else if response.drag_started_by(egui::PointerButton::Primary) && !shift {
            if let Some(pos) = response.interact_pointer_pos() {
                let (o, d) = ray_at(pos);
                if let Some((id, hit)) = self.pick(doc, o, d) {
                    if let Some(obj) = doc.get(id) {
                        let plane_z = hit.z;
                        if let Some(start_hit) = ray_plane(o, d, plane_z) {
                            let start_bounds = self.cache.get(&id).map(|r| r.bounds).unwrap_or_default();
                            self.moving = Some(MoveDrag {
                                id,
                                start_hit,
                                start_pos: obj.transform.position,
                                start_bounds,
                            });
                            events.select = Some(Some(id));
                            events.move_started = true;
                        }
                    }
                }
            }
        }

        if self.resizing.is_some() || events.resize_finished {
            // Resizing owns the drag.
        } else if let Some(drag) = &self.moving {
            if response.dragged_by(egui::PointerButton::Primary) {
                if let Some(pos) = response.interact_pointer_pos() {
                    let (o, d) = ray_at(pos);
                    if let Some(hit) = ray_plane(o, d, drag.start_hit.z) {
                        let delta = hit - drag.start_hit;
                        let free = ui.input(|i| i.modifiers.alt);
                        let grid = if free { 0.0 } else { self.snap_grid };
                        let snap = |v: f32| if grid > 0.0 { (v / grid).round() * grid } else { v };
                        let mut np = drag.start_pos + Vec3::new(delta.x, delta.y, 0.0);
                        np.x = snap(np.x);
                        np.y = snap(np.y);
                        self.guides.clear();
                        if !free {
                            // Snap edges and centres to other objects and the plate.
                            let mm_per_px = self.camera.distance * (self.camera.fov / 2.0).tan() * 2.0 / rect.height();
                            let tol = (8.0 * mm_per_px).clamp(0.5, 6.0);
                            let shift = np - drag.start_pos;
                            let (lo, hi) = (drag.start_bounds.0 + shift, drag.start_bounds.1 + shift);
                            let others: Vec<(Vec3, Vec3)> = doc
                                .objects
                                .iter()
                                .filter(|o| o.visible && o.id != drag.id)
                                .filter_map(|o| self.cache.get(&o.id).map(|r| r.bounds))
                                .collect();
                            for axis in 0..2 {
                                let mine = [lo[axis], hi[axis], (lo[axis] + hi[axis]) / 2.0];
                                let half = if axis == 0 { plate.0 } else { plate.1 } / 2.0;
                                let mut targets = vec![-half, half, 0.0];
                                for (ol, oh) in &others {
                                    targets.extend([ol[axis], oh[axis], (ol[axis] + oh[axis]) / 2.0]);
                                }
                                let best = mine
                                    .iter()
                                    .flat_map(|m| targets.iter().map(move |t| (t - m, *t)))
                                    .filter(|(off, _)| off.abs() <= tol)
                                    .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
                                if let Some((off, at)) = best {
                                    np[axis] += off;
                                    self.guides.push((axis, at));
                                }
                            }
                        }
                        events.moved = Some((drag.id, np));
                    }
                }
            }
            if response.drag_stopped() {
                self.moving = None;
                events.move_finished = true;
            }
        } else {
            let delta = response.drag_delta();
            let pan = response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle)
                || (response.dragged_by(egui::PointerButton::Primary) && shift);
            if pan {
                self.animate_to = None;
                let c = &mut self.camera;
                let fwd = (c.target - c.eye()).normalize();
                let right = fwd.cross(Vec3::Z).normalize_or_zero();
                let up = right.cross(fwd);
                let scale = c.distance * (c.fov / 2.0).tan() * 2.0 / rect.height();
                c.target += (-right * delta.x + up * delta.y) * scale;
            } else if response.dragged_by(egui::PointerButton::Primary) {
                self.animate_to = None;
                let c = &mut self.camera;
                c.yaw -= delta.x * 0.008;
                c.pitch = (c.pitch + delta.y * 0.008).clamp(-1.45, 1.5705);
            }
        }

        if response.hovered() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll != 0.0 || zoom != 1.0 {
                self.animate_to = None;
                let c = &mut self.camera;
                c.distance = (c.distance * (-scroll * 0.0015).exp() / zoom).clamp(15.0, 4000.0);
            }
        }

        if response.double_clicked() {
            let picked = pointer.and_then(|pos| {
                let (o, d) = ray_at(pos);
                self.pick(doc, o, d).map(|(id, _)| id)
            });
            events.edit = Some(picked);
        } else if response.clicked() && self.hovered_handle.is_none() {
            let picked = pointer.and_then(|pos| {
                let (o, d) = ray_at(pos);
                self.pick(doc, o, d).map(|(id, _)| id)
            });
            events.select = Some(picked);
        }

        if self.hovered_handle.is_some() || self.resizing.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        } else if self.hovered.is_some() && self.moving.is_none() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if self.moving.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }

        // ---- draw
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, p.viewport);

        let project = |v: Vec3| -> Option<(Pos2, f32)> {
            let c = view_proj * v.extend(1.0);
            if c.w <= 1.0 {
                return None;
            }
            let n = c.truncate() / c.w;
            Some((
                pos2(
                    rect.center().x + n.x * rect.width() / 2.0,
                    rect.center().y - n.y * rect.height() / 2.0,
                ),
                c.w,
            ))
        };

        self.draw_plate(&painter, &project, plate, p);

        let eye = self.camera.eye();
        let to_eye = (eye - self.camera.target).normalize();
        let key = (to_eye + Vec3::new(0.0, 0.0, 0.8) + to_eye.cross(Vec3::Z) * 0.4).normalize();
        let fill = Vec3::Z;

        struct Tri {
            pts: [Pos2; 3],
            colors: [Color32; 3],
            depth: f32,
        }
        let mut tris: Vec<Tri> = Vec::new();
        for obj in doc.objects.iter().filter(|o| o.visible) {
            let Some(rm) = self.cache.get(&obj.id) else { continue };
            let mut base = Color32::from_rgb(obj.color[0], obj.color[1], obj.color[2]);
            // Holes are see-through ghosts so the cut stays visible.
            let ghost = obj.hole.then(|| if Some(obj.id) == selected { 0.45 } else { 0.28 });
            if obj.hole {
                base = if Some(obj.id) == selected { p.accent } else { theme::hex(0x9AA3AF) };
            }
            if Some(obj.id) == selected && !obj.hole {
                base = theme::mix(base, p.accent, 0.18);
            } else if Some(obj.id) == self.hovered {
                base = theme::lighten(base, 0.06);
            }
            for (ti, t) in rm.mesh.triangles.iter().enumerate() {
                let w = rm.mesh.tri_points(t);
                let face_n = (w[1] - w[0]).cross(w[2] - w[0]);
                // Back faces point away from the camera and are hidden anyway.
                if face_n.dot(eye - w[0]) <= 0.0 {
                    continue;
                }
                let (Some(a), Some(b), Some(c)) = (project(w[0]), project(w[1]), project(w[2])) else {
                    continue;
                };
                let mut colors = rm.normals[ti].map(|n| shade(base, n, key, fill, to_eye));
                if let Some(a) = ghost {
                    colors = colors.map(|c| theme::with_alpha(c, a));
                }
                tris.push(Tri { pts: [a.0, b.0, c.0], colors, depth: a.1 + b.1 + c.1 });
            }
        }
        tris.sort_by(|a, b| b.depth.total_cmp(&a.depth));

        // egui meshes are limited to u32 indices; split into chunks to keep
        // each one a reasonable size for the tessellator.
        for chunk in tris.chunks(20_000) {
            let mut mesh = epaint::Mesh::default();
            for t in chunk {
                let base = mesh.vertices.len() as u32;
                for k in 0..3 {
                    mesh.vertices.push(epaint::Vertex {
                        pos: t.pts[k],
                        uv: epaint::WHITE_UV,
                        color: t.colors[k],
                    });
                }
                mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
            }
            painter.add(Shape::mesh(mesh));
        }

        if self.moving.is_none() {
            self.guides.clear();
        }
        for &(axis, at) in &self.guides {
            let (hx, hy) = (plate.0 / 2.0 + 10.0, plate.1 / 2.0 + 10.0);
            let (a, b) = if axis == 0 {
                (Vec3::new(at, -hy, 0.05), Vec3::new(at, hy, 0.05))
            } else {
                (Vec3::new(-hx, at, 0.05), Vec3::new(hx, at, 0.05))
            };
            if let (Some((a, _)), Some((b, _))) = (project(a), project(b)) {
                painter.line_segment([a, b], Stroke::new(1.5_f32, theme::with_alpha(p.accent, 0.8)));
            }
        }

        if let Some(rm) = selected.and_then(|id| self.cache.get(&id)) {
            self.draw_selection(&painter, &project, rm.bounds, p);
        }

        for (i, h) in handles.iter().enumerate() {
            let Some((at, _)) = project_point(&view_proj, rect, h.world) else { continue };
            let active = self.hovered_handle == Some(i);
            // A short guide line shows which way the handle moves.
            if let (Some((a, _)), Some((b, _))) = (
                project_point(&view_proj, rect, h.world - h.dir * 6.0),
                project_point(&view_proj, rect, h.world + h.dir * 6.0),
            ) {
                painter.line_segment([a, b], Stroke::new(2.0_f32, theme::with_alpha(p.accent, 0.6)));
            }
            let r = if active { 9.0 } else { 7.0 };
            painter.circle_filled(at + egui::vec2(0.0, 2.0), r, p.accent_lip);
            painter.circle_filled(at, r, p.accent);
            painter.circle_stroke(at, r, Stroke::new(2.0_f32, Color32::WHITE));
        }

        self.draw_axes(&painter, rect, p);
        events
    }

    fn handles(&self, doc: &Document, id: u64) -> Vec<Handle> {
        let (Some(obj), Some(rm)) = (doc.get(id), self.cache.get(&id)) else { return Vec::new() };
        let m = obj.transform.matrix();
        let (lo, hi) = rm.local_bounds;
        let c = (lo + hi) / 2.0;
        let spots = [
            (0, Vec3::new(hi.x, c.y, c.z), Vec3::X),
            (1, Vec3::new(c.x, hi.y, c.z), Vec3::Y),
            (2, Vec3::new(c.x, c.y, hi.z), Vec3::Z),
        ];
        spots
            .into_iter()
            .map(|(axis, local, dir)| {
                let world_dir = m.transform_vector3(dir);
                Handle {
                    axis,
                    world: m.transform_point3(local),
                    dir: world_dir.normalize_or_zero(),
                    scale: world_dir.length().max(1e-4),
                    extent: (hi - lo)[axis],
                }
            })
            .collect()
    }

    fn pick(&self, doc: &Document, origin: Vec3, dir: Vec3) -> Option<(u64, Vec3)> {
        let mut best: Option<(u64, f32)> = None;
        for obj in doc.objects.iter().filter(|o| o.visible) {
            let Some(rm) = self.cache.get(&obj.id) else { continue };
            if !ray_box(origin, dir, rm.bounds.0, rm.bounds.1) {
                continue;
            }
            for t in &rm.mesh.triangles {
                if let Some(d) = ray_triangle(origin, dir, rm.mesh.tri_points(t)) {
                    if best.map(|(_, bd)| d < bd).unwrap_or(true) {
                        best = Some((obj.id, d));
                    }
                }
            }
        }
        best.map(|(id, d)| (id, origin + dir * d))
    }

    fn draw_plate(
        &self,
        painter: &egui::Painter,
        project: &dyn Fn(Vec3) -> Option<(Pos2, f32)>,
        plate: (f32, f32, f32),
        p: &Palette,
    ) {
        let (w, d, _h) = plate;
        let (hx, hy) = (w / 2.0, d / 2.0);
        let r = 6.0;
        let mut outline = Vec::new();
        let corners = [(hx - r, hy - r, 0.0), (-hx + r, hy - r, 90.0), (-hx + r, -hy + r, 180.0), (hx - r, -hy + r, 270.0)];
        for (cx, cy, start) in corners {
            for i in 0..=4 {
                let a = (start + i as f32 * 22.5f32).to_radians();
                outline.push(Vec3::new(cx + r * a.cos(), cy + r * a.sin(), 0.0));
            }
        }
        let pts: Option<Vec<Pos2>> = outline.iter().map(|v| project(*v).map(|x| x.0)).collect();
        let plate_fill = if p.dark { theme::hex(0x1A1C20) } else { theme::hex(0xDDE1E8) };
        let plate_edge = if p.dark { theme::hex(0x2E3138) } else { theme::hex(0xC4CAD4) };
        let grid_minor = if p.dark { theme::hex(0x23262B) } else { theme::hex(0xD0D5DD) };
        let grid_major = if p.dark { theme::hex(0x30343B) } else { theme::hex(0xBCC3CE) };
        if let Some(pts) = pts {
            painter.add(Shape::convex_polygon(pts.clone(), plate_fill, Stroke::new(2.0_f32, plate_edge)));
        }
        let line = |a: Vec3, b: Vec3, color: Color32, width: f32| {
            if let (Some(a), Some(b)) = (project(a), project(b)) {
                painter.line_segment([a.0, b.0], Stroke::new(width, color));
            }
        };
        let step = 10.0;
        let mut x = -(hx / step).floor() * step;
        while x <= hx {
            let major = (x / 50.0).round() * 50.0 == x;
            line(Vec3::new(x, -hy + 1.0, 0.0), Vec3::new(x, hy - 1.0, 0.0), if major { grid_major } else { grid_minor }, 1.0);
            x += step;
        }
        let mut y = -(hy / step).floor() * step;
        while y <= hy {
            let major = (y / 50.0).round() * 50.0 == y;
            line(Vec3::new(-hx + 1.0, y, 0.0), Vec3::new(hx - 1.0, y, 0.0), if major { grid_major } else { grid_minor }, 1.0);
            y += step;
        }
    }

    fn draw_selection(
        &self,
        painter: &egui::Painter,
        project: &dyn Fn(Vec3) -> Option<(Pos2, f32)>,
        (lo, hi): (Vec3, Vec3),
        p: &Palette,
    ) {
        let c = |x: bool, y: bool, z: bool| {
            Vec3::new(if x { hi.x } else { lo.x }, if y { hi.y } else { lo.y }, if z { hi.z } else { lo.z })
        };
        let stroke = Stroke::new(1.5_f32, theme::with_alpha(p.accent, 0.85));
        // Corner brackets read more clearly than a full wireframe box.
        let size = hi - lo;
        let arm = |v: f32| (v * 0.22).min(8.0);
        for x in [false, true] {
            for y in [false, true] {
                for z in [false, true] {
                    let o = c(x, y, z);
                    let dirs = [
                        Vec3::X * if x { -arm(size.x) } else { arm(size.x) },
                        Vec3::Y * if y { -arm(size.y) } else { arm(size.y) },
                        Vec3::Z * if z { -arm(size.z) } else { arm(size.z) },
                    ];
                    for d in dirs {
                        if let (Some(a), Some(b)) = (project(o), project(o + d)) {
                            painter.line_segment([a.0, b.0], stroke);
                        }
                    }
                }
            }
        }
        // Size label floating above the object.
        let top = Vec3::new((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0, hi.z);
        if let Some((pos, _)) = project(top) {
            let text = format!("{:.1} × {:.1} × {:.1} mm", size.x, size.y, size.z);
            let galley = painter.layout_no_wrap(text, theme::heavy(12.0), p.on_accent);
            let r = Rect::from_center_size(pos - egui::vec2(0.0, 34.0), galley.size() + egui::vec2(16.0, 8.0));
            painter.rect_filled(r, 255.0, p.accent);
            painter.galley(r.min + egui::vec2(8.0, 4.0), galley, p.on_accent);
        }
    }

    fn draw_axes(&self, painter: &egui::Painter, rect: Rect, p: &Palette) {
        let view = self.camera.view();
        let origin = pos2(rect.min.x + 44.0, rect.max.y - 44.0);
        let axes = [
            (Vec3::X, theme::hex(0xFF453A), "X"),
            (Vec3::Y, theme::hex(0x30D158), "Y"),
            (Vec3::Z, theme::hex(0x0A84FF), "Z"),
        ];
        painter.circle_filled(origin, 34.0, theme::with_alpha(p.card, 0.85));
        let mut order: Vec<_> = axes
            .iter()
            .map(|(v, c, l)| {
                let d = view.transform_vector3(*v);
                (d, *c, *l)
            })
            .collect();
        order.sort_by(|a, b| a.0.z.total_cmp(&b.0.z));
        for (d, color, label) in order {
            let tip = origin + egui::vec2(d.x, -d.y) * 24.0;
            painter.line_segment([origin, tip], Stroke::new(3.0_f32, color));
            painter.circle_filled(tip, 8.0, color);
            painter.text(tip, egui::Align2::CENTER_CENTER, label, theme::heavy(10.0), Color32::WHITE);
        }
    }
}

fn shade(base: Color32, n: Vec3, key: Vec3, fill: Vec3, to_eye: Vec3) -> Color32 {
    let diffuse = n.dot(key).max(0.0) * 0.55 + n.dot(fill).max(0.0) * 0.18;
    let rim = (1.0 - n.dot(to_eye).abs()).powi(3) * 0.12;
    let light = (0.36 + diffuse + rim).min(1.08);
    let f = |c: u8| ((c as f32) * light).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(base.r()), f(base.g()), f(base.b()))
}

fn ray_plane(origin: Vec3, dir: Vec3, z: f32) -> Option<Vec3> {
    if dir.z.abs() < 1e-6 {
        return None;
    }
    let t = (z - origin.z) / dir.z;
    (t > 0.0).then(|| origin + dir * t)
}

fn ray_box(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> bool {
    let inv = Vec3::ONE / d;
    let t1 = (lo - o) * inv;
    let t2 = (hi - o) * inv;
    let tmin = t1.min(t2).max_element();
    let tmax = t1.max(t2).min_element();
    tmax >= tmin.max(0.0)
}

fn ray_triangle(o: Vec3, d: Vec3, [a, b, c]: [Vec3; 3]) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-4).then_some(t)
}

fn project_point(view_proj: &Mat4, rect: Rect, v: Vec3) -> Option<(Pos2, f32)> {
    let c = *view_proj * v.extend(1.0);
    if c.w <= 1.0 {
        return None;
    }
    let n = c.truncate() / c.w;
    Some((
        pos2(rect.center().x + n.x * rect.width() / 2.0, rect.center().y - n.y * rect.height() / 2.0),
        c.w,
    ))
}

/// Position along the line `origin + t * dir` closest to the mouse ray.
fn closest_on_axis(origin: Vec3, dir: Vec3, ray_o: Vec3, ray_d: Vec3) -> f32 {
    let w = origin - ray_o;
    let b = dir.dot(ray_d);
    let denom = 1.0 - b * b;
    if denom.abs() < 1e-6 {
        return 0.0;
    }
    (b * ray_d.dot(w) - dir.dot(w)) / denom
}

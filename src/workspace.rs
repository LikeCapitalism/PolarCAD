//! The main window: shapes on the left, the 3D plate in the middle,
//! the inspector and the printer on the right.

use crate::bambu::client::{PrintOptions, UploadState};
use crate::bambu::slicer::{self, Material, Plate as SlicePlate, SliceOptions, Sliced};
use crate::bambu::{studio, ConnState, Printer, PrinterConfig, PrinterModel};
use std::sync::{Arc, Mutex};
use crate::cad::document::{Document, History, ProjectFile, COLORS};
use crate::cad::export;
use crate::cad::mesh::{self, ImportedMesh, Shape, ShapeKind};
use crate::cad::text::TextFont;
use crate::cad::viewport::Resize;
use crate::cad::viewport::{ViewPreset, Viewport};
use crate::settings::{self, Settings, ThemeMode};
use crate::ui::icons::{self, Icon};
use crate::ui::mascot::{Animator, Mood};
use crate::ui::theme::{self, Accent, Palette};
use crate::ui::widgets::{self, chunky, OptionCard};
use egui::{pos2, vec2, Align2, Color32, Context, Rect, RichText, Sense, Shape as EShape, Stroke, StrokeKind, Ui};
use glam::Vec3;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Object,
    Printer,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToastKind {
    Info,
    Error,
}

struct Toast {
    text: String,
    kind: ToastKind,
    at: f64,
}

#[derive(Clone)]
enum JobState {
    Slicing,
    Done(Sliced),
    Failed(String),
}

pub enum Request {
    RerunOnboarding,
    Connect(PrinterConfig),
    Disconnect,
}

pub struct Workspace {
    doc: Document,
    history: History,
    selected: Option<u64>,
    /// The object being resized with handles (double-click to start).
    resizing: Option<u64>,
    resize_origin: Option<crate::cad::document::Object>,
    viewport: Viewport,
    path: Option<PathBuf>,
    saved: Document,
    tab: Tab,
    toast: Option<Toast>,
    edit_session: bool,
    print_open: bool,
    print_file: Option<(String, Vec<u8>)>,
    print_opts: PrintOptions,
    slice_opts: SliceOptions,
    job: Option<Arc<Mutex<JobState>>>,
    job_send: bool,
    job_error: Option<String>,
    last_slice: Option<(Option<u32>, Option<f32>)>,
    print_more: bool,
    last_export: Option<PathBuf>,
    settings_open: bool,
    printer_form: PrinterConfig,
    window_title: String,
    font_search: String,
}

impl Workspace {
    pub fn new(settings: &Settings) -> Self {
        let plate = plate_of(settings);
        Self {
            doc: Document::default(),
            history: History::default(),
            selected: None,
            viewport: Viewport::new(plate.0),
            path: None,
            saved: Document::default(),
            tab: Tab::Object,
            toast: None,
            edit_session: false,
            resizing: None,
            resize_origin: None,
            print_open: false,
            print_file: None,
            print_opts: PrintOptions::default(),
            slice_opts: SliceOptions::default(),
            job: None,
            job_send: false,
            job_error: None,
            last_slice: None,
            print_more: false,
            last_export: None,
            settings_open: false,
            printer_form: settings.printer.clone(),
            window_title: String::new(),
            font_search: String::new(),
        }
    }

    /// A few shapes on the plate for snapshots.
    pub fn demo(&mut self, plate: (f32, f32, f32)) {
        self.add_shape(ShapeKind::Box, plate);
        if let Some(o) = self.selected.and_then(|id| self.doc.get_mut(id)) {
            o.shape = Shape::Box { size: Vec3::new(40.0, 30.0, 20.0), radius: 4.0 };
        }
        self.add_shape(ShapeKind::Cylinder, plate);
        self.add_shape(ShapeKind::Sphere, plate);
        self.add_shape(ShapeKind::Torus, plate);
        self.add_shape(ShapeKind::Cone, plate);
        // A hole through the box shows off cutting.
        self.add_shape(ShapeKind::Cylinder, plate);
        if let Some(o) = self.selected.and_then(|id| self.doc.get_mut(id)) {
            o.shape = Shape::Cylinder { radius: 7.0, height: 30.0, segments: 48 };
            o.transform.position = Vec3::new(8.0, 0.0, -5.0);
            o.hole = true;
            o.name = "Hole".into();
        }
        self.add_shape(ShapeKind::Text, plate);
        if let Some(o) = self.selected.and_then(|id| self.doc.get_mut(id)) {
            o.shape = Shape::Text { text: "PolarCAD".into(), height: 12.0, depth: 4.0, spacing: 0.5, font: TextFont::Rounded };
            o.transform.position = Vec3::new(0.0, -50.0, 0.0);
        }
        self.selected = self.doc.objects.first().map(|o| o.id);
        self.history.clear();
    }

    /// Open one of the windows (snapshots).
    pub fn demo_window(&mut self, name: &str) {
        match name {
            "print" => self.print_open = true,
            "settings" => self.settings_open = true,
            "printer" => self.tab = Tab::Printer,
            "resize" => self.resizing = self.selected,
            "hole" => {
                self.selected = self.doc.objects.first().map(|o| o.id);
                self.viewport.camera.target = Vec3::new(0.0, 0.0, 10.0);
                self.viewport.camera.distance = 130.0;
                self.viewport.camera.pitch = 0.75;
            }
            "text" => {
                self.selected = self.doc.objects.last().map(|o| o.id);
                self.resizing = self.selected;
            }
            _ => {}
        }
    }

    fn dirty(&self) -> bool {
        self.doc != self.saved
    }

    fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }

    fn toast(&mut self, ctx: &Context, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast { text: text.into(), kind, at: ctx.input(|i| i.time) });
    }

    fn change(&mut self) {
        self.history.record(&self.doc);
    }

    // ------------------------------------------------------------ actions

    fn add_shape(&mut self, kind: ShapeKind, plate: (f32, f32, f32)) {
        self.change();
        let pos = self.free_spot(plate);
        let name = self.doc.unique_name(kind.label());
        let id = self.doc.add(name, kind.default_shape(), pos);
        self.selected = Some(id);
        self.tab = Tab::Object;
    }

    /// Find an empty place near the middle of the plate for a new object.
    fn free_spot(&self, plate: (f32, f32, f32)) -> Vec3 {
        let boxes: Vec<(Vec3, Vec3)> = self.doc.objects.iter().filter_map(|o| o.world_mesh().bounds()).collect();
        let free = |c: Vec3| {
            boxes.iter().all(|(lo, hi)| {
                c.x + 14.0 < lo.x || c.x - 14.0 > hi.x || c.y + 14.0 < lo.y || c.y - 14.0 > hi.y
            })
        };
        let step = 30.0;
        for ring in 0..8i32 {
            for ix in -ring..=ring {
                for iy in -ring..=ring {
                    if ix.abs().max(iy.abs()) != ring {
                        continue;
                    }
                    let c = Vec3::new(ix as f32 * step, iy as f32 * step, 0.0);
                    if c.x.abs() < plate.0 / 2.0 - 15.0 && c.y.abs() < plate.1 / 2.0 - 15.0 && free(c) {
                        return c;
                    }
                }
            }
        }
        Vec3::ZERO
    }

    fn delete_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.change();
            self.doc.remove(id);
        }
    }

    fn duplicate_selected(&mut self) {
        if let Some(id) = self.selected {
            self.change();
            self.selected = self.doc.duplicate(id);
        }
    }

    fn undo(&mut self) {
        if self.history.undo(&mut self.doc) && self.selected.and_then(|id| self.doc.get(id)).is_none() {
            self.selected = None;
        }
    }

    fn redo(&mut self) {
        if self.history.redo(&mut self.doc) && self.selected.and_then(|id| self.doc.get(id)).is_none() {
            self.selected = None;
        }
    }

    pub fn new_project(&mut self) {
        self.doc = Document::default();
        self.saved = Document::default();
        self.history.clear();
        self.selected = None;
        self.path = None;
    }

    pub fn open_dialog(&mut self, ctx: &Context, settings: &mut Settings) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PolarCAD project", &["polarcad"])
            .pick_file()
        else {
            return;
        };
        self.open_path(ctx, path, settings);
    }

    pub fn open_path(&mut self, ctx: &Context, path: PathBuf, settings: &mut Settings) {
        let loaded = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|b| serde_json::from_slice::<ProjectFile>(&b).map_err(|e| e.to_string()));
        match loaded {
            Ok(file) => {
                self.doc = file.document;
                self.saved = self.doc.clone();
                self.history.clear();
                self.selected = None;
                self.path = Some(path.clone());
                settings.last_project = Some(path);
                settings.save();
                self.viewport.frame(&self.doc, plate_of(settings).0);
            }
            Err(e) => self.toast(ctx, format!("Could not open the project: {e}"), ToastKind::Error),
        }
    }

    fn save(&mut self, ctx: &Context, settings: &mut Settings, save_as: bool) {
        let path = match (&self.path, save_as) {
            (Some(p), false) => p.clone(),
            _ => {
                let Some(p) = rfd::FileDialog::new()
                    .add_filter("PolarCAD project", &["polarcad"])
                    .set_file_name(format!("{}.polarcad", self.title()))
                    .save_file()
                else {
                    return;
                };
                p
            }
        };
        let json = serde_json::to_vec_pretty(&ProjectFile::new(self.doc.clone())).map_err(|e| e.to_string());
        match json.and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.saved = self.doc.clone();
                self.path = Some(path.clone());
                settings.last_project = Some(path);
                settings.save();
                self.toast(ctx, "Saved", ToastKind::Info);
            }
            Err(e) => self.toast(ctx, format!("Could not save: {e}"), ToastKind::Error),
        }
    }

    fn import_stl(&mut self, ctx: &Context, plate: (f32, f32, f32)) {
        let Some(path) = rfd::FileDialog::new().add_filter("STL mesh", &["stl", "STL"]).pick_file() else {
            return;
        };
        let parsed = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| mesh::parse_stl(&b));
        match parsed {
            Ok(m) => {
                // Centre the mesh on its footprint and put it on the plate.
                let (lo, hi) = m.bounds().unwrap_or_default();
                let offset = Vec3::new(-(lo.x + hi.x) / 2.0, -(lo.y + hi.y) / 2.0, -lo.z);
                let shape = Shape::Imported {
                    mesh: ImportedMesh {
                        positions: m.positions.iter().map(|p| (*p + offset).to_array()).collect(),
                        triangles: m.triangles.clone(),
                    },
                };
                self.change();
                let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("Mesh".into());
                let name = self.doc.unique_name(&name);
                let pos = self.free_spot(plate);
                let id = self.doc.add(name, shape, pos);
                self.selected = Some(id);
                self.toast(ctx, format!("Imported {} triangles", m.triangles.len()), ToastKind::Info);
            }
            Err(e) => self.toast(ctx, format!("Could not import: {e}"), ToastKind::Error),
        }
    }

    fn export(&mut self, ctx: &Context, plate: (f32, f32, f32), three_mf: bool) {
        let ext = if three_mf { "3mf" } else { "stl" };
        let Some(path) = rfd::FileDialog::new()
            .add_filter(if three_mf { "3MF" } else { "STL" }, &[ext])
            .set_file_name(format!("{}.{ext}", self.title()))
            .save_file()
        else {
            return;
        };
        let bytes = if three_mf {
            export::write_3mf(&self.doc, Vec3::new(plate.0 / 2.0, plate.1 / 2.0, 0.0))
        } else {
            export::write_stl_doc(&self.doc)
        };
        match bytes.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
            Ok(()) => self.toast(ctx, format!("Exported {}", path.file_name().unwrap_or_default().to_string_lossy()), ToastKind::Info),
            Err(e) => self.toast(ctx, format!("Export failed: {e}"), ToastKind::Error),
        }
    }

    /// Write the plate to the export folder so Bambu Studio can open it.
    fn export_for_studio(&mut self, plate: (f32, f32, f32)) -> Result<PathBuf, String> {
        let bytes = export::write_3mf(&self.doc, Vec3::new(plate.0 / 2.0, plate.1 / 2.0, 0.0))?;
        let name: String = self
            .title()
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let path = settings::export_dir().join(format!("{name}.3mf"));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        self.last_export = Some(path.clone());
        Ok(path)
    }

    // ------------------------------------------------------------ frame

    pub fn show(
        &mut self,
        ctx: &Context,
        settings: &mut Settings,
        printer: Option<&Printer>,
        p: &Palette,
        nuk: &Animator,
    ) -> Option<Request> {
        let plate = plate_of(settings);
        let mut request = None;
        self.shortcuts(ctx, settings, plate);

        let title = format!("{}{} — PolarCAD", self.title(), if self.dirty() { " •" } else { "" });
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }

        egui::TopBottomPanel::top("toolbar")
            .exact_height(64.0)
            .frame(egui::Frame::new().fill(p.background).inner_margin(egui::Margin::symmetric(14, 8)))
            .show(ctx, |ui| self.toolbar(ui, settings, printer, p, nuk, plate));

        egui::SidePanel::left("shapes")
            .exact_width(244.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.background).inner_margin(egui::Margin::symmetric(14, 12)))
            .show(ctx, |ui| self.left_panel(ui, p, plate));

        egui::SidePanel::right("inspector")
            .exact_width(304.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(p.background).inner_margin(egui::Margin::symmetric(14, 12)))
            .show(ctx, |ui| {
                if let Some(r) = self.right_panel(ui, settings, printer, p, nuk) {
                    request = Some(r);
                }
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.viewport))
            .show(ctx, |ui| self.center(ui, settings, p, nuk, plate));

        self.poll_job(ctx, printer);
        if self.print_open {
            self.print_window(ctx, settings, printer, p, plate);
        }
        if self.settings_open {
            if let Some(r) = self.settings_window(ctx, settings, printer, p) {
                request = Some(r);
            }
        }
        self.draw_toast(ctx, p);

        // Lines between panels, like Prism's 2px card borders.
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("dividers")));
        let s = Stroke::new(2.0_f32, p.card_border);
        painter.line_segment([pos2(screen.min.x, 64.0), pos2(screen.max.x, 64.0)], s);
        painter.line_segment([pos2(244.0 + 1.0, 64.0), pos2(244.0 + 1.0, screen.max.y)], s);
        painter.line_segment([pos2(screen.max.x - 305.0, 64.0), pos2(screen.max.x - 305.0, screen.max.y)], s);

        request
    }

    fn shortcuts(&mut self, ctx: &Context, settings: &mut Settings, plate: (f32, f32, f32)) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let typing = ctx.memory(|m| m.focused().is_some());
        let cmd = Modifiers::COMMAND;
        let shift_cmd = Modifiers::COMMAND | Modifiers::SHIFT;
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if pressed(shift_cmd, Key::Z) {
            self.redo();
        }
        if pressed(cmd, Key::Z) {
            self.undo();
        }
        if pressed(cmd, Key::Y) {
            self.redo();
        }
        if pressed(cmd, Key::S) {
            self.save(ctx, settings, false);
        }
        if pressed(shift_cmd, Key::S) {
            self.save(ctx, settings, true);
        }
        if pressed(cmd, Key::O) {
            self.open_dialog(ctx, settings);
        }
        if pressed(cmd, Key::D) {
            self.duplicate_selected();
        }
        if pressed(cmd, Key::P) {
            self.print_open = true;
        }
        if typing {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace)) {
            self.delete_selected();
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.resizing.is_some() {
                self.resizing = None;
            } else {
                self.selected = None;
            }
        }
        if ctx.input(|i| i.key_pressed(Key::F)) {
            self.viewport.frame(&self.doc, plate.0);
        }
        // Arrow keys nudge the selection by 1 mm (10 mm with Shift).
        if let Some(id) = self.selected {
            let (step, d) = ctx.input(|i| {
                let step = if i.modifiers.shift { 10.0 } else { 1.0 };
                let mut d = Vec3::ZERO;
                if i.key_pressed(Key::ArrowLeft) { d.x -= 1.0; }
                if i.key_pressed(Key::ArrowRight) { d.x += 1.0; }
                if i.key_pressed(Key::ArrowUp) { d.y += 1.0; }
                if i.key_pressed(Key::ArrowDown) { d.y -= 1.0; }
                (step, d)
            });
            if d != Vec3::ZERO {
                self.change();
                if let Some(o) = self.doc.get_mut(id) {
                    o.transform.position += d * step;
                }
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui, settings: &mut Settings, printer: Option<&Printer>, p: &Palette, nuk: &Animator, plate: (f32, f32, f32)) {
        ui.horizontal_centered(|ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
            let mood = match printer.map(|pr| pr.status()) {
                Some(s) if s.gcode_state == "FAILED" => Mood::Sad,
                Some(s) if s.gcode_state == "FINISH" => Mood::Love,
                Some(s) if s.is_printing() => Mood::Excited,
                _ if resp.hovered() => Mood::Wink,
                _ => Mood::Happy,
            };
            nuk.paint(ui, r, mood, p.accent);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("PolarCAD").font(theme::heavy(19.0)).color(p.label));
                let sub = format!("{}{}", self.title(), if self.dirty() { " · edited" } else { "" });
                ui.label(RichText::new(sub).font(theme::regular(13.0)).color(p.secondary_label));
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chunky("").icon(Icon::Gear).small().outline().width(42.0).show(ui, p).on_hover_text("Settings").clicked() {
                    self.settings_open = !self.settings_open;
                    self.printer_form = settings.printer.clone();
                }
                ui.add_space(4.0);
                let has = !self.doc.objects.is_empty();
                if chunky("Print").icon(Icon::Printer).small().width(110.0).enabled(has).show(ui, p).on_hover_text("Send the plate to your Bambu Lab printer (⌘P)").clicked() {
                    self.print_open = true;
                }
                ui.add_space(4.0);
                let export_btn = chunky("Export").small().outline().width(92.0).enabled(has).show(ui, p);
                let export_id = ui.make_persistent_id("export-menu");
                if export_btn.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(export_id));
                }
                egui::popup::popup_below_widget(ui, export_id, &export_btn, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(170.0);
                    if ui.button("3MF (for slicers)").clicked() {
                        self.export(ui.ctx(), plate, true);
                    }
                    if ui.button("STL").clicked() {
                        self.export(ui.ctx(), plate, false);
                    }
                });
                ui.add_space(4.0);
                let file_btn = chunky("File").small().outline().width(72.0).show(ui, p);
                let file_id = ui.make_persistent_id("file-menu");
                if file_btn.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(file_id));
                }
                egui::popup::popup_below_widget(ui, file_id, &file_btn, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                    ui.set_min_width(190.0);
                    if ui.button("New project").clicked() {
                        self.change();
                        self.new_project();
                    }
                    if ui.button("Open…   ⌘O").clicked() {
                        self.open_dialog(ui.ctx(), settings);
                    }
                    if ui.button("Save   ⌘S").clicked() {
                        self.save(ui.ctx(), settings, false);
                    }
                    if ui.button("Save as…   ⇧⌘S").clicked() {
                        self.save(ui.ctx(), settings, true);
                    }
                    ui.separator();
                    if ui.button("Import STL…").clicked() {
                        self.import_stl(ui.ctx(), plate);
                    }
                });
                ui.add_space(10.0);
                if chunky("").icon(Icon::Redo).small().outline().width(42.0).enabled(self.history.can_redo()).show(ui, p).on_hover_text("Redo (⇧⌘Z)").clicked() {
                    self.redo();
                }
                ui.add_space(4.0);
                if chunky("").icon(Icon::Undo).small().outline().width(42.0).enabled(self.history.can_undo()).show(ui, p).on_hover_text("Undo (⌘Z)").clicked() {
                    self.undo();
                }
            });
        });
    }

    fn left_panel(&mut self, ui: &mut Ui, p: &Palette, plate: (f32, f32, f32)) {
        section(ui, p, "ADD A SHAPE");
        let w = (ui.available_width() - 8.0) / 2.0;
        for row in ShapeKind::ALL.chunks(2) {
            ui.horizontal(|ui| {
                for kind in row {
                    if shape_tile(ui, p, *kind, w).clicked() {
                        self.add_shape(*kind, plate);
                    }
                }
            });
            ui.add_space(2.0);
        }
        ui.add_space(10.0);
        section(ui, p, "ON THE PLATE");
        if self.doc.objects.is_empty() {
            ui.label(RichText::new("Nothing here yet.").font(theme::regular(14.0)).color(p.secondary_label));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut toggle = None;
            for obj in &self.doc.objects {
                let selected = self.selected == Some(obj.id);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
                let painter = ui.painter();
                if selected {
                    painter.rect_filled(rect, 10.0, p.soft_accent());
                    painter.rect_stroke(rect, 10.0, Stroke::new(1.5_f32, p.accent), StrokeKind::Inside);
                } else if resp.hovered() {
                    painter.rect_filled(rect, 10.0, p.secondary_background);
                }
                let c = Color32::from_rgb(obj.color[0], obj.color[1], obj.color[2]);
                let sw = Rect::from_center_size(pos2(rect.min.x + 18.0, rect.center().y), vec2(16.0, 16.0));
                if obj.hole {
                    // Holes get a hollow, striped swatch.
                    painter.rect_stroke(sw, 5.0, Stroke::new(1.5_f32, p.grey), StrokeKind::Inside);
                    for k in [-4.0f32, 0.0, 4.0] {
                        painter.line_segment(
                            [pos2(sw.min.x + 4.0 + k, sw.max.y - 3.0), pos2(sw.min.x + 12.0 + k, sw.min.y + 3.0)].map(|q| pos2(q.x.clamp(sw.min.x + 2.0, sw.max.x - 2.0), q.y)),
                            Stroke::new(1.5_f32, p.grey),
                        );
                    }
                } else {
                    painter.rect_filled(sw, 5.0, c);
                    painter.rect_stroke(sw, 5.0, Stroke::new(1.0_f32, p.card_border), StrokeKind::Inside);
                }
                let alpha = if obj.visible { 1.0 } else { 0.4 };
                painter.text(
                    pos2(rect.min.x + 36.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    &obj.name,
                    theme::bold(14.0),
                    theme::with_alpha(if selected { p.accent } else { p.label }, alpha),
                );
                let eye = Rect::from_center_size(pos2(rect.max.x - 18.0, rect.center().y), vec2(26.0, 26.0));
                let eye_resp = ui.interact(eye, ui.id().with(("eye", obj.id)), Sense::click());
                let eye_col = if eye_resp.hovered() { p.label } else { p.grey };
                icons::paint(ui.painter(), eye.shrink(4.0), if obj.visible { Icon::Eye } else { Icon::EyeOff }, eye_col);
                if eye_resp.on_hover_text(if obj.visible { "Hide" } else { "Show" }).clicked() {
                    toggle = Some(obj.id);
                } else if resp.double_clicked() {
                    self.selected = Some(obj.id);
                    self.resizing = Some(obj.id);
                    self.tab = Tab::Object;
                } else if resp.clicked() {
                    self.selected = Some(obj.id);
                    self.tab = Tab::Object;
                }
            }
            if let Some(id) = toggle {
                self.change();
                if let Some(o) = self.doc.get_mut(id) {
                    o.visible = !o.visible;
                }
            }
        });
    }

    fn center(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette, nuk: &Animator, plate: (f32, f32, f32)) {
        let rect = ui.max_rect();
        self.viewport.snap_grid = settings.snap_grid;
        if self.resizing.is_some() && self.resizing != self.selected {
            self.resizing = None;
        }
        let ev = self.viewport.show(ui, rect, &self.doc, self.selected, self.resizing, plate, p);
        if let Some(sel) = ev.select {
            self.selected = sel;
            if sel.is_some() {
                self.tab = Tab::Object;
            }
        }
        if let Some(edit) = ev.edit {
            self.selected = edit;
            self.resizing = edit;
            self.tab = Tab::Object;
        }
        if ev.resize_started {
            self.change();
            self.resize_origin = self.resizing.and_then(|id| self.doc.get(id).cloned());
        }
        if let (Some(r), Some(orig)) = (ev.resize, &self.resize_origin) {
            if orig.id == r.id {
                let resized = apply_resize(orig, &r);
                if let Some(o) = self.doc.get_mut(r.id) {
                    *o = resized;
                }
            }
        }
        if ev.resize_finished {
            self.resize_origin = None;
        }

        // Resize mode banner.
        if self.resizing.is_some() {
            let text = "Resize mode · drag the dots · Esc when done";
            let galley = ui.painter().layout_no_wrap(text.into(), theme::heavy(13.0), p.on_accent);
            let r = Rect::from_min_size(pos2(rect.min.x + 12.0, rect.min.y + 12.0), galley.size() + vec2(24.0, 14.0));
            ui.painter().rect_filled(r.translate(vec2(0.0, 2.0)), 255.0, p.accent_lip);
            ui.painter().rect_filled(r, 255.0, p.accent);
            ui.painter().galley(r.min + vec2(12.0, 7.0), galley, p.on_accent);
        }
        if ev.move_started {
            self.change();
        }
        if let Some((id, pos)) = ev.moved {
            if let Some(o) = self.doc.get_mut(id) {
                o.transform.position.x = pos.x;
                o.transform.position.y = pos.y;
            }
        }

        // View buttons in the top-right corner.
        let mut x = rect.max.x - 12.0;
        for (label, preset) in [("Side", ViewPreset::Side), ("Front", ViewPreset::Front), ("Top", ViewPreset::Top), ("Home", ViewPreset::Home)] {
            let galley = ui.painter().layout_no_wrap(label.into(), theme::heavy(13.0), p.label);
            let w = galley.size().x + 22.0;
            let r = Rect::from_min_size(pos2(x - w, rect.min.y + 12.0), vec2(w, 30.0));
            let resp = ui.interact(r, ui.id().with(("view", label)), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(r.translate(vec2(0.0, 2.0)), 10.0, p.card_lip);
            painter.rect_filled(r, 10.0, if resp.hovered() { p.secondary_background } else { p.card });
            painter.rect_stroke(r, 10.0, Stroke::new(1.5_f32, p.card_border), StrokeKind::Inside);
            painter.galley(r.min + vec2(11.0, 15.0 - galley.size().y / 2.0), galley, p.label);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.viewport.preset(preset, plate.0);
            }
            x -= w + 6.0;
        }

        // Snap setting, left of the view buttons.
        {
            let label = if settings.snap_grid > 0.0 { format!("Snap {} mm", fmt_mm(settings.snap_grid)) } else { "Snap off".to_owned() };
            let galley = ui.painter().layout_no_wrap(label, theme::heavy(13.0), p.accent);
            let w = galley.size().x + 22.0;
            let r = Rect::from_min_size(pos2(x - w - 4.0, rect.min.y + 12.0), vec2(w, 30.0));
            let resp = ui.interact(r, ui.id().with("snap-chip"), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(r.translate(vec2(0.0, 2.0)), 10.0, p.card_lip);
            painter.rect_filled(r, 10.0, if resp.hovered() { p.secondary_background } else { p.card });
            painter.rect_stroke(r, 10.0, Stroke::new(1.5_f32, p.card_border), StrokeKind::Inside);
            painter.galley(r.min + vec2(11.0, 15.0 - galley.size().y / 2.0), galley, p.accent);
            let resp = resp.on_hover_text("Objects snap to this grid and to the edges and centres of other objects. Hold Option to move freely.");
            let id = ui.make_persistent_id("snap-menu");
            if resp.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id));
            }
            egui::popup::popup_below_widget(ui, id, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(120.0);
                for step in [0.0f32, 0.1, 0.5, 1.0, 2.0, 5.0, 10.0] {
                    let label = if step > 0.0 { format!("{} mm", fmt_mm(step)) } else { "Off".to_owned() };
                    if ui.selectable_label(settings.snap_grid == step, label).clicked() {
                        settings.snap_grid = step;
                        settings.save();
                    }
                }
            });
        }

        // Plate name bottom-right.
        let model = settings.printer.model.map(|m| format!("Bambu Lab {}", m.name())).unwrap_or_else(|| "Build plate".into());
        let info = format!("{model} · {:.0} × {:.0} mm", plate.0, plate.1);
        ui.painter().text(
            pos2(rect.max.x - 14.0, rect.max.y - 14.0),
            Align2::RIGHT_BOTTOM,
            info,
            theme::bold(13.0),
            p.secondary_label,
        );
        ui.painter().text(
            pos2(rect.min.x + 90.0, rect.max.y - 14.0),
            Align2::LEFT_BOTTOM,
            "Drag to orbit · Shift or right-drag to pan · Scroll to zoom · F to frame",
            theme::regular(12.0),
            p.secondary_label,
        );

        // Nuk helps out when the plate is empty.
        if self.doc.objects.is_empty() {
            let w = 380.0f32.min(rect.width() - 40.0);
            let area = Rect::from_min_size(pos2(rect.center().x - w / 2.0, rect.min.y + 64.0), vec2(w, 100.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(78.0, 78.0), Sense::hover());
                    nuk.paint(ui, r, Mood::Curious, p.accent);
                    ui.vertical(|ui| {
                        ui.add_space(6.0);
                        widgets::speech_bubble(ui, p, "Pick a shape on the left to put it on the plate!");
                    });
                });
            });
        }
    }

    fn right_panel(&mut self, ui: &mut Ui, settings: &mut Settings, printer: Option<&Printer>, p: &Palette, nuk: &Animator) -> Option<Request> {
        segmented(ui, p, &mut self.tab, &[(Tab::Object, "Object"), (Tab::Printer, "Printer")]);
        ui.add_space(12.0);
        let mut req = None;
        let width = ui.available_width();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Leave room for the scroll bar so nothing gets clipped.
            ui.set_max_width(width - 10.0);
            match self.tab {
                Tab::Object => self.inspector(ui, p),
                Tab::Printer => req = self.printer_panel(ui, settings, printer, p, nuk),
            }
        });
        req
    }

    fn inspector(&mut self, ui: &mut Ui, p: &Palette) {
        let Some(id) = self.selected else {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Nothing selected").font(theme::heavy(17.0)).color(p.label));
                ui.label(RichText::new("Click a shape on the plate to change its size, position and color.").font(theme::regular(14.0)).color(p.secondary_label));
            });
            return;
        };
        let Some(before) = self.doc.get(id).cloned() else { return };
        let mut obj = before.clone();
        let mut action: Option<&str> = None;

        ui.add(egui::TextEdit::singleline(&mut obj.name).font(theme::heavy(19.0)).desired_width(f32::INFINITY));
        ui.label(RichText::new(obj.shape.label()).font(theme::regular(13.0)).color(p.secondary_label));
        ui.add_space(8.0);
        segmented(ui, p, &mut obj.hole, &[(false, "Solid"), (true, "Hole")]);
        if obj.hole {
            ui.add_space(2.0);
            ui.label(RichText::new("Cuts into every solid it touches. Holes are not printed.").font(theme::regular(13.0)).color(p.secondary_label));
        }
        ui.add_space(10.0);

        // Text gets its own section above the sizes: what it says and the font.
        if let Shape::Text { text, font, .. } = &mut obj.shape {
            section(ui, p, "TEXT");
            ui.add(
                egui::TextEdit::multiline(text)
                    .font(theme::bold(16.0))
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("Type your text"),
            );
            ui.add_space(6.0);
            font_picker(ui, p, font, &mut self.font_search);
            ui.add_space(12.0);
        }

        if self.resizing == Some(id) {
            ui.label(RichText::new("SIZE · RESIZE MODE").font(theme::heavy(12.0)).color(p.accent));
            ui.label(RichText::new("Drag the dots on the shape, or type exact sizes here.").font(theme::regular(13.0)).color(p.secondary_label));
            ui.add_space(2.0);
        } else {
            section(ui, p, "SIZE");
        }
        let mm = |ui: &mut Ui, label: &str, v: &mut f32, min: f32| {
            row(ui, p, label, |ui| {
                ui.add(egui::DragValue::new(v).speed(0.25).range(min..=2000.0).suffix(" mm").max_decimals(2));
            });
        };
        match &mut obj.shape {
            Shape::Box { size, radius } => {
                mm(ui, "Width", &mut size.x, 0.1);
                mm(ui, "Depth", &mut size.y, 0.1);
                mm(ui, "Height", &mut size.z, 0.1);
                let max_r = size.x.min(size.y).min(size.z) / 2.0;
                row(ui, p, "Rounding", |ui| {
                    ui.add(egui::DragValue::new(radius).speed(0.1).range(0.0..=max_r).suffix(" mm").max_decimals(2));
                });
            }
            Shape::Cylinder { radius, height, segments } => {
                mm(ui, "Radius", radius, 0.1);
                mm(ui, "Height", height, 0.1);
                segs(ui, p, segments);
            }
            Shape::Cone { bottom, top, height, segments } => {
                mm(ui, "Bottom radius", bottom, 0.1);
                mm(ui, "Top radius", top, 0.0);
                mm(ui, "Height", height, 0.1);
                segs(ui, p, segments);
            }
            Shape::Sphere { radius, segments } => {
                mm(ui, "Radius", radius, 0.1);
                segs(ui, p, segments);
            }
            Shape::Torus { major, minor, segments } => {
                mm(ui, "Ring radius", major, 0.1);
                mm(ui, "Thickness", minor, 0.1);
                segs(ui, p, segments);
            }
            Shape::Wedge { size } => {
                mm(ui, "Width", &mut size.x, 0.1);
                mm(ui, "Depth", &mut size.y, 0.1);
                mm(ui, "Height", &mut size.z, 0.1);
            }
            Shape::Tube { outer, inner, height, segments } => {
                mm(ui, "Outer radius", outer, 0.2);
                let max_inner = (*outer - 0.1).max(0.0);
                row(ui, p, "Inner radius", |ui| {
                    ui.add(egui::DragValue::new(inner).speed(0.25).range(0.0..=max_inner).suffix(" mm").max_decimals(2));
                });
                mm(ui, "Height", height, 0.1);
                segs(ui, p, segments);
            }
            Shape::Text { height, depth, spacing, .. } => {
                mm(ui, "Letter height", height, 1.0);
                mm(ui, "Thickness", depth, 0.2);
                row(ui, p, "Letter spacing", |ui| {
                    ui.add(egui::DragValue::new(spacing).speed(0.05).range(-5.0..=50.0).suffix(" mm").max_decimals(2));
                });
            }
            Shape::Imported { mesh } => {
                ui.label(RichText::new(format!("{} triangles", mesh.triangles.len())).font(theme::regular(14.0)).color(p.secondary_label));
            }
        }
        ui.add_space(8.0);

        section(ui, p, "POSITION · MM");
        xyz(ui, &mut obj.transform.position, "", 0.5);
        section(ui, p, "ROTATION · DEGREES");
        xyz(ui, &mut obj.transform.rotation, "°", 1.0);
        section(ui, p, "SCALE · PERCENT");
        let mut pct = obj.transform.scale * 100.0;
        xyz(ui, &mut pct, "%", 1.0);
        obj.transform.scale = (pct / 100.0).max(Vec3::splat(0.001));
        ui.add_space(8.0);

        section(ui, p, "COLOR");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for c in COLORS {
                let (r, resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                let col = Color32::from_rgb(c[0], c[1], c[2]);
                ui.painter().circle_filled(r.center(), 11.0, col);
                ui.painter().circle_stroke(r.center(), 11.0, Stroke::new(1.0_f32, p.card_border));
                if obj.color == c {
                    ui.painter().circle_stroke(r.center(), 13.0, Stroke::new(2.0_f32, p.accent));
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    obj.color = c;
                }
            }
            ui.color_edit_button_srgb(&mut obj.color);
        });
        ui.add_space(14.0);

        ui.columns(2, |c| {
            if chunky("Drop to plate").small().outline().show(&mut c[0], p).clicked() {
                action = Some("drop");
            }
            if chunky("Center on plate").small().outline().show(&mut c[1], p).clicked() {
                action = Some("center");
            }
        });
        ui.add_space(4.0);
        ui.columns(2, |c| {
            if chunky("Duplicate").small().outline().show(&mut c[0], p).clicked() {
                action = Some("dup");
            }
            if chunky("Delete").small().color(theme::DANGER).show(&mut c[1], p).clicked() {
                action = Some("del");
            }
        });

        // Undo groups a whole drag or typing session into one step.
        if obj != before {
            if !self.edit_session {
                let mut snapshot = self.doc.clone();
                if let Some(o) = snapshot.get_mut(id) {
                    *o = before.clone();
                }
                self.history.record(&snapshot);
                self.edit_session = true;
            }
            if let Some(o) = self.doc.get_mut(id) {
                *o = obj;
            }
        }
        let interacting = ui.ctx().dragged_id().is_some() || ui.ctx().memory(|m| m.focused().is_some());
        if !interacting {
            self.edit_session = false;
        }
        match action {
            Some("drop") => {
                self.change();
                self.doc.drop_to_plate(id);
            }
            Some("center") => {
                self.change();
                if let Some(o) = self.doc.get_mut(id) {
                    if let Some((lo, hi)) = o.world_mesh().bounds() {
                        let mid = (lo + hi) / 2.0;
                        o.transform.position.x -= mid.x;
                        o.transform.position.y -= mid.y;
                    }
                }
            }
            Some("dup") => self.duplicate_selected(),
            Some("del") => self.delete_selected(),
            _ => {}
        }
    }

    fn printer_panel(&mut self, ui: &mut Ui, settings: &mut Settings, printer: Option<&Printer>, p: &Palette, nuk: &Animator) -> Option<Request> {
        let Some(printer) = printer else {
            ui.add_space(20.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 110.0), Sense::hover());
            nuk.paint(ui, Rect::from_center_size(r.center(), vec2(110.0, 110.0)), Mood::Curious, p.accent);
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("No printer connected").font(theme::heavy(18.0)).color(p.label));
                ui.label(RichText::new("Connect your Bambu Lab printer to watch prints and send files from here.").font(theme::regular(14.0)).color(p.secondary_label));
            });
            ui.add_space(14.0);
            if chunky("Connect a printer").show(ui, p).clicked() {
                self.settings_open = true;
                self.printer_form = settings.printer.clone();
            }
            return None;
        };

        let state = printer.state();
        let status = printer.status();
        let name = if printer.config.name.is_empty() { "Bambu Lab printer".to_owned() } else { printer.config.name.clone() };

        widgets::card(ui, p, |ui| {
            ui.horizontal(|ui| {
                widgets::glyph(ui, Icon::Printer, p.accent, 40.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&name).font(theme::heavy(16.0)).color(p.label));
                    let (dot, text) = match &state {
                        ConnState::Connected => (theme::SUCCESS, status.friendly_state().to_owned()),
                        ConnState::Connecting => (theme::WARNING, "Connecting…".to_owned()),
                        ConnState::Failed(_) => (theme::DANGER, "Offline".to_owned()),
                        ConnState::Disconnected => (p.grey, "Disconnected".to_owned()),
                    };
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, dot);
                        ui.label(RichText::new(text).font(theme::bold(14.0)).color(p.secondary_label));
                    });
                });
            });
            if let ConnState::Failed(e) = &state {
                ui.add_space(6.0);
                ui.label(RichText::new(e).font(theme::regular(13.0)).color(theme::DANGER));
            }

            if state == ConnState::Connected {
                ui.add_space(10.0);
                if status.is_printing() || status.gcode_state == "FINISH" {
                    let job = if status.job_name.is_empty() { "Print job" } else { &status.job_name };
                    ui.label(RichText::new(job).font(theme::bold(15.0)).color(p.label));
                    let pct = status.percent.unwrap_or(0);
                    widgets::progress_track(ui, p, egui::Id::new("print-progress"), pct as f32 / 100.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{pct}%")).font(theme::heavy(15.0)).color(p.accent));
                        if let (Some(l), Some(t)) = (status.layer, status.total_layers) {
                            ui.label(RichText::new(format!("Layer {l} of {t}")).font(theme::regular(13.0)).color(p.secondary_label));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(m) = status.remaining_min.filter(|_| status.is_printing()) {
                                ui.label(RichText::new(format!("{} left", fmt_minutes(m))).font(theme::bold(13.0)).color(p.secondary_label));
                            }
                        });
                    });
                    ui.add_space(6.0);
                }
                ui.columns(2, |c| {
                    temp_tile(&mut c[0], p, "Nozzle", status.nozzle, status.nozzle_target);
                    temp_tile(&mut c[1], p, "Bed", status.bed, status.bed_target);
                });
                ui.add_space(8.0);
                if status.is_printing() {
                    ui.columns(2, |c| {
                        if status.gcode_state == "PAUSE" {
                            if chunky("Resume").small().show(&mut c[0], p).clicked() {
                                printer.resume();
                            }
                        } else if chunky("Pause").small().outline().show(&mut c[0], p).clicked() {
                            printer.pause();
                        }
                        if chunky("Stop").small().color(theme::DANGER).show(&mut c[1], p).clicked() {
                            printer.stop();
                        }
                    });
                    ui.add_space(4.0);
                }
                let light = status.chamber_light.unwrap_or(false);
                ui.columns(2, |c| {
                    if chunky(if light { "Light off" } else { "Light on" }).icon(Icon::Bulb).small().outline().show(&mut c[0], p).clicked() {
                        printer.set_light(!light);
                    }
                    if chunky("Refresh").small().outline().show(&mut c[1], p).clicked() {
                        printer.refresh();
                    }
                });
            }
        });
        ui.add_space(12.0);
        if chunky("Print this plate").icon(Icon::Printer).enabled(!self.doc.objects.is_empty()).show(ui, p).clicked() {
            self.print_open = true;
        }
        ui.add_space(6.0);
        if chunky("Printer settings").small().plain().show(ui, p).clicked() {
            self.settings_open = true;
            self.printer_form = settings.printer.clone();
        }
        None
    }

    fn print_window(&mut self, ctx: &Context, settings: &Settings, printer: Option<&Printer>, p: &Palette, plate: (f32, f32, f32)) {
        let mut open = true;
        let studio_path = studio::find();
        egui::Window::new(RichText::new("Print").font(theme::heavy(20.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(egui::Frame::window(&ctx.style()).inner_margin(20.0))
            .show(ctx, |ui| {
                ui.set_width(460.0);
                egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 160.0).show(ui, |ui| {
                let target = settings.printer.model.map(|m| format!("Bambu Lab {}", m.name())).unwrap_or("your printer".into());
                let connected = printer.map(|pr| pr.state() == ConnState::Connected).unwrap_or(false);

                widgets::card(ui, p, |ui| {
                    ui.label(RichText::new(format!("Print on the {target}")).font(theme::heavy(18.0)).color(p.label));
                    ui.add_space(2.0);
                    let Some(studio) = studio_path.clone() else {
                        ui.label(RichText::new("PolarCAD slices with Bambu Studio in the background. Install it once and printing becomes one click.").font(theme::regular(14.0)).color(p.secondary_label));
                        ui.add_space(6.0);
                        if chunky("Get Bambu Studio").small().show(ui, p).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(studio::DOWNLOAD_URL));
                        }
                        return;
                    };
                    let Some(model) = settings.printer.model else {
                        ui.label(RichText::new("Choose your printer model in Settings first.").font(theme::regular(14.0)).color(p.secondary_label));
                        return;
                    };
                    ui.label(RichText::new("PolarCAD slices your plate and sends it straight to the printer.").font(theme::regular(14.0)).color(p.secondary_label));
                    ui.add_space(8.0);

                    row(ui, p, "Material", |ui| {
                        egui::ComboBox::from_id_salt("material")
                            .selected_text(self.slice_opts.material.label())
                            .width(170.0)
                            .show_ui(ui, |ui| {
                                for m in Material::ALL {
                                    ui.selectable_value(&mut self.slice_opts.material, m, m.label());
                                }
                            });
                    });
                    row(ui, p, "Build plate", |ui| {
                        egui::ComboBox::from_id_salt("plate-type")
                            .selected_text(self.slice_opts.plate.label())
                            .width(170.0)
                            .show_ui(ui, |ui| {
                                for pl in SlicePlate::ALL {
                                    ui.selectable_value(&mut self.slice_opts.plate, pl, pl.label());
                                }
                            });
                    });
                    ui.add_space(4.0);
                    ui.columns(2, |c| {
                        c[0].checkbox(&mut self.slice_opts.supports, "Supports");
                        c[0].checkbox(&mut self.print_opts.use_ams, "Use AMS");
                        c[1].checkbox(&mut self.print_opts.bed_leveling, "Bed leveling");
                        c[1].checkbox(&mut self.print_opts.timelapse, "Timelapse");
                    });
                    ui.add_space(8.0);

                    // Progress for the slice and the upload.
                    let slicing = matches!(self.job.as_ref().map(|j| j.lock().unwrap().clone()), Some(JobState::Slicing));
                    let upload = printer.and_then(|pr| pr.upload_state());
                    let uploading = matches!(upload, Some(UploadState::Uploading(_)) | Some(UploadState::Starting));
                    if slicing {
                        let t = ui.input(|i| i.time) as f32;
                        widgets::progress_track(ui, p, egui::Id::new("slicing"), 0.15 + 0.7 * (0.5 + 0.5 * (t * 2.2).sin()));
                        ui.label(RichText::new("Slicing with Bambu Studio…").font(theme::bold(14.0)).color(p.secondary_label));
                        ui.ctx().request_repaint();
                    } else if let Some(state) = &upload {
                        match state {
                            UploadState::Uploading(f) => {
                                widgets::progress_track(ui, p, egui::Id::new("upload"), *f);
                                ui.label(RichText::new(format!("Sending to the printer… {:.0}%", f * 100.0)).font(theme::bold(14.0)).color(p.secondary_label));
                            }
                            UploadState::Starting => {
                                ui.label(RichText::new("Starting the print…").font(theme::bold(14.0)).color(p.secondary_label));
                            }
                            UploadState::Done(_) => {
                                ui.label(RichText::new("Printing! Nuk is watching it on the Printer tab.").font(theme::bold(14.0)).color(theme::SUCCESS));
                            }
                            UploadState::Failed(e) => {
                                ui.label(RichText::new(e).font(theme::bold(14.0)).color(theme::DANGER));
                            }
                        }
                    }
                    if let Some(err) = &self.job_error {
                        ui.label(RichText::new(err).font(theme::bold(14.0)).color(theme::DANGER));
                    }
                    if let Some((secs, grams)) = self.last_slice {
                        let mut parts = Vec::new();
                        if let Some(s) = secs {
                            parts.push(format!("about {}", fmt_minutes(s.div_ceil(60))));
                        }
                        if let Some(g) = grams {
                            parts.push(format!("{g:.1} g of {}", self.slice_opts.material.label()));
                        }
                        if !parts.is_empty() {
                            ui.label(RichText::new(format!("Last slice: {}", parts.join(", "))).font(theme::regular(13.0)).color(p.secondary_label));
                        }
                    }
                    ui.add_space(6.0);

                    let busy = slicing || uploading;
                    let printer_busy = printer.map(status_busy).unwrap_or(false);
                    if connected {
                        if chunky("Slice and print").icon(Icon::Printer).enabled(!busy && !printer_busy).show(ui, p).clicked() {
                            self.start_slice(ctx, &studio, model, plate, true);
                        }
                        if printer_busy {
                            ui.label(RichText::new("The printer is busy with another job.").font(theme::regular(13.0)).color(p.secondary_label));
                        }
                        ui.add_space(4.0);
                    } else {
                        ui.label(RichText::new(if printer.is_some() { "The printer is offline. You can still slice and save the file." } else { "No printer connected. You can still slice and save the file." }).font(theme::regular(13.0)).color(p.secondary_label));
                        ui.add_space(4.0);
                    }
                    let save = chunky("Slice and save file").small();
                    let save = if connected { save.outline() } else { save };
                    if save.enabled(!busy).show(ui, p).clicked() {
                        self.start_slice(ctx, &studio, model, plate, false);
                    }
                });
                ui.add_space(10.0);

                if chunky(if self.print_more { "Fewer options" } else { "More ways to print" }).small().plain().show(ui, p).clicked() {
                    self.print_more = !self.print_more;
                }
                if self.print_more {
                    ui.add_space(6.0);
                    // Step 1: slice.
                    widgets::card(ui, p, |ui| {
                        step_header(ui, p, 1, "Open in Bambu Studio");
                        ui.label(RichText::new("Fine-tune everything in Bambu Studio and print from there.").font(theme::regular(14.0)).color(p.secondary_label));
                        ui.add_space(8.0);
                        match &studio_path {
                            Some(path) => {
                                if chunky("Open in Bambu Studio").small().show(ui, p).clicked() {
                                    match self.export_for_studio(plate).and_then(|f| studio::open(path, &f)) {
                                        Ok(()) => self.toast(ctx, "Opening in Bambu Studio…", ToastKind::Info),
                                        Err(e) => self.toast(ctx, e, ToastKind::Error),
                                    }
                                }
                            }
                            None => {
                                ui.label(RichText::new("Bambu Studio is not installed on this computer.").font(theme::bold(14.0)).color(theme::WARNING));
                                ui.add_space(4.0);
                                ui.columns(2, |c| {
                                    if chunky("Get Bambu Studio").small().show(&mut c[0], p).clicked() {
                                        c[0].ctx().open_url(egui::OpenUrl::new_tab(studio::DOWNLOAD_URL));
                                    }
                                    if chunky("Save 3MF").small().outline().show(&mut c[1], p).clicked() {
                                        match self.export_for_studio(plate) {
                                            Ok(f) => studio::reveal(&f),
                                            Err(e) => self.toast(ctx, e, ToastKind::Error),
                                        }
                                    }
                                });
                            }
                        }
                    });
                    ui.add_space(10.0);

                    // Step 2: send a sliced file straight to the printer.
                    widgets::card(ui, p, |ui| {
                        step_header(ui, p, 2, "Send a sliced file");
                        let connected = printer.map(|pr| pr.state() == ConnState::Connected).unwrap_or(false);
                        if !connected {
                            ui.label(RichText::new(if printer.is_some() { "The printer is offline right now. Check that it is on and in LAN mode." } else { "Connect a printer in Settings first." }).font(theme::regular(14.0)).color(p.secondary_label));
                            return;
                        }
                        let printer = printer.unwrap();
                        ui.label(RichText::new("Pick a sliced .gcode.3mf. PolarCAD uploads it over your network and starts the print.").font(theme::regular(14.0)).color(p.secondary_label));
                        ui.add_space(8.0);
                        let picked = self.print_file.as_ref().map(|(n, d)| format!("{n} · {:.1} MB", d.len() as f32 / 1_048_576.0));
                        let pick_label = picked.as_deref().unwrap_or("Choose sliced file…");
                        if chunky(pick_label).small().outline().show(ui, p).clicked() {
                            if let Some(path) = rfd::FileDialog::new().add_filter("Sliced Bambu file", &["3mf"]).pick_file() {
                                match std::fs::read(&path) {
                                    Ok(data) => {
                                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                                        self.print_file = Some((name, data));
                                        printer.clear_upload();
                                    }
                                    Err(e) => self.toast(ctx, format!("Could not read the file: {e}"), ToastKind::Error),
                                }
                            }
                        }
                        ui.add_space(6.0);
                        ui.checkbox(&mut self.print_opts.bed_leveling, "Bed leveling");
                        ui.checkbox(&mut self.print_opts.use_ams, "Use AMS");
                        ui.checkbox(&mut self.print_opts.timelapse, "Record timelapse");
                        ui.horizontal(|ui| {
                            ui.label("Plate");
                            ui.add(egui::DragValue::new(&mut self.print_opts.plate).range(1..=36));
                        });
                        ui.add_space(8.0);

                        let upload = printer.upload_state();
                        let busy = matches!(upload, Some(UploadState::Uploading(_)) | Some(UploadState::Starting));
                        match &upload {
                            Some(UploadState::Uploading(f)) => {
                                widgets::progress_track(ui, p, egui::Id::new("upload"), *f);
                                ui.label(RichText::new(format!("Uploading… {:.0}%", f * 100.0)).font(theme::bold(13.0)).color(p.secondary_label));
                            }
                            Some(UploadState::Starting) => {
                                ui.label(RichText::new("Starting the print…").font(theme::bold(14.0)).color(p.secondary_label));
                            }
                            Some(UploadState::Done(name)) => {
                                ui.label(RichText::new(format!("Sent {name}. Nuk is watching it on the Printer tab.")).font(theme::bold(14.0)).color(theme::SUCCESS));
                            }
                            Some(UploadState::Failed(e)) => {
                                ui.label(RichText::new(e).font(theme::bold(14.0)).color(theme::DANGER));
                            }
                            None => {}
                        }
                        ui.add_space(4.0);
                        let ready = self.print_file.is_some() && !busy && !status_busy(printer);
                        if chunky("Upload and print").icon(Icon::Printer).enabled(ready).show(ui, p).clicked() {
                            if let Some((name, data)) = self.print_file.clone() {
                                printer.upload_and_print(name, data, self.print_opts.clone(), ctx.clone());
                                self.tab = Tab::Printer;
                            }
                        }
                        if status_busy(printer) {
                            ui.label(RichText::new("The printer is busy with another job.").font(theme::regular(13.0)).color(p.secondary_label));
                        }
                    });
                }
                });
            });
        if !open {
            self.print_open = false;
        }
    }

    /// Export the plate and slice it on a background thread. When it is
    /// done, `poll_job` either sends it to the printer or asks where to save.
    fn start_slice(&mut self, ctx: &Context, studio: &std::path::Path, model: PrinterModel, plate: (f32, f32, f32), send: bool) {
        self.job_error = None;
        let bytes = match export::write_3mf(&self.doc, Vec3::new(plate.0 / 2.0, plate.1 / 2.0, 0.0)) {
            Ok(b) => b,
            Err(e) => {
                self.job_error = Some(e);
                return;
            }
        };
        let work = settings::export_dir().join("slice");
        if let Err(e) = std::fs::create_dir_all(&work) {
            self.job_error = Some(e.to_string());
            return;
        }
        let name: String = self
            .title()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let input = work.join("plate.3mf");
        let output = work.join(format!("{name}.gcode.3mf"));
        let state = Arc::new(Mutex::new(JobState::Slicing));
        self.job = Some(state.clone());
        self.job_send = send;
        let studio = studio.to_path_buf();
        let opts = self.slice_opts.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = std::fs::write(&input, bytes)
                .map_err(|e| e.to_string())
                .and_then(|_| slicer::slice(&studio, model, &input, &output, &opts));
            *state.lock().unwrap() = match result {
                Ok(s) => JobState::Done(s),
                Err(e) => JobState::Failed(e),
            };
            ctx.request_repaint();
        });
    }

    fn poll_job(&mut self, ctx: &Context, printer: Option<&Printer>) {
        let Some(job) = &self.job else { return };
        let state = job.lock().unwrap().clone();
        match state {
            JobState::Slicing => {}
            JobState::Failed(e) => {
                self.job_error = Some(e);
                self.job = None;
            }
            JobState::Done(sliced) => {
                self.job = None;
                self.last_slice = Some((sliced.seconds, sliced.grams));
                let name = sliced.file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                match printer.filter(|_| self.job_send) {
                    Some(pr) if pr.state() == ConnState::Connected => {
                        pr.upload_and_print(name, sliced.data, self.print_opts.clone(), ctx.clone());
                        self.tab = Tab::Printer;
                    }
                    Some(_) => self.job_error = Some("The printer went offline. Try again when it is back.".into()),
                    None => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Sliced Bambu file", &["3mf"])
                            .set_file_name(&name)
                            .save_file()
                        {
                            match std::fs::write(&path, &sliced.data) {
                                Ok(()) => self.toast(ctx, "Saved the sliced file", ToastKind::Info),
                                Err(e) => self.toast(ctx, format!("Could not save: {e}"), ToastKind::Error),
                            }
                        }
                    }
                }
            }
        }
    }

    fn settings_window(&mut self, ctx: &Context, settings: &mut Settings, printer: Option<&Printer>, p: &Palette) -> Option<Request> {
        let mut open = true;
        let mut req = None;
        egui::Window::new(RichText::new("Settings").font(theme::heavy(20.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(egui::Frame::window(&ctx.style()).inner_margin(20.0))
            .show(ctx, |ui| {
                ui.set_width(440.0);
                egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 160.0).show(ui, |ui| {
                    section(ui, p, "APPEARANCE");
                    let mut mode = settings.theme;
                    segmented(ui, p, &mut mode, &[(ThemeMode::System, "Automatic"), (ThemeMode::Light, "Light"), (ThemeMode::Dark, "Dark")]);
                    if mode != settings.theme {
                        settings.theme = mode;
                        settings.save();
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                        for a in Accent::ALL {
                            let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
                            let c = a.color(p.dark);
                            ui.painter().circle_filled(r.center() + vec2(0.0, 2.0), 15.0, theme::lip(c));
                            ui.painter().circle_filled(r.center(), 15.0, c);
                            if settings.accent == a {
                                ui.painter().circle_stroke(r.center(), 17.5, Stroke::new(2.5_f32, c));
                                widgets::check_mark(ui.painter(), r.center(), 6.0, theme::on_color(c));
                            }
                            if resp.on_hover_text(a.name()).clicked() {
                                settings.accent = a;
                                settings.save();
                            }
                        }
                    });
                    ui.add_space(16.0);

                    section(ui, p, "BAMBU LAB PRINTER");
                    let f = &mut self.printer_form;
                    let model_name = f.model.map(|m| m.name()).unwrap_or("Choose a model");
                    egui::ComboBox::from_id_salt("model")
                        .selected_text(model_name)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for m in PrinterModel::ALL {
                                ui.selectable_value(&mut f.model, Some(m), m.name());
                            }
                        });
                    ui.add_space(4.0);
                    widgets::text_field(ui, p, &mut f.host, "IP address", false);
                    widgets::text_field(ui, p, &mut f.serial, "Serial number", false);
                    widgets::text_field(ui, p, &mut f.access_code, "Access code", true);
                    ui.add_space(6.0);
                    if let Some(pr) = printer {
                        let text = match pr.state() {
                            ConnState::Connected => "Connected".to_owned(),
                            ConnState::Connecting => "Connecting…".to_owned(),
                            ConnState::Failed(e) => e,
                            ConnState::Disconnected => "Disconnected".to_owned(),
                        };
                        ui.label(RichText::new(text).font(theme::bold(13.0)).color(p.secondary_label));
                    }
                    let ready = f.is_complete();
                    ui.columns(2, |c| {
                        if chunky("Save and connect").small().enabled(ready).show(&mut c[0], p).clicked() {
                            let mut cfg = self.printer_form.clone();
                            cfg.host = cfg.host.trim().to_owned();
                            cfg.serial = cfg.serial.trim().to_uppercase();
                            cfg.access_code = cfg.access_code.trim().to_owned();
                            cfg.name = cfg.model.map(|m| format!("Bambu Lab {}", m.name())).unwrap_or_default();
                            settings.printer = cfg.clone();
                            settings.has_bambu = Some(true);
                            settings.save();
                            req = Some(Request::Connect(cfg));
                        }
                        if chunky("Forget").small().outline().enabled(printer.is_some() || settings.printer.is_complete()).show(&mut c[1], p).clicked() {
                            settings.printer = PrinterConfig::default();
                            self.printer_form = PrinterConfig::default();
                            settings.save();
                            req = Some(Request::Disconnect);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Find the IP address and access code under Settings → Network on the printer. Starting prints needs LAN Only Mode with Developer Mode on newer firmware. The access code is stored only on this computer.").font(theme::regular(12.5)).color(p.secondary_label));
                    ui.add_space(16.0);

                    section(ui, p, "MORE");
                    if OptionCard::new("Run setup again").subtitle("Go through the welcome steps with Nuk").glyph(Icon::Bear, p.accent).chevron().show(ui, p).clicked() {
                        req = Some(Request::RerunOnboarding);
                    }
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(format!("PolarCAD {} · Made by LikeCapitalism", env!("CARGO_PKG_VERSION"))).font(theme::regular(12.0)).color(p.secondary_label));
                    });
                });
            });
        if !open || matches!(req, Some(Request::RerunOnboarding)) {
            self.settings_open = false;
        }
        req
    }

    fn draw_toast(&mut self, ctx: &Context, p: &Palette) {
        let Some(t) = &self.toast else { return };
        let age = ctx.input(|i| i.time) - t.at;
        if age > 3.2 {
            self.toast = None;
            return;
        }
        ctx.request_repaint();
        let alpha = (age / 0.2).min(1.0).min((3.2 - age) / 0.3) as f32;
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("toast")));
        let color = if t.kind == ToastKind::Error { theme::DANGER } else { p.accent };
        let galley = painter.layout(t.text.clone(), theme::bold(15.0), theme::on_color(color), 520.0);
        let screen = ctx.screen_rect();
        let size = galley.size() + vec2(32.0, 20.0);
        let r = Rect::from_center_size(pos2(screen.center().x, screen.max.y - 50.0 + (1.0 - alpha) * 12.0), size);
        painter.rect_filled(r.translate(vec2(0.0, 3.0)), 14.0, theme::with_alpha(theme::lip(color), alpha));
        painter.rect_filled(r, 14.0, theme::with_alpha(color, alpha));
        painter.galley(r.min + vec2(16.0, 10.0), galley, theme::with_alpha(theme::on_color(color), alpha));
    }
}

fn status_busy(printer: &Printer) -> bool {
    printer.status().is_printing()
}

pub fn plate_of(settings: &Settings) -> (f32, f32, f32) {
    settings.printer.model.map(|m| m.volume()).unwrap_or((256.0, 256.0, 256.0))
}

fn fmt_minutes(m: u32) -> String {
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

fn section(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(theme::heavy(12.0)).color(p.secondary_label));
    ui.add_space(2.0);
}

fn row(ui: &mut Ui, p: &Palette, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).font(theme::bold(14.0)).color(p.label));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().interact_size.x = 110.0;
            add(ui);
        });
    });
}

fn segs(ui: &mut Ui, p: &Palette, segments: &mut u32) {
    row(ui, p, "Smoothness", |ui| {
        ui.add(egui::DragValue::new(segments).speed(1.0).range(8..=256));
    });
}

fn xyz(ui: &mut Ui, v: &mut Vec3, suffix: &str, speed: f64) {
    let total = ui.available_width();
    let gap = 6.0;
    let label_w = 12.0;
    // Three labels, three fields, and the spacing egui adds between them.
    let field_w = ((total - 3.0 * label_w - 6.0 * 4.0 - 2.0 * gap - 4.0) / 3.0).max(30.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, (label, color)) in [("X", theme::hex(0xFF453A)), ("Y", theme::hex(0x30D158)), ("Z", theme::hex(0x0A84FF))].into_iter().enumerate() {
            if i > 0 {
                ui.add_space(gap - 4.0);
            }
            let (r, _) = ui.allocate_exact_size(vec2(label_w, 28.0), Sense::hover());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, label, theme::heavy(12.0), color);
            ui.add_sized([field_w, 28.0], egui::DragValue::new(&mut v[i]).speed(speed).suffix(suffix).max_decimals(2));
        }
    });
    ui.add_space(4.0);
}

fn step_header(ui: &mut Ui, p: &Palette, n: u32, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 13.0, p.accent);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, n.to_string(), theme::heavy(14.0), p.on_accent);
        ui.label(RichText::new(title).font(theme::heavy(17.0)).color(p.label));
    });
    ui.add_space(2.0);
}

fn temp_tile(ui: &mut Ui, p: &Palette, label: &str, now: Option<f32>, target: Option<f32>) {
    egui::Frame::new()
        .fill(p.secondary_background)
        .corner_radius(12.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label.to_uppercase()).font(theme::heavy(11.0)).color(p.secondary_label));
            let now = now.map(|v| format!("{v:.0}°")).unwrap_or("–".into());
            ui.label(RichText::new(now).font(theme::heavy(20.0)).color(p.label));
            if let Some(t) = target.filter(|t| *t > 0.0) {
                ui.label(RichText::new(format!("→ {t:.0}°")).font(theme::regular(12.0)).color(p.secondary_label));
            }
        });
}

/// A chunky segmented control, used for tabs and the theme picker.
fn segmented<T: Copy + PartialEq>(ui: &mut Ui, p: &Palette, value: &mut T, options: &[(T, &str)]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
    ui.painter().rect_filled(rect, 12.0, p.grey5);
    let w = (rect.width() - 6.0) / options.len() as f32;
    for (i, (v, label)) in options.iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.min.x + 3.0 + w * i as f32, rect.min.y + 3.0), vec2(w, 34.0));
        let resp = ui.interact(r, ui.id().with(("seg", *label)), Sense::click());
        let on = *value == *v;
        if on {
            ui.painter().rect_filled(r.translate(vec2(0.0, 2.0)), 10.0, p.card_lip);
            ui.painter().rect_filled(r, 10.0, p.card);
        }
        ui.painter().text(r.center(), Align2::CENTER_CENTER, *label, theme::heavy(14.0), if on { p.accent } else { p.secondary_label });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *value = *v;
        }
    }
}

fn shape_tile(ui: &mut Ui, p: &Palette, kind: ShapeKind, width: f32) -> egui::Response {
    const LIP: f32 = 3.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 84.0 + LIP), Sense::click());
    let down = resp.is_pointer_button_down_on();
    let off = if down { LIP } else { 0.0 };
    let face = Rect::from_min_size(pos2(rect.min.x, rect.min.y + off), vec2(width, 84.0));
    let painter = ui.painter();
    painter.rect_filled(face.translate(vec2(0.0, LIP - off)), 14.0, p.card_lip);
    painter.rect_filled(face, 14.0, p.card);
    let border = if resp.hovered() { p.accent } else { p.card_border };
    painter.rect_stroke(face, 14.0, Stroke::new(2.0_f32, border), StrokeKind::Inside);
    let icon = Rect::from_center_size(face.center() - vec2(0.0, 12.0), vec2(38.0, 38.0));
    shape_icon(painter, icon, kind, p.accent);
    painter.text(pos2(face.center().x, face.max.y - 16.0), Align2::CENTER_CENTER, kind.label(), theme::bold(13.0), p.label);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Little flat drawings of each shape, shaded in the accent colour.
fn shape_icon(painter: &egui::Painter, r: Rect, kind: ShapeKind, color: Color32) {
    let light = theme::lighten(color, 0.15);
    let dark = theme::lip(color);
    let c = r.center();
    let s = r.width() / 2.0;
    let ellipse = |c: egui::Pos2, rx: f32, ry: f32| -> Vec<egui::Pos2> {
        (0..32).map(|i| {
            let a = i as f32 / 32.0 * std::f32::consts::TAU;
            pos2(c.x + rx * a.cos(), c.y + ry * a.sin())
        }).collect()
    };
    let poly = |pts: Vec<egui::Pos2>, col: Color32| EShape::convex_polygon(pts, col, Stroke::NONE);
    match kind {
        ShapeKind::Box => {
            let top = c + vec2(0.0, -s * 0.55);
            let l = c + vec2(-s * 0.8, -s * 0.15);
            let rr = c + vec2(s * 0.8, -s * 0.15);
            let mid = c + vec2(0.0, s * 0.25);
            let bl = l + vec2(0.0, s * 0.75);
            let br = rr + vec2(0.0, s * 0.75);
            let bm = mid + vec2(0.0, s * 0.75);
            painter.add(poly(vec![top, rr, mid, l], light));
            painter.add(poly(vec![l, mid, bm, bl], color));
            painter.add(poly(vec![mid, rr, br, bm], dark));
        }
        ShapeKind::Cylinder | ShapeKind::Tube => {
            let rx = s * 0.75;
            let ry = s * 0.28;
            let top = c + vec2(0.0, -s * 0.5);
            let bot = c + vec2(0.0, s * 0.55);
            painter.add(poly(ellipse(bot, rx, ry), dark));
            painter.add(poly(vec![top + vec2(-rx, 0.0), top + vec2(rx, 0.0), bot + vec2(rx, 0.0), bot + vec2(-rx, 0.0)], color));
            painter.add(poly(ellipse(top, rx, ry), light));
            if kind == ShapeKind::Tube {
                painter.add(poly(ellipse(top, rx * 0.55, ry * 0.55), dark));
            }
        }
        ShapeKind::Sphere => {
            painter.circle_filled(c, s * 0.85, color);
            painter.circle_filled(c + vec2(-s * 0.25, -s * 0.25), s * 0.35, light);
        }
        ShapeKind::Cone => {
            let rx = s * 0.75;
            let bot = c + vec2(0.0, s * 0.55);
            painter.add(poly(ellipse(bot, rx, s * 0.26), dark));
            painter.add(poly(vec![c + vec2(0.0, -s * 0.85), bot + vec2(rx, 0.0), bot + vec2(-rx, 0.0)], color));
            painter.add(poly(vec![c + vec2(0.0, -s * 0.85), bot + vec2(-rx * 0.1, 0.0), bot + vec2(-rx, 0.0)], light));
        }
        ShapeKind::Torus => {
            painter.add(EShape::closed_line(ellipse(c + vec2(0.0, s * 0.08), s * 0.62, s * 0.36), Stroke::new(s * 0.36, dark)));
            painter.add(EShape::closed_line(ellipse(c, s * 0.62, s * 0.36), Stroke::new(s * 0.34, color)));
        }
        ShapeKind::Text => {
            painter.text(c + vec2(1.5, 2.5), Align2::CENTER_CENTER, "Aa", theme::heavy(s * 1.25), dark);
            painter.text(c, Align2::CENTER_CENTER, "Aa", theme::heavy(s * 1.25), color);
        }
        ShapeKind::Wedge => {
            let a = c + vec2(-s * 0.8, s * 0.6);
            let b = c + vec2(s * 0.8, s * 0.6);
            let t = c + vec2(s * 0.8, -s * 0.7);
            painter.add(poly(vec![a, b, t], color));
            painter.add(poly(vec![a, t, t + vec2(-s * 0.3, -s * 0.15), a + vec2(-s * 0.3, -s * 0.15)], light));
        }
    }
}

/// Resize `orig` as if one of its sides was dragged by `r.world_delta` mm.
/// The opposite side stays where it is.
fn apply_resize(orig: &crate::cad::document::Object, r: &Resize) -> crate::cad::document::Object {
    let mut obj = orig.clone();
    // Never shrink below 1 mm along the dragged axis.
    let min_delta = -(r.extent - 1.0).max(0.0);
    let d = (r.world_delta / r.scale).max(min_delta);
    let grow = |v: f32| (r.extent + d) / r.extent.max(1e-4) * v;
    let side = r.axis < 2;
    match &mut obj.shape {
        Shape::Box { size, radius } => {
            size[r.axis] = (size[r.axis] + d).max(0.5);
            *radius = radius.min(size.x.min(size.y).min(size.z) / 2.0);
        }
        Shape::Wedge { size } => size[r.axis] = (size[r.axis] + d).max(0.5),
        Shape::Cylinder { radius, height, .. } => {
            if side { *radius = (*radius + d / 2.0).max(0.25) } else { *height = (*height + d).max(0.5) }
        }
        Shape::Cone { bottom, top, height, .. } => {
            if side {
                *bottom = grow(*bottom).max(0.0);
                *top = grow(*top).max(0.0);
            } else {
                *height = (*height + d).max(0.5);
            }
        }
        Shape::Sphere { radius, .. } => *radius = (*radius + d / 2.0).max(0.25),
        Shape::Torus { major, minor, .. } => {
            if side { *major = (*major + d / 2.0).max(*minor + 0.1) } else { *minor = (*minor + d / 2.0).clamp(0.25, *major - 0.1) }
        }
        Shape::Tube { outer, inner, height, .. } => {
            if side {
                *outer = (*outer + d / 2.0).max(0.5);
                *inner = (*inner + d / 2.0).clamp(0.0, *outer - 0.1);
            } else {
                *height = (*height + d).max(0.5);
            }
        }
        Shape::Text { height, depth, .. } => {
            if side { *height = grow(*height).max(1.0) } else { *depth = (*depth + d).max(0.2) }
        }
        Shape::Imported { .. } => {
            obj.transform.scale[r.axis] = grow(obj.transform.scale[r.axis]).max(0.001);
        }
    }
    // Sideways growth is centred, so slide by half to keep the far side put.
    // Upward growth already keeps the bottom on the plate.
    if side {
        obj.transform.position += r.dir * (d * r.scale) / 2.0;
    }
    obj
}

/// A button showing the current font that opens a searchable list of the
/// built-in fonts and every font installed on this computer.
fn font_picker(ui: &mut Ui, p: &Palette, font: &mut TextFont, search: &mut String) {
    let button = chunky(&format!("Font: {}", font.label())).small().outline().show(ui, p);
    let id = ui.make_persistent_id("font-picker");
    if button.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
        search.clear();
    }
    egui::popup::popup_below_widget(ui, id, &button, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(button.rect.width() - 12.0);
        ui.add(
            egui::TextEdit::singleline(search)
                .hint_text("Search fonts")
                .desired_width(f32::INFINITY),
        )
        .request_focus();
        ui.add_space(4.0);
        let needle = search.to_lowercase();
        let mut chosen = None;
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for builtin in [TextFont::Rounded, TextFont::RoundedLight] {
                let label = format!("{} (built in)", builtin.label());
                if (needle.is_empty() || label.to_lowercase().contains(&needle))
                    && ui.selectable_label(*font == builtin, label).clicked()
                {
                    chosen = Some(builtin.clone());
                }
            }
            match crate::cad::text::system_fonts() {
                None => {
                    ui.label(RichText::new("Finding fonts on this computer…").font(theme::regular(13.0)).color(p.secondary_label));
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                Some(list) => {
                    let mut shown = 0;
                    for f in list.iter().filter(|f| needle.is_empty() || f.name.to_lowercase().contains(&needle)) {
                        let tf = f.to_text_font();
                        if ui.selectable_label(*font == tf, &f.name).clicked() {
                            chosen = Some(tf);
                        }
                        shown += 1;
                    }
                    if shown == 0 && !needle.is_empty() {
                        ui.label(RichText::new("No font matches.").font(theme::regular(13.0)).color(p.secondary_label));
                    }
                }
            }
        });
        if let Some(f) = chosen {
            *font = f;
            ui.memory_mut(|m| m.close_popup());
        }
    });
}

fn fmt_mm(v: f32) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v}") }
}

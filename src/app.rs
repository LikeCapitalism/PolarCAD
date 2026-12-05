//! The top-level app: picks onboarding or the workspace and owns the
//! printer connection.

use crate::bambu::Printer;
use crate::onboarding::{Onboarding, Outcome};
use crate::settings::{Settings, ThemeMode};
use crate::ui::mascot::{render_icon, Animator};
use crate::ui::theme::{self, Accent, Palette};
use crate::workspace::{Request, Workspace};

pub struct PolarApp {
    settings: Settings,
    onboarding: Option<Onboarding>,
    workspace: Workspace,
    printer: Option<Printer>,
    nuk: Animator,
    styled: Option<(Accent, bool)>,
    snapshot: Option<Snapshot>,
}

/// Debug helper: `POLARCAD_SNAPSHOT=out.png POLARCAD_SCENE=onboarding:3`
/// renders one scene, saves the window as a PNG and quits. Settings on
/// disk are never read or written in this mode.
struct Snapshot {
    path: std::path::PathBuf,
    frames: u32,
    requested: bool,
}

impl PolarApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let snapshot = std::env::var_os("POLARCAD_SNAPSHOT").map(|p| Snapshot { path: p.into(), frames: 0, requested: false });
        let scene = std::env::var("POLARCAD_SCENE").unwrap_or_default();
        let mut settings = if snapshot.is_some() {
            crate::settings::set_read_only();
            let theme = match std::env::var("POLARCAD_THEME").as_deref() {
                Ok("light") => ThemeMode::Light,
                _ => ThemeMode::Dark,
            };
            let mut s = Settings { onboarded: !scene.starts_with("onboarding"), theme, ..Default::default() };
            s.printer.model = Some(crate::bambu::PrinterModel::P1S);
            s
        } else {
            Settings::load()
        };
        let mut workspace = Workspace::new(&settings);
        let printer = settings
            .printer
            .is_complete()
            .then(|| Printer::connect(settings.printer.clone(), cc.egui_ctx.clone()));
        let mut onboarding = (!settings.onboarded).then(|| Onboarding::new(&settings));
        if let Some(step) = scene.strip_prefix("onboarding:").and_then(|s| s.parse().ok()) {
            if let Some(o) = &mut onboarding {
                o.demo(step);
            }
        }
        if let Some(rest) = scene.strip_prefix("workspace-demo") {
            workspace.demo(crate::workspace::plate_of(&settings));
            workspace.demo_window(rest.trim_start_matches(':'));
        }
        if settings.onboarded && snapshot.is_none() {
            if let Some(path) = settings.last_project.clone().filter(|p| p.exists()) {
                workspace.open_path(&cc.egui_ctx, path, &mut settings);
            }
        }
        Self { settings, onboarding, workspace, printer, nuk: Animator::default(), styled: None, snapshot }
    }

    fn dark(&self, ctx: &egui::Context) -> bool {
        match self.settings.theme {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => ctx.input(|i| i.raw.system_theme).map(|t| t == egui::Theme::Dark).unwrap_or(true),
        }
    }
}

impl eframe::App for PolarApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.step_snapshot(ctx);
        let dark = self.dark(ctx);
        let p = Palette::new(self.settings.accent, dark);
        if self.styled != Some((self.settings.accent, dark)) {
            theme::apply_style(ctx, &p);
            self.styled = Some((self.settings.accent, dark));
        }

        if let Some(onboarding) = &mut self.onboarding {
            let accent_before = self.settings.accent;
            let mut outcome = None;
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(p.background))
                .show(ctx, |ui| outcome = onboarding.show(ui, &mut self.settings, &p, &self.nuk));
            if self.settings.accent != accent_before {
                ctx.request_repaint();
            }
            if let Some(Outcome::Done { open_project }) = outcome {
                if let Some(tested) = onboarding.take_printer() {
                    self.printer = Some(tested);
                }
                self.settings.save();
                if self.printer.is_none() && self.settings.printer.is_complete() {
                    self.printer = Some(Printer::connect(self.settings.printer.clone(), ctx.clone()));
                }
                // The plate size may have changed with the chosen printer.
                self.workspace = Workspace::new(&self.settings);
                self.onboarding = None;
                if open_project {
                    self.workspace.open_dialog(ctx, &mut self.settings);
                }
            }
            return;
        }

        let request = self.workspace.show(ctx, &mut self.settings, self.printer.as_ref(), &p, &self.nuk);
        match request {
            Some(Request::RerunOnboarding) => self.onboarding = Some(Onboarding::new(&self.settings)),
            Some(Request::Connect(cfg)) => self.printer = Some(Printer::connect(cfg, ctx.clone())),
            Some(Request::Disconnect) => self.printer = None,
            None => {}
        }
    }
}

impl PolarApp {
    fn step_snapshot(&mut self, ctx: &egui::Context) {
        let Some(snap) = &mut self.snapshot else { return };
        snap.frames += 1;
        ctx.request_repaint();
        if snap.frames == 60 && !snap.requested {
            snap.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let shot = ctx.input(|i| {
            i.raw.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = shot {
            let [w, h] = image.size;
            let mut pixmap = tiny_skia::Pixmap::new(w as u32, h as u32).expect("pixmap");
            for (dst, src) in pixmap.pixels_mut().iter_mut().zip(image.pixels.iter()) {
                let [r, g, b, a] = src.to_array();
                *dst = tiny_skia::PremultipliedColorU8::from_rgba(r, g, b, a).unwrap_or(tiny_skia::PremultipliedColorU8::TRANSPARENT);
            }
            let _ = pixmap.save_png(&snap.path);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub fn run() -> eframe::Result {
    let icon = render_icon(256, crate::ui::mascot::ICON_SCARF, true);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("PolarCAD")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 640.0])
            .with_icon(egui::IconData { rgba: icon.data().to_vec(), width: 256, height: 256 }),
        ..Default::default()
    };
    eframe::run_native("PolarCAD", options, Box::new(|cc| Ok(Box::new(PolarApp::new(cc)))))
}

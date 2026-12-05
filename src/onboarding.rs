//! First-run setup, step for step the same flow as Prism's onboarding.

use crate::bambu::{ConnState, Printer, PrinterModel};
use crate::settings::Settings;
use crate::ui::confetti::Confetti;
use crate::ui::icons::{self, Icon};
use crate::ui::mascot::{Animator, Mood};
use crate::ui::theme::{self, Accent, Palette};
use crate::ui::widgets::{self, chunky, OptionCard};
use egui::{pos2, vec2, Rect, RichText, Sense, Stroke, Ui, UiBuilder};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Step {
    Welcome,
    Intro,
    Intents,
    Experience,
    Printer,
    Connect,
    Accent,
    Finale,
}

const STEPS: [Step; 8] = [
    Step::Welcome,
    Step::Intro,
    Step::Intents,
    Step::Experience,
    Step::Printer,
    Step::Connect,
    Step::Accent,
    Step::Finale,
];

pub enum Outcome {
    /// Setup finished; open the workspace, optionally with a file dialog.
    Done { open_project: bool },
}

pub struct Onboarding {
    step: Step,
    forward: bool,
    changed_at: Option<f64>,
    intents: BTreeSet<&'static str>,
    experience: Option<&'static str>,
    /// None = not answered, Some(None) = no Bambu printer.
    model: Option<Option<PrinterModel>>,
    host: String,
    serial: String,
    code: String,
    test: Option<Printer>,
    confetti: Confetti,
    finale_at: Option<f64>,
}

impl Onboarding {
    pub fn new(settings: &Settings) -> Self {
        Self {
            step: Step::Welcome,
            forward: true,
            changed_at: None,
            intents: BTreeSet::new(),
            experience: None,
            model: None,
            host: settings.printer.host.clone(),
            serial: settings.printer.serial.clone(),
            code: settings.printer.access_code.clone(),
            test: None,
            confetti: Confetti::new(90),
            finale_at: None,
        }
    }

    /// Jump straight to a step, with sample answers filled in (snapshots).
    pub fn demo(&mut self, index: usize) {
        self.intents.insert("parts");
        self.intents.insert("gifts");
        self.experience = Some("basics");
        self.model = Some(Some(PrinterModel::P1S));
        self.step = STEPS[index.min(STEPS.len() - 1)];
        self.changed_at = Some(-10.0);
    }

    /// The tested printer connection, handed to the app so it stays live.
    pub fn take_printer(&mut self) -> Option<Printer> {
        self.test.take()
    }

    fn skip(&self, step: Step) -> bool {
        step == Step::Connect && !matches!(self.model, Some(Some(_)))
    }

    fn index(&self) -> usize {
        STEPS.iter().position(|s| *s == self.step).unwrap()
    }

    fn progress(&self) -> f32 {
        let last = STEPS.iter().rposition(|s| *s != Step::Finale && !self.skip(*s)).unwrap() as f32;
        ((self.index() as f32 - 1.0) / (last - 1.0)).clamp(0.0, 1.0)
    }

    fn go(&mut self, step: Step) {
        self.forward = step > self.step;
        self.step = step;
        self.changed_at = None;
        if step == Step::Finale {
            self.confetti.restart();
            self.finale_at = None;
        }
    }

    fn next(&mut self) {
        let mut i = self.index() + 1;
        while i < STEPS.len() - 1 && self.skip(STEPS[i]) {
            i += 1;
        }
        self.go(STEPS[i]);
    }

    fn back(&mut self) {
        if self.index() == 0 {
            return;
        }
        let mut i = self.index() - 1;
        while i > 0 && self.skip(STEPS[i]) {
            i -= 1;
        }
        self.go(STEPS[i]);
    }

    fn save_into(&self, settings: &mut Settings) {
        settings.intents = self.intents.iter().map(|s| s.to_string()).collect();
        settings.experience = self.experience.map(str::to_owned);
        settings.has_bambu = self.model.map(|m| m.is_some());
        if let Some(Some(model)) = self.model {
            settings.printer.model = Some(model);
            settings.printer.name = format!("Bambu Lab {}", model.name());
            settings.printer.host = self.host.trim().to_owned();
            settings.printer.serial = self.serial.trim().to_uppercase();
            settings.printer.access_code = self.code.trim().to_owned();
        }
        settings.onboarded = true;
    }

    pub fn show(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette, nuk: &Animator) -> Option<Outcome> {
        let now = ui.input(|i| i.time);
        let changed = *self.changed_at.get_or_insert(now);
        let t = (((now - changed) / 0.36) as f32).clamp(0.0, 1.0);
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        // Slide in from the side we are heading to, like Prism.
        let ease = 1.0 - (1.0 - t).powi(3);
        let dx = (1.0 - ease) * 0.18 * ui.max_rect().width() * if self.forward { 1.0 } else { -1.0 };
        let full = ui.max_rect();
        let mut outcome = None;
        ui.scope_builder(UiBuilder::new().max_rect(full.translate(vec2(dx, 0.0))), |ui| {
            ui.multiply_opacity(ease);
            outcome = match self.step {
                Step::Welcome => self.welcome(ui, settings, p, nuk),
                Step::Finale => self.finale(ui, settings, p, nuk),
                _ => {
                    self.lesson(ui, settings, p, nuk);
                    None
                }
            };
        });
        outcome
    }

    fn welcome(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette, nuk: &Animator) -> Option<Outcome> {
        let rect = ui.max_rect();
        let col = column(rect, 560.0, 24.0);
        let mut out = None;
        ui.scope_builder(UiBuilder::new().max_rect(col), |ui| {
            let h = col.height();
            ui.add_space((h * 0.2 - 40.0).max(16.0));
            let (r, _) = ui.allocate_exact_size(vec2(col.width(), 170.0), Sense::hover());
            nuk.paint(ui, Rect::from_center_size(r.center(), vec2(170.0, 170.0)), Mood::Happy, p.accent);
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("PolarCAD").font(theme::heavy(44.0)).color(p.label));
                ui.add_space(2.0);
                ui.label(
                    RichText::new("Design it. Print it.\nCAD that's cool to use.")
                        .font(theme::regular(19.0))
                        .color(p.secondary_label),
                );
            });
            let used = ui.min_rect().height();
            ui.add_space((h - used - 150.0).max(24.0));
            if chunky("Get started").show(ui, p).clicked() {
                self.next();
            }
            ui.add_space(8.0);
            if chunky("Skip setup").outline().show(ui, p).clicked() {
                self.save_into(settings);
                out = Some(Outcome::Done { open_project: false });
            }
        });
        out
    }

    fn lesson(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette, nuk: &Animator) {
        let full = ui.max_rect();
        let top = Rect::from_min_size(full.min, vec2(full.width(), 64.0));
        let footer_h = if self.step == Step::Connect { 160.0 } else { 96.0 };
        let bottom = Rect::from_min_max(pos2(full.min.x, full.max.y - footer_h), full.max);
        let middle = Rect::from_min_max(pos2(full.min.x, top.max.y), pos2(full.max.x, bottom.min.y));

        // Header: back chevron and the progress bar.
        let head = column(top, 560.0, 12.0);
        ui.scope_builder(UiBuilder::new().max_rect(head), |ui| {
            ui.horizontal_centered(|ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                let c = r.center();
                let col = if resp.hovered() { p.label } else { p.grey };
                ui.painter().line_segment([c + vec2(4.0, -9.0), c + vec2(-5.0, 0.0)], Stroke::new(3.0_f32, col));
                ui.painter().line_segment([c + vec2(-5.0, 0.0), c + vec2(4.0, 9.0)], Stroke::new(3.0_f32, col));
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.back();
                }
                ui.add_space(6.0);
                widgets::progress_track(ui, p, egui::Id::new("onboarding-progress"), self.progress());
            });
        });

        // Body.
        ui.scope_builder(UiBuilder::new().max_rect(middle), |ui| {
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let inner = column(Rect::from_min_size(ui.max_rect().min, vec2(middle.width(), 0.0)), 560.0, 20.0);
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    ui.add_space(inner.min.x - middle.min.x);
                    ui.vertical(|ui| {
                        ui.set_width(inner.width());
                        self.coach(ui, p, nuk);
                        ui.add_space(24.0);
                        self.body(ui, settings, p);
                        ui.add_space(24.0);
                    });
                });
            });
        });

        // Footer with a top border and the main action.
        ui.painter().line_segment(
            [pos2(full.min.x, bottom.min.y), pos2(full.max.x, bottom.min.y)],
            Stroke::new(2.0_f32, p.card_border),
        );
        let foot = column(bottom.shrink2(vec2(0.0, 16.0)), 560.0, 20.0);
        ui.scope_builder(UiBuilder::new().max_rect(foot), |ui| self.primary_action(ui, p));
    }

    fn coach(&self, ui: &mut Ui, p: &Palette, nuk: &Animator) {
        let model_name = match self.model {
            Some(Some(m)) => m.name(),
            _ => "printer",
        };
        let connect_line = format!("Let's connect your {model_name}. Everything stays on your own network.");
        let (line, mood): (&str, Mood) = match self.step {
            Step::Intro => ("Hi, I'm Nuk! I'll get you from idea to print in under a minute.", Mood::Happy),
            Step::Intents => ("What do you want to make?", Mood::Curious),
            Step::Experience => ("How much CAD have you done before?", Mood::Curious),
            Step::Printer => ("Which Bambu Lab printer do you have?", Mood::Happy),
            Step::Connect => (connect_line.as_str(), Mood::Wink),
            Step::Accent => ("Pick a color. I'll wear it as my scarf!", Mood::Excited),
            _ => ("", Mood::Happy),
        };
        if self.step == Step::Intro {
            ui.add_space(12.0);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 170.0), Sense::hover());
            nuk.paint(ui, Rect::from_center_size(r.center(), vec2(170.0, 170.0)), mood, p.accent);
            ui.add_space(20.0);
            widgets::speech_bubble(ui, p, line);
            return;
        }
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(92.0, 92.0), Sense::hover());
            nuk.paint(ui, r, mood, p.accent);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.add_space(10.0);
                widgets::speech_bubble(ui, p, line);
            });
        });
    }

    fn body(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette) {
        match self.step {
            Step::Intro => {
                fact(ui, p, Icon::Cube, theme::hex(0x30B0C7), "Shapes that become parts", "Snap boxes, cylinders and more together, measured in real millimetres.");
                fact(ui, p, Icon::Printer, theme::hex(0x34C759), "Bambu Lab built in", "Watch your printer and start prints right from PolarCAD.");
                fact(ui, p, Icon::Lock, theme::hex(0xFF9500), "Yours to keep", "Projects are plain files on your computer. No account, no cloud.");
            }
            Step::Intents => {
                widgets::caption(ui, p, "Pick as many as you like.");
                ui.add_space(4.0);
                let options: [(&str, &str, Icon, u32); 5] = [
                    ("parts", "Functional parts", Icon::Tool, 0x007AFF),
                    ("gifts", "Gifts and toys", Icon::Gift, 0xFF2D55),
                    ("prototypes", "Prototypes", Icon::Bulb, 0xFF9500),
                    ("props", "Cosplay and props", Icon::Star, 0xAF52DE),
                    ("curious", "Just curious", Icon::Sparkles, 0x30B0C7),
                ];
                for (id, title, icon, color) in options {
                    let on = self.intents.contains(id);
                    if OptionCard::new(title).glyph(icon, theme::hex(color)).check().selected(on).show(ui, p).clicked()
                        && !self.intents.remove(id) {
                            self.intents.insert(id);
                        }
                    ui.add_space(4.0);
                }
            }
            Step::Experience => {
                let options = [
                    ("new", "I'm brand new", "Never made a 3D model", 1u8),
                    ("basics", "I know the basics", "I've played with Tinkercad or similar", 2),
                    ("regular", "I use CAD regularly", "Fusion, Onshape or FreeCAD are familiar", 3),
                    ("pro", "It's my job", "I design parts for a living", 4),
                ];
                for (id, title, sub, bars) in options {
                    if OptionCard::new(title).subtitle(sub).bars(bars).selected(self.experience == Some(id)).show(ui, p).clicked() {
                        self.experience = Some(id);
                    }
                    ui.add_space(4.0);
                }
            }
            Step::Printer => {
                for model in PrinterModel::ALL {
                    let mut card = OptionCard::new(model.name()).subtitle(model.blurb()).glyph(Icon::Printer, p.accent);
                    if model == PrinterModel::P1S {
                        card = card.pill("Popular");
                    }
                    if card.selected(self.model == Some(Some(model))).show(ui, p).clicked() {
                        self.model = Some(Some(model));
                    }
                    ui.add_space(4.0);
                }
                if OptionCard::new("No Bambu printer yet")
                    .subtitle("You can still design and export STL or 3MF files")
                    .glyph(Icon::Cube, theme::hex(0x8E8E93))
                    .selected(self.model == Some(None))
                    .show(ui, p)
                    .clicked()
                {
                    self.model = Some(None);
                }
            }
            Step::Connect => self.connect_form(ui, p),
            Step::Accent => accent_grid(ui, settings, p),
            _ => {}
        }
    }

    fn connect_form(&mut self, ui: &mut Ui, p: &Palette) {
        let label = |ui: &mut Ui, text: &str| {
            ui.label(RichText::new(text).font(theme::bold(14.0)).color(p.secondary_label));
        };
        label(ui, "IP ADDRESS");
        widgets::text_field(ui, p, &mut self.host, "192.168.1.50", false);
        ui.add_space(6.0);
        label(ui, "SERIAL NUMBER");
        widgets::text_field(ui, p, &mut self.serial, "01S00C123456789", false);
        ui.add_space(6.0);
        label(ui, "ACCESS CODE");
        widgets::text_field(ui, p, &mut self.code, "8 characters", true);
        ui.add_space(14.0);

        if let Some(printer) = &self.test {
            let (dot, text) = match printer.state() {
                ConnState::Connecting => (theme::WARNING, "Connecting…".to_owned()),
                ConnState::Connected => {
                    let s = printer.status();
                    (theme::SUCCESS, format!("Connected. Your printer says: {}", s.friendly_state()))
                }
                ConnState::Failed(e) => (theme::DANGER, e),
                ConnState::Disconnected => (p.grey, "Not connected".to_owned()),
            };
            ui.horizontal_wrapped(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 18.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, dot);
                ui.label(RichText::new(text).font(theme::bold(15.0)).color(p.label));
            });
            ui.add_space(10.0);
        }

        widgets::card(ui, p, |ui| {
            ui.label(RichText::new("Where do I find these?").font(theme::heavy(17.0)).color(p.label));
            ui.add_space(4.0);
            for (icon, text) in [
                (Icon::Globe, "IP address and access code: on the printer, open Settings, then Network (WLAN on the A1 series)."),
                (Icon::Tag, "Serial number: Settings, then Device. It is also on a sticker on the back."),
                (Icon::Unlock, "To start prints from here, newer firmware needs LAN Only Mode and Developer Mode turned on."),
            ] {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                    icons::paint(ui.painter(), r, icon, p.accent);
                    ui.add(egui::Label::new(RichText::new(text).font(theme::regular(15.0)).color(p.secondary_label)).wrap());
                });
            }
        });
    }

    fn connected(&self) -> bool {
        self.test.as_ref().map(|t| t.state() == ConnState::Connected).unwrap_or(false)
    }

    fn primary_action(&mut self, ui: &mut Ui, p: &Palette) {
        match self.step {
            Step::Intents => {
                if chunky("Continue").enabled(!self.intents.is_empty()).show(ui, p).clicked() {
                    self.next();
                }
            }
            Step::Experience => {
                if chunky("Continue").enabled(self.experience.is_some()).show(ui, p).clicked() {
                    self.next();
                }
            }
            Step::Printer => {
                if chunky("Continue").enabled(self.model.is_some()).show(ui, p).clicked() {
                    self.next();
                }
            }
            Step::Connect => {
                let filled = !self.host.trim().is_empty() && !self.serial.trim().is_empty() && !self.code.trim().is_empty();
                if self.connected() {
                    if chunky("Continue").show(ui, p).clicked() {
                        self.next();
                    }
                } else {
                    let busy = self.test.as_ref().map(|t| t.state() == ConnState::Connecting).unwrap_or(false);
                    let label = if busy { "Connecting…" } else { "Connect" };
                    if chunky(label).enabled(filled && !busy).show(ui, p).clicked() {
                        let cfg = crate::bambu::PrinterConfig {
                            model: self.model.flatten(),
                            name: String::new(),
                            host: self.host.trim().to_owned(),
                            serial: self.serial.trim().to_uppercase(),
                            access_code: self.code.trim().to_owned(),
                        };
                        self.test = Some(Printer::connect(cfg, ui.ctx().clone()));
                    }
                }
                ui.add_space(8.0);
                if !self.connected() && chunky("Set up later").outline().show(ui, p).clicked() {
                    self.test = None;
                    self.next();
                }
            }
            Step::Accent => {
                if chunky("Looks great").show(ui, p).clicked() {
                    self.next();
                }
            }
            _ => {
                if chunky("Continue").show(ui, p).clicked() {
                    self.next();
                }
            }
        }
    }

    fn finale(&mut self, ui: &mut Ui, settings: &mut Settings, p: &Palette, nuk: &Animator) -> Option<Outcome> {
        let now = ui.input(|i| i.time);
        let start = *self.finale_at.get_or_insert(now);
        let rect = ui.max_rect();
        let col = column(rect, 560.0, 24.0);
        let mut out = None;
        ui.scope_builder(UiBuilder::new().max_rect(col), |ui| {
            let h = col.height();
            ui.add_space((h * 0.14 - 20.0).max(12.0));
            let (r, _) = ui.allocate_exact_size(vec2(col.width(), 150.0), Sense::hover());
            nuk.paint(ui, Rect::from_center_size(r.center(), vec2(150.0, 150.0)), Mood::Excited, p.accent);
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("You're all set!").font(theme::heavy(32.0)).color(p.accent));
                ui.label(
                    RichText::new("Let's make something cool.")
                        .font(theme::regular(17.0))
                        .color(p.secondary_label),
                );
            });
            ui.add_space(24.0);
            let printer = match self.model {
                Some(Some(m)) => m.name().to_owned(),
                _ => "None yet".to_owned(),
            };
            let level = match self.experience {
                Some("basics") => "Basics",
                Some("regular") => "Regular",
                Some("pro") => "Pro",
                _ => "Starter",
            };
            let elapsed = (now - start) as f32;
            ui.columns(3, |cols| {
                widgets::stat_tile(&mut cols[0], p, "Printer", &printer, Icon::Printer, theme::hex(0x007AFF), elapsed / 0.52);
                widgets::stat_tile(&mut cols[1], p, "Level", level, Icon::Chart, theme::hex(0xFF9500), (elapsed - 0.12) / 0.52);
                widgets::stat_tile(&mut cols[2], p, "Color", settings.accent.name(), Icon::Palette, p.accent, (elapsed - 0.24) / 0.52);
            });
            if elapsed < 1.0 {
                ui.ctx().request_repaint();
            }
            let used = ui.min_rect().height();
            ui.add_space((h - used - 150.0).max(24.0));
            if chunky("Start designing").show(ui, p).clicked() {
                self.save_into(settings);
                out = Some(Outcome::Done { open_project: false });
            }
            ui.add_space(8.0);
            if chunky("Open a project").outline().show(ui, p).clicked() {
                self.save_into(settings);
                out = Some(Outcome::Done { open_project: true });
            }
        });
        self.confetti.paint(ui.ctx(), rect);
        out
    }
}

/// A centred column at most `max` wide, with side padding.
pub fn column(rect: Rect, max: f32, pad: f32) -> Rect {
    let w = (rect.width() - pad * 2.0).min(max).max(10.0);
    Rect::from_min_size(pos2(rect.center().x - w / 2.0, rect.min.y), vec2(w, rect.height()))
}

fn fact(ui: &mut Ui, p: &Palette, icon: Icon, color: egui::Color32, title: &str, body: &str) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            widgets::glyph(ui, icon, color, 44.0);
        });
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(title).font(theme::bold(17.0)).color(p.label));
            ui.label(RichText::new(body).font(theme::regular(15.0)).color(p.secondary_label));
        });
    });
    ui.add_space(10.0);
}

fn accent_grid(ui: &mut Ui, settings: &mut Settings, p: &Palette) {
    let size = 64.0;
    let gap = 18.0;
    let per_row = (((ui.available_width() + gap) / (size + gap)).floor() as usize).clamp(1, 5);
    for row in Accent::ALL.chunks(per_row) {
        let row_w = row.len() as f32 * size + (row.len() as f32 - 1.0) * gap;
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), size + 6.0), Sense::hover());
        let mut x = r.center().x - row_w / 2.0;
        for accent in row {
            let cell = Rect::from_min_size(pos2(x, r.min.y), vec2(size, size));
            let resp = ui.interact(cell, ui.id().with(accent.name()), Sense::click());
            let color = accent.color(p.dark);
            let selected = settings.accent == *accent;
            let painter = ui.painter();
            let inner = if selected { cell.shrink(6.0) } else { cell };
            if selected {
                painter.circle_stroke(cell.center(), size / 2.0 - 1.5, Stroke::new(3.0_f32, color));
            }
            painter.circle_filled(inner.center() + vec2(0.0, 3.0), inner.width() / 2.0, theme::lip(color));
            painter.circle_filled(inner.center(), inner.width() / 2.0, color);
            if selected {
                widgets::check_mark(painter, inner.center(), 9.0, theme::on_color(color));
            }
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(accent.name()).clicked() {
                settings.accent = *accent;
            }
            x += size + gap;
        }
        ui.add_space(gap - 6.0);
    }
    ui.add_space(6.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(settings.accent.name())
                .font(theme::heavy(17.0))
                .color(settings.accent.color(p.dark)),
        );
    });
}

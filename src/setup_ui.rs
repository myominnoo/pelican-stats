//! First-start screen for the private R (docs/TASKS.md, A9): status, Install, Install from file,
//! progress. Work runs on a background thread; the window keeps drawing.

use crate::{download, runtime};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq)]
enum Step { Idle, Working(String, f32), Done, Failed(String) }

pub struct Setup {
    root: PathBuf,
    pin: Result<runtime::RPin, String>,
    status: Option<runtime::RStatus>,
    step: Arc<Mutex<Step>>,
    open: bool,
    confirm_reset: bool,
}

impl Setup {
    pub fn new() -> Self {
        let mut s = Setup { root: runtime::default_root(), pin: runtime::RPin::shipped(), status: None, step: Arc::new(Mutex::new(Step::Idle)), open: false, confirm_reset: false };
        s.refresh();
        s.open = !s.ready();
        s
    }

    fn refresh(&mut self) { self.status = self.pin.as_ref().ok().map(|p| runtime::detect(&self.root, p)); }
    fn ready(&self) -> bool { matches!(self.status, Some(runtime::RStatus::Found(_))) }
    fn version(&self) -> String { self.pin.as_ref().map(|p| p.r_version.clone()).unwrap_or_else(|_| "?".into()) }
    fn home(&self) -> PathBuf { runtime::r_home(&self.root, &self.version()) }
    pub fn open(&mut self) { self.open = true; }

    /// Delete the whole private runtime folder (R, its packages, downloads) so setup starts again.
    fn reset(&mut self) {
        let result = match std::fs::remove_dir_all(&self.root) {
            Ok(()) => Step::Idle,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Step::Idle,
            Err(e) => Step::Failed(format!("could not delete {}: {e}", self.root.display())),
        };
        *self.step.lock().unwrap() = result;
        self.refresh();
    }

    /// Status-bar text, its tooltip, and whether R is ready.
    pub fn status_line(&self) -> (String, String, bool) {
        let tip = format!("Pelican Stats uses its own R only, here:\n{}\nClick to open R setup.", self.home().display());
        let text = match (&self.pin, &self.status) {
            (Err(_), _) | (_, None) => "R: pin error".to_string(),
            (_, Some(runtime::RStatus::Found(v))) => format!("R {v}: ready"),
            (_, Some(runtime::RStatus::Missing)) => format!("R {}: not installed", self.version()),
            (_, Some(runtime::RStatus::WrongVersion(v))) => format!("R {v}: wrong version (needs {})", self.version()),
        };
        (text, tip, self.ready())
    }

    fn start(&self, ctx: &egui::Context, file: Option<PathBuf>) {
        let Ok(pin) = self.pin.clone() else { return };
        let (root, step, ctx) = (self.root.clone(), self.step.clone(), ctx.clone());
        let set = move |s: Step| { *step.lock().unwrap() = s; ctx.request_repaint(); };
        set(Step::Working("Starting…".into(), 0.0));
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                if let Some(f) = file {
                    set(Step::Working("Checking and installing the file…".into(), 0.9));
                    return runtime::install_from_file(&f, &root, &pin).map(|_| ());
                }
                let installer = match runtime::choose_source(&pin, runtime::shipped_dir().as_deref())? {
                    runtime::Source::Shipped(p) => p,
                    runtime::Source::Download(d) => {
                        let dest = root.join("downloads").join(d.url.rsplit('/').next().unwrap_or("R-installer"));
                        download::fetch(&d, &dest, &mut |done, total| {
                            let f = total.map(|t| done as f32 / t.max(1) as f32).unwrap_or(0.0) * 0.85;
                            set(Step::Working(format!("Downloading R… {:.0} MB", done as f64 / 1e6), f));
                        })?
                    }
                };
                set(Step::Working("Installing R…".into(), 0.9));
                runtime::install_pkg(&installer, &root, &pin.r_version).map(|_| ())
            })();
            set(match result { Ok(()) => Step::Done, Err(e) => Step::Failed(e) });
        });
    }

    pub fn show(&mut self, ctx: &egui::Context) {
        let step = self.step.lock().unwrap().clone();
        if step == Step::Done { self.refresh(); *self.step.lock().unwrap() = Step::Idle; }
        if !self.open { return; }
        let pl = crate::pal(ctx);
        let busy = matches!(step, Step::Working(..));
        let (text, _, ok) = self.status_line();
        let mut close = false;
        let width = ctx.screen_rect().width().min(560.0) - 48.0;

        // Same chrome as the Settings dialog: dimmed window, centred card, header with ×.
        egui::Area::new(egui::Id::new("setup-dim")).order(egui::Order::Foreground).fixed_pos(ctx.screen_rect().min).show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click());
            ui.painter().rect_filled(rect, 0.0, egui::Color32::from_black_alpha(135));
            if resp.clicked() && !busy { close = true; }
        });
        egui::Area::new(egui::Id::new("setup-dialog")).order(egui::Order::Foreground).anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO).show(ctx, |ui| {
            egui::Frame::none().fill(pl.card).stroke(egui::Stroke::new(1.0, pl.line)).rounding(8.0).shadow(ctx.style().visuals.window_shadow).show(ui, |ui| {
                ui.set_width(width);
                ui.allocate_ui_with_layout(egui::vec2(width, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(24.0);
                    ui.label(RichText::new("Set up R").font(crate::bold(crate::TITLE_TYPE)).color(pl.txt));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(16.0);
                        if ui.add_enabled(!busy, egui::Button::new(RichText::new("×").size(crate::TITLE_TYPE).color(pl.quiet)).frame(false).min_size(egui::vec2(crate::TITLE_CONTROL_HEIGHT, crate::TITLE_CONTROL_HEIGHT))).on_hover_text("Close").clicked() { close = true; }
                    });
                });
                ui.separator();
                egui::Frame::none().inner_margin(egui::Margin::symmetric(24.0, 16.0)).show(ui, |ui| {
                    ui.label(RichText::new("Pelican Stats does its statistics with its own private copy of R. Your own R, if any, is not used.").color(pl.quiet));
                    ui.add_space(12.0);
                    egui::Frame::none().fill(pl.res_bg).stroke(egui::Stroke::new(1.0, pl.line)).rounding(8.0).inner_margin(12.0).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 4.0, if ok { pl.success } else { pl.quiet });
                            ui.label(RichText::new(text).font(crate::bold(crate::TYPE_BODY)).color(pl.txt));
                        });
                        ui.label(RichText::new(self.home().display().to_string()).size(crate::TYPE_BODY).color(pl.quiet));
                    });
                    match &step {
                        Step::Working(msg, f) => { ui.add_space(12.0); ui.add(egui::ProgressBar::new(*f).text(msg.as_str()).fill(pl.accent).animate(true)); }
                        Step::Failed(e) => { ui.add_space(12.0); ui.label(RichText::new(format!("Could not install R: {e}")).color(pl.err)); }
                        _ => {}
                    }
                });
                ui.separator();
                egui::Frame::none().inner_margin(egui::Margin::symmetric(24.0, 12.0)).show(ui, |ui| {
                    if self.confirm_reset {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Delete the private R, its packages and downloads?").color(pl.err));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::Button::new(RichText::new("Delete").color(egui::Color32::WHITE)).fill(pl.err)).clicked() { self.reset(); self.confirm_reset = false; }
                                if ui.button("Cancel").clicked() { self.confirm_reset = false; }
                            });
                        });
                        return;
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::Button::new(if ok { "Close" } else { "Later" })).clicked() { close = true; }
                        if ui.add_enabled(!busy && self.root.exists(), egui::Button::new("Reset…"))
                            .on_hover_text(format!("Delete the private R, its packages and downloads, then set up again:\n{}", self.root.display())).clicked() {
                            self.confirm_reset = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_enabled_ui(!busy && !ok, |ui| {
                                let label = if matches!(step, Step::Failed(_)) { "Try again" } else { "Install R" };
                                let primary = egui::Button::new(RichText::new(label).color(egui::Color32::WHITE)).fill(pl.accent);
                                if ui.add(primary).on_hover_text("Use the copy in the app, or download the pinned R and check it").clicked() { self.start(ctx, None); }
                                if ui.button("Install from file…").on_hover_text("For computers without internet").clicked() {
                                    if let Some(f) = rfd::FileDialog::new().add_filter("R installer", &["pkg", "exe"]).pick_file() { self.start(ctx, Some(f)); }
                                }
                            });
                        });
                    });
                });
            });
        });
        if close { self.open = false; }
    }
}

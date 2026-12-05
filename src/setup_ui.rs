//! Private R setup, shown in Settings → R (docs/TASKS.md, A9): status, Install, Install from file,
//! Reset, progress. Work runs on a background thread; the window keeps drawing.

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
    confirm_reset: bool,
}

impl Setup {
    pub fn new() -> Self {
        let mut s = Setup { root: runtime::default_root(), pin: runtime::RPin::shipped(), status: None, step: Arc::new(Mutex::new(Step::Idle)), confirm_reset: false };
        s.refresh();
        s
    }

    fn refresh(&mut self) { self.status = self.pin.as_ref().ok().map(|p| runtime::detect(&self.root, p)); }
    pub fn ready(&self) -> bool { matches!(self.status, Some(runtime::RStatus::Found(_))) }
    fn version(&self) -> String { self.pin.as_ref().map(|p| p.r_version.clone()).unwrap_or_else(|_| "?".into()) }
    fn home(&self) -> PathBuf { runtime::r_home(&self.root, &self.version()) }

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
        let tip = format!("Pelican Stats uses its own R only, here:\n{}\nClick to open Settings → Runtime.", self.home().display());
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

    /// Call every frame: picks up a finished install.
    pub fn poll(&mut self) {
        let done = *self.step.lock().unwrap() == Step::Done;
        if done { self.refresh(); *self.step.lock().unwrap() = Step::Idle; }
    }

    /// The R setup content for the Settings page.
    pub fn panel(&mut self, ui: &mut egui::Ui, pl: crate::Pal) {
        let ctx = ui.ctx().clone();
        let step = self.step.lock().unwrap().clone();
        let busy = matches!(step, Step::Working(..));
        let (text, _, ok) = self.status_line();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, if ok { pl.success } else { pl.quiet });
            ui.label(RichText::new(text).font(crate::bold(crate::TYPE_BODY)).color(pl.txt));
        });
        ui.label(RichText::new(self.home().display().to_string()).size(crate::TYPE_SMALL).color(pl.quiet));
        match &step {
            Step::Working(msg, f) => { ui.add_space(8.0); ui.add(egui::ProgressBar::new(*f).text(msg.as_str()).fill(pl.accent).animate(true)); }
            Step::Failed(e) => { ui.add_space(8.0); ui.label(RichText::new(format!("Could not install R: {e}")).color(pl.err)); }
            _ => {}
        }
        ui.add_space(12.0);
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
            ui.add_enabled_ui(!busy && !ok, |ui| {
                let label = if matches!(step, Step::Failed(_)) { "Try again" } else { "Install R" };
                let primary = egui::Button::new(RichText::new(label).font(crate::bold(crate::TYPE_BODY)).color(egui::Color32::WHITE)).fill(crate::BRAND).stroke(egui::Stroke::NONE).min_size(egui::vec2(84.0, crate::CONTROL_HEIGHT));
                if ui.add(primary).on_hover_text("Use the copy in the app, or download the pinned R and check it").clicked() { self.start(&ctx, None); }
                if ui.button("Install from file…").on_hover_text("For computers without internet").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("R installer", &["pkg", "exe"]).pick_file() { self.start(&ctx, Some(f)); }
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!busy && self.root.exists(), egui::Button::new("Reset…"))
                    .on_hover_text(format!("Delete the private R, its packages and downloads, then set up again:\n{}", self.root.display())).clicked() {
                    self.confirm_reset = true;
                }
            });
        });
    }
}

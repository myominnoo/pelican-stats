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
}

impl Setup {
    pub fn new() -> Self {
        let mut s = Setup { root: runtime::default_root(), pin: runtime::RPin::shipped(), status: None, step: Arc::new(Mutex::new(Step::Idle)), open: false };
        s.refresh();
        s.open = !s.ready();
        s
    }

    fn refresh(&mut self) { self.status = self.pin.as_ref().ok().map(|p| runtime::detect(&self.root, p)); }
    fn ready(&self) -> bool { matches!(self.status, Some(runtime::RStatus::Found(_))) }
    fn version(&self) -> String { self.pin.as_ref().map(|p| p.r_version.clone()).unwrap_or_else(|_| "?".into()) }
    fn home(&self) -> PathBuf { runtime::r_home(&self.root, &self.version()) }
    pub fn open(&mut self) { self.open = true; }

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
        let busy = matches!(step, Step::Working(..));
        let mut keep = true;
        egui::Window::new("Set up R").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).fixed_size([420.0, 0.0]).show(ctx, |ui| {
            ui.label("Pelican Stats does its statistics with its own private copy of R. Your own R, if any, is not used.");
            ui.add_space(8.0);
            let (text, _, ok) = self.status_line();
            ui.label(RichText::new(format!("Status: {text}")).strong().color(if ok { egui::Color32::from_rgb(0x12, 0x75, 0x36) } else { ui.visuals().text_color() }));
            ui.label(RichText::new(self.home().display().to_string()).small().weak());
            ui.add_space(8.0);
            match &step {
                Step::Working(msg, f) => { ui.add(egui::ProgressBar::new(*f).text(msg.as_str()).animate(true)); }
                Step::Failed(e) => { ui.colored_label(ui.visuals().error_fg_color, format!("Could not install R: {e}")); }
                _ => {}
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy && !ok, |ui| {
                    let label = if matches!(step, Step::Failed(_)) { "Try again" } else { "Install R" };
                    if ui.button(label).on_hover_text("Use the copy in the app, or download the pinned R and check it").clicked() { self.start(ctx, None); }
                    if ui.button("Install from file…").on_hover_text("For computers without internet").clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("R installer", &["pkg", "exe"]).pick_file() { self.start(ctx, Some(f)); }
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add_enabled(!busy, egui::Button::new(if ok { "Close" } else { "Later" })).clicked() { keep = false; }
                });
            });
        });
        if !keep { self.open = false; }
    }
}

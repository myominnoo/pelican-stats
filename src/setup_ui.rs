//! Private R setup, shown in Settings → R (docs/TASKS.md, A9): status, Install, Install from file,
//! Reset, the locked add-ons (task B4), progress. Work runs on a background thread; the window keeps drawing.

use crate::{download, packages, rbridge, runtime};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq)]
enum Step { Idle, Working(String, f32), Done, Failed(String) }

pub struct Setup {
    root: PathBuf,
    pin: Result<runtime::RPin, String>,
    status: Option<runtime::RStatus>,
    lock: Result<packages::Lock, String>,
    /// Locked add-ons that are missing or the wrong version in the private library.
    pkgs: Vec<packages::Problem>,
    step: Arc<Mutex<Step>>,
    confirm_reset: bool,
}

impl Setup {
    pub fn new() -> Self {
        let mut s = Setup { root: runtime::default_root(), pin: runtime::RPin::shipped(), status: None, lock: packages::Lock::shipped(), pkgs: vec![], step: Arc::new(Mutex::new(Step::Idle)), confirm_reset: false };
        s.refresh();
        s
    }

    fn refresh(&mut self) {
        self.status = self.pin.as_ref().ok().map(|p| runtime::detect(&self.root, p));
        self.pkgs = match &self.lock { Ok(l) => packages::check(&self.library(), l), Err(e) => vec![packages::Problem::Missing(e.clone())] };
    }
    fn r_found(&self) -> bool { matches!(self.status, Some(runtime::RStatus::Found(_))) }
    /// R and every locked add-on are in place.
    pub fn ready(&self) -> bool { self.r_found() && self.pkgs.is_empty() }
    fn library(&self) -> PathBuf { rbridge::private_library(&self.root, &self.version()) }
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
            (_, Some(runtime::RStatus::Found(v))) if self.pkgs.is_empty() => format!("R {v}: ready"),
            (_, Some(runtime::RStatus::Found(v))) => format!("R {v}: {} add-ons to install", self.pkgs.len()),
            (_, Some(runtime::RStatus::Missing)) => format!("R {}: not installed", self.version()),
            (_, Some(runtime::RStatus::WrongVersion(v))) => format!("R {v}: wrong version (needs {})", self.version()),
        };
        (text, tip, self.ready())
    }

    /// Install R (unless it is there), then the locked add-ons, on a background thread.
    fn start(&self, ctx: &egui::Context, file: Option<PathBuf>) {
        let Ok(pin) = self.pin.clone() else { return };
        let Ok(lock) = self.lock.clone() else { return };
        let r_there = self.r_found();
        let root = self.root.clone();
        self.work(ctx, move |set| install_all(&root, &pin, &lock, r_there, file, &set));
    }
    /// Do one setup job on a background thread; the panel shows its progress.
    fn work(&self, ctx: &egui::Context, job: impl FnOnce(&dyn Fn(Step)) -> Result<(), String> + Send + 'static) {
        let (step, ctx) = (self.step.clone(), ctx.clone());
        let set = move |s: Step| { *step.lock().unwrap() = s; ctx.request_repaint(); };
        set(Step::Working("Starting…".into(), 0.0));
        std::thread::spawn(move || { let result = job(&set); set(match result { Ok(()) => Step::Done, Err(e) => Step::Failed(e) }); });
    }
}

/// R (unless it is there), then the locked add-ons.
fn install_all(root: &std::path::Path, pin: &runtime::RPin, lock: &packages::Lock, r_there: bool, file: Option<PathBuf>, set: &impl Fn(Step)) -> Result<(), String> {
    if !r_there { install_r(root, pin, file, set)?; }
    set(Step::Working(format!("Installing {} add-ons from the {} snapshot…", lock.packages.len(), lock.snapshot_date().unwrap_or("?")), 0.95));
    let home = runtime::r_home(root, &pin.r_version);
    packages::restore(&home, &rbridge::private_library(root, &pin.r_version), lock).map(|_| ())
}

/// `pelican-stats --setup [R installer]`: the first-start setup without a window (used by CI).
pub fn install_from_terminal(file: Option<PathBuf>) -> Result<(), String> {
    let (root, pin, lock) = (runtime::default_root(), runtime::RPin::shipped()?, packages::Lock::shipped()?);
    let there = matches!(runtime::detect(&root, &pin), runtime::RStatus::Found(_));
    install_all(&root, &pin, &lock, there, file, &|s| if let Step::Working(t, _) = s { println!("{t}") })
}

/// Quarto, the pinned program that makes reports and Word files. Large, so only when wanted.
fn install_quarto(root: &std::path::Path, set: &impl Fn(Step)) -> Result<(), String> {
    let pin = runtime::quarto_pin()?;
    let d = pin.for_this_platform().ok_or_else(|| format!("no Quarto pinned for {}", runtime::platform_key()))?;
    let dest = root.join("downloads").join(d.url.rsplit('/').next().unwrap_or("quarto"));
    let file = download::fetch(d, &dest, &mut |done, total| set(Step::Working(format!("Downloading the report tool (Quarto {})… {:.0} MB", pin.r_version, done as f64 / 1e6), total.map_or(0.0, |t| done as f32 / t.max(1) as f32) * 0.9)))?;
    set(Step::Working("Unpacking the report tool…".into(), 0.95));
    runtime::install_quarto(&file, root, &pin.r_version)?;
    let _ = std::fs::remove_file(&file);
    Ok(())
}
/// `pelican-stats --setup-reports`: the same without a window.
pub fn install_reports_from_terminal() -> Result<(), String> {
    let last = std::cell::Cell::new(-1);
    install_quarto(&runtime::default_root(), &|s| if let Step::Working(t, f) = s { let k = (f * 10.0) as i32; if last.replace(k) != k { println!("{t}"); } })
}

/// Install R from a file, the copy shipped in the app, or the pinned download.
fn install_r(root: &std::path::Path, pin: &runtime::RPin, file: Option<PathBuf>, set: &impl Fn(Step)) -> Result<(), String> {
        if let Some(f) = file {
            set(Step::Working("Checking and installing the file…".into(), 0.9));
            return runtime::install_from_file(&f, root, pin).map(|_| ());
        }
        let installer = match runtime::choose_source(pin, runtime::shipped_dir().as_deref())? {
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
        runtime::install_pkg(&installer, root, &pin.r_version).map(|_| ())
}

impl Setup {

    /// Call every frame: picks up a finished install (true once, when it finishes).
    pub fn poll(&mut self) -> bool {
        let done = *self.step.lock().unwrap() == Step::Done;
        if done { self.refresh(); *self.step.lock().unwrap() = Step::Idle; }
        done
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
        if let Ok(lock) = &self.lock {
            let n = lock.packages.len();
            let line = if self.pkgs.is_empty() { format!("Add-ons: all {n} installed (snapshot {})", lock.snapshot_date().unwrap_or("?")) }
                else { format!("Add-ons: {} of {n} to install", self.pkgs.len()) };
            ui.label(RichText::new(line).size(crate::TYPE_SMALL).color(pl.quiet)).on_hover_text(
                self.pkgs.iter().map(|p| match p { packages::Problem::Missing(n) => format!("{n}: missing"), packages::Problem::Wrong(n, w, h) => format!("{n}: {h}, needs {w}") }).collect::<Vec<_>>().join("\n"));
        }
        match &step {
            // Pelican Down style: the words on their own line, a thin bar under them
            Step::Working(msg, f) => {
                ui.add_space(8.0);
                ui.label(RichText::new(msg.as_str()).color(pl.txt));
                crate::look::bar(ui, *f, true);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            Step::Failed(e) => { ui.add_space(8.0); ui.label(RichText::new(format!("Could not finish: {e}")).color(pl.err)); }
            _ => {}
        }
        if ok && runtime::quarto_program().is_none() && !busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Reports and Word files: not installed").size(crate::TYPE_SMALL).color(pl.quiet));
                if ui.button("Install (240 MB)").on_hover_text("Downloads Quarto, the pinned report tool, and checks it").clicked() {
                    let root = self.root.clone();
                    self.work(&ctx, move |set| install_quarto(&root, &set));
                }
            });
        } else if ok && !busy { ui.label(RichText::new("Reports and Word files: ready").size(crate::TYPE_SMALL).color(pl.quiet)); }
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
            // nothing to install: show no install buttons at all
            if !ok { ui.add_enabled_ui(!busy, |ui| {
                let r_found = self.r_found();
                let label = if matches!(step, Step::Failed(_)) { "Try again" } else if self.r_found() { "Install add-ons" } else { "Install R" };
                let primary = egui::Button::new(RichText::new(label).font(crate::bold(crate::TYPE_BODY)).color(egui::Color32::WHITE)).fill(crate::BRAND).stroke(egui::Stroke::NONE).min_size(egui::vec2(84.0, crate::CONTROL_HEIGHT));
                if ui.add(primary).on_hover_text("Use the copy in the app, or download the pinned R and check it").clicked() { self.start(&ctx, None); }
                if !r_found && ui.button("Install from file…").on_hover_text("For computers without internet").clicked() {
                    if let Some(f) = rfd::FileDialog::new().add_filter("R installer", &["pkg", "exe"]).pick_file() { self.start(&ctx, Some(f)); }
                }
            }); }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!busy && self.root.exists(), egui::Button::new("Reset…"))
                    .on_hover_text(format!("Delete the private R, its packages and downloads, then set up again:\n{}", self.root.display())).clicked() {
                    self.confirm_reset = true;
                }
            });
        });
    }
}

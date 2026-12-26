mod ai;
mod ai_meta;
mod ai_run;
mod bench;
mod ado;
mod commands;
mod coverage;
mod data;
mod download;
mod expr;
mod frames;
mod jobs;
/// Pelican suite look: Pelican Down's own `src/look.rs`, used directly (not a copy), so both apps
/// always look the same. Needs the pelican-down repository beside this one (~/Documents/GitHub).
#[path = "../../pelican-down/src/look.rs"]
mod look;
#[cfg(test)]
mod look_tests;
mod mata;
/// What look.rs asks the app for: its icon, for the title-bar mark.
mod platform {
    pub fn icon() -> (Vec<u8>, u32, u32) {
        crate::logo_rgba().map(|(w, h, px)| (px, w, h)).unwrap_or((vec![0; 4], 1, 1))
    }
}
mod packages;
mod project;
mod rbridge;
mod rcmd;
mod registry;
mod report;
mod runtime;
mod settings;
mod setup_ui;

use commands::{Graph, Interp, Kind};
use eframe::egui::{self, Color32, FontId, RichText, TextStyle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

// Keep all interface copy at the requested compact size. Results, commands,
// paths, and numbers retain their separate JetBrains Mono code size.
// Pelican suite type scale, same as pelican-down (src/look.rs): steps from Body 13.
const TYPE_BODY: f32 = 13.0;
const TYPE_SMALL: f32 = 12.0;
const TYPE_CAPTION: f32 = 10.0;
const TYPE_CARD: f32 = 14.0;
const TYPE_CODE: f32 = 11.5;
const TYPE_LABEL: f32 = TYPE_BODY;
const TYPE_TINY: f32 = TYPE_CAPTION;
/// Same as Pelican Down (ui.rs: top panel 34).
/// Both side columns start at the same width (owner request).
const SIDEBAR_WIDTH: f32 = 260.0;
const SIDEBAR_ROW_GAP: f32 = 2.0;
const SIDEBAR_CARD_GAP: f32 = 8.0;
const TITLE_BAR_HEIGHT: f32 = 34.0;
// 75% of the earlier 26/30 px, leaving a visible gap above and below.
/// Title-bar controls are "tight" (pelican-down look::set_tight): 22 px.
const TITLE_CONTROL_HEIGHT: f32 = 22.0;
/// Controls everywhere else: 28 px.
const CONTROL_HEIGHT: f32 = 28.0;

// Pelican suite palette, taken from look.rs (same as Pelican Down); names kept for this app.
#[derive(Clone, Copy)]
struct Pal { res_bg: Color32, err: Color32, success: Color32, cmd: Color32, txt: Color32, accent: Color32, chrome: Color32, line: Color32, separator: Color32, hover: Color32, quiet: Color32, card: Color32 }
fn palette(dark: bool) -> Pal {
    let p = look::of(dark);
    Pal { res_bg: p.card, err: p.bad, success: p.good, cmd: p.ink, txt: p.ink, accent: p.accent, chrome: p.side, line: p.line, separator: p.sel, hover: p.hover, quiet: p.quiet, card: p.card }
}
fn pal(ctx: &egui::Context) -> Pal { palette(ctx.style().visuals.dark_mode) }

/// One line of History. AI steps also keep the R command (task D7).
struct Entry { cmd: String, ok: bool, r: Option<String> }

struct App {
    interp: Interp,
    log: Vec<(Kind, String)>,
    history: Vec<Entry>,
    hist_pos: Option<usize>,
    input: String,
    graph: Option<Graph>,
    show_browser: bool,
    selected_var: Option<usize>,
    var_filter: String,
    screenshot: Option<String>,
    frame: u32,
    focus_cmd: bool,
    theme: u8,
    show_settings: bool,
    settings_section: usize,
    text_size: f32,
    rscript_path: String,
    r_connected: bool,
    r_status_detail: String,
    ai_backends: Vec<ai::Backend>,
    ai_selected: usize,
    ai_prompt: String,
    ai_mode_run: ai_run::Mode,
    ai_run: Option<ai_run::Run>,
    ai_privacy: ai::Privacy,
    ai_mode: bool,
    ai_status: String,
    ai_result: Option<Receiver<Result<registry::Plan, String>>>,
    registry: registry::Registry,
    show_ai: bool,
    /// The picture on screen and its texture.
    graph_texture: Option<(std::sync::Arc<egui::ColorImage>, egui::TextureHandle)>,
    last_graph: Option<Graph>,
    /// Open the Data Editor once the next command (a frame change) has run.
    open_browser_next: bool,
    /// Data panel: (dataset, new name being typed).
    renaming: Option<(String, String)>,
    /// Settings was open last frame (to bring it to the front once when it opens).
    settings_shown: bool,
    setup: setup_ui::Setup,
    ctx: egui::Context,
    /// The command running now, and the ones waiting for it.
    job: Option<jobs::Job>,
    waiting: std::collections::VecDeque<(String, Option<String>)>,
    r_new: bool,
}

impl App {
    fn new(screenshot: Option<String>, ctx: egui::Context) -> Self {
        let rscript_path = detect_rscript().map(|p| p.display().to_string()).unwrap_or_default();
        let (r_connected, r_status_detail) = test_rscript(&rscript_path);
        let ai_backends = ai::detect();
        let ai_status = detection_summary(&ai_backends);
        let registry = registry::shipped().expect("embedded procedure registry must be valid");
        let mut a = App {
            interp: Interp::new(), log: vec![], history: vec![], hist_pos: None, input: String::new(), graph: None,
            show_browser: false, selected_var: None, var_filter: String::new(), screenshot, frame: 0, focus_cmd: true, theme: 1, show_settings: false, settings_section: 0, text_size: TYPE_CODE,
            rscript_path, r_connected, r_status_detail,
            ai_backends, ai_selected: 0, ai_prompt: String::new(), ai_mode_run: Default::default(), ai_run: None, ai_privacy: ai::Privacy::default(), ai_mode: false,
            ai_status, ai_result: None, registry, show_ai: false, last_graph: None, graph_texture: None, open_browser_next: false, renaming: None, settings_shown: false, setup: setup_ui::Setup::new(),
            ctx, job: None, waiting: Default::default(), r_new: false,
        };
        if let Ok(dir) = std::env::current_dir() {
            if let Some(w) = project::check(&dir) { a.log.push((Kind::Err, w)); }
            // B7: a project keeps the R it was made with while that R is still installed
            if let (Some(want), Ok(pin)) = (project::saved_r_version(&dir), runtime::RPin::shipped()) {
                let (v, same) = runtime::version_for(&runtime::default_root(), &pin, Some(&want));
                if want != pin.r_version {
                    a.log.push((if same { Kind::Text } else { Kind::Err }, if same { format!("Using R {v}, kept for this project.") } else { format!("R {want} for this project is not installed; using R {v}.") }));
                }
            }
        }
        // Start banner, laid out like a system-info screen: a pelican on the left, facts on the right.
        let pin = runtime::RPin::shipped().ok();
        let lock = packages::Lock::shipped().ok();
        let engine = match (&pin, a.setup.ready()) {
            (Some(p), true) => format!("R {} (private)", p.r_version),
            (Some(p), false) => format!("R {} (set up in Settings → Runtime)", p.r_version),
            _ => "R (not pinned)".into(),
        };
        let addons = lock.as_ref().map(|l| format!("{} pinned, snapshot {}", l.packages.len(), l.snapshot_date().unwrap_or("?"))).unwrap_or_default();
        let ai = a.ai_backends.get(a.ai_selected).map(|b| b.name.clone()).unwrap_or_else(|| "none found".into());
        // The word PELICAN in large block letters (accent colour), then the facts below it.
        let logo = [
            "██████╗ ███████╗██╗     ██╗ ██████╗ █████╗ ███╗   ██╗",
            "██╔══██╗██╔════╝██║     ██║██╔════╝██╔══██╗████╗  ██║",
            "██████╔╝█████╗  ██║     ██║██║     ███████║██╔██╗ ██║",
            "██╔═══╝ ██╔══╝  ██║     ██║██║     ██╔══██║██║╚██╗██║",
            "██║     ███████╗███████╗██║╚██████╗██║  ██║██║ ╚████║",
            "╚═╝     ╚══════╝╚══════╝╚═╝ ╚═════╝╚═╝  ╚═╝╚═╝  ╚═══╝",
        ];
        let info: [(&str, String); 10] = [
            ("Version", "Pelican Stats 1.0".into()),
            ("Purpose", "Statistics and data analysis".into()),
            ("Engine", engine),
            ("Add-ons", addons),
            ("Data", "none yet (type sysuse for an example)".into()),
            ("AI", ai),
            ("Procedures", format!("{} ready", a.registry.procedures.len())),
            ("Commands", "Stata style; type help for the list".into()),
            ("Suite", "Pelican (with Pelican Down)".into()),
            ("", String::new()),
        ];
        a.log.push((Kind::Text, String::new()));
        for l in logo { a.log.push((Kind::Banner, format!("{l}\u{1f}\u{1f}"))); }
        a.log.push((Kind::Text, String::new()));
        for (k, v) in info.iter().filter(|(k, _)| !k.is_empty()) {
            a.log.push((Kind::Banner, format!("\u{1f}{:<12}\u{1f}{v}", format!("{k}:"))));
        }
        a.log.push((Kind::Text, String::new()));
        a.warm_up();
        if a.screenshot.is_some() {
            // --screenshot file.png [command ...]; `ai <plan>` shows an AI answer's steps
            let mut wanted: Vec<String> = std::env::args().skip_while(|x| x != "--screenshot").skip(2).collect();
            if wanted.is_empty() { wanted = ["sysuse", "summarize", "regress bwt age lwt smoke"].map(String::from).to_vec(); }
            for c in wanted {
                match c.strip_prefix("ai ").map(registry::plan) { Some(Ok(plan)) => a.ai_run = Some(ai_run::Run::new(plan, &a.registry)), Some(Err(e)) => a.ai_status = e, None => a.submit(c) }
            }
        }
        a
    }

    fn open_file(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Data", &["dta", "csv", "tsv", "txt", "xlsx", "xls", "sav", "sas7bdat", "rds"]).pick_file() {
            self.submit(format!("use \"{}\"", p.display()));
        }
    }
    fn save_file(&mut self) {
        if let Some(c) = save_command(&format!("{}.dta", if self.interp.frames.active.is_empty() { "data" } else { &self.interp.frames.active })) { self.submit(c); }
    }

    fn detect_ai(&mut self) {
        self.ai_backends = ai::detect();
        self.ai_selected = self.ai_selected.min(self.ai_backends.len().saturating_sub(1));
        self.ai_status = detection_summary(&self.ai_backends);
    }

    fn ask_ai(&mut self) {
        let request = self.ai_prompt.trim();
        let Some(backend) = self.ai_backends.get(self.ai_selected).cloned() else {
            self.ai_status = "No AI is ready. Open AI settings and choose Detect.".into();
            self.show_ai = true;
            self.show_settings = true;
            return;
        };
        if request.is_empty() { return; }
        let context = ai::dataset_context(&self.interp.ds, self.ai_privacy);
        let request = request.to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(ai::plan(&backend, &request, &context)); });
        self.ai_run = None;
        self.ai_result = Some(rx);
        self.ai_status = "Choosing the steps…".into();
    }

    fn poll_ai(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.ai_result else { return; };
        match rx.try_recv() {
            Ok(Ok(plan)) => {
                self.ai_run = Some(ai_run::Run::new(plan, &self.registry));
                self.ai_prompt.clear();
                self.ai_status.clear();
                self.ai_result = None;
            }
            Ok(Err(error)) => { self.ai_status = error; self.ai_result = None; }
            Err(mpsc::TryRecvError::Disconnected) => { self.ai_status = "The AI stopped before it answered.".into(); self.ai_result = None; }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(80)),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_job();
        self.poll_ai(ctx);
        self.drive_ai();
        // a screenshot waits until its commands are done
        if self.job.is_none() || self.frame < 100 { self.frame += 1; }
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if self.frame == 120 { ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default())); }
            let shot = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(img) = shot {
                let [w, h] = img.size;
                let buf: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
                if let Some(b) = image::RgbaImage::from_raw(w as u32, h as u32, buf) { let _ = b.save(&path); }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if self.frame > 400 { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
        }

        let pl = pal(ctx);
        // ---------- title bar, as Pelican Down chrome.rs top(): mark, name, menus, divider, page title · controls ----------
        let title_dark = ctx.style().visuals.dark_mode;
        let title_pl = palette(title_dark);
        egui::TopBottomPanel::top("title").exact_height(TITLE_BAR_HEIGHT).show_separator_line(false)
            .frame(egui::Frame::NONE.fill(title_pl.chrome))
            .show(ctx, |ui| {
            look::set_tight(ui, true);
            ui.style_mut().text_styles.insert(TextStyle::Body, FontId::new(TYPE_BODY, egui::FontFamily::Proportional));
            ui.style_mut().text_styles.insert(TextStyle::Button, FontId::new(TYPE_BODY, egui::FontFamily::Proportional));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().interact_size.y = TITLE_CONTROL_HEIGHT;
                ui.spacing_mut().button_padding = egui::vec2(6.0, 1.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(BAR_INSET);
                let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                look::mark(ui.painter(), r, look::of(title_dark));
                ui.label(RichText::new("Pelican Stats").font(bold(TYPE_CARD)).color(title_pl.cmd));
                ui.menu_button("File", |ui| {
                    if ui.button("Open data…").clicked() { ui.close_menu(); self.open_file(); }
                    if ui.button("Save data as…").clicked() { ui.close_menu(); self.save_file(); }
                    ui.menu_button("Example datasets", |ui| {
                        for (name, title) in [("lowbwt", "Low birth weight study"), ("infert", "Infertility case-control"), ("auto", "Motor Trend cars (mtcars)"), ("iris", "Iris flowers")] {
                            if ui.button(format!("{name}  —  {title}")).clicked() { ui.close_menu(); self.submit(format!("sysuse {name}")); }
                        }
                    });
                    if ui.button("Remember R versions in this folder").on_hover_text("Write pelican-project.json: R version and add-on snapshot, so a different runtime warns later").clicked() {
                        ui.close_menu();
                        let dir = std::env::current_dir().unwrap_or_default();
                        match project::record(&dir) {
                            Ok(()) => self.log.push((Kind::Text, format!("Saved {} in {}", project::FILE, dir.display()))),
                            Err(e) => self.log.push((Kind::Err, e)),
                        }
                    }
                    ui.separator();
                    if ui.button("Save results as a report…").clicked() {
                        ui.close_menu();
                        if let Some(f) = rfd::FileDialog::new().set_file_name("report.html").add_filter("Web page", &["html"]).add_filter("Word", &["docx"]).save_file() { self.submit(format!("report using \"{}\", replace", f.display())); }
                    }
                    if ui.button("Clear results").clicked() { ui.close_menu(); self.log.clear(); }
                    if ui.button("Quit").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                });
                ui.menu_button("Data", |ui| {
                    for (l, c) in [("Describe data", "describe"), ("Data Editor (Browse)", "browse"), ("Count observations", "count")] {
                        if ui.button(l).clicked() { ui.close_menu(); self.submit(c.into()); }
                    }
                });
                ui.menu_button("Statistics", |ui| {
                    let v = self.selected_var.and_then(|i| self.interp.ds.vars.get(i)).map(|v| v.name.clone()).unwrap_or_default();
                    for (l, c) in [("Summary statistics", format!("summarize {v}")), ("Detailed summary", format!("summarize {v}, detail")), ("Frequency table", format!("tabulate {v}")), ("Codebook", format!("codebook {v}")), ("Missing values", "misstable summarize".into())] {
                        if ui.button(l).clicked() { ui.close_menu(); self.submit(c); }
                    }
                });
                ui.menu_button("Graphics", |ui| {
                    let v = self.selected_var.and_then(|i| self.interp.ds.vars.get(i)).map(|v| v.name.clone());
                    let v = v.unwrap_or_default();
                    for (l, c) in [("Histogram of selected variable", format!("histogram {v}")), ("Box plot of selected variable", format!("graph box {v}")), ("Normal plot of selected variable", format!("qnorm {v}"))] {
                        if ui.add_enabled(!v.is_empty(), egui::Button::new(l)).clicked() { ui.close_menu(); self.submit(c); }
                    }
                });
                ui.menu_button("Help", |ui| { if ui.button("Command list").clicked() { ui.close_menu(); self.submit("help".into()); } });
                let (r, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
                ui.painter().vline(r.center().x, r.y_range(), egui::Stroke::new(1.0_f32, title_pl.line));
                let wide = ui.ctx().screen_rect().width();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !cfg!(target_os = "macos") {
                        let gap = ui.spacing().item_spacing.x;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        if look::window_button(ui, "Close", "Close", true).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                        let (g, t) = if max { ("Restore", "Restore") } else { ("Max", "Maximise") };
                        if look::window_button(ui, g, t, false).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max)); }
                        if look::window_button(ui, "Min", "Minimise", false).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); }
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.add_space(4.0);
                    } else {
                        ui.add_space(8.0);
                    }
                    if look::icon_button(ui, "Settings", "Settings", true).clicked() { self.show_settings = !self.show_settings; }
                    // right to left, as Pelican Down: theme, then the mode segment, then the AI choice
                    if look::theme_toggle(ui, &mut self.theme) { set_theme(ctx, self.theme); }
                    if wide > 760.0 { look::seg(ui, &mut self.ai_mode, &[(false, "Command"), (true, "Ask AI")]); }
                    if wide > 900.0 {
                        let selected = self.ai_backends.get(self.ai_selected).map(|b| b.name.as_str()).unwrap_or("No AI detected");
                        egui::ComboBox::from_id_salt("title-ai-backend").selected_text(format!("AI · {selected}")).width(150.0).show_ui(ui, |ui| {
                            for (index, backend) in self.ai_backends.iter().enumerate() {
                                ui.selectable_value(&mut self.ai_selected, index, &backend.name);
                            }
                            ui.separator();
                            if ui.button("AI settings…").clicked() {
                                self.settings_section = 1;
                                self.show_settings = true;
                                ui.close_menu();
                            }
                        });
                    }
                    if wide > 1040.0 {
                        let ds = &self.interp.ds;
                        let page = if !ds.label.is_empty() { ds.label.clone() } else if !ds.path.is_empty() { ds.path.rsplit('/').next().unwrap_or("").to_string() } else { "No data".into() };
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(page).color(title_pl.quiet)).truncate());
                        });
                    }
                    // the empty middle of the bar drags the window; double-click maximises
                    let r = ui.available_rect_before_wrap();
                    let resp = ui.interact(r, egui::Id::new("title-drag"), egui::Sense::click_and_drag());
                    if resp.drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
                    if resp.double_clicked() { let m = ctx.input(|i| i.viewport().maximized.unwrap_or(false)); ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!m)); }
                });
            });
        });
        // ---------- toolbar ----------
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            // Pelican Down `tools`: outlined tool buttons, line glyph + word, 6 px apart; icon-only when narrow.
            ui.add_space(6.0);
            let small = ui.available_width() < 580.0;
            let has_data = !self.interp.ds.vars.is_empty();
            let mut act = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (k, icon, t, tip, on) in [
                    (0, "Folder", "Open", "Open a data file: Stata, CSV, Excel, SPSS, SAS or R", true),
                    (1, "Lower", "Save", "Save the data: Stata, CSV, Excel, SPSS or R", has_data),
                    (2, "Speed", "Graph", "Show the last graph", self.last_graph.is_some()),
                    (3, "Types", "Data Editor", "Browse the data", has_data),
                    (4, "Info", "Describe", "Describe the dataset", has_data),
                    (5, "All", "Summarize", "Summary statistics", has_data),
                    (6, "Clean", "Clear results", "Clear the Results window", !self.log.is_empty()),
                ] {
                    if look::tool(ui, icon, t, on, small).on_hover_text(tip).clicked() && on { act = Some(k); }
                }
            });
            ui.add_space(6.0);
            match act {
                Some(0) => self.open_file(),
                Some(1) => self.save_file(),
                Some(2) => self.graph = self.last_graph.clone(),
                Some(3) => self.submit("browse".into()),
                Some(4) => self.submit("describe".into()),
                Some(5) => self.submit("summarize".into()),
                Some(6) => self.log.clear(),
                _ => {}
            }
        });

        self.settings_window(ctx);

        if self.setup.poll() { self.r_new = true; }
        if self.r_new && self.job.is_none() { self.r_new = false; self.interp.lost_r(); self.warm_up(); } // R was just installed: use it
        // ---------- status bar ----------
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let ds = &self.interp.ds;
            ui.horizontal(|ui| {
                ui.label(RichText::new(std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()).size(TYPE_SMALL));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (text, tip, ok) = self.setup.status_line();
                    let col = if ok { pal(ui.ctx()).success } else { pal(ui.ctx()).quiet };
                    // same look as the title-bar buttons: framed card, 6 px corners, tight 22 px, padding 6 x 1
                    ui.spacing_mut().button_padding = egui::vec2(6.0, 1.0);
                    let r = ui.add(egui::Button::new(RichText::new(text).size(TYPE_SMALL).color(col)).min_size(egui::vec2(0.0, TITLE_CONTROL_HEIGHT)))
                        .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
                    if r.clicked() { self.settings_section = 2; self.show_settings = true; }
                    ui.separator();
                    ui.label(RichText::new(format!("Datasets: {}   Vars: {}   Obs: {}{}", self.interp.frames.list(ds).len(), ds.vars.len(), ds.nobs(), if ds.changed { "   (modified)" } else { "" })).size(TYPE_SMALL));
                });
            });
        });

        // ---------- command + AI composer ----------
        // ---------- composer, as Pelican Down chrome.rs composer(): one rounded card, inline buttons ----------
        egui::TopBottomPanel::bottom("command").frame(egui::Frame::NONE.fill(look::of(ctx.style().visuals.dark_mode).page).inner_margin(egui::Margin::symmetric(16, 10))).show(ctx, |ui| {
            if let Some(cmd) = self.running().map(String::from) {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Running: {}", commands::short(&cmd, 80))).size(TYPE_SMALL).color(pl.accent));
                    if look::tool(ui, "Close", "Stop", true, false).on_hover_text("Stop this command and the ones waiting").clicked() { self.stop_job(); }
                });
            }
            self.ai_card(ui);
            if !self.ai_status.is_empty() && self.ai_mode {
                ui.label(RichText::new(&self.ai_status).size(TYPE_SMALL).color(if self.ai_result.is_some() { pl.accent } else { pl.quiet }));
            }
            let p = look::pal(ui);
            egui::Frame::NONE.fill(p.card).stroke(egui::Stroke::new(1.3_f32, p.quiet)).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(28.0);
                    let busy = self.ai_result.is_some();
                    let right = if self.ai_mode { 260.0 } else { 40.0 };
                    let w = ui.available_width() - right;
                    let (text, hint, font) = if self.ai_mode {
                        (&mut self.ai_prompt, "Say what you want to know, e.g. does smoking lower birth weight? Press Enter.", TextStyle::Body)
                    } else {
                        (&mut self.input, "Type a command, e.g. summarize bwt. Press Enter to run it.", TextStyle::Monospace)
                    };
                    let response = ui.add_enabled(!(self.ai_mode && busy), egui::TextEdit::multiline(text).font(font).frame(false).desired_rows(1).desired_width(w).hint_text(hint));
                    if !self.ai_mode && self.focus_cmd && self.screenshot.is_none() { response.request_focus(); self.focus_cmd = false; }
                    let enter = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    let mut go = enter;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let on = if self.ai_mode { !busy && !self.ai_prompt.trim().is_empty() } else { !self.input.trim().is_empty() };
                        let (b, resp) = ui.allocate_exact_size(egui::vec2(30.0, 28.0), if on { egui::Sense::click() } else { egui::Sense::hover() });
                        ui.painter().rect_filled(b, 6.0, if on { p.brand } else { p.side });
                        look::glyph(ui.painter(), b.center(), "Right", if on { p.on_accent } else { p.quiet });
                        let tip = if self.ai_mode { "Choose the steps" } else { "Run" };
                        if resp.on_hover_text(tip).clicked() && on { go = true; }
                        if self.ai_mode {
                            look::seg(ui, &mut self.ai_mode_run, &[(ai_run::Mode::ApproveEach, "Approve each"), (ai_run::Mode::RunAll, "Run all")]);
                        }
                    });
                    if go {
                        if self.ai_mode { if !busy && !self.ai_prompt.trim().is_empty() { self.ask_ai(); } }
                        else if !self.input.trim().is_empty() {
                            let command = std::mem::take(&mut self.input);
                            self.submit(command);
                            self.focus_cmd = true;
                        }
                    }
                    if !self.ai_mode && response.has_focus() && !self.history.is_empty() && !ui.input(|i| i.modifiers.shift) {
                        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
                        let n = self.history.len();
                        if up { let q = self.hist_pos.map(|q| q.saturating_sub(1)).unwrap_or(n - 1); self.hist_pos = Some(q); self.input = self.history[q].cmd.clone(); }
                        if down { match self.hist_pos { Some(q) if q + 1 < n => { self.hist_pos = Some(q + 1); self.input = self.history[q + 1].cmd.clone(); } _ => { self.hist_pos = None; self.input.clear(); } } }
                    }
                });
            });
        });

        // ---------- Review (history) ----------
        egui::SidePanel::left("review").exact_width(SIDEBAR_WIDTH).resizable(false).show_separator_line(false).frame(egui::Frame::NONE.fill(look::of(ctx.style().visuals.dark_mode).page).inner_margin(egui::Margin { left: 8, right: 8, top: 8, bottom: 8 })).show(ctx, |ui| {
            let mut run: Vec<String> = vec![];
            let column = ui.available_height();
            ui.spacing_mut().item_spacing.y = SIDEBAR_ROW_GAP;
            // M3: Datasets panel. Every dataset in memory as a tree, the active one first (bold);
            // expand to see its variables. Double-click a name to make it active (recorded as a command).
            let mut insert = None;
            look::card(ui, |ui| {
                look::caption(ui, "Data");
                ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                egui::ScrollArea::vertical().id_salt("datasets").auto_shrink([false, true]).max_height((column * 0.4 - 40.0).max(60.0)).show(ui, |ui| {
                    let lp = look::of(ui.visuals().dark_mode);
                    let list = self.interp.frames.list(&self.interp.ds);
                    if list.is_empty() { look::quiet(ui, "None yet. Type sysuse, or Open a file."); }
                    for (name, d, on) in list {
                        // header row: ▸ name | [rows x columns] | (on hover) rename, save, delete | table
                        // Click the row to make the dataset active; click the arrow to show its variables.
                        // Every action runs a command, so History (and a do-file) records it.
                        let id = ui.make_persistent_id(("ds", name));
                        let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
                        let w = ui.available_width();
                        let (row, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
                        let hot = ui.rect_contains_pointer(row);
                        let selected = on && self.selected_var.is_none();
                        if selected { ui.painter().rect_filled(row, 6.0, lp.sel); } else if hot { ui.painter().rect_filled(row, 6.0, lp.hover); }
                        let arrow = egui::Rect::from_center_size(row.left_center() + egui::vec2(10.0, 0.0), egui::vec2(18.0, 22.0));
                        if ui.interact(arrow, id.with("arrow"), egui::Sense::click()).clicked() { st.toggle(ui); }
                        look::glyph(ui.painter(), arrow.center(), if st.is_open() { "Down" } else { "Right" }, lp.quiet);
                        let renaming = self.renaming.as_ref().is_some_and(|(n, _)| n == name);
                        if renaming {
                            let edit = egui::Rect::from_min_max(row.left_top() + egui::vec2(20.0, 2.0), egui::pos2(row.left() + w * 0.5, row.bottom() - 2.0));
                            let buf = &mut self.renaming.as_mut().unwrap().1;
                            let te = ui.put(edit, egui::TextEdit::singleline(buf).font(FontId::proportional(TYPE_BODY)));
                            te.request_focus();
                            if te.lost_focus() {
                                let (old, new) = self.renaming.take().unwrap();
                                if ui.input(|i| i.key_pressed(egui::Key::Enter)) && !new.trim().is_empty() && new.trim() != old { run.push(format!("frame rename {old} {}", new.trim())); }
                            }
                        } else {
                            let name_font = if on { bold(TYPE_BODY) } else { FontId::proportional(TYPE_BODY) };
                            let name_pos = row.left_center() + egui::vec2(22.0, 0.0);
                            let name_width = ui.painter().layout_no_wrap(name.to_string(), name_font.clone(), pl.txt).size().x;
                            ui.painter().text(name_pos, egui::Align2::LEFT_CENTER, name, name_font, if on { pl.txt } else { pl.quiet });
                            let size = format!("[{}x{}]", d.nobs(), d.vars.len()); // rows x columns, as R prints dim()
                            ui.painter().text(name_pos + egui::vec2(name_width + 6.0, 0.0), egui::Align2::LEFT_CENTER, size, FontId::proportional(TYPE_SMALL), pl.quiet);
                        }
                        // icon buttons, right to left: table (always), then delete, save, rename (on hover)
                        let mut x = row.right() - 14.0;
                        let mut icon = |ui: &mut egui::Ui, key: &str, tip: &str, draw: &dyn Fn(&egui::Painter, egui::Pos2, egui::Color32)| -> bool {
                            let r = egui::Rect::from_center_size(egui::pos2(x, row.center().y), egui::vec2(22.0, 22.0));
                            x -= 24.0;
                            let b = ui.interact(r, id.with(key), egui::Sense::click()).on_hover_text(tip);
                            if b.hovered() { ui.painter().rect_filled(r, 5.0, lp.card); }
                            draw(ui.painter(), r.center(), lp.ink);
                            b.clicked()
                        };
                        // common icons, shown on hover: table (view), pencil (rename), floppy disk (save), bin (delete)
                        if hot && !renaming {
                            if icon(ui, "drop", "Delete from memory", &icon_bin) {
                                // Stata can't drop the active frame: make another one active first
                                if on {
                                    match self.interp.frames.others.first() {
                                        Some((other, _)) => { run.push(format!("frame change {other}")); run.push(format!("frame drop {name}")); }
                                        None => run.push("clear".into()),
                                    }
                                } else { run.push(format!("frame drop {name}")); }
                            }
                            if icon(ui, "save", "Save as a file (.dta, .csv, .xlsx, .sav, .rds)", &icon_floppy) {
                                let base = if d.path.contains('.') && !d.path.contains("(example)") { std::path::Path::new(&d.path).file_name().and_then(|f| f.to_str()).unwrap_or(name).to_string() } else { format!("{name}.dta") };
                                if let Some(c) = save_command(&base) {
                                    if !on { run.push(format!("frame change {name}")); }
                                    run.push(c);
                                }
                            }
                            if icon(ui, "rename", "Rename", &icon_pencil) { self.renaming = Some((name.to_string(), name.to_string())); }
                            if icon(ui, "view", "View data table", &icon_table) {
                                if !on { run.push(format!("frame change {name}")); self.open_browser_next = true; } else { run.push("browse".into()); }
                            }
                        }
                        let resp = resp.on_hover_text(if on { format!("{}\n(active)", d.label) } else { format!("{}\nClick to make it active", d.label) });
                        if resp.clicked() && !renaming {
                            self.selected_var = None; // Properties shows this dataset
                            if !on { run.push(format!("frame change {name}")); }
                        }
                        st.store(ui.ctx());
                        // variables: name | first values | type [n]
                        st.show_body_unindented(ui, |ui| {
                            for v in &d.vars {
                                let (r, vr) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
                                if vr.hovered() { ui.painter().rect_filled(r, 4.0, lp.hover); }
                                let clip = |x0: f32, x1: f32| egui::Rect::from_min_max(egui::pos2(x0, r.top()), egui::pos2(x1, r.bottom()));
                                let p = ui.painter();
                                p.with_clip_rect(clip(r.left(), r.left() + w * 0.36)).text(r.left_center() + egui::vec2(22.0, 0.0), egui::Align2::LEFT_CENTER, &v.name, FontId::proportional(TYPE_SMALL), pl.txt);
                                let n = d.nobs();
                                let preview: Vec<String> = (0..n.min(12)).map(|i| if v.is_str() { format!("\"{}\"", v.cell(i)) } else { v.cell(i) }).collect();
                                let tag = format!("{} [{n}]", v.type_name());
                                let tag_w = 64.0;
                                p.with_clip_rect(clip(r.left() + w * 0.38, r.right() - tag_w - 4.0)).text(egui::pos2(r.left() + w * 0.38, r.center().y), egui::Align2::LEFT_CENTER, preview.join(" "), FontId::monospace(TYPE_SMALL), pl.quiet);
                                p.text(egui::pos2(r.right() - 4.0, r.center().y), egui::Align2::RIGHT_CENTER, tag, FontId::proportional(TYPE_SMALL), pl.quiet);
                                let vr = vr.on_hover_text(if v.label.is_empty() { "Double-click to add to the command".to_string() } else { format!("{}\nDouble-click to add to the command", v.label) });
                                if vr.double_clicked() { insert = Some(v.name.clone()); }
                            }
                        });
                    }
                });
            });
            if let Some(n) = insert { if !self.input.is_empty() && !self.input.ends_with(' ') { self.input.push(' '); } self.input.push_str(&n); self.input.push(' '); self.focus_cmd = true; }
            ui.add_space(SIDEBAR_CARD_GAP);
            look::card(ui, |ui| {
            ui.set_min_height(ui.available_height());
            look::caption(ui, "History");
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for (i, Entry { cmd: c, ok, r: in_r }) in self.history.iter().enumerate() {
                    let t = RichText::new(format!("{:>3}  {c}", i + 1)).monospace().color(if *ok { pl.txt } else { pl.err });
                    let r = ui.add(egui::Label::new(t).truncate().sense(egui::Sense::click())).on_hover_text(format!("{c}{}\nClick to copy, double-click to run", in_r.as_ref().map(|r| format!("\nIn R: {r}\nRight-click to copy the R command")).unwrap_or_default()));
                    if let (true, Some(code)) = (r.secondary_clicked(), in_r) { self.input = format!("r {code}"); }
                    if r.double_clicked() { run.push(c.clone()); } else if r.clicked() { self.input = c.clone(); }
                }
            });
            });
            for c in run { self.submit(c); }
        });

        // ---------- Variables + Properties ----------
        egui::SidePanel::right("vars").exact_width(SIDEBAR_WIDTH).resizable(false).show_separator_line(false).frame(egui::Frame::NONE.fill(look::of(ctx.style().visuals.dark_mode).page).inner_margin(egui::Margin { left: 8, right: 8, top: 8, bottom: 8 })).show(ctx, |ui| {
            const KEY_WIDTH: f32 = 88.0;
            let mut add = None;
            ui.set_max_width(ui.available_width()); // nothing wider than the column; long text is cut
            // compact rows (Pelican Down `fact` rows are 21 px), and each card scrolls on its own
            ui.spacing_mut().item_spacing.y = SIDEBAR_ROW_GAP;
            ui.spacing_mut().interact_size.y = 20.0;
            let column = ui.available_height();
            look::card(ui, |ui| {
            // title row: "Variables" on the left, the filter box on the right
            ui.horizontal(|ui| {
                look::caption(ui, &format!("Variables ({})", self.interp.ds.vars.len()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.var_filter).hint_text("Filter ...").desired_width(ui.available_width().min(130.0)));
                });
            });
            let ds = &self.interp.ds;
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            egui::ScrollArea::vertical().id_salt("vl").auto_shrink([false, true]).max_height((column * 0.5 - 90.0).max(80.0)).show(ui, |ui| {
                egui::Grid::new("vg").striped(true).spacing([8.0, SIDEBAR_ROW_GAP]).num_columns(2).min_col_width(0.0).show(ui, |ui| {
                    ui.allocate_ui_with_layout(egui::vec2(KEY_WIDTH, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Name").font(bold(TYPE_SMALL)));
                    });
                    ui.label(RichText::new("Label").font(bold(TYPE_SMALL)));
                    ui.end_row();
                    for (i, v) in ds.vars.iter().enumerate() {
                        if !self.var_filter.is_empty() && !v.name.contains(&self.var_filter) && !v.label.to_lowercase().contains(&self.var_filter.to_lowercase()) { continue; }
                        let r = ui.allocate_ui_with_layout(egui::vec2(KEY_WIDTH, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.selectable_label(self.selected_var == Some(i), &v.name)
                        }).inner;
                        if r.clicked() { self.selected_var = Some(i); }
                        if r.double_clicked() { add = Some(v.name.clone()); }
                        ui.add(egui::Label::new(RichText::new(&v.label).color(pl.quiet)).truncate()).on_hover_text(&v.label);
                        ui.end_row();
                    }
                });
            });
            });
            if let Some(n) = add { if !self.input.is_empty() && !self.input.ends_with(' ') { self.input.push(' '); } self.input.push_str(&n); self.input.push(' '); self.focus_cmd = true; }
            ui.add_space(SIDEBAR_CARD_GAP);
            look::card(ui, |ui| {
            ui.set_min_height(ui.available_height());
            let ds = &self.interp.ds;
            let (kind, name, rows): (&str, String, Vec<(&str, String)>) = match self.selected_var.and_then(|i| ds.vars.get(i)) {
                Some(v) => ("Variable", v.name.clone(), vec![("Label", v.label.clone()), ("Type", v.type_name()), ("Format", if v.is_str() { "%s".into() } else { "%9.0g".into() })]),
                None => ("Data", self.interp.frames.active.clone(), vec![("Source", ds.path.clone()), ("Label", ds.label.clone()), ("Variables", ds.vars.len().to_string()), ("Observations", ds.nobs().to_string())]),
            };
            look::caption(ui, &format!("Properties: {kind}"));
            ui.label(RichText::new(name).size(TYPE_SMALL).strong().color(pl.quiet));
            egui::ScrollArea::vertical().id_salt("props-scroll").auto_shrink([false, false]).max_height(ui.available_height()).show(ui, |ui| {
            // One thing at a time: the clicked variable, or else the active dataset (clicking a
            // dataset in the Data panel shows it here). Long values wrap to four lines, then "…".
            egui::Grid::new("props").num_columns(2).spacing([8.0, SIDEBAR_ROW_GAP]).show(ui, |ui| {
                let value_w = SIDEBAR_WIDTH - 150.0; // the value column inside the card
                for (k, val) in rows {
                    ui.allocate_ui_with_layout(egui::vec2(KEY_WIDTH, 20.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.label(k);
                    });
                    let mut job = egui::text::LayoutJob::simple(val.clone(), FontId::proportional(TYPE_BODY), pl.txt, value_w);
                    job.wrap.max_rows = 4;
                    job.wrap.break_anywhere = false;
                    ui.add(egui::Label::new(job).wrap()).on_hover_text(val);
                    ui.end_row();
                }
            });
            });
            });
        });

        // ---------- Results ----------
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(look::of(ctx.style().visuals.dark_mode).page).inner_margin(egui::Margin { left: 0, right: 0, top: 8, bottom: 8 })).show(ctx, |ui| {
            egui::Frame::NONE.fill(pl.card).stroke(egui::Stroke::new(1.0_f32, pl.line)).corner_radius(12).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                let font = FontId::monospace(self.text_size);
                ui.spacing_mut().item_spacing.y = 0.0; // lines touch, like a terminal, so block art stays solid
                ui.style_mut().interaction.selectable_labels = true; // select and copy results (drag across lines, Cmd+C)
                for (k, l) in &self.log {
                    if *k == Kind::Banner {
                        let mut parts = l.split('\u{1f}');
                        let (art, key, val) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                        let mut job = egui::text::LayoutJob::default();
                        let fmt = |c: Color32, f: FontId| egui::TextFormat { font_id: f, color: c, ..Default::default() };
                        job.append(art, 0.0, fmt(pl.accent, font.clone()));
                        job.append(key, 0.0, fmt(pl.accent, font.clone()));
                        let head = key.is_empty() && !val.starts_with('─') && !val.is_empty();
                        job.append(val, 0.0, fmt(if head { pl.accent } else { pl.txt }, font.clone()));
                        ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
                        continue;
                    }
                    let c = match k { Kind::Cmd => pl.cmd, Kind::Text => pl.txt, Kind::Err => pl.err, Kind::Banner => pl.accent };
                    let mut t = RichText::new(l).font(font.clone()).color(c);
                    if *k == Kind::Cmd { t = t.strong(); }
                    // wrap prose to the card width; keep table rows (with rules or bars) on one line
                    let table = l.contains(['|', '│', '─', '┼', '-']) && l.trim_start().len() < l.len().max(1) || l.contains(['│', '─', '┼', '█', '▀', '▄']);
                    ui.add(egui::Label::new(t).wrap_mode(if table { egui::TextWrapMode::Extend } else { egui::TextWrapMode::Wrap }));
                }
            });
            });
        });

        // ---------- Data editor ----------
        let mut open = self.show_browser;
        egui::Window::new("Data Editor (Browse)").open(&mut open).default_size([760.0, 440.0]).resizable(true).show(ctx, |ui| {
            let ds = &self.interp.ds;
            let n = ds.nobs();
            egui::ScrollArea::horizontal().show(ui, |ui| {
                use egui_extras::{Column, TableBuilder};
                let mut tb = TableBuilder::new(ui).striped(true).resizable(true).column(Column::exact(48.0));
                for _ in &ds.vars { tb = tb.column(Column::initial(90.0).at_least(40.0)); }
                tb.header(22.0, |mut h| {
                    h.col(|ui| { ui.label(""); });
                    for v in &ds.vars { h.col(|ui| { ui.label(RichText::new(&v.name).font(bold(TYPE_SMALL))); }); }
                }).body(|body| {
                    body.rows(20.0, n, |mut row| {
                        let r = row.index();
                        row.col(|ui| { ui.label(RichText::new((r + 1).to_string()).color(Color32::GRAY)); });
                        for v in &ds.vars {
                            row.col(|ui| {
                                let s = v.cell(r);
                                if v.is_str() { ui.label(RichText::new(s).color(Color32::from_rgb(160, 30, 30))); }
                                else { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(s)); }
                            });
                        }
                    });
                });
            });
        });
        self.show_browser = open;

        // ---------- Graph window ----------
        if let Some(g) = self.graph.clone() {
            let mut open = true;
            let picture = match &g {
                Graph::Picture(p) => {
                    // one texture for each picture, kept while it is shown
                    if self.graph_texture.as_ref().is_none_or(|(shown, _)| !std::sync::Arc::ptr_eq(shown, p)) { self.graph_texture = Some((p.clone(), ctx.load_texture("graph", p.clone(), egui::TextureOptions::LINEAR))); }
                    self.graph_texture.as_ref().map(|t| t.1.clone())
                }
                _ => None,
            };
            if let Some(texture) = picture {
                let mut save = false;
                egui::Window::new("Graph").open(&mut open).default_size([700.0, 540.0]).resizable(true).show(ctx, |ui| {
                    save = ui.button("Save graph as…").clicked();
                    let room = ui.available_size().max(egui::vec2(280.0, 200.0));
                    let size = texture.size_vec2();
                    ui.allocate_ui(room, |ui| ui.centered_and_justified(|ui| ui.add(egui::Image::new((texture.id(), size * (room.x / size.x).min(room.y / size.y))))));
                });
                if save { if let Some(f) = rfd::FileDialog::new().set_file_name("graph.png").add_filter("Picture", &["png", "tif", "jpg"]).add_filter("PDF", &["pdf"]).save_file() { self.submit(format!("graph export \"{}\", replace", f.display())); } }
                if !open { self.graph = None; }
                return;
            }
            egui::Window::new("Graph").open(&mut open).default_size([560.0, 420.0]).resizable(true).show(ctx, |ui| draw_graph(ui, &g));
            if !open { self.graph = None; }
        }
    }
}

/// Ask where to save; the `save` command for the chosen file.
fn save_command(name: &str) -> Option<String> {
    rfd::FileDialog::new().set_file_name(name).add_filter("Stata", &["dta"]).add_filter("CSV", &["csv"]).add_filter("Excel", &["xlsx"]).add_filter("SPSS", &["sav"]).add_filter("R", &["rds"])
        .save_file().map(|f| format!("save \"{}\", replace", f.display()))
}

fn r_code(command: &str) -> Option<&str> {
    if command == "r" { Some("") }
    else if let Some(code) = command.strip_prefix("r ") { Some(code.trim()) }
    else if let Some(code) = command.strip_prefix("r:") { Some(code.trim()) }
    else { None }
}

fn detection_summary(backends: &[ai::Backend]) -> String {
    let providers = backends.iter().filter(|b| b.kind == ai::BackendKind::Provider).count();
    let harnesses = backends.iter().filter(|b| b.kind == ai::BackendKind::Harness).count();
    match backends.len() {
        0 => "No AI found yet. Choose AI in the title bar to detect again.".into(),
        _ => format!("Found {providers} provider{} and {harnesses} harness{} automatically.", if providers == 1 { "" } else { "s" }, if harnesses == 1 { "" } else { "es" }),
    }
}

fn detect_rscript() -> Option<PathBuf> {
    let executable = if cfg!(windows) { "Rscript.exe" } else { "Rscript" };
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join(executable);
            if candidate.is_file() { return Some(candidate); }
        }
    }

    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/Rscript"),
        PathBuf::from("/usr/local/bin/Rscript"),
        PathBuf::from("/usr/bin/Rscript"),
        PathBuf::from("/Library/Frameworks/R.framework/Resources/bin/Rscript"),
        PathBuf::from("/Library/Frameworks/R.framework/Versions/Current/Resources/bin/Rscript"),
        PathBuf::from("/Applications/R.app/Contents/Resources/bin/Rscript"),
    ];
    for root in [std::env::var_os("ProgramFiles"), std::env::var_os("ProgramFiles(x86)")].into_iter().flatten() {
        let root = PathBuf::from(root).join("R");
        if let Ok(installs) = std::fs::read_dir(root) {
            for install in installs.flatten() {
                candidates.push(install.path().join("bin").join("Rscript.exe"));
                candidates.push(install.path().join("bin").join("x64").join("Rscript.exe"));
            }
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn test_rscript(path: &str) -> (bool, String) {
    let path = path.trim();
    if path.is_empty() {
        return (false, "Rscript was not found in the usual locations. Choose it if R is installed elsewhere.".into());
    }
    if !Path::new(path).is_file() {
        return (false, "That file could not be found. Choose the Rscript executable and try again.".into());
    }
    match Command::new(path).args(["--vanilla", "-e", "cat(paste('R', getRversion()))"]).output() {
        Ok(output) if output.status.success() => {
            let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
            (true, if version.is_empty() { "Rscript responded successfully.".into() } else { format!("{version} is ready at {path}") })
        }
        Ok(output) => {
            let detail = String::from_utf8_lossy(&output.stderr).trim().lines().next().unwrap_or("Rscript returned an error").to_string();
            (false, format!("Could not connect: {detail}"))
        }
        Err(error) => (false, format!("Could not start Rscript: {error}")),
    }
}

fn run_rscript(path: &str, code: &str) -> Result<Vec<(Kind, String)>, String> {
    let output = Command::new(path).args(["--vanilla", "-e", code]).output().map_err(|e| format!("could not start Rscript: {e}"))?;
    const OUTPUT_LIMIT: usize = 64 * 1024;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut lines = Vec::new();
    for line in stdout.chars().take(OUTPUT_LIMIT).collect::<String>().lines() {
        lines.push((Kind::Text, line.to_string()));
    }
    for line in stderr.chars().take(OUTPUT_LIMIT).collect::<String>().lines() {
        lines.push((Kind::Err, line.to_string()));
    }
    if output.stdout.len() > OUTPUT_LIMIT || output.stderr.len() > OUTPUT_LIMIT {
        lines.push((Kind::Err, "R output was shortened after 64 KB.".into()));
    }
    if !output.status.success() && stderr.trim().is_empty() {
        lines.push((Kind::Err, format!("Rscript exited with status {}.", output.status)));
    } else if output.status.success() && stdout.trim().is_empty() && stderr.trim().is_empty() {
        lines.push((Kind::Text, "(R finished without text output)".into()));
    }
    Ok(lines)
}

fn draw_graph(ui: &mut egui::Ui, g: &Graph) {
    let size = ui.available_size().max(egui::vec2(400.0, 300.0));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, Color32::from_rgb(234, 242, 243));
    let plot = egui::Rect::from_min_max(rect.min + egui::vec2(60.0, 20.0), rect.max - egui::vec2(20.0, 45.0));
    p.rect_filled(plot, 0.0, Color32::WHITE);
    let (xr, yr, xl, yl) = match g {
        Graph::Hist { var, bins } => ((bins[0].0, bins.last().unwrap().1), (0.0, bins.iter().map(|b| b.2).fold(0.0, f64::max) * 1.05), var.clone(), "Density".to_string()),
        Graph::Scatter { x, y, pts, .. } => {
            let mm = |f: &dyn Fn(&[f64; 2]) -> f64| { let lo = pts.iter().map(f).fold(f64::INFINITY, f64::min); let hi = pts.iter().map(f).fold(f64::NEG_INFINITY, f64::max); let pad = (hi - lo).max(1e-9) * 0.05; (lo - pad, hi + pad) };
            (mm(&|p| p[0]), mm(&|p| p[1]), x.clone(), y.clone())
        }
        Graph::Picture(_) => return, // shown as an image
    };
    let tx = |x: f64| plot.left() + ((x - xr.0) / (xr.1 - xr.0)) as f32 * plot.width();
    let ty = |y: f64| plot.bottom() - ((y - yr.0) / (yr.1 - yr.0)) as f32 * plot.height();
    let grid = egui::Stroke::new(1.0_f32, Color32::from_rgb(225, 230, 232));
    let font = FontId::proportional(TYPE_TINY);
    for i in 0..=5 {
        let yv = yr.0 + (yr.1 - yr.0) * i as f64 / 5.0;
        p.line_segment([egui::pos2(plot.left(), ty(yv)), egui::pos2(plot.right(), ty(yv))], grid);
        p.text(egui::pos2(plot.left() - 6.0, ty(yv)), egui::Align2::RIGHT_CENTER, nice(yv), font.clone(), Color32::DARK_GRAY);
        let xv = xr.0 + (xr.1 - xr.0) * i as f64 / 5.0;
        p.text(egui::pos2(tx(xv), plot.bottom() + 4.0), egui::Align2::CENTER_TOP, nice(xv), font.clone(), Color32::DARK_GRAY);
    }
    match g {
        Graph::Hist { bins, .. } => for b in bins {
            let r = egui::Rect::from_min_max(egui::pos2(tx(b.0), ty(b.2)), egui::pos2(tx(b.1), ty(0.0)));
            p.rect_filled(r, 0.0, Color32::from_rgb(26, 71, 111));
            p.rect_stroke(r, 0.0, egui::Stroke::new(1.0_f32, Color32::WHITE), egui::StrokeKind::Inside);
        },
        Graph::Scatter { pts, fit, .. } => {
            for q in pts { p.circle_filled(egui::pos2(tx(q[0]), ty(q[1])), 3.0, Color32::from_rgb(26, 71, 111)); }
            if let Some((a, b)) = fit {
                p.line_segment([egui::pos2(tx(xr.0), ty(a + b * xr.0)), egui::pos2(tx(xr.1), ty(a + b * xr.1))], egui::Stroke::new(2.0_f32, Color32::from_rgb(144, 53, 59)));
            }
        }
        Graph::Picture(_) => {}
    }
    p.text(egui::pos2(plot.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, xl, FontId::proportional(TYPE_LABEL), Color32::BLACK);
    p.text(egui::pos2(rect.left() + 4.0, plot.top() - 4.0), egui::Align2::LEFT_BOTTOM, yl, FontId::proportional(TYPE_LABEL), Color32::from_rgb(0x16, 0x59, 0xC4));
}

fn nice(v: f64) -> String {
    let a = v.abs();
    if a >= 1000.0 || a == 0.0 { format!("{:.0}", v) } else if a >= 10.0 { format!("{:.1}", v) } else { format!("{:.3}", v).trim_end_matches('0').trim_end_matches('.').to_string() }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--setup-reports") {
        let done = setup_ui::install_reports_from_terminal();
        println!("{}", done.as_ref().map_or_else(|e| e.clone(), |_| "The report tool is ready.".into()));
        std::process::exit(i32::from(done.is_err()));
    }
    if let Some(i) = args.iter().position(|a| a == "--setup") {
        match setup_ui::install_from_terminal(args.get(i + 1).map(PathBuf::from)) {
            Ok(()) => println!("R is ready."),
            Err(e) => { eprintln!("{e}"); std::process::exit(1); }
        }
        return Ok(());
    }
    // run a do-file without a window: pelican-stats --do analysis.do
    if let Some(i) = args.iter().position(|a| a == "--do") {
        let text = args.get(i + 1).ok_or("--do needs a file".to_string()).and_then(|f| std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}")));
        let out = match text { Ok(t) => commands::Interp::new().run(&t), Err(e) => commands::Out::error("do", &e) };
        for (_, line) in &out.lines { println!("{line}"); }
        std::process::exit(i32::from(out.lines.iter().any(|l| l.0 == commands::Kind::Err)));
    }
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());
    let mut vp = egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title("Pelican Stats");
    vp = if cfg!(target_os = "macos") { vp.with_fullsize_content_view(true).with_titlebar_shown(false).with_title_shown(false) } else { vp.with_decorations(false) };
    if let Some((width, height, rgba)) = logo_rgba() { vp = vp.with_icon(egui::IconData { rgba, width, height }); }
    let mut opts = eframe::NativeOptions::default();
    if shot.is_some() {
        vp = vp.with_active(false);
        #[cfg(target_os = "windows")]
        { vp = vp.with_window_level(egui::WindowLevel::AlwaysOnBottom); }
        #[cfg(target_os = "macos")]
        {
            opts.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
        opts.run_and_return = true;
    }
    opts.viewport = vp;
    eframe::run_native("Pelican Stats", opts, Box::new(move |cc| {
        look::fonts(&cc.egui_ctx, true);
        set_theme(&cc.egui_ctx, 1);
        Ok(Box::new(App::new(shot, cc.egui_ctx.clone())))
    }))
}

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo/pelican-stats.png");

/// The logo as RGBA. The file has no transparency (black outside its rounded corners), so the
/// corners are cut to a rounded square here: no black shows on the title bar or the Dock.
fn logo_rgba() -> Option<(u32, u32, Vec<u8>)> {
    let mut img = image::load_from_memory(LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = (img.width() as f32, img.height() as f32);
    let r = w.min(h) * 0.2; // corner radius
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let cx = fx.clamp(r, w - r);
        let cy = fy.clamp(r, h - r);
        let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
        let a = (r - d + 0.5).clamp(0.0, 1.0); // 1 inside, smooth edge
        p[3] = (p[3] as f32 * a) as u8;
    }
    Some((img.width(), img.height(), img.into_raw()))
}

/// Room for the macOS traffic lights plus one 8-point spacing step before the logo.
const BAR_INSET: f32 = 8.0 + if cfg!(target_os = "macos") { 72.0 } else { 0.0 };

/// Theme (0 system, 1 light, 2 dark) and the suite type scale, from look.rs.
fn set_theme(ctx: &egui::Context, v: u8) {
    look::theme(ctx, v, TYPE_BODY);
}

// ---------- common line icons for the Data panel (16 px, 1.25 px stroke, like look::glyph) ----------
fn icon_table(p: &egui::Painter, c: egui::Pos2, k: Color32) {
    let s = egui::Stroke::new(1.25_f32, k);
    let r = egui::Rect::from_center_size(c, egui::vec2(13.0, 11.0));
    p.rect_stroke(r, 1.5, s, egui::StrokeKind::Middle);
    p.hline(r.x_range(), r.top() + 3.5, s);
    p.hline(r.x_range(), r.center().y + 1.5, s);
    p.vline(r.left() + 4.5, egui::Rangef::new(r.top() + 3.5, r.bottom()), s);
}
fn icon_pencil(p: &egui::Painter, c: egui::Pos2, k: Color32) {
    let s = egui::Stroke::new(1.25_f32, k);
    let a = c + egui::vec2(-5.0, 5.0);
    let b = c + egui::vec2(4.0, -4.0);
    p.line_segment([a + egui::vec2(-1.0, -1.0), b + egui::vec2(-1.0, -1.0)], s);
    p.line_segment([a + egui::vec2(1.0, 1.0), b + egui::vec2(1.0, 1.0)], s);
    p.line_segment([b + egui::vec2(-1.0, -1.0), b + egui::vec2(1.0, 1.0)], s);
    p.line_segment([a + egui::vec2(-1.0, -1.0), a + egui::vec2(-1.5, 1.5)], s);
    p.line_segment([a + egui::vec2(1.0, 1.0), a + egui::vec2(-1.5, 1.5)], s);
}
fn icon_floppy(p: &egui::Painter, c: egui::Pos2, k: Color32) {
    let s = egui::Stroke::new(1.25_f32, k);
    let r = egui::Rect::from_center_size(c, egui::vec2(12.0, 12.0));
    p.add(egui::Shape::closed_line(vec![r.left_top(), r.right_top() - egui::vec2(3.0, 0.0), r.right_top() + egui::vec2(0.0, 3.0), r.right_bottom(), r.left_bottom()], s));
    p.rect_stroke(egui::Rect::from_min_max(r.left_top() + egui::vec2(3.0, 0.0), egui::pos2(r.right() - 4.0, r.top() + 4.0)), 0.0, s, egui::StrokeKind::Middle);
    p.rect_stroke(egui::Rect::from_min_max(egui::pos2(r.left() + 2.5, r.center().y + 1.0), egui::pos2(r.right() - 2.5, r.bottom())), 0.0, s, egui::StrokeKind::Middle);
}
fn icon_bin(p: &egui::Painter, c: egui::Pos2, k: Color32) {
    let s = egui::Stroke::new(1.25_f32, k);
    p.hline(egui::Rangef::new(c.x - 6.0, c.x + 6.0), c.y - 4.0, s);
    p.line_segment([c + egui::vec2(-2.0, -4.0), c + egui::vec2(-1.5, -6.0)], s);
    p.hline(egui::Rangef::new(c.x - 1.5, c.x + 1.5), c.y - 6.0, s);
    p.line_segment([c + egui::vec2(2.0, -4.0), c + egui::vec2(1.5, -6.0)], s);
    p.add(egui::Shape::line(vec![c + egui::vec2(-4.5, -4.0), c + egui::vec2(-3.5, 6.0), c + egui::vec2(3.5, 6.0), c + egui::vec2(4.5, -4.0)], s));
    for x in [-1.5_f32, 1.5] { p.line_segment([c + egui::vec2(x, -1.5), c + egui::vec2(x, 3.5)], s); }
}

/// The blue that fills the one main button (white text on it), same in light and dark.
const BRAND: Color32 = Color32::from_rgb(0x16, 0x59, 0xC4);

fn bold(size: f32) -> FontId { FontId::new(size, egui::FontFamily::Name("bold".into())) }


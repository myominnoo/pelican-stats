mod ai;
mod commands;
mod data;
mod download;
mod expr;
mod rbridge;
mod runtime;
mod setup_ui;

use commands::{Graph, Interp, Kind};
use eframe::egui::{self, Color32, FontId, RichText, TextStyle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

// Keep all interface copy at the requested compact size. Results, commands,
// paths, and numbers retain their separate JetBrains Mono code size.
// Type scale (docs/DESIGN.md §4): Body 12, Title 12 bold, Small 11, Code 12.5. Set once here.
const TYPE_BODY: f32 = 12.0;
const TYPE_SMALL: f32 = 11.0;
const TYPE_CODE: f32 = 12.5;
const TYPE_SECTION: f32 = TYPE_BODY;
const TYPE_CARD: f32 = TYPE_BODY;
const TYPE_LABEL: f32 = TYPE_BODY;
const TYPE_CAPTION: f32 = TYPE_SMALL;
const TYPE_TINY: f32 = TYPE_SMALL;
const TITLE_BAR_HEIGHT: f32 = if cfg!(target_os = "macos") { 32.0 } else { 40.0 };
// 75% of the earlier 26/30 px, leaving a visible gap above and below.
const TITLE_CONTROL_HEIGHT: f32 = if cfg!(target_os = "macos") { 20.0 } else { 22.0 };
/// Titles are bold, not bigger.
const TITLE_TYPE: f32 = TYPE_BODY;

// Studio Light / Studio (dark) tokens from docs/craft-anything-design.md
#[derive(Clone, Copy)]
struct Pal { res_bg: Color32, err: Color32, success: Color32, cmd: Color32, txt: Color32, accent: Color32, chrome: Color32, line: Color32, separator: Color32, hover: Color32, quiet: Color32, card: Color32 }
fn palette(dark: bool) -> Pal {
    let h = |x: u32| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8);
    if dark {
        Pal { res_bg: h(0x1B1C1F), err: h(0xFF6259), success: h(0x5BBF8F), cmd: h(0xF2F1EE), txt: h(0xF2F1EE), accent: h(0x74AAFF), chrome: h(0x101014), line: h(0x343436), separator: h(0x242527), hover: h(0x2A2B2E), quiet: h(0x8D8D8D), card: h(0x1B1C1F) }
    } else {
        Pal { res_bg: h(0xFAF9F7), err: h(0xB3261E), success: h(0x127536), cmd: h(0x101014), txt: h(0x101014), accent: h(0x1659C4), chrome: h(0xE9E8E4), line: h(0xCECDCB), separator: h(0xDBDAD8), hover: h(0xE4E4E1), quiet: h(0x5D5C5E), card: h(0xFAF9F7) }
    }
}
fn pal(ctx: &egui::Context) -> Pal { palette(ctx.style().visuals.dark_mode) }

struct App {
    interp: Interp,
    log: Vec<(Kind, String)>,
    history: Vec<(String, bool)>,
    hist_pos: Option<usize>,
    input: String,
    graph: Option<Graph>,
    show_browser: bool,
    selected_var: Option<usize>,
    var_filter: String,
    screenshot: Option<String>,
    frame: u32,
    focus_cmd: bool,
    logo: Option<egui::TextureHandle>,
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
    ai_language: usize,
    ai_mode: bool,
    ai_status: String,
    ai_result: Option<Receiver<Result<String, String>>>,
    show_ai: bool,
    setup: setup_ui::Setup,
}

impl App {
    fn new(screenshot: Option<String>) -> Self {
        let rscript_path = detect_rscript().map(|p| p.display().to_string()).unwrap_or_default();
        let (r_connected, r_status_detail) = test_rscript(&rscript_path);
        let ai_backends = ai::detect();
        let ai_status = detection_summary(&ai_backends);
        let mut a = App {
            interp: Interp::new(), log: vec![], history: vec![], hist_pos: None, input: String::new(), graph: None,
            show_browser: false, selected_var: None, var_filter: String::new(), screenshot, frame: 0, focus_cmd: true, logo: None, theme: 1, show_settings: false, settings_section: 0, text_size: TYPE_CODE,
            rscript_path, r_connected, r_status_detail,
            ai_backends, ai_selected: 0, ai_prompt: String::new(), ai_language: 0, ai_mode: false,
            ai_status, ai_result: None, show_ai: false, setup: setup_ui::Setup::new(),
        };
        if !a.setup.ready() { a.settings_section = 2; a.show_settings = true; }
        for l in [
            "  ___  ____  _     ___ ___   _   _  _",
            " | _ \\| ___|| |   |_ _/ __| /_\\ | \\| |   Pelican Stats 1.0",
            " |  _/| _|  | |__  | | (__ / _ \\| .` |   Statistics and data analysis",
            " |_|  |____||____||___\\___/_/ \\_\\_|\\_|",
            "",
            "Type help for a list of commands, or sysuse to load example data.",
            "",
        ] { a.log.push((Kind::Text, l.into())); }
        if a.screenshot.is_some() {
            for c in ["sysuse", "summarize", "regress price mpg weight"] { a.submit(c.into()); }
        }
        a
    }

    fn submit(&mut self, cmd: String) {
        let cmd = cmd.trim().to_string();
        if cmd.is_empty() { return; }
        let (lines, graph, browse, open_dialog) = if let Some(code) = r_code(&cmd) {
            (self.run_r(code), None, false, false)
        } else {
            let out = self.interp.run(&cmd);
            (out.lines, out.graph, out.browse, out.open_dialog)
        };
        let ok = !lines.iter().any(|l| l.0 == Kind::Err);
        self.log.extend(lines);
        self.log.push((Kind::Text, String::new()));
        self.history.push((cmd, ok));
        self.hist_pos = None;
        if graph.is_some() { self.graph = graph; }
        if browse { self.show_browser = true; }
        if open_dialog { self.open_file(); }
        if self.log.len() > 20000 { self.log.drain(0..5000); }
    }

    fn run_r(&self, code: &str) -> Vec<(Kind, String)> {
        let mut lines = vec![(Kind::Cmd, format!(". r {code}"))];
        if code.trim().is_empty() {
            lines.push((Kind::Err, "type R code after r, for example: r print(mean(c(2, 4, 6)))".into()));
            return lines;
        }
        if !self.r_connected {
            lines.push((Kind::Err, "R is not connected. Open Settings to find or choose Rscript.".into()));
            return lines;
        }
        match run_rscript(&self.rscript_path, code) {
            Ok(output) => lines.extend(output),
            Err(e) => lines.push((Kind::Err, e)),
        }
        lines
    }

    fn open_file(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Data (CSV)", &["csv", "tsv", "txt"]).pick_file() {
            self.submit(format!("use \"{}\", clear", p.display()));
        }
    }
    fn save_file(&mut self) {
        if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv"]).set_file_name("data.csv").save_file() {
            self.submit(format!("save \"{}\", replace", p.display()));
        }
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
        let language = if self.ai_language == 0 { "Stata-style Pelican Stats command language" } else { "R" }.to_string();
        let request = request.to_string();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(ai::generate(&backend, &request, &language)); });
        self.ai_result = Some(rx);
        self.ai_status = "Writing a command…".into();
    }

    fn poll_ai(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.ai_result else { return; };
        match rx.try_recv() {
            Ok(Ok(code)) => {
                self.input = if self.ai_language == 0 { code } else { format!("r {code}") };
                self.ai_prompt.clear();
                self.ai_mode = false;
                self.ai_status = "Command ready to review. Press Enter to run it.".into();
                self.ai_result = None;
                self.focus_cmd = true;
            }
            Ok(Err(error)) => { self.ai_status = error; self.ai_result = None; }
            Err(mpsc::TryRecvError::Disconnected) => { self.ai_status = "The AI stopped before returning a command.".into(); self.ai_result = None; }
            Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(80)),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        self.poll_ai(ctx);
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if self.frame == 120 { ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot); }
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
        // ---------- Craft Anything-style title bar: identity and menus · workspace controls ----------
        let title_dark = ctx.style().visuals.dark_mode;
        let title_pl = palette(title_dark);
        egui::TopBottomPanel::top("title").exact_height(TITLE_BAR_HEIGHT)
            .frame(egui::Frame::none().fill(title_pl.chrome).stroke(egui::Stroke::new(1.0, title_pl.separator)))
            .show(ctx, |ui| {
            *ui.visuals_mut() = studio(title_dark);
            ui.style_mut().text_styles.insert(TextStyle::Body, FontId::new(TITLE_TYPE, egui::FontFamily::Proportional));
            ui.style_mut().text_styles.insert(TextStyle::Button, FontId::new(TITLE_TYPE, egui::FontFamily::Proportional));
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().interact_size.y = TITLE_CONTROL_HEIGHT;
                ui.spacing_mut().button_padding = egui::vec2(10.0, 2.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(BAR_INSET);
                if self.logo.is_none() {
                    if let Some((w, h, px)) = logo_rgba() {
                        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px);
                        self.logo = Some(ui.ctx().load_texture("logo", img, egui::TextureOptions::LINEAR));
                    }
                }
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new(t).fit_to_exact_size(egui::vec2(22.0, 22.0)).rounding(4.0));
                }
                ui.label(RichText::new("Pelican Stats").font(bold(TITLE_TYPE)).color(title_pl.cmd));
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(4.0);
                ui.menu_button("File", |ui| {
                    if ui.button("Open data…").clicked() { ui.close_menu(); self.open_file(); }
                    if ui.button("Save data as…").clicked() { ui.close_menu(); self.save_file(); }
                    if ui.button("Example dataset").clicked() { ui.close_menu(); self.submit("sysuse, clear".into()); }
                    ui.separator();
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
                    for (l, c) in [("Summary statistics", format!("summarize {v}")), ("Detailed summary", format!("summarize {v}, detail")), ("Frequency table", format!("tabulate {v}")), ("Correlation matrix", "correlate".into())] {
                        if ui.button(l).clicked() { ui.close_menu(); self.submit(c); }
                    }
                });
                ui.menu_button("Graphics", |ui| {
                    let v = self.selected_var.and_then(|i| self.interp.ds.vars.get(i)).map(|v| v.name.clone());
                    if ui.add_enabled(v.is_some(), egui::Button::new("Histogram of selected variable")).clicked() { ui.close_menu(); self.submit(format!("histogram {}", v.unwrap())); }
                });
                ui.menu_button("Help", |ui| { if ui.button("Command list").clicked() { ui.close_menu(); self.submit("help".into()); } });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !cfg!(target_os = "macos") {
                        if ui.add(egui::Button::new("✕").frame(false).min_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT))).on_hover_text("Close").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                        let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        if ui.add(egui::Button::new("□").frame(false).min_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT))).on_hover_text("Maximise").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max)); }
                        if ui.add(egui::Button::new("—").frame(false).min_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT))).on_hover_text("Minimise").clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)); }
                        ui.add_space(8.0);
                    }
                    ui.separator();
                    if icon_button(ui, Glyph::Gear, "Settings", self.show_settings, title_pl).clicked() { self.show_settings = !self.show_settings; }
                    ui.separator();
                    egui::Frame::none().fill(title_pl.card).stroke(egui::Stroke::new(1.0, title_pl.line)).rounding(4.0).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.selectable_value(&mut self.ai_mode, false, "Command");
                            ui.selectable_value(&mut self.ai_mode, true, "Ask AI");
                        });
                    });
                    let selected = self.ai_backends.get(self.ai_selected).map(|b| b.name.as_str()).unwrap_or("No AI detected");
                    egui::ComboBox::from_id_salt("title-ai-backend").selected_text(format!("AI · {selected}")).width(170.0).show_ui(ui, |ui| {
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
                    if theme_toggle(ui, &mut self.theme, title_pl) { set_theme(ctx, self.theme); }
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
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let b = |ui: &mut egui::Ui, t: &str, tip: &str| ui.add(egui::Button::new(RichText::new(t).size(TYPE_LABEL)).min_size(egui::vec2(30.0, TITLE_CONTROL_HEIGHT))).on_hover_text(tip).clicked();
                if b(ui, "📂 Open", "Open a CSV data file") { self.open_file(); }
                if b(ui, "💾 Save", "Save data as CSV") { self.save_file(); }
                ui.separator();
                if b(ui, "📈 Graph", "Show last graph") { if self.graph.is_none() { self.log.push((Kind::Err, "no graph yet — try histogram or scatter".into())); } }
                if b(ui, "▦ Data Editor", "Browse the data") { self.submit("browse".into()); }
                if b(ui, "ℹ Describe", "Describe the dataset") { self.submit("describe".into()); }
                if b(ui, "Σ Summarize", "Summary statistics") { self.submit("summarize".into()); }
                ui.separator();
                if b(ui, "🗑 Clear results", "Clear the Results window") { self.log.clear(); }
            });
        });

        if self.show_settings {
            let mut close_settings = false;
            let dialog_width = ctx.screen_rect().width().min(980.0) - 48.0;
            let dialog_height = ctx.screen_rect().height().min(720.0) - 48.0;
            egui::Area::new(egui::Id::new("settings-dim"))
                .order(egui::Order::Foreground)
                .fixed_pos(ctx.screen_rect().min)
                .show(ctx, |ui| {
                    let (rect, response) = ui.allocate_exact_size(ctx.screen_rect().size(), egui::Sense::click());
                    ui.painter().rect_filled(rect, 0.0, Color32::from_black_alpha(135));
                    if response.clicked() { close_settings = true; }
                });
            egui::Area::new(egui::Id::new("settings-dialog"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                  egui::Frame::none().fill(pl.card).stroke(egui::Stroke::new(1.0, pl.line)).rounding(8.0).shadow(ctx.style().visuals.window_shadow).inner_margin(0.0).show(ui, |ui| {
                    ui.set_min_size(egui::vec2(dialog_width, dialog_height));
                    ui.set_max_size(egui::vec2(dialog_width, dialog_height));
                    ui.allocate_ui_with_layout(egui::vec2(dialog_width, 44.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(24.0);
                        ui.label(RichText::new("Settings").font(bold(TITLE_TYPE)).color(pl.txt));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.add_space(20.0);
                            if ui.add(egui::Button::new(RichText::new("×").size(TITLE_TYPE).color(pl.quiet)).frame(false).min_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT))).on_hover_text("Close settings").clicked() {
                                close_settings = true;
                            }
                        });
                    });
                    ui.separator();
                    ui.horizontal_top(|ui| {
                        ui.allocate_ui_with_layout(egui::vec2(210.0, dialog_height - 74.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.add_space(24.0);
                            ui.spacing_mut().item_spacing.y = 8.0;
                            for (index, icon, label) in [(0, "⚙", "General"), (1, "▣", "AI"), (2, "R", "Runtime")] {
                                let selected = self.settings_section == index;
                                let text = RichText::new(format!("{icon}   {label}")).font(if selected { bold(TYPE_BODY) } else { FontId::new(TYPE_BODY, egui::FontFamily::Proportional) });
                                if ui.add_sized([186.0, 48.0], egui::SelectableLabel::new(selected, text)).clicked() {
                                    self.settings_section = index;
                                }
                            }
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                          ui.set_width(dialog_width - 260.0);
                          egui::ScrollArea::vertical().id_salt("settings-content").auto_shrink([false, false]).show(ui, |ui| {
                            ui.set_width(dialog_width - 276.0);
                            ui.add_space(24.0);
                            match self.settings_section {
                                0 => {
                                    ui.label(RichText::new("General").font(bold(TITLE_TYPE)));
                                    ui.label(RichText::new("Choose how Pelican Stats looks and how results are displayed.").size(TYPE_BODY).color(pl.quiet));
                                    ui.add_space(16.0);
                                    setting_card(ui, pl, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(RichText::new("Appearance").font(bold(TYPE_BODY)));
                                                ui.label(RichText::new("Follow your computer or choose a theme.").size(TYPE_BODY).color(pl.quiet));
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if theme_toggle(ui, &mut self.theme, pl) { set_theme(ctx, self.theme); }
                                            });
                                        });
                                    });
                                    ui.add_space(16.0);
                                    setting_card(ui, pl, |ui| {
                                        ui.label(RichText::new("Results text").font(bold(TYPE_BODY)));
                                        ui.label(RichText::new("Adjust the monospaced text used in Results and commands.").size(TYPE_BODY).color(pl.quiet));
                                        ui.add_space(12.0);
                                        ui.add(egui::Slider::new(&mut self.text_size, 10.0..=18.0).step_by(0.5).suffix(" pt"));
                                    });
                                }
                                1 => {
                                    let providers = self.ai_backends.iter().filter(|b| b.kind == ai::BackendKind::Provider).count();
                                    let harnesses = self.ai_backends.iter().filter(|b| b.kind == ai::BackendKind::Harness).count();
                                    ui.label(RichText::new("AI").font(bold(TITLE_TYPE)));
                                    ui.label(RichText::new("Choose the assistant that writes commands for you to review.").size(TYPE_BODY).color(pl.quiet));
                                    ui.add_space(16.0);
                                    setting_card(ui, pl, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(RichText::new(self.ai_backends.get(self.ai_selected).map(|b| b.name.as_str()).unwrap_or("No AI selected")).font(bold(TYPE_BODY)));
                                                ui.label(RichText::new(self.ai_backends.get(self.ai_selected).map(|b| b.detail.as_str()).unwrap_or("Run detection to find providers and signed-in tools.")).size(TYPE_BODY).color(pl.quiet));
                                            });
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.button("Detect").clicked() { self.detect_ai(); }
                                            });
                                        });
                                        ui.add_space(12.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(format!("Providers ({providers})")).font(bold(TYPE_BODY)));
                                            ui.label(RichText::new(format!("Harnesses ({harnesses})")).font(bold(TYPE_BODY)));
                                        });
                                        if !self.ai_backends.is_empty() {
                                            egui::ComboBox::from_id_salt("ai-backend-settings").selected_text(&self.ai_backends[self.ai_selected].name).width(320.0).show_ui(ui, |ui| {
                                                for (index, backend) in self.ai_backends.iter().enumerate() {
                                                    ui.selectable_value(&mut self.ai_selected, index, &backend.name);
                                                }
                                            });
                                        }
                                        ui.label(RichText::new(&self.ai_status).size(TYPE_BODY).color(if self.ai_result.is_some() { pl.accent } else { pl.quiet }));
                                    });
                                    ui.add_space(16.0);
                                    ui.label(RichText::new("Found on this computer").font(bold(TYPE_BODY)));
                                    ui.add_space(8.0);
                                    if self.ai_backends.is_empty() {
                                        setting_card(ui, pl, |ui| { ui.label(RichText::new("Nothing ready yet. Start a local model or sign in to a supported coding tool, then choose Detect.").size(TYPE_BODY).color(pl.quiet)); });
                                    } else {
                                        let backend_rows: Vec<(String, String)> = self.ai_backends.iter().map(|b| (b.name.clone(), b.detail.clone())).collect();
                                        for (index, (name, detail)) in backend_rows.iter().enumerate() {
                                            setting_card(ui, pl, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(RichText::new(name).font(bold(TYPE_BODY)));
                                                        ui.label(RichText::new(detail).size(TYPE_BODY).color(pl.quiet));
                                                    });
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui.selectable_label(self.ai_selected == index, if self.ai_selected == index { "In use" } else { "Use" }).clicked() { self.ai_selected = index; }
                                                    });
                                                });
                                            });
                                            ui.add_space(8.0);
                                        }
                                    }
                                }
                                _ => {
                                    ui.label(RichText::new("R runtime").font(bold(TITLE_TYPE)));
                                    ui.label(RichText::new("Pelican Stats does its statistics with its own private copy of R. Your own R is not used for this.").size(TYPE_BODY).color(pl.quiet));
                                    ui.add_space(16.0);
                                    ui.label(RichText::new("Private R").font(bold(TYPE_BODY)));
                                    setting_card(ui, pl, |ui| { self.setup.panel(ui, pl); });
                                    ui.add_space(16.0);
                                    ui.label(RichText::new("Your own R (for the r command, until the private R bridge is ready)").font(bold(TYPE_BODY)));
                                    setting_card(ui, pl, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(if self.r_connected { "●  Connected" } else { "●  Not found" }).font(bold(TYPE_BODY)).color(if self.r_connected { pl.success } else { pl.err }));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.button("Find automatically").clicked() {
                                                    self.rscript_path = detect_rscript().map(|p| p.display().to_string()).unwrap_or_default();
                                                    (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path);
                                                }
                                            });
                                        });
                                        ui.label(RichText::new(&self.r_status_detail).size(TYPE_BODY).color(pl.quiet));
                                        ui.add_space(12.0);
                                        ui.label(RichText::new("Rscript executable").font(bold(TYPE_BODY)));
                                        ui.horizontal(|ui| {
                                            let response = ui.add(egui::TextEdit::singleline(&mut self.rscript_path).desired_width(380.0).hint_text("Choose Rscript or enter its full path"));
                                            if response.changed() {
                                                self.r_connected = false;
                                                self.r_status_detail = "Choose Test connection to verify this path.".into();
                                            }
                                            if ui.button("Choose…").clicked() {
                                                let mut picker = rfd::FileDialog::new().set_title("Choose the Rscript executable");
                                                if let Some(parent) = Path::new(&self.rscript_path).parent().filter(|p| p.exists()) { picker = picker.set_directory(parent); }
                                                if let Some(path) = picker.pick_file() {
                                                    self.rscript_path = path.display().to_string();
                                                    (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path);
                                                }
                                            }
                                        });
                                        if ui.add_enabled(!self.rscript_path.trim().is_empty(), egui::Button::new("Test connection")).clicked() {
                                            (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path);
                                        }
                                    });
                                }
                            }
                            ui.add_space(24.0);
                          });
                        });
                    });
                  });
                });
            if close_settings || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.show_settings = false; }
        }

        self.setup.poll();
        // ---------- status bar ----------
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let ds = &self.interp.ds;
            ui.horizontal(|ui| {
                ui.label(RichText::new(std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()).size(TYPE_CAPTION));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("Vars: {}   Obs: {}{}", ds.vars.len(), ds.nobs(), if ds.changed { "   (modified)" } else { "" })).size(TYPE_CAPTION));
                    ui.separator();
                    let (text, tip, ok) = self.setup.status_line();
                    let col = if ok { pal(ui.ctx()).success } else { pal(ui.ctx()).quiet };
                    let r = ui.add(egui::Button::new(RichText::new(text).size(TYPE_CAPTION).color(col)).frame(false).min_size(egui::vec2(0.0, 18.0)))
                        .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
                    if r.hovered() { ui.painter().rect_stroke(r.rect, 4.0, egui::Stroke::new(1.0, pal(ui.ctx()).line)); }
                    if r.clicked() { self.settings_section = 2; self.show_settings = true; }
                });
            });
        });

        // ---------- command + AI composer ----------
        egui::TopBottomPanel::bottom("command").min_height(126.0).show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.ai_mode, false, "Command");
                ui.selectable_value(&mut self.ai_mode, true, "Ask AI");
                if !self.ai_status.is_empty() {
                    ui.label(RichText::new(&self.ai_status).size(TYPE_CAPTION).color(if self.ai_result.is_some() { pl.accent } else { pl.quiet }));
                }
            });
            egui::Frame::none().fill(pl.card).stroke(egui::Stroke::new(1.0, pl.line)).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 8.0)).show(ui, |ui| {
                if self.ai_mode {
                    let busy = self.ai_result.is_some();
                    let response = ui.add_enabled(!busy, egui::TextEdit::multiline(&mut self.ai_prompt).desired_rows(2).desired_width(f32::INFINITY).hint_text("Ask for a Stata command or R function…"));
                    let send_key = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("ai-language").selected_text(if self.ai_language == 0 { "Stata command" } else { "R function" }).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.ai_language, 0, "Stata command");
                            ui.selectable_value(&mut self.ai_language, 1, "R function");
                        });
                        let selected = self.ai_backends.get(self.ai_selected).map(|b| b.name.as_str()).unwrap_or("No AI detected");
                        egui::ComboBox::from_id_salt("ai-backend").selected_text(selected).show_ui(ui, |ui| for (index, backend) in self.ai_backends.iter().enumerate() {
                            ui.selectable_value(&mut self.ai_selected, index, &backend.name);
                        });
                        ui.label(RichText::new("Enter to write · Shift+Enter for a new line").size(TYPE_CAPTION).color(pl.quiet));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ready = !busy && !self.ai_prompt.trim().is_empty();
                            if ui.add_enabled(ready, egui::Button::new(if busy { "Writing…" } else { "Write command" })).clicked() { self.ask_ai(); }
                        });
                    });
                    if send_key && !busy { self.ask_ai(); }
                } else {
                    let response = ui.add(egui::TextEdit::multiline(&mut self.input).font(TextStyle::Monospace).desired_rows(2).desired_width(f32::INFINITY).hint_text("Type a command, e.g. summarize price"));
                    if self.focus_cmd && self.screenshot.is_none() { response.request_focus(); self.focus_cmd = false; }
                    let run_key = response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Enter to run · Shift+Enter for a new line").size(TYPE_CAPTION).color(pl.quiet));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add_enabled(!self.input.trim().is_empty(), egui::Button::new("Run")).clicked() {
                                let command = std::mem::take(&mut self.input);
                                self.submit(command);
                            }
                        });
                    });
                    if run_key {
                        let command = std::mem::take(&mut self.input);
                        self.submit(command);
                        self.focus_cmd = true;
                    }
                    if response.has_focus() && !self.history.is_empty() && !ui.input(|i| i.modifiers.shift) {
                        let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
                        let n = self.history.len();
                        if up { let p = self.hist_pos.map(|p| p.saturating_sub(1)).unwrap_or(n - 1); self.hist_pos = Some(p); self.input = self.history[p].0.clone(); }
                        if down { match self.hist_pos { Some(p) if p + 1 < n => { self.hist_pos = Some(p + 1); self.input = self.history[p + 1].0.clone(); } _ => { self.hist_pos = None; self.input.clear(); } } }
                    }
                }
            });
            ui.add_space(6.0);
        });

        // ---------- Review (history) ----------
        egui::SidePanel::left("review").default_width(210.0).frame(egui::Frame::none().fill(pl.chrome).inner_margin(12.0).stroke(egui::Stroke::new(1.0, pl.line))).show(ctx, |ui| {
            ui.label(RichText::new("History").font(bold(TYPE_CARD)));
            ui.separator();
            let mut run = None;
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for (i, (c, ok)) in self.history.iter().enumerate() {
                    let t = RichText::new(format!("{:>3}  {c}", i + 1)).monospace().color(if *ok { pl.txt } else { pl.err });
                    let r = ui.add(egui::Label::new(t).sense(egui::Sense::click())).on_hover_text("Click to copy, double-click to run");
                    if r.double_clicked() { run = Some(c.clone()); } else if r.clicked() { self.input = c.clone(); }
                }
            });
            if let Some(c) = run { self.submit(c); }
        });

        // ---------- Variables + Properties ----------
        egui::SidePanel::right("vars").default_width(280.0).frame(egui::Frame::none().fill(pl.chrome).inner_margin(12.0).stroke(egui::Stroke::new(1.0, pl.line))).show(ctx, |ui| {
            ui.label(RichText::new("Variables").font(bold(TYPE_CARD)));
            ui.add(egui::TextEdit::singleline(&mut self.var_filter).hint_text("🔍 Filter variables here"));
            ui.separator();
            let avail = ui.available_height();
            let ds = &self.interp.ds;
            let mut add = None;
            egui::ScrollArea::vertical().id_salt("vl").max_height(avail * 0.55).show(ui, |ui| {
                egui::Grid::new("vg").striped(true).num_columns(2).min_col_width(70.0).show(ui, |ui| {
                    ui.label(RichText::new("Name").font(bold(TYPE_SMALL)));
                    ui.label(RichText::new("Label").font(bold(TYPE_SMALL)));
                    ui.end_row();
                    for (i, v) in ds.vars.iter().enumerate() {
                        if !self.var_filter.is_empty() && !v.name.contains(&self.var_filter) && !v.label.to_lowercase().contains(&self.var_filter.to_lowercase()) { continue; }
                        let r = ui.selectable_label(self.selected_var == Some(i), &v.name);
                        if r.clicked() { self.selected_var = Some(i); }
                        if r.double_clicked() { add = Some(v.name.clone()); }
                        ui.label(RichText::new(commands::short(&v.label, 28)).color(Color32::GRAY));
                        ui.end_row();
                    }
                });
            });
            if let Some(n) = add { if !self.input.is_empty() && !self.input.ends_with(' ') { self.input.push(' '); } self.input.push_str(&n); self.input.push(' '); self.focus_cmd = true; }
            ui.separator();
            ui.label(RichText::new("Properties").font(bold(TYPE_CARD)));
            ui.separator();
            egui::Grid::new("props").num_columns(2).show(ui, |ui| {
                let ds = &self.interp.ds;
                ui.label(RichText::new("Variable").font(bold(TYPE_SMALL))); ui.end_row();
                if let Some(v) = self.selected_var.and_then(|i| ds.vars.get(i)) {
                    for (k, val) in [("Name", v.name.clone()), ("Label", v.label.clone()), ("Type", v.type_name()), ("Format", if v.is_str() { "%s".into() } else { "%9.0g".into() })] {
                        ui.label(k); ui.label(val); ui.end_row();
                    }
                }
                ui.label(RichText::new("Data").font(bold(TYPE_SMALL))); ui.end_row();
                for (k, val) in [("Source", ds.path.clone()), ("Label", ds.label.clone()), ("Variables", ds.vars.len().to_string()), ("Observations", ds.nobs().to_string())] {
                    ui.label(k); ui.label(commands::short(&val, 30)); ui.end_row();
                }
            });
        });

        // ---------- Results ----------
        egui::CentralPanel::default().frame(egui::Frame::none().fill(pal(ctx).res_bg).inner_margin(8.0)).show(ctx, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                let font = FontId::monospace(self.text_size);
                for (k, l) in &self.log {
                    let c = match k { Kind::Cmd => pl.cmd, Kind::Text => pl.txt, Kind::Err => pl.err };
                    let mut t = RichText::new(l).font(font.clone()).color(c);
                    if *k == Kind::Cmd { t = t.strong(); }
                    ui.add(egui::Label::new(t).wrap_mode(egui::TextWrapMode::Extend));
                }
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
            egui::Window::new("Graph").open(&mut open).default_size([560.0, 420.0]).resizable(true).show(ctx, |ui| draw_graph(ui, &g));
            if !open { self.graph = None; }
        }
    }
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
    };
    let tx = |x: f64| plot.left() + ((x - xr.0) / (xr.1 - xr.0)) as f32 * plot.width();
    let ty = |y: f64| plot.bottom() - ((y - yr.0) / (yr.1 - yr.0)) as f32 * plot.height();
    let grid = egui::Stroke::new(1.0, Color32::from_rgb(225, 230, 232));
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
            p.rect_stroke(r, 0.0, egui::Stroke::new(1.0, Color32::WHITE));
        },
        Graph::Scatter { pts, fit, .. } => {
            for q in pts { p.circle_filled(egui::pos2(tx(q[0]), ty(q[1])), 3.0, Color32::from_rgb(26, 71, 111)); }
            if let Some((a, b)) = fit {
                p.line_segment([egui::pos2(tx(xr.0), ty(a + b * xr.0)), egui::pos2(tx(xr.1), ty(a + b * xr.1))], egui::Stroke::new(2.0, Color32::from_rgb(144, 53, 59)));
            }
        }
    }
    p.text(egui::pos2(plot.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, xl, FontId::proportional(TYPE_LABEL), Color32::BLACK);
    p.text(egui::pos2(rect.left() + 4.0, plot.top() - 4.0), egui::Align2::LEFT_BOTTOM, yl, FontId::proportional(TYPE_LABEL), Color32::from_rgb(0x16, 0x59, 0xC4));
}

/// The original names "Menlo-Regular"/"Monaco" (fixed-pitch, Results) and "Helvetica" in its binary.
/// Use the system copies when present; otherwise keep egui's built-in Hack / Ubuntu-Light.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, paths: &[&str], fam: egui::FontFamily| {
        for p in paths {
            if let Ok(bytes) = std::fs::read(p) {
                fonts.font_data.insert(name.into(), egui::FontData::from_owned(bytes));
                fonts.families.entry(fam).or_default().insert(0, name.into());
                return;
            }
        }
    };
    let _ = &mut add;
    // Figtree (interface) and JetBrains Mono (results/code), OFL, see assets/fonts/OFL-*.txt
    fonts.font_data.insert("figtree".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/Figtree-Regular.ttf")));
    fonts.font_data.insert("figtree-medium".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/Figtree-Medium.ttf")));
    fonts.font_data.insert("figtree-semibold".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/Figtree-SemiBold.ttf")));
    fonts.font_data.insert("jbmono".into(), egui::FontData::from_static(include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf")));
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "figtree".into());
    fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "jbmono".into());
    let rest = fonts.families[&egui::FontFamily::Proportional][1..].to_vec();
    for (fam, first) in [("bold", "figtree-semibold"), ("medium", "figtree-medium")] {
        let mut v = vec![first.to_string()];
        v.extend(rest.iter().cloned());
        fonts.families.insert(egui::FontFamily::Name(fam.into()), v);
    }
    ctx.set_fonts(fonts);
}

fn nice(v: f64) -> String {
    let a = v.abs();
    if a >= 1000.0 || a == 0.0 { format!("{:.0}", v) } else if a >= 10.0 { format!("{:.1}", v) } else { format!("{:.3}", v).trim_end_matches('0').trim_end_matches('.').to_string() }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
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
        apply_theme(&cc.egui_ctx);
        set_theme(&cc.egui_ctx, 1);
        install_fonts(&cc.egui_ctx);
        Ok(Box::new(App::new(shot)))
    }))
}

/// Studio Light theme and the fixed type/spacing scales from docs/craft-anything-design.md.
fn apply_theme(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Light, studio(false));
    ctx.set_visuals_of(egui::Theme::Dark, studio(true));
    ctx.all_styles_mut(|st| {
        use egui::FontFamily::{Monospace, Proportional};
        st.text_styles = [
            (TextStyle::Heading, FontId::new(TYPE_SECTION, egui::FontFamily::Name("bold".into()))),
            (TextStyle::Body, FontId::new(TYPE_BODY, Proportional)),
            (TextStyle::Button, FontId::new(TYPE_BODY, Proportional)),
            (TextStyle::Small, FontId::new(TYPE_SMALL, Proportional)),
            (TextStyle::Monospace, FontId::new(TYPE_CODE, Monospace)),
        ].into();
        st.spacing.item_spacing = egui::vec2(8.0, 8.0);
        st.spacing.button_padding = egui::vec2(10.0, 2.0);
        st.spacing.interact_size.y = TITLE_CONTROL_HEIGHT;
        st.spacing.menu_margin = egui::Margin::same(6.0);
        st.interaction.selectable_labels = false;
        st.animation_time = 0.1;
    });
}

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo/pelican-stats.png");

fn logo_rgba() -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(LOGO_PNG).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Room for the macOS traffic lights plus one 8-point spacing step before the logo.
const BAR_INSET: f32 = if cfg!(target_os = "macos") { 84.0 } else { 12.0 };

#[derive(Clone, Copy, PartialEq)]
enum Glyph { Auto, Sun, Moon, Gear }

/// Line icons drawn with the painter, so they look the same everywhere.
fn glyph(p: &egui::Painter, c: egui::Pos2, g: Glyph, ink: Color32, bg: Color32, k: f32) {
    let st = egui::Stroke::new(1.5, ink);
    match g {
        Glyph::Auto => {
            p.circle_stroke(c, 7.0 * k, st);
            let pts: Vec<egui::Pos2> = (0..=16).map(|i| { let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / 16.0; c + egui::vec2(a.cos(), -a.sin()) * 7.0 * k }).collect();
            p.add(egui::Shape::convex_polygon(pts, ink, egui::Stroke::NONE));
        }
        Glyph::Sun => {
            p.circle_stroke(c, 4.0 * k, st);
            for i in 0..8 { let a = i as f32 * std::f32::consts::FRAC_PI_4; let d = egui::vec2(a.cos(), a.sin()); p.line_segment([c + d * 6.5 * k, c + d * 8.5 * k], st); }
        }
        Glyph::Moon => {
            p.circle_filled(c, 7.0 * k, ink);
            p.circle_filled(c + egui::vec2(3.5 * k, -2.5 * k), 6.0 * k, bg);
        }
        Glyph::Gear => {
            for i in 0..8 { let a = i as f32 * std::f32::consts::FRAC_PI_4; let d = egui::vec2(a.cos(), a.sin()); p.line_segment([c + d * 5.5 * k, c + d * 8.5 * k], egui::Stroke::new(2.5 * k, ink)); }
            p.circle_filled(c, 6.0 * k, bg);
            p.circle_stroke(c, 6.0 * k, st);
            p.circle_stroke(c, 2.5 * k, st);
        }
    }
}

fn icon_button(ui: &mut egui::Ui, g: Glyph, tip: &str, on: bool, pl: Pal) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT), egui::Sense::click());
    let bg = if on { pl.hover } else if resp.hovered() { pl.hover } else { pl.chrome };
    if bg != pl.chrome { ui.painter().rect_filled(r, 7.0, bg); }
    glyph(ui.painter(), r.center(), g, pl.cmd, bg, 1.0);
    resp.on_hover_text(tip)
}

/// Auto · Light · Dark, as in pelican-down. Returns true when the choice changed.
fn theme_toggle(ui: &mut egui::Ui, v: &mut u8, pl: Pal) -> bool {
    let mut ch = false;
    egui::Frame::none().fill(pl.chrome).stroke(egui::Stroke::new(1.0, pl.line)).rounding(8.0).inner_margin(egui::Margin::same(1.0)).show(ui, |ui| {
        ui.allocate_ui_with_layout(egui::vec2(TITLE_CONTROL_HEIGHT * 3.0, TITLE_CONTROL_HEIGHT - 2.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, g, t) in [(0u8, Glyph::Auto, "Theme: follow the system"), (1, Glyph::Sun, "Theme: light"), (2, Glyph::Moon, "Theme: dark")] {
                let on = *v == k;
                let (r, resp) = ui.allocate_exact_size(egui::vec2(TITLE_CONTROL_HEIGHT, TITLE_CONTROL_HEIGHT - 2.0), egui::Sense::click());
                let bg = if on { pl.card } else if resp.hovered() { pl.hover } else { pl.chrome };
                if on { ui.painter().rect(r, 7.0, bg, egui::Stroke::new(1.0, pl.line)); } else if resp.hovered() { ui.painter().rect_filled(r, 7.0, bg); }
                glyph(ui.painter(), r.center(), g, if on { pl.cmd } else { pl.quiet }, bg, 0.75);
                if resp.on_hover_text(t).clicked() && !on { *v = k; ch = true; }
            }
        });
    });
    ch
}

fn set_theme(ctx: &egui::Context, v: u8) {
    ctx.set_theme(match v { 0 => egui::ThemePreference::System, 2 => egui::ThemePreference::Dark, _ => egui::ThemePreference::Light });
}

fn setting_card(ui: &mut egui::Ui, pl: Pal, content: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(pl.res_bg)
        .stroke(egui::Stroke::new(1.0, pl.line))
        .rounding(8.0)
        .inner_margin(16.0)
        .show(ui, content);
}

fn studio(dark: bool) -> egui::Visuals {
    // Same mapping as pelican-down's look::theme: page, side, card, line, ink, quiet, sel, hover.
    let h = |x: u32| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8);
    let (page, card, line, ink, sel, hover, accent, bubble, warn, bad) = if dark {
        (h(0x121316), h(0x1B1C1F), h(0x343436), h(0xF2F1EE), h(0x333437), h(0x2A2B2E), h(0x74AAFF), h(0x1D2F4F), h(0xE0A23A), h(0xFF6259))
    } else {
        (h(0xF2F1EE), h(0xFAF9F7), h(0xCECDCB), h(0x101014), h(0xDBDAD8), h(0xE4E4E1), h(0x1659C4), h(0xDFE8F9), h(0x9A6700), h(0xB3261E))
    };
    let st = |c| egui::Stroke::new(1.0, c);
    let mut v = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = page;
    v.window_fill = page;
    v.extreme_bg_color = card;
    v.faint_bg_color = card;
    v.code_bg_color = card;
    v.window_stroke = st(line);
    v.window_rounding = egui::Rounding::same(8.0);
    v.menu_rounding = egui::Rounding::same(8.0);
    v.selection.bg_fill = bubble;
    v.selection.stroke = st(accent);
    v.hyperlink_color = accent;
    v.warn_fg_color = warn;
    v.error_fg_color = bad;
    v.popup_shadow = egui::epaint::Shadow { offset: egui::vec2(0.0, 4.0), blur: 16.0, spread: 0.0, color: Color32::from_black_alpha(if dark { 120 } else { 20 }) };
    v.window_shadow = v.popup_shadow;
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke = st(ink);
    w.noninteractive.bg_stroke = st(line);
    w.noninteractive.weak_bg_fill = page;
    w.noninteractive.bg_fill = page;
    for (s, fill, edge) in [(&mut w.inactive, card, line), (&mut w.hovered, hover, line.lerp_to_gamma(ink, 0.35)), (&mut w.active, sel, ink), (&mut w.open, hover, line)] {
        s.weak_bg_fill = fill;
        s.bg_fill = fill;
        s.bg_stroke = st(edge);
        s.fg_stroke = st(ink);
        s.rounding = egui::Rounding::same(6.0);
        s.expansion = 0.0;
    }
    v
}

fn bold(size: f32) -> FontId { FontId::new(size, egui::FontFamily::Name("bold".into())) }


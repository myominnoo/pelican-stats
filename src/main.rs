mod commands;
mod data;
mod expr;

use commands::{Graph, Interp, Kind};
use eframe::egui::{self, Color32, FontId, RichText, TextStyle};

const RES_BG: Color32 = Color32::from_rgb(255, 255, 255);
const ERR: Color32 = Color32::from_rgb(200, 30, 30);
const CMD: Color32 = Color32::from_rgb(20, 20, 20);
const TXT: Color32 = Color32::from_rgb(40, 40, 40);
const ACCENT: Color32 = Color32::from_rgb(28, 92, 160);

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
}

impl App {
    fn new(screenshot: Option<String>) -> Self {
        let mut a = App {
            interp: Interp::new(), log: vec![], history: vec![], hist_pos: None, input: String::new(), graph: None,
            show_browser: false, selected_var: None, var_filter: String::new(), screenshot, frame: 0, focus_cmd: true,
        };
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
        let out = self.interp.run(&cmd);
        let ok = !out.lines.iter().any(|l| l.0 == Kind::Err);
        self.log.extend(out.lines);
        self.log.push((Kind::Text, String::new()));
        self.history.push((cmd, ok));
        self.hist_pos = None;
        if out.graph.is_some() { self.graph = out.graph; }
        if out.browse { self.show_browser = true; }
        if out.open_dialog { self.open_file(); }
        if self.log.len() > 20000 { self.log.drain(0..5000); }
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
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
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

        // ---------- menu + toolbar ----------
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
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
            });
            ui.horizontal(|ui| {
                let b = |ui: &mut egui::Ui, t: &str, tip: &str| ui.add(egui::Button::new(RichText::new(t).size(13.0)).min_size(egui::vec2(30.0, 24.0))).on_hover_text(tip).clicked();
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

        // ---------- status bar ----------
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            let ds = &self.interp.ds;
            ui.horizontal(|ui| {
                ui.label(RichText::new(std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("Vars: {}   Obs: {}{}", ds.vars.len(), ds.nobs(), if ds.changed { "   (modified)" } else { "" })).small());
                });
            });
        });

        // ---------- command box ----------
        egui::TopBottomPanel::bottom("command").min_height(64.0).show(ctx, |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("Command").strong());
            let r = ui.add(egui::TextEdit::singleline(&mut self.input).font(TextStyle::Monospace).desired_width(f32::INFINITY).hint_text("Type a command, e.g. summarize price"));
            if self.focus_cmd && self.screenshot.is_none() { r.request_focus(); self.focus_cmd = false; }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let c = std::mem::take(&mut self.input);
                self.submit(c);
                r.request_focus();
            }
            if r.has_focus() && !self.history.is_empty() {
                let (up, down) = ui.input(|i| (i.key_pressed(egui::Key::ArrowUp), i.key_pressed(egui::Key::ArrowDown)));
                let n = self.history.len();
                if up { let p = self.hist_pos.map(|p| p.saturating_sub(1)).unwrap_or(n - 1); self.hist_pos = Some(p); self.input = self.history[p].0.clone(); }
                if down { match self.hist_pos { Some(p) if p + 1 < n => { self.hist_pos = Some(p + 1); self.input = self.history[p + 1].0.clone(); } _ => { self.hist_pos = None; self.input.clear(); } } }
            }
            ui.add_space(4.0);
        });

        // ---------- Review (history) ----------
        egui::SidePanel::left("review").default_width(210.0).show(ctx, |ui| {
            ui.heading(RichText::new("History").size(15.0));
            ui.separator();
            let mut run = None;
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
                for (i, (c, ok)) in self.history.iter().enumerate() {
                    let t = RichText::new(format!("{:>3}  {c}", i + 1)).monospace().color(if *ok { TXT } else { ERR });
                    let r = ui.add(egui::Label::new(t).sense(egui::Sense::click())).on_hover_text("Click to copy, double-click to run");
                    if r.double_clicked() { run = Some(c.clone()); } else if r.clicked() { self.input = c.clone(); }
                }
            });
            if let Some(c) = run { self.submit(c); }
        });

        // ---------- Variables + Properties ----------
        egui::SidePanel::right("vars").default_width(280.0).show(ctx, |ui| {
            ui.heading(RichText::new("Variables").size(15.0));
            ui.add(egui::TextEdit::singleline(&mut self.var_filter).hint_text("🔍 Filter variables here"));
            ui.separator();
            let avail = ui.available_height();
            let ds = &self.interp.ds;
            let mut add = None;
            egui::ScrollArea::vertical().id_salt("vl").max_height(avail * 0.55).show(ui, |ui| {
                egui::Grid::new("vg").striped(true).num_columns(2).min_col_width(70.0).show(ui, |ui| {
                    ui.label(RichText::new("Name").strong());
                    ui.label(RichText::new("Label").strong());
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
            ui.heading(RichText::new("Properties").size(15.0));
            ui.separator();
            egui::Grid::new("props").num_columns(2).show(ui, |ui| {
                let ds = &self.interp.ds;
                ui.label(RichText::new("Variable").strong()); ui.end_row();
                if let Some(v) = self.selected_var.and_then(|i| ds.vars.get(i)) {
                    for (k, val) in [("Name", v.name.clone()), ("Label", v.label.clone()), ("Type", v.type_name()), ("Format", if v.is_str() { "%s".into() } else { "%9.0g".into() })] {
                        ui.label(k); ui.label(val); ui.end_row();
                    }
                }
                ui.label(RichText::new("Data").strong()); ui.end_row();
                for (k, val) in [("Source", ds.path.clone()), ("Label", ds.label.clone()), ("Variables", ds.vars.len().to_string()), ("Observations", ds.nobs().to_string())] {
                    ui.label(k); ui.label(commands::short(&val, 30)); ui.end_row();
                }
            });
        });

        // ---------- Results ----------
        egui::CentralPanel::default().frame(egui::Frame::none().fill(RES_BG).inner_margin(8.0)).show(ctx, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                let font = FontId::monospace(12.5);
                for (k, l) in &self.log {
                    let c = match k { Kind::Cmd => CMD, Kind::Text => TXT, Kind::Err => ERR };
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
                    for v in &ds.vars { h.col(|ui| { ui.label(RichText::new(&v.name).strong()); }); }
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
    let font = FontId::proportional(11.0);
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
    p.text(egui::pos2(plot.center().x, rect.bottom() - 6.0), egui::Align2::CENTER_BOTTOM, xl, FontId::proportional(13.0), Color32::BLACK);
    p.text(egui::pos2(rect.left() + 4.0, plot.top() - 4.0), egui::Align2::LEFT_BOTTOM, yl, FontId::proportional(13.0), ACCENT);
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
    add("menlo", &["/System/Library/Fonts/Menlo.ttc", "/System/Library/Fonts/Monaco.ttf"], egui::FontFamily::Monospace);
    add("helvetica", &["/System/Library/Fonts/Helvetica.ttc"], egui::FontFamily::Proportional);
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
        cc.egui_ctx.set_visuals(egui::Visuals::light());
        install_fonts(&cc.egui_ctx);
        Ok(Box::new(App::new(shot)))
    }))
}

//! Settings as its own window, laid out like Pelican Down's (options_ui.rs `panes`/`cards`):
//! side list 176 px on the `side` colour, page title, cards, and the Close button at the bottom.

use crate::look::{self, caption, card, nav, primary, row};
use crate::{detect_rscript, set_theme, test_rscript, App};
use eframe::egui::{self, RichText};
use std::path::Path;

const PAGES: [(&str, &str); 4] = [("Settings", "General"), ("Info", "AI"), ("Types", "Runtime"), ("Copy", "Session Info")];

impl App {
    /// Draws the Settings window while it is open (task S6).
    pub(crate) fn settings_window(&mut self, ctx: &egui::Context) {
        let vid = egui::ViewportId::from_hash_of("settings");
        if !self.show_settings { self.settings_shown = false; return; }
        // A normal window, like every dialog (Pelican Down dialogs.rs); it comes to the front when opened.
        let mut vb = egui::ViewportBuilder::default().with_title("Settings").with_inner_size([700.0, 540.0]).with_min_inner_size([520.0, 360.0]);
        if self.screenshot.is_none() {
            vb = vb.with_active(true);
            if !std::mem::replace(&mut self.settings_shown, true) { ctx.send_viewport_cmd_to(vid, egui::ViewportCommand::Focus); }
        }
        let mut keep = true;
        ctx.show_viewport_immediate(vid, vb, |ctx, _| {
            if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) { keep = false; }
            egui::CentralPanel::default().frame(egui::Frame::central_panel(&ctx.style()).inner_margin(egui::Margin::ZERO)).show(ctx, |ui| {
                let full = ui.available_rect_before_wrap();
                ui.allocate_rect(full, egui::Sense::hover());
                let (l, r) = full.split_left_right_at_x(full.left() + 176.0);
                ui.painter().rect_filled(l, 0.0, look::pal(ui).side);
                let mut side = ui.new_child(egui::UiBuilder::new().id_salt("side").max_rect(l.shrink(8.0)));
                side.spacing_mut().item_spacing.y = 2.0;
                for (k, (icon, t)) in PAGES.iter().enumerate() {
                    if nav(&mut side, icon, t, self.settings_section == k, false).clicked() { self.settings_section = k; }
                }
                let mut page = ui.new_child(egui::UiBuilder::new().id_salt("page").max_rect(r.shrink2(egui::vec2(16.0, 12.0))));
                page.set_clip_rect(r.intersect(ui.clip_rect()));
                let k = self.settings_section.min(PAGES.len() - 1);
                page.label(look::strong(PAGES[k].1, look::size(&page, look::SECTION)));
                let h = (page.available_height() - 46.0).max(80.0);
                egui::ScrollArea::vertical().id_salt(("page", k)).max_height(h).min_scrolled_height(h).auto_shrink(false).show(&mut page, |ui| {
                    ui.set_max_width(ui.available_width() - 8.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    match k {
                        0 => self.page_general(ui, ctx),
                        1 => self.page_ai(ui),
                        2 => self.page_runtime(ui),
                        _ => self.page_session(ui),
                    }
                });
                look::foot(&mut page, |ui| { if primary(ui, true, "Close") { keep = false; } });
            });
        });
        if !keep { self.show_settings = false; }
    }

    fn page_general(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        card(ui, |ui| {
            caption(ui, "Appearance");
            row(ui, "Theme", 90.0, |ui| { if look::theme_toggle(ui, &mut self.theme) { set_theme(ctx, self.theme); } });
            // a segment, as Pelican Down's text size choice; no slider
            row(ui, "Results text size", 220.0, |ui| { look::seg(ui, &mut self.text_size, &[(10.5_f32, "Small"), (crate::TYPE_CODE, "Normal"), (13.0, "Large")]); });
        });
    }

    fn page_ai(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            caption(ui, "Assistant");
            row(ui, "Data sharing", 240.0, |ui| {
                look::seg(ui, &mut self.ai_privacy, &[
                    (crate::ai::Privacy::MetadataOnly, "Metadata only"),
                    (crate::ai::Privacy::IncludeRows, "Include rows"),
                ]);
            });
            look::quiet(ui, if self.ai_privacy == crate::ai::Privacy::MetadataOnly {
                "Names, labels, types and summaries are shared; row values stay on this computer."
            } else {
                "The current dataset's row values will be included in AI requests."
            });
            let name = self.ai_backends.get(self.ai_selected).map(|b| b.name.clone()).unwrap_or_else(|| "No AI selected".into());
            row(ui, &name, 90.0, |ui| { if look::button(ui, "Detect") { self.detect_ai(); } });
            if !self.ai_backends.is_empty() {
                row(ui, "Use", 240.0, |ui| {
                    egui::ComboBox::from_id_salt("ai-backend-settings").selected_text(&self.ai_backends[self.ai_selected].name).width(220.0).show_ui(ui, |ui| {
                        for (i, b) in self.ai_backends.iter().enumerate() { ui.selectable_value(&mut self.ai_selected, i, &b.name); }
                    });
                });
            }
            look::quiet(ui, self.ai_status.clone());
        });
        card(ui, |ui| {
            caption(ui, "Found on this computer");
            if self.ai_backends.is_empty() { look::quiet(ui, "Nothing ready yet. Start a local model or sign in to a supported coding tool, then choose Detect."); }
            let names: Vec<String> = self.ai_backends.iter().map(|b| b.name.clone()).collect();
            for (i, n) in names.iter().enumerate() {
                row(ui, n, 90.0, |ui| { if ui.selectable_label(self.ai_selected == i, if self.ai_selected == i { "In use" } else { "Use" }).clicked() { self.ai_selected = i; } });
            }
        });
    }

    fn page_runtime(&mut self, ui: &mut egui::Ui) {
        let pl = crate::pal(ui.ctx());
        card(ui, |ui| { caption(ui, "Private R"); self.setup.panel(ui, pl); });
        card(ui, |ui| {
            caption(ui, "Your own R (for the r command, only while the private R is not installed)");
            row(ui, if self.r_connected { "Connected" } else { "Not found" }, 150.0, |ui| {
                if look::button(ui, "Find automatically") {
                    self.rscript_path = detect_rscript().map(|p| p.display().to_string()).unwrap_or_default();
                    (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path);
                }
            });
            look::quiet(ui, self.r_status_detail.clone());
            row(ui, "Rscript", 380.0, |ui| {
                if look::button_if(ui, !self.rscript_path.trim().is_empty(), "Test") { (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path); }
                if look::button(ui, "Choose…") {
                    let mut picker = rfd::FileDialog::new().set_title("Choose the Rscript executable");
                    if let Some(parent) = Path::new(&self.rscript_path).parent().filter(|p| p.exists()) { picker = picker.set_directory(parent); }
                    if let Some(path) = picker.pick_file() {
                        self.rscript_path = path.display().to_string();
                        (self.r_connected, self.r_status_detail) = test_rscript(&self.rscript_path);
                    }
                }
                if ui.add(egui::TextEdit::singleline(&mut self.rscript_path).desired_width(200.0).hint_text(RichText::new("Path to Rscript"))).changed() {
                    self.r_connected = false;
                    self.r_status_detail = "Choose Test to verify this path.".into();
                }
            });
        });
    }

    /// B8 moved here: the private R and every add-on with the version installed. Copy it into a
    /// report or a message when results need to be reproduced.
    fn page_session(&mut self, ui: &mut egui::Ui) {
        let lines = match (crate::runtime::RPin::shipped(), crate::packages::Lock::shipped()) {
            (Ok(pin), Ok(lock)) => crate::rbridge::session_info(&crate::runtime::default_root(), &pin.r_version, &lock),
            _ => vec!["Version information could not be read.".into()],
        };
        let text = lines.join("\n");
        card(ui, |ui| {
            caption(ui, "R and add-ons");
            row(ui, "For reports and reproducing results", 90.0, |ui| { if look::button(ui, "Copy") { ui.ctx().copy_text(text.clone()); } });
            for l in &lines {
                ui.add(egui::Label::new(RichText::new(l).monospace()).wrap());
            }
        });
    }
}

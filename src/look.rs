//! The look of every window: colours, fonts, icons and the small controls.
//! Pelican suite: copied from Pelican Down `src/look.rs` (same owner) so both apps look the same.
//! Keep the API and numbers in step with Pelican Down until it moves to a shared crate (task S10).
#![allow(dead_code)]
use eframe::egui::*;
use std::path::PathBuf;
use std::sync::Arc;

/// Figtree (Regular, Medium, Semibold) for text and JetBrains Mono for numbers and addresses,
/// carried inside the program so every system shows the same letters. Windows' own fonts follow
/// for scripts Figtree doesn't have; the bigger ones load a moment later, so the window opens at
/// once. A check picture waits for all of them.
const FIGTREE: &[u8] = include_bytes!("../assets/fonts/Figtree-Regular.ttf");
const FIGTREE_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Figtree-Medium.ttf");
const FIGTREE_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Figtree-SemiBold.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
pub fn fonts(ctx: &Context, wait: bool) {
    const OWN: [&str; 2] = ["segoeui.ttf", "seguisym.ttf"];
    const ALL: [&str; 6] = ["segoeui.ttf", "mmrtext.ttf", "seguisym.ttf", "leelawui.ttf", "malgun.ttf", "msyh.ttc"];
    if wait {
        return ctx.set_fonts(load(&ALL));
    }
    ctx.set_fonts(load(&OWN));
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        ctx.set_fonts(load(&ALL));
        ctx.request_repaint();
    });
}
fn load(names: &[&str]) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    for (n, b) in [("figtree", FIGTREE), ("figtree-medium", FIGTREE_MEDIUM), ("figtree-semibold", FIGTREE_SEMIBOLD), ("jetbrains-mono", JETBRAINS_MONO)] {
        f.font_data.insert(n.into(), Arc::new(FontData::from_static(b)));
    }
    let dir = PathBuf::from(std::env::var("WINDIR").unwrap_or("C:\\Windows".into())).join("Fonts");
    let put = |f: &mut FontDefinitions, n: &str| match std::fs::read(dir.join(n)) {
        Ok(b) if cfg!(windows) => {
            f.font_data.insert(n.into(), Arc::new(FontData::from_owned(b)));
            true
        }
        _ => false,
    };
    // Figtree first; the system's fonts after it, for other scripts and symbols
    let mut own: Vec<String> = vec!["figtree".into()];
    own.extend(names.iter().filter(|n| put(&mut f, n)).map(|n| n.to_string()));
    f.families.entry(FontFamily::Proportional).or_default().splice(0..0, own);
    let rest = f.families[&FontFamily::Proportional][1..].to_vec();
    for (family, first) in [("bold", "figtree-semibold"), ("medium", "figtree-medium")] {
        let mut v = vec![first.to_string()];
        v.extend(rest.iter().cloned());
        f.families.insert(FontFamily::Name(family.into()), v);
    }
    let mono = f.families.entry(FontFamily::Monospace).or_default();
    mono.insert(0, "jetbrains-mono".into());
    if put(&mut f, "consola.ttf") {
        f.families.entry(FontFamily::Monospace).or_default().insert(1, "consola.ttf".into());
    }
    f
}

/// One small palette.
pub struct Pal {
    pub page: Color32,
    pub side: Color32,
    pub card: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub quiet: Color32,
    pub sel: Color32,
    pub hover: Color32,
    pub accent: Color32,
    /// The blue a main button is filled with (white text on it).
    pub brand: Color32,
    pub on_accent: Color32,
    pub bubble: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}
const fn c(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
// The Studio Light and Studio (dark) themes of the design reference: canvas, chrome for the side
// list and title bar, cards, edges, two text greys, and one blue. `accent` is the blue as ink
// (lighter on dark); `brand` is the blue that fills a main button, with white on it.
const LIGHT: Pal = Pal {
    page: c(0xf2f1ee), side: c(0xe9e8e4), card: c(0xfaf9f7), line: c(0xcecdcb), ink: c(0x101014), quiet: c(0x5d5c5e), sel: c(0xdbdad8), hover: c(0xe4e4e1),
    accent: c(0x1659c4), brand: c(0x1659c4), on_accent: c(0xffffff), bubble: c(0xdfe8f9), good: c(0x127536), warn: c(0x9a6700), bad: c(0xb3261e),
};
const DARK: Pal = Pal {
    page: c(0x121316), side: c(0x101014), card: c(0x1b1c1f), line: c(0x343436), ink: c(0xf2f1ee), quiet: c(0x8d8d8d), sel: c(0x333437), hover: c(0x2a2b2e),
    accent: c(0x74aaff), brand: c(0x1659c4), on_accent: c(0xffffff), bubble: c(0x1d2f4f), good: c(0x5bbf8f), warn: c(0xe0a23a), bad: c(0xff6259),
};
pub fn pal(ui: &Ui) -> &'static Pal {
    of(ui.visuals().dark_mode)
}
/// The palette for a context (outside a Ui).
pub fn pal_ctx(ctx: &Context) -> &'static Pal {
    of(ctx.style().visuals.dark_mode)
}
pub fn of(dark: bool) -> &'static Pal {
    if dark { &DARK } else { &LIGHT }
}

/// `mode`: 0 = like the system, 1 = light, 2 = dark.
pub fn theme(ctx: &Context, mode: u8, size: f32) {
    let line = |c| Stroke::new(1.0_f32, c);
    for (t, p) in [(Theme::Light, &LIGHT), (Theme::Dark, &DARK)] {
        let mut x = if t == Theme::Dark { Visuals::dark() } else { Visuals::light() };
        x.panel_fill = p.page;
        x.window_fill = p.page;
        x.extreme_bg_color = p.card;
        x.faint_bg_color = p.card;
        x.window_stroke = line(p.line);
        // corners: 8 for cards, dialogs and menus, 6 for controls
        x.window_corner_radius = CornerRadius::same(8);
        x.menu_corner_radius = CornerRadius::same(8);
        x.selection.bg_fill = p.bubble;
        x.selection.stroke = line(p.accent);
        x.hyperlink_color = p.accent;
        x.warn_fg_color = p.warn;
        x.error_fg_color = p.bad;
        let w = &mut x.widgets;
        w.noninteractive.fg_stroke = line(p.ink);
        w.noninteractive.bg_stroke = line(p.line);
        // what is off is half-way to this colour
        w.noninteractive.weak_bg_fill = p.page;
        for (s, fill, edge) in [
            (&mut w.inactive, p.card, p.line),
            (&mut w.hovered, p.hover, p.line.lerp_to_gamma(p.ink, 0.35)),
            (&mut w.active, p.sel, p.ink),
            (&mut w.open, p.hover, p.line),
        ] {
            s.weak_bg_fill = fill;
            s.bg_fill = fill;
            s.bg_stroke = line(edge);
            s.fg_stroke = line(p.ink);
            s.corner_radius = CornerRadius::same(6);
            s.expansion = 0.0;
        }
        x.popup_shadow = Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(if t == Theme::Dark { 120 } else { 20 }) };
        x.window_shadow = x.popup_shadow;
        ctx.set_visuals_of(t, x);
    }
    ctx.set_theme(match mode { 0 => ThemePreference::System, 2 => ThemePreference::Dark, _ => ThemePreference::Light });
    ctx.all_styles_mut(|s| {
        // the type scale: body, small (one step down), code (JetBrains Mono, a little smaller)
        for (t, n) in [(TextStyle::Body, size), (TextStyle::Button, size), (TextStyle::Small, size - 1.0), (TextStyle::Monospace, size - 1.5)] {
            let f = if t == TextStyle::Monospace { FontFamily::Monospace } else { FontFamily::Proportional };
            s.text_styles.insert(t, FontId::new(n, f));
        }
        s.text_styles.insert(TextStyle::Heading, FontId::new(size + 4.0, FontFamily::Name("bold".into())));
        s.spacing.item_spacing = vec2(8.0, 8.0);
        s.spacing.button_padding = vec2(12.0, 5.0);
        s.spacing.interact_size.y = 28.0;
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.combo_width = 120.0;
        s.interaction.selectable_labels = false;
        s.animation_time = 0.1;
    });
}

/// The type scale of the design reference, as steps from the body text, so every size follows the
/// text size chosen in Settings (Normal: body 13, card 14, section 16, caption 10).
pub const CAPTION: f32 = -3.0;
pub const SMALL: f32 = -1.0;
pub const BODY: f32 = 0.0;
pub const CARD: f32 = 1.0;
pub const SECTION: f32 = 3.0;
/// A big number (a download's percentage).
pub const FIGURE: f32 = 8.0;
/// A size on the scale: the body text's size plus `step`.
pub fn size(ui: &Ui, step: f32) -> f32 {
    TextStyle::Body.resolve(ui.style()).size + step
}
pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}
pub fn strong(t: impl Into<String>, size: f32) -> RichText {
    RichText::new(t).font(bold(size))
}
pub fn quiet(ui: &mut Ui, t: impl Into<String>) -> Response {
    let c = pal(ui).quiet;
    ui.add(Label::new(RichText::new(t).color(c)).wrap())
}

/// A rounded card as wide as the space.
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let p = pal(ui);
    Frame::NONE
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.line))
        .corner_radius(12)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}
/// The quiet caption of a card.
pub fn caption(ui: &mut Ui, t: &str) {
    let c = pal(ui).quiet;
    ui.label(strong(t, size(ui, BODY)).color(c));
}
/// A small status label on a grey tile.
pub fn chip(ui: &mut Ui, t: &str, c: Color32) {
    Frame::NONE.fill(pal(ui).side).corner_radius(5).inner_margin(Margin::symmetric(7, 2)).show(ui, |ui| ui.label(strong(t, size(ui, CAPTION)).color(c)));
}
/// The one main button of a window.
pub fn primary(ui: &mut Ui, on: bool, t: &str) -> bool {
    let p = pal(ui);
    let (fill, ink) = if on { (p.brand, p.on_accent) } else { (p.sel, p.quiet) };
    let size = TextStyle::Button.resolve(ui.style()).size;
    ui.add_enabled(on, Button::new(strong(t, size).color(ink)).fill(fill).stroke(Stroke::NONE).min_size(vec2(84.0, 28.0))).clicked()
}
pub fn button(ui: &mut Ui, t: &str) -> bool {
    button_if(ui, true, t)
}
pub fn button_if(ui: &mut Ui, on: bool, t: &str) -> bool {
    ui.add_enabled(on, Button::new(t).min_size(vec2(0.0, 28.0))).clicked()
}
/// The last row of a window: its buttons, the main one first and at the right.
pub fn foot<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(4.0);
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, 30.0), Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_width(w);
        add(ui)
    })
    .inner
}
/// Whether the controls are drawn tight: in the title bar, with no padding to spare.
const TIGHT: &str = "pelican-stats-tight";
pub fn set_tight(ui: &Ui, on: bool) {
    ui.data_mut(|d| d.insert_temp(Id::new(TIGHT), on));
}
fn tight(ui: &Ui) -> bool {
    ui.data(|d| d.get_temp::<bool>(Id::new(TIGHT)).unwrap_or(false))
}
/// Some choices beside each other; the chosen one is raised.
pub fn seg<T: PartialEq + Clone>(ui: &mut Ui, v: &mut T, all: &[(T, &str)]) -> bool {
    let p = pal(ui);
    let mut ch = false;
    let (pad, tall) = if tight(ui) { (10.0, 22.0) } else { (20.0, 24.0) };
    Frame::NONE.fill(p.side).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(8).inner_margin(Margin::same(1)).show(ui, |ui| {
        // left to right, in any row
        let wide: f32 = all.iter().map(|(k, t)| ui.painter().layout_no_wrap(t.to_string(), if v == k { bold(size(ui, BODY)) } else { FontId::proportional(size(ui, BODY)) }, p.ink).size().x + pad).sum();
        ui.allocate_ui_with_layout(vec2(wide, tall), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, t) in all {
                let on = v == k;
                let font = if on { bold(size(ui, BODY)) } else { FontId::proportional(size(ui, BODY)) };
                let g = ui.painter().layout_no_wrap(t.to_string(), font, if on { p.ink } else { p.quiet });
                let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + pad, tall), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, *t));
                if on {
                    ui.painter().rect(r, 7.0, p.card, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 7.0, p.hover);
                }
                focus_ring(ui, &resp, r, 7.0);
                let at = r.center() - g.size() / 2.0;
                ui.painter().galley(at, g, p.ink);
                if resp.clicked() && !on {
                    *v = k.clone();
                    ch = true;
                }
            }
        });
    });
    ch
}
fn focus_ring(ui: &Ui, resp: &Response, r: Rect, round: f32) {
    if resp.has_focus() {
        ui.painter().rect_stroke(r, round, Stroke::new(1.5_f32, pal(ui).accent), StrokeKind::Inside);
    }
}
/// An on/off switch.
pub fn switch(ui: &mut Ui, v: &mut bool, name: &str) -> Response {
    let (r, mut resp) = ui.allocate_exact_size(vec2(30.0, 18.0), Sense::click());
    if resp.clicked() {
        *v = !*v;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *v, name));
    let (p, t) = (pal(ui), ui.ctx().animate_bool_responsive(resp.id, *v));
    let off = p.line.lerp_to_gamma(p.ink, 0.25);
    ui.painter().rect_filled(r, 9.0, off.lerp_to_gamma(p.accent, t));
    ui.painter().circle_filled(pos2(lerp(r.left() + 9.0..=r.right() - 9.0, t), r.center().y), 6.5, p.card);
    if resp.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), 11.0, Stroke::new(1.5_f32, p.accent), StrokeKind::Inside);
    }
    resp
}
/// A row of settings: what it is at the left, its control at the right.
pub fn row<R>(ui: &mut Ui, t: &str, wide: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        let w = (ui.available_width() - wide - 12.0).max(60.0);
        ui.vertical(|ui| {
            ui.set_width(w);
            ui.add_space(3.0);
            ui.add(Label::new(t).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), add).inner
    })
    .inner
}
pub fn switch_row(ui: &mut Ui, v: &mut bool, t: &str) -> bool {
    row(ui, t, 30.0, |ui| switch(ui, v, t).changed())
}
/// A label and a value, the value in even figures.
pub fn fact(ui: &mut Ui, t: &str, v: &str) {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::hover());
    let body = TextStyle::Body.resolve(ui.style());
    let t = ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t, body, p.quiet);
    let mut lj = text::LayoutJob::simple_singleline(v.into(), TextStyle::Monospace.resolve(ui.style()), p.ink);
    lj.wrap = text::TextWrapping::truncate_at_width((r.right() - t.right() - 10.0).max(1.0));
    let g = ui.fonts(|f| f.layout_job(lj));
    let cut = g.elided;
    ui.painter().galley(pos2(r.right() - g.size().x, r.center().y - g.size().y / 2.0), g, p.ink);
    if cut {
        resp.on_hover_text(v);
    }
}
/// One entry of a side list.
pub fn nav(ui: &mut Ui, icon: &str, t: &str, sel: bool, dot: bool) -> Response {
    let p = pal(ui);
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, sel, t));
    if sel || resp.hovered() {
        ui.painter().rect_filled(r, 7.0, if sel { p.sel } else { p.hover });
    }
    focus_ring(ui, &resp, r, 7.0);
    let ink = if sel { p.ink } else { p.quiet };
    let mid = if w < 60.0 { r.center() } else { pos2(r.left() + 17.0, r.center().y) };
    glyph(ui.painter(), mid, icon, ink);
    if w < 60.0 {
        return resp.on_hover_text(t);
    }
    if dot {
        ui.painter().circle_filled(pos2(r.right() - 12.0, r.center().y), 3.0, p.accent);
    }
    let font = if sel { bold(size(ui, BODY)) } else { FontId::proportional(size(ui, BODY)) };
    let mut lj = text::LayoutJob::simple_singleline(t.into(), font, ink);
    lj.wrap = text::TextWrapping::truncate_at_width((r.width() - 54.0).max(10.0));
    let g = ui.fonts(|f| f.layout_job(lj));
    ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, ink);
    resp
}
/// A square button with only an icon.
pub fn icon_button(ui: &mut Ui, icon: &str, tip: &str, on: bool) -> Response {
    let p = pal(ui);
    let side = if tight(ui) { 22.0 } else { 28.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(side, side), if on { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, tip));
    if on && resp.hovered() {
        ui.painter().rect_filled(r, 7.0, p.hover);
    }
    focus_ring(ui, &resp, r, 7.0);
    glyph(ui.painter(), r.center(), icon, if on { p.ink } else { p.line });
    resp.on_hover_text(tip)
}
/// An outlined button with an icon, and a word unless `small`.
pub fn tool(ui: &mut Ui, icon: &str, t: &str, on: bool, small: bool) -> Response {
    let p = pal(ui);
    let ink = if on { p.ink } else { p.quiet.gamma_multiply(0.6) };
    let g = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(size(ui, BODY)), ink);
    let w = if small { 30.0 } else { g.size().x + 40.0 };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), if on { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, on, t));
    let hot = on && resp.hovered();
    ui.painter().rect(r, 8.0, if hot { p.hover } else { p.card }, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
    focus_ring(ui, &resp, r, 8.0);
    glyph(ui.painter(), pos2(r.left() + 15.0, r.center().y), icon, ink);
    if small {
        return resp.on_hover_text(t);
    }
    ui.painter().galley(pos2(r.left() + 29.0, r.center().y - g.size().y / 2.0), g, ink);
    resp
}
/// The theme as three icons side by side: Auto (follows the system), Light (sun) and Dark (moon).
/// Laid out left to right in any row; true when the choice changed.
pub fn theme_toggle(ui: &mut Ui, v: &mut u8) -> bool {
    let p = pal(ui);
    let mut ch = false;
    Frame::NONE.fill(p.side).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(8).inner_margin(Margin::same(1)).show(ui, |ui| {
        let (w, tall) = if tight(ui) { (22.0, 22.0) } else { (28.0, 24.0) };
        ui.allocate_ui_with_layout(vec2(w * 3.0, tall), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (k, icon, t) in [(0u8, "Auto", "Theme: follow the system"), (1, "Sun", "Theme: light"), (2, "Moon", "Theme: dark")] {
                let on = *v == k;
                let (r, resp) = ui.allocate_exact_size(vec2(w, tall), Sense::click());
                resp.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, t));
                if on {
                    ui.painter().rect(r, 7.0, p.card, Stroke::new(1.0_f32, p.line), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 7.0, p.hover);
                }
                focus_ring(ui, &resp, r, 7.0);
                glyph(ui.painter(), r.center(), icon, if on { p.ink } else { p.quiet });
                if resp.on_hover_text(t).clicked() && !on {
                    *v = k;
                    ch = true;
                }
            }
        });
    });
    ch
}
/// Minimise, maximise or close, at the right end of the title bar (Windows and Linux).
pub fn window_button(ui: &mut Ui, icon: &str, tip: &str, close: bool) -> Response {
    let p = pal(ui);
    let h = ui.available_height();
    let (r, resp) = ui.allocate_exact_size(vec2(44.0, h), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip));
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(r, 0.0, if close { Color32::from_rgb(0xc4, 0x2b, 0x1c) } else { p.hover });
    }
    glyph(ui.painter(), r.center(), icon, if hot && close { Color32::WHITE } else { p.ink });
    resp.on_hover_text(tip)
}
pub fn bar(ui: &mut Ui, part: f32, on: bool) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, p.sel);
    if part > 0.0 {
        ui.painter().rect_filled(r.with_max_x(r.left() + r.width() * part.clamp(0.0, 1.0)), 3.0, if on { p.accent } else { p.quiet });
    }
}
/// A list of rows in columns. True when a row was double-clicked.
pub fn table(ui: &mut Ui, id: &str, h: f32, cols: &[(&str, f32)], n: usize, sel: &mut Option<usize>, cell: impl Fn(usize, usize) -> String) -> bool {
    let p = pal(ui);
    let mut dbl = false;
    let w = ui.available_width();
    let all: f32 = cols.iter().map(|c| c.1).sum();
    let text = |ui: &Ui, r: Rect, t: String, c: Color32| {
        let mut lj = text::LayoutJob::simple_singleline(t, FontId::proportional(size(ui, BODY)), c);
        lj.wrap = text::TextWrapping::truncate_at_width((r.width() - 10.0).max(1.0));
        let g = ui.fonts(|f| f.layout_job(lj));
        ui.painter().galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, c);
    };
    let cells = |r: Rect| {
        let mut x = r.left();
        cols.iter()
            .map(|c| {
                let cw = r.width() * c.1 / all;
                x += cw;
                Rect::from_min_size(pos2(x - cw, r.top()), vec2(cw, r.height()))
            })
            .collect::<Vec<_>>()
    };
    Frame::NONE.fill(p.page).stroke(Stroke::new(1.0_f32, p.line)).corner_radius(8).show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let (r, _) = ui.allocate_exact_size(vec2(w, 24.0), Sense::hover());
        for (x, c) in cells(r).into_iter().zip(cols) {
            text(ui, x, c.0.into(), p.quiet);
        }
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, p.line));
        ScrollArea::vertical().id_salt(id).max_height(h).min_scrolled_height(h).auto_shrink(false).show_rows(ui, 24.0, n, |ui, range| {
            for k in range {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
                if *sel == Some(k) || resp.hovered() {
                    ui.painter().rect_filled(r.shrink2(vec2(3.0, 1.0)), 6.0, if *sel == Some(k) { p.bubble } else { p.hover });
                }
                focus_ring(ui, &resp, r.shrink(1.0), 6.0);
                for (c, x) in cells(r).into_iter().enumerate() {
                    text(ui, x, cell(k, c), p.ink);
                }
                if resp.clicked() {
                    *sel = Some(k);
                }
                dbl |= resp.double_clicked();
            }
        });
    });
    dbl
}

/// The program's mark: the Pelican Down app icon, loaded once per window.
pub fn mark(p: &Painter, r: Rect, _pal: &Pal) {
    let ctx = p.ctx();
    let id = Id::new("pelican-stats-mark");
    let tex = ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let (w, h, px) = crate::logo_rgba().unwrap_or((1, 1, vec![0; 4]));
        let t = ctx.load_texture("pelican-stats-mark", ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, t.clone()));
        t
    });
    p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Simple line icons, 16 points, one weight, one colour. All drawn here.
pub fn glyph(p: &Painter, c: Pos2, name: &str, ink: Color32) {
    let st = Stroke::new(1.25_f32, ink);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let pen = |v: &[(f32, f32)]| {
        p.add(Shape::line(v.iter().map(|q| at(q.0, q.1)).collect(), st));
    };
    let shut = |v: &[(f32, f32)]| {
        p.add(Shape::closed_line(v.iter().map(|q| at(q.0, q.1)).collect(), st));
    };
    let boxy = |x: f32, y: f32, x2: f32, y2: f32, r: f32| {
        p.rect_stroke(Rect::from_min_max(at(x, y), at(x2, y2)), r, st, StrokeKind::Middle);
    };
    let ring = |r: f32| p.circle_stroke(c, r, st);
    match name {
        "Add" => {
            pen(&[(-5.5, 0.0), (5.5, 0.0)]);
            pen(&[(0.0, -5.5), (0.0, 5.5)]);
        }
        "Start" => shut(&[(-3.5, -5.5), (5.5, 0.0), (-3.5, 5.5)]),
        "Stop" => boxy(-4.5, -4.5, 4.5, 4.5, 1.5),
        "StopAll" => {
            boxy(-3.0, -3.0, 5.5, 5.5, 1.5);
            pen(&[(-5.5, 3.0), (-5.5, -5.5), (3.0, -5.5)]);
        }
        "Delete" => {
            pen(&[(-6.0, -4.0), (6.0, -4.0)]);
            pen(&[(-2.0, -4.0), (-2.0, -6.0), (2.0, -6.0), (2.0, -4.0)]);
            pen(&[(-4.5, -4.0), (-3.8, 6.0), (3.8, 6.0), (4.5, -4.0)]);
        }
        "Clean" => {
            pen(&[(-6.5, 0.5), (-4.0, 3.0), (0.5, -3.0)]);
            pen(&[(2.5, 0.0), (6.5, 4.0)]);
            pen(&[(6.5, 0.0), (2.5, 4.0)]);
        }
        "Again" | "Sync" => {
            let arc = |a: f32| (0..14).map(|n| a + n as f32 * 0.19).map(|t| at(t.cos() * 5.5, t.sin() * 5.5)).collect::<Vec<_>>();
            p.add(Shape::line(arc(0.4), st));
            p.add(Shape::line(arc(0.4 + std::f32::consts::PI), st));
            pen(&[(-5.5, 5.0), (-4.8, 2.0), (-2.0, 3.0)]);
            pen(&[(5.5, -5.0), (4.8, -2.0), (2.0, -3.0)]);
        }
        "Settings" => {
            ring(2.2);
            for n in 0..8 {
                let a = n as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 4.6, c + d * 6.8], st);
            }
            ring(4.6);
        }
        "Schedule" => {
            boxy(-6.0, -5.0, 6.0, 6.0, 2.0);
            pen(&[(-6.0, -1.5), (6.0, -1.5)]);
            pen(&[(-3.0, -7.0), (-3.0, -4.0)]);
            pen(&[(3.0, -7.0), (3.0, -4.0)]);
        }
        "Site" | "Globe" => {
            ring(6.0);
            p.add(Shape::ellipse_stroke(c, vec2(2.6, 6.0), st));
            pen(&[(-6.0, 0.0), (6.0, 0.0)]);
        }
        "Batch" => {
            boxy(-6.0, -6.0, 2.5, 2.5, 1.5);
            pen(&[(5.0, -2.5), (6.0, -2.5), (6.0, 6.0), (-2.5, 6.0), (-2.5, 5.0)]);
        }
        "Search" => {
            p.circle_stroke(at(-1.0, -1.0), 4.5, st);
            pen(&[(2.3, 2.3), (6.0, 6.0)]);
        }
        "Left" => pen(&[(2.0, -4.0), (-2.0, 0.0), (2.0, 4.0)]),
        "Right" => pen(&[(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)]),
        "Down" => pen(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        "More" => {
            for x in [-4.5, 0.0, 4.5] {
                p.circle_filled(at(x, 0.0), 1.2, ink);
            }
        }
        "Close" => {
            pen(&[(-4.0, -4.0), (4.0, 4.0)]);
            pen(&[(4.0, -4.0), (-4.0, 4.0)]);
        }
        "Sun" => {
            ring(3.0);
            for n in 0..8 {
                let a = n as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 5.0, c + d * 6.8], st);
            }
        }
        "Moon" => {
            // a crescent: the outer arc and a smaller inner arc cut from the right
            let outer: Vec<Pos2> = (0..=24).map(|n| 0.95 + n as f32 * (2.0 * std::f32::consts::PI - 1.9) / 24.0).map(|t| at(t.cos() * 6.0, t.sin() * 6.0)).collect();
            let a = outer[0];
            let b = outer[outer.len() - 1];
            let m = at(-1.0, 0.0);
            let inner: Vec<Pos2> = (0..=16).map(|n| n as f32 / 16.0).map(|t| {
                let q = b.lerp(m, t);
                q.lerp(m.lerp(a, t), t)
            }).collect();
            let mut line = outer;
            line.extend(inner.into_iter().skip(1));
            p.add(Shape::line(line, st));
        }
        "Auto" => {
            ring(6.0);
            let half: Vec<Pos2> = (0..=16).map(|n| -std::f32::consts::FRAC_PI_2 + n as f32 * std::f32::consts::PI / 16.0).map(|t| at(t.cos() * 6.0, t.sin() * 6.0)).collect();
            p.add(Shape::convex_polygon(half, ink, Stroke::NONE));
        }
        "Min" => pen(&[(-5.0, 0.0), (5.0, 0.0)]),
        "Max" => boxy(-4.5, -4.5, 4.5, 4.5, 0.5),
        "Restore" => {
            boxy(-4.5, -2.5, 2.5, 4.5, 0.5);
            pen(&[(-2.5, -2.5), (-2.5, -4.5), (4.5, -4.5), (4.5, 2.5), (2.5, 2.5)]);
        }
        "Up" => {
            pen(&[(0.0, 5.5), (0.0, -5.5)]);
            pen(&[(-4.0, -1.5), (0.0, -5.5), (4.0, -1.5)]);
        }
        "Lower" => {
            pen(&[(0.0, -5.5), (0.0, 5.5)]);
            pen(&[(-4.0, 1.5), (0.0, 5.5), (4.0, 1.5)]);
        }
        "Folder" => shut(&[(-6.5, -5.0), (-2.0, -5.0), (-0.5, -3.0), (6.5, -3.0), (6.5, 5.5), (-6.5, 5.5)]),
        "Copy" => {
            boxy(-2.5, -2.5, 6.0, 6.0, 1.5);
            pen(&[(-4.5, 2.5), (-6.0, 2.5), (-6.0, -6.0), (2.5, -6.0), (2.5, -4.5)]);
        }
        "Info" => {
            ring(6.0);
            pen(&[(0.0, -0.5), (0.0, 3.0)]);
            p.circle_filled(at(0.0, -3.0), 0.9, ink);
        }
        "Speed" => {
            let arc: Vec<Pos2> = (0..=18).map(|n| std::f32::consts::PI * (0.85 + n as f32 * 1.3 / 18.0)).map(|t| at(t.cos() * 6.2, t.sin() * 6.2 + 1.5)).collect();
            p.add(Shape::line(arc, st));
            pen(&[(0.0, 1.5), (3.0, -2.0)]);
        }
        "Key" => {
            p.circle_stroke(at(-3.0, 2.5), 3.0, st);
            pen(&[(-0.8, 0.4), (5.5, -5.5), (6.5, -4.0)]);
            pen(&[(3.0, -3.0), (4.8, -1.2)]);
        }
        "Link" => {
            boxy(-7.0, -2.8, 0.8, 2.8, 2.8);
            boxy(-0.8, -2.8, 7.0, 2.8, 2.8);
        }
        "Sound" => {
            shut(&[(-6.5, -2.0), (-3.5, -2.0), (0.0, -5.0), (0.0, 5.0), (-3.5, 2.0), (-6.5, 2.0)]);
            pen(&[(2.8, -2.5), (3.8, 0.0), (2.8, 2.5)]);
            pen(&[(5.0, -4.5), (6.6, 0.0), (5.0, 4.5)]);
        }
        "Compressed" => {
            boxy(-5.5, -2.0, 5.5, 6.0, 1.5);
            boxy(-6.5, -6.0, 6.5, -2.0, 1.5);
            pen(&[(-2.0, 1.5), (2.0, 1.5)]);
        }
        "Music" => {
            for (x, h) in [(-5.0, 2.5), (-1.7, 6.0), (1.7, 3.5), (5.0, 5.0)] {
                pen(&[(x, -h), (x, h)]);
            }
        }
        "Programs" => {
            boxy(-6.5, -5.5, 6.5, 5.5, 1.5);
            pen(&[(-6.5, -2.0), (6.5, -2.0)]);
            pen(&[(-4.3, -3.8), (-3.8, -3.8)]);
        }
        "Video" => {
            boxy(-6.5, -5.0, 6.5, 5.0, 2.0);
            p.add(Shape::convex_polygon(vec![at(-1.8, -2.6), at(2.8, 0.0), at(-1.8, 2.6)], ink, Stroke::NONE));
        }
        "All" => {
            pen(&[(0.0, -6.0), (0.0, 2.0)]);
            pen(&[(-3.0, -1.0), (0.0, 2.0), (3.0, -1.0)]);
            pen(&[(-6.0, 2.0), (-6.0, 6.0), (6.0, 6.0), (6.0, 2.0)]);
        }
        "Done" => {
            ring(6.0);
            pen(&[(-2.8, 0.2), (-0.8, 2.2), (3.0, -2.2)]);
        }
        "Wait" => {
            ring(6.0);
            pen(&[(0.0, -3.5), (0.0, 0.0), (2.8, 1.5)]);
        }
        "Queue" => {
            for y in [-4.0, 0.0, 4.0] {
                pen(&[(-5.5, y), (5.5, y)]);
            }
        }
        "Documents" | "Types" => {
            boxy(-4.5, -6.0, 4.5, 6.0, 1.5);
            for y in [-2.5, 0.2, 2.9] {
                pen(&[(-2.3, y), (2.3, y)]);
            }
        }
        _ => boxy(-4.5, -6.0, 4.5, 6.0, 1.5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_tokens_as_pelican_down() {
        let (l, d) = (of(false), of(true));
        assert_eq!((l.page, l.side, l.card, l.line), (c(0xf2f1ee), c(0xe9e8e4), c(0xfaf9f7), c(0xcecdcb)));
        assert_eq!((l.ink, l.quiet, l.accent, l.brand), (c(0x101014), c(0x5d5c5e), c(0x1659c4), c(0x1659c4)));
        assert_eq!((d.page, d.card, d.accent, d.brand), (c(0x121316), c(0x1b1c1f), c(0x74aaff), c(0x1659c4)));
        assert_eq!((CAPTION, SMALL, BODY, CARD, SECTION), (-3.0, -1.0, 0.0, 1.0, 3.0));
    }

    #[test]
    fn type_scale_from_body() {
        let ctx = Context::default();
        theme(&ctx, 1, 13.0);
        let st = ctx.style();
        assert_eq!(TextStyle::Body.resolve(&st).size, 13.0);
        assert_eq!(TextStyle::Small.resolve(&st).size, 12.0);
        assert_eq!(TextStyle::Monospace.resolve(&st).size, 11.5);
        assert_eq!(st.spacing.interact_size.y, 28.0);
    }
}

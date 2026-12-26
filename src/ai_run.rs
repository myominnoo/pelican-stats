//! Running what the AI selected (tasks D6-D8). Each step is a registered procedure, checked against
//! the data right before it runs, and recorded as a Stata command and an R command. Code that is not
//! from the registry is a draft: it is shown, and never run from here.
use crate::App;
use crate::data::Dataset;
use crate::look;
use crate::registry::{self, Draft, Plan, Registry, Selection};
use eframe::egui::{self, RichText};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Mode {
    #[default]
    ApproveEach,
    RunAll,
}

#[derive(Clone, Debug, PartialEq)]
pub enum State { Waiting, Running, Done, Skipped, Failed(String) }

pub struct Step { pub selection: Selection, pub stata: String, pub r: String, pub state: State }

#[derive(Default)]
pub struct Run { pub steps: Vec<Step>, pub draft: Option<Draft> }

impl Run {
    pub fn new(plan: Plan, registry: &Registry) -> Self {
        let steps = plan.steps.into_iter().map(|selection| match registry::commands(registry, &selection) {
            Ok((stata, r)) => Step { selection, stata, r, state: State::Waiting },
            Err(e) => Step { stata: selection.procedure.clone(), selection, r: String::new(), state: State::Failed(e) },
        }).collect();
        Run { steps, draft: plan.draft }
    }

    fn stopped(&self) -> bool { self.steps.iter().any(|s| matches!(s.state, State::Failed(_))) }
    fn running(&self) -> bool { self.steps.iter().any(|s| s.state == State::Running) }
    /// The step to run or approve now; none after an error, or while a step runs.
    pub fn current(&self) -> Option<usize> {
        if self.stopped() || self.running() { return None; }
        self.steps.iter().position(|s| s.state == State::Waiting)
    }
    pub fn finished(&self) -> bool { !self.running() && self.current().is_none() }

    /// Check the current step against the data as it is now, and mark it as running.
    /// Returns its (Stata, R) commands; a failed check stops the run.
    pub fn begin(&mut self, registry: &Registry, data: &Dataset) -> Option<(String, String)> {
        let i = self.current()?;
        let step = &mut self.steps[i];
        if let Err(e) = registry::validate_args(registry, &step.selection, data) { step.state = State::Failed(e); return None; }
        step.state = State::Running;
        Some((step.stata.clone(), step.r.clone()))
    }
    pub fn end(&mut self, error: Option<String>) {
        if let Some(s) = self.steps.iter_mut().find(|s| s.state == State::Running) { s.state = error.map_or(State::Done, State::Failed); }
    }
    pub fn skip(&mut self) { if let Some(i) = self.current() { self.steps[i].state = State::Skipped; } }
    pub fn skip_rest(&mut self) { for s in &mut self.steps { if s.state == State::Waiting { s.state = State::Skipped; } } }

    pub fn summary(&self) -> String {
        let n = |f: fn(&State) -> bool| self.steps.iter().filter(|s| f(&s.state)).count();
        let done = n(|s| *s == State::Done);
        let mut out = format!("AI steps: {done} of {} done", self.steps.len());
        let skipped = n(|s| *s == State::Skipped);
        if skipped > 0 { out.push_str(&format!(", {skipped} skipped")); }
        let waiting = n(|s| *s == State::Waiting);
        if waiting > 0 { out.push_str(&format!(", {waiting} not run")); }
        for s in &self.steps { if let State::Failed(e) = &s.state { out.push_str(&format!(". Stopped at \"{}\": {e}", s.stata)); } }
        out
    }
}

impl App {
    /// Every frame: in "Run all", start the next step; at the end, write the summary.
    pub(crate) fn drive_ai(&mut self) {
        let Some(run) = &mut self.ai_run else { return };
        if self.ai_mode_run == Mode::RunAll && self.job.is_none() && run.current().is_some() { self.run_ai_step(); }
        let Some(run) = &self.ai_run else { return };
        if !run.steps.is_empty() && run.finished() {
            self.log.push((crate::Kind::Text, run.summary()));
            self.log.push((crate::Kind::Text, String::new()));
            self.ai_status = run.summary();
            self.ai_run = None;
        }
    }

    fn run_ai_step(&mut self) {
        let Some(run) = &mut self.ai_run else { return };
        if let Some((stata, r)) = run.begin(&self.registry, &self.interp.ds) { self.submit_ai(stata, r); }
    }

    /// The card above the input box: the steps, or a draft.
    pub(crate) fn ai_card(&mut self, ui: &mut egui::Ui) {
        let (mut run_now, mut use_draft, mut close) = (false, None, false);
        let busy = self.job.is_some();
        let mode = self.ai_mode_run;
        let Some(run) = &mut self.ai_run else { return };
        let p = look::pal(ui);
        look::card(ui, |ui| {
            if let Some(d) = &run.draft {
                look::caption(ui, "Draft: no ready-made procedure fits");
                look::quiet(ui, "Pelican Stats has not checked this code and does not run it. Read it first.");
                egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| ui.add(egui::Label::new(RichText::new(&d.code).monospace()).wrap()));
                ui.horizontal(|ui| {
                    if look::button(ui, "Copy") { ui.ctx().copy_text(d.code.clone()); }
                    if look::button(ui, "Put in the command box") { use_draft = Some(d.command()); }
                    if look::button(ui, "Close") { close = true; }
                });
                return;
            }
            look::caption(ui, "AI steps");
            let now = run.current();
            egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| for (i, s) in run.steps.iter().enumerate() {
                let (mark, ink) = match s.state {
                    State::Done => ("done", p.quiet), State::Running => ("running", p.ink), State::Skipped => ("skipped", p.quiet),
                    State::Failed(_) => ("stopped", p.ink), State::Waiting => (if now == Some(i) { "next" } else { "waiting" }, if now == Some(i) { p.ink } else { p.quiet }),
                };
                ui.label(RichText::new(format!("{}. {}   ({mark})", i + 1, s.stata)).monospace().color(ink)).on_hover_text(&s.r);
            });
            ui.horizontal(|ui| {
                if mode == Mode::ApproveEach && look::button_if(ui, now.is_some() && !busy, "Run this step") { run_now = true; }
                if mode == Mode::ApproveEach && look::button_if(ui, now.is_some() && !busy, "Skip") { run.skip(); }
                if look::button(ui, "Stop") { run.skip_rest(); }
            });
        });
        if run_now { self.run_ai_step(); }
        if let Some(c) = use_draft { self.input = c; self.ai_mode = false; self.focus_cmd = true; close = true; }
        if close { self.ai_run = None; self.ai_status.clear(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(json: &str) -> (Run, Registry, Dataset) {
        let registry = registry::shipped().unwrap();
        (Run::new(registry::plan(json).unwrap(), &registry), registry, crate::data::example_cars())
    }
    const TWO: &str = r#"{"steps":[{"procedure":"summarize","arguments":{"variables":["price"]}},{"procedure":"regress","arguments":{"outcome":"price","predictors":["mpg","weight"],"noconstant":true}}]}"#;

    #[test]
    fn run_modes() {
        let (mut r, reg, ds) = run(TWO);
        assert_eq!(r.begin(&reg, &ds).unwrap().0, "summarize price");
        assert!(r.begin(&reg, &ds).is_none(), "one step at a time");
        r.end(None);
        r.skip();
        assert!(r.finished());
        assert_eq!(r.summary(), "AI steps: 1 of 2 done, 1 skipped");
        // an error stops the rest
        let (mut r, reg, ds) = run(TWO);
        r.begin(&reg, &ds);
        r.end(Some("no observations".into()));
        assert!(r.finished() && r.begin(&reg, &ds).is_none());
        assert!(r.summary().contains("0 of 2 done, 1 not run. Stopped at \"summarize price\": no observations"), "{}", r.summary());
        // a failed check stops before the command runs; the data is checked as it is at that moment
        let (mut r, reg, mut ds) = run(TWO);
        ds.vars.retain(|v| v.name != "price");
        assert!(r.begin(&reg, &ds).is_none());
        assert!(r.finished() && r.summary().contains("was not found"));
    }

    #[test]
    fn records_commands() {
        let (mut r, reg, ds) = run(TWO);
        assert_eq!(r.begin(&reg, &ds).unwrap(), ("summarize price".into(), "pelican_summarize(c(\"price\"))".into()));
        r.end(None);
        assert_eq!(r.begin(&reg, &ds).unwrap(), ("regress price mpg weight, noconstant".into(), "pelican_regress(\"price\", c(\"mpg\", \"weight\"), noconstant = TRUE)".into()));
    }

    #[test]
    fn draft_never_runs() {
        let (mut r, reg, ds) = run(r#"{"steps":[],"draft":{"language":"r","code":"plot(1)"}}"#);
        assert!(r.steps.is_empty() && r.begin(&reg, &ds).is_none());
        assert_eq!(r.draft.unwrap().command(), "r plot(1)");
        // a draft that comes with steps is still only a draft
        assert!(registry::plan(r#"{"steps":[{"procedure":"summarize"}],"draft":{"language":"stata","code":"x"}}"#).unwrap().steps.is_empty());
        // a made-up procedure is refused
        let (mut r, reg, ds) = run(r#"{"steps":[{"procedure":"shell","arguments":{"x":"rm"}}]}"#);
        assert!(r.begin(&reg, &ds).is_none() && r.summary().contains("Unknown procedure"));
        // names that are not plain variable names never reach a command
        let (r, ..) = run(r#"{"steps":[{"procedure":"summarize","arguments":{"variables":["price\"); system(\"ls"]}}]}"#);
        assert!(r.current().is_none());
    }
}

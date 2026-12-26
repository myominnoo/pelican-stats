//! Commands run on a background thread, so the window never freezes (PLAN §8.5). The interpreter
//! moves to the thread and back; meanwhile the window keeps a cheap copy of the data to draw.
use crate::App;
use crate::commands::{Interp, Kind, Out};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

pub(crate) struct Job {
    /// The command; empty for the silent start of R.
    cmd: String,
    /// An AI step: its R command, kept in History too.
    ai: Option<String>,
    done: Receiver<(Interp, Out)>,
    /// The R process, to interrupt it.
    r_pid: Option<u32>,
    started: Instant,
}

impl App {
    /// Run a command now, or after the ones already waiting.
    pub(crate) fn submit(&mut self, cmd: String) {
        let cmd = cmd.trim().to_string();
        if cmd.is_empty() { return; }
        self.waiting.push_back((cmd, None));
        self.start_next();
    }
    /// Run one approved AI step.
    pub(crate) fn submit_ai(&mut self, stata: String, r: String) {
        self.waiting.push_back((stata, Some(r)));
        self.start_next();
    }

    /// Start R while the user reads the window, so the first command does not wait for it.
    pub(crate) fn warm_up(&mut self) { self.spawn(String::new(), None); }

    fn start_next(&mut self) {
        if self.job.is_some() { return; }
        if let Some((cmd, ai)) = self.waiting.pop_front() { self.spawn(cmd, ai); }
    }

    fn spawn(&mut self, cmd: String, ai: Option<String>) {
        let r_pid = self.interp.r_pid();
        let view = self.interp.view();
        let mut interp = std::mem::replace(&mut self.interp, view);
        let (tx, done) = mpsc::channel();
        let (line, ctx, rscript) = (cmd.clone(), self.ctx.clone(), self.r_connected.then(|| self.rscript_path.clone()));
        std::thread::spawn(move || {
            let out = if line.is_empty() { interp.warm_up(); Out::default() }
                else if let Some(code) = crate::r_code(&line) { run_r(&mut interp, code, rscript.as_deref()) }
                else { interp.run(&line) };
            let _ = tx.send((interp, out));
            ctx.request_repaint();
        });
        self.job = Some(Job { cmd, ai, done, r_pid, started: Instant::now() });
    }

    /// Call every frame: takes a finished command's output and starts the next one.
    pub(crate) fn poll_job(&mut self) {
        let Some(job) = &self.job else { return };
        let result = match job.done.try_recv() {
            Err(TryRecvError::Empty) => { self.ctx.request_repaint_after(Duration::from_millis(100)); return; }
            other => other.ok(),
        };
        let (cmd, ai) = self.job.take().map(|j| (j.cmd, j.ai)).unwrap_or_default();
        let out = match result {
            Some((interp, out)) => { self.interp = interp; out }
            // the thread failed: the window's copy of the data is from before the command
            None => { self.interp.lost_r(); Out::error(&cmd, "this command failed inside Pelican Stats; the data is as it was before it") }
        };
        if !cmd.is_empty() { self.finish(cmd, ai, out); }
        self.start_next();
    }

    fn finish(&mut self, cmd: String, r: Option<String>, out: Out) {
        let error = out.lines.iter().find(|l| l.0 == Kind::Err).map(|l| l.1.clone());
        let ok = error.is_none();
        if r.is_some() { if let Some(run) = &mut self.ai_run { run.end(error); } }
        self.log.extend(out.lines);
        if let Some(r) = &r { self.log.push((Kind::Text, format!("(AI step; in R: {r})"))); }
        self.log.push((Kind::Text, String::new()));
        self.history.push(crate::Entry { cmd, ok, r });
        self.hist_pos = None;
        if out.graph.is_some() { self.last_graph = out.graph.clone(); self.graph = out.graph; }
        if out.browse || std::mem::take(&mut self.open_browser_next) { self.show_browser = true; }
        if out.open_dialog { self.open_file(); }
        if self.log.len() > 20000 { self.log.drain(0..5000); }
    }

    /// The command that has been running long enough to say so.
    pub(crate) fn running(&self) -> Option<&str> {
        self.job.as_ref().filter(|j| !j.cmd.is_empty() && j.started.elapsed() > Duration::from_millis(250)).map(|j| j.cmd.as_str())
    }

    /// Stop: forget the waiting commands and interrupt R (the session and its data stay).
    pub(crate) fn stop_job(&mut self) {
        self.waiting.clear();
        if let Some(run) = &mut self.ai_run { run.skip_rest(); }
        if let Some(pid) = self.job.as_ref().and_then(|j| j.r_pid) { crate::rbridge::interrupt(pid); }
    }
}

/// `r <code>`: in the private R, where `pelican_data` is the active dataset; else in the R found
/// on this computer.
fn run_r(interp: &mut Interp, code: &str, rscript: Option<&str>) -> Out {
    let mut out = Out::default();
    out.lines.push((Kind::Cmd, format!(". r {code}")));
    if code.is_empty() {
        out.lines.push((Kind::Err, "type R code after r, for example: r print(mean(c(2, 4, 6)))".into()));
        return out;
    }
    let result = match (interp.r_code(code), rscript) {
        (Some(lines), _) => lines,
        (None, Some(path)) => crate::run_rscript(path, code),
        (None, None) => Err("R is not connected. Open Settings → Runtime to set it up.".into()),
    };
    match result { Ok(lines) => out.lines.extend(lines), Err(e) => out.lines.push((Kind::Err, e)) }
    interp.session.extend(crate::report::Entry::new(&out));
    out
}

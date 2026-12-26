// Command interpreter: parses Stata-like commands and writes to the Results log.
#![allow(clippy::needless_range_loop)] // rows are read from several columns at once
use crate::data::*;
use crate::expr::{self, Value};

#[derive(Clone, Copy, PartialEq, Debug)]
/// `Banner` lines are "art\u{1f}key\u{1f}value", drawn in colour like a system-info screen.
pub enum Kind { Cmd, Text, Err, Banner }

#[derive(Clone)]
pub enum Graph {
    Hist { var: String, bins: Vec<(f64, f64, f64)> }, // (lo, hi, density)
    Scatter { x: String, y: String, pts: Vec<[f64; 2]>, fit: Option<(f64, f64)> },
    /// Drawn by R; read from its picture file.
    Picture(std::sync::Arc<eframe::egui::ColorImage>),
}

#[derive(Default)]
pub struct Out { pub lines: Vec<(Kind, String)>, pub graph: Option<Graph>, pub browse: bool, pub open_dialog: bool,
    /// Picture files R drew, for the report, each with the number of lines before it.
    pub graphs: Vec<(usize, std::path::PathBuf)> }

impl Out {
    pub fn error(line: &str, message: &str) -> Self { Out { lines: vec![(Kind::Cmd, format!(". {line}")), (Kind::Err, message.into())], ..Default::default() } }
}

pub struct Parsed {
    pub cmd: String, pub args: Vec<String>, pub rest: String, pub ifexp: Option<String>,
    /// First and last observation; i64::MAX = last, below 0 = counted from the end, 0 = unreadable.
    pub inr: Option<(i64, i64)>, pub opts: String,
    /// `[fweight=x]`: its kind and expression.
    pub weight: Option<(String, String)> }

/// Split "cmd args [if exp] [in a/b] [, options]".
pub fn parse_line(line: &str) -> Parsed {
    let line = line.trim();
    // top-level comma (outside quotes/parens)
    let (mut depth, mut q, mut cut) = (0, false, None);
    for (i, c) in line.char_indices() {
        match c { '"' => q = !q, '(' if !q => depth += 1, ')' if !q => depth -= 1, ',' if !q && depth == 0 => { cut = Some(i); break; } _ => {} }
    }
    let (main, opts) = match cut { Some(i) => (&line[..i], line[i + 1..].trim().to_string()), None => (line, String::new()) };
    let (cmd, rest) = main.split_once(char::is_whitespace).unwrap_or((main, ""));
    let mut rest = rest.trim().to_string();
    let weight = take_weight(&mut rest);
    // `if` and `in` may come in either order
    let (at_if, at_in) = (find_word(&rest, "if"), find_word(&rest, "in"));
    let part = |from: Option<usize>, other: Option<usize>| from.map(|p| rest[p + 2..other.filter(|o| *o > p).unwrap_or(rest.len())].trim().to_string());
    let ifexp = part(at_if, at_in);
    let inr = part(at_in, at_if).map(|spec| {
        let (a, b) = spec.split_once('/').unwrap_or((&spec, &spec));
        let n = |s: &str| match s.trim() { "f" | "F" => 1, "l" | "L" => i64::MAX, s => s.parse().unwrap_or(0) };
        (n(a), n(b))
    });
    if let Some(p) = at_if.into_iter().chain(at_in).min() { rest.truncate(p); rest = rest.trim_end().to_string(); }
    let args = rest.split_whitespace().map(String::from).collect();
    Parsed { cmd: cmd.to_lowercase(), args, rest, ifexp, inr, opts, weight }
}

/// Take `[fweight=x]` out of the line. `x[_n-1]` is not a weight.
fn take_weight(rest: &mut String) -> Option<(String, String)> {
    let mut quoted = false;
    let open = rest.char_indices().find(|&(i, c)| { if c == '"' { quoted = !quoted; } c == '[' && !quoted && (i == 0 || rest[..i].ends_with([' ', ')'])) })?.0;
    let close = open + rest[open..].find(']')?;
    let (kind, value) = rest[open + 1..close].split_once('=')?;
    let found = (kind.trim().to_lowercase(), value.trim().to_string());
    rest.replace_range(open..=close, " ");
    *rest = rest.trim().to_string();
    Some(found)
}

/// Commands this file answers itself, with their shortest abbreviations.
const BUILT_IN: [(&str, usize); 27] = [("report", 6), ("help", 1), ("sysuse", 6), ("example", 7), ("use", 3), ("import", 6), ("insheet", 7), ("save", 4), ("export", 6), ("outsheet", 8),
    ("frame", 5), ("frames", 6), ("clear", 5), ("describe", 1), ("list", 1), ("count", 3), ("tab1", 4), ("generate", 1), ("replace", 7), ("egen", 4), ("drop", 4),
    ("keep", 4), ("rename", 3), ("sort", 4), ("gsort", 5), ("browse", 2), ("edit", 2)];
pub fn is_builtin(word: &str) -> bool {
    word == "set" || BUILT_IN.iter().any(|(full, min)| word.len() >= *min && full.starts_with(word)) || crate::rcmd::find(word).is_some()
}
/// R commands that also have built-in maths for a computer without the private R, with the options it knows.
const WITHOUT_R: [(&str, &[&str]); 10] = [("histogram", &["bin"]), ("scatter", &["fit", "lfit"]), ("summarize", &["detail"]), ("tabulate", &["chi2", "lrchi2"]), ("correlate", &[]), ("pwcorr", &[]), ("regress", &["noconstant"]),
    ("logit", &["noconstant"]), ("logistic", &["noconstant"]), ("ttest", &["by", "unequal", "welch"])];

fn find_word(s: &str, w: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut q = false;
    for i in 0..s.len() {
        if b[i] == b'"' { q = !q; }
        if !q && s[i..].starts_with(w) && (i == 0 || b[i - 1] == b' ') && b.get(i + w.len()).is_none_or(|c| *c == b' ') {
            return Some(i);
        }
    }
    None
}

fn opt<'a>(opts: &'a str, name: &str, min: usize) -> Option<&'a str> {
    // returns Some("") for flag, Some(arg) for name(arg); accepts abbreviations of at least `min` chars.
    let mut s = opts;
    while !s.trim().is_empty() {
        s = s.trim_start();
        let end = s.find(|c: char| c == '(' || c.is_whitespace()).unwrap_or(s.len());
        let word = &s[..end];
        let (arg, next) = if s[end..].starts_with('(') {
            let close = s[end..].find(')').map(|x| x + end).unwrap_or(s.len() - 1);
            (&s[end + 1..close], &s[(close + 1).min(s.len())..])
        } else { ("", &s[end..]) };
        if word.len() >= min && name.starts_with(&word.to_lowercase()) { return Some(arg); }
        s = next;
    }
    None
}

pub struct Interp {
    /// The active dataset.
    pub ds: Dataset,
    /// The other datasets in memory, and the active one's name (M1).
    pub frames: crate::frames::Frames,
    /// The private R, started the first time a command needs it (Phase C). None when R is not
    /// set up; then the built-in maths answers instead.
    r: Option<crate::rbridge::Session>,
    r_tried: bool,
    /// R holds the active dataset, with its Stata/SPSS labels; `ds.stale` says it was edited since.
    r_in_sync: bool,
    /// Macros, programs and stored results (phase G).
    pub ado: crate::ado::Ado,
    /// The rows of the group that runs now, under `by group:`.
    pub by_mask: Option<std::sync::Arc<Vec<bool>>>,
    /// What was done so far, for `report`.
    pub session: Vec<crate::report::Entry>,
}

/// Example studies shipped with the app (bench/data/make_*.R): name, labelled .dta, title.
const EXAMPLES: [(&str, &[u8], &str); 4] = [
    ("lowbwt", include_bytes!("../bench/data/lowbwt.dta"), "Low birth weight study (Hosmer & Lemeshow, 1986)"),
    ("infert", include_bytes!("../bench/data/infert.dta"), "Infertility after abortion, case-control (Trichopoulos, 1976)"),
    ("auto", include_bytes!("../bench/data/auto.dta"), "Motor Trend car road tests, 1974 (R datasets::mtcars)"),
    ("iris", include_bytes!("../bench/data/iris.dta"), "Iris flowers (Fisher, 1936; R datasets::iris)"),
];

const RULE: &str = "─";
fn rule(n: usize) -> String { RULE.repeat(n) }

impl Interp {
    pub fn new() -> Self { Interp { ds: Dataset::default(), frames: Default::default(), r: None, r_tried: false, r_in_sync: false, ado: Default::default(), by_mask: None, session: vec![] } }

    /// As on a computer without the private R: only the built-in maths. For the quick tests.
    #[cfg(test)]
    pub fn without_r() -> Self { Interp { r_tried: true, ..Interp::new() } }

    /// What the window draws while a command runs: the same data (shared, not copied), no R.
    pub fn view(&self) -> Self { Interp { ds: self.ds.clone(), frames: self.frames.clone(), r: None, r_tried: false, r_in_sync: false, ado: self.ado.clone(), by_mask: None, session: vec![] } }
    pub fn r_pid(&self) -> Option<u32> { self.r.as_ref().map(|r| r.pid()) }
    pub fn warm_up(&mut self) { self.r_session(); }
    /// R is gone or new: start it again when a command needs it, and send the data again.
    pub fn lost_r(&mut self) { self.r = None; self.r_tried = false; self.r_in_sync = false; }

    /// Run the user's own R code with the active dataset as `pelican_data`; None without private R.
    /// A dataset changed by the code comes back to the window.
    pub fn r_code(&mut self, code: &str) -> Option<Result<Vec<(Kind, String)>, String>> {
        let has_data = !self.ds.vars.is_empty();
        let r = if has_data { self.r_with_data()? } else { self.r_session()? };
        let out = match r.user_code(code) { Ok(o) => o, Err(e) => return Some(Err(e)) };
        let mut lines: Vec<(Kind, String)> = out.lines().map(|l| (Kind::Text, l.to_string())).collect();
        match self.take_r_data() {
            Ok(true) => lines.push((Kind::Text, "(the active dataset changed)".into())),
            Ok(false) => if lines.is_empty() { lines.push((Kind::Text, "(R finished without text output)".into())); },
            Err(e) => lines.push((Kind::Err, e)),
        }
        Some(Ok(lines))
    }

    /// The private R, started when it is not running, or None (not installed, or failed to start).
    pub fn r_session(&mut self) -> Option<&mut crate::rbridge::Session> {
        if self.r.as_mut().is_some_and(|r| r.ended()) { self.lost_r(); }
        if !self.r_tried {
            self.r_tried = true;
            let pin = crate::runtime::RPin::shipped().ok()?;
            let root = crate::runtime::default_root();
            if matches!(crate::runtime::detect(&root, &pin), crate::runtime::RStatus::Found(_)) {
                self.r = crate::rbridge::Session::start(&crate::runtime::r_home(&root, &pin.r_version), &crate::rbridge::private_library(&root, &pin.r_version)).ok();
            }
        }
        self.r.as_mut()
    }

    /// R only when it already runs.
    pub fn r_running(&mut self) -> Option<&mut crate::rbridge::Session> { self.r.as_mut().filter(|r| r.pid() > 0) }
    /// The window and R hold the same dataset now.
    pub fn set_in_sync(&mut self) { self.r_in_sync = true; self.ds.stale = false; }
    /// R holds another dataset: send this one before the next R command.
    pub fn lose_sync(&mut self) { self.r_in_sync = false; }

    /// The private R with the current data in it, or None (not installed, or failed to start).
    pub fn r_with_data(&mut self) -> Option<&mut crate::rbridge::Session> {
        let fresh = self.r_in_sync && !self.ds.stale;
        self.r_session()?;
        if !fresh {
            if self.r.as_mut()?.push(&self.ds, self.r_in_sync).is_err() { return None; }
            self.r_in_sync = true;
            self.ds.stale = false;
        }
        self.r.as_mut()
    }

    /// Save the active app copy under its R frame name before another dataset replaces it.
    fn r_store_active(&mut self) {
        if self.frames.active.is_empty() { return; }
        let name = self.frames.active.clone();
        if let Some(r) = self.r_with_data() { let _ = r.frame_store(&name); }
    }

    /// Open any file rio reads (C6) through R; the app gets a copy with the variable labels.
    /// None when R is not set up (then `.csv` still opens with the built-in reader).
    fn r_load(&mut self, path: &std::path::Path, name: &str) -> Option<Result<Dataset, String>> {
        let r = self.r_session()?;
        let res = (|| {
            r.import(path)?;
            r.frame_store(name)?;
            let mut ds = r.pull()?;
            ds.path = path.display().to_string();
            Ok(ds)
        })();
        if res.is_ok() { self.r_in_sync = true; }
        Some(res)
    }

    pub fn sample(&self, p: &Parsed) -> Result<Vec<bool>, String> {
        let n = self.ds.nobs();
        let mut m = match &self.by_mask { Some(g) if g.len() == n => g.to_vec(), _ => vec![true; n] };
        if let Some((a, b)) = p.inr {
            if self.ds.by.is_some() { return Err("in may not be combined with by".into()); }
            let last = n as i64;
            let at = |x: i64| if x == i64::MAX { last } else if x < 0 { last + x + 1 } else { x };
            let (a, b) = (at(a), at(b));
            if a < 1 || b < a || b > last { return Err("Obs. nos. out of range".into()); }
            for (i, x) in m.iter_mut().enumerate() { *x = *x && i as i64 + 1 >= a && (i as i64) < b; }
        }
        if let Some(e) = &p.ifexp {
            let e = expr::prepare(expr::parse(&self.resolve(e), &self.ds)?, &self.ds, None)?;
            // a missing value counts as true, as in Stata
            for (i, x) in m.iter_mut().enumerate() { if *x { *x = expr::eval(&e, &self.ds, i)?.num() != 0.0; } }
        }
        Ok(m)
    }

    /// Show the graph R drew in the last command, if any.
    fn take_graph(&mut self, o: &mut Out) -> Result<(), String> {
        let Some(r) = self.r_running() else { return Ok(()) };
        let file = r.eval("pelican_take_graph()")?;
        if file.trim().is_empty() { return Ok(()); }
        let path = std::path::PathBuf::from(file.trim_end_matches('\n'));
        let img = image::open(&path).map_err(|e| format!("the graph could not be read: {e}"))?.to_rgba8();
        o.graph = Some(Graph::Picture(eframe::egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img).into()));
        o.graphs.push((o.lines.len(), path));
        Ok(())
    }

    fn need_data(&self) -> Result<(), String> {
        if self.ds.vars.is_empty() { Err("no variables defined".into()) } else { Ok(()) }
    }

    /// One command, macros already replaced (`Interp::run` in ado.rs takes what the user types).
    pub fn exec(&mut self, line: &str, o: &mut Out) -> Result<(), String> {
        let p = parse_line(line);
        let ours = p.cmd.starts_with("lab") && p.args.first().is_some_and(|a| a.starts_with("var") || a.starts_with("data"));
        if let Some(name) = crate::rcmd::find(&p.cmd).filter(|_| !ours) {
            if let Some(lines) = self.run_in_r(name, &p)? {
                o.lines.extend(lines.into_iter().map(|l| (Kind::Text, l)));
                return self.take_graph(o);
            }
            let Some((_, options)) = WITHOUT_R.iter().find(|w| w.0 == name) else { return Err(format!("{name} needs R (Settings → Runtime)")); };
            if let Some((other, _)) = crate::rcmd::options(&p.opts)?.into_iter().find(|(n, _)| !options.iter().any(|o| o.starts_with(n.as_str()))) { return Err(format!("{name}: option {other} needs R (Settings → Runtime)")); }
        }
        if p.cmd == "report" {
            o.lines.extend(self.report(&p.rest, &p.opts, o)?.into_iter().map(|l| (Kind::Text, l)));
            return Ok(());
        }
        if let Some((kind, _)) = &p.weight { return Err(format!("{} does not take {kind}s here", p.cmd)); }
        if p.cmd == "tab1" {
            for i in self.ds.varlist(&p.args)? { let name = self.ds.vars[i].name.clone(); self.exec(&format!("tabulate {name}{}", line.trim()[4..].find([',', '[']).map_or(String::new(), |k| line.trim()[4 + k..].to_string())), o)?; }
            return Ok(());
        }
        let mut t = |s: String| o.lines.push((Kind::Text, s));
        let c = p.cmd.as_str();
        let is = |full: &str, min: usize| c.len() >= min && full.starts_with(c);
        if c.is_empty() || c.starts_with('*') || c.starts_with("//") { return Ok(()); }
        if is("help", 1) {
            for l in HELP.lines() { t(l.to_string()); }
        } else if c == "sysuse" || c == "example" {
            // M1: a new dataset in memory; the others stay. Example studies shipped with the app
            // (real data, labelled): `sysuse` = lowbwt, `sysuse infert`. Synthetic cars without R.
            let which = p.args.first().map(|a| a.to_lowercase()).unwrap_or_else(|| "lowbwt".into());
            if which == "dir" {
                for (name, _, title) in EXAMPLES.iter() { t(format!("  {:<10}{}", format!("{name}.dta"), title)); }
                return Ok(());
            }
            let Some(&(base, bytes, label)) = EXAMPLES.iter().find(|e| e.0 == which) else {
                return Err(format!("example {which} not found; examples: {}", EXAMPLES.iter().map(|e| e.0).collect::<Vec<_>>().join(", ")));
            };
            let f = std::env::temp_dir().join(format!("pelican-{base}.dta"));
            self.r_store_active();
            let next = self.frames.unique(base);
            let loaded = std::fs::write(&f, bytes).ok().and_then(|_| self.r_load(&f, &next));
            let (ds, base) = match loaded {
                Some(Ok(mut ds)) => { ds.path = format!("{base} (example)"); ds.label = label.into(); ds.changed = false; (ds, base) }
                _ => { self.r_in_sync = false; (example_cars(), "cars") }
            };
            let name = self.frames.add(&mut self.ds, ds, base);
            t(format!("(dataset {name} is now active)"));
            t(format!("({})", self.ds.label));
        } else if c == "use" || (c == "import" && p.args.first().is_some_and(|a| a.starts_with("delim"))) || c == "insheet" {
            let path = if c == "import" { p.rest.split_once(' ').map(|x| x.1).unwrap_or("").trim() } else { p.rest.trim() };
            let path = path.trim_matches('"').to_string();
            if path.is_empty() { o.open_dialog = true; return Ok(()); }
            // C6: every type rio opens (.dta .sav .xlsx .csv .rds ...) through R; .csv also without R.
            self.r_store_active();
            let next = self.frames.unique(&crate::frames::name_from_path(&path));
            let ds = match self.r_load(std::path::Path::new(&path), &next) {
                Some(r) => { let mut d = r?; d.changed = false; d }
                None if path.to_lowercase().ends_with(".csv") => { self.r_in_sync = false; read_csv(&path)? }
                None => return Err("opening this file type needs R (Settings → Runtime); .csv opens without it".into()),
            };
            // M1: a new dataset in memory, named after the file; the others stay
            let name = self.frames.add(&mut self.ds, ds, &crate::frames::name_from_path(&path));
            t(format!("({} vars, {} obs; dataset {name} is now active)", self.ds.vars.len(), self.ds.nobs()));
        } else if c == "save" || (c == "export" && p.args.first().is_some_and(|a| a.starts_with("delim"))) || c == "outsheet" {
            self.need_data()?;
            let mut path = if c == "export" { p.rest.split_once(' ').map(|x| x.1).unwrap_or("").trim().to_string() } else { p.rest.trim().to_string() };
            path = path.trim_matches('"').to_string();
            if path.is_empty() { path = self.ds.path.clone(); }
            if !path.contains('.') { path.push_str(".csv"); }
            if std::path::Path::new(&path).exists() && opt(&p.opts, "replace", 7).is_none() && path != self.ds.path { return Err(format!("file {path} already exists (add , replace)")); }
            // C6: any type rio writes, through R (labels kept when the data came in through R);
            // .csv also without R.
            let csv = path.to_lowercase().ends_with(".csv");
            match self.r_with_data() {
                Some(r) => r.export(std::path::Path::new(&path))?,
                None if csv => write_csv(&self.ds, &path)?,
                None => return Err("saving this file type needs R (Settings → Runtime); .csv saves without it".into()),
            }
            self.ds.path = path.clone();
            self.ds.changed = false;
            t(format!("file {path} saved"));
        } else if c == "frame" || c == "frames" {
            // M2: frame [list] | change <name> | drop <name> | rename <old> <new> | copy <from> <to>
            let a: Vec<&str> = p.rest.split_whitespace().collect();
            let sub = if c == "frames" { "list" } else { a.first().copied().unwrap_or("list") };
            let arg = |i: usize| a.get(i).copied().ok_or_else(|| format!("frame {sub}: name missing"));
            match sub {
                "list" | "dir" => {
                    t(format!("  {:<16} {:>6} {:>8}  {}", "Dataset", "Vars", "Obs", "Label"));
                    for (n, d, on) in self.frames.list(&self.ds) {
                        t(format!("{} {:<16} {:>6} {:>8}  {}{}", if on { "*" } else { " " }, n, d.vars.len(), d.nobs(), d.label, if d.changed { " (changed)" } else { "" }));
                    }
                    t("  * active".into());
                }
                "change" | "ch" => {
                    let name = arg(1)?;
                    self.r_store_active();
                    let pulled = self.r.as_mut().and_then(|r| r.frame_change(name).and_then(|_| r.pull()).ok());
                    self.frames.change(&mut self.ds, name)?;
                    if let Some(mut ds) = pulled {
                        (ds.label, ds.path, ds.changed) = (self.ds.label.clone(), self.ds.path.clone(), self.ds.changed);
                        self.ds = ds;
                        self.r_in_sync = true;
                    } else { self.r_in_sync = false; }
                    t(format!("(dataset {} is now active)", self.frames.active));
                }
                "drop" => { let name = arg(1)?; self.frames.drop(name)?; if let Some(r) = self.r.as_mut() { let _ = r.frame_drop(name); } }
                "rename" => { let (old, new) = (arg(1)?, arg(2)?); self.frames.rename(old, new)?; if let Some(r) = self.r.as_mut() { let _ = r.frame_rename(old, new); } }
                "copy" => {
                    let (from, to) = (arg(1)?, arg(2)?);
                    self.frames.copy(&self.ds, from, to)?;
                    // R must have the latest edits before it copies the active dataset
                    if from == self.frames.active && self.r.is_some() { self.r_store_active(); }
                    if let Some(r) = self.r.as_mut() { let _ = r.frame_copy(from, to); }
                }
                other => return Err(format!("frame {other}: unknown; use list, change, drop, rename or copy")),
            }
        } else if c == "clear" {
            self.ds = Dataset::default();
            self.frames.forget_active();
            self.r_in_sync = false;
        } else if is("describe", 1) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            t(format!("Contains data from {}", self.ds.path));
            t(format!(" Observations: {:>12}   {}", self.ds.nobs(), self.ds.label));
            t(format!("    Variables: {:>12}", self.ds.vars.len()));
            t(rule(78));
            t(format!("{:<16}{:<9}{:<11}{}", "Variable", "Storage", "Display", "Variable"));
            t(format!("{:<16}{:<9}{:<11}{}", "name", "type", "format", "label"));
            t(rule(78));
            for i in vl {
                let v = &self.ds.vars[i];
                let fmt = if v.is_str() { format!("%-{}s", v.type_name().trim_start_matches("str")) } else { "%9.0g".into() };
                t(format!("{:<16}{:<9}{:<11}{}", v.name, v.type_name(), fmt, v.label));
            }
            t(rule(78));
        } else if is("summarize", 2) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            let m = self.sample(&p)?;
            let detail = opt(&p.opts, "detail", 1).is_some();
            if !detail {
                t(format!("{:>12} │ {:>10} {:>10} {:>10} {:>10} {:>10}", "Variable", "Obs", "Mean", "Std. dev.", "Min", "Max"));
                t(format!("{}┼{}", rule(13), rule(56)));
            }
            for i in vl {
                let v = &self.ds.vars[i];
                let mut xs: Vec<f64> = match v.nums() { Some(x) => x.iter().zip(&m).filter(|(x, k)| **k && !x.is_nan()).map(|(x, _)| *x).collect(), None => vec![] };
                let n = xs.len() as f64;
                let mean = xs.iter().sum::<f64>() / n;
                let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
                let sd = var.sqrt();
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
                if !detail {
                    if xs.is_empty() { t(format!("{:>12} │ {:>10}", short(&v.name, 12), 0)); continue; }
                    t(format!("{:>12} │ {:>10} {} {} {} {}", short(&v.name, 12), xs.len(), fw(mean, 10), fw(sd, 10), fw(xs[0], 10), fw(xs[xs.len() - 1], 10)));
                } else {
                    t(String::new());
                    let title = if v.label.is_empty() { v.name.clone() } else { v.label.clone() };
                    t(format!("{:^61}", title));
                    t(rule(61));
                    if xs.is_empty() { t("  no observations".into()); continue; }
                    let skew = xs.iter().map(|x| (x - mean).powi(3)).sum::<f64>() / n / (var * (n - 1.0) / n).powf(1.5);
                    let kurt = xs.iter().map(|x| (x - mean).powi(4)).sum::<f64>() / n / (var * (n - 1.0) / n).powi(2);
                    let pc = [1.0, 5.0, 10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 99.0];
                    let lab = ["1%", "5%", "10%", "25%", "50%", "75%", "90%", "95%", "99%"];
                    // Layout from sub_10098dd60: Percentiles | Smallest/Largest | Obs, Sum of Wgt., Mean, Std. dev., Variance, Skewness, Kurtosis
                    let k = xs.len();
                    let sm = |i: usize| fw(xs[i.min(k - 1)], 11);
                    let lg = |i: usize| fw(xs[k.saturating_sub(1 + i)], 11);
                    let pcv = |j: usize| fw(percentile(&xs, pc[j]), 11);
                    let e = String::new();
                    let rows: [(String, String, String, String); 11] = [
                        (e.clone(), format!("{:>11}", "Percentiles"), format!("{:>11}", "Smallest"), e.clone()),
                        (lab[0].into(), pcv(0), sm(0), e.clone()),
                        (lab[1].into(), pcv(1), sm(1), e.clone()),
                        (lab[2].into(), pcv(2), sm(2), format!("{:<12}{:>11}", "Obs", k)),
                        (lab[3].into(), pcv(3), sm(3), format!("{:<12}{:>11}", "Sum of wgt.", k)),
                        (e.clone(), e.clone(), e.clone(), e.clone()),
                        (lab[4].into(), pcv(4), e.clone(), format!("{:<12}{}", "Mean", fw(mean, 11))),
                        (e.clone(), e.clone(), format!("{:>11}", "Largest"), format!("{:<12}{}", "Std. dev.", fw(sd, 11))),
                        (lab[5].into(), pcv(5), lg(3), e.clone()),
                        (lab[6].into(), pcv(6), lg(2), format!("{:<12}{}", "Variance", fw(var, 11))),
                        (lab[7].into(), pcv(7), lg(1), format!("{:<12}{}", "Skewness", fw(skew, 11))),
                    ];
                    for (a, b, c, d) in rows { t(format!("{:>4} {:>11} {:>11}      {}", a, b, c, d)); }
                    t(format!("{:>4} {} {}      {:<12}{}", lab[8], pcv(8), lg(0), "Kurtosis", fw(kurt, 11)));
                }
            }
        } else if is("list", 1) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            let m = self.sample(&p)?;
            let w: Vec<usize> = vl.iter().map(|&i| {
                let v = &self.ds.vars[i];
                (0..self.ds.nobs()).filter(|r| m[*r]).map(|r| v.cell(r).chars().count()).max().unwrap_or(1).max(v.name.len()).min(30)
            }).collect();
            let nw = format!("{}", self.ds.nobs()).len() + 1;
            let head: Vec<String> = vl.iter().zip(&w).map(|(&i, &w)| format!("{:>w$}", short(&self.ds.vars[i].name, w))).collect();
            t(format!("{:>nw$}  │ {} │", "", head.join("   ")));
            t(format!("{:>nw$}  ├{}┤", "", rule(head.join("   ").chars().count() + 2)));
            for r in 0..self.ds.nobs() {
                if !m[r] { continue; }
                let cells: Vec<String> = vl.iter().zip(&w).map(|(&i, &w)| { let v = &self.ds.vars[i]; let s = short(&v.cell(r), w); if v.is_str() { format!("{s:<w$}") } else { format!("{s:>w$}") } }).collect();
                t(format!("{:>nw$}. │ {} │", r + 1, cells.join("   ")));
            }
        } else if is("count", 3) {
            let m = self.sample(&p)?;
            t(format!("  {}", m.iter().filter(|x| **x).count()));
        } else if is("tabulate", 2) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            let m = self.sample(&p)?;
            if vl.len() == 1 {
                for i in vl { self.tab1(i, &m, &mut t); }
            } else if vl.len() == 2 {
                { let lr = p.opts.split(|c: char| !c.is_alphanumeric()).any(|w| w == "lrchi2"); self.tab2(vl[0], vl[1], &m, opt(&p.opts, "chi2", 3).is_some(), lr, &mut t); }
            } else { return Err("too many variables specified".into()); }
        } else if is("correlate", 3) || c == "pwcorr" {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            let m = self.sample(&p)?;
            let cols: Vec<&Vec<f64>> = vl.iter().map(|&i| self.ds.vars[i].nums().ok_or(format!("{} is a string variable", self.ds.vars[i].name))).collect::<Result<_, _>>()?;
            let rows: Vec<usize> = (0..self.ds.nobs()).filter(|&r| m[r] && cols.iter().all(|c| !c[r].is_nan())).collect();
            t(format!("(obs={})", rows.len()));
            t(String::new());
            let mut hdr = format!("{:>12} │", "");
            for &i in &vl { hdr.push_str(&format!(" {:>8}", short(&self.ds.vars[i].name, 8))); }
            t(hdr);
            t(format!("{}┼{}", rule(13), rule(9 * vl.len() + 1)));
            for (a, &i) in vl.iter().enumerate() {
                let mut s = format!("{:>12} │", short(&self.ds.vars[i].name, 12));
                for b in 0..=a { s.push_str(&format!(" {:>8.4}", corr(cols[a], cols[b], &rows))); }
                t(s);
            }
        } else if is("regress", 3) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            if vl.is_empty() { return Err("varlist required".into()); }
            let m = self.sample(&p)?;
            self.regress(&vl, &m, opt(&p.opts, "noconstant", 5).is_some(), &mut t)?;
        } else if is("logit", 3) || is("logistic", 4) {
            self.need_data()?;
            let vl = self.ds.varlist(&p.args)?;
            if vl.len() < 2 { return Err("dependent variable and predictors required".into()); }
            let m = self.sample(&p)?;
            self.logit(&vl, &m, opt(&p.opts, "noconstant", 5).is_some(), is("logistic", 4), &mut t)?;
        } else if c == "ttest" {
            self.need_data()?;
            self.ttest(&p, &mut t)?;
        } else if is("generate", 1) || c == "replace" || c == "egen" {
            self.need_data()?;
            let (lhs, rhs) = p.rest.split_once('=').ok_or("= expected")?;
            let lhs: Vec<&str> = lhs.split_whitespace().collect();
            let name = lhs.last().ok_or("varname required")?.to_string();
            let as_str = lhs.first().is_some_and(|w| w.starts_with("str"));
            let n = self.ds.nobs();
            let m = self.sample(&p)?;
            let vals: Vec<Value> = if c == "egen" {
                self.egen(rhs.trim(), &p.opts, &m)?
            } else {
                let e = expr::prepare(expr::parse(&self.resolve(rhs.trim()), &self.ds)?, &self.ds, Some(&m))?;
                (0..n).map(|r| if m[r] { expr::eval(&e, &self.ds, r) } else { Ok(Value::Num(f64::NAN)) }).collect::<Result<_, _>>()?
            };
            if c == "replace" {
                let i = self.ds.vars.iter().position(|v| v.name == name).ok_or(format!("variable {name} not found"))?;
                let mut changed = 0; let mut to_missing = 0;
                match std::sync::Arc::make_mut(&mut self.ds.vars[i].col) {
                    Col::Num(x) => for r in 0..n { if m[r] { let v = vals[r].clone(); if matches!(v, Value::Str(_)) { return Err("type mismatch".into()); }
                        if !(x[r] == v.num() || x[r].is_nan() && v.num().is_nan()) { changed += 1; if v.num().is_nan() { to_missing += 1; } } x[r] = v.num(); } },
                    Col::Str(x) => for r in 0..n { if m[r] { if let Value::Str(s) = &vals[r] { if &x[r] != s { changed += 1; } x[r] = s.clone(); } else { return Err("type mismatch".into()); } } },
                }
                // sub_10044cb70: "(%d real change(s) made[, %d to missing])"
                let tm = if to_missing > 0 { format!(", {to_missing} to missing") } else { String::new() };
                t(format!("({changed} real change{} made{tm})", if changed == 1 { "" } else { "s" }));
            } else {
                if !valid_name(&name) { return Err(format!("{name} invalid name")); }
                if self.ds.vars.iter().any(|v| v.name == name) { return Err(format!("variable {name} already defined")); }
                let is_s = as_str || vals.iter().any(|v| matches!(v, Value::Str(_)));
                let col = if is_s {
                    Col::Str((0..n).map(|r| if m[r] { match &vals[r] { Value::Str(s) => s.clone(), Value::Num(x) => fmt_g(*x) } } else { String::new() }).collect())
                } else {
                    Col::Num((0..n).map(|r| if m[r] { vals[r].num() } else { f64::NAN }).collect())
                };
                let miss = match &col { Col::Num(x) => x.iter().filter(|v| v.is_nan()).count(), Col::Str(x) => x.iter().filter(|v| v.is_empty()).count() };
                self.ds.vars.push(Var { name, label: String::new(), col: col.into() });
                if miss > 0 { t(format!("({miss} missing value{} generated)", if miss == 1 { "" } else { "s" })); }
            }
            self.ds.touch();
        } else if c == "drop" || c == "keep" {
            self.need_data()?;
            if p.ifexp.is_some() || p.inr.is_some() {
                let m = self.sample(&p)?;
                let keep: Vec<bool> = m.iter().map(|x| if c == "keep" { *x } else { !*x }).collect();
                let d = keep.iter().filter(|x| !**x).count();
                self.ds.keep_rows(&keep);
                t(format!("({d} observation{} deleted)", if d == 1 { "" } else { "s" }));
            } else {
                let vl = self.ds.varlist(&p.args)?;
                if p.args.is_empty() { return Err("varlist required".into()); }
                let mut k = 0;
                self.ds.vars.retain(|_| { k += 1; vl.contains(&(k - 1)) == (c == "keep") });
            }
            self.ds.touch();
        } else if is("rename", 3) {
            let [a, b] = p.args.as_slice() else { return Err("syntax: rename old new".into()) };
            let i = self.ds.find(a).ok_or(format!("variable {a} not found"))?;
            if !valid_name(b) || self.ds.find(b).is_some_and(|j| self.ds.vars[j].name == *b) { return Err(format!("{b} invalid or already defined")); }
            self.ds.vars[i].name = b.clone();
            self.ds.touch();
        } else if c.starts_with("lab") {
            if p.args.first().is_some_and(|a| a.starts_with("var")) {
                let v = p.args.get(1).ok_or("varname required")?;
                let i = self.ds.find(v).ok_or(format!("variable {v} not found"))?;
                let l = p.rest.splitn(3, ' ').nth(2).unwrap_or("").trim().trim_matches('"').to_string();
                self.ds.vars[i].label = l;
            } else if p.args.first().is_some_and(|a| a.starts_with("data")) {
                self.ds.label = p.rest.split_once(' ').map(|x| x.1).unwrap_or("").trim().trim_matches('"').to_string();
            } else { return Err("supported: label variable, label data".into()); }
            self.ds.touch();
        } else if c == "sort" || c == "gsort" {
            let mut keys = vec![];
            for a in &p.args {
                let (desc, n) = if let Some(n) = a.strip_prefix('-') { (true, n) } else { (false, a.trim_start_matches('+')) };
                keys.push((self.ds.find(n).ok_or(format!("variable {n} not found"))?, desc && c == "gsort"));
            }
            let mut idx: Vec<usize> = (0..self.ds.nobs()).collect();
            let ds = &self.ds;
            idx.sort_by(|&a, &b| {
                for &(k, d) in &keys {
                    let o = match &*ds.vars[k].col {
                        Col::Num(x) => { let (p, q) = (if x[a].is_nan() { f64::INFINITY } else { x[a] }, if x[b].is_nan() { f64::INFINITY } else { x[b] }); p.partial_cmp(&q).unwrap() }
                        Col::Str(x) => x[a].cmp(&x[b]),
                    };
                    let o = if d { o.reverse() } else { o };
                    if o.is_ne() { return o; }
                }
                std::cmp::Ordering::Equal
            });
            self.ds.reorder(&idx);
            self.ds.touch();
        } else if c == "set" && p.args.first().map(|s| s.as_str()) == Some("seed") {
            set_seed(p.args.get(1).and_then(|s| s.parse().ok()).ok_or("seed must be a number")?);
        } else if c == "set" && p.args.first().map(|s| s.as_str()) == Some("obs") {
            let n: usize = p.args.get(1).and_then(|s| s.parse().ok()).ok_or("obs must be a number")?;
            let cur = self.ds.nobs();
            if n < cur { return Err(format!("observation number out of range; currently {cur}")); }
            if self.ds.vars.is_empty() {
                self.ds = Dataset { path: "untitled.csv".into(), ..Default::default() };
                self.frames.name_active("untitled");
                self.r_in_sync = false;
                self.ds.vars.push(Var { name: "id".into(), label: "Observation number".into(), col: Col::Num(vec![]).into() });
            }
            for v in &mut self.ds.vars { match std::sync::Arc::make_mut(&mut v.col) { Col::Num(x) => x.resize(n, f64::NAN), Col::Str(x) => x.resize(n, String::new()) } }
            let is_id = self.ds.vars[0].name == "id";
            if let Col::Num(x) = std::sync::Arc::make_mut(&mut self.ds.vars[0].col) && is_id { for (i, v) in x.iter_mut().enumerate() { *v = i as f64 + 1.0; } }
            self.ds.touch();
            t(format!("number of observations (_N)  was {cur}, now {n}")); // sub_1008bc420
        } else if is("histogram", 4) {
            self.need_data()?;
            let i = *self.ds.varlist(&p.args)?.first().ok_or("varname required")?;
            let m = self.sample(&p)?;
            let xs: Vec<f64> = self.ds.vars[i].nums().ok_or("string variables not allowed")?.iter().zip(&m).filter(|(x, k)| **k && !x.is_nan()).map(|(x, _)| *x).collect();
            if xs.is_empty() { return Err("no observations".into()); }
            let n = xs.len() as f64;
            let k = opt(&p.opts, "bin", 3).and_then(|s| s.parse().ok()).unwrap_or_else(|| (n.sqrt().min(10.0 * n.ln() / std::f64::consts::LN_10)).max(1.0) as usize);
            let (lo, hi) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
            let w = ((hi - lo) / k as f64).max(1e-12);
            let mut cnt = vec![0.0; k];
            for x in &xs { cnt[(((x - lo) / w) as usize).min(k - 1)] += 1.0; }
            t(format!("(bin={k}, start={}, width={})", fmt_g(lo), fmt_g(w)));
            o.graph = Some(Graph::Hist { var: self.ds.vars[i].name.clone(), bins: cnt.iter().enumerate().map(|(j, c)| (lo + j as f64 * w, lo + (j + 1) as f64 * w, c / (n * w))).collect() });
        } else if is("scatter", 2) {
            self.need_data()?;
            let args: Vec<String> = p.args.iter().filter(|a| *a != "scatter" && *a != "lfit").cloned().collect();
            let vl = self.ds.varlist(&args)?;
            if vl.len() != 2 { return Err("scatter needs y x".into()); }
            let m = self.sample(&p)?;
            let (y, x) = (self.ds.vars[vl[0]].nums().ok_or("string variable")?, self.ds.vars[vl[1]].nums().ok_or("string variable")?);
            let pts: Vec<[f64; 2]> = (0..self.ds.nobs()).filter(|&r| m[r] && !x[r].is_nan() && !y[r].is_nan()).map(|r| [x[r], y[r]]).collect();
            let fit = if line.contains("lfit") || opt(&p.opts, "fit", 3).is_some() { ols_line(&pts) } else { None };
            o.graph = Some(Graph::Scatter { x: self.ds.vars[vl[1]].name.clone(), y: self.ds.vars[vl[0]].name.clone(), pts, fit });
        } else if is("browse", 2) || is("edit", 2) {
            self.need_data()?;
            o.browse = true;
        } else {
            return Err(format!("command {c} is unrecognized"));
        }
        Ok(())
    }

    fn tab1(&self, i: usize, m: &[bool], t: &mut impl FnMut(String)) {
        let v = &self.ds.vars[i];
        let mut counts: Vec<(String, f64, usize)> = vec![];
        for r in 0..self.ds.nobs() {
            if !m[r] { continue; }
            let (key, sk) = match &*v.col { Col::Num(x) => { if x[r].is_nan() { continue; } (fmt_g(x[r]), x[r]) } Col::Str(x) => { if x[r].is_empty() { continue; } (x[r].clone(), 0.0) } };
            match counts.iter_mut().find(|c| c.0 == key) { Some(c) => c.2 += 1, None => counts.push((key, sk, 1)) }
        }
        if v.is_str() { counts.sort_by(|a, b| a.0.cmp(&b.0)); } else { counts.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap()); }
        let tot: usize = counts.iter().map(|c| c.2).sum();
        let title = if v.label.is_empty() { v.name.clone() } else { v.label.clone() };
        t(String::new());
        t(format!("{:>20} │      Freq.     Percent        Cum.", short(&title, 20)));
        t(format!("{}┼{}", rule(21), rule(35)));
        let mut cum = 0.0;
        for (k, _, n) in &counts {
            let pct = *n as f64 / tot as f64 * 100.0;
            cum += pct;
            t(format!("{:>20} │ {:>10} {:>10.2} {:>11.2}", short(k, 20), n, pct, cum));
        }
        t(format!("{}┼{}", rule(21), rule(35)));
        t(format!("{:>20} │ {:>10} {:>10.2}", "Total", tot, 100.0));
    }

    fn tab2(&self, a: usize, b: usize, m: &[bool], chi: bool, lr: bool, t: &mut impl FnMut(String)) {
        let key = |i: usize, r: usize| -> Option<(String, f64)> {
            match &*self.ds.vars[i].col { Col::Num(x) => if x[r].is_nan() { None } else { Some((fmt_g(x[r]), x[r])) }, Col::Str(x) => if x[r].is_empty() { None } else { Some((x[r].clone(), 0.0)) } }
        };
        let levels = |i: usize| {
            let mut l: Vec<(String, f64)> = vec![];
            for r in 0..self.ds.nobs() { if m[r] && let Some(k) = key(i, r) && !l.iter().any(|x| x.0 == k.0) { l.push(k); } }
            if self.ds.vars[i].is_str() { l.sort_by(|x, y| x.0.cmp(&y.0)); } else { l.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap()); }
            l.into_iter().map(|x| x.0).collect::<Vec<_>>()
        };
        let (ra, cb) = (levels(a), levels(b));
        let mut tab = vec![vec![0usize; cb.len()]; ra.len()];
        for r in 0..self.ds.nobs() {
            if !m[r] { continue; }
            if let (Some(x), Some(y)) = (key(a, r), key(b, r)) {
                let i = ra.iter().position(|k| *k == x.0).unwrap();
                let j = cb.iter().position(|k| *k == y.0).unwrap();
                tab[i][j] += 1;
            }
        }
        let rows: Vec<usize> = tab.iter().map(|r| r.iter().sum()).collect();
        let cols: Vec<usize> = (0..cb.len()).map(|j| tab.iter().map(|r| r[j]).sum()).collect();
        let n: usize = rows.iter().sum();
        t(String::new());
        t(format!("{:>12} │ {:^w$} │", "", short(&self.ds.vars[b].name, 10 * cb.len()), w = 10 * cb.len().max(1)));
        let mut h = format!("{:>12} │", short(&self.ds.vars[a].name, 12));
        for k in &cb { h.push_str(&format!(" {:>9}", short(k, 9))); }
        t(format!("{h} │ {:>9}", "Total"));
        t(format!("{}┼{}┼{}", rule(13), rule(10 * cb.len() + 1), rule(11)));
        for (i, k) in ra.iter().enumerate() {
            let mut s = format!("{:>12} │", short(k, 12));
            for c in &tab[i] { s.push_str(&format!(" {:>9}", c)); }
            t(format!("{s} │ {:>9}", rows[i]));
        }
        t(format!("{}┼{}┼{}", rule(13), rule(10 * cb.len() + 1), rule(11)));
        let mut s = format!("{:>12} │", "Total");
        for c in &cols { s.push_str(&format!(" {:>9}", c)); }
        t(format!("{s} │ {:>9}", n));
        if chi {
            let mut x2 = 0.0;
            for i in 0..ra.len() { for j in 0..cb.len() { let e = rows[i] as f64 * cols[j] as f64 / n as f64; if e > 0.0 { x2 += (tab[i][j] as f64 - e).powi(2) / e; } } }
            let df = ((ra.len() - 1) * (cb.len() - 1)) as f64;
            t(String::new());
            t(format!("          Pearson chi2({}) = {:>8.4}   Pr = {:.3}", df, x2, chi2_upper(x2, df)));
        }
        if lr {
            // FUN_100946ff0: G2 = 2 * sum O ln(O/E), zero cells skipped; df = (r-1)(c-1)
            let mut g = 0.0;
            for i in 0..ra.len() { for j in 0..cb.len() { let o = tab[i][j] as f64; if o > 0.0 { let e = rows[i] as f64 * cols[j] as f64 / n as f64; g += o * (o / e).ln(); } } }
            g *= 2.0;
            let df = ((ra.len() - 1) * (cb.len() - 1)) as f64;
            if !chi { t(String::new()); }
            t(format!(" likelihood-ratio chi2({}) = {:>8.4}   Pr = {:.3}", df, g, chi2_upper(g, df)));
        }
    }

    fn regress(&self, vl: &[usize], m: &[bool], nocons: bool, t: &mut impl FnMut(String)) -> Result<(), String> {
        let cols: Vec<&Vec<f64>> = vl.iter().map(|&i| self.ds.vars[i].nums().ok_or(format!("{}: string variables not allowed", self.ds.vars[i].name))).collect::<Result<_, _>>()?;
        let rows: Vec<usize> = (0..self.ds.nobs()).filter(|&r| m[r] && cols.iter().all(|c| !c[r].is_nan())).collect();
        let k = vl.len() - 1 + if nocons { 0 } else { 1 };
        let n = rows.len();
        if n <= k { return Err("insufficient observations".into()); }
        let xrow = |r: usize| -> Vec<f64> { let mut v: Vec<f64> = cols[1..].iter().map(|c| c[r]).collect(); if !nocons { v.push(1.0); } v };
        let mut xtx = vec![vec![0.0; k]; k];
        let mut xty = vec![0.0; k];
        for &r in &rows {
            let x = xrow(r);
            for a in 0..k { xty[a] += x[a] * cols[0][r]; for b in 0..k { xtx[a][b] += x[a] * x[b]; } }
        }
        let inv = match invert(&xtx) {
            Some(i) => i,
            None => {
                // Rule from sub_100653bd0: a collinear term is dropped with a note and the fit continues.
                let mut keep = vec![vl[0]];
                for &v in &vl[1..] {
                    let mut trial = keep.clone();
                    trial.push(v);
                    let kk = trial.len() - 1 + if nocons { 0 } else { 1 };
                    let mut a = vec![vec![0.0; kk]; kk];
                    for &r in &rows {
                        let mut x: Vec<f64> = trial[1..].iter().map(|&i| self.ds.vars[i].nums().unwrap()[r]).collect();
                        if !nocons { x.push(1.0); }
                        for i in 0..kk { for j in 0..kk { a[i][j] += x[i] * x[j]; } }
                    }
                    if invert(&a).is_some() { keep.push(v); } else { t(format!("note: {} omitted because of collinearity", self.ds.vars[v].name)); }
                }
                if keep.len() == vl.len() { return Err("matrix not invertible".into()); }
                return self.regress(&keep, m, nocons, t);
            }
        };
        let beta: Vec<f64> = (0..k).map(|a| (0..k).map(|b| inv[a][b] * xty[b]).sum()).collect();
        let ybar = rows.iter().map(|&r| cols[0][r]).sum::<f64>() / n as f64;
        let mut rss = 0.0;
        let mut tss = 0.0;
        for &r in &rows {
            let x = xrow(r);
            let yh: f64 = (0..k).map(|a| x[a] * beta[a]).sum();
            rss += (cols[0][r] - yh).powi(2);
            tss += if nocons { cols[0][r].powi(2) } else { (cols[0][r] - ybar).powi(2) };
        }
        let df_m = if nocons { k } else { k - 1 } as f64;
        let df_r = (n - k) as f64;
        let mss = tss - rss;
        let s2 = rss / df_r;
        let f = (mss / df_m) / s2;
        let r2 = mss / tss;
        let ar2 = 1.0 - (1.0 - r2) * (n as f64 - if nocons { 0.0 } else { 1.0 }) / df_r;
        t(String::new());
        // Right-hand header block starts at column 50 (sub_1007df2c0); counts width 10.
        let hdr = |l: String, k: &str, v: String| { let pad = 50usize.saturating_sub(l.chars().count()); format!("{l}{}{:<16}= {:>10}", " ".repeat(pad), k, v) };
        t(hdr(format!("{:>12} │ {:>10} {:>6} {:>11}", "Source", "SS", "df", "MS"), "Number of obs", n.to_string()));
        t(hdr(format!("{}┼{}", rule(13), rule(33)), &format!("F({df_m}, {df_r})"), format!("{:.2}", f)));
        t(hdr(format!("{:>12} │ {:>10} {:>6} {:>11}", "Model", fw(mss, 10), df_m, fw(mss / df_m, 11)), "Prob > F", format!("{:.4}", f_upper(f, df_m, df_r))));
        t(hdr(format!("{:>12} │ {:>10} {:>6} {:>11}", "Residual", fw(rss, 10), df_r, fw(s2, 11)), "R-squared", format!("{:.4}", r2)));
        t(hdr(format!("{}┼{}", rule(13), rule(33)), "Adj R-squared", format!("{:.4}", ar2)));
        t(hdr(format!("{:>12} │ {:>10} {:>6} {:>11}", "Total", fw(tss, 10), df_m + df_r, fw(tss / (df_m + df_r), 11)), "Root MSE", format!("{:.4}", s2.sqrt())));
        t(String::new());
        let tc = inv_t2(0.05, df_r);
        t(rule(78));
        t(format!("{:>12} │ Coefficient  Std. err.      t    P>|t|     [95% conf. interval]", short(&self.ds.vars[vl[0]].name, 12)));
        t(format!("{}┼{}", rule(13), rule(64)));
        for a in 0..k {
            let name = if a < vl.len() - 1 { self.ds.vars[vl[a + 1]].name.clone() } else { "_cons".into() };
            let se = (s2 * inv[a][a]).sqrt();
            let tv = beta[a] / se;
            t(format!("{:>12} │ {} {} {:>8.2} {:>8.3} {} {}", short(&name, 12), fw(beta[a], 10), fw(se, 10), tv, t_p2(tv, df_r), fw(beta[a] - tc * se, 11), fw(beta[a] + tc * se, 11)));
        }
        t(rule(78));
        Ok(())
    }

    fn logit(&self, vl: &[usize], m: &[bool], nocons: bool, odds: bool, t: &mut impl FnMut(String)) -> Result<(), String> {
        let cols: Vec<&Vec<f64>> = vl.iter().map(|&i| self.ds.vars[i].nums().ok_or(format!("{}: string variables not allowed", self.ds.vars[i].name))).collect::<Result<_, _>>()?;
        let rows: Vec<usize> = (0..self.ds.nobs()).filter(|&r| m[r] && cols.iter().all(|c| !c[r].is_nan())).collect();
        let k = vl.len() - 1 + usize::from(!nocons);
        if rows.len() <= k { return Err("insufficient observations".into()); }
        if rows.iter().any(|&r| cols[0][r] != 0.0 && cols[0][r] != 1.0) { return Err("outcome does not vary between 0 and 1".into()); }
        let ones = rows.iter().filter(|&&r| cols[0][r] == 1.0).count();
        if ones == 0 || ones == rows.len() { return Err("outcome does not vary".into()); }
        let xrow = |r: usize| -> Vec<f64> { let mut x: Vec<f64> = cols[1..].iter().map(|c| c[r]).collect(); if !nocons { x.push(1.0); } x };
        let loglik = |b: &[f64]| -> f64 { rows.iter().map(|&r| { let z = xrow(r).iter().zip(b).map(|(x, b)| x * b).sum::<f64>().clamp(-35.0, 35.0); cols[0][r] * z - (1.0 + z.exp()).ln() }).sum() };
        let mut beta = vec![0.0; k];
        let mut converged = false;
        for _ in 0..16_000 {
            let mut info = vec![vec![0.0; k]; k];
            let mut score = vec![0.0; k];
            for &r in &rows {
                let x = xrow(r);
                let z = x.iter().zip(&beta).map(|(x, b)| x * b).sum::<f64>().clamp(-35.0, 35.0);
                let p = 1.0 / (1.0 + (-z).exp());
                let w = (p * (1.0 - p)).max(1e-12);
                for a in 0..k { score[a] += x[a] * (cols[0][r] - p); for b in 0..k { info[a][b] += x[a] * w * x[b]; } }
            }
            let inv = invert(&info).ok_or("covariance matrix is singular")?;
            let step: Vec<f64> = (0..k).map(|a| (0..k).map(|b| inv[a][b] * score[b]).sum()).collect();
            let old = loglik(&beta);
            let mut scale = 1.0;
            while scale > 1e-7 {
                let trial: Vec<f64> = beta.iter().zip(&step).map(|(b, d)| b + scale * d).collect();
                if loglik(&trial) >= old { beta = trial; break; }
                scale *= 0.5;
            }
            if step.iter().map(|d| (scale * d).abs()).fold(0.0, f64::max) < 1e-6 { converged = true; break; }
        }
        let ll = loglik(&beta);
        let mean = ones as f64 / rows.len() as f64;
        let ll0 = rows.iter().map(|&r| if cols[0][r] == 1.0 { mean.ln() } else { (1.0 - mean).ln() }).sum::<f64>();
        let lr = 2.0 * (ll - ll0);
        let df = (k - usize::from(!nocons)) as f64;
        let mut info = vec![vec![0.0; k]; k];
        for &r in &rows { let x = xrow(r); let z = x.iter().zip(&beta).map(|(x, b)| x * b).sum::<f64>().clamp(-35.0, 35.0); let p = 1.0 / (1.0 + (-z).exp()); let w = (p * (1.0 - p)).max(1e-12); for a in 0..k { for b in 0..k { info[a][b] += x[a] * w * x[b]; } } }
        let cov = invert(&info).ok_or("covariance matrix is singular")?;
        t(String::new());
        t(format!("Logistic regression{:>38}Number of obs   = {:>10}", "", rows.len()));
        t(format!("{:>57}LR chi2({})      = {:>10.2}", "", df, lr));
        t(format!("{:>57}Prob > chi2     = {:>10.4}", "", chi2_upper(lr, df)));
        t(format!("Log likelihood = {:>12.5}{:>29}Pseudo R2       = {:>10.4}", ll, "", 1.0 - ll / ll0));
        if !converged { t("note: convergence not achieved".into()); }
        t(String::new());
        t(rule(78));
        t(format!("{:>12} │ {:<11} Std. err.      z    P>|z|     [95% conf. interval]", short(&self.ds.vars[vl[0]].name, 12), if odds { "Odds ratio" } else { "Coefficient" }));
        t(format!("{}┼{}", rule(13), rule(64)));
        for a in 0..k {
            let name = if a < vl.len() - 1 { self.ds.vars[vl[a + 1]].name.clone() } else { "_cons".into() };
            let se = cov[a][a].sqrt();
            let z = beta[a] / se;
            let (est, elo, ehi) = if odds { (beta[a].exp(), (beta[a] - 1.95996398454 * se).exp(), (beta[a] + 1.95996398454 * se).exp()) } else { (beta[a], beta[a] - 1.95996398454 * se, beta[a] + 1.95996398454 * se) };
            t(format!("{:>12} │ {} {} {:>8.2} {:>8.3} {} {}", short(&name, 12), fw(est, 10), fw(se, 10), z, chi2_upper(z * z, 1.0), fw(elo, 11), fw(ehi, 11)));
        }
        t(rule(78));
        Ok(())
    }

    fn ttest(&self, p: &Parsed, t: &mut impl FnMut(String)) -> Result<(), String> {
        let m = self.sample(p)?;
        let get = |i: usize, f: &dyn Fn(usize) -> bool| -> Result<Vec<f64>, String> {
            let x = self.ds.vars[i].nums().ok_or("string variable not allowed")?;
            Ok((0..self.ds.nobs()).filter(|&r| m[r] && f(r) && !x[r].is_nan()).map(|r| x[r]).collect())
        };
        let ms = |x: &[f64]| { let n = x.len() as f64; let mu = x.iter().sum::<f64>() / n; (n, mu, (x.iter().map(|v| (v - mu).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()) };
        let row = |t: &mut dyn FnMut(String), name: &str, x: &[f64]| {
            let (n, mu, sd) = ms(x);
            let se = sd / n.sqrt();
            let tc = inv_t2(0.05, n - 1.0);
            t(format!("{:>9} │ {:>8} {} {} {} {} {}", short(name, 9), n, fw(mu, 10), fw(se, 10), fw(sd, 10), fw(mu - tc * se, 11), fw(mu + tc * se, 10)));
        };
        let head = |t: &mut dyn FnMut(String), title: &str| {
            t(String::new());
            t(title.to_string());
            t(rule(78));
            t(format!("{:>9} │ {:>8} {:>10} {:>10} {:>10}   [95% conf. interval]", "Variable", "Obs", "Mean", "Std. err.", "Std. dev."));
            t(format!("{}┼{}", rule(10), rule(67)));
        };
        if let Some(g) = opt(&p.opts, "by", 2) {
            let i = self.ds.find(p.args.first().ok_or("varname required")?).ok_or("variable not found")?;
            let gi = self.ds.find(g.trim()).ok_or(format!("variable {g} not found"))?;
            let gv = &self.ds.vars[gi];
            let mut lv: Vec<String> = (0..self.ds.nobs()).filter(|&r| m[r]).map(|r| gv.cell(r)).filter(|s| s != "." && !s.is_empty()).collect();
            lv.sort_by(|a, b| a.parse::<f64>().ok().partial_cmp(&b.parse::<f64>().ok()).unwrap().then(a.cmp(b)));
            lv.dedup();
            if lv.len() != 2 { return Err("more than 2 groups found, only 2 allowed".into()); }
            let a = get(i, &|r| gv.cell(r) == lv[0])?;
            let b = get(i, &|r| gv.cell(r) == lv[1])?;
            let welch = opt(&p.opts, "welch", 1).is_some() || p.opts.split(|c: char| !c.is_alphanumeric()).any(|w| w == "welch" || w == "w");
            let uneq = welch || p.opts.split(|c: char| !c.is_alphanumeric()).any(|w| w.len() >= 3 && "unequal".starts_with(w));
            head(t, if uneq { "Two-sample t test with unequal variances" } else { "Two-sample t test with equal variances" });
            row(t, &lv[0], &a);
            row(t, &lv[1], &b);
            let (n1, m1, s1) = ms(&a);
            let (n2, m2, s2) = ms(&b);
            let (se, df) = if uneq {
                let v = s1 * s1 / n1 + s2 * s2 / n2;
                let (a1, a2) = ((s1 * s1 / n1).powi(2), (s2 * s2 / n2).powi(2));
                let df = if welch { -2.0 + v * v / (a1 / (n1 + 1.0) + a2 / (n2 + 1.0)) } else { v * v / (a1 / (n1 - 1.0) + a2 / (n2 - 1.0)) };
                (v.sqrt(), df)
            } else {
                let sp = (((n1 - 1.0) * s1 * s1 + (n2 - 1.0) * s2 * s2) / (n1 + n2 - 2.0)).sqrt();
                (sp * (1.0 / n1 + 1.0 / n2).sqrt(), n1 + n2 - 2.0)
            };
            let d = m1 - m2;
            let tv = d / se;
            let tc = inv_t2(0.05, df);
            t(format!("{}┼{}", rule(10), rule(67)));
            t(format!("{:>9} │ {:>8} {} {} {:>10} {} {}", "diff", "", fw(d, 10), fw(se, 10), "", fw(d - tc * se, 11), fw(d + tc * se, 10)));
            t(rule(78));
            t(format!("    diff = mean({}) - mean({})                          t = {:>8.4}", lv[0], lv[1], tv));
            let dft = if welch { "Welch's degrees of freedom = " } else if uneq { "Satterthwaite's degrees of freedom = " } else { "Degrees of freedom = " };
            let col = if welch { 41 } else if uneq { 33 } else { 49 };
            t(format!("{:<col$}{}{:>8}", "H0: diff = 0", dft, g8(df), col = col));
            self.tails(t, tv, df, "diff");
        } else {
            let (v, val) = p.rest.split_once("==").ok_or("syntax: ttest var == # or ttest var, by(group)")?;
            let i = self.ds.find(v.trim()).ok_or(format!("variable {} not found", v.trim()))?;
            let x = get(i, &|_| true)?;
            let mu0: f64 = val.trim().parse().map_err(|_| "number expected after ==")?;
            head(t, "One-sample t test");
            row(t, &self.ds.vars[i].name, &x);
            t(rule(78));
            let (n, mu, sd) = ms(&x);
            let tv = (mu - mu0) / (sd / n.sqrt());
            t(format!("    mean = mean({})                                    t = {:>8.4}", self.ds.vars[i].name, tv));
            t(format!("H0: mean = {}                                 Degrees of freedom = {:>8}", fmt_g(mu0), n - 1.0));
            self.tails(t, tv, n - 1.0, "mean");
        }
        Ok(())
    }

    fn tails(&self, t: &mut dyn FnMut(String), tv: f64, df: f64, w: &str) {
        let p2 = t_p2(tv, df);
        let lower = if tv < 0.0 { p2 / 2.0 } else { 1.0 - p2 / 2.0 };
        t(String::new());
        t(format!("   Ha: {w} < 0               Ha: {w} != 0                Ha: {w} > 0"));
        t(format!(" Pr(T < t) = {:.4}         Pr(|T| > |t|) = {:.4}          Pr(T > t) = {:.4}", lower, p2, 1.0 - lower));
    }

    fn egen(&self, rhs: &str, opts: &str, m: &[bool]) -> Result<Vec<Value>, String> {
        let (f, rest) = rhs.split_once('(').ok_or("egen: function() expected")?;
        let arg = rest.trim_end().strip_suffix(')').ok_or("missing )")?;
        let n = self.ds.nobs();
        let vars = |text: &str| self.ds.varlist(&text.replace(',', " ").split_whitespace().map(String::from).collect::<Vec<_>>());
        let mut by: Vec<usize> = vec![];
        let mut p = 50.0;
        for (name, a) in crate::rcmd::options(opts)? {
            let a = a.ok_or_else(|| format!("option {name} needs a value"))?;
            match name.as_str() { "by" => by = vars(&a)?, "p" => p = a.parse().map_err(|_| "p() needs a number")?, _ => return Err(format!("option {name} not allowed")) }
        }
        let key = |r: usize, ix: &[usize]| ix.iter().map(|&i| self.ds.vars[i].cell(r)).collect::<Vec<_>>().join("\u{1f}");
        let mut out = vec![Value::Num(f64::NAN); n];
        let f = f.trim();
        // across variables, one row at a time
        if let Some(row) = f.strip_prefix("row") {
            let ix = vars(arg)?;
            for r in (0..n).filter(|&r| m[r]) {
                let x: Vec<f64> = ix.iter().map(|&i| self.ds.vars[i].value(r).num()).filter(|x| !x.is_nan()).collect();
                let k = x.len() as f64;
                out[r] = Value::Num(match row {
                    "mean" => x.iter().sum::<f64>() / k, "total" => x.iter().sum(), "miss" => ix.len() as f64 - k, "nonmiss" => k,
                    "min" => x.iter().copied().fold(f64::NAN, f64::min), "max" => x.iter().copied().fold(f64::NAN, f64::max),
                    _ => return Err(format!("unknown egen function {f}()")),
                });
            }
            return Ok(out);
        }
        if f == "group" || f == "tag" {
            let ix = vars(arg)?;
            let known = |r: &usize| m[*r] && ix.iter().all(|&i| match self.ds.vars[i].value(*r) { Value::Num(x) => !x.is_nan(), Value::Str(s) => !s.is_empty() });
            let mut order: Vec<usize> = (0..n).filter(known).collect();
            order.sort_by(|&a, &b| ix.iter().map(|&i| match (self.ds.vars[i].value(a), self.ds.vars[i].value(b)) { (Value::Num(x), Value::Num(y)) => x.total_cmp(&y), (Value::Str(x), Value::Str(y)) => x.cmp(&y), _ => std::cmp::Ordering::Equal }).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
            if f == "tag" { for r in 0..n { if m[r] { out[r] = Value::Num(0.0); } } }
            let (mut last, mut k) = (None, 0.0);
            for r in order { let now = Some(key(r, &ix)); let new = now != last; if new { k += 1.0; last = now; } out[r] = Value::Num(if f == "tag" { f64::from(new) } else { k }); if f == "tag" && !new { out[r] = Value::Num(0.0); } }
            return Ok(out);
        }
        let e = expr::prepare(expr::parse(&self.resolve(arg), &self.ds)?, &self.ds, Some(m))?;
        let mut groups: std::collections::HashMap<(usize, String), Vec<usize>> = Default::default();
        for r in (0..n).filter(|&r| m[r]) { groups.entry((self.ds.by.as_ref().map_or(0, |g| g[r].0), key(r, &by))).or_default().push(r); }
        for rows in groups.values() {
            let mut xs = rows.iter().map(|&r| expr::eval(&e, &self.ds, r)).collect::<Result<Vec<_>, _>>()?;
            if f == "count" { let k = xs.iter().filter(|v| !matches!(v, Value::Num(x) if x.is_nan())).count() as f64; for &r in rows { out[r] = Value::Num(k); } continue; }
            if xs.iter().any(|v| matches!(v, Value::Str(_))) { return Err("type mismatch".into()); }
            if f == "rank" {
                for (k, &r) in rows.iter().enumerate() { let x = xs[k].num(); if x.is_nan() { continue; } let (below, same) = xs.iter().fold((0.0, 0.0), |(b, s), v| (b + f64::from(v.num() < x), s + f64::from(v.num() == x))); out[r] = Value::Num(below + (same + 1.0) / 2.0); }
                continue;
            }
            let mut xs: Vec<f64> = xs.drain(..).map(|v| v.num()).filter(|x| !x.is_nan()).collect();
            let k = xs.len() as f64;
            let mean = xs.iter().sum::<f64>() / k;
            xs.sort_by(f64::total_cmp);
            let q = |p: f64| if xs.is_empty() { f64::NAN } else { percentile(&xs, p) };
            let v = match f {
                "mean" => mean,
                "total" | "sum" => xs.iter().sum(),
                "sd" => (xs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (k - 1.0)).sqrt(),
                "min" => *xs.first().unwrap_or(&f64::NAN),
                "max" => *xs.last().unwrap_or(&f64::NAN),
                "median" => q(50.0), "iqr" => q(75.0) - q(25.0), "pctile" => q(p),
                o => return Err(format!("unknown egen function {o}()")),
            };
            for &r in rows { out[r] = Value::Num(if v.is_finite() { v } else { f64::NAN }); }
        }
        Ok(out)
    }
}

pub fn short(s: &str, w: usize) -> String {
    if s.chars().count() <= w { s.to_string() } else { let mut t: String = s.chars().take(w.saturating_sub(1)).collect(); t.push('~'); t }
}

fn corr(a: &[f64], b: &[f64], rows: &[usize]) -> f64 {
    let n = rows.len() as f64;
    let (ma, mb) = (rows.iter().map(|&r| a[r]).sum::<f64>() / n, rows.iter().map(|&r| b[r]).sum::<f64>() / n);
    let (mut sab, mut saa, mut sbb) = (0.0, 0.0, 0.0);
    for &r in rows { sab += (a[r] - ma) * (b[r] - mb); saa += (a[r] - ma).powi(2); sbb += (b[r] - mb).powi(2); }
    sab / (saa * sbb).sqrt()
}

pub fn ols_line(pts: &[[f64; 2]]) -> Option<(f64, f64)> {
    let n = pts.len() as f64;
    if n < 2.0 { return None; }
    let (mx, my) = (pts.iter().map(|p| p[0]).sum::<f64>() / n, pts.iter().map(|p| p[1]).sum::<f64>() / n);
    let sxy: f64 = pts.iter().map(|p| (p[0] - mx) * (p[1] - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p[0] - mx).powi(2)).sum();
    if sxx == 0.0 { return None; }
    let b = sxy / sxx;
    Some((my - b * mx, b))
}

pub const HELP: &str = "Commands (abbreviations work, e.g. su, tab, reg). Most take if, in and by group: in front.
Data
  sysuse [lowbwt|infert|auto|iris]  load an example · sysuse dir lists them
  use \"file\"                open .dta .csv .xlsx .sav .rds and more (no file name: choose one)
  save \"file\" [, replace]   the file type follows the ending
  frame list · frame change name · frame copy from to · frame rename old new · frame drop name
  describe · list · count · codebook · misstable summarize · browse
  generate new = exp · replace var = exp · egen new = mean(x) [, by(g)] · recode · xtile
  drop/keep varlist · drop/keep if exp · rename old new · order · sort · gsort -var
  label variable x \"text\" · label define name 0 \"No\" 1 \"Yes\" · label values x name
  encode · decode · destring · tostring · duplicates report|tag|drop
  merge 1:1|m:1|1:m key using \"file\" · append using \"file\"
  reshape long|wide · collapse (mean) x, by(g) · contract · expand
Tables and tests
  summarize [varlist] [, detail] · tabstat x, by(g) statistics(n mean sd p50) · ci means x
  tabulate a [b] [, chi2 exact row column] · correlate · pwcorr, sig · spearman · cc · cs
  ttest x == # · ttest x, by(g) [unequal] · prtest · sdtest · oneway y g · ranksum · signrank · kwallis · swilk
Models (i.x = categories, a##b = with interaction, c.x = number)
  regress y x1 i.x2 [, robust vce(cluster id)] · logit · logistic · probit · poisson [, irr exposure(t)]
  after a model: predict new · test · lincom · margins g · margins, dydx(*) · estat ic|vif|gof|roc
  stset time, failure(died) · sts list|test g · stcox x1 i.x2
Graphs and publishing
  histogram x [, normal by(g)] · scatter y x [, group(g) lfit] · line y x · twoway (scatter y x) (lfit y x)
  graph box|bar y, over(g) · qnorm x · sts graph, by(g) ci · coefplot (after a model)
  graph export \"file.png\"   also .pdf .tif .jpg
  table1 age i.race smoke, by(g) [export(\"file.docx\")] · etable [, export(\"file.docx\")] · estimates store name
  report using \"file.html\"  all results so far as a document, also .docx
Programming
  local a 1 · global b 2 · scalar s = r(mean) · display exp · do \"file.do\"
  foreach v of varlist a b { ... } · forvalues i = 1/10 { ... } · while · if / else
  program define name ... end · syntax · args · return · capture · quietly · preserve · restore
  mata: exp · mata ... end    matrix language · matrix A = (1, 2 \\ 3, 4) · matrix list A
  r <code>                  your own R code; pelican_data is the active dataset
Expressions: + - * / ^  == != < > <= >=  & | !  x[_n-1]  _n _N  ln() exp() sqrt() round() cond() sum()
  inrange() inlist() missing() min() max() substr() subinstr() normal() invnormal() runiform() rnormal()";

fn g8(x: f64) -> String { if (x - x.round()).abs() < 1e-9 { format!("{}", x.round()) } else { let s = format!("{:.4}", x); s.trim_end_matches('0').to_string() } }

#[cfg(test)]
mod tests {
    use super::*;

    fn run(it: &mut Interp, line: &str) -> String {
        let o = it.run(line);
        for (k, l) in &o.lines { assert!(*k != Kind::Err, "{line}: {l}"); }
        o.lines.iter().skip(1).map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n")
    }

    /// Needs the private R: edits, names, labels and text codes survive the trips to R and back.
    #[test]
    #[ignore]
    fn edits_reach_r() {
        let mut it = Interp::new();
        run(&mut it, "sysuse");
        run(&mut it, "replace age = 99 in 1");
        run(&mut it, "summarize age");
        assert!(it.ds.changed, "a command does not hide unsaved changes");
        run(&mut it, "frame copy lowbwt two");
        run(&mut it, "frame change two");
        assert_eq!(it.ds.vars[it.ds.find("age").unwrap()].value(0).num(), 99.0, "the copy has the edit");
        let info = it.r_with_data().unwrap().varinfo().unwrap();
        assert_eq!(info.iter().find(|v| v.0 == "smoke").unwrap().2, 2, "value labels kept after an edit");
        // names with capitals, dots and spaces; text codes with leading zeros; line breaks in text
        let f = std::env::temp_dir().join(format!("pelican-names-{}.rds", std::process::id()));
        it.r_session().unwrap().eval(&format!("saveRDS(data.frame(Age = c(20, 1/3), `my var` = 1:2, code = c('007', 'a\\nb'), day = as.Date('2024-01-02') + 0:1, check.names = FALSE), '{}')", f.display())).unwrap();
        run(&mut it, &format!("use \"{}\"", f.display()));
        assert_eq!(it.ds.vars.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Age", "my_var", "code", "day"]);
        assert_eq!(it.ds.vars[0].value(1).num(), 1.0 / 3.0, "all digits kept");
        assert_eq!(it.ds.vars[2].cell(1), "a\nb");
        assert!(run(&mut it, "summarize Age").contains(" 2 "));
        run(&mut it, "generate z = Age * 2");
        run(&mut it, "summarize z");
        let r = it.r_with_data().unwrap();
        assert_eq!(r.eval("cat(pelican_data$code[1], class(pelican_data$day))").unwrap(), "007 Date\n");
        let _ = std::fs::remove_file(&f);
        // the user's R code sees the data and can change it; R can be interrupted and goes on
        assert_eq!(it.r_code("nrow(pelican_data)").unwrap().unwrap()[0].1, "[1] 2");
        it.r_code("pelican_data$w <- 5; warning('look')").unwrap().map(|l| assert!(l[0].1.contains("look"))).unwrap();
        assert!(it.ds.find("w").is_some() && it.ds.changed);
        let pid = it.r_pid().unwrap();
        let stop = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(300)); crate::rbridge::interrupt(pid); });
        let t = std::time::Instant::now();
        assert!(it.r_code("Sys.sleep(20)").unwrap().unwrap_err().contains("stopped"));
        assert!(t.elapsed().as_secs() < 5);
        stop.join().unwrap();
        assert_eq!(it.r_code("nrow(pelican_data)").unwrap().unwrap()[0].1, "[1] 2", "R and its data are still there");
    }

    #[test]
    fn binary_logit_and_logistic_produce_estimation_tables() {
        // the synthetic car data, so the test needs no R
        let mut interp = Interp::without_r();
        interp.ds = example_cars();
        let logit = interp.run("logit foreign weight");
        assert!(logit.lines.iter().any(|(_, s)| s.contains("Logistic regression")));
        assert!(logit.lines.iter().any(|(_, s)| s.contains("Pseudo R2")));
        assert!(logit.lines.iter().any(|(_, s)| s.contains("Coefficient")));
        let logistic = interp.run("logistic foreign weight");
        assert!(logistic.lines.iter().any(|(_, s)| s.contains("Odds ratio")));
        assert!(!logistic.lines.iter().any(|(k, _)| *k == Kind::Err));
        // what the built-in maths cannot do is refused, never ignored
        assert!(interp.run("regress price weight, robust").lines.iter().any(|(_, s)| s.contains("option robust needs R")));
        assert!(interp.run("summarize price [fweight=rep]").lines.iter().any(|(k, _)| *k == Kind::Err));
    }

    #[test]
    fn built_in_data_commands() {
        let mut it = Interp::without_r();
        run(&mut it, "set obs 4\nset seed 7\ngenerate x = 5 - _n\nrename x y\nsort y\ngenerate byte z = y > 2\nlabel variable y \"Why\"\nlabel data \"mine\"");
        assert_eq!((it.ds.vars[1].nums().unwrap().as_slice(), it.ds.vars[1].label.as_str(), it.ds.label.as_str()), (&[1., 2., 3., 4.][..], "Why", "mine"));
        assert!(run(&mut it, "count if z == 1").contains('2'));
        run(&mut it, "gsort -y\nreplace y = 9 if z\ndrop z\nkeep in 1/3");
        assert_eq!(it.ds.vars[1].nums().unwrap().as_slice(), [9., 9., 2.]);
        assert!(run(&mut it, "list y\ndescribe").contains("Why"));
        assert!(it.run("generate w = 1 [fweight=y]").lines.iter().any(|l| l.0 == Kind::Err));
        let f = std::env::temp_dir().join(format!("pelican-save-{}.csv", std::process::id()));
        run(&mut it, &format!("save \"{}\", replace\nclear\nuse \"{0}\"", f.display()));
        assert_eq!((it.ds.nobs(), it.ds.vars.len()), (3, 2));
        let _ = std::fs::remove_file(&f);
    }

    /// Needs the private R (Settings → Runtime): plain summarize goes through R.
    #[test]
    #[ignore]
    fn summarize_uses_r() {
        let mut it = Interp::new();
        it.run("sysuse");
        let o = it.run("summarize bwt");
        assert!(it.r.is_some(), "private R started for summarize");
        assert!(it.ds.label.contains("Low birth weight") && it.ds.vars.iter().any(|v| v.name == "smoke" && v.label == "Smoked during pregnancy"), "sysuse loads the labelled study");
        // M1 with two real studies: both stay in memory, the newest is active
        it.run("sysuse infert");
        assert_eq!((it.ds.nobs(), it.frames.active.as_str()), (248, "infert"));
        let names: Vec<&str> = it.frames.list(&it.ds).iter().map(|x| x.0).collect();
        assert_eq!(names, vec!["lowbwt", "infert"]);
        assert!(it.run("sysuse nothere").lines.iter().any(|(_, l)| l.contains("examples: lowbwt, infert, auto, iris")));
        assert!(it.run("sysuse dir").lines.iter().any(|(_, l)| l.contains("iris.dta")));
        it.run("sysuse auto");
        assert_eq!((it.ds.nobs(), it.frames.active.as_str()), (32, "auto"));
        it.run("sysuse iris");
        assert_eq!((it.ds.nobs(), it.frames.active.as_str()), (150, "iris"));        assert!(o.lines.iter().any(|(_, l)| l.contains("2944.587") && l.contains("729.2143")), "{:?}", o.lines.iter().map(|x| &x.1).collect::<Vec<_>>());
    }
}

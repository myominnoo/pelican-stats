//! Do-files and programs (phase G): macros, loops, `program define`, `syntax`, `capture`, `by:`,
//! `preserve`, stored results and `.ado` files. Our own reading of the public language; one command
//! at a time goes on to `Interp::exec` (built-in) or R.
use crate::commands::{Interp, Kind, Out, parse_line};
use crate::expr::{self, Value};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub type Results = HashMap<String, Value>;

#[derive(Default, Clone)]
pub struct Ado {
    pub r: Results,
    pub e: Results,
    globals: HashMap<String, String>,
    /// One set of local macros per running program or do-file; the first is the command box.
    locals: Vec<HashMap<String, String>>,
    scalars: Results,
    programs: HashMap<String, Arc<Vec<String>>>,
    /// `return` values of the running programs.
    returns: Vec<Results>,
    temps: Vec<Vec<String>>,
    preserved: Vec<(usize, crate::data::Dataset)>,
    counter: usize,
    rc: i32,
    /// Set by the Stop button.
    pub stop: Arc<AtomicBool>,
}

#[derive(PartialEq, Debug)]
pub enum Flow { Next, Continue, Break, Exit }

const MAX_DEPTH: usize = 64;
/// Commands that replace or rearrange the dataset: once for each group makes no sense.
const NOT_BY: [&str; 24] = ["merge", "append", "reshape", "collapse", "contract", "expand", "recode", "encode", "decode", "destring", "tostring", "duplicates",
    "order", "xtile", "label", "stset", "sort", "gsort", "use", "sysuse", "save", "frame", "clear", "report"];

/// Physical lines to commands: joins `///`, removes comments. Text in quotes is left alone.
pub fn logical_lines(text: &str) -> Vec<String> {
    let (mut out, mut line) = (vec![], String::new());
    let c: Vec<char> = text.replace("\r\n", "\n").chars().collect();
    let (mut i, mut quoted) = (0, false);
    let at = |i: usize, s: &str| s.chars().enumerate().all(|(k, ch)| c.get(i + k) == Some(&ch));
    let space_before = |i: usize| i == 0 || c[i - 1].is_whitespace();
    while i < c.len() {
        if c[i] == '\n' { quoted = false; out.push(std::mem::take(&mut line)); i += 1; }
        else if !quoted && at(i, "/*") { while i < c.len() && !at(i, "*/") { i += 1; } i += 2; }
        else if !quoted && at(i, "///") && space_before(i) { while i < c.len() && c[i] != '\n' { i += 1; } i += 1; line.push(' '); }
        else if !quoted && at(i, "//") && space_before(i) { while i < c.len() && c[i] != '\n' { i += 1; } }
        else { if c[i] == '"' { quoted = !quoted; } line.push(c[i]); i += 1; }
    }
    out.push(line);
    // `} else {` counts as two lines: the end of one block and the start of the next
    out.into_iter().map(|l| l.trim().to_string()).filter(|l| !l.is_empty() && !l.starts_with('*'))
        .flat_map(|l| match l.strip_prefix('}') { Some(rest) if !rest.trim().is_empty() => vec!["}".to_string(), rest.trim().to_string()], _ => vec![l] }).collect()
}

fn first_word(line: &str) -> (&str, &str) {
    let end = line.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(line.len());
    (&line[..end], line[end..].trim_start())
}
fn is(word: &str, full: &str, min: usize) -> bool { word.len() >= min && full.starts_with(word) }
fn program_start(line: &str) -> Option<&str> {
    let (w, rest) = first_word(line);
    if !is(w, "program", 2) { return None; }
    let (d, name) = first_word(rest);
    if ["drop", "dir", "list"].contains(&d) { return None; }
    let name = if is(d, "define", 1) && !name.is_empty() && !name.starts_with(',') { name } else { rest };
    Some(first_word(name).0)
}
/// The line after the block that opens at `start` (a line ending in `{`), and the block's lines.
fn block(lines: &[String], start: usize) -> Result<(&[String], usize), String> {
    let mut depth = 0i32;
    for (k, l) in lines.iter().enumerate().skip(start) {
        if l.starts_with('}') { depth -= 1; if depth == 0 { return Ok((&lines[start + 1..k], k + 1)); } }
        if l.ends_with('{') { depth += 1; }
    }
    Err("missing }".into())
}
/// Lines up to `end`, for program and mata.
fn until_end(lines: &[String], start: usize) -> Result<(&[String], usize), String> {
    let mut depth = 0;
    for (k, l) in lines.iter().enumerate().skip(start) {
        if l == "end" { if depth == 0 { return Ok((&lines[start..k], k + 1)); } depth -= 1; }
        else if program_start(l).is_some() || l == "mata" || l == "mata:" { depth += 1; }
    }
    Err("end missing".into())
}
fn code_of(message: &str) -> i32 {
    for (part, code) in [("not found", 111), ("already defined", 110), ("no variables defined", 111), ("no observations", 2000), ("insufficient observations", 2001), ("type mismatch", 109), ("string variable", 109), ("unrecognized", 199), ("assertion is false", 9), ("could not be opened", 601), ("already exists", 602)] {
        if message.contains(part) { return code; }
    }
    198
}
fn number(x: f64) -> String { if x.is_nan() { ".".into() } else { format!("{x}") } }
fn number_list(text: &str) -> Result<Vec<f64>, String> {
    let mut out: Vec<f64> = vec![];
    for t in text.replace(',', " ").split_whitespace() {
        let n = |s: &str| s.parse::<f64>().map_err(|_| format!("invalid numlist: {t}"));
        let range = if let Some((a, b)) = t.split_once('/') { Some((n(a)?, 1.0, n(b)?)) }
            else if let Some((a, rest)) = t.split_once('(') { let (step, b) = rest.split_once(')').ok_or("invalid numlist")?; Some((n(a)?, n(step)?, n(b)?)) } else { None };
        match range {
            Some((a, step, b)) => {
                if step == 0.0 { return Err("invalid numlist".into()); }
                let count = ((b - a) / step + 1e-9).floor();
                if count > 1e6 { return Err("numlist too long".into()); }
                for k in 0..=count.max(-1.0) as i64 { out.push(a + k as f64 * step); }
            }
            None => out.push(n(t)?),
        }
    }
    Ok(out)
}

impl Ado {
    /// The numbers kept with `scalar name = ...`.
    #[cfg(test)]
    pub fn scalars(&self) -> std::collections::BTreeMap<String, f64> { self.scalars.iter().map(|(k, v)| (k.clone(), v.num())).collect() }
}

impl Interp {
    /// Run what was typed: one command, or several lines as a do-file. Prints each command first.
    pub fn run(&mut self, text: &str) -> Out {
        self.ado.stop.store(false, Ordering::Relaxed);
        if self.ado.locals.is_empty() { self.ado.locals.push(HashMap::new()); }
        let mut o = Out::default();
        let lines = logical_lines(text);
        if lines.is_empty() { o.lines.push((Kind::Cmd, format!(". {}", text.trim()))); return o; }
        if let Err(e) = self.lines(&lines, &mut o, true) { o.lines.push((Kind::Err, e)); }
        // an error can leave programs half way: back to the command box
        self.ado.locals.truncate(1);
        self.ado.returns.clear();
        while self.ado.temps.pop().is_some() {}
        self.by_mask = None;
        self.ds.by = None;
        self.session.extend(crate::report::Entry::new(&o));
        o
    }

    fn lines(&mut self, lines: &[String], o: &mut Out, echo: bool) -> Result<Flow, String> {
        let mut i = 0;
        let mut taken = false; // did the last `if` run? (for else)
        while i < lines.len() {
            if self.ado.stop.load(Ordering::Relaxed) { return Err("stopped".into()); }
            let line = &lines[i];
            let (word, rest) = first_word(line);
            let start = i;
            let flow;
            if let Some(name) = program_start(line) {
                let (body, next) = until_end(lines, i + 1)?;
                if echo { self.echo(o, &lines[i..next]); }
                if self.ado.programs.contains_key(name) { return Err(format!("program {name} already defined")); }
                self.ado.programs.insert(name.to_string(), Arc::new(body.to_vec()));
                (flow, i) = (Flow::Next, next);
            } else if line == "mata" || line == "mata:" {
                let (body, next) = until_end(lines, i + 1)?;
                if echo { self.echo(o, &lines[i..next]); }
                self.mata(&body.join("\n"), o)?;
                (flow, i) = (Flow::Next, next);
            } else if line.ends_with('{') && !line.starts_with("mata") {
                let (body, next) = block(lines, i)?;
                if echo { self.echo(o, &lines[i..next]); }
                let head = line[..line.len() - 1].trim();
                i = next;
                flow = self.block(word, rest.trim_end_matches('{').trim(), head, body, &mut taken, o)?;
            } else {
                if echo { self.echo(o, &lines[start..=start]); }
                i += 1;
                if word == "if" || word == "else" { flow = self.one_line_if(word, rest, &mut taken, o)?; }
                else { flow = self.command(line, o)?; }
            }
            if flow != Flow::Next { return Ok(flow); }
        }
        Ok(Flow::Next)
    }
    fn echo(&self, o: &mut Out, lines: &[String]) { for (k, l) in lines.iter().enumerate() { o.lines.push((Kind::Cmd, format!("{} {l}", if k == 0 { "." } else { ">" }))); } }

    fn block(&mut self, word: &str, rest: &str, head: &str, body: &[String], taken: &mut bool, o: &mut Out) -> Result<Flow, String> {
        let mut each = |me: &mut Self, name: &str, value: String| -> Result<Option<Flow>, String> {
            me.set_local(name, value);
            Ok(match me.lines(body, o, false)? { Flow::Break => Some(Flow::Next), Flow::Exit => Some(Flow::Exit), _ => None })
        };
        match word {
            "foreach" => {
                let rest = self.expand(rest)?;
                let (name, tail) = first_word(&rest);
                let (how, list) = first_word(tail);
                let items = if how == "in" { crate::rcmd::words(list) } else if how == "of" {
                    let (kind, list) = first_word(list);
                    match kind {
                        k if is(k, "varlist", 3) => { let t: Vec<String> = list.split_whitespace().map(String::from).collect(); self.ds.varlist(&t)?.into_iter().map(|i| self.ds.vars[i].name.clone()).collect() }
                        k if is(k, "numlist", 3) => number_list(list)?.into_iter().map(number).collect(),
                        k if is(k, "local", 3) => crate::rcmd::words(&self.local(list.trim())),
                        k if is(k, "global", 3) => crate::rcmd::words(self.ado.globals.get(list.trim()).map_or("", |s| s)),
                        _ => list.split_whitespace().map(String::from).collect(),
                    }
                } else { return Err("syntax: foreach name in list {".into()) };
                for item in items { if let Some(f) = each(self, name, item)? { return Ok(f); } }
            }
            w if is(w, "forvalues", 4) => {
                let rest = self.expand(rest)?;
                let (name, range) = rest.split_once('=').ok_or("syntax: forvalues i = 1/10 {")?;
                for x in number_list(&range.replace(' ', ""))? { if let Some(f) = each(self, name.trim(), number(x))? { return Ok(f); } }
            }
            "while" => while self.truth(rest)? {
                match self.lines(body, o, false)? { Flow::Break => break, Flow::Exit => return Ok(Flow::Exit), _ => {} }
            },
            "if" => { *taken = self.truth(rest)?; if *taken { return self.lines(body, o, false); } }
            "else" => {
                if *taken { return Ok(Flow::Next); }
                match rest.strip_prefix("if") { Some(test) => { *taken = self.truth(test)?; if *taken { return self.lines(body, o, false); } } None => { *taken = true; return self.lines(body, o, false); } }
            }
            _ => {
                // quietly { ... }, capture { ... }
                let mut quiet = false; let mut capture = false;
                for w in head.split([' ', ':']).filter(|w| !w.is_empty()) { if is(w, "quietly", 3) { quiet = true; } else if is(w, "capture", 3) { capture = true; } else if !is(w, "noisily", 3) { return Err(format!("command {w} is unrecognized")); } }
                return self.guarded(quiet || capture, capture, o, |me, o| me.lines(body, o, false));
            }
        }
        Ok(Flow::Next)
    }

    /// `if test command` and `else command` on one line.
    fn one_line_if(&mut self, word: &str, rest: &str, taken: &mut bool, o: &mut Out) -> Result<Flow, String> {
        let run = if word == "else" {
            if *taken { return Ok(Flow::Next); }
            match rest.strip_prefix("if ") { Some(r) => return self.one_line_if("if", r, taken, o), None => rest.to_string() }
        } else {
            // the test ends where a command can start: try each space until the rest of it reads
            let text = self.expand(rest)?;
            let mut found = None;
            let (mut depth, mut quoted, mut last) = (0, false, ' ');
            for (k, c) in text.char_indices() {
                match c { '"' => quoted = !quoted, '(' if !quoted => depth += 1, ')' if !quoted => depth -= 1, _ => {} }
                let next = text[k..].trim_start();
                if c == ' ' && !quoted && depth == 0 && !"=<>&|+-*/^!~ ".contains(last) && next.starts_with(|c: char| c.is_alphabetic()) { found = Some((text[..k].to_string(), next.to_string())); break; }
                last = c;
            }
            let (test, command) = found.ok_or("syntax: if test command")?;
            *taken = self.truth(&test)?;
            if !*taken { return Ok(Flow::Next); }
            command
        };
        *taken = true;
        self.command(&run, o)
    }

    /// Run with the output hidden (`quietly`), or with errors kept in `_rc` (`capture`).
    fn guarded(&mut self, quiet: bool, capture: bool, o: &mut Out, f: impl FnOnce(&mut Self, &mut Out) -> Result<Flow, String>) -> Result<Flow, String> {
        let keep = o.lines.len();
        let depth = (self.ado.locals.len(), self.ado.returns.len(), self.ado.temps.len());
        let result = f(self, o);
        if quiet { o.lines.truncate(keep); }
        if !capture { return result; }
        Ok(match result {
            Ok(flow) => { self.ado.rc = 0; flow }
            Err(e) if e == "stopped" => return Err(e),
            Err(e) => {
                self.ado.rc = code_of(&e);
                self.ado.locals.truncate(depth.0); self.ado.returns.truncate(depth.1); self.ado.temps.truncate(depth.2);
                self.by_mask = None; self.ds.by = None;
                Flow::Next
            }
        })
    }

    /// One command line.
    fn command(&mut self, raw: &str, o: &mut Out) -> Result<Flow, String> {
        // R code keeps its own ` and $
        if let Some(code) = raw.strip_prefix("r ").or_else(|| raw.strip_prefix("r:")) {
            match self.r_code(code.trim()) { Some(r) => o.lines.extend(r?), None => return Err("the r command in a do-file needs the private R (Settings → Runtime)".into()) }
            return Ok(Flow::Next);
        }
        if let Some(code) = raw.strip_prefix("mata:") { self.mata(code, o)?; return Ok(Flow::Next); }
        let line = self.expand(raw)?;
        let (word, rest) = first_word(&line);
        let after = |rest: &str| rest.trim_start_matches(':').trim_start().to_string();
        match word {
            w if is(w, "quietly", 3) => { let c = after(rest); return self.guarded(true, false, o, |me, o| me.command(&c, o)); }
            w if is(w, "capture", 3) => {
                let c = after(rest); let loud = is(first_word(&c).0, "noisily", 3);
                return self.guarded(!loud, true, o, |me, o| { let r = me.command(&c, o); if let (true, Err(e)) = (loud, &r) { o.lines.push((Kind::Text, e.clone())); } r });
            }
            w if is(w, "noisily", 3) => { let c = after(rest); return self.command(&c, o); }
            "by" | "bys" | "byso" | "bysor" | "bysort" => return self.by(word, rest, o),
            "version" => return Ok(Flow::Next),
            w if is(w, "local", 3) => self.define(rest, false)?,
            w if is(w, "global", 2) => self.define(rest, true)?,
            w if is(w, "scalar", 3) => {
                let rest = rest.strip_prefix("define ").unwrap_or(rest);
                if rest.starts_with("list") || rest.is_empty() { let mut all: Vec<_> = self.ado.scalars.iter().collect(); all.sort_by(|a, b| a.0.cmp(b.0)); for (k, v) in all { o.lines.push((Kind::Text, format!("{k:>12} = {}", text_of(v)))); } return Ok(Flow::Next); }
                if let Some(names) = rest.strip_prefix("drop ") { for n in names.split_whitespace() { self.ado.scalars.remove(n); } return Ok(Flow::Next); }
                let (name, e) = rest.split_once('=').ok_or("syntax: scalar name = expression")?;
                let v = self.value(e)?; self.ado.scalars.insert(name.trim().into(), v);
            }
            w if is(w, "matrix", 3) => self.matrix(rest, o)?,
            w if is(w, "display", 2) => self.display(rest, o)?,
            "return" | "ereturn" | "sreturn" => self.return_value(word, rest)?,
            "exit" => { let code = rest.trim(); if !code.is_empty() && code != "0" && !code.starts_with(',') { return Err(format!("exit {code}")); } return Ok(Flow::Exit); }
            "continue" => return Ok(if rest.contains("break") { Flow::Break } else { Flow::Continue }),
            "args" => for (k, name) in rest.split_whitespace().enumerate() { let v = self.local(&(k + 1).to_string()); self.set_local(name, v); },
            "syntax" => { let given = self.local("0"); self.syntax(rest, &given)?; }
            "tokenize" => self.set_arguments(&crate::rcmd::words(rest)),
            "tempvar" | "tempname" | "tempfile" => for name in rest.split_whitespace() {
                self.ado.counter += 1;
                let n = format!("__{:06}", self.ado.counter);
                if word == "tempvar" { if let Some(t) = self.ado.temps.last_mut() { t.push(n.clone()); } }
                let v = if word == "tempfile" { std::env::temp_dir().join(format!("pelican-{}{n}.dta", std::process::id())).display().to_string() } else { n };
                self.set_local(name, v);
            },
            "preserve" => { self.keep_in_r("pelican_saved <- c(list(pelican_data), pelican_saved)"); self.ado.preserved.push((self.ado.locals.len(), self.ds.clone())); }
            "restore" => { if rest.contains("not") { self.ado.preserved.pop().ok_or("nothing to restore")?; self.keep_in_r("pelican_saved <- pelican_saved[-1]"); } else { self.restore()?; } }
            "assert" => { let p = parse_line(&line); let n = self.count_false(&p)?; if n > 0 { return Err(format!("{n} contradiction{}; assertion is false", if n == 1 { "" } else { "s" })); } }
            w if is(w, "confirm", 4) => self.confirm(rest)?,
            "levelsof" => {
                let p = parse_line(&line);
                let i = self.ds.find(p.args.first().ok_or("varname required")?).ok_or("variable not found")?;
                let m = self.sample(&p)?;
                let v = &self.ds.vars[i];
                let mut rows: Vec<usize> = (0..self.ds.nobs()).filter(|&r| m[r] && !matches!(v.value(r), Value::Num(x) if x.is_nan()) && !matches!(v.value(r), Value::Str(s) if s.is_empty())).collect();
                rows.sort_by(|&a, &b| match (v.value(a), v.value(b)) { (Value::Num(x), Value::Num(y)) => x.total_cmp(&y), (Value::Str(x), Value::Str(y)) => x.cmp(&y), _ => std::cmp::Ordering::Equal });
                let mut levels: Vec<String> = rows.into_iter().map(|r| match v.value(r) { Value::Num(x) => number(x), Value::Str(s) => format!("\"{s}\"") }).collect();
                levels.dedup();
                let list = levels.join(" ");
                o.lines.push((Kind::Text, list.clone()));
                self.ado.r = HashMap::from([("r".to_string(), Value::Num(levels.len() as f64)), ("levels".to_string(), Value::Str(list.clone()))]);
                if let Some((_, Some(name))) = crate::rcmd::options(&p.opts)?.into_iter().find(|(n, _)| is(n, "local", 1)) { self.set_local(&name, list); }
            }
            "error" => return Err(format!("error {}", rest.trim())),
            "do" | "run" => {
                let args = crate::rcmd::words(rest);
                let path = args.first().ok_or("file name required")?;
                let path = if path.contains('.') { path.clone() } else { format!("{path}.do") };
                let text = std::fs::read_to_string(&path).map_err(|e| format!("file {path} could not be opened ({e})"))?;
                let quiet = word == "run";
                return self.guarded(quiet, false, o, |me, o| { me.call(&logical_lines(&text), &args[1..].join(" "), o, !quiet)?; if !quiet { o.lines.push((Kind::Text, "end of do-file".into())); } Ok(Flow::Next) });
            }
            w if is(w, "program", 2) => { let (sub, names) = first_word(rest); if sub == "drop" { for n in names.split_whitespace() { if n == "_all" { self.ado.programs.clear(); } else if self.ado.programs.remove(n).is_none() { return Err(format!("program {n} not found")); } } } else { let mut n: Vec<_> = self.ado.programs.keys().cloned().collect(); n.sort(); for n in n { o.lines.push((Kind::Text, n)); } } }
            w if is(w, "macro", 3) => { let (sub, names) = first_word(rest); if sub == "drop" { for n in names.split_whitespace() { if n == "_all" { self.ado.globals.clear(); } else { self.ado.globals.remove(n); } } } else if is(sub, "shift", 1) { let w = crate::rcmd::words(&self.local("*")); self.set_arguments(&w[1.min(w.len())..]); } }
            "set" if ["more", "trace", "linesize", "varabbrev", "matsize", "maxvar", "type"].iter().any(|s| rest.starts_with(s)) => {}
            _ => return self.other(word, rest, &line, o),
        }
        Ok(Flow::Next)
    }

    /// A user's program, an `.ado` file, or a command of the app.
    fn other(&mut self, word: &str, rest: &str, line: &str, o: &mut Out) -> Result<Flow, String> {
        if !self.ado.programs.contains_key(word) && !crate::commands::is_builtin(word) { self.autoload(word)?; }
        if let Some(body) = self.ado.programs.get(word).cloned() {
            self.call(&body, rest, o, false)?;
            return Ok(Flow::Next);
        }
        self.exec(line, o).map(|_| Flow::Next)
    }

    /// Run a program or do-file with its own local macros; its `return` values become r().
    fn call(&mut self, body: &[String], arguments: &str, o: &mut Out, echo: bool) -> Result<(), String> {
        if self.ado.locals.len() > MAX_DEPTH { return Err("programs call each other too deeply".into()); }
        self.ado.locals.push(HashMap::from([("0".to_string(), arguments.to_string())]));
        self.set_arguments(&crate::rcmd::words(arguments));
        self.ado.returns.push(HashMap::new());
        self.ado.temps.push(vec![]);
        let level = self.ado.locals.len();
        let result = self.lines(body, o, echo);
        self.ado.locals.pop();
        if let Some(values) = self.ado.returns.pop() { if !values.is_empty() { self.ado.r = values; } }
        // what the program preserved comes back when it ends
        while self.ado.preserved.last().is_some_and(|p| p.0 >= level) { self.restore()?; }
        for t in self.ado.temps.pop().unwrap_or_default() { if let Some(i) = self.ds.vars.iter().position(|v| v.name == t) { self.ds.vars.remove(i); self.ds.touch(); } }
        result.map(|_| ())
    }

    /// Look for `name.ado` in the working folder, its `ado` folder and the app's own ado folder.
    fn autoload(&mut self, name: &str) -> Result<(), String> {
        if name.is_empty() { return Ok(()); }
        let mut folders = vec![std::path::PathBuf::from("."), "ado".into()];
        if let Some(base) = crate::runtime::default_root().parent() { folders.push(base.join("ado")); }
        if let Some(p) = std::env::var_os("PELICAN_ADO") { folders.extend(std::env::split_paths(&p)); }
        let Some(text) = folders.iter().find_map(|f| std::fs::read_to_string(f.join(format!("{name}.ado"))).ok()) else { return Ok(()) };
        let lines = logical_lines(&text);
        let mut i = 0;
        while i < lines.len() {
            if let Some(n) = program_start(&lines[i]) { let (body, next) = until_end(&lines, i + 1)?; self.ado.programs.insert(n.to_string(), Arc::new(body.to_vec())); i = next; } else { i += 1; }
        }
        Ok(())
    }

    /// The macros, scalars and stored results as an R list, for Mata's st_ functions.
    pub fn mata_state(&self) -> String {
        let q = crate::rcmd::quote;
        let list = |x: Vec<(&String, String)>| format!("list({})", x.into_iter().map(|(k, v)| format!("{} = {v}", q(k))).collect::<Vec<_>>().join(",\n"));
        let macros = |m: &HashMap<String, String>| list(m.iter().filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k, q(v))).collect());
        let values = |m: &Results| list(m.iter().map(|(k, v)| (k, match v { Value::Num(x) if x.is_finite() => format!("{x:e}"), Value::Num(_) => "NA_real_".into(), Value::Str(s) => q(s) })).collect());
        format!("list(`local` = {}, global = {}, scalar = {}, r = {}, e = {})", self.ado.locals.last().map_or("list()".into(), macros), macros(&self.ado.globals), values(&self.ado.scalars), values(&self.ado.r), values(&self.ado.e))
    }
    /// Something Mata code set: kind, name, value.
    pub fn ado_set(&mut self, kind: &str, name: &str, v: Value) {
        match kind {
            "local" => self.set_local(name, text_of(&v)),
            "global" => { self.ado.globals.insert(name.into(), text_of(&v)); }
            "scalar" => { self.ado.scalars.insert(name.into(), v); }
            "r" => { self.ado.r.insert(name.into(), v); }
            "e" => { self.ado.e.insert(name.into(), v); }
            _ => {}
        }
    }

    // ---- macros
    fn local(&self, name: &str) -> String { self.ado.locals.last().and_then(|l| l.get(name)).cloned().unwrap_or_default() }
    fn set_local(&mut self, name: &str, value: String) {
        if self.ado.locals.is_empty() { self.ado.locals.push(HashMap::new()); }
        self.ado.locals.last_mut().unwrap().insert(name.to_string(), value);
    }
    fn set_arguments(&mut self, words: &[String]) {
        if let Some(l) = self.ado.locals.last_mut() { l.retain(|k, _| !k.chars().all(|c| c.is_ascii_digit()) || k == "0"); }
        for (k, w) in words.iter().enumerate() { self.set_local(&(k + 1).to_string(), w.clone()); }
        self.set_local("*", words.join(" "));
    }
    fn define(&mut self, rest: &str, global: bool) -> Result<(), String> {
        let (name, step) = if let Some(n) = rest.strip_prefix("++") { (n.trim(), 1.0) } else if let Some(n) = rest.strip_prefix("--") { (n.trim(), -1.0) } else { ("", 0.0) };
        let (name, value) = if step != 0.0 { (name.to_string(), number(self.local(name).parse::<f64>().unwrap_or(f64::NAN) + step)) } else {
            let (name, tail) = first_word(rest);
            if name.is_empty() { return Err("macro name required".into()); }
            let value = if let Some(e) = tail.strip_prefix('=') { text_of(&self.value(e)?) } else if let Some(f) = tail.strip_prefix(':') { self.extended(f.trim())? }
                else if tail.len() > 1 && tail.starts_with('"') && tail.ends_with('"') && !tail[1..tail.len() - 1].contains('"') { tail[1..tail.len() - 1].to_string() } else { tail.trim().to_string() };
            (name.to_string(), value)
        };
        if global { self.ado.globals.insert(name, value); } else { self.set_local(&name, value); }
        Ok(())
    }
    /// `: word count ...` and the other macro functions we support.
    fn extended(&self, text: &str) -> Result<String, String> {
        let (w, rest) = first_word(text);
        let var = |n: &str| self.ds.find(n.trim()).map(|i| &self.ds.vars[i]).ok_or_else(|| format!("variable {} not found", n.trim()));
        Ok(match w {
            "word" if rest.starts_with("count") => crate::rcmd::words(&rest[5..]).len().to_string(),
            "word" => { let (n, list) = rest.split_once(" of ").ok_or("syntax: word # of text")?; let n: usize = n.trim().parse().map_err(|_| "word number expected")?; crate::rcmd::words(list).get(n.wrapping_sub(1)).cloned().unwrap_or_default() }
            "variable" | "var" => var(rest.trim_start_matches("label "))?.label.clone(),
            "type" => var(rest)?.type_name(),
            "length" => rest.trim_start_matches("local ").trim().chars().count().to_string(),
            "list" => { let (op, names) = first_word(rest); let items = crate::rcmd::words(&self.local(names.trim())); match op { "sizeof" => items.len().to_string(), "uniq" => { let mut seen = vec![]; for i in items { if !seen.contains(&i) { seen.push(i); } } seen.join(" ") } _ => return Err(format!("macro list {op} is not supported")) } }
            _ => return Err(format!("macro function {w} is not supported")),
        })
    }
    /// Replace `name', $name and ${name}, the inner ones first.
    pub fn expand(&mut self, text: &str) -> Result<String, String> {
        let c: Vec<char> = text.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < c.len() {
            match c[i] {
                '`' if c.get(i + 1) == Some(&'"') => { out.push('"'); i += 2; }
                '"' if c.get(i + 1) == Some(&'\'') => { out.push('"'); i += 2; }
                '`' => {
                    let mut depth = 1;
                    let end = (i + 1..c.len()).find(|&k| { match c[k] { '`' => depth += 1, '\'' => depth -= 1, _ => {} } depth == 0 }).ok_or("a macro starts with ` but has no closing '")?;
                    let name = self.expand(&c[i + 1..end].iter().collect::<String>())?;
                    out.push_str(&self.macro_value(&name)?);
                    i = end + 1;
                }
                '$' if c.get(i + 1).is_some_and(|n| n.is_alphabetic() || *n == '_' || *n == '{') => {
                    let braces = c[i + 1] == '{';
                    let from = i + 1 + usize::from(braces);
                    let end = (from..c.len()).find(|&k| if braces { c[k] == '}' } else { !(c[k].is_alphanumeric() || c[k] == '_') }).unwrap_or(c.len());
                    let name = self.expand(&c[from..end].iter().collect::<String>())?;
                    out.push_str(self.ado.globals.get(&name).map_or("", |s| s));
                    i = end + usize::from(braces);
                }
                ch => { out.push(ch); i += 1; }
            }
        }
        Ok(out)
    }
    fn macro_value(&mut self, name: &str) -> Result<String, String> {
        if let Some(e) = name.strip_prefix('=') { return Ok(text_of(&self.value(e)?)); }
        if let Some(f) = name.strip_prefix(':') { return self.extended(f.trim()); }
        if name.starts_with("++") || name.starts_with("--") { self.define(name, false)?; return Ok(self.local(&name[2..])); }
        for (tag, map) in [("r(", &self.ado.r), ("e(", &self.ado.e)] { if let Some(k) = name.strip_prefix(tag).and_then(|n| n.strip_suffix(')')) { return Ok(map.get(k).map(text_of).unwrap_or_default()); } }
        Ok(self.local(name))
    }

    // ---- values
    /// Put r(), e(), _b[], _se[], _rc and scalars into an expression as plain values.
    pub fn resolve(&self, text: &str) -> String {
        let c: Vec<char> = text.chars().collect();
        let literal = |v: Option<&Value>| match v { Some(Value::Num(x)) if !x.is_nan() => format!("({x})"), Some(Value::Str(s)) => format!("\"{s}\""), _ => ".".into() };
        let (mut out, mut i, mut quoted) = (String::new(), 0, false);
        while i < c.len() {
            if c[i] == '"' { quoted = !quoted; }
            if quoted || !(c[i].is_alphabetic() || c[i] == '_') { out.push(c[i]); i += 1; continue; }
            let end = (i..c.len()).find(|&k| !(c[k].is_alphanumeric() || c[k] == '_')).unwrap_or(c.len());
            let word: String = c[i..end].iter().collect();
            let inside = |close: char| (end + 1..c.len()).find(|&k| c[k] == close).map(|k| (c[end + 1..k].iter().collect::<String>(), k + 1));
            let next = c.get(end).copied();
            i = end;
            match (word.as_str(), next) {
                ("r" | "e", Some('(')) => { if let Some((k, n)) = inside(')') { out.push_str(&literal(if word == "r" { &self.ado.r } else { &self.ado.e }.get(k.trim()))); i = n; } else { out.push_str(&word); } }
                ("_b" | "_se", Some('[')) => { if let Some((k, n)) = inside(']') { out.push_str(&literal(self.ado.e.get(&format!("{word}[{}]", k.trim())))); i = n; } else { out.push_str(&word); } }
                ("scalar", Some('(')) => { if let Some((k, n)) = inside(')') { out.push_str(&literal(self.ado.scalars.get(k.trim()))); i = n; } else { out.push_str(&word); } }
                ("_rc", _) => out.push_str(&self.ado.rc.to_string()),
                (w, n) if n != Some('(') && self.ado.scalars.contains_key(w) && !self.ds.vars.iter().any(|v| v.name == w) => out.push_str(&literal(self.ado.scalars.get(w))),
                _ => out.push_str(&word),
            }
        }
        out
    }
    fn value(&self, text: &str) -> Result<Value, String> { let e = expr::parse(&self.resolve(text), &self.ds)?; expr::eval(&expr::prepare(e, &self.ds, None)?, &self.ds, 0) }
    fn truth(&mut self, text: &str) -> Result<bool, String> { let t = self.expand(text)?; Ok(self.value(&t)?.num() != 0.0) }

    /// display "text" expression %9.2f expression _n _col(10) as text
    fn display(&self, text: &str, o: &mut Out) -> Result<(), String> {
        let mut line = String::new();
        let mut format: Option<String> = None;
        let mut kind = Kind::Text;
        let mut out = vec![];
        for item in display_items(text) {
            let (w, rest) = first_word(&item);
            if w == "as" && !rest.is_empty() || w == "in" && !rest.is_empty() { kind = if rest.starts_with("err") { Kind::Err } else { Kind::Text }; }
            else if item.starts_with('%') { format = Some(item); }
            else if w == "_n" && item.len() <= 2 || w == "_newline" { out.push(std::mem::take(&mut line)); }
            else if let Some(n) = item.strip_prefix("_col(").or_else(|| item.strip_prefix("_column(")) { let n = self.value(n.trim_end_matches(')'))?.num() as usize; while line.chars().count() + 1 < n.min(500) { line.push(' '); } }
            else if let Some(n) = item.strip_prefix("_skip(") { let n = self.value(n.trim_end_matches(')'))?.num() as usize; line.push_str(&" ".repeat(n.min(500))); }
            else if item == "_continue" || item == "_c" {}
            else { let v = self.value(&item)?; line.push_str(&match (&format, &v) { (Some(f), _) => crate::data::format_as(f, &v)?, (None, Value::Num(x)) => crate::data::fmt_g(*x), (None, Value::Str(s)) => s.clone() }); format = None; }
        }
        out.push(line);
        // red text is a message here, not a failed command
        let _ = kind;
        o.lines.extend(out.into_iter().map(|l| (Kind::Text, l)));
        Ok(())
    }

    fn return_value(&mut self, word: &str, rest: &str) -> Result<(), String> {
        let (kind, tail) = first_word(rest);
        if ["clear", "add", "list", "post"].contains(&kind) { return Ok(()); }
        let (name, value) = first_word(tail);
        let value = value.trim();
        let v = if is(kind, "scalar", 3) { self.value(value.trim_start_matches('='))? } else if is(kind, "local", 3) { match value.strip_prefix('=') { Some(e) => Value::Str(text_of(&self.value(e)?)), None => Value::Str(value.trim_matches('"').to_string()) } } else { return Err(format!("{word} {kind} is not supported")) };
        if word == "ereturn" { self.ado.e.insert(name.into(), v); } else if let Some(r) = self.ado.returns.last_mut() { r.insert(name.into(), v); } else { return Err("return works inside a program".into()); }
        Ok(())
    }

    // ---- data helpers
    fn keep_in_r(&mut self, code: &str) { if let Some(r) = self.r_with_data() { let _ = r.eval(code); } }
    fn restore(&mut self) -> Result<(), String> {
        let (_, ds) = self.ado.preserved.pop().ok_or("nothing to restore")?;
        self.ds = ds;
        let back = self.r_running().is_some_and(|r| r.eval("pelican_data <- pelican_saved[[1]]; pelican_saved <- pelican_saved[-1]").is_ok());
        if back { self.set_in_sync(); } else { self.lose_sync(); }
        Ok(())
    }
    fn count_false(&self, p: &crate::commands::Parsed) -> Result<usize, String> {
        let m = self.sample(p)?;
        let e = expr::prepare(expr::parse(&self.resolve(&p.rest), &self.ds)?, &self.ds, None)?;
        if self.ds.nobs() == 0 { return Ok(usize::from(expr::eval(&e, &self.ds, 0)?.num() == 0.0)); }
        let mut n = 0;
        for (r, _) in m.iter().enumerate().filter(|(_, k)| **k) { if expr::eval(&e, &self.ds, r)?.num() == 0.0 { n += 1; } }
        Ok(n)
    }
    fn confirm(&self, rest: &str) -> Result<(), String> {
        let w = crate::rcmd::words(rest);
        let has = |n: &str| self.ds.vars.iter().find(|v| v.name == n);
        match w.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["file", f] => if std::path::Path::new(f).exists() { Ok(()) } else { Err(format!("file {f} not found")) },
            ["new", _, names @ ..] => match names.iter().find(|n| has(n).is_some()) { Some(n) => Err(format!("variable {n} already defined")), None => Ok(()) },
            ["number", x] => x.parse::<f64>().map(|_| ()).map_err(|_| format!("'{x}' found where number expected")),
            ["integer", "number", x] => x.parse::<i64>().map(|_| ()).map_err(|_| format!("'{x}' found where integer expected")),
            [kind @ ("numeric" | "string"), _, names @ ..] => { for n in names { let v = has(n).ok_or(format!("variable {n} not found"))?; if v.is_str() != (*kind == "string") { return Err(format!("{n} is not a {kind} variable; type mismatch")); } } Ok(()) }
            [_, names @ ..] => match names.iter().find(|n| has(n).is_none()) { Some(n) => Err(format!("variable {n} not found")), None => Ok(()) },
            _ => Err("syntax: confirm variable name".into()),
        }
    }

    /// by group [(order)] [, sort]: command
    fn by(&mut self, word: &str, rest: &str, o: &mut Out) -> Result<Flow, String> {
        let (head, command) = rest.split_once(':').ok_or("syntax: by group: command")?;
        let (names, opts) = head.split_once(',').unwrap_or((head, ""));
        let (groups, order) = names.split_once('(').map_or((names, ""), |(a, b)| (a, b.trim_end().trim_end_matches(')')));
        let list = |t: &str| -> Result<Vec<usize>, String> { if t.trim().is_empty() { Ok(vec![]) } else { self.ds.varlist(&t.split_whitespace().map(String::from).collect::<Vec<_>>()) } };
        let keys = list(groups)?;
        if keys.is_empty() { return Err("varlist required".into()); }
        let all: Vec<String> = keys.iter().chain(&list(order)?).map(|&i| self.ds.vars[i].name.clone()).collect();
        if word != "by" || opts.trim().starts_with('s') { self.exec(&format!("sort {}", all.join(" ")), o)?; }
        // consecutive rows with the same values are one group
        let n = self.ds.nobs();
        let same = |a: usize, b: usize| keys.iter().all(|&i| match (self.ds.vars[i].value(a), self.ds.vars[i].value(b)) { (Value::Num(x), Value::Num(y)) => x == y || x.is_nan() && y.is_nan(), (x, y) => x == y });
        let mut spans: Vec<(usize, usize)> = vec![];
        for r in 0..n { if r > 0 && same(r - 1, r) { spans.last_mut().unwrap().1 += 1; } else { spans.push((r, 1)); } }
        let mut seen = std::collections::HashSet::new();
        for (s, _) in &spans { if !seen.insert(keys.iter().map(|&i| self.ds.vars[i].cell(*s)).collect::<Vec<_>>()) { return Err("not sorted".into()); } }
        let command = command.trim().to_string();
        let first = first_word(&command).0;
        // these work on all groups in one pass: _n and _N count inside each group
        if is(first, "generate", 1) || ["replace", "egen", "drop", "keep"].contains(&first) {
            self.ds.by = Some(Arc::new(spans.iter().flat_map(|&(s, k)| std::iter::repeat_n((s, k), k)).collect()));
            let r = self.command(&command, o);
            self.ds.by = None;
            return r;
        }
        if NOT_BY.contains(&crate::rcmd::find(first).unwrap_or(first)) { return Err(format!("{first} may not be combined with by")); }
        let rows_by_group: Arc<Vec<(usize, usize)>> = Arc::new(spans.iter().flat_map(|&(s, k)| std::iter::repeat_n((s, k), k)).collect());
        for (s, k) in spans {
            let title: Vec<String> = keys.iter().map(|&i| format!("{} = {}", self.ds.vars[i].name, self.ds.vars[i].cell(s))).collect();
            o.lines.push((Kind::Text, String::new()));
            o.lines.push((Kind::Text, format!("-> {}", title.join(", "))));
            self.by_mask = Some(Arc::new((0..n).map(|r| r >= s && r < s + k).collect()));
            self.ds.by = Some(rows_by_group.clone());
            let r = self.command(&command, o);
            self.by_mask = None;
            self.ds.by = None;
            if self.ds.nobs() != n { return Err("the command changed the number of observations; that may not be combined with by".into()); }
            match r { Ok(_) => {} Err(e) if e.contains("no observations") || e.contains("insufficient observations") => o.lines.push((Kind::Text, e)), Err(e) => return Err(e) }
        }
        Ok(Flow::Next)
    }

    /// `syntax varlist [if] [in] [, Option(string) flag n(integer 5)]`: check and set local macros.
    fn syntax(&mut self, spec: &str, given: &str) -> Result<(), String> {
        let (positional, options) = spec.split_once(',').map(|(a, b)| (a.trim_end().trim_end_matches('[').to_string(), b.trim().trim_end_matches(']').to_string())).unwrap_or((spec.to_string(), String::new()));
        let p = parse_line(&format!("x {given}"));
        let mut body = p.rest.clone();
        let mut using = String::new();
        if positional.contains("using") { if let Some(k) = body.find("using ") { using = body[k + 6..].trim().trim_matches('"').to_string(); body.truncate(k); if using.is_empty() { return Err("using required".into()); } } else if !positional.contains("[using") { return Err("using required".into()); } }
        self.set_local("using", using);
        let body = body.trim().to_string();
        if positional.contains("if") { let v = p.ifexp.as_ref().map(|e| format!("if {e}")).unwrap_or_default(); self.set_local("if", v); } else if p.ifexp.is_some() { return Err("if not allowed".into()); }
        if positional.split(|c: char| !c.is_alphanumeric()).any(|w| w == "in") { let v = p.inr.map(|(a, b)| if b == i64::MAX { format!("in {a}/l") } else { format!("in {a}/{b}") }).unwrap_or_default(); self.set_local("in", v); } else if p.inr.is_some() { return Err("in not allowed".into()); }
        let kind = ["newvarname", "newvarlist", "varlist", "varname", "anything", "name", "namelist"].into_iter().find(|k| positional.trim_start_matches(['[', ' ']).starts_with(k));
        if let Some(kind) = kind {
            let optional = positional.trim_start().starts_with('[');
            let rule = positional.split_once('(').and_then(|(a, b)| if a.trim_start_matches(['[', ' ']) == kind { b.split_once(')') } else { None }).map_or("", |r| r.0);
            let words: Vec<String> = crate::rcmd::words(&body);
            let limit = |k: &str| rule.split_whitespace().find_map(|w| w.strip_prefix(k)?.strip_prefix('=')?.parse::<usize>().ok());
            if words.is_empty() && !optional && !(kind == "varlist" && rule.contains("default=none")) { return Err(format!("{} required", if kind.starts_with("var") { "varlist" } else { kind })); }
            let names = match kind {
                "varlist" | "varname" => { let ix = if words.is_empty() && optional && rule.contains("default=none") { vec![] } else { self.ds.varlist(&words)? };
                    if rule.contains("numeric") { if let Some(&i) = ix.iter().find(|&&i| self.ds.vars[i].is_str()) { return Err(format!("{}: string variables not allowed", self.ds.vars[i].name)); } }
                    ix.into_iter().map(|i| self.ds.vars[i].name.clone()).collect() }
                "newvarname" | "newvarlist" => { if let Some(w) = words.iter().find(|w| self.ds.vars.iter().any(|v| v.name == **w)) { return Err(format!("variable {w} already defined")); } words }
                _ => { self.set_local(kind, body.clone()); vec![] }
            };
            if kind.contains("var") {
                let max = limit("max").or(kind.ends_with("name").then_some(1));
                if max.is_some_and(|m| names.len() > m) { return Err("too many variables specified".into()); }
                if limit("min").is_some_and(|m| names.len() < m) { return Err("too few variables specified".into()); }
                self.set_local(if kind.starts_with("new") { "varlist" } else { kind }, names.join(" ")); self.set_local("varlist", names.join(" "));
            }
        } else if !body.is_empty() { return Err(format!("{body}: invalid syntax")); }
        // options: capital letters give the shortest abbreviation; [ ] around them means optional
        let mut given = crate::rcmd::options(&p.opts)?;
        let optional_all = spec.contains("[,") || spec.contains("[ ,");
        let mut open = optional_all;
        for (name, argument) in crate::rcmd::options(&options.replace('[', " _open_ ").replace(']', " _close_ ").replace('*', " _star_ "))? {
            match name.as_str() { "_open_" => { open = true; continue; } "_close_" => { open = optional_all; continue; } "_star_" => { let all = given.drain(..).map(|(n, a)| a.map_or(n.clone(), |a| format!("{n}({a})"))).collect::<Vec<_>>().join(" "); self.set_local("options", all); continue; } _ => {} }
            let full = name.to_lowercase();
            let short = name.chars().take_while(|c| c.is_uppercase()).count();
            let short = if short == 0 { full.len() } else { short };
            let hit = given.iter().position(|(n, _)| n.len() >= short && full.starts_with(&n.to_lowercase())).map(|k| given.remove(k));
            let Some(argument) = argument else {
                if hit.as_ref().is_some_and(|h| h.1.is_some()) { return Err(format!("option {full}() not allowed")); }
                self.set_local(&full, if hit.is_some() { full.clone() } else { String::new() });
                continue;
            };
            let (kind, default) = first_word(&argument);
            let value = match hit { Some((_, Some(a))) => a, Some((_, None)) => return Err(format!("option {full} needs a value")), None if !open && default.is_empty() => return Err(format!("option {full}() required")), None => default.to_string() };
            if !value.is_empty() { match kind {
                "integer" if value.parse::<i64>().is_err() => return Err(format!("option {full}() needs a whole number")),
                "real" if value.parse::<f64>().is_err() => return Err(format!("option {full}() needs a number")),
                "varname" | "varlist" => { let ix = self.ds.varlist(&value.split_whitespace().map(String::from).collect::<Vec<_>>())?; if kind == "varname" && ix.len() > 1 { return Err(format!("option {full}() needs one variable")); } self.set_local(&full, ix.into_iter().map(|i| self.ds.vars[i].name.clone()).collect::<Vec<_>>().join(" ")); continue; }
                _ => {}
            } }
            self.set_local(&full, value);
        }
        if let Some((n, _)) = given.first() { return Err(format!("option {n} not allowed")); }
        Ok(())
    }
}

fn text_of(v: &Value) -> String { match v { Value::Num(x) => number(*x), Value::Str(s) => s.clone() } }

/// Split what follows `display` into strings, formats, words such as _n, and expressions.
fn display_items(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let (mut out, mut item) = (vec![], String::new());
    let (mut i, mut depth) = (0, 0i32);
    let open_end = |s: &str| s.trim_end().ends_with(['+', '-', '*', '/', '^', '=', '<', '>', '&', '|', '!', '~', ',', '(']);
    while i < c.len() {
        if c[i] == '"' {
            if depth == 0 && !item.trim().is_empty() && !open_end(&item) { out.push(std::mem::take(&mut item)); }
            let end = (i + 1..c.len()).find(|&k| c[k] == '"').unwrap_or(c.len() - 1);
            item.extend(&c[i..=end]); i = end + 1;
            continue;
        }
        match c[i] { '(' | '[' => depth += 1, ')' | ']' => depth -= 1, _ => {} }
        if c[i].is_whitespace() && depth == 0 {
            let next = c[i..].iter().position(|x| !x.is_whitespace()).map(|k| c[i + k]);
            let joins = next.is_some_and(|n| "+-*/^=<>&|,".contains(n) && !(n == '-' && c.get(i + 2).is_some_and(|x| !x.is_whitespace())));
            let word = item.trim();
            if !word.is_empty() && !open_end(&item) && !joins && word != "as" && word != "in" { out.push(std::mem::take(&mut item)); }
            else { item.push(' '); }
        } else { item.push(c[i]); }
        i += 1;
    }
    if !item.trim().is_empty() { out.push(item); }
    out.into_iter().map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s != ",").collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cars() -> Interp { let mut it = Interp::without_r(); it.ds = crate::data::example_cars(); it }
    /// The text a do-file prints, without the echoed commands.
    fn text(it: &mut Interp, code: &str) -> String {
        it.run(code).lines.into_iter().filter(|l| l.0 != Kind::Cmd).map(|l| l.1.trim().to_string()).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn macros() {
        let mut it = Interp::without_r();
        assert_eq!(text(&mut it, "local a 2\nlocal b = `a' * 3 + 1\nglobal who \"you two\"\ndisplay \"`b' $who ${who}\" /* note */ // end"), "7 you two you two");
        assert_eq!(text(&mut it, "local x1 deep\nlocal i 1\ndi \"`x`i''\" _col(8) %6.2f 1/3 \" ok\"\nlocal ++i\ndi `i' + 1\ndi `=2^3'"), "deep     0.33 ok|3|8");
        assert_eq!(text(&mut it, "local w one \"two three\" four\nlocal n : word count `w'\ndi `n' \" `: word 2 of `w''\""), "3 two three");
        assert_eq!(text(&mut it, "display 1 + ///\n 2\n* comment\ndi -2^2 \" \" 7 - 3"), "3|-4 4");
        assert_eq!(text(&mut it, "di %12.0fc 1234567.4 %9.3f . %05.0f 42 \" \" %-6s \"ab\" \"|\""), "1,234,567        .00042 ab    |");
        assert!(text(&mut it, "di \"http://x.org\"").contains("http://x.org"));
    }

    #[test]
    fn program() {
        let mut it = Interp::without_r();
        let o = text(&mut it, "program define hello\n  args who times\n  di \"hi `who' `times' `0'\"\nend\nhello Ann 3\nlocal who mine\nhello Bo 1\ndi \"`who'\"");
        assert_eq!(o, "hi Ann 3 Ann 3|hi Bo 1 Bo 1|mine");
        assert!(text(&mut it, "program hello\nend").contains("already defined"));
        assert!(text(&mut it, "capture program drop hello\nhello").contains("unrecognized"));
        assert!(text(&mut it, "program loop\nloop\nend\nloop").contains("too deeply"));
    }

    #[test]
    fn syntax() {
        let mut it = cars();
        text(&mut it, "program show\n syntax varlist(min=1 numeric) [if] [in] [, Level(integer 95) by(varname) ROBust]\n di \"`varlist'|`if'|`in'|`level'|`by'|`robust'\"\nend");
        assert_eq!(text(&mut it, "show pri mpg if mpg > 20 in 1/9, l(90) by(for) rob"), "price mpg|if mpg > 20|in 1/9|90|foreign|robust");
        assert_eq!(text(&mut it, "show price"), "price|||95||");
        assert!(text(&mut it, "show make").contains("string variables not allowed"));
        assert!(text(&mut it, "show price, nope").contains("option nope not allowed"));
        assert!(text(&mut it, "show price, level(x)").contains("whole number"));
        assert!(text(&mut it, "program need\n syntax , id(string)\nend\nneed").contains("required"));
    }

    #[test]
    fn loops() {
        let mut it = cars();
        assert_eq!(text(&mut it, "local s\nforeach v of varlist price-rep {\n local s `s' `v'\n}\ndi \"`s'\""), "price mpg rep");
        assert_eq!(text(&mut it, "forvalues i = 1(2)7 {\n if `i' == 3 continue\n if `i' == 7 {\n  continue, break\n }\n di `i'\n}"), "1|5");
        assert_eq!(text(&mut it, "local i 3\nwhile `i' > 0 {\n di `i'\n local --i\n}"), "3|2|1");
        assert_eq!(text(&mut it, "foreach x in a \"b c\" {\n if \"`x'\" == \"a\" {\n di \"first\"\n } else if 0 {\n di \"no\"\n }\n else di \"[`x']\"\n}"), "first|[b c]");
        assert_eq!(text(&mut it, "quietly {\n di 1\n noisily di 2\n}\ncapture nonsense\ndi _rc"), "199");
        assert!(text(&mut it, "forvalues i = 1/3 {\n di `i'").contains("missing }"));
    }

    #[test]
    fn stored_results() {
        let mut it = cars();
        assert_eq!(text(&mut it, "program two, rclass\n return scalar n = 2 * `1'\n return local name \"abc\"\nend\ntwo 21\ndi r(n) \" `r(name)'\"\nscalar k = r(n) + 1\ndi k"), "42 abc|43");
        assert_eq!(text(&mut it, "assert mpg > 0\nassert price < 0").contains("assertion is false"), true);
    }

    #[test]
    fn autoload() {
        let d = std::env::temp_dir().join(format!("pelican-ado-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("triple.ado"), "*! version 1\nprogram define triple\n  version 14\n  di 3 * `1'\nend\n").unwrap();
        // SAFETY: no other test reads or writes this variable
        unsafe { std::env::set_var("PELICAN_ADO", &d); }
        assert_eq!(text(&mut Interp::without_r(), "triple 5"), "15");
        std::fs::write(d.join("job.do"), "args n\ndi `n' + 1\nexit\ndi \"never\"\n").unwrap();
        assert_eq!(text(&mut Interp::without_r(), &format!("do \"{}\" 4", d.join("job").display())), "5|end of do-file");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn groups_and_subscripts() {
        let mut it = cars();
        let col = |it: &Interp, n: &str| it.ds.vars[it.ds.find(n).unwrap()].nums().unwrap().clone();
        assert_eq!(text(&mut it, "bysort foreign (price): generate k = _n\nby foreign: gen size = _N\nby foreign: gen up = price - price[_n-1]\ngen run = sum(1)"), "(2 missing values generated)");
        let (k, size, up, foreign) = (col(&it, "k"), col(&it, "size"), col(&it, "up"), col(&it, "foreign"));
        for r in 1..k.len() {
            if foreign[r] == foreign[r - 1] { assert!(k[r] == k[r - 1] + 1.0 && size[r] == size[r - 1] && up[r] >= 0.0); } else { assert!(k[r] == 1.0 && size[r - 1] == k[r - 1] && up[r].is_nan()); }
        }
        assert_eq!(col(&it, "run").last(), Some(&(it.ds.nobs() as f64)));
        text(&mut it, "preserve\nbysort foreign (price): keep if _n == 1");
        assert_eq!(it.ds.nobs(), 2);
        text(&mut it, "restore");
        assert_eq!(it.ds.nobs(), k.len());
        assert!(text(&mut it, "sort price\nby foreign: gen z = 1").contains("not sorted"));
        assert!(text(&mut it, "drop in 5/2").contains("out of range") && text(&mut it, "drop in x").contains("out of range"));
        text(&mut it, "egen g = group(foreign rep)\negen m = mean(price), by(foreign)\nbysort foreign: egen m2 = mean(price)");
        assert_eq!(col(&it, "m"), col(&it, "m2"));
        assert_ne!(col(&it, "m")[0], *col(&it, "m").last().unwrap());
    }
}

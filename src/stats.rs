//! Data set and command interpreter (own implementation of standard statistics).

#[derive(Clone)]
pub enum Col {
    Num(Vec<f64>), // NaN = missing (".")
    Str(Vec<String>),
}

#[derive(Clone)]
pub struct Var {
    pub name: String,
    pub label: String,
    pub data: Col,
}

#[derive(Default, Clone)]
pub struct Dataset {
    pub vars: Vec<Var>,
    pub name: String,
}

impl Dataset {
    pub fn nobs(&self) -> usize {
        self.vars.first().map(|v| match &v.data {
            Col::Num(x) => x.len(),
            Col::Str(x) => x.len(),
        }).unwrap_or(0)
    }
    pub fn find(&self, n: &str) -> Option<usize> {
        self.vars.iter().position(|v| v.name == n)
            .or_else(|| { // unique abbreviation, like the original
                let m: Vec<usize> = self.vars.iter().enumerate().filter(|(_, v)| v.name.starts_with(n)).map(|(i, _)| i).collect();
                if m.len() == 1 { Some(m[0]) } else { None }
            })
    }
    pub fn cell(&self, v: usize, i: usize) -> String {
        match &self.vars[v].data {
            Col::Num(x) => fmt_num(x[i]),
            Col::Str(x) => x[i].clone(),
        }
    }
    fn num(&self, v: usize, i: usize) -> f64 {
        match &self.vars[v].data { Col::Num(x) => x[i], Col::Str(_) => f64::NAN }
    }
}

pub fn fmt_num(x: f64) -> String {
    if x.is_nan() { ".".into() } else if x.fract() == 0.0 && x.abs() < 1e12 { format!("{}", x as i64) } else { format!("{:.4}", x).trim_end_matches('0').to_string() }
}

/// Built-in sample data: 40 made-up cars (fictional, generated deterministically).
pub fn sample_cars() -> Dataset {
    let mut seed: u64 = 12345;
    let mut rnd = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((seed >> 33) as f64) / (1u64 << 31) as f64 };
    let n = 40;
    let (mut make, mut price, mut mpg, mut weight, mut length, mut foreign) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    let brands = ["Aster", "Birch", "Cobalt", "Dune", "Ember", "Fjord", "Gale", "Harbor"];
    for i in 0..n {
        let f = if rnd() < 0.3 { 1.0 } else { 0.0 };
        let w = (1800.0 + rnd() * 2900.0).round();
        let m = (42.0 - w / 160.0 + f * 3.0 + rnd() * 6.0).round();
        let p = (3000.0 + w * 1.6 + f * 2500.0 + rnd() * 4000.0).round();
        make.push(format!("{} {}", brands[i % 8], 100 + i * 7));
        price.push(p); mpg.push(m); weight.push(w);
        length.push((140.0 + w / 25.0 + rnd() * 10.0).round()); foreign.push(f);
    }
    let v = |n: &str, l: &str, d: Col| Var { name: n.into(), label: l.into(), data: d };
    Dataset { name: "cars".into(), vars: vec![
        v("make", "Make and model", Col::Str(make)), v("price", "Price", Col::Num(price)),
        v("mpg", "Mileage (mpg)", Col::Num(mpg)), v("weight", "Weight (lbs.)", Col::Num(weight)),
        v("length", "Length (in.)", Col::Num(length)), v("foreign", "Car origin (1=foreign)", Col::Num(foreign)),
    ]}
}

pub fn load_csv(text: &str) -> Result<Dataset, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let head: Vec<String> = split_csv(lines.next().ok_or("empty file")?);
    let rows: Vec<Vec<String>> = lines.map(split_csv).collect();
    let mut vars = vec![];
    for (j, h) in head.iter().enumerate() {
        let cells: Vec<String> = rows.iter().map(|r| r.get(j).cloned().unwrap_or_default()).collect();
        let nums: Option<Vec<f64>> = cells.iter().map(|c| { let c = c.trim(); if c.is_empty() || c == "." || c == "NA" { Some(f64::NAN) } else { c.parse().ok() } }).collect();
        let name: String = h.trim().to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        vars.push(Var { name: if name.is_empty() { format!("v{}", j + 1) } else { name }, label: h.trim().into(),
            data: match nums { Some(n) => Col::Num(n), None => Col::Str(cells) } });
    }
    Ok(Dataset { vars, name: "imported".into() })
}

fn split_csv(l: &str) -> Vec<String> {
    let (mut out, mut cur, mut q) = (vec![], String::new(), false);
    for c in l.chars() {
        match c { '"' => q = !q, ',' if !q => { out.push(std::mem::take(&mut cur)); } _ => cur.push(c) }
    }
    out.push(cur); out
}

// ---------- expressions ----------
#[derive(Debug, Clone)]
enum Tok { N(f64), S(String), Id(String), Op(String) }

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut t) = (0, vec![]);
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() { i += 1; }
        else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i; while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == 'e') { i += 1; }
            t.push(Tok::N(c[st..i].iter().collect::<String>().parse().map_err(|_| "bad number")?));
        } else if ch == '.' { t.push(Tok::N(f64::NAN)); i += 1; }
        else if ch.is_alphabetic() || ch == '_' {
            let st = i; while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            t.push(Tok::Id(c[st..i].iter().collect()));
        } else if ch == '"' {
            let st = i + 1; i += 1; while i < c.len() && c[i] != '"' { i += 1; }
            t.push(Tok::S(c[st..i.min(c.len())].iter().collect())); i += 1;
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["==", "!=", ">=", "<=", "~="].contains(&two.as_str()) { t.push(Tok::Op(two)); i += 2; }
            else { t.push(Tok::Op(ch.to_string())); i += 1; }
        }
    }
    Ok(t)
}

#[derive(Clone)]
enum V { N(f64), S(String) }
impl V { fn n(&self) -> f64 { match self { V::N(x) => *x, V::S(_) => f64::NAN } } }

struct P<'a> { t: Vec<Tok>, p: usize, d: &'a Dataset, row: usize }
impl P<'_> {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.p) }
    fn op(&mut self, o: &[&str]) -> Option<String> {
        if let Some(Tok::Op(x)) = self.peek() { if o.contains(&x.as_str()) { let x = x.clone(); self.p += 1; return Some(x); } } None
    }
    fn or(&mut self) -> Result<V, String> { let mut a = self.and()?; while self.op(&["|"]).is_some() { let b = self.and()?; a = V::N(((a.n() != 0.0) || (b.n() != 0.0)) as i32 as f64); } Ok(a) }
    fn and(&mut self) -> Result<V, String> { let mut a = self.cmp()?; while self.op(&["&"]).is_some() { let b = self.cmp()?; a = V::N(((a.n() != 0.0) && (b.n() != 0.0)) as i32 as f64); } Ok(a) }
    fn cmp(&mut self) -> Result<V, String> {
        let a = self.add()?;
        if let Some(o) = self.op(&["==", "!=", "~=", ">", "<", ">=", "<="]) {
            let b = self.add()?;
            let r = match (&a, &b) {
                (V::S(x), V::S(y)) => match o.as_str() { "==" => x == y, "!=" | "~=" => x != y, ">" => x > y, "<" => x < y, ">=" => x >= y, _ => x <= y },
                _ => { // missing counts as +infinity, as in the original
                    let f = |v: f64| if v.is_nan() { f64::INFINITY } else { v };
                    let (x, y) = (f(a.n()), f(b.n()));
                    match o.as_str() { "==" => x == y, "!=" | "~=" => x != y, ">" => x > y, "<" => x < y, ">=" => x >= y, _ => x <= y }
                }
            };
            return Ok(V::N(r as i32 as f64));
        }
        Ok(a)
    }
    fn add(&mut self) -> Result<V, String> {
        let mut a = self.mul()?;
        while let Some(o) = self.op(&["+", "-"]) {
            let b = self.mul()?;
            a = match (a, b, o.as_str()) { (V::S(x), V::S(y), "+") => V::S(x + &y), (x, y, "+") => V::N(x.n() + y.n()), (x, y, _) => V::N(x.n() - y.n()) };
        }
        Ok(a)
    }
    fn mul(&mut self) -> Result<V, String> {
        let mut a = self.pow()?;
        while let Some(o) = self.op(&["*", "/"]) { let b = self.pow()?; a = V::N(if o == "*" { a.n() * b.n() } else { a.n() / b.n() }); }
        Ok(a)
    }
    fn pow(&mut self) -> Result<V, String> { let a = self.un()?; if self.op(&["^"]).is_some() { let b = self.pow()?; return Ok(V::N(a.n().powf(b.n()))); } Ok(a) }
    fn un(&mut self) -> Result<V, String> {
        if self.op(&["-"]).is_some() { return Ok(V::N(-self.un()?.n())); }
        if self.op(&["!", "~"]).is_some() { return Ok(V::N((self.un()?.n() == 0.0) as i32 as f64)); }
        self.atom()
    }
    fn atom(&mut self) -> Result<V, String> {
        let t = self.peek().cloned().ok_or("unexpected end of expression")?; self.p += 1;
        match t {
            Tok::N(x) => Ok(V::N(x)), Tok::S(s) => Ok(V::S(s)),
            Tok::Op(o) if o == "(" => { let v = self.or()?; self.op(&[")"]).ok_or("missing )")?; Ok(v) }
            Tok::Id(id) => {
                if self.op(&["("]).is_some() {
                    let a = self.or()?.n(); self.op(&[")"]).ok_or("missing )")?;
                    let r = match id.as_str() { "ln" | "log" => a.ln(), "exp" => a.exp(), "sqrt" => a.sqrt(), "abs" => a.abs(), "round" => a.round(), "int" => a.trunc(), "log10" => a.log10(), "missing" => a.is_nan() as i32 as f64, _ => return Err(format!("unknown function {id}()")) };
                    return Ok(V::N(r));
                }
                match id.as_str() { "_n" => return Ok(V::N((self.row + 1) as f64)), "_N" => return Ok(V::N(self.d.nobs() as f64)), "_pi" => return Ok(V::N(std::f64::consts::PI)), _ => {} }
                let j = self.d.find(&id).ok_or(format!("variable {id} not found"))?;
                Ok(match &self.d.vars[j].data { Col::Num(x) => V::N(x[self.row]), Col::Str(x) => V::S(x[self.row].clone()) })
            }
            Tok::Op(o) => Err(format!("unexpected '{o}'")),
        }
    }
}

fn eval(d: &Dataset, expr: &str, row: usize) -> Result<V, String> {
    let mut p = P { t: lex(expr)?, p: 0, d, row };
    let v = p.or()?; if p.p != p.t.len() { return Err("invalid syntax".into()); } Ok(v)
}

// ---------- distributions ----------
fn lgamma(x: f64) -> f64 {
    let g = [76.18009172947146, -86.50532032941677, 24.01409824083091, -1.231739572450155, 0.1208650973866179e-2, -0.5395239384953e-5];
    let mut y = x; let tmp = x + 5.5 - (x + 0.5) * (x + 5.5).ln();
    let mut s = 1.000000000190015; for c in g { y += 1.0; s += c / y; }
    -tmp + (2.5066282746310005 * s / x).ln()
}
fn betacf(a: f64, b: f64, x: f64) -> f64 {
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let (mut c, mut d) = (1.0, 1.0 - qab * x / qap); if d.abs() < 1e-30 { d = 1e-30; } d = 1.0 / d; let mut h = d;
    for m in 1..300 { let m = m as f64; let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2)); d = 1.0 + aa * d; if d.abs() < 1e-30 { d = 1e-30; } c = 1.0 + aa / c; if c.abs() < 1e-30 { c = 1e-30; } d = 1.0 / d; h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2)); d = 1.0 + aa * d; if d.abs() < 1e-30 { d = 1e-30; } c = 1.0 + aa / c; if c.abs() < 1e-30 { c = 1e-30; } d = 1.0 / d;
        let del = d * c; h *= del; if (del - 1.0).abs() < 3e-14 { break; } }
    h
}
pub fn ibeta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0; } if x >= 1.0 { return 1.0; }
    let bt = (lgamma(a + b) - lgamma(a) - lgamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) { bt * betacf(a, b, x) / a } else { 1.0 - bt * betacf(b, a, 1.0 - x) / b }
}
/// two-sided p-value of t with df degrees of freedom
pub fn t_p(t: f64, df: f64) -> f64 { ibeta(df / 2.0, 0.5, df / (df + t * t)) }
/// upper-tail p of F(d1,d2)
pub fn f_p(f: f64, d1: f64, d2: f64) -> f64 { ibeta(d2 / 2.0, d1 / 2.0, d2 / (d2 + d1 * f)) }
/// inverse t (two-sided 95%) via bisection
pub fn t_crit(df: f64, p: f64) -> f64 { let (mut lo, mut hi) = (0.0, 100.0); for _ in 0..100 { let m = (lo + hi) / 2.0; if t_p(m, df) > p { lo = m } else { hi = m } } (lo + hi) / 2.0 }
fn chi2_p(x: f64, k: f64) -> f64 { // upper tail via regularized gamma
    let a = k / 2.0; let x = x / 2.0; if x <= 0.0 { return 1.0; }
    if x < a + 1.0 { let (mut s, mut t, mut n) = (1.0 / a, 1.0 / a, a); for _ in 0..500 { n += 1.0; t *= x / n; s += t; if t < s * 1e-15 { break; } } 1.0 - s * (-x + a * x.ln() - lgamma(a)).exp() }
    else { let (mut b, mut c, mut d) = (x + 1.0 - a, 1e300, 1.0 / (x + 1.0 - a)); let mut h = d;
        for i in 1..500 { let an = -(i as f64) * (i as f64 - a); b += 2.0; d = an * d + b; if d.abs() < 1e-30 { d = 1e-30; } c = b + an / c; if c.abs() < 1e-30 { c = 1e-30; } d = 1.0 / d; let del = d * c; h *= del; if (del - 1.0).abs() < 1e-15 { break; } }
        (-x + a * x.ln() - lgamma(a)).exp() * h }
}

// ---------- interpreter ----------
pub struct Session { pub data: Dataset, pub history: Vec<String>, pub dirty: bool }

fn split_if(s: &str) -> (String, Option<String>) {
    let padded = format!(" {s} ");
    if let Some(i) = padded.find(" if ") { (padded[..i].trim().into(), Some(padded[i + 4..].trim().into())) } else { (s.trim().into(), None) }
}
fn split_opts(s: &str) -> (String, String) { match s.find(',') { Some(i) => (s[..i].trim().into(), s[i + 1..].trim().into()), None => (s.trim().into(), String::new()) } }

fn line(w: usize) -> String { "─".repeat(w) }

impl Session {
    pub fn new() -> Self { Session { data: Dataset::default(), history: vec![], dirty: false } }

    fn rows(&self, cond: &Option<String>) -> Result<Vec<usize>, String> {
        let mut r = vec![];
        for i in 0..self.data.nobs() { if let Some(c) = cond { if eval(&self.data, c, i)?.n() == 0.0 { continue; } } r.push(i); }
        Ok(r)
    }
    fn varlist(&self, s: &str, numeric: bool) -> Result<Vec<usize>, String> {
        if s.trim().is_empty() || s.trim() == "_all" {
            return Ok((0..self.data.vars.len()).filter(|&j| !numeric || matches!(self.data.vars[j].data, Col::Num(_))).collect());
        }
        let mut out = vec![];
        for n in s.split_whitespace() {
            if let Some(p) = n.strip_suffix('*') { for (j, v) in self.data.vars.iter().enumerate() { if v.name.starts_with(p) { out.push(j) } } continue; }
            if let Some((a, b)) = n.split_once('-') { let (a, b) = (self.data.find(a).ok_or(format!("variable {a} not found"))?, self.data.find(b).ok_or(format!("variable {b} not found"))?); out.extend(a..=b); continue; }
            let j = self.data.find(n).ok_or(format!("variable {n} not found"))?;
            if numeric && matches!(self.data.vars[j].data, Col::Str(_)) { return Err(format!("{n} is a string variable")); }
            out.push(j);
        }
        Ok(out)
    }
    fn col(&self, j: usize, rows: &[usize]) -> Vec<f64> { rows.iter().map(|&i| self.data.num(j, i)).collect() }

    pub fn run(&mut self, cmdline: &str) -> String {
        let c = cmdline.trim(); if c.is_empty() { return String::new(); }
        self.history.push(c.to_string());
        let mut out = format!(". {c}\n");
        match self.exec(c) { Ok(s) => out += &s, Err(e) => { out += &format!("{e}\nr(198);\n"); } }
        out
    }

    fn exec(&mut self, c: &str) -> Result<String, String> {
        let (cmd, rest) = c.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((c, ""));
        let need = |s: &Session| if s.data.vars.is_empty() { Err("no variables defined".to_string()) } else { Ok(()) };
        match cmd {
            "help" => Ok(HELP.into()),
            "sysuse" | "use" if rest.starts_with("cars") => { self.data = sample_cars(); Ok(format!("(Sample car data, {} observations)\n", self.data.nobs())) }
            "clear" => { self.data = Dataset::default(); Ok(String::new()) }
            "describe" | "d" | "des" => { need(self)?; self.describe() }
            "summarize" | "sum" | "su" => { need(self)?; self.summarize(rest) }
            "list" | "l" => { need(self)?; self.list(rest) }
            "count" => { let (_, cond) = split_if(rest); Ok(format!("  {}\n", self.rows(&cond)?.len())) }
            "tabulate" | "tab" => { need(self)?; self.tabulate(rest) }
            "regress" | "reg" => { need(self)?; self.regress(rest) }
            "correlate" | "corr" => { need(self)?; self.correlate(rest) }
            "ttest" => { need(self)?; self.ttest(rest) }
            "generate" | "gen" | "g" | "replace" => self.generate(rest, cmd == "replace"),
            "drop" | "keep" => self.dropkeep(rest, cmd == "keep"),
            "sort" => { need(self)?; self.sort(rest) }
            "rename" | "ren" => { let a: Vec<&str> = rest.split_whitespace().collect(); if a.len() != 2 { return Err("syntax: rename old new".into()) } let j = self.data.find(a[0]).ok_or("variable not found")?; self.data.vars[j].name = a[1].into(); self.dirty = true; Ok(String::new()) }
            "label" => { // label variable name "text"
                let r = rest.strip_prefix("variable").or(rest.strip_prefix("var")).ok_or("syntax: label variable name \"text\"")?.trim();
                let (n, t) = r.split_once(char::is_whitespace).ok_or("syntax")?; let j = self.data.find(n).ok_or("variable not found")?;
                self.data.vars[j].label = t.trim().trim_matches('"').into(); Ok(String::new()) }
            "display" | "di" => { let v = eval(&self.data, rest, 0)?; Ok(match v { V::N(x) => format!("{}\n", fmt_num(x)), V::S(s) => format!("{s}\n") }) }
            _ => Err(format!("command {cmd} is unrecognized")),
        }
    }

    fn describe(&self) -> Result<String, String> {
        let mut o = format!("\nContains data\n Observations: {:>10}\n    Variables: {:>10}\n{}\nVariable      Storage   Variable\n    name         type   label\n{}\n", self.data.nobs(), self.data.vars.len(), line(60), line(60));
        for v in &self.data.vars { let t = match &v.data { Col::Num(_) => "double".to_string(), Col::Str(s) => format!("str{}", s.iter().map(|x| x.len()).max().unwrap_or(1).max(1)) }; o += &format!("{:<14}{:>7}   {}\n", v.name, t, v.label); }
        Ok(o + &line(60) + "\n")
    }

    fn summarize(&self, rest: &str) -> Result<String, String> {
        let (r, opts) = split_opts(rest); let (vl, cond) = split_if(&r); let rows = self.rows(&cond)?;
        let detail = opts.starts_with('d');
        let mut o = String::new();
        if !detail { o += &format!("\n    Variable │        Obs        Mean    Std. dev.       Min        Max\n{}┼{}\n", line(13), line(56)); }
        for j in self.varlist(&vl, false)? {
            let name = &self.data.vars[j].name;
            let mut x: Vec<f64> = self.col(j, &rows).into_iter().filter(|v| !v.is_nan()).collect();
            let n = x.len() as f64; let m = x.iter().sum::<f64>() / n;
            let var = x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (n - 1.0);
            let (mn, mx) = x.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &v| (a.min(v), b.max(v)));
            if matches!(self.data.vars[j].data, Col::Str(_)) { n.to_string(); if !detail { o += &format!("{:>12} │{:>11}\n", name, 0); } continue; }
            if !detail { o += &format!("{:>12} │{:>11}{:>12.4}{:>12.4}{:>11.4}{:>11.4}\n", name, x.len(), m, var.sqrt(), mn, mx); continue; }
            x.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let pct = |p: f64| { // empirical percentile, averaging at exact boundaries
                let np = n * p / 100.0; let i = np.floor() as usize;
                if (np - np.floor()).abs() < 1e-12 && i > 0 { (x[i - 1] + x[i.min(x.len() - 1)]) / 2.0 } else { x[i.min(x.len() - 1)] } };
            let m3 = x.iter().map(|v| (v - m).powi(3)).sum::<f64>() / n; let m2 = x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / n; let m4 = x.iter().map(|v| (v - m).powi(4)).sum::<f64>() / n;
            o += &format!("\n{:^62}\n{}\n      Percentiles      Smallest\n", self.data.vars[j].label.clone() + if self.data.vars[j].label.is_empty() { name } else { "" }, line(62));
            let sm = |k: usize| x.get(k).copied().unwrap_or(f64::NAN); let lg = |k: usize| if x.len() > k { x[x.len() - 1 - k] } else { f64::NAN };
            o += &format!(" 1%  {:>11.4}  {:>11.4}\n 5%  {:>11.4}  {:>11.4}\n10%  {:>11.4}  {:>11.4}       Obs        {:>10}\n25%  {:>11.4}  {:>11.4}       Sum of wgt.{:>10}\n\n50%  {:>11.4}                    Mean       {:>10.4}\n                    Largest       Std. dev.  {:>10.4}\n75%  {:>11.4}  {:>11.4}\n90%  {:>11.4}  {:>11.4}       Variance   {:>10.4}\n95%  {:>11.4}  {:>11.4}       Skewness   {:>10.4}\n99%  {:>11.4}  {:>11.4}       Kurtosis   {:>10.4}\n",
                pct(1.), sm(0), pct(5.), sm(1), pct(10.), sm(2), x.len(), pct(25.), sm(3), x.len(), pct(50.), m, var.sqrt(), pct(75.), lg(3), pct(90.), lg(2), var, pct(95.), lg(1), m3 / m2.powf(1.5), pct(99.), lg(0), m4 / (m2 * m2));
        }
        Ok(o)
    }

    fn list(&self, rest: &str) -> Result<String, String> {
        let (vl, cond) = split_if(rest); let rows = self.rows(&cond)?; let vs = self.varlist(&vl, false)?;
        let w: Vec<usize> = vs.iter().map(|&j| rows.iter().map(|&i| self.data.cell(j, i).chars().count()).max().unwrap_or(0).max(self.data.vars[j].name.len()).min(24)).collect();
        let mut o = String::new();
        let hdr: String = vs.iter().zip(&w).map(|(&j, &w)| format!(" {:>w$}", self.data.vars[j].name)).collect();
        o += &format!("\n     ┌{}┐\n     │{} │\n     ├{}┤\n", line(hdr.chars().count() + 1), hdr, line(hdr.chars().count() + 1));
        for &i in &rows { let r: String = vs.iter().zip(&w).map(|(&j, &w)| { let c: String = self.data.cell(j, i).chars().take(w).collect(); format!(" {:>w$}", c) }).collect(); o += &format!("{:>4}.│{} │\n", i + 1, r); }
        Ok(o + &format!("     └{}┘\n", line(hdr.chars().count() + 1)))
    }

    fn tabulate(&self, rest: &str) -> Result<String, String> {
        let (r, opts) = split_opts(rest); let (vl, cond) = split_if(&r); let rows = self.rows(&cond)?; let vs = self.varlist(&vl, false)?;
        let key = |j: usize, i: usize| { let s = self.data.cell(j, i); let k = s.parse::<f64>().unwrap_or(f64::NAN); (if k.is_nan() { f64::INFINITY } else { k }, s) };
        let levels = |j: usize| { let mut l: Vec<(f64, String)> = rows.iter().map(|&i| key(j, i)).filter(|k| k.1 != ".").collect(); l.sort_by(|a, b| a.partial_cmp(b).unwrap()); l.dedup(); l };
        let name = |j: usize| self.data.vars[j].name.clone();
        match vs.len() {
            1 => { let j = vs[0]; let lv = levels(j); let tot = rows.iter().filter(|&&i| self.data.cell(j, i) != ".").count();
                let mut o = format!("\n{:>12} │      Freq.     Percent        Cum.\n{}┼{}\n", name(j), line(13), line(35)); let mut cum = 0.0;
                for l in &lv { let f = rows.iter().filter(|&&i| key(j, i).1 == l.1).count(); let p = 100.0 * f as f64 / tot as f64; cum += p; o += &format!("{:>12} │{:>11}{:>12.2}{:>12.2}\n", l.1, f, p, cum); }
                Ok(o + &format!("{}┼{}\n{:>12} │{:>11}{:>12.2}\n", line(13), line(35), "Total", tot, 100.0)) }
            2 => { let (a, b) = (vs[0], vs[1]); let (la, lb) = (levels(a), levels(b));
                let cnt: Vec<Vec<usize>> = la.iter().map(|x| lb.iter().map(|y| rows.iter().filter(|&&i| key(a, i).1 == x.1 && key(b, i).1 == y.1).count()).collect()).collect();
                let rt: Vec<usize> = cnt.iter().map(|r| r.iter().sum()).collect(); let ct: Vec<usize> = (0..lb.len()).map(|k| cnt.iter().map(|r| r[k]).sum()).collect(); let n: usize = rt.iter().sum();
                let mut o = format!("\n{:>12} │{:^w$}│\n{:>12} │{}│{:>10}\n{}┼{}┼{}\n", "", name(b), name(a), lb.iter().map(|l| format!("{:>10}", l.1)).collect::<String>(), "Total", line(13), line(lb.len() * 10), line(10), w = lb.len() * 10);
                for (r, x) in la.iter().enumerate() { o += &format!("{:>12} │{}│{:>10}\n", x.1, cnt[r].iter().map(|c| format!("{c:>10}")).collect::<String>(), rt[r]); }
                o += &format!("{}┼{}┼{}\n{:>12} │{}│{:>10}\n", line(13), line(lb.len() * 10), line(10), "Total", ct.iter().map(|c| format!("{c:>10}")).collect::<String>(), n);
                if opts.contains("chi") { let mut x2 = 0.0; for r in 0..la.len() { for k in 0..lb.len() { let e = rt[r] as f64 * ct[k] as f64 / n as f64; x2 += (cnt[r][k] as f64 - e).powi(2) / e; } }
                    let df = ((la.len() - 1) * (lb.len() - 1)) as f64; o += &format!("\n          Pearson chi2({}) = {:>8.4}   Pr = {:.3}\n", df, x2, chi2_p(x2, df)); }
                Ok(o) }
            _ => Err("tabulate takes one or two variables".into()),
        }
    }

    fn regress(&self, rest: &str) -> Result<String, String> {
        let (vl, cond) = split_if(rest); let vs = self.varlist(&vl, true)?; if vs.len() < 2 { return Err("regress needs a dependent and at least one independent variable".into()) }
        let rows: Vec<usize> = self.rows(&cond)?.into_iter().filter(|&i| vs.iter().all(|&j| !self.data.num(j, i).is_nan())).collect();
        let (n, k) = (rows.len(), vs.len()); // k = regressors + constant
        if n <= k { return Err("insufficient observations".into()) }
        let y = self.col(vs[0], &rows);
        let x: Vec<Vec<f64>> = rows.iter().map(|&i| { let mut r: Vec<f64> = vs[1..].iter().map(|&j| self.data.num(j, i)).collect(); r.push(1.0); r }).collect();
        let mut xtx = vec![vec![0.0; k]; k]; let mut xty = vec![0.0; k];
        for (r, row) in x.iter().enumerate() { for a in 0..k { xty[a] += row[a] * y[r]; for b in 0..k { xtx[a][b] += row[a] * row[b]; } } }
        let inv = invert(xtx).ok_or("regressors are collinear")?;
        let beta: Vec<f64> = (0..k).map(|a| (0..k).map(|b| inv[a][b] * xty[b]).sum()).collect();
        let ym = y.iter().sum::<f64>() / n as f64;
        let rss: f64 = x.iter().zip(&y).map(|(r, yy)| (yy - r.iter().zip(&beta).map(|(a, b)| a * b).sum::<f64>()).powi(2)).sum();
        let tss: f64 = y.iter().map(|v| (v - ym).powi(2)).sum(); let mss = tss - rss;
        let (dfm, dfr) = ((k - 1) as f64, (n - k) as f64); let s2 = rss / dfr; let f = (mss / dfm) / s2;
        let r2 = mss / tss; let ar2 = 1.0 - (1.0 - r2) * (n as f64 - 1.0) / dfr; let tc = t_crit(dfr, 0.05);
        let mut o = format!("\n      Source │       SS           df       MS      Number of obs   = {:>9}\n{}┼{}   F({}, {}) {:>9} = {:>9.2}\n       Model │ {:>11.4} {:>9} {:>11.4}   Prob > F        = {:>9.4}\n    Residual │ {:>11.4} {:>9} {:>11.4}   R-squared       = {:>9.4}\n{}┼{}   Adj R-squared   = {:>9.4}\n       Total │ {:>11.4} {:>9} {:>11.4}   Root MSE        = {:>9.4}\n\n",
            n, line(13), line(34), dfm, dfr, "", f, mss, dfm, mss / dfm, f_p(f, dfm, dfr), rss, dfr, s2, r2, line(13), line(34), ar2, tss, n - 1, tss / (n as f64 - 1.0), s2.sqrt());
        o += &format!("{}┬{}\n{:>12} │ Coefficient  Std. err.      t    P>|t|     [95% conf. interval]\n{}┼{}\n", line(13), line(64), self.data.vars[vs[0]].name, line(13), line(64));
        for a in 0..k { let se = (s2 * inv[a][a]).sqrt(); let t = beta[a] / se; let nm = if a + 1 == k { "_cons".to_string() } else { self.data.vars[vs[a + 1]].name.clone() };
            o += &format!("{:>12} │{:>11} {:>10}{:>9.2}{:>8.3}  {:>11} {:>11}\n", nm, g(beta[a]), g(se), t, t_p(t, dfr), g(beta[a] - tc * se), g(beta[a] + tc * se)); }
        Ok(o + &format!("{}┴{}\n", line(13), line(64)))
    }

    fn correlate(&self, rest: &str) -> Result<String, String> {
        let (vl, cond) = split_if(rest); let vs = self.varlist(&vl, true)?;
        let rows: Vec<usize> = self.rows(&cond)?.into_iter().filter(|&i| vs.iter().all(|&j| !self.data.num(j, i).is_nan())).collect();
        let cols: Vec<Vec<f64>> = vs.iter().map(|&j| self.col(j, &rows)).collect();
        let r = |a: &[f64], b: &[f64]| { let n = a.len() as f64; let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
            let c: f64 = a.iter().zip(b).map(|(x, y)| (x - ma) * (y - mb)).sum(); c / (a.iter().map(|x| (x - ma).powi(2)).sum::<f64>().sqrt() * b.iter().map(|y| (y - mb).powi(2)).sum::<f64>().sqrt()) };
        let mut o = format!("(obs={})\n\n{:>13}│{}\n{}┼{}\n", rows.len(), "", vs.iter().map(|&j| format!("{:>10}", self.data.vars[j].name)).collect::<String>(), line(13), line(vs.len() * 10));
        for a in 0..vs.len() { o += &format!("{:>12} │{}\n", self.data.vars[vs[a]].name, (0..=a).map(|b| format!("{:>10.4}", r(&cols[a], &cols[b]))).collect::<String>()); }
        Ok(o)
    }

    fn ttest(&self, rest: &str) -> Result<String, String> {
        // ttest var == value   |   ttest var, by(group)
        let (r, opts) = split_opts(rest);
        let stats = |x: &[f64]| { let n = x.len() as f64; let m = x.iter().sum::<f64>() / n; let v = x.iter().map(|a| (a - m).powi(2)).sum::<f64>() / (n - 1.0); (n, m, v) };
        if let Some(g) = opts.strip_prefix("by(").and_then(|s| s.strip_suffix(')')) {
            let (j, gj) = (self.varlist(&r, true)?[0], self.data.find(g.trim()).ok_or("group variable not found")?);
            let mut lv: Vec<String> = (0..self.data.nobs()).map(|i| self.data.cell(gj, i)).filter(|s| s != ".").collect(); lv.sort(); lv.dedup();
            if lv.len() != 2 { return Err("more than 2 groups found, only 2 allowed".into()) }
            let grp = |l: &str| -> Vec<f64> { (0..self.data.nobs()).filter(|&i| self.data.cell(gj, i) == l).map(|i| self.data.num(j, i)).filter(|v| !v.is_nan()).collect() };
            let ((n1, m1, v1), (n2, m2, v2)) = (stats(&grp(&lv[0])), stats(&grp(&lv[1])));
            let df = n1 + n2 - 2.0; let sp = ((n1 - 1.0) * v1 + (n2 - 1.0) * v2) / df; let se = (sp * (1.0 / n1 + 1.0 / n2)).sqrt(); let t = (m1 - m2) / se;
            return Ok(format!("\nTwo-sample t test with equal variances\n{}\n   Group │   Obs      Mean   Std. dev.\n{:>8} │{:>6}{:>10.4}{:>12.4}\n{:>8} │{:>6}{:>10.4}{:>12.4}\n{}\n    diff = mean({}) - mean({})          t = {:>8.4}\n    H0: diff = 0         degrees of freedom = {}\n    Pr(|T| > |t|) = {:.4}\n", line(40), lv[0], n1, m1, v1.sqrt(), lv[1], n2, m2, v2.sqrt(), line(40), lv[0], lv[1], t, df, t_p(t, df)));
        }
        let (a, b) = r.split_once("==").ok_or("syntax: ttest var == value  or  ttest var, by(group)")?;
        let j = self.varlist(a.trim(), true)?[0]; let mu: f64 = b.trim().parse().map_err(|_| "value must be a number")?;
        let x: Vec<f64> = self.col(j, &(0..self.data.nobs()).collect::<Vec<_>>()).into_iter().filter(|v| !v.is_nan()).collect();
        let (n, m, v) = stats(&x); let t = (m - mu) / (v / n).sqrt();
        Ok(format!("\nOne-sample t test\n   Variable │ Obs  Mean  Std. dev.\n{:>12} │{:>5}{:>10.4}{:>10.4}\n    mean = mean({})   t = {:.4}\n    H0: mean = {}   degrees of freedom = {}\n    Pr(|T| > |t|) = {:.4}\n", self.data.vars[j].name, n, m, v.sqrt(), self.data.vars[j].name, t, fmt_num(mu), n - 1.0, t_p(t, n - 1.0)))
    }

    fn generate(&mut self, rest: &str, replace: bool) -> Result<String, String> {
        let (r, cond) = split_if(rest); let (name, expr) = r.split_once('=').ok_or("syntax: generate newvar = expression")?; let name = name.trim().to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') { return Err(format!("{name} invalid name")); }
        let exists = self.data.vars.iter().position(|v| v.name == name);
        if replace && exists.is_none() { return Err(format!("variable {name} not found")); }
        if !replace && exists.is_some() { return Err(format!("variable {name} already defined")); }
        let n = self.data.nobs(); if n == 0 && !replace { return Err("no observations".into()) }
        let mut vals = vec![]; let mut changed = 0usize; let mut missing = 0usize;
        for i in 0..n { let take = match &cond { Some(c) => eval(&self.data, c, i)?.n() != 0.0, None => true };
            vals.push(if take { Some(eval(&self.data, expr, i)?) } else { None }); }
        let is_str = vals.iter().flatten().any(|v| matches!(v, V::S(_)));
        let new = if let Some(j) = exists { self.data.vars[j].data.clone() } else if is_str { Col::Str(vec![String::new(); n]) } else { Col::Num(vec![f64::NAN; n]) };
        let new = match new {
            Col::Num(mut x) => { for (i, v) in vals.iter().enumerate() { if let Some(v) = v { let y = v.n(); if !(x[i] == y || (x[i].is_nan() && y.is_nan())) { changed += 1; } x[i] = y; } if x[i].is_nan() { missing += 1 } } Col::Num(x) }
            Col::Str(mut x) => { for (i, v) in vals.iter().enumerate() { if let Some(V::S(s)) = v { if &x[i] != s { changed += 1; } x[i] = s.clone(); } } Col::Str(x) }
        };
        match exists { Some(j) => self.data.vars[j].data = new, None => self.data.vars.push(Var { name, label: String::new(), data: new }) }
        self.dirty = true;
        Ok(if replace { format!("({changed} real changes made)\n") } else if missing > 0 { format!("({missing} missing values generated)\n") } else { String::new() })
    }

    fn dropkeep(&mut self, rest: &str, keep: bool) -> Result<String, String> {
        if let Some(c) = rest.strip_prefix("if ") {
            let sel = self.rows(&Some(c.to_string()))?; let n = self.data.nobs();
            let k: Vec<bool> = (0..n).map(|i| sel.contains(&i) == keep).collect(); let dropped = k.iter().filter(|x| !**x).count();
            for v in &mut self.data.vars { match &mut v.data { Col::Num(x) => { let mut it = k.iter(); x.retain(|_| *it.next().unwrap()) } Col::Str(x) => { let mut it = k.iter(); x.retain(|_| *it.next().unwrap()) } } }
            self.dirty = true; return Ok(format!("({dropped} observations deleted)\n"));
        }
        let vs = self.varlist(rest, false)?; let n = self.data.vars.len();
        let mut i = 0; self.data.vars.retain(|_| { i += 1; vs.contains(&(i - 1)) == keep }); self.dirty = true;
        let _ = n; Ok(String::new())
    }

    fn sort(&mut self, rest: &str) -> Result<String, String> {
        let vs = self.varlist(rest, false)?; let mut idx: Vec<usize> = (0..self.data.nobs()).collect();
        let d = &self.data;
        idx.sort_by(|&a, &b| { for &j in &vs { let o = match &d.vars[j].data { Col::Num(x) => { let f = |v: f64| if v.is_nan() { f64::INFINITY } else { v }; f(x[a]).partial_cmp(&f(x[b])).unwrap() } Col::Str(x) => x[a].cmp(&x[b]) }; if o.is_ne() { return o; } } std::cmp::Ordering::Equal });
        for v in &mut self.data.vars { v.data = match &v.data { Col::Num(x) => Col::Num(idx.iter().map(|&i| x[i]).collect()), Col::Str(x) => Col::Str(idx.iter().map(|&i| x[i].clone()).collect()) } }
        self.dirty = true; Ok(String::new())
    }
}

fn invert(mut a: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    let n = a.len(); let mut inv: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| (i == j) as i32 as f64).collect()).collect();
    for c in 0..n {
        let p = (c..n).max_by(|&x, &y| a[x][c].abs().partial_cmp(&a[y][c].abs()).unwrap())?; if a[p][c].abs() < 1e-12 { return None; }
        a.swap(c, p); inv.swap(c, p); let d = a[c][c];
        for j in 0..n { a[c][j] /= d; inv[c][j] /= d; }
        for r in 0..n { if r != c { let f = a[r][c]; for j in 0..n { a[r][j] -= f * a[c][j]; inv[r][j] -= f * inv[c][j]; } } }
    }
    Some(inv)
}

pub const HELP: &str = "\nCommands (type in the Command box, press Enter):\n  sysuse cars                    load the built-in sample data\n  describe                       list variables\n  summarize [vars] [if], detail  summary statistics\n  list [vars] [if]               show observations\n  count [if]                     count observations\n  tabulate v1 [v2] [, chi2]      frequency / cross tables\n  correlate [vars]               correlation matrix\n  regress y x1 x2 ... [if]       linear regression (OLS)\n  ttest v == #  |  ttest v, by(g) t tests\n  generate new = expr [if]       create a variable\n  replace var = expr [if]        change a variable\n  drop/keep vars | if cond       remove variables or observations\n  sort vars, rename old new, label variable v \"text\"\n  display expr, clear, help\nUse File ▸ Open CSV to import your own data.\n";

/// at most ~10 characters, 7 significant digits
fn g(x: f64) -> String { let a = x.abs(); if a >= 1e7 || (a < 1e-4 && a > 0.0) { format!("{:.3e}", x) } else { let d = 6i32.saturating_sub(if a >= 1.0 { a.log10().floor() as i32 } else { 0 }).max(0) as usize; format!("{:.*}", d, x) } }

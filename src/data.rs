// Dataset storage, CSV I/O, statistics helpers.
use crate::expr::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone)]
pub enum Col {
    Num(Vec<f64>),
    Str(Vec<String>),
}

#[derive(Clone)]
pub struct Var {
    pub name: String,
    pub label: String,
    /// Shared, so copying a dataset is cheap; `Arc::make_mut` copies a column only when it is edited.
    pub col: Arc<Col>,
}
impl Var {
    pub fn value(&self, r: usize) -> Value {
        match &*self.col {
            Col::Num(v) => Value::Num(v[r]),
            Col::Str(v) => Value::Str(v[r].clone()),
        }
    }
    pub fn is_str(&self) -> bool {
        matches!(*self.col, Col::Str(_))
    }
    pub fn type_name(&self) -> String {
        match &*self.col {
            // Stata storage types (owner: Stata names, R underneath). Whole numbers get the smallest
            // Stata integer type that holds them; others are double (R keeps every number as double).
            Col::Num(v) => {
                let whole = v.iter().all(|x| x.is_nan() || x.fract() == 0.0);
                let (lo, hi) = v.iter().filter(|x| !x.is_nan()).fold((0.0_f64, 0.0_f64), |(a, b), &x| (a.min(x), b.max(x)));
                if !whole { "double" } else if lo >= -127.0 && hi <= 100.0 { "byte" } else if lo >= -32767.0 && hi <= 32740.0 { "int" } else if lo >= -2147483647.0 && hi <= 2147483620.0 { "long" } else { "double" }.into()
            }
            Col::Str(v) => format!("str{}", v.iter().map(|s| s.len()).max().unwrap_or(1).max(1)),
        }
    }
    pub fn cell(&self, r: usize) -> String {
        match &*self.col {
            Col::Num(v) => fmt_g(v[r]),
            Col::Str(v) => v[r].clone(),
        }
    }
    pub fn nums(&self) -> Option<&Vec<f64>> {
        if let Col::Num(v) = &*self.col { Some(v) } else { None }
    }
}

#[derive(Clone, Default)]
pub struct Dataset {
    pub vars: Vec<Var>,
    pub label: String,
    pub path: String,
    /// Edited since it was opened or saved.
    pub changed: bool,
    /// Edited since R last had this copy.
    pub stale: bool,
    /// While `by group:` runs: each row's group, as (first row, number of rows).
    pub by: Option<Arc<Vec<(usize, usize)>>>,
}

impl Dataset {
    /// Call after every edit: the file and R's copy are now out of date.
    pub fn touch(&mut self) { self.changed = true; self.stale = true; }
    pub fn nobs(&self) -> usize {
        self.vars.first().map(|v| match &*v.col { Col::Num(x) => x.len(), Col::Str(x) => x.len() }).unwrap_or(0)
    }
    /// Exact name, or unique unambiguous abbreviation (Stata allows abbreviations).
    pub fn find(&self, name: &str) -> Option<usize> {
        if let Some(i) = self.vars.iter().position(|v| v.name == name) {
            return Some(i);
        }
        let m: Vec<usize> = (0..self.vars.len()).filter(|&i| self.vars[i].name.starts_with(name)).collect();
        if m.len() == 1 { Some(m[0]) } else { None }
    }
    /// Expand a varlist (names, abbreviations, wildcards *, ranges a-b). Empty = all.
    pub fn varlist(&self, toks: &[String]) -> Result<Vec<usize>, String> {
        if toks.is_empty() || toks == ["_all"] {
            return Ok((0..self.vars.len()).collect());
        }
        let mut out = vec![];
        for t in toks {
            if t.contains('*') {
                let p = t.replace('*', "");
                let (pre, suf) = if t.starts_with('*') { ("", p.as_str()) } else { (p.as_str(), "") };
                let hits: Vec<usize> = (0..self.vars.len())
                    .filter(|&i| { let n = &self.vars[i].name; n.starts_with(pre) && n.ends_with(suf) })
                    .collect();
                if hits.is_empty() { return Err(format!("variable {t} not found")); }
                out.extend(hits);
            } else if let Some((a, b)) = t.split_once('-') {
                let a = self.find(a).ok_or(format!("variable {a} not found"))?;
                let b = self.find(b).ok_or(format!("variable {b} not found"))?;
                out.extend(a.min(b)..=a.max(b));
            } else {
                out.push(self.find(t).ok_or(format!("variable {t} not found"))?);
            }
        }
        Ok(out)
    }
    pub fn keep_rows(&mut self, keep: &[bool]) {
        for v in &mut self.vars {
            match Arc::make_mut(&mut v.col) {
                Col::Num(x) => { let mut i = 0; x.retain(|_| { i += 1; keep[i - 1] }); }
                Col::Str(x) => { let mut i = 0; x.retain(|_| { i += 1; keep[i - 1] }); }
            }
        }
    }
    pub fn reorder(&mut self, idx: &[usize]) {
        for v in &mut self.vars {
            v.col = match &*v.col {
                Col::Num(x) => Col::Num(idx.iter().map(|&i| x[i]).collect()),
                Col::Str(x) => Col::Str(idx.iter().map(|&i| x[i].clone()).collect()),
            }.into();
        }
    }
}

pub fn valid_name(n: &str) -> bool {
    let mut c = n.chars();
    matches!(c.next(), Some(ch) if ch.is_alphabetic() || ch == '_') && n.chars().all(|ch| ch.is_alphanumeric() || ch == '_') && n.len() <= 32
}

/// Stata-like %9.0g-ish display of numbers.
pub fn fmt_g(x: f64) -> String {
    if x.is_nan() {
        return ".".into();
    }
    if x.fract() == 0.0 && x.abs() < 1e9 {
        return format!("{}", x as i64);
    }
    let a = x.abs();
    if a >= 1e7 || a < 1e-4 {
        return format!("{:.3e}", x);
    }
    let s = format!("{:.*}", (6 - a.log10().floor() as i32).clamp(0, 7) as usize, x);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

/// A value shown with a Stata format: `%9.2f`, `%-10s`, `%12.0fc`, `%9.0g`, `%8.3e`, `%05.0f`.
pub fn format_as(format: &str, v: &Value) -> Result<String, String> {
    let bad = || format!("invalid format {format}");
    let f = format.trim().strip_prefix('%').ok_or_else(bad)?;
    let (left, f) = f.strip_prefix('-').map_or((false, f), |r| (true, r));
    let split = f.find(|c: char| c.is_ascii_alphabetic()).ok_or_else(bad)?;
    let (size, kind) = f.split_at(split);
    let (w, d) = size.split_once('.').unwrap_or((size, "0"));
    let (width, digits): (usize, usize) = (if w.is_empty() { 0 } else { w.parse().map_err(|_| bad())? }, d.parse().map_err(|_| bad())?);
    if width > 300 || digits > 30 { return Err(bad()); }
    let mut s = match v {
        Value::Str(s) => s.clone(),
        Value::Num(x) if x.is_nan() => ".".into(),
        Value::Num(x) => match kind {
            "f" | "fc" => format!("{x:.digits$}"),
            "e" => { let t = format!("{x:.digits$e}"); let (m, e) = t.split_once('e').unwrap_or((&t, "0")); let e: i32 = e.parse().unwrap_or(0); format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs()) }
            "g" | "gc" => if width == 0 { fmt_g(*x) } else if width >= 16 { format!("{x}") } else { fw(*x, width).trim().to_string() },
            _ => return Err(bad()),
        },
    };
    if kind.ends_with('c') && matches!(v, Value::Num(_)) { s = with_commas(&s); }
    if w.starts_with('0') && s.len() < width { let (sign, body) = s.strip_prefix('-').map_or(("", s.as_str()), |b| ("-", b)); return Ok(format!("{sign}{body:0>n$}", n = width - sign.len())); }
    Ok(if left { format!("{s:<width$}") } else { format!("{s:>width$}") })
}
fn with_commas(s: &str) -> String {
    let start = usize::from(s.starts_with('-'));
    let end = s.find(['.', 'e']).unwrap_or(s.len());
    let mut out = s[..start].to_string();
    for (i, c) in s[start..end].chars().enumerate() { if i > 0 && (end - start - i).is_multiple_of(3) { out.push(','); } out.push(c); }
    out + &s[end..]
}

/// Fixed-width number for result tables (like %9.0g, max `w` chars).
pub fn fw(x: f64, w: usize) -> String {
    if x.is_nan() {
        return format!("{:>w$}", ".");
    }
    let mut s = fmt_g(x);
    if s.len() > w {
        for p in (0..7).rev() {
            s = format!("{:.p$}", x);
            if s.len() <= w { break; }
        }
        if s.len() > w { s = format!("{:.2e}", x); }
    }
    format!("{s:>w$}")
}

/// Split CSV text into rows of cells. Quoted cells may hold separators, quotes and line breaks;
/// spaces around unquoted cells are dropped. Blank lines are skipped.
pub fn parse_csv(text: &str, sep: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted, mut inside) = (vec![], vec![], String::new(), false, false);
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    let end = |cell: &mut String, quoted: &mut bool| { let c = std::mem::take(cell); if std::mem::take(quoted) { c } else { c.trim().to_string() } };
    loop {
        match it.next() {
            Some('"') if inside => if it.peek() == Some(&'"') { cell.push('"'); it.next(); } else { inside = false; },
            Some(c) if inside => cell.push(c),
            Some('"') if cell.trim().is_empty() => { cell.clear(); inside = true; quoted = true; }
            Some(c) if c == sep => row.push(end(&mut cell, &mut quoted)),
            Some('\r') if it.peek() == Some(&'\n') => {}
            Some(c) if c != '\n' => cell.push(c),
            last => {
                if !row.is_empty() || quoted || !cell.trim().is_empty() {
                    row.push(end(&mut cell, &mut quoted));
                    rows.push(std::mem::take(&mut row));
                }
                cell.clear();
                if last.is_none() { return rows; }
            }
        }
    }
}

pub fn read_csv(path: &str) -> Result<Dataset, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("file {path} could not be opened ({e})"))?;
    let sep = if path.ends_with(".tsv") || path.ends_with(".txt") { '\t' } else { ',' };
    let mut rows = parse_csv(&text, sep);
    if rows.is_empty() { return Err("file is empty".into()); }
    let header = rows.remove(0);
    let mut ds = Dataset { path: path.into(), ..Default::default() };
    for (j, h) in header.iter().enumerate() {
        let mut name: String = h.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        if name.is_empty() || !valid_name(&name) { name = format!("v{}", j + 1); }
        while ds.vars.iter().any(|v| v.name == name) { name.push('_'); }
        let numeric = rows.iter().filter_map(|r| r.get(j)).all(|c| c.is_empty() || c == "." || c.parse::<f64>().is_ok());
        ds.vars.push(Var { name, label: h.clone(), col: column(&rows, j, numeric).into() });
    }
    Ok(ds)
}

fn column(rows: &[Vec<String>], j: usize, numeric: bool) -> Col {
    let cells = rows.iter().map(|r| r.get(j).map(String::as_str).unwrap_or(""));
    if numeric { Col::Num(cells.map(|c| c.parse().unwrap_or(f64::NAN)).collect()) } else { Col::Str(cells.map(String::from).collect()) }
}

/// The active dataset as R wrote it (`pelican_view`): names, labels and types come from R, so
/// nothing is guessed. `info`: (name, label, number of value labels, is a number).
pub fn read_view(path: &str, info: Vec<(String, String, usize, bool)>) -> Result<Dataset, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    // one number column: a missing value is a blank line, which is a row here
    let rows = if info.len() == 1 && info[0].3 { text.lines().skip(1).map(|l| parse_csv(l, ',').pop().unwrap_or_else(|| vec![String::new()])).collect() } else { let mut r = parse_csv(&text, ','); if !r.is_empty() { r.remove(0); } r };
    let vars = info.into_iter().enumerate().map(|(j, (name, label, _, num))| Var { name, label, col: column(&rows, j, num).into() }).collect();
    Ok(Dataset { vars, ..Default::default() })
}

pub fn write_csv(ds: &Dataset, path: &str) -> Result<(), String> {
    let mut s = ds.vars.iter().map(|v| v.name.clone()).collect::<Vec<_>>().join(",");
    s.push('\n');
    for r in 0..ds.nobs() {
        for (j, v) in ds.vars.iter().enumerate() {
            if j > 0 { s.push(','); }
            match &*v.col {
                Col::Num(x) => if !x[r].is_nan() { s.push_str(&x[r].to_string()); },
                Col::Str(x) => if x[r].contains([',', '"', '\n', '\r']) || x[r].trim() != x[r] { s.push_str(&format!("\"{}\"", x[r].replace('"', "\"\""))); } else { s.push_str(&x[r]); },
            }
        }
        s.push('\n');
    }
    std::fs::write(path, s).map_err(|e| e.to_string())
}

// ---------- random numbers (xorshift) ----------
// One seed for the whole app, not per thread: commands run on worker threads.
static SEED: AtomicU64 = AtomicU64::new(0x2545F4914F6CDD1D);
pub fn set_seed(s: u64) {
    SEED.store(s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407) | 1, Ordering::Relaxed);
}
pub fn rand01() -> f64 {
    let mut x = SEED.load(Ordering::Relaxed);
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    SEED.store(x, Ordering::Relaxed);
    (x >> 11) as f64 / (1u64 << 53) as f64
}
pub fn randn() -> f64 {
    let (u, v) = (rand01().max(1e-300), rand01());
    (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
}

/// Built-in example dataset (synthetic, invented car-style data).
pub fn example_cars() -> Dataset {
    set_seed(12345);
    let makes = ["Avalon", "Brisk", "Cobalt", "Dune", "Ember", "Falcon", "Glade", "Harbor", "Iris", "Juniper", "Kestrel", "Lumen", "Meridian", "Nimbus", "Orbit", "Pioneer", "Quarry", "Ridge", "Summit", "Tundra", "Umbra", "Vista", "Willow", "Xenon", "Yonder", "Zephyr"];
    let n = 74;
    let (mut make, mut price, mut mpg, mut weight, mut length, mut foreign, mut rep) = (vec![], vec![], vec![], vec![], vec![], vec![], vec![]);
    for i in 0..n {
        let f = if rand01() < 0.3 { 1.0 } else { 0.0 };
        let w = ((if f == 1.0 { 2300.0 } else { 3300.0 }) + 600.0 * randn()).clamp(1700.0, 4900.0).round();
        let m = (45.0 - 0.0065 * w + 2.5 * randn() + 2.0 * f).clamp(12.0, 41.0).round();
        let p = (1500.0 + 1.6 * w + 2500.0 * f + 1800.0 * randn()).clamp(3200.0, 15900.0).round();
        let l = (80.0 + 0.033 * w + 6.0 * randn()).round();
        let r = if rand01() < 0.07 { f64::NAN } else { (3.0 + f + randn()).round().clamp(1.0, 5.0) };
        make.push(format!("{} {}", makes[i % makes.len()], ["LX", "GT", "Sport", "Classic"][i / makes.len() % 4]));
        price.push(p); mpg.push(m); weight.push(w); length.push(l); foreign.push(f); rep.push(r);
    }
    let v = |n: &str, l: &str, c: Col| Var { name: n.into(), label: l.into(), col: c.into() };
    Dataset {
        label: "Example car data (synthetic)".into(),
        path: "example cars".into(),
        changed: false,
        stale: false,
        by: None,
        vars: vec![
            v("make", "Make and model", Col::Str(make)),
            v("price", "Price", Col::Num(price)),
            v("mpg", "Mileage (mpg)", Col::Num(mpg)),
            v("rep", "Repair record", Col::Num(rep)),
            v("weight", "Weight (lbs.)", Col::Num(weight)),
            v("length", "Length (in.)", Col::Num(length)),
            v("foreign", "Car origin (0=domestic, 1=foreign)", Col::Num(foreign)),
        ],
    }
}

// ---------- statistics ----------
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    // Stata's default (summarize, detail) definition: average at exact boundaries.
    let n = sorted.len();
    if n == 0 { return f64::NAN; }
    // FUN_100812b60: P = p·n/100; exact when the remainder of p·n by 100 is ~0.
    let np = n as f64 * p / 100.0;
    let i = np.floor() as usize;
    if (p * n as f64 - 100.0 * np.floor()).abs() < 1e-9 && i > 0 {
        if i >= n { sorted[n - 1] } else { (sorted[i - 1] + sorted[i]) / 2.0 }
    } else {
        sorted[i.min(n - 1)]
    }
}

fn ln_gamma(x: f64) -> f64 {
    let g = [76.18009172947146, -86.50532032941677, 24.01409824083091, -1.231739572450155, 0.1208650973866179e-2, -0.5395239384953e-5];
    let mut y = x;
    let t = x + 5.5 - (x + 0.5) * (x + 5.5).ln();
    let mut s = 1.000000000190015;
    for c in g { y += 1.0; s += c / y; }
    -t + (2.5066282746310005 * s / x).ln()
}
fn betacf(a: f64, b: f64, x: f64) -> f64 {
    let (qab, qap, qam) = (a + b, a + 1.0, a - 1.0);
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < 1e-300 { d = 1e-300; }
    d = 1.0 / d;
    let mut h = d;
    for m in 1..300 {
        let m = m as f64;
        let m2 = 2.0 * m;
        let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d; if d.abs() < 1e-300 { d = 1e-300; }
        c = 1.0 + aa / c; if c.abs() < 1e-300 { c = 1e-300; }
        d = 1.0 / d; h *= d * c;
        let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d; if d.abs() < 1e-300 { d = 1e-300; }
        c = 1.0 + aa / c; if c.abs() < 1e-300 { c = 1e-300; }
        d = 1.0 / d;
        let del = d * c; h *= del;
        if (del - 1.0).abs() < 3e-14 { break; }
    }
    h
}
pub fn ibeta(a: f64, b: f64, x: f64) -> f64 {
    if x <= 0.0 { return 0.0; }
    if x >= 1.0 { return 1.0; }
    let bt = (ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln()).exp();
    if x < (a + 1.0) / (a + b + 2.0) { bt * betacf(a, b, x) / a } else { 1.0 - bt * betacf(b, a, 1.0 - x) / b }
}
/// Two-sided p-value for t with df.
pub fn t_p2(t: f64, df: f64) -> f64 {
    ibeta(df / 2.0, 0.5, df / (df + t * t))
}
/// Upper tail of F(d1,d2).
pub fn f_upper(f: f64, d1: f64, d2: f64) -> f64 {
    if f <= 0.0 { return 1.0; }
    ibeta(d2 / 2.0, d1 / 2.0, d2 / (d2 + d1 * f))
}
/// Upper tail of gamma(a); worked out directly when it is small, so tiny p-values keep their digits.
fn gamma_upper(a: f64, x: f64) -> f64 {
    if x <= 0.0 { return 1.0; }
    if x < a + 1.0 {
        let (mut ap, mut sum) = (a, 1.0 / a);
        let mut del = sum;
        for _ in 0..500 { ap += 1.0; del *= x / ap; sum += del; if del.abs() < sum.abs() * 1e-15 { break; } }
        1.0 - sum * (-x + a * x.ln() - ln_gamma(a)).exp()
    } else {
        let mut b = x + 1.0 - a; let mut c = 1e300; let mut d = 1.0 / b; let mut h = d;
        for i in 1..500 {
            let an = -(i as f64) * (i as f64 - a); b += 2.0;
            d = an * d + b; if d.abs() < 1e-300 { d = 1e-300; }
            c = b + an / c; if c.abs() < 1e-300 { c = 1e-300; }
            d = 1.0 / d; let del = d * c; h *= del;
            if (del - 1.0).abs() < 1e-15 { break; }
        }
        (-x + a * x.ln() - ln_gamma(a)).exp() * h
    }
}
/// Upper tail of chi-square(df).
pub fn chi2_upper(x: f64, df: f64) -> f64 {
    gamma_upper(df / 2.0, x / 2.0)
}
/// Inverse t (two-sided 95% etc.) by bisection: returns t with P(|T|>t)=p.
/// The z value with probability `p` below it (Acklam's approximation, then one Halley step).
pub fn inv_normal(p: f64) -> f64 {
    if !(p > 0.0 && p < 1.0) { return f64::NAN; }
    if p > 0.5 { return -inv_normal(1.0 - p); }
    let poly = |c: &[f64], x: f64| c.iter().fold(0.0, |s, c| s * x + c);
    let x = if p < 0.02425 {
        let q = (-2.0 * p.ln()).sqrt();
        poly(&[-7.784894002430293e-03, -3.223964580411365e-01, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783], q)
            / poly(&[7.784695709041462e-03, 3.224671290700398e-01, 2.445134137142996, 3.754408661907416, 1.0], q)
    } else {
        let q = p - 0.5;
        let r = q * q;
        q * poly(&[-3.969683028665376e+01, 2.209460984245205e+02, -2.759285104469687e+02, 1.383_577_518_672_69e2, -3.066479806614716e+01, 2.506628277459239], r)
            / poly(&[-5.447609879822406e+01, 1.615858368580409e+02, -1.556989798598866e+02, 6.680131188771972e+01, -1.328068155288572e+01, 1.0], r)
    };
    let below = { let half = chi2_upper(x * x, 1.0) / 2.0; if x > 0.0 { 1.0 - half } else { half } };
    let u = (below - p) * (2.0 * std::f64::consts::PI).sqrt() * (x * x / 2.0).exp();
    x - u / (1.0 + x * u / 2.0)
}
pub fn inv_t2(p: f64, df: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 1000.0);
    for _ in 0..200 {
        let m = (lo + hi) / 2.0;
        if t_p2(m, df) > p { lo = m } else { hi = m }
    }
    (lo + hi) / 2.0
}

/// Invert a symmetric matrix by Gauss–Jordan; None if singular.
pub fn invert(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    let mut m: Vec<Vec<f64>> = a.iter().enumerate().map(|(i, r)| {
        let mut r = r.clone();
        r.extend((0..n).map(|j| if i == j { 1.0 } else { 0.0 }));
        r
    }).collect();
    for c in 0..n {
        let p = (c..n).max_by(|&x, &y| m[x][c].abs().partial_cmp(&m[y][c].abs()).unwrap())?;
        if m[p][c].abs() < 1e-12 * (1.0 + m[p][c].abs()) { return None; }
        m.swap(c, p);
        let d = m[c][c];
        for v in &mut m[c] { *v /= d; }
        for r in 0..n {
            if r != c {
                let f = m[r][c];
                if f != 0.0 { for k in 0..2 * n { m[r][k] -= f * m[c][k]; } }
            }
        }
    }
    Some(m.into_iter().map(|r| r[n..].to_vec()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_cells() {
        let rows = parse_csv("a, b ,c\r\n\"x, \"\"y\"\"\nz\",  2 ,\" keep \"\n\n1,,", ',');
        assert_eq!(rows, vec![vec!["a", "b", "c"], vec!["x, \"y\"\nz", "2", " keep "], vec!["1", "", ""]]);
    }
}

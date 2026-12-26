// Small expression language for generate/replace/if, Stata-like syntax.
use crate::data::Dataset;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Str(String),
}
impl Value {
    pub fn num(&self) -> f64 {
        match self {
            Value::Num(x) => *x,
            Value::Str(_) => f64::NAN,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Id(String),
    Op(String),
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = vec![];
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && i + 1 < c.len() && c[i + 1].is_ascii_digit()) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.' || c[i] == 'e' && i + 1 < c.len() && (c[i + 1].is_ascii_digit() || c[i + 1] == '-')) {
                if c[i] == 'e' {
                    i += 1;
                }
                i += 1;
            }
            let t: String = c[st..i].iter().collect();
            out.push(Tok::Num(t.parse().map_err(|_| format!("invalid number {t}"))?));
        } else if ch == '.' {
            out.push(Tok::Num(f64::NAN));
            i += 1;
        } else if ch == '"' {
            let st = i + 1;
            i += 1;
            while i < c.len() && c[i] != '"' {
                i += 1;
            }
            out.push(Tok::Str(c[st..i.min(c.len())].iter().collect()));
            i += 1;
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Id(c[st..i].iter().collect()));
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            if ["==", "!=", "~=", "<=", ">="].contains(&two.as_str()) {
                out.push(Tok::Op(two.replace('~', "!")));
                i += 2;
            } else if "+-*/^()<>&|!~,[]".contains(ch) {
                out.push(Tok::Op(if ch == '~' { "!".into() } else { ch.to_string() }));
                i += 1;
            } else {
                return Err(format!("unexpected character '{ch}'"));
            }
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub enum Expr {
    Lit(Value),
    Var(usize),
    N,  // _n
    NN, // _N
    Un(String, Box<Expr>),
    Bin(String, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    /// `x[_n-1]`: the value in another observation.
    At(usize, Box<Expr>),
    /// Values worked out for every observation first (running sums).
    Column(std::sync::Arc<Vec<f64>>),
}

struct P<'a> {
    t: Vec<Tok>,
    i: usize,
    ds: &'a Dataset,
}

impl P<'_> {
    fn peek_op(&self) -> Option<&str> {
        match self.t.get(self.i) {
            Some(Tok::Op(o)) => Some(o),
            _ => None,
        }
    }
    fn bin(&mut self, level: usize) -> Result<Expr, String> {
        const LV: [&[&str]; 5] = [&["|"], &["&"], &["==", "!=", "<", ">", "<=", ">="], &["+", "-"], &["*", "/"]];
        if level == LV.len() {
            return self.unary();
        }
        let mut l = self.bin(level + 1)?;
        while let Some(o) = self.peek_op() {
            if LV[level].contains(&o) {
                let o = o.to_string();
                self.i += 1;
                let r = self.bin(level + 1)?;
                l = Expr::Bin(o, Box::new(l), Box::new(r));
            } else {
                break;
            }
        }
        Ok(l)
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if let Some(o) = self.peek_op() {
            if o == "-" || o == "!" {
                let o = o.to_string();
                self.i += 1;
                return Ok(Expr::Un(o, Box::new(self.unary()?)));
            }
            if o == "+" {
                self.i += 1;
                return self.unary();
            }
        }
        self.power()
    }
    fn power(&mut self) -> Result<Expr, String> {
        let b = self.atom()?;
        if self.peek_op() == Some("^") {
            self.i += 1;
            let e = self.unary()?;
            return Ok(Expr::Bin("^".into(), Box::new(b), Box::new(e)));
        }
        Ok(b)
    }
    fn atom(&mut self) -> Result<Expr, String> {
        let t = self.t.get(self.i).cloned().ok_or("unexpected end of expression")?;
        self.i += 1;
        match t {
            Tok::Num(x) => Ok(Expr::Lit(Value::Num(x))),
            Tok::Str(s) => Ok(Expr::Lit(Value::Str(s))),
            Tok::Op(o) if o == "(" => {
                let e = self.bin(0)?;
                if self.peek_op() != Some(")") {
                    return Err("unmatched (".into());
                }
                self.i += 1;
                Ok(e)
            }
            Tok::Id(id) => {
                if self.peek_op() == Some("(") {
                    self.i += 1;
                    let mut args = vec![];
                    if self.peek_op() != Some(")") {
                        loop {
                            args.push(self.bin(0)?);
                            match self.peek_op() {
                                Some(",") => self.i += 1,
                                Some(")") => break,
                                _ => return Err("expected ) after arguments".into()),
                            }
                        }
                    }
                    self.i += 1;
                    return Ok(Expr::Call(id.to_lowercase(), args));
                }
                match id.as_str() {
                    "_n" => Ok(Expr::N),
                    "_N" => Ok(Expr::NN),
                    "_pi" => Ok(Expr::Lit(Value::Num(std::f64::consts::PI))),
                    _ => {
                        let i = self.ds.find(&id).ok_or(format!("variable {id} not found"))?;
                        if self.peek_op() != Some("[") { return Ok(Expr::Var(i)); }
                        self.i += 1;
                        let at = self.bin(0)?;
                        if self.peek_op() != Some("]") { return Err("missing ]".into()); }
                        self.i += 1;
                        Ok(Expr::At(i, Box::new(at)))
                    }
                }
            }
            Tok::Op(o) => Err(format!("unexpected '{o}'")),
        }
    }
}

pub fn parse(s: &str, ds: &Dataset) -> Result<Expr, String> {
    let mut p = P { t: lex(s)?, i: 0, ds };
    let e = p.bin(0)?;
    if p.i != p.t.len() {
        return Err("invalid syntax".into());
    }
    Ok(e)
}

/// Work out running sums, `sum(x)`, before the rows are read one by one. `used`: the rows that count.
pub fn prepare(e: Expr, ds: &Dataset, used: Option<&[bool]>) -> Result<Expr, String> {
    Ok(match e {
        Expr::Call(f, args) if f == "sum" && args.len() == 1 => {
            let x = prepare(args.into_iter().next().unwrap(), ds, used)?;
            let mut total = 0.0;
            let mut out = Vec::with_capacity(ds.nobs());
            for r in 0..ds.nobs() {
                if group(ds, r).0 == r { total = 0.0; }
                let v = if used.is_none_or(|u| u[r]) { eval(&x, ds, r)?.num() } else { f64::NAN };
                if !v.is_nan() { total += v; }
                out.push(total);
            }
            Expr::Column(out.into())
        }
        Expr::Call(f, args) => Expr::Call(f, args.into_iter().map(|a| prepare(a, ds, used)).collect::<Result<_, _>>()?),
        Expr::Un(o, a) => Expr::Un(o, Box::new(prepare(*a, ds, used)?)),
        Expr::Bin(o, a, c) => Expr::Bin(o, Box::new(prepare(*a, ds, used)?), Box::new(prepare(*c, ds, used)?)),
        Expr::At(i, a) => Expr::At(i, Box::new(prepare(*a, ds, used)?)),
        e => e,
    })
}

/// The `by` group of a row: its first row and its size (the whole dataset without `by`).
fn group(ds: &Dataset, row: usize) -> (usize, usize) {
    ds.by.as_ref().and_then(|g| g.get(row).copied()).unwrap_or((0, ds.nobs()))
}
/// A value, or missing when there is no such row.
fn cell(ds: &Dataset, var: usize, row: Option<usize>) -> Value {
    let v = &ds.vars[var];
    match row.filter(|r| *r < ds.nobs()) { Some(r) => v.value(r), None if v.is_str() => Value::Str(String::new()), None => Value::Num(f64::NAN) }
}

fn b(x: bool) -> Value {
    Value::Num(if x { 1.0 } else { 0.0 })
}

pub fn eval(e: &Expr, ds: &Dataset, row: usize) -> Result<Value, String> {
    Ok(match e {
        Expr::Lit(v) => v.clone(),
        Expr::Var(i) => cell(ds, *i, Some(row)),
        Expr::At(i, at) => {
            let (first, size) = group(ds, row);
            let k = eval(at, ds, row)?.num();
            cell(ds, *i, (k >= 1.0 && k <= size as f64).then(|| first + k as usize - 1))
        }
        Expr::Column(x) => Value::Num(x.get(row).copied().unwrap_or(f64::NAN)),
        Expr::N => Value::Num((row - group(ds, row).0) as f64 + 1.0),
        Expr::NN => Value::Num(group(ds, row).1 as f64),
        Expr::Un(o, a) => {
            let x = eval(a, ds, row)?.num();
            if o == "-" { Value::Num(-x) } else { b(x == 0.0) }
        }
        Expr::Bin(o, l, r) => {
            let (l, r) = (eval(l, ds, row)?, eval(r, ds, row)?);
            if let (Value::Str(a), Value::Str(c)) = (&l, &r) {
                return Ok(match o.as_str() {
                    "+" => Value::Str(format!("{a}{c}")),
                    "==" => b(a == c),
                    "!=" => b(a != c),
                    "<" => b(a < c),
                    ">" => b(a > c),
                    "<=" => b(a <= c),
                    ">=" => b(a >= c),
                    _ => return Err("type mismatch".into()),
                });
            }
            if matches!(l, Value::Str(_)) || matches!(r, Value::Str(_)) {
                return Err("type mismatch".into());
            }
            let (a, c) = (l.num(), r.num());
            // Stata: missing (.) compares greater than every number.
            let cmp = |a: f64, c: f64| -> std::cmp::Ordering {
                match (a.is_nan(), c.is_nan()) {
                    (true, true) => std::cmp::Ordering::Equal,
                    (true, false) => std::cmp::Ordering::Greater,
                    (false, true) => std::cmp::Ordering::Less,
                    _ => a.partial_cmp(&c).unwrap(),
                }
            };
            use std::cmp::Ordering::*;
            match o.as_str() {
                "+" => Value::Num(a + c),
                "-" => Value::Num(a - c),
                "*" => Value::Num(a * c),
                "/" => Value::Num(if c == 0.0 { f64::NAN } else { a / c }),
                "^" => Value::Num(a.powf(c)),
                "==" => b(cmp(a, c) == Equal),
                "!=" => b(cmp(a, c) != Equal),
                "<" => b(cmp(a, c) == Less),
                ">" => b(cmp(a, c) == Greater),
                "<=" => b(cmp(a, c) != Greater),
                ">=" => b(cmp(a, c) != Less),
                "&" => b(a != 0.0 && c != 0.0),
                "|" => b(a != 0.0 || c != 0.0),
                _ => return Err(format!("unknown operator {o}")),
            }
        }
        Expr::Call(f, args) => {
            let v: Vec<Value> = args.iter().map(|a| eval(a, ds, row)).collect::<Result<_, _>>()?;
            let x = v.first().map(|x| x.num()).unwrap_or(f64::NAN);
            let n = |r: f64| Value::Num(if r.is_finite() { r } else { f64::NAN });
            let least = |k: usize| if v.len() < k { Err(format!("{f}() needs {k} argument{}", if k == 1 { "" } else { "s" })) } else { Ok(()) };
            let arg = |i: usize| v.get(i).map_or(f64::NAN, |x| x.num());
            let text = |i: usize| match v.get(i) { Some(Value::Str(s)) => Ok(s.as_str()), _ => Err("type mismatch".to_string()) };
            if !matches!(f.as_str(), "runiform" | "rnormal") { least(1)?; }
            match f.as_str() {
                "ln" | "log" => n(x.ln()),
                "log10" => n(x.log10()),
                "exp" => n(x.exp()),
                "sqrt" => n(x.sqrt()),
                "abs" => n(x.abs()),
                "round" => {
                    let u = v.get(1).map(|u| u.num()).unwrap_or(1.0);
                    n((x / u).round() * u)
                }
                "floor" => n(x.floor()),
                "ceil" => n(x.ceil()),
                "int" => n(x.trunc()),
                "mod" => n(x - arg(1) * (x / arg(1)).floor()),
                "sign" => n(if x.is_nan() { x } else if x == 0.0 { 0.0 } else { x.signum() }),
                "sin" => n(x.sin()), "cos" => n(x.cos()), "tan" => n(x.tan()), "atan" => n(x.atan()),
                "logit" => n((x / (1.0 - x)).ln()),
                "invlogit" => n(1.0 / (1.0 + (-x).exp())),
                "inrange" => {
                    least(3)?;
                    if v.iter().all(|a| matches!(a, Value::Str(_))) { return Ok(b(text(0)? >= text(1)? && text(0)? <= text(2)?)); }
                    // a missing limit means no limit on that side
                    b(!x.is_nan() && (arg(1).is_nan() || x >= arg(1)) && (arg(2).is_nan() || x <= arg(2)))
                }
                "inlist" => b(v[1..].iter().any(|a| match (a, &v[0]) { (Value::Num(a), Value::Num(c)) => a == c || a.is_nan() && c.is_nan(), (a, c) => a == c })),
                "normal" => n(if x.is_nan() { x } else { let half = crate::data::chi2_upper(x * x, 1.0) / 2.0; if x > 0.0 { 1.0 - half } else { half } }),
                "invnormal" => n(crate::data::inv_normal(x)),
                "chi2tail" => n(crate::data::chi2_upper(arg(1), x)),
                "ttail" => n({ let half = crate::data::t_p2(arg(1), x) / 2.0; if arg(1) >= 0.0 { half } else { 1.0 - half } }),
                "ftail" => n(crate::data::f_upper(arg(2), x, arg(1))),
                "invttail" => n(if arg(1) <= 0.5 { crate::data::inv_t2(2.0 * arg(1), x) } else { -crate::data::inv_t2(2.0 * (1.0 - arg(1)), x) }),
                "substr" => {
                    let c: Vec<char> = text(0)?.chars().collect();
                    let from = if arg(1) < 0.0 { c.len() as f64 + arg(1) } else { arg(1) - 1.0 };
                    let len = if arg(2).is_nan() { c.len() } else { arg(2).max(0.0) as usize };
                    Value::Str(if from < 0.0 || from.is_nan() { String::new() } else { c.into_iter().skip(from as usize).take(len).collect() })
                }
                "strpos" => Value::Num(text(0)?.find(text(1)?).map_or(0.0, |k| text(0).unwrap()[..k].chars().count() as f64 + 1.0)),
                "subinstr" => { let times = arg(3); Value::Str(if times.is_nan() { text(0)?.replace(text(1)?, text(2)?) } else { text(0)?.replacen(text(1)?, text(2)?, times.max(0.0) as usize) }) }
                "trim" | "strtrim" => Value::Str(text(0)?.trim().to_string()),
                "word" => { let k = arg(1); let w: Vec<&str> = text(0)?.split_whitespace().collect(); let at = if k < 0.0 { w.len() as f64 + k } else { k - 1.0 }; Value::Str(if at >= 0.0 { w.get(at as usize).map_or(String::new(), |s| s.to_string()) } else { String::new() }) }
                "wordcount" => Value::Num(text(0)?.split_whitespace().count() as f64),
                "missing" | "mi" => b(v.iter().any(|v| match v { Value::Num(x) => x.is_nan(), Value::Str(s) => s.is_empty() })),
                "runiform" => Value::Num(crate::data::rand01()),
                "rnormal" => {
                    let (m, s) = (v.first().map(|x| x.num()).unwrap_or(0.0), v.get(1).map(|x| x.num()).unwrap_or(1.0));
                    Value::Num(m + s * crate::data::randn())
                }
                "string" | "strofreal" => Value::Str(match v.get(1) { Some(Value::Str(fmt)) => crate::data::format_as(fmt, &v[0])?.trim().to_string(), _ => crate::data::fmt_g(x) }),
                "real" => match &v[0] { Value::Str(s) => n(s.trim().parse().unwrap_or(f64::NAN)), o => o.clone() },
                "strlen" | "length" => match &v[0] { Value::Str(s) => Value::Num(s.chars().count() as f64), _ => return Err("type mismatch".into()) },
                "upper" | "lower" | "strupper" | "strlower" => match &v[0] {
                    Value::Str(s) => Value::Str(if f.ends_with("upper") { s.to_uppercase() } else { s.to_lowercase() }),
                    _ => return Err("type mismatch".into()),
                },
                "cond" => {
                    least(3)?;
                    if x != 0.0 { v[1].clone() } else { v[2].clone() }
                }
                "max" | "min" => {
                    let it = v.iter().map(|x| x.num()).filter(|x| !x.is_nan());
                    n(if f == "max" { it.fold(f64::NAN, f64::max) } else { it.fold(f64::NAN, f64::min) })
                }
                _ => return Err(format!("unknown function {f}()")),
            }
        }
    })
}

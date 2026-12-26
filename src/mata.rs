//! A Mata subset (phase H): our own translator from Mata to R. R does the maths; the functions it
//! calls are in runtime/pelican/mata.R (`mata.rows`, `m_mul` ...). Structures, classes and general
//! pointers are not supported; the translator says so.
use crate::commands::{Interp, Kind, Out};
use crate::expr::Value;

#[derive(Clone, Debug, PartialEq)]
enum T { Num(String), Str(String), Id(String), Op(&'static str), End, Eof }

/// Longest first, so `:==` is not read as `:=` `=`.
const OPS: [&str; 54] = [":==", ":!=", ":>=", ":<=", "==", "!=", ">=", "<=", "&&", "||", "++", "--", "::", "..", "[|", "|]", ":+", ":-", ":*", ":/", ":^", ":>", ":<", ":&", ":|",
    "+", "-", "*", "/", "^", "=", "<", ">", "&", "|", "!", "'", ",", "\\", "(", ")", "[", "]", "{", "}", "?", ":", ";", "#", "->", "~", "@", "%", "$"];

fn lex(s: &str) -> Result<Vec<T>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i, mut depth): (Vec<T>, usize, i32) = (vec![], 0, 0);
    while i < c.len() {
        let ch = c[i];
        if ch == '\n' || ch == ';' {
            // a line goes on after an operator and inside brackets; `;` always ends (or parts a for)
            let goes_on = ch == '\n' && (depth > 0 || matches!(out.last(), Some(T::Op(o)) if !["++", "--", "'", ")", "]", "|]", "{", "}"].contains(o)));
            if ch == ';' && depth > 0 { out.push(T::Op(";")); } else if !goes_on { out.push(T::End); }
            i += 1;
        } else if ch.is_whitespace() { i += 1; }
        else if ch.is_ascii_digit() || ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit()) && !(i > 0 && c[i - 1] == '.') {
            let start = i;
            while i < c.len() && c[i].is_ascii_digit() { i += 1; }
            if c.get(i) == Some(&'.') && c.get(i + 1) != Some(&'.') { i += 1; while i < c.len() && c[i].is_ascii_digit() { i += 1; } }
            if matches!(c.get(i), Some('e' | 'E')) {
                let k = i + 1 + usize::from(matches!(c.get(i + 1), Some('+' | '-')));
                if c.get(k).is_some_and(|d| d.is_ascii_digit()) { i = k; while i < c.len() && c[i].is_ascii_digit() { i += 1; } }
            }
            out.push(T::Num(c[start..i].iter().collect()));
        } else if ch == '"' {
            let end = (i + 1..c.len()).find(|&k| c[k] == '"' || c[k] == '\n').filter(|&k| c[k] == '"').ok_or("a text has no closing \"")?;
            out.push(T::Str(c[i + 1..end].iter().collect()));
            i = end + 1;
        } else if ch.is_alphabetic() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') { i += 1; }
            out.push(T::Id(c[start..i].iter().collect()));
        } else if ch == '.' && c.get(i + 1) != Some(&'.') { out.push(T::Num("NA".into())); i += 1; }
        else {
            let op = OPS.iter().find(|o| o.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x))).ok_or_else(|| format!("mata: unexpected {ch}"))?;
            match *op { "(" | "[" | "[|" => depth += 1, ")" | "]" | "|]" => depth -= 1, _ => {} }
            out.push(T::Op(op));
            i += op.chars().count();
        }
    }
    out.extend([T::End, T::Eof]);
    Ok(out)
}

/// What an expression reads, when a value can be put there: a variable, or part of one (subscripts as R code).
#[derive(Clone)]
enum Place { Var(String), Part(String, String) }
struct Ex { code: String, place: Option<Place> }
impl From<String> for Ex { fn from(code: String) -> Self { Ex { code, place: None } } }

struct P { t: Vec<T>, i: usize, loops: usize }

const LEVELS: [&[(&str, &str)]; 13] = [
    &[("\\", "m_rows")], &[("::", "m_down")], &[(",", "m_cols")], &[("..", "m_across")],
    &[(":|", "m_c_or"), ("|", "m_or"), ("||", "m_or")], &[(":&", "m_c_and"), ("&", "m_and"), ("&&", "m_and")],
    &[(":==", "m_c_eq"), (":!=", "m_c_ne"), (":>=", "m_c_ge"), (":<=", "m_c_le"), (":>", "m_c_gt"), (":<", "m_c_lt")],
    &[("==", "m_eq"), ("!=", "m_ne"), (">=", "m_ge"), ("<=", "m_le"), (">", "m_gt"), ("<", "m_lt")],
    &[(":+", "m_c_add"), (":-", "m_c_sub")], &[("+", "m_add"), ("-", "m_minus")],
    &[(":*", "m_c_mul"), (":/", "m_c_div")], &[("*", "m_mul"), ("/", "m_div"), ("#", "m_kron")],
    &[],
];
const ELEMENT: [&str; 7] = ["real", "string", "numeric", "transmorphic", "complex", "pointer", "void"];
const SHAPE: [&str; 5] = ["scalar", "matrix", "vector", "rowvector", "colvector"];

fn var(n: &str) -> String { format!("`v.{n}`") }

impl P {
    fn at(&self, op: &str) -> bool { matches!(&self.t[self.i], T::Op(o) if *o == op) }
    fn take(&mut self, op: &str) -> bool { let yes = self.at(op); self.i += usize::from(yes); yes }
    fn need(&mut self, op: &str) -> Result<(), String> { if self.take(op) { Ok(()) } else { Err(format!("mata: {op} expected{}", self.near())) } }
    fn near(&self) -> String { match &self.t[self.i] { T::End | T::Eof => " at the end of the line".into(), T::Num(s) | T::Id(s) => format!(" before {s}"), T::Str(s) => format!(" before \"{s}\""), T::Op(o) => format!(" before {o}") } }
    fn word(&self) -> Option<&str> { if let T::Id(s) = &self.t[self.i] { Some(s) } else { None } }
    fn take_word(&mut self, w: &str) -> bool { let yes = self.word() == Some(w); self.i += usize::from(yes); yes }
    fn name(&mut self) -> Result<String, String> { let n = self.word().map(String::from).ok_or_else(|| format!("mata: name expected{}", self.near()))?; self.i += 1; Ok(n) }
    fn skip_ends(&mut self) { while self.t[self.i] == T::End { self.i += 1; } }

    // ---- expressions. `comma`: a comma joins columns (not in arguments and subscripts)
    fn expr(&mut self, comma: bool) -> Result<Ex, String> {
        let left = self.level(0, comma)?;
        if self.take("=") {
            let value = self.expr(comma)?.code;
            return Ok(match left.place {
                Some(Place::Var(n)) => Ex { code: format!("({} <- {value})", var(&n)), place: Some(Place::Var(n)) },
                Some(Place::Part(n, at)) => format!("({0} <- m_put({0}, {value}, {at}))", var(&n)).into(),
                None => return Err("mata: the left side of = must be a variable".into()),
            });
        }
        if self.take("?") {
            let yes = self.expr(comma)?.code;
            self.need(":")?;
            let no = self.expr(comma)?.code;
            return Ok(format!("(if (m_true({})) {yes} else {no})", left.code).into());
        }
        Ok(left)
    }
    fn level(&mut self, k: usize, comma: bool) -> Result<Ex, String> {
        if k == LEVELS.len() - 1 { return self.unary(); }
        let mut left = self.level(k + 1, comma)?;
        loop {
            let T::Op(o) = &self.t[self.i] else { return Ok(left) };
            let Some((_, f)) = LEVELS[k].iter().find(|(op, _)| op == o && (comma || *o != ",")) else { return Ok(left) };
            self.i += 1;
            let right = self.level(k + 1, comma)?.code;
            // the right side of & and | is only read when it is needed
            left = format!("{f}({}, {right})", left.code).into();
        }
    }
    fn unary(&mut self) -> Result<Ex, String> {
        for (op, f) in [("-", "m_neg"), ("!", "m_not")] { if self.take(op) { return Ok(format!("{f}({})", self.unary()?.code).into()); } }
        if self.take("+") { return self.unary(); }
        for (op, by) in [("++", "1"), ("--", "-1")] {
            if self.take(op) { let Some(Place::Var(n)) = self.postfix()?.place else { return Err(format!("mata: {op} needs a variable")) }; return Ok(format!("({0} <- m_add({0}, {by}))", var(&n)).into()); }
        }
        if self.take("&") {
            let n = self.name()?;
            self.need("(").and_then(|_| self.need(")")).map_err(|_| "mata: & works only for a function, as in &f()".to_string())?;
            return Ok(format!("`mata.{n}`").into());
        }
        if self.at("*") { return Err("mata: pointers are not supported".into()); }
        let base = self.postfix()?;
        for (op, f) in [("^", "m_pow"), (":^", "m_c_pow")] { if self.take(op) { return Ok(format!("{f}({}, {})", base.code, self.unary()?.code).into()); } }
        Ok(base)
    }
    fn postfix(&mut self) -> Result<Ex, String> {
        let mut e = self.atom()?;
        loop {
            if self.take("'") { e = format!("m_t({})", e.code).into(); }
            else if self.take("[|") {
                let range = self.expr(true)?.code;
                self.need("|]")?;
                e = self.part(e, format!("block = {range}"));
            } else if self.take("[") {
                let mut at = vec![self.subscript()?];
                if self.take(",") { at.push(self.subscript()?); }
                self.need("]")?;
                e = self.part(e, at.join(", "));
            } else if self.at("->") { return Err("mata: structures are not supported".into()); }
            else if self.at("++") || self.at("--") {
                let by = if self.take("++") { 1 } else { self.i += 1; -1 };
                let Some(Place::Var(n)) = e.place else { return Err("mata: ++ needs a variable".into()) };
                e = format!("m_minus({0} <- m_add({0}, {by}), {by})", var(&n)).into();
            } else { return Ok(e); }
        }
    }
    fn part(&self, e: Ex, at: String) -> Ex {
        let place = match &e.place { Some(Place::Var(n)) => Some(Place::Part(n.clone(), at.clone())), _ => None };
        Ex { code: format!("m_get({}, {at})", e.code), place }
    }
    /// A subscript; `.` or nothing means all.
    fn subscript(&mut self) -> Result<String, String> {
        if self.at(",") || self.at("]") { return Ok("NULL".into()); }
        if self.t[self.i] == T::Num("NA".into()) && matches!(&self.t[self.i + 1], T::Op("," | "]")) { self.i += 1; return Ok("NULL".into()); }
        Ok(self.expr(false)?.code)
    }
    fn atom(&mut self) -> Result<Ex, String> {
        let t = self.t[self.i].clone();
        self.i += 1;
        match t {
            T::Num(n) => Ok(if n == "NA" { "NA_real_".to_string() } else { n }.into()),
            T::Str(s) => Ok(crate::rcmd::quote(&s).into()),
            T::Op("(") => { let e = self.expr(true)?.code; self.need(")")?; Ok(format!("({e})").into()) }
            T::Id(n) if self.take("(") => {
                let mut args = vec![];
                while !self.take(")") {
                    if self.at(",") { args.push("NA_real_".to_string()); } else { args.push(self.expr(false)?.code); }
                    if !self.take(",") { self.need(")")?; break; }
                }
                Ok(format!("`mata.{n}`({})", args.join(", ")).into())
            }
            T::Id(n) => Ok(Ex { code: var(&n), place: Some(Place::Var(n)) }),
            _ => { self.i -= 1; Err(format!("mata: value expected{}", self.near())) }
        }
    }

    // ---- statements
    /// `real scalar`, `string rowvector`, `void` ...: the element type and the shape.
    fn declared(&mut self) -> Result<Option<(String, String)>, String> {
        let Some(w) = self.word().map(String::from) else { return Ok(None) };
        if ["struct", "class"].contains(&w.as_str()) { return Err(format!("mata: {w} is not supported")); }
        let element = ELEMENT.contains(&w.as_str());
        if !element && !SHAPE.contains(&w.as_str()) || matches!(self.t[self.i + 1], T::Op("=" | "[")) { return Ok(None); }
        self.i += 1;
        if w == "pointer" && self.take("(") { while !self.take(")") { if self.t[self.i] == T::Eof { return Err("mata: ) expected".into()); } self.i += 1; } }
        if !element { return Ok(Some(("transmorphic".into(), w))); }
        let shape = self.word().filter(|s| SHAPE.contains(s)).map(String::from);
        self.i += usize::from(shape.is_some());
        Ok(Some((w, shape.unwrap_or_else(|| "matrix".into()))))
    }
    fn function(&mut self) -> Result<String, String> {
        let n = self.name()?;
        self.need("(")?;
        let (mut params, mut start, mut optional) = (vec![], vec![], false);
        while !self.take(")") {
            if self.take("|") { optional = true; continue; }
            let kind = self.declared()?.unwrap_or(("transmorphic".into(), "matrix".into()));
            let p = var(&self.name()?);
            start.push(if optional { format!("if (missing({p})) {p} <- m_default(\"{}\", \"{}\")", kind.0, kind.1) } else { format!("force({p})") });
            params.push(p);
            if !self.take(",") && !self.at("|") { self.need(")")?; break; }
        }
        self.skip_ends();
        if !self.at("{") { return Err(format!("mata: {{ expected after {n}()")); }
        let body = self.statement()?;
        Ok(format!("`mata.{n}` <- function({}) {{\nm_given <- nargs()\n{}\non.exit(m_back(sys.call(), environment(), parent.frame()))\n{body}\ninvisible(NULL)\n}}", params.join(", "), start.join("\n")))
    }
    fn condition(&mut self) -> Result<String, String> { self.need("(")?; let e = self.expr(true)?.code; self.need(")")?; Ok(format!("m_true({e})")) }
    fn body(&mut self) -> Result<String, String> { self.skip_ends(); self.statement() }

    fn statement(&mut self) -> Result<String, String> {
        if self.take("{") {
            let mut out = vec![];
            loop {
                self.skip_ends();
                if self.take("}") { return Ok(format!("{{\n{}\n}}", out.join("\n"))); }
                if self.t[self.i] == T::Eof { return Err("mata: } missing".into()); }
                out.push(self.statement()?);
            }
        }
        self.loops += 1;
        let first = format!(".first{}", self.loops);
        if self.take_word("if") {
            let test = self.condition()?;
            let yes = self.body()?;
            let back = self.i;
            self.skip_ends();
            if self.take_word("else") { return Ok(format!("if ({test}) {{ {yes} }} else {{ {} }}", self.body()?)); }
            self.i = back;
            return Ok(format!("if ({test}) {{ {yes} }}"));
        }
        if self.take_word("while") { let test = self.condition()?; return Ok(format!("while ({test}) {{ {} }}", self.body()?)); }
        if self.take_word("do") {
            let body = self.body()?;
            self.skip_ends();
            if !self.take_word("while") { return Err("mata: do { } needs while ( )".into()); }
            let test = self.condition()?;
            return Ok(format!("{first} <- TRUE\nwhile ({{ go <- {first} || {test}; {first} <- FALSE; go }}) {{ {body} }}"));
        }
        if self.take_word("for") {
            self.need("(")?;
            let mut part = |me: &mut Self, end: &str| -> Result<String, String> {
                let mut out = vec![];
                while !me.take(end) { out.push(me.expr(false)?.code); if !me.take(",") { me.need(end)?; break; } }
                Ok(out.join("; "))
            };
            let (start, test, step) = (part(self, ";")?, part(self, ";")?, part(self, ")")?);
            let test = if test.is_empty() { "TRUE".into() } else { format!("m_true({test})") };
            // the step runs before the next test, also after `continue`
            return Ok(format!("{start}\n{first} <- TRUE\nwhile ({{ if (!{first}) {{ {step} }}; {first} <- FALSE; {test} }}) {{ {} }}", self.body()?));
        }
        if self.take_word("break") { return Ok("break".into()); }
        if self.take_word("continue") { return Ok("next".into()); }
        if self.take_word("return") {
            if self.t[self.i] == T::End || self.at("}") { return Ok("return(invisible(NULL))".into()); }
            self.need("(")?;
            if self.take(")") { return Ok("return(invisible(NULL))".into()); }
            let e = self.expr(true)?.code;
            self.need(")")?;
            return Ok(format!("return({e})"));
        }
        if self.word() == Some("function") && matches!(self.t[self.i + 1], T::Id(_)) { self.i += 1; return self.function(); }
        if let Some((element, shape)) = self.declared()? {
            self.take_word("function");
            if matches!((&self.t[self.i], &self.t[self.i + 1]), (T::Id(_), T::Op("("))) { return self.function(); }
            let mut out = vec![];
            loop { out.push(format!("{} <- m_default(\"{element}\", \"{shape}\")", var(&self.name()?))); if !self.take(",") { break; } }
            return self.ended(out.join("\n"));
        }
        // name(args) { ... } without a type is a function too
        if matches!((&self.t[self.i], &self.t[self.i + 1]), (T::Id(_), T::Op("("))) {
            let (mut k, mut depth) = (self.i + 1, 0);
            loop { match &self.t[k] { T::Op("(") => depth += 1, T::Op(")") => { depth -= 1; if depth == 0 { break; } } T::Eof => break, _ => {} } k += 1; }
            while matches!(self.t.get(k + 1), Some(T::End)) { k += 1; }
            if matches!(self.t.get(k + 1), Some(T::Op("{"))) { return self.function(); }
        }
        let quiet = matches!((&self.t[self.i], &self.t[self.i + 1]), (T::Op("++" | "--"), _) | (T::Id(_), T::Op("++" | "--")));
        let before = self.i;
        let e = self.expr(true)?;
        // `x = 1` prints nothing; a value alone is shown
        let assigns = quiet || { let mut depth = 0; self.t[before..self.i].iter().any(|t| { match t { T::Op("(" | "[" | "[|") => depth += 1, T::Op(")" | "]" | "|]") => depth -= 1, _ => {} } depth == 0 && *t == T::Op("=") }) };
        self.ended(if assigns { format!("invisible({})", e.code) } else { format!("m_show({})", e.code) })
    }
    fn ended(&mut self, code: String) -> Result<String, String> {
        if self.at("}") || self.t[self.i] == T::Eof || self.t[self.i] == T::End { self.i += usize::from(self.t[self.i] == T::End); Ok(code) } else { Err(format!("mata: end of line expected{}", self.near())) }
    }
}

/// Mata code as R code, one R expression for each statement.
pub fn to_r(code: &str) -> Result<String, String> {
    let mut p = P { t: lex(code)?, i: 0, loops: 0 };
    let mut out = vec![];
    loop {
        p.skip_ends();
        if p.t[p.i] == T::Eof { return Ok(out.join("\n")); }
        out.push(p.statement()?);
    }
}

impl Interp {
    /// `mata: ...` or the lines between `mata` and `end`.
    pub fn mata(&mut self, code: &str, o: &mut Out) -> Result<(), String> {
        let code = self.expand(code)?;
        if code.trim() == "clear" { return self.in_mata("m_clear()", o); }
        let r = to_r(&code)?;
        self.in_mata(&format!("m_run({})", crate::rcmd::quote_lines(&r)), o)
    }
    /// `matrix A = exp`, `matrix list A`, `matrix drop A`.
    pub fn matrix(&mut self, rest: &str, o: &mut Out) -> Result<(), String> {
        let rest = rest.trim().strip_prefix("define ").unwrap_or(rest).trim();
        let (word, names) = rest.split_once(' ').unwrap_or((rest, ""));
        if (word == "list" || word == "l") && !names.trim_start().starts_with('=') { return self.in_mata(&format!("m_list({})", crate::rcmd::quote(names.trim())), o); }
        if word == "drop" { return self.in_mata(&format!("m_drop({})", crate::rcmd::quote(names.trim())), o); }
        let (name, value) = rest.split_once('=').ok_or("syntax: matrix A = (1, 2 \\ 3, 4), matrix list A, matrix drop A")?;
        if !crate::data::valid_name(name.trim()) { return Err(format!("{} invalid name", name.trim())); }
        let mut p = P { t: lex(value)?, i: 0, loops: 0 };
        let e = p.expr(true)?.code;
        p.ended(String::new())?;
        self.in_mata(&format!("m_define({}, {})", crate::rcmd::quote(name.trim()), crate::rcmd::quote_lines(&e)), o)
    }
    /// Run R code that can read and set macros, scalars, stored results and the dataset.
    fn in_mata(&mut self, code: &str, o: &mut Out) -> Result<(), String> {
        let state = self.mata_state();
        let has_data = !self.ds.vars.is_empty();
        let r = if has_data { self.r_with_data() } else { self.r_session() }.ok_or("mata needs R (Settings → Runtime)")?;
        r.eval(&format!("pelican_before <- pelican_data\nm_state <- {state}"))?;
        let text = r.eval(code);
        let changes = r.eval("m_changes()").unwrap_or_default();
        // what was set before an error stays set, as in Mata
        for l in changes.lines() {
            let mut f = l.splitn(4, '\u{1f}');
            let (Some(kind), Some(name), Some(form), Some(v)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
            self.ado_set(kind, name, if form == "n" { Value::Num(v.parse().unwrap_or(f64::NAN)) } else { Value::Str(v.to_string()) });
        }
        self.take_r_data()?;
        o.lines.extend(text?.lines().map(|l| (Kind::Text, l.to_string())));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matrix_ops() {
        assert_eq!(to_r("A = (1,2\\3,4)").unwrap(), "invisible((`v.A` <- (m_rows(m_cols(1, 2), m_cols(3, 4)))))");
        assert_eq!(to_r("A*b' + 2^-1").unwrap(), "m_show(m_add(m_mul(`v.A`, m_t(`v.b`)), m_pow(2, m_neg(1))))");
        assert_eq!(to_r("x = X[.,2] :/ 3").unwrap(), "invisible((`v.x` <- m_c_div(m_get(`v.X`, NULL, 2), 3)))");
        assert_eq!(to_r("i++; X[i,1] = .").unwrap(), "invisible(m_minus(`v.i` <- m_add(`v.i`, 1), 1))\ninvisible((`v.X` <- m_put(`v.X`, NA_real_, `v.i`, 1)))");
        assert!(to_r("real scalar f(real scalar x, | y) {\n return(x)\n}").unwrap().starts_with("`mata.f` <- function(`v.x`, `v.y`) {"));
        assert!(to_r("1..3").unwrap().contains("m_across(1, 3)"));
        for bad in ["(1,2", "struct a {", "x = *p", "1 2", "for (i=1;i<2;i++) {", "p->x", "\"abc"] { assert!(to_r(bad).is_err(), "{bad}"); }
    }

    /// Runs do-file lines in the app; gives the scalars it kept.
    fn run(code: &str) -> (Interp, std::collections::BTreeMap<String, f64>) {
        let mut it = Interp::new();
        let out = it.run(code);
        assert!(it.r_running().is_some(), "needs the private R");
        for (k, l) in &out.lines { assert!(*k != Kind::Err, "{l}\n{}", out.lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n")); }
        let s = it.ado.scalars();
        (it, s)
    }
    fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} is not {b}"); }

    /// Needs R.
    #[test]
    #[ignore]
    fn st_functions() {
        let (it, s) = run(r#"sysuse
summarize bwt
local who me
matrix M = (1, 2 \ 3, 4)
mata
st_view(y=., ., "bwt")
X = st_data(., ("lwt", "age"), "smoke")
st_numscalar("n_smoke", rows(X))
st_numscalar("mean_y", mean(y))
st_numscalar("same", mean(y) == st_numscalar("r(mean)"))
st_local("who", st_local("who") + " too")
st_store(., st_addvar("double", "bwt_kg"), y/1000)
st_matrix("M2", st_matrix("M")*2)
void twice(real matrix A, | real scalar by) {
    real scalar i
    if (args() < 2) by = 2
    for (i=1; i<=rows(A); i++) {
        if (i == 2) continue
        A[i,.] = A[i,.]*by
    }
}
B = (1,2\3,4\5,6)
twice(B)
st_numscalar("byref", sum(B))
end
scalar long = length("`who'")
summarize bwt_kg
scalar kg = r(mean)
matrix D = M2'
mata: st_numscalar("d12", st_matrix("D")[1,2])
regress bwt age
mata: st_numscalar("b_age", st_matrix("e(b)")[1,1])
scalar b2 = _b[age]"#);
        near(s["n_smoke"], 74.0); near(s["same"], 1.0); near(s["kg"], s["mean_y"] / 1000.0); near(s["byref"], 2.0 + 4.0 + 7.0 + 22.0);
        near(s["long"], 6.0); near(s["d12"], 6.0); near(s["b_age"], s["b2"]);
        assert!(it.ds.changed);
    }

    #[test]
    #[ignore]
    fn linear_algebra() {
        let (_, s) = run(r#"mata
A = (4,2,0\2,5,1\0,1,3)
st_numscalar("inv", mreldif(invsym(A)*A, I(3)) < 1e-12)
G = cholesky(A)
st_numscalar("chol", mreldif(G*G', A) < 1e-12 & G[1,2] == 0)
C = (1,1\1,1)
st_numscalar("sing", sum(invsym(C)) == 1)
st_numscalar("bad", missing(cholesky((1,2\2,1))) > 0)
st_numscalar("det", det(A))
symeigen(A, V=., L=.)
st_numscalar("eig", sum(L))
st_numscalar("solve", mreldif(A*lusolve(A, (1\2\3)), (1\2\3)) < 1e-12)
st_numscalar("sorted", sort((3,1\1,2\2,9), 1)[1,2])
i = 0
do {
    i++
} while (i < 5)
st_numscalar("i", i)
s = i > 3 ? "big" : "small"
st_numscalar("s", s == "big")
end"#);
        for k in ["inv", "chol", "sing", "bad", "solve", "s"] { assert_eq!(s[k], 1.0, "{k}"); }
        near(s["det"], 4.0 * 14.0 - 2.0 * 6.0); near(s["eig"], 12.0); near(s["sorted"], 2.0); near(s["i"], 5.0);
        let mut it = Interp::new();
        assert!(it.run("mata: (1,2)*(3,4)").lines.last().unwrap().1.contains("conformability"));
        assert!(it.run("mata: nothere").lines.last().unwrap().1.contains("nothere not found"));
        assert!(it.run("mata: nofun(1)").lines.last().unwrap().1.contains("nofun() not found"));
    }

    /// Logit by maximum likelihood three ways: optimize, moptimize and the logit command.
    #[test]
    #[ignore]
    fn optimize() {
        let (_, s) = run(r#"sysuse
quietly logit low age smoke
scalar b1 = _b[age]
scalar se1 = _se[age]
scalar ll = e(ll)
mata
void ll_logit(real scalar todo, real rowvector b, real colvector y, real matrix X, lnf, g, H) {
    real colvector xb
    xb = X*b'
    lnf = sum(y:*xb - ln(1 :+ exp(xb)))
}
void peak(todo, p, v, g, H) {
    v = -(p[1]-3)^2 - 2*(p[2]+1)^2
}
S = optimize_init()
optimize_init_evaluator(S, &peak())
optimize_init_params(S, (0,0))
p = optimize(S)
st_numscalar("p1", p[1])
st_numscalar("p2", p[2])
st_numscalar("v", optimize_result_value(S))
y = st_data(., "low")
X = st_data(., "age smoke"), J(rows(y), 1, 1)
T = optimize_init()
optimize_init_evaluator(T, &ll_logit())
optimize_init_argument(T, 1, y)
optimize_init_argument(T, 2, X)
optimize_init_params(T, J(1, 3, 0))
b = optimize(T)
st_numscalar("b2", b[1])
st_numscalar("ll2", optimize_result_value(T))
st_numscalar("se2", sqrt(optimize_result_V(T)[1,1]))
void lf(transmorphic M, real rowvector b, real colvector lnf) {
    real colvector xb, y
    xb = moptimize_util_xb(M, b, 1)
    y = moptimize_util_depvar(M, 1)
    lnf = y:*xb - ln(1 :+ exp(xb))
}
M = moptimize_init()
moptimize_init_evaluator(M, &lf())
moptimize_init_evaluatortype(M, "lf")
moptimize_init_depvar(M, 1, "low")
moptimize_init_eq_indepvars(M, 1, "age smoke")
moptimize(M)
st_numscalar("b3", moptimize_result_coefs(M)[1])
end"#);
        near(s["p1"], 3.0); near(s["p2"], -1.0); near(s["v"], 0.0);
        near(s["b2"], s["b1"]); near(s["ll2"], s["ll"]); near(s["b3"], s["b1"]);
        assert!((s["se2"] / s["se1"] - 1.0).abs() < 1e-4, "{} {}", s["se2"], s["se1"]);
    }
}

//! Commands that R answers (phase E): `runtime/pelican/*.R` has one function per command. This file
//! turns a parsed line into the R call and takes back the printed table, the stored results and,
//! when the command changed it, the dataset. A new command needs one line here and its R function.
use crate::commands::{Interp, Parsed};
use crate::expr::Value;

/// Name, shortest abbreviation.
const COMMANDS: [(&str, usize); 58] = [
    ("summarize", 2), ("tabstat", 6), ("ci", 2), ("codebook", 8), ("misstable", 5), ("tabulate", 2), ("correlate", 3), ("pwcorr", 5),
    ("spearman", 8), ("cc", 2), ("cs", 2), ("regress", 3), ("logit", 4), ("logistic", 5), ("probit", 4), ("poisson", 4), ("predict", 4),
    ("test", 2), ("testparm", 5), ("lincom", 6), ("margins", 7), ("estat", 5), ("ttest", 5), ("prtest", 6), ("sdtest", 6), ("oneway", 3),
    ("ranksum", 4), ("signrank", 5), ("kwallis", 7), ("swilk", 5), ("stset", 5), ("sts", 3), ("stcox", 5), ("merge", 3), ("append", 3),
    ("reshape", 7), ("collapse", 8), ("contract", 8), ("expand", 6), ("recode", 6), ("encode", 6), ("decode", 6), ("destring", 6),
    ("tostring", 6), ("duplicates", 10), ("order", 5), ("xtile", 5), ("label", 3),
    ("histogram", 4), ("scatter", 2), ("line", 4), ("twoway", 6), ("graph", 2), ("qnorm", 5), ("coefplot", 8), ("table1", 6), ("etable", 6), ("estimates", 3),
];

#[cfg(test)]
pub fn names() -> impl Iterator<Item = &'static str> { COMMANDS.iter().map(|c| c.0) }

/// The full name of an R command, from the word typed.
pub fn find(word: &str) -> Option<&'static str> {
    COMMANDS.iter().find(|(full, _)| *full == word).or_else(|| COMMANDS.iter().find(|(full, min)| word.len() >= *min && full.starts_with(word))).map(|c| c.0)
}

/// Words of a line; quoted text is one word, without its quotes.
pub fn words(text: &str) -> Vec<String> {
    let (mut out, mut word, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in text.chars() {
        match c {
            '"' => { quoted = !quoted; any = true; }
            c if c.is_whitespace() && !quoted => if any || !word.is_empty() { out.push(std::mem::take(&mut word)); any = false; },
            c => word.push(c),
        }
    }
    if any || !word.is_empty() { out.push(word); }
    out
}

/// Options: `name` or `name(argument)`.
pub fn options(text: &str) -> Result<Vec<(String, Option<String>)>, String> {
    let mut out = vec![];
    let mut rest = text.trim_start_matches([' ', ',']);
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '(' || c == ',' || c.is_whitespace()).unwrap_or(rest.len());
        let name = rest[..end].to_string();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err(format!("option {} not allowed", if name.is_empty() { rest } else { &name })); }
        rest = &rest[end..];
        let mut argument = None;
        if rest.starts_with('(') {
            let (mut depth, mut quoted) = (0, false);
            let close = rest.char_indices().find(|(_, c)| { match c { '"' => quoted = !quoted, '(' if !quoted => depth += 1, ')' if !quoted => depth -= 1, _ => {} } depth == 0 }).map(|x| x.0).ok_or("missing )")?;
            argument = Some(rest[1..close].trim().trim_matches('"').to_string());
            rest = &rest[close + 1..];
        }
        out.push((name, argument));
        rest = rest.trim_start_matches([' ', ',', '\t', '\n']);
    }
    Ok(out)
}

/// Text of several lines as an R string (written on one line).
pub fn quote_lines(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "").replace('\n', "\\n")) }
pub fn quote(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ")) }

/// Row numbers as R code: `c(1:5, 8)`.
fn rows(mask: &[bool]) -> String {
    let mut runs: Vec<(usize, usize)> = vec![];
    for (i, _) in mask.iter().enumerate().filter(|(_, m)| **m) {
        match runs.last_mut() { Some(r) if r.1 == i => r.1 = i + 1, _ => runs.push((i + 1, i + 1)) }
    }
    if runs.is_empty() { return "integer()".into(); }
    // several short lines: R reads code line by line
    format!("c({})", runs.chunks(200).map(|c| c.iter().map(|(a, b)| if a == b { a.to_string() } else { format!("{a}:{b}") }).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(",\n"))
}

impl Interp {
    /// Run a command in R. None: no private R here (the caller may have its own way).
    pub fn run_in_r(&mut self, name: &str, p: &Parsed) -> Result<Option<Vec<String>>, String> {
        let whole = p.ifexp.is_none() && p.inr.is_none() && self.by_mask.is_none();
        let sample = if whole { None } else { Some(self.sample(p)?) };
        let mut call: Vec<String> = words(&p.rest).iter().map(|w| quote(w)).collect();
        for (option, argument) in options(&p.opts)? {
            call.push(format!("`{option}` = {}", argument.map_or("TRUE".into(), |a| quote(&a))));
        }
        if let Some(m) = &sample { call.push(format!(".rows = {}", rows(m))); }
        if let Some((kind, expression)) = &p.weight {
            if !"fweight".starts_with(kind.as_str()) && kind != "fw" { return Err(format!("{kind}s not supported yet; frequency weights work: [fweight=var]")); }
            call.push(format!(".fweight = {}", quote(expression)));
        }
        let has_data = !self.ds.vars.is_empty();
        let Some(r) = (if has_data { self.r_with_data() } else { self.r_session() }) else { return Ok(None) };
        let text = r.eval(&format!("pelican_before <- pelican_data\ninvisible(pelican_{name}({}))", call.join(",\n")))?;
        self.take_r_results();
        self.take_r_data()?;
        Ok(Some(text.lines().map(String::from).collect()))
    }

    /// Copy r() and e() for `display r(mean)`, macros and programs.
    pub fn take_r_results(&mut self) {
        let Some(r) = self.r_running() else { return };
        let mut read = |which: &str| -> crate::ado::Results {
            r.eval(&format!("pelican_stored(\"{which}\")")).unwrap_or_default().lines().filter_map(|l| {
                let at = l.find(['=', '~'])?;
                let (name, value) = (l[..at].to_string(), &l[at + 1..]);
                Some((name, if l[at..].starts_with('=') { Value::Num(value.trim().parse().unwrap_or(f64::NAN)) } else { Value::Str(value.to_string()) }))
            }).collect()
        };
        let (r_values, e_values) = (read("r"), read("e"));
        (self.ado.r, self.ado.e) = (r_values, e_values);
    }

    /// After R code: if it changed the dataset, bring the new one to the app. True when it did.
    pub fn take_r_data(&mut self) -> Result<bool, String> {
        let Some(r) = self.r_running() else { return Ok(false) };
        if !r.data_changed() { return Ok(false); }
        let mut ds = r.pull()?;
        (ds.label, ds.path, ds.changed) = (self.ds.label.clone(), self.ds.path.clone(), true);
        self.ds = ds;
        self.frames.name_active("data");
        self.set_in_sync();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines() {
        assert_eq!(words(r#"m:1 id using "my file.dta""#), ["m:1", "id", "using", "my file.dta"]);
        assert_eq!(options(r#"by(race) level(90) or title("a (b), c")"#).unwrap(), [("by".into(), Some("race".into())), ("level".into(), Some("90".into())), ("or".into(), None), ("title".into(), Some("a (b), c".into()))]);
        assert!(options("by(race").is_err());
        assert_eq!(rows(&[true, true, false, true]), "c(1:2,4)");
        assert_eq!((find("su"), find("tab"), find("reg"), find("logi"), find("logistic"), find("zz")), (Some("summarize"), Some("tabulate"), Some("regress"), Some("logit"), Some("logistic"), None));
    }

    fn run(it: &mut Interp, code: &str) -> String {
        let out = it.run(code).lines;
        for (k, l) in &out { assert!(*k != crate::commands::Kind::Err, "{code}: {l}"); }
        out.into_iter().filter(|l| l.0 != crate::commands::Kind::Cmd).map(|l| l.1).collect::<Vec<_>>().join("\n")
    }
    fn fails(it: &mut Interp, code: &str) -> String {
        it.run(code).lines.into_iter().find(|l| l.0 == crate::commands::Kind::Err).unwrap_or_else(|| panic!("{code} must fail")).1
    }
    fn col(it: &Interp, name: &str) -> Vec<f64> { it.ds.vars[it.ds.vars.iter().position(|v| v.name == name).unwrap_or_else(|| panic!("no {name}"))].nums().unwrap().clone() }

    /// Needs R: commands that change the dataset, checked on small data worked out by hand.
    #[test]
    #[ignore]
    fn manage_data() {
        let d = std::env::temp_dir().join(format!("pelican-manage-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let file = |name: &str, text: &str| { let f = d.join(name); std::fs::write(&f, text).unwrap(); f.display().to_string() };
        let wide = file("wide.csv", "id,sex,bp1,bp2\n1,m,120,130\n2,f,110,\n3,m,140,150\n");
        let other = file("other.csv", "id,clinic\n1,10\n3,30\n4,40\n");
        let mut it = Interp::new();
        run(&mut it, &format!("import delimited \"{wide}\"\nreshape long bp, i(id) j(visit)"));
        assert_eq!((col(&it, "visit"), it.ds.nobs()), (vec![1., 2., 1., 2., 1., 2.], 6));
        assert_eq!(col(&it, "bp")[..3], [120., 130., 110.]);
        run(&mut it, "preserve\ncollapse (mean) bp (count) n=bp (max) top=bp, by(id)");
        assert_eq!((col(&it, "bp"), col(&it, "n"), col(&it, "top")), (vec![125., 110., 145.], vec![2., 1., 2.], vec![130., 110., 150.]));
        run(&mut it, "restore\nreshape wide bp, i(id) j(visit)");
        assert_eq!((col(&it, "bp1"), it.ds.nobs()), (vec![120., 110., 140.], 3));
        assert!(col(&it, "bp2")[1].is_nan());
        run(&mut it, &format!("merge 1:1 id using \"{other}\""));
        assert_eq!((col(&it, "id"), col(&it, "_merge")), (vec![1., 2., 3., 4.], vec![3., 1., 3., 2.]));
        assert!(col(&it, "clinic")[1].is_nan() && col(&it, "clinic")[3] == 40.0);
        run(&mut it, &format!("keep if _merge == 3\ndrop _merge\nappend using \"{other}\""));
        assert_eq!((col(&it, "id"), it.ds.nobs()), (vec![1., 3., 1., 3., 4.], 5));
        run(&mut it, "duplicates tag id, generate(copies)\nduplicates drop id, force");
        assert_eq!((col(&it, "id"), col(&it, "copies")), (vec![1., 3., 4.], vec![1., 1., 0.]));
        run(&mut it, "encode sex, generate(s)\ndecode s, generate(s2)\ntostring id, generate(t)\ndestring t, generate(back)");
        assert_eq!((it.ds.vars[it.ds.find("s2").unwrap()].cell(0), col(&it, "back")), ("m".into(), vec![1., 3., 4.]));
        run(&mut it, "recode id (1/3 = 1 \"low\") (else = 2), generate(g)\nlabel define yn 1 \"Yes\"\nlabel values g yn\norder clinic, last\nexpand 2\nxtile half = id, nquantiles(2)");
        assert_eq!((col(&it, "g"), col(&it, "half")), (vec![1., 1., 2., 1., 1., 2.], vec![1., 1., 2., 1., 1., 2.]));
        assert_eq!(it.ds.vars[it.ds.vars.len() - 2].name, "clinic");
        assert!(run(&mut it, "label list").contains("Yes") && run(&mut it, "codebook g").contains("Yes"));
        run(&mut it, "contract g");
        assert_eq!((col(&it, "g"), col(&it, "_freq")), (vec![1., 2.], vec![4., 2.]));
        assert!(fails(&mut it, &format!("merge 1:1 g using \"{other}\"")).contains("not found"));
        assert!(fails(&mut it, "summarize g, nosuch").contains("option nosuch not allowed"));
        assert!(fails(&mut it, "by g: collapse (mean) _freq").contains("combined with by"));
        assert_eq!(it.ds.nobs(), 2, "a failed command leaves the data alone");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Needs R: results that no benchmark covers, against the built-in maths.
    #[test]
    #[ignore]
    fn shown_tables() {
        let mut it = Interp::new();
        run(&mut it, "sysuse\nreplace age = . in 1");
        assert!(run(&mut it, "misstable summarize").contains("age"));
        assert!(run(&mut it, "tabstat bwt, by(smoke) statistics(n mean)").contains("2771.919"));
        assert!(run(&mut it, "by smoke, sort: summarize bwt").contains("2771.919"));
        // the average prediction of a logit equals the observed share
        run(&mut it, "logit low i.smoke\nmargins smoke\npredict p\nsummarize p");
        assert!((it.ado.r["mean"].num() - 59.0 / 189.0).abs() < 1e-9);
        assert!(run(&mut it, "margins, dydx(smoke)").contains("0.1532"), "risk difference 30/74 - 29/115");
        assert!(run(&mut it, "describe\ncount if smoke == 1\nlist bwt in 1/2\ntabulate race").contains("74"));
    }
}

//! `report using "file.html"` (task F3): the session so far as an HTML or Word document, made with
//! the private Quarto. It holds the commands, their results and graphs, and the versions used.
use crate::commands::{Interp, Kind, Out};
use std::path::{Path, PathBuf};

/// One command of the session, for the report.
#[derive(Clone)]
pub struct Entry { pub lines: Vec<(Kind, String)>, pub graphs: Vec<(usize, PathBuf)> }

impl Entry {
    /// None when there is nothing to report (`help`, `report` itself).
    pub fn new(out: &Out) -> Option<Self> {
        let first = out.lines.first().map(|l| l.1.trim_start_matches(". ")).unwrap_or("");
        let skip = ["help", "report", "browse"].contains(&first.split([' ', ',']).next().unwrap_or(""));
        (!skip && !out.lines.is_empty()).then(|| Entry { lines: out.lines.clone(), graphs: out.graphs.clone() })
    }
}

/// The document as Quarto text. `info`: the versions, from `rbridge::session_info`.
pub fn document(title: &str, format: &str, info: &[String], session: &[Entry]) -> String {
    let title = title.replace('\\', "").replace('"', "'").replace(['\n', '\r'], " ");
    let mut d = format!("---\ntitle: \"{title}\"\ndate: today\nengine: markdown\nformat:\n  {format}:\n    toc: false\n");
    if format == "html" { d += "    embed-resources: true\n"; }
    d += "---\n\n";
    for e in session {
        // the text up to each graph, the graph, and the rest
        let mut from = 0;
        for (at, picture) in e.graphs.iter().map(|(at, p)| (*at, Some(p))).chain([(e.lines.len(), None)]) {
            let at = at.clamp(from, e.lines.len());
            d += &block(&e.lines[from..at]);
            if let Some(p) = picture { d += &format!("![]({})\n\n", p.display()); }
            from = at;
        }
    }
    d + "## Versions\n\n" + &info.iter().map(|l| format!("- {}\n", l.replace(['<', '>', '*', '_', '`'], " "))).collect::<String>()
}

/// Results as fixed-width text. The fence is longer than any run of ` in it, so the text stays inside.
fn block(lines: &[(Kind, String)]) -> String {
    let text: Vec<&str> = lines.iter().filter(|l| l.0 != Kind::Banner).map(|l| l.1.as_str()).collect();
    if text.iter().all(|l| l.trim().is_empty()) { return String::new(); }
    let longest = text.iter().flat_map(|l| l.split(|c| c != '`').map(str::len)).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}{{.text}}\n{}\n{fence}\n\n", text.join("\n"))
}

impl Interp {
    /// report using "file.html" [, title("...") replace]. `so_far`: what the running do-file printed.
    pub fn report(&mut self, rest: &str, opts: &str, so_far: &Out) -> Result<Vec<String>, String> {
        let words = crate::rcmd::words(rest);
        let [using, file] = words.as_slice() else { return Err("syntax: report using \"file.html\" (or .docx)".into()) };
        if using != "using" { return Err("syntax: report using \"file.html\" (or .docx)".into()); }
        let (mut title, mut replace) = ("Pelican Stats report".to_string(), false);
        for (name, a) in crate::rcmd::options(opts)? {
            match (name.as_str(), a) { ("title", Some(t)) => title = t, ("replace", None) => replace = true, _ => return Err(format!("option {name} not allowed")) }
        }
        let path = std::path::absolute(file).map_err(|e| e.to_string())?;
        let format = match path.extension().and_then(|e| e.to_str()) { Some("html") => "html", Some("docx") => "docx", _ => return Err("reports are .html or .docx files".into()) };
        if path.exists() && !replace { return Err(format!("file {file} already exists (add , replace)")); }
        let mut session = self.session.clone();
        let mut now = Entry { lines: so_far.lines.clone(), graphs: so_far.graphs.clone() };
        if now.lines.last().is_some_and(|l| l.0 == Kind::Cmd) { now.lines.pop(); } // the report command itself
        if !now.lines.is_empty() { session.push(now); }
        if session.is_empty() { return Err("no results to report yet".into()); }
        let quarto = crate::runtime::quarto_program().ok_or("reports need the report tool: Settings → Runtime → Install")?;
        let version = crate::runtime::RPin::shipped()?.r_version;
        let info = crate::rbridge::session_info(&crate::runtime::default_root(), &version, &crate::packages::Lock::shipped()?);
        let folder = std::env::temp_dir().join(format!("pelican-report-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        // the document finds its pictures beside it
        for (k, picture) in session.iter_mut().flat_map(|e| &mut e.graphs).map(|g| &mut g.1).enumerate() {
            let name = PathBuf::from(format!("graph{}.png", k + 1));
            std::fs::copy(&*picture, folder.join(&name)).map_err(|e| format!("a graph of this session is gone: {e}"))?;
            *picture = name;
        }
        let made = render(&quarto, &folder, &document(&title, format, &info, &session), format)
            .and_then(|f| std::fs::copy(f, &path).map(|_| ()).map_err(|e| format!("{}: {e}", path.display())));
        let _ = std::fs::remove_dir_all(&folder);
        made.map(|_| vec![format!("file {file} saved")])
    }
}

fn render(quarto: &Path, folder: &Path, text: &str, format: &str) -> Result<PathBuf, String> {
    std::fs::write(folder.join("report.qmd"), text).map_err(|e| e.to_string())?;
    let out = std::process::Command::new(quarto).args(["render", "report.qmd", "--to", format]).current_dir(folder).output().map_err(|e| format!("Quarto did not start: {e}"))?;
    let made = folder.join(format!("report.{format}"));
    if !out.status.success() || !made.is_file() { return Err(format!("the report could not be made: {}", String::from_utf8_lossy(&out.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or(""))); }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_stays_inside() {
        let e = Entry { lines: vec![(Kind::Cmd, ". display \"```\"".into()), (Kind::Text, "``` <b>".into())], graphs: vec![(1, "graph1.png".into())] };
        let d = document("My \"report\"", "html", &["R 4.6.1".into()], &[e]);
        assert!(d.contains("title: \"My 'report'\"") && d.contains("```{.text}\n. display") && d.contains("![](graph1.png)\n\n````{.text}\n``` <b>") && d.contains("- R 4.6.1"));
    }

    /// Needs R and Quarto: a graph, a Word table and both kinds of report.
    #[test]
    #[ignore]
    fn publish() {
        let d = std::env::temp_dir().join(format!("pelican-publish-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut it = Interp::new();
        let mut run = |code: String| { let o = it.run(&code); for (k, l) in &o.lines { assert!(*k != Kind::Err, "{code}: {l}"); } o };
        run("sysuse".into());
        let o = run("histogram bwt, normal\nsummarize bwt".into());
        assert_eq!(o.graphs.len(), 1);
        assert!(matches!(o.graph, Some(crate::commands::Graph::Picture(ref p)) if p.size[0] > 1000));
        run(format!("graph export \"{0}/h.pdf\"\ntable1 age race smoke, by(low) export(\"{0}/t.docx\")\nlogistic low age i.race\netable, export(\"{0}/m.html\")", d.display()));
        let o = run("table1 age lwt, by(low) median(lwt)".into());
        assert!(["(years), mean (SD)", "(lb), median (IQR)"].iter().all(|w| o.lines.iter().any(|l| l.1.contains(w))), "only lwt as a median");
        // the p-value for smoking is the chi-squared test of the same table
        let o = run("table1 smoke, by(low)\nlocal p = r(p_smoke)\ntabulate smoke low, chi2\ndisplay abs(`p' - r(p)) < 1e-12".into());
        assert_eq!(o.lines.last().unwrap().1, "1");
        let o = run("scatter bwt lwt, group(smoke) lfit\ntwoway (scatter bwt lwt) (lfit bwt lwt)\nline bwt lwt in 1/9\ngraph box bwt, over(race)\ngraph bar (mean) bwt, over(race) by(smoke)\nqnorm bwt\ncoefplot\nestimates store m\nstset lwt, failure(low)\nsts graph, by(race) ci".into());
        assert_eq!(o.graphs.len(), 8);
        run(format!("report using \"{}/r.html\", title(My study)", d.display()));
        run(format!("report using \"{}/r.docx\"", d.display()));
        let html = std::fs::read_to_string(d.join("r.html")).unwrap();
        assert!(html.contains("My study") && html.matches("data:image/png").count() == 9 && html.contains("Odds ratio") && html.contains("snapshot 2026-12-01"));
        assert!(std::fs::read_to_string(d.join("m.html")).unwrap().contains("Odds ratio"));
        for f in ["h.pdf", "t.docx", "r.docx"] { assert!(std::fs::metadata(d.join(f)).unwrap().len() > 3000, "{f}"); }
        assert!(std::fs::read(d.join("h.pdf")).unwrap().starts_with(b"%PDF"));
        let _ = std::fs::remove_dir_all(&d);
    }
}

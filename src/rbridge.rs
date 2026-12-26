//! Start the app's private R (docs/TASKS.md, A8): `--vanilla`, a private library, no user
//! profile or site library, so the user's own R setup cannot change results.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The private package library for one R version: `<root>/library/R-<version>/`.
pub fn private_library(root: &Path, version: &str) -> PathBuf { root.join("library").join(format!("R-{version}")) }

/// `Rscript --vanilla` for the R in `home`, isolated from the user's R.
pub fn rscript(home: &Path, library: &Path) -> Command {
    let exe = home.join("bin").join(if cfg!(windows) { "Rscript.exe" } else { "Rscript" });
    let mut c = Command::new(exe);
    c.arg("--vanilla")
        .env("RHOME", home) // Rscript finds its R here, not at the path it was built for
        .env("R_HOME", home)
        .env("R_LIBS_USER", library)
        .env("R_LIBS", "")
        .env("R_LIBS_SITE", "")
        .env("PELICAN_QUARTO", crate::runtime::quarto_path())
        .env("R_PROFILE_USER", "")
        .env("R_ENVIRON_USER", "")
        .env_remove("R_PROFILE")
        .env_remove("R_ENVIRON");
    c
}

/// Run R once and return `R.version.string` (e.g. "R version 4.6.1 (2026-06-24)").
pub fn version(home: &Path, library: &Path) -> Result<String, String> {
    std::fs::create_dir_all(library).map_err(|e| e.to_string())?;
    let out = rscript(home, library).args(["-e", "cat(R.version.string)"]).output().map_err(|e| format!("cannot start R: {e}"))?;
    if !out.status.success() { return Err(format!("R failed: {}", String::from_utf8_lossy(&out.stderr).trim())); }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Session information for the top of each log and report (task B8): the private R that is
/// installed, the add-on snapshot date, and each locked add-on with the version actually installed.
/// Read from the files on disk, so it needs no R start and costs no time.
pub fn session_info(root: &Path, version: &str, lock: &crate::packages::Lock) -> Vec<String> {
    let home = crate::runtime::r_home(root, version);
    let r = std::fs::read_to_string(home.join("VERSION")).map(|v| format!("R {} (private, {})", v.trim(), home.display()))
        .unwrap_or_else(|_| format!("R {version}: not installed"));
    let lib = private_library(root, version);
    let pkgs: Vec<String> = lock.packages.values().map(|p| {
        let have = std::fs::read_to_string(lib.join(&p.name).join("DESCRIPTION")).ok()
            .and_then(|d| d.lines().find_map(|l| l.strip_prefix("Version:")).map(|v| v.trim().to_string()));
        match have { Some(v) if v == p.version => format!("{} {v}", p.name), Some(v) => format!("{} {v} (needs {})", p.name, p.version), None => format!("{} missing", p.name) }
    }).collect();
    vec![r, format!("Add-ons: snapshot {}: {}", lock.snapshot_date().unwrap_or("?"), pkgs.join(", "))]
}

/// The server and the Pelican R functions it serves (one file per command, runtime/pelican/).
const SERVER_R: &str = concat!(include_str!("../runtime/pelican/core.R"), "\n", include_str!("../runtime/pelican/io.R"), "\n", include_str!("../runtime/pelican/frames.R"), "\n", include_str!("../runtime/pelican/summarize.R"), "\n", include_str!("../runtime/pelican/tables.R"), "\n", include_str!("../runtime/pelican/models.R"), "\n", include_str!("../runtime/pelican/tests.R"), "\n", include_str!("../runtime/pelican/survival.R"), "\n", include_str!("../runtime/pelican/manage.R"), "\n", include_str!("../runtime/pelican/graphs.R"), "\n", include_str!("../runtime/pelican/publish.R"), "\n", include_str!("../runtime/pelican/mata.R"), "\n", include_str!("../runtime/server.R"));
const MARK: char = '\u{1e}';

/// One R process kept open for the whole session (task C1). Commands go in over stdin and the
/// printed output comes back over stdout, so each call costs only the calculation itself.
pub struct Session {
    child: std::process::Child,
    input: std::process::ChildStdin,
    output: std::io::BufReader<std::process::ChildStdout>,
}

impl Session {
    pub fn start(home: &Path, library: &Path) -> Result<Self, String> {
        let script = std::env::temp_dir().join(format!("pelican-server-{}.R", std::process::id()));
        std::fs::write(&script, SERVER_R).map_err(|e| e.to_string())?;
        let mut child = rscript(home, library).arg(&script)
            .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null())
            .spawn().map_err(|e| format!("cannot start R: {e}"))?;
        let input = child.stdin.take().ok_or("no stdin")?;
        let output = std::io::BufReader::new(child.stdout.take().ok_or("no stdout")?);
        Ok(Session { child, input, output })
    }

    pub fn pid(&self) -> u32 { self.child.id() }
    /// The R process is no longer running.
    pub fn ended(&mut self) -> bool { !matches!(self.child.try_wait(), Ok(None)) }
    /// The user's own code: warnings and messages are part of the output.
    pub fn user_code(&mut self, code: &str) -> Result<String, String> {
        let code = code.replace('\\', "\\\\").replace('"', "\\\"").replace('\r', "").replace('\n', "\\n");
        self.eval(&format!("pelican_user(\"{code}\")"))
    }
    /// Did the last user code change the dataset?
    pub fn data_changed(&mut self) -> bool { self.eval("cat(pelican_user_changed())").is_ok_and(|o| o.trim() == "TRUE") }

    /// Run R code; return what it printed, or R's error message.
    pub fn eval(&mut self, code: &str) -> Result<String, String> {
        use std::io::{BufRead, Write};
        writeln!(self.input, "{code}\n{MARK}END").and_then(|_| self.input.flush()).map_err(|e| format!("R stopped: {e}"))?;
        let mut out = String::new();
        loop {
            let mut line = String::new();
            if self.output.read_line(&mut line).map_err(|e| e.to_string())? == 0 { return Err("R stopped".into()); }
            if let Some(rest) = line.trim_end().strip_prefix(MARK) {
                return if rest == "OK" { Ok(out) } else { Err(rest.trim_start_matches("ERR ").to_string()) };
            }
            out.push_str(&line);
        }
    }
}

impl Session {
    /// Load a CSV file as the dataset kept inside R; returns (variables, observations).
    pub fn load_csv(&mut self, path: &Path) -> Result<(usize, usize), String> {
        let p = path.display().to_string().replace('\\', "/").replace('"', "\\\"");
        parse_shape(&self.eval(&format!("pelican_load_csv(\"{p}\")"))?)
    }
    /// Send the app's dataset to R (as CSV in a temporary file, with its types and labels).
    /// `keep`: R holds the same dataset from before the edits, so its value labels and dates stay.
    pub fn push(&mut self, ds: &crate::data::Dataset, keep: bool) -> Result<(), String> {
        let f = std::env::temp_dir().join(format!("pelican-data-{}.csv", std::process::id()));
        crate::data::write_csv(ds, f.to_str().unwrap_or_default())?;
        let list = |x: Vec<String>| format!("c({})", x.join(", "));
        let types = list(ds.vars.iter().map(|v| if v.is_str() { "\"character\"" } else { "\"numeric\"" }.to_string()).collect());
        let labels = list(ds.vars.iter().map(|v| format!("\"{}\"", r_text(&v.label))).collect());
        let done = self.eval(&format!("pelican_update(\"{}\", {types}, {labels}, {})", r_path(&f), if keep { "TRUE" } else { "FALSE" }));
        let _ = std::fs::remove_file(&f);
        done.map(|_| ())
    }
    /// Copy the active R dataset back for the panels. Inactive datasets stay only in R.
    pub fn pull(&mut self) -> Result<crate::data::Dataset, String> {
        let f = std::env::temp_dir().join(format!("pelican-view-{}.csv", std::process::id()));
        self.eval(&format!("pelican_view(\"{}\")", r_path(&f)))?;
        let ds = crate::data::read_view(f.to_str().unwrap_or_default(), self.varinfo()?);
        let _ = std::fs::remove_file(&f);
        ds
    }
    pub fn frame_store(&mut self, name: &str) -> Result<(), String> { self.eval(&format!("pelican_frame_store(\"{}\")", r_text(name))).map(|_| ()) }
    pub fn frame_change(&mut self, name: &str) -> Result<(), String> { self.eval(&format!("pelican_frame_change(\"{}\")", r_text(name))).map(|_| ()) }
    pub fn frame_drop(&mut self, name: &str) -> Result<(), String> { self.eval(&format!("pelican_frame_drop(\"{}\")", r_text(name))).map(|_| ()) }
    pub fn frame_rename(&mut self, old: &str, new: &str) -> Result<(), String> { self.eval(&format!("pelican_frame_rename(\"{}\", \"{}\")", r_text(old), r_text(new))).map(|_| ()) }
    pub fn frame_copy(&mut self, from: &str, to: &str) -> Result<(), String> { self.eval(&format!("pelican_frame_copy(\"{}\", \"{}\")", r_text(from), r_text(to))).map(|_| ()) }
    /// Open any file rio reads as the dataset in R (C6); returns (variables, observations).
    pub fn import(&mut self, path: &Path) -> Result<(usize, usize), String> {
        parse_shape(&self.eval(&format!("pelican_import(\"{}\")", r_path(path)))?)
    }
    /// Save the dataset in R to any file type rio writes (by extension).
    pub fn export(&mut self, path: &Path) -> Result<(), String> {
        self.eval(&format!("pelican_export(\"{}\")", r_path(path))).map(|_| ())
    }
    /// (name, variable label, number of value labels, is a number) for each variable.
    pub fn varinfo(&mut self) -> Result<Vec<(String, String, usize, bool)>, String> {
        Ok(self.eval("pelican_varinfo()")?.lines().filter_map(|l| {
            let mut f = l.split('\t');
            Some((f.next()?.to_string(), f.next().unwrap_or("").to_string(), f.next().and_then(|n| n.trim().parse().ok()).unwrap_or(0), f.next() == Some("n")))
        }).collect())
    }
    /// The dataset's size in R: (variables, observations).
    pub fn shape(&mut self) -> Result<(usize, usize), String> { parse_shape(&self.eval("pelican_shape()")?) }
}

/// Ask R to stop what it is doing; the session stays open (server.R answers "stopped").
pub fn interrupt(pid: u32) {
    if cfg!(unix) { let _ = Command::new("/bin/kill").args(["-INT", &pid.to_string()]).status(); }
}

/// A path written inside an R string.
fn r_path(p: &Path) -> String { p.display().to_string().replace('\\', "/").replace('"', "\\\"") }
fn r_text(s: &str) -> String { s.replace('\\', "\\\\").replace('"', "\\\"").replace(['\n', '\r'], " ") }

fn parse_shape(out: &str) -> Result<(usize, usize), String> {
    let mut w = out.split_whitespace().map(|n| n.parse::<usize>());
    match (w.next(), w.next()) { (Some(Ok(v)), Some(Ok(n))) => Ok((v, n)), _ => Err(format!("unexpected answer from R: {out}")) }
}

impl Drop for Session {
    fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime;

    /// Needs R: the private R when installed, else `PELICAN_TEST_R_HOME`, else the system framework.
    #[test]
    #[ignore]
    fn hello() {
        let pin = runtime::RPin::shipped().unwrap();
        let root = runtime::default_root();
        let home = match runtime::detect(&root, &pin) {
            runtime::RStatus::Found(_) => runtime::r_home(&root, &pin.r_version),
            _ => std::env::var_os("PELICAN_TEST_R_HOME").map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/Library/Frameworks/R.framework/Resources")),
        };
        let lib = std::env::temp_dir().join(format!("pelican-lib-{}", std::process::id()));
        let v = version(&home, &lib).expect("R starts");
        println!("{v}");
        assert!(v.starts_with("R version "), "{v}");
        // The private library is the first library R uses.
        let out = rscript(&home, &lib).args(["-e", "cat(.libPaths()[1])"]).output().unwrap();
        let first = String::from_utf8_lossy(&out.stdout).to_string();
        assert_eq!(std::fs::canonicalize(&first).unwrap(), std::fs::canonicalize(&lib).unwrap());
        let _ = std::fs::remove_dir_all(&lib);
    }

    #[test]
    fn session_info() {
        let lock = crate::packages::Lock::shipped().unwrap();
        let root = std::env::temp_dir().join(format!("pelican-sess-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lines = super::session_info(&root, "4.6.1", &lock);
        assert_eq!(lines[0], "R 4.6.1: not installed");
        assert!(lines[1].starts_with("Add-ons: snapshot 2026-12-01: ") && lines[1].contains("haven missing"));
        std::fs::create_dir_all(crate::runtime::r_home(&root, "4.6.1")).unwrap();
        std::fs::write(crate::runtime::r_home(&root, "4.6.1").join("VERSION"), "4.6.1").unwrap();
        let h = private_library(&root, "4.6.1").join("haven");
        std::fs::create_dir_all(&h).unwrap();
        std::fs::write(h.join("DESCRIPTION"), "Package: haven\nVersion: 2.5.5\n").unwrap();
        let lines = super::session_info(&root, "4.6.1", &lock);
        assert!(lines[0].starts_with("R 4.6.1 (private, "), "{}", lines[0]);
        assert!(lines[1].contains("haven 2.5.5,"), "{}", lines[1]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Needs R: one process, many round trips.
    #[test]
    #[ignore]
    fn roundtrip() {
        let pin = crate::runtime::RPin::shipped().unwrap();
        let root = crate::runtime::default_root();
        let home = match crate::runtime::detect(&root, &pin) {
            crate::runtime::RStatus::Found(_) => crate::runtime::r_home(&root, &pin.r_version),
            _ => PathBuf::from("/Library/Frameworks/R.framework/Resources"),
        };
        let lib = private_library(&root, &pin.r_version);
        let t = std::time::Instant::now();
        let mut r = Session::start(&home, &lib).expect("R starts");
        assert_eq!(r.eval("1 + 1").unwrap().trim(), "[1] 2");
        println!("start + first answer: {:?}", t.elapsed());
        r.eval("x <- c(2, 4, 6)").unwrap();
        assert_eq!(r.eval("mean(x)").unwrap().trim(), "[1] 4", "state kept between calls");
        assert!(r.eval("stop('boom')").unwrap_err().contains("boom"));
        assert_eq!(r.eval("cat('still here\\n')").unwrap(), "still here\n", "survives an error");
        let t = std::time::Instant::now();
        for _ in 0..100 { r.eval("invisible(NULL)").unwrap(); }
        println!("round trip: {:?} each", t.elapsed() / 100);
    }

    /// Needs R: the example data goes into R and its size comes back.
    #[test]
    #[ignore]
    fn load_data() {
        let pin = crate::runtime::RPin::shipped().unwrap();
        let root = crate::runtime::default_root();
        let home = match crate::runtime::detect(&root, &pin) {
            crate::runtime::RStatus::Found(_) => crate::runtime::r_home(&root, &pin.r_version),
            _ => PathBuf::from("/Library/Frameworks/R.framework/Resources"),
        };
        let mut r = Session::start(&home, &private_library(&root, &pin.r_version)).unwrap();
        assert_eq!(r.shape().unwrap(), (0, 0), "no data yet");
        let ds = crate::data::example_cars();
        let csv = std::env::temp_dir().join(format!("pelican-cars-{}.csv", std::process::id()));
        crate::data::write_csv(&ds, csv.to_str().unwrap()).unwrap();
        let t = std::time::Instant::now();
        assert_eq!(r.load_csv(&csv).unwrap(), (ds.vars.len(), ds.nobs()));
        println!("load {} x {}: {:?}", ds.vars.len(), ds.nobs(), t.elapsed());
        assert_eq!(r.shape().unwrap(), (7, 74));
        let _ = std::fs::remove_file(&csv);
    }

    /// Needs the private R with rio (C6): open a labelled .dta, save it as five types, open each again.
    #[test]
    #[ignore]
    fn dta_roundtrip() {
        let pin = crate::runtime::RPin::shipped().unwrap();
        let root = crate::runtime::default_root();
        let home = crate::runtime::r_home(&root, &pin.r_version);
        let mut r = Session::start(&home, &private_library(&root, &pin.r_version)).unwrap();
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("bench/data/lowbwt.dta");
        assert_eq!(r.import(&src).unwrap(), (11, 189));
        let info = r.varinfo().unwrap();
        let smoke = info.iter().find(|v| v.0 == "smoke").unwrap();
        assert_eq!((smoke.1.as_str(), smoke.2), ("Smoked during pregnancy", 2), "labels read from .dta");
        let dir = std::env::temp_dir().join(format!("pelican io {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for ext in ["dta", "sav", "csv", "xlsx", "rds"] {
            let f = dir.join(format!("lowbwt.{ext}"));
            r.import(&src).unwrap();
            r.export(&f).unwrap_or_else(|e| panic!("save .{ext}: {e}"));
            assert_eq!(r.import(&f).unwrap(), (11, 189), ".{ext} size");
            if matches!(ext, "dta" | "sav" | "rds") {
                let i = r.varinfo().unwrap();
                let s = i.iter().find(|v| v.0 == "smoke").unwrap();
                assert_eq!((s.1.as_str(), s.2), ("Smoked during pregnancy", 2), ".{ext} keeps labels");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Needs R: every named dataset stays in R and switching restores the selected one.
    #[test]
    #[ignore]
    fn frames() {
        let pin = crate::runtime::RPin::shipped().unwrap();
        let root = crate::runtime::default_root();
        let home = match crate::runtime::detect(&root, &pin) {
            crate::runtime::RStatus::Found(_) => crate::runtime::r_home(&root, &pin.r_version),
            _ => PathBuf::from("/Library/Frameworks/R.framework/Resources"),
        };
        let mut r = Session::start(&home, &private_library(&root, &pin.r_version)).unwrap();
        let mut a = crate::data::example_cars();
        r.push(&a, false).unwrap();
        r.frame_store("cars").unwrap();
        a.vars.truncate(2);
        r.push(&a, false).unwrap();
        r.frame_store("small").unwrap();
        r.frame_copy("small", "copy").unwrap();
        r.frame_change("cars").unwrap();
        assert_eq!(r.shape().unwrap(), (7, 74));
        r.frame_rename("copy", "renamed").unwrap();
        r.frame_drop("small").unwrap();
        assert!(r.frame_change("small").unwrap_err().contains("not found"));
        r.frame_change("renamed").unwrap();
        assert_eq!(r.pull().unwrap().vars.len(), 2);
    }
}

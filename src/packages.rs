//! R package versions, pinned in `runtime/renv.lock` (renv's lock format): one fixed CRAN
//! snapshot, exact versions for every package and its dependencies (docs/TASKS.md, Phase B).
#![allow(dead_code)]

use serde::Deserialize;
use std::collections::BTreeMap;

/// The lock shipped with the app.
pub const LOCK_JSON: &str = include_str!("../runtime/renv.lock");

#[derive(Debug, Clone, Deserialize)]
pub struct Repository {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "URL")]
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RInfo {
    #[serde(rename = "Version")]
    pub version: String,
    #[serde(rename = "Repositories")]
    pub repositories: Vec<Repository>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Package {
    #[serde(rename = "Package")]
    pub name: String,
    #[serde(rename = "Version")]
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Lock {
    #[serde(rename = "R")]
    pub r: RInfo,
    #[serde(rename = "Packages")]
    pub packages: BTreeMap<String, Package>,
}

impl Lock {
    pub fn parse(json: &str) -> Result<Self, String> {
        let lock: Lock = serde_json::from_str(json).map_err(|e| format!("renv.lock: {e}"))?;
        let snap = lock.snapshot().ok_or("renv.lock: no CRAN repository")?;
        if !is_dated_snapshot(snap) { return Err(format!("renv.lock: CRAN must be a dated snapshot, not {snap}")); }
        if let Some((k, p)) = lock.packages.iter().find(|(k, p)| *k != &p.name || p.version.is_empty()) {
            return Err(format!("renv.lock: bad entry {k} ({} {})", p.name, p.version));
        }
        Ok(lock)
    }
    pub fn shipped() -> Result<Self, String> { Self::parse(LOCK_JSON) }

    /// The CRAN snapshot URL, e.g. https://packagemanager.posit.co/cran/2026-12-01.
    pub fn snapshot(&self) -> Option<&str> { self.r.repositories.iter().find(|r| r.name == "CRAN").map(|r| r.url.as_str()) }
    /// The snapshot date (YYYY-MM-DD), written into logs and reports.
    pub fn snapshot_date(&self) -> Option<&str> { self.snapshot().and_then(|u| u.rsplit('/').next()) }
}

/// A URL ending in /YYYY-MM-DD, so the same packages come back every time.
fn is_dated_snapshot(url: &str) -> bool {
    let d = url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    url.starts_with("https://") && d.len() == 10 && d.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() })
}

/// The install script shipped with the app.
const BOOTSTRAP_R: &str = include_str!("../runtime/bootstrap.R");

/// Install every locked package into `library` with the R in `home` (binaries from the snapshot).
/// Returns the installed (name, version) pairs; fails if any is missing or a different version.
pub fn restore(home: &std::path::Path, library: &std::path::Path, lock: &Lock) -> Result<Vec<(String, String)>, String> {
    let script = std::env::temp_dir().join(format!("pelican-bootstrap-{}.R", std::process::id()));
    std::fs::write(&script, BOOTSTRAP_R).map_err(|e| e.to_string())?;
    let mut cmd = crate::rbridge::rscript(home, library);
    cmd.arg(&script).env("PELICAN_LIB", library).env("PELICAN_REPO", lock.snapshot().unwrap_or_default());
    cmd.args(lock.packages.values().map(|p| format!("{}={}", p.name, p.version)));
    let out = cmd.output().map_err(|e| format!("cannot start R: {e}"));
    let _ = std::fs::remove_file(&script);
    let out = out?;
    let text = String::from_utf8_lossy(&out.stdout);
    let ok: Vec<(String, String)> = text.lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        (w.next() == Some("OK")).then(|| (w.next().unwrap_or("").to_string(), w.next().unwrap_or("").to_string()))
    }).collect();
    if out.status.success() && ok.len() == lock.packages.len() { return Ok(ok); }
    let problems: Vec<&str> = text.lines().filter(|l| !l.starts_with("OK")).collect();
    Err(format!("package install failed: {} {}", problems.join("; "), String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")))
}

/// What is wrong with one locked package in the private library.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    Missing(String),
    /// name, wanted version, installed version
    Wrong(String, String, String),
}

/// Compare the private library with the lock without starting R: each installed package's
/// `DESCRIPTION` file says its version. Empty when everything matches (task B3).
pub fn check(library: &std::path::Path, lock: &Lock) -> Vec<Problem> {
    lock.packages.values().filter_map(|p| {
        let desc = std::fs::read_to_string(library.join(&p.name).join("DESCRIPTION")).ok();
        let have = desc.as_deref().and_then(|d| d.lines().find_map(|l| l.strip_prefix("Version:")).map(|v| v.trim().to_string()));
        match have {
            None => Some(Problem::Missing(p.name.clone())),
            Some(v) if v != p.version => Some(Problem::Wrong(p.name.clone(), p.version.clone(), v)),
            _ => None,
        }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lock() {
        let lock = Lock::shipped().expect("shipped lock parses");
        let pin = crate::runtime::RPin::shipped().unwrap();
        assert_eq!(lock.r.version, pin.r_version, "lock and R pin agree");
        assert_eq!(lock.snapshot_date(), Some("2026-12-01"));
        for p in ["rio", "haven", "data.table", "readxl", "writexl"] { assert!(lock.packages.contains_key(p), "{p} pinned"); }
        assert!(!lock.packages.contains_key("jsonlite"), "only what is asked for, plus its dependencies");
        assert!(Lock::parse(&LOCK_JSON.replace("/cran/2026-12-01", "/cran/latest")).is_err(), "undated snapshot refused");
        assert!(Lock::parse("{}").is_err());
    }

    /// Needs R and the internet: installs the lock into a temporary library, then again (no work).
    #[test]
    #[ignore]
    fn restore() {
        let lock = Lock::shipped().unwrap();
        let pin = crate::runtime::RPin::shipped().unwrap();
        let root = crate::runtime::default_root();
        let home = match crate::runtime::detect(&root, &pin) {
            crate::runtime::RStatus::Found(_) => crate::runtime::r_home(&root, &pin.r_version),
            _ => std::path::PathBuf::from("/Library/Frameworks/R.framework/Resources"),
        };
        // a space in the path, like the real "Application Support" folder
        let lib = std::env::temp_dir().join(format!("pelican pkgs {}", std::process::id()));
        let got = super::restore(&home, &lib, &lock).expect("installs");
        assert_eq!(got.len(), lock.packages.len());
        assert!(got.iter().any(|(n, v)| n == "haven" && v == "2.5.5") && got.iter().any(|(n, _)| n == "rio"));
        let t = std::time::Instant::now();
        super::restore(&home, &lib, &lock).expect("second run");
        println!("second run (nothing to do): {:?}", t.elapsed());
        let _ = std::fs::remove_dir_all(&lib);
    }

    #[test]
    fn check() {
        let lock = Lock::shipped().unwrap();
        let lib = std::env::temp_dir().join(format!("pelican-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&lib);
        let put = |n: &str, v: &str| {
            std::fs::create_dir_all(lib.join(n)).unwrap();
            std::fs::write(lib.join(n).join("DESCRIPTION"), format!("Package: {n}\nVersion: {v}\n")).unwrap();
        };
        assert_eq!(super::check(&lib, &lock).len(), lock.packages.len(), "empty library: all missing");
        for p in lock.packages.values() { put(&p.name, &p.version); }
        assert!(super::check(&lib, &lock).is_empty(), "all match");
        put("haven", "2.4.0");
        std::fs::remove_dir_all(lib.join("vctrs")).unwrap();
        let mut got = super::check(&lib, &lock);
        got.sort_by_key(|p| format!("{p:?}"));
        assert_eq!(got, vec![Problem::Missing("vctrs".into()), Problem::Wrong("haven".into(), "2.5.5".into(), "2.4.0".into())]);
        let _ = std::fs::remove_dir_all(&lib);
    }
}

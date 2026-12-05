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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lock() {
        let lock = Lock::shipped().expect("shipped lock parses");
        let pin = crate::runtime::RPin::shipped().unwrap();
        assert_eq!(lock.r.version, pin.r_version, "lock and R pin agree");
        assert_eq!(lock.snapshot_date(), Some("2026-12-01"));
        for p in ["haven", "readr", "vctrs"] { assert!(lock.packages.contains_key(p), "{p} pinned"); }
        assert!(!lock.packages.contains_key("jsonlite"), "only what is asked for, plus its dependencies");
        assert!(Lock::parse(&LOCK_JSON.replace("/cran/2026-12-01", "/cran/latest")).is_err(), "undated snapshot refused");
        assert!(Lock::parse("{}").is_err());
    }
}

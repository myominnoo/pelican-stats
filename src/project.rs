//! A project remembers the R runtime it was made with (docs/TASKS.md, B6):
//! `pelican-project.json` in the project folder holds the R version, the CRAN snapshot date and
//! the SHA-256 of the add-on lock. Opening the project with a different runtime gives a warning.

use crate::{packages, runtime};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "pelican-project.json";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Runtime {
    pub r_version: String,
    pub snapshot: String,
    pub lock_sha256: String,
}

impl Runtime {
    /// The runtime this build of the app uses.
    pub fn current() -> Result<Self, String> {
        let pin = runtime::RPin::shipped()?;
        let lock = packages::Lock::shipped()?;
        use sha2::{Digest, Sha256};
        let sum: String = Sha256::digest(packages::LOCK_JSON.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        Ok(Runtime { r_version: pin.r_version, snapshot: lock.snapshot_date().unwrap_or("").to_string(), lock_sha256: sum })
    }
}

/// Write the current runtime into `dir/pelican-project.json`.
pub fn record(dir: &Path) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&Runtime::current()?).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(FILE), json + "\n").map_err(|e| e.to_string())
}

/// The R version a project folder was made with, if it has a project file.
pub fn saved_r_version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    serde_json::from_str::<Runtime>(&text).ok().map(|r| r.r_version)
}

/// None when the folder has no project file or it matches; otherwise a plain warning.
pub fn check(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    let saved: Runtime = match serde_json::from_str(&text) { Ok(r) => r, Err(e) => return Some(format!("{FILE} cannot be read: {e}")) };
    let now = Runtime::current().ok()?;
    if saved == now { return None; }
    let mut why = vec![];
    if saved.r_version != now.r_version { why.push(format!("R {} (this app has R {})", saved.r_version, now.r_version)); }
    if saved.lock_sha256 != now.lock_sha256 { why.push(format!("add-ons from {} (this app has {})", saved.snapshot, now.snapshot)); }
    Some(format!("This project was made with {}. Results can differ slightly.", why.join(" and ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_runtime() {
        let dir = std::env::temp_dir().join(format!("pelican-proj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(check(&dir), None, "no project file: no warning");
        record(&dir).unwrap();
        assert_eq!(check(&dir), None, "same runtime: no warning");
        let mut old = Runtime::current().unwrap();
        old.r_version = "4.5.2".into();
        old.lock_sha256 = "0".repeat(64);
        old.snapshot = "2025-06-01".into();
        std::fs::write(dir.join(FILE), serde_json::to_string(&old).unwrap()).unwrap();
        let w = check(&dir).expect("different runtime warns");
        assert!(w.contains("R 4.5.2") && w.contains("2025-06-01"), "{w}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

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
}

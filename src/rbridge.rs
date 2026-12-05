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
}

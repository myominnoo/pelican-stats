//! Private R runtime: the pinned version and where to get it (docs/TASKS.md, Phase A).
#![allow(dead_code)]

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The pin shipped with the app.
pub const PIN_JSON: &str = include_str!("../runtime/r-version.json");

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Download {
    pub url: String,
    /// Hex SHA-256 of the file; "TBD" until the release file is pinned.
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RPin {
    /// `r_version` in r-version.json, `version` in quarto-version.json (same layout).
    #[serde(alias = "version")]
    pub r_version: String,
    pub platforms: BTreeMap<String, Download>,
}

impl RPin {
    pub fn parse(json: &str) -> Result<Self, String> {
        let pin: RPin = serde_json::from_str(json).map_err(|e| format!("r-version.json: {e}"))?;
        if pin.r_version.split('.').count() != 3 { return Err(format!("bad R version '{}'", pin.r_version)); }
        if pin.platforms.is_empty() { return Err("no platforms pinned".into()); }
        Ok(pin)
    }
    pub fn shipped() -> Result<Self, String> { Self::parse(PIN_JSON) }

    /// The download for this computer, e.g. "macos-aarch64".
    pub fn for_this_platform(&self) -> Option<&Download> { self.platforms.get(&platform_key()) }
}

impl Download {
    /// True when the checksum is a real 64-character hex value.
    pub fn is_pinned(&self) -> bool { self.sha256.len() == 64 && self.sha256.chars().all(|c| c.is_ascii_hexdigit()) }
}

pub fn platform_key() -> String { format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH) }


/// What the app found in its private runtime folder.
#[derive(Debug, Clone, PartialEq)]
pub enum RStatus {
    Found(String),
    Missing,
    WrongVersion(String),
}

/// The private folder for one R version: `<root>/R-<version>/`.
pub fn r_home(root: &Path, version: &str) -> PathBuf { root.join(format!("R-{version}")) }

/// The app's own runtimes folder (never the user's R).
pub fn default_root() -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))
    };
    base.unwrap_or_else(std::env::temp_dir).join("pelican-stats").join("runtimes")
}

/// Look for the pinned R in `root` only. An install writes `VERSION` (one line) beside `bin/`.
pub fn detect(root: &Path, pin: &RPin) -> RStatus {
    let home = r_home(root, &pin.r_version);
    let exe = home.join("bin").join(if cfg!(windows) { "Rscript.exe" } else { "Rscript" });
    if exe.is_file() {
        return match std::fs::read_to_string(home.join("VERSION")) {
            Ok(v) if v.trim() == pin.r_version => RStatus::Found(pin.r_version.clone()),
            Ok(v) => RStatus::WrongVersion(v.trim().to_string()),
            Err(_) => RStatus::WrongVersion("unknown".into()),
        };
    }
    // Another version present in the folder?
    let other = std::fs::read_dir(root).ok().and_then(|it| {
        it.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_prefix("R-").map(String::from))).next()
    });
    match other { Some(v) => RStatus::WrongVersion(v), None => RStatus::Missing }
}

/// Hex SHA-256 of a file, read in 64 KiB pieces (R installers are large).
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Check a downloaded file against the pinned value. A "TBD" pin is refused.
pub fn verify_checksum(path: &Path, d: &Download) -> Result<(), String> {
    if !d.is_pinned() { return Err("checksum not pinned yet (TBD)".into()); }
    let got = sha256_file(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if got.eq_ignore_ascii_case(&d.sha256) { Ok(()) } else { Err(format!("checksum mismatch: expected {}, got {got}", d.sha256)) }
}

/// Install R from a CRAN macOS installer (.pkg) into `<root>/R-<version>/` without admin rights.
/// The .pkg is unpacked with `pkgutil --expand-full`; nothing goes to /Library.
pub fn install_pkg(pkg: &Path, root: &Path, version: &str) -> Result<PathBuf, String> {
    if !cfg!(target_os = "macos") { return Err("installing from .pkg works on macOS only (other platforms: later task)".into()); }
    let work = root.join(format!(".unpack-{version}"));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let st = std::process::Command::new("pkgutil").arg("--expand-full").arg(pkg).arg(&work).status().map_err(|e| format!("pkgutil: {e}"))?;
    if !st.success() { return Err(format!("pkgutil could not unpack {}", pkg.display())); }
    let r = install_expanded(&work, root, version);
    let _ = std::fs::remove_dir_all(&work);
    r
}

/// Find `R.framework/Versions/<x>/Resources` (the R home with `bin/Rscript`) in an unpacked
/// installer and move it to `<root>/R-<version>/`, then write `VERSION`.
pub fn install_expanded(unpacked: &Path, root: &Path, version: &str) -> Result<PathBuf, String> {
    let res = find_r_resources(unpacked, 0).ok_or("no R.framework with bin/Rscript in the installer")?;
    let home = r_home(root, version);
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&home);
    std::fs::rename(&res, &home).map_err(|e| format!("move R into {}: {e}", home.display()))?;
    relocate(&home)?;
    std::fs::write(home.join("VERSION"), version).map_err(|e| e.to_string())?;
    Ok(home)
}

/// CRAN's `bin/R` script names the folder R was built for. Point it at the private home.
fn relocate(home: &Path) -> Result<(), String> {
    let script = home.join("bin").join("R");
    let Ok(text) = std::fs::read_to_string(&script) else { return Ok(()) };
    let fixed: String = text.lines().map(|l| {
        if l.trim_start().starts_with("R_HOME_DIR=") { format!("{}R_HOME_DIR=\"{}\"", &l[..l.len() - l.trim_start().len()], home.display()) } else { l.to_string() }
    }).collect::<Vec<_>>().join("\n") + "\n";
    std::fs::write(&script, fixed).map_err(|e| format!("relocate R: {e}"))
}

fn find_r_resources(dir: &Path, depth: u32) -> Option<PathBuf> {
    if depth > 8 { return None; }
    if dir.file_name().is_some_and(|n| n == "Resources") && dir.join("bin").join("Rscript").is_file()
        && dir.components().any(|c| c.as_os_str() == "R.framework") {
        return Some(dir.to_path_buf());
    }
    let mut kids: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.is_symlink()).collect();
    kids.sort();
    kids.iter().find_map(|k| find_r_resources(k, depth + 1))
}

/// Offline install: the user picks an R installer file. It must match this computer's pinned
/// checksum before anything is unpacked (task A6).
pub fn install_from_file(file: &Path, root: &Path, pin: &RPin) -> Result<PathBuf, String> {
    install_from_file_with(file, root, pin, install_pkg)
}

fn install_from_file_with(file: &Path, root: &Path, pin: &RPin, install: impl Fn(&Path, &Path, &str) -> Result<PathBuf, String>) -> Result<PathBuf, String> {
    let d = pin.for_this_platform().ok_or_else(|| format!("no R pinned for {}", platform_key()))?;
    if !file.is_file() { return Err(format!("file not found: {}", file.display())); }
    verify_checksum(file, d).map_err(|e| format!("this file is not the pinned R {}: {e}", pin.r_version))?;
    install(file, root, &pin.r_version)
}

/// Where the R installer comes from: a copy shipped in the app, or the pinned download.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Shipped(PathBuf),
    Download(Download),
}

/// `Pelican Stats.app/Contents/Resources/runtime/` next to the running program (macOS bundle).
pub fn shipped_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("Resources").join("runtime"))
}

/// Use the shipped installer when it is there and its checksum passes; else the download (A4).
pub fn choose_source(pin: &RPin, shipped: Option<&Path>) -> Result<Source, String> {
    let d = pin.for_this_platform().ok_or_else(|| format!("no R pinned for {}", platform_key()))?;
    let name = d.url.rsplit('/').next().unwrap_or_default();
    if let Some(file) = shipped.map(|dir| dir.join(name)).filter(|f| f.is_file()) {
        if verify_checksum(&file, d).is_ok() { return Ok(Source::Shipped(file)); }
    }
    Ok(Source::Download(d.clone()))
}

/// Quarto (reports), pinned like R: version, per-platform URL and SHA-256 (task B5).
pub const QUARTO_JSON: &str = include_str!("../runtime/quarto-version.json");
pub fn quarto_pin() -> Result<RPin, String> { RPin::parse(QUARTO_JSON) }

/// Where the private Quarto is, or will be.
pub fn quarto_path() -> PathBuf {
    let v = quarto_pin().map(|p| p.r_version).unwrap_or_default();
    default_root().join(format!("quarto-{v}")).join("bin").join(if cfg!(windows) { "quarto.exe" } else { "quarto" })
}
/// The private Quarto, when it is installed.
pub fn quarto_program() -> Option<PathBuf> { Some(quarto_path()).filter(|p| p.is_file()) }

/// Unpack a checked Quarto archive into `<root>/quarto-<version>/` (macOS/Linux .tar.gz).
pub fn install_quarto(archive: &Path, root: &Path, version: &str) -> Result<PathBuf, String> {
    let home = root.join(format!("quarto-{version}"));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let st = std::process::Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(&home).status().map_err(|e| format!("tar: {e}"))?;
    if !st.success() { return Err(format!("could not unpack {}", archive.display())); }
    if !home.join("bin").join("quarto").is_file() { return Err("no bin/quarto in the Quarto archive".into()); }
    Ok(home)
}

/// R versions installed side by side in `root` (each in its own `R-<version>` folder), newest first.
pub fn installed_versions(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_str()?.strip_prefix("R-")?.to_string();
        e.path().join("bin").join(if cfg!(windows) { "Rscript.exe" } else { "Rscript" }).is_file().then_some(n)
    }).collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.split('.').map(|x| x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>()));
    v
}

/// Which R to run for a project made with `wanted` (B7): that version while it is still installed,
/// otherwise the app's pinned version. Returns (version, whether it matches what the project wants).
pub fn version_for(root: &Path, pin: &RPin, wanted: Option<&str>) -> (String, bool) {
    match wanted {
        Some(w) if installed_versions(root).iter().any(|v| v == w) => (w.to_string(), true),
        _ => (pin.r_version.clone(), wanted.is_none_or(|w| w == pin.r_version)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_pin() {
        let pin = RPin::shipped().expect("shipped pin parses");
        assert_eq!(pin.r_version, "4.6.1");
        assert!(pin.platforms.values().all(|d| d.is_pinned()), "every platform has a real SHA-256");
        assert!(pin.platforms.contains_key("macos-aarch64"));
        assert!(pin.platforms.values().all(|d| d.url.starts_with("https://")));
        assert!(RPin::parse("{}").is_err());
        assert!(RPin::parse(r#"{"r_version":"4.5","platforms":{}}"#).is_err());
    }

    fn fake_r(root: &Path, dir_version: &str, file_version: &str) {
        let home = r_home(root, dir_version);
        std::fs::create_dir_all(home.join("bin")).unwrap();
        std::fs::write(home.join("bin").join(if cfg!(windows) { "Rscript.exe" } else { "Rscript" }), "").unwrap();
        std::fs::write(home.join("VERSION"), file_version).unwrap();
    }

    #[test]
    fn detect() {
        let pin = RPin::shipped().unwrap();
        let tmp = std::env::temp_dir().join(format!("pelican-detect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        assert_eq!(super::detect(&tmp, &pin), RStatus::Missing);
        fake_r(&tmp, "4.4.1", "4.4.1");
        assert_eq!(super::detect(&tmp, &pin), RStatus::WrongVersion("4.4.1".into()));
        fake_r(&tmp, &pin.r_version, &pin.r_version);
        assert_eq!(super::detect(&tmp, &pin), RStatus::Found(pin.r_version.clone()));
        std::fs::write(r_home(&tmp, &pin.r_version).join("VERSION"), "9.9.9").unwrap();
        assert_eq!(super::detect(&tmp, &pin), RStatus::WrongVersion("9.9.9".into()));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn checksum() {
        let f = std::env::temp_dir().join(format!("pelican-sum-{}", std::process::id()));
        std::fs::write(&f, "abc").unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&f).unwrap(), good);
        let mk = |s: &str| Download { url: "https://x".into(), sha256: s.into() };
        assert!(verify_checksum(&f, &mk(good)).is_ok());
        assert!(verify_checksum(&f, &mk(&good.to_uppercase())).is_ok());
        assert!(verify_checksum(&f, &mk(&"0".repeat(64))).unwrap_err().contains("mismatch"));
        assert!(verify_checksum(&f, &mk("TBD")).unwrap_err().contains("TBD"));
        let _ = std::fs::remove_file(&f);
    }

    #[test]
    fn install_fixture() {
        let pin = RPin::shipped().unwrap();
        let tmp = std::env::temp_dir().join(format!("pelican-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        // Shape of an unpacked CRAN installer.
        let res = tmp.join("unpacked/R-fw.pkg/Payload/R.framework/Versions/4.5-arm64/Resources");
        std::fs::create_dir_all(res.join("bin")).unwrap();
        std::fs::write(res.join("bin/Rscript"), "").unwrap();
        std::fs::write(res.join("bin/R"), "#!/bin/sh\nR_HOME_DIR=\"/Library/Frameworks/R.framework/Resources\"\n").unwrap();
        let root = tmp.join("runtimes");
        assert_eq!(super::detect(&root, &pin), RStatus::Missing);
        let home = install_expanded(&tmp.join("unpacked"), &root, &pin.r_version).unwrap();
        assert_eq!(home, r_home(&root, &pin.r_version));
        let script = std::fs::read_to_string(home.join("bin/R")).unwrap();
        assert!(script.contains(&format!("R_HOME_DIR=\"{}\"", home.display())), "{script}");
        assert_eq!(super::detect(&root, &pin), RStatus::Found(pin.r_version.clone()));
        assert!(install_expanded(&tmp.join("nothing"), &root, "1.0.0").is_err());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn offline_file() {
        let tmp = std::env::temp_dir().join(format!("pelican-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let file = tmp.join("R.pkg");
        std::fs::write(&file, "abc").unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let pin_with = |sum: &str| {
            let mut p = RPin::shipped().unwrap();
            p.platforms.insert(platform_key(), Download { url: "https://x".into(), sha256: sum.into() });
            p
        };
        let fake = |_: &Path, root: &Path, v: &str| Ok(r_home(root, v));
        let root = tmp.join("runtimes");
        assert!(install_from_file_with(&file, &root, &pin_with(good), fake).is_ok());
        assert!(install_from_file_with(&file, &root, &pin_with(&"0".repeat(64)), fake).unwrap_err().contains("not the pinned"));
        assert!(install_from_file_with(&file, &root, &pin_with("TBD"), fake).unwrap_err().contains("TBD"));
        assert!(install_from_file_with(&tmp.join("missing.pkg"), &root, &pin_with(good), fake).unwrap_err().contains("not found"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn prefers_shipped() {
        let tmp = std::env::temp_dir().join(format!("pelican-ship-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let d = Download { url: "https://cran.example/R-test.pkg".into(), sha256: good.into() };
        let mut pin = RPin::shipped().unwrap();
        pin.platforms.insert(platform_key(), d.clone());
        // Nothing shipped: download.
        assert_eq!(choose_source(&pin, Some(&tmp)).unwrap(), Source::Download(d.clone()));
        assert_eq!(choose_source(&pin, None).unwrap(), Source::Download(d.clone()));
        // Shipped but damaged: download.
        std::fs::write(tmp.join("R-test.pkg"), "xyz").unwrap();
        assert_eq!(choose_source(&pin, Some(&tmp)).unwrap(), Source::Download(d.clone()));
        // Shipped and correct: use it.
        std::fs::write(tmp.join("R-test.pkg"), "abc").unwrap();
        assert_eq!(choose_source(&pin, Some(&tmp)).unwrap(), Source::Shipped(tmp.join("R-test.pkg")));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn quarto_pin() {
        let pin = super::quarto_pin().expect("quarto pin parses");
        assert_eq!(pin.r_version, "1.11.9");
        assert!(pin.platforms.values().all(|d| d.is_pinned() && d.url.starts_with("https://github.com/quarto-dev/")));
        assert!(pin.platforms.contains_key("macos-aarch64") && pin.platforms.contains_key("windows-x86_64"));
        // install from a tiny archive shaped like Quarto's
        let tmp = std::env::temp_dir().join(format!("pelican-quarto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("src/bin")).unwrap();
        std::fs::write(tmp.join("src/bin/quarto"), "#!/bin/sh\n").unwrap();
        let tgz = tmp.join("q.tar.gz");
        assert!(std::process::Command::new("tar").arg("-czf").arg(&tgz).arg("-C").arg(tmp.join("src")).arg(".").status().unwrap().success());
        let home = install_quarto(&tgz, &tmp.join("runtimes"), &pin.r_version).unwrap();
        assert!(home.ends_with("quarto-1.11.9") && home.join("bin/quarto").is_file());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn per_project() {
        let pin = RPin::shipped().unwrap();
        let tmp = std::env::temp_dir().join(format!("pelican-perproj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        fake_r(&tmp, "4.5.2", "4.5.2");
        fake_r(&tmp, &pin.r_version, &pin.r_version);
        std::fs::create_dir_all(tmp.join("downloads")).unwrap();
        assert_eq!(installed_versions(&tmp), vec![pin.r_version.clone(), "4.5.2".to_string()]);
        assert_eq!(version_for(&tmp, &pin, Some("4.5.2")), ("4.5.2".to_string(), true), "old project keeps its R");
        assert_eq!(version_for(&tmp, &pin, None), (pin.r_version.clone(), true));
        assert_eq!(version_for(&tmp, &pin, Some("4.4.0")), (pin.r_version.clone(), false), "not installed: app's R");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

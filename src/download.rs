//! Download a pinned file with progress, resume after an interruption, then check its SHA-256
//! (docs/TASKS.md, task A4).
#![allow(dead_code)]

use crate::runtime::{verify_checksum, Download};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Progress: bytes done and total (None when the server does not say).
pub type Progress<'a> = &'a mut dyn FnMut(u64, Option<u64>);

/// Fetch `d.url` to `dest`. A partial file `<dest>.part` is continued, not restarted.
/// The finished file is renamed into place only after its checksum passes.
pub fn fetch(d: &Download, dest: &Path, progress: Progress) -> Result<PathBuf, String> {
    let part = dest.with_extension(format!("{}part", dest.extension().map(|e| format!("{}.", e.to_string_lossy())).unwrap_or_default()));
    if let Some(dir) = dest.parent() { std::fs::create_dir_all(dir).map_err(|e| e.to_string())?; }
    let done = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);

    let (mut reader, total, start): (Box<dyn Read>, Option<u64>, u64) = if let Some(path) = d.url.strip_prefix("file://") {
        let mut f = std::fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
        let len = f.metadata().map(|m| m.len()).ok();
        std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(done)).map_err(|e| e.to_string())?;
        (Box::new(f), len, done)
    } else {
        let mut req = ureq::get(&d.url);
        if done > 0 { req = req.set("Range", &format!("bytes={done}-")); }
        let resp = req.call().map_err(|e| format!("download failed: {e}"))?;
        let resumed = resp.status() == 206;
        let len = resp.header("Content-Length").and_then(|v| v.parse::<u64>().ok());
        let start = if resumed { done } else { 0 };
        (Box::new(resp.into_reader()), len.map(|l| l + start), start)
    };

    let mut out = OpenOptions::new().create(true).write(true).append(start > 0).truncate(start == 0).open(&part).map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut n_done = start;
    progress(n_done, total);
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("download interrupted: {e} (run again to continue)"))?;
        if n == 0 { break; }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        n_done += n as u64;
        progress(n_done, total);
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);

    if let Err(e) = verify_checksum(&part, d) {
        let _ = std::fs::remove_file(&part); // a bad file must not be continued later
        return Err(e);
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    Ok(dest.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::sha256_file;

    #[test]
    fn file_url() {
        let dir = std::env::temp_dir().join(format!("pelican-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.bin");
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&src, &data).unwrap();
        let sum = sha256_file(&src).unwrap();
        let d = Download { url: format!("file://{}", src.display()), sha256: sum.clone() };
        let dest = dir.join("out.bin");

        // Resume: a partial file with the first 50 000 bytes already there.
        std::fs::write(dir.join("out.bin.part"), &data[..50_000]).unwrap();
        let mut seen = Vec::new();
        fetch(&d, &dest, &mut |done, total| seen.push((done, total))).unwrap();
        assert_eq!(seen.first().unwrap().0, 50_000, "continued, not restarted");
        assert_eq!(seen.last().unwrap(), &(200_000, Some(200_000)));
        assert_eq!(sha256_file(&dest).unwrap(), sum);
        assert!(!dir.join("out.bin.part").exists());

        // A wrong checksum is refused and leaves nothing behind.
        let bad = Download { url: d.url.clone(), sha256: "0".repeat(64) };
        let dest2 = dir.join("bad.bin");
        assert!(fetch(&bad, &dest2, &mut |_, _| {}).unwrap_err().contains("mismatch"));
        assert!(!dest2.exists() && !dir.join("bad.bin.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

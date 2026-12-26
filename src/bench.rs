//! Benchmark harness (docs/TASKS.md, C3): compare Pelican Stats' numbers with saved Stata output.
//! Each benchmark folder in bench/ holds a do-file, the data it uses and `expected.txt`, which Stata
//! wrote (`name = value` per line). A run compares the values Pelican Stats gives with a relative
//! tolerance and appends one line to bench/results.jsonl: pass/fail, largest difference, date, versions.
#![cfg(test)]

use std::collections::BTreeMap;
use std::path::Path;

/// `name = value` lines; `*` comments and blank lines are skipped.
pub fn read_values(text: &str) -> BTreeMap<String, f64> {
    text.lines().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('*')).filter_map(|l| {
        let (k, v) = l.split_once('=')?;
        Some((k.trim().to_string(), v.trim().parse::<f64>().ok()?))
    }).collect()
}

#[derive(Debug)]
pub struct Outcome {
    pub pass: bool,
    pub max_rel_diff: f64,
    pub problems: Vec<String>,
}

/// Every expected value must be present and within `tol` (relative; absolute near zero).
pub fn compare(expected: &BTreeMap<String, f64>, got: &BTreeMap<String, f64>, tol: f64) -> Outcome {
    let mut worst = 0.0_f64;
    let mut problems = vec![];
    for (k, &e) in expected {
        match got.get(k) {
            None => problems.push(format!("{k}: missing")),
            Some(&g) => {
                let d = (g - e).abs() / e.abs().max(1.0);
                worst = worst.max(d);
                if d > tol { problems.push(format!("{k}: Stata {e}, Pelican {g}")); }
            }
        }
    }
    Outcome { pass: problems.is_empty(), max_rel_diff: worst, problems }
}

/// Append one result line to bench/results.jsonl.
pub fn record(bench_dir: &Path, name: &str, o: &Outcome) -> std::io::Result<()> {
    use std::io::Write;
    let r = crate::runtime::RPin::shipped().map(|p| p.r_version).unwrap_or_default();
    let snap = crate::packages::Lock::shipped().ok().and_then(|l| l.snapshot_date().map(String::from)).unwrap_or_default();
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let line = serde_json::json!({ "bench": name, "pass": o.pass, "max_rel_diff": o.max_rel_diff, "problems": o.problems,
        "unix_time": secs, "r": r, "snapshot": snap, "app": env!("CARGO_PKG_VERSION") });
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(bench_dir.join("results.jsonl"))?;
    writeln!(f, "{line}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness() {
        let e = read_values("* from Stata\nN = 74\nmean = 6165.2568\n\nsd = 2949.4959\n");
        assert_eq!(e.len(), 3);
        let mut g = e.clone();
        assert!(compare(&e, &g, 1e-6).pass);
        g.insert("mean".into(), 6165.2568 * (1.0 + 1e-9));
        assert!(compare(&e, &g, 1e-6).pass, "tiny rounding passes");
        g.insert("sd".into(), 2950.0);
        let o = compare(&e, &g, 1e-6);
        assert!(!o.pass && o.problems[0].starts_with("sd:") && o.max_rel_diff > 1e-4);
        g.remove("N");
        assert!(compare(&e, &g, 1e-6).problems.iter().any(|p| p == "N: missing"));
        // the shipped summarize benchmark has Stata's numbers
        let shipped = read_values(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/bench/summarize/expected.txt")).unwrap());
        assert!(shipped.contains_key("price_mean") && shipped["price_N"] == 74.0);
        let dir = std::env::temp_dir().join(format!("pelican-bench-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "harness-self-test", &o).unwrap();
        assert!(std::fs::read_to_string(dir.join("results.jsonl")).unwrap().contains("\"pass\":false"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Writes bench/data/cars.csv, the example data every benchmark uses (run once, keep the file).
    #[test]
    #[ignore]
    fn export_cars() {
        let out = concat!(env!("CARGO_MANIFEST_DIR"), "/bench/data/cars.csv");
        crate::data::write_csv(&crate::data::example_cars(), out).unwrap();
    }

    /// Run `bench/<name>/commands.do` in the app and compare its scalars with `expected.txt`.
    fn bench(name: &str) {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("bench");
        let expected = read_values(&std::fs::read_to_string(base.join(name).join("expected.txt")).unwrap());
        let mut it = crate::commands::Interp::new();
        let t = std::time::Instant::now();
        let out = it.run(&std::fs::read_to_string(base.join(name).join("commands.do")).unwrap());
        assert!(it.r_running().is_some(), "needs the private R");
        for (k, l) in &out.lines { assert!(*k != crate::commands::Kind::Err, "{name}: {l}"); }
        let o = compare(&expected, &it.ado.scalars(), 1e-6);
        println!("{name}: {} values, max relative difference {:e}, {:?}", expected.len(), o.max_rel_diff, t.elapsed());
        record(&base, name, &o).unwrap();
        assert!(o.pass, "{name}: {:#?}", o.problems);
    }

    #[test] #[ignore] fn summarize() { bench("summarize"); }
    #[test] #[ignore] fn tables() { bench("tables"); }
    #[test] #[ignore] fn models() { bench("models"); }
    #[test] #[ignore] fn hypothesis() { bench("hypothesis"); }
    #[test] #[ignore] fn survival() { bench("survival"); }
}

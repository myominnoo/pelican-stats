//! The list of commands we cover (docs/TASKS.md, E1 and E2): bench/coverage.csv must name every
//! command of the app, and bench/report.md says how many of them passed a benchmark.
#![cfg(test)]
use std::path::Path;

struct Row { command: String, tier: u8, status: String, benchmark: String, source: String }

fn base() -> std::path::PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("bench") }

fn rows() -> Vec<Row> {
    let text = std::fs::read_to_string(base().join("coverage.csv")).unwrap();
    crate::data::parse_csv(&text, ',').into_iter().skip(1).map(|r| {
        assert_eq!(r.len(), 7, "{r:?}: seven columns");
        Row { command: r[0].clone(), tier: r[1].parse().unwrap(), status: r[2].clone(), benchmark: r[4].clone(), source: r[5].clone() }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn valid() {
        let rows = rows();
        let tests = ["commands.rs", "ado.rs", "frames.rs", "rcmd.rs", "report.rs", "mata.rs"].map(|f| { let t = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(f)).unwrap(); t.split("mod tests").nth(1).unwrap_or("").to_string() }).join(" ");
        let mut seen = std::collections::HashSet::new();
        for r in &rows {
            assert!(seen.insert(&r.command), "{} is listed twice", r.command);
            assert!(["done", "partial", "missing"].contains(&r.status.as_str()) && (1..=3).contains(&r.tier), "{}", r.command);
            assert!(r.benchmark.is_empty() || base().join(&r.benchmark).join("expected.txt").exists(), "{}: benchmark {} not found", r.command, r.benchmark);
            if !r.benchmark.is_empty() {
                let code = std::fs::read_to_string(base().join(&r.benchmark).join("commands.do")).unwrap();
                assert!(code.split_whitespace().any(|w| w == r.command), "{} does not run {}", r.benchmark, r.command);
            }
            assert_eq!(r.source == "Stata 14.1" || r.source == "R", !r.benchmark.is_empty(), "{}: a benchmark needs its source, Stata 14.1 or R", r.command);
            let known = crate::commands::is_builtin(&r.command) || ["mata", "matrix"].contains(&r.command.as_str());
            if r.source == "app tests" { assert!(tests.contains(&r.command), "no test uses {}", r.command); }
            assert_eq!(known, r.status != "missing", "{}: status and program differ", r.command);
        }
        for name in crate::rcmd::names() { assert!(seen.iter().any(|c| *c == name), "{name} is not in bench/coverage.csv"); }
    }

    /// Writes bench/report.md from the newest result of each benchmark; fails when it was out of date
    /// about a benchmark that does not pass.
    #[test]
    fn report() {
        let mut last: BTreeMap<String, (bool, f64)> = BTreeMap::new();
        for l in std::fs::read_to_string(base().join("results.jsonl")).unwrap().lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            last.insert(v["bench"].as_str().unwrap().into(), (v["pass"].as_bool().unwrap(), v["max_rel_diff"].as_f64().unwrap()));
        }
        let mut out = String::from("# Coverage report\n\nMade by `cargo test coverage::tests::report` from `coverage.csv` and `results.jsonl`.\n\"Checked against R\" means R's own functions gave the same numbers. It is not a check against Stata.\n\n| Tier | Commands | Done | Partial | Missing | Passed against Stata | Passed against R |\n|---|---|---|---|---|---|---|\n");
        let rows = rows();
        for tier in 1..=3 {
            let t: Vec<&Row> = rows.iter().filter(|r| r.tier == tier).collect();
            if t.is_empty() { continue; }
            let n = |s: &str| t.iter().filter(|r| r.status == s).count();
            let passed = |s: &str| t.iter().filter(|r| r.source == s && last.get(&r.benchmark).is_some_and(|b| b.0)).count();
            out += &format!("| {tier} | {} | {} | {} | {} | {} | {} |\n", t.len(), n("done"), n("partial"), n("missing"), passed("Stata 14.1"), passed("R"));
        }
        out += "\n| Benchmark | Result | Largest relative difference |\n|---|---|---|\n";
        for (name, (pass, diff)) in &last { out += &format!("| {name} | {} | {diff:.1e} |\n", if *pass { "pass" } else { "FAIL" }); }
        std::fs::write(base().join("report.md"), out).unwrap();
        for (name, (pass, _)) in &last { assert!(pass, "benchmark {name} failed at its last run"); }
    }
}

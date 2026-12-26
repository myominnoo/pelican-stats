//! Privacy-safe dataset context for AI requests. This contains aggregates, never row values.
use crate::data::{Col, Dataset, Var};
use std::collections::HashSet;

pub fn describe(data: &Dataset) -> String {
    let mut out = format!("Dataset metadata (no row values): observations={}\n", count(data.nobs()));
    for var in &data.vars {
        out.push_str(&format!(
            "- name={:?}; label={:?}; type={}; summary: {}\n",
            var.name,
            var.label,
            var.type_name(),
            summary(var),
        ));
    }
    out
}

fn summary(var: &Var) -> String {
    match &*var.col {
        Col::Num(values) => {
            let present: Vec<f64> = values.iter().copied().filter(|value| !value.is_nan()).collect();
            let mut parts = vec![format!("count={}", count(present.len()))];
            add_missing(&mut parts, values.len() - present.len());
            if !present.is_empty() {
                let mean = present.iter().sum::<f64>() / present.len() as f64;
                parts.push(format!("mean={mean:.6}"));
                if !is_identifier_or_birth_date(var) {
                    parts.push(format!("min={:.6}", present.iter().copied().fold(f64::INFINITY, f64::min)));
                    parts.push(format!("max={:.6}", present.iter().copied().fold(f64::NEG_INFINITY, f64::max)));
                }
            }
            parts.join(", ")
        }
        Col::Str(values) => {
            let present: Vec<&str> = values.iter().map(String::as_str).filter(|value| !value.is_empty()).collect();
            let mut parts = vec![format!("count={}", count(present.len()))];
            add_missing(&mut parts, values.len() - present.len());
            let unique = present.into_iter().collect::<HashSet<_>>().len();
            parts.push(format!("unique={}", count(unique)));
            parts.join(", ")
        }
    }
}

fn count(value: usize) -> String {
    if value < 5 { "suppressed (<5)".into() } else { value.to_string() }
}

fn add_missing(parts: &mut Vec<String>, missing: usize) {
    if missing > 0 {
        parts.push(format!("missing={}", count(missing)));
    }
}

fn is_identifier_or_birth_date(var: &Var) -> bool {
    let text = format!("{} {}", var.name, var.label).to_lowercase().replace(['-', '_'], " ");
    let words: Vec<&str> = text.split_whitespace().collect();
    words.contains(&"id")
        || words.contains(&"identifier")
        || words.contains(&"dob")
        || text.contains("date of birth")
        || text.contains("birth date")
        || text.contains("birthdate")
        || text.contains("birthday")
}

#[cfg(test)]
#[test]
fn privacy_rules() {
    let var = |name: &str, label: &str, col: Col| Var { name: name.into(), label: label.into(), col: col.into() };
    let data = Dataset {
        vars: vec![
            var("patient_id", "Patient identifier", Col::Num(vec![10., 20., 30., 40., 50., 60.])),
            var("dob", "Date of birth", Col::Num(vec![1., 2., 3., 4., 5., 6.])),
            var("age", "Age", Col::Num(vec![20., 30., 40., 50., 60., f64::NAN])),
            var("site", "Clinic", Col::Str(vec!["secret-a".into(), "secret-b".into(), "".into()])),
        ],
        ..Default::default()
    };
    let metadata = describe(&data);
    let patient = metadata.lines().find(|line| line.contains("patient_id")).unwrap();
    let dob = metadata.lines().find(|line| line.contains("name=\"dob\"")).unwrap();
    let age = metadata.lines().find(|line| line.contains("name=\"age\"")).unwrap();

    assert!(!patient.contains("min=") && !patient.contains("max="));
    assert!(!dob.contains("min=") && !dob.contains("max="));
    assert!(age.contains("min=20.000000") && age.contains("max=60.000000"));
    assert!(metadata.contains("missing=suppressed (<5)"));
    assert!(metadata.contains("unique=suppressed (<5)"));
    assert!(!metadata.contains("secret-a") && !metadata.contains("secret-b"));
}

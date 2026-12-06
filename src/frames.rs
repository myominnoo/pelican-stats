//! Many datasets in memory (task M1; PLAN §10). One dataset is active: `Interp::ds`. The others
//! wait here by name. Loading a file adds a dataset; it never replaces another one.

use crate::data::Dataset;

#[derive(Default)]
pub struct Frames {
    /// The active dataset's name ("" before anything is loaded).
    pub active: String,
    /// The other datasets, newest first.
    pub others: Vec<(String, Dataset)>,
}

impl Frames {
    /// A name not used yet: `base`, then `base2`, `base3` ...
    pub fn unique(&self, base: &str) -> String {
        let base = clean(base);
        let taken = |n: &str| n == self.active || self.others.iter().any(|(m, _)| m == n);
        if !taken(&base) { return base; }
        (2..).map(|i| format!("{base}{i}")).find(|n| !taken(n)).unwrap()
    }

    /// Make `new` the active dataset under a name from `base`; the old active one is kept.
    /// Returns the new name.
    pub fn add(&mut self, active: &mut Dataset, new: Dataset, base: &str) -> String {
        let name = self.unique(base);
        let old = std::mem::replace(active, new);
        if !self.active.is_empty() || !old.vars.is_empty() {
            let old_name = if self.active.is_empty() { self.unique("default") } else { self.active.clone() };
            self.others.insert(0, (old_name, old));
        }
        self.active = name.clone();
        name
    }

    /// Every dataset, active first: (name, variables, observations, active).
    pub fn list<'a>(&'a self, active: &'a Dataset) -> Vec<(&'a str, &'a Dataset, bool)> {
        let mut v = vec![];
        if !self.active.is_empty() { v.push((self.active.as_str(), active, true)); }
        v.extend(self.others.iter().map(|(n, d)| (n.as_str(), d, false)));
        v
    }
}

/// A dataset name from a file name: the stem, letters, digits and `_` only, not starting with a digit.
pub fn name_from_path(path: &str) -> String {
    let stem = std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("data");
    clean(stem)
}

fn clean(s: &str) -> String {
    let mut n: String = s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if n.is_empty() || n.starts_with(|c: char| c.is_ascii_digit()) { n.insert(0, '_'); }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list() {
        let mut f = Frames::default();
        let mut active = Dataset::default();
        assert!(f.list(&active).is_empty());
        let mut a = crate::data::example_cars();
        a.label = "A".into();
        assert_eq!(f.add(&mut active, a, "cars"), "cars");
        assert_eq!(f.list(&active).len(), 1, "empty start is not kept");
        let mut b = crate::data::example_cars();
        b.label = "B".into();
        assert_eq!(f.add(&mut active, b, "cars"), "cars2", "same file twice gets a new name");
        let l = f.list(&active);
        assert_eq!(l.iter().map(|x| (x.0, x.2)).collect::<Vec<_>>(), vec![("cars2", true), ("cars", false)], "active first");
        assert_eq!(active.label, "B");
        assert_eq!(l[1].1.label, "A", "the first dataset is kept, not replaced");
        assert_eq!(name_from_path("/x/My data-2024.dta"), "My_data_2024");
        assert_eq!(name_from_path("2024.csv"), "_2024");
    }
}

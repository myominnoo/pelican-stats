//! Many datasets in memory (task M1; PLAN §10). One dataset is active: `Interp::ds`. The others
//! wait here by name. Loading a file adds a dataset; it never replaces another one.

use crate::data::Dataset;

#[derive(Clone, Default)]
pub struct Frames {
    /// The active dataset's name ("" before anything is loaded).
    pub active: String,
    /// The other datasets, newest first.
    pub others: Vec<(String, Dataset)>,
    /// Display order: the order datasets were loaded. Switching doesn't move them.
    pub order: Vec<String>,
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
        self.order.push(name.clone());
        name
    }

    /// Every dataset in load order (fixed; the active one stays where it is): (name, data, active).
    pub fn list<'a>(&'a self, active: &'a Dataset) -> Vec<(&'a str, &'a Dataset, bool)> {
        let mut v: Vec<(&str, &Dataset, bool)> = self.order.iter().filter_map(|n| {
            if *n == self.active { Some((n.as_str(), active, true)) } else { self.others.iter().find(|(m, _)| m == n).map(|(m, d)| (m.as_str(), d, false)) }
        }).collect();
        // a dataset kept from before the list started (the first, unnamed "default")
        for (n, d) in &self.others { if !self.order.contains(n) { v.push((n.as_str(), d, false)); } }
        v
    }
}

impl Frames {
    fn find(&self, name: &str) -> Option<usize> { self.others.iter().position(|(n, _)| n == name) }
    fn exists(&self, name: &str) -> bool { name == self.active || self.find(name).is_some() }

    /// The active dataset was cleared: its name goes too.
    pub fn forget_active(&mut self) {
        let old = std::mem::take(&mut self.active);
        self.order.retain(|n| *n != old);
    }
    /// Name an active dataset that has none yet (made with `set obs`).
    pub fn name_active(&mut self, base: &str) {
        if !self.active.is_empty() { return; }
        self.active = self.unique(base);
        self.order.push(self.active.clone());
    }

    /// Make `name` the active dataset (M2).
    pub fn change(&mut self, active: &mut Dataset, name: &str) -> Result<(), String> {
        if name == self.active { return Ok(()); }
        let i = self.find(name).ok_or_else(|| format!("dataset {name} not found"))?;
        let (n, d) = self.others.remove(i);
        let old = std::mem::replace(active, d);
        let old_name = std::mem::replace(&mut self.active, n);
        if !old_name.is_empty() { self.others.insert(0, (old_name, old)); }
        Ok(())
    }
    /// Remove a dataset that is not active (like Stata, the active one can't be dropped).
    pub fn drop(&mut self, name: &str) -> Result<(), String> {
        if name == self.active { return Err(format!("cannot drop the active dataset {name}; frame change to another first")); }
        let i = self.find(name).ok_or_else(|| format!("dataset {name} not found"))?;
        self.others.remove(i);
        self.order.retain(|n| n != name);
        Ok(())
    }
    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), String> {
        let new = clean(new);
        if self.exists(&new) { return Err(format!("dataset {new} already exists")); }
        if let Some(o) = self.order.iter_mut().find(|n| *n == old) { *o = new.clone(); }
        if old == self.active { self.active = new; return Ok(()); }
        let i = self.find(old).ok_or_else(|| format!("dataset {old} not found"))?;
        self.others[i].0 = new;
        Ok(())
    }
    /// Copy a dataset under a new name; the copy is not active.
    pub fn copy(&mut self, active: &Dataset, from: &str, to: &str) -> Result<(), String> {
        let to = clean(to);
        if self.exists(&to) { return Err(format!("dataset {to} already exists")); }
        let d = if from == self.active { active.clone() } else { self.others[self.find(from).ok_or_else(|| format!("dataset {from} not found"))?].1.clone() };
        self.order.push(to.clone());
        self.others.insert(0, (to, d));
        Ok(())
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
        assert_eq!(l.iter().map(|x| (x.0, x.2)).collect::<Vec<_>>(), vec![("cars", false), ("cars2", true)], "load order, active marked");
        assert_eq!(active.label, "B");
        assert_eq!(l[0].1.label, "A", "the first dataset is kept, not replaced");
        assert_eq!(name_from_path("/x/My data-2024.dta"), "My_data_2024");
        assert_eq!(name_from_path("2024.csv"), "_2024");
    }

    #[test]
    fn commands() {
        let mut f = Frames::default();
        let mut active = Dataset::default();
        let mk = |l: &str| { let mut d = crate::data::example_cars(); d.label = l.into(); d };
        f.add(&mut active, mk("A"), "a");
        f.add(&mut active, mk("B"), "b");
        f.change(&mut active, "a").unwrap();
        assert_eq!((f.active.as_str(), active.label.as_str()), ("a", "A"));
        assert!(f.drop("a").is_err(), "active can't be dropped");
        f.copy(&active, "a", "a_copy").unwrap();
        assert!(f.copy(&active, "a", "b").is_err(), "name taken");
        f.rename("b", "bee").unwrap();
        f.drop("a_copy").unwrap();
        assert!(f.change(&mut active, "nope").is_err());
        let names: Vec<&str> = f.list(&active).iter().map(|x| x.0).collect();
        assert_eq!(names, vec!["a", "bee"], "order stays fixed after switching");
        f.change(&mut active, "bee").unwrap();
        assert_eq!(active.label, "B");
    }
}

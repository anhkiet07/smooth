//! Which files in a folder have just arrived there, and are complete.
use std::collections::{HashMap, HashSet};

/// What browsers and others call a file they are not done with.
const UNDONE: [&str; 9] = ["crdownload", "part", "partial", "tmp", "download", "opdownload", "filepart", "aria2", "!ut"];

fn undone(name: &str) -> bool {
    let ending = name.rsplit_once('.').map_or("", |x| x.1);
    name.starts_with(['.', '~']) || UNDONE.iter().any(|e| ending.eq_ignore_ascii_case(e))
}

#[derive(Debug, Default)]
pub struct Arrivals {
    known: HashSet<String>,
    /// Those that may still be growing, and how large they were.
    waiting: HashMap<String, u64>,
}
impl Arrivals {
    /// What is there already is no news.
    pub fn new(there: Vec<(String, u64)>) -> Arrivals {
        Arrivals { known: there.into_iter().filter(|f| f.1 > 0).map(|f| f.0).collect(), ..Default::default() }
    }
    /// Takes the names and sizes of all files in the folder. Those that have arrived since the last time.
    pub fn look(&mut self, there: Vec<(String, u64)>) -> Vec<String> {
        // What is gone may come again under the same name.
        self.known.retain(|k| there.iter().any(|f| f.0 == *k));
        let was = std::mem::take(&mut self.waiting);
        let mut new = vec![];
        for (name, size) in there {
            // An empty file only keeps the place for one to come.
            if size == 0 || undone(&name) || self.known.contains(&name) {
                continue;
            }
            if was.get(&name) == Some(&size) {
                self.known.insert(name.clone());
                new.push(name);
            } else {
                self.waiting.insert(name, size);
            }
        }
        new
    }
    /// Whether to look again soon.
    pub fn waits(&self) -> bool {
        !self.waiting.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn there(v: &[(&str, u64)]) -> Vec<(String, u64)> {
        v.iter().map(|f| (f.0.to_string(), f.1)).collect()
    }
    #[test]
    fn a_download_counts_once_it_is_complete() {
        let mut a = Arrivals::new(there(&[("old.pdf", 5)]));
        assert!(a.look(there(&[("old.pdf", 5), ("Unconfirmed 1.crdownload", 9)])).is_empty());
        assert!(!a.waits(), "it will get another name");
        assert!(a.look(there(&[("old.pdf", 5), ("new.pdf", 9)])).is_empty());
        assert!(a.waits());
        assert_eq!(a.look(there(&[("old.pdf", 5), ("new.pdf", 9)])), ["new.pdf"]);
        assert!(a.look(there(&[("old.pdf", 5), ("new.pdf", 9)])).is_empty());
        assert!(!a.waits());
    }
    #[test]
    fn what_grows_or_is_empty_has_to_wait() {
        let mut a = Arrivals::default();
        a.look(there(&[("a.zip", 1), ("b.zip", 0)]));
        assert!(a.look(there(&[("a.zip", 2), ("b.zip", 0)])).is_empty());
        assert_eq!(a.look(there(&[("a.zip", 2), ("b.zip", 7)])), ["a.zip"]);
        assert_eq!(a.look(there(&[("a.zip", 2), ("b.zip", 7)])), ["b.zip"]);
    }
    #[test]
    fn a_name_can_come_again() {
        let mut a = Arrivals::new(there(&[("a.pdf", 1)]));
        a.look(vec![]);
        a.look(there(&[("a.pdf", 3)]));
        assert_eq!(a.look(there(&[("a.pdf", 3)])), ["a.pdf"]);
    }
}

//! Several apps in one tile on the desktop.
use crate::config::Look;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub id: u32,
    pub name: String,
    /// App ids.
    pub apps: Vec<String>,
}

/// The number of the tile for what is on the desktop and in no group.
pub const REST: u32 = 0;

/// What is on the desktop of Windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Contents {
    /// The folders it comes from.
    pub dirs: Vec<String>,
    /// Paths, and things such as the recycle bin as `::{…}`.
    pub items: Vec<String>,
}

/// The groups as they are shown: without files that are gone from the desktop, and with a last one for the rest.
/// The settings keep what is gone, as it may be back when a drive or a cloud folder is.
pub fn shown(groups: &[Group], here: &Contents) -> Vec<Group> {
    let gone = |a: &String| {
        let dir = std::path::Path::new(a).parent().map(|p| p.to_string_lossy());
        !here.items.contains(a) && dir.is_some_and(|d| here.dirs.iter().any(|x| x.eq_ignore_ascii_case(&d)))
    };
    let mut v: Vec<Group> = groups.iter().map(|g| Group { apps: g.apps.iter().filter(|a| !gone(a)).cloned().collect(), ..g.clone() }).filter(|g| !g.apps.is_empty()).collect();
    let rest: Vec<String> = here.items.iter().filter(|i| !groups.iter().any(|g| g.apps.contains(i))).cloned().collect();
    if !rest.is_empty() {
        v.push(Group { id: REST, name: String::new(), apps: rest });
    }
    v
}

impl Look {
    /// Whether the groups are stacks.
    pub fn stacks(&self) -> bool {
        self.desk_groups && self.desk_stacks
    }
    pub fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }
    /// An app is in one group at most.
    pub fn group_of(&self, app: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.apps.iter().any(|a| a == app))
    }
    /// Put an app into a group, or into a new one. It leaves the one it was in. Returns the group.
    pub fn put(&mut self, app: &str, into: Option<u32>) -> Option<u32> {
        let id = match into {
            Some(id) => self.group(id)?.id,
            None => (1..).find(|n| self.group(*n).is_none())?,
        };
        if into.is_none() {
            self.groups.push(Group { id, ..Group::default() });
        } else if self.group_of(app).is_some_and(|g| g.id == id) {
            return into;
        }
        for g in &mut self.groups {
            g.apps.retain(|a| a != app);
            if g.id == id {
                g.apps.push(app.into());
            }
        }
        self.sweep_groups();
        Some(id)
    }
    pub fn take_out(&mut self, app: &str) {
        self.groups.iter_mut().for_each(|g| g.apps.retain(|a| a != app));
        self.sweep_groups();
    }
    /// Empty groups go, and nothing is there twice.
    pub fn sweep_groups(&mut self) {
        let (mut ids, mut apps) = (std::collections::HashSet::from([REST]), std::collections::HashSet::new());
        self.groups.retain_mut(|g| {
            if !ids.insert(g.id) {
                return false;
            }
            g.apps.retain(|a| !a.is_empty() && apps.insert(a.clone()));
            !g.apps.is_empty()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    fn apps(l: &Look, id: u32) -> Vec<&str> {
        l.group(id).map_or(vec![], |g| g.apps.iter().map(|a| a.as_str()).collect())
    }

    #[test]
    fn an_app_is_in_one_group() {
        let mut l = Look::default();
        assert_eq!(l.put("a", None), Some(1));
        assert_eq!(l.put("b", Some(1)), Some(1));
        assert_eq!(l.put("b", Some(1)), Some(1));
        assert_eq!(apps(&l, 1), ["a", "b"]);
        assert_eq!(l.put("a", None), Some(2));
        assert_eq!((apps(&l, 1), apps(&l, 2)), (vec!["b"], vec!["a"]));
        assert_eq!(l.group_of("a").map(|g| g.id), Some(2));
        // No such group.
        assert_eq!(l.put("a", Some(7)), None);
        assert_eq!(apps(&l, 2), ["a"]);
    }
    #[test]
    fn a_group_goes_with_its_last_app() {
        let mut l = Look::default();
        l.put("a", None);
        l.put("b", None);
        l.take_out("a");
        assert_eq!(l.groups.len(), 1);
        // The other keeps its number, and the free one is used again.
        assert_eq!(l.put("c", None), Some(1));
        assert_eq!(apps(&l, 2), ["b"]);
    }
    #[test]
    fn nothing_on_the_desktop_is_lost() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let group = |id, apps: &[&str]| Group { id, name: String::new(), apps: s(apps) };
        let here = Contents { dirs: s(&[r"C:\D"]), items: s(&[r"C:\D\a.lnk", r"C:\D\new.txt", "::{bin}"]) };
        let all = [group(1, &[r"C:\D\a.lnk", r"c:\d\old.lnk", "Mail"]), group(2, &[r"C:\D\old.txt"]), group(3, &[r"C:\Other\x.exe"])];
        assert_eq!(shown(&all, &here), [group(1, &[r"C:\D\a.lnk", "Mail"]), group(3, &[r"C:\Other\x.exe"]), group(REST, &[r"C:\D\new.txt", "::{bin}"])]);
        // As long as nobody has looked, everything is there.
        assert_eq!(shown(&all, &Contents::default()), all);
    }
    #[test]
    fn a_file_with_mistakes_is_put_right() {
        let c = Config::parse("[[look.groups]]\nid = 1\nname = \"Work\"\napps = [\"a\", \"a\", \"b\"]\n[[look.groups]]\nid = 1\napps = [\"c\"]\n[[look.groups]]\nid = 2\napps = [\"b\"]\n[[look.groups]]\nid = 3\napps = [\"c\"]");
        assert_eq!(c.look.groups.iter().map(|g| g.id).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(apps(&c.look, 1), ["a", "b"]);
        // Saved and read again it is the same.
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }
}

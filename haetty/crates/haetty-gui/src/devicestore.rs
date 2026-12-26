use std::path::{Path, PathBuf};

use crate::devices::{key, RECENT_DAYS};

const RECENT_KEPT: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Store {
    pub favourites: Vec<String>,
    pub recent: Vec<(String, u64)>,
}

fn usable(name: &str) -> Option<&str> {
    let n = name.trim();
    let k = key(n);
    (!k.is_empty() && !n.contains(char::is_whitespace)).then_some(n)
}

impl Store {
    pub fn parse(text: &str) -> Store {
        let mut s = Store::default();
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                ["recent", name, at] => {
                    if let Ok(at) = at.parse::<u64>() {
                        s.note_recent(name, at);
                    }
                }
                [name] => {
                    if let Some(n) = usable(name) {
                        if !s.is_favourite(n) {
                            s.favourites.push(n.to_string());
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for f in &self.favourites {
            out.push_str(f);
            out.push('\n');
        }
        for (name, at) in &self.recent {
            out.push_str(&format!("recent {name} {at}\n"));
        }
        out
    }

    pub fn is_favourite(&self, name: &str) -> bool {
        let k = key(name);
        self.favourites.iter().any(|f| key(f) == k)
    }

    pub fn toggle_by(&mut self, name: &str, same: impl Fn(&str) -> bool) -> bool {
        let Some(n) = usable(name) else { return false };
        let before = self.favourites.len();
        self.favourites.retain(|f| !same(f));
        if self.favourites.len() != before {
            return false;
        }
        self.favourites.push(n.to_string());
        true
    }

    pub fn note_recent(&mut self, name: &str, at: u64) -> bool {
        let Some(n) = usable(name) else { return false };
        let k = key(n);
        if self.recent.iter().any(|(m, t)| key(m) == k && *t >= at) {
            return false;
        }
        self.recent.retain(|(m, _)| key(m) != k);
        self.recent.push((n.to_string(), at));
        self.recent.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
        self.recent.truncate(RECENT_KEPT);
        true
    }

    pub fn forget_old(&mut self, now: u64) -> bool {
        let since = now.saturating_sub(RECENT_DAYS * 86_400);
        let before = self.recent.len();
        self.recent.retain(|(_, t)| *t >= since);
        self.recent.len() != before
    }
}

pub fn file() -> PathBuf {
    haetty_proto::paths::state_dir().join("devices")
}

pub fn load_at(path: &Path) -> Store {
    std::fs::read_to_string(path).map(|t| Store::parse(&t)).unwrap_or_default()
}

pub fn save_at(path: &Path, s: &Store) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, s.text())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

pub fn update_at(path: &Path, change: impl FnOnce(&mut Store) -> bool) -> std::io::Result<Store> {
    let mut s = load_at(path);
    if change(&mut s) {
        save_at(path, &s)?;
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Store {
        fn toggle(&mut self, name: &str) -> bool {
            let k = key(name);
            self.toggle_by(name, |stored| key(stored) == k)
        }
    }

    #[test]
    fn favourites_in_order_and_recent_lines_read_back_as_written() {
        let s = Store::parse(
            "pauli\n\nKim@Dirac\n# a note\nrecent planck 1700000000\nrecent bad x\npauli\nrecent kdh02 1700000100\n",
        );
        assert_eq!(s.favourites, ["pauli", "Kim@Dirac"], "names are kept as connected, the user too");
        assert_eq!(s.recent, [("kdh02".to_string(), 1_700_000_100), ("planck".to_string(), 1_700_000_000)]);
        assert_eq!(Store::parse(&s.text()), s);
        assert_eq!(s.text(), "pauli\nKim@Dirac\nrecent kdh02 1700000100\nrecent planck 1700000000\n");
        assert!(s.is_favourite("kim@pauli"));
        assert!(s.is_favourite("dirac"));
        assert_eq!(Store::parse("dirac\nkim@dirac\n").favourites, ["dirac"], "one device once");
    }

    #[test]
    fn pinning_toggles_and_recent_keeps_the_newest_time_per_device() {
        let mut s = Store::default();
        assert!(s.toggle("pauli"));
        assert!(s.toggle("dirac"));
        assert!(!s.toggle("Pauli"), "a second pin unpins");
        assert_eq!(s.favourites, ["dirac"]);
        assert!(!s.toggle(""), "no name, nothing pinned");
        assert!(!s.toggle("kim@dirac"), "the same device with a user unpins it");
        assert!(s.favourites.is_empty());
        assert!(s.toggle(" kim@dirac "));
        assert_eq!(s.favourites, ["kim@dirac"], "kept as connected, so a later connection keeps the user");
        assert!(!s.toggle("a b"), "a name with a space cannot be a line of the file");
        let mut two = Store {
            favourites: vec!["planck".into(), "pauli".into(), "planck.tail1.ts.net".into()],
            ..Store::default()
        };
        assert!(!two.toggle_by("planck.tail1.ts.net", |f| f.starts_with("planck")), "every name of the device unpins");
        assert_eq!(two.favourites, ["pauli"]);
        assert!(two.toggle_by("planck.tail1.ts.net", |f| f.starts_with("planck")));
        assert_eq!(two.favourites, ["pauli", "planck.tail1.ts.net"]);
        assert!(s.note_recent("planck", 10));
        assert!(!s.note_recent("planck", 5), "an older time changes nothing");
        assert!(s.note_recent("planck", 20));
        assert_eq!(s.recent, [("planck".to_string(), 20)]);
        assert!(s.note_recent("kim@planck", 30));
        assert_eq!(s.recent, [("kim@planck".to_string(), 30)], "the newest name of the device is kept");
        for n in 0..30 {
            s.note_recent(&format!("h{n}"), 100 + n);
        }
        assert_eq!(s.recent.len(), RECENT_KEPT);
        assert_eq!(s.recent[0].0, "h29");
        assert!(!s.recent.iter().any(|(n, _)| n.contains("planck")));
        let day = 86_400;
        let mut old = Store { recent: vec![("a".into(), 20 * day), ("b".into(), 2 * day)], ..Store::default() };
        assert!(old.forget_old(20 * day));
        assert_eq!(old.recent, [("a".to_string(), 20 * day)]);
        assert!(!old.forget_old(20 * day));
    }

    #[test]
    fn the_file_is_written_whole_through_a_temporary_file_in_the_run_dir() {
        let dir = haetty_testkit::run_dir("devicestore-atomic");
        let path = dir.join("state").join("devices");
        assert_eq!(load_at(&path), Store::default(), "no file: no favourites");
        let s = update_at(&path, |s| s.toggle("pauli")).unwrap();
        assert_eq!(s.favourites, ["pauli"]);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "pauli\n");
        update_at(&path, |s| s.note_recent("dirac", 42)).unwrap();
        assert_eq!(load_at(&path), Store { favourites: vec!["pauli".into()], recent: vec![("dirac".into(), 42)] });
        let left: Vec<String> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["devices"], "no temporary file is left behind");
        let unchanged = std::fs::metadata(&path).unwrap().modified().unwrap();
        update_at(&path, |_| false).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), unchanged, "no change, no write");
        haetty_testkit::remove_dir_all(&dir);
    }
}

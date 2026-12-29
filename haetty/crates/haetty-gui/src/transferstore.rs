use std::path::{Path, PathBuf};

pub const KEEP: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recent {
    pub local: Vec<String>,
    pub remote: Vec<(String, Vec<String>)>,
}

pub fn file() -> PathBuf {
    haetty_proto::paths::state_dir().join("transfers")
}

fn usable(s: &str) -> bool {
    !s.is_empty() && !s.contains(['\t', '\n', '\r'])
}

fn put_first(list: &mut Vec<String>, folder: &str) {
    list.retain(|f| f != folder);
    list.insert(0, folder.to_string());
    list.truncate(KEEP);
}

impl Recent {
    pub fn remote_of(&self, host: &str) -> &[String] {
        self.remote.iter().find(|(h, _)| h == host).map_or(&[], |(_, l)| l.as_slice())
    }

    pub fn remember_local(&mut self, folder: &str) {
        if usable(folder) {
            put_first(&mut self.local, folder);
        }
    }

    pub fn remember_remote(&mut self, host: &str, folder: &str) {
        if !usable(host) || !usable(folder) {
            return;
        }
        match self.remote.iter_mut().find(|(h, _)| h == host) {
            Some((_, l)) => put_first(l, folder),
            None => self.remote.push((host.to_string(), vec![folder.to_string()])),
        }
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        for f in &self.local {
            s.push_str(&format!("local\t{f}\n"));
        }
        for (h, l) in &self.remote {
            for f in l {
                s.push_str(&format!("remote\t{h}\t{f}\n"));
            }
        }
        s
    }

    pub fn parse(text: &str) -> Recent {
        let mut r = Recent::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            match parts.as_slice() {
                ["local", f] if usable(f) && r.local.len() < KEEP && !r.local.iter().any(|x| x == f) => {
                    r.local.push(f.to_string())
                }
                ["remote", h, f] if usable(h) && usable(f) => match r.remote.iter_mut().find(|(x, _)| x == h) {
                    Some((_, l)) if l.len() < KEEP && !l.iter().any(|x| x == f) => l.push(f.to_string()),
                    Some(_) => {}
                    None => r.remote.push((h.to_string(), vec![f.to_string()])),
                },
                _ => {}
            }
        }
        r
    }
}

pub fn load_at(path: &Path) -> Recent {
    std::fs::read_to_string(path).map(|t| Recent::parse(&t)).unwrap_or_default()
}

pub fn save_at(path: &Path, r: &Recent) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, r.text())?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folders_round_trip_newest_first_and_eight_at_most() {
        let dir = haetty_testkit::run_dir("transferstore");
        let path = dir.join("state/transfers");
        assert_eq!(load_at(&path), Recent::default(), "no file: nothing remembered");
        let mut r = Recent::default();
        for i in 0..10 {
            r.remember_local(&format!("~/l{i}/"));
            r.remember_remote("pauli", &format!("~/r{i}/"));
        }
        r.remember_remote("dirac", "/scratch/kim/");
        r.remember_local("~/l5/");
        r.remember_local("bad\tname");
        r.remember_remote("pauli", "two\nlines");
        assert_eq!(r.local.len(), KEEP);
        assert_eq!(r.local[0], "~/l5/", "used again: first");
        assert_eq!(r.local.iter().filter(|f| *f == "~/l5/").count(), 1);
        assert_eq!(r.remote_of("pauli").len(), KEEP);
        assert_eq!(r.remote_of("pauli")[0], "~/r9/");
        assert_eq!(r.remote_of("dirac"), ["/scratch/kim/"]);
        assert!(r.remote_of("kdh02").is_empty());
        save_at(&path, &r).unwrap();
        assert_eq!(load_at(&path), r);
        let names: Vec<_> = std::fs::read_dir(dir.join("state")).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["transfers"], "the temporary file is renamed over it");
        std::fs::write(&path, "local\t~/a\njunk\nremote\tpauli\nremote\tp\t/x\nlocal\t~/a\n").unwrap();
        let back = load_at(&path);
        assert_eq!(back.local, ["~/a"]);
        assert_eq!(back.remote, [("p".to_string(), vec!["/x".to_string()])]);
        haetty_testkit::remove_dir_all(&dir);
    }
}

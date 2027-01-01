use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use haetty_proto::wire::WirePatch;

use crate::paneltail::{Cursor, Step, READ_CAP};

const KEEP: usize = 64;

pub struct Reader {
    path: PathBuf,
    cursor: Option<Cursor>,
    list: VecDeque<WirePatch>,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<{} patches>", self.list.len())
    }
}

impl Reader {
    pub fn new(path: PathBuf) -> Reader {
        Reader { path, cursor: None, list: VecDeque::new() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn list(&self) -> impl Iterator<Item = &WirePatch> {
        self.list.iter()
    }

    fn len(&self) -> Option<u64> {
        let m = std::fs::symlink_metadata(&self.path).ok()?;
        (m.is_file() && haetty_cc::orch::is_transcript(&self.path)).then_some(m.len())
    }

    fn start(&self) -> Option<Cursor> {
        Some(Cursor::near_the_end(self.len()?, READ_CAP as u64))
    }

    pub fn read(&mut self) -> bool {
        let mut changed = false;
        let Some(len) = self.len() else { return false };
        let near = self.cursor.take().filter(|c| c.behind(len) <= READ_CAP as u64);
        let Some(mut cursor) = near.or_else(|| self.start()) else { return false };
        loop {
            let list = &mut self.list;
            let step = cursor.read(&self.path, READ_CAP, |line| {
                for p in haetty_cc::patch::of_transcript(line) {
                    list.push_back(p);
                    changed = true;
                }
            });
            match step {
                Ok(Step::Read { more: true }) => {}
                Ok(Step::Read { more: false }) => break,
                Ok(Step::Reset) => {
                    changed |= !self.list.is_empty();
                    self.list.clear();
                    match self.start() {
                        Some(c) => cursor = c,
                        None => return changed,
                    }
                }
                Err(_) => break,
            }
        }
        self.cursor = Some(cursor);
        while self.list.len() > KEEP {
            self.list.pop_front();
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn folder(name: &str) -> PathBuf {
        let d = haetty_testkit::run_dir(&format!("bashdiff-{name}")).join("projects").join("-w");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn line(id: &str, file: &str) -> String {
        format!(
            r#"{{"message":{{"content":[{{"tool_use_id":"{id}","type":"tool_result"}}]}},"toolUseResult":{{"stdout":"","bashEditDiff":{{"files":[{{"filePath":"{file}","hunks":[{{"oldStart":1,"oldLines":2,"newStart":1,"newLines":2,"lines":[" a","-b","+c"]}}]}}],"screened":false}}}}}}"#
        )
    }

    fn ids(r: &Reader) -> Vec<&str> {
        r.list().map(|p| p.id.as_str()).collect()
    }

    #[test]
    fn a_growing_transcript_gives_each_edit_once_and_a_half_line_waits() {
        let dir = folder("grow");
        let path = dir.join("t.jsonl");
        let mut r = Reader::new(path.clone());
        assert!(!r.read(), "no file yet");
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"{\"message\":{\"content\":\"about bashEditDiff\"}}\n").unwrap();
        writeln!(f, "{}", line("t1", "/w/a.rs")).unwrap();
        assert!(r.read());
        assert_eq!(ids(&r), ["t1#0"]);
        assert!(!r.read(), "nothing new");
        let (a, b) = (line("t2", "/w/b.rs"), line("t3", "/w/.env"));
        write!(f, "{}", &a[..40]).unwrap();
        assert!(!r.read(), "half a line");
        write!(f, "{}\n{b}\n", &a[40..]).unwrap();
        assert!(r.read());
        assert_eq!(ids(&r), ["t1#0", "t2#0"], "a file that looks secret is left out");
        assert_eq!(format!("{r:?}"), "<2 patches>", "no text of the conversation in a log");
        std::fs::write(&path, line("t9", "/w/a.rs") + "\n").unwrap();
        assert!(r.read(), "the file was written anew");
        assert_eq!(ids(&r), ["t9#0"]);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn only_a_transcript_file_itself_is_read() {
        let dir = folder("where");
        let good = dir.join("t.jsonl");
        std::fs::write(&good, line("t1", "/w/a.rs") + "\n").unwrap();
        assert!(Reader::new(good.clone()).read());
        let text = dir.join("t.txt");
        let outside = dir.parent().and_then(Path::parent).unwrap().join("t.jsonl");
        for other in [text, outside] {
            std::fs::copy(&good, &other).unwrap();
            assert!(!Reader::new(other).read());
        }
        #[cfg(unix)]
        {
            let link = dir.join("link.jsonl");
            std::os::unix::fs::symlink(&good, &link).unwrap();
            assert!(!Reader::new(link).read(), "nor what a link points at");
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn far_behind_it_starts_again_near_the_end() {
        let dir = folder("behind");
        let path = dir.join("t.jsonl");
        std::fs::write(&path, line("t1", "/w/a.rs") + "\n").unwrap();
        let mut r = Reader::new(path.clone());
        assert!(r.read());
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        let pad = format!("{{\"pad\":\"{}\"}}", "x".repeat(READ_CAP));
        writeln!(f, "{}\n{pad}\n{}", line("t2", "/w/a.rs"), line("t3", "/w/a.rs")).unwrap();
        assert!(r.read());
        assert_eq!(ids(&r), ["t1#0", "t3#0"]);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_transcript_is_read_from_near_its_end() {
        let dir = folder("long");
        let path = dir.join("t.jsonl");
        let pad = format!("{{\"pad\":\"{}\"}}\n", "x".repeat(READ_CAP));
        std::fs::write(&path, format!("{}\n{pad}{}\n", line("old", "/w/a.rs"), line("new", "/w/a.rs"))).unwrap();
        let mut r = Reader::new(path);
        assert!(r.read());
        assert_eq!(ids(&r), ["new#0"]);
        haetty_testkit::remove_dir_all(&dir);
    }
}

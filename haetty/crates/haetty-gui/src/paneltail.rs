use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use haetty_cc::workflow::{Reader, Todo, Workflow};

pub const READ_CAP: usize = 4 << 20;
const LINE_CAP: usize = 8 << 20;
const JOURNAL_FILE: &str = "journal.jsonl";

#[derive(Debug, Default)]
pub struct Cursor {
    pos: u64,
    rest: Vec<u8>,
    skipping: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Read { more: bool },
    Reset,
}

impl Cursor {
    pub fn near_the_end(len: u64, back: u64) -> Cursor {
        let pos = len.saturating_sub(back);
        Cursor { pos, rest: vec![], skipping: pos > 0 }
    }

    pub fn behind(&self, len: u64) -> u64 {
        len.saturating_sub(self.pos)
    }

    pub fn read(&mut self, path: &Path, cap: usize, mut sink: impl FnMut(&str)) -> io::Result<Step> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.pos {
            *self = Cursor::default();
            return Ok(Step::Reset);
        }
        file.seek(SeekFrom::Start(self.pos))?;
        let want = (len - self.pos).min(cap as u64);
        let mut data = Vec::with_capacity(want as usize);
        file.take(want).read_to_end(&mut data)?;
        self.pos += data.len() as u64;
        let mut buf = std::mem::take(&mut self.rest);
        buf.extend_from_slice(&data);
        let mut start = 0;
        while let Some(at) = buf[start..].iter().position(|b| *b == b'\n') {
            let line = &buf[start..start + at];
            start += at + 1;
            if std::mem::take(&mut self.skipping) {
                continue;
            }
            sink(String::from_utf8_lossy(line).trim_end_matches('\r'));
        }
        let rest = &buf[start..];
        if self.skipping || rest.len() > LINE_CAP {
            self.skipping = true;
        } else {
            self.rest = rest.to_vec();
        }
        Ok(Step::Read { more: self.pos < len })
    }
}

#[derive(Debug, Clone, Default)]
pub struct Snap {
    pub workflow: Workflow,
    pub todos: Vec<Todo>,
}

#[derive(Debug)]
pub struct Tail {
    transcript: PathBuf,
    main: Cursor,
    journal: Cursor,
    journal_dir: Option<PathBuf>,
    journal_closed: bool,
    reader: Reader,
}

impl Tail {
    pub fn new(transcript: PathBuf) -> Tail {
        let mut reader = Reader::default();
        reader.set_root(&transcript);
        Tail {
            transcript,
            main: Cursor::default(),
            journal: Cursor::default(),
            journal_dir: None,
            journal_closed: false,
            reader,
        }
    }

    pub fn path(&self) -> &Path {
        &self.transcript
    }

    fn restart(&mut self) {
        *self = Tail::new(std::mem::take(&mut self.transcript));
    }

    pub fn step(&mut self, cap: usize, journal: bool) -> (Snap, bool) {
        let mut more = false;
        match self.main.read(&self.transcript, cap, |l| self.reader.push(l)) {
            Ok(Step::Read { more: m }) => more = m,
            Ok(Step::Reset) => {
                self.restart();
                more = true;
            }
            Err(_) => {}
        }
        if journal && !more {
            more = self.follow_journal(cap);
        }
        let snap = Snap { workflow: self.reader.workflow(), todos: self.reader.todos() };
        (snap, more)
    }

    fn follow_journal(&mut self, cap: usize) -> bool {
        let dir = self.reader.journal_dir().map(Path::to_path_buf);
        if dir != self.journal_dir {
            self.journal = Cursor::default();
            self.journal_closed = false;
            self.journal_dir = dir;
        }
        let Some(dir) = self.journal_dir.clone().filter(|_| !self.journal_closed) else { return false };
        match self.journal.read(&dir.join(JOURNAL_FILE), cap, |l| self.reader.journal_line(l)) {
            Ok(Step::Read { more }) => {
                if !more && self.reader.run_finished() {
                    self.journal_closed = true;
                }
                more
            }
            Ok(Step::Reset) => true,
            Err(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::workflow::Status;
    use std::io::Write;

    impl Tail {
        fn finished(&self) -> bool {
            self.reader.run_finished()
        }

        fn wants_journal(&self) -> bool {
            self.reader.journal_dir().is_some() && !self.journal_closed
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = haetty_testkit::run_dir(&format!("paneltail-{name}"));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn todo_line(items: &[(&str, &str)]) -> String {
        let todos: Vec<String> =
            items.iter().map(|(c, s)| format!(r#"{{"content":"{c}","status":"{s}","activeForm":"{c}ing"}}"#)).collect();
        format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"t{}","name":"TodoWrite","input":{{"todos":[{}]}}}}]}}}}"#,
            items.len(),
            todos.join(",")
        )
    }

    fn append(path: &Path, text: &str) {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        f.write_all(text.as_bytes()).unwrap();
    }

    fn texts(s: &Snap) -> Vec<(String, Status)> {
        s.workflow.steps.iter().map(|x| (x.title.clone(), x.status)).collect()
    }

    #[test]
    fn only_new_bytes_are_read_and_a_half_line_waits_for_its_end() {
        let d = dir("grow");
        let path = d.join("s.jsonl");
        let first = todo_line(&[("a", "pending")]);
        append(&path, &format!("{first}\n"));
        let mut t = Tail::new(path.clone());
        let (s, more) = t.step(READ_CAP, false);
        assert!(!more);
        assert_eq!(texts(&s), [("a".to_string(), Status::Pending)]);
        let second = todo_line(&[("a", "completed"), ("b", "in_progress")]);
        let (head, tail) = second.split_at(30);
        append(&path, head);
        let (s, _) = t.step(READ_CAP, false);
        assert_eq!(texts(&s), [("a".to_string(), Status::Pending)]);
        append(&path, &format!("{tail}\n"));
        let (s, _) = t.step(READ_CAP, false);
        assert_eq!(texts(&s), [("a".to_string(), Status::Done), ("b".to_string(), Status::Active)]);
        assert_eq!(s.todos.len(), 2);
    }

    #[test]
    fn a_read_stops_at_its_cap_and_says_there_is_more() {
        let d = dir("cap");
        let path = d.join("s.jsonl");
        let line = todo_line(&[("a", "pending")]);
        for _ in 0..40 {
            append(&path, &format!("{line}\n"));
        }
        let mut t = Tail::new(path);
        let mut rounds = 0;
        loop {
            let (_, more) = t.step(500, false);
            rounds += 1;
            if !more {
                break;
            }
            assert!(rounds < 1000);
        }
        assert!(rounds > 5, "{rounds}");
        assert_eq!(t.step(500, false).0.todos.len(), 1);
    }

    #[test]
    fn a_shorter_file_starts_over_and_a_missing_one_keeps_what_was_read() {
        let d = dir("reset");
        let path = d.join("s.jsonl");
        append(&path, &format!("{}\n", todo_line(&[("a", "pending"), ("b", "pending")])));
        let mut t = Tail::new(path.clone());
        assert_eq!(t.step(READ_CAP, false).0.todos.len(), 2);
        std::fs::write(&path, format!("{}\n", todo_line(&[("c", "pending")]))).unwrap();
        let (_, more) = t.step(READ_CAP, false);
        assert!(more);
        assert_eq!(t.step(READ_CAP, false).0.todos.len(), 1);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(t.step(READ_CAP, false).0.todos.len(), 1);
    }

    #[test]
    fn an_overlong_line_is_skipped_to_its_end() {
        let d = dir("long");
        let path = d.join("s.jsonl");
        let mut c = Cursor::default();
        let mut seen = vec![];
        append(&path, &"x".repeat(LINE_CAP + 10));
        c.read(&path, LINE_CAP + 20, |l| seen.push(l.to_string())).unwrap();
        assert!(c.skipping && seen.is_empty());
        append(&path, "tail\nnext\n");
        c.read(&path, READ_CAP, |l| seen.push(l.to_string())).unwrap();
        assert_eq!(seen, ["next"]);
    }

    #[test]
    fn the_journal_of_a_real_run_is_followed_until_the_run_ends() {
        let d = dir("journal");
        let root = d.join("proj");
        let run = root.join("s1").join("subagents").join("workflows").join("wf_fixture-001");
        std::fs::create_dir_all(&run).unwrap();
        let base = env!("CARGO_MANIFEST_DIR");
        let transcript =
            std::fs::read_to_string(format!("{base}/../haetty-cc/tests/data/workflow-real-transcript.jsonl"))
                .unwrap()
                .replace("JOURNAL_DIR", &run.to_string_lossy().replace('\\', "\\\\"))
                .replace("SCRIPT_FILE", "/x/flow.js");
        let lines: Vec<&str> = transcript.lines().collect();
        let journal =
            std::fs::read_to_string(format!("{base}/../haetty-cc/tests/data/workflow-real-journal-mid.jsonl")).unwrap();
        let path = root.join("s1.jsonl");
        append(&path, &format!("{}\n{}\n{}\n", lines[0], lines[1], lines[2]));
        let mut t = Tail::new(path.clone());
        let (s, _) = t.step(READ_CAP, true);
        assert!(t.wants_journal() && !t.finished());
        assert_eq!(s.workflow.steps[0].status, Status::Unknown);
        append(&run.join("journal.jsonl"), &journal);
        let (s, _) = t.step(READ_CAP, true);
        let states: Vec<Status> = s.workflow.steps.iter().map(|x| x.status).collect();
        assert_eq!(states, [Status::Done, Status::Active, Status::Pending]);
        append(&path, &format!("{}\n", lines[3]));
        let (s, _) = t.step(READ_CAP, true);
        assert!(t.finished());
        assert!(!t.wants_journal());
        let states: Vec<Status> = s.workflow.steps.iter().map(|x| x.status).collect();
        assert_eq!(states, [Status::Done, Status::Done, Status::Pending]);
    }
}

use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::{Duration, SystemTime};

use crate::model::{Op, State};
use crate::{queue, store};

pub const TRIES: u32 = 20;
pub const PAUSE: Duration = Duration::from_millis(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark([Option<(Option<SystemTime>, u64)>; 2]);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    NotRead(String),
    Damaged(String),
}

impl Fault {
    pub fn text(self) -> String {
        match self {
            Fault::NotRead(t) | Fault::Damaged(t) => t,
        }
    }
}

pub fn mark(dir: &Path) -> Mark {
    Mark([store::SNAPSHOT, store::JOURNAL].map(|f| {
        let m = fs::metadata(dir.join(f)).ok()?;
        Some((m.modified().ok(), m.len()))
    }))
}

pub fn read(dir: &Path) -> Result<State, String> {
    for n in 0..TRIES {
        if n > 0 {
            std::thread::sleep(PAUSE);
        }
        if let Some(state) = once(dir) {
            return state.map_err(Fault::text);
        }
    }
    Err("the queue changed at each try to read it; try again".to_string())
}

pub fn once(dir: &Path) -> Option<Result<State, Fault>> {
    let before = mark(dir);
    let state = load(dir);
    (mark(dir) == before).then_some(state)
}

fn bytes_of(dir: &Path, name: &str) -> Result<Option<Vec<u8>>, Fault> {
    match fs::read(dir.join(name)) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Fault::NotRead(format!("{name} could not be read ({e})"))),
    }
}

fn load(dir: &Path) -> Result<State, Fault> {
    let mut state = match bytes_of(dir, store::SNAPSHOT)? {
        Some(b) => {
            store::parse_snapshot(&b).map_err(|e| Fault::Damaged(format!("{} is damaged ({e})", store::SNAPSHOT)))?.0
        }
        None => State::default(),
    };
    let ops = ops_after(state.seq, &bytes_of(dir, store::JOURNAL)?.unwrap_or_default())?;
    queue::replay(&mut state, &ops);
    Ok(state)
}

fn ops_after(seq: u64, journal: &[u8]) -> Result<Vec<Op>, Fault> {
    let whole = journal.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let torn = whole < journal.len();
    let lines: Vec<(usize, &[u8])> = journal
        .get(..whole)
        .unwrap_or_default()
        .split(|&b| b == b'\n')
        .enumerate()
        .filter(|(_, l)| !l.iter().all(u8::is_ascii_whitespace))
        .collect();
    let mut ops = Vec::new();
    for (k, (n, line)) in lines.iter().enumerate() {
        match store::parse_line(line) {
            Ok((at, op)) if at > seq => ops.push(op),
            Ok(_) => {}
            Err(_) if k + 1 == lines.len() && !torn => {}
            Err(e) => return Err(Fault::Damaged(format!("{} line {} is damaged ({e})", store::JOURNAL, n + 1))),
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::{Cell, COMPACT_AFTER};
    use crate::model::{Actor, Grade};
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn dir(name: &str) -> PathBuf {
        haetty_testkit::run_dir(&format!("orch-peek-{name}"))
    }

    fn pause(reason: &str, at_ms: u64) -> Op {
        Op::Pause { grade: Grade::Person, by: "person".into(), reason: reason.into(), at_ms }
    }

    fn put(cell: &Cell, n: u64) {
        cell.write(&Actor::person(), n, |_| Ok(vec![pause(&format!("r{n}"), n)])).unwrap();
    }

    fn files(d: &Path) -> BTreeMap<String, Vec<u8>> {
        fs::read_dir(d)
            .unwrap()
            .map(|e| e.unwrap())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap_or_default()))
            .collect()
    }

    #[test]
    fn a_missing_queue_reads_as_empty_and_makes_no_folder() {
        let base = dir("none");
        let d = base.join("orch");
        assert_eq!(read(&d).unwrap(), State::default());
        assert!(!d.exists());
        haetty_testkit::remove_dir_all(&base);
    }

    #[test]
    fn it_reads_what_the_locked_reader_reads_before_and_after_a_compaction() {
        let d = dir("same");
        let cell = Cell::open(&d).unwrap();
        for n in 1..=3 {
            put(&cell, n);
        }
        let want = cell.read(9).unwrap().state;
        assert_eq!(want.seq, 3);
        assert_eq!(read(&d).unwrap(), want);
        let held = store::lock(&d, 9).unwrap();
        assert_eq!(read(&d).unwrap(), want, "a held lock does not stop it");
        store::compact(&d, &want).unwrap();
        drop(held);
        put(&cell, 4);
        assert_eq!(read(&d).unwrap(), cell.read(9).unwrap().state);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn it_changes_no_file_when_the_queue_is_damaged() {
        let d = dir("damaged");
        let cell = Cell::open(&d).unwrap();
        put(&cell, 1);
        let good = fs::read(d.join(store::JOURNAL)).unwrap();
        let cases: [(&str, Vec<u8>, Option<&str>); 4] = [
            ("torn", [&good[..], b"{\"seq\":2,"].concat(), None),
            ("last", [&good[..], b"broken\n"].concat(), None),
            ("middle", [b"broken\n", &good[..]].concat(), Some("journal line 1 is damaged")),
            ("before a torn end", [&good[..], b"broken\n{"].concat(), Some("journal line 2 is damaged")),
        ];
        for (name, journal, refused) in cases {
            fs::write(d.join(store::JOURNAL), journal).unwrap();
            let before = files(&d);
            match (read(&d), refused) {
                (Ok(s), None) => assert_eq!(s.seq, 1, "{name}"),
                (Err(e), Some(want)) => assert!(e.starts_with(want), "{name}: {e}"),
                (r, _) => panic!("{name}: {r:?}"),
            }
            assert_eq!(files(&d), before, "{name}");
        }
        fs::write(d.join(store::SNAPSHOT), b"{").unwrap();
        let before = files(&d);
        assert!(read(&d).unwrap_err().starts_with("queue.json is damaged"));
        assert_eq!(files(&d), before);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_mark_changes_with_a_write_and_stays_without_one() {
        let d = dir("mark");
        let none = mark(&d);
        let cell = Cell::open(&d).unwrap();
        put(&cell, 1);
        let one = mark(&d);
        assert_ne!(one, none);
        read(&d).unwrap();
        cell.read(2).unwrap();
        assert_eq!(mark(&d), one);
        put(&cell, 2);
        assert_ne!(mark(&d), one);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_reader_beside_a_writer_that_compacts_never_goes_back_and_stops_no_write() {
        let d = dir("beside");
        let cell = Cell::open(&d).unwrap();
        put(&cell, 1);
        let done = AtomicBool::new(false);
        let writes = u64::try_from(COMPACT_AFTER).unwrap() / 20;
        std::thread::scope(|s| {
            let reader = s.spawn(|| {
                let (mut last, mut reads) = (0, 0);
                while !done.load(Ordering::SeqCst) {
                    if let Ok(st) = read(&d) {
                        assert!(st.seq >= last, "{} after {last}", st.seq);
                        last = st.seq;
                        reads += 1;
                    }
                }
                reads
            });
            let wrote = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                for n in 2..=writes {
                    put(&cell, n);
                    let st = cell.read(n).unwrap().state;
                    let _lock = store::lock(&d, n).unwrap();
                    store::compact(&d, &st).unwrap();
                }
            }));
            done.store(true, Ordering::SeqCst);
            assert!(reader.join().unwrap() > 0);
            wrote.unwrap();
        });
        assert_eq!(read(&d).unwrap().seq, writes);
        haetty_testkit::remove_dir_all(&d);
    }
}

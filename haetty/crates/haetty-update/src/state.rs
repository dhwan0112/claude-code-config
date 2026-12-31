use std::path::{Path, PathBuf};
use std::time::Duration;

pub const EVERY: Duration = Duration::from_secs(24 * 3600);
pub const CONFIRM_AFTER: Duration = Duration::from_secs(20);
pub const BESIDE_FOR: Duration = Duration::from_secs(120);

fn read_kv(p: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(p)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect()
}

fn write_kv(p: &Path, kv: &[(&str, String)]) -> std::io::Result<()> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d)?;
    }
    let text: String = kv.iter().map(|(k, v)| format!("{k}={}\n", v.replace(['\n', '\r'], " "))).collect();
    let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, p)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    pub last_ms: u64,
    pub failures: u32,
    pub latest: String,
    pub note: String,
}

impl Check {
    pub fn load(dir: &Path) -> Check {
        let kv = read_kv(&dir.join("check"));
        let get = |k: &str| kv.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or_default();
        Check {
            last_ms: get("last_ms").parse().unwrap_or(0),
            failures: get("failures").parse().unwrap_or(0),
            latest: get("latest"),
            note: get("note"),
        }
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        write_kv(
            &dir.join("check"),
            &[
                ("last_ms", self.last_ms.to_string()),
                ("failures", self.failures.to_string()),
                ("latest", self.latest.clone()),
                ("note", self.note.clone()),
            ],
        )
    }

    pub fn next_due_ms(&self) -> u64 {
        if self.last_ms == 0 {
            return 0;
        }
        let days = 1u64 << self.failures.min(3);
        self.last_ms + days * EVERY.as_millis() as u64
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    Normal,
    Watch,
    Beside,
    RollBack { new: String, previous: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub born: u64,
}

impl Proc {
    fn parse(text: &str) -> Option<Proc> {
        let (pid, born) = text.split_once(':')?;
        Some(Proc { pid: pid.parse().ok()?, born: born.parse().ok()? })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forgiven {
    NotPending,
    NothingCounted,
    TakenBack,
    Spent,
}

struct Pending {
    new: String,
    previous: String,
    starts: u32,
    by: Option<Proc>,
    at: Option<u64>,
    quick: bool,
}

impl Pending {
    fn of(dir: &Path, me: &str) -> Option<Pending> {
        let kv = read_kv(&pending_path(dir));
        let get = |k: &str| kv.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or_default();
        let p = Pending {
            new: get("new"),
            previous: get("previous"),
            starts: get("starts").parse().unwrap_or(0),
            by: Proc::parse(&get("by")),
            at: get("at").parse().ok(),
            quick: get("quick") == "1",
        };
        (!kv.is_empty() && p.new == me).then_some(p)
    }

    fn save(&self, dir: &Path) -> std::io::Result<()> {
        let mut kv =
            vec![("new", self.new.clone()), ("previous", self.previous.clone()), ("starts", self.starts.to_string())];
        if let Some(by) = self.by {
            kv.push(("by", format!("{}:{}", by.pid, by.born)));
        }
        if let Some(at) = self.at {
            kv.push(("at", at.to_string()));
        }
        if self.quick {
            kv.push(("quick", "1".into()));
        }
        write_kv(&pending_path(dir), &kv)
    }
}

pub fn pending_path(dir: &Path) -> PathBuf {
    dir.join("pending")
}

pub fn set_pending(dir: &Path, new: &str, previous: &str) -> std::io::Result<()> {
    write_kv(&pending_path(dir), &[("new", new.into()), ("previous", previous.into()), ("starts", "0".into())])
}

pub fn begin_start(dir: &Path, me: &str, this: Option<Proc>, now: u64, alive: impl Fn(&Proc) -> bool) -> Start {
    let Some(mut p) = Pending::of(dir, me) else { return Start::Normal };
    if p.starts == 0 {
        p.starts = 1;
        p.by = this;
        p.at = this.map(|_| now);
        let _ = p.save(dir);
        return Start::Watch;
    }
    let lately = p.at.is_some_and(|at| at <= now && now - at <= BESIDE_FOR.as_secs());
    if lately && p.by.is_some_and(|by| Some(by) != this && alive(&by)) {
        return Start::Beside;
    }
    let _ = std::fs::remove_file(pending_path(dir));
    Start::RollBack { new: p.new, previous: p.previous }
}

pub fn forgive_start(dir: &Path, me: &str, this: Option<Proc>) -> std::io::Result<Forgiven> {
    let Some(mut p) = Pending::of(dir, me) else { return Ok(Forgiven::NotPending) };
    if p.starts == 0 || p.by.is_some_and(|by| Some(by) != this) {
        return Ok(Forgiven::NothingCounted);
    }
    p.starts -= 1;
    p.save(dir)?;
    Ok(Forgiven::TakenBack)
}

pub fn forgive_quick(dir: &Path, me: &str, this: Option<Proc>) -> std::io::Result<Forgiven> {
    let Some(mut p) = Pending::of(dir, me) else { return Ok(Forgiven::NotPending) };
    if p.starts == 0 || p.by != this {
        return Ok(Forgiven::NothingCounted);
    }
    if p.quick {
        return Ok(Forgiven::Spent);
    }
    p.quick = true;
    p.starts -= 1;
    p.save(dir)?;
    Ok(Forgiven::TakenBack)
}

pub fn fail_start(dir: &Path, me: &str, this: Proc) -> bool {
    let Some(mut p) = Pending::of(dir, me) else { return false };
    if p.starts == 0 || p.by != Some(this) {
        return false;
    }
    p.by = None;
    p.at = None;
    p.save(dir).is_ok()
}

pub fn confirm(dir: &Path) {
    let _ = std::fs::remove_file(pending_path(dir));
}

pub fn mark_up(dir: &Path, name: &str) -> std::io::Result<()> {
    write_kv(&dir.join("up"), &[("name", name.into())])
}

pub fn take_up(dir: &Path, name: &str) -> bool {
    let p = dir.join("up");
    let up = read_kv(&p).into_iter().any(|(k, v)| k == "name" && v == name);
    let _ = std::fs::remove_file(&p);
    up
}

pub fn set_note(dir: &Path, note: &str) {
    let _ = write_kv(&dir.join("note"), &[("note", note.into())]);
}

pub fn take_note(dir: &Path) -> Option<String> {
    let p = dir.join("note");
    let kv = read_kv(&p);
    let _ = std::fs::remove_file(&p);
    kv.into_iter().find(|(k, _)| k == "note").map(|(_, v)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_backs_off_and_the_start_guard_rolls_back_a_version_that_died() {
        let d = haetty_testkit::run_dir("update-state");
        let mut c = Check::load(&d);
        assert_eq!(c.next_due_ms(), 0, "never checked: due now");
        c.last_ms = 1000;
        assert_eq!(c.next_due_ms(), 1000 + 86_400_000);
        c.failures = 5;
        assert_eq!(c.next_due_ms(), 1000 + 8 * 86_400_000);
        c.latest = "0.4.0".into();
        c.note = "a\nb".into();
        c.save(&d).unwrap();
        assert_eq!(Check::load(&d), Check { note: "a b".into(), ..c });
        set_pending(&d, "0.4.0-aaaaaaaaaaaa", "0.3.2-bbbbbbbbbbbb").unwrap();
        assert_eq!(begin_start(&d, "0.3.2-bbbbbbbbbbbb", None, T0, dead), Start::Normal);
        assert_eq!(begin_start(&d, "0.4.0-aaaaaaaaaaaa", None, T0, dead), Start::Watch);
        assert_eq!(
            begin_start(&d, "0.4.0-aaaaaaaaaaaa", None, T0, dead),
            Start::RollBack { new: "0.4.0-aaaaaaaaaaaa".into(), previous: "0.3.2-bbbbbbbbbbbb".into() }
        );
        assert_eq!(begin_start(&d, "0.4.0-aaaaaaaaaaaa", None, T0, dead), Start::Normal, "once");
        set_pending(&d, "single", "single").unwrap();
        assert_eq!(begin_start(&d, "single", None, T0, dead), Start::Watch);
        confirm(&d);
        assert_eq!(begin_start(&d, "single", None, T0, dead), Start::Normal);
        mark_up(&d, "0.4.0-aaaaaaaaaaaa").unwrap();
        assert!(!take_up(&d, "other"), "another version's mark");
        mark_up(&d, "0.4.0-aaaaaaaaaaaa").unwrap();
        assert!(take_up(&d, "0.4.0-aaaaaaaaaaaa"));
        assert!(!take_up(&d, "0.4.0-aaaaaaaaaaaa"), "taken once");
        set_note(&d, "rolled back");
        assert_eq!(take_note(&d).as_deref(), Some("rolled back"));
        assert_eq!(take_note(&d), None);
        haetty_testkit::remove_dir_all(&d);
    }

    const NEW: &str = "0.4.0-aaaaaaaaaaaa";
    const OLD: &str = "0.3.2-bbbbbbbbbbbb";
    const A: Proc = Proc { pid: 4100, born: 77 };
    const B: Proc = Proc { pid: 4200, born: 88 };
    const C: Proc = Proc { pid: 4300, born: 99 };
    const T0: u64 = 1000;

    fn dead(_: &Proc) -> bool {
        false
    }

    fn only(p: Proc) -> impl Fn(&Proc) -> bool {
        move |q| *q == p
    }

    fn rolled_back() -> Start {
        Start::RollBack { new: NEW.into(), previous: OLD.into() }
    }

    fn text(d: &Path) -> String {
        std::fs::read_to_string(pending_path(d)).unwrap()
    }

    fn counted_by(d: &Path, p: Option<Proc>) {
        set_pending(d, NEW, OLD).unwrap();
        assert_eq!(begin_start(d, NEW, p, T0, dead), Start::Watch);
    }

    #[test]
    fn a_forgiven_start_is_watched_again_and_the_start_after_an_unforgiven_one_rolls_back() {
        let d = haetty_testkit::run_dir("update-forgive");
        set_pending(&d, NEW, OLD).unwrap();
        for round in 0..3 {
            assert_eq!(begin_start(&d, NEW, None, T0, dead), Start::Watch, "round {round}");
            assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::TakenBack, "round {round}");
        }
        assert_eq!(begin_start(&d, NEW, None, T0, dead), Start::Watch);
        assert_eq!(begin_start(&d, NEW, None, T0, dead), rolled_back(), "a start that nobody forgave still counts");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn one_quick_ordinary_end_is_forgiven_and_the_start_after_a_second_one_rolls_back() {
        let d = haetty_testkit::run_dir("update-quick");
        set_pending(&d, NEW, OLD).unwrap();
        assert_eq!(begin_start(&d, NEW, Some(A), T0, dead), Start::Watch);
        assert_eq!(forgive_quick(&d, NEW, Some(A)).unwrap(), Forgiven::TakenBack);
        assert!(text(&d).lines().any(|l| l == "quick=1") && text(&d).lines().any(|l| l == "starts=0"), "{}", text(&d));
        assert_eq!(
            begin_start(&d, NEW, Some(B), T0, dead),
            Start::Watch,
            "the start after the forgiven one is watched"
        );
        assert!(text(&d).lines().any(|l| l == "quick=1"), "the mark outlives the next start: {}", text(&d));
        assert_eq!(forgive_quick(&d, NEW, Some(B)).unwrap(), Forgiven::Spent, "only once for an update");
        assert!(text(&d).lines().any(|l| l == "starts=1"));
        assert_eq!(begin_start(&d, NEW, Some(A), T0 + 100, dead), rolled_back(), "the third start rolls back");
        set_pending(&d, NEW, OLD).unwrap();
        assert!(!text(&d).contains("quick"), "a new update starts without the mark");
        assert_eq!(forgive_quick(&d, NEW, Some(A)).unwrap(), Forgiven::NothingCounted, "no start was counted yet");
        assert_eq!(begin_start(&d, NEW, Some(A), T0, dead), Start::Watch);
        assert_eq!(forgive_quick(&d, NEW, Some(B)).unwrap(), Forgiven::NothingCounted, "only the counted start");
        assert_eq!(forgive_quick(&d, NEW, None).unwrap(), Forgiven::NothingCounted);
        assert_eq!(forgive_quick(&d, OLD, Some(A)).unwrap(), Forgiven::NotPending, "another version's start");
        assert!(fail_start(&d, NEW, A));
        assert_eq!(
            forgive_quick(&d, NEW, Some(A)).unwrap(),
            Forgiven::NothingCounted,
            "a start that failed is not one"
        );
        assert_eq!(begin_start(&d, NEW, Some(B), T0, dead), rolled_back());
        assert_eq!(forgive_quick(&d, NEW, Some(B)).unwrap(), Forgiven::NotPending);
        set_pending(&d, NEW, OLD).unwrap();
        assert_eq!(begin_start(&d, NEW, Some(A), T0, dead), Start::Watch);
        assert_eq!(forgive_start(&d, NEW, Some(A)).unwrap(), Forgiven::TakenBack);
        assert_eq!(begin_start(&d, NEW, Some(A), T0, dead), Start::Watch);
        assert_eq!(
            forgive_quick(&d, NEW, Some(A)).unwrap(),
            Forgiven::TakenBack,
            "a start taken back otherwise spends nothing"
        );
        confirm(&d);
        assert_eq!(forgive_quick(&d, NEW, Some(A)).unwrap(), Forgiven::NotPending, "a confirmed update");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn only_a_counted_start_of_the_pending_version_is_forgiven() {
        let d = haetty_testkit::run_dir("update-forgive-only");
        assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::NotPending);
        assert!(!pending_path(&d).exists(), "and nothing is written");
        set_pending(&d, NEW, OLD).unwrap();
        assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::NothingCounted, "no start was counted yet");
        assert_eq!(begin_start(&d, NEW, None, T0, dead), Start::Watch);
        let counted = text(&d);
        assert_eq!(forgive_start(&d, OLD, None).unwrap(), Forgiven::NotPending, "another version's start");
        assert_eq!(forgive_start(&d, "single", None).unwrap(), Forgiven::NotPending);
        assert_eq!(text(&d), counted, "the count is as it was");
        assert_eq!(begin_start(&d, NEW, None, T0, dead), rolled_back());
        assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::NotPending, "a rollback is not taken back");
        assert!(!pending_path(&d).exists());
        confirm(&d);
        assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::NotPending);
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_second_window_and_a_start_once_more_beside_a_living_counted_start_are_not_rolled_back() {
        let d = haetty_testkit::run_dir("update-beside");
        counted_by(&d, Some(A));
        let counted = text(&d);
        let lines = format!("new={NEW}\nprevious={OLD}\nstarts=1\nby=4100:77\nat=1000\n");
        assert_eq!(counted, lines, "the lines that older versions read come first and are as they were");
        assert_eq!(begin_start(&d, NEW, Some(B), T0, only(A)), Start::Beside, "the second window of the saved set");
        assert_eq!(begin_start(&d, NEW, Some(C), T0, only(A)), Start::Beside, "haetty started once more inside 20 s");
        assert_eq!(begin_start(&d, NEW, None, T0, only(A)), Start::Beside, "a start that cannot name itself");
        assert_eq!(text(&d), counted, "a start beside the counted one writes nothing");
        confirm(&d);
        assert_eq!(begin_start(&d, NEW, Some(B), T0, only(A)), Start::Normal);
        assert!(!pending_path(&d).exists(), "and it does not bring a confirmed update back");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_counted_start_that_ended_unconfirmed_still_rolls_back_at_the_next_start() {
        let d = haetty_testkit::run_dir("update-ended");
        counted_by(&d, Some(A));
        assert_eq!(begin_start(&d, NEW, Some(B), T0, dead), rolled_back(), "the counted start is gone");
        assert!(!pending_path(&d).exists());
        counted_by(&d, Some(A));
        assert_eq!(
            begin_start(&d, NEW, Some(C), T0, only(B)),
            rolled_back(),
            "another process alive is not the counted one"
        );
        counted_by(&d, None);
        assert_eq!(begin_start(&d, NEW, Some(B), T0, |_| true), rolled_back(), "no record of who was counted");
        std::fs::write(pending_path(&d), format!("new={NEW}\nprevious={OLD}\nstarts=1\nby=soon\n")).unwrap();
        assert_eq!(begin_start(&d, NEW, Some(B), T0, |_| true), rolled_back(), "a record that cannot be read");
        std::fs::write(pending_path(&d), format!("new={NEW}\nprevious={OLD}\nstarts=1\n")).unwrap();
        assert_eq!(begin_start(&d, NEW, Some(B), T0, |_| true), rolled_back(), "a file as older versions wrote it");
        std::fs::write(pending_path(&d), format!("new={NEW}\nprevious={OLD}\nstarts=1\nby=4100:77\n")).unwrap();
        assert_eq!(begin_start(&d, NEW, Some(B), T0, |_| true), rolled_back(), "no time of the count");
        counted_by(&d, Some(A));
        assert_eq!(begin_start(&d, NEW, Some(A), T0, |_| true), rolled_back(), "a process does not vouch for itself");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_counted_start_that_has_not_come_up_in_two_minutes_no_longer_holds_the_rollback_off() {
        let d = haetty_testkit::run_dir("update-beside-for");
        let limit = BESIDE_FOR.as_secs();
        assert_eq!(limit, 120);
        assert!(CONFIRM_AFTER.as_secs() * 2 < limit, "a start that works is confirmed long before");
        counted_by(&d, Some(A));
        let counted = text(&d);
        assert_eq!(begin_start(&d, NEW, Some(B), T0 + limit, only(A)), Start::Beside, "it runs, two minutes on");
        assert_eq!(text(&d), counted);
        assert_eq!(begin_start(&d, NEW, Some(B), T0 + limit + 1, only(A)), rolled_back(), "it runs and never came up");
        assert!(!pending_path(&d).exists());
        counted_by(&d, Some(A));
        assert_eq!(begin_start(&d, NEW, Some(B), T0 - 1, only(A)), rolled_back(), "counted in the future: not trusted");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_start_that_failed_gives_its_record_up_and_keeps_its_count() {
        let d = haetty_testkit::run_dir("update-failed");
        counted_by(&d, Some(A));
        let counted = text(&d);
        assert!(!fail_start(&d, NEW, B), "a start beside the counted one has no record");
        assert!(!fail_start(&d, OLD, A), "another version");
        assert_eq!(text(&d), counted);
        assert!(fail_start(&d, NEW, A));
        assert_eq!(text(&d), format!("new={NEW}\nprevious={OLD}\nstarts=1\n"));
        assert_eq!(begin_start(&d, NEW, Some(B), T0, |_| true), rolled_back(), "while its message may still be open");
        assert!(!fail_start(&d, NEW, A), "nothing is pending now");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn a_refused_start_gives_its_count_back_and_keeps_its_record() {
        let d = haetty_testkit::run_dir("update-refused-count");
        counted_by(&d, Some(A));
        let counted = text(&d);
        assert_eq!(forgive_start(&d, NEW, Some(B)).unwrap(), Forgiven::NothingCounted, "only the counted start");
        assert_eq!(forgive_start(&d, NEW, None).unwrap(), Forgiven::NothingCounted);
        assert_eq!(forgive_start(&d, OLD, Some(A)).unwrap(), Forgiven::NotPending);
        assert_eq!(text(&d), counted);
        assert_eq!(forgive_start(&d, NEW, Some(A)).unwrap(), Forgiven::TakenBack);
        let forgiven = format!("new={NEW}\nprevious={OLD}\nstarts=0\nby=4100:77\nat=1000\n");
        assert_eq!(text(&d), forgiven);
        assert!(!fail_start(&d, NEW, A), "a forgiven start is not failed as well");
        assert_eq!(forgive_start(&d, NEW, Some(A)).unwrap(), Forgiven::NothingCounted, "once");
        assert_eq!(text(&d), forgiven);
        assert_eq!(begin_start(&d, NEW, Some(B), T0, only(A)), Start::Watch, "the next start is the first again");
        assert_eq!(text(&d), format!("new={NEW}\nprevious={OLD}\nstarts=1\nby=4200:88\nat=1000\n"));
        assert_eq!(begin_start(&d, NEW, Some(C), T0, dead), rolled_back());
        haetty_testkit::remove_dir_all(&d);
    }
}

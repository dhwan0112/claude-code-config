#![cfg(windows)]

use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use haetty_testkit::held::{runs, Held};

struct Ping(Child);

impl Ping {
    fn running() -> Ping {
        let ping = Command::new("ping.exe").args(["-n", "120", "127.0.0.1"]).stdout(Stdio::null()).spawn();
        Ping(ping.unwrap())
    }

    fn runs(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

impl Drop for Ping {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_program_that_ran_when_its_id_was_seen_is_ended() {
    let mut ping = Ping::running();
    let held = Held::of(ping.0.id(), SystemTime::now()).expect("it runs and started before now");
    assert!(ping.runs() && held.runs() && runs(held.pid()), "holding it does not end it");
    assert!(held.end(), "it ran and is ended");
    assert!(held.ended_within(Duration::from_secs(30)));
    assert_eq!(ping.0.wait().unwrap().code(), Some(9));
    assert!(!held.runs() && !held.end(), "an ended program is not ended again");
}

#[test]
fn a_program_that_started_after_the_id_was_seen_is_left_alone() {
    let seen = SystemTime::now() - Duration::from_secs(1);
    let mut later = Ping::running();
    assert!(Held::of(later.0.id(), seen).is_none(), "the id belongs to a later program now");
    assert!(runs(later.0.id()), "by id alone the later program answers for the earlier one");
    assert!(later.runs());
}

#[test]
fn an_id_without_a_program_gives_nothing_to_end() {
    let mut ping = Ping::running();
    let (pid, seen) = (ping.0.id(), SystemTime::now());
    ping.0.kill().unwrap();
    ping.0.wait().unwrap();
    assert!(!runs(pid));
    let still_open = Held::of(pid, seen).expect("its handle is open here, so the id is still its own");
    assert!(!still_open.runs() && !still_open.end());
    drop(still_open);
    drop(ping);
    assert!(!Held::of(pid, seen).is_some_and(|held| held.runs() || held.end()), "ended and let go");
}

fn start_of(ping: &Ping, mut before: SystemTime) -> SystemTime {
    let mut after = SystemTime::now();
    while after.duration_since(before).unwrap() > Duration::from_micros(10) {
        let middle = before + after.duration_since(before).unwrap() / 2;
        match Held::of(ping.0.id(), middle) {
            Some(_) => after = middle,
            None => before = middle,
        }
    }
    after
}

#[test]
fn a_file_s_time_may_lag_a_clock_tick_behind_the_program_s_start() {
    let dir = haetty_testkit::run_dir("held-lag");
    let note = dir.join("pid.txt");
    let before = SystemTime::now();
    let ping = Ping::running();
    std::fs::write(&note, ping.0.id().to_string()).unwrap();
    let start = start_of(&ping, before);
    let file = std::fs::File::options().write(true).open(&note).unwrap();
    for (lag, ours) in [(0, true), (16, true), (40, false)] {
        file.set_modified(start - Duration::from_millis(lag)).unwrap();
        assert_eq!(Held::told_in(&note).is_some(), ours, "written {lag} ms before the start");
    }
    drop(file);
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn an_id_told_in_a_file_is_taken_as_of_when_the_file_was_written() {
    let dir = haetty_testkit::run_dir("held-told");
    let file = dir.join("pid.txt");
    let mut ping = Ping::running();
    std::fs::write(&file, format!("{} left the job\n", ping.0.id())).unwrap();
    assert!(Held::told_in(&file).is_some());
    let mut later = Ping::running();
    let old = std::fs::File::options().write(true).open(&file).unwrap();
    std::fs::write(&file, later.0.id().to_string()).unwrap();
    old.set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
    assert!(Held::told_in(&file).is_none(), "the file is older than the program that has the id now");
    assert!(Held::told_in(&dir.join("none.txt")).is_none());
    assert!(ping.runs() && later.runs());
    haetty_testkit::remove_dir_all(&dir);
}

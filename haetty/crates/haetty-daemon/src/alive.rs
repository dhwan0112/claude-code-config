use crate::{procs, ClientId, Daemon};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seen {
    Runs,
    Unknown,
    Gone,
}

const MISSES_TO_FORGET: u8 = 2;

pub(crate) fn seen(known: Option<(u32, u64)>, tree: &[procs::Proc]) -> Seen {
    let Some((pid, start)) = known else { return Seen::Unknown };
    if tree.iter().any(|p| p.pid == pid && p.start == start && !p.left) {
        return Seen::Runs;
    }
    if tree.is_empty() || tree.len() >= procs::MAX_PROCS {
        return Seen::Unknown;
    }
    if tree.iter().any(|p| haetty_cc::settings::is_claude(&p.name)) {
        return Seen::Unknown;
    }
    Seen::Gone
}

pub(crate) fn look(
    known: Option<(u32, u64)>,
    one: impl FnOnce(u32, u64) -> bool,
    tree: impl FnOnce() -> Vec<procs::Proc>,
) -> Seen {
    let Some((pid, start)) = known else { return Seen::Unknown };
    if one(pid, start) {
        return Seen::Runs;
    }
    seen(known, &tree())
}

pub(crate) const REFUSE_AN_UNKNOWN_PROCESS: bool = false;

pub(crate) fn input_refused(claude: bool, process_known: bool, seen: Seen, also_unknown: bool) -> bool {
    claude && seen != Seen::Runs && (also_unknown || process_known)
}

#[derive(Default)]
pub(crate) struct Reporters {
    known: Vec<(u32, Option<u64>)>,
    unseen: bool,
}

impl Reporters {
    pub(crate) fn alone(&mut self, new: Option<(u32, Option<u64>)>, gone: impl Fn(u32, Option<u64>) -> bool) -> bool {
        let Some(new) = new else {
            self.unseen = true;
            return false;
        };
        self.known.retain(|&(pid, start)| pid != new.0 && !gone(pid, start));
        let alone = self.known.is_empty() && !self.unseen;
        self.known.push(new);
        alone
    }
}

pub(crate) fn apart(there: bool, words: Option<&[String]>) -> Option<&'static str> {
    use haetty_cc::launch::{print, Print};
    let prints = words.is_some_and(|w| print(w.get(1..).unwrap_or_default()) != Print::No);
    match (prints, there) {
        (true, _) => Some("print_mode"),
        (false, false) => Some("other_terminal"),
        (false, true) => None,
    }
}

pub(crate) type Kept<P> = (Option<(u32, u64)>, Option<P>);

pub(crate) fn kept<P>(in_tab: Option<(u32, u64)>, in_tmux: Option<((u32, u64), P)>, alone: bool) -> Kept<P> {
    match (alone, in_tab, in_tmux) {
        (false, _, _) | (true, None, None) => (None, None),
        (true, Some(process), _) => (Some(process), None),
        (true, None, Some((process, pane))) => (Some(process), Some(pane)),
    }
}

pub(crate) fn older_than_the_report(hook_ms: Option<u64>, reported_ms: u64, now_ms: u64) -> bool {
    hook_ms.is_some_and(|t| t < reported_ms) && now_ms >= reported_ms
}

pub(crate) fn after_look(misses: u8, seen: Seen, asking: bool) -> (u8, bool) {
    match seen {
        Seen::Runs => (0, false),
        Seen::Unknown => (misses, false),
        Seen::Gone => {
            let n = misses.saturating_add(1);
            (n, n >= MISSES_TO_FORGET && !asking)
        }
    }
}

impl Daemon {
    pub(crate) fn claude_reported(&mut self, c: ClientId, sid: &str) {
        let pid = self.clients.get(&c).and_then(|c| c.pid);
        self.claude_started(sid, pid);
    }

    pub(crate) fn claude_started(&mut self, sid: &str, pid: Option<u32>) {
        let Some(s) = self.sessions.get_mut(sid).filter(|s| s.proxy) else { return };
        let root = s.info.pid;
        let tree = root.map(procs::tree).unwrap_or_default();
        let in_tab = pid.and_then(|pid| tree.iter().find(|p| p.pid == pid && !p.left).map(|p| (p.pid, p.start)));
        let in_tmux = pid.filter(|_| in_tab.is_none()).and_then(|pid| crate::tmux::found(sid, pid));
        let start = in_tab.or(in_tmux.as_ref().map(|t| t.0)).map(|p| p.1);
        let there = match (root, in_tab, &in_tmux) {
            (Some(root), Some((pid, start)), _) => procs::on_terminal_of(root, pid, start),
            (_, None, Some(((pid, start), pane))) => procs::on_terminal_below(pane.server.0, *pid, *start),
            _ => true,
        };
        let words = pid.zip(start).and_then(|(pid, start)| procs::argv(pid, start));
        let why = apart(there, words.as_deref());
        let alone = s.claude_reporters.alone(pid.map(|pid| (pid, start)), procs::surely_gone);
        (s.claude_proc, s.claude_tmux) = if why.is_none() { kept(in_tab, in_tmux, alone) } else { (None, None) };
        s.claude_apart = why.filter(|_| alone);
        s.reported_ms = if s.claude_proc.is_some() { crate::now_ms() } else { 0 };
        s.claude_misses = 0;
        s.hook_mode = None;
        s.claude_mode = None;
        s.turns_before = s.claude.as_ref().map_or(0, |c| c.info.turns);
    }

    pub(crate) fn hook_time(&mut self, sid: &str, ts_ms: u64) {
        if let Some(s) = self.sessions.get_mut(sid) {
            s.hook_ms = Some(ts_ms);
        }
    }

    pub(crate) fn hook_of_a_claude_before(&self, sid: &str) -> bool {
        self.sessions
            .get(sid)
            .is_some_and(|s| s.proxy && older_than_the_report(s.hook_ms, s.reported_ms, crate::now_ms()))
    }

    pub(crate) fn program_input_refused(&self, sid: &str) -> bool {
        let Some(s) = self.sessions.get(sid).filter(|s| s.proxy) else { return false };
        let known = s.claude_proc.is_some() && s.claude_tmux.is_none();
        input_refused(s.claude.is_some(), known, self.claude_seen(sid), REFUSE_AN_UNKNOWN_PROCESS)
    }

    fn claude_seen(&self, sid: &str) -> Seen {
        let Some(s) = self.sessions.get(sid) else { return Seen::Unknown };
        let Some(root) = s.claude_tmux.as_ref().map(|t| t.server.0).or(s.info.pid) else { return Seen::Unknown };
        let seen = look(s.claude_proc, |pid, start| procs::in_tree(root, pid, start), || procs::tree(root));
        match (seen, s.claude_proc) {
            (Seen::Runs, Some((pid, start))) if procs::set_aside(pid, start) => Seen::Unknown,
            (seen, _) => seen,
        }
    }

    pub(crate) fn why_it_waits(&self, sid: &str) -> Option<&'static str> {
        let s = self.sessions.get(sid)?;
        if !s.proxy {
            return None;
        }
        if s.claude_proc.is_none() {
            return Some(s.claude_apart.unwrap_or("process_unknown"));
        }
        if self.claude_seen(sid) != Seen::Runs {
            return Some("not_running");
        }
        if !s.claude.as_ref().is_some_and(|c| c.info.turns > s.turns_before) {
            return Some("no_turn_since_start");
        }
        None
    }

    pub(crate) fn tell_wait(&mut self, sid: &str, id: u64, why: &'static str) {
        let Some(s) = self.sessions.get_mut(sid) else { return };
        if s.claude.is_none() || s.wait_told == Some((id, why)) {
            return;
        }
        s.wait_told = Some((id, why));
        self.event("message_waits", sid, &[("id", &id.to_string()), ("why", why)]);
    }

    pub(crate) fn watching_claudes(&self) -> bool {
        self.sessions.values().any(|s| s.proxy && s.claude.is_some() && s.claude_proc.is_some())
    }

    pub(crate) fn watch_claudes(&mut self) {
        let known: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, s)| s.proxy && s.claude.is_some() && s.claude_proc.is_some())
            .map(|(id, _)| id.clone())
            .collect();
        for sid in known {
            let seen = self.claude_seen(&sid);
            let Some(s) = self.sessions.get_mut(&sid) else { continue };
            let asking = s.input_held() || s.claude.as_ref().is_some_and(|c| c.info.asking);
            let (misses, forget) = after_look(s.claude_misses, seen, asking);
            s.claude_misses = misses;
            if forget {
                self.forget_claude(&sid);
            }
        }
    }

    fn forget_claude(&mut self, sid: &str) {
        let Some(cl) = self.sessions.get_mut(sid).and_then(|s| s.claude.as_mut()) else { return };
        cl.info.ended = true;
        self.push_claude(sid);
        if let Some(s) = self.sessions.get_mut(sid) {
            s.claude = None;
            s.info.claude_session.clear();
            s.hook_mode = None;
            s.claude_mode = None;
            s.claude_proc = None;
            s.claude_tmux = None;
            s.claude_misses = 0;
            s.turns_before = 0;
        }
        self.event("claude_ended", sid, &[("via", "gone")]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claude_is_kept_only_while_no_other_that_reported_for_the_tab_may_still_live() {
        let a = (100, Some(5));
        let b = (200, Some(9));
        let lives = |_: u32, _: Option<u64>| false;
        let dead = |gone: (u32, Option<u64>)| move |pid: u32, start: Option<u64>| (pid, start) == gone;
        let mut tab = Reporters::default();
        assert!(tab.alone(Some(a), lives), "the first claude of a tab");
        assert!(tab.alone(Some(a), lives), "the same claude reports again");
        assert_eq!(tab.known, [a]);
        assert!(!tab.alone(Some(b), lives), "a second claude while the first lives: neither is kept");
        assert_eq!(tab.known, [a, b]);
        assert!(!tab.alone(Some(a), lives), "the first reports again while the second lives");
        assert_eq!(tab.known, [b, a]);
        assert!(tab.alone(Some(a), dead(b)), "the one that is left is kept at its own next start report");
        assert_eq!(tab.known, [a]);
        assert!(tab.alone(Some(b), dead(a)), "the first ended before the second started");
        assert_eq!(tab.known, [b]);
        let mut tab = Reporters { known: vec![a], unseen: false };
        assert!(!tab.alone(Some(b), dead((100, Some(6)))), "the same pid with another start time is not this one");
        let mut tab = Reporters { known: vec![a], unseen: false };
        assert!(tab.alone(Some((100, Some(6))), lives), "a pid that reports anew belongs to the new process");
        assert_eq!(tab.known, [(100, Some(6))]);
        let mut tab = Reporters { known: vec![(300, None)], unseen: false };
        assert!(!tab.alone(Some(a), lives), "a reporter whose start time was never read counts as living");
        assert_eq!(tab.known, [(300, None), a]);
        let mut tab = Reporters { known: vec![a, b, (300, None)], unseen: false };
        assert!(!tab.alone(Some((400, Some(1))), dead(b)), "one of three ended, two still live");
        assert_eq!(tab.known, [a, (300, None), (400, Some(1))]);
    }

    #[test]
    fn a_tab_with_a_start_report_of_no_known_process_never_keeps_a_claude_again() {
        let gone = |_: u32, _: Option<u64>| true;
        let mut tab = Reporters::default();
        assert!(tab.alone(Some((100, Some(5))), gone));
        assert!(!tab.alone(None, gone), "a report without a pid is of a claude nobody can watch");
        assert!(!tab.alone(Some((200, Some(9))), gone), "that claude may still live: its hooks reach the tab's record");
        assert!(!tab.alone(Some((200, Some(9))), gone));
        assert_eq!(tab.known, [(200, Some(9))]);
    }

    #[test]
    fn a_claude_in_the_tab_or_in_its_tmux_is_kept_only_alone() {
        let (tab, mux) = (Some((100, 5)), Some(((200, 9), "%7")));
        assert_eq!(kept(tab, None::<((u32, u64), &str)>, true), (Some((100, 5)), None));
        assert_eq!(kept(None, mux, true), (Some((200, 9)), Some("%7")));
        assert_eq!(kept(tab, mux, true), (Some((100, 5)), None), "in the tab's own tree: typed to through the tab");
        assert_eq!(kept(None, None::<((u32, u64), &str)>, true), (None, None), "neither in the tab nor in its tmux");
        assert_eq!(kept(tab, None::<((u32, u64), &str)>, false), (None, None), "in the tab beside another that lives");
        assert_eq!(kept(None, mux, false), (None, None), "in tmux beside another that lives");
    }

    #[test]
    fn a_reporter_that_prints_one_answer_or_reads_another_terminal_is_not_kept() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for (there, words, want, why) in [
            (true, None, None, "its words cannot be read: kept as before"),
            (true, Some(v(&["claude"])), None, "a conversation"),
            (true, Some(v(&["node", "/opt/claude/cli.js", "--model", "opus", "fix it"])), None, "a conversation"),
            (true, Some(v(&["-cp"])), None, "the first word is the program"),
            (true, Some(v(&["claude", "--", "-cp"])), None, "a prompt after the double dash"),
            (true, Some(v(&["claude", "-rp", "x"])), None, "the p is the value of another option"),
            (true, Some(v(&["claude", "-cp", "x"])), Some("print_mode"), "short options written together"),
            (true, Some(v(&["claude.exe", "-xp"])), Some("print_mode"), "a letter nobody knows before the p"),
            (true, Some(v(&["claude", "--settings", "f.json", "-p"])), Some("print_mode"), "after haetty's own"),
            (false, Some(v(&["claude"])), Some("other_terminal"), "not on the tab's terminal"),
            (false, None, Some("other_terminal"), "not on the tab's terminal, its words not read"),
            (false, Some(v(&["claude", "-pc"])), Some("print_mode"), "both: the words say more"),
        ] {
            assert_eq!(apart(there, words.as_deref()), want, "{why}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[test]
    fn a_process_is_surely_gone_only_when_it_is_not_there_has_ended_or_has_another_start_time() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let me = std::process::id();
        let mine = procs::own_start(me).expect("the start time of the test itself");
        assert!(!procs::surely_gone(me, None), "the test itself, start time never read");
        assert!(!procs::surely_gone(me, Some(mine)));
        assert!(procs::surely_gone(me, Some(mine + 1)), "another start time: the pid is another process now");
        let (program, words): (&str, &[&str]) = if cfg!(windows) {
            ("cmd.exe", &["/c", "for /l %i in (0,0,1) do @rem"])
        } else {
            ("/bin/sh", &["-c", "exec sleep 62"])
        };
        let mut child = Command::new(program)
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a child that stays");
        let pid = child.id();
        assert!(!procs::surely_gone(pid, None), "a child that runs");
        let _ = child.kill();
        let ended = Instant::now();
        while !procs::surely_gone(pid, None) && ended.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(procs::surely_gone(pid, None), "ended, and its parent has not taken its end yet");
        let _ = child.wait();
        assert!(procs::surely_gone(pid, None), "ended, and its parent still holds it");
        drop(child);
        assert!(procs::surely_gone(pid, None), "nothing at its pid");
    }

    #[test]
    fn a_client_that_leaves_right_after_the_welcome_is_still_known_by_its_process() {
        use haetty_proto::transport::{dial, Dial, Listener};
        use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, Via, MAGIC, VERSION};
        const TIMES: usize = 200;
        let limit = std::time::Duration::from_secs(10);
        let dir = haetty_testkit::run_dir("left-early");
        let ep = haetty_proto::paths::Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        let listener = Listener::bind(&ep).unwrap();
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut unknown = 0;
        for id in 0..TIMES {
            let Dial::Connected(mut client) = dial(&ep, limit) else { panic!("no connection") };
            let (server, tx) = (listener.accept().unwrap(), tx.clone());
            let reader = std::thread::spawn(move || crate::client_reader(id as ClientId, server, tx, None));
            let (role, name, via) = (haetty_proto::Role::Report, "early".to_string(), Via::Direct);
            write_msg(&mut client, &ClientMsg::Hello { magic: MAGIC, version: VERSION, role, name, via }).unwrap();
            assert!(matches!(read_msg::<DaemonMsg>(&mut client), Ok(DaemonMsg::Welcome { .. })));
            drop(client);
            let crate::Ev::Hello(.., pid) = rx.recv_timeout(limit).unwrap() else { panic!("not the greeting") };
            unknown += usize::from(pid != Some(std::process::id()));
            reader.join().unwrap();
            rx.try_iter().for_each(drop);
        }
        assert_eq!(unknown, 0, "of {TIMES} clients");
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn a_hook_is_older_than_the_report_only_while_the_clock_has_not_gone_back_behind_it() {
        for (hook, reported, now, older, why) in [
            (None, 500, 900, false, "no time was handed in: every hook is taken as before"),
            (Some(400), 0, 900, false, "no report that could be placed"),
            (Some(400), 500, 900, true, "made before the report"),
            (Some(500), 500, 900, false, "made at the report's time"),
            (Some(600), 500, 900, false, "made after the report"),
            (
                Some(400),
                500,
                450,
                false,
                "the clock was set back behind the report: a living claude's hooks are not dropped",
            ),
        ] {
            assert_eq!(older_than_the_report(hook, reported, now), older, "{why}");
        }
    }

    #[test]
    fn a_programs_input_is_refused_by_two_rules_that_differ_only_where_the_process_is_not_known() {
        for (claude, known, seen, narrow, wide, why) in [
            (false, false, Seen::Unknown, false, false, "a shell tab without a claude: as before"),
            (true, true, Seen::Runs, false, false, "its claude runs"),
            (true, true, Seen::Gone, true, true, "its claude's process is gone"),
            (true, true, Seen::Unknown, true, true, "its claude's process is stopped, or the look failed"),
            (true, false, Seen::Unknown, false, true, "no report told the process: only the wide rule refuses"),
        ] {
            assert_eq!(input_refused(claude, known, seen, false), narrow, "narrow: {why}");
            assert_eq!(input_refused(claude, known, seen, true), wide, "wide: {why}");
        }
    }

    #[test]
    fn a_claude_that_the_look_for_one_process_finds_is_judged_without_the_list_of_all_processes() {
        let no_list = || -> Vec<procs::Proc> { panic!("the list of all processes was read") };
        assert_eq!(look(Some((7, 70)), |pid, start| (pid, start) == (7, 70), no_list), Seen::Runs);
        assert_eq!(look(None, |_, _| panic!("no process to ask for"), no_list), Seen::Unknown);
        let shell = || vec![proc(3, 30, "bash")];
        assert_eq!(look(Some((7, 70)), |_, _| false, shell), Seen::Gone, "gone only by the list");
        assert_eq!(look(Some((7, 70)), |_, _| false, Vec::new), Seen::Unknown, "a list that failed tells nothing");
        let both = || vec![proc(3, 30, "bash"), proc(7, 70, "claude")];
        assert_eq!(
            look(Some((7, 70)), |_, _| false, both),
            Seen::Runs,
            "the list still counts when the one look says no"
        );
        let own = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/alive.rs")).unwrap();
        let own = own.replace("\r\n", "\n");
        let own = own.split("#[cfg(test)]").next().unwrap();
        let watch = &own[own.find("fn claude_seen(").unwrap()..];
        let watch = &watch[..watch.find("\n    }\n").unwrap()];
        assert!(
            watch.contains("look(s.claude_proc, |pid, start| procs::in_tree(root, pid, start), || procs::tree(root))")
                && own.matches("procs::tree(").count() == 1,
            "the watch reads the list only through the look for one process: {watch}"
        );
    }

    fn proc(pid: u32, start: u64, name: &str) -> procs::Proc {
        procs::Proc { pid, ppid: 1, start, name: name.into(), command: None, cpu_ms: 0, rss_kb: 0, left: false }
    }

    #[test]
    fn a_claude_runs_only_by_its_own_pid_and_start_and_is_gone_only_when_a_look_that_worked_shows_nothing_of_it() {
        let shell = proc(10, 1, "bash");
        let claude = proc(20, 7, "node");
        let tab = [shell.clone(), claude.clone()];
        assert_eq!(seen(Some((20, 7)), &tab), Seen::Runs, "any name: the pid and its start decide");
        assert_eq!(seen(None, &tab), Seen::Unknown, "no report said which process it is");
        assert_eq!(
            seen(Some((20, 7)), &[]),
            Seen::Unknown,
            "a look that gave nothing is not a look that found nothing"
        );
        assert_eq!(seen(Some((20, 8)), &tab), Seen::Gone, "the pid was given to another process since");
        assert_eq!(seen(Some((20, 7)), std::slice::from_ref(&shell)), Seen::Gone);
        let named = [shell.clone(), proc(30, 9, "claude.exe")];
        assert_eq!(seen(Some((20, 7)), &named), Seen::Unknown, "something of claude's name is still in the tab");
        let mut left = claude.clone();
        left.left = true;
        assert_eq!(
            seen(Some((20, 7)), &[shell.clone(), left]),
            Seen::Gone,
            "a process that left the tab is not its claude"
        );
        let many: Vec<procs::Proc> = (0..procs::MAX_PROCS as u32).map(|n| proc(100 + n, 1, "sleep")).collect();
        assert_eq!(seen(Some((20, 7)), &many), Seen::Unknown, "a list cut at its limit may have left it out");
    }

    #[test]
    fn a_claude_is_forgotten_after_two_looks_in_a_row_that_found_it_gone_and_never_while_it_asks() {
        assert_eq!(after_look(0, Seen::Gone, false), (1, false));
        assert_eq!(after_look(1, Seen::Gone, false), (2, true));
        assert_eq!(after_look(1, Seen::Runs, false), (0, false), "seen again: the count starts anew");
        assert_eq!(after_look(1, Seen::Unknown, false), (1, false), "a look that cannot tell counts for nothing");
        assert_eq!(after_look(1, Seen::Gone, true), (2, false), "a permission question is open: its hold stays");
        assert_eq!(after_look(9, Seen::Gone, true), (10, false));
        assert_eq!(after_look(10, Seen::Gone, false), (11, true), "forgotten at the first look after the question");
    }
}

use crate::config::{Config, SshHost};
use crate::dispatch::{choose, clean, Candidate, Probe, NOT_A_DISPATCH_HOST};
use crate::dispatchstate::{self, Op, State};
use crate::fleetcli::Own;
use crate::hostrun::{self, Found};
use crate::remote_install::Answer;

pub const CONNECT_SECONDS: u64 = 8;

pub type Runner<'a> = &'a mut dyn FnMut(&str, &str) -> Result<Answer, String>;

fn plain_word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '+'))
}

pub fn probe_command(repo: &str, base: &str, here: &(String, String)) -> String {
    let pre = hostrun::preflight_command(repo, base);
    if !plain_word(&here.0) || !plain_word(&here.1) {
        return pre;
    }
    let same = format!("\"haetty {v} (commit {c},\"*|\"haetty {v} (commit {c})\"*", v = here.0, c = here.1);
    format!(
        "{pre}; case \"$({})\" in {same}) {}env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" fleet --json --self;; esac",
        hostrun::version_command(),
        hostrun::RUN
    )
}

fn first_line(s: &str) -> String {
    clean(s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or(""), 120)
}

pub fn read_probe_full(repo: &str, base: &str, here: &(String, String), a: &Answer) -> (Probe, Option<Own>) {
    match read_own(repo, base, here, a) {
        Ok(o) => (Probe::Ready { workers: o.running(), load: o.load.clone() }, Some(o)),
        Err(why) => (Probe::Excluded(why), None),
    }
}

fn read_own(repo: &str, base: &str, here: &(String, String), a: &Answer) -> Result<Own, String> {
    if a.code == 255 {
        let why = first_line(&a.err);
        return Err(if why.is_empty() {
            "ssh failed without a question (BatchMode)".into()
        } else {
            format!("ssh failed without a question (BatchMode): {why}")
        });
    }
    if a.code != 0 && a.out.trim().is_empty() {
        let why = first_line(&a.err);
        let tail = if why.is_empty() { String::new() } else { format!(": {why}") };
        return Err(format!("ssh failed (exit {}){tail}", a.code));
    }
    let (version, found) = hostrun::read_preflight(&a.out);
    match version.as_ref() {
        Some(v) if v == here => {}
        Some((v, c)) => {
            return Err(format!(
                "version differs: there {} (commit {}), here {} (commit {})",
                clean(v, 40),
                clean(c, 40),
                here.0,
                here.1
            ))
        }
        None => return Err("no haetty answered `haetty --version` there".into()),
    }
    match found {
        Some(Found::Ready) => {}
        Some(Found::NoGit) => return Err("git is not installed there".into()),
        Some(Found::NoRepo) => return Err(format!("{repo} is not a git repository there")),
        Some(Found::NoCommit) => return Err(format!("{repo} has no commit {base}")),
        None => return Err("the repository check gave no answer".into()),
    }
    a.out
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with('{'))
        .and_then(crate::fleetcli::parse_own)
        .ok_or_else(|| "no load report came back".into())
}

pub fn probe_host(
    host: &str,
    repo: &str,
    base: &str,
    here: &(String, String),
    run: Runner<'_>,
) -> (Probe, Option<Own>) {
    let cmd = probe_command(repo, base, here);
    match run(host, &cmd) {
        Ok(a) => read_probe_full(repo, base, here, &a),
        Err(e) => (Probe::Excluded(clean(e.strip_prefix(&format!("{host}: ")).unwrap_or(&e), 200)), None),
    }
}

pub type Resolve<'a> = &'a dyn Fn(&str) -> bool;

pub fn not_contacted(host: &str, set: &SshHost, remote_command: Resolve<'_>) -> Option<String> {
    hostrun::allowed_with(host, set, remote_command)
        .err()
        .map(|e| e.strip_prefix(&format!("{host}: ")).unwrap_or(&e).to_string())
}

pub fn candidates(
    names: &[String],
    cfg: &Config,
    need_dispatch: bool,
    remote_command: Resolve<'_>,
    mark: &dyn Fn(&str) -> Option<String>,
    probe: &mut dyn FnMut(&str) -> Probe,
) -> Vec<Candidate> {
    names
        .iter()
        .map(|n| {
            let set = cfg.ssh_host(n);
            let probe = match (not_contacted(n, &set, remote_command), need_dispatch && !set.dispatch, mark(n)) {
                (Some(why), _, _) => Probe::Excluded(why),
                (None, true, _) => Probe::Excluded(NOT_A_DISPATCH_HOST.into()),
                (None, false, Some(m)) => Probe::Excluded(m),
                (None, false, None) => probe(n),
            };
            Candidate { name: n.clone(), priority: set.priority, max_workers: set.max_workers, probe }
        })
        .collect()
}

pub struct Plan<'a> {
    pub names: &'a [String],
    pub repo: &'a str,
    pub base: &'a str,
    pub dry_run: bool,
    pub session: Option<&'a str>,
    pub auto: bool,
    pub now: u64,
    pub remote_command: Resolve<'a>,
}

pub fn run(
    plan: &Plan<'_>,
    cfg: &Config,
    state: &mut State,
    ops: &mut Vec<Op>,
    runner: Runner<'_>,
    start: &mut dyn FnMut(&str) -> (String, i32),
) -> (String, i32) {
    let here = hostrun::this_version();
    let now = plan.now;
    let marked: std::collections::HashMap<String, String> = state.marked().into_iter().collect();
    let decision = {
        let mut probe = |h: &str| {
            let (p, own) = probe_host(h, plan.repo, plan.base, &here, runner);
            if let Some(o) = own {
                let op = Op::Judged { host: h.to_string(), seen: o.seen(), now };
                state.apply(&op);
                ops.push(op);
                if let Some(m) = state.mark_text(h) {
                    return Probe::Excluded(m);
                }
            }
            p
        };
        choose(candidates(plan.names, cfg, plan.auto, plan.remote_command, &|h| marked.get(h).cloned(), &mut probe))
    };
    let line = decision.line();
    match decision.chosen() {
        None => (format!("haetty dispatch: {line}"), 1),
        Some(_) if plan.dry_run => (format!("{line}\nnothing was started (--dry-run)"), 0),
        Some(c) => {
            eprintln!("{line}");
            let (host, chosen) = (c.name.clone(), format!("chose {}", c.text()));
            let (text, code) = start(&host);
            if code == 0 {
                if let Some(session) = plan.session {
                    ops.push(Op::Chose { session: session.to_string(), text: chosen, now });
                }
                if let Some(task) = dispatchstate::task_of(&text) {
                    ops.push(Op::Started { host, task, now });
                }
            }
            (text, code)
        }
    }
}

pub fn real_runner(host: &str, cmd: &str) -> Result<Answer, String> {
    crate::remote_install::ssh_batch(host, cmd, None, CONNECT_SECONDS)
}

pub fn real_resolve(host: &str) -> bool {
    if cfg!(test) {
        panic!("a unit test reached the real ssh -G");
    }
    crate::hosts::resolve(host).is_some_and(|r| r.remote_command)
}

pub fn dispatch(
    names: Option<&[String]>,
    repo: Option<&str>,
    base: Option<&str>,
    dry_run: bool,
    start: &mut dyn FnMut(&str) -> (String, i32),
) -> (String, i32) {
    let (cfg, _) = crate::config::reread(&[]);
    let repo = match repo {
        Some(r) => r.to_string(),
        None => match hostrun::local_repo_name() {
            Ok(n) => hostrun::default_repo(&n),
            Err(e) => return (e, 1),
        },
    };
    let base = base.unwrap_or("HEAD");
    if base.starts_with('-') {
        return (format!("{base}: not a branch or commit"), 1);
    }
    let session = std::env::var(haetty_proto::product::SESSION_ENV).ok().filter(|s| !s.is_empty());
    let auto = names.is_none();
    let names: Vec<String> = match names {
        Some(n) => n.to_vec(),
        None => cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect(),
    };
    if names.is_empty() {
        return ("haetty dispatch: no host has ssh-host.NAME.daemon = yes and ssh-host.NAME.dispatch = yes".into(), 1);
    }
    let now = crate::app::now_ms();
    let plan = Plan {
        names: &names,
        repo: &repo,
        base,
        dry_run,
        session: session.as_deref(),
        auto,
        now,
        remote_command: &real_resolve,
    };
    let path = dispatchstate::file();
    let mut state = dispatchstate::load_noting(&path, &mut |m| eprintln!("haetty dispatch: {m}"));
    let mut ops = vec![];
    let (text, code) = run(&plan, &cfg, &mut state, &mut ops, &mut real_runner, start);
    match dispatchstate::not_saved(&path, &finish(&path, dry_run, &ops)) {
        Some(why) => {
            eprintln!("haetty dispatch: {why}");
            (text, code.max(1))
        }
        None => (text, code),
    }
}

pub fn finish(path: &std::path::Path, dry_run: bool, ops: &[Op]) -> dispatchstate::Saved {
    if dry_run || ops.is_empty() {
        return dispatchstate::Saved::Unchanged;
    }
    dispatchstate::apply_at(path, ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::{Load, Phase};

    fn read_probe(repo: &str, base: &str, here: &(String, String), a: &Answer) -> Probe {
        read_probe_full(repo, base, here, a).0
    }

    fn here() -> (String, String) {
        ("0.10.0".into(), "abc123".into())
    }

    fn answer(code: i32, out: &str, err: &str) -> Answer {
        Answer { code, out: out.into(), err: err.into(), unasked: false }
    }

    const SELF: &str = r#"{"self":true,"version":"x","load1":0.5,"cpus":4,"mem_available":8589934592,"workers":[{"task":"t1","state":"running","seen":"alive"},{"task":"t0","state":"verified","seen":"alive"}]}"#;

    fn good() -> String {
        format!("haetty 0.10.0 (commit abc123, built x, instance dev)\nOK\n{SELF}\n")
    }

    #[test]
    fn the_probe_command_asks_the_repository_and_runs_the_load_report_only_for_the_same_version() {
        let c = probe_command("~/projects/x", "main", &here());
        assert!(c.starts_with(&hostrun::preflight_command("~/projects/x", "main")), "{c}");
        assert!(
            c.contains("case \"$(")
                && c.contains("\"haetty 0.10.0 (commit abc123,\"*|\"haetty 0.10.0 (commit abc123)\"*"),
            "{c}"
        );
        assert!(c.ends_with("fleet --json --self;; esac"), "{c}");
        assert!(c.contains("env -u DISPLAY -u WAYLAND_DISPLAY \"$h\" fleet"), "{c}");
        let odd = probe_command("~/r", "main", &("0.1;x".into(), "abc".into()));
        assert!(!odd.contains("fleet"), "an unsafe version word never reaches the shell: {odd}");
    }

    #[test]
    fn a_good_answer_gives_the_workers_and_the_load() {
        let p = read_probe("~/r", "HEAD", &here(), &answer(0, &good(), ""));
        assert_eq!(
            p,
            Probe::Ready { workers: 1, load: Load { load1: Some(0.5), cpus: Some(4), mem_available: Some(8 << 30) } }
        );
    }

    #[test]
    fn every_way_to_fail_is_one_line_naming_what_is_wrong() {
        let why = |a: Answer| match read_probe("~/r", "dev", &here(), &a) {
            Probe::Excluded(w) => w,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            why(answer(255, "", "kim@p: Permission denied (publickey).\n")),
            "ssh failed without a question (BatchMode): kim@p: Permission denied (publickey)."
        );
        assert_eq!(why(answer(255, "", "")), "ssh failed without a question (BatchMode)");
        assert_eq!(why(answer(127, "", "sh: ssh\n")), "ssh failed (exit 127): sh: ssh");
        assert_eq!(
            why(answer(0, "haetty 0.9.0 (commit ffff, built x)\nOK\n", "")),
            "version differs: there 0.9.0 (commit ffff), here 0.10.0 (commit abc123)"
        );
        assert_eq!(why(answer(0, "NOREPO\n", "")), "no haetty answered `haetty --version` there");
        let v = "haetty 0.10.0 (commit abc123, built x)\n";
        assert_eq!(why(answer(0, &format!("{v}NOGIT\n"), "")), "git is not installed there");
        assert_eq!(why(answer(0, &format!("{v}NOREPO\n"), "")), "~/r is not a git repository there");
        assert_eq!(why(answer(0, &format!("{v}NOCOMMIT\n"), "")), "~/r has no commit dev");
        assert_eq!(why(answer(0, v, "")), "the repository check gave no answer");
        assert_eq!(why(answer(0, &format!("{v}OK\n"), "")), "no load report came back");
        assert_eq!(why(answer(0, &format!("{v}OK\nnot json\n"), "")), "no load report came back");
    }

    #[test]
    fn a_runner_error_such_as_a_timeout_becomes_the_reason() {
        let mut run = |h: &str, _c: &str| Err::<Answer, String>(format!("{h}: no answer in 24 s"));
        let p = probe_host("p", "~/r", "HEAD", &here(), &mut run);
        assert_eq!(p.0, Probe::Excluded("no answer in 24 s".into()));
    }

    #[test]
    fn a_host_without_daemon_yes_a_marked_host_and_an_unlisted_host_are_never_contacted() {
        let mut cfg = Config::default();
        cfg.apply_file(
            "ssh-host.yes.daemon = yes\nssh-host.marked.daemon = yes\nssh-host.no.daemon = no\nssh-host.p.priority = 4\n",
            &mut crate::keymap::Keymap::default(),
        );
        let contacted = std::cell::RefCell::new(vec![]);
        let mut probe = |h: &str| {
            contacted.borrow_mut().push(h.to_string());
            Probe::Ready { workers: 0, load: Load::default() }
        };
        let mark = |h: &str| (h == "marked").then(|| "not now (a worker did not start: t7)".to_string());
        let names: Vec<String> = ["yes", "marked", "no", "nowhere", "-x"].iter().map(|s| s.to_string()).collect();
        let list = candidates(&names, &cfg, false, &no_remote_command, &mark, &mut probe);
        assert_eq!(*contacted.borrow(), ["yes"]);
        assert!(matches!(&list[1].probe, Probe::Excluded(w) if w.starts_with("not now")));
        for i in [2, 3] {
            assert!(
                matches!(&list[i].probe, Probe::Excluded(w) if w.contains(&format!("ssh-host.{}.daemon = yes", names[i]))),
                "{:?}",
                list[i]
            );
        }
        assert!(matches!(&list[4].probe, Probe::Excluded(w) if w.contains("not a host name")), "{:?}", list[4]);
    }

    #[test]
    fn hosts_are_probed_one_after_another_in_the_order_given() {
        let mut cfg = Config::default();
        cfg.apply_file("ssh-host.b.daemon = yes\nssh-host.a.daemon = yes\n", &mut crate::keymap::Keymap::default());
        let order = std::cell::RefCell::new(vec![]);
        let mut probe = |h: &str| {
            order.borrow_mut().push(h.to_string());
            Probe::Excluded("x".into())
        };
        let names = vec!["b".to_string(), "a".to_string()];
        candidates(&names, &cfg, false, &no_remote_command, &|_| None, &mut probe);
        assert_eq!(*order.borrow(), ["b", "a"]);
    }

    #[cfg(unix)]
    #[test]
    fn the_probe_command_runs_in_a_posix_shell_and_never_runs_fleet_for_another_version() {
        let dir = haetty_testkit::run_dir("dispatch-probe-shell");
        let bin = dir.join("home/.local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let fake = bin.join("haetty");
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in\n--version) echo 'haetty 0.10.0 (commit abc123, built x, instance dev)';;\nfleet) echo '{SELF}';;\n*) echo OPENED-A-WINDOW;;\nesac\n"
        );
        haetty_testkit::executable_script(&fake, script);
        let run = |version: (String, String), repo: &str| {
            let cmd = probe_command(repo, "HEAD", &version);
            let o = haetty_testkit::isolated(&mut std::process::Command::new("sh"), &dir)
                .env("HOME", dir.join("home"))
                .arg("-c")
                .arg(&cmd)
                .output()
                .unwrap();
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        let repo = dir.join("no-repo").display().to_string();
        let out = run(here(), &repo);
        assert!(out.contains("haetty 0.10.0 (commit abc123,"), "{out}");
        assert!(out.contains("NOREPO"), "{out}");
        assert!(out.contains("\"self\":true"), "{out}");
        assert!(!out.contains("OPENED-A-WINDOW"), "{out}");
        let other = run(("0.9.0".into(), "ffff".into()), &repo);
        assert!(!other.contains("\"self\""), "fleet is not run for another version: {other}");
        assert!(!other.contains("OPENED-A-WINDOW"), "{other}");
        haetty_testkit::remove_dir_all(&dir);
    }

    fn two_hosts() -> Config {
        let mut cfg = Config::default();
        cfg.apply_file(
            "ssh-host.pauli.daemon = yes\nssh-host.dirac.daemon = yes\nssh-host.dirac.max-workers = 1\nssh-host.hpc.daemon = no\n",
            &mut crate::keymap::Keymap::default(),
        );
        cfg
    }

    fn report(tasks: &[(&str, &str, &str)]) -> String {
        let w: Vec<String> =
            tasks.iter().map(|(t, s, seen)| format!(r#"{{"task":"{t}","state":"{s}","seen":"{seen}"}}"#)).collect();
        let this = hostrun::this_version();
        format!(
            "haetty {} (commit {}, built x)\nOK\n{{\"self\":true,\"load1\":0.2,\"cpus\":1,\"mem_available\":null,\"other_running\":0,\"workers\":[{}]}}\n",
            this.0,
            this.1,
            w.join(",")
        )
    }

    fn no_remote_command(_: &str) -> bool {
        false
    }

    fn plan<'a>(names: &'a [String], dry_run: bool, session: Option<&'a str>, now: u64) -> Plan<'a> {
        Plan {
            names,
            repo: "~/r",
            base: "HEAD",
            dry_run,
            session,
            auto: false,
            now,
            remote_command: &no_remote_command,
        }
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    const WORKING: &[(&str, &str, &str)] = &[("t1", "running", "alive")];

    fn go(
        plan: &Plan<'_>,
        cfg: &Config,
        state: &mut State,
        asked: &std::cell::RefCell<Vec<String>>,
        body: &str,
        start: &mut dyn FnMut(&str) -> (String, i32),
    ) -> ((String, i32), Vec<Op>) {
        let mut ops = vec![];
        let mut runner = |h: &str, _c: &str| {
            asked.borrow_mut().push(h.to_string());
            Ok(answer(0, body, ""))
        };
        let out = run(plan, cfg, state, &mut ops, &mut runner, start);
        (out, ops)
    }

    fn nothing_starts(_h: &str) -> (String, i32) {
        panic!("nothing may start")
    }

    #[test]
    fn the_choice_starts_the_task_on_the_best_host_only_and_never_touches_a_daemon_no_host() {
        let cfg = two_hosts();
        let n = names(&["pauli", "dirac", "hpc"]);
        let asked = std::cell::RefCell::new(vec![]);
        let started = std::cell::RefCell::new(vec![]);
        let mut start = |h: &str| {
            started.borrow_mut().push(h.to_string());
            ("t2 on b".to_string(), 0)
        };
        let ((text, code), ops) =
            go(&plan(&n, false, None, 9), &cfg, &mut State::default(), &asked, &report(WORKING), &mut start);
        assert_eq!((text.as_str(), code), ("t2 on b", 0));
        assert_eq!(*asked.borrow(), ["pauli", "dirac"], "hpc has daemon = no and is never contacted");
        assert_eq!(*started.borrow(), ["pauli"]);
        assert!(ops.contains(&Op::Started { host: "pauli".into(), task: "t2".into(), now: 9 }));
    }

    #[test]
    fn a_dry_run_prints_the_line_starts_nothing_and_writes_nothing() {
        let cfg = two_hosts();
        let n = names(&["pauli", "dirac", "hpc"]);
        let asked = std::cell::RefCell::new(vec![]);
        let ((text, code), ops) = go(
            &plan(&n, true, Some("s-1"), 9),
            &cfg,
            &mut State::default(),
            &asked,
            &report(WORKING),
            &mut nothing_starts,
        );
        assert_eq!(code, 0);
        assert!(text.starts_with("chose pauli: 1 worker, load 0.2;"), "{text}");
        assert!(text.contains("dirac: excluded (max-workers 1 reached)"), "{text}");
        assert!(text.contains("hpc: excluded ("), "{text}");
        assert!(text.ends_with("nothing was started (--dry-run)"), "{text}");
        assert!(!ops.iter().any(|o| matches!(o, Op::Chose { .. } | Op::Started { .. })));
        let dir = haetty_testkit::run_dir("dispatch-dry-run-writes-nothing");
        let path = dir.join("dispatch.json");
        assert!(!ops.is_empty(), "the judging is in the list");
        assert_eq!(finish(&path, true, &ops), dispatchstate::Saved::Unchanged);
        assert!(!path.exists(), "a dry run leaves no file");
        assert_eq!(
            finish(&path, false, &[Op::Started { host: "p".into(), task: "t1".into(), now: 1 }]),
            dispatchstate::Saved::Yes
        );
        assert!(path.exists());
        std::fs::write(path.with_extension("lock"), format!("{}\n", std::process::id())).unwrap();
        let busy = finish(&path, false, &[Op::Started { host: "p".into(), task: "t2".into(), now: 2 }]);
        assert_eq!(busy, dispatchstate::Saved::Busy, "a live holder keeps the lock for the whole wait");
        let why = dispatchstate::not_saved(&path, &busy).unwrap_or_default();
        assert!(
            why.starts_with("the dispatch marks were not saved: ") && why.ends_with("is busy (try again)"),
            "{why}"
        );
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn with_no_fitting_host_the_command_is_refused_with_every_reason_and_nothing_starts() {
        let cfg = two_hosts();
        let n = names(&["pauli", "hpc"]);
        let mut ops = vec![];
        let mut runner = |_h: &str, _c: &str| Ok(answer(255, "", "Permission denied (publickey).\n"));
        let (text, code) =
            run(&plan(&n, false, None, 0), &cfg, &mut State::default(), &mut ops, &mut runner, &mut nothing_starts);
        assert_eq!(code, 1);
        assert!(
            text.starts_with("haetty dispatch: no host fits; pauli: excluded (ssh failed without a question"),
            "{text}"
        );
        assert!(text.contains("hpc: excluded ("), "{text}");
        assert!(ops.is_empty());
    }

    #[test]
    fn a_marked_host_is_not_contacted_and_a_started_task_is_remembered() {
        let cfg = two_hosts();
        let n = names(&["pauli", "dirac"]);
        let mut state = State::default();
        state.started("dirac", "t1", 0);
        state.judge("dirac", &[("t1".to_string(), Phase::Ended)], 5);
        let asked = std::cell::RefCell::new(vec![]);
        let mut start = |_h: &str| ("t4 on task/t4-x in /w: session s-1, detached".to_string(), 0);
        let now = dispatchstate::NOT_NOW_MS + 5;
        let ((_, code), ops) = go(&plan(&n, false, None, now), &cfg, &mut state, &asked, &report(&[]), &mut start);
        assert_eq!(code, 0);
        assert_eq!(*asked.borrow(), ["pauli"], "the marked host is left alone");
        assert!(ops.contains(&Op::Started { host: "pauli".into(), task: "t4".into(), now }));
        assert!(state.mark_text("dirac").is_some());
        assert!(!ops.iter().any(|o| matches!(o, Op::Chose { .. })), "no tab known, no log line");
    }

    #[test]
    fn a_worker_that_never_spoke_marks_its_host_at_the_choice_after_ten_minutes_and_one_that_ended_at_once_at_once() {
        let cfg = two_hosts();
        let n = names(&["pauli"]);
        let silent = report(&[("t7", "no_report", "silent")]);
        let asked = std::cell::RefCell::new(vec![]);
        let mut state = State::default();
        state.started("pauli", "t7", 0);
        let early = go(
            &plan(&n, true, None, dispatchstate::NOT_NOW_MS - 1),
            &cfg,
            &mut state,
            &asked,
            &silent,
            &mut nothing_starts,
        );
        assert_eq!(early.0 .1, 0, "{}", early.0 .0);
        let late = go(
            &plan(&n, true, None, dispatchstate::NOT_NOW_MS),
            &cfg,
            &mut state,
            &asked,
            &silent,
            &mut nothing_starts,
        );
        assert_eq!(late.0 .1, 1);
        assert_eq!(late.0 .0, "haetty dispatch: no host fits; pauli: excluded (not now (a worker did not start: t7))");
        let mut again = State::default();
        again.started("pauli", "t8", 0);
        let ended = go(
            &plan(&n, true, None, 3_000),
            &cfg,
            &mut again,
            &asked,
            &report(&[("t8", "ended", "ended")]),
            &mut nothing_starts,
        );
        assert_eq!(ended.0 .1, 1, "ended at once without a sign: not started");
        assert!(ended.0 .0.contains("a worker did not start: t8"), "{}", ended.0 .0);
    }

    #[test]
    fn a_worker_that_worked_and_then_sat_idle_without_a_report_does_not_mark_its_host() {
        let cfg = two_hosts();
        let n = names(&["pauli"]);
        let mut state = State::default();
        state.started("pauli", "t7", 0);
        let asked = std::cell::RefCell::new(vec![]);
        let idle = report(&[("t7", "no_report", "alive")]);
        let ((text, code), _) = go(
            &plan(&n, true, None, dispatchstate::NOT_NOW_MS * 3),
            &cfg,
            &mut state,
            &asked,
            &idle,
            &mut nothing_starts,
        );
        assert_eq!(code, 0, "{text}");
        assert_eq!(state.mark_text("pauli"), None);
    }

    #[test]
    fn the_log_line_and_the_record_are_made_only_after_a_start_that_worked() {
        let cfg = two_hosts();
        let n = names(&["pauli"]);
        let asked = std::cell::RefCell::new(vec![]);
        let mut fails = |_h: &str| ("pauli: no worktree could be made".to_string(), 1);
        let ((_, code), ops) =
            go(&plan(&n, false, Some("s-9"), 7), &cfg, &mut State::default(), &asked, &report(WORKING), &mut fails);
        assert_eq!(code, 1);
        assert!(!ops.iter().any(|o| matches!(o, Op::Chose { .. } | Op::Started { .. })), "{ops:?}");
        let mut works = |_h: &str| ("t2 on b".to_string(), 0);
        let (_, ops) =
            go(&plan(&n, false, Some("s-9"), 7), &cfg, &mut State::default(), &asked, &report(WORKING), &mut works);
        let chose = Op::Chose { session: "s-9".into(), text: "chose pauli: 1 worker, load 0.2".into(), now: 7 };
        assert!(ops.contains(&chose), "{ops:?}");
        let (_, ops) = go(&plan(&n, false, None, 7), &cfg, &mut State::default(), &asked, &report(WORKING), &mut works);
        assert!(!ops.iter().any(|o| matches!(o, Op::Chose { .. })), "no tab, no line");
    }

    #[test]
    fn a_mark_the_person_lifts_while_the_probes_run_stays_lifted() {
        let dir = haetty_testkit::run_dir("dispatch-lift-while-probing");
        let path = dir.join("dispatch.json");
        let cfg = two_hosts();
        let n = names(&["pauli"]);
        let mut seeded = State::default();
        seeded.started("pauli", "t7", 0);
        assert!(dispatchstate::update_at(&path, |s| {
            *s = seeded.clone();
            true
        }));
        let mut state = dispatchstate::load_at(&path);
        let mut ops = vec![];
        let silent = report(&[("t7", "no_report", "ended")]);
        let mut runner = |_h: &str, _c: &str| {
            dispatchstate::update_at(&path, |s| s.lift("pauli"));
            Ok(answer(0, &silent, ""))
        };
        let (text, code) =
            run(&plan(&n, true, None, 100), &cfg, &mut state, &mut ops, &mut runner, &mut nothing_starts);
        assert_eq!(code, 1, "{text}");
        assert!(state.mark_text("pauli").is_some(), "this dispatch saw the mark in its own copy");
        assert!(
            finish(&path, false, &ops) == dispatchstate::Saved::Yes
                || ops.iter().all(|o| matches!(o, Op::Judged { .. }))
        );
        assert_eq!(dispatchstate::load_at(&path).mark_text("pauli"), None);
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn auto_asks_only_the_hosts_that_say_dispatch_yes_and_names_the_others() {
        let mut cfg = Config::default();
        cfg.apply_file(
            "ssh-host.pauli.daemon = yes\nssh-host.pauli.dispatch = yes\nssh-host.hpc1.daemon = yes\n\
             ssh-host.dirac.dispatch = yes\n",
            &mut crate::keymap::Keymap::default(),
        );
        let n = names(&["dirac", "hpc1", "pauli"]);
        let asked = std::cell::RefCell::new(vec![]);
        let mut p = plan(&n, true, None, 0);
        p.auto = true;
        let ((text, code), _) = go(&p, &cfg, &mut State::default(), &asked, &report(WORKING), &mut nothing_starts);
        assert_eq!(code, 0);
        assert_eq!(*asked.borrow(), ["pauli"], "hpc1 has no dispatch = yes and dirac no daemon = yes");
        assert!(text.starts_with("chose pauli: 1 worker, load 0.2; "), "{text}");
        assert!(text.contains("hpc1: not a dispatch host") && !text.contains("hpc1: excluded"), "{text}");
        assert!(text.contains("dirac: excluded ("), "{text}");
    }

    #[test]
    fn text_that_came_from_the_remote_is_one_clean_line_in_a_reason() {
        let a = answer(255, "", "\x1b]0;evil\x07Permission denied \x1b[2J\n");
        let why = match read_probe("~/r", "HEAD", &here(), &a) {
            Probe::Excluded(w) => w,
            other => panic!("{other:?}"),
        };
        assert!(!why.chars().any(char::is_control), "{why:?}");
        let long = answer(255, "", &"x".repeat(5000));
        match read_probe("~/r", "HEAD", &here(), &long) {
            Probe::Excluded(w) => assert!(w.len() < 200, "{}", w.len()),
            other => panic!("{other:?}"),
        }
        let odd = answer(0, "haetty 0.9\x1b[1m.0 (commit ff\x07ff, built x)\nOK\n", "");
        match read_probe("~/r", "HEAD", &here(), &odd) {
            Probe::Excluded(w) => assert!(!w.chars().any(char::is_control), "{w:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_runner_that_hangs_is_given_up_through_the_real_limit_and_reads_as_one_reason() {
        let mut run_hang = |h: &str, _c: &str| {
            let (program, args) =
                if cfg!(windows) { ("ping", ["-n", "6", "127.0.0.1"].as_slice()) } else { ("sleep", ["5"].as_slice()) };
            let mut c = std::process::Command::new(program);
            c.args(args).stdin(std::process::Stdio::null());
            c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            crate::remote_install::run_limited(c, h, None, std::time::Duration::from_millis(200))
        };
        let (p, own) = probe_host("pauli", "~/r", "HEAD", &here(), &mut run_hang);
        assert_eq!(p, Probe::Excluded("no answer in 0 s".into()));
        assert!(own.is_none());
    }
}

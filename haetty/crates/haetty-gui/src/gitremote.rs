use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use haetty_proto::query::{Answer, Collected, GitOp, GitReply, Query};
use haetty_proto::Client;

use crate::gitrepos::{self, Branch, Change, Commit, Repo, Status, Worktree};

pub const REMOTE_WAIT: Duration = Duration::from_secs(8);
pub const STATUS_CAP: usize = 50;
pub const YIELD: Duration = Duration::from_millis(3);
pub const LOST: &str = "connection lost";
pub const NO_ANSWER: &str = "no answer";
pub const FETCH_COMMAND: &str = "git fetch --all --prune";
pub const PULL_COMMAND: &str = "git pull --ff-only";
pub const FILE_DIFF_NOTE: &str = "file diffs: use the working-tree diff";

pub type Reply = Result<GitReply, String>;
pub type AskFn<'a> = dyn Fn(&str, GitOp) -> Reply + Sync + 'a;

static LINKS: Mutex<Vec<(String, u64)>> = Mutex::new(Vec::new());

pub fn publish_links(up: Vec<(String, u64)>) {
    *LINKS.lock().unwrap_or_else(|p| p.into_inner()) = up;
}

pub fn is_current(host: &str, link_gen: u64) -> bool {
    LINKS.lock().unwrap_or_else(|p| p.into_inner()).iter().any(|(h, g)| h == host && *g == link_gen)
}

pub fn stops(e: &str) -> bool {
    e == LOST || e == NO_ANSWER
}

pub fn link_current(event_link_gen: u64, now: Option<u64>) -> bool {
    now == Some(event_link_gen)
}

pub fn read_only_note(host: &str) -> String {
    format!("{}: read only here · t: open a tab there", crate::hosts::short(host))
}

pub fn ask(c: &Client, dir: &str, op: GitOp) -> Reply {
    match c.ask(Query::GetGit { dir: dir.to_string(), op }, REMOTE_WAIT) {
        Ok(Answer::Git { result, .. }) => result,
        Ok(Answer::Refused { why, .. }) => Err(why),
        Ok(_) => Err("unexpected answer".into()),
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(NO_ANSWER.into()),
        Err(_) => Err(LOST.into()),
    }
}

pub fn bulk_ask(c: &Client, dir: &str, op: GitOp) -> Reply {
    let r = ask(c, dir, op);
    std::thread::sleep(YIELD);
    r
}

fn text(r: Reply) -> Result<Vec<u8>, String> {
    match r? {
        GitReply::Text(t) => Ok(t.0),
        _ => Err("unexpected answer".into()),
    }
}

fn files(r: Reply) -> Result<Collected, String> {
    match r? {
        GitReply::Files(c) => Ok(*c),
        _ => Err("unexpected answer".into()),
    }
}

fn dir(top: &Path) -> String {
    top.to_string_lossy().into_owned()
}

pub fn order(found: Vec<Repo>) -> Vec<Repo> {
    let mut unique: Vec<Repo> = vec![];
    for r in found {
        if !unique.iter().any(|u| u.top == r.top) {
            unique.push(r);
        }
    }
    let key = |r: &Repo| (r.name.to_lowercase(), r.top.clone());
    let is_main = |r: &Repo| r.worktree_of.as_ref().is_none_or(|m| !unique.iter().any(|u| &u.top == m));
    let mut mains: Vec<&Repo> = unique.iter().filter(|r| is_main(r)).collect();
    mains.sort_by_key(|r| key(r));
    let mut out = vec![];
    for m in mains {
        let mut wts: Vec<&Repo> = unique.iter().filter(|r| r.worktree_of.as_ref() == Some(&m.top)).collect();
        wts.sort_by_key(|r| key(r));
        out.push(m.clone());
        out.extend(wts.into_iter().cloned());
    }
    out
}

pub fn repos_of(host: &str, r: Reply) -> Result<Vec<Repo>, String> {
    match r? {
        GitReply::Repos(list) => {
            Ok(order(list.iter().map(|x| Repo::remote(host, &x.top, x.worktree_of.as_deref())).collect()))
        }
        _ => Err("unexpected answer".into()),
    }
}

pub fn status_of(r: Reply) -> Result<Status, String> {
    text(r).map(|t| gitrepos::parse_status(&t))
}

pub fn log_of(r: Reply) -> Result<Vec<Commit>, String> {
    match text(r) {
        Ok(t) => Ok(gitrepos::parse_log(&t)),
        Err(e) if e.contains("does not have any commits") => Ok(vec![]),
        Err(e) => Err(e),
    }
}

pub fn changes_of(r: Reply) -> Result<Vec<Change>, String> {
    text(r).map(|t| gitrepos::parse_changes(&t))
}

pub fn branches_of(r: Reply) -> Result<Vec<Branch>, String> {
    text(r).map(|t| gitrepos::parse_branches(&t))
}

pub fn worktrees_of(r: Reply) -> Result<Vec<Worktree>, String> {
    text(r).map(|t| gitrepos::parse_worktrees(&t))
}

pub fn status(c: &Client, top: &Path) -> Result<Status, String> {
    status_of(ask(c, &dir(top), GitOp::Status))
}

pub fn log(c: &Client, top: &Path) -> Result<Vec<Commit>, String> {
    log_of(ask(c, &dir(top), GitOp::Log))
}

pub fn changes(c: &Client, top: &Path) -> Result<Vec<Change>, String> {
    changes_of(ask(c, &dir(top), GitOp::Changes))
}

pub fn branches(c: &Client, top: &Path) -> Result<Vec<Branch>, String> {
    branches_of(ask(c, &dir(top), GitOp::Branches))
}

pub fn worktrees(c: &Client, top: &Path) -> Result<Vec<Worktree>, String> {
    worktrees_of(ask(c, &dir(top), GitOp::Worktrees))
}

pub fn tree_diff(c: &Client, top: &Path) -> Result<Collected, String> {
    files(ask(c, &dir(top), GitOp::Tree))
}

pub fn commit_diff(c: &Client, top: &Path, id: &str, parent: Option<&str>) -> Result<Collected, String> {
    let op = GitOp::Commit { rev: id.to_string(), parent: parent.map(str::to_string) };
    files(ask(c, &dir(top), op))
}

#[derive(Debug)]
pub enum Got {
    Repos(Result<Vec<Repo>, String>),
    Status(PathBuf, Result<Status, String>),
    Done(usize),
}

pub fn status_order(tops: &[PathBuf], first: Option<&Path>, cap: usize) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = vec![];
    if let Some(f) = first.filter(|f| tops.iter().any(|t| t == f)) {
        out.push(f.to_path_buf());
    }
    out.extend(tops.iter().filter(|t| Some(t.as_path()) != first).cloned());
    out.truncate(cap);
    out
}

pub fn read_host(
    ask_one: &AskFn,
    current: &dyn Fn() -> bool,
    host: &str,
    first: Option<&Path>,
    got: &(dyn Fn(Got) + Sync),
) {
    let mut refused = 0;
    if !current() {
        got(Got::Done(refused));
        return;
    }
    let answer = ask_one("", GitOp::Repos);
    let mut stopped = matches!(&answer, Err(e) if stops(e));
    let listed = repos_of(host, answer);
    let tops: Vec<PathBuf> = listed.as_ref().map(|l| l.iter().map(|r| r.top.clone()).collect()).unwrap_or_default();
    if listed.is_err() {
        refused += 1;
    }
    got(Got::Repos(listed));
    for top in status_order(&tops, first, STATUS_CAP) {
        if stopped || !current() {
            break;
        }
        let r = status_of(ask_one(&dir(&top), GitOp::Status));
        stopped = matches!(&r, Err(e) if stops(e));
        if r.is_err() {
            refused += 1;
        }
        got(Got::Status(top, r));
    }
    got(Got::Done(refused));
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::query::RepoRef;
    use haetty_proto::wire::Secret;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    fn text_reply(s: &str) -> Reply {
        Ok(GitReply::Text(Secret(s.as_bytes().to_vec())))
    }

    fn listing(items: &[(&str, Option<&str>)]) -> Reply {
        Ok(GitReply::Repos(
            items.iter().map(|(t, w)| RepoRef { top: t.to_string(), worktree_of: w.map(str::to_string) }).collect(),
        ))
    }

    #[test]
    fn an_event_of_an_older_link_or_of_a_host_without_a_link_is_dropped() {
        assert!(link_current(3, Some(3)));
        assert!(!link_current(3, Some(4)));
        assert!(!link_current(3, None));
    }

    #[test]
    fn the_notes_are_fixed_words_with_the_hosts_short_name() {
        assert_eq!(read_only_note("kim@pauli"), "pauli: read only here · t: open a tab there");
        assert_eq!(FETCH_COMMAND, "git fetch --all --prune");
        assert_eq!(PULL_COMMAND, "git pull --ff-only");
        assert!(!PULL_COMMAND.contains("--rebase") && !FETCH_COMMAND.contains("push"));
    }

    #[test]
    fn a_listing_becomes_rows_with_worktrees_under_their_main_and_a_windows_path_keeps_its_name() {
        let r = repos_of(
            "pauli",
            listing(&[
                ("/srv/zeta", None),
                ("/srv/api-wt/t7", Some("/srv/api")),
                ("/srv/api", None),
                ("/srv/api", None),
                ("C:\\work\\Beta", None),
            ]),
        )
        .unwrap();
        let names: Vec<&str> = r.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["api", "t7", "Beta", "zeta"]);
        assert_eq!(r[1].worktree_of, Some(PathBuf::from("/srv/api")));
        assert!(r.iter().all(|x| x.host.as_deref() == Some("pauli")));
        assert_eq!(r[2].top, PathBuf::from("C:\\work\\Beta"));
    }

    #[test]
    fn replies_parse_like_the_local_calls_and_a_wrong_kind_or_a_refusal_is_an_error() {
        let s = status_of(text_reply("# branch.oid abc\0# branch.head main\0? new.txt\0")).unwrap();
        assert_eq!((s.branch.as_str(), s.untracked), ("main", 1));
        let l = log_of(text_reply("aaaa\u{1f}aa\u{1f}\u{1f}2026-12-23\u{1f}Kim\u{1f}HEAD -> main\u{1f}Parse\u{1e}"))
            .unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].subject, "Parse");
        assert_eq!(log_of(Err("git log: your current branch 'main' does not have any commits yet".into())), Ok(vec![]));
        assert!(log_of(Err("time limit".into())).is_err());
        let b = branches_of(text_reply("*\u{1f}main\u{1f}origin/main\u{1f}ahead 2\n")).unwrap();
        assert_eq!((b[0].current, b[0].ahead), (true, 2));
        let w = worktrees_of(text_reply("worktree /srv/api\nHEAD abcdef1234\nbranch refs/heads/main\n\n")).unwrap();
        assert_eq!(w[0].path, PathBuf::from("/srv/api"));
        let c = changes_of(text_reply("? new.txt\0")).unwrap();
        assert_eq!(c[0].path, "new.txt");
        assert_eq!(status_of(listing(&[])), Err("unexpected answer".into()));
        assert_eq!(status_of(Err("busy".into())), Err("busy".into()));
        assert_eq!(tree_files(Ok(GitReply::Files(Box::default()))).map(|c| c.files.len()), Ok(0));
        assert!(tree_files(text_reply("x")).is_err());
    }

    fn tree_files(r: Reply) -> Result<Collected, String> {
        files(r)
    }

    fn names(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("/r{i}")).collect()
    }

    fn many(n: usize) -> Reply {
        let v = names(n);
        let items: Vec<(&str, Option<&str>)> = v.iter().map(|t| (t.as_str(), None)).collect();
        listing(&items)
    }

    fn collect(fake: &AskFn, current: &dyn Fn() -> bool, first: Option<&Path>) -> Vec<Got> {
        let got = Mutex::new(vec![]);
        read_host(fake, current, "pauli", first, &|g| got.lock().unwrap().push(g));
        got.into_inner().unwrap()
    }

    #[test]
    fn a_host_is_read_listing_first_then_each_status_one_at_a_time_and_refusals_are_counted() {
        let live = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let asks = Mutex::new(vec![]);
        let fake = |d: &str, op: GitOp| -> Reply {
            asks.lock().unwrap().push((d.to_string(), op.clone()));
            match op {
                GitOp::Repos => many(5),
                GitOp::Status => {
                    let now = live.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(5));
                    live.fetch_sub(1, Ordering::SeqCst);
                    if d == "/r2" {
                        Err("busy".into())
                    } else {
                        text_reply("# branch.head main\0")
                    }
                }
                _ => Err("unexpected".into()),
            }
        };
        let got = collect(&fake, &|| true, None);
        assert!(matches!(&got[0], Got::Repos(Ok(r)) if r.len() == 5));
        assert!(matches!(got.last(), Some(Got::Done(1))));
        let statuses: Vec<&Got> = got.iter().filter(|g| matches!(g, Got::Status(..))).collect();
        assert_eq!(statuses.len(), 5);
        let busy = statuses.iter().filter(|g| matches!(g, Got::Status(_, Err(e)) if e == "busy")).count();
        assert_eq!(busy, 1);
        assert_eq!(peak.load(Ordering::SeqCst), 1);
        let a = asks.into_inner().unwrap();
        assert_eq!(a[0], (String::new(), GitOp::Repos));
        assert!(a.iter().all(|(_, op)| matches!(op, GitOp::Repos | GitOp::Status)));
    }

    #[test]
    fn the_selected_repository_is_read_first_and_at_most_the_cap_of_statuses_are_read() {
        let tops: Vec<PathBuf> = names(5).iter().map(PathBuf::from).collect();
        let order = |first: Option<&str>, cap| {
            status_order(&tops, first.map(Path::new), cap).iter().map(|p| p.display().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(order(None, 3), ["/r0", "/r1", "/r2"]);
        assert_eq!(order(Some("/r3"), 3), ["/r3", "/r0", "/r1"]);
        assert_eq!(order(Some("/r4"), 9), ["/r4", "/r0", "/r1", "/r2", "/r3"]);
        assert_eq!(order(Some("/elsewhere"), 2), ["/r0", "/r1"]);
        assert_eq!(STATUS_CAP, 50);
        let asked = Mutex::new(vec![]);
        let fake = |d: &str, op: GitOp| -> Reply {
            match op {
                GitOp::Repos => many(STATUS_CAP + 10),
                _ => {
                    asked.lock().unwrap().push(d.to_string());
                    text_reply("# branch.head main\0")
                }
            }
        };
        let got = collect(&fake, &|| true, Some(Path::new("/r57")));
        let asked = asked.into_inner().unwrap();
        assert_eq!(asked.len(), STATUS_CAP);
        assert_eq!(asked[0], "/r57");
        assert_eq!(asked[1], "/r0");
        assert!(!asked.contains(&"/r58".to_string()));
        assert!(matches!(got.last(), Some(Got::Done(0))));
        assert_eq!(got.iter().filter(|g| matches!(g, Got::Status(..))).count(), STATUS_CAP);
    }

    #[test]
    fn a_read_stops_when_the_link_is_no_longer_current_and_before_asking_at_all() {
        let asks = AtomicUsize::new(0);
        let fake = |_: &str, op: GitOp| -> Reply {
            asks.fetch_add(1, Ordering::SeqCst);
            match op {
                GitOp::Repos => many(10),
                _ => text_reply("# branch.head main\0"),
            }
        };
        let checks = AtomicUsize::new(0);
        let current = || checks.fetch_add(1, Ordering::SeqCst) < 3;
        let got = collect(&fake, &current, None);
        assert_eq!(asks.load(Ordering::SeqCst), 3, "the listing and two statuses");
        assert!(matches!(got.last(), Some(Got::Done(0))));
        assert_eq!(got.iter().filter(|g| matches!(g, Got::Status(..))).count(), 2);
        asks.store(0, Ordering::SeqCst);
        let got = collect(&fake, &|| false, None);
        assert_eq!(asks.load(Ordering::SeqCst), 0);
        assert_eq!(got.len(), 1);
        assert!(matches!(got[0], Got::Done(0)));
    }

    #[test]
    fn a_connection_error_ends_the_read_but_a_refusal_or_busy_does_not() {
        for lost in [LOST, NO_ANSWER] {
            let asks = AtomicUsize::new(0);
            let fake = |d: &str, op: GitOp| -> Reply {
                asks.fetch_add(1, Ordering::SeqCst);
                match op {
                    GitOp::Repos => many(6),
                    _ if d == "/r1" => Err(lost.into()),
                    _ => text_reply("# branch.head main\0"),
                }
            };
            let got = collect(&fake, &|| true, None);
            assert_eq!(asks.load(Ordering::SeqCst), 3, "{lost}: the listing, /r0 and /r1");
            assert!(matches!(got.last(), Some(Got::Done(1))), "{lost}");
            assert!(matches!(&got[2], Got::Status(_, Err(e)) if e == lost));
        }
        let gone = |_: &str, _: GitOp| -> Reply { Err(LOST.into()) };
        let got = collect(&gone, &|| true, None);
        assert_eq!(got.len(), 2, "a lost listing reads nothing more");
        assert!(matches!(&got[0], Got::Repos(Err(e)) if e == LOST));
        assert!(matches!(got[1], Got::Done(1)));
        assert!(stops(LOST) && stops(NO_ANSWER) && !stops("busy") && !stops("needs the control role"));
    }

    #[test]
    fn only_the_published_up_link_of_that_generation_is_current() {
        publish_links(vec![("g5-host-a".into(), 4), ("g5-host-b".into(), 1)]);
        assert!(is_current("g5-host-a", 4));
        assert!(!is_current("g5-host-a", 5));
        assert!(!is_current("g5-host-c", 1));
        publish_links(vec![]);
        assert!(!is_current("g5-host-a", 4));
    }

    #[test]
    fn a_refused_listing_reads_nothing_more_and_counts_one() {
        let fake = |_: &str, _: GitOp| -> Reply { Err("needs the control role".into()) };
        let got = collect(&fake, &|| true, None);
        assert_eq!(got.len(), 2);
        assert!(matches!(&got[0], Got::Repos(Err(e)) if e == "needs the control role"));
        assert!(matches!(&got[1], Got::Done(1)));
    }
}

use std::path::{Path, PathBuf};

use std::sync::Arc;

use haetty_cc::gitview::{self, Limits};
use haetty_proto::query::Collected;
use haetty_proto::Client;

use super::{TabSpec, UserEvent, Win};
use crate::gitconflict;
use crate::githubs::{self, Fail, Kind, Tools};
use crate::gitops;
use crate::gitpatch;
use crate::gitremote::{self, Got};
use crate::gitrepos::{self, Key as RepoKey, Source};
use crate::gitscreen::{
    safe_push_args, Ask, Did, Event, Focus, GitScreen, Go, HostRow, Key, Look, Ran, What, Wrote, FETCH_ARGS,
};
use crate::keymap::Chord;

impl Win {
    fn git_folders(&self) -> Vec<(PathBuf, Source)> {
        let mut out: Vec<(PathBuf, Source)> = vec![];
        for t in &self.tabs {
            if let Some(f) = t.folder() {
                out.push((PathBuf::from(f), Source::Tab));
            }
        }
        for t in &self.tasks {
            for p in [&t.repo, &t.worktree] {
                if !p.is_empty() {
                    out.push((PathBuf::from(p), Source::Task));
                }
            }
        }
        for r in &self.cfg.mcp_task_repos {
            out.push((PathBuf::from(r), Source::Task));
        }
        for r in &self.cfg.git_repos {
            out.push((PathBuf::from(r), Source::Setting));
        }
        out
    }

    fn git_all_folders(&self) -> Vec<(PathBuf, Source)> {
        let mut out = self.git_folders();
        if let Some(v) = self.git_view.as_ref() {
            out.extend(v.extra.iter().map(|p| (p.clone(), Source::Task)));
        }
        out
    }

    fn git_read_missing(&mut self) {
        let Some(v) = self.git_view.as_ref() else { return };
        let tops: Vec<PathBuf> = v
            .repos
            .iter()
            .filter(|r| r.host.is_none() && !v.status.contains_key(&r.key()))
            .map(|r| r.top.clone())
            .collect();
        if tops.is_empty() {
            return;
        }
        self.git_run("missing", move |gen, send| {
            for top in tops {
                let r = gitrepos::status(&top);
                send(Event::Ops(gen, top.clone(), gitops::in_progress(&top)));
                send(Event::Status(gen, (None, top), r));
            }
        });
    }

    pub(super) fn open_git(&mut self) {
        let (repos, not_repos) = gitrepos::repos(&self.git_folders());
        log::info!("git screen: opened, {} repositories, {} listed folder(s) not in one", repos.len(), not_repos.len());
        let look = Look { pref: self.diff_pref(), split_cols: self.cfg.diff_split_cols, syntax: self.cfg.diff_syntax };
        self.git_view = Some(GitScreen::new(repos, not_repos, look));
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.host_view = None;
        self.transfers.view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        let _ = self.git_sync_hosts();
        self.git_read_all();
        self.full = true;
        self.recompose();
    }

    pub(super) fn open_git_at(&mut self, top: &Path, commit: &str) {
        self.open_git();
        let Some(v) = self.git_view.as_mut() else { return };
        let Some(i) = v.repos.iter().position(|r| r.top == top) else { return };
        v.selected = i;
        v.select_commit(commit);
        if let Some(t) = v.needs_log() {
            self.git_ask_log(t);
        }
        self.full = true;
        self.recompose();
    }

    fn git_read_all(&mut self) {
        let up: Vec<String> = self.links.iter().filter(|l| l.up().is_some()).map(|l| l.host.clone()).collect();
        let Some(v) = self.git_view.as_mut() else { return };
        v.gen += 1;
        v.forget_reads(&up);
        let tops: Vec<PathBuf> = v.repos.iter().filter(|r| r.host.is_none()).map(|r| r.top.clone()).collect();
        v.reading = !tops.is_empty();
        let gen = v.gen;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-git".into()).spawn(move || {
            gitrepos::read_each(&tops, gitrepos::status, |top, r| {
                let op = gitops::in_progress(top);
                let _ = proxy.send_event(UserEvent::Git(Event::Ops(gen, top.to_path_buf(), op)));
                let _ = proxy.send_event(UserEvent::Git(Event::Status(gen, (None, top.to_path_buf()), r)));
            });
            let _ = proxy.send_event(UserEvent::Git(Event::Done(gen)));
        });
        if let Some(k) = self.git_view.as_ref().and_then(GitScreen::needs_log).filter(|k| k.0.is_none()) {
            self.git_ask_log(k);
        }
        let open = self.git_view.as_ref().filter(|v| v.focus == Focus::Changes).and_then(|v| v.current());
        if let Some(top) = open.filter(|r| r.host.is_none()).map(|r| r.top.clone()) {
            self.git_run("changes", move |gen, send| {
                send(Event::Changes(gen, (None, top.clone()), gitrepos::changes(&top)));
            });
        }
        for h in &up {
            self.git_read_remote(h);
        }
    }

    fn git_ask_log(&mut self, key: RepoKey) {
        let Some(gen) = self.git_view.as_ref().map(|v| v.gen) else { return };
        match key {
            (Some(host), top) => self.git_remote_key(host, top, Go::Log),
            (None, top) => {
                let proxy = self.proxy.clone();
                let _ = std::thread::Builder::new().name("haetty-git-log".into()).spawn(move || {
                    let r = gitrepos::log(&top);
                    let _ = proxy.send_event(UserEvent::Git(Event::Log(gen, (None, top), r)));
                });
            }
        }
    }

    fn git_link_client(&self, host: &str) -> Option<(Arc<Client>, u64)> {
        let link = self.link_of(host)?;
        Some((link.shared()?, link.gen))
    }

    fn git_remote_run(
        &mut self,
        host: &str,
        name: &str,
        work: impl FnOnce(&Client, u64, &(dyn Fn(Event) + Sync)) + Send + 'static,
    ) -> bool {
        let Some(gen) = self.git_view.as_ref().map(|v| v.gen) else { return false };
        let Some((client, link_gen)) = self.git_link_client(host) else {
            let line = self.link_of(host).and_then(|l| l.line()).unwrap_or_else(|| "not connected".into());
            self.git_note(line);
            return false;
        };
        let (proxy, host) = (self.proxy.clone(), host.to_string());
        let _ = std::thread::Builder::new().name(format!("haetty-git-remote-{name}")).spawn(move || {
            let send = |e: Event| {
                let _ = proxy.send_event(UserEvent::Git(Event::Linked(link_gen, host.clone(), Box::new(e))));
            };
            work(&client, gen, &send);
        });
        true
    }

    fn git_publish_links(&self) {
        gitremote::publish_links(
            self.links.iter().filter(|l| l.up().is_some()).map(|l| (l.host.clone(), l.gen)).collect(),
        );
    }

    fn git_read_remote(&mut self, host: &str) {
        let Some((_, link_gen)) = self.git_link_client(host) else { return };
        self.git_publish_links();
        let first = self
            .git_view
            .as_ref()
            .and_then(|v| v.current())
            .filter(|r| r.host.as_deref() == Some(host))
            .map(|r| r.top.clone());
        if let Some(v) = self.git_view.as_mut() {
            v.set_host_reading(host, true);
        }
        let h = host.to_string();
        let started = self.git_remote_run(host, "read", move |c, gen, send| {
            let ask = |dir: &str, op| gitremote::bulk_ask(c, dir, op);
            let current = || !c.is_lost() && gitremote::is_current(&h, link_gen);
            gitremote::read_host(&ask, &current, &h, first.as_deref(), &|got| match got {
                Got::Repos(r) => send(Event::RemoteRepos(gen, h.clone(), r)),
                Got::Status(top, r) => send(Event::Status(gen, (Some(h.clone()), top), r)),
                Got::Done(n) => send(Event::RemoteDone(gen, h.clone(), n)),
            });
        });
        if !started {
            if let Some(v) = self.git_view.as_mut() {
                v.set_host_reading(host, false);
            }
        }
    }

    pub(super) fn git_sync_hosts(&mut self) -> bool {
        self.git_publish_links();
        let Some(old) = self.git_view.as_ref().map(|v| v.hosts.clone()) else { return false };
        let mut rows: Vec<HostRow> = self
            .links
            .iter()
            .filter(|l| l.up().is_some() || l.was_up)
            .map(|l| HostRow {
                host: l.host.clone(),
                line: l.line(),
                reading: old.iter().any(|h| h.host == l.host && h.reading),
            })
            .collect();
        rows.sort_by(|a, b| a.host.cmp(&b.host));
        if rows == old {
            return false;
        }
        let down = rows.iter().filter(|r| r.line.is_some()).count();
        let was_down = old.iter().filter(|r| r.line.is_some()).count();
        let Some(v) = self.git_view.as_mut() else { return false };
        let repos = v.remote_repos();
        v.set_hosts(rows, repos);
        if down > 0 && down != was_down {
            log::info!("git screen: remote link down, {down} host(s)");
        }
        self.full = true;
        true
    }

    pub(super) fn git_link_up(&mut self, host: &str) {
        if self.git_view.is_none() {
            return;
        }
        let _ = self.git_sync_hosts();
        self.git_read_remote(host);
    }

    fn git_remote_repos(&mut self, gen: u64, host: String, r: Result<Vec<gitrepos::Repo>, String>) {
        let Some(v) = self.git_view.as_mut().filter(|v| v.gen == gen) else { return };
        match r {
            Ok(list) => {
                let mut all: Vec<gitrepos::Repo> =
                    v.remote_repos().into_iter().filter(|r| r.host.as_deref() != Some(host.as_str())).collect();
                all.extend(list);
                let rows = v.hosts.clone();
                v.set_hosts(rows, all);
                log::info!("git screen: remote, {} host(s), {} repositories", v.hosts.len(), v.remote_repos().len());
            }
            Err(e) => v.note = Some(format!("{}: not read: {e}", crate::hosts::short(&host))),
        }
        self.full = true;
        self.recompose();
    }

    fn git_remote_done(&mut self, gen: u64, host: String, refused: usize) {
        let Some(v) = self.git_view.as_mut().filter(|v| v.gen == gen) else { return };
        v.set_host_reading(&host, false);
        log::info!("git screen: remote read, {refused} refused");
        let follow = v.current().filter(|r| r.host.as_deref() == Some(host.as_str())).map(|r| r.top.clone());
        let log_needed = v.needs_log().filter(|k| k.0.as_deref() == Some(host.as_str()));
        let changes = v.focus == Focus::Changes;
        if let Some(k) = log_needed {
            self.git_ask_log(k);
        } else if let (Some(top), true) = (follow, changes) {
            self.git_remote_key(host, top, Go::Changes);
        }
        self.full = true;
        self.recompose();
    }

    fn git_remote_key(&mut self, host: String, top: PathBuf, go: Go) {
        let key: RepoKey = (Some(host.clone()), top.clone());
        let started = match go {
            Go::Log => {
                let need_status = self.git_view.as_ref().is_some_and(|v| !v.status.contains_key(&key));
                self.git_remote_run(&host, "log", move |c, gen, send| {
                    send(Event::Log(gen, key.clone(), gitremote::log(c, &top)));
                    if need_status {
                        send(Event::Status(gen, key, gitremote::status(c, &top)));
                    }
                })
            }
            Go::Changes => self.git_remote_run(&host, "changes", move |c, gen, send| {
                send(Event::Changes(gen, key, gitremote::changes(c, &top)));
            }),
            Go::Branches => self.git_remote_run(&host, "branches", move |c, gen, send| {
                send(Event::Branches(gen, key, gitremote::branches(c, &top)));
            }),
            Go::Worktrees => self.git_remote_run(&host, "worktrees", move |c, gen, send| {
                send(Event::Worktrees(gen, key, gitremote::worktrees(c, &top)));
            }),
            Go::Tree => {
                if let Some(v) = self.git_view.as_mut() {
                    v.waiting_diff = Some("reading the diff…".into());
                }
                self.git_remote_run(&host, "tree", move |c, gen, send| {
                    send(Event::Diff(gen, What::Tree, gitremote::tree_diff(c, &top)));
                })
            }
            Go::Commit(cm) => {
                let name = self.git_view.as_ref().and_then(|v| v.current()).map(|r| r.name.clone()).unwrap_or_default();
                if let Some(v) = self.git_view.as_mut() {
                    v.waiting_diff = Some("reading the diff…".into());
                }
                self.git_remote_run(&host, "commit", move |c, gen, send| {
                    let parent = cm.parents.first().cloned();
                    let r = gitremote::commit_diff(c, &top, &cm.id, parent.as_deref());
                    send(Event::Diff(gen, What::Commit(name, cm), r));
                })
            }
            Go::Fetch => return self.git_remote_tab(&host, &top, Some(gitremote::FETCH_COMMAND), "fetch"),
            Go::Pull => return self.git_remote_tab(&host, &top, Some(gitremote::PULL_COMMAND), "pull"),
            Go::Tab => return self.git_remote_tab(&host, &top, None, "tab"),
        };
        if !started {
            if let Some(v) = self.git_view.as_mut() {
                v.waiting_diff = None;
            }
        }
    }

    fn git_remote_tab(&mut self, host: &str, top: &std::path::Path, command: Option<&str>, word: &str) {
        let opened = self.open_remote_in(host, &top.to_string_lossy(), command);
        if opened.is_ok() {
            log::info!("git screen: remote {word} in a new tab");
        }
        after_remote_tab(&mut self.git_view, opened);
    }

    fn git_run(&mut self, name: &str, work: impl FnOnce(u64, &dyn Fn(Event)) + Send + 'static) {
        let Some(gen) = self.git_view.as_ref().map(|v| v.gen) else { return };
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name(format!("haetty-git-{name}")).spawn(move || {
            let send = |e: Event| {
                let _ = proxy.send_event(UserEvent::Git(e));
            };
            work(gen, &send);
        });
    }

    pub(super) fn git_text(&mut self, text: &str) -> bool {
        let Some(v) = self.git_view.as_mut().filter(|v| v.typing_open()) else { return false };
        v.type_text(text);
        self.full = true;
        self.recompose();
        true
    }

    fn git_ask_diff(&mut self, what: What, read: impl FnOnce() -> Result<Collected, String> + Send + 'static) {
        let Some(v) = self.git_view.as_mut() else { return };
        v.waiting_diff = Some("reading the diff…".into());
        let gen = v.gen;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-git-diff".into()).spawn(move || {
            let r = read();
            let _ = proxy.send_event(UserEvent::Git(Event::Diff(gen, what, r)));
        });
    }

    fn git_note(&mut self, note: String) {
        if let Some(v) = self.git_view.as_mut() {
            v.note = Some(note);
        }
    }

    fn git_tab(&mut self, top: PathBuf, args: Vec<String>, what: &str) {
        if what.starts_with("push") && !safe_push_args(&args) {
            self.git_note("push refused: only a plain push of the current branch is allowed".into());
            return;
        }
        self.git_tool_tab(top, "git", args, what);
    }

    fn git_tool_tab(&mut self, top: PathBuf, program: &str, args: Vec<String>, what: &str) {
        let spec = TabSpec {
            program: program.into(),
            name: Some(format!("{program} {}", args.join(" "))),
            args,
            cwd: Some(top.to_string_lossy().into_owned()),
            custom: true,
            plain: true,
            ..TabSpec::default()
        };
        match self.open_spec(spec) {
            Ok(()) => {
                self.git_view = None;
                log::info!("git screen: {what}; the screen closed");
            }
            Err(e) => self.git_note(format!("no tab: {e}")),
        }
    }

    pub(super) fn git_event(&mut self, ev: Event) {
        let ev = match ev {
            Event::Linked(link_gen, host, inner) => {
                if !gitremote::link_current(link_gen, self.link_of(&host).map(|l| l.gen)) {
                    return;
                }
                *inner
            }
            other => other,
        };
        match ev {
            Event::RemoteRepos(gen, host, r) => return self.git_remote_repos(gen, host, r),
            Event::RemoteDone(gen, host, n) => return self.git_remote_done(gen, host, n),
            _ => {}
        }
        let Some(v) = self.git_view.as_mut() else { return };
        let mut relisted = false;
        match ev {
            Event::Status(gen, top, r) if gen == v.gen => {
                v.status.insert(top, r);
            }
            Event::Done(gen) if gen == v.gen => {
                v.reading = false;
                let failed = v.status.values().filter(|s| s.is_err()).count();
                log::info!("git screen: {} read, {} with changes, {failed} not read", v.read_count(), v.dirty_count());
            }
            Event::Log(gen, top, r) if gen == v.gen => {
                match &r {
                    Ok(c) => log::info!("git screen: log of the selected repository, {} commit(s)", c.len()),
                    Err(_) => log::info!("git screen: log of the selected repository not read"),
                }
                v.set_log(top, r);
            }
            Event::Saved(amend, r) => {
                let word = if amend { "amended" } else { "committed" };
                match &r {
                    Ok(_) => log::info!("git screen: {word}"),
                    Err(_) => log::info!("git screen: commit failed"),
                }
                v.saved(amend, r);
            }
            Event::Changes(gen, top, r) if gen == v.gen => {
                if let Ok(items) = &r {
                    let staged = items.iter().filter(|c| c.staged()).count();
                    let open = items.iter().filter(|c| c.not_staged()).count();
                    log::info!("git screen: changes, {staged} staged, {open} not staged");
                } else {
                    log::info!("git screen: changes not read");
                }
                v.set_changes(&top, r);
            }
            Event::Wrote(gen, what, r) if gen == v.gen => {
                match (&r, what) {
                    (Ok(_), Wrote::Staged) => log::info!("git screen: staged 1 file"),
                    (Ok(_), Wrote::Unstaged) => log::info!("git screen: unstaged 1 file"),
                    (Ok(_), Wrote::StagedAll) => log::info!("git screen: staged all"),
                    (Ok(_), Wrote::UnstagedAll) => log::info!("git screen: unstaged all"),
                    (Err(_), _) => log::info!("git screen: staging failed"),
                }
                if let Err(e) = r {
                    v.note = Some(e);
                }
            }
            Event::Hunk(gen, staged, r) if gen == v.gen => match r {
                Ok(()) => log::info!("git screen: hunk {}", if staged { "unstaged" } else { "staged" }),
                Err(e) => {
                    log::info!("git screen: hunk refused");
                    v.refuse(e);
                }
            },
            Event::FileDiff(gen, target, r, replace) if gen == v.gen => {
                v.open_file_diff(target, r, replace);
            }
            Event::Message(gen, r) if gen == v.gen => v.begin_amend(r),
            Event::Branches(gen, top, r) if gen == v.gen => {
                let ok = r.is_ok();
                if let Some(n) = v.set_branches(&top, r) {
                    if v.focus == Focus::Branches {
                        if ok {
                            log::info!("git screen: branches, {n}");
                        } else {
                            log::info!("git screen: branches not read");
                        }
                    }
                }
            }
            Event::Worktrees(gen, top, r) if gen == v.gen => {
                let ok = r.is_ok();
                if let Some(n) = v.set_worktrees(&top, r) {
                    if v.focus == Focus::Worktrees {
                        if ok {
                            log::info!("git screen: worktrees, {n}");
                        } else {
                            log::info!("git screen: worktrees not read");
                        }
                    }
                }
            }
            Event::Ops(gen, top, op) if gen == v.gen => v.set_op(top, op),
            Event::Unmerged(gen, top, r) if gen == v.gen => v.set_unmerged(&top, r),
            Event::Ran(gen, ..) | Event::Aborted(gen, ..) if gen != v.gen => {
                v.working = None;
            }
            Event::Ran(_, ran, top, outcome) => {
                let line = v.ran(ran, top, outcome);
                log::info!("git screen: {line}");
            }
            Event::Aborted(_, top, r) => {
                let line = v.aborted(top, r);
                log::info!("git screen: {line}");
            }
            Event::Conflict(gen, top, r) if gen == v.gen => v.open_conflict(top, r),
            Event::HubDone(gen, ..) if gen != v.gen => {
                v.working = None;
            }
            Event::HubDone(_, top, r) => {
                let line = v.hub_done(&top, r);
                log::info!("git screen: {line}");
            }
            Event::Hub(gen, top, hubs, at, kind, r) if gen == v.gen => {
                if let Some(line) = v.set_hubs(&top, hubs, at, kind, r) {
                    log::info!("git screen: {line}");
                }
            }
            Event::Repos(gen, repos) if gen == v.gen => {
                v.set_repos(repos);
                relisted = true;
            }
            Event::Did(what, r) => {
                let word = match (what, r.is_ok()) {
                    (Did::Switched, true) => "switched",
                    (Did::Created, true) => "branch created",
                    (Did::Renamed, true) => "branch renamed",
                    (Did::Deleted, true) => "branch deleted",
                    (Did::Added, true) => "worktree added",
                    (Did::Removed, true) => "worktree removed",
                    (w, false) if w.worktree() => "worktree refused",
                    _ => "branch refused",
                };
                log::info!("git screen: {word}");
                v.did(r);
            }
            Event::Diff(gen, what, r) if gen == v.gen => {
                match &r {
                    Ok(c) => log::info!("git screen: diff, {} file(s) of {} changed", c.files.len(), c.changed),
                    Err(_) => log::info!("git screen: diff not read"),
                }
                v.set_diff(what, r);
            }
            _ => return,
        }
        if relisted {
            self.git_read_missing();
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn git_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let cols = (self.grid.cols as usize).saturating_sub((self.panel_cols() + self.strip_cols()) as usize);
        let Some(v) = self.git_view.as_mut() else { return false };
        if v.typing_open() && !matches!(chord.key.as_str(), "enter" | "escape" | "backspace") {
            if let Some(t) = text {
                v.type_text(t);
            }
            self.full = true;
            self.recompose();
            return true;
        }
        v.note = None;
        match v.key(&chord.key, chord.shift, cols, area) {
            Key::Stay => {
                if self.git_view.as_ref().is_some_and(|v| matches!(v.confirm, Some(Ask::Checkout(..)))) {
                    log::info!("git screen: hub, checkout asked");
                }
            }
            Key::Close => {
                self.git_view = None;
                log::info!("git screen: closed");
            }
            Key::Refresh => self.git_read_all(),
            Key::Log(top) => self.git_ask_log((None, top)),
            Key::Remote(host, top, go) => self.git_remote_key(host, top, go),
            Key::Tree(top) => {
                let dir = top.to_string_lossy().into_owned();
                self.git_ask_diff(What::Tree, move || gitview::tree(&dir, &Limits::default()));
            }
            Key::Commit(top, c) => {
                let name = self.git_view.as_ref().and_then(|v| v.current()).map(|r| r.name.clone()).unwrap_or_default();
                let dir = top.to_string_lossy().into_owned();
                let (id, parent) = (c.id.clone(), c.parents.first().cloned());
                self.git_ask_diff(What::Commit(name, c), move || {
                    gitview::commit(&dir, &id, parent.as_deref(), &Limits::default())
                });
            }
            Key::Changes(top) => self.git_run("changes", move |gen, send| {
                send(Event::Changes(gen, (None, top.clone()), gitrepos::changes(&top)));
            }),
            Key::Stage(top, path) => self.git_run("stage", move |gen, send| {
                send(Event::Wrote(gen, Wrote::Staged, gitrepos::stage_file(&top, &path)));
                git_reload(&top, gen, send);
            }),
            Key::Unstage(top, path) => self.git_run("unstage", move |gen, send| {
                send(Event::Wrote(gen, Wrote::Unstaged, gitrepos::unstage_file(&top, &path)));
                git_reload(&top, gen, send);
            }),
            Key::StageAll(top) => self.git_run("stage-all", move |gen, send| {
                send(Event::Wrote(gen, Wrote::StagedAll, gitrepos::stage_all(&top)));
                git_reload(&top, gen, send);
            }),
            Key::UnstageAll(top) => self.git_run("unstage-all", move |gen, send| {
                send(Event::Wrote(gen, Wrote::UnstagedAll, gitrepos::unstage_all(&top)));
                git_reload(&top, gen, send);
            }),
            Key::FileDiff(t) => {
                if let Some(v) = self.git_view.as_mut() {
                    v.waiting_diff = Some("reading the diff…".into());
                }
                self.git_run("file-diff", move |gen, send| {
                    let c = gitpatch::collected(&t.top, &t.path, t.staged);
                    send(Event::FileDiff(gen, t, c, false));
                });
            }
            Key::Hunk(t, k) => self.git_run("hunk", move |gen, send| {
                let r = gitpatch::apply_hunk(&t.top, &t.path, t.staged, k);
                let ok = r.is_ok();
                send(Event::Hunk(gen, t.staged, r));
                if ok {
                    let c = gitpatch::collected(&t.top, &t.path, t.staged);
                    let top = t.top.clone();
                    send(Event::FileDiff(gen, t, c, true));
                    git_reload(&top, gen, send);
                }
            }),
            Key::HeadMessage(top) => self.git_run("message", move |gen, send| {
                send(Event::Message(gen, gitrepos::head_message(&top)));
            }),
            Key::Save(top, message) => self.git_run("commit", move |gen, send| {
                send(Event::Saved(false, gitrepos::commit(&top, &message)));
                git_reload(&top, gen, send);
            }),
            Key::Amend(top, subject, unchanged) => self.git_run("amend", move |gen, send| {
                send(Event::Saved(true, gitrepos::amend(&top, &subject, unchanged)));
                git_reload(&top, gen, send);
            }),
            Key::Branches(top) => self.git_run("branches", move |gen, send| {
                send(Event::Branches(gen, (None, top.clone()), gitrepos::branches(&top)));
            }),
            Key::Switch(top, name) => self.git_run("switch", move |gen, send| {
                send(Event::Did(Did::Switched, gitrepos::switch_branch(&top, &name)));
                git_reload(&top, gen, send);
            }),
            Key::NewBranch(top, name) => self.git_run("branch-new", move |gen, send| {
                send(Event::Did(Did::Created, gitrepos::create_branch(&top, &name)));
                git_reload(&top, gen, send);
            }),
            Key::RenameBranch(top, old, new) => self.git_run("branch-rename", move |gen, send| {
                send(Event::Did(Did::Renamed, gitrepos::rename_branch(&top, &old, &new)));
                git_reload(&top, gen, send);
            }),
            Key::DeleteBranch(top, name) => self.git_run("branch-delete", move |gen, send| {
                send(Event::Did(Did::Deleted, gitrepos::delete_branch(&top, &name)));
                git_reload(&top, gen, send);
            }),
            Key::Worktrees(top) => self.git_run("worktrees", move |gen, send| {
                send(Event::Worktrees(gen, (None, top.clone()), gitrepos::worktrees(&top)));
            }),
            Key::AddWorktree(top, name, path) => {
                let folders = self.git_all_folders();
                self.git_run("worktree-add", move |gen, send| {
                    send(Event::Did(Did::Added, gitrepos::add_worktree(&top, &name, &path)));
                    git_relist(&folders, gen, send);
                    git_reload(&top, gen, send);
                });
            }
            Key::RemoveWorktree(top, path) => {
                let folders = self.git_all_folders();
                self.git_run("worktree-remove", move |gen, send| {
                    send(Event::Did(Did::Removed, gitrepos::remove_worktree(&top, &path)));
                    git_relist(&folders, gen, send);
                    git_reload(&top, gen, send);
                });
            }
            Key::Adopted(path) => self.git_run("adopt", move |gen, send| {
                send(Event::Status(gen, (None, path.clone()), gitrepos::status(&path)));
                send(Event::Log(gen, (None, path.clone()), gitrepos::log(&path)));
            }),
            Key::Fetch(top) => {
                let spec = TabSpec {
                    program: "git".into(),
                    args: FETCH_ARGS.iter().map(|a| a.to_string()).collect(),
                    cwd: Some(top.to_string_lossy().into_owned()),
                    name: Some(format!("git {}", FETCH_ARGS.join(" "))),
                    custom: true,
                    plain: true,
                    ..TabSpec::default()
                };
                match self.open_spec(spec) {
                    Ok(()) => {
                        self.git_view = None;
                        log::info!("git screen: fetch in a new tab in the selected repository; the screen closed");
                    }
                    Err(e) => {
                        if let Some(v) = self.git_view.as_mut() {
                            v.note = Some(format!("no fetch tab: {e}"));
                        }
                    }
                }
            }
            Key::Pull(top) => match gitops::pull_args(&top) {
                Ok(args) => self.git_tab(top, args, "pull in a new tab"),
                Err(e) => self.git_note(e),
            },
            Key::Push(top) => match gitops::push_plan(&top) {
                Ok(gitops::PushPlan::Tracked { args }) => self.git_tab(top, args, "push in a new tab"),
                Ok(gitops::PushPlan::NeedsUpstream { remote, branch, args }) => {
                    if let Some(v) = self.git_view.as_mut() {
                        v.ask_push(remote, branch, args);
                    }
                    log::info!("git screen: push asked for an upstream");
                }
                Err(e) => self.git_note(e),
            },
            Key::PushTab(top, args) => self.git_tab(top, args, "push in a new tab"),
            Key::Merge(top, name) => self.git_run("merge", move |gen, send| {
                send(Event::Ran(gen, Ran::Merge, top.clone(), gitops::merge(&top, &name)));
                git_reload(&top, gen, send);
            }),
            Key::Rebase(top, name) => self.git_run("rebase", move |gen, send| {
                send(Event::Ran(gen, Ran::Rebase, top.clone(), gitops::rebase(&top, &name)));
                git_reload(&top, gen, send);
            }),
            Key::Abort(top, op) => self.git_run("abort", move |gen, send| {
                send(Event::Aborted(gen, top.clone(), gitops::abort(&top, op)));
                git_reload(&top, gen, send);
            }),
            Key::Continue(top, op) => self.git_run("continue", move |gen, send| {
                send(Event::Ran(gen, Ran::Continue, top.clone(), gitops::continue_op(&top, op)));
                git_reload(&top, gen, send);
            }),
            Key::Conflicts(top) => self.git_run("conflicts", move |gen, send| {
                send(Event::Ops(gen, top.clone(), gitops::in_progress(&top)));
                send(Event::Unmerged(gen, top.clone(), gitops::unmerged(&top)));
            }),
            Key::ReadConflict(top, path) => self.git_run("conflict-read", move |gen, send| {
                let r = gitconflict::read(&top, &path);
                send(Event::Conflict(gen, top, r));
            }),
            Key::Chose(_) => {
                let r = self.git_view.as_mut().map(GitScreen::conflict_write);
                match r {
                    Some(Ok(())) => log::info!("git screen: conflict chosen"),
                    _ => log::info!("git screen: conflict refused"),
                }
            }
            Key::Resolve(top) => {
                let r = self.git_view.as_mut().map(GitScreen::conflict_resolve);
                match r {
                    Some(Ok(())) => {
                        log::info!("git screen: conflict resolved");
                        self.git_run("resolved", move |gen, send| {
                            send(Event::Ops(gen, top.clone(), gitops::in_progress(&top)));
                            send(Event::Unmerged(gen, top.clone(), gitops::unmerged(&top)));
                            git_reload(&top, gen, send);
                        });
                    }
                    _ => log::info!("git screen: conflict refused"),
                }
            }
            Key::Edit(top, path) => match editor_spec(&top, &path) {
                Ok(spec) => match self.open_spec(spec) {
                    Ok(()) => {
                        if let Some(v) = self.git_view.as_mut() {
                            v.open = None;
                        }
                        log::info!("git screen: editor in a new tab");
                    }
                    Err(e) => self.git_note(format!("no editor tab: {e}")),
                },
                Err(e) => self.git_note(e),
            },
            Key::Hubs(top) => {
                let github = self.cfg.git_github_hosts.clone();
                let gitlab = self.cfg.git_gitlab_hosts.clone();
                self.git_run("hub", move |gen, send| {
                    let tools = Tools::default();
                    let (hubs, r) = match githubs::remotes(&top) {
                        Ok(urls) => {
                            let hubs = githubs::detect(&urls, &github, &gitlab);
                            let r = match hubs.first() {
                                Some(h) => githubs::list(&tools, &top, h, Kind::Pulls),
                                None => Ok(vec![]),
                            };
                            (hubs, r)
                        }
                        Err(e) => (vec![], Err(Fail::Refused(e))),
                    };
                    send(Event::Hub(gen, top, hubs, 0, Kind::Pulls, r));
                });
            }
            Key::HubRead(top, hub, kind) => {
                let (hubs, at) =
                    self.git_view.as_ref().and_then(|v| v.hub.as_ref()).map_or((vec![], 0), |h| (h.hubs.clone(), h.at));
                self.git_run("hub-read", move |gen, send| {
                    let r = githubs::list(&Tools::default(), &top, &hub, kind);
                    send(Event::Hub(gen, top, hubs, at, kind, r));
                });
            }
            Key::HubOpen(url) => {
                let r = crate::links::open(&url).map_err(|e| e.to_string());
                if let Some(line) = self.git_view.as_mut().map(|v| v.hub_note(r)) {
                    log::info!("git screen: {line}");
                }
            }
            Key::HubCheckout(top, hub, number) => self.git_run("hub-checkout", move |gen, send| {
                let r = githubs::checkout(&Tools::default(), &top, &hub, number);
                send(Event::HubDone(gen, top.clone(), r));
                git_reload(&top, gen, send);
            }),
            Key::HubLog(line) => log::info!("git screen: {line}"),
            Key::HubNew(top, tool) => {
                let what = match tool {
                    githubs::Tool::Gh => "pull request in a new tab",
                    githubs::Tool::Glab => "merge request in a new tab",
                };
                self.git_tool_tab(top, tool.program(), githubs::create_args(tool), what);
            }
            Key::Tab(top) => {
                let dir = top.to_string_lossy().into_owned();
                match self.open_tab(Some(dir)) {
                    Ok(()) => {
                        self.git_view = None;
                        log::info!("git screen: a new tab in the selected repository; the screen closed");
                    }
                    Err(e) => {
                        if let Some(v) = self.git_view.as_mut() {
                            v.note = Some(format!("no tab: {e}"));
                        }
                    }
                }
            }
        }
        self.full = true;
        self.recompose();
        true
    }
}

fn after_remote_tab(view: &mut Option<GitScreen>, opened: Result<(), String>) {
    match (opened, view.as_mut()) {
        (Ok(()), _) => *view = None,
        (Err(e), Some(v)) => v.note = Some(e),
        (Err(_), None) => {}
    }
}

fn git_reload(top: &Path, gen: u64, send: &dyn Fn(Event)) {
    let op = gitops::in_progress(top);
    send(Event::Ops(gen, top.to_path_buf(), op));
    if op.is_some() {
        send(Event::Unmerged(gen, top.to_path_buf(), gitops::unmerged(top)));
    }
    send(Event::Changes(gen, (None, top.to_path_buf()), gitrepos::changes(top)));
    send(Event::Status(gen, (None, top.to_path_buf()), gitrepos::status(top)));
    send(Event::Log(gen, (None, top.to_path_buf()), gitrepos::log(top)));
    send(Event::Branches(gen, (None, top.to_path_buf()), gitrepos::branches(top)));
    send(Event::Worktrees(gen, (None, top.to_path_buf()), gitrepos::worktrees(top)));
}

fn git_relist(folders: &[(PathBuf, Source)], gen: u64, send: &dyn Fn(Event)) {
    let (repos, _) = gitrepos::repos(folders);
    send(Event::Repos(gen, repos));
}

fn editor_spec(top: &Path, path: &str) -> Result<TabSpec, String> {
    let real = gitconflict::contained(top, path)?;
    let command = if cfg!(windows) {
        "notepad".to_string()
    } else {
        ["VISUAL", "EDITOR"]
            .iter()
            .filter_map(|k| std::env::var(k).ok())
            .find(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "vi".into())
    };
    let mut words = command.split_whitespace().map(str::to_string);
    let program = words.next().ok_or("no editor")?;
    let mut args: Vec<String> = words.collect();
    args.push(real.to_string_lossy().into_owned());
    Ok(TabSpec {
        name: Some(format!("{program} {path}")),
        program,
        args,
        cwd: Some(top.to_string_lossy().into_owned()),
        custom: true,
        plain: true,
        ..TabSpec::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_tab_that_did_not_start_keeps_the_screen_with_the_reason_on_its_note_line() {
        let look = Look { pref: crate::diffview::DiffLayoutPref::Auto, split_cols: 120, syntax: false };
        let mut view = Some(GitScreen::new(vec![], vec![], look));
        let why = "pauli: cannot start \"/bin/sh\": /bin/sh not found";
        after_remote_tab(&mut view, Err(why.into()));
        assert_eq!(view.as_ref().and_then(|v| v.note.as_deref()), Some(why));
        after_remote_tab(&mut view, Ok(()));
        assert!(view.is_none(), "a started tab closes the screen");
        after_remote_tab(&mut view, Err(why.into()));
        assert!(view.is_none());
    }

    #[test]
    fn the_editor_tab_runs_the_editor_on_the_resolved_file_inside_the_repository() {
        let top = haetty_testkit::run_dir("g3u-editor-spec");
        std::fs::create_dir_all(top.join("src")).unwrap();
        std::fs::write(top.join("src/config.rs"), "x\n").unwrap();
        let spec = editor_spec(&top, "src/config.rs").unwrap();
        assert!(!spec.program.is_empty());
        let file = top.canonicalize().unwrap().join("src/config.rs").to_string_lossy().into_owned();
        assert_eq!(spec.args.last(), Some(&file));
        assert_eq!(spec.cwd.as_deref(), Some(top.to_string_lossy().as_ref()));
        assert!(spec.plain && spec.custom);
        assert!(editor_spec(&top, "../x").is_err());
        assert!(editor_spec(&top, "/etc/passwd").is_err());
        assert!(editor_spec(&top, "a/../../x").is_err());
        assert!(editor_spec(&top, "missing.rs").is_err());
        assert!(editor_spec(&top, ".env").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_that_leads_out_of_the_repository_is_refused() {
        let base = haetty_testkit::run_dir("g3u-editor-link");
        let top = base.join("repo");
        std::fs::create_dir_all(&top).unwrap();
        std::fs::write(base.join("outside.txt"), "x\n").unwrap();
        std::os::unix::fs::symlink(base.join("outside.txt"), top.join("link.txt")).unwrap();
        assert!(editor_spec(&top, "link.txt").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_that_leads_out_of_the_repository_is_refused() {
        let base = haetty_testkit::run_dir("g3u-editor-junction");
        let (top, outside) = (base.join("repo"), base.join("outside"));
        std::fs::create_dir_all(top.join("inside")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("a.txt"), "x\n").unwrap();
        std::fs::write(top.join("inside").join("a.txt"), "x\n").unwrap();
        haetty_update::layout::junction::create(&outside, &top.join("link")).unwrap();
        assert_eq!(std::fs::read_to_string(top.join("link").join("a.txt")).unwrap(), "x\n", "the junction works");
        assert!(editor_spec(&top, "inside/a.txt").is_ok());
        assert_eq!(editor_spec(&top, "link/a.txt").err().as_deref(), Some("the path leaves the repository"));
        haetty_testkit::remove_dir_all(&base);
    }
}

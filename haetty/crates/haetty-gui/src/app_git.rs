use std::path::{Path, PathBuf};

use haetty_cc::gitview::{self, Limits};
use haetty_proto::query::Collected;

use super::{TabSpec, UserEvent, Win};
use crate::gitpatch;
use crate::gitrepos::{self, Source};
use crate::gitscreen::{Event, Focus, GitScreen, Key, Look, What, Wrote, FETCH_ARGS};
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

    pub(super) fn open_git(&mut self) {
        let (repos, not_repos) = gitrepos::repos(&self.git_folders());
        log::info!("git screen: opened, {} repositories, {} listed folder(s) not in one", repos.len(), not_repos.len());
        let look = Look { pref: self.diff_pref(), split_cols: self.cfg.diff_split_cols, syntax: self.cfg.diff_syntax };
        self.git_view = Some(GitScreen::new(repos, not_repos, look));
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.host_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        self.git_read_all();
        self.full = true;
        self.recompose();
    }

    fn git_read_all(&mut self) {
        let Some(v) = self.git_view.as_mut() else { return };
        v.gen += 1;
        v.status.clear();
        v.clear_logs();
        v.reading = !v.repos.is_empty();
        let gen = v.gen;
        let tops: Vec<PathBuf> = v.repos.iter().map(|r| r.top.clone()).collect();
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-git".into()).spawn(move || {
            gitrepos::read_each(&tops, gitrepos::status, |top, r| {
                let _ = proxy.send_event(UserEvent::Git(Event::Status(gen, top.to_path_buf(), r)));
            });
            let _ = proxy.send_event(UserEvent::Git(Event::Done(gen)));
        });
        if let Some(top) = self.git_view.as_ref().and_then(GitScreen::needs_log) {
            self.git_ask_log(top);
        }
        let open = self.git_view.as_ref().filter(|v| v.focus == Focus::Changes).and_then(|v| v.current());
        if let Some(top) = open.map(|r| r.top.clone()) {
            self.git_run("changes", move |gen, send| {
                send(Event::Changes(gen, top.clone(), gitrepos::changes(&top)));
            });
        }
    }

    fn git_ask_log(&mut self, top: PathBuf) {
        let Some(gen) = self.git_view.as_ref().map(|v| v.gen) else { return };
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-git-log".into()).spawn(move || {
            let r = gitrepos::log(&top);
            let _ = proxy.send_event(UserEvent::Git(Event::Log(gen, top, r)));
        });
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

    pub(super) fn git_event(&mut self, ev: Event) {
        let Some(v) = self.git_view.as_mut() else { return };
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
            Event::Diff(gen, what, r) if gen == v.gen => {
                match &r {
                    Ok(c) => log::info!("git screen: diff, {} file(s) of {} changed", c.files.len(), c.changed),
                    Err(_) => log::info!("git screen: diff not read"),
                }
                v.set_diff(what, r);
            }
            _ => return,
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn git_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let cols = (self.grid.cols as usize).saturating_sub(self.panel_cols() as usize);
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
            Key::Stay => {}
            Key::Close => {
                self.git_view = None;
                log::info!("git screen: closed");
            }
            Key::Refresh => self.git_read_all(),
            Key::Log(top) => self.git_ask_log(top),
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
                send(Event::Changes(gen, top.clone(), gitrepos::changes(&top)));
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

fn git_reload(top: &Path, gen: u64, send: &dyn Fn(Event)) {
    send(Event::Changes(gen, top.to_path_buf(), gitrepos::changes(top)));
    send(Event::Status(gen, top.to_path_buf(), gitrepos::status(top)));
    send(Event::Log(gen, top.to_path_buf(), gitrepos::log(top)));
}

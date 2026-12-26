use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::{TabSpec, UserEvent, Win};
use crate::config::RemoteShell;
use crate::keymap::Chord;
use crate::transfer::{self, Dir, Names, Next, Plan, Tool};
use crate::transferrun::{self, End, Event, Job};
use crate::transferstore::{self, Recent};
use crate::transferview::{Key, Row, State, TransferView, SHOWN_AFTER};

const GATHER: Duration = Duration::from_millis(300);

struct Pending {
    plan: Plan,
    shell: RemoteShell,
    next: Next,
    check_failed: bool,
}

#[derive(Default)]
pub(super) struct Transfers {
    pub(super) view: Option<TransferView>,
    rows: Vec<Row>,
    plans: HashMap<u64, Pending>,
    jobs: HashMap<u64, Job>,
    asking: Vec<u64>,
    next: u64,
    recent: Option<Recent>,
    dropped: Vec<PathBuf>,
    drop_gen: u64,
}

impl Transfers {
    fn row(&mut self, id: u64) -> Option<&mut Row> {
        self.rows.iter_mut().find(|r| r.id == id)
    }

    fn recent(&mut self) -> &mut Recent {
        self.recent.get_or_insert_with(|| transferstore::load_at(&transferstore::file()))
    }
}

impl Win {
    fn transfer_hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self.cfg.ssh_hosts.keys().cloned().collect();
        for t in &self.tabs {
            if let Some(h) = t.host_label() {
                if !hosts.iter().any(|x| x.eq_ignore_ascii_case(&h)) {
                    hosts.push(h);
                }
            }
        }
        hosts
    }

    fn transfer_tool_word(&self, host: &str) -> String {
        let shell = self.cfg.ssh_host(host).shell;
        match transfer::known_before_check(self.cfg.transfer_tool, crate::hosts::on_path("rsync"), shell) {
            Some(t) => t.name().into(),
            None => "rsync or scp".into(),
        }
    }

    fn transfer_close_others(&mut self) {
        self.host_view = None;
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
    }

    fn transfer_fill(&mut self, v: &mut TransferView) {
        let recent = self.transfers.recent().clone();
        v.recent_local = recent.local.clone();
        v.recent_remote = v.host.as_deref().map(|h| recent.remote_of(h).to_vec()).unwrap_or_default();
        v.tool = v.host.as_deref().map(|h| self.transfer_tool_word(h)).unwrap_or_default();
        v.set_rows(self.transfers.rows.clone());
        v.question = self.transfer_question();
    }

    fn transfer_question(&self) -> Option<String> {
        let id = *self.transfers.asking.first()?;
        let p = self.transfers.plans.get(&id)?;
        transfer::question(&p.next, &transfer::place(&p.plan))
    }

    pub(super) fn transfer_open(&mut self, host: Option<&str>, send: bool, from: Vec<PathBuf>) {
        let dir = if send { Dir::Send } else { Dir::Get };
        let mut v = TransferView::new(dir, host.map(String::from), self.transfer_hosts());
        let paths: Vec<String> = from.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        v.from = transfer::join_words(&paths);
        if !paths.is_empty() {
            v.field = crate::transferview::Field::To;
        }
        self.transfer_fill(&mut v);
        self.transfer_close_others();
        self.transfers.view = Some(v);
        log::info!("transfers: the {} form opened", dir.verb());
        self.full = true;
        self.recompose();
    }

    pub(super) fn transfer_list(&mut self) {
        let mut v = TransferView::list_only(vec![]);
        self.transfer_fill(&mut v);
        self.transfer_close_others();
        self.transfers.view = Some(v);
        self.full = true;
        self.recompose();
    }

    pub(super) fn transfer_word(&self, host: &str) -> Option<String> {
        crate::transferview::word_for(&self.transfers.rows, host, Instant::now())
    }

    fn transfer_refresh(&mut self) {
        let rows = self.transfers.rows.clone();
        let q = self.transfer_question();
        if let Some(v) = self.transfers.view.as_mut() {
            v.set_rows(rows);
            v.question = q;
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn transfer_text(&mut self, text: &str) -> bool {
        let Some(v) = self.transfers.view.as_mut().filter(|v| v.typing()) else { return false };
        v.type_text(text);
        self.full = true;
        self.recompose();
        true
    }

    pub(super) fn transfer_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.transfers.view.as_mut() else { return false };
        v.note = None;
        let key = if chord.ctrl || chord.alt || chord.sup { "" } else { chord.key.as_str() };
        let text = text.filter(|_| !chord.ctrl && !chord.alt && !chord.sup);
        match v.key(key, text, area) {
            Key::Stay => {}
            Key::Close => self.transfers.view = None,
            Key::Host(h) => {
                let tool = self.transfer_tool_word(&h);
                let remote = self.transfers.recent().remote_of(&h).to_vec();
                if let Some(v) = self.transfers.view.as_mut() {
                    v.host = Some(h);
                    v.tool = tool;
                    v.recent_remote = remote;
                    v.field = if v.from.is_empty() {
                        crate::transferview::Field::From
                    } else {
                        crate::transferview::Field::To
                    };
                }
            }
            Key::Start => self.transfer_start(),
            Key::Answer(yes) => self.transfer_answer(yes),
            Key::Back => {
                if let Some(id) = self.transfers.asking.first().copied() {
                    self.transfers.asking.retain(|a| *a != id);
                    self.transfers.plans.remove(&id);
                    self.transfers.rows.retain(|r| r.id != id);
                }
            }
            Key::Cancel(id) => self.transfer_cancel(id),
            Key::Try(id) => self.transfer_try(id),
        }
        self.transfer_refresh();
        true
    }

    fn transfer_note(&mut self, text: String) {
        if let Some(v) = self.transfers.view.as_mut() {
            v.note = Some(text);
        }
    }

    fn transfer_start(&mut self) {
        let Some(v) = self.transfers.view.as_ref() else { return };
        let Some(host) = v.host.clone() else { return };
        let (dir, from_text, to) = (v.dir, v.from.clone(), v.to.trim().to_string());
        let words = match transfer::words(&from_text) {
            Ok(w) if !w.is_empty() => w,
            Ok(_) => return self.transfer_note("from: type a path".into()),
            Err(e) => return self.transfer_note(format!("from: {e}")),
        };
        if dir == Dir::Get && to.is_empty() {
            return self.transfer_note("to: type a folder of this machine".into());
        }
        let home = transfer::home();
        let local = |p: &str| transfer::local(p, home.as_deref()).to_string_lossy().into_owned();
        let (from, dest) = match dir {
            Dir::Send => (words.iter().map(|w| local(w)).collect::<Vec<_>>(), to.clone()),
            Dir::Get => (words.clone(), local(&to)),
        };
        if dir == Dir::Send {
            let missing = transfer::missing_local(&from);
            if !missing.is_empty() {
                return self.transfer_note(format!("not here: {}", missing.join(", ")));
            }
        }
        let shell = self.cfg.ssh_host(&host).shell;
        let names: Vec<String> = from.iter().map(|f| transfer::name_of(f)).collect();
        let base = match dir {
            Dir::Send => Some(dest.clone()),
            Dir::Get => None,
        };
        let paths = if dir == Dir::Send { names } else { from.clone() };
        if let Err(e) = transfer::check_command(shell, base.as_deref(), &paths) {
            return self.transfer_note(e);
        }
        let id = self.transfers.next;
        self.transfers.next += 1;
        let tool = transfer::known_before_check(self.cfg.transfer_tool, crate::hosts::on_path("rsync"), shell);
        let plan =
            Plan { dir, host: host.clone(), from, to: dest, tool: tool.unwrap_or(Tool::Scp), names: Names::Replace };
        self.transfers.rows.push(Row::new(id, dir, &host, &from_text, &to));
        self.transfers.plans.insert(id, Pending { plan, shell, next: Next::Start, check_failed: false });
        let recent = self.transfers.recent();
        let (locals, remotes): (Vec<String>, Vec<String>) = match dir {
            Dir::Send => (words.iter().filter_map(|w| transfer::parent_text(w)).collect(), vec![to.clone()]),
            Dir::Get => (vec![to.clone()], words.iter().filter_map(|w| transfer::parent_text(w)).collect()),
        };
        for l in locals.iter().rev() {
            recent.remember_local(l);
        }
        for r in remotes.iter().rev() {
            recent.remember_remote(&host, r);
        }
        let snapshot = recent.clone();
        if let Err(e) = transferstore::save_at(&transferstore::file(), &snapshot) {
            log::warn!("transfers: the recent folders were not saved: {e}");
        }
        if let Some(v) = self.transfers.view.as_mut() {
            v.from.clear();
            v.field = crate::transferview::Field::From;
            v.recent_local = snapshot.local.clone();
            v.recent_remote = snapshot.remote_of(&host).to_vec();
        }
        log::info!("transfers: {} {}: the check started", dir.verb(), crate::hosts::short(&host));
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("haetty-transfer-check".into()).spawn(move || {
            let r = transferrun::check(&host, shell, base.as_deref(), &paths);
            let _ = proxy.send_event(UserEvent::Transfer(Event::Checked(id, r)));
        });
        if let Err(e) = spawned {
            self.transfer_ended(id, End::Failed(e.to_string()));
        }
    }

    fn transfer_answer(&mut self, yes: bool) {
        let Some(id) = self.transfers.asking.first().copied() else { return };
        let Some(p) = self.transfers.plans.get(&id) else { return };
        match (&p.next, yes) {
            (Next::Create, true) => {
                self.transfers.asking.remove(0);
                let (host, shell, dir, dest) = (p.plan.host.clone(), p.shell, p.plan.dir, p.plan.to.clone());
                if let Some(r) = self.transfers.row(id) {
                    r.state = State::Creating;
                }
                let proxy = self.proxy.clone();
                let spawned = std::thread::Builder::new().name("haetty-transfer-mkdir".into()).spawn(move || {
                    let r = match dir {
                        Dir::Send => transferrun::create(&host, shell, &dest),
                        Dir::Get => std::fs::create_dir_all(&dest).map_err(|e| format!("{dest}: {e}")),
                    };
                    let _ = proxy.send_event(UserEvent::Transfer(Event::Created(id, r)));
                });
                if let Err(e) = spawned {
                    self.transfer_ended(id, End::Failed(e.to_string()));
                }
            }
            (Next::Replace { have, .. }, _) => {
                let names = if yes { Names::Replace } else { Names::Keep(have.clone()) };
                self.transfers.asking.remove(0);
                self.transfer_queue(id, names);
            }
            _ => {}
        }
    }

    fn transfer_queue(&mut self, id: u64, names: Names) {
        let Some(p) = self.transfers.plans.get_mut(&id) else { return };
        p.plan.names = names;
        let plan = p.plan.clone();
        let sources = transfer::sources(&plan);
        let total = match plan.dir {
            Dir::Send => Some(sources.iter().map(|f| transfer::local_size(std::path::Path::new(f))).sum()),
            Dir::Get => None,
        };
        let empty = sources.is_empty();
        if let Some(r) = self.transfers.row(id) {
            r.tool = Some(plan.tool);
            r.total = total.filter(|_| matches!(plan.names, Names::Replace) || plan.tool == Tool::Scp);
            if empty {
                r.state = State::Done;
                r.total = Some(0);
                r.ended = Some(Instant::now());
            } else {
                r.state = State::Waiting;
            }
        }
        self.transfer_pump();
    }

    fn transfer_pump(&mut self) {
        let parallel = usize::from(self.cfg.transfer_parallel.clamp(1, 4));
        while self.transfers.jobs.len() < parallel {
            let Some(id) = self.transfers.rows.iter().find(|r| r.state == State::Waiting).map(|r| r.id) else { break };
            let Some(p) = self.transfers.plans.get(&id) else { break };
            let (program, args) = transfer::command(&p.plan, &crate::hosts::config_args(), true);
            let tool = p.plan.tool;
            log::info!("transfers: {} {} with {}", p.plan.dir.verb(), crate::hosts::short(&p.plan.host), tool.name());
            let proxy = self.proxy.clone();
            let started = transferrun::start(id, program, args, tool, move |e| {
                let _ = proxy.send_event(UserEvent::Transfer(e));
            });
            match started {
                Ok(job) => {
                    self.transfers.jobs.insert(id, job);
                    if let Some(r) = self.transfers.row(id) {
                        r.state = State::Running;
                        r.started = Some(Instant::now());
                    }
                }
                Err(e) => self.transfer_ended(id, End::Failed(e.to_string())),
            }
        }
    }

    fn transfer_cancel(&mut self, id: u64) {
        if let Some(j) = self.transfers.jobs.get(&id) {
            j.stop();
            return;
        }
        self.transfers.asking.retain(|a| *a != id);
        self.transfer_ended(id, End::Cancelled);
    }

    fn transfer_try(&mut self, id: u64) {
        let Some(p) = self.transfers.plans.get(&id) else { return };
        let (program, args) = if p.check_failed {
            let base = (p.plan.dir == Dir::Send).then(|| p.plan.to.clone());
            let paths: Vec<String> = match p.plan.dir {
                Dir::Send => p.plan.from.iter().map(|f| transfer::name_of(f)).collect(),
                Dir::Get => p.plan.from.clone(),
            };
            let Ok(check) = transfer::check_command(p.shell, base.as_deref(), &paths) else { return };
            let mut a = crate::hosts::config_args();
            a.extend(["-T".to_string(), "--".into(), p.plan.host.clone(), check]);
            ("ssh".to_string(), a)
        } else {
            transfer::command(&p.plan, &crate::hosts::config_args(), false)
        };
        let line = transfer::line(&program, &args);
        let spec = TabSpec { program, args, name: Some(line), custom: true, plain: true, ..TabSpec::default() };
        match self.open_spec(spec) {
            Ok(()) => {
                log::info!("transfers: tried again in a new tab");
                self.transfers.view = None;
            }
            Err(e) => self.transfer_note(format!("not run: {e}")),
        }
    }

    fn transfer_ended(&mut self, id: u64, end: End) {
        self.transfers.jobs.remove(&id);
        let partial = self.transfers.plans.get(&id).filter(|p| p.plan.tool == Tool::Scp).map(|p| p.plan.clone());
        if let Some(r) = self.transfers.row(id) {
            let was_running = r.state == State::Running;
            r.state = match end {
                End::Done => State::Done,
                End::Failed(why) => State::Failed(why),
                End::Cancelled => State::Cancelled(
                    partial
                        .filter(|_| was_running)
                        .and_then(|p| r.meter.file.clone().or_else(|| p.from.first().map(|f| transfer::name_of(f)))),
                ),
            };
            r.ended = Some(Instant::now());
            let (verb, host) = (r.dir.verb(), r.host.clone());
            let word = self.transfer_word(&host).unwrap_or_default();
            log::info!("transfers: {verb} {} ended: {word}", crate::hosts::short(&host));
        }
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-transfer-shown".into()).spawn(move || {
            std::thread::sleep(SHOWN_AFTER + Duration::from_millis(100));
            let _ = proxy.send_event(UserEvent::Transfer(Event::Expired));
        });
        self.transfer_pump();
    }

    pub(super) fn transfer_event(&mut self, ev: Event) {
        match ev {
            Event::Checked(id, r) => self.transfer_checked(id, r),
            Event::Created(id, Ok(())) => {
                if self.transfers.row(id).is_some_and(|r| r.state == State::Creating) {
                    self.transfer_queue(id, Names::Replace);
                }
            }
            Event::Created(id, Err(e)) => self.transfer_ended(id, End::Failed(e)),
            Event::Progress(id, m) => {
                if let Some(r) = self.transfers.row(id) {
                    r.meter = m;
                }
            }
            Event::Ended(id, end) => self.transfer_ended(id, end),
            Event::Settled(gen) => {
                if gen == self.transfers.drop_gen && !self.transfers.dropped.is_empty() {
                    let paths = std::mem::take(&mut self.transfers.dropped);
                    self.transfer_open(None, true, paths);
                }
            }
            Event::Expired => {}
        }
        self.transfer_refresh();
    }

    fn transfer_checked(&mut self, id: u64, r: Result<transfer::Answer, String>) {
        if !self.transfers.row(id).is_some_and(|r| r.state == State::Checking) {
            return;
        }
        let answer = match r {
            Ok(a) => a,
            Err(e) => {
                if let Some(p) = self.transfers.plans.get_mut(&id) {
                    p.check_failed = true;
                }
                return self.transfer_ended(id, End::Failed(e));
            }
        };
        let local_rsync = crate::hosts::on_path("rsync");
        let setting = self.cfg.transfer_tool;
        let Some(p) = self.transfers.plans.get_mut(&id) else { return };
        p.plan.tool = transfer::choose(setting, local_rsync, p.shell, answer.rsync);
        p.next = match p.plan.dir {
            Dir::Send => transfer::send_next(&answer, &p.plan.from),
            Dir::Get => transfer::get_next(&answer, &p.plan.from, std::path::Path::new(&p.plan.to)),
        };
        let (tool, next, host) = (p.plan.tool, p.next.clone(), p.plan.host.clone());
        if let Some(v) = self.transfers.view.as_mut().filter(|v| v.host.as_deref() == Some(host.as_str())) {
            v.tool = tool.name().into();
        }
        if let Some(r) = self.transfers.row(id) {
            r.tool = Some(tool);
        }
        match next {
            Next::Start => self.transfer_queue(id, Names::Replace),
            Next::Missing(m) => self.transfer_ended(id, End::Failed(format!("not on {host}: {}", m.join(", ")))),
            Next::Create | Next::Replace { .. } => {
                if let Some(r) = self.transfers.row(id) {
                    r.state = State::Asking;
                }
                self.transfers.asking.push(id);
            }
        }
    }

    pub(super) fn transfer_hovered(&mut self, cancelled: bool) {
        if cancelled {
            self.transfers.dropped.clear();
            self.transfers.drop_gen += 1;
        }
    }

    pub(super) fn transfer_dropped(&mut self, path: PathBuf) {
        self.transfers.dropped.push(path);
        self.transfers.drop_gen += 1;
        let (gen, proxy) = (self.transfers.drop_gen, self.proxy.clone());
        let _ = std::thread::Builder::new().name("haetty-transfer-drop".into()).spawn(move || {
            std::thread::sleep(GATHER);
            let _ = proxy.send_event(UserEvent::Transfer(Event::Settled(gen)));
        });
    }

    pub(super) fn transfers_end(&mut self) {
        let jobs: Vec<&Job> = self.transfers.jobs.values().collect();
        if !jobs.is_empty() {
            log::info!("transfers: the window closes: {} running transfer(s) cancelled", jobs.len());
        }
        transferrun::end_all(&jobs, transferrun::GRACE + Duration::from_secs(1));
    }
}

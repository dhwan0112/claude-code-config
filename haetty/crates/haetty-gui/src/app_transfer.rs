use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{TabSpec, UserEvent, Win};
use crate::keymap::Chord;
use crate::transfer::{self, Count, Dir, Names, Next, Plan, Tool, ToolSetting};
use crate::transferrun::{self, End, Event, Job};
use crate::transferstore::{self, Recent};
use crate::transferview::{Key, Row, State, TransferView, SHOWN_AFTER};

const GATHER: Duration = Duration::from_millis(300);

struct Pending {
    plan: Plan,
    next: Next,
    checked: bool,
    decided: Vec<&'static str>,
    count: Count,
    count_stop: Arc<AtomicBool>,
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
    counting: Vec<std::thread::JoinHandle<()>>,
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
        let config = crate::hosts::config_path().map(|p| crate::hosts::config_hosts(&p)).unwrap_or_default();
        let tabs = self.tabs.iter().filter_map(|t| match &t.remote {
            Some(r) => Some(r.host.clone()),
            None => transfer::tab_destination(&t.spec.program, &t.spec.args),
        });
        let rows = self.device_rows().into_iter().map(|d| d.name);
        let cached = self.devices.hosts.iter().map(|h| h.name.clone());
        transfer::devices(rows.chain(config).chain(self.cfg.ssh_hosts.keys().cloned()).chain(tabs).chain(cached))
    }

    fn transfer_visible(&self) -> bool {
        self.transfers.view.is_some()
    }

    fn transfer_area(&self) -> usize {
        self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize
    }

    fn transfer_tool_word(&self, host: &str) -> String {
        let shell = transfer::shell_of(&self.cfg, host);
        let here = transfer::rsync_here(crate::hosts::on_path("rsync"));
        match transfer::known_before_check(self.cfg.transfer_tool, here, shell) {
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

    fn transfer_question(&self) -> Option<(String, &'static str)> {
        let id = *self.transfers.asking.first()?;
        let p = self.transfers.plans.get(&id)?;
        transfer::question(&p.next, &transfer::place(&p.plan), p.count)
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
        let area = self.transfer_area();
        let Some(v) = self.transfers.view.as_mut() else { return false };
        if v.typing() {
            v.type_text(text);
            self.full = true;
            self.recompose();
            return true;
        }
        let key = v.key("", Some(text), area);
        self.transfer_do(key);
        self.transfer_refresh();
        true
    }

    pub(super) fn transfer_paste(&mut self, text: &str) -> bool {
        let Some(v) = self.transfers.view.as_mut() else { return false };
        if v.type_text(text) {
            self.full = true;
            self.recompose();
        }
        true
    }

    pub(super) fn transfer_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.transfer_area();
        let Some(v) = self.transfers.view.as_mut() else { return false };
        v.note = None;
        let key = if chord.ctrl || chord.alt || chord.sup { "" } else { chord.key.as_str() };
        let text = text.filter(|_| !chord.ctrl && !chord.alt && !chord.sup);
        let key = v.key(key, text, area);
        self.transfer_do(key);
        self.transfer_refresh();
        true
    }

    fn transfer_do(&mut self, key: Key) {
        match key {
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
        let shell = transfer::shell_of(&self.cfg, &host);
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
        let here = transfer::rsync_here(crate::hosts::on_path("rsync"));
        let tool = transfer::known_before_check(self.cfg.transfer_tool, here, shell);
        let plan = Plan {
            dir,
            host: host.clone(),
            from,
            to: dest,
            tool: tool.unwrap_or(Tool::Scp),
            names: Names::Replace,
            shell,
            versions: transfer::Versions::default(),
        };
        self.transfers.rows.push(Row::new(id, dir, &host, &from_text, &to));
        self.transfers.plans.insert(
            id,
            Pending {
                plan,
                next: Next::Start,
                checked: false,
                decided: vec![],
                count: Count::Unasked,
                count_stop: Arc::new(AtomicBool::new(false)),
            },
        );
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
            let r = transferrun::check(&host, shell, base.as_deref(), &paths, true, &AtomicBool::new(false));
            let _ = proxy.send_event(UserEvent::Transfer(Event::Checked(id, r)));
        });
        if let Err(e) = spawned {
            self.transfer_fail(id, e.to_string(), false);
        }
    }

    fn transfer_answer(&mut self, yes: bool) {
        let Some(id) = self.transfers.asking.first().copied() else { return };
        let Some(p) = self.transfers.plans.get_mut(&id) else { return };
        p.count_stop.store(true, Ordering::SeqCst);
        match (&p.next, yes) {
            (Next::Create, true) => {
                p.decided.push("--create");
                self.transfers.asking.remove(0);
                let (host, shell, dir, dest) = (p.plan.host.clone(), p.plan.shell, p.plan.dir, p.plan.to.clone());
                if let Some(r) = self.transfers.row(id) {
                    r.state = State::Creating;
                }
                let proxy = self.proxy.clone();
                let spawned = std::thread::Builder::new().name("haetty-transfer-mkdir".into()).spawn(move || {
                    let r = match dir {
                        Dir::Send => transferrun::create(&host, shell, &dest, true, &AtomicBool::new(false)),
                        Dir::Get => std::fs::create_dir_all(&dest).map_err(|e| format!("{dest}: {e}")),
                    };
                    let _ = proxy.send_event(UserEvent::Transfer(Event::Created(id, r)));
                });
                if let Err(e) = spawned {
                    self.transfer_fail(id, e.to_string(), false);
                }
            }
            (Next::Replace { have, .. }, _) => {
                let names = if yes { Names::Replace } else { Names::Keep(have.clone()) };
                p.decided.push(if yes { "--replace" } else { "--keep" });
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
        if let Err(e) = transfer::remote_ok(&plan) {
            return self.transfer_fail(id, e, false);
        }
        let sources = transfer::sources(&plan);
        let empty = sources.is_empty();
        if plan.dir == Dir::Send && !empty && (matches!(plan.names, Names::Replace) || plan.tool == Tool::Scp) {
            let proxy = self.proxy.clone();
            let _ = std::thread::Builder::new().name("haetty-transfer-size".into()).spawn(move || {
                let n = sources.iter().map(|f| transfer::local_size(std::path::Path::new(f))).sum();
                let _ = proxy.send_event(UserEvent::Transfer(Event::Sized(id, n)));
            });
        }
        if let Some(r) = self.transfers.row(id) {
            r.tool = Some(plan.tool);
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
                Err(e) => self.transfer_fail(id, e.to_string(), true),
            }
        }
    }

    fn transfer_cancel(&mut self, id: u64) {
        if let Some(j) = self.transfers.jobs.get(&id) {
            j.stop();
            return;
        }
        self.transfers.asking.retain(|a| *a != id);
        if let Some(p) = self.transfers.plans.get(&id) {
            p.count_stop.store(true, Ordering::SeqCst);
        }
        self.transfer_ended(id, End::Cancelled);
    }

    fn transfer_try(&mut self, id: u64) {
        if !self.transfers.rows.iter().any(|r| r.id == id && r.can_retry()) {
            return;
        }
        let Some(p) = self.transfers.plans.get(&id) else { return };
        let setting = p.checked.then_some(match p.plan.tool {
            Tool::Rsync => ToolSetting::Rsync,
            Tool::Scp => ToolSetting::Scp,
        });
        let args = transfer::cli_words(&p.plan, setting, &p.decided);
        let name = format!("haetty transfer {} {}", p.plan.dir.verb(), crate::hosts::short(&p.plan.host));
        let program =
            std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| "haetty".into());
        let spec = TabSpec { program, args, name: Some(name), custom: true, plain: true, ..TabSpec::default() };
        match self.open_spec(spec) {
            Ok(()) => {
                log::info!("transfers: tried again in a new tab");
                self.transfers.view = None;
            }
            Err(e) => self.transfer_note(format!("not run: {e}")),
        }
    }

    fn transfer_fail(&mut self, id: u64, why: String, retry: bool) {
        if let Some(r) = self.transfers.row(id) {
            r.retry = retry;
        }
        self.transfer_ended(id, End::Failed(why));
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
            let shown = match &r.state {
                State::Failed(why) => format!("{verb} failed: {why} · Transfers in the palette"),
                _ => r.right(Instant::now()),
            };
            let word = self.transfer_word(&host).unwrap_or_default();
            log::info!("transfers: {verb} {} ended: {word}", crate::hosts::short(&host));
            if !self.transfer_visible() && !self.shutting_down {
                self.show_hint(format!("{}: {shown}", crate::hosts::short(&host)));
            }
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
            Event::Counted(id, r) => self.transfer_counted(id, r),
            Event::Created(id, r) => {
                if self.transfers.row(id).is_some_and(|r| r.state == State::Creating) {
                    match r {
                        Ok(()) => self.transfer_queue(id, Names::Replace),
                        Err(e) => self.transfer_fail(id, e, true),
                    }
                }
            }
            Event::Sized(id, n) => {
                if let Some(r) = self.transfers.row(id).filter(|r| r.active()) {
                    r.total = Some(n);
                }
                if !self.transfer_visible() {
                    return;
                }
            }
            Event::Progress(id, m) => {
                if let Some(r) = self.transfers.row(id) {
                    r.meter = m;
                }
                if !self.transfer_visible() {
                    return;
                }
            }
            Event::Ended(id, End::Failed(why)) => self.transfer_fail(id, why, true),
            Event::Ended(id, end) => self.transfer_ended(id, end),
            Event::Settled(gen) => {
                if gen == self.transfers.drop_gen && !self.transfers.dropped.is_empty() {
                    let paths = std::mem::take(&mut self.transfers.dropped);
                    self.transfer_drop(paths);
                }
            }
            Event::Expired => {
                if !self.transfer_visible() {
                    return;
                }
            }
        }
        self.transfer_refresh();
    }

    fn transfer_drop(&mut self, paths: Vec<PathBuf>) {
        let Some(v) = self.transfers.view.as_mut().filter(|v| v.form && v.dir == Dir::Send) else {
            return self.transfer_open(None, true, paths);
        };
        let words: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let added = transfer::join_words(&words);
        v.from = if v.from.trim().is_empty() { added } else { format!("{} {added}", v.from.trim_end()) };
        v.note = Some(format!("{} dropped: added to from", words.len()));
        log::info!("transfers: {} dropped path(s) added to the open send form", words.len());
    }

    fn transfer_checked(&mut self, id: u64, r: Result<transfer::Answer, String>) {
        if !self.transfers.row(id).is_some_and(|r| r.state == State::Checking) {
            return;
        }
        let answer = match r {
            Ok(a) => a,
            Err(e) => return self.transfer_fail(id, e, true),
        };
        let local_rsync = transfer::rsync_here(crate::hosts::on_path("rsync"));
        let setting = self.cfg.transfer_tool;
        let Some(p) = self.transfers.plans.get_mut(&id) else { return };
        p.plan.tool = transfer::choose(setting, local_rsync, p.plan.shell, answer.rsync);
        p.plan.versions = transferrun::versions();
        p.checked = true;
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
            Next::Missing(m) => self.transfer_fail(id, format!("not on {host}: {}", m.join(", ")), false),
            Next::Create | Next::Replace { .. } => {
                if let Some(r) = self.transfers.row(id) {
                    r.state = State::Asking;
                }
                self.transfers.asking.push(id);
                self.transfer_count(id);
            }
        }
    }

    fn transfer_count(&mut self, id: u64) {
        let Some(p) = self.transfers.plans.get_mut(&id) else { return };
        if !transfer::counts(&p.plan, &p.next) {
            return;
        }
        p.count = Count::Counting;
        let (plan, stop) = (p.plan.clone(), p.count_stop.clone());
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("haetty-transfer-dry".into()).spawn(move || {
            let r = transferrun::dry_count(&plan, &stop);
            let _ = proxy.send_event(UserEvent::Transfer(Event::Counted(id, r)));
        });
        match spawned {
            Ok(h) => {
                self.transfers.counting.retain(|t| !t.is_finished());
                self.transfers.counting.push(h);
            }
            Err(_) => p.count = Count::Unknown,
        }
    }

    fn transfer_counted(&mut self, id: u64, r: Result<usize, String>) {
        let asking = self.transfers.asking.contains(&id);
        let Some(p) = self.transfers.plans.get_mut(&id).filter(|p| p.count == Count::Counting && asking) else {
            return;
        };
        p.count = match &r {
            Ok(n) => Count::Files(*n),
            Err(_) => Count::Unknown,
        };
        match r {
            Ok(n) => log::info!("transfers: the dry run counted {n} file(s) a replace would overwrite"),
            Err(e) => log::info!("transfers: the dry run gave no count: {e}"),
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
        for p in self.transfers.plans.values() {
            p.count_stop.store(true, Ordering::SeqCst);
        }
        let jobs: Vec<&Job> = self.transfers.jobs.values().collect();
        if !jobs.is_empty() {
            log::info!("transfers: the window closes: {} running transfer(s) cancelled", jobs.len());
        }
        transferrun::end_all(&jobs, transferrun::GRACE + Duration::from_secs(1));
        let left = transferrun::join_within(std::mem::take(&mut self.transfers.counting), Duration::from_secs(2));
        if left > 0 {
            log::warn!("transfers: the window closes: {left} dry run(s) did not end in 2 s");
        }
    }
}

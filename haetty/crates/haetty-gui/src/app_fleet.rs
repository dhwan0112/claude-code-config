use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use haetty_proto::wire::{Attention, SessionState, VERSION};

use super::{now_ms, UserEvent, Win};
use crate::bridges::{Link as Bridge, State as LinkState};
use crate::fleetcli;
use crate::fleetview::{self, FleetView, Key, Link, Machine, Row, State, Target, What, EVERY_MS, HEARTBEAT_MS};
use crate::keymap::Chord;
use crate::tabsets::SavedTab;
use crate::tsfind::{self, Outcome};
use crate::tsway::Target as TsTarget;

pub(super) struct Kept {
    machine: Option<Machine>,
    all: Vec<Row>,
    saved: u64,
    connected: bool,
}

impl Kept {
    fn load(host: &str) -> Kept {
        Kept { machine: fleetcli::load_host(host, None), all: vec![], saved: 0, connected: false }
    }
}

impl Win {
    pub(super) fn open_fleet(&mut self) {
        self.conn_view = None;
        self.host_view = None;
        self.transfers.view = None;
        self.session_view = None;
        self.lesson_view = None;
        self.agent_view = None;
        self.proc_view = None;
        self.sidebar_overlay = false;
        self.sidebar_focus = false;
        let machines = self.fleet_machines();
        self.fleet_view = Some(FleetView::new(machines));
        log::info!("fleet: opened");
        self.fleet_pump();
        self.found_scan();
        self.full = true;
        self.recompose();
    }

    fn close_fleet(&mut self) {
        if let Some(v) = self.fleet_view.take() {
            log::info!("fleet: closed after {} read(s)", v.reads);
        }
        self.full = true;
    }

    pub(super) fn fleet_shown(&self, host: &str) -> bool {
        self.cfg.ssh_host(host).daemon || (self.cfg.tailnet_discover && self.last.found.shows(host))
    }

    pub(super) fn found_wanted(&self) -> bool {
        tsfind::wanted(self.cfg.tailnet_discover, self.fleet_view.is_some(), self.session_view.is_some())
    }

    pub(super) fn found_scan(&mut self) {
        if self.found_wanted() && self.last.found.start_read() {
            log::info!("tailnet: reading the device list");
        }
    }

    pub(super) fn found_keeps(&self) -> Vec<String> {
        if self.found_wanted() {
            self.last.found.keeps()
        } else {
            vec![]
        }
    }

    fn found_target(&self, host: &str) -> Option<TsTarget> {
        let addr = self.last.found.addr_text(host);
        TsTarget::parse(&addr, self.cfg.tailnet.port)
    }

    pub(super) fn found_link(&mut self, host: &str) {
        let Some(target) = self.found_target(host) else { return };
        let k = match self.links.iter().position(|l| l.host == host) {
            Some(k) => k,
            None => {
                self.links.push(Bridge::new(host));
                self.links.len() - 1
            }
        };
        self.links[k].ts = Some(target);
        self.links[k].ssh = false;
    }

    fn found_dial(&mut self, name: &str, target: TsTarget) {
        self.found_link(name);
        let Some(k) = self.links.iter().position(|l| l.host == name) else { return };
        let (proxy, host) = (self.proxy.clone(), name.to_string());
        self.links[k].start_ts(target, move |gen, r| {
            let _ = proxy.send_event(UserEvent::Link(host, gen, r));
        });
    }

    fn found_harvest(&mut self) -> bool {
        let mut changed = false;
        for name in self.last.found.dialing() {
            let seen = self
                .links
                .iter()
                .find(|l| l.host == name)
                .map(|l| (l.up().is_some(), matches!(l.state, LinkState::Connecting), l.said.clone()));
            let outcome = match seen {
                Some((true, _, _)) => Outcome::Answered,
                Some((_, true, _)) => continue,
                Some((_, _, said)) => Outcome::from_said(&said),
                None => Outcome::NoAnswer("no connection".into()),
            };
            if outcome != Outcome::Answered {
                self.links.retain(|l| l.host != name);
            }
            log::info!("tailnet: {name}: {}", outcome.state());
            changed |= self.last.found.finish(&name, outcome);
        }
        changed
    }

    fn found_start(&mut self) -> bool {
        let wanted = self.found_wanted();
        let mut changed = false;
        for peer in self.last.found.next_batch(wanted) {
            let up = self.links.iter().find(|l| l.host == peer.name).map(|l| l.up().is_some());
            let tab = self.tabs.iter().any(|t| t.remote.as_ref().is_some_and(|r| r.host == peer.name));
            match up {
                Some(true) => changed |= self.last.found.finish(&peer.name, Outcome::Answered),
                Some(false) if tab => changed |= self.last.found.finish(&peer.name, Outcome::Busy),
                _ => {
                    let target = TsTarget { addr: peer.addr, port: self.cfg.tailnet.port };
                    self.found_dial(&peer.name, target);
                }
            }
        }
        changed
    }

    pub(super) fn found_tick(&mut self, now: Instant) -> Option<Instant> {
        let wanted = self.found_wanted();
        let before = self.last.found.shown_hosts();
        if let Some(text) = self.last.found.poll() {
            if wanted {
                let configured: Vec<String> =
                    self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect();
                let peers = text.as_deref().map(|t| tsfind::without_configured(tsfind::own_peers(t), &configured));
                let peers = peers.unwrap_or_default();
                log::info!("tailnet: {} own device(s) to ask", peers.len());
                self.last.found.me = text.as_deref().map(tsfind::self_name).unwrap_or_default();
                self.last.found.begin(peers);
            }
        }
        let mut changed = self.found_harvest();
        changed |= self.found_start();
        if changed {
            if let Err(e) = tsfind::save(&self.last.found.entries(now_ms())) {
                log::warn!("tailnet: the device list not saved: {e}");
            }
            let after = self.last.found.shown_hosts();
            if self.session_view.is_some() {
                for h in after.iter().filter(|h| !before.contains(h)) {
                    if let Some(c) = self.link_of(h).and_then(|l| l.up()) {
                        let _ = c.query(haetty_proto::query::Query::ListConversations { since: 0 });
                    }
                }
            }
            self.full = true;
            self.recompose();
        }
        let busy = self.last.found.reading() || self.last.found.busy() > 0;
        busy.then(|| now + Duration::from_millis(100))
    }

    fn fleet_up_hosts(&self) -> Vec<String> {
        self.links.iter().filter(|l| l.up().is_some() && self.fleet_shown(&l.host)).map(|l| l.host.clone()).collect()
    }

    fn fleet_up(&self) -> Vec<Option<String>> {
        let mut up = vec![None];
        up.extend(self.fleet_up_hosts().into_iter().map(Some));
        up
    }

    fn fleet_rows_of(&self, host: &str) -> Vec<Row> {
        let sessions = self.host_sessions.get(host).map(Vec::as_slice).unwrap_or(&[]);
        let tasks = self.host_tasks.get(host).map(Vec::as_slice).unwrap_or(&[]);
        fleetview::rows(sessions, tasks, &HashMap::new())
    }

    fn fleet_connected(&self, host: &str) -> Option<Machine> {
        self.link_of(host).and_then(|l| l.up())?;
        let rows = self.fleet_rows_of(host);
        Some(Machine::new(Some(host.to_string()), Link::Connected, VERSION, rows))
    }

    fn fleet_machines(&mut self) -> Vec<Machine> {
        let asks: HashMap<String, String> = self.open_asks.iter().map(|(k, (_, q))| (k.clone(), q.clone())).collect();
        let mut rows = fleetview::rows(&self.fleet_local, &self.tasks, &asks);
        self.queue_view.fleet_rows(&mut rows, &self.tasks);
        let marks = crate::dispatchstate::load();
        let mut out = vec![Machine::new(None, Link::Local, VERSION, rows)];
        let mut hosts: Vec<String> =
            self.cfg.ssh_hosts.iter().filter(|(_, s)| s.daemon).map(|(h, _)| h.clone()).collect();
        if self.cfg.tailnet_discover {
            let found = self.last.found.shown_hosts();
            let new: Vec<String> = found.into_iter().filter(|h| !hosts.contains(h)).collect();
            hosts.extend(new);
        }
        for h in &hosts {
            if let Some(m) = self.fleet_connected(h) {
                out.push(m);
                continue;
            }
            let kept = self.fleet_last.entry(h.clone()).or_insert_with(|| Kept::load(h));
            out.push(kept.machine.clone().unwrap_or_else(|| Machine::new(Some(h.clone()), Link::Unknown, 0, vec![])));
        }
        if self.cfg.tailnet_discover {
            let shown: Vec<String> = out.iter().filter_map(|m| m.host.clone()).collect();
            let lines = self.last.found.unreached_lines();
            out.extend(lines.into_iter().filter(|(n, _)| !shown.contains(n)).map(|(n, t)| Machine::unreached(&n, t)));
        }
        let mut tabs: BTreeMap<String, Vec<Row>> = BTreeMap::new();
        for t in self.tabs.iter().filter(|t| t.remote.is_none()) {
            let Some(h) = crate::hosts::host_of(&t.spec.program, &t.spec.args) else { continue };
            if self.cfg.ssh_host(&h).daemon {
                continue;
            }
            let state = if t.exited.is_some() {
                State::Ended
            } else if t.attention() == Attention::Ask {
                State::Asks
            } else if t.claude.as_ref().is_some_and(|c| c.busy) {
                State::Running
            } else {
                State::NoReport
            };
            tabs.entry(h).or_default().push(Row::tab(&t.session.id, &t.name(), state, &t.folder().unwrap_or_default()));
        }
        out.extend(tabs.into_iter().map(|(h, rows)| Machine::new(Some(h), Link::Tabs, 0, rows)));
        crate::fleetcli::with_marks(out, &marks)
    }

    pub(super) fn fleet_keep_host(&mut self, host: &str) {
        if !self.fleet_shown(host) || self.link_of(host).and_then(|l| l.up()).is_none() {
            return;
        }
        let ms = now_ms();
        let rows = self.fleet_rows_of(host);
        let kept = self.fleet_last.entry(host.to_string()).or_insert_with(|| Kept::load(host));
        if kept.connected && kept.all == rows && ms < kept.saved + HEARTBEAT_MS {
            return;
        }
        let screen = Machine::new(Some(host.to_string()), Link::AsOf(ms), VERSION, rows.clone());
        let file =
            Machine::new(Some(host.to_string()), Link::Connected, VERSION, fleetview::observable_only(rows.clone()));
        kept.machine = Some(screen);
        kept.all = rows;
        kept.saved = ms;
        kept.connected = true;
        if let Err(e) = fleetcli::save_host(&file, ms, true) {
            log::warn!("fleet: the list of {} not saved: {e}", crate::hosts::short(host));
        }
    }

    fn fleet_mark_gone(&mut self, host: &str) {
        let Some(kept) = self.fleet_last.get_mut(host).filter(|k| k.connected) else { return };
        kept.connected = false;
        let file = Machine::new(
            Some(host.to_string()),
            Link::Connected,
            VERSION,
            fleetview::observable_only(kept.all.clone()),
        );
        if let Err(e) = fleetcli::save_host(&file, kept.saved, false) {
            log::warn!("fleet: the list of {} not saved: {e}", crate::hosts::short(host));
        }
    }

    pub(super) fn fleet_exit(&mut self) {
        let hosts: Vec<String> = self.fleet_last.keys().cloned().collect();
        for h in hosts {
            self.fleet_mark_gone(&h);
        }
    }

    pub(super) fn fleet_beat(&mut self, now: Instant) -> Option<Instant> {
        let ms = now_ms();
        let up = self.fleet_up_hosts();
        let lost: Vec<String> =
            self.fleet_last.iter().filter(|(h, k)| k.connected && !up.contains(h)).map(|(h, _)| h.clone()).collect();
        for h in lost {
            self.fleet_mark_gone(&h);
        }
        let mut next: Option<u64> = None;
        for h in &up {
            if self.fleet_last.get(h).is_none_or(|k| !k.connected || ms >= k.saved + HEARTBEAT_MS) {
                self.fleet_keep_host(h);
            }
            let at = self.fleet_last.get(h).map_or(ms, |k| k.saved + HEARTBEAT_MS);
            next = Some(next.map_or(at, |n| n.min(at)));
        }
        next.map(|n| now + Duration::from_millis(n.saturating_sub(ms)))
    }

    fn fleet_judge(&self) {
        let seen: Vec<(String, Vec<(String, crate::dispatch::Phase)>)> = self
            .cfg
            .ssh_hosts
            .iter()
            .filter(|(_, s)| s.daemon)
            .filter_map(|(h, _)| {
                self.link_of(h).and_then(|l| l.up())?;
                let (tasks, sessions) = (self.host_tasks.get(h)?, self.host_sessions.get(h)?);
                Some((h.clone(), crate::dispatch::observed(tasks, sessions)))
            })
            .collect();
        if !seen.is_empty() {
            crate::dispatchstate::judge_hosts(&seen, crate::app::now_ms());
        }
    }

    fn fleet_rebuild(&mut self) -> bool {
        self.fleet_judge();
        let machines = self.fleet_machines();
        match self.fleet_view.as_mut() {
            Some(v) if v.machines() != machines.as_slice() => {
                v.set_machines(machines);
                true
            }
            _ => false,
        }
    }

    fn fleet_send(&mut self, host: Option<String>, what: What) -> bool {
        log::debug!("fleet: ask {} {}", host.as_deref().map_or("here", crate::hosts::short), what.name());
        let Some(h) = host.clone() else {
            match what {
                What::Tasks => {
                    self.refresh_local_workers();
                }
                What::Sessions => {
                    self.fleet_local = self.client.list_sessions().unwrap_or_default();
                }
                What::Procs(session) => {
                    let sent =
                        self.client.query(haetty_proto::query::Query::ListProcesses { session: session.clone() });
                    if sent.is_err() {
                        return self.fleet_procs_quiet(&host, &session);
                    }
                    return false;
                }
            }
            let changed = self.fleet_rebuild();
            if let Some(v) = self.fleet_view.as_mut() {
                v.done(&host, &what);
            }
            return changed;
        };
        let sent = match &what {
            What::Tasks => self
                .link_of(&h)
                .and_then(|l| l.up())
                .is_some_and(|c| c.query(haetty_proto::query::Query::ListTasks).is_ok()),
            What::Sessions => self.ask_host_sessions(&h) || self.host_reading.contains(&h),
            What::Procs(session) => self.link_of(&h).and_then(|l| l.up()).is_some_and(|c| {
                c.query(haetty_proto::query::Query::ListProcesses { session: session.clone() }).is_ok()
            }),
        };
        if !sent {
            if let Some(v) = self.fleet_view.as_mut() {
                v.done(&host, &what);
            }
        }
        false
    }

    fn fleet_procs_quiet(&mut self, host: &Option<String>, session: &str) -> bool {
        let Some(v) = self.fleet_view.as_mut() else { return false };
        let changed = v.set_procs(host, session, None);
        v.done(host, &What::Procs(session.to_string()));
        changed
    }

    fn fleet_pump(&mut self) -> bool {
        let ms = now_ms();
        let mut changed = false;
        for _ in 0..64 {
            let up = self.fleet_up();
            let Some(v) = self.fleet_view.as_mut() else { return false };
            let asks = v.plan(ms, &up);
            if asks.is_empty() {
                break;
            }
            for a in asks {
                changed |= self.fleet_send(a.host, a.what);
            }
        }
        changed |= self.fleet_rebuild();
        if let Some(line) = self.fleet_view.as_mut().and_then(FleetView::changed_summary) {
            log::info!("{line}");
        }
        changed
    }

    pub(super) fn fleet_tick(&mut self, now: Instant) -> Option<Instant> {
        let found = self.found_tick(now);
        let fleet = self.fleet_tick_screen(now);
        [found, fleet].into_iter().flatten().min()
    }

    fn fleet_tick_screen(&mut self, now: Instant) -> Option<Instant> {
        self.fleet_view.as_ref()?;
        if self.fleet_pump() {
            self.recompose();
        }
        let ms = now_ms();
        let next = self.fleet_view.as_ref()?.next_ms(ms).min(ms + EVERY_MS);
        Some(now + Duration::from_millis(next.saturating_sub(ms)))
    }

    pub(super) fn fleet_host_changed(&mut self, host: &str, what: What) {
        self.fleet_keep_host(host);
        if self.fleet_view.is_none() {
            return;
        }
        let mut changed = self.fleet_rebuild();
        if let Some(v) = self.fleet_view.as_mut() {
            v.done(&Some(host.to_string()), &what);
        }
        changed |= self.fleet_pump();
        if changed {
            self.recompose();
        }
    }

    pub(super) fn fleet_refused(&mut self, host: &str, what: What) {
        if let Some(v) = self.fleet_view.as_mut() {
            v.done(&Some(host.to_string()), &what);
        }
        if self.fleet_pump() {
            self.recompose();
        }
    }

    pub(super) fn fleet_procs(&mut self, host: &Option<String>, session: &str, n: Option<u32>) {
        let mut changed = false;
        if let Some(v) = self.fleet_view.as_mut() {
            changed = v.set_procs(host, session, n);
            v.done(host, &What::Procs(session.to_string()));
        }
        changed |= self.fleet_pump();
        if changed {
            self.recompose();
        }
    }

    pub(super) fn fleet_key(&mut self, chord: &Chord) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.fleet_view.as_mut() else { return false };
        let plain = !(chord.ctrl || chord.alt || chord.sup || chord.shift);
        let key = if plain { chord.key.as_str() } else { "" };
        let again = key == "r";
        match v.key(key, area.saturating_sub(4)) {
            Key::Stay => {}
            Key::Close => self.close_fleet(),
            Key::Go(t) => self.fleet_go(t),
            Key::New(host) => match crate::bridges::not_up(self.link_of(&host), &host) {
                Some(why) => self.fleet_note(why),
                None => self.fleet_new(&host),
            },
        }
        if again {
            self.found_scan();
        }
        self.full = true;
        self.recompose();
        true
    }

    fn fleet_note(&mut self, text: String) {
        if let Some(v) = self.fleet_view.as_mut() {
            v.note(text);
        }
    }

    fn fleet_tab(&self, host: Option<&str>, session: &str) -> Option<usize> {
        let at = |h: Option<&str>| {
            self.tabs.iter().position(|t| t.session.id == session && t.remote.as_ref().map(|r| r.host.as_str()) == h)
        };
        at(host).or_else(|| at(None).filter(|_| host.is_some()))
    }

    fn fleet_go(&mut self, t: Target) {
        let host = t.host.clone();
        if !t.session.is_empty() {
            if let Some(i) = self.fleet_tab(host.as_deref(), &t.session) {
                self.close_fleet();
                self.select(i);
                return;
            }
        }
        let Some(h) = host else {
            let found =
                self.fleet_local.iter().find(|s| s.id == t.session && s.state == SessionState::Running).cloned();
            match found {
                Some(s) => match self.reattach(&s) {
                    Ok(()) => {
                        self.close_fleet();
                        self.select(self.tabs.len() - 1);
                    }
                    Err(e) => self.fleet_note(format!("not attached: {e}")),
                },
                None if !t.hint.is_empty() => self.fleet_note(t.hint),
                None if t.session.is_empty() && t.task.is_empty() => {}
                None if t.session.is_empty() => self.fleet_note("this task has no session yet".into()),
                None => self.fleet_note("no tab and no running session to go to".into()),
            }
            return;
        };
        if !self.fleet_shown(&h) {
            let first = self.tabs.iter().position(|x| {
                x.remote.is_none()
                    && crate::hosts::host_of(&x.spec.program, &x.spec.args).as_deref() == Some(h.as_str())
            });
            match first {
                Some(i) => {
                    self.close_fleet();
                    self.select(i);
                }
                None => self.fleet_note(format!("no open tab to {}", crate::hosts::short(&h))),
            }
            return;
        }
        let open = self.tabs.iter().position(|x| x.remote.as_ref().is_some_and(|r| r.host == h));
        let live = self
            .host_sessions
            .get(&h)
            .and_then(|l| l.iter().find(|s| s.id == t.session && s.state == SessionState::Running))
            .cloned();
        if let (Some(s), true) = (live, self.link_of(&h).and_then(|l| l.up()).is_some()) {
            let saved = SavedTab {
                name: String::new(),
                custom: false,
                cwd: s.cwd.clone(),
                program: "claude".into(),
                args: vec![],
                claude_session: s.claude_session.clone(),
                active: false,
                claude_args: vec![],
                host: h.clone(),
                remote_id: s.id.clone(),
                ts: if self.cfg.ssh_host(&h).daemon { String::new() } else { self.last.found.addr_text(&h) },
                pane: 0,
                width: None,
                agent: String::new(),
            };
            if self.open_saved_remote(&saved) == super::app_remote::Reopened::Opened {
                self.close_fleet();
                self.select(self.tabs.len() - 1);
            } else {
                self.fleet_note(format!("not attached on {} (log)", crate::hosts::short(&h)));
            }
            return;
        }
        if let Some(i) = open {
            self.close_fleet();
            self.select(i);
            return;
        }
        self.fleet_new(&h);
    }

    fn fleet_new(&mut self, h: &str) {
        if !self.cfg.ssh_host(h).daemon {
            self.found_link(h);
        }
        match self.open_remote(h, false) {
            Ok(()) => {
                self.close_fleet();
                self.select(self.tabs.len() - 1);
            }
            Err(e) => self.fleet_note(format!("not opened: {e}")),
        }
    }
}

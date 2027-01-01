use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::agentview::{self, AgentView};
use crate::keymap::Chord;
use haetty_proto::query::{GitScope, Query};
use haetty_proto::wire::{Attention, LogEvent, MessageState};
use haetty_proto::Client;

use crate::sidebar::{self, Hit, Section, WorkerRow};
use crate::ui::Greys;

use super::app_tabat::tab_of;
use super::{now_ms, SidebarEvent, UserEvent, Win};

const GIT_EVERY: Duration = Duration::from_secs(10);
pub(super) const FG_EVERY: Duration = Duration::from_secs(2);
const LOG_EVERY: Duration = Duration::from_secs(5);
const WORKERS_EVERY: Duration = Duration::from_secs(3);
const LESSONS_EVERY: Duration = Duration::from_secs(1);

impl Win {
    pub(super) fn sidebar_visible(&self) -> bool {
        self.panel_cols() > 0 || self.overlay_cols() > 0
    }

    pub(super) fn sidebar_keys(&self) -> bool {
        (self.diff.is_none() || self.dock_open())
            && !self.over_terminal()
            && (self.overlay_cols() > 0 || (self.sidebar_focus && self.panel_cols() > 0))
    }

    pub(super) fn focus_sidebar(&mut self) {
        if self.panel_cols() > 0 {
            self.sidebar_focus = !self.sidebar_focus;
            self.sidebar_sel = self.sidebar_sel.map(|s| s.min(self.sidebar_hits.len().saturating_sub(1)));
        } else {
            self.sidebar_overlay = !self.sidebar_overlay;
            self.sidebar_sel = None;
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn save_ui(&self) {
        let st = super::UiState {
            shown: self.sidebar_shown,
            width: Some(self.panel_width),
            folded: self.folded.clone(),
            strip_shown: self.strip.shown,
            strip: self.strip.widths,
            panel: self.panel.saved(),
        };
        super::save_ui_state(&st);
    }

    pub(super) fn sidebar_rows(
        &self,
        w: usize,
        h: usize,
        g: Greys,
    ) -> (Vec<Vec<haetty_core::Cell>>, Vec<(usize, Hit)>) {
        let tab = self.tab();
        let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default();
        let folder = tab.place().unwrap_or_default();
        let home = if tab.remote.is_some() { String::new() } else { home };
        let folder = match folder.strip_prefix(home.as_str()) {
            Some(rest) if !home.is_empty() => format!("~{rest}"),
            _ => folder,
        };
        let branch = tab.sidebar_branch();
        let workers = match &tab.remote {
            Some(r) => self.host_worker_rows(&r.host, false),
            None => {
                let mut rows = self.worker_rows();
                rows.extend(self.other_host_rows());
                rows
            }
        };
        let hidden: Vec<Section> = [
            (Section::Agents, self.cfg.sidebar_agents),
            (Section::Files, self.cfg.sidebar_files),
            (Section::Workers, self.cfg.sidebar_workers),
            (Section::Log, self.cfg.sidebar_log),
            (Section::Devices, self.cfg.sidebar_devices),
        ]
        .into_iter()
        .filter(|(_, on)| !on)
        .map(|(s, _)| s)
        .collect();
        let tokens = self.token_line_of(tab);
        let host = tab.host_label();
        let now = now_ms();
        let lead = tab.program_header(now);
        let lessons = self.lessons_model();
        let procs = self.procs_line();
        let m = sidebar::Model {
            claude: tab.claude.as_deref(),
            root: tab.place().unwrap_or_default(),
            folder,
            branch,
            git: tab.git_sum.as_ref().filter(|_| tab.claude.is_none()),
            workers: &workers,
            log: &tab.log,
            unintegrated: sidebar::why_unintegrated(tab.outside_integration(), self.claude_integration),
            bare: tab.bare_claude(),
            proxy_missing: proxy_warning(self.cfg.claude_integration, proxy_missing, tab.claude.is_some()),
            folded: &self.folded,
            hidden: &hidden,
            tokens: tokens.as_deref(),
            lessons: lessons.as_ref(),
            tools: tab.tools.as_deref().filter(|_| tab.shows_tools()),
            mark: self.open_candidate().is_some(),
            now_ms: now,
            selected: self.sidebar_sel.filter(|_| self.sidebar_keys() || self.graph_beside()),
            keys: self.sidebar_keys() || self.graph_beside(),
            host: host.as_deref(),
            bridged: tab.remote.is_some(),
            status_only: tab.remote.is_none() && tab.program_status.is_some(),
            program: lead.as_ref().map(|(t, a)| sidebar::ProgramLead {
                header: t.as_str(),
                attention: *a,
                fields: tab.program_fields(),
            }),
            processes: procs.as_ref().map(|(c, a)| (c.as_str(), a.as_deref())),
        };
        let (mut rows, hits) = self.sidebar_with_panel(m, w, h, g);
        if let Some(shown) = self.diff_shown() {
            for (y, hit) in &hits {
                let sidebar::Hit::File(p) = hit else { continue };
                if !super::same_file(&self.full_path(p), &shown) {
                    continue;
                }
                if let Some(row) = rows.get_mut(*y) {
                    mark_row(row, g);
                }
            }
        }
        (rows, hits)
    }

    fn host_worker_rows(&self, host: &str, named: bool) -> Vec<WorkerRow> {
        let Some(list) = self.host_tasks.get(host) else { return vec![] };
        let live = self.host_sessions.get(host).map(Vec::as_slice).unwrap_or(&[]);
        let up = self.link_of(host).is_some_and(|l| l.up().is_some());
        list.iter()
            .map(|t| {
                let tab = self.tabs.iter().find(|x| {
                    x.remote.as_ref().is_some_and(|r| r.host == host)
                        && t.owns(&x.place().map(|p| super::osc7_path(&p)).unwrap_or_default(), &x.session.id)
                });
                let (glyph, name) = host_task_word(live, t);
                let gone = if up { "" } else { " · host unreachable" };
                WorkerRow {
                    text: format!("{glyph} {} {} · {name}{gone}", t.id, t.title),
                    agents: tab
                        .and_then(|x| x.claude.as_ref())
                        .map_or(0, |c| c.workers.iter().filter(|a| a.ended_ms.is_none()).count()),
                    session: tab.map(|x| x.session.id.clone()).unwrap_or_default(),
                    blockers: None,
                    next: None,
                    tokens: tab.and_then(|x| self.token_line_of(x)),
                    question: None,
                    summary: None,
                    host: named.then(|| crate::hosts::short(host).to_string()),
                    at: Some(host.to_string()),
                    held: None,
                    queue: None,
                }
            })
            .collect()
    }

    fn other_host_rows(&self) -> Vec<WorkerRow> {
        let mut hosts: Vec<&String> = self.host_tasks.keys().collect();
        hosts.sort();
        hosts.into_iter().flat_map(|h| self.host_worker_rows(h, true)).collect()
    }

    fn ask_hosts(&mut self) {
        let hosts: Vec<String> = self.links.iter().filter(|l| l.up().is_some()).map(|l| l.host.clone()).collect();
        for h in hosts {
            let Some(link) = self.link_of(&h) else { continue };
            if let Some(c) = link.up() {
                let _ = c.query(Query::ListTasks);
            }
            self.ask_host_sessions(&h);
        }
    }

    fn ask_log(&mut self, i: usize, at: LogOf) -> bool {
        let from = match &at.0 {
            None => LogFrom::Here(&self.client),
            Some(h) => match self.link_of(h).and_then(|l| l.shared()) {
                Some(c) => LogFrom::Host(c),
                None => return false,
            },
        };
        let (proxy, of) = (self.proxy.clone(), at.clone());
        match read_log(from, &at.1, move |l| drop(proxy.send_event(UserEvent::SessionLog(of, l)))) {
            LogRead::Now(Some(mut l)) => {
                l.extend(crate::dispatchstate::load().log_events(&at.1));
                l.sort_by_key(|e| e.ms);
                self.new_log(i, l)
            }
            LogRead::Later => {
                self.log_reading.insert(at);
                false
            }
            LogRead::Now(None) => false,
        }
    }

    fn new_log(&mut self, i: usize, l: Vec<LogEvent>) -> bool {
        let new = l != self.tabs[i].log;
        if new {
            self.tabs[i].log = l;
        }
        new
    }

    pub(super) fn log_got(&mut self, at: LogOf, log: Option<Vec<LogEvent>>) {
        self.log_reading.remove(&at);
        let tab = tab_of(&self.tabs, &at.0, &at.1).map(|t| t.index());
        if let (Some(i), Some(l)) = (tab, log) {
            if self.new_log(i, l) && i == self.active {
                self.recompose();
            }
        }
    }

    pub(super) fn ask_host_sessions(&mut self, h: &str) -> bool {
        if self.host_reading.contains(h) {
            return false;
        }
        let Some(c) = self.link_of(h).and_then(|l| l.shared()) else { return false };
        self.host_reading.insert(h.to_string());
        let proxy = self.proxy.clone();
        let name = h.to_string();
        let spawned = std::thread::Builder::new().name("haetty-host-read".into()).spawn(move || {
            let _ = proxy.send_event(UserEvent::HostSessions(name, c.list_sessions().ok()));
        });
        if spawned.is_err() {
            self.host_reading.remove(h);
        }
        spawned.is_ok()
    }

    pub(super) fn host_sessions_got(&mut self, host: String, list: Option<Vec<haetty_proto::SessionInfo>>) {
        self.host_reading.remove(&host);
        if let Some(v) = list {
            if self.host_sessions.get(&host) != Some(&v) {
                self.host_sessions.insert(host.clone(), v);
                self.note_host_states(&host);
                self.recompose();
            }
        }
        self.fleet_host_changed(&host, crate::fleetview::What::Sessions);
    }

    pub(super) fn note_host_states(&mut self, host: &str) {
        let tasks = self.host_tasks.get(host).cloned().unwrap_or_default();
        let live = self.host_sessions.get(host).cloned().unwrap_or_default();
        for t in &tasks {
            let now = host_task_word(&live, t).1;
            let key = (host.to_string(), t.id.clone());
            if self.host_seen.get(&key) != Some(&now) {
                log::info!("remote {}: worker {} is {now}", crate::hosts::short(host), t.id);
                self.host_seen.insert(key, now);
            }
        }
    }

    fn worker_rows(&self) -> Vec<WorkerRow> {
        let lines = self.worker_lines();
        self.tasks
            .iter()
            .zip(lines)
            .map(|(t, l)| {
                let tab = self.worker_tab(&t.id);
                let session = tab
                    .map(|x| x.session.id.clone())
                    .or_else(|| self.detached_worker(t).map(|s| s.id.clone()))
                    .unwrap_or_default();
                let question = self.open_asks.get(&session).map(|(_, q)| q.clone());
                let text = if question.is_some() { format!("? {} {} · asks", t.id, t.title) } else { l.text };
                WorkerRow {
                    text,
                    agents: tab
                        .and_then(|x| x.claude.as_ref())
                        .map_or(0, |c| c.workers.iter().filter(|a| a.ended_ms.is_none()).count()),
                    session,
                    blockers: l.blockers,
                    next: l.next,
                    tokens: l.tokens,
                    question,
                    summary: (!t.parent.is_empty() || !t.lesson.is_empty())
                        .then(|| t.briefing.clone())
                        .filter(|b| !b.is_empty()),
                    host: None,
                    at: tab.and_then(|x| x.remote.as_ref()).map(|r| r.host.clone()),
                    held: l.held,
                    queue: None,
                }
            })
            .chain(self.queue_view.worker_rows(&self.tasks))
            .collect()
    }

    pub(super) fn open_all_agents(&mut self) {
        let now = Instant::now();
        let mut order: Vec<usize> = (0..self.tabs.len()).filter(|&i| self.tabs[i].exited.is_none()).collect();
        order.sort_by_key(|&i| (self.tabs[i].waiting_since.is_none(), self.tabs[i].waiting_since, i));
        let (mut items, mut pick) = (vec![], vec![]);
        let ms = now_ms();
        for i in order {
            let t = &self.tabs[i];
            let Some(c) = t.claude.as_ref() else { continue };
            let name = t.name();
            let waiting = match (t.attention(), t.waiting_since) {
                (haetty_proto::wire::Attention::Ask, Some(w)) => {
                    format!("asks · {}", sidebar::age(now.duration_since(w).as_millis() as u64))
                }
                (haetty_proto::wire::Attention::Wait, Some(w)) => {
                    format!("waits · {}", sidebar::age(now.duration_since(w).as_millis() as u64))
                }
                _ if c.busy => "working".into(),
                _ => String::new(),
            };
            let tree = haetty_cc::agents::tree(&c.workers);
            let shown: Vec<_> = tree
                .iter()
                .filter(|a| a.ended_ms.is_none())
                .chain(tree.iter().filter(|a| a.ended_ms.is_some()).take(3))
                .collect();
            if shown.is_empty() {
                items.push((format!("{name} · no agents"), waiting.clone()));
                pick.push(i);
            }
            for a in shown {
                let glyph = if a.asking {
                    "?"
                } else if a.ended_ms.is_some() {
                    "✓"
                } else if a.background {
                    "◌"
                } else {
                    "●"
                };
                let el = sidebar::age(a.ended_ms.unwrap_or(ms).saturating_sub(a.started_ms));
                let what = if a.ended_ms.is_none() && !a.tool.is_empty() {
                    format!(" {} {}", a.tool, a.target)
                } else {
                    String::new()
                };
                let indent = "  ".repeat(a.depth.max(1) as usize - 1);
                items.push((
                    format!(
                        "{name} · {indent}{glyph} {} {}{what}",
                        if a.kind.is_empty() { "agent" } else { &a.kind },
                        sidebar::short_model(&a.model)
                    ),
                    if waiting.is_empty() { el } else { format!("{waiting} · {el}") },
                ));
                pick.push(i);
            }
        }
        self.agent_pick = pick;
        self.palette = Some(crate::ui::Palette::agents(items));
        self.recompose();
    }

    pub(super) fn sidebar_cols(&self) -> Option<(u16, u16)> {
        let w = self.panel_cols().max(self.overlay_cols());
        (w > 0).then(|| (self.grid.cols - w, self.grid.cols))
    }

    pub(super) fn sidebar_click(&mut self) -> bool {
        let Some((x0, _)) = self.sidebar_cols() else { return false };
        let (col, row) = self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid);
        if col < x0 || row < self.top() {
            return false;
        }
        let y = (row - self.top()) as usize;
        if let Some((_, hit)) = self.sidebar_hits.iter().find(|(r, _)| *r == y).cloned() {
            self.sidebar_act(hit);
        }
        true
    }

    pub(super) fn sidebar_act(&mut self, hit: Hit) {
        match hit {
            Hit::Fold(s) => {
                if let Some(i) = self.folded.iter().position(|x| *x == s) {
                    self.folded.remove(i);
                } else {
                    self.folded.push(s);
                }
                self.save_ui();
            }
            Hit::Agent(id) => {
                self.sidebar_focus = false;
                self.open_agent(&id);
            }
            Hit::Sessions => self.open_sessions(),
            Hit::Processes => self.open_processes(),
            Hit::Connections => {
                self.sidebar_focus = false;
                self.open_connections();
            }
            Hit::Answer(sid) => {
                if let Some((_, q)) = self.open_asks.get(&sid).cloned() {
                    self.sidebar_overlay = false;
                    self.sidebar_focus = false;
                    self.palette = Some(crate::ui::Palette::answer(sid, q));
                    self.recompose();
                }
            }
            Hit::Queue(hint) => self.show_hint(hint),
            Hit::Worker(at) => {
                if let Some(s) = at.without_a_tab(&self.detached_workers).cloned() {
                    if s.state == haetty_proto::SessionState::Held {
                        if let Err(e) = self.client.start_held(&s.id, haetty_proto::wire::Origin::Human) {
                            self.show_hint(format!("worker not started: {e}"));
                            return;
                        }
                    }
                    if let Err(e) = self.reattach(&s) {
                        self.show_hint(format!("worker not opened: {e}"));
                    }
                    self.detached_workers.retain(|x| x.id != s.id);
                }
                if let Some(tab) = at.tab(&self.tabs) {
                    self.sidebar_overlay = false;
                    self.sidebar_focus = false;
                    self.select(tab.index());
                }
            }
            Hit::File(path) => {
                let full = self.full_path(&path);
                self.sidebar_overlay = false;
                self.sidebar_focus = false;
                self.open_file_diff(&full);
            }
            Hit::Panel => self.panel_toggle(),
            Hit::Step(id) => self.panel_step(id),
            Hit::Note => self.open_note(),
            Hit::Lessons => self.open_lessons(),
            Hit::Summary(path) => self.open_text_file(&path),
            Hit::Device(key) => self.device_go(&key, self.mods.shift_key()),
        }
        self.full = true;
        self.recompose();
    }

    pub(super) fn sidebar_key(&mut self, chord: &Chord) -> bool {
        if !self.sidebar_keys() {
            return false;
        }
        let n = self.sidebar_hits.len();
        let sel = self.sidebar_sel.unwrap_or_else(|| sidebar::start(&self.sidebar_hits)).min(n.saturating_sub(1));
        let plain = !(chord.ctrl || chord.alt || chord.sup);
        let at = self.sidebar_hits.get(sel).map(|(_, h)| h.clone());
        match chord.key.as_str() {
            _ if !plain => {}
            "escape" => {
                if self.overlay_cols() > 0 {
                    self.sidebar_overlay = false;
                } else {
                    self.sidebar_focus = false;
                }
                self.full = true;
            }
            "+" | "=" => self.panel_resize(1),
            "-" | "_" => self.panel_resize(-1),
            "down" | "j" if self.panel_scrolls_at(at.as_ref(), 1) => {}
            "up" | "k" if self.panel_scrolls_at(at.as_ref(), -1) => {}
            "down" | "j" => self.sidebar_sel = Some((sel + 1).min(n.saturating_sub(1))),
            "up" | "k" => self.sidebar_sel = Some(sel.saturating_sub(1)),
            "enter" => {
                if let Some((_, h)) = self.sidebar_hits.get(sel).cloned() {
                    if !(matches!(h, Hit::Panel) && self.panel_reread()) {
                        self.sidebar_act(h);
                    }
                }
            }
            "p" | "c" | "s" | "g" => {
                if let Some((_, Hit::Device(key))) = self.sidebar_hits.get(sel).cloned() {
                    self.device_key(&chord.key, &key);
                }
            }
            "left" | "right" => {
                let y = self.sidebar_hits.get(sel).map_or(0, |(y, _)| *y);
                let title = self
                    .sidebar_hits
                    .iter()
                    .rev()
                    .find(|(r, h)| *r <= y && matches!(h, Hit::Fold(_)))
                    .map(|(_, h)| h.clone());
                if let Some(Hit::Fold(s)) = title {
                    let folded = self.folded.contains(&s);
                    if folded == (chord.key == "right") {
                        self.sidebar_act(Hit::Fold(s));
                    }
                }
            }
            _ => {}
        }
        self.recompose();
        true
    }

    pub(super) fn open_agent(&mut self, id: &str) {
        let Some(info) = self.tab().claude.clone() else { return };
        let Some(agent) = info.workers.iter().find(|a| a.id == id).cloned() else { return };
        let path = agentview::transcript_of(&info.transcript, id);
        let note = match &path {
            Some(_) => Some("reading the record…".to_string()),
            None => Some("no record: the agent's transcript is not known yet".to_string()),
        };
        self.agent_view = Some(AgentView { agent, record: None, note, scroll: 0 });
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
        self.host_view = None;
        self.transfers.view = None;
        if let Some(p) = path {
            self.read_record(id.to_string(), p);
        }
        self.full = true;
        self.recompose();
    }

    fn read_record(&self, id: String, path: std::path::PathBuf) {
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-record".into()).spawn(move || {
            let r = agentview::read(&path).map_err(|e| match e.kind() {
                std::io::ErrorKind::NotFound => "no record yet (Claude Code writes it a little later)".to_string(),
                _ => format!("the record could not be read: {e}"),
            });
            let _ = proxy.send_event(UserEvent::Sidebar(SidebarEvent::Record(id, r)));
        });
    }

    pub(super) fn agent_key(&mut self, chord: &Chord) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let w = (self.grid.cols - self.panel_cols()).saturating_sub(self.strip_cols()) as usize;
        let Some(v) = self.agent_view.as_mut() else { return false };
        let total = v.lines(w.saturating_sub(4), now_ms()).len();
        match v.key(&chord.key, chord.shift, area, total) {
            agentview::Key::Close => self.agent_view = None,
            agentview::Key::Refresh => {
                let info = self.tab().claude.clone();
                if let Some(v) = self.agent_view.as_mut() {
                    if let Some(a) = info.as_ref().and_then(|i| i.workers.iter().find(|a| a.id == v.agent.id)) {
                        v.agent = a.clone();
                    }
                    let id = v.agent.id.clone();
                    if let Some(p) = info.as_ref().and_then(|i| agentview::transcript_of(&i.transcript, &id)) {
                        self.read_record(id, p);
                    }
                }
            }
            agentview::Key::Stay => {}
        }
        self.full = true;
        self.recompose();
        true
    }

    pub(super) fn sidebar_event(&mut self, ev: SidebarEvent) {
        match ev {
            SidebarEvent::Record(id, r) => {
                if let Some(v) = self.agent_view.as_mut().filter(|v| v.agent.id == id) {
                    match r {
                        Ok(rec) => {
                            v.record = Some(rec);
                            v.note = None;
                        }
                        Err(e) => v.note = Some(e),
                    }
                }
            }
            SidebarEvent::Hosts(list, tailnet, config) => self.hosts_read(list, tailnet, config),
            SidebarEvent::Ping(name, text) => self.host_pinged(&name, text),
            SidebarEvent::TsTried(host, claude, target, tried) => self.ts_tried(host, claude, target, tried),
            SidebarEvent::Tailnet(t) => self.tailnet_read(t),
            SidebarEvent::Unintegrated(found) => self.fg_scanned(found),
            SidebarEvent::Devices(epoch, resolved, hosts) => self.devices_got(epoch, resolved, hosts),
        }
        self.recompose();
    }

    pub(super) fn refresh_workers(&mut self) -> bool {
        self.ask_hosts();
        self.refresh_local_workers()
    }

    pub(super) fn refresh_local_workers(&mut self) -> bool {
        let tasks = self.local_tasks();
        let live = if tasks.is_empty() { vec![] } else { self.client.list_sessions().unwrap_or_default() };
        let detached: Vec<haetty_proto::SessionInfo> = live
            .iter()
            .filter(|s| {
                s.attached == 0
                    && matches!(s.state, haetty_proto::SessionState::Running | haetty_proto::SessionState::Held)
            })
            .filter(|s| self.tabs.iter().all(|t| t.session.id != s.id))
            .filter(|s| tasks.iter().any(|t| t.owns(&super::osc7_path(&s.cwd), &s.id)))
            .cloned()
            .collect();
        let asks: std::collections::HashMap<String, (u64, String)> = if tasks.is_empty() {
            Default::default()
        } else {
            open_asks_of(self.client.messages(None).unwrap_or_default())
        };
        self.start_held_at_once(&tasks, &detached);
        let changed = tasks != self.tasks || detached != self.detached_workers || asks != self.open_asks;
        self.tasks = tasks;
        self.detached_workers = detached;
        self.open_asks = asks;
        let lessons = self.sync_lessons(&live);
        let limits = crate::config::limits_from_config(&self.cfg);
        let queue = self.queue_view.refresh(&crate::orchcli::store_dir(), self.cfg.orch.on, &limits);
        changed || lessons || queue
    }

    fn start_held_at_once(&mut self, tasks: &[crate::tasks::Task], detached: &[haetty_proto::SessionInfo]) {
        if !self.cfg.mcp_task_at_once {
            return;
        }
        for s in detached.iter().filter(|s| s.state == haetty_proto::SessionState::Held) {
            let Some(t) = tasks.iter().find(|t| t.owns(&super::osc7_path(&s.cwd), &s.id)) else { continue };
            if t.by.is_empty() || self.at_once_refused(s) || !self.at_once_started.insert(s.id.clone()) {
                continue;
            }
            log::info!("session {}: started at once (mcp-task-start) for task {} made by {}", s.id, t.id, t.by);
            if let Err(e) = self.client.start_held(&s.id, haetty_proto::wire::Origin::Human) {
                log::warn!("session {}: start failed: {e}", s.id);
            }
        }
    }

    pub(super) fn sidebar_tick(&mut self, now: Instant) -> Option<Instant> {
        let devices = self.devices_tick(now);
        if !self.sidebar_visible() || self.tabs.is_empty() {
            return None;
        }
        let mut next: Option<Instant> = devices;
        let mut redraw = false;
        if self.cfg.sidebar_workers {
            if self.workers_at.is_none_or(|t| now.duration_since(t) >= WORKERS_EVERY) {
                self.workers_at = Some(now);
                redraw |= self.refresh_workers();
            }
            next = min(next, self.workers_at.map(|t| t + WORKERS_EVERY));
        }
        if self.lessons_at.is_none_or(|t| now.duration_since(t) >= LESSONS_EVERY) {
            self.lessons_at = Some(now);
            redraw |= self.lessons_tick();
        }
        next = min(next, self.lessons_at.map(|t| t + LESSONS_EVERY));
        next = min(next, self.tools_tick(now));
        if self.token_status || self.clear_hint > 0 {
            self.ask_tokens(now);
            next = min(next, self.tokens_at.map(|t| t + super::app_query::TOKENS_EVERY));
        }
        let i = self.active;
        let shell = self.tabs[i].claude.is_none() && !haetty_cc::settings::is_claude(&self.tabs[i].spec.program);
        if shell || self.tabs[i].remote.is_some() {
            let due = self.tabs[i].git_sum_at.is_none_or(|t| now.duration_since(t) >= GIT_EVERY);
            if due && !self.tabs[i].git_sum_busy {
                self.tabs[i].git_sum_at = Some(now);
                self.fill_from_last(i);
                let q = Query::GetGitDiff { session: self.tabs[i].session.id.clone(), scope: GitScope::Summary };
                self.tabs[i].git_sum_busy = self.ask_tab(i, q);
            }
            next = min(next, self.tabs[i].git_sum_at.map(|t| t + GIT_EVERY));
        }
        if cfg!(windows) {
            next = min(next, self.fg_scan_tick(now));
        } else if shell && self.tabs[i].remote.is_none() {
            if self.tabs[i].fg_at.is_none_or(|t| now.duration_since(t) >= FG_EVERY) {
                self.tabs[i].fg_at = Some(now);
                let fg =
                    self.tabs[i].shell_pid().and_then(|p| crate::fgproc::kinds_of(&[p]).into_iter().next().flatten());
                if fg != self.tabs[i].fg_claude {
                    log::debug!(
                        "tab {}: claude in front: {}",
                        self.tabs[i].session.id,
                        crate::fgproc::kind_word(fg.as_ref())
                    );
                    self.tabs[i].fg_claude = fg;
                    redraw = true;
                }
            }
            if cfg!(target_os = "linux") {
                next = min(next, self.tabs[i].fg_at.map(|t| t + FG_EVERY));
            }
        }
        if self.cfg.sidebar_log {
            let at = (self.tabs[i].remote.as_ref().map(|r| r.host.clone()), self.tabs[i].session.id.clone());
            let due = self.tabs[i].log_at.is_none_or(|t| now.duration_since(t) >= LOG_EVERY);
            if due && !self.log_reading.contains(&at) {
                self.tabs[i].log_at = Some(now);
                redraw |= self.ask_log(i, at.clone());
            }
            if !self.log_reading.contains(&at) {
                next = min(next, self.tabs[i].log_at.map(|t| t + LOG_EVERY));
            }
        }
        let running = self.tabs[i].claude.as_ref().is_some_and(|c| c.workers.iter().any(|a| a.ended_ms.is_none()));
        if running && self.cfg.sidebar_agents {
            let due = self.sidebar_second.is_none_or(|t| now >= t);
            if due {
                redraw = true;
                self.sidebar_second = Some(now + Duration::from_secs(1));
            }
            next = min(next, self.sidebar_second);
        } else {
            self.sidebar_second = None;
        }
        if redraw {
            self.recompose();
        }
        next
    }
}

pub(super) type LogOf = (Option<String>, String);

enum LogFrom<'a> {
    Here(&'a Client),
    Host(Arc<Client>),
}

#[derive(Debug, PartialEq)]
enum LogRead {
    Now(Option<Vec<LogEvent>>),
    Later,
}

fn read_log(from: LogFrom, session: &str, tell: impl FnOnce(Option<Vec<LogEvent>>) + Send + 'static) -> LogRead {
    let c = match from {
        LogFrom::Here(c) => return LogRead::Now(c.session_log(session).ok()),
        LogFrom::Host(c) => c,
    };
    let session = session.to_string();
    let ask = move || tell(c.session_log(&session).ok());
    match std::thread::Builder::new().name("haetty-log-read".into()).spawn(ask) {
        Ok(_) => LogRead::Later,
        Err(_) => LogRead::Now(None),
    }
}

fn open_asks_of(all: Vec<haetty_proto::wire::WireMessage>) -> std::collections::HashMap<String, (u64, String)> {
    all.into_iter()
        .filter(|m| m.ask && matches!(m.state, MessageState::Queued | MessageState::Delivered))
        .filter(|m| m.remote.is_none())
        .filter_map(|m| Some((m.from.clone()?, (m.id, haetty_cc::msg::first_line(&m.text.0)))))
        .collect()
}

fn min(a: Option<Instant>, b: Option<Instant>) -> Option<Instant> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

fn mark_row(row: &mut [haetty_core::Cell], g: Greys) {
    for c in row.iter_mut().skip(2) {
        if !c.text.is_empty() && c.fg == Some(g.normal) {
            c.fg = Some(g.strong);
            c.flags.0 |= haetty_core::CellFlags::BOLD;
        }
    }
    if let Some(c) = row.get_mut(1) {
        *c = haetty_core::Cell { text: "›".into(), fg: Some(g.strong), bg: Some(g.bg), ..Default::default() };
    }
}

fn proxy_missing() -> bool {
    static RUN: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    static SEEN: ProxySeen = ProxySeen::new();
    cfg!(windows)
        && RUN
            .get_or_init(|| haetty_daemon::Config::default_for_user().ok().map(|c| c.run_dir))
            .as_deref()
            .is_some_and(|run| SEEN.missing(run))
}

struct ProxySeen(std::sync::atomic::AtomicBool);

impl ProxySeen {
    const fn new() -> Self {
        Self(std::sync::atomic::AtomicBool::new(false))
    }

    fn missing(&self, run_dir: &std::path::Path) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        if self.0.load(Relaxed) {
            return false;
        }
        let missing = proxy_missing_in(run_dir);
        if !missing {
            self.0.store(true, Relaxed);
        }
        missing
    }
}

fn proxy_warning(integration: bool, missing: fn() -> bool, claude_seen: bool) -> bool {
    integration && !claude_seen && missing()
}

fn proxy_missing_in(run_dir: &std::path::Path) -> bool {
    !run_dir.join("bin").join("claude.exe").is_file()
}

fn host_task_word(live: &[haetty_proto::SessionInfo], t: &crate::tasks::Task) -> (&'static str, &'static str) {
    let s = crate::coord::task_session(t, live);
    let asks = s.is_some_and(|s| s.state == haetty_proto::SessionState::Running && s.attention == Attention::Ask);
    let st = crate::coord::task_state(s);
    if asks {
        ("?", "asks")
    } else {
        (st.glyph(), st.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{read_msg, write_msg, ClientMsg, DaemonMsg, VERSION};

    fn host(answers: bool) -> Client {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            assert!(matches!(read_msg::<ClientMsg>(&mut s), Ok(ClientMsg::Hello { .. })));
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                if let (ClientMsg::GetSessionLog { session }, true) = (m, answers) {
                    write_msg(&mut s, &DaemonMsg::SessionLog { session, events: vec![] }).unwrap();
                }
            }
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        let s = haetty_proto::transport::Stream::pipes(s.try_clone().unwrap(), s);
        Client::over(s, haetty_proto::Role::Control, "test").unwrap()
    }

    #[test]
    fn the_log_of_a_host_that_does_not_answer_does_not_hold_the_window() {
        let (tell, told) = std::sync::mpsc::channel();
        let start = Instant::now();
        let r = read_log(LogFrom::Host(Arc::new(host(false))), "s1", move |l| tell.send(l).unwrap());
        assert!(start.elapsed() < Duration::from_secs(2), "the window waited {:?}", start.elapsed());
        assert_eq!(r, LogRead::Later);
        assert_eq!(told.recv_timeout(Duration::from_secs(30)), Ok(None), "no answer: the log that is shown stays");
    }

    #[test]
    fn only_read_log_asks_for_a_log_and_only_this_computer_is_asked_at_once() {
        let source = include_str!("app_sidebar.rs").split("#[cfg(test)]\nmod tests").next().unwrap();
        let (before, rest) = source.split_once("\nfn read_log(").expect("read_log");
        let (_, after) = rest.split_once("\n}\n").expect("its end");
        for part in [before, after] {
            let direct: Vec<&str> = part.lines().filter(|l| l.contains("session_log(")).collect();
            assert!(direct.is_empty(), "the window's thread would wait for the host: {direct:?}");
        }
        let at_once: Vec<&str> = source.lines().filter(|l| l.contains("LogFrom::Here(")).map(str::trim).collect();
        assert_eq!(
            at_once,
            [
                "None => LogFrom::Here(&self.client),",
                "LogFrom::Here(c) => return LogRead::Now(c.session_log(session).ok()),"
            ]
        );
    }

    #[test]
    fn the_log_of_a_host_comes_later_and_the_one_of_this_computer_at_once() {
        let (tell, told) = std::sync::mpsc::channel();
        assert_eq!(read_log(LogFrom::Host(Arc::new(host(true))), "s1", move |l| tell.send(l).unwrap()), LogRead::Later);
        assert_eq!(told.recv_timeout(Duration::from_secs(30)), Ok(Some(vec![])));
        let here = read_log(LogFrom::Here(&host(true)), "s1", |_| panic!("said twice"));
        assert_eq!(here, LogRead::Now(Some(vec![])));
    }

    #[test]
    fn the_proxy_is_missing_only_when_the_daemon_made_no_claude_in_its_folder() {
        let run = haetty_testkit::run_dir("sidebar-proxy-missing");
        assert!(
            !run.join("haetty-headless.exe").is_file()
                && !haetty_proto::product::exe_path().with_file_name("haetty-headless.exe").is_file(),
            "no haetty-headless.exe beside this test program, as beside a build's deps copy of haetty.exe"
        );
        assert!(super::proxy_missing_in(&run), "no proxy folder: missing");
        std::fs::create_dir_all(run.join("bin")).unwrap();
        assert!(super::proxy_missing_in(&run), "an empty proxy folder: missing");
        std::fs::write(run.join("bin").join("claude.exe"), b"x").unwrap();
        assert!(
            !super::proxy_missing_in(&run),
            "the daemon made bin\\claude.exe: not missing, wherever this window's own program is"
        );
        haetty_testkit::remove_dir_all(&run);
    }

    #[test]
    fn a_proxy_folder_the_daemon_makes_after_the_window_first_looked_is_seen() {
        let run = haetty_testkit::run_dir("sidebar-proxy-later");
        let seen = super::ProxySeen::new();
        assert!(seen.missing(&run), "the window drew before the daemon made its proxy folder");
        std::fs::create_dir_all(run.join("bin")).unwrap();
        std::fs::write(run.join("bin").join("claude.exe"), b"x").unwrap();
        assert!(!seen.missing(&run), "the daemon made bin\\claude.exe after the window first looked");
        std::fs::remove_file(run.join("bin").join("claude.exe")).unwrap();
        assert!(!seen.missing(&run), "once seen, the window does not look again");
        haetty_testkit::remove_dir_all(&run);
    }

    #[test]
    fn the_proxy_warning_goes_once_the_tab_has_claude_and_without_the_integration() {
        use super::proxy_warning;
        assert!(proxy_warning(true, || true, false));
        assert!(!proxy_warning(true, || true, true), "claude seen in the tab");
        assert!(!proxy_warning(false, || true, false), "claude-integration = false");
        assert!(!proxy_warning(true, || false, false), "the proxy is there");
    }

    #[test]
    fn a_question_to_another_machine_is_not_one_the_person_here_can_answer() {
        use haetty_proto::wire::{MessageState, RemoteMark, Secret, WireMessage};
        let ask = |id: u64, remote: Option<RemoteMark>| WireMessage {
            id,
            from: Some(format!("s{id}")),
            from_name: String::new(),
            to: None,
            ask: true,
            state: MessageState::Queued,
            at_ms: 0,
            text: Secret("which one?".into()),
            answer: None,
            depth: 0,
            remote,
        };
        let far = RemoteMark { host: "pauli".into(), tab: "t3".into(), out: true, note: String::new() };
        let open = super::open_asks_of(vec![ask(1, None), ask(2, Some(far))]);
        assert_eq!(open.keys().collect::<Vec<_>>(), vec!["s1"], "only the local question is listed");
    }

    #[test]
    fn the_shown_file_row_is_marked() {
        use crate::ui::{put, Greys};
        use haetty_core::{Cell, Rgb};
        let g = Greys::from(Rgb { r: 220, g: 220, b: 220 }, Rgb { r: 30, g: 30, b: 30 });
        let mut row = vec![Cell::default(); 12];
        put(&mut row, 2, "a.rs", g.normal, g.bg, false);
        super::mark_row(&mut row, g);
        assert_eq!(row[1].text, "›");
        assert_eq!(row[2].fg, Some(g.strong));
        assert_eq!(row[6].text, "");
    }
}

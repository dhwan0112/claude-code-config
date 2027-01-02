use std::collections::HashMap;
use std::path::{Path, PathBuf};

use haetty_cc::workflow::{Goal, GoalSource, Workflow};
use haetty_core::{Cell, MouseButton};
use haetty_proto::wire::ClaudeInfo;

use super::{UserEvent, Win};
use crate::keymap::Action;
use crate::outer_layout::{panel_rows, PANEL_MAX_ROWS, PANEL_MIN_ROWS, SIDE_TOP_MIN_ROWS};
use crate::paneldraw::{self, Spec};
use crate::panelnotes;
use crate::panelprog::{self, Chosen, Event, Facts, ProgState, Program, Start};
use crate::paneltail::{Snap, Tail, READ_CAP};
use crate::paneltext::{self, FileText, Problem, Trigger};
use crate::panelusage::Rings;
use crate::panelview::{
    self, program_step, Change, Confirmed, Content, Panel, PersonAction, ProgramCommand, ProgramStep, ReadProblem,
    Refused, Registry, Situation, TabFold, UserFile, View, ViewFile, UI_CONFIRMED_KEY,
};
use crate::panes::TabId;
use crate::sidebar::{self, Hit};
use crate::ui::{blank, Greys, Palette};

const OFF_HINT: &str = "the panel is off: sidebar-panel = on in the config turns it on";
const DOCKED_HINT: &str = "the panel is part of the docked sidebar: Ctrl+Shift+S shows it";
const GRAPH_HINT: &str = "the big workflow graph opens from the Workflow view";
const WHEEL_LINES: isize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Sig {
    path: PathBuf,
    updated_ms: u64,
    turns: u32,
    busy: bool,
}

#[derive(Default)]
struct TabPanel {
    fold: TabFold,
    tail: Option<Box<Tail>>,
    busy: bool,
    again: bool,
    sig: Option<Sig>,
    snap: Option<Snap>,
    read_once: bool,
}

#[derive(Debug)]
pub struct PanelRead {
    pub uid: TabId,
    pub tail: Box<Tail>,
    pub snap: Snap,
    pub more: bool,
}

#[derive(Debug)]
pub struct PanelFile {
    pub name: String,
    pub text: FileText,
    pub read_ms: u64,
}

pub struct PanelState {
    pub registry: Registry,
    pub view: Panel,
    tabs: HashMap<TabId, TabPanel>,
    usage: HashMap<TabId, Rings>,
    files: HashMap<String, PanelFile>,
    reading: HashMap<String, bool>,
    scroll: usize,
    drag: Option<u16>,
    drag_from: u16,
    armed: bool,
    pick: Vec<String>,
    pub prog: ProgState,
    minimised: bool,
}

pub fn load_registry() -> Registry {
    match UserFile::read(&crate::config::file_path()) {
        Ok(user) => {
            let registry = panelview::parse(&user);
            for e in registry.mistakes() {
                log::warn!("{}", e.logged());
            }
            registry
        }
        Err(ReadProblem::Io(kind)) => {
            log::debug!("panel views: the config file was not read ({kind:?})");
            Registry::default()
        }
        Err(ReadProblem::NotTheUserFile) => Registry::default(),
    }
}

pub fn goal_of(task: Option<&str>, name: &str, found: Option<&Goal>) -> Option<String> {
    let mut w = Workflow::default();
    if let Some(t) = task {
        w.offer_goal(GoalSource::Task, t);
    }
    if let Some(g) = found {
        w.offer_goal(g.source, &g.text);
    }
    w.offer_goal(GoalSource::SessionName, name);
    w.goal.map(|g| g.text)
}

impl PanelState {
    pub fn new(saved: &[(String, String)]) -> PanelState {
        PanelState::with(load_registry(), saved)
    }

    fn with(registry: Registry, saved: &[(String, String)]) -> PanelState {
        let view = Panel::from_saved(&registry, saved.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        let confirmed = saved
            .iter()
            .find(|(k, _)| k == UI_CONFIRMED_KEY)
            .map_or_else(Confirmed::default, |(_, v)| Confirmed::from_saved(v));
        PanelState {
            registry,
            view,
            tabs: HashMap::new(),
            usage: HashMap::new(),
            files: HashMap::new(),
            reading: HashMap::new(),
            scroll: 0,
            drag: None,
            drag_from: 0,
            armed: false,
            pick: vec![],
            prog: ProgState::new(confirmed),
            minimised: false,
        }
    }

    pub fn saved(&self) -> Vec<(String, String)> {
        let base = Panel::new(&self.registry);
        let (key, hashes) = self.prog.confirmed.saved();
        self.view
            .saved()
            .into_iter()
            .zip(base.saved())
            .filter(|(now, was)| now.1 != was.1)
            .map(|(now, _)| (now.0.to_string(), now.1))
            .chain((!hashes.is_empty()).then(|| (key.to_string(), hashes)))
            .collect()
    }

    fn sample(&mut self, uid: TabId, live: &[TabId], info: Option<&ClaudeInfo>, turn_ended: bool, new_session: bool) {
        self.usage.retain(|u, _| live.contains(u) && !(new_session && *u == uid));
        if let Some(info) = info.filter(|_| self.registry.has_usage()) {
            self.usage.entry(uid).or_default().offer(info, turn_ended);
        }
    }

    pub fn decide(&mut self, uid: TabId, waiting: bool, empty: bool) -> Option<bool> {
        let t = self.tabs.entry(uid).or_default();
        if t.fold.auto().is_none() && !waiting {
            t.fold.first_frame(&self.view, &self.registry, empty);
        }
        self.view.folded(&t.fold, &self.registry)
    }

    fn folded_in(&self, uid: TabId) -> bool {
        let tf = self.tabs.get(&uid).map(|t| t.fold).unwrap_or_default();
        self.view.folded(&tf, &self.registry) != Some(false)
    }

    fn current(&self) -> Option<&View> {
        self.view.current(&self.registry)
    }

    pub fn file_view(&self) -> Option<(String, ViewFile)> {
        let v = self.current()?;
        v.content.file().map(|f| (v.name.clone(), f.clone()))
    }

    fn current_file(&self) -> Option<&PanelFile> {
        let (name, _) = self.file_view()?;
        self.files.get(&name)
    }

    fn tail_lines(&self) -> Option<usize> {
        self.current()?.content.tail_lines()
    }

    fn lay_notes(&mut self, w: usize) {
        let Some(wrap) = self.current().and_then(|v| v.content.notes_wrap()) else { return };
        let Some((name, _)) = self.file_view() else { return };
        if let Some(PanelFile { text: FileText::Notes(n), .. }) = self.files.get_mut(&name) {
            n.lay(paneldraw::text_cols(w), wrap);
        }
    }

    fn scroll_by(&mut self, delta: isize, total: usize, room: usize) -> bool {
        let delta = if self.tail_lines().is_some() { -delta } else { delta };
        let to = paneltext::scrolled(self.scroll, delta, total, room);
        std::mem::replace(&mut self.scroll, to) != to
    }

    fn keep(&mut self, read: PanelFile, scrolled_up: bool) {
        let current = self.file_view().is_some_and(|(name, _)| name == read.name);
        if !(scrolled_up && current) {
            self.files.insert(read.name.clone(), read);
        }
    }
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default())
}

fn describe(c: &Change) -> String {
    match c {
        Change::Nothing => "nothing changed".into(),
        Change::View { from, to } => format!("view {from} -> {to}"),
        Change::Folded => "folded".into(),
        Change::Unfolded => "unfolded".into(),
        Change::Standing(s) => format!("fold: {}", s.word()),
        Change::Rows(n) => format!("height {n} rows"),
    }
}

fn refused(r: &Refused) -> String {
    match r {
        Refused::UnknownView(n) => format!("no panel view named {n:?}"),
        Refused::NoView => "every panel view is hidden".into(),
    }
}

fn strong_row(row: &mut [Cell], g: Greys) {
    for c in row.iter_mut().skip(2).filter(|c| !c.text.trim().is_empty()) {
        c.fg = Some(g.strong);
    }
}

fn outline_row(w: usize, g: Greys) -> Vec<Cell> {
    let mut row = vec![Cell { text: "─".into(), ..blank(g.strong, g.bg) }; w];
    if let Some(c) = row.first_mut() {
        c.text = "├".into();
    }
    row
}

impl Win {
    pub(super) fn panel_on(&self) -> bool {
        self.cfg.sidebar_panel && self.panel_cols() > 0
    }

    fn panel_transcript(&self) -> Option<PathBuf> {
        let t = self.tab();
        if t.remote.is_some() {
            return None;
        }
        let c = t.claude.as_deref()?;
        (!c.transcript.is_empty()).then(|| PathBuf::from(&c.transcript))
    }

    pub(super) fn panel_decide(&mut self) {
        if !self.panel_on() {
            return;
        }
        let uid = self.tab().uid;
        let remote = self.tab().remote.is_some();
        let waiting = self.panel_transcript().is_some() && !self.panel.tabs.get(&uid).is_some_and(|t| t.read_once);
        let data = self.panel.tabs.get(&uid).and_then(|t| t.snap.as_ref());
        let empty = !remote && self.panel.current().is_none_or(|v| paneldraw::is_empty(v, data));
        self.panel.decide(uid, waiting, empty);
        if waiting {
            self.panel_follow(false);
        }
        let unread = self
            .panel
            .file_view()
            .is_some_and(|(n, _)| !self.panel.files.contains_key(&n) && !self.panel.reading.contains_key(&n));
        if unread {
            self.panel_text_trigger(Trigger::Switch);
        }
        self.panel.lay_notes(usize::from(self.panel_cols()));
    }

    pub(super) fn panel_split(&self, h: usize) -> Option<(usize, usize)> {
        if !self.panel_on() {
            return None;
        }
        let folded = self.panel.folded_in(self.tab().uid);
        let n = panel_rows(h.min(usize::from(u16::MAX)) as u16, self.panel.view.rows(), folded) as usize;
        (n > 0).then(|| (h.saturating_sub(n + 1), n))
    }

    fn panel_area(&self) -> usize {
        usize::from(self.grid.rows.saturating_sub(self.top() + self.status_rows()))
    }

    fn panel_key_text(&self, a: Action) -> String {
        self.keys.chord_for(a).map(|c| c.to_string()).unwrap_or_default()
    }

    pub(super) fn sidebar_with_panel(
        &self,
        mut m: sidebar::Model,
        w: usize,
        h: usize,
        g: Greys,
    ) -> (Vec<Vec<Cell>>, Vec<(usize, Hit)>) {
        let devices = self.device_rows();
        let Some((top_h, n)) = self.panel_split(h) else { return sidebar::draw_with(&m, &devices, w, h, g) };
        let uid = self.tab().uid;
        let folded = self.panel.folded_in(uid);
        let Some(view) = self.panel.current() else { return sidebar::draw_with(&m, &devices, w, h, g) };
        let tab = self.tab();
        let remote = tab.remote.is_some();
        let data = self.panel.tabs.get(&uid).and_then(|t| t.snap.as_ref());
        let found = data.and_then(|d| d.workflow.goal.as_ref());
        let name = tab.claude.as_deref().map(|c| c.name.as_str()).unwrap_or_default();
        let task = tab.task.as_ref().map(|(_, title)| title.as_str());
        let goal = goal_of(task, name, found);
        let hint = self.panel_key_text(if folded { Action::PanelFold } else { Action::PanelView });
        let plain = Spec {
            view,
            data,
            goal: goal.as_deref(),
            remote,
            folded,
            hint: &hint,
            selected: None,
            mark: None,
            file: self.panel.current_file().map(|f| &f.text),
            read_ms: self.panel.current_file().map_or(0, |f| f.read_ms),
            scroll: self.panel.scroll,
            prog: self.panel_prog_draw(view),
            usage: tab.claude.as_deref().map(|c| (c, self.panel.usage.get(&uid))),
        };
        let (keys, raw) = (m.keys, m.selected);
        m.keys = false;
        m.selected = None;
        let (mut top, hits) = sidebar::draw_with(&m, &devices, w, top_h, g);
        let (_, panel_hits) = paneldraw::rows(&plain, w, n, g);
        let total = hits.len() + panel_hits.len();
        let at = keys.then(|| raw.unwrap_or_else(|| sidebar::start(&hits)).min(total.saturating_sub(1)));
        let mut mark: Option<String> = None;
        let mut panel_sel = None;
        match at {
            Some(i) if i < hits.len() => {
                m.keys = true;
                m.selected = Some(i);
                top = sidebar::draw_with(&m, &devices, w, top_h, g).0;
                if let Some((_, Hit::Agent(id))) = hits.get(i) {
                    mark = Some(id.clone());
                }
            }
            Some(i) => {
                panel_sel = Some(i - hits.len());
                if let Some((_, Hit::Step(id))) = panel_hits.get(i - hits.len()) {
                    let agent = data.and_then(|d| paneldraw::agent_of_step(d, id));
                    let row = agent.and_then(|a| hits.iter().find(|(_, h)| matches!(h, Hit::Agent(x) if x == a)));
                    if let Some((y, _)) = row {
                        strong_row(&mut top[*y], g);
                    }
                }
            }
            None => {}
        }
        let panel = paneldraw::rows(&Spec { selected: panel_sel, mark: mark.as_deref(), ..plain }, w, n, g);
        let (mut rows, all) = paneldraw::assemble(top, hits, Some(panel), w, g);
        if let Some(rows_asked) = self.panel.drag {
            let y = h.saturating_sub(usize::from(rows_asked) + 1);
            if let Some(slot) = rows.get_mut(y) {
                *slot = outline_row(w, g);
            }
        }
        (rows, all)
    }

    pub(super) fn panel_action(&mut self, a: Action) {
        if !self.cfg.sidebar_panel {
            self.show_hint(OFF_HINT.into());
            return;
        }
        if self.panel_cols() == 0 {
            self.show_hint(DOCKED_HINT.into());
            return;
        }
        match a {
            Action::PanelView => self.panel_act(PersonAction::NextView),
            Action::PanelViewBack => self.panel_act(PersonAction::PrevView),
            Action::PanelFold => {
                let folded = self.panel.folded_in(self.tab().uid);
                self.panel_act(if folded { PersonAction::Unfold } else { PersonAction::Fold });
            }
            Action::PanelFoldWhenEmpty => self.panel_act(PersonAction::FoldWhenEmpty),
            _ => self.panel_views(),
        }
    }

    fn panel_views(&mut self) {
        let shown: Vec<(String, String)> = self
            .panel
            .registry
            .shown_views()
            .map(|v| {
                let now = if v.name == self.panel.view.view() { "current" } else { "" };
                (v.title.clone(), format!("{} {now}", v.content.word()).trim().to_string())
            })
            .collect();
        self.panel.pick = self.panel.registry.shown_views().map(|v| v.name.clone()).collect();
        self.palette =
            Some(Palette::views(shown, self.panel.registry.mistakes().iter().map(|e| e.to_string()).collect()));
        self.recompose();
    }

    pub(super) fn panel_pick(&mut self, i: usize) {
        if let Some(name) = self.panel.pick.get(i).cloned() {
            self.panel_act(PersonAction::Select(name));
        }
        self.recompose();
    }

    fn panel_act(&mut self, a: PersonAction) {
        let uid = self.tab().uid;
        let tf = self.panel.tabs.get(&uid).map(|t| t.fold).unwrap_or_default();
        let result = self.panel.view.act(&tf, &self.panel.registry, a);
        match result {
            Ok(Change::Nothing) => {}
            Ok(change) => {
                log::info!("panel: {}", describe(&change));
                let shown = matches!(change, Change::View { .. } | Change::Unfolded);
                if shown {
                    self.panel.scroll = 0;
                    self.panel_text_trigger(Trigger::Switch);
                }
                self.save_ui();
                self.full = true;
                self.recompose();
                self.panel_follow(true);
            }
            Err(r) => {
                let text = refused(&r);
                self.show_hint(text);
            }
        }
    }

    pub(super) fn panel_resize(&mut self, d: i32) {
        if !self.panel_on() {
            return;
        }
        let n = (i32::from(self.panel.view.rows()) + d).clamp(i32::from(PANEL_MIN_ROWS), i32::from(PANEL_MAX_ROWS));
        self.panel_act(PersonAction::Resize(n as u16));
    }

    pub(super) fn panel_step(&mut self, id: String) {
        if self.panel.current().is_some_and(|v| matches!(v.content, Content::Workflow)) {
            self.open_graph(Some(id));
        } else {
            self.show_hint(GRAPH_HINT.into());
        }
    }

    pub(super) fn panel_text_trigger(&mut self, trigger: Trigger) {
        if !self.panel_on() {
            return;
        }
        let Some((name, file)) = self.panel.file_view() else { return };
        let folded = self.panel.folded_in(self.tab().uid);
        let tail = self.panel.tail_lines().is_some();
        if !paneltext::wants_read(Some(trigger), true, folded)
            || !paneltext::takes(trigger, tail, self.panel_scrolled_up())
        {
            return;
        }
        if let Some(again) = self.panel.reading.get_mut(&name) {
            *again = true;
            return;
        }
        self.panel_text_spawn(name, &file);
    }

    fn panel_text_spawn(&mut self, name: String, file: &ViewFile) {
        let path = file.resolve(&home_dir());
        let content = self.panel.current().map(|v| &v.content);
        let tail = content.and_then(Content::tail_lines);
        let notes = content.and_then(Content::notes_wrap).is_some();
        self.panel.reading.insert(name.clone(), false);
        log::debug!("panel: view file read started");
        let proxy = self.proxy.clone();
        let sent = name.clone();
        let spawned = std::thread::Builder::new().name("haetty-panel-file".into()).spawn(move || {
            let read_ms = super::now_ms();
            let text = match tail {
                Some(most) => paneltext::read_tail(&path, most),
                None if notes => panelnotes::read(&path),
                None => paneltext::read(&path),
            };
            let _ = proxy.send_event(UserEvent::PanelFile(PanelFile { name: sent, text, read_ms }));
        });
        if spawned.is_err() {
            self.panel.reading.remove(&name);
            let text = FileText::Problem(Problem::Unreadable);
            self.panel.files.insert(name.clone(), PanelFile { name, text, read_ms: super::now_ms() });
        }
    }

    pub(super) fn panel_file_got(&mut self, read: PanelFile) {
        let again = self.panel.reading.remove(&read.name).unwrap_or(false);
        let name = read.name.clone();
        let scrolled_up = self.panel_scrolled_up();
        self.panel.keep(read, scrolled_up);
        let current = self.panel.file_view();
        if again && current.as_ref().is_some_and(|(n, _)| *n == name) {
            if let Some((name, file)) = current {
                if !self.panel.folded_in(self.tab().uid) {
                    self.panel_text_spawn(name, &file);
                }
            }
        }
        self.recompose();
    }

    pub(super) fn panel_reread(&mut self) -> bool {
        if self.panel_prog_enter() {
            return true;
        }
        let open = self.panel_on() && self.panel.file_view().is_some() && !self.panel.folded_in(self.tab().uid);
        if open {
            if self.panel.tail_lines().is_some() && std::mem::take(&mut self.panel.scroll) > 0 {
                self.recompose();
            }
            self.panel_text_trigger(Trigger::Enter);
        }
        open
    }

    fn panel_body_top(&self) -> usize {
        1 + usize::from(self.panel.current().map_or(0, View::mistake_rows))
    }

    fn panel_text_room(&self) -> Option<(usize, usize)> {
        let total = match &self.panel.current_file()?.text {
            FileText::Lines(l) => l.len(),
            FileText::Notes(n) => n.len(),
            FileText::Problem(_) => return None,
        };
        let (_, n) = self.panel_split(self.panel_area())?;
        let room = n.saturating_sub(self.panel_body_top());
        Some((total, if self.panel.tail_lines().is_some() { paneltext::tail_room(room) } else { room }))
    }

    fn panel_scrolled_up(&self) -> bool {
        self.panel.tail_lines().is_some()
            && self
                .panel_text_room()
                .is_some_and(|(total, room)| self.panel.scroll.min(paneltext::max_scroll(total, room)) > 0)
    }

    pub(super) fn panel_scroll(&mut self, delta: isize) -> bool {
        let Some((total, room)) = self.panel_text_room() else { return false };
        let moved = self.panel.scroll_by(delta, total, room);
        if moved {
            self.recompose();
            if self.panel.tail_lines().is_some() && self.panel.scroll == 0 {
                self.panel_text_trigger(Trigger::Enter);
            }
        }
        moved
    }

    pub(super) fn panel_scrolls_at(&mut self, hit: Option<&Hit>, delta: isize) -> bool {
        matches!(hit, Some(Hit::Panel)) && !self.panel.folded_in(self.tab().uid) && self.panel_scroll(delta)
    }

    pub(super) fn panel_wheel(&mut self, n: i32) -> bool {
        let program = self.panel.current().is_some_and(|v| v.content.program().is_some());
        let text = self.panel.file_view().is_some() && self.panel_text_room().is_some();
        if !self.panel_on() || !(program || text) {
            return false;
        }
        let Some((top_h, _)) = self.panel_split(self.panel_area()) else { return false };
        let (col, row) = self.pointer();
        let inside = row >= self.top() + top_h as u16 && col + self.panel_cols() >= self.grid.cols;
        if inside && text {
            self.panel_scroll(-(n as isize) * WHEEL_LINES);
        }
        inside
    }

    pub(super) fn panel_data(&self) -> Option<(&Snap, Option<String>)> {
        let uid = self.tab().uid;
        let snap = self.panel.tabs.get(&uid)?.snap.as_ref()?;
        let t = self.tab();
        let name = t.claude.as_deref().map(|c| c.name.as_str()).unwrap_or_default();
        let task = t.task.as_ref().map(|(_, title)| title.as_str());
        Some((snap, goal_of(task, name, snap.workflow.goal.as_ref())))
    }

    pub(super) fn panel_toggle(&mut self) {
        let folded = self.panel.folded_in(self.tab().uid);
        self.panel_act(if folded { PersonAction::Unfold } else { PersonAction::Fold });
    }

    pub(super) fn panel_reload(&mut self) {
        let saved: Vec<(String, String)> =
            self.panel.view.saved().into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let registry = load_registry();
        let changed = registry != self.panel.registry;
        if changed {
            self.panel.view = Panel::from_saved(&registry, saved.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            self.panel.registry = registry;
            self.panel.files.clear();
            self.panel.scroll = 0;
        }
        self.panel_prog_sync();
        self.panel_follow(true);
        if changed {
            self.panel_text_trigger(Trigger::Switch);
        }
    }

    fn panel_wants_journal(&self) -> bool {
        let workflow = self.panel.current().is_some_and(|v| matches!(v.content, Content::Workflow));
        workflow && !self.panel.folded_in(self.tab().uid)
    }

    pub(super) fn panel_sample(&mut self, i: usize, turn_ended: bool, new_session: bool) {
        if self.cfg.sidebar_panel {
            let live: Vec<TabId> = self.tabs.iter().map(|t| t.uid).collect();
            let t = &self.tabs[i];
            let here = i == self.active && t.remote.is_none();
            self.panel.sample(t.uid, &live, t.claude.as_deref(), turn_ended, new_session);
            if turn_ended && here {
                self.panel_text_trigger(Trigger::TurnEnd);
            }
        }
    }

    pub(super) fn panel_follow(&mut self, force: bool) {
        if !self.panel_on() {
            return;
        }
        let live: Vec<TabId> = self.tabs.iter().map(|t| t.uid).collect();
        self.panel.tabs.retain(|u, _| live.contains(u));
        let Some(path) = self.panel_transcript() else { return };
        let Some(info) = self.tab().claude.as_deref() else { return };
        let sig = Sig { path: path.clone(), updated_ms: info.updated_ms, turns: info.turns, busy: info.busy };
        let journal = self.panel_wants_journal();
        let uid = self.tab().uid;
        let t = self.panel.tabs.entry(uid).or_default();
        if !force && t.sig.as_ref() == Some(&sig) {
            return;
        }
        t.sig = Some(sig);
        if t.busy {
            t.again = true;
            return;
        }
        self.panel_spawn(uid, path, journal);
    }

    fn panel_spawn(&mut self, uid: TabId, path: PathBuf, journal: bool) {
        let t = self.panel.tabs.entry(uid).or_default();
        let tail = match t.tail.take() {
            Some(x) if x.path() == path.as_path() => x,
            _ => Box::new(Tail::new(path)),
        };
        t.busy = true;
        log::debug!("panel: reading a tab's transcript (journal {journal})");
        let proxy = self.proxy.clone();
        let spawned = std::thread::Builder::new().name("haetty-panel-read".into()).spawn(move || {
            let mut tail = tail;
            let (snap, more) = tail.step(READ_CAP, journal);
            let _ = proxy.send_event(UserEvent::Panel(PanelRead { uid, tail, snap, more }));
        });
        if spawned.is_err() {
            if let Some(t) = self.panel.tabs.get_mut(&uid) {
                t.busy = false;
            }
        }
    }

    pub(super) fn panel_got(&mut self, read: PanelRead) {
        let uid = read.uid;
        let Some(t) = self.panel.tabs.get_mut(&uid) else { return };
        t.busy = false;
        t.snap = Some(read.snap);
        t.read_once = true;
        let path: &Path = read.tail.path();
        let path = path.to_path_buf();
        t.tail = Some(read.tail);
        let again = std::mem::take(&mut t.again);
        let active = self.tabs.get(self.active).is_some_and(|x| x.uid == uid);
        if (read.more || again) && self.panel_on() && (active || read.more) {
            let journal = active && self.panel_wants_journal();
            self.panel_spawn(uid, path, journal);
        }
        if active {
            self.recompose();
        }
    }

    pub(super) fn panel_press(&mut self, b: MouseButton) -> bool {
        if b != MouseButton::Left || !self.panel_on() || self.palette.is_some() {
            return false;
        }
        let area = self.panel_area();
        let Some((top_h, n)) = self.panel_split(area) else { return false };
        let (col, row) = self.pointer();
        let side = self.panel_cols();
        if row != self.top() + top_h as u16 || col + side < self.grid.cols {
            return false;
        }
        self.panel.armed = true;
        self.panel.drag = Some(n as u16);
        self.panel.drag_from = n as u16;
        self.recompose();
        true
    }

    pub(super) fn panel_motion(&mut self) -> bool {
        if self.panel.drag.is_none() {
            return self.panel.armed;
        }
        let area = self.panel_area();
        let (_, row) = self.pointer();
        let y = usize::from(row.saturating_sub(self.top()));
        let most = area.saturating_sub(usize::from(SIDE_TOP_MIN_ROWS)).min(usize::from(PANEL_MAX_ROWS));
        let least = usize::from(PANEL_MIN_ROWS).min(most);
        let n = area.saturating_sub(y + 1).clamp(least, most.max(least)) as u16;
        if self.panel.drag != Some(n) {
            self.panel.drag = Some(n);
            self.recompose();
        }
        true
    }

    pub(super) fn panel_release(&mut self) -> bool {
        if !std::mem::take(&mut self.panel.armed) {
            return false;
        }
        match self.panel.drag.take() {
            Some(n) if n != self.panel.drag_from => self.panel_act(PersonAction::Resize(n)),
            _ => self.recompose(),
        }
        true
    }
}

impl Win {
    fn panel_prog_wanted(&self) -> Option<(String, u32, ProgramCommand)> {
        let v = self.panel.current()?;
        let (command, fps) = v.content.program()?;
        Some((v.name.clone(), fps, command.clone()))
    }

    fn panel_prog_size(&self) -> Option<(u16, u16)> {
        let (_, n) = self.panel_split(self.panel_area())?;
        let rows = u16::try_from(n.checked_sub(self.panel_body_top())?).ok().filter(|r| *r > 0)?;
        let cols = self.panel_cols().saturating_sub(3);
        (cols >= panelprog::MIN_COLS).then_some((cols, rows))
    }

    fn panel_prog_facts(&self) -> Facts {
        let chosen = match &self.panel.prog.run {
            None => Chosen::Same,
            Some(r) => match (self.panel.registry.get(&r.view), self.panel.current()) {
                (None, _) => Chosen::Removed,
                (Some(v), _) if v.content.program().is_none() => Chosen::NotAProgram,
                (Some(_), cur) if cur.is_none_or(|c| c.name != r.view) => Chosen::OtherView,
                (Some(v), _) => match v.content.program() {
                    Some((command, _)) if *command != r.command => Chosen::NewCommand,
                    _ => Chosen::Same,
                },
            },
        };
        let size = self.size;
        Facts {
            panel_on: self.cfg.sidebar_panel,
            sidebar_shown: self.sidebar_shown,
            chosen,
            open: !self.panel.folded_in(self.tab().uid),
            docked: self.panel_cols() > 0,
            placed: self.panel_prog_size().is_some(),
            covered: self.overlay() != crate::mouse_route::Overlay::None,
            minimised: self.panel.minimised || size.width == 0 || size.height == 0,
            occluded: self.occluded,
        }
    }

    pub(super) fn panel_prog_window(&mut self) {
        self.panel.minimised = self.window.is_minimized() == Some(true);
        self.panel_prog_visibility();
    }

    fn panel_prog_visibility(&self) {
        if let Some(p) = &self.panel.prog.run {
            p.show(self.panel_prog_facts().visibility());
        }
    }

    pub(super) fn panel_prog_sync(&mut self) {
        for _ in 0..2 {
            let wanted = self.panel_prog_wanted();
            if wanted.is_none() {
                self.panel.prog.failed = false;
            }
            let running = self.panel.prog.run.is_some();
            if !running && wanted.is_none() {
                return;
            }
            let facts = self.panel_prog_facts();
            let confirmed = wanted.as_ref().is_some_and(|(_, _, c)| self.panel.prog.confirmed.has(c));
            let step = match (running, self.panel.prog.failed) {
                (false, true) => ProgramStep::Nothing,
                _ => panelprog::step(&facts, running, confirmed),
            };
            match step {
                ProgramStep::Start => self.panel_prog_start(),
                ProgramStep::End => {
                    self.panel_prog_stop();
                    continue;
                }
                ProgramStep::HoldNewCommand => self.panel.prog.held = true,
                ProgramStep::StopDrawing | ProgramStep::ResumeDrawing => self.panel.prog.held = false,
                ProgramStep::AskFirst | ProgramStep::ShowExited | ProgramStep::Nothing => {}
            }
            break;
        }
        self.panel_prog_resize();
        self.panel_prog_visibility();
    }

    fn panel_prog_resize(&mut self) {
        let size = self.panel_prog_size();
        if let (Some((cols, rows)), Some(p)) = (size, self.panel.prog.run.as_mut()) {
            p.resize(cols, rows);
        }
    }

    fn panel_prog_start(&mut self) {
        let Some((view, fps, command)) = self.panel_prog_wanted() else { return };
        let Some((cols, rows)) = self.panel_prog_size() else { return };
        let Some(config) = panelprog::session_config(&command, &home_dir(), &self.theme, cols, rows) else { return };
        let run = self.panel.prog.next_run();
        let visibility = self.panel_prog_facts().visibility();
        let proxy = self.proxy.clone();
        let start = Start { run, view: &view, command: &command, fps, config, visibility };
        self.panel.prog.clear();
        match Program::start(start, move |run, event| {
            let _ = proxy.send_event(UserEvent::PanelProg(run, event));
        }) {
            Ok(p) => {
                log::info!("panel program started, view {view}, pid {}", p.pid());
                self.panel.prog.run = Some(p);
            }
            Err(e) => {
                log::warn!("panel program not started, view {view}: {:?}", e.kind());
                self.panel.prog.failed = true;
            }
        }
    }

    fn panel_prog_stop(&mut self) {
        let Some(p) = self.panel.prog.run.take() else { return };
        if self.panel.prog.ended.is_none() {
            log::info!("panel program ended, view {}, pid {}", p.view, p.pid());
        }
        log::debug!("panel program: {} snapshots taken", p.frames());
        p.end();
        self.panel.prog.clear();
    }

    pub(super) fn panel_prog_end(&mut self, why: Situation) {
        let running = self.panel.prog.run.is_some();
        if program_step(why, running, true) == ProgramStep::End {
            if let Some(p) = self.panel.prog.run.take() {
                if self.panel.prog.ended.is_none() {
                    log::info!("panel program ended, view {}, pid {}", p.view, p.pid());
                }
                log::debug!("panel program: {} snapshots taken", p.frames());
                drop(p);
            }
        }
    }

    pub(super) fn panel_prog_got(&mut self, run: u64, event: Event) {
        let started = std::time::Instant::now();
        let Some(p) = self.panel.prog.run.as_ref().filter(|p| p.run == run) else { return };
        match event {
            Event::Frame(snap) => {
                let patched = self.panel_prog_patch(&snap);
                self.panel.prog.screen = Some(snap);
                if patched {
                    log::trace!("panel event handled in {} us (patched)", started.elapsed().as_micros());
                    return;
                }
            }
            Event::Ended(code) => {
                if program_step(Situation::ProgramExited, true, true) == ProgramStep::ShowExited {
                    log::info!("panel program ended, view {}, pid {}", p.view, p.pid());
                    self.panel.prog.ended = Some(code);
                }
            }
        }
        self.recompose();
        log::trace!("panel event handled in {} us (composed)", started.elapsed().as_micros());
    }

    fn panel_prog_patch(&mut self, snap: &haetty_core::Snapshot) -> bool {
        let st = &self.panel.prog;
        let plain = st.ended.is_none() && !st.held && self.panel.drag.is_none();
        if !plain || self.overlay() != crate::mouse_route::Overlay::None || self.over_terminal() {
            return false;
        }
        let Some((cols, rows)) = self.panel_prog_size() else { return false };
        let Some((top_h, _)) = self.panel_split(self.panel_area()) else { return false };
        if (snap.cols, snap.rows) != (cols, rows) {
            return false;
        }
        let (width, grid_cols, grid_rows) =
            (usize::from(self.panel_cols()), self.grid.cols as usize, self.grid.rows as usize);
        let (x0, y0) = (grid_cols.saturating_sub(width), usize::from(self.top()) + top_h + 1 + self.panel_body_top());
        let Some(comp) = self.composed.as_mut() else { return false };
        if (comp.cols as usize, comp.rows as usize) != (grid_cols, grid_rows) || y0 + usize::from(rows) > grid_rows {
            return false;
        }
        let g = Greys::new(comp.default_fg, comp.default_bg, &self.theme.palette);
        if self.dirty.len() != grid_rows {
            return false;
        }
        for y in 0..rows {
            let at = (y0 + usize::from(y)) * grid_cols + x0;
            for (x, c) in paneldraw::program_cells(snap, y, width, g, false) {
                comp.cells[at + x] = c;
            }
            self.dirty[y0 + usize::from(y)] = true;
        }
        self.redraw();
        true
    }

    fn panel_prog_enter(&mut self) -> bool {
        let Some((_, _, command)) = self.panel_prog_wanted() else { return false };
        if !self.panel_on() || self.panel.folded_in(self.tab().uid) {
            return false;
        }
        let st = &self.panel.prog;
        let waiting = st.run.is_none() || st.ended.is_some() || st.held;
        if !waiting {
            return false;
        }
        self.panel.prog.confirmed.person_confirmed(&command);
        self.panel_prog_stop();
        self.panel_prog_start();
        self.save_ui();
        self.recompose();
        true
    }

    fn panel_prog_draw<'a>(&'a self, view: &'a View) -> Option<paneldraw::ProgDraw<'a>> {
        let (command, _) = view.content.program()?;
        let st = &self.panel.prog;
        let notice = match (&st.run, st.ended, st.held, st.failed) {
            (None, _, _, true) => panelprog::FAILED_LINE.to_string(),
            (None, ..) => panelprog::ask_text(command),
            (Some(_), _, true, _) => panelprog::held_text(command),
            (Some(_), Some(code), ..) => panelprog::ended_text(code),
            _ => String::new(),
        };
        Some(paneldraw::ProgDraw {
            screen: st.screen.as_deref(),
            notice: Some(notice).filter(|n| !n.is_empty()),
            dimmed: st.ended.is_some(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelusage::Series;
    use crate::panelview::{Standing, DEFAULT_ROWS};

    fn state(saved: &[(&str, &str)]) -> PanelState {
        let saved: Vec<(String, String)> = saved.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        PanelState::with(Registry::default(), &saved)
    }

    fn context(v: f32) -> ClaudeInfo {
        ClaudeInfo { context_pct: Some(v), ..ClaudeInfo::default() }
    }

    #[test]
    fn samples_belong_to_one_tab_and_one_conversation() {
        let mut p = state(&[]);
        p.registry = panelview::usage_registry();
        let kept = |p: &PanelState, uid| p.usage.get(&uid).map(|r| r.last(Series::Context, 240));
        p.sample(1, &[1, 2], Some(&context(10.0)), false, false);
        p.sample(2, &[1, 2], Some(&context(70.0)), false, false);
        p.sample(1, &[1, 2], Some(&context(20.0)), false, false);
        assert_eq!((kept(&p, 1), kept(&p, 2)), (Some(vec![10.0, 20.0]), Some(vec![70.0])));
        p.sample(1, &[1, 2], Some(&context(3.0)), false, true);
        assert_eq!((kept(&p, 1), kept(&p, 2)), (Some(vec![3.0]), Some(vec![70.0])), "a new conversation in tab 1");
        p.sample(1, &[1], None, true, false);
        assert_eq!((kept(&p, 1), kept(&p, 2)), (Some(vec![3.0]), None), "tab 2 was closed");
    }

    fn tail_state() -> PanelState {
        let mut p = state(&[]);
        p.registry = panelview::tail_registry();
        let (tf, reg) = (TabFold::default(), p.registry.clone());
        p.view.act(&tf, &reg, PersonAction::Select("log".into())).unwrap();
        p
    }

    fn read_of(name: &str, line: &str) -> PanelFile {
        PanelFile { name: name.into(), text: FileText::Lines(vec![line.into()]), read_ms: 1 }
    }

    #[test]
    fn a_tail_is_scrolled_from_its_end_and_other_files_from_their_top() {
        let mut p = tail_state();
        assert!(!p.scroll_by(1, 40, 12), "already at the newest line");
        assert!(p.scroll_by(-3, 40, 12));
        assert_eq!(p.scroll, 3);
        assert!(p.scroll_by(-99, 40, 12));
        assert_eq!(p.scroll, 28);
        assert!(p.scroll_by(99, 40, 12));
        assert_eq!(p.scroll, 0);
        let mut q = state(&[]);
        assert!(!q.scroll_by(-1, 40, 12) && q.scroll_by(3, 40, 12));
        assert_eq!(q.scroll, 3);
    }

    #[test]
    fn a_read_that_ends_while_the_tail_is_scrolled_up_changes_nothing() {
        let mut p = tail_state();
        let now = |p: &PanelState| p.current_file().map(|f| f.text.clone());
        p.keep(read_of("log", "old"), false);
        p.keep(read_of("log", "new"), true);
        assert_eq!(now(&p), Some(read_of("log", "old").text));
        p.keep(read_of("log", "new"), false);
        assert_eq!(now(&p), Some(read_of("log", "new").text));
        p.keep(read_of("other", "x"), true);
        assert!(p.files.contains_key("other"));
    }

    #[test]
    fn notes_are_laid_to_the_panels_width_and_scrolled_from_their_top() {
        let mut p = state(&[]);
        p.registry = panelview::notes_registry();
        let (tf, reg) = (TabFold::default(), p.registry.clone());
        p.view.act(&tf, &reg, PersonAction::Select("n".into())).unwrap();
        p.lay_notes(20);
        let text = FileText::Notes(panelnotes::Notes::of(&["one two three four".to_string()]));
        p.keep(PanelFile { name: "n".into(), text, read_ms: 1 }, false);
        let rows = |p: &PanelState| match p.current_file().map(|f| &f.text) {
            Some(FileText::Notes(n)) => n.len(),
            _ => 0,
        };
        p.lay_notes(40);
        assert_eq!(rows(&p), 1);
        p.lay_notes(13);
        assert_eq!(rows(&p), 2);
        assert!(!p.scroll_by(-1, 40, 12) && p.scroll_by(3, 40, 12));
        assert_eq!(p.scroll, 3);
    }

    #[test]
    fn nothing_is_sampled_without_a_usage_view() {
        let mut p = state(&[]);
        p.sample(1, &[1], Some(&context(10.0)), true, false);
        assert!(p.usage.is_empty());
    }

    #[test]
    fn auto_decides_once_per_tab_at_its_first_frame() {
        let mut p = state(&[]);
        assert_eq!(p.decide(1, false, true), Some(true));
        assert_eq!(p.decide(2, false, false), Some(false));
        assert_eq!(p.decide(1, false, false), Some(true), "data that comes later does not unfold tab 1");
        assert_eq!(p.decide(2, false, true), Some(false), "an emptied list does not fold tab 2");
    }

    #[test]
    fn a_tab_waiting_for_its_first_read_is_undecided_and_counts_as_folded() {
        let mut p = state(&[]);
        assert_eq!(p.decide(1, true, true), None);
        assert!(p.folded_in(1));
        assert_eq!(p.decide(1, true, false), None);
        assert_eq!(p.decide(1, false, false), Some(false));
        assert_eq!(p.decide(1, false, true), Some(false));
    }

    #[test]
    fn a_tab_switch_shows_each_tabs_decision_under_auto_and_the_persons_state_under_the_others() {
        for (standing, want) in
            [("auto", [Some(true), Some(false)]), ("open", [Some(false); 2]), ("folded", [Some(true); 2])]
        {
            let mut p = state(&[("sidebar-panel-fold", standing)]);
            assert_eq!(p.decide(1, false, true), want[0], "{standing}");
            assert_eq!(p.decide(2, false, false), want[1], "{standing}");
            for _ in 0..3 {
                assert_eq!(p.decide(1, false, false), want[0], "{standing} back to tab 1");
                assert_eq!(p.decide(2, false, true), want[1], "{standing} back to tab 2");
            }
            assert_eq!(p.view.standing().word(), standing);
        }
    }

    #[test]
    fn events_reach_the_panel_only_as_text_never_as_a_fold() {
        let mut p = state(&[]);
        p.decide(1, false, true);
        let before = (p.view.clone(), p.folded_in(1));
        for _ in 0..5 {
            p.decide(1, false, false);
        }
        assert_eq!((p.view.clone(), p.folded_in(1)), before);
        assert_eq!(p.view.standing(), Standing::Auto);
    }

    #[test]
    fn the_persons_state_is_saved_only_where_it_differs_from_the_defaults() {
        let mut p = state(&[]);
        assert!(p.saved().is_empty());
        let tf = TabFold::default();
        let reg = p.registry.clone();
        p.view.act(&tf, &reg, PersonAction::Resize(20)).unwrap();
        p.view.act(&tf, &reg, PersonAction::Fold).unwrap();
        p.view.act(&tf, &reg, PersonAction::NextView).unwrap();
        let saved = p.saved();
        assert_eq!(
            saved,
            [
                ("sidebar-panel-view".to_string(), "todo".to_string()),
                ("sidebar-panel-rows".to_string(), "20".to_string()),
                ("sidebar-panel-fold".to_string(), "folded".to_string()),
            ]
        );
        let back = state(&saved.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>());
        assert_eq!((back.view.view(), back.view.rows(), back.view.standing()), ("todo", 20, Standing::Folded));
        assert_eq!(DEFAULT_ROWS, 14);
    }

    #[test]
    fn the_goal_follows_the_design_order() {
        let found = |s| Goal { text: "from the file".into(), source: s };
        assert_eq!(goal_of(Some("task"), "name", Some(&found(GoalSource::Prompt))).as_deref(), Some("task"));
        assert_eq!(goal_of(None, "name", Some(&found(GoalSource::CustomTitle))).as_deref(), Some("from the file"));
        assert_eq!(goal_of(None, "name", Some(&found(GoalSource::AiTitle))).as_deref(), Some("name"));
        assert_eq!(goal_of(None, "", Some(&found(GoalSource::Prompt))).as_deref(), Some("from the file"));
        assert_eq!(goal_of(None, "", None), None);
    }
}

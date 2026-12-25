use std::collections::HashMap;
use std::path::{Path, PathBuf};

use haetty_cc::workflow::{Goal, GoalSource, Workflow};
use haetty_core::{Cell, MouseButton};

use super::{UserEvent, Win};
use crate::keymap::Action;
use crate::outer_layout::{panel_rows, PANEL_MAX_ROWS, PANEL_MIN_ROWS, SIDE_TOP_MIN_ROWS};
use crate::paneldraw::{self, Spec};
use crate::paneltail::{Snap, Tail, READ_CAP};
use crate::panelview::{
    self, Change, Content, Panel, PersonAction, ReadProblem, Refused, Registry, TabFold, UserFile, View,
};
use crate::panes::TabId;
use crate::sidebar::{self, Hit};
use crate::ui::{blank, Greys, Palette};

const OFF_HINT: &str = "the panel is off: sidebar-panel = on in the config turns it on";
const DOCKED_HINT: &str = "the panel is part of the docked sidebar: Ctrl+Shift+S shows it";
const GRAPH_HINT: &str = "the big workflow graph is not built yet";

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

pub struct PanelState {
    pub registry: Registry,
    pub view: Panel,
    tabs: HashMap<TabId, TabPanel>,
    drag: Option<u16>,
    drag_from: u16,
    armed: bool,
    pick: Vec<String>,
}

pub fn load_registry() -> Registry {
    match UserFile::read(&crate::config::file_path()) {
        Ok(user) => {
            let (registry, bad) = panelview::parse(&user);
            for e in bad {
                log::warn!("panel views: {e}");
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
        PanelState { registry, view, tabs: HashMap::new(), drag: None, drag_from: 0, armed: false, pick: vec![] }
    }

    pub fn saved(&self) -> Vec<(String, String)> {
        let base = Panel::new(&self.registry);
        self.view
            .saved()
            .into_iter()
            .zip(base.saved())
            .filter(|(now, was)| now.1 != was.1)
            .map(|(now, _)| (now.0.to_string(), now.1))
            .collect()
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
        let Some((top_h, n)) = self.panel_split(h) else { return sidebar::draw(&m, w, h, g) };
        let uid = self.tab().uid;
        let folded = self.panel.folded_in(uid);
        let Some(view) = self.panel.current() else { return sidebar::draw(&m, w, h, g) };
        let tab = self.tab();
        let remote = tab.remote.is_some();
        let data = self.panel.tabs.get(&uid).and_then(|t| t.snap.as_ref());
        let found = data.and_then(|d| d.workflow.goal.as_ref());
        let name = tab.claude.as_deref().map(|c| c.name.as_str()).unwrap_or_default();
        let task = tab.task.as_ref().map(|(_, title)| title.as_str());
        let goal = goal_of(task, name, found);
        let hint = self.panel_key_text(if folded { Action::PanelFold } else { Action::PanelView });
        let plain = Spec { view, data, goal: goal.as_deref(), remote, folded, hint: &hint, selected: None, mark: None };
        let (keys, raw) = (m.keys, m.selected);
        m.keys = false;
        m.selected = None;
        let (mut top, hits) = sidebar::draw(&m, w, top_h, g);
        let (_, panel_hits) = paneldraw::rows(&plain, w, n, g);
        let total = hits.len() + panel_hits.len();
        let at = keys.then(|| raw.unwrap_or_else(|| sidebar::start(&hits)).min(total.saturating_sub(1)));
        let mut mark: Option<String> = None;
        let mut panel_sel = None;
        match at {
            Some(i) if i < hits.len() => {
                m.keys = true;
                m.selected = Some(i);
                top = sidebar::draw(&m, w, top_h, g).0;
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
                (v.title.clone(), format!("{} {now}", v.content.kind().name()).trim().to_string())
            })
            .collect();
        self.panel.pick = self.panel.registry.shown_views().map(|v| v.name.clone()).collect();
        self.palette = Some(Palette::views(shown));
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

    pub(super) fn panel_step(&mut self) {
        self.show_hint(GRAPH_HINT.into());
    }

    pub(super) fn panel_toggle(&mut self) {
        let folded = self.panel.folded_in(self.tab().uid);
        self.panel_act(if folded { PersonAction::Unfold } else { PersonAction::Fold });
    }

    pub(super) fn panel_reload(&mut self) {
        let saved: Vec<(String, String)> =
            self.panel.view.saved().into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let registry = load_registry();
        if registry != self.panel.registry {
            self.panel.view = Panel::from_saved(&registry, saved.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            self.panel.registry = registry;
        }
        self.panel_follow(true);
    }

    fn panel_wants_journal(&self) -> bool {
        let workflow = self.panel.current().is_some_and(|v| matches!(v.content, Content::Workflow));
        workflow && !self.panel.folded_in(self.tab().uid)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelview::{Standing, DEFAULT_ROWS};

    fn state(saved: &[(&str, &str)]) -> PanelState {
        let saved: Vec<(String, String)> = saved.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        PanelState::with(Registry::default(), &saved)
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

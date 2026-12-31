use std::cell::Cell;
use std::time::{Duration, Instant};

use super::{Tab, Win};
use crate::geom::Layout;
use crate::keymap::Action;
use crate::tabsets::{self, SavedTab, SavedWindow, Start, WindowRow, LAST};
use crate::winplace::{self, Mon, Place, Size};
use haetty_core::GridSize;
use haetty_proto::wire::{SessionInfo, SessionState};
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;

const GEOMETRY_QUIET: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct WinState {
    pub(super) id: Option<String>,
    pub(super) row: WindowRow,
    pub(super) due: Option<Instant>,
    pub(super) refused: Cell<bool>,
    pub(super) opened: bool,
    pub(super) fit: Option<(Mon, bool)>,
}

impl WinState {
    pub(super) fn of(row: &WindowRow) -> WinState {
        let id = tabsets::window_number(&row.id).map(|_| row.id.clone());
        WinState { id, row: WindowRow { pid: std::process::id(), ..row.clone() }, ..WinState::default() }
    }
}

pub(super) fn me_of(start: &Start) -> &SavedWindow {
    match start {
        Start::Restore { me, .. }
        | Start::Member { me }
        | Start::Adopt { me }
        | Start::Join { me }
        | Start::Fresh { me } => me,
    }
}

pub(super) fn role_name(start: &Start) -> String {
    match start {
        Start::Restore { others, .. } => format!("restores the set ({} other window(s))", others.len()),
        Start::Member { .. } => "a window of the set".into(),
        Start::Adopt { .. } => "adopts a window of the set that no longer runs".into(),
        Start::Join { me } if me.row.id.is_empty() => "a window for one session, outside the set".into(),
        Start::Join { .. } => "joins the running windows".into(),
        Start::Fresh { .. } => "starts without a set".into(),
    }
}

fn mon_of(m: &MonitorHandle, primary: bool) -> Mon {
    Mon {
        name: m.name().unwrap_or_default(),
        x: m.position().x,
        y: m.position().y,
        w: m.size().width,
        h: m.size().height,
        scale: m.scale_factor(),
        primary,
    }
}

pub(super) fn monitors(el: &ActiveEventLoop) -> Vec<Mon> {
    let primary = el.primary_monitor();
    el.available_monitors().map(|m| mon_of(&m, primary.as_ref() == Some(&m))).collect()
}

pub(super) fn monitor_at(mons: &[Mon], at: (i32, i32), size: (u32, u32)) -> Option<usize> {
    let span = |a: i64, al: u32, b: i64, bl: u32| (a + i64::from(al)).min(b + i64::from(bl)) - a.max(b);
    let area = |m: &Mon| {
        let w = span(i64::from(at.0), size.0.max(1), i64::from(m.x), m.w);
        let h = span(i64::from(at.1), size.1.max(1), i64::from(m.y), m.h);
        if w > 0 && h > 0 {
            w * h
        } else {
            0
        }
    };
    let (i, best) = mons.iter().enumerate().map(|(i, m)| (i, area(m))).max_by_key(|&(i, a)| (a, usize::MAX - i))?;
    (best > 0).then_some(i)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Seen {
    pub(super) minimized: bool,
    pub(super) maximized: bool,
    pub(super) outer: Option<(i32, i32)>,
    pub(super) inner: (u32, u32),
    pub(super) scale: f64,
    pub(super) grid: Option<(u16, u16)>,
    pub(super) monitor: Option<Mon>,
}

pub(super) fn seen_row(row: &mut WindowRow, s: &Seen) {
    if s.minimized {
        return;
    }
    let rescaled = row.scale > 0.0 && (row.scale - s.scale).abs() >= winplace::SAME_SCALE;
    if let Some(m) = s.monitor.as_ref().filter(|m| !m.name.is_empty()) {
        row.monitor = m.name.clone();
    }
    row.scale = s.scale;
    row.maximized = s.maximized;
    if s.maximized {
        if rescaled {
            row.width = 0;
            row.height = 0;
        }
        return;
    }
    let at = s.outer.map(|(x, y)| s.monitor.as_ref().map_or((x, y), |m| (x - m.x, y - m.y)));
    row.x = at.map(|a| a.0);
    row.y = at.map(|a| a.1);
    if s.inner.0 > 0 && s.inner.1 > 0 {
        row.width = s.inner.0;
        row.height = s.inner.1;
    }
    if let Some((c, r)) = s.grid {
        row.cols = c;
        row.rows = r;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    pub(super) at: Option<(i32, i32)>,
    pub(super) inner: Option<(u32, u32)>,
}

pub(super) fn refit(m: &Mon, outer: (i32, i32), outer_size: (u32, u32), inner: (u32, u32), shrink: bool) -> Fit {
    let frame = (outer_size.0.saturating_sub(inner.0), outer_size.1.saturating_sub(inner.1));
    let (at, size) = winplace::clamp(m, (outer.0 - m.x, outer.1 - m.y), outer_size);
    let inner_fit = (size.0.saturating_sub(frame.0).max(1), size.1.saturating_sub(frame.1).max(1));
    Fit { at: (at != outer).then_some(at), inner: (shrink && inner_fit != inner).then_some(inner_fit) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FirstPlace {
    pub(super) grid: GridSize,
    pub(super) px: (u32, u32),
    pub(super) at: Option<(i32, i32)>,
}

pub(super) fn first_place(
    p: &Place,
    mons: &[Mon],
    layout: Layout,
    asked: Option<(u16, u16)>,
    default: (u16, u16),
    integrated: bool,
) -> FirstPlace {
    let top = u16::from(integrated);
    let mon = p.monitor.and_then(|i| mons.get(i));
    let cells = |c: u16, r: u16| GridSize::new(c.max(2), r.max(1).saturating_add(top));
    let (grid, px) = match (asked, p.size) {
        (Some((c, r)), _) | (None, Some(Size::Cells(c, r))) => {
            let g = cells(c, r);
            (g, layout.window_size(g.cols, g.rows))
        }
        (None, Some(Size::Px(w, h))) => {
            let (w, h) = mon.map_or((w, h), |m| (w.min(m.w), h.min(m.h)));
            let g = layout.grid(w, h);
            (GridSize::new(g.cols, g.rows), (w, h))
        }
        (None, None) => {
            let g = cells(default.0, default.1);
            (g, layout.window_size(g.cols, g.rows))
        }
    };
    let at = p.rel.zip(mon).map(|(rel, m)| winplace::clamp(m, rel, px).0);
    FirstPlace { grid, px, at }
}

pub(super) struct StartPlan {
    pub(super) tabs: Vec<SavedTab>,
    pub(super) layout: Option<String>,
    pub(super) live: Vec<SessionInfo>,
    pub(super) detached: Vec<SessionInfo>,
    pub(super) extra: Vec<SavedTab>,
    pub(super) closes_exited: bool,
    pub(super) hints: bool,
    pub(super) notes: Vec<String>,
}

fn running(s: &SessionInfo) -> bool {
    s.state == SessionState::Running
}

fn as_row(s: &SessionInfo, t: &SavedTab) -> SessionInfo {
    SessionInfo {
        program: t.program.clone(),
        args: t.args.clone(),
        cwd: t.cwd.clone(),
        claude_session: t.claude_session.clone(),
        program_conversation: t.conversation.clone(),
        ..s.clone()
    }
}

pub(super) fn by_column(me: &SavedWindow, live: &[SessionInfo]) -> (Vec<SessionInfo>, Vec<SessionInfo>, Vec<bool>) {
    let (mut plan, mut detached, mut found) = (vec![], vec![], vec![]);
    for (t, sid) in me.tabs.iter().zip(me.sessions.iter()) {
        let hit = live.iter().find(|s| !sid.is_empty() && s.id == *sid && running(s) && t.host.is_empty());
        let hit = hit.filter(|s| !plan.iter().any(|p: &SessionInfo| p.id == s.id));
        found.push(hit.is_some());
        if let Some(s) = hit {
            plan.push(as_row(s, t));
            if s.attached == 0 {
                detached.push(s.clone());
            }
        }
    }
    (plan, detached, found)
}

pub(super) fn adopted(
    me: &SavedWindow,
    live: &[SessionInfo],
    elsewhere: &[String],
) -> (Vec<SessionInfo>, Vec<SessionInfo>) {
    let (mut plan, mut detached, found) = by_column(me, live);
    let left: Vec<SavedTab> = me.tabs.iter().zip(&found).filter(|(_, f)| !**f).map(|(t, _)| t.clone()).collect();
    let free: Vec<SessionInfo> = live
        .iter()
        .filter(|s| running(s) && s.attached == 0 && !plan.iter().any(|p| p.id == s.id) && !elsewhere.contains(&s.id))
        .cloned()
        .collect();
    for (t, m) in left.iter().zip(tabsets::matched(&left, &free)) {
        if let Some(s) = m.and_then(|id| free.iter().find(|s| s.id == id)) {
            plan.push(as_row(s, t));
            detached.push(s.clone());
        }
    }
    (plan, detached)
}

pub(super) struct AsListed(Vec<SessionInfo>);

impl AsListed {
    pub(super) fn new(sessions: Vec<SessionInfo>) -> Self {
        Self(sessions)
    }
}

impl std::ops::Deref for AsListed {
    type Target = [SessionInfo];

    fn deref(&self) -> &[SessionInfo] {
        &self.0
    }
}

pub(super) fn attached_agents(
    previous: &[SavedTab],
    plan: &[SessionInfo],
    raw: &AsListed,
    programs: bool,
) -> Vec<(String, tabsets::AgentRestored)> {
    previous
        .iter()
        .zip(tabsets::matched(previous, plan))
        .filter_map(|(t, m)| {
            let s = raw.iter().find(|s| Some(&s.id) == m.as_ref())?;
            Some((s.id.clone(), tabsets::AgentRestored::attached(t, programs, s)))
        })
        .collect()
}

pub(super) fn restorer_live(me: &SavedWindow, mine: &[Option<String>], live: &[SessionInfo]) -> Vec<SessionInfo> {
    let mut out: Vec<SessionInfo> = me
        .tabs
        .iter()
        .zip(mine)
        .filter_map(|(t, m)| m.as_ref().and_then(|id| live.iter().find(|s| &s.id == id)).map(|s| as_row(s, t)))
        .collect();
    let rest: Vec<SessionInfo> = live.iter().filter(|s| !out.iter().any(|o| o.id == s.id)).cloned().collect();
    out.extend(rest);
    out
}

pub(super) fn not_given(list: &[SessionInfo], given: &[String]) -> Vec<SessionInfo> {
    list.iter().filter(|s| !given.contains(&s.id)).cloned().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CloseAct {
    Close,
    Detach,
    Remote,
}

pub(super) fn recheck(plan: &[CloseAct], tabs: &[(String, bool)], live: &[SessionInfo]) -> Vec<CloseAct> {
    plan.iter()
        .zip(tabs)
        .map(|(act, (id, _))| match act {
            CloseAct::Detach if live.iter().any(|s| s.id == *id && s.attached == 0) => CloseAct::Close,
            a => *a,
        })
        .collect()
}

pub(super) fn close_plan(tabs: &[(String, bool)], live: Option<&[SessionInfo]>) -> Vec<CloseAct> {
    tabs.iter()
        .map(|(id, remote)| {
            if *remote {
                return CloseAct::Remote;
            }
            let Some(live) = live else { return CloseAct::Detach };
            match live.iter().find(|s| s.id == *id) {
                Some(s) if s.attached >= 2 => CloseAct::Detach,
                _ => CloseAct::Close,
            }
        })
        .collect()
}

pub(super) fn saved_tab_indices(tabs: &[Tab]) -> Vec<usize> {
    (0..tabs.len()).filter(|&i| tabs[i].exited.is_none() && !tabs[i].spec.plain && !tabs[i].is_desktop()).collect()
}

impl Win {
    pub(super) fn close_all_tabs(&mut self) {
        self.close_row();
        let tabs: Vec<(String, bool)> = self.tabs.iter().map(|t| (t.session.id.clone(), t.remote.is_some())).collect();
        let live = match self.client.list_sessions() {
            Ok(l) => Some(l),
            Err(e) => {
                log::warn!("window close: the session list failed, local tabs are only detached: {e}");
                None
            }
        };
        let mut plan = close_plan(&tabs, live.as_deref());
        for ((id, _), _) in tabs.iter().zip(&plan).filter(|(_, a)| **a == CloseAct::Detach) {
            if let Err(e) = self.client.detach(id) {
                log::warn!("detach session {id}: {e}");
            }
        }
        if plan.contains(&CloseAct::Detach) {
            match self.client.list_sessions() {
                Ok(again) => plan = recheck(&plan, &tabs, &again),
                Err(e) => log::warn!("window close: the second session list failed: {e}"),
            }
        }
        let (mut closed, mut detached, mut remote) = (0usize, 0usize, 0usize);
        for (i, act) in plan.iter().enumerate().rev() {
            if i >= self.tabs.len() {
                continue;
            }
            match act {
                CloseAct::Close => {
                    closed += 1;
                    self.close_tab(i);
                }
                CloseAct::Remote => {
                    remote += 1;
                    self.close_tab(i);
                }
                CloseAct::Detach => {
                    detached += 1;
                    self.drop_on_close(i);
                }
            }
        }
        log::info!("window close: {closed} closed, {detached} detached (shown in another window), {remote} remote");
    }

    fn drop_on_close(&mut self, i: usize) {
        let t = self.tabs.remove(i);
        self.panes.remove(t.uid);
        if self.tabs.is_empty() {
            self.quit = Some(t.exited.flatten().map_or(0, |c| c as i32));
            self.save_last();
            return;
        }
        self.after_removal(i);
    }

    pub(super) fn move_tab_to_window(&mut self) {
        if self.tabs.len() < 2 {
            self.show_hint("the only tab is already a window of its own".into());
            return;
        }
        let i = self.active;
        if self.tabs[i].remote.is_some() {
            self.show_hint("a remote tab cannot move to another window yet".into());
            return;
        }
        let dir = tabsets::dir();
        let pid = std::process::id();
        let id = match tabsets::reserve_window(&dir, tabsets::LAST, pid, &tabsets::alive) {
            Ok(id) => id,
            Err(e) => {
                log::warn!("tab set last: no window id for a moved tab: {e}");
                self.show_hint(format!("a new window did not start: {e}; the tab stays here"));
                return;
            }
        };
        let sid = self.tabs[i].session.id.clone();
        let size = self.tabs[i].size;
        let mut tab = self.saved_tab(i);
        tab.active = true;
        tab.pane = 0;
        let moved = SavedWindow {
            row: WindowRow {
                id: id.clone(),
                pid,
                cols: size.cols,
                rows: size.rows,
                monitor: self.window.current_monitor().and_then(|m| m.name()).unwrap_or_default(),
                scale: self.window.scale_factor(),
                ..WindowRow::default()
            },
            tabs: vec![tab],
            sessions: vec![sid.clone()],
            layout: None,
        };
        match tabsets::write_window(&dir, tabsets::LAST, &moved) {
            Ok(true) => {}
            Ok(false) => log::warn!("tab set last: window {id} belongs to another process; moved tab not saved"),
            Err(e) => log::warn!("tab set last: window {id}: {e}"),
        }
        let t = self.tabs.remove(i);
        self.panes.remove(t.uid);
        if let Err(e) = self.client.detach(&sid) {
            log::warn!("detach session {sid}: {e}");
        }
        self.after_removal(i);
        match crate::coord::open_window_in(&id, Some(&sid)) {
            Ok(()) => {
                let from = self.windows.id.as_deref().unwrap_or("this window");
                log::info!("tab {} moved from {from} to new window {id}: session {sid}", i + 1);
                self.show_hint("tab moved to a new window".into());
            }
            Err(e) => {
                if let Err(d) = tabsets::drop_window(&dir, tabsets::LAST, &id) {
                    log::warn!("tab set last: window {id} not dropped: {d}");
                }
                let key = Action::AttachDetached.label();
                self.show_hint(format!("{e}; the tab is detached: \"{key}\" shows it again"));
            }
        }
    }
}

impl Win {
    pub(super) fn start_plan(&mut self, start: &Start, live: &[SessionInfo]) -> StartPlan {
        let detached: Vec<SessionInfo> = live.iter().filter(|s| s.attached == 0 && running(s)).cloned().collect();
        let mut plan = StartPlan {
            tabs: vec![],
            layout: None,
            live: live.to_vec(),
            detached,
            extra: vec![],
            closes_exited: false,
            hints: true,
            notes: vec![],
        };
        match start {
            Start::Fresh { .. } => plan.closes_exited = true,
            Start::Restore { me, others } => {
                let mut all = vec![me.clone()];
                all.extend(others.iter().cloned());
                let a = tabsets::assign(&all, live);
                let mut given: Vec<String> = vec![];
                for (w, mine) in others.iter().zip(a.iter().skip(1)) {
                    if w.tabs.is_empty() {
                        log::info!("window {}: no tabs saved; not started", w.row.id);
                        if let Err(d) = tabsets::drop_window(&tabsets::dir(), LAST, &w.row.id) {
                            log::warn!("tab set last: window {} not dropped: {d}", w.row.id);
                        }
                        continue;
                    }
                    match start_member(w, mine) {
                        Ok(()) => {
                            log::info!("window {}: started with {} tab(s)", w.row.id, w.tabs.len());
                            given.extend(mine.iter().flatten().cloned());
                        }
                        Err(e) => {
                            log::warn!("window {} did not start: {e}; its tabs open here", w.row.id);
                            if let Err(d) = tabsets::drop_window(&tabsets::dir(), LAST, &w.row.id) {
                                log::warn!("tab set last: window {} not dropped: {d}", w.row.id);
                            }
                            plan.notes.push(format!("window {} did not start; its tabs opened here", w.row.id));
                            plan.extra
                                .extend(w.tabs.iter().zip(mine).filter(|(_, m)| m.is_none()).map(|(t, _)| t.clone()));
                        }
                    }
                }
                plan.tabs = me.tabs.clone();
                plan.layout = me.layout.clone();
                plan.live = restorer_live(me, a.first().map_or(&[], Vec::as_slice), &not_given(live, &given));
                plan.detached = not_given(&plan.detached, &given);
                plan.closes_exited = true;
            }
            Start::Member { me } => {
                let (mine, detached, _) = by_column(me, live);
                plan.tabs = me.tabs.clone();
                plan.layout = me.layout.clone();
                plan.live = mine;
                plan.detached = detached;
                plan.hints = false;
            }
            Start::Adopt { me } => {
                let elsewhere: Vec<String> = tabsets::read_set(&tabsets::dir(), LAST)
                    .into_iter()
                    .filter(|w| w.row.id != me.row.id)
                    .flat_map(|w| w.sessions)
                    .filter(|s| !s.is_empty())
                    .collect();
                let (mine, detached) = adopted(me, live, &elsewhere);
                plan.tabs = me.tabs.clone();
                plan.layout = me.layout.clone();
                plan.live = mine;
                plan.detached = detached;
            }
            Start::Join { .. } => {
                plan.live = vec![];
                plan.detached = vec![];
                plan.hints = false;
            }
        }
        plan
    }

    pub(super) fn saved_indices(&self) -> Vec<usize> {
        saved_tab_indices(&self.tabs)
    }

    fn this_window(&self, id: &str) -> SavedWindow {
        let rows = self.saved_indices();
        SavedWindow {
            row: WindowRow { id: id.to_string(), ..self.windows.row.clone() },
            tabs: rows.iter().map(|&i| self.saved_tab(i)).collect(),
            sessions: rows
                .iter()
                .map(|&i| if self.tabs[i].remote.is_some() { String::new() } else { self.tabs[i].session.id.clone() })
                .collect(),
            layout: self.panes.layout_line(),
        }
    }

    pub(super) fn save_window(&self) {
        let Some(id) = self.windows.id.as_deref() else { return };
        match tabsets::write_window(&tabsets::dir(), LAST, &self.this_window(id)) {
            Ok(true) => self.windows.refused.set(false),
            Ok(false) => {
                if !self.windows.refused.replace(true) {
                    log::warn!("tab set last: window {id} belongs to another process now; this window no longer saves");
                }
            }
            Err(e) => log::warn!("tab set last: window {id}: {e}"),
        }
    }

    fn window_monitors(&self) -> Vec<Mon> {
        let primary = self.window.primary_monitor();
        self.window.available_monitors().map(|m| mon_of(&m, primary.as_ref() == Some(&m))).collect()
    }

    fn seen_now(&self) -> Seen {
        let outer = self.window.outer_position().ok().map(|p| (p.x, p.y));
        let size = self.window.outer_size();
        let mons = self.window_monitors();
        let monitor = outer
            .and_then(|at| monitor_at(&mons, at, (size.width, size.height)))
            .map(|i| mons[i].clone())
            .or_else(|| self.window.current_monitor().map(|m| mon_of(&m, false)));
        let inner = self.window.inner_size();
        Seen {
            minimized: self.window.is_minimized() == Some(true),
            maximized: self.window.is_maximized(),
            outer,
            inner: (inner.width, inner.height),
            scale: self.window.scale_factor(),
            grid: (self.grid.cols > 0 && self.grid.rows > 0)
                .then(|| (self.grid.cols, self.grid.rows.saturating_sub(u16::from(self.integrated)).max(1))),
            monitor,
        }
    }

    fn read_geometry(&self, row: &mut WindowRow) {
        seen_row(row, &self.seen_now());
    }

    fn fit_once(&mut self) -> bool {
        let Some((m, shrink)) = self.windows.fit.take() else { return false };
        if self.window.is_maximized() || self.window.is_minimized() == Some(true) {
            return false;
        }
        let Ok(p) = self.window.outer_position() else { return false };
        let (outer, inner) = (self.window.outer_size(), self.window.inner_size());
        let f = refit(&m, (p.x, p.y), (outer.width, outer.height), (inner.width, inner.height), shrink);
        if let Some((w, h)) = f.inner {
            log::info!("window: its frame does not fit on {}; inner size {w}x{h}", m.name);
            let _ = self.window.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
        }
        if let Some((x, y)) = f.at {
            log::info!("window: its frame reaches past {}; moved to {x},{y}", m.name);
            self.window.set_outer_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        f.at.is_some() || f.inner.is_some()
    }

    fn write_row(&mut self, row: WindowRow) {
        let Some(id) = self.windows.id.clone() else { return };
        if row == self.windows.row {
            return;
        }
        self.windows.row = row.clone();
        match tabsets::update_row(&tabsets::dir(), LAST, &id, std::process::id(), &mut |r| *r = row.clone()) {
            Ok(true) => {}
            Ok(false) => {
                if !self.windows.refused.replace(true) {
                    log::warn!("tab set last: window {id} belongs to another process now; this window no longer saves");
                }
            }
            Err(e) => log::warn!("tab set last: window {id}: {e}"),
        }
    }

    pub(super) fn geometry_changed(&mut self) {
        if self.windows.id.is_some() && !self.daemon_lost {
            self.windows.due = Some(Instant::now() + GEOMETRY_QUIET);
        }
    }

    pub(super) fn geometry_tick(&mut self, now: Instant) -> Option<Instant> {
        match self.windows.due {
            Some(t) if now >= t => {
                self.windows.due = None;
                if !(self.shutting_down || self.daemon_lost || self.pending_start.is_some()) {
                    if self.fit_once() {
                        self.windows.due = Some(now + GEOMETRY_QUIET);
                        return self.windows.due;
                    }
                    let mut row = self.windows.row.clone();
                    self.read_geometry(&mut row);
                    self.write_row(row);
                }
                None
            }
            t => t,
        }
    }

    pub(super) fn mark_ended(&mut self) {
        let row = WindowRow { ended: true, ..self.windows.row.clone() };
        self.write_row(row);
    }

    fn close_row(&mut self) {
        if self.daemon_lost || self.windows.id.is_none() {
            return;
        }
        let mut row = self.windows.row.clone();
        self.read_geometry(&mut row);
        if !row.ended {
            row.closed_ms = super::now_ms().max(1);
        }
        log::info!(
            "window {}: closing ({})",
            self.windows.id.as_deref().unwrap_or_default(),
            if row.ended { "ended, comes back at the next start" } else { "closed by the person" }
        );
        self.windows.due = None;
        self.write_row(row);
    }

    pub(super) fn window_quits(&mut self) {
        if self.shutting_down || self.daemon_lost {
            return;
        }
        let Some(id) = self.windows.id.clone() else { return };
        self.close_row();
        if !self.windows.opened || !self.tabs.is_empty() || self.windows.refused.get() {
            return;
        }
        log::info!("window {id}: its last tab closed; the window leaves the set");
        if let Err(e) = tabsets::drop_window(&tabsets::dir(), LAST, &id) {
            log::warn!("tab set last: window {id} not dropped: {e}");
        }
    }

    pub(super) fn save_tabs(&mut self) {
        let dir = tabsets::dir();
        let tabs = self.saved_tabs();
        let me = self.windows.id.clone();
        let mut others: Vec<SavedWindow> = vec![];
        let open = tabsets::open_rows(&dir, LAST, &tabsets::alive);
        if open.iter().any(|r| Some(&r.id) != me.as_ref()) {
            let set = tabsets::read_set(&dir, LAST);
            for r in open.iter().filter(|r| Some(&r.id) != me.as_ref()) {
                if let Some(w) = set.iter().find(|w| w.row.id == r.id) {
                    others.push(SavedWindow { row: r.clone(), ..w.clone() });
                }
            }
        }
        if others.is_empty() {
            match self.save_set(tabsets::SAVED, &tabs) {
                Ok(()) => self.show_hint(format!("{} tab(s) saved as \"saved\"", tabs.len())),
                Err(e) => self.show_hint(format!("saving tabs failed: {e}")),
            }
            return;
        }
        let id = me.unwrap_or_else(|| {
            (1..=tabsets::MAX_WINDOWS)
                .map(tabsets::window_id)
                .find(|id| !others.iter().any(|w| &w.row.id == id))
                .unwrap_or_default()
        });
        let mut all = vec![self.this_window(&id)];
        all.extend(others);
        let all: Vec<SavedWindow> = all
            .into_iter()
            .map(|w| SavedWindow {
                row: WindowRow { pid: 0, closed_ms: 0, ended: false, ..w.row },
                sessions: vec![String::new(); w.tabs.len()],
                ..w
            })
            .collect();
        let n: usize = all.iter().map(|w| w.tabs.len()).sum();
        match tabsets::write_set(&dir, tabsets::SAVED, &all) {
            Ok(()) => self.show_hint(format!("{n} tab(s) in {} window(s) saved as \"saved\"", all.len())),
            Err(e) => self.show_hint(format!("saving tabs failed: {e}")),
        }
    }

    pub(super) fn open_set(&mut self, name: &str) {
        let dir = tabsets::dir();
        let set = tabsets::read_set(&dir, name);
        if set.len() <= 1 {
            let (tabs, layout) = tabsets::load_with(&dir, name);
            self.plan_set(&tabs, layout.as_deref());
            let n = self.open_saved(&tabs);
            self.finish_plan();
            self.show_hint(format!("{n} tab(s) of \"{name}\" opened"));
            return;
        }
        let first = &set[0];
        self.plan_set(&first.tabs, first.layout.as_deref());
        let n = self.open_saved(&first.tabs);
        self.finish_plan();
        let pid = std::process::id();
        let mut started = 0;
        let mut failed: Vec<String> = vec![];
        for w in &set[1..] {
            let id = match tabsets::reserve_window(&dir, LAST, pid, &tabsets::alive) {
                Ok(id) => id,
                Err(e) => {
                    log::warn!("tab set {name}: window {} not opened: {e}", w.row.id);
                    failed.push(e.to_string());
                    continue;
                }
            };
            let sw = SavedWindow {
                row: WindowRow { id: id.clone(), pid, closed_ms: 0, ended: false, ..w.row.clone() },
                tabs: w.tabs.clone(),
                sessions: vec![String::new(); w.tabs.len()],
                layout: w.layout.clone(),
            };
            match start_member(&sw, &[]) {
                Ok(()) => {
                    log::info!("tab set {name}: its window {} opens as {id}", w.row.id);
                    started += 1;
                }
                Err(e) => {
                    log::warn!("tab set {name}: window {id} did not start: {e}");
                    if let Err(d) = tabsets::drop_window(&dir, LAST, &id) {
                        log::warn!("tab set last: window {id} not dropped: {d}");
                    }
                    failed.push(e);
                }
            }
        }
        let mut hint = format!("{n} tab(s) of \"{name}\" opened, {started} more window(s) started");
        if let Some(e) = failed.first() {
            hint.push_str(&format!("; {} window(s) did not start: {e}", failed.len()));
        }
        self.show_hint(hint);
    }
}

fn start_member(w: &SavedWindow, sessions: &[Option<String>]) -> Result<(), String> {
    let mut sw = w.clone();
    sw.sessions = (0..w.tabs.len()).map(|k| sessions.get(k).cloned().flatten().unwrap_or_default()).collect();
    match tabsets::write_window(&tabsets::dir(), LAST, &sw) {
        Ok(true) => {}
        Ok(false) => return Err(format!("window {} belongs to another process", w.row.id)),
        Err(e) => return Err(e.to_string()),
    }
    crate::coord::open_window_in(&w.row.id, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{Attention, SessionState};

    fn sess(id: &str, attached: u32) -> SessionInfo {
        SessionInfo {
            id: id.into(),
            program: "/bin/sh".into(),
            title: String::new(),
            cwd: "/tmp".into(),
            state: SessionState::Running,
            created_ms: 1,
            pid: None,
            cols: 80,
            rows: 24,
            args: vec![],
            attached,
            claude_session: String::new(),
            attention: Attention::None,
            busy: false,
            turns: 0,
            background: 0,
            report: None,
            observable: false,
            scrollback: 0,
            messages: Default::default(),
            pty: String::new(),
            program_mark: None,
            program_conversation: String::new(),
        }
    }

    fn local(id: &str) -> (String, bool) {
        (id.into(), false)
    }

    fn remote(id: &str) -> (String, bool) {
        (id.into(), true)
    }

    fn tab(name: &str, program: &str, cwd: &str) -> SavedTab {
        SavedTab { name: name.into(), program: program.into(), cwd: cwd.into(), ..SavedTab::default() }
    }

    fn at(id: &str, program: &str, cwd: &str, attached: u32) -> SessionInfo {
        SessionInfo { program: program.into(), cwd: cwd.into(), ..sess(id, attached) }
    }

    fn window(tabs: Vec<SavedTab>, sessions: &[&str]) -> SavedWindow {
        SavedWindow {
            row: WindowRow { id: "w2".into(), ..WindowRow::default() },
            sessions: sessions.iter().map(|s| s.to_string()).collect(),
            tabs,
            layout: None,
        }
    }

    fn ids(v: &[SessionInfo]) -> Vec<&str> {
        v.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn a_member_takes_exactly_the_sessions_its_file_names() {
        let me = window(
            vec![
                tab("a", "/bin/sh", "/w"),
                tab("b", "/bin/sh", "/w"),
                tab("c", "/bin/vi", "/x"),
                tab("d", "/bin/sh", "/y"),
            ],
            &["s1", "s2", "gone", ""],
        );
        let live = [at("s2", "/bin/sh", "/elsewhere", 0), at("s1", "/bin/bash", "/w", 1), at("s9", "/bin/sh", "/y", 0)];
        let (plan, detached, found) = by_column(&me, &live);
        assert_eq!(ids(&plan), ["s1", "s2"]);
        assert_eq!(ids(&detached), ["s2"]);
        assert_eq!(found, [true, true, false, false]);
        assert_eq!(tabsets::matched(&me.tabs, &plan), [Some("s1".into()), Some("s2".into()), None, None]);
        assert_eq!(tabsets::not_live(&me.tabs, &plan), [me.tabs[2].clone(), me.tabs[3].clone()]);
        assert_eq!(detached[0].cwd, "/elsewhere");
    }

    #[test]
    fn two_agy_tabs_of_one_folder_that_name_their_conversations_are_not_taken_for_each_other() {
        let row =
            |args: &[&str]| SavedTab { args: args.iter().map(|a| a.to_string()).collect(), ..tab("a", "agy", "/w") };
        let run = |id: &str, args: &[&str]| SessionInfo {
            args: args.iter().map(|a| a.to_string()).collect(),
            ..at(id, "agy", "/w", 0)
        };
        let me = window(vec![row(&["--conversation", "1"]), row(&["--conversation", "2"])], &["s1", "s2"]);
        let (plan, _, found) = by_column(&me, &[run("s2", &["--conversation", "2"])]);
        assert_eq!((ids(&plan), found), (vec!["s2"], vec![false, true]));
        assert_eq!(tabsets::matched(&me.tabs, &plan), [None, Some("s2".into())]);
        assert_eq!(tabsets::not_live(&me.tabs, &plan), [me.tabs[0].clone()], "conversation 1 is opened again, not 2");

        let bare = window(vec![row(&["--sandbox"])], &["s1"]);
        let (plan, _, _) = by_column(&bare, &[run("s1", &["--sandbox", "--continue"])]);
        assert_eq!(
            tabsets::matched(&bare.tabs, &plan),
            [Some("s1".into())],
            "paired by its session, then compared as itself"
        );
        assert!(tabsets::not_live(&bare.tabs, &plan).is_empty());
    }

    #[test]
    fn a_row_paired_by_its_session_keeps_it_whatever_conversation_that_session_reports_now() {
        let row = |conversation: &str| SavedTab {
            agent: "agy".into(),
            conversation: conversation.into(),
            ..tab("a", "pwsh.exe", "/w")
        };
        let on = |id: &str, conversation: &str| SessionInfo {
            program_conversation: conversation.into(),
            ..at(id, "pwsh.exe", "/w", 0)
        };
        let me = window(vec![row("c-1"), row("")], &["s1", "s2"]);
        let live = [on("s1", "c-9"), on("s2", "c-7")];
        let (plan, _, found) = by_column(&me, &live);
        assert_eq!(found, [true, true]);
        assert_eq!(
            plan.iter().map(|p| p.program_conversation.as_str()).collect::<Vec<_>>(),
            ["c-1", ""],
            "compared as the row it was paired with"
        );
        assert_eq!(tabsets::matched(&me.tabs, &plan), [Some("s1".into()), Some("s2".into())]);
        assert!(tabsets::not_live(&me.tabs, &plan).is_empty(), "no second tab for a session that is the row's own");
        let mine = [Some("s1".to_string()), Some("s2".to_string())];
        assert!(tabsets::not_live(&me.tabs, &restorer_live(&me, &mine, &live)).is_empty());
    }

    #[test]
    fn an_adopted_window_takes_the_detached_agy_of_its_own_conversation_and_opens_the_other_again() {
        let row = |args: &[&str], conversation: &str| SavedTab {
            args: args.iter().map(|a| a.to_string()).collect(),
            agent: "agy".into(),
            conversation: conversation.into(),
            ..tab("a", "agy", "/w")
        };
        let run = |id: &str, args: &[&str], conversation: &str| SessionInfo {
            args: args.iter().map(|a| a.to_string()).collect(),
            program_conversation: conversation.into(),
            ..at(id, "agy", "/w", 0)
        };
        let named = window(vec![row(&["-r", "1"], ""), row(&["-r", "2"], "")], &["gone", "gone too"]);
        let (plan, detached) = adopted(&named, &[run("s2", &["-r", "2"], "")], &[]);
        assert_eq!((ids(&plan), ids(&detached)), (vec!["s2"], vec!["s2"]));
        assert_eq!(
            tabsets::not_live(&named.tabs, &plan),
            [named.tabs[0].clone()],
            "conversation 1 is opened again; 2 is not opened a second time"
        );
        let held = window(vec![row(&[], "c-1"), row(&[], "c-2")], &["gone", "gone too"]);
        let (plan, _) = adopted(&held, &[run("s2", &["--conversation", "c-2"], "c-2")], &[]);
        assert_eq!(ids(&plan), ["s2"]);
        assert_eq!(tabsets::not_live(&held.tabs, &plan), [held.tabs[0].clone()]);
        let (plan, _) = adopted(&held, &[run("s3", &[], "c-3")], &[]);
        assert!(plan.is_empty(), "an agy on a third conversation is neither row's");
        assert_eq!(tabsets::not_live(&held.tabs, &plan).len(), 2);
    }

    #[test]
    fn a_window_that_takes_a_restored_agy_back_holds_the_id_haetty_added_to_it() {
        use haetty_proto::wire::{ProgramKind, ProgramMark, ProgramSource, ProgramState};
        let row = SavedTab { agent: "agy".into(), conversation: "c-1".into(), ..tab("a", "agy", "/w") };
        let run = |args: &[&str]| SessionInfo {
            args: args.iter().map(|a| a.to_string()).collect(),
            ..at("s1", "agy", "/w", 0)
        };
        let held = tabsets::AgentRestored::opened(&row, true);
        let none = || (String::new(), String::new());
        assert_eq!(held.columns(none()), ("agy".to_string(), "c-1".to_string()));

        let raw = AsListed::new(vec![run(&["--conversation", "c-1"])]);
        let me = window(vec![row.clone()], &["s1"]);
        let (plan, detached, _) = by_column(&me, &raw);
        assert_eq!(
            (ids(&detached), plan[0].args.clone()),
            (vec!["s1"], row.args.clone()),
            "the plan holds it as its row"
        );
        assert_eq!(
            attached_agents(&me.tabs, &plan, &raw, true),
            [("s1".to_string(), held.clone())],
            "by its session column: the id is read from the session as it runs, not from the plan's row"
        );

        let gone = window(vec![row.clone()], &["gone"]);
        let (plan, detached) = adopted(&gone, &raw, &[]);
        assert_eq!(ids(&detached), ["s1"]);
        assert_eq!(attached_agents(&gone.tabs, &plan, &raw, true), [("s1".to_string(), held.clone())], "adopted");

        let live = restorer_live(&me, &[Some("s1".to_string())], &raw);
        assert_eq!(attached_agents(&me.tabs, &live, &raw, true), [("s1".to_string(), held.clone())], "the restorer");

        let mut marked = run(&["--conversation", "c-1"]);
        marked.program_mark = Some(ProgramMark {
            program: ProgramKind::Agy,
            state: ProgramState::Working,
            source: ProgramSource::Hooks,
            since_ms: 1,
        });
        let marked = AsListed::new(vec![marked]);
        let (plan, _, _) = by_column(&me, &marked);
        let known = attached_agents(&me.tabs, &plan, &marked, true);
        assert_eq!(known.len(), 1);
        assert!(known[0].1.is_some());
        assert_eq!(known[0].1.columns(none()), none(), "a session with a mark is not held on the row's id");
        assert_eq!(known[0].1.own("c-2"), ["c-2", "c-1"], "but the id in its arguments is still haetty's");

        let other = AsListed::new(vec![run(&["--conversation", "c-9"])]);
        let (plan, _, _) = by_column(&me, &other);
        assert_eq!(
            attached_agents(&me.tabs, &plan, &other, true),
            [("s1".to_string(), tabsets::AgentRestored::default())],
            "started on another id: those words are the person's"
        );
        let (plan, _, _) = by_column(&me, &raw);
        assert_eq!(
            attached_agents(&me.tabs, &plan, &raw, false),
            [("s1".to_string(), tabsets::AgentRestored::default())],
            "programs off"
        );
        assert!(
            attached_agents(&me.tabs, &plan, &AsListed::new(vec![]), true).is_empty(),
            "a session that is not there"
        );
    }

    #[test]
    fn a_member_skips_ended_sessions_remote_rows_and_a_session_named_twice() {
        let mut remote = tab("r", "/bin/sh", "/w");
        remote.host = "box".into();
        let me = window(vec![tab("a", "/bin/sh", "/w"), remote, tab("b", "/bin/sh", "/w")], &["s1", "s1", "s1"]);
        let mut ended = at("s1", "/bin/sh", "/w", 0);
        ended.state = SessionState::Exited { code: Some(0) };
        assert_eq!(by_column(&me, &[ended]).2, [false, false, false]);
        let (plan, _, found) = by_column(&me, &[at("s1", "/bin/sh", "/w", 0)]);
        assert_eq!((ids(&plan), found), (vec!["s1"], vec![true, false, false]));
    }

    #[test]
    fn an_adopted_window_takes_its_own_sessions_then_matching_detached_ones_never_another_windows() {
        let me = window(
            vec![tab("a", "/bin/sh", "/w"), tab("b", "/bin/sh", "/w"), tab("c", "/bin/vi", "/v")],
            &["s1", "old", ""],
        );
        let live = [
            at("other", "/bin/sh", "/w", 1),
            at("s1", "/bin/sh", "/w", 0),
            at("free", "/bin/sh", "/w", 0),
            at("vi", "/bin/vi", "/v", 1),
        ];
        let (plan, detached) = adopted(&me, &live, &[]);
        assert_eq!(ids(&plan), ["s1", "free"]);
        assert_eq!(ids(&detached), ["s1", "free"]);
        assert_eq!(tabsets::not_live(&me.tabs, &plan), [me.tabs[2].clone()]);
    }

    #[test]
    fn an_adopted_window_leaves_a_detached_session_another_saved_window_names() {
        let me = window(vec![tab("a", "/bin/sh", "/w"), tab("b", "/bin/sh", "/w")], &["gone", ""]);
        let live = [at("sx", "/bin/sh", "/w", 0), at("free", "/bin/sh", "/w", 0)];
        let (plan, detached) = adopted(&me, &live, &["sx".into()]);
        assert_eq!((ids(&plan), ids(&detached)), (vec!["free"], vec!["free"]));
        let (plan, _) = adopted(&me, &live[..1], &["sx".into()]);
        assert!(plan.is_empty(), "the crashed window's shell stays for that window");
        assert_eq!(tabsets::not_live(&me.tabs, &plan).len(), 2);
    }

    #[test]
    fn the_restorer_pairs_its_rows_with_its_own_sessions_first() {
        let me = window(vec![tab("a", "/bin/sh", "/w"), tab("b", "/bin/sh", "/w")], &["s1", "s3"]);
        let live = [at("s1", "/bin/sh", "/w", 0), at("s3", "/bin/sh", "/moved", 0), at("s5", "/bin/sh", "/w", 0)];
        let pool = restorer_live(&me, &[Some("s3".into()), Some("s1".into())], &live);
        assert_eq!(ids(&pool), ["s3", "s1", "s5"]);
        assert_eq!(tabsets::matched(&me.tabs, &pool), [Some("s3".into()), Some("s1".into())]);
        assert_eq!(pool[0].cwd, "/w", "its row's folder, so the row finds it");
        let none = restorer_live(&me, &[None, None], &live);
        assert_eq!(ids(&none), ["s1", "s3", "s5"]);
    }

    #[test]
    fn two_windows_closing_at_once_end_a_session_both_showed() {
        let tabs = [local("s1"), local("s2"), remote("r1")];
        let first = close_plan(&tabs, Some(&[sess("s1", 2), sess("s2", 1), sess("r1", 2)]));
        assert_eq!(first, [CloseAct::Detach, CloseAct::Close, CloseAct::Remote]);
        let other_left_too = recheck(&first, &tabs, &[sess("s1", 0), sess("r1", 0)]);
        assert_eq!(other_left_too, [CloseAct::Close, CloseAct::Close, CloseAct::Remote]);
        let other_stays = recheck(&first, &tabs, &[sess("s1", 1)]);
        assert_eq!(other_stays, first);
        assert_eq!(recheck(&first, &tabs, &[]), first, "a session gone meanwhile needs nothing more");
    }

    fn mon(name: &str, x: i32, y: i32, w: u32, h: u32, scale: f64) -> Mon {
        Mon { name: name.into(), x, y, w, h, scale, primary: false }
    }

    fn shown(outer: (i32, i32), inner: (u32, u32), scale: f64, m: Option<Mon>) -> Seen {
        Seen { outer: Some(outer), inner, scale, grid: Some((100, 30)), monitor: m, ..Seen::default() }
    }

    #[test]
    fn the_monitor_is_the_one_the_window_covers_most() {
        let mons = [mon("A", 0, 0, 1920, 1080, 1.0), mon("B", 1920, 0, 1920, 1080, 1.0)];
        assert_eq!(monitor_at(&mons, (2020, 100), (800, 600)), Some(1));
        assert_eq!(monitor_at(&mons, (1600, 100), (800, 600)), Some(1));
        assert_eq!(monitor_at(&mons, (1500, 100), (800, 600)), Some(0));
        assert_eq!(monitor_at(&mons, (1200, 100), (800, 600)), Some(0));
        assert_eq!(monitor_at(&mons, (5000, 5000), (800, 600)), None);
        assert_eq!(monitor_at(&[], (0, 0), (800, 600)), None);
        let mut row = WindowRow::default();
        seen_row(&mut row, &shown((2020, 100), (800, 600), 1.0, Some(mons[1].clone())));
        assert_eq!((row.monitor.as_str(), row.x, row.y), ("B", Some(100), Some(100)));
    }

    #[test]
    fn a_maximized_window_on_another_scale_forgets_its_pixels_but_keeps_its_cells() {
        let mut row = WindowRow {
            monitor: "DP-1".into(),
            scale: 1.0,
            width: 1210,
            height: 781,
            cols: 120,
            rows: 36,
            x: Some(40),
            y: Some(30),
            ..WindowRow::default()
        };
        let same =
            Seen { maximized: true, ..shown((0, 0), (1920, 1080), 1.0, Some(mon("DP-1", 0, 0, 1920, 1080, 1.0))) };
        let mut kept = row.clone();
        seen_row(&mut kept, &same);
        assert_eq!(kept, WindowRow { maximized: true, ..row.clone() });
        let other =
            Seen { maximized: true, ..shown((0, 0), (2880, 1800), 2.0, Some(mon("eDP-1", 0, 0, 2880, 1800, 2.0))) };
        seen_row(&mut row, &other);
        assert_eq!((row.monitor.as_str(), row.scale, row.maximized), ("eDP-1", 2.0, true));
        assert_eq!((row.width, row.height, row.cols, row.rows, row.x, row.y), (0, 0, 120, 36, Some(40), Some(30)));
        let mons = [mon("eDP-1", 0, 0, 2880, 1800, 2.0)];
        let p = winplace::place(&row, &mons, true);
        assert_eq!(p.size, Some(Size::Cells(120, 36)));
    }

    #[test]
    fn a_minimized_window_keeps_the_place_it_had() {
        let mut row =
            WindowRow { x: Some(40), y: Some(30), width: 900, height: 600, maximized: true, ..WindowRow::default() };
        let before = row.clone();
        let icon = Seen {
            minimized: true,
            ..shown((-32000, -32000), (0, 0), 1.0, Some(mon("DISPLAY1", 0, 0, 1920, 1080, 1.0)))
        };
        seen_row(&mut row, &icon);
        assert_eq!(row, before);
    }

    #[test]
    fn a_frame_that_reaches_past_the_monitor_is_moved_and_shrunk_inside() {
        let m = mon("screen", 0, 0, 1600, 1000, 1.0);
        let f = refit(&m, (800, 400), (808, 630), (800, 600), true);
        assert_eq!(f, Fit { at: Some((792, 370)), inner: None });
        let big = refit(&m, (0, 0), (1608, 1030), (1600, 1000), true);
        assert_eq!(big, Fit { at: None, inner: Some((1592, 970)) });
        assert_eq!(refit(&m, (100, 100), (808, 630), (800, 600), true), Fit { at: None, inner: None });
        assert_eq!(refit(&m, (800, 400), (800, 600), (800, 600), true), Fit { at: None, inner: None });
        let asked = refit(&m, (0, 0), (1628, 1030), (1620, 1000), false);
        assert_eq!(asked, Fit { at: None, inner: None }, "a size in cells or from --cols is never shrunk");
        assert_eq!(refit(&m, (800, 400), (808, 630), (800, 600), false).at, Some((792, 370)));
    }

    #[test]
    fn sessions_given_to_other_windows_leave_the_restorers_lists() {
        let live = [at("a", "/bin/sh", "/w", 0), at("b", "/bin/sh", "/w", 0), at("c", "/bin/sh", "/w", 0)];
        assert_eq!(ids(&not_given(&live, &["b".into()])), ["a", "c"]);
        assert_eq!(ids(&not_given(&live, &[])), ["a", "b", "c"]);
    }

    fn layout() -> Layout {
        Layout { cell: crate::render::CellMetrics { width: 10, height: 20 }, padding: (5, 4), balance: false }
    }

    fn screen() -> Vec<Mon> {
        vec![Mon { name: "screen".into(), x: 0, y: 0, w: 1600, h: 1000, scale: 1.0, primary: false }]
    }

    fn placed(size: Option<Size>, rel: Option<(i32, i32)>) -> Place {
        Place { monitor: Some(0), rel, size, maximized: false, scale: Some(1.0) }
    }

    #[test]
    fn the_first_size_comes_from_the_command_line_then_the_saved_cells_or_pixels() {
        let p = placed(Some(Size::Cells(100, 30)), None);
        let saved = first_place(&p, &screen(), layout(), None, (120, 36), true);
        assert_eq!((saved.grid.cols, saved.grid.rows, saved.px, saved.at), (100, 31, (1010, 628), None));
        let asked = first_place(&p, &screen(), layout(), Some((90, 20)), (90, 20), false);
        assert_eq!((asked.grid.cols, asked.grid.rows), (90, 20));
        let none = first_place(&placed(None, None), &screen(), layout(), None, (120, 36), false);
        assert_eq!((none.grid.cols, none.grid.rows, none.px), (120, 36, (1210, 728)));
        let px = first_place(
            &placed(Some(Size::Px(905, 604)), Some((310, 220))),
            &screen(),
            layout(),
            None,
            (120, 36),
            false,
        );
        assert_eq!((px.grid.cols, px.grid.rows, px.px, px.at), (89, 29, (905, 604), Some((310, 220))));
    }

    #[test]
    fn the_first_place_is_clamped_to_the_monitor() {
        let big = placed(Some(Size::Px(3000, 2500)), Some((3000, 2500)));
        let f = first_place(&big, &screen(), layout(), None, (120, 36), false);
        assert_eq!((f.px, f.at), ((1600, 1000), Some((0, 0))));
        let far = placed(Some(Size::Px(800, 600)), Some((3000, 2500)));
        assert_eq!(first_place(&far, &screen(), layout(), None, (120, 36), false).at, Some((800, 400)));
        let cells = placed(Some(Size::Cells(100, 30)), Some((-50, 990)));
        assert_eq!(first_place(&cells, &screen(), layout(), None, (120, 36), false).at, Some((0, 392)));
        let lost = Place { monitor: None, ..far };
        assert_eq!(first_place(&lost, &[], layout(), None, (120, 36), false).at, None);
    }

    #[test]
    fn a_session_only_this_window_attaches_is_closed() {
        let live = [sess("s1", 1), sess("s2", 0)];
        assert_eq!(close_plan(&[local("s1"), local("s2")], Some(&live)), [CloseAct::Close, CloseAct::Close]);
    }

    #[test]
    fn a_session_another_window_attaches_is_only_detached() {
        let live = [sess("s1", 2), sess("s2", 3), sess("s3", 1)];
        assert_eq!(
            close_plan(&[local("s1"), local("s2"), local("s3")], Some(&live)),
            [CloseAct::Detach, CloseAct::Detach, CloseAct::Close]
        );
    }

    #[test]
    fn a_session_missing_from_the_list_is_closed_as_today() {
        let live = [sess("s1", 2)];
        assert_eq!(close_plan(&[local("gone")], Some(&live)), [CloseAct::Close]);
        assert_eq!(close_plan(&[local("s1")], Some(&[])), [CloseAct::Close]);
    }

    #[test]
    fn without_the_list_no_local_session_is_ended() {
        assert_eq!(
            close_plan(&[local("s1"), remote("r1"), local("s2")], None),
            [CloseAct::Detach, CloseAct::Remote, CloseAct::Detach]
        );
    }

    #[test]
    fn a_remote_tab_keeps_today_s_close_whatever_the_local_list_says() {
        let live = [sess("r1", 2), sess("r2", 0)];
        assert_eq!(close_plan(&[remote("r1"), remote("r2")], Some(&live)), [CloseAct::Remote, CloseAct::Remote]);
    }

    #[test]
    fn the_last_window_closes_every_local_session_and_keeps_the_tab_order() {
        let live = [sess("a", 1), sess("b", 1), sess("c", 2), sess("d", 1)];
        let tabs = [local("a"), remote("x"), local("b"), local("c"), local("d")];
        assert_eq!(
            close_plan(&tabs, Some(&live)),
            [CloseAct::Close, CloseAct::Remote, CloseAct::Close, CloseAct::Detach, CloseAct::Close]
        );
        assert!(close_plan(&[], Some(&live)).is_empty());
    }
}

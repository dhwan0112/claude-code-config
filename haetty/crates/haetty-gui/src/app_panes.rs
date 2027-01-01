use haetty_core::{GridSize, MouseButton, Snapshot};
use haetty_proto::wire::SessionInfo;
use haetty_proto::Origin;
use winit::event::MouseScrollDelta;

use super::Win;
use crate::input;
use crate::keymap::Action;
use crate::panes::{self, Dir, Panes, Rect, Sep, Shown, Split, TabId};
use crate::tabsets::{self, SavedTab};
use crate::ui::{self, PaneArea, TabView};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Session(String),
    Row(usize),
}

struct Plan {
    keys: Vec<(Key, TabId)>,
}

#[derive(Default)]
pub(super) struct PaneState {
    next_uid: TabId,
    plan: Option<Plan>,
    slot: Option<TabId>,
    eaten: Option<MouseButton>,
}

pub(super) struct Geo {
    pub shown: Shown,
    bars: Vec<bool>,
}

impl Geo {
    fn rect(&self, pane: usize) -> Option<Rect> {
        self.shown.panes.iter().find(|p| p.pane == pane).map(|p| p.rect)
    }

    pub(super) fn bar(&self, pane: usize) -> bool {
        self.bars.get(pane).copied().unwrap_or(false)
    }
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    grid: GridSize,
    side_split: u16,
    side_one: u16,
    integrated: bool,
    status_ok: bool,
    gear_row: bool,
    split: bool,
    min: u16,
    strip: u16,
}

fn geo_with(p: &Panes, f: Frame) -> Geo {
    let split = p.is_split();
    let title = u16::from(split && f.integrated);
    let side = if split { f.side_split } else { f.side_one };
    let area = Rect {
        x: f.strip,
        y: title,
        cols: f.grid.cols.saturating_sub(side + f.strip).max(1),
        rows: f.grid.rows.saturating_sub(title),
    };
    let shown = p.place(area, f.min);
    let bars = p
        .panes()
        .iter()
        .map(|x| if split { x.tabs.len() >= 2 || shown.folded } else { f.integrated || x.tabs.len() >= 2 })
        .collect();
    Geo { shown, bars }
}

fn keeps_row(r: Rect, f: Frame, integrated: bool) -> bool {
    let corner = r.x + r.cols >= f.grid.cols && r.y + r.rows >= f.grid.rows;
    f.status_ok && (integrated || f.gear_row && (corner || !f.split))
}

fn grid_with(g: &Geo, f: Frame, pane: usize, integrated: bool) -> Option<GridSize> {
    let r = g.rect(pane)?;
    let status = u16::from(keeps_row(r, f, integrated));
    let mut out = f.grid;
    out.rows = r.rows.saturating_sub(u16::from(g.bar(pane)) + status).max(1);
    out.cols = r.cols.max(1);
    Some(out)
}

fn grid_shown(p: &Panes, f: Frame, pane: usize, integrated: bool) -> GridSize {
    let g = geo_with(p, f);
    if let Some(s) = grid_with(&g, f, pane, integrated) {
        return s;
    }
    let mut q = p.clone();
    q.set_focus(pane);
    grid_with(&geo_with(&q, f), f, pane, integrated).unwrap_or(f.grid)
}

fn planned(layout: Option<&str>, rows: &[(TabId, u8, bool)]) -> Option<Panes> {
    let pairs: Vec<(TabId, u8)> = rows.iter().map(|x| (x.0, x.1)).collect();
    let mut p = Panes::from_saved(layout, &pairs);
    if !p.is_split() {
        return None;
    }
    let focus = p.focus();
    for pane in (0..p.len()).filter(|&q| q != focus).chain([focus]) {
        let tabs = p.pane(pane).map(|x| x.tabs.clone()).unwrap_or_default();
        let at = tabs.iter().position(|u| rows.iter().any(|x| x.0 == *u && x.2)).unwrap_or(0);
        p.select_index(pane, at);
    }
    Some(p)
}

fn active_in_pane(p: &Panes, uid: TabId) -> bool {
    p.pane_of(uid).and_then(|q| p.active_of(q)) == Some(uid)
}

fn placeholder(k: usize) -> TabId {
    TabId::MAX - 1 - k as TabId
}

fn inside(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.x + r.cols && row >= r.y && row < r.y + r.rows
}

fn dir_of(a: Action) -> Option<Dir> {
    Some(match a {
        Action::FocusPaneLeft | Action::MoveTabToPaneLeft => Dir::Left,
        Action::FocusPaneRight | Action::MoveTabToPaneRight => Dir::Right,
        Action::FocusPaneUp | Action::MoveTabToPaneUp => Dir::Up,
        Action::FocusPaneDown | Action::MoveTabToPaneDown => Dir::Down,
        _ => return None,
    })
}

pub(super) fn on_current_tab(a: Action) -> bool {
    matches!(
        a,
        Action::CloseTab
            | Action::Paste
            | Action::DiffView
            | Action::RenameTab
            | Action::DetachTab
            | Action::EndSession
            | Action::MoveTabToNewWindow
            | Action::StopMessages
            | Action::ReceiveMessages
            | Action::MessageWorker
            | Action::ToggleObserve
            | Action::FocusDiff
            | Action::Processes
            | Action::NoteCorrection
            | Action::TabWider
            | Action::TabNarrower
            | Action::TabWidthAuto
    )
}

impl Win {
    pub(super) fn new_uid(&mut self) -> TabId {
        self.pane_state.next_uid += 1;
        self.pane_state.next_uid
    }

    pub(super) fn index_of(&self, uid: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.uid == uid)
    }

    pub(super) fn focused_empty(&self) -> bool {
        self.panes.focused_tab().is_none_or(|u| self.index_of(u).is_none())
    }

    pub(super) fn sync_active(&mut self) {
        if let Some(i) = self.panes.focused_tab().and_then(|u| self.index_of(u)) {
            self.active = i;
        }
    }

    pub(super) fn min_cols(&self) -> u16 {
        self.cfg.pane_min_cols.clamp(40, 400)
    }

    pub(super) fn split_docks(&self, width: u16) -> u16 {
        let split = self.panes.split();
        if width == 0 || split.is_none() || panes::sidebar_docks(self.grid.cols, width, split, self.min_cols()) {
            width
        } else {
            0
        }
    }

    pub(super) fn split_undocked(&self) -> bool {
        self.panes.is_split() && self.side_shown() && self.panel_cols() == 0
    }

    fn frame(&self) -> Frame {
        self.frame_with(self.panel_cols())
    }

    fn frame_of(&self, i: usize) -> Frame {
        self.frame_with(self.panel_cols_for(i))
    }

    fn frame_with(&self, panel: u16) -> Frame {
        Frame {
            grid: self.grid,
            side_split: panel,
            side_one: panel + self.dock_cols(),
            integrated: self.integrated,
            status_ok: panel == 0,
            gear_row: self.gear_row(),
            split: self.panes.is_split(),
            min: self.min_cols(),
            strip: self.strip_cols(),
        }
    }

    pub(super) fn geo(&self) -> Geo {
        geo_with(&self.panes, self.frame())
    }

    fn pane_or_focus(&self, uid: TabId) -> usize {
        self.panes.pane_of(uid).unwrap_or(self.panes.focus())
    }

    pub(super) fn grid_for_tab(&self, i: usize) -> GridSize {
        let t = &self.tabs[i];
        self.sized(self.frame_of(i), t).unwrap_or(t.size)
    }

    fn sized(&self, f: Frame, t: &super::Tab) -> Option<GridSize> {
        grid_with(&geo_with(&self.panes, f), f, self.pane_or_focus(t.uid), t.integrated)
    }

    pub(super) fn grid_for_new(&self, integrated: bool) -> GridSize {
        let program = integrated.then_some(crate::programcolour::ProgramId::Claude);
        let on = self.cfg.sidebar_on[crate::sidebar::tab_kind(program)];
        let f = self.frame_with(self.panel_cols_if(self.sidebar_shown && on));
        if let Some(pane) = self.pane_state.slot.and_then(|ph| self.panes.pane_of(ph)) {
            return grid_shown(&self.panes, f, pane, integrated);
        }
        let mut p = self.panes.clone();
        p.add(TabId::MAX);
        grid_with(&geo_with(&p, f), f, p.focus(), integrated).unwrap_or(self.grid)
    }

    pub(super) fn place_tab(&mut self, uid: TabId) {
        if let Some(ph) = self.pane_state.slot.take() {
            if self.panes.replace(ph, uid) {
                return;
            }
        }
        self.panes.add(uid);
    }

    pub(super) fn relayout(&mut self) {
        let _ = self.settle_fold();
        let grids: Vec<Option<GridSize>> =
            self.tabs.iter().enumerate().map(|(i, t)| self.sized(self.frame_of(i), t)).collect();
        for (t, g) in self.tabs.iter_mut().zip(grids) {
            let Some(g) = g else { continue };
            if t.size != g && t.exited.is_none() && !t.view_only() && !t.is_desktop() {
                log::debug!("resize session {} to {}x{}", t.session.id, g.cols, g.rows);
                t.session.handle.resize(g);
                t.size = g;
            }
        }
        self.full = true;
        self.ime_at = None;
        self.strip_visible();
        self.recompose();
    }

    pub(super) fn body_in(&self, g: &Geo, pane: usize) -> Option<Rect> {
        let r = g.rect(pane)?;
        let integrated =
            self.panes.active_of(pane).and_then(|u| self.index_of(u)).is_some_and(|i| self.tabs[i].integrated);
        Some(ui::pane_body(r, g.bar(pane), keeps_row(r, self.frame(), integrated)))
    }

    pub(super) fn focused_body(&self) -> Option<Rect> {
        self.body_in(&self.geo(), self.panes.focus())
    }

    pub(super) fn split_body(&self) -> Option<Rect> {
        self.focused_body().filter(|_| self.panes.is_split())
    }

    pub(super) fn overlay_span(&self) -> (u16, u16) {
        match self.split_body().filter(|_| self.diff.is_some() && !self.over_terminal()) {
            Some(b) => (b.x, b.x + b.cols),
            None => (self.strip_cols(), self.grid.cols),
        }
    }

    pub(super) fn wheel_to_diff(&self) -> bool {
        if self.diff.is_none() {
            return false;
        }
        match self.split_body() {
            Some(b) => {
                let (col, row) = self.pointer();
                inside(b, col, row)
            }
            None => !self.dock_open() || self.dock_hit(),
        }
    }

    pub(super) fn pointer(&self) -> (u16, u16) {
        self.layout.cell_at(self.origin(), self.mouse.x, self.mouse.y, self.grid)
    }

    pub(super) fn in_focused(&self, col: u16, row: u16) -> Option<(u16, u16)> {
        if self.focused_empty() {
            return None;
        }
        let b = self.focused_body()?;
        if !self.panes.is_split() {
            return Some((col.checked_sub(b.x)?, row.checked_sub(b.y)?));
        }
        inside(b, col, row).then(|| (col - b.x, row - b.y))
    }

    pub(super) fn pane_px(&self) -> Option<(f32, f32)> {
        let b = self.focused_body()?;
        let (x, y) = self.layout.grid_px(self.origin(), self.mouse.x, self.mouse.y);
        let cell = self.layout.cell;
        let x = x - (b.x as u32 * cell.width) as f32;
        let y = y - (b.y as u32 * cell.height) as f32;
        if y < 0.0 {
            return None;
        }
        if !self.panes.is_split() {
            if x >= 0.0 || b.x == 0 {
                return Some((x, y));
            }
            return (!self.held.is_empty()).then_some((0.0, y));
        }
        let (w, h) = ((b.cols as u32 * cell.width) as f32, (b.rows as u32 * cell.height) as f32);
        if x >= 0.0 && x < w && y < h {
            return Some((x, y));
        }
        (!self.held.is_empty() && w > 0.0 && h > 0.0).then(|| (x.clamp(0.0, w - 1.0), y.min(h - 1.0)))
    }

    pub(super) fn pane_shows(&self, i: usize) -> bool {
        if !self.panes.is_split() {
            return false;
        }
        let uid = self.tabs[i].uid;
        self.geo().shown.panes.iter().any(|p| self.panes.active_of(p.pane) == Some(uid))
    }

    pub(super) fn tab_view<'a>(&self, i: usize, name: &'a str) -> TabView<'a> {
        let t = &self.tabs[i];
        TabView {
            name,
            exited: t.exited.is_some(),
            attention: t.mark(),
            observed: t.observable,
            clear: self.clear_mark(t),
            mail: t.claude.as_ref().is_some_and(|c| c.messages.queued > 0),
            console_host: t.console_host,
            host: t.bar_host(),
            program: t.program_label(),
            program_colour: self.tab_colour(t, self.bar_background()),
        }
    }

    pub(super) fn pane_areas<'a>(
        &'a self,
        g: ui::Greys,
        names: &'a [String],
        empty: &'a Snapshot,
        gear: Option<(usize, usize)>,
        diff_key: &str,
    ) -> (Vec<PaneArea<'a>>, Option<Sep>) {
        if !self.panes.is_split() {
            return (vec![], None);
        }
        let geo = self.geo();
        let narrow = self.sidebar_narrow();
        let mut out = vec![];
        for placed in &geo.shown.panes {
            let Some(pane) = self.panes.pane(placed.pane) else { continue };
            let focused = placed.pane == self.panes.focus();
            let r = placed.rect;
            let bar = geo.bar(placed.pane).then(|| {
                let views: Vec<TabView> = pane
                    .tabs
                    .iter()
                    .filter_map(|u| self.index_of(*u))
                    .map(|i| self.tab_view(i, names[i].as_str()))
                    .collect();
                let b = ui::Bar { tabs: &views, widths: self.pane_widths(placed.pane).to_vec(), active: pane.active };
                if focused {
                    ui::tab_bar(&b, r.cols as usize, g)
                } else {
                    ui::tab_bar_dim(&b, r.cols as usize, g)
                }
            });
            let more = (geo.shown.folded && bar.is_some()).then(|| self.fold_mark());
            let tab = self.panes.active_of(placed.pane).and_then(|u| self.index_of(u));
            let screen = tab.map(|i| self.tabs[i].snap.as_ref().unwrap_or(empty));
            let status = tab.filter(|&i| keeps_row(r, self.frame(), self.tabs[i].integrated)).map(|i| {
                if !self.tabs[i].integrated {
                    return ui::gear_row(r.cols as usize, g, narrow);
                }
                let last = (r.y + r.rows).saturating_sub(1) as usize;
                let here =
                    gear.is_some_and(|(row, col)| row == last && col >= r.x as usize && col < (r.x + r.cols) as usize);
                ui::status_row_gear(
                    self.tabs[i].claude.as_deref(),
                    r.cols as usize,
                    g,
                    diff_key,
                    self.saving_mode,
                    here,
                    narrow,
                )
            });
            out.push(PaneArea { rect: r, bar, more, screen, status, focused });
        }
        (out, geo.shown.sep)
    }

    pub(super) fn focus_moved(&mut self, before: Option<TabId>) {
        let now = self.panes.focused_tab().filter(|u| self.index_of(*u).is_some());
        if now == before {
            self.sync_active();
            return;
        }
        if let Some(i) = before.and_then(|u| self.index_of(u)) {
            self.tabs[i].session.handle.focus(false);
        }
        self.sync_active();
        self.sel = None;
        self.sel_scroll = None;
        self.preedit = None;
        self.drop_diff();
        if now.is_some() && self.focused {
            self.handle().focus(true);
            self.seen();
        }
        self.ide_sync();
        self.update_title();
        self.strip_follow();
    }

    pub(super) fn pane_action(&mut self, a: Action) {
        let before = self.panes.focused_tab();
        let changed = match a {
            Action::SplitRight => self.panes.split_focused(Split::Cols),
            Action::SplitDown => self.panes.split_focused(Split::Rows),
            Action::FocusPaneLeft | Action::FocusPaneRight | Action::FocusPaneUp | Action::FocusPaneDown => {
                dir_of(a).is_some_and(|d| self.panes.focus_dir(d))
            }
            Action::MoveTabToPaneLeft
            | Action::MoveTabToPaneRight
            | Action::MoveTabToPaneUp
            | Action::MoveTabToPaneDown => dir_of(a).and_then(|d| self.panes.move_active(d)).is_some(),
            Action::ClosePane => {
                let closed = self.panes.close_focused();
                if closed {
                    let order = self.panes.pane(0).map(|p| p.tabs.clone()).unwrap_or_default();
                    self.tabs.sort_by_key(|t| order.iter().position(|u| *u == t.uid).unwrap_or(usize::MAX));
                }
                closed
            }
            _ => false,
        };
        if !changed {
            return;
        }
        log::info!("panes: {} -> {} pane(s), focus {}", a.name(), self.panes.len(), self.panes.focus() + 1);
        self.focus_moved(before);
        self.relayout();
        self.save_last();
    }

    pub(super) fn cycle_tab(&mut self, step: isize) {
        let mut p = self.panes.clone();
        if !p.cycle(step) {
            return;
        }
        if let Some(i) = p.focused_tab().and_then(|u| self.index_of(u)) {
            self.select(i);
        }
    }

    pub(super) fn goto_tab(&mut self, n: u8) {
        let at = (n as usize).saturating_sub(1);
        let uid = self.panes.pane(self.panes.focus()).and_then(|p| p.tabs.get(at).copied());
        if let Some(i) = uid.and_then(|u| self.index_of(u)) {
            self.select(i);
        }
    }

    pub(super) fn pane_press(&mut self, b: MouseButton) -> bool {
        if !self.panes.is_split() || self.palette.is_some() || self.settings_panel.is_some() || self.over_terminal() {
            return false;
        }
        let (col, row) = self.pointer();
        let geo = self.geo();
        let Some(p) = geo.shown.panes.iter().find(|p| inside(p.rect, col, row)) else { return false };
        let (pane, r) = (p.pane, p.rect);
        let before = self.panes.focused_tab();
        if geo.bar(pane) && row == r.y {
            let n = self.panes.pane(pane).map_or(0, |x| x.tabs.len());
            let i = crate::tabwidth::tab_at(self.pane_widths(pane), (col - r.x) as usize);
            if !i.is_some_and(|i| i < n && self.panes.select_index(pane, i)) {
                self.panes.set_focus(pane);
            }
        } else if pane == self.panes.focus() {
            return false;
        } else {
            self.panes.set_focus(pane);
        }
        log::debug!("panes: a press in pane {} focuses it", pane + 1);
        self.pane_state.eaten = Some(b);
        self.focus_moved(before);
        self.full = true;
        self.recompose();
        self.save_last();
        true
    }

    pub(super) fn forget_eaten(&mut self) {
        self.pane_state.eaten = None;
    }

    pub(super) fn release_eaten(&mut self, b: MouseButton) -> bool {
        if self.pane_state.eaten == Some(b) {
            self.pane_state.eaten = None;
            return true;
        }
        false
    }

    pub(super) fn pane_wheel(&mut self, n: i32, delta: MouseScrollDelta) {
        let (col, row) = self.pointer();
        let target = if self.panes.is_split() {
            if self.focused_empty() {
                return;
            }
            let geo = self.geo();
            let Some(p) = geo.shown.panes.iter().find(|p| inside(p.rect, col, row)) else { return };
            let Some(i) = self.panes.active_of(p.pane).and_then(|u| self.index_of(u)) else { return };
            let Some(b) = self.body_in(&geo, p.pane).filter(|b| inside(*b, col, row)) else { return };
            (i, col - b.x, row - b.y)
        } else {
            let Some(r) = row.checked_sub(self.top()) else { return };
            let Some(c) = col.checked_sub(self.focused_body().map_or(0, |b| b.x)) else { return };
            (self.active, c, r)
        };
        let (i, col, row) = target;
        let tracking = self.tabs[i].snap.as_ref().is_some_and(|s| s.modes.mouse_tracking)
            && self.palette.is_none()
            && self.settings_panel.is_none();
        let lines = input::wheel_lines(n, tracking);
        log::debug!("wheel {delta:?} -> {n} notches, {lines} lines at {col},{row}");
        let Some(handle) = self.tabs[i].input_handle() else { return };
        handle.wheel(Origin::Human, lines, col, row, input::mods(self.mods));
    }

    pub(super) fn pane_column(&self, i: usize) -> u8 {
        self.panes.pane_of(self.tabs[i].uid).map_or(0, |p| u8::from(p == 1))
    }

    pub(super) fn pane_active(&self, i: usize) -> bool {
        active_in_pane(&self.panes, self.tabs[i].uid)
    }

    pub(super) fn save_set(&self, name: &str, tabs: &[SavedTab]) -> std::io::Result<()> {
        tabsets::save_with(&tabsets::dir(), name, tabs, self.panes.layout_line().as_deref())
    }

    fn install_plan(&mut self, layout: Option<&str>, keys: Vec<(Key, u8, bool)>) {
        self.pane_state.plan = None;
        self.pane_state.slot = None;
        if self.panes.is_split() || layout.is_none() || keys.is_empty() {
            return;
        }
        let mut rows: Vec<(TabId, u8, bool)> = self.tabs.iter().map(|t| (t.uid, 0, false)).collect();
        let mut plan = vec![];
        for (k, (key, pane, active)) in keys.into_iter().enumerate() {
            rows.push((placeholder(k), pane, active));
            plan.push((key, placeholder(k)));
        }
        let Some(p) = planned(layout, &rows) else { return };
        log::info!("panes: restoring a {:?} split, focus {}", p.split(), p.focus() + 1);
        self.panes = p;
        self.pane_state.plan = Some(Plan { keys: plan });
    }

    pub(super) fn plan_start(
        &mut self,
        previous: &[SavedTab],
        layout: Option<&str>,
        live: &[SessionInfo],
        detached: &[SessionInfo],
    ) {
        let mut row = 0;
        let mut keys = vec![];
        for (t, m) in previous.iter().zip(tabsets::matched(previous, live)) {
            match m {
                Some(id) if detached.iter().any(|s| s.id == id) => keys.push((Key::Session(id), t.pane, t.active)),
                Some(_) => {}
                None => {
                    keys.push((Key::Row(row), t.pane, t.active));
                    row += 1;
                }
            }
        }
        self.install_plan(layout, keys);
    }

    pub(super) fn plan_set(&mut self, set: &[SavedTab], layout: Option<&str>) {
        let keys = set.iter().enumerate().map(|(i, t)| (Key::Row(i), t.pane, t.active)).collect();
        self.install_plan(layout, keys);
    }

    pub(super) fn planned_now(&self) -> bool {
        self.pane_state.plan.is_some()
    }

    fn slot(&mut self, key: Key) {
        self.pane_state.slot = self
            .pane_state
            .plan
            .as_ref()
            .and_then(|p| p.keys.iter().find(|(k, _)| *k == key).map(|(_, ph)| *ph))
            .filter(|ph| self.panes.pane_of(*ph).is_some());
    }

    pub(super) fn slot_session(&mut self, id: &str) {
        self.slot(Key::Session(id.to_string()));
    }

    pub(super) fn slot_row(&mut self, row: usize) {
        self.slot(Key::Row(row));
    }

    pub(super) fn clear_slot(&mut self) {
        self.pane_state.slot = None;
    }

    pub(super) fn finish_plan(&mut self) {
        self.pane_state.slot = None;
        let Some(plan) = self.pane_state.plan.take() else { return };
        for (_, ph) in &plan.keys {
            self.panes.remove(*ph);
        }
        if self.panes.panes().iter().any(|p| p.tabs.is_empty()) {
            log::info!("panes: a restored pane has no tab; one pane");
            let pairs: Vec<(TabId, u8)> = self.tabs.iter().map(|t| (t.uid, 0)).collect();
            self.panes = Panes::from_saved(None, &pairs);
        }
        let before = self.tabs.get(self.active).map(|t| t.uid);
        self.focus_moved(before);
        self.relayout();
    }

    pub(super) fn adopt_last(&mut self, i: usize) -> bool {
        if i + 1 >= self.tabs.len() {
            return false;
        }
        let Some(mut new) = self.tabs.pop() else { return false };
        self.panes.remove(new.uid);
        new.uid = self.tabs[i].uid;
        drop(std::mem::replace(&mut self.tabs[i], new));
        self.panes.select(self.tabs[i].uid);
        self.active = i;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(cols: u16, rows: u16) -> Frame {
        Frame {
            grid: GridSize::new(cols, rows),
            side_split: 0,
            side_one: 0,
            integrated: false,
            status_ok: true,
            gear_row: false,
            split: false,
            min: 80,
            strip: 0,
        }
    }

    const COLS: &str = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1";

    #[test]
    fn the_strip_moves_every_pane_right_and_narrows_the_area_by_its_width() {
        let mut f = frame(200, 30);
        let mut one = Panes::default();
        one.add(1);
        let plain = geo_with(&one, f);
        assert_eq!(plain.rect(0), Some(Rect { x: 0, y: 0, cols: 200, rows: 30 }));
        f.strip = 12;
        let g = geo_with(&one, f);
        assert_eq!(g.rect(0), Some(Rect { x: 12, y: 0, cols: 188, rows: 30 }));
        assert_eq!(grid_with(&g, f, 0, false).map(|s| (s.cols, s.rows)), Some((188, 30)));
        f.side_one = 42;
        assert_eq!(geo_with(&one, f).rect(0), Some(Rect { x: 12, y: 0, cols: 146, rows: 30 }));
        f.side_one = 0;
        let rows: Vec<(TabId, u8, bool)> = vec![(1, 0, false), (2, 1, true)];
        let two = planned(Some(COLS), &rows).expect("split");
        let g = geo_with(&two, f);
        assert_eq!(g.rect(0), Some(Rect { x: 12, y: 0, cols: 93, rows: 30 }));
        assert_eq!(g.rect(1), Some(Rect { x: 106, y: 0, cols: 94, rows: 30 }));
        assert_eq!(g.shown.sep, Some(Sep::Col { x: 105, y: 0, rows: 30 }));
        assert!(!g.shown.folded);
    }

    #[test]
    fn a_row_for_the_gear_is_kept_under_the_corner_alone_and_not_beside_a_sidebar() {
        let mut f = frame(200, 30);
        let mut one = Panes::default();
        one.add(1);
        let rows = |p: &Panes, f: Frame, pane: usize, claude: bool| {
            grid_with(&geo_with(p, f), f, pane, claude).map(|s| s.rows)
        };
        assert_eq!((rows(&one, f, 0, false), rows(&one, f, 0, true)), (Some(30), Some(29)), "as without the setting");
        f.gear_row = true;
        assert_eq!((rows(&one, f, 0, false), rows(&one, f, 0, true)), (Some(29), Some(29)));
        f.status_ok = false;
        assert_eq!(rows(&one, f, 0, false), Some(30), "the docked sidebar has the button");
        f.status_ok = true;
        f.split = true;
        let saved: Vec<(TabId, u8, bool)> = vec![(1, 0, false), (2, 1, true)];
        let two = planned(Some(COLS), &saved).expect("split");
        assert_eq!((rows(&two, f, 0, false), rows(&two, f, 1, false)), (Some(30), Some(29)));
    }

    #[test]
    fn a_session_resizes_once_when_the_strip_comes_and_not_again() {
        let mut one = Panes::default();
        one.add(1);
        let mut f = frame(200, 30);
        let sizes: Vec<_> = [0u16, 12, 12, 40, 40, 12, 0]
            .into_iter()
            .map(|strip| {
                f.strip = strip;
                grid_with(&geo_with(&one, f), f, 0, false).map(|s| s.cols)
            })
            .collect();
        let changes = sizes.windows(2).filter(|w| w[0] != w[1]).count();
        assert_eq!((sizes[0], sizes[3], changes), (Some(200), Some(160), 4));
    }

    #[test]
    fn a_restored_tab_is_created_at_its_panes_final_size() {
        let f = frame(200, 30);
        let rows: Vec<(TabId, u8, bool)> = (0..5).map(|k| (placeholder(k), u8::from(k == 4), k == 4)).collect();
        let mut p = planned(Some(COLS), &rows).expect("split");
        let first: Vec<GridSize> =
            (0..5).map(|k| grid_shown(&p, f, p.pane_of(placeholder(k)).unwrap_or(9), false)).collect();
        for k in 0..5 {
            assert!(p.replace(placeholder(k), k as TabId + 1));
        }
        let g = geo_with(&p, f);
        for (k, size) in first.iter().enumerate() {
            let pane = p.pane_of(k as TabId + 1).unwrap_or(9);
            assert_eq!(grid_with(&g, f, pane, false), Some(*size), "tab {k}");
        }
        assert_eq!((first[0].cols, first[0].rows), (99, 29));
        assert_eq!((first[4].cols, first[4].rows), (100, 30));
        assert_eq!(p.focused_tab(), Some(5));
    }

    #[test]
    fn closing_the_second_tab_of_one_pane_gives_the_other_the_tab_row() {
        let f = frame(120, 30);
        let mut p = Panes::default();
        p.add(1);
        p.add(2);
        assert_eq!(grid_with(&geo_with(&p, f), f, 0, false).map(|g| g.rows), Some(29));
        assert!(p.remove(2));
        assert_eq!(grid_with(&geo_with(&p, f), f, 0, false).map(|g| g.rows), Some(30));
    }

    #[test]
    fn a_tab_of_the_folded_away_pane_starts_at_the_size_it_gets_when_shown() {
        let f = frame(150, 30);
        let rows = [(placeholder(0), 0, false), (placeholder(1), 1, true)];
        let p = planned(Some(COLS), &rows).expect("split");
        let hidden = grid_shown(&p, f, 0, false);
        assert_eq!((hidden.cols, hidden.rows), (150, 29));
        let mut q = p.clone();
        q.set_focus(0);
        assert_eq!(grid_with(&geo_with(&q, f), f, 0, false), Some(hidden));
    }

    #[test]
    fn each_panes_active_tab_survives_a_save_and_a_restore() {
        let mut p = Panes::default();
        for id in 1..=3 {
            p.add(id);
        }
        assert!(p.split_focused(Split::Cols));
        for id in 4..=6 {
            p.add(id);
        }
        p.select_index(1, 1);
        p.select_index(0, 2);
        p.set_focus(1);
        p.set_focus(0);
        let saved: Vec<SavedTab> = (1..=6)
            .map(|id| SavedTab {
                name: format!("t{id}"),
                program: "sh".into(),
                pane: u8::from(p.pane_of(id) == Some(1)),
                active: active_in_pane(&p, id),
                ..SavedTab::default()
            })
            .collect();
        assert_eq!(saved.iter().filter(|t| t.active).count(), 2);
        let text = tabsets::format_with("last", &saved, p.layout_line().as_deref());
        let back = tabsets::parse(&text);
        let rows: Vec<(TabId, u8, bool)> =
            back.iter().enumerate().map(|(i, t)| (i as TabId + 1, t.pane, t.active)).collect();
        let q = planned(tabsets::layout_of(&text).as_deref(), &rows).expect("split");
        assert_eq!((q.focus(), q.active_of(0), q.active_of(1)), (0, Some(3), Some(5)));
    }

    #[test]
    fn one_pane_marks_only_the_active_tab() {
        let mut p = Panes::default();
        p.add(1);
        p.add(2);
        assert_eq!((active_in_pane(&p, 1), active_in_pane(&p, 2)), (false, true));
    }
}

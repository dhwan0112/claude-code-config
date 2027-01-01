use std::time::Instant;

use haetty_proto::wire::SessionInfo;
use winit::window::CursorIcon;

use super::Win;
use crate::keymap::Action;
use crate::mouse_route::{Overlay, Spot};
use crate::panes::{TabId, MAX_PANES};
use crate::tabsets::{self, SavedTab};
use crate::tabwidth::{self, Memo, Shape};
use crate::ui::{self, TabView};

#[derive(Default)]
pub(super) struct TabWidths {
    window: Memo,
    panes: [Memo; MAX_PANES],
    resize: Resize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Grip {
    uid: TabId,
    base: usize,
    span: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Resize {
    #[default]
    Idle,
    Drag {
        grip: Grip,
        from_x: f64,
        moved: bool,
    },
    Held,
}

struct BarRow {
    slot: Option<usize>,
    y: u16,
    x: u16,
    span: usize,
    uids: Vec<TabId>,
    active: Option<TabId>,
}

fn row_under(rows: Vec<BarRow>, col: u16, row: u16, window_row: bool) -> Option<(BarRow, usize)> {
    rows.into_iter().find_map(|r| {
        let at = col.checked_sub(r.x)? as usize;
        (r.y == row && at < r.span && (r.slot.is_some() || window_row)).then_some((r, at))
    })
}

pub(super) fn width_after(a: Action, shown: usize, span: usize) -> Option<Option<u16>> {
    match a {
        Action::TabWider => Some(Some(tabwidth::stepped(shown, true, span))),
        Action::TabNarrower => Some(Some(tabwidth::stepped(shown, false, span))),
        Action::TabWidthAuto => Some(None),
        _ => None,
    }
}

impl Win {
    pub(super) fn tab_max(&self) -> usize {
        tabwidth::clamp_max(self.cfg.tab_max_width)
    }

    fn bar_shape(&self, uids: &[TabId], active: usize, span: usize) -> (Shape, Vec<usize>) {
        let idx: Vec<usize> = uids.iter().filter_map(|u| self.index_of(*u)).collect();
        let names: Vec<String> = idx.iter().map(|&i| self.tabs[i].name()).collect();
        let views: Vec<TabView> = idx.iter().zip(&names).map(|(&i, n)| self.tab_view(i, n)).collect();
        let shape = Shape {
            ids: idx.iter().map(|&i| self.tabs[i].uid).collect(),
            names: idx.iter().map(|&i| self.tabs[i].custom_name.clone()).collect(),
            observed: idx.iter().map(|&i| self.tabs[i].observable).collect(),
            programs: idx.iter().map(|&i| self.tabs[i].program_label()).collect(),
            fixed: idx.iter().map(|&i| self.tabs[i].width).collect(),
            span,
            max: self.tab_max(),
        };
        (shape, tabwidth::needs(&views, active))
    }

    fn bar_rows(&self) -> Vec<BarRow> {
        if !self.panes.is_split() {
            let (x, span) = if self.integrated {
                let t = self.title_layout().tabs;
                (t.start as u16, t.len())
            } else {
                (0, self.grid.cols as usize)
            };
            let uids = self.tabs.iter().map(|t| t.uid).collect();
            let active = self.tabs.get(self.active).map(|t| t.uid);
            return vec![BarRow { slot: None, y: 0, x, span, uids, active }];
        }
        let geo = self.geo();
        let mut rows = vec![];
        for slot in 0..self.tab_widths.panes.len() {
            let placed = geo.shown.panes.iter().find(|p| p.pane == slot).filter(|_| geo.bar(slot));
            let (Some(placed), Some(pane)) = (placed, self.panes.pane(slot)) else { continue };
            let reserve = if geo.marked() { ui::width(&self.fold_mark()) + 1 } else { 0 };
            rows.push(BarRow {
                slot: Some(slot),
                y: placed.rect.y,
                x: placed.rect.x,
                span: (placed.rect.cols as usize).saturating_sub(reserve),
                uids: pane.tabs.iter().copied().filter(|u| self.index_of(*u).is_some()).collect(),
                active: pane.tabs.get(pane.active).copied(),
            });
        }
        rows
    }

    pub(super) fn measure_tabs(&mut self) {
        let rows = self.bar_rows();
        let mut seen = [false; MAX_PANES + 1];
        for r in &rows {
            let at = r.active.and_then(|a| r.uids.iter().position(|u| *u == a)).unwrap_or(r.uids.len());
            let (shape, fresh) = self.bar_shape(&r.uids, at, r.span);
            let memo = match r.slot {
                None => &mut self.tab_widths.window,
                Some(s) => &mut self.tab_widths.panes[s],
            };
            memo.update(shape, r.active, &fresh);
            seen[r.slot.map_or(0, |s| s + 1)] = true;
        }
        if !seen[0] {
            self.tab_widths.window.clear();
        }
        for (s, memo) in self.tab_widths.panes.iter_mut().enumerate() {
            if !seen[s + 1] {
                memo.clear();
            }
        }
    }

    pub(super) fn window_widths(&self) -> &[usize] {
        if self.panes.is_split() {
            &[]
        } else {
            self.tab_widths.window.widths()
        }
    }

    pub(super) fn pane_widths(&self, pane: usize) -> &[usize] {
        self.tab_widths.panes.get(pane).map_or(&[], Memo::widths)
    }

    pub(super) fn restore_look(&mut self, before: usize, saved: &crate::tabsets::SavedTab) {
        if saved.width.is_none() && saved.side.is_none() || self.tabs.len() <= before {
            return;
        }
        if let Some(t) = self.tabs.last_mut() {
            t.width = saved.width;
            t.side.person = saved.side;
        }
        self.save_last();
        if saved.side.is_some() {
            self.relayout();
        }
    }

    pub(super) fn restore_attached_widths(&mut self, previous: &[SavedTab], live: &[SessionInfo]) {
        debug_assert!(self.tabs.iter().all(|t| t.remote.is_none()), "widths are given back before a remote tab opens");
        for (t, m) in previous.iter().zip(tabsets::matched(previous, live)) {
            let Some(id) = m else { continue };
            if let Some(x) = self.tabs.iter_mut().find(|x| x.session.id == id) {
                x.width = t.width.or(x.width);
                x.side.person = t.side.or(x.side.person);
            }
        }
        if previous.iter().any(|t| t.side.is_some()) {
            self.relayout();
        }
    }

    fn row_widths(&self, slot: Option<usize>) -> &[usize] {
        match slot {
            None => self.window_widths(),
            Some(s) => self.pane_widths(s),
        }
    }

    pub(super) fn fold_mark(&self) -> String {
        format!("{}/{}", self.panes.focus() + 1, self.panes.len())
    }

    fn grip_under(&self) -> Option<Grip> {
        if self.overlay() != Overlay::None || (self.integrated && self.edge.is_some()) {
            return None;
        }
        let (col, row) = self.pointer();
        if self.sidebar_cols().is_some_and(|(x0, _)| col >= x0 && row >= self.top()) {
            return None;
        }
        let (r, at) = row_under(self.bar_rows(), col, row, self.tabs.len() >= 2)?;
        let widths = self.row_widths(r.slot);
        let i = tabwidth::grip(widths, r.span, at)?;
        Some(Grip { uid: *r.uids.get(i)?, base: widths[i], span: r.span })
    }

    fn shown_width(&self, uid: TabId) -> Option<(usize, usize)> {
        self.bar_rows().into_iter().find_map(|r| {
            let i = r.uids.iter().position(|u| *u == uid)?;
            Some((*self.row_widths(r.slot).get(i)?, r.span))
        })
    }

    fn set_tab_width(&mut self, uid: TabId, w: Option<u16>) -> Option<usize> {
        let i = self.index_of(uid)?;
        if self.tabs[i].width == w {
            return None;
        }
        self.tabs[i].width = w;
        self.recompose();
        Some(i)
    }

    fn width_chosen(&self, i: usize, via: &str) {
        match self.tabs.get(i).and_then(|t| t.width) {
            Some(w) => log::info!("tab width: tab {} manual {w} ({via})", i + 1),
            None => log::info!("tab width: tab {} automatic ({via})", i + 1),
        }
        self.save_last();
    }

    pub(super) fn tab_resizing(&self) -> bool {
        self.tab_widths.resize != Resize::Idle
    }

    pub(super) fn tab_resize_press(&mut self) -> bool {
        let Some(grip) = self.grip_under() else { return false };
        let slop = 4.0 * self.window.scale_factor();
        let at = (self.mouse.x, self.mouse.y);
        if self.clicks.press(Instant::now(), at, Spot::Boundary(grip.uid), slop) {
            self.tab_widths.resize = Resize::Held;
            if let Some(i) = self.set_tab_width(grip.uid, None) {
                self.width_chosen(i, "double click");
            }
        } else {
            self.tab_widths.resize = Resize::Drag { grip, from_x: self.mouse.x, moved: false };
            if let Some(i) = self.index_of(grip.uid) {
                log::info!("tab width: grip tab {} at {}", i + 1, grip.base);
            }
        }
        self.update_cursor();
        true
    }

    pub(super) fn tab_resize_motion(&mut self) -> bool {
        let Resize::Drag { grip, from_x, moved } = self.tab_widths.resize else { return self.tab_resizing() };
        let w = tabwidth::dragged(grip.base, from_x, self.mouse.x, self.layout.cell.width as f64, grip.span);
        if moved || w as usize != grip.base {
            self.tab_widths.resize = Resize::Drag { grip, from_x, moved: true };
            self.set_tab_width(grip.uid, Some(w));
        }
        true
    }

    pub(super) fn tab_resize_end(&mut self) {
        if let Resize::Drag { grip, moved: true, .. } = self.tab_widths.resize {
            if let Some(i) = self.index_of(grip.uid) {
                self.width_chosen(i, "mouse");
            }
        }
        self.tab_widths.resize = Resize::Idle;
        self.update_cursor();
    }

    pub(super) fn update_cursor(&mut self) {
        let want = if self.tab_resizing() || self.grip_under().is_some() {
            CursorIcon::ColResize
        } else {
            self.sep_cursor().or(self.edge.map(Into::into)).unwrap_or(CursorIcon::Default)
        };
        if want != self.cursor {
            log::debug!("pointer: {want:?}");
            self.cursor = want;
            self.window.set_cursor(want);
        }
    }

    pub(super) fn step_tab_width(&mut self, a: Action) {
        let Some(uid) = self.tabs.get(self.active).map(|t| t.uid) else { return };
        let Some((shown, span)) = self.shown_width(uid) else { return };
        let Some(w) = width_after(a, shown, span) else { return };
        if let Some(i) = self.set_tab_width(uid, w) {
            self.width_chosen(i, "palette");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(slot: Option<usize>, y: u16, x: u16, span: usize) -> BarRow {
        BarRow { slot, y, x, span, uids: vec![], active: None }
    }

    #[test]
    fn the_row_under_the_pointer_is_chosen_by_its_columns_too() {
        let side = || vec![row(Some(0), 0, 0, 99), row(Some(1), 0, 100, 100)];
        let slot = |col, y| row_under(side(), col, y, true).map(|(r, at)| (r.slot, at));
        assert_eq!(slot(10, 0), Some((Some(0), 10)), "the left pane's row");
        assert_eq!(slot(110, 0), Some((Some(1), 10)), "the right pane's row on the same line");
        assert_eq!(slot(99, 0), None, "the divider between them");
        assert_eq!(slot(200, 0), None, "past the right row");
        assert_eq!(slot(110, 1), None, "another line");
        let stacked = vec![row(Some(0), 0, 0, 80), row(Some(1), 6, 0, 80)];
        assert_eq!(row_under(stacked, 5, 6, true).map(|(r, _)| r.slot), Some(Some(1)));
        let window = || vec![row(None, 0, 3, 50)];
        assert_eq!(row_under(window(), 10, 0, true).map(|(r, at)| (r.slot, at)), Some((None, 7)));
        assert!(row_under(window(), 10, 0, false).is_none(), "one tab and no row of tabs");
        assert!(row_under(window(), 2, 0, true).is_none(), "left of the integrated tab range");
    }

    #[test]
    fn the_palette_actions_set_the_active_tab_s_width() {
        assert_eq!(width_after(Action::TabWider, 9, 80), Some(Some(13)));
        assert_eq!(width_after(Action::TabNarrower, 20, 80), Some(Some(16)));
        assert_eq!(width_after(Action::TabNarrower, 9, 80), Some(Some(tabwidth::MIN as u16)), "not below 6");
        assert_eq!(width_after(Action::TabWider, 78, 80), Some(Some(80)), "not past the row");
        assert_eq!(width_after(Action::TabWidthAuto, 30, 80), Some(None), "automatic again");
        assert_eq!(width_after(Action::StatusPanelWider, 30, 80), None, "the sidebar's own action");
        let fixed = [width_after(Action::TabWider, 9, 120).flatten(), None, None];
        assert_eq!(tabwidth::layout(&[9, 9, 11], 120, tabwidth::DEFAULT_MAX, &fixed), vec![13, 9, 11]);
    }
}

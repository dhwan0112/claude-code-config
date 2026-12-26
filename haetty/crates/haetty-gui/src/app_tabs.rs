use haetty_proto::wire::SessionInfo;

use super::Win;
use crate::tabsets::{self, SavedTab};
use crate::tabwidth::{self, Memo, Shape};
use crate::ui::{self, TabView};

#[derive(Default)]
pub(super) struct TabWidths {
    window: Memo,
    panes: [Memo; 2],
}

impl Win {
    pub(super) fn tab_max(&self) -> usize {
        tabwidth::clamp_max(self.cfg.tab_max_width)
    }

    fn bar_shape(&self, idx: &[usize], active: usize, span: usize) -> (Shape, Vec<usize>) {
        let names: Vec<String> = idx.iter().map(|&i| self.tabs[i].name()).collect();
        let views: Vec<TabView> = idx.iter().zip(&names).map(|(&i, n)| self.tab_view(i, n)).collect();
        let shape = Shape {
            ids: idx.iter().map(|&i| self.tabs[i].uid).collect(),
            names: idx.iter().map(|&i| self.tabs[i].custom_name.clone()).collect(),
            observed: idx.iter().map(|&i| self.tabs[i].observable).collect(),
            fixed: idx.iter().map(|&i| self.tabs[i].width).collect(),
            span,
            max: self.tab_max(),
        };
        (shape, tabwidth::needs(&views, active))
    }

    pub(super) fn measure_tabs(&mut self) {
        if !self.panes.is_split() {
            self.tab_widths.panes.iter_mut().for_each(Memo::clear);
            let span = if self.integrated { self.title_layout().tabs.len() } else { self.grid.cols as usize };
            let idx: Vec<usize> = (0..self.tabs.len()).collect();
            let active = self.tabs.get(self.active).map(|t| t.uid);
            let (shape, fresh) = self.bar_shape(&idx, self.active, span);
            self.tab_widths.window.update(shape, active, &fresh);
            return;
        }
        self.tab_widths.window.clear();
        let geo = self.geo();
        for slot in 0..self.tab_widths.panes.len() {
            let placed = geo.shown.panes.iter().find(|p| p.pane == slot).filter(|_| geo.bar(slot));
            let (Some(placed), Some(pane)) = (placed, self.panes.pane(slot)) else {
                self.tab_widths.panes[slot].clear();
                continue;
            };
            let reserve = if geo.shown.folded { ui::width(&self.fold_mark()) + 1 } else { 0 };
            let span = (placed.rect.cols as usize).saturating_sub(reserve);
            let idx: Vec<usize> = pane.tabs.iter().filter_map(|u| self.index_of(*u)).collect();
            let active = pane.tabs.get(pane.active).copied();
            let (shape, fresh) = self.bar_shape(&idx, pane.active, span);
            self.tab_widths.panes[slot].update(shape, active, &fresh);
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

    pub(super) fn restore_width(&mut self, before: usize, width: Option<u16>) {
        if width.is_none() || self.tabs.len() <= before {
            return;
        }
        if let Some(t) = self.tabs.last_mut() {
            t.width = width;
        }
        self.save_last();
    }

    pub(super) fn restore_attached_widths(&mut self, previous: &[SavedTab], live: &[SessionInfo]) {
        for (t, m) in previous.iter().zip(tabsets::matched(previous, live)) {
            let (Some(id), Some(w)) = (m, t.width) else { continue };
            if let Some(x) = self.tabs.iter_mut().find(|x| x.session.id == id) {
                x.width = Some(w);
            }
        }
    }

    pub(super) fn fold_mark(&self) -> String {
        format!("{}/2", self.panes.focus() + 1)
    }
}

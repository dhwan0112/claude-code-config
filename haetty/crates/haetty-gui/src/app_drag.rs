use haetty_core::MouseButton;
use winit::window::CursorIcon;

use super::app_panes::inside;
use super::Win;
use crate::panes::{self, Axis, Cell, Dir, Edge, Panes, Rect, Sep, Shown, TabId, Zone};
use crate::ui::Outline;

#[derive(Debug)]
pub(super) enum Drag {
    Sep { edge: Edge, cells: Vec<Cell>, at: Option<u16> },
    Tab { uid: TabId, at: (u16, u16), started: bool, target: Option<(usize, Zone, Rect)> },
}

impl Drag {
    fn shown(&self) -> bool {
        matches!(self, Drag::Sep { .. } | Drag::Tab { started: true, .. })
    }
}

fn sep_pos(s: Sep) -> u16 {
    match s {
        Sep::Col { x, .. } => x,
        Sep::Row { y, .. } => y,
    }
}

fn axis_name(a: Axis) -> char {
    match a {
        Axis::X => 'x',
        Axis::Y => 'y',
    }
}

fn dir_name(d: Dir) -> &'static str {
    match d {
        Dir::Left => "left",
        Dir::Right => "right",
        Dir::Up => "up",
        Dir::Down => "down",
    }
}

fn edge_lines(p: &Panes, area: Rect, min: u16, edge: Edge) -> Vec<Sep> {
    p.place(area, min).lines.iter().filter(|l| l.edge == edge).map(|l| l.sep).collect()
}

fn sep_result(p: &Panes, area: Rect, min: u16, edge: Edge, cells: &[Cell], at: Option<u16>) -> Option<Panes> {
    if p.cells() != cells {
        return None;
    }
    p.with_edge(area, min, edge, at?)
}

fn cell_in(px: (f32, f32), cell: (u32, u32), cols: u16, rows: u16) -> Option<(u16, u16)> {
    let (x, y) = px;
    if x < 0.0 || y < 0.0 || cell.0 == 0 || cell.1 == 0 {
        return None;
    }
    let (c, r) = ((x / cell.0 as f32) as u32, (y / cell.1 as f32) as u32);
    (c < u32::from(cols) && r < u32::from(rows)).then_some((c as u16, r as u16))
}

fn zone_at(
    p: &Panes,
    shown: &Shown,
    uid: TabId,
    at: Option<(u16, u16)>,
    dock: Option<Rect>,
) -> Option<(usize, Zone, Rect)> {
    let (col, row) = at?;
    if dock.is_some_and(|r| inside(r, col, row)) {
        return None;
    }
    let placed = shown.panes.iter().find(|q| inside(q.rect, col, row))?;
    let z = p.drop_target(uid, placed.pane, panes::zone_in(placed.rect, col, row))?;
    Some((placed.pane, z, panes::zone_rect(placed.rect, z)))
}

impl Win {
    pub(super) fn drag_press_sep(&mut self, b: MouseButton) -> bool {
        if b != MouseButton::Left {
            return false;
        }
        let (col, row) = self.pointer();
        let Some(edge) = self.geo().shown.edge_at(col, row) else { return false };
        log::debug!("panes: drag separator {}{} pressed", axis_name(edge.axis), edge.index);
        let cells = self.panes.cells().to_vec();
        self.pane_state.drag = Some(Drag::Sep { edge, cells, at: None });
        true
    }

    pub(super) fn arm_tab_drag(&mut self, uid: TabId) {
        let at = self.pointer();
        self.pane_state.drag = Some(Drag::Tab { uid, at, started: false, target: None });
    }

    fn drag_cell(&self) -> Option<(u16, u16)> {
        let side = self.panel_cols().max(self.overlay_cols());
        let c = self.layout.cell;
        let px = self.layout.grid_px(self.origin(), self.mouse.x, self.mouse.y);
        cell_in(px, (c.width, c.height), self.grid.cols.saturating_sub(side), self.grid.rows)
    }

    fn drop_zone(&self, uid: TabId) -> Option<(usize, Zone, Rect)> {
        zone_at(&self.panes, &self.geo().shown, uid, self.drag_cell(), self.pane_dock_rect())
    }

    fn sep_now(&self, edge: Edge, cells: &[Cell], at: Option<u16>) -> Option<Panes> {
        sep_result(&self.panes, self.panes_area(), self.min_cols(), edge, cells, at)
    }

    pub(super) fn drag_motion(&mut self) -> bool {
        let (col, row) = self.pointer();
        let Some(drag) = self.pane_state.drag.take() else {
            self.sep_pointer(col, row);
            return false;
        };
        let (next, changed) = match drag {
            Drag::Sep { edge, cells, at } => {
                let pos = match edge.axis {
                    Axis::X => col,
                    Axis::Y => row,
                };
                let changed = self.sep_now(edge, &cells, Some(pos)) != self.sep_now(edge, &cells, at);
                (Drag::Sep { edge, cells, at: Some(pos) }, changed)
            }
            Drag::Tab { uid, at, started, target } => {
                if !started && (col, row) == at {
                    self.pane_state.drag = Some(Drag::Tab { uid, at, started, target });
                    return false;
                }
                let now = self.drop_zone(uid);
                let changed = !started || now != target;
                (Drag::Tab { uid, at, started: true, target: now }, changed)
            }
        };
        self.pane_state.drag = Some(next);
        if changed {
            self.full = true;
            self.recompose();
        }
        true
    }

    fn sep_pointer(&mut self, col: u16, row: u16) {
        if self.edge.is_some() {
            self.pane_state.icon = None;
            return;
        }
        if !self.held.is_empty() {
            return;
        }
        let want = if self.panes.is_split() { self.geo().shown.edge_at(col, row).map(|e| e.axis) } else { None };
        if want != self.pane_state.icon {
            self.pane_state.icon = want;
            self.window.set_cursor(match want {
                Some(Axis::X) => CursorIcon::ColResize,
                Some(Axis::Y) => CursorIcon::RowResize,
                None => CursorIcon::Default,
            });
        }
    }

    pub(super) fn drag_release(&mut self, b: MouseButton) -> bool {
        if b != MouseButton::Left {
            return false;
        }
        let Some(drag) = self.pane_state.drag.take() else { return false };
        match drag {
            Drag::Sep { edge, cells, at } => {
                self.pane_state.eaten = None;
                let Some(next) = self.sep_now(edge, &cells, at) else {
                    self.full = true;
                    self.recompose();
                    return true;
                };
                let (area, min) = (self.panes_area(), self.min_cols());
                let pos = |p: &Panes| edge_lines(p, area, min, edge).first().map_or(0, |s| sep_pos(*s));
                let (from, to) = (pos(&self.panes), pos(&next));
                self.panes = next;
                log::info!("panes: drag separator {}{}: {from} -> {to}", axis_name(edge.axis), edge.index);
                self.relayout();
                self.save_last();
                true
            }
            Drag::Tab { started: false, .. } => false,
            Drag::Tab { uid, .. } => {
                self.pane_state.eaten = None;
                let before = self.panes.focused_tab();
                let target = self.drop_zone(uid);
                let done = target.is_some_and(|(pane, z, _)| self.panes.drop_tab(uid, pane, z));
                match target.filter(|_| done) {
                    Some((pane, Zone::Row, _)) => log::info!("panes: drop tab into pane {}", pane + 1),
                    Some((pane, Zone::Half(d), _)) => log::info!(
                        "panes: drop tab on pane {} {} half -> {} panes",
                        pane + 1,
                        dir_name(d),
                        self.panes.len()
                    ),
                    None => {
                        self.full = true;
                        self.recompose();
                        return true;
                    }
                }
                self.focus_moved(before);
                self.relayout();
                self.save_last();
                true
            }
        }
    }

    pub(super) fn drag_cancel(&mut self) {
        let Some(drag) = self.pane_state.drag.take() else { return };
        if drag.shown() {
            log::info!("panes: drag cancelled");
            self.pane_state.eaten = Some(MouseButton::Left);
            self.full = true;
            self.recompose();
        }
    }

    pub(super) fn drag_escape(&mut self) -> bool {
        if !self.pane_state.drag.as_ref().is_some_and(Drag::shown) {
            return false;
        }
        self.drag_cancel();
        true
    }

    pub(super) fn drag_outline(&self) -> Option<Outline> {
        match self.pane_state.drag.as_ref()? {
            Drag::Sep { edge, cells, at } => {
                let p = self.sep_now(*edge, cells, *at)?;
                Some(Outline::Lines(edge_lines(&p, self.panes_area(), self.min_cols(), *edge)))
            }
            Drag::Tab { uid, started: true, .. } => self.drop_zone(*uid).map(|(_, _, r)| Outline::Box(r)),
            Drag::Tab { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panes::{Preset, Split};

    const AREA: Rect = Rect { x: 0, y: 0, cols: 400, rows: 30 };
    const X1: Edge = Edge { axis: Axis::X, index: 1 };

    fn two_columns() -> Panes {
        let mut p = Panes::default();
        p.add(1);
        assert!(p.split_focused(Split::Cols));
        p.add(2);
        p
    }

    fn x1_at(p: &Panes) -> u16 {
        edge_lines(p, AREA, 80, X1).first().map_or(0, |s| sep_pos(*s))
    }

    #[test]
    fn a_separator_release_moves_only_the_edge_of_the_live_panes() {
        let mut p = two_columns();
        let cells = p.cells().to_vec();
        assert!(sep_result(&p, AREA, 80, X1, &cells, None).is_none(), "no motion, no move");
        let moved = sep_result(&p, AREA, 80, X1, &cells, Some(120)).expect("moves");
        assert_eq!(x1_at(&moved), 120);
        p.add(3);
        assert!(p.set_focus(0));
        assert!(p.remove(1));
        let next = sep_result(&p, AREA, 80, X1, &cells, Some(120)).expect("moves");
        assert_eq!(x1_at(&next), 120);
        assert_eq!(next.focus(), 0, "a focus move during the drag stays");
        assert_eq!(next.pane(1).map(|x| x.tabs.clone()), Some(vec![2, 3]), "a tab opened during the drag stays");
        assert_eq!(next.pane(0).map(|x| x.tabs.len()), Some(0), "a tab closed during the drag stays closed");
        assert_eq!(next.panes(), p.panes());
    }

    #[test]
    fn a_layout_change_during_a_separator_drag_cancels_it() {
        let p = two_columns();
        let cells = p.cells().to_vec();
        for pr in [Preset::Columns(1), Preset::Columns(3), Preset::Rows(2), Preset::Grid] {
            let mut q = p.clone();
            assert!(q.apply(pr));
            assert!(sep_result(&q, AREA, 80, X1, &cells, Some(120)).is_none(), "{pr:?}");
        }
        let mut q = p.clone();
        assert!(q.close_focused());
        assert!(sep_result(&q, AREA, 80, X1, &cells, Some(120)).is_none(), "close pane");
    }

    #[test]
    fn a_tab_drop_goes_to_the_pane_under_the_pointer_after_a_split() {
        let mut p = two_columns();
        p.add_to(0, 4);
        p.set_focus(0);
        let r1 = p.place(AREA, 80).panes[1].rect;
        let at = Some((r1.x + 2, r1.y));
        assert_eq!(zone_at(&p, &p.place(AREA, 80), 1, at, None).map(|t| t.0), Some(1));
        assert!(p.split_focused(Split::Cols));
        let shown = p.place(AREA, 80);
        let (pane, z, rect) = zone_at(&p, &shown, 1, at, None).expect("a zone");
        assert_eq!((pane, z), (2, Zone::Row), "the outlined pane is now pane 3");
        assert_eq!(rect, shown.panes[2].rect);
        assert!(p.drop_tab(1, pane, z));
        assert_eq!(p.pane(2).map(|x| x.tabs.clone()), Some(vec![2, 1]));
        assert_eq!(p.pane(1).map(|x| x.tabs.len()), Some(0));
        assert!(zone_at(&p, &shown, 9, at, None).is_none(), "a tab closed during the drag drops nowhere");
    }

    #[test]
    fn no_drop_zone_over_the_dock_or_outside_the_panes() {
        let p = two_columns();
        let shown = p.place(AREA, 80);
        let r0 = shown.panes[0].rect;
        let at = Some((r0.x + 3, r0.y + 10));
        assert!(zone_at(&p, &shown, 2, at, None).is_some());
        assert!(zone_at(&p, &shown, 2, at, Some(Rect { x: r0.x, y: r0.y + 1, cols: 10, rows: 20 })).is_none());
        assert!(zone_at(&p, &shown, 2, None, None).is_none());
    }

    #[test]
    fn the_drag_cell_is_none_outside_the_window_and_over_the_sidebar() {
        let cell = (10, 20);
        assert_eq!(cell_in((5.0, 5.0), cell, 200, 30), Some((0, 0)));
        assert_eq!(cell_in((1999.0, 599.0), cell, 200, 30), Some((199, 29)));
        assert_eq!(cell_in((-1.0, 5.0), cell, 200, 30), None, "left of the window");
        assert_eq!(cell_in((5.0, -0.5), cell, 200, 30), None, "above the window");
        assert_eq!(cell_in((5.0, 600.0), cell, 200, 30), None, "below the window");
        assert_eq!(cell_in((2000.0, 5.0), cell, 200, 30), None, "right of the window");
        assert_eq!(cell_in((1700.0, 5.0), cell, 170, 30), None, "over a 30-column sidebar");
        assert_eq!(cell_in((1699.0, 5.0), cell, 170, 30), Some((169, 0)));
        assert_eq!(cell_in((5.0, 5.0), (0, 20), 200, 30), None);
    }
}

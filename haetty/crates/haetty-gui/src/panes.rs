pub type TabId = u64;

pub const MIN_COLS_DEFAULT: u16 = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    Cols,
    Rows,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub cols: u16,
    pub rows: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pane {
    pub tabs: Vec<TabId>,
    pub active: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panes {
    split: Option<Split>,
    panes: Vec<Pane>,
    focus: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sep {
    Col { x: u16, y: u16, rows: u16 },
    Row { x: u16, y: u16, cols: u16 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub pane: usize,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub panes: Vec<Placed>,
    pub sep: Option<Sep>,
    pub folded: bool,
}

impl Default for Panes {
    fn default() -> Self {
        Panes { split: None, panes: vec![Pane::default()], focus: 0 }
    }
}

impl Panes {
    pub fn split(&self) -> Option<Split> {
        self.split
    }

    pub fn len(&self) -> usize {
        self.panes.len()
    }

    pub fn is_split(&self) -> bool {
        self.split.is_some()
    }

    pub fn focus(&self) -> usize {
        self.focus
    }

    pub fn pane(&self, i: usize) -> Option<&Pane> {
        self.panes.get(i)
    }

    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    pub fn focused_tab(&self) -> Option<TabId> {
        self.active_of(self.focus)
    }

    pub fn active_of(&self, pane: usize) -> Option<TabId> {
        let p = self.panes.get(pane)?;
        p.tabs.get(p.active).copied()
    }

    pub fn pane_of(&self, id: TabId) -> Option<usize> {
        self.panes.iter().position(|p| p.tabs.contains(&id))
    }

    pub fn add(&mut self, id: TabId) {
        let f = self.focus;
        if let Some(p) = self.panes.get_mut(f) {
            p.tabs.push(id);
            p.active = p.tabs.len() - 1;
        }
    }

    pub fn add_to(&mut self, pane: usize, id: TabId) {
        let i = if pane < self.panes.len() { pane } else { 0 };
        if let Some(p) = self.panes.get_mut(i) {
            p.tabs.push(id);
            if p.tabs.len() == 1 {
                p.active = 0;
            }
        }
    }

    pub fn remove(&mut self, id: TabId) -> bool {
        let Some(pi) = self.pane_of(id) else {
            return false;
        };
        let p = &mut self.panes[pi];
        let Some(i) = p.tabs.iter().position(|t| *t == id) else {
            return false;
        };
        p.tabs.remove(i);
        if p.tabs.is_empty() {
            p.active = 0;
        } else if p.active >= p.tabs.len() || p.active > i {
            p.active = p.active.saturating_sub(1).min(p.tabs.len() - 1);
        }
        true
    }

    pub fn replace(&mut self, old: TabId, new: TabId) -> bool {
        for p in &mut self.panes {
            if let Some(t) = p.tabs.iter_mut().find(|t| **t == old) {
                *t = new;
                return true;
            }
        }
        false
    }

    pub fn select(&mut self, id: TabId) -> bool {
        let Some(pi) = self.pane_of(id) else {
            return false;
        };
        let Some(i) = self.panes[pi].tabs.iter().position(|t| *t == id) else {
            return false;
        };
        self.panes[pi].active = i;
        self.focus = pi;
        true
    }

    pub fn select_index(&mut self, pane: usize, i: usize) -> bool {
        let Some(p) = self.panes.get_mut(pane) else {
            return false;
        };
        if i >= p.tabs.len() {
            return false;
        }
        p.active = i;
        self.focus = pane;
        true
    }

    pub fn cycle(&mut self, step: isize) -> bool {
        let f = self.focus;
        let Some(p) = self.panes.get_mut(f) else {
            return false;
        };
        let n = p.tabs.len();
        if n < 2 {
            return false;
        }
        let next = (p.active as isize + step).rem_euclid(n as isize) as usize;
        let changed = next != p.active;
        p.active = next;
        changed
    }

    pub fn set_focus(&mut self, pane: usize) -> bool {
        if pane >= self.panes.len() || pane == self.focus {
            return false;
        }
        self.focus = pane;
        true
    }

    pub fn neighbour(&self, pane: usize, d: Dir) -> Option<usize> {
        let split = self.split?;
        if self.panes.len() < 2 {
            return None;
        }
        match (split, d, pane) {
            (Split::Cols, Dir::Left, 1) | (Split::Rows, Dir::Up, 1) => Some(0),
            (Split::Cols, Dir::Right, 0) | (Split::Rows, Dir::Down, 0) => Some(1),
            _ => None,
        }
    }

    pub fn split_focused(&mut self, s: Split) -> bool {
        if self.split.is_some() || self.panes.len() != 1 {
            return false;
        }
        self.panes.push(Pane::default());
        self.split = Some(s);
        self.focus = 1;
        true
    }

    pub fn focus_dir(&mut self, d: Dir) -> bool {
        match self.neighbour(self.focus, d) {
            Some(n) => self.set_focus(n),
            None => false,
        }
    }

    pub fn move_active(&mut self, d: Dir) -> Option<TabId> {
        let n = self.neighbour(self.focus, d)?;
        let id = self.focused_tab()?;
        self.remove(id);
        self.focus = n;
        self.add(id);
        Some(id)
    }

    pub fn close_focused(&mut self) -> bool {
        if self.split.is_none() || self.panes.len() != 2 {
            return false;
        }
        let gone = self.panes.remove(self.focus);
        let keep = &mut self.panes[0];
        keep.tabs.extend(gone.tabs);
        if keep.active >= keep.tabs.len() {
            keep.active = 0;
        }
        self.split = None;
        self.focus = 0;
        true
    }

    pub fn place(&self, area: Rect, min_cols: u16) -> Shown {
        let Some(split) = self.split.filter(|_| self.panes.len() == 2) else {
            return Shown { panes: vec![Placed { pane: 0, rect: area }], sep: None, folded: false };
        };
        if fold(area.cols, Some(split), min_cols) {
            return Shown { panes: vec![Placed { pane: self.focus, rect: area }], sep: None, folded: true };
        }
        match split {
            Split::Cols => {
                let left = area.cols.saturating_sub(1) / 2;
                let right = area.cols.saturating_sub(1).saturating_sub(left);
                Shown {
                    panes: vec![
                        Placed { pane: 0, rect: Rect { x: area.x, y: area.y, cols: left, rows: area.rows } },
                        Placed {
                            pane: 1,
                            rect: Rect { x: area.x + left + 1, y: area.y, cols: right, rows: area.rows },
                        },
                    ],
                    sep: Some(Sep::Col { x: area.x + left, y: area.y, rows: area.rows }),
                    folded: false,
                }
            }
            Split::Rows => {
                let top = area.rows.saturating_sub(1) / 2;
                let bottom = area.rows.saturating_sub(1).saturating_sub(top);
                Shown {
                    panes: vec![
                        Placed { pane: 0, rect: Rect { x: area.x, y: area.y, cols: area.cols, rows: top } },
                        Placed {
                            pane: 1,
                            rect: Rect { x: area.x, y: area.y + top + 1, cols: area.cols, rows: bottom },
                        },
                    ],
                    sep: Some(Sep::Row { x: area.x, y: area.y + top, cols: area.cols }),
                    folded: false,
                }
            }
        }
    }

    pub fn layout_line(&self) -> Option<String> {
        let split = self.split?;
        let (cols, rows, cells) = match split {
            Split::Cols => ("0,0.5,1", "0,1", "0,0,1,1;1,0,2,1"),
            Split::Rows => ("0,1", "0,0.5,1", "0,0,1,1;0,1,1,2"),
        };
        Some(format!("cols={cols} rows={rows} cells={cells} focus={}", self.focus))
    }

    pub fn from_saved(line: Option<&str>, tabs: &[(TabId, u8)]) -> Panes {
        let mut out = Panes::default();
        let parsed = line.and_then(parse_layout);
        let Some((split, focus)) = parsed else {
            for (id, _) in tabs {
                out.add_to(0, *id);
            }
            return out;
        };
        let mut counts = [0usize; 2];
        for (_, col) in tabs {
            counts[usize::from(*col == 1)] += 1;
        }
        if counts[0] == 0 || counts[1] == 0 {
            for (id, _) in tabs {
                out.add_to(0, *id);
            }
            return out;
        }
        out.panes.push(Pane::default());
        out.split = Some(split);
        out.focus = focus;
        for (id, col) in tabs {
            out.add_to(usize::from(*col == 1), *id);
        }
        out
    }
}

fn parse_layout(line: &str) -> Option<(Split, usize)> {
    let mut cells = None;
    let mut focus = None;
    for word in line.split_whitespace() {
        let (k, v) = word.split_once('=')?;
        match k {
            "cells" => cells = Some(v),
            "focus" => focus = v.parse::<usize>().ok(),
            _ => {}
        }
    }
    let focus = focus.filter(|f| *f < 2)?;
    let split = match cells? {
        "0,0,1,1;1,0,2,1" => Split::Cols,
        "0,0,1,1;0,1,1,2" => Split::Rows,
        _ => return None,
    };
    Some((split, focus))
}

pub fn need_cols(split: Option<Split>, min: u16) -> u16 {
    match split {
        None => 0,
        Some(Split::Cols) => min.saturating_mul(2).saturating_add(1),
        Some(Split::Rows) => min,
    }
}

pub fn sidebar_docks(window_cols: u16, sidebar_cols: u16, split: Option<Split>, min: u16) -> bool {
    window_cols.saturating_sub(sidebar_cols) >= need_cols(split, min)
}

pub fn fold(area_cols: u16, split: Option<Split>, min: u16) -> bool {
    split == Some(Split::Cols) && area_cols < need_cols(split, min)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two(s: Split) -> Panes {
        let mut p = Panes::default();
        p.add(1);
        p.add(2);
        assert!(p.split_focused(s));
        p
    }

    fn area(cols: u16, rows: u16) -> Rect {
        Rect { x: 3, y: 2, cols, rows }
    }

    #[test]
    fn replace_keeps_the_place_and_the_active_tab() {
        let mut p = two(Split::Cols);
        p.add(3);
        p.add(4);
        p.select_index(1, 0);
        assert!(p.replace(3, 30));
        assert!(!p.replace(99, 5));
        assert_eq!(p.pane(1).map(|x| (x.tabs.clone(), x.active)), Some((vec![30, 4], 0)));
        assert_eq!(p.focused_tab(), Some(30));
    }

    #[test]
    fn default_is_one_empty_pane() {
        let p = Panes::default();
        assert_eq!(p.len(), 1);
        assert!(!p.is_split());
        assert_eq!(p.split(), None);
        assert_eq!(p.focus(), 0);
        assert_eq!(p.focused_tab(), None);
        assert_eq!(p.pane(1), None);
        assert_eq!(p.layout_line(), None);
    }

    #[test]
    fn add_appends_and_activates() {
        let mut p = Panes::default();
        p.add(10);
        p.add(11);
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![10, 11]));
        assert_eq!(p.focused_tab(), Some(11));
        assert_eq!(p.pane_of(10), Some(0));
        assert_eq!(p.pane_of(99), None);
    }

    #[test]
    fn add_to_keeps_active_and_clamps_pane() {
        let mut p = Panes::default();
        p.add_to(5, 1);
        assert_eq!(p.focused_tab(), Some(1));
        p.add_to(0, 2);
        p.add_to(0, 3);
        assert_eq!(p.focused_tab(), Some(1));
        assert_eq!(p.pane(0).map(|x| x.tabs.len()), Some(3));
    }

    #[test]
    fn remove_clamps_like_after_removal() {
        let mut p = Panes::default();
        for i in 1..=4 {
            p.add(i);
        }
        assert!(p.select(3));
        assert!(p.remove(1));
        assert_eq!(p.focused_tab(), Some(3));
        assert!(p.remove(3));
        assert_eq!(p.focused_tab(), Some(4));
        assert!(p.remove(4));
        assert_eq!(p.focused_tab(), Some(2));
        assert!(p.remove(2));
        assert_eq!(p.focused_tab(), None);
        assert_eq!(p.pane(0).map(|x| x.active), Some(0));
        assert!(!p.remove(2));
    }

    #[test]
    fn remove_before_active_shifts_active() {
        let mut p = Panes::default();
        for i in 1..=3 {
            p.add(i);
        }
        assert!(p.remove(2));
        assert_eq!(p.focused_tab(), Some(3));
        assert_eq!(p.pane(0).map(|x| x.active), Some(1));
    }

    #[test]
    fn remove_in_other_pane_keeps_pane() {
        let mut p = two(Split::Cols);
        p.add(3);
        assert!(p.remove(3));
        assert_eq!(p.len(), 2);
        assert_eq!(p.focused_tab(), None);
        assert_eq!(p.focus(), 1);
    }

    #[test]
    fn select_and_select_index_focus_pane() {
        let mut p = two(Split::Cols);
        p.add(3);
        assert!(p.select(2));
        assert_eq!(p.focus(), 0);
        assert_eq!(p.focused_tab(), Some(2));
        assert!(p.select_index(1, 0));
        assert_eq!(p.focus(), 1);
        assert_eq!(p.focused_tab(), Some(3));
        assert!(!p.select_index(1, 1));
        assert!(!p.select_index(2, 0));
        assert!(!p.select(77));
    }

    #[test]
    fn cycle_wraps_within_focused_pane() {
        let mut p = Panes::default();
        for i in 1..=3 {
            p.add(i);
        }
        assert!(p.cycle(1));
        assert_eq!(p.focused_tab(), Some(1));
        assert!(p.cycle(-1));
        assert_eq!(p.focused_tab(), Some(3));
        let mut one = Panes::default();
        one.add(1);
        assert!(!one.cycle(1));
        let mut q = two(Split::Cols);
        q.add(9);
        assert!(!q.cycle(1));
        assert_eq!(q.active_of(0), Some(2));
    }

    #[test]
    fn set_focus_reports_change() {
        let mut p = two(Split::Cols);
        assert!(!p.set_focus(1));
        assert!(p.set_focus(0));
        assert!(!p.set_focus(5));
    }

    #[test]
    fn split_cols_and_rows_focus_new_empty_pane() {
        for s in [Split::Cols, Split::Rows] {
            let mut p = Panes::default();
            p.add(1);
            assert!(p.split_focused(s));
            assert_eq!(p.split(), Some(s));
            assert_eq!(p.len(), 2);
            assert_eq!(p.focus(), 1);
            assert_eq!(p.pane(1).map(|x| x.tabs.len()), Some(0));
            assert_eq!(p.active_of(0), Some(1));
            assert!(!p.split_focused(s));
            assert!(!p.split_focused(Split::Cols));
            assert_eq!(p.len(), 2);
        }
    }

    #[test]
    fn focus_dir_cols() {
        let mut p = two(Split::Cols);
        assert!(!p.focus_dir(Dir::Right));
        assert!(!p.focus_dir(Dir::Up));
        assert!(!p.focus_dir(Dir::Down));
        assert_eq!(p.focus(), 1);
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.focus(), 0);
        assert!(!p.focus_dir(Dir::Left));
        assert!(!p.focus_dir(Dir::Up));
        assert!(!p.focus_dir(Dir::Down));
        assert!(p.focus_dir(Dir::Right));
        assert_eq!(p.focus(), 1);
    }

    #[test]
    fn focus_dir_rows() {
        let mut p = two(Split::Rows);
        assert!(!p.focus_dir(Dir::Down));
        assert!(!p.focus_dir(Dir::Left));
        assert!(!p.focus_dir(Dir::Right));
        assert!(p.focus_dir(Dir::Up));
        assert_eq!(p.focus(), 0);
        assert!(!p.focus_dir(Dir::Up));
        assert!(!p.focus_dir(Dir::Left));
        assert!(!p.focus_dir(Dir::Right));
        assert!(p.focus_dir(Dir::Down));
        assert_eq!(p.focus(), 1);
    }

    #[test]
    fn focus_dir_without_split_does_nothing() {
        let mut p = Panes::default();
        for d in [Dir::Left, Dir::Right, Dir::Up, Dir::Down] {
            assert!(!p.focus_dir(d));
        }
    }

    #[test]
    fn move_active_cols_both_ways() {
        let mut p = two(Split::Cols);
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.move_active(Dir::Right), Some(2));
        assert_eq!(p.focus(), 1);
        assert_eq!(p.focused_tab(), Some(2));
        assert_eq!(p.active_of(0), Some(1));
        assert_eq!(p.move_active(Dir::Left), Some(2));
        assert_eq!(p.focus(), 0);
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        assert_eq!(p.focused_tab(), Some(2));
        assert_eq!(p.pane(1).map(|x| x.tabs.len()), Some(0));
    }

    #[test]
    fn move_active_rows_both_ways() {
        let mut p = two(Split::Rows);
        assert!(p.focus_dir(Dir::Up));
        assert_eq!(p.move_active(Dir::Down), Some(2));
        assert_eq!(p.focus(), 1);
        assert_eq!(p.move_active(Dir::Up), Some(2));
        assert_eq!(p.focus(), 0);
    }

    #[test]
    fn move_active_can_empty_source() {
        let mut p = Panes::default();
        p.add(1);
        assert!(p.split_focused(Split::Cols));
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.move_active(Dir::Right), Some(1));
        assert_eq!(p.active_of(0), None);
        assert_eq!(p.focused_tab(), Some(1));
        assert_eq!(p.focus(), 1);
    }

    #[test]
    fn move_active_refusals() {
        let mut p = two(Split::Cols);
        assert_eq!(p.move_active(Dir::Left), None);
        assert_eq!(p.move_active(Dir::Right), None);
        assert_eq!(p.move_active(Dir::Up), None);
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.move_active(Dir::Left), None);
        assert_eq!(p.move_active(Dir::Down), None);
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        let mut empty = Panes::default();
        assert!(empty.split_focused(Split::Cols));
        assert_eq!(empty.move_active(Dir::Left), None);
        let mut single = Panes::default();
        single.add(1);
        assert_eq!(single.move_active(Dir::Right), None);
    }

    #[test]
    fn close_focused_moves_tabs_and_keeps_other_active() {
        let mut p = two(Split::Cols);
        p.add(3);
        p.add(4);
        assert!(p.select(1));
        assert!(p.select_index(1, 0));
        assert_eq!(p.focused_tab(), Some(3));
        assert!(p.close_focused());
        assert!(!p.is_split());
        assert_eq!(p.len(), 1);
        assert_eq!(p.focus(), 0);
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2, 3, 4]));
        assert_eq!(p.focused_tab(), Some(1));
        assert!(!p.close_focused());
    }

    #[test]
    fn close_focused_first_pane_keeps_second_active() {
        let mut p = two(Split::Rows);
        p.add(3);
        p.add(4);
        assert!(p.select_index(0, 0));
        assert!(p.close_focused());
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![3, 4, 1, 2]));
        assert_eq!(p.focused_tab(), Some(4));
        assert_eq!(p.focus(), 0);
    }

    #[test]
    fn close_focused_empty_into_other() {
        let mut p = two(Split::Cols);
        assert!(p.close_focused());
        assert_eq!(p.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        assert_eq!(p.focused_tab(), Some(2));
    }

    #[test]
    fn place_cols_odd_and_even() {
        let p = two(Split::Cols);
        let s = p.place(area(101, 30), 40);
        assert!(!s.folded);
        assert_eq!(
            s.panes,
            vec![
                Placed { pane: 0, rect: Rect { x: 3, y: 2, cols: 50, rows: 30 } },
                Placed { pane: 1, rect: Rect { x: 54, y: 2, cols: 50, rows: 30 } },
            ]
        );
        assert_eq!(s.sep, Some(Sep::Col { x: 53, y: 2, rows: 30 }));
        let s = p.place(area(100, 30), 40);
        assert_eq!(s.panes[0].rect.cols, 49);
        assert_eq!(s.panes[1].rect.cols, 50);
        assert_eq!(s.panes[1].rect.x, 3 + 49 + 1);
        assert_eq!(s.sep, Some(Sep::Col { x: 52, y: 2, rows: 30 }));
    }

    #[test]
    fn place_rows_odd_and_even() {
        let p = two(Split::Rows);
        let s = p.place(area(90, 31), 80);
        assert!(!s.folded);
        assert_eq!(
            s.panes,
            vec![
                Placed { pane: 0, rect: Rect { x: 3, y: 2, cols: 90, rows: 15 } },
                Placed { pane: 1, rect: Rect { x: 3, y: 18, cols: 90, rows: 15 } },
            ]
        );
        assert_eq!(s.sep, Some(Sep::Row { x: 3, y: 17, cols: 90 }));
        let s = p.place(area(90, 30), 80);
        assert_eq!(s.panes[0].rect.rows, 14);
        assert_eq!(s.panes[1].rect.rows, 15);
        assert_eq!(s.panes[1].rect.y, 2 + 14 + 1);
        assert_eq!(s.sep, Some(Sep::Row { x: 3, y: 16, cols: 90 }));
    }

    #[test]
    fn place_rows_never_folds() {
        let p = two(Split::Rows);
        let s = p.place(area(10, 30), 80);
        assert!(!s.folded);
        assert_eq!(s.panes.len(), 2);
    }

    #[test]
    fn place_one_pane_is_area() {
        let mut p = Panes::default();
        p.add(1);
        let a = area(70, 20);
        let s = p.place(a, 80);
        assert_eq!(s, Shown { panes: vec![Placed { pane: 0, rect: a }], sep: None, folded: false });
    }

    #[test]
    fn fold_boundary_and_focused_only() {
        let mut p = two(Split::Cols);
        let s = p.place(area(160, 30), 80);
        assert!(s.folded);
        assert_eq!(s.sep, None);
        assert_eq!(s.panes.len(), 1);
        assert_eq!(s.panes[0].pane, 1);
        assert_eq!(s.panes[0].rect, area(160, 30));
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.place(area(160, 30), 80).panes[0].pane, 0);
        let s = p.place(area(161, 30), 80);
        assert!(!s.folded);
        assert_eq!(s.panes.len(), 2);
        assert_eq!(s.panes[0].rect.cols, 80);
        assert_eq!(s.panes[1].rect.cols, 80);
        assert!(s.sep.is_some());
    }

    #[test]
    fn fold_fn() {
        assert!(fold(160, Some(Split::Cols), 80));
        assert!(!fold(161, Some(Split::Cols), 80));
        assert!(!fold(1, Some(Split::Rows), 80));
        assert!(!fold(1, None, 80));
    }

    #[test]
    fn need_cols_values() {
        assert_eq!(need_cols(None, 80), 0);
        assert_eq!(need_cols(Some(Split::Cols), 80), 161);
        assert_eq!(need_cols(Some(Split::Rows), 80), 80);
    }

    #[test]
    fn sidebar_docks_boundary() {
        assert!(sidebar_docks(203, 42, Some(Split::Cols), 80));
        assert!(!sidebar_docks(202, 42, Some(Split::Cols), 80));
        assert!(sidebar_docks(122, 42, Some(Split::Rows), 80));
        assert!(!sidebar_docks(121, 42, Some(Split::Rows), 80));
        assert!(sidebar_docks(42, 42, None, 80));
        assert!(!sidebar_docks(10, 42, Some(Split::Cols), 80));
    }

    #[test]
    fn layout_line_both_splits() {
        let mut p = two(Split::Cols);
        assert_eq!(p.layout_line().as_deref(), Some("cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1"));
        assert!(p.focus_dir(Dir::Left));
        assert_eq!(p.layout_line().as_deref(), Some("cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0"));
        let r = two(Split::Rows);
        assert_eq!(r.layout_line().as_deref(), Some("cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=1"));
    }

    #[test]
    fn from_saved_round_trip() {
        for s in [Split::Cols, Split::Rows] {
            let mut p = two(s);
            p.add(3);
            assert!(p.focus_dir(if s == Split::Cols { Dir::Left } else { Dir::Up }));
            let line = p.layout_line();
            let tabs = [(1, 0), (2, 0), (3, 1)];
            let q = Panes::from_saved(line.as_deref(), &tabs);
            assert_eq!(q.split(), Some(s));
            assert_eq!(q.focus(), 0);
            assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
            assert_eq!(q.pane(1).map(|x| x.tabs.clone()), Some(vec![3]));
            assert_eq!(q.layout_line(), line);
        }
    }

    #[test]
    fn from_saved_without_line_is_one_pane() {
        let q = Panes::from_saved(None, &[(1, 0), (2, 1), (3, 0)]);
        assert!(!q.is_split());
        assert_eq!(q.len(), 1);
        assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2, 3]));
        assert_eq!(q.focus(), 0);
    }

    #[test]
    fn from_saved_garbage_line_is_one_pane() {
        for line in [
            "",
            "garbage",
            "cols=0,1 rows=0,1",
            "cells=0,0,1,1;1,0,2,1",
            "cells=0,0,1,1;1,0,2,1 focus=2",
            "cells=0,0,1,1;1,0,2,1 focus=x",
            "cells=1,1,1,1;2,2,2,2 focus=0",
            "cells=0,0,1,1;1,0,2,1 =focus",
        ] {
            let q = Panes::from_saved(Some(line), &[(1, 0), (2, 1)]);
            assert!(!q.is_split(), "{line}");
            assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        }
    }

    #[test]
    fn from_saved_empty_pane_falls_back() {
        let line = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1";
        let q = Panes::from_saved(Some(line), &[(1, 0), (2, 0)]);
        assert!(!q.is_split());
        assert_eq!(q.focus(), 0);
        assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        let q = Panes::from_saved(Some(line), &[(1, 1), (2, 1)]);
        assert!(!q.is_split());
        assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 2]));
        let q = Panes::from_saved(Some(line), &[]);
        assert!(!q.is_split());
    }

    #[test]
    fn from_saved_pane_column_out_of_range_is_pane_zero() {
        let line = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1";
        let q = Panes::from_saved(Some(line), &[(1, 7), (2, 1), (3, 200)]);
        assert!(q.is_split());
        assert_eq!(q.focus(), 1);
        assert_eq!(q.pane(0).map(|x| x.tabs.clone()), Some(vec![1, 3]));
        assert_eq!(q.pane(1).map(|x| x.tabs.clone()), Some(vec![2]));
    }
}

pub type TabId = u64;

pub const MIN_COLS_DEFAULT: u16 = 55;
pub const MAX_PANES: usize = 4;
pub const MIN_ROWS: u16 = 5;
pub const STEP_BP: u16 = 500;
pub const ONE_BP: u16 = 10000;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Columns(u8),
    Grid,
    Rows(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Row,
    Half(Dir),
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub axis: Axis,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sep {
    Col { x: u16, y: u16, rows: u16 },
    Row { x: u16, y: u16, cols: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub sep: Sep,
    pub edge: Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    pub pane: usize,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub panes: Vec<Placed>,
    pub lines: Vec<Line>,
    pub folded: bool,
    pub maxed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Layout {
    cols: Vec<u16>,
    rows: Vec<u16>,
    cells: Vec<Cell>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panes {
    layout: Layout,
    panes: Vec<Pane>,
    focus: usize,
    max: bool,
}

struct Track {
    origin: u16,
    b: Vec<u16>,
    content: u16,
    min: u16,
}

impl Axis {
    fn other(self) -> Axis {
        match self {
            Axis::X => Axis::Y,
            Axis::Y => Axis::X,
        }
    }
}

impl Dir {
    fn side(self) -> (Axis, bool) {
        match self {
            Dir::Left => (Axis::X, true),
            Dir::Right => (Axis::X, false),
            Dir::Up => (Axis::Y, true),
            Dir::Down => (Axis::Y, false),
        }
    }
}

impl Cell {
    fn span(self, axis: Axis) -> (usize, usize) {
        match axis {
            Axis::X => (self.x0, self.x1),
            Axis::Y => (self.y0, self.y1),
        }
    }

    fn with_span(self, axis: Axis, (a, z): (usize, usize)) -> Cell {
        match axis {
            Axis::X => Cell { x0: a, x1: z, ..self },
            Axis::Y => Cell { y0: a, y1: z, ..self },
        }
    }

    fn shifted(self, axis: Axis, at: usize, up: bool) -> Cell {
        let (a, z) = self.span(axis);
        let f = |v: usize| match (up, v >= at, v > at) {
            (true, true, _) => v + 1,
            (false, _, true) => v - 1,
            _ => v,
        };
        self.with_span(axis, (f(a), f(z)))
    }
}

fn equal_edges(n: usize) -> Vec<u16> {
    let n = n.max(1) as u32;
    (0..=n).map(|k| ((k * u32::from(ONE_BP) + n / 2) / n) as u16).collect()
}

fn ceil_bp(b: u32, content: u32) -> u32 {
    (b * u32::from(ONE_BP)).div_ceil(content.max(1))
}

impl Layout {
    fn one() -> Layout {
        Layout { cols: equal_edges(1), rows: equal_edges(1), cells: vec![Cell { x0: 0, y0: 0, x1: 1, y1: 1 }] }
    }

    fn preset(p: Preset) -> Option<Layout> {
        let line = |n: u8, axis: Axis| {
            let n = usize::from(n);
            let cells = (0..n).map(|k| Cell { x0: 0, y0: 0, x1: 1, y1: 1 }.with_span(axis, (k, k + 1))).collect();
            match axis {
                Axis::X => Layout { cols: equal_edges(n), rows: equal_edges(1), cells },
                Axis::Y => Layout { cols: equal_edges(1), rows: equal_edges(n), cells },
            }
        };
        match p {
            Preset::Columns(n @ 1..=4) => Some(line(n, Axis::X)),
            Preset::Rows(n @ 1..=4) => Some(line(n, Axis::Y)),
            Preset::Grid => Some(Layout {
                cols: equal_edges(2),
                rows: equal_edges(2),
                cells: vec![
                    Cell { x0: 0, y0: 0, x1: 1, y1: 1 },
                    Cell { x0: 1, y0: 0, x1: 2, y1: 1 },
                    Cell { x0: 0, y0: 1, x1: 1, y1: 2 },
                    Cell { x0: 1, y0: 1, x1: 2, y1: 2 },
                ],
            }),
            _ => None,
        }
    }

    fn edges(&self, axis: Axis) -> &[u16] {
        match axis {
            Axis::X => &self.cols,
            Axis::Y => &self.rows,
        }
    }

    fn edges_mut(&mut self, axis: Axis) -> &mut Vec<u16> {
        match axis {
            Axis::X => &mut self.cols,
            Axis::Y => &mut self.rows,
        }
    }

    fn intervals(&self, axis: Axis) -> usize {
        self.edges(axis).len().saturating_sub(1)
    }

    fn insert_edge(&mut self, axis: Axis, at: usize, v: u16) {
        self.edges_mut(axis).insert(at, v);
        for c in &mut self.cells {
            *c = c.shifted(axis, at, true);
        }
    }

    fn prune(&mut self) {
        for axis in [Axis::X, Axis::Y] {
            for k in (1..self.intervals(axis)).rev() {
                let used = self.cells.iter().any(|c| {
                    let (a, z) = c.span(axis);
                    a == k || z == k
                });
                if !used {
                    self.edges_mut(axis).remove(k);
                    for c in &mut self.cells {
                        *c = c.shifted(axis, k, false);
                    }
                }
            }
        }
    }

    fn equalized(&self) -> Layout {
        Layout {
            cols: equal_edges(self.intervals(Axis::X)),
            rows: equal_edges(self.intervals(Axis::Y)),
            cells: self.cells.clone(),
        }
    }
}

impl Track {
    fn new(edges: &[u16], origin: u16, len: u16, min: u16) -> Track {
        let n = edges.len().saturating_sub(1).max(1) as u32;
        let content = u32::from(len).saturating_sub(n - 1);
        let mut b: Vec<u32> = edges.iter().map(|e| u32::from(*e) * content / u32::from(ONE_BP)).collect();
        let m = u32::from(min);
        if content >= n * m {
            for k in 1..n as usize {
                let lo = b[k - 1] + m;
                let hi = content - (n - k as u32) * m;
                b[k] = b[k].max(lo).min(hi);
            }
        }
        Track { origin, b: b.into_iter().map(|v| v as u16).collect(), content: content as u16, min }
    }

    fn start(&self, k: usize) -> u16 {
        self.origin + self.b[k] + k as u16
    }

    fn len(&self, a: usize, z: usize) -> u16 {
        (self.b[z] - self.b[a] + (z - a) as u16).saturating_sub(1)
    }

    fn sep(&self, k: usize) -> u16 {
        self.start(k).saturating_sub(1)
    }

    fn raw(&self, e: u16) -> u16 {
        (u32::from(e) * u32::from(self.content) / u32::from(ONE_BP)) as u16
    }
}

impl Shown {
    pub fn seps(&self) -> Vec<Sep> {
        self.lines.iter().map(|l| l.sep).collect()
    }

    pub fn edge_at(&self, col: u16, row: u16) -> Option<Edge> {
        let hit = |l: &Line, row: u16| match l.sep {
            Sep::Col { x, y, rows } => col == x && row >= y && row < y + rows,
            Sep::Row { x, y, cols } => row == y && col >= x && col < x + cols,
        };
        let column = |row: Option<u16>| {
            let row = row?;
            self.lines.iter().find(|l| l.edge.axis == Axis::X && hit(l, row))
        };
        if let Some(l) = column(Some(row)) {
            return Some(l.edge);
        }
        let on = self.lines.iter().find(|l| hit(l, row))?;
        let joint = column(row.checked_sub(1)).or_else(|| column(row.checked_add(1)));
        Some(joint.unwrap_or(on).edge)
    }
}

impl Default for Panes {
    fn default() -> Self {
        Panes { layout: Layout::one(), panes: vec![Pane::default()], focus: 0, max: false }
    }
}

impl Panes {
    pub fn len(&self) -> usize {
        self.panes.len()
    }

    pub fn is_split(&self) -> bool {
        self.panes.len() > 1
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

    pub fn cells(&self) -> &[Cell] {
        &self.layout.cells
    }

    pub fn edges(&self, axis: Axis) -> &[u16] {
        self.layout.edges(axis)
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
        let c = *self.layout.cells.get(pane)?;
        let (axis, before) = d.side();
        let other = axis.other();
        let (a, z) = c.span(axis);
        let (p, q) = c.span(other);
        let oe = self.layout.edges(other);
        let mid = (u32::from(oe[p]) + u32::from(oe[q])) / 2;
        let mut found: Vec<(usize, (usize, usize))> = self
            .layout
            .cells
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                let (oa, oz) = o.span(axis);
                let (op, oq) = o.span(other);
                *i != pane && (if before { oz == a } else { oa == z }) && op < q && oq > p
            })
            .map(|(i, o)| (i, o.span(other)))
            .collect();
        found.sort_by_key(|(_, s)| s.0);
        let holds = |s: &(usize, usize)| u32::from(oe[s.0]) <= mid && mid <= u32::from(oe[s.1]);
        found.iter().find(|(_, s)| holds(s)).or(found.first()).map(|(i, _)| *i)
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
        self.move_to(id, n).then_some(id)
    }

    pub fn move_to(&mut self, id: TabId, pane: usize) -> bool {
        if pane >= self.panes.len() || self.pane_of(id).is_none_or(|p| p == pane) {
            return false;
        }
        self.remove(id);
        self.focus = pane;
        self.add(id);
        true
    }

    fn split_cell(&mut self, pane: usize, axis: Axis, after: bool) -> Option<usize> {
        if self.panes.len() >= MAX_PANES {
            return None;
        }
        let c = *self.layout.cells.get(pane)?;
        let (a, z) = c.span(axis);
        let e = self.layout.edges(axis);
        let mid = (u32::from(e[a]) + u32::from(e[z])) / 2;
        let (k, z) = if z - a >= 2 {
            ((a + 1..z).min_by_key(|k| u32::from(e[*k]).abs_diff(mid))?, z)
        } else {
            let m = mid as u16;
            if m <= e[a] || m >= e[z] {
                return None;
            }
            self.layout.insert_edge(axis, z, m);
            (z, z + 1)
        };
        let c = self.layout.cells[pane];
        let (lo, hi) = (c.with_span(axis, (a, k)), c.with_span(axis, (k, z)));
        let (keep, new) = if after { (lo, hi) } else { (hi, lo) };
        let at = if after { pane + 1 } else { pane };
        self.layout.cells[pane] = keep;
        self.layout.cells.insert(at, new);
        self.panes.insert(at, Pane::default());
        if self.focus >= at {
            self.focus += 1;
        }
        self.max = false;
        Some(at)
    }

    pub fn split_focused(&mut self, s: Split) -> bool {
        let axis = match s {
            Split::Cols => Axis::X,
            Split::Rows => Axis::Y,
        };
        match self.split_cell(self.focus, axis, true) {
            Some(n) => {
                self.focus = n;
                true
            }
            None => false,
        }
    }

    fn takers(&self, f: usize, d: Dir, single: bool) -> Option<Vec<usize>> {
        let fc = self.layout.cells[f];
        let (axis, before) = d.side();
        let other = axis.other();
        let (a, z) = fc.span(axis);
        let (p, q) = fc.span(other);
        let near: Vec<usize> = (0..self.layout.cells.len())
            .filter(|&i| {
                let o = self.layout.cells[i];
                let (oa, oz) = o.span(axis);
                let (op, oq) = o.span(other);
                i != f && (if before { oz == a } else { oa == z }) && op < q && oq > p
            })
            .collect();
        if near.is_empty() {
            return None;
        }
        if single {
            return near.iter().copied().find(|&i| self.layout.cells[i].span(other) == (p, q)).map(|i| vec![i]);
        }
        near.iter()
            .all(|&i| {
                let (op, oq) = self.layout.cells[i].span(other);
                op >= p && oq <= q
            })
            .then_some(near)
    }

    pub fn close_focused(&mut self) -> bool {
        if self.panes.len() < 2 {
            return false;
        }
        let f = self.focus;
        let sides = [Dir::Left, Dir::Right, Dir::Up, Dir::Down];
        let pick = |single: bool| sides.iter().find_map(|d| self.takers(f, *d, single).map(|t| (*d, t)));
        let Some((d, takers)) = pick(true).or_else(|| pick(false)) else {
            return false;
        };
        let fc = self.layout.cells[f];
        let (axis, before) = d.side();
        let (fa, fz) = fc.span(axis);
        for &t in &takers {
            let c = self.layout.cells[t];
            let (a, z) = c.span(axis);
            self.layout.cells[t] = c.with_span(axis, if before { (a, fz) } else { (fa, z) });
        }
        let first = takers.iter().copied().min().unwrap_or(0);
        let to = if first > f { first - 1 } else { first };
        let gone = self.panes.remove(f);
        self.layout.cells.remove(f);
        let keep = &mut self.panes[to];
        keep.tabs.extend(gone.tabs);
        if keep.active >= keep.tabs.len() {
            keep.active = 0;
        }
        self.focus = to;
        self.layout.prune();
        self.max = false;
        true
    }

    pub fn apply(&mut self, p: Preset) -> bool {
        let Some(target) = Layout::preset(p) else {
            return false;
        };
        if target.cells == self.layout.cells {
            if target == self.layout {
                return false;
            }
            self.layout = target;
            self.max = false;
            return true;
        }
        let n = target.cells.len();
        if self.panes.len() > n {
            let focused = self.focused_tab();
            let merged = self.focus >= n;
            let extra: Vec<Pane> = self.panes.drain(n..).collect();
            let last = &mut self.panes[n - 1];
            for x in extra {
                last.tabs.extend(x.tabs);
            }
            if merged {
                self.focus = n - 1;
                if let Some(at) = focused.and_then(|t| last.tabs.iter().position(|u| *u == t)) {
                    last.active = at;
                }
            }
            if last.active >= last.tabs.len() {
                last.active = 0;
            }
        }
        while self.panes.len() < n {
            self.panes.push(Pane::default());
        }
        self.layout = target;
        self.max = false;
        true
    }

    fn track(&self, area: Rect, min_cols: u16, axis: Axis) -> Track {
        match axis {
            Axis::X => Track::new(&self.layout.cols, area.x, area.cols, min_cols),
            Axis::Y => Track::new(&self.layout.rows, area.y, area.rows, MIN_ROWS),
        }
    }

    fn moved(&self, area: Rect, min_cols: u16, edge: Edge, target: i64, exact: Option<u16>) -> Option<Panes> {
        if self.panes.len() < 2 || self.max || self.folds(area.cols, min_cols) {
            return None;
        }
        let e = self.layout.edges(edge.axis);
        let i = edge.index;
        if i == 0 || i + 1 >= e.len() {
            return None;
        }
        let t = self.track(area, min_cols, edge.axis);
        let lo = i64::from(t.b[i - 1]) + i64::from(t.min);
        let hi = i64::from(t.b[i + 1]) - i64::from(t.min);
        if lo > hi || t.content == 0 {
            return None;
        }
        let to = target.clamp(lo, hi);
        if to == i64::from(t.b[i]) {
            return None;
        }
        let v = match exact.filter(|_| to == target) {
            Some(v) => u32::from(v),
            None => ceil_bp(to as u32, u32::from(t.content)),
        };
        let v = v.clamp(u32::from(e[i - 1]) + 1, u32::from(e[i + 1]) - 1) as u16;
        let mut out = self.clone();
        out.layout.edges_mut(edge.axis)[i] = v;
        out.max = false;
        Some(out)
    }

    pub fn step(&mut self, area: Rect, min_cols: u16, grow: bool) -> bool {
        if self.panes.len() < 2 || self.max || self.folds(area.cols, min_cols) {
            return false;
        }
        let c = self.layout.cells[self.focus];
        let inner = |axis: Axis| {
            let (a, z) = c.span(axis);
            a > 0 || z < self.layout.intervals(axis)
        };
        let Some(axis) = [Axis::X, Axis::Y].into_iter().find(|a| inner(*a)) else {
            return false;
        };
        let (a, z) = c.span(axis);
        let (index, outward) = if z < self.layout.intervals(axis) { (z, true) } else { (a, false) };
        let t = self.track(area, min_cols, axis);
        let stored = self.layout.edges(axis)[index];
        let now = t.b[index];
        let cur = if t.raw(stored) == now { u32::from(stored) } else { ceil_bp(u32::from(now), u32::from(t.content)) };
        let next = if grow == outward {
            (cur + u32::from(STEP_BP)).min(u32::from(ONE_BP))
        } else {
            cur.saturating_sub(u32::from(STEP_BP))
        };
        let next = next as u16;
        let target = i64::from(t.raw(next));
        match self.moved(area, min_cols, Edge { axis, index }, target, Some(next)) {
            Some(p) => {
                *self = p;
                true
            }
            None => false,
        }
    }

    pub fn equalize(&mut self) -> bool {
        if self.max {
            return false;
        }
        let eq = self.layout.equalized();
        if eq == self.layout {
            return false;
        }
        self.layout = eq;
        true
    }

    pub fn maxed(&self) -> bool {
        self.max
    }

    pub fn toggle_max(&mut self) -> bool {
        if self.panes.len() < 2 {
            return false;
        }
        self.max = !self.max;
        true
    }

    pub fn with_edge(&self, area: Rect, min_cols: u16, edge: Edge, at: u16) -> Option<Panes> {
        let origin = match edge.axis {
            Axis::X => area.x,
            Axis::Y => area.y,
        };
        let w = i64::from(at) - i64::from(origin) - edge.index as i64 + 1;
        self.moved(area, min_cols, edge, w, None)
    }

    pub fn drop_target(&self, id: TabId, pane: usize, z: Zone) -> Option<Zone> {
        let src = self.pane_of(id)?;
        let target = self.panes.get(pane)?;
        let z = match z {
            Zone::Half(_) if self.panes.len() >= MAX_PANES => Zone::Row,
            z => z,
        };
        if src != pane {
            return Some(z);
        }
        match z {
            Zone::Row => None,
            Zone::Half(_) => (target.tabs.len() > 1).then_some(z),
        }
    }

    pub fn drop_tab(&mut self, id: TabId, pane: usize, z: Zone) -> bool {
        match self.drop_target(id, pane, z) {
            None => false,
            Some(Zone::Row) => self.move_to(id, pane),
            Some(Zone::Half(d)) => {
                let (axis, before) = d.side();
                let Some(n) = self.split_cell(pane, axis, !before) else {
                    return false;
                };
                self.remove(id);
                self.focus = n;
                self.add(id);
                true
            }
        }
    }

    pub fn need_cols(&self, min_cols: u16) -> u16 {
        if self.panes.len() < 2 {
            return 0;
        }
        let nc = self.layout.intervals(Axis::X) as u16;
        if nc >= 2 {
            nc.saturating_mul(min_cols).saturating_add(nc - 1)
        } else {
            min_cols
        }
    }

    pub fn folds(&self, area_cols: u16, min_cols: u16) -> bool {
        self.panes.len() > 1 && self.layout.intervals(Axis::X) >= 2 && area_cols < self.need_cols(min_cols)
    }

    pub fn place(&self, area: Rect, min_cols: u16) -> Shown {
        if self.panes.len() < 2 {
            return Shown { panes: vec![Placed { pane: 0, rect: area }], lines: vec![], folded: false, maxed: false };
        }
        let folded = self.folds(area.cols, min_cols);
        if folded || self.max {
            return Shown {
                panes: vec![Placed { pane: self.focus, rect: area }],
                lines: vec![],
                folded,
                maxed: self.max,
            };
        }
        let tx = self.track(area, min_cols, Axis::X);
        let ty = self.track(area, min_cols, Axis::Y);
        let panes = self
            .layout
            .cells
            .iter()
            .enumerate()
            .map(|(pane, c)| Placed {
                pane,
                rect: Rect { x: tx.start(c.x0), y: ty.start(c.y0), cols: tx.len(c.x0, c.x1), rows: ty.len(c.y0, c.y1) },
            })
            .collect();
        Shown { panes, lines: self.lines(&tx, &ty), folded: false, maxed: false }
    }

    fn lines(&self, tx: &Track, ty: &Track) -> Vec<Line> {
        let mut out = vec![];
        for axis in [Axis::X, Axis::Y] {
            let (t, o) = match axis {
                Axis::X => (tx, ty),
                Axis::Y => (ty, tx),
            };
            let other = axis.other();
            let m = self.layout.intervals(other);
            for k in 1..self.layout.intervals(axis) {
                let on: Vec<bool> = (0..m)
                    .map(|j| {
                        self.layout.cells.iter().any(|c| {
                            let (p, q) = c.span(other);
                            c.span(axis).1 == k && p <= j && j < q
                        })
                    })
                    .collect();
                let mut j = 0;
                while j < m {
                    if !on[j] {
                        j += 1;
                        continue;
                    }
                    let s = j;
                    while j < m && on[j] {
                        j += 1;
                    }
                    let (pos, start, len) = (t.sep(k), o.start(s), o.len(s, j));
                    let sep = match axis {
                        Axis::X => Sep::Col { x: pos, y: start, rows: len },
                        Axis::Y => Sep::Row { x: start, y: pos, cols: len },
                    };
                    out.push(Line { sep, edge: Edge { axis, index: k } });
                }
            }
        }
        out
    }

    pub fn layout_line(&self) -> Option<String> {
        if self.panes.len() < 2 {
            return None;
        }
        let edges = |e: &[u16]| e.iter().map(|v| frac(*v)).collect::<Vec<_>>().join(",");
        let cells = self
            .layout
            .cells
            .iter()
            .map(|c| format!("{},{},{},{}", c.x0, c.y0, c.x1, c.y1))
            .collect::<Vec<_>>()
            .join(";");
        Some(format!(
            "cols={} rows={} cells={cells} focus={}",
            edges(&self.layout.cols),
            edges(&self.layout.rows),
            self.focus
        ))
    }

    pub fn layout_line_with(&self, rows: &[u8]) -> Option<String> {
        let line = self.layout_line()?;
        if self.panes.len() <= 2 {
            return Some(line);
        }
        let panes = rows.iter().map(u8::to_string).collect::<Vec<_>>().join(",");
        Some(format!("{line} panes={panes}"))
    }

    pub fn from_saved(line: Option<&str>, tabs: &[(TabId, u8)]) -> Panes {
        let mut out = Panes::default();
        let one = |mut out: Panes| {
            for (id, _) in tabs {
                out.add_to(0, *id);
            }
            out
        };
        let Some((layout, focus)) = line.and_then(parse_layout) else {
            return one(out);
        };
        let n = layout.cells.len();
        let at = |p: u8| if usize::from(p) < n { usize::from(p) } else { 0 };
        let mut counts = vec![0usize; n];
        for (_, p) in tabs {
            counts[at(*p)] += 1;
        }
        if n < 2 || counts.contains(&0) {
            return one(out);
        }
        out.panes = vec![Pane::default(); n];
        out.layout = layout;
        out.focus = focus;
        for (id, p) in tabs {
            out.add_to(at(*p), *id);
        }
        out
    }
}

fn frac(v: u16) -> String {
    match v {
        0 => "0".into(),
        v if v >= ONE_BP => "1".into(),
        v => format!("0.{}", format!("{v:04}").trim_end_matches('0')),
    }
}

fn parse_frac(s: &str) -> Option<u16> {
    let (int, digits) = match s.split_once('.') {
        Some((i, d)) if !d.is_empty() => (i, d),
        Some(_) => return None,
        None => (s, ""),
    };
    let whole: u32 = match int {
        "0" => 0,
        "1" => 1,
        _ => return None,
    };
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut ds = digits.bytes().map(|b| u32::from(b - b'0'));
    let mut v = 0;
    for _ in 0..4 {
        v = v * 10 + ds.next().unwrap_or(0);
    }
    if ds.next().is_some_and(|d| d >= 5) {
        v += 1;
    }
    let total = whole * u32::from(ONE_BP) + v;
    (total <= u32::from(ONE_BP)).then_some(total as u16)
}

fn parse_edges(v: &str) -> Option<Vec<u16>> {
    let e: Vec<u16> = v.split(',').map(parse_frac).collect::<Option<_>>()?;
    let ok = (2..=MAX_PANES + 1).contains(&e.len())
        && e.first() == Some(&0)
        && e.last() == Some(&ONE_BP)
        && e.windows(2).all(|w| w[0] < w[1]);
    ok.then_some(e)
}

fn parse_cells(v: &str, nc: usize, nr: usize) -> Option<Vec<Cell>> {
    let cells: Vec<Cell> = v
        .split(';')
        .map(|c| {
            let n: Vec<usize> = c.split(',').map(|x| x.parse().ok()).collect::<Option<_>>()?;
            match n[..] {
                [x0, y0, x1, y1] if x0 < x1 && y0 < y1 && x1 <= nc && y1 <= nr => Some(Cell { x0, y0, x1, y1 }),
                _ => None,
            }
        })
        .collect::<Option<_>>()?;
    if !(1..=MAX_PANES).contains(&cells.len()) {
        return None;
    }
    let mut seen = vec![0u8; nc * nr];
    for c in &cells {
        for y in c.y0..c.y1 {
            for x in c.x0..c.x1 {
                seen[y * nc + x] += 1;
            }
        }
    }
    seen.iter().all(|s| *s == 1).then_some(cells)
}

fn parse_layout(line: &str) -> Option<(Layout, usize)> {
    let (mut cols, mut rows, mut cells, mut focus) = (None, None, None, None);
    for word in line.split_whitespace() {
        let (k, v) = word.split_once('=')?;
        match k {
            "cols" => cols = Some(v),
            "rows" => rows = Some(v),
            "cells" => cells = Some(v),
            "focus" => focus = v.parse::<usize>().ok(),
            _ => {}
        }
    }
    let cols = parse_edges(cols?)?;
    let rows = parse_edges(rows?)?;
    let cells = parse_cells(cells?, cols.len() - 1, rows.len() - 1)?;
    let focus = focus.filter(|f| *f < cells.len())?;
    let mut layout = Layout { cols, rows, cells };
    layout.prune();
    Some((layout, focus))
}

pub fn row_panes(line: Option<&str>, column: &[u8]) -> Vec<u8> {
    let Some(line) = line else {
        return column.to_vec();
    };
    let Some((layout, _)) = parse_layout(line) else {
        return column.to_vec();
    };
    let n = layout.cells.len();
    let listed = line.split_whitespace().find_map(|w| w.strip_prefix("panes=")).and_then(|v| {
        if v.is_empty() {
            return Some(vec![]);
        }
        v.split(',').map(|x| x.parse::<u8>().ok().filter(|p| usize::from(*p) < n)).collect::<Option<Vec<u8>>>()
    });
    match listed {
        Some(p) if p.len() == column.len() => p,
        _ => column.to_vec(),
    }
}

pub fn sidebar_docks(window_cols: u16, sidebar_cols: u16, need: u16) -> bool {
    window_cols.saturating_sub(sidebar_cols) >= need
}

pub fn zone_in(r: Rect, col: u16, row: u16) -> Zone {
    if row <= r.y {
        return Zone::Row;
    }
    let (w, h) = (u64::from(r.cols.max(1)), u64::from(r.rows.max(1)));
    let dx = u64::from(col.saturating_sub(r.x).min(r.cols.saturating_sub(1)));
    let dy = u64::from(row.saturating_sub(r.y).min(r.rows.saturating_sub(1)));
    let near = [
        (Dir::Left, (2 * dx + 1) * h),
        (Dir::Right, (2 * (w - dx) - 1) * h),
        (Dir::Up, (2 * dy + 1) * w),
        (Dir::Down, (2 * (h - dy) - 1) * w),
    ];
    let best = near.iter().min_by_key(|(_, d)| *d).map_or(Dir::Left, |(d, _)| *d);
    Zone::Half(best)
}

pub fn zone_rect(r: Rect, z: Zone) -> Rect {
    let (hc, hr) = ((r.cols / 2).max(1).min(r.cols), (r.rows / 2).max(1).min(r.rows));
    match z {
        Zone::Row => r,
        Zone::Half(Dir::Left) => Rect { cols: hc, ..r },
        Zone::Half(Dir::Right) => Rect { x: r.x + r.cols - hc, cols: hc, ..r },
        Zone::Half(Dir::Up) => Rect { rows: hr, ..r },
        Zone::Half(Dir::Down) => Rect { y: r.y + r.rows - hr, rows: hr, ..r },
    }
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
            assert!(p.is_split());
            assert_eq!(p.len(), 2);
            assert_eq!(p.focus(), 1);
            assert_eq!(p.pane(1).map(|x| x.tabs.len()), Some(0));
            assert_eq!(p.active_of(0), Some(1));
            assert!(p.split_focused(s));
            assert_eq!((p.len(), p.focus()), (3, 2));
            assert!(p.split_focused(Split::Cols));
            assert_eq!((p.len(), p.focus()), (4, 3));
            assert!(!p.split_focused(s));
            assert!(!p.split_focused(Split::Rows));
            assert_eq!(p.len(), 4);
            assert_eq!(p.active_of(0), Some(1));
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
        assert_eq!(s.seps().first().copied(), Some(Sep::Col { x: 53, y: 2, rows: 30 }));
        let s = p.place(area(100, 30), 40);
        assert_eq!(s.panes[0].rect.cols, 49);
        assert_eq!(s.panes[1].rect.cols, 50);
        assert_eq!(s.panes[1].rect.x, 3 + 49 + 1);
        assert_eq!(s.seps().first().copied(), Some(Sep::Col { x: 52, y: 2, rows: 30 }));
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
        assert_eq!(s.seps().first().copied(), Some(Sep::Row { x: 3, y: 17, cols: 90 }));
        let s = p.place(area(90, 30), 80);
        assert_eq!(s.panes[0].rect.rows, 14);
        assert_eq!(s.panes[1].rect.rows, 15);
        assert_eq!(s.panes[1].rect.y, 2 + 14 + 1);
        assert_eq!(s.seps().first().copied(), Some(Sep::Row { x: 3, y: 16, cols: 90 }));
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
        assert_eq!(s, Shown { panes: vec![Placed { pane: 0, rect: a }], lines: vec![], folded: false, maxed: false });
    }

    #[test]
    fn fold_boundary_and_focused_only() {
        let mut p = two(Split::Cols);
        let s = p.place(area(160, 30), 80);
        assert!(s.folded);
        assert!(s.lines.is_empty());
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
        assert!(!s.lines.is_empty());
    }

    #[test]
    fn fold_fn() {
        let (c, r) = (two(Split::Cols), two(Split::Rows));
        assert!(c.folds(160, 80));
        assert!(!c.folds(161, 80));
        assert!(!r.folds(1, 80));
        assert!(!Panes::default().folds(1, 80));
    }

    #[test]
    fn need_cols_values() {
        assert_eq!(Panes::default().need_cols(80), 0);
        assert_eq!(two(Split::Cols).need_cols(80), 161);
        assert_eq!(two(Split::Rows).need_cols(80), 80);
    }

    #[test]
    fn sidebar_docks_boundary() {
        let (c, r) = (two(Split::Cols).need_cols(80), two(Split::Rows).need_cols(80));
        assert!(sidebar_docks(203, 42, c));
        assert!(!sidebar_docks(202, 42, c));
        assert!(sidebar_docks(122, 42, r));
        assert!(!sidebar_docks(121, 42, r));
        assert!(sidebar_docks(42, 42, Panes::default().need_cols(80)));
        assert!(!sidebar_docks(10, 42, c));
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
            assert_eq!(q.cells(), p.cells());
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

    fn cell(x0: usize, y0: usize, x1: usize, y1: usize) -> Cell {
        Cell { x0, y0, x1, y1 }
    }

    fn tabs(p: &Panes, i: usize) -> Vec<TabId> {
        p.pane(i).map(|x| x.tabs.clone()).unwrap_or_default()
    }

    fn filled(pr: Preset) -> Panes {
        let mut p = Panes::default();
        assert!(p.apply(pr));
        for i in 0..p.len() {
            p.add_to(i, i as TabId + 1);
        }
        p
    }

    fn tee() -> Panes {
        let mut p = two(Split::Cols);
        assert!(p.split_focused(Split::Rows));
        p
    }

    fn at0(cols: u16, rows: u16) -> Rect {
        Rect { x: 0, y: 0, cols, rows }
    }

    fn line(p: &Panes, edge: Edge, a: Rect, min: u16) -> Option<Sep> {
        p.place(a, min).lines.iter().find(|l| l.edge == edge).map(|l| l.sep)
    }

    fn check_tiling(p: &Panes, a: Rect, min: u16) {
        let s = p.place(a, min);
        let (w, h) = (usize::from(a.cols), usize::from(a.rows));
        let mut pane = vec![0u8; w * h];
        let mut sep = vec![false; w * h];
        for pl in &s.panes {
            let r = pl.rect;
            assert!(r.x >= a.x && r.y >= a.y && r.x + r.cols <= a.x + a.cols && r.y + r.rows <= a.y + a.rows, "{r:?}");
            for y in r.y..r.y + r.rows {
                for x in r.x..r.x + r.cols {
                    pane[usize::from(y - a.y) * w + usize::from(x - a.x)] += 1;
                }
            }
        }
        for sp in s.seps() {
            let cells: Vec<(u16, u16)> = match sp {
                Sep::Col { x, y, rows } => (y..y + rows).map(|r| (x, r)).collect(),
                Sep::Row { x, y, cols } => (x..x + cols).map(|c| (c, y)).collect(),
            };
            for (x, y) in cells {
                assert!(x >= a.x && y >= a.y && x < a.x + a.cols && y < a.y + a.rows, "{sp:?}");
                sep[usize::from(y - a.y) * w + usize::from(x - a.x)] = true;
            }
        }
        for i in 0..w * h {
            assert!((pane[i] == 1 && !sep[i]) || (pane[i] == 0 && sep[i]), "cell {} {} of {a:?}", i % w, i / w);
        }
    }

    #[test]
    fn equal_edges_values() {
        assert_eq!(equal_edges(1), vec![0, 10000]);
        assert_eq!(equal_edges(2), vec![0, 5000, 10000]);
        assert_eq!(equal_edges(3), vec![0, 3333, 6667, 10000]);
        assert_eq!(equal_edges(4), vec![0, 2500, 5000, 7500, 10000]);
    }

    #[test]
    fn presets_give_their_pane_counts_and_cells() {
        for (pr, n) in [
            (Preset::Columns(2), 2),
            (Preset::Columns(3), 3),
            (Preset::Columns(4), 4),
            (Preset::Grid, 4),
            (Preset::Rows(2), 2),
            (Preset::Rows(3), 3),
        ] {
            let mut p = Panes::default();
            assert!(p.apply(pr), "{pr:?}");
            assert_eq!(p.len(), n, "{pr:?}");
            assert_eq!(p.focus(), 0);
            assert!(!p.apply(pr), "{pr:?} again");
        }
        let mut p = Panes::default();
        assert!(!p.apply(Preset::Columns(1)));
        for bad in [Preset::Columns(0), Preset::Columns(5), Preset::Rows(0), Preset::Rows(5)] {
            assert!(!p.apply(bad));
        }
        assert!(p.apply(Preset::Grid));
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1), cell(0, 1, 1, 2), cell(1, 1, 2, 2)]);
        assert!(p.apply(Preset::Rows(3)));
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(0, 1, 1, 2), cell(0, 2, 1, 3)]);
        assert_eq!(p.edges(Axis::Y), &[0, 3333, 6667, 10000]);
        assert!(p.apply(Preset::Columns(1)));
        assert!(!p.is_split());
        assert_eq!(p, Panes::default());
    }

    #[test]
    fn a_preset_merges_dropped_panes_into_its_last_pane() {
        let mut p = filled(Preset::Columns(4));
        assert!(p.set_focus(1));
        assert!(p.apply(Preset::Columns(2)));
        assert_eq!((tabs(&p, 0), tabs(&p, 1)), (vec![1], vec![2, 3, 4]));
        assert_eq!((p.focus(), p.focused_tab()), (1, Some(2)));
        let mut p = filled(Preset::Grid);
        assert!(p.set_focus(1));
        assert!(p.apply(Preset::Columns(1)));
        assert_eq!(tabs(&p, 0), vec![1, 2, 3, 4]);
        assert_eq!((p.focus(), p.focused_tab()), (0, Some(2)));
    }

    #[test]
    fn a_preset_keeps_the_focused_tab_in_front_when_its_pane_is_merged() {
        let mut p = filled(Preset::Columns(4));
        p.add_to(3, 40);
        assert!(p.select(40));
        assert!(p.apply(Preset::Rows(2)));
        assert_eq!(tabs(&p, 1), vec![2, 3, 4, 40]);
        assert_eq!((p.focus(), p.focused_tab()), (1, Some(40)));
        let mut q = filled(Preset::Columns(3));
        assert!(q.set_focus(2));
        let mut emptied = q.clone();
        emptied.remove(3);
        assert!(emptied.apply(Preset::Columns(2)));
        assert_eq!((emptied.focus(), emptied.focused_tab()), (1, Some(2)));
    }

    #[test]
    fn a_preset_adds_empty_panes_and_keeps_indices() {
        let mut p = two(Split::Cols);
        assert!(p.apply(Preset::Grid));
        assert_eq!((tabs(&p, 0), tabs(&p, 1), tabs(&p, 2), tabs(&p, 3)), (vec![1, 2], vec![], vec![], vec![]));
        assert_eq!(p.focus(), 1);
    }

    #[test]
    fn a_preset_on_unequal_sizes_makes_them_equal() {
        let mut p = filled(Preset::Columns(2));
        assert!(p.step(at0(201, 30), 80, true));
        assert_eq!(p.edges(Axis::X), &[0, 5500, 10000]);
        assert!(p.apply(Preset::Columns(2)));
        assert_eq!(p.edges(Axis::X), &[0, 5000, 10000]);
        assert_eq!(tabs(&p, 1), vec![2]);
        assert!(!p.apply(Preset::Columns(2)));
    }

    #[test]
    fn a_preset_ends_maximize_and_a_noop_preset_changes_nothing() {
        let mut p = filled(Preset::Columns(3));
        assert!(p.toggle_max());
        let before = p.clone();
        assert!(!p.apply(Preset::Columns(3)));
        assert_eq!(p, before);
        assert!(p.apply(Preset::Grid));
        assert!(!p.maxed());
    }

    #[test]
    fn three_columns_exact_geometry() {
        let p = filled(Preset::Columns(3));
        let s = p.place(area(250, 12), 80);
        assert!(!s.folded && !s.maxed);
        let rects: Vec<Rect> = s.panes.iter().map(|x| x.rect).collect();
        assert_eq!(
            rects,
            vec![
                Rect { x: 3, y: 2, cols: 82, rows: 12 },
                Rect { x: 86, y: 2, cols: 83, rows: 12 },
                Rect { x: 170, y: 2, cols: 83, rows: 12 },
            ]
        );
        assert_eq!(s.seps(), vec![Sep::Col { x: 85, y: 2, rows: 12 }, Sep::Col { x: 169, y: 2, rows: 12 }]);
        assert_eq!(s.lines[1].edge, Edge { axis: Axis::X, index: 2 });
    }

    #[test]
    fn four_columns_exact_geometry() {
        let p = filled(Preset::Columns(4));
        let s = p.place(area(330, 10), 80);
        let rects: Vec<(u16, u16)> = s.panes.iter().map(|x| (x.rect.x, x.rect.cols)).collect();
        assert_eq!(rects, vec![(3, 81), (85, 82), (168, 82), (251, 82)]);
        let xs: Vec<Sep> = s.seps();
        assert_eq!(
            xs,
            vec![
                Sep::Col { x: 84, y: 2, rows: 10 },
                Sep::Col { x: 167, y: 2, rows: 10 },
                Sep::Col { x: 250, y: 2, rows: 10 },
            ]
        );
        let s = p.place(area(323, 10), 80);
        assert!(!s.folded);
        assert!(s.panes.iter().all(|x| x.rect.cols == 80));
    }

    #[test]
    fn grid_geometry_and_joint() {
        let mut p = filled(Preset::Grid);
        assert!(p.set_focus(3));
        let s = p.place(area(170, 21), 80);
        let rects: Vec<Rect> = s.panes.iter().map(|x| x.rect).collect();
        assert_eq!(
            rects,
            vec![
                Rect { x: 3, y: 2, cols: 84, rows: 10 },
                Rect { x: 88, y: 2, cols: 85, rows: 10 },
                Rect { x: 3, y: 13, cols: 84, rows: 10 },
                Rect { x: 88, y: 13, cols: 85, rows: 10 },
            ]
        );
        assert_eq!(s.seps(), vec![Sep::Col { x: 87, y: 2, rows: 21 }, Sep::Row { x: 3, y: 12, cols: 170 }]);
        assert_eq!(s.edge_at(87, 12), Some(Edge { axis: Axis::X, index: 1 }));
        assert_eq!(s.edge_at(87, 3), Some(Edge { axis: Axis::X, index: 1 }));
        assert_eq!(s.edge_at(10, 12), Some(Edge { axis: Axis::Y, index: 1 }));
        assert_eq!(s.edge_at(10, 3), None);
        assert_eq!(s.edge_at(86, 12), Some(Edge { axis: Axis::Y, index: 1 }));
    }

    #[test]
    fn a_t_joint_belongs_to_its_column_edge() {
        let x1 = Edge { axis: Axis::X, index: 1 };
        let y1 = Edge { axis: Axis::Y, index: 1 };
        for (split, below) in [(1, true), (0, false)] {
            let mut p = Panes::default();
            assert!(p.apply(Preset::Rows(2)));
            p.set_focus(split);
            assert_eq!(p.focus(), split);
            assert!(p.split_focused(Split::Cols));
            let s = p.place(area(170, 21), 80);
            let Some(Sep::Col { x, y, rows }) = line(&p, x1, area(170, 21), 80) else { panic!("no column line") };
            let Some(Sep::Row { y: ry, .. }) = line(&p, y1, area(170, 21), 80) else { panic!("no row line") };
            let joint = if below { y - 1 } else { y + rows };
            assert_eq!(joint, ry, "the column line ends next to the row line");
            assert_eq!(s.edge_at(x, joint), Some(x1), "{}", if below { "┬" } else { "┴" });
            assert_eq!(s.edge_at(x + 1, joint), Some(y1));
            assert_eq!(s.edge_at(x - 1, joint), Some(y1));
            assert_eq!(s.edge_at(x, y), Some(x1));
        }
        let s = tee().place(area(170, 21), 80);
        assert_eq!(s.edge_at(87, 1), None, "the row above the area is not a joint");
        assert_eq!(s.edge_at(87, 23), None, "the row below the area is not a joint");
    }

    #[test]
    fn tee_geometry_and_joint() {
        let p = tee();
        assert_eq!(p.cells(), &[cell(0, 0, 1, 2), cell(1, 0, 2, 1), cell(1, 1, 2, 2)]);
        assert_eq!(p.focus(), 2);
        let s = p.place(area(170, 21), 80);
        assert_eq!(s.panes[0].rect, Rect { x: 3, y: 2, cols: 84, rows: 21 });
        assert_eq!(s.panes[1].rect, Rect { x: 88, y: 2, cols: 85, rows: 10 });
        assert_eq!(s.panes[2].rect, Rect { x: 88, y: 13, cols: 85, rows: 10 });
        assert_eq!(s.seps(), vec![Sep::Col { x: 87, y: 2, rows: 21 }, Sep::Row { x: 88, y: 12, cols: 85 }]);
        assert_eq!(s.edge_at(87, 12), Some(Edge { axis: Axis::X, index: 1 }));
        assert_eq!(s.edge_at(86, 12), None);
        assert_eq!(s.edge_at(88, 12), Some(Edge { axis: Axis::Y, index: 1 }));
    }

    #[test]
    fn every_layout_tiles_its_area() {
        let mut layouts = vec![Panes::default(), two(Split::Cols), two(Split::Rows), tee()];
        for pr in [Preset::Columns(3), Preset::Columns(4), Preset::Grid, Preset::Rows(2), Preset::Rows(3)] {
            layouts.push(filled(pr));
        }
        let mut t = tee();
        assert!(t.set_focus(0));
        assert!(t.split_focused(Split::Rows));
        layouts.push(t);
        let mut upside = filled(Preset::Grid);
        assert!(upside.close_focused());
        layouts.push(upside);
        let mut odd = filled(Preset::Columns(3));
        assert!(odd.step(at0(300, 20), 80, true));
        layouts.push(odd);
        for p in &layouts {
            for (c, r) in [(330, 30), (323, 9), (251, 21), (170, 12), (161, 7), (200, 3), (400, 50)] {
                check_tiling(p, area(c, r), 80);
                check_tiling(p, area(c, r), 40);
            }
        }
    }

    #[test]
    fn clamp_at_min_cols_and_min_rows() {
        let line = "cols=0,0.95,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0";
        let p = Panes::from_saved(Some(line), &[(1, 0), (2, 1)]);
        let s = p.place(at0(170, 10), 80);
        assert_eq!((s.panes[0].rect.cols, s.panes[1].rect.cols), (89, 80));
        let low = Panes::from_saved(Some("cols=0,0.05,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0"), &[(1, 0), (2, 1)]);
        let s = low.place(at0(170, 10), 80);
        assert_eq!((s.panes[0].rect.cols, s.panes[1].rect.cols), (80, 89));
        let rows = "cols=0,1 rows=0,0.9,1 cells=0,0,1,1;0,1,1,2 focus=0";
        let r = Panes::from_saved(Some(rows), &[(1, 0), (2, 1)]);
        let s = r.place(at0(100, 20), 80);
        assert_eq!((s.panes[0].rect.rows, s.panes[1].rect.rows), (14, 5));
        let s = r.place(at0(100, 8), 80);
        assert_eq!((s.panes[0].rect.rows, s.panes[1].rect.rows), (6, 1));
        let three = filled(Preset::Columns(3));
        let moved = three.with_edge(at0(260, 5), 80, Edge { axis: Axis::X, index: 1 }, 200).expect("moved");
        let s = moved.place(at0(260, 5), 80);
        assert_eq!(s.panes[0].rect.cols, 92);
        assert!(s.panes.iter().all(|x| x.rect.cols >= 80), "{:?}", s.panes);
    }

    #[test]
    fn fold_needs_per_layout() {
        let need = |pr: Preset| filled(pr).need_cols(80);
        assert_eq!(need(Preset::Columns(2)), 161);
        assert_eq!(need(Preset::Columns(3)), 242);
        assert_eq!(need(Preset::Columns(4)), 323);
        assert_eq!(need(Preset::Grid), 161);
        assert_eq!(tee().need_cols(80), 161);
        assert_eq!(need(Preset::Rows(2)), 80);
        assert_eq!(need(Preset::Rows(3)), 80);
        assert_eq!(filled(Preset::Columns(4)).need_cols(40), 163);
    }

    #[test]
    fn fold_boundary_for_n_columns() {
        for (pr, n) in [(Preset::Columns(3), 242), (Preset::Columns(4), 323), (Preset::Grid, 161)] {
            let mut p = filled(pr);
            assert!(p.set_focus(2));
            assert!(p.folds(n - 1, 80), "{pr:?}");
            assert!(!p.folds(n, 80), "{pr:?}");
            let s = p.place(area(n - 1, 20), 80);
            assert!(s.folded && !s.maxed);
            assert!(s.lines.is_empty());
            assert_eq!(s.panes, vec![Placed { pane: 2, rect: area(n - 1, 20) }]);
            let s = p.place(area(n, 20), 80);
            assert!(!s.folded);
            assert_eq!(s.panes.len(), p.len());
        }
        let r = filled(Preset::Rows(3));
        assert!(!r.folds(1, 80));
        assert!(!r.place(area(10, 30), 80).folded);
    }

    #[test]
    fn sidebar_docks_with_the_layouts_need() {
        let need = filled(Preset::Columns(3)).need_cols(80);
        assert!(sidebar_docks(284, 42, need));
        assert!(!sidebar_docks(283, 42, need));
        assert!(sidebar_docks(250, 0, need));
        assert!(!sidebar_docks(250, 42, need));
        assert!(sidebar_docks(5, 42, 0));
    }

    #[test]
    fn a_full_hd_window_of_211_columns_shows_three_columns_with_the_default_minimum() {
        let three = filled(Preset::Columns(3));
        assert_eq!(three.need_cols(MIN_COLS_DEFAULT), 167);
        assert!(!three.folds(211, MIN_COLS_DEFAULT));
        assert!(sidebar_docks(211, 42, three.need_cols(MIN_COLS_DEFAULT)));
        assert!(filled(Preset::Columns(4)).folds(211, MIN_COLS_DEFAULT));
        assert!(three.folds(211, 80), "the old default folded three columns at full HD");
    }

    #[test]
    fn a_split_halves_the_focused_pane_and_inserts_a_midpoint_edge() {
        let mut p = filled(Preset::Columns(3));
        assert!(p.set_focus(1));
        assert!(p.split_focused(Split::Cols));
        assert_eq!(p.edges(Axis::X), &[0, 3333, 5000, 6667, 10000]);
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1), cell(2, 0, 3, 1), cell(3, 0, 4, 1)]);
        assert_eq!((p.focus(), tabs(&p, 2), tabs(&p, 3)), (2, vec![], vec![3]));
        assert!(!p.split_focused(Split::Rows));
    }

    #[test]
    fn splitting_a_tee_reuses_its_edge_into_a_grid() {
        let mut p = tee();
        assert!(p.set_focus(0));
        assert!(p.split_focused(Split::Rows));
        assert_eq!(p.edges(Axis::Y), &[0, 5000, 10000]);
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(0, 1, 1, 2), cell(1, 0, 2, 1), cell(1, 1, 2, 2)]);
        assert_eq!(p.focus(), 1);
        let s = p.place(area(170, 21), 80);
        assert_eq!(s.seps(), vec![Sep::Col { x: 87, y: 2, rows: 21 }, Sep::Row { x: 3, y: 12, cols: 170 }]);
    }

    #[test]
    fn a_split_ends_maximize() {
        let mut p = two(Split::Cols);
        assert!(p.toggle_max());
        assert!(p.split_focused(Split::Rows));
        assert!(!p.maxed());
    }

    #[test]
    fn neighbours_in_the_grid() {
        let p = filled(Preset::Grid);
        assert_eq!(p.neighbour(0, Dir::Right), Some(1));
        assert_eq!(p.neighbour(0, Dir::Down), Some(2));
        assert_eq!(p.neighbour(0, Dir::Left), None);
        assert_eq!(p.neighbour(0, Dir::Up), None);
        assert_eq!(p.neighbour(3, Dir::Left), Some(2));
        assert_eq!(p.neighbour(3, Dir::Up), Some(1));
        assert_eq!(p.neighbour(3, Dir::Right), None);
        assert_eq!(p.neighbour(1, Dir::Down), Some(3));
        assert_eq!(p.neighbour(2, Dir::Up), Some(0));
        assert_eq!(p.neighbour(9, Dir::Up), None);
    }

    #[test]
    fn neighbours_in_a_tee() {
        let p = tee();
        assert_eq!(p.neighbour(0, Dir::Right), Some(1));
        assert_eq!(p.neighbour(1, Dir::Left), Some(0));
        assert_eq!(p.neighbour(2, Dir::Left), Some(0));
        assert_eq!(p.neighbour(1, Dir::Down), Some(2));
        assert_eq!(p.neighbour(2, Dir::Up), Some(1));
        assert_eq!(p.neighbour(0, Dir::Down), None);
        assert_eq!(p.neighbour(2, Dir::Right), None);
        let line = "cols=0,0.5,1 rows=0,0.3,1 cells=0,0,1,2;1,0,2,1;1,1,2,2 focus=0";
        let q = Panes::from_saved(Some(line), &[(1, 0), (2, 1), (3, 2)]);
        assert_eq!(q.neighbour(0, Dir::Right), Some(2));
        let mut f = q.clone();
        assert!(f.focus_dir(Dir::Right));
        assert_eq!(f.focus(), 2);
        assert!(!f.focus_dir(Dir::Right));
    }

    #[test]
    fn neighbour_takes_the_cell_at_the_midpoint() {
        let line = "cols=0,0.5,1 rows=0,0.2,0.4,1 cells=0,0,1,1;0,1,1,2;0,2,1,3;1,0,2,3 focus=3";
        let p = Panes::from_saved(Some(line), &[(1, 0), (2, 1), (3, 2), (4, 3)]);
        assert_eq!(p.neighbour(3, Dir::Left), Some(2));
        let line = "cols=0,0.5,1 rows=0,0.2,0.4,1 cells=0,0,1,1;0,1,1,3;1,0,2,1;1,1,2,3 focus=2";
        let p = Panes::from_saved(Some(line), &[(1, 0), (2, 1), (3, 2), (4, 3)]);
        assert_eq!(p.neighbour(2, Dir::Left), Some(0));
        assert_eq!(p.neighbour(3, Dir::Left), Some(1));
    }

    #[test]
    fn close_the_middle_of_three_columns_into_the_left() {
        let mut p = filled(Preset::Columns(3));
        assert!(p.set_focus(1));
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1)]);
        assert_eq!(p.edges(Axis::X), &[0, 6667, 10000]);
        assert_eq!((tabs(&p, 0), tabs(&p, 1)), (vec![1, 2], vec![3]));
        assert_eq!((p.focus(), p.focused_tab()), (0, Some(1)));
    }

    #[test]
    fn close_the_top_left_of_the_grid_gives_a_tee() {
        let mut p = filled(Preset::Grid);
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 2, 1), cell(0, 1, 1, 2), cell(1, 1, 2, 2)]);
        assert_eq!((tabs(&p, 0), tabs(&p, 1), tabs(&p, 2)), (vec![2, 1], vec![3], vec![4]));
        assert_eq!((p.focus(), p.focused_tab()), (0, Some(2)));
        assert_eq!(p.edges(Axis::X), &[0, 5000, 10000]);
    }

    #[test]
    fn close_a_tees_spanning_cell_grows_both_neighbours() {
        let mut p = tee();
        p.add_to(0, 7);
        p.add_to(1, 8);
        p.add_to(2, 9);
        assert!(p.set_focus(0));
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(0, 1, 1, 2)]);
        assert_eq!(p.edges(Axis::X), &[0, 10000]);
        assert_eq!(p.edges(Axis::Y), &[0, 5000, 10000]);
        assert_eq!((tabs(&p, 0), tabs(&p, 1)), (vec![8, 1, 2, 7], vec![9]));
        assert_eq!((p.focus(), p.focused_tab()), (0, Some(8)));
        assert_eq!(p.layout_line().as_deref(), Some("cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=0"));
    }

    #[test]
    fn close_down_to_one_pane_and_unused_edges_go() {
        let mut p = filled(Preset::Grid);
        assert!(p.set_focus(3));
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1), cell(0, 1, 2, 2)]);
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1)]);
        assert_eq!(p.edges(Axis::Y), &[0, 10000]);
        assert!(p.close_focused());
        assert_eq!(p.cells(), &[cell(0, 0, 1, 1)]);
        assert_eq!(p.edges(Axis::X), &[0, 10000]);
        assert_eq!(tabs(&p, 0), vec![2, 1, 3, 4]);
        assert!(!p.close_focused());
        assert_eq!(p.layout_line(), None);
    }

    #[test]
    fn step_widens_and_narrows_the_left_pane() {
        let a = at0(201, 30);
        let mut p = filled(Preset::Columns(2));
        assert_eq!(p.focus(), 0);
        assert!(p.step(a, 80, true));
        assert_eq!(p.place(a, 80).panes[0].rect.cols, 110);
        assert_eq!(p.layout_line().as_deref(), Some("cols=0,0.55,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0"));
        assert!(p.step(a, 80, false));
        assert!(p.step(a, 80, false));
        assert_eq!(p.edges(Axis::X), &[0, 4500, 10000]);
        assert!(p.equalize());
        assert_eq!(p.edges(Axis::X), &[0, 5000, 10000]);
        assert!(!p.equalize());
    }

    #[test]
    fn step_on_the_right_pane_moves_its_left_edge() {
        let a = at0(201, 30);
        let mut p = filled(Preset::Columns(2));
        assert!(p.set_focus(1));
        assert!(p.step(a, 80, true));
        assert_eq!(p.edges(Axis::X), &[0, 4500, 10000]);
        assert_eq!(p.place(a, 80).panes[1].rect.cols, 110);
        let mut q = filled(Preset::Columns(3));
        assert!(q.set_focus(1));
        assert!(q.step(at0(300, 10), 80, true));
        assert_eq!(q.edges(Axis::X), &[0, 3333, 7167, 10000]);
        assert!(q.set_focus(2));
        assert!(q.step(at0(400, 10), 80, false));
        assert_eq!(q.edges(Axis::X), &[0, 3333, 7667, 10000]);
    }

    #[test]
    fn step_clamps_and_stops_at_the_limit() {
        let a = at0(191, 30);
        let mut p = filled(Preset::Columns(2));
        assert_eq!(p.focus(), 0);
        assert!(p.step(a, 80, true));
        assert_eq!(p.place(a, 80).panes[0].rect.cols, 104);
        assert!(p.step(a, 80, true));
        assert_eq!(p.place(a, 80).panes[0].rect.cols, 110);
        assert_eq!(p.place(a, 80).panes[1].rect.cols, 80);
        let before = p.clone();
        assert!(!p.step(a, 80, true));
        assert_eq!(p, before);
        let mut q = filled(Preset::Columns(2));
        assert!(!q.step(at0(161, 30), 80, true));
        assert!(!q.step(at0(161, 30), 80, false));
        assert!(!q.step(at0(160, 30), 80, true));
    }

    #[test]
    fn step_follows_a_stale_edge_from_its_clamped_place() {
        let line = "cols=0,0.95,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0";
        let mut p = Panes::from_saved(Some(line), &[(1, 0), (2, 1)]);
        let a = at0(201, 10);
        assert_eq!(p.place(a, 80).panes[0].rect.cols, 120);
        assert!(!p.step(a, 80, true));
        assert!(p.step(a, 80, false));
        assert_eq!(p.place(a, 80).panes[0].rect.cols, 110);
    }

    #[test]
    fn step_along_rows_and_in_the_grid() {
        let a = at0(100, 21);
        let mut p = filled(Preset::Rows(2));
        assert_eq!(p.focus(), 0);
        assert!(p.step(a, 80, true));
        assert_eq!(p.place(a, 80).panes[0].rect.rows, 11);
        assert_eq!(p.edges(Axis::Y), &[0, 5500, 10000]);
        let mut g = filled(Preset::Grid);
        let ga = at0(201, 21);
        assert!(g.step(ga, 80, true));
        let s = g.place(ga, 80);
        assert_eq!((s.panes[0].rect.cols, s.panes[2].rect.cols), (110, 110));
        assert_eq!(g.edges(Axis::Y), &[0, 5000, 10000]);
        let mut r = filled(Preset::Rows(3));
        assert!(r.set_focus(2));
        assert!(r.step(at0(100, 40), 80, true));
        assert_eq!(r.edges(Axis::Y), &[0, 3333, 6167, 10000]);
    }

    #[test]
    fn step_does_nothing_with_one_pane_maximized_or_folded() {
        let mut one = Panes::default();
        one.add(1);
        assert!(!one.step(at0(300, 30), 80, true));
        let mut p = filled(Preset::Columns(2));
        assert!(p.toggle_max());
        assert!(!p.step(at0(300, 30), 80, true));
        assert!(!p.equalize());
        assert!(p.toggle_max());
        assert!(!p.step(at0(150, 30), 80, true));
        assert!(p.step(at0(300, 30), 80, true));
    }

    #[test]
    fn with_edge_round_trips_every_position() {
        let cases = [
            (filled(Preset::Columns(2)), Rect { x: 3, y: 1, cols: 201, rows: 20 }, Edge { axis: Axis::X, index: 1 }),
            (filled(Preset::Columns(3)), Rect { x: 0, y: 1, cols: 260, rows: 20 }, Edge { axis: Axis::X, index: 2 }),
            (filled(Preset::Columns(4)), Rect { x: 5, y: 0, cols: 400, rows: 9 }, Edge { axis: Axis::X, index: 2 }),
            (filled(Preset::Rows(2)), Rect { x: 0, y: 2, cols: 90, rows: 31 }, Edge { axis: Axis::Y, index: 1 }),
            (filled(Preset::Grid), Rect { x: 0, y: 1, cols: 170, rows: 21 }, Edge { axis: Axis::Y, index: 1 }),
            (tee(), Rect { x: 0, y: 1, cols: 170, rows: 21 }, Edge { axis: Axis::X, index: 1 }),
        ];
        for (p, a, e) in cases {
            let pos = |s: Sep| match s {
                Sep::Col { x, .. } => x,
                Sep::Row { y, .. } => y,
            };
            let Some(now) = line(&p, e, a, 80).map(pos) else { panic!("no line {e:?}") };
            let (min, len) = match e.axis {
                Axis::X => (80, a.cols),
                Axis::Y => (MIN_ROWS, a.rows),
            };
            let t = p.track(a, 80, e.axis);
            let lo = t.origin + t.b[e.index - 1] + min + e.index as u16 - 1;
            let hi = t.origin + t.b[e.index + 1] - min + e.index as u16 - 1;
            for at in 0..len + 10 {
                let want = at.clamp(lo, hi);
                match p.with_edge(a, 80, e, at) {
                    None => assert_eq!(want, now, "{e:?} at {at}"),
                    Some(q) => {
                        assert_ne!(want, now, "{e:?} at {at}");
                        assert_eq!(line(&q, e, a, 80).map(pos), Some(want), "{e:?} at {at}");
                        check_tiling(&q, a, 80);
                    }
                }
            }
        }
    }

    #[test]
    fn with_edge_refusals() {
        let a = at0(201, 20);
        let mut p = filled(Preset::Columns(2));
        assert_eq!(p.with_edge(a, 80, Edge { axis: Axis::X, index: 0 }, 50), None);
        assert_eq!(p.with_edge(a, 80, Edge { axis: Axis::X, index: 2 }, 50), None);
        assert_eq!(p.with_edge(a, 80, Edge { axis: Axis::Y, index: 1 }, 5), None);
        assert_eq!(p.with_edge(at0(150, 20), 80, Edge { axis: Axis::X, index: 1 }, 50), None);
        assert!(p.with_edge(a, 80, Edge { axis: Axis::X, index: 1 }, 90).is_some());
        assert!(p.toggle_max());
        assert_eq!(p.with_edge(a, 80, Edge { axis: Axis::X, index: 1 }, 90), None);
        assert_eq!(Panes::default().with_edge(a, 80, Edge { axis: Axis::X, index: 1 }, 90), None);
    }

    #[test]
    fn toggle_max_and_place_while_maxed() {
        let mut one = Panes::default();
        assert!(!one.toggle_max());
        assert!(!one.maxed());
        let mut p = filled(Preset::Columns(4));
        assert!(p.set_focus(1));
        assert!(p.toggle_max());
        assert!(p.maxed());
        let s = p.place(area(330, 12), 80);
        assert_eq!(
            s,
            Shown { panes: vec![Placed { pane: 1, rect: area(330, 12) }], lines: vec![], folded: false, maxed: true }
        );
        let s = p.place(area(200, 12), 80);
        assert!(s.folded && s.maxed);
        assert!(p.focus_dir(Dir::Right));
        assert!(p.maxed());
        assert_eq!(p.place(area(330, 12), 80).panes[0].pane, 2);
        assert_eq!(p.move_active(Dir::Left), Some(3));
        assert!(p.maxed());
        assert_eq!(p.focus(), 1);
        assert!(p.toggle_max());
        assert!(!p.maxed());
        assert_eq!(p.place(area(330, 12), 80).panes.len(), 4);
        assert!(p.toggle_max());
        assert!(p.close_focused());
        assert!(!p.maxed());
        assert_eq!(p.layout_line().map(|l| l.contains("max")), Some(false));
    }

    #[test]
    fn move_to_a_pane_by_number() {
        let mut p = filled(Preset::Columns(3));
        assert!(p.move_to(1, 2));
        assert_eq!((tabs(&p, 0), tabs(&p, 2)), (vec![], vec![3, 1]));
        assert_eq!((p.focus(), p.focused_tab()), (2, Some(1)));
        assert!(!p.move_to(1, 2));
        assert!(!p.move_to(1, 3));
        assert!(!p.move_to(99, 0));
        assert_eq!(p.len(), 3);
    }

    #[test]
    fn drop_targets() {
        let mut p = two(Split::Cols);
        p.add(3);
        assert_eq!((tabs(&p, 0), tabs(&p, 1)), (vec![1, 2], vec![3]));
        assert_eq!(p.drop_target(1, 1, Zone::Row), Some(Zone::Row));
        assert_eq!(p.drop_target(1, 1, Zone::Half(Dir::Left)), Some(Zone::Half(Dir::Left)));
        assert_eq!(p.drop_target(1, 0, Zone::Row), None);
        assert_eq!(p.drop_target(1, 0, Zone::Half(Dir::Down)), Some(Zone::Half(Dir::Down)));
        assert_eq!(p.drop_target(3, 1, Zone::Half(Dir::Left)), None);
        assert_eq!(p.drop_target(3, 1, Zone::Row), None);
        assert_eq!(p.drop_target(3, 2, Zone::Row), None);
        assert_eq!(p.drop_target(99, 0, Zone::Row), None);
        let mut four = filled(Preset::Grid);
        four.add_to(0, 10);
        assert_eq!(four.drop_target(1, 3, Zone::Half(Dir::Up)), Some(Zone::Row));
        assert_eq!(four.drop_target(1, 0, Zone::Half(Dir::Up)), None);
        assert!(four.drop_tab(1, 3, Zone::Half(Dir::Up)));
        assert_eq!((four.len(), tabs(&four, 3), four.focus()), (4, vec![4, 1], 3));
    }

    #[test]
    fn drop_on_a_left_or_upper_half_inserts_before() {
        let mut p = two(Split::Cols);
        p.add(3);
        let mut l = p.clone();
        assert!(l.drop_tab(1, 1, Zone::Half(Dir::Left)));
        assert_eq!(l.cells(), &[cell(0, 0, 1, 1), cell(1, 0, 2, 1), cell(2, 0, 3, 1)]);
        assert_eq!(l.edges(Axis::X), &[0, 5000, 7500, 10000]);
        assert_eq!((tabs(&l, 0), tabs(&l, 1), tabs(&l, 2)), (vec![2], vec![1], vec![3]));
        assert_eq!((l.focus(), l.focused_tab()), (1, Some(1)));
        let mut u = p.clone();
        assert!(u.drop_tab(1, 1, Zone::Half(Dir::Up)));
        assert_eq!(u.cells(), &[cell(0, 0, 1, 2), cell(1, 0, 2, 1), cell(1, 1, 2, 2)]);
        assert_eq!((tabs(&u, 1), tabs(&u, 2), u.focus()), (vec![1], vec![3], 1));
        let mut r = p.clone();
        assert!(r.drop_tab(1, 1, Zone::Half(Dir::Right)));
        assert_eq!((tabs(&r, 1), tabs(&r, 2), r.focus()), (vec![3], vec![1], 2));
        let mut d = p.clone();
        assert!(d.drop_tab(2, 0, Zone::Half(Dir::Down)));
        assert_eq!(d.cells(), &[cell(0, 0, 1, 1), cell(0, 1, 1, 2), cell(1, 0, 2, 2)]);
        assert_eq!((tabs(&d, 0), tabs(&d, 1), d.focus()), (vec![1], vec![2], 1));
        let mut m = p.clone();
        assert!(m.drop_tab(1, 1, Zone::Row));
        assert_eq!((tabs(&m, 0), tabs(&m, 1), m.focus()), (vec![2], vec![3, 1], 1));
        let mut none = p.clone();
        assert!(!none.drop_tab(3, 1, Zone::Half(Dir::Left)));
        assert_eq!(none, p);
    }

    #[test]
    fn drop_on_a_half_empties_the_source_and_ends_maximize() {
        let mut p = Panes::default();
        p.add(1);
        assert!(p.split_focused(Split::Cols));
        p.add(2);
        assert!(p.toggle_max());
        assert!(p.drop_tab(2, 0, Zone::Half(Dir::Right)));
        assert!(!p.maxed());
        assert_eq!((tabs(&p, 0), tabs(&p, 1), tabs(&p, 2)), (vec![1], vec![2], vec![]));
    }

    #[test]
    fn zone_triangles() {
        let r = Rect { x: 10, y: 5, cols: 40, rows: 20 };
        assert_eq!(zone_in(r, 10, 5), Zone::Row);
        assert_eq!(zone_in(r, 49, 5), Zone::Row);
        assert_eq!(zone_in(r, 10, 15), Zone::Half(Dir::Left));
        assert_eq!(zone_in(r, 49, 15), Zone::Half(Dir::Right));
        assert_eq!(zone_in(r, 30, 6), Zone::Half(Dir::Up));
        assert_eq!(zone_in(r, 30, 24), Zone::Half(Dir::Down));
        assert_eq!(zone_in(r, 12, 7), Zone::Half(Dir::Left));
        assert_eq!(zone_in(r, 14, 6), Zone::Half(Dir::Up));
        assert_eq!(zone_in(r, 47, 23), Zone::Half(Dir::Right));
        assert_eq!(zone_in(r, 44, 24), Zone::Half(Dir::Down));
    }

    #[test]
    fn zone_rects() {
        let r = Rect { x: 10, y: 5, cols: 41, rows: 20 };
        assert_eq!(zone_rect(r, Zone::Row), r);
        assert_eq!(zone_rect(r, Zone::Half(Dir::Left)), Rect { x: 10, y: 5, cols: 20, rows: 20 });
        assert_eq!(zone_rect(r, Zone::Half(Dir::Right)), Rect { x: 31, y: 5, cols: 20, rows: 20 });
        assert_eq!(zone_rect(r, Zone::Half(Dir::Up)), Rect { x: 10, y: 5, cols: 41, rows: 10 });
        assert_eq!(zone_rect(r, Zone::Half(Dir::Down)), Rect { x: 10, y: 15, cols: 41, rows: 10 });
        let tiny = Rect { x: 0, y: 0, cols: 1, rows: 1 };
        assert_eq!(zone_rect(tiny, Zone::Half(Dir::Right)), tiny);
    }

    #[test]
    fn fractions_format_and_parse() {
        for (v, s) in
            [(0, "0"), (10000, "1"), (5000, "0.5"), (3333, "0.3333"), (5500, "0.55"), (5, "0.0005"), (10, "0.001")]
        {
            assert_eq!(frac(v), s);
            assert_eq!(parse_frac(s), Some(v));
        }
        assert_eq!(parse_frac("0.55555"), Some(5556));
        assert_eq!(parse_frac("0.33334"), Some(3333));
        assert_eq!(parse_frac("1.0"), Some(10000));
        for bad in ["", ".5", "0.", "2", "1.5", "0.5x", "-0.5", "0,5"] {
            assert_eq!(parse_frac(bad), None, "{bad}");
        }
    }

    #[test]
    fn layout_lines_for_n_cells() {
        let c3 = filled(Preset::Columns(3));
        assert_eq!(
            c3.layout_line().as_deref(),
            Some("cols=0,0.3333,0.6667,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=0")
        );
        assert_eq!(
            c3.layout_line_with(&[0, 1, 2, 2]).as_deref(),
            Some("cols=0,0.3333,0.6667,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=0 panes=0,1,2,2")
        );
        let mut g = filled(Preset::Grid);
        assert!(g.set_focus(3));
        assert_eq!(
            g.layout_line_with(&[0, 1, 2, 3]).as_deref(),
            Some("cols=0,0.5,1 rows=0,0.5,1 cells=0,0,1,1;1,0,2,1;0,1,1,2;1,1,2,2 focus=3 panes=0,1,2,3")
        );
        let t2 = two(Split::Cols);
        assert_eq!(t2.layout_line_with(&[0, 0, 1]), t2.layout_line());
        assert_eq!(Panes::default().layout_line_with(&[0]), None);
    }

    #[test]
    fn mv1_files_load_as_in_mv1() {
        let cols = "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0";
        let rows = "cols=0,1 rows=0,0.5,1 cells=0,0,1,1;0,1,1,2 focus=1";
        let column = [0, 0, 1];
        for (line, cells, focus) in
            [(cols, [cell(0, 0, 1, 1), cell(1, 0, 2, 1)], 0), (rows, [cell(0, 0, 1, 1), cell(0, 1, 1, 2)], 1)]
        {
            let panes = row_panes(Some(line), &column);
            assert_eq!(panes, column.to_vec());
            let t: Vec<(TabId, u8)> = panes.iter().enumerate().map(|(i, p)| (i as TabId + 1, *p)).collect();
            let q = Panes::from_saved(Some(line), &t);
            assert_eq!(q.cells(), &cells);
            assert_eq!(q.focus(), focus);
            assert_eq!((tabs(&q, 0), tabs(&q, 1)), (vec![1, 2], vec![3]));
            assert_eq!(q.layout_line().as_deref(), Some(line));
            assert_eq!(q.layout_line_with(&panes).as_deref(), Some(line));
            assert_eq!(q.place(area(161, 10), 80).panes.len(), 2);
        }
    }

    #[test]
    fn mv2_files_round_trip() {
        let mut t = tee();
        t.add_to(1, 8);
        t.add_to(2, 9);
        let mut layouts = vec![filled(Preset::Columns(3)), filled(Preset::Grid), t, filled(Preset::Rows(3))];
        let mut odd = filled(Preset::Columns(2));
        assert!(odd.step(at0(201, 10), 80, true));
        layouts.push(odd);
        for mut p in layouts {
            p.add_to(1, 50);
            assert!(p.select(50));
            let saved: Vec<(TabId, u8)> =
                p.panes().iter().enumerate().flat_map(|(i, x)| x.tabs.iter().map(move |t| (*t, i as u8))).collect();
            let rows: Vec<u8> = saved.iter().map(|x| x.1).collect();
            let line = p.layout_line_with(&rows);
            let column = vec![0u8; saved.len()];
            let back = row_panes(line.as_deref(), &column);
            let want = if p.len() > 2 { rows.clone() } else { column.clone() };
            assert_eq!(back, want);
            let ids: Vec<(TabId, u8)> = saved.iter().map(|x| (x.0, x.1)).collect();
            let q = Panes::from_saved(line.as_deref(), &ids);
            assert_eq!(q.cells(), p.cells());
            assert_eq!(q.edges(Axis::X), p.edges(Axis::X));
            assert_eq!(q.edges(Axis::Y), p.edges(Axis::Y));
            assert_eq!(q.focus(), p.focus());
            assert_eq!(
                q.panes().iter().map(|x| x.tabs.clone()).collect::<Vec<_>>(),
                p.panes().iter().map(|x| x.tabs.clone()).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn row_panes_falls_back_to_the_column() {
        let line = "cols=0,0.3333,0.6667,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=2";
        let column = [0, 1, 0];
        assert_eq!(row_panes(Some(&format!("{line} panes=0,1,2")), &column), vec![0, 1, 2]);
        assert_eq!(row_panes(Some(&format!("{line} panes=0,1")), &column), vec![0, 1, 0]);
        assert_eq!(row_panes(Some(&format!("{line} panes=0,1,2,2")), &column), vec![0, 1, 0]);
        assert_eq!(row_panes(Some(&format!("{line} panes=0,1,3")), &column), vec![0, 1, 0]);
        assert_eq!(row_panes(Some(&format!("{line} panes=0,x,2")), &column), vec![0, 1, 0]);
        assert_eq!(row_panes(Some(&format!("{line} panes=")), &[]), Vec::<u8>::new());
        assert_eq!(row_panes(Some("garbage panes=0,1,2"), &column), vec![0, 1, 0]);
        assert_eq!(row_panes(None, &column), vec![0, 1, 0]);
        let wrong = row_panes(Some(&format!("{line} panes=0,1")), &column);
        let t: Vec<(TabId, u8)> = wrong.iter().enumerate().map(|(i, p)| (i as TabId, *p)).collect();
        assert!(!Panes::from_saved(Some(line), &t).is_split());
        let right = row_panes(Some(&format!("{line} panes=2,1,0")), &column);
        let t: Vec<(TabId, u8)> = right.iter().enumerate().map(|(i, p)| (i as TabId, *p)).collect();
        let q = Panes::from_saved(Some(line), &t);
        assert_eq!((q.len(), q.focus(), tabs(&q, 0), tabs(&q, 2)), (3, 2, vec![2], vec![0]));
    }

    #[test]
    fn from_saved_rejects_bad_layouts() {
        let t = [(1, 0), (2, 1), (3, 2), (4, 3)];
        for line in [
            "cols=0,0.5 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0",
            "cols=0.1,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0",
            "cols=0,0.6,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=0",
            "cols=0,0.5,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1 focus=0",
            "cols=0,0.5,1.5 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0",
            "cols=0,a,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0",
            "cols=0,0.2,0.4,0.6,0.8,1 rows=0,1 cells=0,0,1,1;1,0,2,1;2,0,3,1;3,0,5,1 focus=0",
            "cols=0,0.5,1 rows=0,1 cells=0,0,2,1;1,0,2,1 focus=0",
            "cols=0,0.5,1 rows=0,0.5,1 cells=0,0,1,2;1,0,2,1 focus=0",
            "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,3,1 focus=0",
            "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,1,1;1,0,2,1 focus=0",
            "cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2 focus=0",
            "cols=0,0.5,1 rows=0,0.5,1 cells=0,0,1,1;1,0,2,1;0,1,1,2;1,1,2,2 focus=4",
            "cols=0,0.25,0.5,0.75,1 rows=0,0.5,1 cells=0,0,1,2;1,0,2,2;2,0,3,2;3,0,4,1;3,1,4,2 focus=0",
            "rows=0,1 cells=0,0,1,1;1,0,2,1 focus=0",
            "cols=0,0.5,1 cells=0,0,1,1;1,0,2,1 focus=0",
        ] {
            let q = Panes::from_saved(Some(line), &t);
            assert!(!q.is_split(), "{line}");
            assert_eq!(tabs(&q, 0), vec![1, 2, 3, 4], "{line}");
            assert_eq!(row_panes(Some(line), &[0, 1, 0, 1]), vec![0, 1, 0, 1], "{line}");
        }
    }

    #[test]
    fn from_saved_reads_rounding_unknown_keys_and_drops_unused_edges() {
        let t = [(1, 0), (2, 1)];
        let q = Panes::from_saved(Some("cols=0,0.55555,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1 max=1 x=y"), &t);
        assert_eq!(q.edges(Axis::X), &[0, 5556, 10000]);
        assert_eq!(q.focus(), 1);
        assert!(!q.maxed());
        let q = Panes::from_saved(Some("cols=0,0.5,1 rows=0,0.5,1 cells=0,0,1,2;1,0,2,2 focus=1"), &t);
        assert_eq!(q.layout_line().as_deref(), Some("cols=0,0.5,1 rows=0,1 cells=0,0,1,1;1,0,2,1 focus=1"));
        let q = Panes::from_saved(Some("cols=0,0.5,1 rows=0,1 cells=0,0,2,1 focus=0"), &t);
        assert_eq!(q, Panes::from_saved(None, &t));
    }
}

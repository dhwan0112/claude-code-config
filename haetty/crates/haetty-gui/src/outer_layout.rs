use crate::app::DOCK_MIN_PROGRAM;
use crate::panelview::{MAX_ROWS, MIN_ROWS, TOP_MIN_ROWS};
#[cfg(test)]
use crate::panes::Split;

pub const CHAT_MIN_COLS: u16 = DOCK_MIN_PROGRAM;
pub const STRIP_NARROW: u16 = 12;
pub const STRIP_WIDE: u16 = 40;
pub const STRIP_MIN: u16 = 8;
pub const STRIP_MAX: u16 = 60;
pub const STRIP_SUBJECTS_FROM: u16 = 20;
pub const STRIP_NARROW_MAX: u16 = STRIP_SUBJECTS_FROM - 1;
pub const PANEL_MIN_ROWS: u16 = MIN_ROWS;
pub const PANEL_MAX_ROWS: u16 = MAX_ROWS;
pub const SIDE_TOP_MIN_ROWS: u16 = TOP_MIN_ROWS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripIn {
    pub enabled: bool,
    pub width: u16,
    pub narrow: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripWidths {
    pub narrow: u16,
    pub wide: u16,
    pub wide_on: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StripHidden {
    Off,
    SidebarUndocked,
    Dock,
    Narrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StripArgs {
    pub cols: u16,
    pub side: u16,
    pub by_width: bool,
    pub dock_cols: u16,
    pub dock_holds: bool,
    pub strip: StripIn,
    pub need: u16,
}

impl Default for StripIn {
    fn default() -> Self {
        StripWidths::default().input(false)
    }
}

impl Default for StripWidths {
    fn default() -> Self {
        StripWidths { narrow: STRIP_NARROW, wide: STRIP_WIDE, wide_on: false }
    }
}

impl StripWidths {
    pub fn input(&self, enabled: bool) -> StripIn {
        let narrow = strip_narrow_width(self.narrow);
        let width = if self.wide_on { strip_wide_width(self.wide) } else { narrow };
        StripIn { enabled, width, narrow }
    }

    pub fn select_narrow(&mut self) {
        self.wide_on = false;
    }

    pub fn select_wide(&mut self) {
        self.wide_on = true;
    }

    pub fn drag_to(&mut self, width: u16) {
        if width < STRIP_SUBJECTS_FROM {
            self.narrow = strip_narrow_width(width);
            self.wide_on = false;
        } else {
            self.wide = strip_wide_width(width);
            self.wide_on = true;
        }
    }
}

pub fn strip_width(width: u16) -> u16 {
    width.clamp(STRIP_MIN, STRIP_MAX)
}

pub fn strip_narrow_width(width: u16) -> u16 {
    width.clamp(STRIP_MIN, STRIP_NARROW_MAX)
}

pub fn strip_wide_width(width: u16) -> u16 {
    width.clamp(STRIP_SUBJECTS_FROM, STRIP_MAX)
}

#[cfg(test)]
pub fn pane_need(split: Option<Split>, pane_min: u16) -> u16 {
    match split {
        None => 0,
        Some(Split::Cols) => pane_min.saturating_mul(2).saturating_add(1),
        Some(Split::Rows) => pane_min,
    }
}

#[cfg(test)]
pub fn strip_need(split: Option<Split>, pane_min: u16) -> u16 {
    let each = pane_min.max(CHAT_MIN_COLS);
    match split {
        None => CHAT_MIN_COLS,
        Some(_) => pane_need(split, each),
    }
}

pub fn strip_place(a: &StripArgs) -> Result<(u16, bool), StripHidden> {
    let fits = |g: u16, d: u16| a.cols.saturating_sub(a.side).saturating_sub(d).saturating_sub(g) >= a.need;
    let wanted = strip_width(a.strip.width);
    let fallback = (wanted >= STRIP_SUBJECTS_FROM).then_some(strip_narrow_width(a.strip.narrow));
    let least = fallback.unwrap_or(wanted);
    let docked = a.dock_cols > 0;
    if !a.strip.enabled {
        Err(StripHidden::Off)
    } else if a.by_width {
        Err(StripHidden::SidebarUndocked)
    } else if a.dock_holds && !docked {
        Err(if fits(least, 0) { StripHidden::Dock } else { StripHidden::Narrow })
    } else if fits(wanted, a.dock_cols) {
        Ok((wanted, false))
    } else if let Some(f) = fallback.filter(|&f| fits(f, a.dock_cols)) {
        Ok((f, true))
    } else if a.dock_holds && fits(least, 0) {
        Err(StripHidden::Dock)
    } else {
        Err(StripHidden::Narrow)
    }
}

pub fn panel_rows(sidebar_rows: u16, asked: u16, folded: bool) -> u16 {
    if sidebar_rows <= SIDE_TOP_MIN_ROWS {
        return 0;
    }
    let room = sidebar_rows - SIDE_TOP_MIN_ROWS;
    if folded || room < PANEL_MIN_ROWS {
        return 1;
    }
    asked.clamp(PANEL_MIN_ROWS, PANEL_MAX_ROWS).min(room)
}

#[cfg(test)]
pub use model::*;

#[cfg(test)]
mod model {
    use super::*;
    use crate::app::dock_width;
    use crate::panelview::DEFAULT_ROWS;
    use crate::sidebar::docked_cols;

    pub const PANEL_ROWS: u16 = DEFAULT_ROWS;
    pub const SIDEBAR_MIN_COLS: u16 = 121;
    pub const SIDEBAR_WIDTH: u16 = 42;
    pub const SIDEBAR_WIDTH_MIN: u16 = 24;
    pub const SIDEBAR_WIDTH_MAX: u16 = 80;
    pub const OVERLAY_KEEP_COLS: u16 = 10;
    pub const PANE_MIN_COLS: u16 = 80;
    pub const PANE_MIN_COLS_LOW: u16 = 40;
    pub const PANE_MIN_COLS_HIGH: u16 = 400;
    pub const DIFF_SPLIT_COLS_LOW: u16 = 40;
    pub const DIFF_SPLIT_COLS_HIGH: u16 = 400;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
    pub struct Rect {
        pub x: u16,
        pub y: u16,
        pub cols: u16,
        pub rows: u16,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct SidebarIn {
        pub auto: bool,
        pub min_cols: u16,
        pub width: u16,
        pub shown: bool,
        pub overlay: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PanelIn {
        pub enabled: bool,
        pub folded: bool,
        pub rows: u16,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PanesIn {
        pub two: bool,
        pub split: Split,
        pub focus: usize,
        pub min_cols: u16,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Input {
        pub cols: u16,
        pub rows: u16,
        pub tabs: usize,
        pub titlebar: bool,
        pub claude_tab: bool,
        pub sidebar: SidebarIn,
        pub strip: StripIn,
        pub panel: PanelIn,
        pub panes: PanesIn,
        pub diff_dock: Option<u16>,
    }

    impl Default for SidebarIn {
        fn default() -> Self {
            SidebarIn { auto: true, min_cols: SIDEBAR_MIN_COLS, width: SIDEBAR_WIDTH, shown: true, overlay: false }
        }
    }

    impl Default for PanelIn {
        fn default() -> Self {
            PanelIn { enabled: false, folded: false, rows: PANEL_ROWS }
        }
    }

    impl Default for PanesIn {
        fn default() -> Self {
            PanesIn { two: false, split: Split::Cols, focus: 0, min_cols: PANE_MIN_COLS }
        }
    }

    impl PanesIn {
        pub fn split(&self) -> Option<Split> {
            self.two.then_some(self.split)
        }

        pub fn min_cols(&self) -> u16 {
            self.min_cols.clamp(PANE_MIN_COLS_LOW, PANE_MIN_COLS_HIGH)
        }
    }

    impl Input {
        pub fn window(cols: u16, rows: u16) -> Input {
            Input {
                cols,
                rows,
                tabs: 1,
                titlebar: false,
                claude_tab: false,
                sidebar: SidebarIn::default(),
                strip: StripIn::default(),
                panel: PanelIn::default(),
                panes: PanesIn::default(),
                diff_dock: None,
            }
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Strip {
        pub graph: Rect,
        pub line: Rect,
        pub width: u16,
        pub subjects: bool,
        pub narrowed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum StripPlace {
        Shown(Strip),
        Hidden(StripHidden),
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct PaneRect {
        pub pane: usize,
        pub rect: Rect,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum DockPlace {
        Closed,
        Docked(Rect),
        Overlay,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Panel {
        pub title: Rect,
        pub body: Option<Rect>,
        pub folded: bool,
        pub squeezed: bool,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Side {
        pub rect: Rect,
        pub line: Rect,
        pub top: Rect,
        pub panel: Option<Panel>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SidePlace {
        Docked(Side),
        Over(Rect),
        Narrow,
        Off,
    }

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Regions {
        pub tab_bar: Option<Rect>,
        pub strip: StripPlace,
        pub terminal: Rect,
        pub panes: Vec<PaneRect>,
        pub pane_sep: Option<Rect>,
        pub panes_folded: bool,
        pub sides_follow: usize,
        pub dock: DockPlace,
        pub status: Option<Rect>,
        pub sidebar: SidePlace,
    }

    pub fn need_cols(columns: bool, pane_min: u16) -> u16 {
        strip_need(columns.then_some(Split::Cols), pane_min.clamp(PANE_MIN_COLS_LOW, PANE_MIN_COLS_HIGH))
    }

    pub fn plan(i: &Input) -> Regions {
        let cols = i.cols;
        let split = i.panes.split();
        let two = split.is_some();
        let pane_min = i.panes.min_cols();
        let focus = if two { i.panes.focus.min(1) } else { 0 };
        let panes_need = pane_need(split, pane_min);
        let need = strip_need(split, pane_min);
        let top = u16::from(i.titlebar || (!two && i.tabs >= 2)).min(i.rows);
        let body_rows = i.rows.saturating_sub(top);

        let width = i.sidebar.width.clamp(SIDEBAR_WIDTH_MIN, SIDEBAR_WIDTH_MAX);
        let mut side = docked_cols(cols, i.sidebar.min_cols, width, i.sidebar.auto && i.sidebar.shown);
        if two && cols.saturating_sub(side) < panes_need {
            side = 0;
        }
        let by_width = i.sidebar.auto && i.sidebar.shown && side == 0;
        let status_rows = u16::from(!two && i.claude_tab && side == 0).min(body_rows);
        let term_rows = body_rows.saturating_sub(status_rows);

        let (dock, dock_cols) = match i.diff_dock {
            None => (DockPlace::Closed, 0),
            Some(_) if two => (DockPlace::Overlay, 0),
            Some(split) => match dock_width(cols, side, split.clamp(DIFF_SPLIT_COLS_LOW, DIFF_SPLIT_COLS_HIGH)) {
                Some(d) => (DockPlace::Docked(Rect { x: cols - side - d, y: top, cols: d, rows: term_rows }), d),
                None => (DockPlace::Overlay, 0),
            },
        };
        let dock_holds = !two && i.diff_dock.is_some();

        let strip_cols = strip_place(&StripArgs { cols, side, by_width, dock_cols, dock_holds, strip: i.strip, need });
        let (strip, g) = match strip_cols {
            Ok((w, narrowed)) => (
                StripPlace::Shown(Strip {
                    graph: Rect { x: 0, y: top, cols: w - 1, rows: body_rows },
                    line: Rect { x: w - 1, y: top, cols: 1, rows: body_rows },
                    width: w,
                    subjects: w >= STRIP_SUBJECTS_FROM,
                    narrowed,
                }),
                w,
            ),
            Err(why) => (StripPlace::Hidden(why), 0),
        };

        let terminal = Rect { x: g, y: top, cols: cols - g - dock_cols - side, rows: term_rows };
        let status = (status_rows > 0).then_some(Rect { x: g, y: top + term_rows, cols: cols - g, rows: 1 });

        let (panes, pane_sep, panes_folded) = place_panes(terminal, split, focus, panes_need);

        let over = if side == 0 && i.sidebar.overlay { width.min(cols.saturating_sub(OVERLAY_KEEP_COLS)) } else { 0 };
        let sidebar = if side > 0 {
            SidePlace::Docked(place_side(Rect { x: cols - side, y: top, cols: side, rows: body_rows }, i.panel))
        } else if over > 0 {
            SidePlace::Over(Rect { x: cols - over, y: top, cols: over, rows: term_rows })
        } else if by_width {
            SidePlace::Narrow
        } else {
            SidePlace::Off
        };

        Regions {
            tab_bar: (top > 0).then_some(Rect { x: 0, y: 0, cols, rows: 1 }),
            strip,
            terminal,
            panes,
            pane_sep,
            panes_folded,
            sides_follow: focus,
            dock,
            status,
            sidebar,
        }
    }

    fn place_panes(t: Rect, split: Option<Split>, focus: usize, need: u16) -> (Vec<PaneRect>, Option<Rect>, bool) {
        match split {
            None => (vec![PaneRect { pane: 0, rect: t }], None, false),
            Some(Split::Cols) if t.cols < need => (vec![PaneRect { pane: focus, rect: t }], None, true),
            Some(Split::Cols) => {
                let left = (t.cols - 1) / 2;
                let right = t.cols - 1 - left;
                (
                    vec![
                        PaneRect { pane: 0, rect: Rect { cols: left, ..t } },
                        PaneRect { pane: 1, rect: Rect { x: t.x + left + 1, cols: right, ..t } },
                    ],
                    Some(Rect { x: t.x + left, cols: 1, ..t }),
                    false,
                )
            }
            Some(Split::Rows) => {
                let upper = t.rows.saturating_sub(1) / 2;
                let sep = t.rows.min(1);
                let lower = t.rows - upper - sep;
                (
                    vec![
                        PaneRect { pane: 0, rect: Rect { rows: upper, ..t } },
                        PaneRect { pane: 1, rect: Rect { y: t.y + upper + sep, rows: lower, ..t } },
                    ],
                    Some(Rect { y: t.y + upper, rows: sep, ..t }),
                    false,
                )
            }
        }
    }

    fn place_side(r: Rect, p: PanelIn) -> Side {
        let line = Rect { cols: 1, ..r };
        let inner = Rect { x: r.x + 1, cols: r.cols.saturating_sub(1), ..r };
        let rows = if p.enabled { panel_rows(r.rows, p.rows, p.folded) } else { 0 };
        if rows == 0 {
            return Side { rect: r, line, top: inner, panel: None };
        }
        let asked = p.rows.clamp(PANEL_MIN_ROWS, PANEL_MAX_ROWS);
        let top_rows = r.rows - rows;
        let title = Rect { y: r.y + top_rows, rows: 1, ..inner };
        let body = (rows > 1).then_some(Rect { y: title.y + 1, rows: rows - 1, ..inner });
        Side {
            rect: r,
            line,
            top: Rect { rows: top_rows, ..inner },
            panel: Some(Panel { title, body, folded: p.folded, squeezed: !p.folded && rows < asked }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panelview::{self, PersonAction, Registry, TabFold};

    fn on(cols: u16, rows: u16) -> Input {
        let mut i = Input::window(cols, rows);
        i.strip.enabled = true;
        i.panel.enabled = true;
        i
    }

    fn wide_strip(i: &mut Input) {
        let mut w = StripWidths::default();
        w.select_wide();
        i.strip = w.input(true);
    }

    fn docked(r: &Regions) -> Side {
        match r.sidebar {
            SidePlace::Docked(s) => s,
            other => panic!("sidebar not docked: {other:?}"),
        }
    }

    fn shown(r: &Regions) -> Strip {
        match r.strip {
            StripPlace::Shown(s) => s,
            StripPlace::Hidden(why) => panic!("strip hidden: {why:?}"),
        }
    }

    fn hidden(r: &Regions) -> StripHidden {
        match r.strip {
            StripPlace::Hidden(why) => why,
            StripPlace::Shown(s) => panic!("strip shown: {s:?}"),
        }
    }

    fn panel(r: &Regions) -> Panel {
        docked(r).panel.expect("panel")
    }

    fn strip_cols(r: &Regions) -> u16 {
        match r.strip {
            StripPlace::Shown(s) => s.width,
            StripPlace::Hidden(_) => 0,
        }
    }

    #[test]
    fn wide_window_has_every_region() {
        let mut i = on(200, 50);
        wide_strip(&mut i);
        let r = plan(&i);
        assert_eq!(r.tab_bar, None);
        let s = shown(&r);
        assert_eq!((s.width, s.subjects, s.narrowed), (40, true, false));
        assert_eq!(s.graph, Rect { x: 0, y: 0, cols: 39, rows: 50 });
        assert_eq!(s.line, Rect { x: 39, y: 0, cols: 1, rows: 50 });
        assert_eq!(r.terminal, Rect { x: 40, y: 0, cols: 118, rows: 50 });
        assert_eq!(r.panes, vec![PaneRect { pane: 0, rect: r.terminal }]);
        assert_eq!((r.pane_sep, r.panes_folded, r.sides_follow), (None, false, 0));
        assert_eq!((r.dock, r.status), (DockPlace::Closed, None));
        let side = docked(&r);
        assert_eq!(side.rect, Rect { x: 158, y: 0, cols: 42, rows: 50 });
        assert_eq!(side.line, Rect { x: 158, y: 0, cols: 1, rows: 50 });
        let split = 50 - PANEL_ROWS;
        assert_eq!(side.top, Rect { x: 159, y: 0, cols: 41, rows: split });
        let p = panel(&r);
        assert_eq!(p.title, Rect { x: 159, y: split, cols: 41, rows: 1 });
        assert_eq!(p.body, Some(Rect { x: 159, y: split + 1, cols: 41, rows: PANEL_ROWS - 1 }));
        assert!(!p.folded && !p.squeezed);
    }

    #[test]
    fn at_121_columns_the_sidebar_docks_and_the_strip_cannot() {
        let mut i = on(121, 40);
        i.claude_tab = true;
        let r = plan(&i);
        assert_eq!(docked(&r).rect.cols, 42);
        assert_eq!(r.terminal.cols, 79);
        assert_eq!(hidden(&r), StripHidden::Narrow);
        assert_eq!(r.status, None);
        assert_eq!(r.terminal.rows, 40);
    }

    #[test]
    fn at_120_columns_the_sidebar_undocks_and_takes_the_strip_with_it() {
        let mut i = on(120, 40);
        i.claude_tab = true;
        let r = plan(&i);
        assert_eq!(r.sidebar, SidePlace::Narrow);
        assert_eq!(hidden(&r), StripHidden::SidebarUndocked);
        assert_eq!(r.terminal, Rect { x: 0, y: 0, cols: 120, rows: 39 });
        assert_eq!(r.status, Some(Rect { x: 0, y: 39, cols: 120, rows: 1 }));
        i.sidebar.overlay = true;
        assert_eq!(plan(&i).sidebar, SidePlace::Over(Rect { x: 78, y: 0, cols: 42, rows: 39 }));
    }

    #[test]
    fn narrow_window_without_the_sidebar() {
        let mut i = on(90, 30);
        i.sidebar.shown = false;
        let r = plan(&i);
        assert_eq!(r.sidebar, SidePlace::Off);
        assert_eq!(hidden(&r), StripHidden::Narrow);
        assert_eq!(r.terminal.cols, 90);
        i.cols = 92;
        let s = shown(&plan(&i));
        assert_eq!((s.width, s.subjects), (12, false));
        assert_eq!(plan(&i).terminal, Rect { x: 12, y: 0, cols: 80, rows: 30 });
        i.cols = 30;
        i.sidebar.overlay = true;
        assert_eq!(plan(&i).sidebar, SidePlace::Over(Rect { x: 10, y: 0, cols: 20, rows: 30 }));
    }

    #[test]
    fn a_window_too_narrow_for_the_overlay_has_none() {
        let mut i = on(1, 1);
        i.sidebar.overlay = true;
        assert_eq!(plan(&i).sidebar, SidePlace::Narrow);
        for cols in [9, OVERLAY_KEEP_COLS] {
            i.cols = cols;
            assert_eq!(plan(&i).sidebar, SidePlace::Narrow, "{cols}");
        }
        i.cols = OVERLAY_KEEP_COLS + 1;
        assert_eq!(plan(&i).sidebar, SidePlace::Over(Rect { x: 10, y: 0, cols: 1, rows: 1 }));
        i.cols = 9;
        i.sidebar.shown = false;
        assert_eq!(plan(&i).sidebar, SidePlace::Off);
    }

    #[test]
    fn hidden_by_setting_lets_the_strip_show() {
        let mut i = on(100, 30);
        i.sidebar.auto = false;
        let r = plan(&i);
        assert_eq!(r.sidebar, SidePlace::Off);
        assert_eq!(shown(&r).width, 12);
        i.strip.enabled = false;
        assert_eq!(hidden(&plan(&i)), StripHidden::Off);
    }

    #[test]
    fn widening_the_strip_falls_back_to_the_graph_then_hides() {
        let mut i = on(170, 40);
        let mut w = StripWidths::default();
        w.drag_to(40);
        i.strip = w.input(true);
        assert_eq!(shown(&plan(&i)).width, 40);
        w.drag_to(48);
        i.strip = w.input(true);
        let r = plan(&i);
        assert_eq!((shown(&r).width, shown(&r).narrowed, r.terminal.cols), (48, false, 80));
        w.drag_to(49);
        i.strip = w.input(true);
        let r = plan(&i);
        let s = shown(&r);
        assert_eq!((s.width, s.subjects, s.narrowed, r.terminal.cols), (12, false, true, 116));
        w.drag_to(40);
        i.strip = w.input(true);
        i.cols = 162;
        assert_eq!(shown(&plan(&i)).width, 40);
        i.cols = 161;
        assert_eq!(shown(&plan(&i)).width, 12);
        i.cols = 134;
        assert_eq!(plan(&i).terminal.cols, 80);
        i.cols = 133;
        let r = plan(&i);
        assert_eq!((hidden(&r), r.terminal.cols), (StripHidden::Narrow, 91));
    }

    #[test]
    fn the_persons_narrow_width_is_kept_and_falls_back_to_nothing() {
        let mut w = StripWidths::default();
        w.drag_to(16);
        assert_eq!(w, StripWidths { narrow: 16, wide: STRIP_WIDE, wide_on: false });
        let mut i = on(138, 40);
        i.strip = w.input(true);
        let s = shown(&plan(&i));
        assert_eq!((s.width, s.narrowed, plan(&i).terminal.cols), (16, false, 80));
        i.cols = 137;
        let r = plan(&i);
        assert_eq!((hidden(&r), r.terminal.cols), (StripHidden::Narrow, 95));
        w.select_wide();
        i.strip = w.input(true);
        i.cols = 161;
        let s = shown(&plan(&i));
        assert_eq!((s.width, s.narrowed), (16, true));
        i.cols = 137;
        assert_eq!(hidden(&plan(&i)), StripHidden::Narrow);
        w.drag_to(1);
        i.strip = w.input(true);
        i.cols = 130;
        let s = shown(&plan(&i));
        assert_eq!((s.width, s.graph.cols, s.narrowed), (STRIP_MIN, 7, false));
    }

    #[test]
    fn strip_widths_are_clamped_and_selected_by_the_person() {
        assert_eq!((strip_width(0), strip_width(500)), (STRIP_MIN, STRIP_MAX));
        assert_eq!((strip_narrow_width(0), strip_narrow_width(25)), (STRIP_MIN, STRIP_NARROW_MAX));
        assert_eq!((strip_wide_width(0), strip_wide_width(500)), (STRIP_SUBJECTS_FROM, STRIP_MAX));
        let mut w = StripWidths::default();
        assert_eq!(w.input(true), StripIn { enabled: true, width: STRIP_NARROW, narrow: STRIP_NARROW });
        w.drag_to(55);
        assert_eq!(w, StripWidths { narrow: STRIP_NARROW, wide: 55, wide_on: true });
        w.drag_to(14);
        assert_eq!(w, StripWidths { narrow: 14, wide: 55, wide_on: false });
        w.select_wide();
        assert_eq!(w.input(false), StripIn { enabled: false, width: 55, narrow: 14 });
        w.select_narrow();
        assert_eq!(w.input(true).width, 14);
        w.drag_to(500);
        assert_eq!(w.input(true), StripIn { enabled: true, width: STRIP_MAX, narrow: 14 });
        w.drag_to(STRIP_NARROW_MAX);
        w.drag_to(STRIP_SUBJECTS_FROM);
        assert_eq!(w, StripWidths { narrow: STRIP_NARROW_MAX, wide: STRIP_SUBJECTS_FROM, wide_on: true });
        let mut i = on(300, 30);
        i.strip = StripIn { enabled: true, width: 500, narrow: 500 };
        assert_eq!(shown(&plan(&i)).width, STRIP_MAX);
        i.cols = 150;
        assert_eq!(shown(&plan(&i)).width, STRIP_NARROW_MAX);
        i.strip.width = 1;
        let s = shown(&plan(&i));
        assert_eq!((s.width, s.graph.cols), (8, 7));
    }

    #[test]
    fn panel_folded_gives_its_rows_to_the_top() {
        let mut i = on(200, 50);
        i.panel.folded = true;
        let r = plan(&i);
        let side = docked(&r);
        assert_eq!(side.top.rows, 49);
        let p = panel(&r);
        assert_eq!((p.title.y, p.body, p.folded, p.squeezed), (49, None, true, false));
        i.panel.enabled = false;
        let side = docked(&plan(&i));
        assert_eq!((side.top.rows, side.panel), (50, None));
    }

    #[test]
    fn panel_height_is_the_persons_within_bounds() {
        let mut i = on(200, 50);
        i.panel.rows = 20;
        let r = plan(&i);
        assert_eq!((docked(&r).top.rows, panel(&r).body.map(|b| b.rows)), (30, Some(19)));
        i.panel.rows = 2;
        assert_eq!(panel(&plan(&i)).body.map(|b| b.rows), Some(PANEL_MIN_ROWS - 1));
        i.panel.rows = u16::MAX;
        let r = plan(&i);
        assert_eq!(docked(&r).top.rows, 50 - PANEL_MAX_ROWS.min(50 - SIDE_TOP_MIN_ROWS));
        assert_eq!(panel(&r).squeezed, 50 - SIDE_TOP_MIN_ROWS < PANEL_MAX_ROWS);
        i.panel.rows = PANEL_ROWS;
        i.rows = SIDE_TOP_MIN_ROWS + PANEL_MIN_ROWS;
        let r = plan(&i);
        let p = panel(&r);
        assert_eq!((docked(&r).top.rows, p.body.map(|b| b.rows)), (SIDE_TOP_MIN_ROWS, Some(PANEL_MIN_ROWS - 1)));
        assert_eq!((p.folded, p.squeezed), (false, PANEL_ROWS > PANEL_MIN_ROWS));
        for rows in SIDE_TOP_MIN_ROWS + 1..SIDE_TOP_MIN_ROWS + PANEL_MIN_ROWS {
            i.rows = rows;
            let r = plan(&i);
            let p = panel(&r);
            assert_eq!((docked(&r).top.rows, p.body, p.folded, p.squeezed), (rows - 1, None, false, true), "{rows}");
        }
        for rows in 0..=SIDE_TOP_MIN_ROWS {
            i.rows = rows;
            let r = plan(&i);
            assert_eq!((docked(&r).top.rows, docked(&r).panel), (rows, None), "{rows}");
            i.panel.folded = true;
            assert_eq!(docked(&plan(&i)).panel, None, "{rows}");
            i.panel.folded = false;
        }
    }

    #[test]
    fn panel_rows_agree_with_the_panel_state() {
        let registry = Registry::default();
        for asked in [0, 1, PANEL_MIN_ROWS, PANEL_ROWS, 20, PANEL_MAX_ROWS, u16::MAX] {
            for folded in [false, true] {
                let mut p = panelview::Panel::new(&registry);
                let t = TabFold::default();
                let _ = p.act(&t, &registry, PersonAction::Unfold);
                let _ = p.act(&t, &registry, PersonAction::Resize(asked));
                if folded {
                    let _ = p.act(&t, &registry, PersonAction::Fold);
                }
                for rows in 0..=PANEL_MAX_ROWS + SIDE_TOP_MIN_ROWS + 10 {
                    let mut i = on(200, rows);
                    i.panel.rows = asked;
                    i.panel.folded = folded;
                    let placed = docked(&plan(&i)).panel.map_or(0, |q| 1 + q.body.map_or(0, |b| b.rows));
                    assert_eq!(placed, panel_rows(rows, asked, folded), "{asked} {folded} {rows}");
                    assert_eq!(placed, p.placed_rows(&t, &registry, rows), "{asked} {folded} {rows}");
                }
            }
        }
    }

    #[test]
    fn the_panel_does_not_change_the_terminal() {
        let mut i = on(200, 50);
        let base = plan(&i).terminal;
        for (folded, rows) in [(true, 12), (false, 5), (false, 40), (false, 0)] {
            i.panel.folded = folded;
            i.panel.rows = rows;
            assert_eq!(plan(&i).terminal, base);
        }
    }

    #[test]
    fn two_panes_follow_the_focus() {
        let mut i = on(250, 40);
        i.panes.two = true;
        wide_strip(&mut i);
        for focus in [0, 1] {
            i.panes.focus = focus;
            let r = plan(&i);
            assert_eq!(r.sides_follow, focus);
            assert_eq!(docked(&r).rect.cols, 42);
            assert_eq!(shown(&r).width, 40);
            assert_eq!(r.terminal, Rect { x: 40, y: 0, cols: 168, rows: 40 });
            assert_eq!(
                r.panes,
                vec![
                    PaneRect { pane: 0, rect: Rect { x: 40, y: 0, cols: 83, rows: 40 } },
                    PaneRect { pane: 1, rect: Rect { x: 124, y: 0, cols: 84, rows: 40 } },
                ]
            );
            assert_eq!(r.pane_sep, Some(Rect { x: 123, y: 0, cols: 1, rows: 40 }));
            assert!(!r.panes_folded);
        }
        i.panes.focus = 7;
        assert_eq!(plan(&i).sides_follow, 1);
    }

    #[test]
    fn two_rows_keep_one_chat_width_with_the_strip_and_the_sidebar() {
        let mut i = on(200, 41);
        i.panes.two = true;
        i.panes.split = Split::Rows;
        i.panes.focus = 1;
        wide_strip(&mut i);
        let r = plan(&i);
        assert_eq!((shown(&r).width, docked(&r).rect.cols, r.sides_follow), (40, 42, 1));
        assert_eq!(r.terminal, Rect { x: 40, y: 0, cols: 118, rows: 41 });
        assert_eq!(
            r.panes,
            vec![
                PaneRect { pane: 0, rect: Rect { x: 40, y: 0, cols: 118, rows: 20 } },
                PaneRect { pane: 1, rect: Rect { x: 40, y: 21, cols: 118, rows: 20 } },
            ]
        );
        assert_eq!(
            (r.pane_sep, r.panes_folded, r.tab_bar),
            (Some(Rect { x: 40, y: 20, cols: 118, rows: 1 }), false, None)
        );
        i.rows = 40;
        let r = plan(&i);
        assert_eq!((r.panes[0].rect.rows, r.panes[1].rect.y, r.panes[1].rect.rows), (19, 20, 20));
        for (cols, strip, side) in
            [(162, 40, 42), (161, 12, 42), (134, 12, 42), (133, 0, 42), (122, 0, 42), (121, 0, 0)]
        {
            i.cols = cols;
            let r = plan(&i);
            assert_eq!((strip_cols(&r), docked_or_zero(&r)), (strip, side), "{cols}");
            assert_eq!((r.panes.len(), r.panes_folded), (2, false), "{cols}");
        }
        i.cols = 30;
        let r = plan(&i);
        assert_eq!((r.panes.len(), r.panes[0].rect.cols, r.panes_folded), (2, 30, false));
        i.rows = 0;
        let r = plan(&i);
        assert_eq!((r.panes[0].rect.rows, r.panes[1].rect.rows, r.pane_sep.map(|s| s.rows)), (0, 0, Some(0)));
    }

    fn docked_or_zero(r: &Regions) -> u16 {
        match r.sidebar {
            SidePlace::Docked(s) => s.rect.cols,
            _ => 0,
        }
    }

    #[test]
    fn the_hide_order_thresholds_of_the_design_table() {
        let mut one = on(200, 40);
        wide_strip(&mut one);
        for (cols, strip, side) in
            [(162, 40, 42), (161, 12, 42), (134, 12, 42), (133, 0, 42), (121, 0, 42), (120, 0, 0)]
        {
            one.cols = cols;
            let r = plan(&one);
            assert_eq!((strip_cols(&r), docked_or_zero(&r)), (strip, side), "one pane {cols}");
        }
        one.cols = 120;
        assert_eq!(hidden(&plan(&one)), StripHidden::SidebarUndocked);
        let mut two = one;
        two.panes.two = true;
        for (cols, strip, side, panes) in [
            (243, 40, 42, 2),
            (242, 12, 42, 2),
            (215, 12, 42, 2),
            (214, 0, 42, 2),
            (203, 0, 42, 2),
            (202, 0, 0, 2),
            (161, 0, 0, 2),
            (160, 0, 0, 1),
        ] {
            two.cols = cols;
            let r = plan(&two);
            assert_eq!((strip_cols(&r), docked_or_zero(&r), r.panes.len()), (strip, side, panes), "two panes {cols}");
            assert_eq!(r.panes_folded, panes == 1, "{cols}");
        }
        two.cols = 214;
        assert_eq!(hidden(&plan(&two)), StripHidden::Narrow);
        two.cols = 202;
        assert_eq!((plan(&two).sidebar, hidden(&plan(&two))), (SidePlace::Narrow, StripHidden::SidebarUndocked));
        two.cols = 160;
        two.panes.focus = 1;
        let r = plan(&two);
        assert_eq!(
            (r.panes, r.sides_follow),
            (vec![PaneRect { pane: 1, rect: Rect { x: 0, y: 0, cols: 160, rows: 40 } }], 1)
        );
        let mut bare = one;
        bare.sidebar.shown = false;
        for (cols, strip) in [(120, 40), (119, 12), (92, 12), (91, 0)] {
            bare.cols = cols;
            assert_eq!(strip_cols(&plan(&bare)), strip, "sidebar hidden {cols}");
        }
        bare.cols = 91;
        assert_eq!((hidden(&plan(&bare)), plan(&bare).sidebar), (StripHidden::Narrow, SidePlace::Off));
    }

    #[test]
    fn split_view_keeps_every_pane_at_80_before_the_strip_shows() {
        let mut i = on(200, 40);
        i.sidebar.shown = false;
        i.panes.two = true;
        i.panes.min_cols = 0;
        i.cols = 93;
        let r = plan(&i);
        assert_eq!((hidden(&r), r.panes.len(), r.panes[0].rect.cols), (StripHidden::Narrow, 2, 46));
        i.cols = 81;
        assert_eq!((plan(&i).panes.len(), plan(&i).panes_folded), (2, false));
        i.cols = 80;
        assert!(plan(&i).panes_folded);
        i.cols = 173;
        let r = plan(&i);
        assert_eq!((shown(&r).width, r.panes[0].rect.cols, r.panes[1].rect.cols), (12, 80, 80));
        i.cols = 172;
        assert_eq!(hidden(&plan(&i)), StripHidden::Narrow);
        i.panes.min_cols = 1000;
        i.cols = 801;
        assert_eq!(plan(&i).panes.len(), 2);
        i.cols = 800;
        assert!(plan(&i).panes_folded);
        assert_eq!(need_cols(true, 0), 161);
        assert_eq!(need_cols(false, 400), CHAT_MIN_COLS);
        assert_eq!(strip_need(Some(Split::Rows), 100), 100);
        assert_eq!(pane_need(Some(Split::Rows), 40), 40);
        assert_eq!(pane_need(None, 80), 0);
    }

    #[test]
    fn tab_bar_from_two_tabs_or_the_title_bar() {
        let mut i = on(200, 30);
        assert_eq!((plan(&i).tab_bar, plan(&i).terminal.y), (None, 0));
        i.tabs = 2;
        let r = plan(&i);
        assert_eq!(r.tab_bar, Some(Rect { x: 0, y: 0, cols: 200, rows: 1 }));
        assert_eq!((r.terminal.y, r.terminal.rows, shown(&r).graph.y, docked(&r).rect.rows), (1, 29, 1, 29));
        i.tabs = 1;
        i.titlebar = true;
        assert!(plan(&i).tab_bar.is_some());
        i.titlebar = false;
        i.tabs = 3;
        i.panes.two = true;
        assert_eq!(plan(&i).tab_bar, None);
    }

    #[test]
    fn the_diff_dock_ranks_above_the_strip() {
        let mut i = on(260, 40);
        i.diff_dock = Some(100);
        wide_strip(&mut i);
        let r = plan(&i);
        assert_eq!(r.dock, DockPlace::Docked(Rect { x: 109, y: 0, cols: 109, rows: 40 }));
        let s = shown(&r);
        assert_eq!((s.width, s.narrowed, r.terminal.cols), (12, true, 97));
        i.cols = 222;
        let r = plan(&i);
        assert_eq!((hidden(&r), r.terminal.cols), (StripHidden::Dock, 80));
        i.cols = 221;
        let r = plan(&i);
        assert_eq!((r.dock, hidden(&r), r.terminal.cols), (DockPlace::Overlay, StripHidden::Dock, 179));
        i.cols = 140;
        assert_eq!(hidden(&plan(&i)), StripHidden::Dock);
        i.cols = 133;
        assert_eq!(hidden(&plan(&i)), StripHidden::Narrow);
        i.cols = 221;
        i.diff_dock = None;
        let r = plan(&i);
        assert_eq!((shown(&r).width, r.terminal.cols), (40, 139));
        i.diff_dock = Some(100);
        i.sidebar.shown = false;
        i.cols = 180;
        let r = plan(&i);
        assert_eq!(
            (r.dock, hidden(&r)),
            (DockPlace::Docked(Rect { x: 80, y: 0, cols: 100, rows: 40 }), StripHidden::Dock)
        );
        i.cols = 179;
        assert_eq!((plan(&i).dock, hidden(&plan(&i))), (DockPlace::Overlay, StripHidden::Dock));
        i.cols = 260;
        i.sidebar.shown = true;
        i.panes.two = true;
        let r = plan(&i);
        assert_eq!((r.dock, shown(&r).width), (DockPlace::Overlay, 40));
        i.panes.two = false;
        i.cols = 179;
        i.diff_dock = Some(u16::MAX);
        assert_eq!(plan(&i).dock, DockPlace::Overlay);
        i.cols = 1000;
        assert_eq!(plan(&i).dock, DockPlace::Docked(Rect { x: 479, y: 0, cols: 479, rows: 40 }));
    }

    #[test]
    fn status_row_only_without_the_docked_sidebar() {
        let mut i = on(100, 30);
        i.claude_tab = true;
        i.sidebar.shown = false;
        let r = plan(&i);
        assert_eq!(shown(&r).graph.rows, 30);
        assert_eq!(r.terminal, Rect { x: 12, y: 0, cols: 88, rows: 29 });
        assert_eq!(r.status, Some(Rect { x: 12, y: 29, cols: 88, rows: 1 }));
        i.panes.two = true;
        assert_eq!(plan(&i).status, None);
    }

    struct Lcg(u64);

    impl Lcg {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) % n as u64) as usize
        }

        fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
            xs[self.below(xs.len())]
        }
    }

    fn area(r: Rect) -> u64 {
        u64::from(r.cols) * u64::from(r.rows)
    }

    fn overlap(a: Rect, b: Rect) -> bool {
        let (ax, ay, bx, by) = (u32::from(a.x), u32::from(a.y), u32::from(b.x), u32::from(b.y));
        area(a) > 0
            && area(b) > 0
            && ax < bx + u32::from(b.cols)
            && bx < ax + u32::from(a.cols)
            && ay < by + u32::from(b.rows)
            && by < ay + u32::from(a.rows)
    }

    fn inside(r: Rect, outer: Rect) -> bool {
        r.x >= outer.x
            && r.y >= outer.y
            && u32::from(r.x) + u32::from(r.cols) <= u32::from(outer.x) + u32::from(outer.cols)
            && u32::from(r.y) + u32::from(r.rows) <= u32::from(outer.y) + u32::from(outer.rows)
    }

    fn tiles(r: &Regions) -> Vec<(&'static str, Rect)> {
        let mut t = Vec::new();
        t.extend(r.tab_bar.map(|b| ("tab bar", b)));
        if let StripPlace::Shown(s) = r.strip {
            t.push(("strip graph", s.graph));
            t.push(("strip line", s.line));
        }
        t.push(("terminal", r.terminal));
        if let DockPlace::Docked(d) = r.dock {
            t.push(("dock", d));
        }
        t.extend(r.status.map(|s| ("status", s)));
        if let SidePlace::Docked(s) = r.sidebar {
            t.push(("sidebar line", s.line));
            t.push(("sidebar top", s.top));
            if let Some(p) = s.panel {
                t.push(("panel title", p.title));
                t.extend(p.body.map(|b| ("panel body", b)));
            }
        }
        t
    }

    fn partition(window: Rect, parts: &[(&str, Rect)], what: &str) {
        for (k, &(name, a)) in parts.iter().enumerate() {
            assert!(inside(a, window), "{what}: {name} {a:?} leaves {window:?}");
            for &(other, b) in &parts[k + 1..] {
                assert!(!overlap(a, b), "{what}: {name} {a:?} overlaps {other} {b:?}");
            }
        }
        assert_eq!(parts.iter().map(|p| area(p.1)).sum::<u64>(), area(window), "{what}: {parts:?}");
    }

    #[test]
    fn every_input_gives_one_tiling_of_the_window() {
        let mut g = Lcg(0x9e37_79b9_7f4a_7c15);
        let columns = (0..=340u16).chain([400, 500, 1000, 4000, 20_000, u16::MAX - 1, u16::MAX]);
        let heights = [0u16, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 50, 1000, u16::MAX];
        for cols in columns {
            for rows in heights {
                for _ in 0..12 {
                    let mut i = on(cols, rows);
                    i.tabs = g.pick(&[1, 2, 5]);
                    i.titlebar = g.pick(&[false, false, true]);
                    i.claude_tab = g.pick(&[false, true]);
                    i.sidebar.shown = g.pick(&[true, true, false]);
                    i.sidebar.auto = g.pick(&[true, true, true, false]);
                    i.sidebar.overlay = g.pick(&[false, true]);
                    i.sidebar.width = g.pick(&[0, 24, 42, 80, 200]);
                    i.sidebar.min_cols = g.pick(&[SIDEBAR_MIN_COLS, 0, 300]);
                    i.strip = StripIn {
                        enabled: g.pick(&[true, true, true, false]),
                        width: g.pick(&[0, 8, 12, 16, 19, 20, 40, 60, 500]),
                        narrow: g.pick(&[0, 8, 12, 16, 19, 500]),
                    };
                    i.panel = PanelIn {
                        enabled: g.pick(&[true, true, false]),
                        folded: g.pick(&[false, true]),
                        rows: g.pick(&[0, 5, PANEL_ROWS, 20, 100, u16::MAX]),
                    };
                    i.panes = PanesIn {
                        two: g.pick(&[false, true]),
                        split: g.pick(&[Split::Cols, Split::Rows]),
                        focus: g.pick(&[0, 1, 9]),
                        min_cols: g.pick(&[0, 40, 80, 120, 400, u16::MAX]),
                    };
                    i.diff_dock = g.pick(&[None, None, Some(60), Some(100), Some(u16::MAX)]);
                    check(&i);
                }
            }
        }
    }

    fn check(i: &Input) {
        let r = plan(i);
        let what = format!("{i:?}");
        assert_eq!(r, plan(i), "{what}");
        let window = Rect { x: 0, y: 0, cols: i.cols, rows: i.rows };
        partition(window, &tiles(&r), &what);
        let mut inner: Vec<(&str, Rect)> = r.panes.iter().map(|p| ("pane", p.rect)).collect();
        inner.extend(r.pane_sep.map(|s| ("pane separator", s)));
        partition(r.terminal, &inner, &what);
        let split = i.panes.split();
        assert_eq!(r.panes.len(), if split.is_some() && !r.panes_folded { 2 } else { 1 }, "{what}");
        assert!(!r.panes_folded || split == Some(Split::Cols), "{what}");
        assert!(r.panes.iter().all(|p| p.pane == r.sides_follow || r.panes.len() == 2), "{what}");
        let g = strip_cols(&r);
        assert_eq!(r.terminal.x, g, "{what}");
        if let StripPlace::Shown(s) = r.strip {
            assert!(r.terminal.cols >= strip_need(split, i.panes.min_cols()), "{what}");
            for p in &r.panes {
                assert!(p.rect.cols >= CHAT_MIN_COLS, "{what}");
            }
            assert!(!matches!(r.sidebar, SidePlace::Narrow), "{what}");
            assert!(!matches!(r.dock, DockPlace::Overlay) || split.is_some(), "{what}");
            assert_eq!(s.subjects, s.width >= STRIP_SUBJECTS_FROM, "{what}");
        }
        if let SidePlace::Over(o) = r.sidebar {
            assert!(o.cols > 0 && inside(o, window) && o.x + o.cols == i.cols, "{what}");
        }
        if let SidePlace::Docked(s) = r.sidebar {
            if let Some(p) = s.panel {
                assert!(s.top.rows >= SIDE_TOP_MIN_ROWS, "{what}");
                assert!(p.body.is_none_or(|b| b.rows + 1 >= PANEL_MIN_ROWS), "{what}");
            }
        }
        let mut wider = *i;
        wider.cols = i.cols.saturating_add(1);
        assert!(strip_cols(&plan(&wider)) >= g, "{what}");
    }
}

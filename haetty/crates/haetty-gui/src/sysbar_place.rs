use haetty_core::{Cell, CellFlags, Snapshot};

use crate::sysbar::{self, Bar, BarInput, Form, Room, Side, Slots};
use crate::ui::{self, Compose, Greys};

const BLOCK_SPARE: u16 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub cols: u16,
    pub rows: u16,
    pub on: bool,
    pub side: Side,
    pub sidebar: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Off,
    Row(u16),
    Block { x: u16, rows: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    cols: u16,
    rows: u16,
    side: Side,
    at: At,
}

pub fn reserved(ask: Ask, slots: &Slots) -> u16 {
    let want = sysbar::rows_for(Form::One, slots, Room::row(ask.cols as usize)) as u16;
    let body = |n: u16| place(Ask { rows: ask.rows.saturating_add(n), ..ask }, slots).body();
    (0..=want).rev().find(|&n| body(n) == ask.rows).or_else(|| (0..=want).find(|&n| body(n) > ask.rows)).unwrap_or(0)
}

fn block_room(sidebar: u16) -> Room {
    Room { cols: sidebar.saturating_sub(1) as usize, keep: 0, tail: sysbar::GEAR_TAIL }
}

pub fn place(ask: Ask, slots: &Slots) -> Place {
    let row = || {
        let want = sysbar::rows_for(Form::One, slots, Room::row(ask.cols as usize)) as u16;
        if ask.rows > want {
            At::Row(want)
        } else {
            At::Off
        }
    };
    let at = if !ask.on {
        At::Off
    } else if ask.side == Side::Right && ask.sidebar > 1 && ask.sidebar <= ask.cols {
        let rows = sysbar::rows_for(Form::Two, slots, block_room(ask.sidebar)) as u16;
        if ask.rows >= rows + BLOCK_SPARE {
            At::Block { x: ask.cols - ask.sidebar, rows }
        } else {
            row()
        }
    } else {
        row()
    };
    Place { cols: ask.cols, rows: ask.rows, side: ask.side, at }
}

impl Place {
    pub fn foot(&self) -> u16 {
        match self.at {
            At::Row(n) => n,
            _ => 0,
        }
    }

    pub fn body(&self) -> u16 {
        self.rows - self.foot()
    }

    #[cfg(test)]
    pub fn block(&self) -> Option<(u16, u16)> {
        match self.at {
            At::Block { x, rows } => Some((x, rows)),
            _ => None,
        }
    }

    pub fn panel_rows(&self, area: usize) -> usize {
        match self.at {
            At::Block { rows, .. } => area.saturating_sub(rows as usize),
            _ => area,
        }
    }

    pub fn owns(&self, row: u16) -> bool {
        self.foot() > 0 && row >= self.body()
    }

    pub fn above(&self, row: usize) -> usize {
        row.min((self.body() as usize).saturating_sub(1))
    }

    fn room(&self) -> Option<(Room, Form)> {
        match self.at {
            At::Off => None,
            At::Row(_) => Some((Room::row(self.cols as usize), Form::One)),
            At::Block { x, .. } => Some((block_room(self.cols - x), Form::Two)),
        }
    }

    pub fn lay(&self, input: &BarInput, slots: &Slots) -> Option<Bar> {
        self.room().map(|(room, form)| sysbar::lay(input, slots, room, form, self.side))
    }

    pub fn hint_span(&self, bar: Option<&Bar>) -> Option<(usize, usize)> {
        match self.at {
            At::Off => None,
            At::Row(_) => bar.and_then(Bar::place),
            At::Block { x, .. } => Some((0, x as usize)),
        }
    }

    pub fn link_span(&self, bar: Option<&Bar>, uri: &str) -> Option<(usize, usize)> {
        match self.at {
            At::Row(_) => self.hint_span(bar).filter(|&(a, z)| z - a >= ui::link_need(uri)),
            _ => self.hint_span(bar),
        }
    }

    pub fn link_row(&self, pointer: u16, top: u16, bar: Option<&Bar>, uri: &str) -> usize {
        let bottom = match (self.at, self.link_span(bar, uri)) {
            (At::Row(_), None) => (self.body() as usize).saturating_sub(1),
            _ => (self.rows as usize).saturating_sub(1),
        };
        if pointer as usize >= bottom {
            top as usize
        } else {
            bottom
        }
    }

    pub fn compose(&self, bar: Option<&Bar>, c: Compose<'_>) -> Snapshot {
        match (self.at, bar) {
            (At::Row(_), Some(bar)) if c.rows == self.rows => self.compose_row(bar, c),
            (At::Block { x, .. }, Some(bar)) if c.rows == self.rows => self.compose_block(bar, x as usize, c),
            _ => c.build(),
        }
    }

    fn compose_block(&self, bar: &Bar, x: usize, mut c: Compose<'_>) -> Snapshot {
        let g = Greys::new(c.screen.default_fg, c.screen.default_bg, c.accents);
        let hint = c.hint.take();
        let link = c.link.take();
        if let Some(panel) = c.panel.as_mut() {
            let w = panel.first().map_or(self.cols as usize - x, Vec::len);
            let line = Cell { text: "│".into(), ..ui::blank(g.bar, g.bg) };
            for y in 0..bar.rows {
                let mut row = vec![ui::blank(g.dim, g.bg); w];
                if let Some((first, rest)) = row.split_first_mut() {
                    *first = line.clone();
                    bar.paint(y, rest, g, g.bg);
                }
                panel.push(row);
            }
        }
        let mut snap = c.build();
        let cols = self.cols as usize;
        if let Some((uri, y, note)) = link {
            if let Some(row) = snap.cells.get_mut(y * cols..(y + 1) * cols) {
                ui::link_in(row, (0, x), uri, note, g);
                for c in &mut row[..x] {
                    c.flags.0 |= CellFlags::HAETTY_UI;
                }
            }
        }
        if let Some(h) = hint {
            let y = (self.rows as usize).saturating_sub(1);
            if let Some(row) = snap.cells.get_mut(y * cols..(y + 1) * cols) {
                let before = row.to_vec();
                ui::hint_in(row, (0, x), h, g);
                for (c, b) in row.iter_mut().zip(&before) {
                    if c != b {
                        c.flags.0 |= CellFlags::HAETTY_UI;
                    }
                }
            }
        }
        snap
    }

    fn compose_row(&self, bar: &Bar, mut c: Compose<'_>) -> Snapshot {
        let body = self.body() as usize;
        let span = self.hint_span(Some(bar));
        let hint = if span.is_some() { c.hint.take() } else { None };
        let link = match c.link {
            Some((uri, y, note)) if y >= body => {
                c.link = None;
                self.link_span(Some(bar), uri).map(|s| (s, uri, note))
            }
            _ => None,
        };
        let gear = match c.gear {
            Some(gr) if gr.row >= body => {
                c.gear = None;
                Some(gr)
            }
            _ => None,
        };
        let g = Greys::new(c.screen.default_fg, c.screen.default_bg, c.accents);
        c.rows = self.body();
        let mut snap = c.build();
        let cols = self.cols as usize;
        let foot = self.foot() as usize;
        for y in 0..foot {
            let mut row = vec![ui::blank(g.dim, g.bg); cols];
            bar.paint(y, &mut row, g, g.bg);
            if y + 1 == foot {
                if let Some((s, uri, note)) = link {
                    ui::link_in(&mut row, s, uri, note, g);
                }
                if let (Some(h), Some(s)) = (hint, span) {
                    ui::hint_in(&mut row, s, h, g);
                }
                if let Some(cell) = gear.and_then(|gr| row.get_mut(gr.col).map(|c| (gr, c))) {
                    let (gr, c) = cell;
                    let fg = if gr.hover { g.normal } else { g.dim };
                    *c = Cell { text: gr.text.into(), bg: c.bg, ..ui::blank(fg, g.bg) };
                }
            }
            for c in &mut row {
                c.flags.0 |= CellFlags::HAETTY_UI;
            }
            snap.cells.extend(row);
        }
        snap.rows = self.rows;
        snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sysbar::Card;

    const SIDES: [Side; 2] = [Side::Right, Side::Left];
    const GRIDS: [(u16, u16); 7] = [(80, 24), (120, 36), (121, 36), (160, 40), (250, 50), (70, 24), (48, 24)];
    const SIDEBAR: u16 = 42;

    fn kdh02(a: Option<u8>, b: Option<u8>, c: Option<u8>) -> BarInput {
        BarInput {
            cpu: Some(12),
            ram: Some(48),
            gpus: vec![
                Card::new("0000:c5:00.0", "780M", a),
                Card::new("0000:03:00.0", "B580", b),
                Card::new("0000:07:00.0", "7800", c),
            ],
        }
    }

    fn slots() -> Slots {
        Slots::freeze(&kdh02(None, None, None))
    }

    fn docked(cols: u16) -> u16 {
        if cols >= 121 {
            SIDEBAR
        } else {
            0
        }
    }

    fn at(cols: u16, rows: u16, on: bool, side: Side) -> Place {
        place(Ask { cols, rows, on, side, sidebar: 0 }, &slots())
    }

    fn with(cols: u16, rows: u16, side: Side, sidebar: u16) -> Place {
        place(Ask { cols, rows, on: true, side, sidebar }, &slots())
    }

    #[test]
    fn the_last_row_is_reserved_only_while_on() {
        for side in SIDES {
            for (cols, rows) in GRIDS {
                let on = at(cols, rows, true, side);
                assert_eq!((on.foot(), on.body(), on.block()), (1, rows - 1, None), "{cols}x{rows}");
                assert!(on.owns(rows - 1) && !on.owns(rows - 2));
                assert_eq!(on.above(rows as usize - 1), rows as usize - 2);
                assert_eq!(on.above(3), 3);
                assert_eq!(on.panel_rows(30), 30);
                let off = at(cols, rows, false, side);
                assert_eq!((off.foot(), off.body()), (0, rows));
                assert!((0..rows).all(|r| !off.owns(r)));
                assert_eq!(off.above(rows as usize - 1), rows as usize - 1);
                assert!(off.lay(&kdh02(None, None, None), &slots()).is_none());
                let docked_off = place(Ask { cols, rows, on: false, side, sidebar: SIDEBAR }, &slots());
                assert_eq!((docked_off.foot(), docked_off.block()), (0, None));
            }
        }
        assert_eq!(at(80, 1, true, Side::Right).foot(), 0, "a one-row window keeps its row for the session");
    }

    #[test]
    fn the_docked_sidebar_takes_the_block_on_the_right_and_nothing_from_the_sessions() {
        for (cols, rows) in GRIDS.into_iter().filter(|g| g.0 >= 121) {
            let p = with(cols, rows, Side::Right, SIDEBAR);
            assert_eq!(p.block(), Some((cols - SIDEBAR, 2)), "{cols}x{rows}: the two-line block");
            assert_eq!((p.foot(), p.body()), (0, rows), "{cols}x{rows}: no session loses a row");
            assert!((0..rows).all(|r| !p.owns(r)), "the block is the sidebar's, routed as the sidebar");
            assert_eq!(p.panel_rows(rows as usize - 1), rows as usize - 3, "the sidebar ends above the block");
            assert_eq!(p.above(rows as usize - 1), rows as usize - 1);
            let bar = p.lay(&kdh02(Some(3), Some(71), Some(9)), &slots()).expect("a bar while on");
            assert_eq!((bar.rows, bar.span()), (2, (10, 39)), "{cols}x{rows}: right-aligned before the ⚙'s columns");
            assert_eq!(p.hint_span(Some(&bar)), Some((0, (cols - SIDEBAR) as usize)), "hints stay left of the sidebar");
            let left = with(cols, rows, Side::Left, SIDEBAR);
            assert_eq!((left.block(), left.foot()), (None, 1), "{cols}x{rows}: the left side is (가1) until the strip");
        }
        assert_eq!(with(160, 3, Side::Right, SIDEBAR).block(), None, "a window too short for the block: (가1)");
        assert_eq!(with(160, 4, Side::Right, SIDEBAR).block(), Some((118, 2)));
    }

    #[test]
    fn more_cards_than_two_lines_hold_lengthen_the_block() {
        let mut input = kdh02(Some(3), Some(71), None);
        input.gpus.push(Card::new("0000:09:00.0", "A770", Some(5)));
        input.gpus.push(Card::new("0000:0a:00.0", "4090", Some(88)));
        input.gpus.push(Card::new("0000:00:02.0", "620", Some(2)));
        let six = Slots::freeze(&input);
        let p = place(Ask { cols: 160, rows: 40, on: true, side: Side::Right, sidebar: SIDEBAR }, &six);
        assert_eq!((p.block(), p.foot(), p.panel_rows(39)), (Some((118, 4)), 0, 35));
        let bar = p.lay(&input, &six).expect("bar");
        assert_eq!((bar.rows, bar.values()), (4, 8));
        let narrow = place(Ask { cols: 40, rows: 24, on: true, side: Side::Right, sidebar: 0 }, &six);
        assert_eq!(narrow.foot(), 2, "(가1) takes a second row rather than cut a card");
        assert_eq!(narrow.lay(&input, &six).expect("bar").values(), 8);
        let wide = place(Ask { cols: 120, rows: 36, on: true, side: Side::Right, sidebar: 0 }, &six);
        assert_eq!(wide.foot(), 1);
    }

    #[test]
    fn the_bar_keeps_the_gear_tail_and_the_hint_place_on_both_sides() {
        let input = kdh02(Some(3), Some(71), None);
        let slots = Slots::freeze(&input);
        for side in SIDES {
            for (cols, rows) in GRIDS {
                let p = at(cols, rows, true, side);
                let bar = p.lay(&input, &slots).expect("a bar while on");
                let (x0, x1) = bar.span();
                let c = cols as usize;
                assert!(x1 <= c - sysbar::GEAR_TAIL, "{cols}x{rows} {side:?}: the bar reaches the ⚙'s columns");
                if let Some((a, z)) = p.hint_span(Some(&bar)) {
                    assert!(z <= x0 || a >= x1, "{cols}x{rows} {side:?}: the hint place overlaps the bar");
                    assert!(z <= c - sysbar::GEAR_TAIL, "{cols}x{rows} {side:?}: the hint place reaches the ⚙");
                    assert!(z - a >= sysbar::HINT_MIN, "{cols}x{rows} {side:?}");
                } else {
                    assert!(bar.yielded, "{cols}x{rows} {side:?}");
                }
                match side {
                    Side::Right => assert_eq!(x1, c - sysbar::GEAR_TAIL),
                    Side::Left => assert_eq!(x0, 0),
                }
            }
        }
    }

    #[test]
    fn widths_and_places_never_follow_values() {
        let slots = slots();
        let values = [None, Some(0), Some(9), Some(71), Some(100)];
        for side in SIDES {
            for (cols, rows) in GRIDS {
                for sidebar in [0, docked(cols)] {
                    let p = with(cols, rows, side, sidebar);
                    let first = p.lay(&kdh02(None, None, None), &slots).expect("bar");
                    for a in values {
                        for b in values {
                            let bar = p.lay(&kdh02(a, b, a), &slots).expect("bar");
                            assert_eq!((bar.span(), bar.rows), (first.span(), first.rows), "{cols}x{rows} {side:?}");
                            assert_eq!(p.hint_span(Some(&bar)), p.hint_span(Some(&first)));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn samples_never_move_the_placement() {
        let mut slots = slots();
        let frozen = slots.clone();
        let mut plugged = kdh02(Some(1), Some(2), Some(3));
        plugged.gpus.push(Card::new("0000:09:00.0", "A770", Some(40)));
        let mut removed = kdh02(None, None, None);
        removed.gpus.remove(1);
        let samples = [
            kdh02(Some(3), Some(71), Some(9)),
            kdh02(None, None, None),
            plugged,
            removed,
            kdh02(Some(100), Some(0), None),
        ];
        for side in SIDES {
            for (cols, rows) in GRIDS {
                for sidebar in [0, docked(cols)] {
                    let ask = Ask { cols, rows, on: true, side, sidebar };
                    let first = place(ask, &frozen);
                    for s in &samples {
                        assert!(!slots.settle(s), "a sample after the first never refreezes");
                        assert_eq!(slots, frozen);
                        assert_eq!(place(ask, &slots), first, "{cols}x{rows} {side:?} {sidebar}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_link_goes_to_the_hint_place_when_its_host_fits_else_the_row_above() {
        let input = kdh02(Some(3), Some(71), Some(9));
        let slots = Slots::freeze(&input);
        let link = "https://example.com/docs/sysbar/candidates.html";
        for side in SIDES {
            let p = at(120, 36, true, side);
            let bar = p.lay(&input, &slots);
            assert_eq!(p.link_row(10, 1, bar.as_ref(), link), 35);
            assert_eq!(p.link_row(35, 1, bar.as_ref(), link), 1, "the pointer on the bar row: the top row");
            assert_eq!(p.link_row(34, 1, bar.as_ref(), link), 35);
            let long = format!("https://{}.example.com/x", "a".repeat(80));
            assert_eq!(p.link_row(10, 1, bar.as_ref(), &long), 34, "a host wider than the place: the row above");
            assert_eq!(p.link_row(34, 1, bar.as_ref(), &long), 1);
            let narrow = at(48, 24, true, side);
            let bar = narrow.lay(&input, &slots);
            assert_eq!(narrow.link_row(5, 0, bar.as_ref(), link), 22, "the place yielded: the row above");
        }
        let off = at(120, 36, false, Side::Right);
        assert_eq!(off.link_row(10, 1, None, link), 35, "off: today's bottom row");
        assert_eq!(off.link_row(35, 1, None, link), 1);
        let block = with(160, 40, Side::Right, SIDEBAR);
        let bar = block.lay(&input, &slots);
        assert_eq!(block.link_row(10, 0, bar.as_ref(), link), 39, "(나): today's bottom row, left of the sidebar");
        assert_eq!(block.link_row(39, 0, bar.as_ref(), link), 0);
        assert_eq!(block.link_span(bar.as_ref(), link), Some((0, 118)));
    }

    #[test]
    fn toggling_gives_back_the_same_rows() {
        for (cols, rows) in GRIDS {
            for sidebar in [0, docked(cols)] {
                let a = with(cols, rows, Side::Right, sidebar);
                let b = place(Ask { cols, rows, on: false, side: Side::Right, sidebar }, &slots());
                assert_eq!(b.body(), a.body() + a.foot());
                assert_eq!(with(cols, rows, Side::Right, sidebar), a);
            }
            let r = at(cols, rows, true, Side::Right);
            let l = at(cols, rows, true, Side::Left);
            assert_eq!(r.body(), l.body(), "without the sidebar the side never changes a size");
        }
    }

    #[test]
    fn the_start_reserves_what_the_placement_takes_so_the_first_session_keeps_its_rows() {
        let mut input = kdh02(None, None, None);
        for (key, name) in [("0000:09:00.0", "A770"), ("0000:0a:00.0", "4090"), ("0000:00:02.0", "620")] {
            input.gpus.push(Card::new(key, name, None));
        }
        let six = Slots::freeze(&input);
        for slots in [slots(), six] {
            for side in SIDES {
                for (cols, rows) in GRIDS.into_iter().chain([(40, 24), (160, 1), (160, 2), (80, 2)]) {
                    for sidebar in [0, docked(cols)] {
                        for on in [true, false] {
                            let ask = Ask { cols, rows, on, side, sidebar };
                            let k = reserved(ask, &slots);
                            let p = place(Ask { rows: rows + k, ..ask }, &slots);
                            assert_eq!(
                                p.body(),
                                rows,
                                "{cols}x{rows} {side:?} {sidebar} {on}: the first session's rows"
                            );
                            assert_eq!(
                                k,
                                p.foot(),
                                "{cols}x{rows} {side:?} {sidebar} {on}: the window adds the bar's rows"
                            );
                        }
                    }
                }
            }
        }
        let ask = |cols, sidebar, on| Ask { cols, rows: 40, on, side: Side::Right, sidebar };
        assert_eq!(reserved(ask(160, SIDEBAR, true), &slots()), 0, "(나): the block takes no row, the window none");
        assert_eq!(reserved(ask(160, 0, true), &slots()), 1, "(가1): one row");
        assert_eq!(reserved(ask(160, 0, false), &slots()), 0, "off: none");
        assert_eq!(reserved(Ask { side: Side::Left, ..ask(160, SIDEBAR, true) }, &slots()), 1, "left: (가1)");
        let six = Slots::freeze(&input);
        assert_eq!(reserved(Ask { cols: 40, rows: 24, on: true, side: Side::Right, sidebar: 0 }, &six), 2);
        let short = Ask { rows: 3, ..ask(160, SIDEBAR, true) };
        let p = place(Ask { rows: 3 + reserved(short, &slots()), ..short }, &slots());
        assert_eq!(
            (p.block(), p.body()),
            (Some((118, 2)), 4),
            "3 rows: no exact fit, the session gets one more, never less"
        );
    }

    #[test]
    fn a_sidebar_collapsed_by_another_feature_moves_the_bar_like_ctrl_shift_s() {
        for (cols, rows) in GRIDS.into_iter().filter(|g| g.0 >= 121) {
            let docked = with(cols, rows, Side::Right, SIDEBAR);
            let collapsed = with(cols, rows, Side::Right, 0);
            let hidden = place(Ask { cols, rows, on: true, side: Side::Right, sidebar: 0 }, &slots());
            assert_eq!(collapsed, hidden, "the collapse is the one fact Ask.sidebar = 0");
            assert_eq!((docked.block().map(|b| b.1), docked.foot()), (Some(2), 0));
            assert_eq!((collapsed.block(), collapsed.foot()), (None, 1), "collapsed: the window's last row");
            assert_eq!(with(cols, rows, Side::Right, SIDEBAR), docked, "docked again: the block again");
        }
    }
}

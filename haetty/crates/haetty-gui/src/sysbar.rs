use haetty_core::{Cell, Rgb};

use crate::ui::{self, Greys};

pub const VALUE_COLS: usize = 4;
pub const LEAD: usize = 1;
pub const HINT_MIN: usize = 24;
pub const GEAR_TAIL: usize = 2;
pub const BARE_SEP: &str = "│";
pub const CLIP_MARK: &str = "…";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub key: String,
    pub name: String,
    pub percent: Option<u8>,
}

impl Card {
    pub fn new(key: &str, name: &str, percent: Option<u8>) -> Card {
        Card { key: key.into(), name: name.into(), percent }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BarInput {
    pub cpu: Option<u8>,
    pub ram: Option<u8>,
    pub gpus: Vec<Card>,
}

impl From<&crate::sysusage::Sample> for BarInput {
    fn from(s: &crate::sysusage::Sample) -> BarInput {
        BarInput {
            cpu: s.cpu,
            ram: s.ram,
            gpus: s.gpus.iter().map(|g| Card::new(&g.key, &g.name, g.percent)).collect(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    One,
    Two,
    #[cfg(test)]
    Stack,
}

impl Form {
    fn two(self) -> bool {
        self == Form::Two
    }

    #[cfg(test)]
    fn stack(self) -> bool {
        self == Form::Stack
    }

    #[cfg(not(test))]
    fn stack(self) -> bool {
        false
    }

    fn per_band(self) -> usize {
        if self.two() {
            2
        } else {
            1
        }
    }

    fn rungs(self) -> &'static [Rung] {
        if self.two() {
            &NAMED_RUNGS
        } else {
            &RUNGS
        }
    }

    fn wrap_rung(self) -> Rung {
        if self.two() {
            Rung::Wide
        } else {
            Rung::Bare
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rung {
    Wide,
    Tight,
    Short,
    Bare,
}

pub const RUNGS: [Rung; 4] = [Rung::Wide, Rung::Tight, Rung::Short, Rung::Bare];
const NAMED_RUNGS: [Rung; 2] = [Rung::Wide, Rung::Tight];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub cols: usize,
    pub keep: usize,
    pub tail: usize,
}

impl Room {
    pub fn row(cols: usize) -> Room {
        Room { cols, keep: HINT_MIN, tail: GEAR_TAIL }
    }

    #[cfg(test)]
    pub fn alone(cols: usize) -> Room {
        Room { cols, keep: 0, tail: 0 }
    }

    fn free(self) -> usize {
        self.cols.saturating_sub(self.tail)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Label,
    Value,
    Missing,
    Sep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub row: usize,
    pub x: usize,
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bar {
    #[cfg(test)]
    pub form: Form,
    #[cfg(test)]
    pub rung: Rung,
    pub side: Side,
    pub x0: usize,
    pub width: usize,
    pub rows: usize,
    pub runs: Vec<Run>,
    pub yielded: bool,
    #[cfg(test)]
    pub clipped: bool,
    pub room: Room,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Slot {
    key: String,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slots {
    gpus: Vec<Slot>,
    settled: bool,
}

impl Slots {
    pub fn freeze(input: &BarInput) -> Slots {
        let mut gpus: Vec<Slot> = vec![];
        for card in &input.gpus {
            if !gpus.iter().any(|s| s.key == card.key) {
                gpus.push(Slot { key: card.key.clone(), name: card.name.clone() });
            }
        }
        Slots { gpus, settled: true }
    }

    pub fn settle(&mut self, input: &BarInput) -> bool {
        if self.settled {
            return false;
        }
        *self = Slots::freeze(input);
        true
    }

    pub fn settled(&self) -> bool {
        self.settled
    }

    #[cfg(test)]
    pub fn names(&self) -> Vec<&str> {
        self.gpus.iter().map(|s| s.name.as_str()).collect()
    }

    pub fn cells(&self) -> usize {
        2 + self.gpus.len()
    }

    pub fn unshown(&self, input: &BarInput) -> usize {
        input.gpus.iter().filter(|c| !self.gpus.iter().any(|s| s.key == c.key)).count()
    }
}

struct Item {
    label: String,
    short: String,
    value: Option<u8>,
}

fn items(input: &BarInput, slots: &Slots) -> Vec<Item> {
    let mut out = vec![
        Item { label: "CPU".into(), short: "C".into(), value: input.cpu },
        Item { label: "RAM".into(), short: "R".into(), value: input.ram },
    ];
    for slot in &slots.gpus {
        let value = input.gpus.iter().find(|c| c.key == slot.key).and_then(|c| c.percent);
        out.push(Item { label: slot.name.clone(), short: short_label(&slot.name), value });
    }
    out
}

pub fn value_text(v: Option<u8>) -> String {
    match v {
        Some(p) => format!("{:>3}%", p.min(100)),
        None => format!("{:>w$}", "--", w = VALUE_COLS),
    }
}

pub fn short_label(name: &str) -> String {
    let (base, mark) = match name.find('#') {
        Some(i) => name.split_at(i),
        None => (name, ""),
    };
    let digits: String = base.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        format!("{}{mark}", base.chars().take(3).collect::<String>())
    } else {
        format!("{digits}{mark}")
    }
}

fn label_of(rung: Rung, it: &Item) -> &str {
    match rung {
        Rung::Wide | Rung::Tight => &it.label,
        Rung::Short => &it.short,
        Rung::Bare => "",
    }
}

fn gap(rung: Rung) -> usize {
    match rung {
        Rung::Wide => 2,
        _ => 1,
    }
}

fn cell_cols(form: Form, rung: Rung, label: usize) -> usize {
    match rung {
        Rung::Bare => VALUE_COLS,
        _ if form.two() => label.max(VALUE_COLS),
        _ => label + 1 + VALUE_COLS,
    }
}

fn widths(form: Form, rung: Rung, its: &[Item]) -> Vec<usize> {
    its.iter().map(|it| cell_cols(form, rung, ui::width(label_of(rung, it)))).collect()
}

fn total(form: Form, rung: Rung, cols: &[usize]) -> usize {
    if form.stack() {
        cols.iter().copied().max().unwrap_or(0)
    } else {
        band_width(cols, rung)
    }
}

pub fn width_of(form: Form, rung: Rung, slots: &Slots) -> usize {
    let its = items(&BarInput::default(), slots);
    total(form, rung, &widths(form, rung, &its))
}

fn fits(width: usize, room: Room) -> bool {
    let neighbour = if room.keep == 0 { 0 } else { 1 + room.keep };
    width + neighbour + room.tail <= room.cols
}

pub fn rung_for(form: Form, slots: &Slots, room: Room) -> Option<Rung> {
    form.rungs().iter().copied().find(|&r| fits(width_of(form, r, slots), room))
}

struct Plan {
    rung: Rung,
    fitting: bool,
    cols: Vec<usize>,
    bands: Vec<(usize, usize)>,
    clipped: bool,
}

fn band_width(cols: &[usize], rung: Rung) -> usize {
    LEAD + cols.iter().sum::<usize>() + gap(rung) * cols.len().saturating_sub(1)
}

fn pack(cols: &[usize], rung: Rung, free: usize) -> Vec<(usize, usize)> {
    let mut bands = vec![];
    let mut start = 0;
    for end in 1..=cols.len() {
        if end - start > 1 && band_width(&cols[start..end], rung) > free {
            bands.push((start, end - 1));
            start = end - 1;
        }
    }
    bands.push((start, cols.len()));
    bands
}

fn plan(form: Form, slots: &Slots, room: Room) -> Plan {
    let fitting = rung_for(form, slots, room);
    let rung = fitting.unwrap_or(form.wrap_rung());
    let cols = widths(form, rung, &items(&BarInput::default(), slots));
    let free = room.free();
    let whole = total(form, rung, &cols);
    let widest = cols.iter().copied().max().unwrap_or(0);
    let one = fitting.is_some() || form.stack() || whole <= free || LEAD + widest > free;
    let bands = if one { vec![(0, cols.len())] } else { pack(&cols, rung, free) };
    Plan { rung, fitting: fitting.is_some(), clipped: one && whole > free, cols, bands }
}

pub fn rows_for(form: Form, slots: &Slots, room: Room) -> usize {
    if form.stack() {
        return slots.cells();
    }
    plan(form, slots, room).bands.len() * form.per_band()
}

fn value_run(row: usize, x: usize, v: Option<u8>) -> Run {
    Run { row, x, text: value_text(v), tone: if v.is_some() { Tone::Value } else { Tone::Missing } }
}

fn stack_runs(its: &[Item], rung: Rung, width: usize) -> Vec<Run> {
    let mut runs = vec![];
    for (i, it) in its.iter().enumerate() {
        let label = label_of(rung, it);
        if !label.is_empty() {
            runs.push(Run { row: i, x: 0, text: label.into(), tone: Tone::Label });
        }
        runs.push(value_run(i, width - VALUE_COLS, it.value));
    }
    runs
}

fn band_runs(its: &[Item], cols: &[usize], form: Form, rung: Rung, row0: usize, x0: usize, runs: &mut Vec<Run>) {
    let value_row = row0 + usize::from(form.two());
    let mut x = x0 + LEAD;
    for (i, (it, &w)) in its.iter().zip(cols).enumerate() {
        let label = label_of(rung, it);
        let lw = ui::width(label);
        if i > 0 {
            if rung == Rung::Bare {
                runs.push(Run { row: value_row, x, text: BARE_SEP.into(), tone: Tone::Sep });
            }
            x += gap(rung);
        }
        if !label.is_empty() {
            let lx = if form.two() { x + w - lw } else { x };
            runs.push(Run { row: row0, x: lx, text: label.into(), tone: Tone::Label });
        }
        runs.push(value_run(value_row, x + w - VALUE_COLS, it.value));
        x += w;
    }
}

pub fn lay(input: &BarInput, slots: &Slots, room: Room, form: Form, side: Side) -> Bar {
    let p = plan(form, slots, room);
    let rung = p.rung;
    let its = items(input, slots);
    let mut runs = vec![];
    let (mut width, rows) = if form.stack() {
        let width = total(form, rung, &p.cols);
        runs = stack_runs(&its, rung, width);
        (width, slots.cells())
    } else {
        let width = p.bands.iter().map(|&(a, z)| band_width(&p.cols[a..z], rung)).max().unwrap_or(LEAD);
        for (b, &(a, z)) in p.bands.iter().enumerate() {
            let x0 = match side {
                Side::Right => width - band_width(&p.cols[a..z], rung),
                Side::Left => 0,
            };
            band_runs(&its[a..z], &p.cols[a..z], form, rung, b * form.per_band(), x0, &mut runs);
        }
        (width, p.bands.len() * form.per_band())
    };
    let free = room.free();
    if p.clipped {
        let edge = free.saturating_sub(1);
        runs.retain(|r| r.x + ui::width(&r.text) <= edge);
        if free > 0 {
            for row in 0..rows {
                runs.push(Run { row, x: edge, text: CLIP_MARK.into(), tone: Tone::Sep });
            }
        }
        width = free;
    }
    let x0 = match side {
        Side::Right => free - width,
        Side::Left => 0,
    };
    Bar {
        #[cfg(test)]
        form,
        #[cfg(test)]
        rung,
        side,
        x0,
        width,
        rows,
        runs,
        yielded: !p.fitting && room.keep > 0,
        #[cfg(test)]
        clipped: p.clipped,
        room,
    }
}

pub fn tone_colour(tone: Tone, g: Greys) -> Rgb {
    match tone {
        Tone::Value => g.normal,
        Tone::Label | Tone::Missing | Tone::Sep => g.dim,
    }
}

impl Bar {
    pub fn place(&self) -> Option<(usize, usize)> {
        if self.room.keep == 0 || self.yielded {
            return None;
        }
        Some(match self.side {
            Side::Right => (0, self.x0),
            Side::Left => (self.x0 + self.width, self.room.free()),
        })
    }

    #[cfg(test)]
    pub fn span(&self) -> (usize, usize) {
        (self.x0, self.x0 + self.width)
    }

    pub fn row_text(&self, row: usize) -> String {
        let mut cells = vec![' '; self.width];
        for r in self.runs.iter().filter(|r| r.row == row) {
            for (i, c) in r.text.chars().enumerate() {
                if let Some(dst) = cells.get_mut(r.x + i) {
                    *dst = c;
                }
            }
        }
        cells.into_iter().collect()
    }

    #[cfg(test)]
    pub fn values(&self) -> usize {
        self.runs.iter().filter(|r| matches!(r.tone, Tone::Value | Tone::Missing)).count()
    }

    pub fn paint(&self, row: usize, cells: &mut [Cell], g: Greys, bg: Rgb) {
        let end = (self.x0 + self.width).min(cells.len());
        let Some(own) = cells.get_mut(self.x0..end) else { return };
        for c in own.iter_mut() {
            *c = ui::blank(g.dim, bg);
        }
        for r in self.runs.iter().filter(|r| r.row == row) {
            ui::put(own, r.x, &r.text, tone_colour(r.tone, g), bg, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_core::theme::Theme;

    const SIDES: [Side; 2] = [Side::Right, Side::Left];

    const IGPU: &str = "0000:c5:00.0";
    const ARC: &str = "0000:03:00.0";
    const RADEON: &str = "0000:07:00.0";
    const SECOND: &str = "0000:08:00.0";

    fn kdh02(cpu: Option<u8>, ram: Option<u8>, a: Option<u8>, b: Option<u8>, c: Option<u8>) -> BarInput {
        BarInput {
            cpu,
            ram,
            gpus: vec![Card::new(IGPU, "780M", a), Card::new(ARC, "B580", b), Card::new(RADEON, "7800", c)],
        }
    }

    fn sample() -> BarInput {
        kdh02(Some(12), Some(48), Some(3), Some(71), None)
    }

    fn shape(b: &Bar) -> Vec<(usize, usize, usize, Tone)> {
        b.runs
            .iter()
            .map(|r| {
                let tone = if r.tone == Tone::Missing { Tone::Value } else { r.tone };
                (r.row, r.x, ui::width(&r.text), tone)
            })
            .collect()
    }

    fn frame(b: &Bar) -> (usize, usize, Rung, usize, bool, Option<(usize, usize)>) {
        (b.x0, b.width, b.rung, b.rows, b.yielded, b.place())
    }

    #[test]
    fn values_are_four_columns_right_aligned() {
        assert_eq!(value_text(Some(100)), "100%");
        assert_eq!(value_text(Some(12)), " 12%");
        assert_eq!(value_text(Some(3)), "  3%");
        assert_eq!(value_text(Some(0)), "  0%");
        assert_eq!(value_text(Some(250)), "100%");
        assert_eq!(value_text(None), "  --");
    }

    #[test]
    fn the_one_line_form_reads_like_taskbar_usage() {
        let input = sample();
        let slots = Slots::freeze(&input);
        for side in SIDES {
            let b = lay(&input, &slots, Room::row(200), Form::One, side);
            assert_eq!(b.rung, Rung::Wide);
            assert_eq!(b.row_text(0), " CPU  12%  RAM  48%  780M   3%  B580  71%  7800   --");
            assert_eq!(b.width, 52);
            assert!(!b.yielded && !b.clipped);
        }
    }

    #[test]
    fn the_side_sets_the_place_and_the_neighbour() {
        let input = sample();
        let slots = Slots::freeze(&input);
        let right = lay(&input, &slots, Room::row(160), Form::One, Side::Right);
        assert_eq!(right.span(), (106, 158));
        assert_eq!(right.place(), Some((0, 106)));
        let left = lay(&input, &slots, Room::row(160), Form::One, Side::Left);
        assert_eq!(left.span(), (0, 52));
        assert_eq!(left.place(), Some((52, 158)));
        assert_eq!(right.runs, left.runs);
        let merged = Room { cols: 120, keep: HINT_MIN, tail: 4 };
        let r = lay(&input, &slots, merged, Form::One, Side::Right);
        assert_eq!((r.span(), r.place()), ((64, 116), Some((0, 64))));
        let l = lay(&input, &slots, merged, Form::One, Side::Left);
        assert_eq!((l.span(), l.place()), ((0, 52), Some((52, 116))));
        let strip = lay(&input, &slots, Room::alone(11), Form::Stack, Side::Left);
        assert_eq!((strip.span(), strip.place()), ((0, 9), None));
        let side = lay(&input, &slots, Room { cols: 41, keep: 0, tail: GEAR_TAIL }, Form::Two, Side::Right);
        assert_eq!((side.span(), side.place()), ((10, 39), None));
    }

    #[test]
    fn painting_stays_inside_the_span() {
        let t = Theme::default();
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let input = sample();
        let slots = Slots::freeze(&input);
        for side in SIDES {
            let b = lay(&input, &slots, Room::row(90), Form::One, side);
            let mut row = vec![Cell::default(); 90];
            b.paint(0, &mut row, g, g.bg);
            let (a, z) = b.span();
            for (x, c) in row.iter().enumerate() {
                assert_eq!(c.fg.is_some(), (a..z).contains(&x), "{side:?} column {x}");
            }
            let text: String =
                row[a..z].iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
            assert_eq!(text, b.row_text(0));
        }
    }

    #[test]
    fn the_two_line_form_puts_names_over_values() {
        let input = sample();
        let slots = Slots::freeze(&input);
        let b = lay(&input, &slots, Room::row(200), Form::Two, Side::Right);
        assert_eq!(b.rows, 2);
        assert_eq!(b.row_text(0), "  CPU   RAM  780M  B580  7800");
        assert_eq!(b.row_text(1), "  12%   48%    3%   71%    --");
        assert_eq!(b.width, 29);
        let long = BarInput { gpus: vec![Card::new(SECOND, "7800#2", Some(5))], ..sample() };
        let b = lay(&long, &Slots::freeze(&long), Room::row(200), Form::Two, Side::Left);
        assert_eq!(b.row_text(0), "  CPU   RAM  7800#2");
        assert_eq!(b.row_text(1), "  12%   48%      5%");
    }

    #[test]
    fn widths_never_follow_values() {
        let slots = Slots::freeze(&sample());
        let inputs = [
            kdh02(Some(0), Some(0), Some(0), Some(0), Some(0)),
            kdh02(Some(100), Some(100), Some(100), Some(100), Some(100)),
            kdh02(None, None, None, None, None),
            kdh02(Some(5), None, Some(100), Some(42), Some(9)),
            BarInput::default(),
        ];
        for side in SIDES {
            for form in [Form::One, Form::Two, Form::Stack] {
                for cols in [0, 10, 24, 27, 30, 45, 51, 52, 60, 68, 69, 74, 75, 78, 79, 120, 250] {
                    let r = if form == Form::Stack { Room::alone(cols) } else { Room::row(cols) };
                    let first = lay(&inputs[0], &slots, r, form, side);
                    for input in &inputs[1..] {
                        let b = lay(input, &slots, r, form, side);
                        assert_eq!(frame(&b), frame(&first), "{side:?} {form:?} {cols} {input:?}");
                        assert_eq!(shape(&b), shape(&first), "{side:?} {form:?} {cols} {input:?}");
                        for y in 0..b.rows {
                            assert_eq!(ui::width(&b.row_text(y)), first.width);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_ladder_steps_down_by_window_width_only() {
        let slots = Slots::freeze(&sample());
        assert_eq!(width_of(Form::One, Rung::Wide, &slots), 52);
        assert_eq!(width_of(Form::One, Rung::Tight, &slots), 48);
        assert_eq!(width_of(Form::One, Rung::Short, &slots), 42);
        assert_eq!(width_of(Form::One, Rung::Bare, &slots), 25);
        for side in SIDES {
            let at = |cols| lay(&sample(), &slots, Room::row(cols), Form::One, side);
            for (cols, rung, yielded) in [
                (200, Rung::Wide, false),
                (79, Rung::Wide, false),
                (78, Rung::Tight, false),
                (75, Rung::Tight, false),
                (74, Rung::Short, false),
                (69, Rung::Short, false),
                (68, Rung::Bare, false),
                (52, Rung::Bare, false),
                (51, Rung::Bare, true),
                (27, Rung::Bare, true),
            ] {
                let b = at(cols);
                assert_eq!((b.rung, b.yielded, b.clipped), (rung, yielded, false), "{side:?} {cols} columns");
                assert_eq!(b.values(), 5, "{side:?} {cols} columns: every card has its cell");
                assert!(b.x0 + b.width + GEAR_TAIL <= cols, "{side:?} {cols}: the gear's columns stay free");
                if let Some((a, z)) = b.place() {
                    assert!(z - a > HINT_MIN, "{side:?} {cols}: the hint place keeps its minimum");
                }
            }
            assert_eq!(at(72).row_text(0), " C  12% R  48% 780   3% 580  71% 7800   --");
            assert_eq!(at(60).row_text(0), "  12%│ 48%│  3%│ 71%│  --");
            let tiny = at(26);
            assert!(!tiny.clipped && tiny.yielded);
            assert_eq!((tiny.rows, tiny.width, tiny.values()), (2, 20, 5), "{side:?}: a second row, no card cut");
            assert_eq!(tiny.row_text(0), "  12%│ 48%│  3%│ 71%");
            let last = if side == Side::Right {
                format!("{}  --", " ".repeat(16))
            } else {
                format!("   --{}", " ".repeat(15))
            };
            assert_eq!(tiny.row_text(1), last);
            let cut = at(6);
            assert!(cut.clipped && cut.rows == 1, "{side:?}: only a row narrower than one cell cuts");
        }
    }

    fn six() -> BarInput {
        BarInput {
            gpus: vec![
                Card::new(IGPU, "780M", Some(3)),
                Card::new(ARC, "B580", Some(71)),
                Card::new(RADEON, "7800", None),
                Card::new("0000:09:00.0", "A770", Some(5)),
                Card::new("0000:0a:00.0", "4090", Some(88)),
                Card::new("0000:00:02.0", "620", Some(2)),
            ],
            ..sample()
        }
    }

    #[test]
    fn the_sidebar_block_wraps_into_more_lines_instead_of_dropping_a_card() {
        let input = six();
        let slots = Slots::freeze(&input);
        let room = Room { cols: 41, keep: 0, tail: GEAR_TAIL };
        let right = lay(&input, &slots, room, Form::Two, Side::Right);
        assert_eq!((right.rung, right.rows, right.values(), right.clipped), (Rung::Wide, 4, 8, false));
        assert_eq!(rows_for(Form::Two, &slots, room), 4);
        assert_eq!(right.row_text(0), "  CPU   RAM  780M  B580  7800  A770");
        assert_eq!(right.row_text(1), "  12%   48%    3%   71%    --    5%");
        assert_eq!(right.row_text(2), format!("{}4090   620", " ".repeat(25)));
        assert_eq!(right.row_text(3), format!("{} 88%    2%", " ".repeat(25)));
        assert_eq!(right.x0 + right.width, 39, "the block keeps the ⚙'s 2 columns");
        let left = lay(&input, &slots, room, Form::Two, Side::Left);
        assert_eq!(left.row_text(2), format!(" 4090   620{}", " ".repeat(24)));
        let three = lay(&sample(), &Slots::freeze(&sample()), room, Form::Two, Side::Right);
        assert_eq!((three.rows, three.width, three.span()), (2, 29, (10, 39)));
    }

    #[test]
    fn no_width_drops_a_card() {
        for input in [sample(), six(), BarInput { gpus: vec![], ..sample() }] {
            let slots = Slots::freeze(&input);
            for side in SIDES {
                for form in [Form::One, Form::Two] {
                    for cols in 8..260 {
                        let room =
                            if form == Form::Two { Room { cols, keep: 0, tail: GEAR_TAIL } } else { Room::row(cols) };
                        let b = lay(&input, &slots, room, form, side);
                        let what = format!("{side:?} {form:?} {cols}");
                        assert_eq!(b.rows, rows_for(form, &slots, room), "{what}");
                        assert!(!b.clipped, "{what}: a card cut");
                        assert_eq!(b.values(), slots.cells(), "{what}: every card has its cell");
                        assert!(b.x0 + b.width <= room.free(), "{what}");
                        for y in 0..b.rows {
                            assert_eq!(ui::width(&b.row_text(y)), b.width, "{what}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn short_labels_keep_the_digits() {
        for (name, short) in [
            ("780M", "780"),
            ("B580", "580"),
            ("7800", "7800"),
            ("620", "620"),
            ("140V", "140"),
            ("7800#2", "7800#2"),
            ("Xe", "Xe"),
            ("Arc", "Arc"),
            ("GPU", "GPU"),
        ] {
            assert_eq!(short_label(name), short, "{name}");
        }
    }

    #[test]
    fn the_stack_fits_the_strip() {
        let input = sample();
        let slots = Slots::freeze(&input);
        let b = lay(&input, &slots, Room::alone(11), Form::Stack, Side::Left);
        assert_eq!((b.rung, b.rows, b.width), (Rung::Wide, 5, 9));
        assert_eq!(b.row_text(0), "CPU   12%");
        assert_eq!(b.row_text(2), "780M   3%");
        assert_eq!(b.row_text(4), "7800   --");
        let floor = lay(&input, &slots, Room::alone(9), Form::Stack, Side::Left);
        assert_eq!((floor.rung, floor.width, floor.clipped), (Rung::Wide, 9, false));
        let short =
            BarInput { gpus: vec![Card::new("a", "A770", Some(1)), Card::new("b", "140V", Some(2))], ..sample() };
        let b = lay(&short, &Slots::freeze(&short), Room::alone(8), Form::Stack, Side::Left);
        assert_eq!((b.rung, b.width, b.values()), (Rung::Short, 8, 4));
        let bare = lay(&input, &slots, Room::alone(8), Form::Stack, Side::Left);
        assert_eq!((bare.rung, bare.width, bare.values(), bare.clipped), (Rung::Bare, 4, 5, false));
        assert_eq!(bare.row_text(4), "  --");
        let cut = lay(&input, &slots, Room::alone(3), Form::Stack, Side::Left);
        assert!(cut.clipped && cut.width == 3);
    }

    #[test]
    fn greys_only_even_at_full_load() {
        let t = Theme::default();
        let g = Greys::new(t.foreground, t.background, &t.palette);
        let full = kdh02(Some(100), Some(99), Some(100), Some(96), Some(100));
        let slots = Slots::freeze(&full);
        for side in SIDES {
            for form in [Form::One, Form::Two] {
                let b = lay(&full, &slots, Room::row(120), form, side);
                for y in 0..b.rows {
                    let mut row = vec![Cell::default(); 120];
                    b.paint(y, &mut row, g, g.bg);
                    for c in &row[b.x0..b.x0 + b.width] {
                        let fg = c.fg.unwrap_or(g.normal);
                        assert!(fg == g.dim || fg == g.normal, "{side:?} {form:?} {:?} {fg:?}", c.text);
                        assert!(fg != g.wait && fg != g.ask);
                    }
                }
            }
        }
        assert_eq!(tone_colour(Tone::Missing, g), g.dim);
        assert_eq!(tone_colour(Tone::Value, g), g.normal);
    }

    #[test]
    fn an_unplugged_card_keeps_its_slot_until_the_next_act() {
        let before = sample();
        let slots = Slots::freeze(&before);
        for side in SIDES {
            let was = lay(&before, &slots, Room::row(120), Form::One, side);
            let after = BarInput {
                gpus: vec![Card::new(IGPU, "780M", Some(4)), Card::new(RADEON, "7800", Some(8))],
                ..before.clone()
            };
            let now = lay(&after, &slots, Room::row(120), Form::One, side);
            assert_eq!(shape(&now), shape(&was));
            assert_eq!(frame(&now), frame(&was));
            assert_eq!(now.row_text(0), " CPU  12%  RAM  48%  780M   4%  B580   --  7800   8%");
            assert_eq!(slots.unshown(&after), 0);
            let acted = Slots::freeze(&after);
            let next = lay(&after, &acted, Room::row(120), Form::One, side);
            assert_eq!(next.row_text(0), " CPU  12%  RAM  48%  780M   4%  7800   8%");
            assert!(next.width < was.width);
        }
    }

    #[test]
    fn a_plugged_card_waits_for_the_next_act() {
        let before = sample();
        let slots = Slots::freeze(&before);
        for side in SIDES {
            let was = lay(&before, &slots, Room::row(120), Form::One, side);
            let mut after = before.clone();
            after.gpus.insert(1, Card::new("0000:02:00.0", "A770", Some(30)));
            let now = lay(&after, &slots, Room::row(120), Form::One, side);
            assert_eq!(shape(&now), shape(&was));
            assert_eq!(frame(&now), frame(&was));
            assert!(!now.row_text(0).contains("A770"));
            assert_eq!(slots.unshown(&after), 1);
            let acted = Slots::freeze(&after);
            assert_eq!(acted.names(), ["780M", "A770", "B580", "7800"]);
            let next = lay(&after, &acted, Room::row(120), Form::One, side);
            assert_eq!(next.row_text(0), " CPU  12%  RAM  48%  780M   3%  A770  30%  B580  71%  7800   --");
            assert_eq!(next.values(), 6);
            assert_eq!(acted.unshown(&after), 0);
        }
    }

    #[test]
    fn the_rung_depends_on_the_frozen_slots_not_on_the_input() {
        let slots = Slots::freeze(&sample());
        let more = BarInput {
            gpus: vec![
                Card::new(IGPU, "780M", None),
                Card::new("0000:02:00.0", "A770", None),
                Card::new(ARC, "B580", None),
                Card::new(RADEON, "7800", None),
            ],
            ..sample()
        };
        for side in SIDES {
            for cols in 20..130 {
                let a = lay(&sample(), &slots, Room::row(cols), Form::One, side);
                let b = lay(&more, &slots, Room::row(cols), Form::One, side);
                assert_eq!(frame(&a), frame(&b), "{side:?} {cols}");
            }
        }
    }

    #[test]
    fn two_cards_of_one_model_keep_their_own_cells() {
        let numbered = BarInput {
            gpus: vec![Card::new(RADEON, "7800#1", Some(1)), Card::new(SECOND, "7800#2", Some(2))],
            ..sample()
        };
        let slots = Slots::freeze(&numbered);
        assert_eq!((slots.cells(), slots.names()), (4, vec!["7800#1", "7800#2"]));
        let same =
            BarInput { gpus: vec![Card::new(RADEON, "7800", Some(1)), Card::new(SECOND, "7800", Some(2))], ..sample() };
        let slots = Slots::freeze(&same);
        assert_eq!(slots.cells(), 4);
        let b = lay(&same, &slots, Room::row(120), Form::One, Side::Right);
        assert_eq!(b.row_text(0), " CPU  12%  RAM  48%  7800   1%  7800   2%");
        let twice =
            BarInput { gpus: vec![Card::new(RADEON, "7800", Some(1)), Card::new(RADEON, "7800", Some(2))], ..sample() };
        assert_eq!(Slots::freeze(&twice).cells(), 3);
    }

    #[test]
    fn a_card_renamed_by_a_plug_or_an_unplug_keeps_its_value() {
        let before = sample();
        let slots = Slots::freeze(&before);
        let mut plugged = before.clone();
        plugged.gpus[2].name = "7800#1".into();
        plugged.gpus.push(Card::new(SECOND, "7800#2", Some(40)));
        for side in SIDES {
            let was = lay(&before, &slots, Room::row(120), Form::One, side);
            let now = lay(&plugged, &slots, Room::row(120), Form::One, side);
            assert_eq!((frame(&now), shape(&now)), (frame(&was), shape(&was)));
            let mut readable = plugged.clone();
            readable.gpus[2].percent = Some(9);
            let read = lay(&readable, &slots, Room::row(120), Form::One, side);
            assert_eq!(read.row_text(0), " CPU  12%  RAM  48%  780M   3%  B580  71%  7800   9%");
        }
        assert_eq!(slots.unshown(&plugged), 1);
        let pair = BarInput {
            gpus: vec![Card::new(RADEON, "7800#1", Some(5)), Card::new(SECOND, "7800#2", Some(6))],
            ..sample()
        };
        let slots = Slots::freeze(&pair);
        let left = BarInput { gpus: vec![Card::new(SECOND, "7800", Some(6))], ..sample() };
        for side in SIDES {
            let was = lay(&pair, &slots, Room::row(120), Form::One, side);
            let now = lay(&left, &slots, Room::row(120), Form::One, side);
            assert_eq!((frame(&now), shape(&now)), (frame(&was), shape(&was)));
            assert_eq!(now.row_text(0), " CPU  12%  RAM  48%  7800#1   --  7800#2   6%");
        }
        assert_eq!(slots.unshown(&left), 0);
        let acted = Slots::freeze(&left);
        assert_eq!(acted.names(), ["7800"]);
    }

    #[test]
    fn the_first_sample_settles_the_slots_and_later_ones_wait_for_an_act() {
        let mut slots = Slots::default();
        assert!(!slots.settled());
        assert_eq!(slots.cells(), 2);
        assert!(slots.settle(&sample()));
        assert!(slots.settled());
        assert_eq!(slots.names(), ["780M", "B580", "7800"]);
        let mut more = sample();
        more.gpus.push(Card::new(SECOND, "A770", Some(1)));
        assert!(!slots.settle(&more));
        assert_eq!((slots.cells(), slots.unshown(&more)), (5, 1));
        let mut none = Slots::default();
        assert!(none.settle(&BarInput { gpus: vec![], ..sample() }));
        assert!(!none.settle(&sample()));
        assert_eq!((none.cells(), none.unshown(&sample())), (2, 3));
    }

    #[test]
    fn a_measured_sample_becomes_the_bars_input_field_for_field() {
        use crate::sysusage::{Gpu, Sample};
        let gpu = |key: &str, name: &str, percent| Gpu { key: key.into(), name: name.into(), percent };
        let measured = Sample {
            cpu: Some(12),
            ram: Some(48),
            gpus: vec![gpu(IGPU, "780M", Some(3)), gpu(ARC, "B580", Some(71)), gpu(RADEON, "7800", None)],
        };
        assert_eq!(BarInput::from(&measured), sample());
        assert_eq!(BarInput::from(&Sample { cpu: None, ram: None, gpus: vec![] }), BarInput::default());
    }
}

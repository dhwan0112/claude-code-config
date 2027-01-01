use haetty_proto::wire::Attention;

use crate::panes::TabId;
use crate::ui::TabView;

pub const MIN: usize = 6;
pub const DEFAULT_MAX: usize = 60;
pub const MAX_LOW: usize = 12;
pub const MAX_HIGH: usize = 120;
pub const HINT: &str = " /clear";
pub const MARK: usize = 2;
pub const HOST_CUT: usize = 5;
pub const STEP: usize = 4;

pub fn cells(s: &str) -> usize {
    crate::ui::width(s)
}

pub fn attention_shown(attention: Attention, active: bool) -> bool {
    !active && matches!(attention, Attention::Wait | Attention::Ask)
}

pub fn marks(t: &TabView, active: bool) -> usize {
    let attention = attention_shown(t.attention, active);
    [t.observed, t.mail, t.console_host, attention].iter().filter(|m| **m).count() * MARK
}

pub fn lead(t: &TabView) -> Option<String> {
    t.program.filter(|p| *p != t.name).map(|p| format!("{p} "))
}

pub fn natural(t: &TabView, index: usize, active: bool) -> usize {
    let number = cells(&(index + 1).to_string()) + 1;
    let host = t.host.as_deref().map_or(0, |h| 1 + cells(h));
    let hint = if t.clear { cells(HINT) } else { 0 };
    let lead = lead(t).map_or(0, |l| cells(&l));
    let attention = if lead > 0 && !attention_shown(t.attention, active) { MARK } else { 0 };
    1 + number + marks(t, active) + attention + lead + cells(t.name) + host + hint + 1
}

pub fn needs(tabs: &[TabView], active: usize) -> Vec<usize> {
    tabs.iter().enumerate().map(|(i, t)| natural(t, i, i == active)).collect()
}

pub fn host_cells(host: usize, room: usize) -> usize {
    if host <= room {
        host
    } else if room >= HOST_CUT {
        room
    } else {
        0
    }
}

pub fn clamp_max(max: usize) -> usize {
    max.clamp(MAX_LOW, MAX_HIGH)
}

pub fn layout(needs: &[usize], cols: usize, max: usize, fixed: &[Option<u16>]) -> Vec<usize> {
    let max = max.max(MIN);
    let top = cols.max(MIN);
    let pinned = |i: usize| fixed.get(i).copied().flatten();
    let want: Vec<usize> = needs
        .iter()
        .enumerate()
        .map(|(i, &n)| match pinned(i) {
            Some(w) => (w as usize).clamp(MIN, top),
            None => n.clamp(MIN, max),
        })
        .collect();
    if want.iter().sum::<usize>() <= cols {
        return want;
    }
    let (held, free): (Vec<usize>, Vec<usize>) = (0..want.len()).partition(|&i| pinned(i).is_some());
    let mut out = want;
    let held_sum: usize = held.iter().map(|&i| out[i]).sum();
    let room = cols.saturating_sub(held_sum);
    if held_sum <= cols && free.len() * MIN <= room {
        fill(&mut out, &free, room);
        return out;
    }
    for &i in &free {
        out[i] = MIN;
    }
    let room = cols.saturating_sub(free.len() * MIN);
    if held.len() * MIN <= room {
        fill(&mut out, &held, room);
    } else {
        for &i in &held {
            out[i] = MIN;
        }
    }
    out
}

fn fill(out: &mut [usize], idx: &[usize], room: usize) {
    let sum_at = |c: usize, out: &[usize]| idx.iter().map(|&i| out[i].min(c)).sum::<usize>();
    if sum_at(usize::MAX, out) <= room {
        return;
    }
    let (mut lo, mut hi) = (MIN, idx.iter().map(|&i| out[i]).max().unwrap_or(MIN));
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if sum_at(mid, out) <= room {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let left = room - sum_at(lo, out);
    let mut capped: Vec<usize> = idx.iter().copied().filter(|&i| out[i] > lo).collect();
    capped.sort_by_key(|&i| out[i]);
    for (k, &i) in capped.iter().enumerate() {
        out[i] = lo + usize::from(k < left);
    }
}

pub fn tab_at(widths: &[usize], col: usize) -> Option<usize> {
    let mut x = 0;
    for (i, &w) in widths.iter().enumerate() {
        if col < x + w {
            return Some(i);
        }
        x += w;
    }
    None
}

pub fn boundary_at(widths: &[usize], col: usize) -> Option<usize> {
    let mut end = 0;
    for (i, &w) in widths.iter().enumerate() {
        end += w;
        if w > 0 && (col + 1 == end || col == end) {
            return Some(i);
        }
    }
    None
}

pub fn grip(widths: &[usize], span: usize, col: usize) -> Option<usize> {
    if col >= span {
        return None;
    }
    boundary_at(widths, col)
}

pub fn manual(w: usize, span: usize) -> u16 {
    w.clamp(MIN, span.max(MIN)).min(u16::MAX as usize) as u16
}

pub fn dragged(base: usize, from_x: f64, x: f64, cell: f64, span: usize) -> u16 {
    let moved = if cell > 0.0 { ((x - from_x) / cell).round() } else { 0.0 };
    let moved = moved.clamp(-(span.max(base) as f64), span as f64) as i64;
    manual((base as i64 + moved).max(0) as usize, span)
}

pub fn stepped(shown: usize, wider: bool, span: usize) -> u16 {
    manual(if wider { shown + STEP } else { shown.saturating_sub(STEP) }, span)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub ids: Vec<TabId>,
    pub names: Vec<Option<String>>,
    pub observed: Vec<bool>,
    pub programs: Vec<Option<&'static str>>,
    pub fixed: Vec<Option<u16>>,
    pub span: usize,
    pub max: usize,
}

#[derive(Debug, Default)]
pub struct Memo {
    shape: Option<Shape>,
    active: Option<TabId>,
    needs: Vec<usize>,
    widths: Vec<usize>,
}

impl Memo {
    pub fn update(&mut self, shape: Shape, active: Option<TabId>, fresh: &[usize]) -> &[usize] {
        if self.shape.as_ref() != Some(&shape) || self.needs.len() != fresh.len() {
            self.needs = fresh.to_vec();
        } else if self.active != active {
            for (n, f) in self.needs.iter_mut().zip(fresh) {
                *n = (*n).max(*f);
            }
        }
        self.active = active;
        self.widths = layout(&self.needs, shape.span, shape.max, &shape.fixed);
        self.shape = Some(shape);
        &self.widths
    }

    pub fn clear(&mut self) {
        *self = Memo::default();
    }

    pub fn widths(&self) -> &[usize] {
        &self.widths
    }
}

#[cfg(test)]
pub fn auto(tabs: &[TabView], active: usize, cols: usize) -> Vec<usize> {
    layout(&needs(tabs, active), cols, DEFAULT_MAX, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_that_starts_later_gets_room_for_its_name_and_gives_it_back() {
        let (mut m, plain) = (Memo::default(), tv("zsh"));
        let mut agy = tv("zsh");
        agy.program = Some("agy");
        let s = shape(&[1], 80);
        let running = Shape { programs: vec![agy.program], ..s.clone() };
        let (short, long) = (natural(&plain, 0, true), natural(&agy, 0, true));
        assert!(long > short);
        assert_eq!(m.update(s.clone(), Some(1), &[short]), [short]);
        assert_eq!(m.update(running, Some(1), &[long]), [long], "agy started in a tab that was open");
        assert_eq!(m.update(s, Some(1), &[short]), [short], "agy ended");
    }

    #[test]
    fn a_tab_with_a_program_label_keeps_its_width_when_the_program_waits() {
        let mut t = tv("zsh");
        t.program = Some("agy");
        let working = natural(&t, 1, false);
        t.attention = Attention::Wait;
        assert_eq!(natural(&t, 1, false), working, "the mark has its room before it comes");
        assert_eq!(natural(&t, 1, true), working);
        t.program = None;
        assert_eq!(natural(&t, 1, false), natural(&tv("zsh"), 1, false) + MARK, "without a label as before");
    }

    fn tv(name: &str) -> TabView<'_> {
        TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        }
    }

    fn shape(ids: &[TabId], span: usize) -> Shape {
        Shape {
            ids: ids.to_vec(),
            names: vec![None; ids.len()],
            observed: vec![false; ids.len()],
            programs: vec![None; ids.len()],
            fixed: vec![None; ids.len()],
            span,
            max: DEFAULT_MAX,
        }
    }

    #[test]
    fn the_natural_width_counts_pads_number_marks_name_host_and_hint() {
        assert_eq!(natural(&tv("zsh"), 0, false), 1 + 2 + 3 + 1);
        assert_eq!(natural(&tv("zsh"), 9, false), 1 + 3 + 3 + 1, "two digits");
        let mut t = tv("vim");
        t.observed = true;
        t.mail = true;
        t.console_host = true;
        t.attention = Attention::Ask;
        assert_eq!(natural(&t, 0, false), 1 + 2 + 8 + 3 + 1);
        t = tv("kim@pauli: ~/src");
        t.host = Some("pauli ts".into());
        t.clear = true;
        assert_eq!(natural(&t, 0, false), 1 + 2 + 16 + 9 + 7 + 1);
    }

    #[test]
    fn wide_characters_count_two_cells() {
        assert_eq!(cells("한글"), 4);
        assert_eq!(cells("탭 폭"), 5);
        assert_eq!(cells("a\u{301}"), 2, "a zero-width mark still takes the cell put() draws it in");
        assert_eq!(natural(&tv("한국어 이름"), 0, false), 1 + 2 + 11 + 1);
    }

    #[test]
    fn one_tab_gets_its_natural_width_and_the_rest_stays_empty() {
        assert_eq!(layout(&[12], 100, DEFAULT_MAX, &[]), vec![12]);
    }

    #[test]
    fn two_tabs_with_room_get_their_own_widths() {
        let tabs = [tv("zsh"), tv("a longer name of a tab")];
        assert_eq!(auto(&tabs, 0, 120), vec![7, 26]);
    }

    #[test]
    fn six_tabs_that_fit_are_not_stretched() {
        let tabs = [tv("a"), tv("bb"), tv("ccc"), tv("claude"), tv("cargo build"), tv("vim")];
        let w = auto(&tabs, 0, 120);
        assert_eq!(w, vec![6, 6, 7, 10, 15, 7]);
        assert!(w.iter().sum::<usize>() < 120);
    }

    #[test]
    fn the_max_caps_a_long_name() {
        let long = "x".repeat(100);
        assert_eq!(layout(&[natural(&tv(&long), 0, false)], 200, DEFAULT_MAX, &[]), vec![DEFAULT_MAX]);
        assert_eq!(layout(&[104], 200, 80, &[]), vec![80]);
        assert_eq!(layout(&[104], 200, 2, &[]), vec![MIN], "the max is never below the minimum");
    }

    #[test]
    fn shrinking_lowers_the_widest_tabs_first() {
        assert_eq!(layout(&[10, 30, 20], 50, DEFAULT_MAX, &[]), vec![10, 20, 20]);
        assert_eq!(layout(&[10, 30, 20], 40, DEFAULT_MAX, &[]), vec![10, 15, 15]);
        assert_eq!(layout(&[8, 40, 40, 40], 60, DEFAULT_MAX, &[]), vec![8, 18, 17, 17], "leftover cells go left first");
    }

    #[test]
    fn the_default_max_shows_a_long_title_whole_while_there_is_room() {
        let latin = tv("Investigate why the e2e soak drops frames on Wayland");
        let hangul = tv("회귀 시험 정리와 탭 폭 자동 조절 설계 검토");
        let need = [natural(&latin, 0, false), natural(&hangul, 1, false)];
        assert_eq!(need, [56, 46]);
        assert_eq!(layout(&need, 120, DEFAULT_MAX, &[]), need, "whole with room to spare");
        assert_eq!(layout(&need, 120, 40, &[]), [40, 40], "the old default cut both");
        assert_eq!(layout(&need, 90, DEFAULT_MAX, &[]), [45, 45], "short of room they still give way");
    }

    #[test]
    fn the_attention_slot_counts_only_where_it_is_drawn() {
        let mut waiting = tv("Claude Code");
        waiting.attention = Attention::Wait;
        assert_eq!(natural(&waiting, 1, false), 1 + 2 + 2 + 11 + 1);
        assert_eq!(natural(&waiting, 1, true), 1 + 2 + 11 + 1, "the active tab draws no mark");
        let mut asking = tv("vim");
        asking.attention = Attention::Ask;
        let tabs = [tv("zsh"), waiting, asking];
        assert_eq!(needs(&tabs, 1), [7, 15, 9]);
        assert_eq!(needs(&tabs, 2), [7, 17, 7]);
        assert_eq!(needs(&tabs, 9), [7, 17, 9], "an active index past the row marks every tab");
        for active in 0..3 {
            assert_eq!(marks(&tabs[1], active == 1), if active == 1 { 0 } else { MARK });
        }
    }

    #[test]
    fn a_host_is_whole_cut_to_three_cells_and_an_ellipsis_or_left_out() {
        assert_eq!(host_cells(6, 10), 6, "whole");
        assert_eq!(host_cells(6, 6), 6, "whole, exactly");
        assert_eq!(host_cells(9, 5), 5, "a space, three cells and the ellipsis");
        assert_eq!(host_cells(9, 4), 0, "less than that is left out");
        assert_eq!(host_cells(6, 2), 0, "never a bare ellipsis");
        assert_eq!(host_cells(0, 0), 0);
    }

    #[test]
    fn leftover_cells_go_first_to_the_tabs_missing_the_fewest() {
        assert_eq!(layout(&[7, 15, 15, 14], 48, DEFAULT_MAX, &[]), [7, 14, 13, 14], "the tab one short is whole");
        assert_eq!(layout(&[7, 15, 15, 14], 50, DEFAULT_MAX, &[]), [7, 15, 14, 14], "ties go left first");
        assert_eq!(layout(&[30, 12, 21, 40], 60, DEFAULT_MAX, &[]), [16, 12, 16, 16]);
        assert_eq!(layout(&[30, 12, 20, 40], 61, DEFAULT_MAX, &[]), [16, 12, 17, 16]);
        let fixed = [Some(20), Some(13), None];
        assert_eq!(layout(&[9, 9, 9], 31, DEFAULT_MAX, &fixed), [12, 13, MIN], "manual tabs too");
    }

    #[test]
    fn shrinking_fills_the_bar_exactly_and_never_goes_below_six() {
        for cols in 36..200 {
            let needs = [7, 33, 12, 40, 9, 26];
            let w = layout(&needs, cols, DEFAULT_MAX, &[]);
            let sum: usize = w.iter().sum();
            if needs.iter().sum::<usize>() > cols {
                assert_eq!(sum, cols, "{cols}: {w:?}");
            } else {
                assert_eq!(w, needs);
            }
            assert!(w.iter().all(|&x| x >= MIN), "{cols}: {w:?}");
            for (x, n) in w.iter().zip(needs) {
                assert!(*x <= n, "never wider than needed: {cols}: {w:?}");
            }
        }
    }

    #[test]
    fn too_many_tabs_overflow_at_six_each_as_before() {
        let w = layout(&[20; 12], 50, DEFAULT_MAX, &[]);
        assert_eq!(w, vec![MIN; 12]);
        assert_eq!(tab_at(&w, 49), Some(8), "tabs past the end are cut off, as before");
    }

    #[test]
    fn long_hangul_names_shrink_by_cells_not_characters() {
        let tabs = [tv("한글로 된 아주 긴 탭 이름입니다"), tv("짧은 이름")];
        let needs = needs(&tabs, 0);
        assert_eq!(needs, vec![1 + 2 + 31 + 1, 1 + 2 + 9 + 1]);
        assert_eq!(auto(&tabs, 0, 120), needs);
        assert_eq!(auto(&tabs, 0, 40), vec![27, 13]);
    }

    #[test]
    fn manual_widths_hold_and_automatic_tabs_share_the_rest() {
        let fixed = [Some(30), None, None];
        assert_eq!(layout(&[10, 20, 20], 100, DEFAULT_MAX, &fixed), vec![30, 20, 20]);
        assert_eq!(layout(&[10, 20, 20], 60, DEFAULT_MAX, &fixed), vec![30, 15, 15]);
        assert_eq!(layout(&[10, 20, 20], 40, DEFAULT_MAX, &fixed), vec![28, MIN, MIN], "fixed shrink last");
        assert_eq!(layout(&[10], 100, DEFAULT_MAX, &[Some(70)]), vec![70], "a manual width may pass the max");
        assert_eq!(layout(&[10], 50, DEFAULT_MAX, &[Some(70)]), vec![50], "but not the bar");
        assert_eq!(layout(&[10], 50, DEFAULT_MAX, &[Some(2)]), vec![MIN], "nor go below the minimum");
        let both = [Some(40), Some(20), None];
        assert_eq!(layout(&[10, 10, 10], 36, DEFAULT_MAX, &both), vec![15, 15, MIN]);
    }

    #[test]
    fn a_row_of_manual_widths_only_is_water_filled_into_the_row() {
        assert_eq!(layout(&[10, 10], 60, DEFAULT_MAX, &[Some(40), Some(40)]), vec![30, 30]);
        assert_eq!(layout(&[10, 10, 10], 80, DEFAULT_MAX, &[Some(40); 3]), vec![27, 27, 26]);
        assert_eq!(layout(&[10, 10], 100, DEFAULT_MAX, &[Some(50), Some(70)]), vec![50, 50]);
        assert_eq!(
            layout(&[10, 10], 60, DEFAULT_MAX, &[Some(20), Some(70)]),
            vec![20, 40],
            "the narrow one keeps its width"
        );
        assert_eq!(layout(&[10, 10], 100, DEFAULT_MAX, &[Some(40), Some(40)]), vec![40, 40], "they fit: held");
        assert_eq!(layout(&[10; 12], 50, DEFAULT_MAX, &[Some(40); 12]), vec![MIN; 12], "overflow at six, as before");
    }

    #[test]
    fn any_mix_of_manual_and_automatic_tabs_fills_the_row_exactly() {
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n) as usize
        };
        for _ in 0..4000 {
            let n = 1 + next(8);
            let cols = next(240);
            let needs: Vec<usize> = (0..n).map(|_| MIN + next(80)).collect();
            let fixed: Vec<Option<u16>> =
                (0..n).map(|_| if next(2) == 0 { None } else { Some(next(150) as u16) }).collect();
            let w = layout(&needs, cols, DEFAULT_MAX, &fixed);
            let want: usize = needs
                .iter()
                .zip(&fixed)
                .map(|(&d, f)| match f {
                    Some(m) => (*m as usize).clamp(MIN, cols.max(MIN)),
                    None => d.clamp(MIN, DEFAULT_MAX),
                })
                .sum();
            let sum: usize = w.iter().sum();
            assert!(w.iter().all(|&x| x >= MIN), "{cols} {needs:?} {fixed:?}: {w:?}");
            if n * MIN > cols {
                assert!(w.iter().all(|&x| x == MIN), "{cols} {needs:?} {fixed:?}: {w:?}");
            } else if want > cols {
                assert_eq!(sum, cols, "{cols} {needs:?} {fixed:?}: {w:?}");
            } else {
                assert_eq!(sum, want, "{cols} {needs:?} {fixed:?}: {w:?}");
            }
        }
    }

    #[test]
    fn the_layout_is_deterministic() {
        let needs = [13, 27, 27, 27, 9];
        let a = layout(&needs, 61, DEFAULT_MAX, &[]);
        for _ in 0..10 {
            assert_eq!(layout(&needs, 61, DEFAULT_MAX, &[]), a);
        }
        assert_eq!(a.iter().sum::<usize>(), 61);
    }

    #[test]
    fn zero_columns_or_no_tabs() {
        assert_eq!(layout(&[], 80, DEFAULT_MAX, &[]), Vec::<usize>::new());
        assert_eq!(layout(&[10, 10], 0, DEFAULT_MAX, &[]), vec![MIN, MIN]);
    }

    #[test]
    fn a_column_maps_to_its_tab() {
        let w = [7, 10, 6];
        assert_eq!((tab_at(&w, 0), tab_at(&w, 6), tab_at(&w, 7)), (Some(0), Some(0), Some(1)));
        assert_eq!((tab_at(&w, 22), tab_at(&w, 23), tab_at(&[], 0)), (Some(2), None, None));
    }

    #[test]
    fn a_boundary_is_the_two_pad_cells_at_a_tabs_right_edge() {
        let w = [7, 10, 6];
        assert_eq!((boundary_at(&w, 6), boundary_at(&w, 7)), (Some(0), Some(0)));
        assert_eq!((boundary_at(&w, 16), boundary_at(&w, 17)), (Some(1), Some(1)));
        assert_eq!((boundary_at(&w, 22), boundary_at(&w, 23)), (Some(2), Some(2)), "the last tab's edge too");
        assert_eq!((boundary_at(&w, 0), boundary_at(&w, 3), boundary_at(&w, 24)), (None, None, None));
        for col in 0..30 {
            if let Some(b) = boundary_at(&w, col) {
                let t = tab_at(&w, col);
                assert!(t == Some(b) || t == Some(b + 1) || t.is_none(), "{col}");
            }
        }
    }

    #[test]
    fn a_grip_is_a_boundary_inside_the_row() {
        let w = [9, 9, 11];
        assert_eq!((grip(&w, 50, 8), grip(&w, 50, 9), grip(&w, 50, 4)), (Some(0), Some(0), None));
        assert_eq!((grip(&w, 50, 28), grip(&w, 50, 29), grip(&w, 50, 30)), (Some(2), Some(2), None));
        assert_eq!(grip(&w, 29, 29), None, "a full row: the last tab's outer cell is past the span");
        assert_eq!(grip(&w, 29, 28), Some(2), "its last pad still grips");
        let full = [MIN; 12];
        assert_eq!(grip(&full, 50, 47), Some(7));
        assert_eq!(grip(&full, 50, 49), None, "a cut-off tab has no grip");
        assert_eq!(grip(&[], 50, 0), None);
    }

    #[test]
    fn a_drag_follows_the_pointer_in_whole_cells() {
        assert_eq!(dragged(9, 100.0, 100.0, 8.0, 80), 9);
        assert_eq!(dragged(9, 100.0, 148.0, 8.0, 80), 15, "six cells right");
        assert_eq!(dragged(9, 100.0, 103.9, 8.0, 80), 9, "under half a cell");
        assert_eq!(dragged(9, 100.0, 104.0, 8.0, 80), 10, "half a cell rounds up");
        assert_eq!(dragged(9, 100.0, 76.0, 8.0, 80), MIN as u16, "never below the minimum");
        assert_eq!(dragged(9, 100.0, 5000.0, 8.0, 80), 80, "never past the row");
        assert_eq!(dragged(9, 100.0, -1e9, 8.0, 80), MIN as u16);
        assert_eq!(dragged(9, 100.0, 1e12, 8.0, 80), 80);
        assert_eq!(dragged(9, 100.0, 300.0, 0.0, 80), 9, "no cell size: no change");
        assert_eq!(dragged(30, 0.0, 0.0, 8.0, 20), 20, "a row narrower than the base");
        assert_eq!(dragged(9, 0.0, 0.0, 8.0, 3), MIN as u16, "a row narrower than the minimum");
    }

    #[test]
    fn a_keyboard_step_is_four_cells_within_the_row() {
        assert_eq!((stepped(9, true, 80), stepped(9, false, 80)), (13, MIN as u16));
        assert_eq!((stepped(20, false, 80), stepped(78, true, 80)), (16, 80));
        assert_eq!(stepped(2, false, 80), MIN as u16);
        assert_eq!(manual(500, 100_000), 500);
    }

    #[test]
    fn a_program_title_does_not_move_tabs_until_the_person_acts() {
        let mut m = Memo::default();
        let s = shape(&[1, 2, 3], 120);
        assert_eq!(m.update(s.clone(), Some(1), &[10, 10, 10]), [10, 10, 10]);
        assert_eq!(m.update(s.clone(), Some(1), &[10, 30, 8]), [10, 10, 10], "titles changed: nothing moves");
        assert_eq!(m.update(s.clone(), Some(2), &[10, 30, 8]), [10, 30, 10], "a selection only widens");
        assert_eq!(m.update(s.clone(), Some(2), &[10, 7, 8]), [10, 30, 10]);
        let mut wider = s.clone();
        wider.span = 121;
        assert_eq!(m.update(wider, Some(2), &[10, 7, 8]), [10, 7, 8], "a resize measures again");
    }

    #[test]
    fn structural_changes_measure_again() {
        let mut m = Memo::default();
        let s = shape(&[1, 2], 80);
        m.update(s.clone(), Some(1), &[10, 10]);
        let mut moved = s.clone();
        moved.ids = vec![2, 1];
        assert_eq!(m.update(moved, Some(1), &[20, 12]), [20, 12], "moved");
        assert_eq!(m.update(shape(&[2, 1, 3], 80), Some(1), &[20, 12, 9]), [20, 12, 9], "opened");
        let mut renamed = shape(&[2, 1, 3], 80);
        renamed.names[0] = Some("mine".into());
        assert_eq!(m.update(renamed.clone(), Some(1), &[11, 12, 9]), [11, 12, 9], "renamed");
        let mut capped = renamed.clone();
        capped.max = 12;
        assert_eq!(m.update(capped.clone(), Some(1), &[11, 30, 9]), [11, 12, 9], "a new max");
        let mut pinned = capped;
        pinned.fixed[2] = Some(25);
        assert_eq!(m.update(pinned, Some(1), &[11, 30, 9]), [11, 12, 25], "a manual width");
        m.clear();
        assert!(m.widths().is_empty());
    }

    #[test]
    fn the_allowed_max_range() {
        assert_eq!((clamp_max(0), clamp_max(40), clamp_max(500)), (MAX_LOW, 40, MAX_HIGH));
        assert_eq!(clamp_max(DEFAULT_MAX), 60);
        const { assert!(MAX_LOW <= DEFAULT_MAX && DEFAULT_MAX <= MAX_HIGH && MIN < MAX_LOW) };
    }
}

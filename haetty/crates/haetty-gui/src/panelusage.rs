use std::collections::VecDeque;

use haetty_proto::wire::{ClaudeInfo, Limit};

pub const MOST: u32 = 240;
pub const LEAST: u32 = 16;
pub const DEFAULT: u32 = 120;
const STEP: f32 = 1.0;
const BLOCKS: [char; 7] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Series {
    FiveHour,
    SevenDay,
    Context,
    Cost,
}

impl Series {
    pub const ALL: [Series; 4] = [Series::FiveHour, Series::SevenDay, Series::Context, Series::Cost];

    pub fn name(self) -> &'static str {
        match self {
            Series::FiveHour => "five-hour",
            Series::SevenDay => "seven-day",
            Series::Context => "context",
            Series::Cost => "cost",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Series::FiveHour => "5h limit",
            Series::SevenDay => "7d limit",
            Series::Context => "context",
            Series::Cost => "cost",
        }
    }

    pub fn list(v: &str) -> Option<Vec<Series>> {
        let mut out = vec![];
        for word in v.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let s = Series::ALL.into_iter().find(|s| s.name() == word.to_ascii_lowercase())?;
            if !out.contains(&s) {
                out.push(s);
            }
        }
        (!out.is_empty()).then_some(out)
    }

    fn limit(self, info: &ClaudeInfo) -> Option<&Limit> {
        let name = match self {
            Series::FiveHour => "five_hour",
            Series::SevenDay => "seven_day",
            Series::Context | Series::Cost => return None,
        };
        info.limits.iter().find(|l| l.name == name)
    }

    pub fn value(self, info: &ClaudeInfo) -> Option<f32> {
        let v = match self {
            Series::FiveHour | Series::SevenDay => self.limit(info).map(|l| l.used_pct),
            Series::Context => info.context_pct,
            Series::Cost => info.cost_usd.map(|c| c as f32),
        };
        v.filter(|v| v.is_finite())
    }

    pub fn resets(self, info: &ClaudeInfo) -> Option<String> {
        let at = crate::ui::when(self.limit(info)?.resets_at?);
        let (day, time) = at.split_once(' ')?;
        Some(if self == Series::FiveHour { time.to_string() } else { format!("{day} UTC") })
    }

    pub fn may_reset(self) -> bool {
        matches!(self, Series::FiveHour | Series::SevenDay)
    }

    pub fn is_share(self) -> bool {
        self != Series::Cost
    }
}

#[derive(Debug, Default)]
pub struct Rings([VecDeque<f32>; 4]);

impl Rings {
    pub fn offer(&mut self, info: &ClaudeInfo, turn_ended: bool) {
        for s in Series::ALL {
            let Some(v) = s.value(info) else { continue };
            let ring = &mut self.0[s as usize];
            if turn_ended || ring.back().is_none_or(|last| (v - last).abs() >= STEP) {
                ring.push_back(v);
            }
            while ring.len() > MOST as usize {
                ring.pop_front();
            }
        }
    }

    pub fn last(&self, s: Series, n: u32) -> Vec<f32> {
        let ring = &self.0[s as usize];
        ring.iter().skip(ring.len().saturating_sub(n as usize)).copied().collect()
    }
}

pub fn spark(values: &[f32], top: f32, cells: usize) -> String {
    let n = values.len();
    let shown = n.min(cells);
    let mut out = " ".repeat(cells - shown);
    for i in 0..shown {
        let peak = values[i * n / shown..(i + 1) * n / shown].iter().copied().fold(0.0, f32::max);
        let share = if top > 0.0 { (peak / top).clamp(0.0, 1.0) } else { 0.0 };
        out.push(BLOCKS[(share * 6.0).round() as usize]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(v: Option<f32>) -> ClaudeInfo {
        ClaudeInfo { context_pct: v, ..ClaudeInfo::default() }
    }

    #[test]
    fn a_sample_is_kept_when_it_moved_a_point_or_a_turn_ended() {
        let mut r = Rings::default();
        for v in [40.0, 40.4, 40.9, 41.0, 41.0] {
            r.offer(&context(Some(v)), false);
        }
        assert_eq!(r.last(Series::Context, MOST), [40.0, 41.0], "measured from the last sample kept");
        r.offer(&context(Some(41.0)), true);
        r.offer(&context(Some(12.0)), false);
        assert_eq!(r.last(Series::Context, MOST), [40.0, 41.0, 41.0, 12.0]);
        assert_eq!(r.last(Series::Context, 2), [41.0, 12.0]);
    }

    #[test]
    fn a_ring_holds_240_and_drops_the_oldest() {
        let mut r = Rings::default();
        for i in 0..300 {
            r.offer(&context(Some(i as f32)), false);
        }
        let kept = r.last(Series::Context, 1000);
        assert_eq!((kept.len(), kept[0], kept[239]), (240, 60.0, 299.0));
    }

    #[test]
    fn a_missing_value_adds_nothing() {
        let mut r = Rings::default();
        r.offer(&context(None), true);
        r.offer(&context(Some(f32::NAN)), true);
        for s in Series::ALL {
            assert!(r.last(s, MOST).is_empty(), "{s:?}");
        }
    }

    #[test]
    fn each_series_reads_its_own_field() {
        let limit = |name: &str, used_pct, resets_at| Limit { name: name.into(), used_pct, resets_at };
        let info = ClaudeInfo {
            context_pct: Some(42.0),
            cost_usd: Some(1.5),
            limits: vec![limit("seven_day", 30.0, Some(1_793_890_800)), limit("five_hour", 12.0, Some(1_793_890_800))],
            ..ClaudeInfo::default()
        };
        assert_eq!(Series::ALL.map(|s| s.value(&info)), [Some(12.0), Some(30.0), Some(42.0), Some(1.5)]);
        let at = crate::ui::when(1_793_890_800);
        let (day, time) = at.split_once(' ').unwrap();
        let resets = Series::ALL.map(|s| s.resets(&info));
        assert_eq!(resets, [Some(time.to_string()), Some(format!("{day} UTC")), None, None]);
    }

    #[test]
    fn a_sparkline_maps_its_range_to_seven_blocks_and_never_fills_a_cell() {
        assert_eq!(spark(&[0.0, 14.3, 50.0, 100.0, 250.0], 100.0, 5), "▁▂▄▇▇");
        assert_eq!(spark(&[0.0, 0.0], 0.0, 2), "▁▁", "a cost of nothing");
        assert_eq!(spark(&[-3.0], 100.0, 1), "▁");
        assert_eq!(spark(&[100.0], 100.0, 3), "  ▇", "the newest is at the right");
        assert_eq!(spark(&[], 100.0, 3), "   ");
        assert_eq!(spark(&[50.0], 100.0, 0), "");
    }

    #[test]
    fn more_samples_than_cells_keep_their_peak() {
        let mut v = vec![0.0; 120];
        for at in [0, 57, 119] {
            v[at] = 100.0;
            let s = spark(&v, 100.0, 12);
            assert_eq!((s.chars().count(), s.chars().filter(|c| *c == '▇').count()), (12, 1), "{at}: {s}");
            v[at] = 0.0;
        }
    }

    #[test]
    fn a_list_of_series_keeps_its_order_and_refuses_an_unknown_name() {
        assert_eq!(Series::list("cost, Five-Hour,cost"), Some(vec![Series::Cost, Series::FiveHour]));
        for bad in ["", " , ", "cost, spend", "five_hour"] {
            assert_eq!(Series::list(bad), None, "{bad:?}");
        }
    }
}

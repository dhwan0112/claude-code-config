//! Tokens in the status panel (`token-status`, off by default): the totals of the active tab's Claude Code transcript and
//! of each worker's, as the daemon of the tab's machine reads them (`Query::GetTokens`, stage R3); the window never
//! waits for them.

use haetty_cc::transcript::Summary;

/// Whether a context of `context` tokens has passed `percent` of a `window` (0 percent is off, never).
pub fn over_share(context: u64, window: u64, percent: u8) -> bool {
    percent > 0 && context.saturating_mul(100) >= window.saturating_mul(u64::from(percent))
}

/// A token count for the panel: `987`, `12.35K`, `4.56M`, `2.08G`.
pub fn short(n: u64) -> String {
    let (div, unit) = if n >= 1_000_000_000 {
        (1_000_000_000.0, "G")
    } else if n >= 1_000_000 {
        (1_000_000.0, "M")
    } else if n >= 1_000 {
        (1_000.0, "K")
    } else {
        return n.to_string();
    };
    format!("{:.2}{unit}", n as f64 / div)
}

/// The sidebar's value for a session (after its label "tokens"): `2.08G (new 20.10M) · hit 99.3 %`. "new" is the input, the cache writes and
/// the output (what was processed fresh); "hit" is the cache's share of the input side.
pub fn line(s: &Summary) -> String {
    let t = &s.totals;
    let fresh = t.input.saturating_add(t.cache_write).saturating_add(t.output);
    let hit = t.hit_ratio().map(|h| format!(" · hit {:.1} %", h * 100.0)).unwrap_or_default();
    format!("{} (new {}){hit}", short(t.sum()), short(fresh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::transcript::Tokens;

    #[test]
    fn counts_are_short_and_the_line_says_total_new_and_hit() {
        assert_eq!(short(987), "987");
        assert_eq!(short(12_300), "12.30K");
        assert_eq!(short(4_560_000), "4.56M");
        assert_eq!(short(2_078_814_641), "2.08G");
        let s = Summary {
            responses: 2,
            context: 0,
            totals: Tokens { input: 10, output: 4, cache_write: 100, cache_read: 1120 },
        };
        assert_eq!(line(&s), "1.23K (new 114) · hit 91.1 %");
        assert_eq!(line(&Summary::default()), "0 (new 0)");
    }

    #[test]
    fn the_clear_mark_starts_at_the_share_and_is_off_at_zero() {
        assert!(over_share(120_000, 200_000, 60));
        assert!(!over_share(119_999, 200_000, 60));
        assert!(!over_share(u64::MAX, 200_000, 0), "0 is off");
    }
}

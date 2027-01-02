use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(10);

#[derive(Debug)]
struct Key {
    at: Instant,
    wake: Option<Instant>,
    refresh: Duration,
    recompose: Duration,
    runs: u32,
}

#[derive(Debug, Default)]
struct Turns {
    since: Option<Instant>,
    told: Option<Instant>,
    timer: u64,
    event: u64,
}

#[derive(Debug, Default)]
pub struct Split {
    key: Option<Key>,
    depth: u32,
    turns: Turns,
}

impl Split {
    pub fn key(&mut self, at: Option<Instant>) {
        self.key = at.map(|at| Key { at, wake: None, refresh: Duration::ZERO, recompose: Duration::ZERO, runs: 0 });
    }

    pub fn wakeup(&mut self, front: bool, now: impl FnOnce() -> Instant) -> Option<(Instant, Duration)> {
        let key = self.key.as_mut()?;
        if key.wake.is_none() && !front {
            return None;
        }
        let now = now();
        key.wake.get_or_insert(now);
        Some((now, key.recompose))
    }

    pub fn refreshed(&mut self, began: Option<(Instant, Duration)>, now: impl FnOnce() -> Instant) {
        if let (Some((began, before)), Some(key)) = (began, self.key.as_mut()) {
            let inside = key.recompose.saturating_sub(before);
            key.refresh += now().saturating_duration_since(began).saturating_sub(inside);
        }
    }

    pub fn enter(&mut self, now: impl FnOnce() -> Instant) -> Option<Instant> {
        self.depth += 1;
        let counted = self.depth == 1 && self.key.as_ref().is_some_and(|k| k.wake.is_some());
        counted.then(now)
    }

    pub fn leave(&mut self, began: Option<Instant>, now: impl FnOnce() -> Instant) {
        self.depth -= 1;
        if let (Some(began), Some(key)) = (began, self.key.as_mut()) {
            key.recompose += now().saturating_duration_since(began);
            key.runs += 1;
        }
    }

    pub fn drawn(&mut self, draw: Duration, total: Duration) -> Option<String> {
        let key = self.key.take()?;
        let wake = key.wake?.saturating_duration_since(key.at);
        let rest = total.saturating_sub(wake + key.refresh + key.recompose + draw);
        Some(format!(
            "key split: wake {} us, refresh {} us, recompose {} us ({}), draw {} us, rest {} us",
            wake.as_micros(),
            key.refresh.as_micros(),
            key.recompose.as_micros(),
            key.runs,
            draw.as_micros(),
            rest.as_micros()
        ))
    }

    pub fn turn(&mut self, timer: bool, now: Instant) -> Option<String> {
        let t = &mut self.turns;
        let since = *t.since.get_or_insert(now);
        if timer {
            t.timer += 1;
        } else {
            t.event += 1;
        }
        let told = *t.told.get_or_insert(now);
        if now.saturating_duration_since(told) < EVERY {
            return None;
        }
        t.told = Some(now);
        let ms = now.saturating_duration_since(since).as_millis();
        Some(format!("loop turns: timer {}, event {}, in {ms} ms", t.timer, t.event))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock() -> impl Fn(u64) -> Instant {
        let t0 = Instant::now();
        move |us| t0 + Duration::from_micros(us)
    }

    fn us(n: u64) -> Duration {
        Duration::from_micros(n)
    }

    #[test]
    fn the_parts_of_a_key_add_up_to_the_whole() {
        let (mut s, at) = (Split::default(), clock());
        s.key(Some(at(0)));
        let w = s.wakeup(true, || at(300));
        let r = s.enter(|| at(340));
        s.leave(r, || at(540));
        s.refreshed(w, || at(560));
        assert_eq!(
            s.drawn(us(400), us(1000)).as_deref(),
            Some("key split: wake 300 us, refresh 60 us, recompose 200 us (1), draw 400 us, rest 40 us")
        );
        assert_eq!(s.drawn(us(400), us(1000)), None, "one line for a key");
    }

    #[test]
    fn a_recompose_inside_a_recompose_counts_once() {
        let (mut s, at) = (Split::default(), clock());
        s.key(Some(at(0)));
        let w = s.wakeup(true, || at(100));
        let outer = s.enter(|| at(110));
        let inner = s.enter(|| panic!("the inner one reads no clock"));
        assert_eq!(inner, None);
        s.leave(inner, || panic!("the inner one reads no clock"));
        s.leave(outer, || at(210));
        s.refreshed(w, || at(230));
        let second = s.enter(|| at(300));
        s.leave(second, || at(350));
        assert_eq!(
            s.drawn(us(100), us(600)).as_deref(),
            Some("key split: wake 100 us, refresh 30 us, recompose 150 us (2), draw 100 us, rest 220 us")
        );
    }

    #[test]
    fn what_comes_before_the_first_wakeup_belongs_to_the_wait_for_it() {
        let (mut s, at) = (Split::default(), clock());
        s.key(Some(at(0)));
        let early = s.enter(|| panic!("no clock before the wakeup"));
        s.leave(early, || panic!("no clock before the wakeup"));
        assert_eq!(s.wakeup(false, || panic!("another tab's wakeup does not end the wait")), None);
        let w = s.wakeup(true, || at(500));
        s.refreshed(w, || at(510));
        let later = s.wakeup(false, || at(520));
        s.refreshed(later, || at(525));
        assert_eq!(
            s.drawn(us(100), us(700)).as_deref(),
            Some("key split: wake 500 us, refresh 15 us, recompose 0 us (0), draw 100 us, rest 85 us")
        );
    }

    #[test]
    fn without_a_key_or_its_wakeup_there_is_no_line_and_no_clock() {
        let mut s = Split::default();
        let none = || -> Instant { panic!("no clock without a key") };
        let w = s.wakeup(true, none);
        let r = s.enter(none);
        s.leave(r, none);
        s.refreshed(w, none);
        assert_eq!(s.drawn(us(1), us(2)), None);
        let at = clock();
        s.key(Some(at(0)));
        assert_eq!(s.drawn(us(1), us(2)), None, "drawn without a wakeup");
        s.key(Some(at(0)));
        s.key(None);
        assert_eq!(s.wakeup(true, none), None, "a dropped key");
    }

    #[test]
    fn a_new_key_starts_from_nothing() {
        let (mut s, at) = (Split::default(), clock());
        s.key(Some(at(0)));
        let r = s.wakeup(true, || at(50));
        s.refreshed(r, || at(90));
        s.key(Some(at(1000)));
        let r = s.wakeup(true, || at(1200));
        s.refreshed(r, || at(1210));
        assert_eq!(
            s.drawn(us(30), us(250)).as_deref(),
            Some("key split: wake 200 us, refresh 10 us, recompose 0 us (0), draw 30 us, rest 10 us")
        );
    }

    #[test]
    fn turns_are_told_at_a_turn_after_ten_seconds_and_never_fall() {
        let (mut s, at) = (Split::default(), clock());
        let second = 1_000_000;
        assert_eq!(s.turn(true, at(0)), None);
        assert_eq!(s.turn(false, at(9 * second)), None);
        assert_eq!(s.turn(true, at(10 * second)).as_deref(), Some("loop turns: timer 2, event 1, in 10000 ms"));
        assert_eq!(s.turn(true, at(19 * second)), None);
        assert_eq!(s.turn(false, at(45 * second)).as_deref(), Some("loop turns: timer 3, event 2, in 45000 ms"));
    }
}

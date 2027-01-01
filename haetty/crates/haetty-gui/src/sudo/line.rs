use std::time::{Duration, Instant};

use haetty_proto::client::SUDO_LINE_TAKEN;
use haetty_proto::wire::{Secret as Hidden, SudoAsk, SudoOutcome, SudoStep};

use super::plan::{Asked, Notice, Plan, Row, Tone, Unfit, NO_ITEM, TOO_LONG};

pub const WAIT: Duration = haetty_proto::sudo_time::LINE;
pub const SEEN_FOR: Duration = Duration::from_millis(500);
pub const FIRST_HOLD: Duration = Duration::from_secs(5);
const LONGEST_HOLD: Duration = Duration::from_secs(60);
const HOLD_FORGOTTEN: Duration = Duration::from_secs(600);
const EVERY: Duration = Duration::from_millis(100);

pub const BY_ESC: &str = "refused in the window";
pub const NOT_CONFIRMED: &str = "not confirmed with the security key";
pub const NOT_OPENED: &str = "the run is not opened yet";

pub const SAYS_WAITING: &str = "waiting for this window";
pub const SAYS_RUNNING: &str = "running";
pub const SAYS_REFUSED: &str = "refused";
pub const SAYS_TIMED_OUT: &str = "not confirmed in 2 minutes";
#[cfg(test)]
pub const SAYS_PASSWORD: &str = "the stored password was refused";
#[cfg(test)]
pub const SAYS_NO_CODE: &str = "ran, exit code not read";
#[cfg(test)]
pub const SAYS_INTERRUPTED: &str = "may have started; its end was not seen";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub focused: bool,
    pub shown: bool,
    pub cols: usize,
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Ran { code: Option<i32>, stdout: Hidden<Vec<u8>>, stderr: Hidden<Vec<u8>>, cut: bool },
    PasswordRefused,
    Refused(&'static str),
    Told { text: String },
    Failed { text: String, alarm: bool },
    Interrupted,
    Stopped,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Effect {
    Answer(u64, SudoStep),
    Open {
        id: u64,
        turn: u32,
        label: Hidden<String>,
        left: Duration,
    },
    CancelOpen,
    Run {
        id: u64,
        #[cfg(test)]
        plan: Plan,
    },
    Stop,
}

#[derive(Debug, PartialEq, Eq)]
enum Stage {
    Waiting { seen_since: Option<Instant> },
    Opening { turn: u32 },
    Granting,
    Running,
    Over { text: String, alarm: bool },
}

struct Cur {
    id: u64,
    session: String,
    plan: Plan,
    arrived: Instant,
    hold: Duration,
    left: Duration,
    stage: Stage,
}

struct Dropped {
    times: u32,
    at: Instant,
}

struct Noted {
    id: u64,
    session: String,
    notice: Notice,
}

pub struct Line {
    cur: Option<Cur>,
    noted: Option<Noted>,
    run_open: bool,
    turns: u32,
    dropped: Option<Dropped>,
}

pub struct Here<'a> {
    pub link: Option<&'a str>,
    pub windows_host: bool,
    pub items: Option<&'a [(String, bool)]>,
    pub machine: Option<Unfit>,
}

fn over(text: &str) -> Stage {
    Stage::Over { text: text.to_string(), alarm: false }
}

fn pass(id: u64, reason: &str) -> Effect {
    Effect::Answer(id, SudoStep::Pass { reason: reason.to_string() })
}

fn done(id: u64, outcome: SudoOutcome) -> Effect {
    Effect::Answer(id, SudoStep::Done(outcome))
}

fn secs(d: Duration) -> u64 {
    d.as_secs() + u64::from(d.subsec_nanos() > 0)
}

fn hold_after(times: u32) -> Duration {
    FIRST_HOLD.saturating_mul(1 << times.saturating_sub(1).min(4)).min(LONGEST_HOLD)
}

fn remembered(dropped: &mut Option<Dropped>, now: Instant) -> u32 {
    let times =
        dropped.as_ref().filter(|d| now.saturating_duration_since(d.at) < HOLD_FORGOTTEN).map_or(0, |d| d.times);
    if times == 0 {
        *dropped = None;
    }
    times
}

fn left_alone(dropped: &mut Option<Dropped>, now: Instant) {
    let times = remembered(dropped, now).saturating_add(1);
    *dropped = Some(Dropped { times, at: now });
}

fn hold_for(dropped: &mut Option<Dropped>, now: Instant) -> Duration {
    match remembered(dropped, now) {
        0 => Duration::ZERO,
        times => hold_after(times),
    }
}

impl Line {
    pub fn closed() -> Line {
        Line { cur: None, noted: None, run_open: false, turns: 0, dropped: None }
    }

    #[cfg(test)]
    pub fn open() -> Line {
        Line { cur: None, noted: None, run_open: true, turns: 0, dropped: None }
    }

    fn live(&self) -> Option<&Cur> {
        self.cur.as_ref().filter(|c| !matches!(c.stage, Stage::Over { .. }))
    }

    pub fn session(&self) -> Option<&str> {
        let noted = self.noted.as_ref().map(|n| n.session.as_str());
        self.cur.as_ref().map(|c| c.session.as_str()).or(noted)
    }

    pub fn noted(&self) -> Option<u64> {
        self.noted.as_ref().map(|n| n.id)
    }

    #[cfg(test)]
    pub fn id(&self) -> Option<u64> {
        self.live().map(|c| c.id)
    }

    pub fn counts(&self) -> Option<u64> {
        self.live().filter(|c| !c.hold.is_zero()).map(|c| secs(c.left))
    }

    pub fn ask(&mut self, now: Instant, ask: &SudoAsk, here: &Here<'_>) -> Vec<Effect> {
        if self.live().is_some() {
            return vec![pass(ask.id, SUDO_LINE_TAKEN)];
        }
        let asked = Asked {
            host: ask.host.0.as_deref(),
            link: here.link,
            windows_host: here.windows_host,
            words: &ask.words.0,
            cwd: ask.cwd.0.as_deref(),
            items: here.items,
            machine: here.machine,
        };
        match Plan::resolve(&asked) {
            Ok(plan) => {
                self.noted = None;
                let hold = hold_for(&mut self.dropped, now);
                self.cur = Some(Cur {
                    id: ask.id,
                    session: ask.session.clone(),
                    plan,
                    arrived: now,
                    hold,
                    left: hold,
                    stage: Stage::Waiting { seen_since: None },
                });
                vec![]
            }
            Err(why) => {
                if self.cur.is_none() {
                    self.noted = Some(Noted { id: ask.id, session: ask.session.clone(), notice: why.shows(&asked) });
                }
                vec![pass(ask.id, why.says())]
            }
        }
    }

    pub fn tick(&mut self, now: Instant, seen: Seen) -> Vec<Effect> {
        let (turns, dropped) = (&mut self.turns, &mut self.dropped);
        let Some(c) = self.cur.as_mut() else { return vec![] };
        let late = now.saturating_duration_since(c.arrived) >= WAIT;
        let rows = if c.hold.is_zero() { c.plan.waiting(seen.cols) } else { c.plan.held(secs(c.hold), seen.cols) };
        let fits = rows.is_some();
        let id = c.id;
        match c.stage {
            Stage::Waiting { .. } if late => {
                c.stage = over(SAYS_TIMED_OUT);
                left_alone(dropped, now);
                vec![done(id, SudoOutcome::TimedOut)]
            }
            Stage::Waiting { .. } if !fits => {
                let session = std::mem::take(&mut c.session);
                left_alone(dropped, now);
                self.cur = None;
                self.noted = Some(Noted { id, session, notice: Notice::only(TOO_LONG) });
                vec![pass(id, NO_ITEM)]
            }
            Stage::Waiting { ref mut seen_since } if seen.focused && seen.shown => {
                let since = *seen_since.get_or_insert(now);
                let seen_for = now.saturating_duration_since(since);
                c.left = c.hold.saturating_sub(seen_for);
                if seen_for < c.hold.max(SEEN_FOR) {
                    return vec![];
                }
                c.hold = Duration::ZERO;
                let label = Hidden(c.plan.label());
                let left = WAIT.saturating_sub(now.saturating_duration_since(c.arrived));
                *turns += 1;
                c.stage = Stage::Opening { turn: *turns };
                vec![Effect::Open { id, turn: *turns, label, left }]
            }
            Stage::Waiting { ref mut seen_since } => {
                *seen_since = None;
                c.left = c.hold;
                vec![]
            }
            Stage::Opening { .. } if late => {
                c.stage = over(SAYS_TIMED_OUT);
                left_alone(dropped, now);
                vec![Effect::CancelOpen, done(id, SudoOutcome::TimedOut)]
            }
            Stage::Opening { .. } if !seen.shown || !fits => {
                c.stage = Stage::Waiting { seen_since: None };
                vec![Effect::CancelOpen]
            }
            Stage::Opening { .. } | Stage::Granting | Stage::Running | Stage::Over { .. } => vec![],
        }
    }

    pub fn opened(&mut self, now: Instant, id: u64, turn: u32, given: bool, shown: bool) -> Vec<Effect> {
        let (run_open, dropped) = (self.run_open, &mut self.dropped);
        let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Opening { turn }) else {
            return vec![];
        };
        if given && !shown {
            c.stage = Stage::Waiting { seen_since: None };
            return vec![];
        }
        if given {
            *dropped = None;
        } else {
            left_alone(dropped, now);
        }
        if given && run_open {
            c.stage = Stage::Granting;
            return vec![Effect::Answer(id, SudoStep::Running)];
        }
        c.stage = over(SAYS_REFUSED);
        vec![done(id, SudoOutcome::refused(if given { NOT_OPENED } else { NOT_CONFIRMED }))]
    }

    pub fn unopened(&mut self, id: u64, turn: u32) {
        if let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Opening { turn }) {
            c.stage = Stage::Waiting { seen_since: None };
        }
    }

    pub fn granted(&mut self, id: u64) -> Vec<Effect> {
        let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Granting) else { return vec![] };
        c.stage = Stage::Running;
        vec![Effect::Run {
            id,
            #[cfg(test)]
            plan: c.plan.clone(),
        }]
    }

    pub fn not_run(&mut self, id: u64) -> Vec<Effect> {
        let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Running) else { return vec![] };
        c.stage = over(SAYS_REFUSED);
        vec![done(id, SudoOutcome::refused(NOT_OPENED))]
    }

    #[cfg(test)]
    pub fn ended(&mut self, id: u64, ended: Ended) -> Vec<Effect> {
        let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Running) else { return vec![] };
        match ended {
            Ended::Ran { code, stdout, stderr, cut } => {
                c.stage = over(&match code {
                    Some(code) => format!("ran, exit {code}"),
                    None => SAYS_NO_CODE.to_string(),
                });
                vec![done(id, SudoOutcome::Ran { code, stdout, stderr, cut })]
            }
            Ended::PasswordRefused => {
                c.stage = Stage::Over { text: SAYS_PASSWORD.to_string(), alarm: true };
                vec![done(id, SudoOutcome::PasswordRefused)]
            }
            Ended::Interrupted => {
                c.stage = over(SAYS_INTERRUPTED);
                vec![done(id, SudoOutcome::Interrupted)]
            }
            Ended::Stopped => {
                self.cur = None;
                vec![]
            }
            Ended::Refused(why) => {
                c.stage = over(SAYS_REFUSED);
                vec![done(id, SudoOutcome::refused(why))]
            }
            Ended::Told { text } => {
                let effects = vec![done(id, SudoOutcome::refused(&text))];
                c.stage = Stage::Over { text, alarm: false };
                effects
            }
            Ended::Failed { text, alarm } => {
                let effects = vec![done(id, SudoOutcome::failed(&text))];
                c.stage = Stage::Over { text, alarm };
                effects
            }
        }
    }

    pub fn key(&mut self, now: Instant, esc: bool) -> (bool, Vec<Effect>) {
        self.noted = None;
        let Some(c) = self.cur.as_mut() else { return (false, vec![]) };
        let id = c.id;
        if matches!(c.stage, Stage::Over { .. }) {
            self.cur = None;
            return (false, vec![]);
        }
        if !esc || c.stage == Stage::Running {
            return (false, vec![]);
        }
        let mut effects = match c.stage {
            Stage::Opening { .. } => vec![Effect::CancelOpen],
            Stage::Granting => vec![Effect::Stop],
            Stage::Waiting { .. } | Stage::Running | Stage::Over { .. } => vec![],
        };
        left_alone(&mut self.dropped, now);
        c.stage = over(SAYS_REFUSED);
        effects.push(done(id, SudoOutcome::refused(BY_ESC)));
        (true, effects)
    }

    pub fn gone(&mut self, now: Instant, id: u64) -> Vec<Effect> {
        let Some(c) = self.live().filter(|c| c.id == id) else { return vec![] };
        let (effects, unanswered) = match c.stage {
            Stage::Opening { .. } => (vec![Effect::CancelOpen], true),
            Stage::Granting | Stage::Running => (vec![Effect::Stop], false),
            Stage::Waiting { .. } => (vec![], true),
            Stage::Over { .. } => (vec![], false),
        };
        let cur = self.cur.take();
        if unanswered && cur.is_some() {
            left_alone(&mut self.dropped, now);
        }
        effects
    }

    pub fn rows(&self, focused: bool, cols: usize) -> Option<Vec<Row>> {
        let Some(c) = self.cur.as_ref() else {
            return self.noted.as_ref().and_then(|n| n.notice.rows(cols));
        };
        match &c.stage {
            Stage::Waiting { .. } if !focused => Some(c.plan.with(SAYS_WAITING, Tone::Normal, Tone::Normal, cols)),
            Stage::Waiting { .. } if !c.hold.is_zero() => c.plan.held(secs(c.left), cols),
            Stage::Waiting { .. } | Stage::Opening { .. } => c.plan.waiting(cols),
            Stage::Granting | Stage::Running => Some(c.plan.with(SAYS_RUNNING, Tone::Normal, Tone::Normal, cols)),
            Stage::Over { text, alarm } => {
                Some(c.plan.with(text, Tone::Dim, if *alarm { Tone::Ask } else { Tone::Dim }, cols))
            }
        }
    }

    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        let c = self.live()?;
        matches!(c.stage, Stage::Waiting { .. } | Stage::Opening { .. }).then_some(now + EVERY)
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::plan::tests::{bound, texts, v};
    use super::*;

    pub const HERE: Seen = Seen { focused: true, shown: true, cols: 160 };
    const AWAY: Seen = Seen { focused: false, ..HERE };
    const COVERED: Seen = Seen { shown: false, ..HERE };

    pub fn asking(id: u64, host: &str, words: &[&str]) -> SudoAsk {
        SudoAsk {
            id,
            session: "s-1".into(),
            host: Hidden(Some(host.into())),
            words: Hidden(v(words)),
            cwd: Hidden(None),
        }
    }

    pub fn labels() -> Vec<(String, bool)> {
        bound(&["sudo tester@testhost"])
    }

    pub fn here<'a>(link: Option<&'a str>, items: Option<&'a [(String, bool)]>) -> Here<'a> {
        Here { link, windows_host: false, items, machine: None }
    }

    fn waiting_in(mut line: Line, t0: Instant) -> Line {
        assert_eq!(line.ask(t0, &asking(7, "testhost", &["id", "-u"]), &here(None, Some(&labels()))), []);
        line
    }

    fn waiting(t0: Instant) -> Line {
        waiting_in(Line::open(), t0)
    }

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    fn open(turn: u32, left_ms: u64) -> Effect {
        Effect::Open {
            id: 7,
            turn,
            label: Hidden("sudo tester@testhost".to_string()),
            left: Duration::from_millis(left_ms),
        }
    }

    fn opening_in(line: Line, t0: Instant) -> Line {
        let mut line = waiting_in(line, t0);
        assert_eq!(line.tick(t0, HERE), []);
        assert_eq!(line.tick(at(t0, 500), HERE), [open(1, 119_500)]);
        line
    }

    fn opening(t0: Instant) -> Line {
        opening_in(Line::open(), t0)
    }

    fn running(t0: Instant) -> Line {
        let mut line = opening(t0);
        assert_eq!(line.opened(t0, 7, 1, true, true), [Effect::Answer(7, SudoStep::Running)]);
        assert!(matches!(line.granted(7)[..], [Effect::Run { id: 7, .. }]));
        line
    }

    fn says(line: &Line, seen: Seen) -> Option<Vec<String>> {
        line.rows(seen.focused, seen.cols).map(|r| texts(&r))
    }

    fn one(text: &str) -> Option<Vec<String>> {
        Some(vec![format!("sudo on testhost as tester: id -u · {text}")])
    }

    const KEYS: &str = "touch the key to run · Esc: refuse";

    #[test]
    fn the_key_is_asked_only_after_the_line_was_seen_for_half_a_second_in_a_focused_window() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(says(&line, HERE), one(KEYS));
        assert_eq!(line.tick(t0, HERE), []);
        assert_eq!(line.tick(at(t0, 499), HERE), []);
        assert_eq!(line.tick(at(t0, 500), HERE), [open(1, 119_500)]);
        assert_eq!(line.tick(at(t0, 900), HERE), [], "one request to the key for one line");
        assert_eq!(line.tick(at(t0, 900), AWAY), [], "Windows' own window takes the focus while it asks");
        assert_eq!(says(&line, AWAY), one(KEYS));
        assert_eq!((line.session(), line.id()), (Some("s-1"), Some(7)));
    }

    #[test]
    fn a_request_that_is_not_seen_waits_and_starts_its_half_second_anew() {
        let t0 = Instant::now();
        for elsewhere in [AWAY, COVERED] {
            let mut line = waiting(t0);
            assert_eq!(line.tick(at(t0, 0), elsewhere), []);
            assert_eq!(line.tick(at(t0, 60_000), elsewhere), [], "never asked unseen");
            assert_eq!(line.tick(at(t0, 60_000), HERE), []);
            assert_eq!(line.tick(at(t0, 60_300), elsewhere), []);
            assert_eq!(line.tick(at(t0, 60_400), HERE), []);
            assert_eq!(line.tick(at(t0, 60_800), HERE), [], "0.4 s since it was seen again");
            assert_eq!(line.tick(at(t0, 60_900), HERE), [open(1, 59_100)], "the key has what is left of the 2 minutes");
        }
        assert_eq!(says(&waiting(t0), AWAY), one("waiting for this window"));
    }

    #[test]
    fn the_key_s_window_is_taken_back_when_the_line_goes_out_of_sight() {
        let t0 = Instant::now();
        let mut line = opening(t0);
        assert_eq!(line.tick(at(t0, 700), COVERED), [Effect::CancelOpen]);
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "an answer of the key after that starts nothing");
        assert_eq!(line.tick(at(t0, 800), HERE), []);
        assert_eq!(line.tick(at(t0, 1_300), HERE), [open(2, 118_700)], "seen again for half a second");
        assert_eq!(line.opened(t0, 7, 1, false, true), [], "the late answer of the window that was taken back");
        assert_eq!(line.opened(t0, 7, 1, true, true), []);
        line.unopened(7, 1);
        assert_eq!(line.tick(at(t0, 1_400), HERE), [], "still asking the key the second time");
        line.unopened(7, 2);
        assert_eq!(line.tick(at(t0, 1_500), HERE), [], "a key window that could not open is tried again");
        assert_eq!(line.tick(at(t0, 2_000), HERE), [open(3, 118_000)]);
        assert_eq!(line.opened(t0, 7, 3, true, true), [Effect::Answer(7, SudoStep::Running)]);
        let mut line = opening(t0);
        assert_eq!(line.tick(at(t0, 700), Seen { cols: 20, ..HERE }), [Effect::CancelOpen], "too narrow to draw");
        assert_eq!(line.tick(at(t0, 800), Seen { cols: 20, ..HERE }), [pass(7, NO_ITEM)]);
        assert_eq!(says(&line, Seen { cols: 20, ..HERE }), None, "the row does not fit there either");
        assert_eq!(says(&line, HERE), Some(vec!["the command is too long to show".to_string()]));
    }

    #[test]
    fn enter_y_and_every_other_key_confirm_nothing_and_esc_refuses() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.key(t0, false), (false, vec![]));
        assert_eq!(line.tick(at(t0, 100), HERE), []);
        assert_eq!(line.key(t0, false), (false, vec![]), "a key while the line shows");
        let mut line = opening(t0);
        assert_eq!(line.key(t0, false), (false, vec![]), "a key while the security key is asked");
        let mut line = running(t0);
        assert_eq!(line.key(t0, false), (false, vec![]));
        assert_eq!(line.key(t0, true), (false, vec![]), "Esc does not stop a run and goes to the program");

        let mut line = waiting(t0);
        assert_eq!(line.key(t0, true), (true, vec![done(7, SudoOutcome::refused(BY_ESC))]));
        assert_eq!(says(&line, HERE), one("refused"));
        assert_eq!(line.tick(at(t0, 5_000), HERE), [], "a refused request asks for no key");
        assert_eq!(line.key(t0, false), (false, vec![]));
        assert_eq!(says(&line, HERE), None, "the next key takes the line away");
        let mut line = opening(t0);
        assert_eq!(line.key(t0, true), (true, vec![Effect::CancelOpen, done(7, SudoOutcome::refused(BY_ESC))]));
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "a key answer that comes after Esc runs nothing");
        let mut line = opening(t0);
        line.opened(t0, 7, 1, true, true);
        assert_eq!(line.key(t0, true), (true, vec![Effect::Stop, done(7, SudoOutcome::refused(BY_ESC))]));
        assert_eq!(line.granted(7), [], "a grant that comes after Esc runs nothing");
    }

    #[test]
    fn a_grant_alone_runs_nothing_and_only_the_key_s_answer_asks_for_one() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.granted(7), [], "a grant while the line waits");
        assert_eq!(line.tick(at(t0, 100), HERE), []);
        assert_eq!(line.granted(7), []);
        let mut line = opening(t0);
        assert_eq!(line.granted(7), [], "a grant while the key is asked");
        assert_eq!(line.granted(8), []);
        assert_eq!(line.opened(t0, 8, 1, true, true), [], "an answer for another request");
        assert_eq!(line.opened(t0, 7, 1, true, true), [Effect::Answer(7, SudoStep::Running)]);
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "one request for a run for one answer of the key");
        assert_eq!(says(&line, HERE), one("running"));
        let effects = line.granted(7);
        let [Effect::Run { id: 7, plan }] = &effects[..] else { panic!("a run: {effects:?}") };
        assert_eq!(plan.command(), "id -u");
        assert_eq!(line.granted(7), [], "one run for one grant");
        let mut line = waiting(t0);
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "an answer nobody asked the key for");
    }

    #[test]
    fn a_line_whose_run_is_not_opened_refuses_after_the_key_s_answer() {
        let t0 = Instant::now();
        let mut line = opening_in(Line::closed(), t0);
        assert_eq!(line.opened(t0, 7, 1, true, true), [done(7, SudoOutcome::refused(NOT_OPENED))]);
        assert_eq!(
            opening_in(Line::closed(), t0).opened(t0, 7, 1, false, true),
            [done(7, SudoOutcome::refused(NOT_CONFIRMED))]
        );
        assert_eq!(says(&line, HERE), one("refused"));
        assert_eq!(line.granted(7), []);
        let mut line = running(t0);
        assert_eq!(line.not_run(7), [done(7, SudoOutcome::refused(NOT_OPENED))]);
        assert_eq!(line.not_run(7), []);
    }

    #[test]
    fn two_minutes_from_the_request_s_arrival_refuse_it() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.tick(at(t0, 119_999), AWAY), []);
        assert_eq!(line.tick(at(t0, 120_000), AWAY), [done(7, SudoOutcome::TimedOut)]);
        assert_eq!(says(&line, HERE), one("not confirmed in 2 minutes"));
        assert_eq!(line.tick(at(t0, 130_000), HERE), []);
        let mut line = waiting(t0);
        assert_eq!(line.tick(at(t0, 120_000), HERE), [done(7, SudoOutcome::TimedOut)], "late and seen is still late");
        let mut line = opening(t0);
        assert_eq!(line.tick(at(t0, 119_000), HERE), []);
        assert_eq!(line.tick(at(t0, 120_000), AWAY), [Effect::CancelOpen, done(7, SudoOutcome::TimedOut)]);
        assert_eq!(line.opened(t0, 7, 1, true, true), []);
        let mut line = running(t0);
        assert_eq!(line.tick(at(t0, 900_000), COVERED), [], "a run that began is not cut by the wait");
        assert_eq!(line.next_wake(t0), None);
        assert!(waiting(t0).next_wake(t0).is_some() && opening(t0).next_wake(t0).is_some());
    }

    #[test]
    fn a_touch_while_the_line_is_not_drawn_confirms_nothing_and_a_turn_number_is_never_used_twice() {
        let t0 = Instant::now();
        let mut line = opening(t0);
        assert_eq!(line.opened(t0, 7, 1, true, false), [], "the line was covered when the key answered");
        assert_eq!(says(&line, HERE), one(KEYS));
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "that answer is spent");
        assert_eq!(line.tick(at(t0, 600), HERE), []);
        assert_eq!(line.tick(at(t0, 1100), HERE), [open(2, 118_900)]);
        assert_eq!(line.key(t0, true), (true, vec![Effect::CancelOpen, done(7, SudoOutcome::refused(BY_ESC))]));

        let t1 = at(t0, 5000);
        assert_eq!(line.ask(t1, &asking(1, "testhost", &["id", "-u"]), &here(Some("far"), Some(&labels()))), []);
        assert_eq!(line.tick(t1, HERE), []);
        assert_eq!(line.tick(at(t1, 4_999), HERE), [], "Esc is no touch: the next request waits 5 s");
        let effects = line.tick(at(t1, 5_000), HERE);
        assert!(matches!(effects[..], [Effect::Open { id: 1, turn: 3, .. }]), "{effects:?}");
        assert_eq!(line.opened(t0, 1, 1, true, true), [], "a late answer for the first request's first turn");
        assert_eq!(line.opened(t0, 1, 2, true, true), [], "and for its second");
        assert_eq!(line.opened(t0, 1, 3, true, true), [Effect::Answer(1, SudoStep::Running)]);
    }

    #[test]
    fn each_end_of_the_key_and_of_the_run_says_its_line_and_answers_once() {
        let t0 = Instant::now();
        let mut line = running(t0);
        let ran = Ended::Ran { code: Some(0), stdout: Hidden(b"0\n".to_vec()), stderr: Hidden(vec![]), cut: false };
        let told =
            SudoOutcome::Ran { code: Some(0), stdout: Hidden(b"0\n".to_vec()), stderr: Hidden(vec![]), cut: false };
        assert_eq!(line.ended(7, ran), [done(7, told)]);
        assert_eq!(says(&line, HERE), one("ran, exit 0"));
        assert_eq!(line.ended(7, Ended::PasswordRefused), [], "one answer for one run");

        let mut line = running(t0);
        assert_eq!(line.ended(7, Ended::PasswordRefused), [done(7, SudoOutcome::PasswordRefused)]);
        assert_eq!(says(&line, HERE), one("the stored password was refused"));
        let rows = line.rows(true, 120).unwrap();
        assert_eq!(rows[0].parts.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [Tone::Dim, Tone::Ask]);

        let mut line = running(t0);
        assert_eq!(
            line.ended(7, Ended::Refused("ssh could not connect")),
            [done(7, SudoOutcome::refused("ssh could not connect"))]
        );
        let mut line = running(t0);
        assert_eq!(line.ended(7, Ended::Interrupted), [done(7, SudoOutcome::Interrupted)]);
        assert_eq!(says(&line, HERE), one("may have started; its end was not seen"));
        let mut line = running(t0);
        let no_code = || (None, Hidden(vec![]), Hidden(vec![]), false);
        let (code, stdout, stderr, cut) = no_code();
        let told = SudoOutcome::Ran { code, stdout, stderr, cut };
        let (code, stdout, stderr, cut) = no_code();
        assert_eq!(line.ended(7, Ended::Ran { code, stdout, stderr, cut }), [done(7, told)]);
        assert_eq!(says(&line, HERE), one("ran, exit code not read"));
        let mut line = running(t0);
        assert_eq!(line.ended(7, Ended::Stopped), []);
        assert_eq!(says(&line, HERE), None);

        let mut line = opening(t0);
        assert_eq!(line.opened(t0, 7, 1, false, true), [done(7, SudoOutcome::refused(NOT_CONFIRMED))]);
        assert_eq!(says(&line, HERE), one("refused"));
        assert_eq!(line.opened(t0, 7, 1, true, true), [], "one answer for one request to the key");
        assert_eq!(line.ended(7, Ended::PasswordRefused), []);
    }

    #[test]
    fn what_a_window_cannot_show_it_passes_on_and_only_a_person_or_a_run_ends_the_request() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        let second = asking(8, "testhost", &["id"]);
        assert_eq!(line.ask(t0, &second, &here(None, Some(&labels()))), [pass(8, SUDO_LINE_TAKEN)]);
        assert_eq!(line.key(t0, true).1.len(), 1);
        assert_eq!(line.ask(t0, &second, &here(None, Some(&labels()))), [], "a line that is over gives way");
        let held = "sudo on testhost as tester: id · a new command · the key is asked in 5 s · Esc: refuse";
        assert_eq!(says(&line, HERE), Some(vec![held.to_string()]));

        let mut line = waiting(t0);
        assert_eq!(line.tick(t0, Seen { cols: 5, ..HERE }), [pass(7, NO_ITEM)]);
        assert_eq!(line.tick(at(t0, 5_000), HERE), []);
        assert_eq!(says(&line, Seen { cols: 5, ..HERE }), None, "a row that does not fit is not drawn cut");
        assert_eq!(says(&line, HERE), Some(vec!["the command is too long to show".to_string()]));
        assert_eq!((line.noted(), line.id(), line.session()), (Some(7), None, Some("s-1")));
    }

    #[test]
    fn a_request_the_window_does_not_take_is_passed_with_the_one_sentence_or_one_of_six_and_a_row_says_why() {
        let t0 = Instant::now();
        let items = vec![
            ("sudo tester@testhost".to_string(), true),
            ("sudo tester@openhost".to_string(), false),
            ("sudo a@two".to_string(), true),
            ("sudo b@two".to_string(), true),
        ];
        let one = Effect::Answer(9, SudoStep::Pass { reason: NO_ITEM.to_string() });
        assert_eq!(NO_ITEM, "the request cannot be confirmed in this window");
        assert_eq!(pass(9, NO_ITEM), one);
        let ask = |host: Option<&str>, words: &[&str], cwd: Option<&str>| SudoAsk {
            id: 9,
            session: "s-1".into(),
            host: Hidden(host.map(str::to_string)),
            words: Hidden(v(words)),
            cwd: Hidden(cwd.map(str::to_string)),
        };
        let stored = here(None, Some(&items));
        let tab = here(Some("testhost"), Some(&items));
        let no_ssh = Here { machine: Some(Unfit::NoSsh), ..here(None, Some(&items)) };
        let not_windows = Here { machine: Some(Unfit::NotWindows), ..here(None, Some(&items)) };
        let words = "the command cannot be shown as it would run";
        let name = "the host of the request is not a name haetty sudo takes";
        let no_host = "sudo runs on Linux or a Mac; name a host with --host";
        let no_ssh_says = "this machine has no system ssh";
        let not_windows_says = "haetty sudo starts from a window on Windows only, for now";
        let causes = [
            ("no host is named", ask(None, &["id"], None), here(None, None), no_host, no_host),
            (
                "a tab whose own name is no host name",
                ask(None, &["id"], None),
                here(Some("a,b"), Some(&items)),
                NO_ITEM,
                "the host of this tab is not a name haetty sudo takes",
            ),
            (
                "a Windows host",
                ask(Some("elsewhere"), &["id"], None),
                Here { windows_host: true, ..here(None, None) },
                "sudo runs on Linux or a Mac, and that host is set as a Windows host",
                "sudo runs on Linux or a Mac, and elsewhere is set as a Windows host",
            ),
            (
                "a folder that is no path there",
                ask(None, &["id"], Some("C:\\x")),
                here(Some("testhost"), Some(&items)),
                NO_ITEM,
                "the folder of the request cannot be shown as a path of that host",
            ),
            (
                "no store",
                ask(Some("testhost"), &["id"], None),
                here(None, None),
                NO_ITEM,
                "the password store has not been made",
            ),
            (
                "no item",
                ask(Some("elsewhere"), &["id"], None),
                here(None, Some(&items)),
                NO_ITEM,
                "no sudo password is stored for elsewhere",
            ),
            (
                "no item for that port",
                ask(Some("testhost:2222"), &["id"], None),
                here(None, Some(&items)),
                NO_ITEM,
                "no sudo password is stored for testhost:2222",
            ),
            (
                "another user",
                ask(Some("root@testhost"), &["id"], None),
                here(None, Some(&items)),
                NO_ITEM,
                "no sudo password is stored for root on testhost",
            ),
            (
                "two users and none named",
                ask(Some("two"), &["id"], None),
                here(None, Some(&items)),
                NO_ITEM,
                "more than one sudo user is stored for two; name one with --host USER@two",
            ),
            (
                "no host key",
                ask(Some("openhost"), &["id"], None),
                here(None, Some(&items)),
                NO_ITEM,
                "no host key is stored for openhost yet",
            ),
            (
                "no host key, from a tab on that host",
                ask(None, &["id"], Some("/srv")),
                here(Some("openhost"), Some(&items)),
                NO_ITEM,
                "no host key is stored for openhost yet",
            ),
            ("not a host name", ask(Some("a,b"), &["id"], None), here(None, None), name, name),
            ("not a port", ask(Some("testhost:0"), &["id"], None), here(None, None), name, name),
            ("no word", ask(Some("testhost"), &[], None), here(None, None), words, words),
            ("a word that cannot be shown", ask(Some("testhost"), &["a\nb"], None), here(None, None), words, words),
            ("no ssh", ask(Some("testhost"), &["id"], None), no_ssh, no_ssh_says, no_ssh_says),
            (
                "a window that is not on Windows",
                ask(Some("testhost"), &["id"], None),
                not_windows,
                not_windows_says,
                not_windows_says,
            ),
        ];
        let mut line = Line::open();
        for (cause, asked, here, reads, shows) in &causes {
            assert_eq!(line.ask(t0, asked, here), [pass(9, reads)], "{cause}");
            let row = Some(vec![shows.to_string()]);
            assert_eq!((says(&line, HERE), says(&line, AWAY)), (row.clone(), row), "one row, focused or not: {cause}");
            assert_eq!((line.session(), line.noted(), line.id()), (Some("s-1"), Some(9), None), "{cause}");
            assert_eq!(
                (line.tick(at(t0, 200_000), HERE), line.next_wake(t0)),
                (vec![], None),
                "it asks nothing: {cause}"
            );
            let tones: Vec<Tone> = line.rows(true, 160).unwrap()[0].parts.iter().map(|(t, _)| *t).collect();
            assert_eq!(tones, [Tone::Dim], "{cause}");
        }
        assert_eq!(line.gone(t0, 9), [], "the daemon's end of the request takes no row away");
        assert_eq!(says(&line, HERE), Some(vec![not_windows_says.to_string()]));
        assert_eq!(line.key(t0, false), (false, vec![]), "the next key takes the row away and is not swallowed");
        assert_eq!((says(&line, HERE), line.session(), line.noted()), (None, None, None));
        let (_, request, place, reads, _) = &causes[5];
        assert_eq!(line.ask(t0, request, place), [pass(9, reads)]);
        assert_eq!(line.key(t0, true), (false, vec![]), "Esc too, and nothing is answered");
        assert_eq!(says(&line, HERE), None);
        assert_eq!(line.ask(t0, request, place), [pass(9, reads)]);
        assert_eq!(line.ask(t0, &ask(Some("testhost"), &["id"], None), &stored), [], "the one that fits");
        assert_eq!(says(&line, HERE), Some(vec![format!("sudo on testhost as tester: id · {KEYS}")]), "takes the row");
        assert_eq!(line.noted(), None);
        for (cause, asked, here, _, _) in &causes {
            assert_eq!(
                line.ask(t0, asked, here),
                [pass(9, "another sudo request is waiting in this window")],
                "the line is taken, whatever else is wrong: {cause}"
            );
            assert_eq!(line.noted(), None, "and the line that asks for a touch stays: {cause}");
        }
        assert_eq!(line.key(t0, true).1.len(), 1);
        for (cause, asked, here, reads, _) in &causes {
            assert_eq!(line.ask(t0, asked, here), [pass(9, reads)], "{cause}");
            assert_eq!(
                (says(&line, HERE), line.noted()),
                (Some(vec!["sudo on testhost as tester: id · refused".to_string()]), None),
                "a result that is still shown stays: {cause}"
            );
        }
        let mut line = Line::open();
        assert_eq!(line.ask(t0, &ask(None, &["id"], Some("/srv/app")), &tab), [], "a tab on the host");
    }

    #[test]
    fn a_row_that_does_not_fit_is_drawn_without_the_host_name_and_never_cut() {
        let t0 = Instant::now();
        let long = format!("{}.example", "a-long-host-name".repeat(6));
        let items = vec![
            (format!("sudo tester@{long}"), false),
            (format!("sudo a@b.{long}"), true),
            (format!("sudo b@b.{long}"), true),
        ];
        let ask = |host: &str| SudoAsk {
            id: 9,
            session: "s-1".into(),
            host: Hidden(Some(host.to_string())),
            words: Hidden(v(&["id"])),
            cwd: Hidden(None),
        };
        let cases = [
            (
                long.clone(),
                here(None, Some(&items)),
                format!("no host key is stored for {long} yet"),
                "no host key is stored for that host yet".to_string(),
            ),
            (
                format!("c.{long}"),
                here(None, Some(&items)),
                format!("no sudo password is stored for c.{long}"),
                "no sudo password is stored for that host".to_string(),
            ),
            (
                format!("root@{long}"),
                here(None, Some(&items)),
                format!("no sudo password is stored for root on {long}"),
                "no sudo password is stored for root on that host".to_string(),
            ),
            (
                format!("b.{long}"),
                here(None, Some(&items)),
                format!("more than one sudo user is stored for b.{long}; name one with --host USER@b.{long}"),
                "more than one sudo user is stored for that host; name one with --host USER@HOST".to_string(),
            ),
            (
                long.clone(),
                Here { windows_host: true, ..here(None, None) },
                format!("sudo runs on Linux or a Mac, and {long} is set as a Windows host"),
                "sudo runs on Linux or a Mac, and that host is set as a Windows host".to_string(),
            ),
        ];
        let width = |text: &str| text.chars().count() + 2;
        for (host, here, full, bare) in &cases {
            let mut line = Line::open();
            assert_eq!(line.ask(t0, &ask(host), here).len(), 1, "{host}");
            let at = |cols: usize| says(&line, Seen { cols, ..HERE });
            assert_eq!(at(width(full)), Some(vec![full.clone()]), "the whole sentence where it fits");
            assert_eq!(at(width(full) - 1), Some(vec![bare.clone()]), "else the one without the host's name");
            assert_eq!(at(width(bare)), Some(vec![bare.clone()]));
            assert_eq!(at(width(bare) - 1), None, "and nothing where that does not fit either");
            assert!(!bare.contains(&long) && full.contains(&long));
        }
        let mut line = Line::open();
        let plain = "the password store has not been made";
        assert_eq!(line.ask(t0, &ask("testhost"), &here(None, None)).len(), 1);
        assert_eq!(says(&line, Seen { cols: width(plain), ..HERE }), Some(vec![plain.to_string()]));
        assert_eq!(
            says(&line, Seen { cols: width(plain) - 1, ..HERE }),
            None,
            "a sentence without a name has one form"
        );
    }

    #[test]
    fn a_host_s_failure_after_the_touch_is_said_in_full_to_the_window_and_to_the_requester() {
        let t0 = Instant::now();
        let unbound = "no host key is stored for testhost yet";
        let mut line = running(t0);
        assert_eq!(
            line.ended(7, Ended::Told { text: unbound.to_string() }),
            [done(7, SudoOutcome::refused(unbound))],
            "nothing was tried, so this one stays a refusal"
        );
        assert_eq!(says(&line, HERE), one(unbound));
        for (text, alarm) in [
            ("the host key of testhost is not the stored one", true),
            ("testhost cannot be reached", false),
            ("cannot log in to testhost without a question", false),
            ("the login to testhost was not finished in 60 seconds (touch the security key when it blinks)", false),
        ] {
            let mut line = running(t0);
            assert_eq!(
                line.ended(7, Ended::Failed { text: text.to_string(), alarm }),
                [done(7, SudoOutcome::failed(text))],
                "the host was tried and the command did not start: failed, not refused"
            );
            assert_eq!(says(&line, HERE), one(text));
            let tones: Vec<Tone> = line.rows(true, 160).unwrap()[0].parts.iter().map(|(t, _)| *t).collect();
            assert_eq!(tones, [Tone::Dim, if alarm { Tone::Ask } else { Tone::Dim }]);
        }
    }

    const SWAPPED: [&str; 3] = ["rm", "-rf", "/srv"];

    fn asked_again(line: &mut Line, now: Instant, id: u64, session: &str) {
        let ask = SudoAsk { session: session.into(), ..asking(id, "testhost", &SWAPPED) };
        assert_eq!(line.ask(now, &ask, &here(None, Some(&labels()))), []);
    }

    fn swapped(tail: &str) -> Option<Vec<String>> {
        Some(vec![format!("sudo on testhost as tester: rm -rf /srv · {tail}")])
    }

    fn held(secs: u64) -> Option<Vec<String>> {
        swapped(&format!("a new command · the key is asked in {secs} s · Esc: refuse"))
    }

    fn asks_the_key(line: &mut Line, now: Instant) -> Option<u32> {
        match &line.tick(now, HERE)[..] {
            [Effect::Open { turn, .. }] => Some(*turn),
            [] => None,
            other => panic!("neither waiting nor asking the key: {other:?}"),
        }
    }

    #[test]
    fn after_a_request_left_unanswered_the_next_one_of_that_tab_is_shown_at_once_and_its_key_waits_longer_each_time() {
        let mut now = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, now, 1, "s-1");
        assert_eq!(says(&line, HERE), swapped(KEYS));
        assert_eq!(asks_the_key(&mut line, now), None);
        assert_eq!(asks_the_key(&mut line, at(now, 500)), Some(1), "a first request waits half a second only");
        for (id, wait) in [(2, 5), (3, 10), (4, 20), (5, 40), (6, 60), (7, 60)] {
            now = at(now, 1_000);
            assert_eq!(line.gone(now, id - 1), [Effect::CancelOpen]);
            asked_again(&mut line, now, id, "s-1");
            assert_eq!(says(&line, HERE), held(wait), "the new command is on the line before any key is asked");
            assert_eq!(asks_the_key(&mut line, now), None);
            assert_eq!(asks_the_key(&mut line, at(now, wait * 1_000 - 1)), None, "{wait} s are not over");
            assert_eq!(says(&line, HERE), held(1));
            now = at(now, wait * 1_000);
            assert!(asks_the_key(&mut line, now).is_some(), "after {wait} s the key is asked");
            assert_eq!(says(&line, HERE), swapped(KEYS));
        }
    }

    #[test]
    fn esc_a_key_window_without_an_answer_two_minutes_and_a_withdrawn_request_each_add_to_the_wait() {
        let mut now = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, now, 1, "s-1");
        assert_eq!(says(&line, HERE), swapped(KEYS));
        assert_eq!(line.key(now, true), (true, vec![done(1, SudoOutcome::refused(BY_ESC))]));

        asked_again(&mut line, now, 2, "s-1");
        assert_eq!(says(&line, HERE), held(5), "after Esc");
        assert_eq!(asks_the_key(&mut line, now), None);
        now = at(now, 5_000);
        let turn = asks_the_key(&mut line, now).expect("the key is asked");
        assert_eq!(line.opened(now, 2, turn, false, true), [done(2, SudoOutcome::refused(NOT_CONFIRMED))]);

        asked_again(&mut line, now, 3, "s-1");
        assert_eq!(says(&line, HERE), held(10), "after a key window that gave no answer");
        now = at(now, 120_000);
        assert_eq!(line.tick(now, HERE), [done(3, SudoOutcome::TimedOut)]);

        asked_again(&mut line, now, 4, "s-1");
        assert_eq!(says(&line, HERE), held(20), "after 2 minutes");
        assert_eq!(line.gone(now, 4), []);

        asked_again(&mut line, now, 5, "s-1");
        assert_eq!(says(&line, HERE), held(40), "after a withdrawn request");
        assert_eq!(asks_the_key(&mut line, now), None);
        now = at(now, 40_000);
        let turn = asks_the_key(&mut line, now).expect("the key is asked");
        assert_eq!(line.opened(now, 5, turn, true, true), [Effect::Answer(5, SudoStep::Running)]);
        assert_eq!(line.gone(now, 5), [Effect::Stop]);
        asked_again(&mut line, now, 6, "s-1");
        assert_eq!(says(&line, HERE), swapped(KEYS), "only the touch brought the half second back");
    }

    #[test]
    fn a_request_dropped_because_the_window_got_too_narrow_counts_as_an_end_without_a_touch() {
        let narrow = Seen { cols: 5, ..HERE };
        let t0 = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, t0, 1, "s-1");
        assert_eq!(asks_the_key(&mut line, t0), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 500)), Some(1));
        assert_eq!(line.tick(at(t0, 600), narrow), [Effect::CancelOpen], "the key window is taken back");
        assert_eq!(line.tick(at(t0, 700), narrow), [pass(1, NO_ITEM)], "and the request is passed on");
        asked_again(&mut line, at(t0, 800), 2, "s-1");
        assert_eq!(line.counts(), Some(5), "no touch ended the first request: the next one waits");

        let mut line = Line::open();
        asked_again(&mut line, t0, 1, "s-1");
        assert_eq!(asks_the_key(&mut line, t0), None, "the line is shown and the key is not asked yet");
        assert_eq!(line.tick(at(t0, 100), narrow), [pass(1, NO_ITEM)]);
        asked_again(&mut line, at(t0, 200), 2, "s-1");
        assert_eq!(line.counts(), Some(5), "the same from the waiting line after it was shown");
        assert_eq!(line.tick(at(t0, 300), narrow), [pass(2, NO_ITEM)]);
        asked_again(&mut line, at(t0, 400), 3, "s-1");
        assert_eq!(line.counts(), Some(10), "and each such end adds to the wait");
    }

    #[test]
    fn only_a_touch_or_ten_quiet_minutes_end_the_waiting() {
        for act in ["touch", "cancel", "esc", "ten minutes", "almost ten minutes"] {
            let t0 = Instant::now();
            let mut line = Line::open();
            asked_again(&mut line, t0, 1, "s-1");
            assert_eq!(line.gone(t0, 1), []);
            asked_again(&mut line, t0, 2, "s-1");
            assert_eq!(line.gone(t0, 2), []);
            asked_again(&mut line, t0, 3, "s-1");
            assert_eq!(says(&line, HERE), held(10), "{act}: two requests in a row were left unanswered");
            assert_eq!(asks_the_key(&mut line, t0), None);
            let mut now = at(t0, 10_000);
            match act {
                "touch" => {
                    let turn = asks_the_key(&mut line, now).expect("the key is asked");
                    assert_eq!(line.opened(t0, 3, turn, true, true), [Effect::Answer(3, SudoStep::Running)]);
                    assert_eq!(line.gone(now, 3), [Effect::Stop]);
                }
                "cancel" => {
                    let turn = asks_the_key(&mut line, now).expect("the key is asked");
                    let refused = [done(3, SudoOutcome::refused(NOT_CONFIRMED))];
                    assert_eq!(line.opened(t0, 3, turn, false, true), refused);
                }
                "esc" => assert_eq!(line.key(now, true), (true, vec![done(3, SudoOutcome::refused(BY_ESC))])),
                quiet => {
                    assert_eq!(line.gone(now, 3), []);
                    now = at(now, if quiet == "ten minutes" { 600_000 } else { 599_999 });
                }
            }
            asked_again(&mut line, now, 4, "s-1");
            if matches!(act, "cancel" | "esc" | "almost ten minutes") {
                assert_eq!(says(&line, HERE), held(20), "{act}: the third in a row waits 20 s");
                continue;
            }
            assert_eq!(says(&line, HERE), swapped(KEYS), "{act}");
            assert_eq!(asks_the_key(&mut line, now), None);
            assert!(asks_the_key(&mut line, at(now, 500)).is_some(), "{act}: half a second is enough again");
        }
    }

    #[test]
    fn the_wait_counts_only_while_the_line_is_seen_and_is_served_once() {
        let t0 = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, t0, 1, "s-1");
        assert_eq!(line.gone(t0, 1), []);
        asked_again(&mut line, t0, 2, "s-1");
        assert_eq!(says(&line, AWAY), swapped("waiting for this window"));
        assert_eq!(line.counts(), Some(5));
        assert_eq!(asks_the_key(&mut line, t0), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 3_000)), None);
        assert_eq!((says(&line, HERE), line.counts()), (held(2), Some(2)));
        assert_eq!(line.tick(at(t0, 3_100), COVERED), []);
        assert_eq!(says(&line, HERE), held(5), "out of sight: the 5 s start anew");
        assert_eq!(line.tick(at(t0, 3_150), AWAY), []);
        assert_eq!(asks_the_key(&mut line, at(t0, 3_200)), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 8_199)), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 8_200)), Some(1));
        assert_eq!(line.counts(), None);
        assert_eq!(line.tick(at(t0, 8_300), COVERED), [Effect::CancelOpen]);
        assert_eq!(asks_the_key(&mut line, at(t0, 8_400)), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 8_900)), Some(2), "the wait was served: half a second again");
    }

    #[test]
    fn the_wait_belongs_to_the_window_so_another_tab_s_request_waits_as_well() {
        let t0 = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, t0, 1, "s-1");
        assert_eq!(line.gone(t0, 1), []);
        asked_again(&mut line, t0, 2, "s-2");
        assert_eq!(line.counts(), Some(5), "another tab's request waits too");
        assert_eq!(asks_the_key(&mut line, at(t0, 4_999)), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 5_000)), None);
        assert_eq!(asks_the_key(&mut line, at(t0, 9_999)), Some(1), "5 s from the first tick that saw the line");
        let late = at(t0, 120_000);
        assert_eq!(line.tick(late, HERE), [Effect::CancelOpen, done(2, SudoOutcome::TimedOut)]);
        asked_again(&mut line, late, 3, "s-1");
        assert_eq!(line.counts(), Some(10), "two ends without a touch, whichever tab asked");
    }

    #[test]
    fn a_window_too_narrow_for_the_waiting_line_refuses_the_request_as_too_long_to_show() {
        let t0 = Instant::now();
        let mut line = Line::open();
        asked_again(&mut line, t0, 1, "s-1");
        assert_eq!(line.gone(t0, 1), []);
        asked_again(&mut line, t0, 2, "s-1");
        let top = "sudo on testhost as tester · a new command · the key is asked in 5 s · Esc: refuse";
        let wide = Seen { cols: top.chars().count() + 2, ..HERE };
        let narrow = Seen { cols: wide.cols - 1, ..HERE };
        assert_eq!(says(&line, wide), Some(vec![top.to_string(), "rm -rf /srv".to_string()]));
        assert_eq!(says(&line, narrow), None);
        assert_eq!(line.tick(t0, wide), []);
        assert_eq!(line.tick(at(t0, 100), narrow), [pass(2, NO_ITEM)]);
        assert_eq!(says(&line, HERE), Some(vec!["the command is too long to show".to_string()]));
    }

    #[test]
    fn a_request_that_went_away_stops_what_it_started() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.gone(t0, 8), []);
        assert_eq!(line.gone(t0, 7), []);
        assert_eq!(says(&line, HERE), None);
        let mut line = opening(t0);
        assert_eq!(line.gone(t0, 7), [Effect::CancelOpen]);
        assert_eq!(line.opened(t0, 7, 1, true, true), []);
        let mut line = opening(t0);
        line.opened(t0, 7, 1, true, true);
        assert_eq!(line.gone(t0, 7), [Effect::Stop]);
        assert_eq!(line.granted(7), []);
        let mut line = running(t0);
        assert_eq!(line.gone(t0, 7), [Effect::Stop]);
        assert_eq!(line.ended(7, Ended::Stopped), []);
    }
}

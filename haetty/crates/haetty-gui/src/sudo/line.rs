use std::time::{Duration, Instant};

use haetty_proto::client::SUDO_LINE_TAKEN;
use haetty_proto::wire::{Secret as Hidden, SudoAsk, SudoOutcome, SudoStep};

use super::plan::{Asked, Plan, Row, Tone, Unfit, NO_ITEM};

pub const WAIT: Duration = haetty_proto::sudo_time::LINE;
pub const SEEN_FOR: Duration = Duration::from_millis(500);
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
    stage: Stage,
}

pub struct Line {
    cur: Option<Cur>,
    run_open: bool,
    turns: u32,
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

impl Line {
    pub fn closed() -> Line {
        Line { cur: None, run_open: false, turns: 0 }
    }

    #[cfg(test)]
    pub fn open() -> Line {
        Line { cur: None, run_open: true, turns: 0 }
    }

    fn live(&self) -> Option<&Cur> {
        self.cur.as_ref().filter(|c| !matches!(c.stage, Stage::Over { .. }))
    }

    pub fn session(&self) -> Option<&str> {
        self.cur.as_ref().map(|c| c.session.as_str())
    }

    #[cfg(test)]
    pub fn id(&self) -> Option<u64> {
        self.live().map(|c| c.id)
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
                self.cur = Some(Cur {
                    id: ask.id,
                    session: ask.session.clone(),
                    plan,
                    arrived: now,
                    stage: Stage::Waiting { seen_since: None },
                });
                vec![]
            }
            Err(why) => vec![pass(ask.id, why.says())],
        }
    }

    pub fn tick(&mut self, now: Instant, seen: Seen) -> Vec<Effect> {
        let turns = &mut self.turns;
        let Some(c) = self.cur.as_mut() else { return vec![] };
        let late = now.saturating_duration_since(c.arrived) >= WAIT;
        let fits = c.plan.waiting(seen.cols).is_some();
        let id = c.id;
        match c.stage {
            Stage::Waiting { .. } if late => {
                c.stage = over(SAYS_TIMED_OUT);
                vec![done(id, SudoOutcome::TimedOut)]
            }
            Stage::Waiting { .. } if !fits => {
                self.cur = None;
                vec![pass(id, NO_ITEM)]
            }
            Stage::Waiting { ref mut seen_since } if seen.focused && seen.shown => {
                let since = *seen_since.get_or_insert(now);
                if now.saturating_duration_since(since) < SEEN_FOR {
                    return vec![];
                }
                let label = Hidden(c.plan.label());
                let left = WAIT.saturating_sub(now.saturating_duration_since(c.arrived));
                *turns += 1;
                c.stage = Stage::Opening { turn: *turns };
                vec![Effect::Open { id, turn: *turns, label, left }]
            }
            Stage::Waiting { ref mut seen_since } => {
                *seen_since = None;
                vec![]
            }
            Stage::Opening { .. } if late => {
                c.stage = over(SAYS_TIMED_OUT);
                vec![Effect::CancelOpen, done(id, SudoOutcome::TimedOut)]
            }
            Stage::Opening { .. } if !seen.shown || !fits => {
                c.stage = Stage::Waiting { seen_since: None };
                vec![Effect::CancelOpen]
            }
            Stage::Opening { .. } | Stage::Granting | Stage::Running | Stage::Over { .. } => vec![],
        }
    }

    pub fn opened(&mut self, id: u64, turn: u32, given: bool, shown: bool) -> Vec<Effect> {
        let run_open = self.run_open;
        let Some(c) = self.cur.as_mut().filter(|c| c.id == id && c.stage == Stage::Opening { turn }) else {
            return vec![];
        };
        if given && !shown {
            c.stage = Stage::Waiting { seen_since: None };
            return vec![];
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

    pub fn key(&mut self, esc: bool) -> (bool, Vec<Effect>) {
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
        c.stage = over(SAYS_REFUSED);
        effects.push(done(id, SudoOutcome::refused(BY_ESC)));
        (true, effects)
    }

    pub fn gone(&mut self, id: u64) -> Vec<Effect> {
        let Some(c) = self.live().filter(|c| c.id == id) else { return vec![] };
        let effects = match c.stage {
            Stage::Opening { .. } => vec![Effect::CancelOpen],
            Stage::Granting | Stage::Running => vec![Effect::Stop],
            Stage::Waiting { .. } | Stage::Over { .. } => vec![],
        };
        self.cur = None;
        effects
    }

    pub fn rows(&self, focused: bool, cols: usize) -> Option<Vec<Row>> {
        let c = self.cur.as_ref()?;
        match &c.stage {
            Stage::Waiting { .. } if !focused => Some(c.plan.with(SAYS_WAITING, Tone::Normal, Tone::Normal, cols)),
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
        assert_eq!(line.opened(7, 1, true, true), [Effect::Answer(7, SudoStep::Running)]);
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
        assert_eq!(line.opened(7, 1, true, true), [], "an answer of the key after that starts nothing");
        assert_eq!(line.tick(at(t0, 800), HERE), []);
        assert_eq!(line.tick(at(t0, 1_300), HERE), [open(2, 118_700)], "seen again for half a second");
        assert_eq!(line.opened(7, 1, false, true), [], "the late answer of the window that was taken back");
        assert_eq!(line.opened(7, 1, true, true), []);
        line.unopened(7, 1);
        assert_eq!(line.tick(at(t0, 1_400), HERE), [], "still asking the key the second time");
        line.unopened(7, 2);
        assert_eq!(line.tick(at(t0, 1_500), HERE), [], "a key window that could not open is tried again");
        assert_eq!(line.tick(at(t0, 2_000), HERE), [open(3, 118_000)]);
        assert_eq!(line.opened(7, 3, true, true), [Effect::Answer(7, SudoStep::Running)]);
        let mut line = opening(t0);
        assert_eq!(line.tick(at(t0, 700), Seen { cols: 20, ..HERE }), [Effect::CancelOpen], "too narrow to draw");
        assert_eq!(line.tick(at(t0, 800), Seen { cols: 20, ..HERE }), [pass(7, NO_ITEM)]);
        assert_eq!((says(&line, HERE), line.session()), (None, None), "a request that was passed leaves no row");
    }

    #[test]
    fn enter_y_and_every_other_key_confirm_nothing_and_esc_refuses() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.key(false), (false, vec![]));
        assert_eq!(line.tick(at(t0, 100), HERE), []);
        assert_eq!(line.key(false), (false, vec![]), "a key while the line shows");
        let mut line = opening(t0);
        assert_eq!(line.key(false), (false, vec![]), "a key while the security key is asked");
        let mut line = running(t0);
        assert_eq!(line.key(false), (false, vec![]));
        assert_eq!(line.key(true), (false, vec![]), "Esc does not stop a run and goes to the program");

        let mut line = waiting(t0);
        assert_eq!(line.key(true), (true, vec![done(7, SudoOutcome::refused(BY_ESC))]));
        assert_eq!(says(&line, HERE), one("refused"));
        assert_eq!(line.tick(at(t0, 5_000), HERE), [], "a refused request asks for no key");
        assert_eq!(line.key(false), (false, vec![]));
        assert_eq!(says(&line, HERE), None, "the next key takes the line away");
        let mut line = opening(t0);
        assert_eq!(line.key(true), (true, vec![Effect::CancelOpen, done(7, SudoOutcome::refused(BY_ESC))]));
        assert_eq!(line.opened(7, 1, true, true), [], "a key answer that comes after Esc runs nothing");
        let mut line = opening(t0);
        line.opened(7, 1, true, true);
        assert_eq!(line.key(true), (true, vec![Effect::Stop, done(7, SudoOutcome::refused(BY_ESC))]));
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
        assert_eq!(line.opened(8, 1, true, true), [], "an answer for another request");
        assert_eq!(line.opened(7, 1, true, true), [Effect::Answer(7, SudoStep::Running)]);
        assert_eq!(line.opened(7, 1, true, true), [], "one request for a run for one answer of the key");
        assert_eq!(says(&line, HERE), one("running"));
        let effects = line.granted(7);
        let [Effect::Run { id: 7, plan }] = &effects[..] else { panic!("a run: {effects:?}") };
        assert_eq!(plan.command(), "id -u");
        assert_eq!(line.granted(7), [], "one run for one grant");
        let mut line = waiting(t0);
        assert_eq!(line.opened(7, 1, true, true), [], "an answer nobody asked the key for");
    }

    #[test]
    fn a_line_whose_run_is_not_opened_refuses_after_the_key_s_answer() {
        let t0 = Instant::now();
        let mut line = opening_in(Line::closed(), t0);
        assert_eq!(line.opened(7, 1, true, true), [done(7, SudoOutcome::refused(NOT_OPENED))]);
        assert_eq!(
            opening_in(Line::closed(), t0).opened(7, 1, false, true),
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
        assert_eq!(line.opened(7, 1, true, true), []);
        let mut line = running(t0);
        assert_eq!(line.tick(at(t0, 900_000), COVERED), [], "a run that began is not cut by the wait");
        assert_eq!(line.next_wake(t0), None);
        assert!(waiting(t0).next_wake(t0).is_some() && opening(t0).next_wake(t0).is_some());
    }

    #[test]
    fn a_touch_while_the_line_is_not_drawn_confirms_nothing_and_a_turn_number_is_never_used_twice() {
        let t0 = Instant::now();
        let mut line = opening(t0);
        assert_eq!(line.opened(7, 1, true, false), [], "the line was covered when the key answered");
        assert_eq!(says(&line, HERE), one(KEYS));
        assert_eq!(line.opened(7, 1, true, true), [], "that answer is spent");
        assert_eq!(line.tick(at(t0, 600), HERE), []);
        assert_eq!(line.tick(at(t0, 1100), HERE), [open(2, 118_900)]);
        assert_eq!(line.key(true), (true, vec![Effect::CancelOpen, done(7, SudoOutcome::refused(BY_ESC))]));

        let t1 = at(t0, 5000);
        assert_eq!(line.ask(t1, &asking(1, "testhost", &["id", "-u"]), &here(Some("far"), Some(&labels()))), []);
        assert_eq!(line.tick(t1, HERE), []);
        let effects = line.tick(at(t1, 500), HERE);
        assert!(matches!(effects[..], [Effect::Open { id: 1, turn: 3, .. }]), "{effects:?}");
        assert_eq!(line.opened(1, 1, true, true), [], "a late answer for the first request's first turn");
        assert_eq!(line.opened(1, 2, true, true), [], "and for its second");
        assert_eq!(line.opened(1, 3, true, true), [Effect::Answer(1, SudoStep::Running)]);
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
        assert_eq!(line.opened(7, 1, false, true), [done(7, SudoOutcome::refused(NOT_CONFIRMED))]);
        assert_eq!(says(&line, HERE), one("refused"));
        assert_eq!(line.opened(7, 1, true, true), [], "one answer for one request to the key");
        assert_eq!(line.ended(7, Ended::PasswordRefused), []);
    }

    #[test]
    fn what_a_window_cannot_show_it_passes_on_and_only_a_person_or_a_run_ends_the_request() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        let second = asking(8, "testhost", &["id"]);
        assert_eq!(line.ask(t0, &second, &here(None, Some(&labels()))), [pass(8, SUDO_LINE_TAKEN)]);
        assert_eq!(line.key(true).1.len(), 1);
        assert_eq!(line.ask(t0, &second, &here(None, Some(&labels()))), [], "a line that is over gives way");
        assert_eq!(says(&line, HERE), Some(vec![format!("sudo on testhost as tester: id · {KEYS}")]));

        let mut line = waiting(t0);
        assert_eq!(line.tick(t0, Seen { cols: 5, ..HERE }), [pass(7, NO_ITEM)]);
        assert_eq!(line.tick(at(t0, 5_000), HERE), []);
    }

    #[test]
    fn a_request_the_window_does_not_take_is_passed_with_the_one_sentence_or_one_of_six_and_leaves_no_row() {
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
        let causes = [
            (
                "no host is named",
                ask(None, &["id"], None),
                here(None, None),
                "sudo runs on Linux or a Mac; name a host with --host",
            ),
            (
                "a tab whose own name is no host name",
                ask(None, &["id"], None),
                here(Some("a,b"), Some(&items)),
                NO_ITEM,
            ),
            (
                "a Windows host",
                ask(Some("elsewhere"), &["id"], None),
                Here { windows_host: true, ..here(None, None) },
                "sudo runs on Linux or a Mac, and that host is set as a Windows host",
            ),
            (
                "a folder that is no path there",
                ask(None, &["id"], Some("C:\\x")),
                here(Some("testhost"), Some(&items)),
                NO_ITEM,
            ),
            ("no store", ask(Some("testhost"), &["id"], None), here(None, None), NO_ITEM),
            ("no item", ask(Some("elsewhere"), &["id"], None), here(None, Some(&items)), NO_ITEM),
            ("another user", ask(Some("root@testhost"), &["id"], None), here(None, Some(&items)), NO_ITEM),
            ("two users and none named", ask(Some("two"), &["id"], None), here(None, Some(&items)), NO_ITEM),
            ("no host key", ask(Some("openhost"), &["id"], None), here(None, Some(&items)), NO_ITEM),
            ("not a host name", ask(Some("a,b"), &["id"], None), here(None, None), name),
            ("not a port", ask(Some("testhost:0"), &["id"], None), here(None, None), name),
            ("no word", ask(Some("testhost"), &[], None), here(None, None), words),
            ("a word that cannot be shown", ask(Some("testhost"), &["a\nb"], None), here(None, None), words),
            ("no ssh", ask(Some("testhost"), &["id"], None), no_ssh, "this machine has no system ssh"),
            (
                "a window that is not on Windows",
                ask(Some("testhost"), &["id"], None),
                not_windows,
                "haetty sudo starts from a window on Windows only, for now",
            ),
        ];
        let mut line = Line::open();
        for (cause, asked, here, reads) in &causes {
            assert_eq!(line.ask(t0, asked, here), [pass(9, reads)], "{cause}");
            assert_eq!((says(&line, HERE), says(&line, AWAY), line.session()), (None, None, None), "{cause}");
            assert_eq!((line.tick(at(t0, 5_000), HERE), line.next_wake(t0)), (vec![], None), "{cause}");
        }
        assert_eq!(line.ask(t0, &ask(Some("testhost"), &["id"], None), &stored), [], "the one that fits");
        for (cause, asked, here, _) in &causes {
            assert_eq!(
                line.ask(t0, asked, here),
                [pass(9, "another sudo request is waiting in this window")],
                "the line is taken, whatever else is wrong: {cause}"
            );
        }
        assert_eq!(line.key(true).1.len(), 1);
        for (cause, asked, here, reads) in &causes {
            assert_eq!(line.ask(t0, asked, here), [pass(9, reads)], "{cause}");
            assert_eq!(
                says(&line, HERE),
                Some(vec!["sudo on testhost as tester: id · refused".to_string()]),
                "a result that is still shown stays: {cause}"
            );
        }
        let mut line = Line::open();
        assert_eq!(line.ask(t0, &ask(None, &["id"], Some("/srv/app")), &tab), [], "a tab on the host");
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

    #[test]
    fn a_request_that_went_away_stops_what_it_started() {
        let t0 = Instant::now();
        let mut line = waiting(t0);
        assert_eq!(line.gone(8), []);
        assert_eq!(line.gone(7), []);
        assert_eq!(says(&line, HERE), None);
        let mut line = opening(t0);
        assert_eq!(line.gone(7), [Effect::CancelOpen]);
        assert_eq!(line.opened(7, 1, true, true), []);
        let mut line = opening(t0);
        line.opened(7, 1, true, true);
        assert_eq!(line.gone(7), [Effect::Stop]);
        assert_eq!(line.granted(7), []);
        let mut line = running(t0);
        assert_eq!(line.gone(7), [Effect::Stop]);
        assert_eq!(line.ended(7, Ended::Stopped), []);
    }
}

use std::time::{Duration, Instant};

use haetty_proto::wire::{DaemonMsg, Role, Secret, SessionId, SudoAsk, SudoOutcome, SudoStep};

use crate::{ClientId, Daemon};

pub(crate) const WAIT: Duration = haetty_proto::sudo_time::UNGRANTED;
pub(crate) const RUN_WAIT: Duration = haetty_proto::sudo_time::GRANTED;
const MAX_WORDS: usize = 256;
const MAX_BYTES: usize = 64 << 10;
const MAX_HOST: usize = 255;
const NO_FIT: &str = haetty_proto::client::NO_SUDO_FIT;
const NO_COMMAND: &str = "no command was given";
const TOO_LONG: &str = "the command is too long";
const BAD_HOST: &str = "the host name is empty or too long";
const MAX_PENDING: usize = 16;
const MAX_REASON: usize = 300;

struct Pending {
    id: u64,
    from: ClientId,
    req: u32,
    session: SessionId,
    host: String,
    asked: Vec<ClientId>,
    runs: Option<ClientId>,
    until: Instant,
    own: Option<&'static str>,
    plain: bool,
}

impl Pending {
    fn grant(&mut self, to: ClientId, now: Instant) -> Vec<ClientId> {
        let others = self.asked.iter().copied().filter(|w| *w != to).collect();
        self.asked = vec![to];
        self.runs = Some(to);
        self.until = now + RUN_WAIT;
        others
    }

    fn passed(&mut self, by: ClientId, reason: &str) {
        self.asked.retain(|w| *w != by);
        match haetty_proto::client::SUDO_OWN.iter().find(|own| **own == reason) {
            Some(own) => self.own = Some(*own),
            None => self.plain = true,
        }
    }

    fn unshown(&self) -> SudoOutcome {
        SudoOutcome::refused(self.own.filter(|_| !self.plain).unwrap_or(NO_FIT))
    }

    fn cut_short(&self, before: SudoOutcome) -> SudoOutcome {
        if self.runs.is_some() {
            SudoOutcome::Interrupted
        } else {
            before
        }
    }
}

#[derive(Default)]
pub(crate) struct Sudo {
    next: u64,
    pending: Vec<Pending>,
}

impl Sudo {
    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.pending.iter().map(|p| p.until).min()
    }

    fn take_due(&mut self, now: Instant) -> Option<Pending> {
        let at = self.pending.iter().position(|p| p.until <= now)?;
        Some(self.pending.remove(at))
    }
}

fn host_word(host: Option<&str>) -> String {
    let host = host.unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    host.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':')).take(200).collect()
}

fn clipped(reason: &str) -> String {
    reason.chars().filter(|c| !c.is_control()).take(MAX_REASON).collect()
}

impl Daemon {
    fn sudo_event(&mut self, session: &str, host: &str, outcome: &SudoOutcome) {
        self.event("sudo_request", session, &[("host", host), ("outcome", outcome.word())]);
    }

    fn sudo_windows(&self, from: ClientId, session: &str) -> Vec<ClientId> {
        let mut v: Vec<ClientId> = self
            .clients
            .iter()
            .filter(|(id, cl)| **id != from && cl.role == Role::Control && cl.subs.contains_key(session))
            .map(|(id, _)| *id)
            .collect();
        v.sort_unstable();
        v
    }

    pub(crate) fn sudo_request(
        &mut self,
        c: ClientId,
        req: u32,
        session: Option<SessionId>,
        host: Secret<Option<String>>,
        words: Secret<Vec<String>>,
        cwd: Secret<Option<String>>,
    ) {
        let shown_host = host_word(host.0.as_deref());
        let bytes: usize = words.0.iter().map(String::len).sum::<usize>() + cwd.0.as_ref().map_or(0, String::len);
        let session_id = session.clone().unwrap_or_default();
        let asked = match &session {
            Some(s) if self.sessions.contains_key(s) => self.sudo_windows(c, s),
            _ => vec![],
        };
        let malformed = if words.0.first().is_none_or(String::is_empty) {
            Some(NO_COMMAND)
        } else if words.0.len() > MAX_WORDS || bytes > MAX_BYTES {
            Some(TOO_LONG)
        } else if host.0.as_ref().is_some_and(|h| h.is_empty() || h.len() > MAX_HOST) {
            Some(BAD_HOST)
        } else {
            None
        };
        let unplaced = session.is_none()
            || !self.sessions.contains_key(&session_id)
            || asked.is_empty()
            || self.sudo.pending.len() >= MAX_PENDING;
        if let Some(why) = malformed.or(unplaced.then_some(NO_FIT)) {
            let outcome = SudoOutcome::refused(why);
            self.sudo_event(&session_id, &shown_host, &outcome);
            self.reply(c, DaemonMsg::SudoResult { req, outcome });
            return;
        }
        self.sudo.next += 1;
        let id = self.sudo.next;
        for w in &asked {
            let ask =
                SudoAsk { id, session: session_id.clone(), host: host.clone(), words: words.clone(), cwd: cwd.clone() };
            self.reply(*w, DaemonMsg::SudoAsk(Box::new(ask)));
        }
        self.sudo.pending.push(Pending {
            id,
            from: c,
            req,
            session: session_id,
            host: shown_host,
            asked,
            runs: None,
            until: Instant::now() + WAIT,
            own: None,
            plain: false,
        });
    }

    fn sudo_end(&mut self, p: Pending, outcome: SudoOutcome, skip: Option<ClientId>) {
        for w in p.asked.iter().filter(|w| Some(**w) != skip) {
            self.reply(*w, DaemonMsg::SudoGone { id: p.id });
        }
        self.sudo_event(&p.session, &p.host, &outcome);
        self.reply(p.from, DaemonMsg::SudoResult { req: p.req, outcome });
    }

    pub(crate) fn sudo_answer(&mut self, c: ClientId, id: u64, step: SudoStep) {
        let Some(at) = self.sudo.pending.iter().position(|p| p.id == id && p.asked.contains(&c)) else { return };
        let runs = self.sudo.pending[at].runs;
        match step {
            SudoStep::Pass { .. } | SudoStep::Running if runs.is_some() => {}
            SudoStep::Pass { reason } => {
                self.sudo.pending[at].passed(c, &reason);
                if self.sudo.pending[at].asked.is_empty() {
                    let p = self.sudo.pending.remove(at);
                    let outcome = p.unshown();
                    self.sudo_end(p, outcome, None);
                }
            }
            SudoStep::Running => {
                for w in self.sudo.pending[at].grant(c, Instant::now()) {
                    self.reply(w, DaemonMsg::SudoGone { id });
                }
                self.reply(c, DaemonMsg::SudoGrant { id });
            }
            SudoStep::Done(
                SudoOutcome::Ran { .. }
                | SudoOutcome::PasswordRefused
                | SudoOutcome::Interrupted
                | SudoOutcome::Failed { .. },
            ) if runs != Some(c) => {}
            SudoStep::Done(outcome) => {
                let outcome = match outcome {
                    SudoOutcome::Refused { reason } => SudoOutcome::Refused { reason: clipped(&reason) },
                    SudoOutcome::Failed { reason } => SudoOutcome::Failed { reason: clipped(&reason) },
                    other => other,
                };
                let p = self.sudo.pending.remove(at);
                self.sudo_end(p, outcome, Some(c));
            }
        }
    }

    pub(crate) fn sudo_client_gone(&mut self, c: ClientId) {
        while let Some(at) = self.sudo.pending.iter().position(|p| p.from == c) {
            let p = self.sudo.pending.remove(at);
            for w in &p.asked {
                self.reply(*w, DaemonMsg::SudoGone { id: p.id });
            }
            let outcome = p.cut_short(SudoOutcome::refused(NO_FIT));
            self.sudo_event(&p.session, &p.host, &outcome);
        }
        for p in &mut self.sudo.pending {
            p.asked.retain(|w| *w != c);
        }
        while let Some(at) = self.sudo.pending.iter().position(|p| p.asked.is_empty()) {
            let p = self.sudo.pending.remove(at);
            let outcome = p.cut_short(SudoOutcome::refused(NO_FIT));
            self.sudo_end(p, outcome, None);
        }
    }

    pub(crate) fn sudo_session_gone(&mut self, session: &str) {
        while let Some(at) = self.sudo.pending.iter().position(|p| p.session == session) {
            let p = self.sudo.pending.remove(at);
            let outcome = p.cut_short(SudoOutcome::refused(NO_FIT));
            self.sudo_end(p, outcome, None);
        }
    }

    pub(crate) fn sudo_tick(&mut self, now: Instant) {
        while let Some(p) = self.sudo.take_due(now) {
            let outcome = p.cut_short(SudoOutcome::TimedOut);
            self.sudo_end(p, outcome, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(id: u64, until: Instant) -> Pending {
        Pending {
            id,
            from: 1,
            req: 1,
            session: "s".into(),
            host: String::new(),
            asked: vec![2, 3, 4],
            runs: None,
            until,
            own: None,
            plain: false,
        }
    }

    #[test]
    fn a_request_every_window_passed_keeps_a_sentence_of_the_six_causes_only_when_no_window_said_another() {
        use haetty_proto::client::{SUDO_LINE_TAKEN, SUDO_NO_SSH, SUDO_OWN};
        let t0 = Instant::now();
        assert_eq!(NO_FIT, "the request cannot be confirmed in this window");
        assert_eq!(pending(1, t0).unshown(), SudoOutcome::refused(NO_FIT), "windows that went away said nothing");
        for own in SUDO_OWN {
            let mut p = pending(1, t0);
            p.passed(2, own);
            assert_eq!((p.asked.clone(), p.unshown()), (vec![3, 4], SudoOutcome::refused(own)));
        }
        let mut p = pending(1, t0);
        p.passed(2, SUDO_LINE_TAKEN);
        p.passed(3, SUDO_NO_SSH);
        assert_eq!(p.unshown(), SudoOutcome::refused(SUDO_NO_SSH), "the last of them");
        p.passed(4, NO_FIT);
        assert_eq!(p.unshown(), SudoOutcome::refused(NO_FIT), "one window of the store's kind, and the one sentence");
        for other in ["no sudo password is stored for testhost", "", "this machine has no system ssh ", "x"] {
            let mut p = pending(1, t0);
            p.passed(2, SUDO_NO_SSH);
            p.passed(3, other);
            p.passed(4, SUDO_NO_SSH);
            assert_eq!(p.unshown(), SudoOutcome::refused(NO_FIT), "{other:?} is passed on to nobody");
        }
    }

    #[test]
    fn a_request_is_due_after_its_wait_and_a_granted_one_only_after_the_run_s_own_limit() {
        let t0 = Instant::now();
        let mut s = Sudo::default();
        assert_eq!(s.next_deadline(), None);
        s.pending.push(pending(1, t0 + WAIT));
        s.pending.push(pending(2, t0 + WAIT));
        s.pending.push(pending(3, t0 + Duration::from_secs(5)));
        assert_eq!(s.pending[1].grant(3, t0 + Duration::from_secs(100)), [2, 4]);
        assert_eq!((s.pending[1].asked.clone(), s.pending[1].runs), (vec![3], Some(3)));
        assert_eq!(s.next_deadline(), Some(t0 + Duration::from_secs(5)));
        assert!(s.take_due(t0 + Duration::from_secs(4)).is_none());
        assert_eq!(s.take_due(t0 + Duration::from_secs(5)).map(|p| p.id), Some(3));
        assert!(s.take_due(t0 + Duration::from_secs(134)).is_none());
        let first = s.take_due(t0 + WAIT).expect("the request nobody started");
        assert_eq!((first.id, first.cut_short(SudoOutcome::TimedOut)), (1, SudoOutcome::TimedOut));
        assert!(s.take_due(t0 + Duration::from_secs(100) + RUN_WAIT - Duration::from_secs(1)).is_none());
        let run = s.take_due(t0 + Duration::from_secs(100) + RUN_WAIT).expect("the granted request");
        assert_eq!((run.id, run.cut_short(SudoOutcome::TimedOut)), (2, SudoOutcome::Interrupted));
        assert_eq!(s.next_deadline(), None);
    }

    #[test]
    fn the_host_in_the_event_is_what_follows_the_last_at_sign_in_host_name_characters_only() {
        assert_eq!(host_word(None), "");
        assert_eq!(host_word(Some("testhost")), "testhost");
        assert_eq!(host_word(Some("tester@testhost")), "testhost");
        assert_eq!(host_word(Some("a@b@test-host.example:22")), "test-host.example:22");
        assert_eq!(host_word(Some("te\nst\u{1b}[31m\u{202e}ho st")), "test31mhost");
        assert_eq!(host_word(Some(&"h".repeat(300))).len(), 200);
        assert_eq!(clipped(&format!("a\nb{}", "x".repeat(400))).len(), MAX_REASON);
    }
}

use haetty_cc::msg;
use haetty_core::NotPasted;
use haetty_proto::wire::{DaemonMsg, MessageState, ProgramMark, ProgramState};

use crate::{peer, programs, Daemon, Sess};

const BY: &str = if peer::CHECKED { "outside_tabs" } else { "unchecked" };

fn taker(s: &Sess) -> Option<ProgramMark> {
    if s.claude.is_some() || s.held.is_some() {
        return None;
    }
    s.info.program_mark.filter(|m| msg::takes_messages(m.program))
}

impl Daemon {
    pub(crate) fn person_takes(&self, sid: &str) -> bool {
        self.sessions.get(sid).is_some_and(|s| taker(s).is_some())
    }

    pub(crate) fn take_message(&mut self, sid: &str, id: u64) -> Result<u64, String> {
        let m = self.book.get(id).filter(|m| m.to.as_deref() == Some(sid));
        let m = m.cloned().ok_or_else(|| format!("no message {id} waits in session {sid}"))?;
        if m.state != MessageState::Queued {
            return Err(format!("message {id} does not wait any more"));
        }
        let s = self.sessions.get(sid).ok_or_else(|| format!("no session {sid}"))?;
        if s.claude.is_some() {
            return Err("Claude Code gets its messages when its turn ends".into());
        }
        let mark = taker(s).ok_or_else(|| format!("no program that takes messages runs in session {sid} now"))?;
        let name = mark.program.name();
        if mark.state == ProgramState::Asking || s.osc_asks {
            return Err(msg::asks_now(name));
        }
        if !programs::still_there(mark, s.info.pid) {
            return Err(format!("{name} does not run in session {sid} any more; nothing was pasted"));
        }
        let from = m.remote.as_ref().filter(|r| !r.out).map(|r| r.host.clone());
        if let Some(host) = &from {
            if let Err((key, why)) = self.remote_refusal(host, sid) {
                let _ = self.cancel_message(id, key);
                return Err(why);
            }
        }
        let s = self.sessions.get_mut(sid).ok_or_else(|| format!("no session {sid}"))?;
        let live = s.session.live().ok_or_else(|| format!("session {sid} has not been started"))?;
        live.handle.paste_whole(msg::text_for(&m, s.proxy)).map_err(|e| match e {
            NotPasted::NotBracketed => {
                format!("{name} takes no whole text now (bracketed paste is off); nothing was pasted")
            }
            NotPasted::NotReading => format!("{name} does not read its input; nothing was pasted"),
            NotPasted::Ended => format!("the program in session {sid} has ended; nothing was pasted"),
        })?;
        s.depth = m.depth;
        self.book.delivered(id);
        let (ids, depth) = (id.to_string(), m.depth.to_string());
        if from.is_some() {
            let size = msg::size_label(msg::clean(m.text.0.trim_end()).len());
            let who = msg::sender(&m);
            let fields = [("id", ids.as_str()), ("from", &who), ("size", &size), ("depth", &depth), ("by", BY)];
            self.event("message_delivered", sid, &fields);
        } else {
            self.event("message_delivered", sid, &[("id", &ids), ("by", BY)]);
        }
        for one in std::iter::once(sid).chain(m.from.as_deref().filter(|f| *f != sid)) {
            self.marks_changed(one);
        }
        Ok(id)
    }

    pub(crate) fn push_marks(&mut self, sid: &str) {
        let Some(s) = self.sessions.get_mut(sid) else { return };
        let marks = self.book.marks(sid, s.receive);
        if s.marks == marks {
            return;
        }
        s.marks = marks.clone();
        for c in self.clients.values().filter(|c| c.subs.contains_key(sid)) {
            let _ = c.tx.send(DaemonMsg::MessageMarks { session: sid.to_string(), marks: marks.clone() });
        }
    }
}

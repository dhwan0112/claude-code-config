use haetty_cc::msg;
use haetty_proto::wire::{MessageState, ProgramState, SenderCheck, WireMessage};

use crate::ui::{Palette, PaletteMode, Waiting};

const SHOWN_LINES: usize = 5;
const EFFORTS: [&str; 3] = ["low", "medium", "high"];
const NO_QUESTIONS: [&str; 3] = ["bypassPermissions", "dangerously-skip-permissions", "bypass"];

pub(super) fn mode_text(mode: Option<&str>, args: &[String]) -> String {
    let unasked = "runs without permission questions";
    match mode {
        Some(m) if NO_QUESTIONS.contains(&m) => unasked.into(),
        Some(m) if !EFFORTS.contains(&m) => format!("mode {m}"),
        _ if haetty_cc::launch::bypasses(args) => unasked.into(),
        _ => "mode not known".into(),
    }
}

pub(super) fn waiting(session: &str, program: &str, asks: bool, mode: &str, m: &WireMessage) -> Waiting {
    let who = if m.from.as_deref() == Some(session) { "this tab itself".into() } else { msg::sender(m) };
    let who: String = who.chars().filter(|c| !c.is_control()).collect();
    let sure = if m.sender_check == Some(SenderCheck::Verified) { "" } else { ", not verified" };
    let kind = if m.ask { "question from " } else { "from " };
    let text = msg::clean(m.text.0.trim_end()).replace('\t', " ");
    let all: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut lines: Vec<String> = all.iter().take(SHOWN_LINES).map(|l| l.to_string()).collect();
    if all.len() > SHOWN_LINES {
        lines.push(format!("… {} more lines", all.len() - SHOWN_LINES));
    }
    Waiting {
        session: session.to_string(),
        id: m.id,
        program: program.to_string(),
        asks,
        head: format!("{kind}{who}{sure} · {} · {mode}", msg::size_label(m.text.0.len())),
        lines,
    }
}

impl super::Tab {
    pub(super) fn takes_messages(&self) -> bool {
        self.program_mark().is_some_and(|m| msg::takes_messages(m.program))
    }

    pub(super) fn mail(&self) -> bool {
        match self.claude.as_ref() {
            Some(c) => c.messages.queued > 0,
            None => self.takes_messages() && self.marks.queued > 0,
        }
    }

    pub(super) fn message_line(&self) -> Option<String> {
        crate::sidebar::inbox(&self.marks).filter(|_| self.takes_messages())
    }
}

impl super::Win {
    pub(super) fn actions_palette(&self) -> Palette {
        let tab = self.tab();
        Palette { takes: !self.focused_empty() && tab.takes_messages() && tab.mail(), ..Palette::default() }
    }

    pub(super) fn offer_message(&mut self) {
        let tab = self.tab();
        if tab.remote.is_some() {
            self.show_hint("a message is taken only on the machine whose tab it waits in".into());
            return;
        }
        let Some(mark) = tab.program_mark().filter(|_| tab.takes_messages()) else {
            self.show_hint("only a tab that runs agy, OpenCode or Codex has messages to take".into());
            return;
        };
        let sid = tab.session.id.clone();
        let mode = mode_text(tab.activity.as_ref().and_then(|a| a.mode.as_deref()), &tab.spec.args);
        let waits = |m: &&WireMessage| m.state == MessageState::Queued && m.to.as_deref() == Some(sid.as_str());
        let found = match self.client.messages(Some(&sid)) {
            Ok(all) => all.iter().find(waits).cloned(),
            Err(e) => {
                self.show_hint(format!("messages not read: {e}"));
                return;
            }
        };
        match found {
            None => self.show_hint("no message waits in this tab".into()),
            Some(m) => {
                let asks = mark.state == ProgramState::Asking;
                self.palette = Some(Palette::take_message(waiting(&sid, mark.program.name(), asks, &mode, &m)));
                self.recompose();
            }
        }
    }

    pub(super) fn take_message(&mut self, session: &str, id: u64) {
        let note = match self.client.take_message(session, id) {
            Ok(Ok(_)) => {
                log::info!("message {id} taken into session {session}");
                format!("message {id} pasted; Enter there sends it")
            }
            Ok(Err(e)) => format!("not pasted: {e}"),
            Err(e) => format!("not confirmed: {e}"),
        };
        self.recompose();
        self.show_hint(note);
    }

    pub(super) fn refresh_waiting(&mut self, i: usize) {
        let Some(t) = self.tabs.get(i) else { return };
        let asks = t.program_mark().is_some_and(|m| m.state == ProgramState::Asking);
        if let Some(PaletteMode::TakeMessage(w)) = self.palette.as_mut().map(|p| &mut p.mode) {
            if w.session == t.session.id {
                w.asks = asks;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{RemoteMark, Secret};

    fn message(text: &str) -> WireMessage {
        WireMessage {
            id: 7,
            from: Some("s1".into()),
            from_name: "t3\u{1b}".into(),
            to: Some("s4".into()),
            ask: false,
            state: MessageState::Queued,
            at_ms: 0,
            text: Secret(text.into()),
            answer: None,
            depth: 0,
            remote: None,
            sender_check: None,
        }
    }

    #[test]
    fn the_mode_is_named_only_when_it_is_known() {
        let skip = ["--dangerously-skip-permissions".to_string()];
        assert_eq!(mode_text(None, &[]), "mode not known");
        assert_eq!(mode_text(Some("high"), &[]), "mode not known", "agy's effort is no permission mode");
        assert_eq!(mode_text(Some("plan"), &[]), "mode plan");
        for (mode, args) in [(Some("bypassPermissions"), &[][..]), (None, &skip[..]), (Some("high"), &skip[..])] {
            assert_eq!(mode_text(mode, args), "runs without permission questions");
        }
    }

    #[test]
    fn the_frame_says_who_how_much_and_shows_the_first_lines_without_control_characters() {
        let mut one = message("one\u{7}\n\n\ttwo\n3\n4\n5\n6\n7\n");
        one.sender_check = Some(SenderCheck::Verified);
        let w = waiting("s4", "agy", false, "mode plan", &one);
        assert_eq!(w.head, "from t3 · 21 B · mode plan");
        assert_eq!(w.lines, ["one", " two", "3", "4", "5", "… 2 more lines"]);
        let mut own = message("x");
        own.ask = true;
        own.from = Some("s4".into());
        own.sender_check = Some(SenderCheck::Verified);
        assert!(waiting("s4", "agy", false, "", &own).head.starts_with("question from this tab itself · 1 B"));
    }

    #[test]
    fn the_frame_says_not_verified_for_every_sender_that_was_not_checked() {
        let head = |m: &WireMessage| waiting("s4", "agy", false, "mode plan", m).head;
        let mut one = message("x");
        for check in [None, Some(SenderCheck::NotVerified)] {
            one.sender_check = check;
            assert_eq!(head(&one), "from t3, not verified · 1 B · mode plan", "{check:?}");
        }
        one.from = None;
        assert_eq!(head(&one), "from outside the tabs, not verified · 1 B · mode plan");
        one.from_name = "pauli:t3".into();
        one.sender_check = None;
        one.remote = Some(RemoteMark { host: "pauli".into(), tab: "t3".into(), out: false, note: String::new() });
        assert_eq!(head(&one), "from pauli:t3, not verified · 1 B · mode plan");
    }
}

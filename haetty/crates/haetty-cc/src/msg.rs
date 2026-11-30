//! Messages between sessions (stage PT, DESIGN.md §8.6): the text a receiving Claude Code gets, and the readiness rule
//! the daemon delivers by. The daemon owns the queue; delivery is one program paste and one Enter (§8.4).

use haetty_proto::wire::{ClaudeInfo, WireMessage};

use crate::orch::{self, Hold};

/// Longest message text taken (bytes); a longer one is refused, not cut.
pub const MAX_TEXT: usize = 32 << 10;
/// The first line of a question as the sidebar shows it, in characters.
pub const FIRST_LINE: usize = 60;

/// The sender as one short label: the name it gave (a task id), else its session id, else "the person".
pub fn sender(m: &WireMessage) -> String {
    match (&m.from, m.from_name.trim()) {
        (_, n) if !n.is_empty() => n.to_string(),
        (Some(s), _) => s.clone(),
        (None, _) => "the person".into(),
    }
}

/// What is pasted into the receiving session: one header line naming the sender and how to answer, then the text.
/// Control characters other than newlines are dropped (the paste must stay one paste).
pub fn delivery_text(m: &WireMessage) -> String {
    let who = sender(m);
    let reply = m.from.as_deref().map(|s| format!("; answer with: haetty send {s} \"...\""));
    let head = match (m.ask, reply) {
        (true, Some(r)) => format!("[haetty: question {} from {who}, waiting for your answer{r}]", m.id),
        (false, Some(r)) => format!("[haetty: message {} from {who}{r}]", m.id),
        (_, None) => format!("[haetty: message {} from {who}]", m.id),
    };
    clean(&format!("{head}\n{}", m.text.0.trim_end()))
}

pub fn clean(text: &str) -> String {
    text.chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect()
}

/// The first line of a text, cut to [`FIRST_LINE`] characters with `…`.
pub fn first_line(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    if line.chars().count() <= FIRST_LINE {
        return line.to_string();
    }
    let mut s: String = line.chars().take(FIRST_LINE - 1).collect();
    s.push('…');
    s
}

/// The message `haetty handoff` sends a session to itself: write the summary, then start the new session.
pub fn handoff_request(path: &str, to: &str, model_flag: &str) -> String {
    format!(
        "Hand over this work to a new session (haetty handoff). Write a hand-over summary in Markdown to the file \
         {path} with four parts: what was done; what is left; the files involved; the end condition (when the work \
         counts as done). Write only what you checked. Then run this command and stop:\n\
         haetty handoff --summary {path} --to {to}{model_flag}"
    )
}

/// The first prompt of the session a hand-over starts: the summary and the report its final message ends with.
pub fn handoff_prompt(task: &str, parent: &str, file: &str, summary: &str) -> String {
    format!(
        "haetty handoff {task}: you continue the work of session {parent}. Its hand-over summary (also in {file}):\n\n\
         {}\n\n{}",
        summary.trim_end(),
        orch::REPORT
    )
}

/// Why a queued message is not delivered now (DESIGN.md §8.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// The orchestrator's rule (§8.4): no report yet, no turn finished, busy, or a permission question.
    Claude(Hold),
    /// A program paste sent before has not started a turn yet.
    Delivering,
    /// The person typed in the tab since its last prompt: their unsent line is not mixed with a message.
    PersonTyping,
}

impl Wait {
    pub fn reason(self) -> &'static str {
        match self {
            Wait::Claude(h) => h.reason(),
            Wait::Delivering => "the previous message has not started a turn yet",
            Wait::PersonTyping => "the person typed in that tab since its last prompt; sent after its next turn",
        }
    }
}

/// The daemon's delivery rule: [`orch::ready`], one message per turn, and nothing while the person's own unsent input
/// may be in the prompt (a message from the session to itself excepted: `haetty handoff` run from its own prompt).
pub fn deliverable(info: Option<&ClaudeInfo>, delivering: bool, typed: bool, to_self: bool) -> Result<(), Wait> {
    orch::ready(info).map_err(Wait::Claude)?;
    if delivering {
        return Err(Wait::Delivering);
    }
    if typed && !to_self {
        return Err(Wait::PersonTyping);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{MessageState, Secret};

    fn m(from: Option<&str>, name: &str, ask: bool, text: &str) -> WireMessage {
        WireMessage {
            id: 7,
            from: from.map(str::to_string),
            from_name: name.into(),
            to: Some("s2".into()),
            ask,
            state: MessageState::Queued,
            at_ms: 0,
            text: Secret(text.into()),
            answer: None,
        }
    }

    #[test]
    fn the_receiver_sees_who_sent_it_and_how_to_answer() {
        assert_eq!(
            delivery_text(&m(Some("s1"), "t3", true, "Which branch?\n")),
            "[haetty: question 7 from t3, waiting for your answer; answer with: haetty send s1 \"...\"]\nWhich branch?"
        );
        assert_eq!(
            delivery_text(&m(Some("s1"), "", false, "go on")),
            "[haetty: message 7 from s1; answer with: haetty send s1 \"...\"]\ngo on"
        );
        assert_eq!(delivery_text(&m(None, "", false, "hi")), "[haetty: message 7 from the person]\nhi");
        assert_eq!(
            delivery_text(&m(None, "", false, "a\u{1b}[2~b\u{7}\r\nc")),
            "[haetty: message 7 from the person]\na[2~b\nc"
        );
    }

    #[test]
    fn a_handoff_prompt_asks_for_the_report() {
        let p = handoff_prompt("t4", "s1", "/st/handoffs/t4.md", "# Done\nmore\n");
        assert!(p.starts_with("haetty handoff t4: you continue the work of session s1."));
        assert!(p.contains("# Done\nmore\n\nEnd your final message"));
        assert!(p.contains("\nSTATUS: verified | blocked | needs_review\n"));
        let r = handoff_request("/st/h.md", "new-tab", " --model haiku");
        assert!(r.ends_with("haetty handoff --summary /st/h.md --to new-tab --model haiku"));
    }

    #[test]
    fn first_lines_are_short() {
        assert_eq!(first_line("\n  Which branch?  \nmore"), "Which branch?");
        let long = "x".repeat(100);
        assert_eq!(first_line(&long).chars().count(), FIRST_LINE);
        assert!(first_line(&long).ends_with('…'));
        assert_eq!(first_line(""), "");
    }

    #[test]
    fn delivery_waits_for_the_turn_and_the_person() {
        let mut i = ClaudeInfo { turns: 1, ..Default::default() };
        assert_eq!(deliverable(Some(&i), false, false, false), Ok(()));
        assert_eq!(deliverable(None, false, false, false), Err(Wait::Claude(Hold::Unknown)));
        assert_eq!(deliverable(Some(&i), true, false, false), Err(Wait::Delivering));
        assert_eq!(deliverable(Some(&i), false, true, false), Err(Wait::PersonTyping));
        assert_eq!(deliverable(Some(&i), false, true, true), Ok(()), "a session's message to itself");
        i.asking = true;
        assert_eq!(deliverable(Some(&i), false, false, true), Err(Wait::Claude(Hold::Asking)));
        i.asking = false;
        i.busy = true;
        assert_eq!(deliverable(Some(&i), false, false, false), Err(Wait::Claude(Hold::Busy)));
    }
}

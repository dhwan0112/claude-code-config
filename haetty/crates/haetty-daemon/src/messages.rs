//! The daemon's messages between sessions (stage PT, DESIGN.md §8.6): the queue, asks and their answers. Delivery
//! itself is the daemon's (`Daemon::deliver`), by the rule in `haetty_cc::msg`. Texts stay in memory only.

use haetty_proto::wire::{MessageMarks, MessageState, Secret, SessionId, WireMessage};

/// Finished messages kept for `GetMessages` (the oldest go first).
const KEEP_FINISHED: usize = 200;

struct Entry {
    m: WireMessage,
    /// The client whose `haetty ask` waits: the ask is withdrawn when it goes.
    asker: Option<u64>,
}

#[derive(Default)]
pub struct Book {
    list: Vec<Entry>,
    next: u64,
}

/// A new message as the sender gave it.
pub struct New {
    pub from: Option<SessionId>,
    pub from_name: String,
    pub to: Option<SessionId>,
    pub ask: bool,
    pub text: String,
}

/// What `Book::add` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    Queued(u64),
    /// The message answered the receiver's open ask (that ask's id).
    Answered {
        id: u64,
        ask: u64,
    },
}

fn open_ask(m: &WireMessage) -> bool {
    m.ask && matches!(m.state, MessageState::Queued | MessageState::Delivered)
}

impl Book {
    /// The open ask of a session (it waits for an answer).
    pub fn open_ask_of(&self, sid: &str) -> Option<u64> {
        self.list.iter().find(|e| open_ask(&e.m) && e.m.from.as_deref() == Some(sid)).map(|e| e.m.id)
    }

    /// Records a message. A message to a session whose ask is open answers that ask instead of waiting for delivery.
    pub fn add(&mut self, n: New, asker: Option<u64>, now_ms: u64) -> Result<Added, String> {
        if n.ask {
            let from = n.from.as_deref().ok_or("an ask needs the asking session")?;
            if self.open_ask_of(from).is_some() {
                return Err(format!("session {from} already waits for an answer"));
            }
        } else if n.to.is_none() {
            return Err("a message needs a receiver".into());
        }
        self.next += 1;
        let id = self.next;
        let ask_answered = match (&n.to, n.ask) {
            (Some(to), false) => self.open_ask_of(to),
            _ => None,
        };
        let mut m = WireMessage {
            id,
            from: n.from,
            from_name: n.from_name,
            to: n.to,
            ask: n.ask,
            state: MessageState::Queued,
            at_ms: now_ms,
            text: Secret(n.text),
            answer: None,
        };
        let added = match ask_answered {
            Some(ask) => {
                let answer = Secret(m.text.0.clone());
                if let Some(e) = self.list.iter_mut().find(|e| e.m.id == ask) {
                    e.m.answer = Some(answer);
                    e.m.state = MessageState::Answered;
                }
                m.state = MessageState::Answered;
                Added::Answered { id, ask }
            }
            None => Added::Queued(id),
        };
        self.list.push(Entry { m, asker: if n.ask { asker } else { None } });
        self.prune();
        Ok(added)
    }

    fn prune(&mut self) {
        let finished = self.list.iter().filter(|e| e.m.state != MessageState::Queued && !open_ask(&e.m)).count();
        let mut drop = finished.saturating_sub(KEEP_FINISHED);
        self.list.retain(|e| {
            let done = e.m.state != MessageState::Queued && !open_ask(&e.m);
            if done && drop > 0 {
                drop -= 1;
                return false;
            }
            true
        });
    }

    pub fn get(&self, id: u64) -> Option<&WireMessage> {
        self.list.iter().find(|e| e.m.id == id).map(|e| &e.m)
    }

    /// The next message waiting for `sid`'s turn to end.
    pub fn next_for(&self, sid: &str) -> Option<&WireMessage> {
        self.list.iter().map(|e| &e.m).find(|m| m.state == MessageState::Queued && m.to.as_deref() == Some(sid))
    }

    pub fn delivered(&mut self, id: u64) {
        if let Some(e) = self.list.iter_mut().find(|e| e.m.id == id) {
            e.m.state = MessageState::Delivered;
        }
    }

    /// Withdraws a message not delivered yet, or an open ask. Returns the message as it was.
    pub fn cancel(&mut self, id: u64) -> Result<WireMessage, String> {
        let e = self.list.iter_mut().find(|e| e.m.id == id).ok_or(format!("no message {id}"))?;
        if !(e.m.state == MessageState::Queued || open_ask(&e.m)) {
            return Err(format!("message {id} is {:?} already", e.m.state).to_lowercase());
        }
        let was = e.m.clone();
        e.m.state = MessageState::Cancelled;
        Ok(was)
    }

    /// Ids of the messages waiting for `sid`, and of its open ask.
    pub fn waiting_for(&self, sid: &str) -> Vec<u64> {
        self.list
            .iter()
            .map(|e| &e.m)
            .filter(|m| {
                (m.state == MessageState::Queued && m.to.as_deref() == Some(sid))
                    || (open_ask(m) && m.from.as_deref() == Some(sid))
            })
            .map(|m| m.id)
            .collect()
    }

    /// Ids of the open asks whose asking client is `client`.
    pub fn asks_of_client(&self, client: u64) -> Vec<u64> {
        self.list.iter().filter(|e| open_ask(&e.m) && e.asker == Some(client)).map(|e| e.m.id).collect()
    }

    /// Ids of the messages still waiting for `sid`'s turn (its queue).
    pub fn queue_of(&self, sid: &str) -> Vec<u64> {
        self.list
            .iter()
            .filter(|e| e.m.state == MessageState::Queued && e.m.to.as_deref() == Some(sid))
            .map(|e| e.m.id)
            .collect()
    }

    pub fn marks(&self, sid: &str, receive: bool) -> MessageMarks {
        let to_me: Vec<&WireMessage> =
            self.list.iter().map(|e| &e.m).filter(|m| m.to.as_deref() == Some(sid)).collect();
        MessageMarks {
            queued: to_me.iter().filter(|m| m.state == MessageState::Queued).count() as u32,
            receive,
            asking: self.open_ask_of(sid).is_some(),
            last_from: to_me
                .iter()
                .rev()
                .find(|m| matches!(m.state, MessageState::Queued | MessageState::Delivered))
                .map(
                    |m| if m.from.as_deref() == Some(sid) { "this tab".to_string() } else { haetty_cc::msg::sender(m) },
                )
                .unwrap_or_default(),
        }
    }

    /// Messages to or from `sid`, or all.
    pub fn list(&self, sid: Option<&str>) -> Vec<WireMessage> {
        self.list
            .iter()
            .map(|e| &e.m)
            .filter(|m| sid.is_none_or(|s| m.to.as_deref() == Some(s) || m.from.as_deref() == Some(s)))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn new(from: Option<&str>, to: Option<&str>, ask: bool, text: &str) -> New {
        New {
            from: from.map(str::to_string),
            from_name: String::new(),
            to: to.map(str::to_string),
            ask,
            text: text.into(),
        }
    }

    #[test]
    fn a_message_to_an_asking_session_is_its_answer() {
        let mut b = Book::default();
        let Added::Queued(q) = b.add(new(Some("w"), Some("c"), true, "which branch?"), Some(9), 1).unwrap() else {
            panic!()
        };
        assert_eq!(b.open_ask_of("w"), Some(q));
        assert_eq!(b.next_for("c").map(|m| m.id), Some(q), "the question goes to the coordinator");
        assert!(b.add(new(Some("w"), None, true, "again"), None, 2).is_err(), "one open ask per session");
        b.delivered(q);
        assert_eq!(b.open_ask_of("w"), Some(q), "delivered, still open");
        assert_eq!(b.add(new(Some("c"), Some("w"), false, "main"), None, 3), Ok(Added::Answered { id: 2, ask: q }));
        assert_eq!(b.get(q).unwrap().answer.as_ref().map(|a| a.0.as_str()), Some("main"));
        assert_eq!(b.open_ask_of("w"), None);
        assert_eq!(b.next_for("w"), None, "an answer is not pasted");
        assert!(matches!(b.add(new(Some("c"), Some("w"), false, "later"), None, 4), Ok(Added::Queued(_))));
    }

    #[test]
    fn cancel_and_the_asking_client() {
        let mut b = Book::default();
        assert!(b.add(new(None, None, false, "x"), None, 0).is_err(), "a message needs a receiver");
        assert!(b.add(new(None, None, true, "x"), None, 0).is_err(), "an ask needs its session");
        let Ok(Added::Queued(a)) = b.add(new(Some("w"), None, true, "for the person"), Some(4), 0) else { panic!() };
        let Ok(Added::Queued(m)) = b.add(new(None, Some("c"), false, "hi"), None, 0) else { panic!() };
        assert_eq!(b.asks_of_client(4), vec![a]);
        assert_eq!(b.queue_of("c"), vec![m]);
        assert_eq!(b.marks("c", true).queued, 1);
        assert_eq!(b.marks("c", true).last_from, "the person");
        assert!(b.marks("w", true).asking);
        assert!(b.cancel(m).is_ok());
        assert!(b.cancel(m).is_err(), "twice");
        assert_eq!(b.queue_of("c"), Vec::<u64>::new());
        assert!(b.cancel(a).is_ok());
        assert!(!b.marks("w", true).asking);
        assert!(b.cancel(99).is_err());
    }

    #[test]
    fn finished_messages_are_bounded() {
        let mut b = Book::default();
        let Ok(Added::Queued(first)) = b.add(new(None, Some("c"), false, "keep"), None, 0) else { panic!() };
        for _ in 0..KEEP_FINISHED + 50 {
            let Ok(Added::Queued(id)) = b.add(new(None, Some("d"), false, "x"), None, 0) else { panic!() };
            b.delivered(id);
        }
        b.prune();
        assert!(b.list(None).len() <= KEEP_FINISHED + 1);
        assert_eq!(b.next_for("c").map(|m| m.id), Some(first), "a waiting message is never dropped");
    }
}

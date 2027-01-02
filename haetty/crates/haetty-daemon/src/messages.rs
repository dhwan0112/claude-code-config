use haetty_cc::msg::Mode;
use haetty_proto::wire::{MessageMarks, MessageState, RemoteMark, Secret, SenderCheck, SessionId, WireMessage};

const KEEP_FINISHED: usize = 200;

struct Entry {
    m: WireMessage,
    asker: Option<u64>,
}

#[derive(Default)]
pub struct Book {
    list: Vec<Entry>,
    next: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostPolicy {
    pub mode: Mode,
    pub bypass: bool,
}

pub type Policy = Box<dyn Fn(&str) -> HostPolicy + Send + 'static>;

pub struct New {
    pub from: Option<SessionId>,
    pub from_name: String,
    pub to: Option<SessionId>,
    pub ask: bool,
    pub text: String,
    pub depth: u8,
    pub remote: Option<RemoteMark>,
}

pub const STOPS_FILE: &str = "message-stops";

pub fn load_stops(path: &std::path::Path) -> std::collections::BTreeSet<String> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

fn write_atomically(path: &std::path::Path, text: String) {
    let tmp = path.with_extension("tmp");
    let done = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = done {
        log::warn!("{}: {e}", path.display());
    }
}

pub fn save_stops(path: &std::path::Path, stops: &std::collections::BTreeSet<String>) {
    write_atomically(path, stops.iter().map(|h| format!("{h}\n")).collect());
}

pub const HOURS_FILE: &str = "message-hours";

pub type Hours = std::collections::HashMap<String, haetty_cc::msg::Hourly>;

pub fn load_hours(path: &std::path::Path, now_ms: u64) -> Hours {
    let mut hours = Hours::new();
    for line in std::fs::read_to_string(path).unwrap_or_default().lines() {
        let mut words = line.split_whitespace();
        let Some(host) = words.next().filter(|h| haetty_cc::msg::valid_name(h)) else { continue };
        let stamps: Vec<u64> = words.filter_map(|w| w.parse().ok()).collect();
        let h = haetty_cc::msg::Hourly::from_stamps(stamps, now_ms);
        if !h.stamps().is_empty() {
            hours.insert(host.to_string(), h);
        }
    }
    hours
}

pub fn save_hours(path: &std::path::Path, hours: &Hours) {
    let mut names: Vec<&String> = hours.keys().collect();
    names.sort();
    let text: String = names
        .into_iter()
        .filter(|h| !hours[*h].stamps().is_empty())
        .map(|h| {
            let stamps: Vec<String> = hours[h].stamps().iter().map(u64::to_string).collect();
            format!("{h} {}\n", stamps.join(" "))
        })
        .collect();
    write_atomically(path, text);
}

fn route(m: &WireMessage) -> Option<&str> {
    m.remote.as_ref().map(|r| r.host.as_str())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Added {
    Queued(u64),
    Answered { id: u64, ask: u64 },
}

fn open_ask(m: &WireMessage) -> bool {
    m.ask && matches!(m.state, MessageState::Queued | MessageState::Delivered)
}

impl Book {
    pub fn open_ask_of(&self, sid: &str) -> Option<u64> {
        self.list.iter().find(|e| open_ask(&e.m) && e.m.from.as_deref() == Some(sid)).map(|e| e.m.id)
    }

    pub fn answers(&self, to: &str, host: Option<&str>) -> Option<u64> {
        self.open_ask_of(to).filter(|ask| self.get(*ask).is_some_and(|a| route(a) == host))
    }

    pub fn add(&mut self, n: New, asker: Option<u64>, now_ms: u64) -> Result<Added, String> {
        if n.ask {
            let from = n.from.as_deref().ok_or("an ask needs the asking session")?;
            if self.open_ask_of(from).is_some() {
                return Err(format!("session {from} already waits for an answer"));
            }
        } else if n.to.is_none() && !n.remote.as_ref().is_some_and(|r| r.out) {
            return Err("a message needs a receiver".into());
        }
        self.next += 1;
        let id = self.next;
        let ask_answered = match (&n.to, n.ask) {
            (Some(to), false) => self.answers(to, n.remote.as_ref().map(|r| r.host.as_str())),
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
            depth: n.depth,
            remote: n.remote,
            sender_check: None,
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

    pub fn next_for(&self, sid: &str) -> Option<&WireMessage> {
        self.list.iter().map(|e| &e.m).find(|m| m.state == MessageState::Queued && m.to.as_deref() == Some(sid))
    }

    pub fn checked(&mut self, id: u64, check: Option<SenderCheck>) {
        if let Some(e) = self.list.iter_mut().find(|e| e.m.id == id) {
            e.m.sender_check = check;
        }
    }

    pub fn relayed(&mut self, id: u64, host: &str, result: Result<u64, String>) -> Result<WireMessage, String> {
        let e = self
            .list
            .iter_mut()
            .find(|e| {
                e.m.id == id
                    && e.m.state == MessageState::Queued
                    && e.m.remote.as_ref().is_some_and(|r| r.out && r.host == host)
            })
            .ok_or(format!("no message {id} waits for the relay of {host}"))?;
        match result {
            Ok(_) => e.m.state = MessageState::Delivered,
            Err(why) => {
                e.m.state = MessageState::Cancelled;
                if let Some(r) = e.m.remote.as_mut() {
                    r.note = why;
                }
            }
        }
        Ok(e.m.clone())
    }

    pub fn lose_host(&mut self, host: &str, why: &str) -> Vec<WireMessage> {
        let mut lost = vec![];
        for e in self.list.iter_mut() {
            let waits = e.m.state == MessageState::Queued || open_ask(&e.m);
            if let (true, Some(r)) = (waits, e.m.remote.as_mut().filter(|r| r.out && r.host == host)) {
                r.note = why.to_string();
                e.m.state = MessageState::Cancelled;
                lost.push(e.m.clone());
            }
        }
        lost
    }

    pub fn queued_from(&self, host: &str) -> Vec<u64> {
        self.list
            .iter()
            .filter(|e| {
                e.m.state == MessageState::Queued && e.m.remote.as_ref().is_some_and(|r| !r.out && r.host == host)
            })
            .map(|e| e.m.id)
            .collect()
    }

    pub fn delivered(&mut self, id: u64) {
        if let Some(e) = self.list.iter_mut().find(|e| e.m.id == id) {
            e.m.state = MessageState::Delivered;
        }
    }

    pub fn cancel(&mut self, id: u64) -> Result<WireMessage, String> {
        let e = self.list.iter_mut().find(|e| e.m.id == id).ok_or(format!("no message {id}"))?;
        if !(e.m.state == MessageState::Queued || open_ask(&e.m)) {
            return Err(format!("message {id} is {:?} already", e.m.state).to_lowercase());
        }
        let was = e.m.clone();
        e.m.state = MessageState::Cancelled;
        Ok(was)
    }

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

    pub fn asks_of_client(&self, client: u64) -> Vec<u64> {
        self.list.iter().filter(|e| open_ask(&e.m) && e.asker == Some(client)).map(|e| e.m.id).collect()
    }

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

    #[test]
    fn the_hours_are_kept_in_a_file_and_read_back_without_what_aged_out() {
        let dir = haetty_testkit::run_dir("hours");
        let path = dir.join(HOURS_FILE);
        let mut hours = Hours::new();
        for k in 0..3u64 {
            let _ = hours.entry("pauli".into()).or_default().admit(1000 + k, 30);
        }
        let _ = hours.entry("old".into()).or_default().admit(1, 30);
        save_hours(&path, &hours);
        let back = load_hours(&path, 5000);
        assert_eq!(back["pauli"].stamps(), vec![1000, 1001, 1002]);
        assert!(back.contains_key("old"));
        let later = load_hours(&path, haetty_cc::msg::HOUR_MS + 1001);
        assert!(!later.contains_key("old"), "an hour old: gone");
        assert_eq!(later["pauli"].stamps(), vec![1002]);
        std::fs::write(&path, "-bad 1 2\npauli x y\n\n").unwrap();
        assert!(load_hours(&path, 5000).is_empty(), "a bad name or no numbers read as nothing");
        haetty_testkit::remove_dir_all(&dir);
    }

    fn new(from: Option<&str>, to: Option<&str>, ask: bool, text: &str) -> New {
        New {
            from: from.map(str::to_string),
            from_name: String::new(),
            to: to.map(str::to_string),
            ask,
            text: text.into(),
            depth: 0,
            remote: None,
        }
    }

    fn out(from: Option<&str>, host: &str, ask: bool) -> New {
        New {
            remote: Some(RemoteMark { host: host.into(), tab: "t3".into(), out: true, note: String::new() }),
            ..new(from, None, ask, "to the other machine")
        }
    }

    fn incoming(host: &str, to: &str, text: &str) -> New {
        New {
            from_name: format!("{host}:t3"),
            depth: 1,
            remote: Some(RemoteMark { host: host.into(), tab: "t3".into(), out: false, note: String::new() }),
            ..new(None, Some(to), false, text)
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
    fn an_outgoing_message_waits_for_the_relay_and_ends_with_its_word() {
        let mut b = Book::default();
        assert!(b.add(out(None, "pauli", false), None, 0).is_ok(), "no receiver on this machine is needed");
        let Ok(Added::Queued(m)) = b.add(out(Some("w"), "pauli", false), None, 0) else { panic!() };
        assert_eq!(b.next_for("t3"), None, "an outgoing message is never pasted here");
        assert!(b.relayed(m, "dirac", Ok(1)).is_err(), "only the relay of that host answers for it");
        assert_eq!(b.relayed(m, "pauli", Ok(7)).unwrap().state, MessageState::Delivered);
        assert!(b.relayed(m, "pauli", Ok(7)).is_err(), "once");
        let Ok(Added::Queued(n)) = b.add(out(Some("w"), "pauli", false), None, 0) else { panic!() };
        let done = b.relayed(n, "pauli", Err("pauli: refused: off".into())).unwrap();
        assert_eq!(done.state, MessageState::Cancelled);
        assert_eq!(done.remote.unwrap().note, "pauli: refused: off");
    }

    #[test]
    fn a_dropped_link_withdraws_what_waits_on_it() {
        let mut b = Book::default();
        let Ok(Added::Queued(wait)) = b.add(out(Some("a"), "pauli", false), None, 0) else { panic!() };
        let Ok(Added::Queued(ask)) = b.add(out(Some("w"), "pauli", true), Some(2), 0) else { panic!() };
        b.relayed(ask, "pauli", Ok(1)).unwrap();
        let Ok(Added::Queued(other)) = b.add(out(Some("c"), "dirac", false), None, 0) else { panic!() };
        assert_eq!(b.open_ask_of("w"), Some(ask), "sent, and still waits for its answer");
        let lost = b.lose_host("pauli", "the link to pauli dropped");
        assert_eq!(lost.iter().map(|m| m.id).collect::<Vec<_>>(), vec![wait, ask]);
        assert_eq!(b.open_ask_of("w"), None);
        assert_eq!(b.get(ask).unwrap().remote.as_ref().unwrap().note, "the link to pauli dropped");
        assert_eq!(b.get(other).unwrap().state, MessageState::Queued, "another host's link is not touched");
    }

    #[test]
    fn only_the_host_that_was_asked_answers_the_ask() {
        let mut b = Book::default();
        let Ok(Added::Queued(ask)) = b.add(out(Some("w"), "pauli", true), Some(2), 0) else { panic!() };
        b.relayed(ask, "pauli", Ok(1)).unwrap();
        assert!(matches!(b.add(incoming("dirac", "w", "not yours"), None, 1), Ok(Added::Queued(_))), "another host");
        assert!(
            matches!(b.add(new(Some("c"), Some("w"), false, "local"), None, 2), Ok(Added::Queued(_))),
            "a local one"
        );
        assert_eq!(b.open_ask_of("w"), Some(ask));
        assert!(matches!(b.add(incoming("pauli", "w", "main"), None, 3), Ok(Added::Answered { .. })));
        assert_eq!(b.get(ask).unwrap().answer.as_ref().map(|a| a.0.as_str()), Some("main"));
        assert_eq!(b.open_ask_of("w"), None);
    }

    #[test]
    fn what_one_host_sent_can_be_withdrawn_together() {
        let mut b = Book::default();
        let Ok(Added::Queued(a)) = b.add(incoming("pauli", "x", "1"), None, 0) else { panic!() };
        let Ok(Added::Queued(c)) = b.add(incoming("pauli", "y", "2"), None, 0) else { panic!() };
        let Ok(Added::Queued(d)) = b.add(incoming("dirac", "x", "3"), None, 0) else { panic!() };
        let Ok(Added::Queued(l)) = b.add(new(None, Some("x"), false, "local"), None, 0) else { panic!() };
        assert_eq!(b.queued_from("pauli"), vec![a, c]);
        assert_eq!(b.queued_from("dirac"), vec![d]);
        assert!(!b.queued_from("pauli").contains(&l));
        assert_eq!(b.marks("y", true).last_from, "pauli:t3");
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
        assert_eq!(b.marks("c", true).last_from, "outside the tabs");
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

    #[test]
    fn the_stops_file_is_replaced_over_the_one_before() {
        let dir = haetty_testkit::run_dir("message-stops");
        let path = dir.join(STOPS_FILE);
        let first: std::collections::BTreeSet<String> = ["pauli".into(), "dirac".into()].into();
        save_stops(&path, &first);
        assert_eq!(load_stops(&path), first);
        let second: std::collections::BTreeSet<String> = ["kramers".into()].into();
        save_stops(&path, &second);
        assert_eq!(load_stops(&path), second, "the second save replaced the file that was there");
        save_stops(&path, &Default::default());
        assert!(load_stops(&path).is_empty());
        assert!(!path.with_extension("tmp").exists(), "no temporary file is left");
        let names: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from(STOPS_FILE)]);
    }
}

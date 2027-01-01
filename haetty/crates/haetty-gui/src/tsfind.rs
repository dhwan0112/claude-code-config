use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

use haetty_cc::json::Json;

pub const AT_ONCE: usize = 8;
const STATUS_WITHIN: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub name: String,
    pub addr: Ipv4Addr,
    pub os: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Waiting,
    Dialing,
    Busy,
    Answered,
    NotAllowed,
    Refused(String),
    Version(String),
    NoAnswer(String),
}

impl Outcome {
    pub fn state(&self) -> &'static str {
        match self {
            Outcome::Waiting => "waiting",
            Outcome::Dialing => "dialing",
            Outcome::Busy => "busy",
            Outcome::Answered => "answered",
            Outcome::NotAllowed => "not_allowed",
            Outcome::Refused(_) => "refused",
            Outcome::Version(_) => "version",
            Outcome::NoAnswer(_) => "no_answer",
        }
    }

    pub fn reason(&self) -> String {
        match self {
            Outcome::NotAllowed => "not allowed".into(),
            Outcome::Refused(r) | Outcome::Version(r) | Outcome::NoAnswer(r) => r.clone(),
            _ => String::new(),
        }
    }

    pub fn unreached(&self) -> bool {
        matches!(self, Outcome::NotAllowed | Outcome::Refused(_) | Outcome::Version(_) | Outcome::NoAnswer(_))
    }

    pub fn from_said(text: &str) -> Outcome {
        let t = text.trim();
        if t.starts_with("remote haetty ") {
            return Outcome::Version(t.to_string());
        }
        if let Some(rest) = t.strip_prefix("refused by ") {
            let reason = rest.split_once(": ").map_or(rest, |(_, r)| r);
            return if reason == "not allowed" { Outcome::NotAllowed } else { Outcome::Refused(reason.to_string()) };
        }
        let why = t
            .strip_prefix("no answer from ")
            .and_then(|r| r.split_once(" ("))
            .map_or(t, |(_, w)| w.trim_end_matches(')'));
        Outcome::NoAnswer(why.to_string())
    }

    fn from_state(state: &str, reason: &str) -> Option<Outcome> {
        Some(match state {
            "answered" => Outcome::Answered,
            "not_allowed" => Outcome::NotAllowed,
            "refused" => Outcome::Refused(reason.into()),
            "version" => Outcome::Version(reason.into()),
            "no_answer" => Outcome::NoAnswer(reason.into()),
            _ => return None,
        })
    }
}

pub fn wanted(discover: bool, fleet_open: bool, sessions_open: bool) -> bool {
    discover && (fleet_open || sessions_open)
}

fn label(p: &Json) -> String {
    let dns = p.get("DNSName").and_then(Json::str).unwrap_or_default();
    let first = dns.split('.').next().unwrap_or_default();
    if first.is_empty() {
        p.get("HostName").and_then(Json::str).unwrap_or_default().to_string()
    } else {
        first.to_string()
    }
}

fn untagged(p: &Json) -> bool {
    match p.get("Tags") {
        None | Some(Json::Null) => true,
        Some(t) => t.arr().is_some_and(<[Json]>::is_empty),
    }
}

pub fn own_peers(status: &str) -> Vec<Peer> {
    let Ok(j) = Json::parse(status) else { return vec![] };
    let Some(me) = j.at(&["Self", "UserID"]).and_then(Json::num).filter(|n| *n > 0.0) else { return vec![] };
    let Some(Json::Obj(peers)) = j.get("Peer") else { return vec![] };
    let mut out: Vec<Peer> = peers
        .iter()
        .filter(|(_, p)| p.get("Online").and_then(Json::bool) == Some(true))
        .filter(|(_, p)| untagged(p))
        .filter(|(_, p)| p.get("UserID").and_then(Json::num) == Some(me))
        .filter_map(|(_, p)| {
            let ips: Vec<String> = p
                .get("TailscaleIPs")
                .and_then(Json::arr)
                .map(|a| a.iter().filter_map(|x| x.str().map(str::to_string)).collect())
                .unwrap_or_default();
            let (name, addr) = (label(p), crate::tsway::first_ipv4(&ips)?);
            (!name.is_empty()).then(|| Peer {
                name,
                addr,
                os: p.get("OS").and_then(Json::str).unwrap_or_default().to_string(),
            })
        })
        .collect();
    out.sort_by_key(|p| p.name.to_lowercase());
    out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    out
}

pub fn self_name(status: &str) -> String {
    let Ok(j) = Json::parse(status) else { return String::new() };
    j.get("Self").map(label).unwrap_or_default()
}

pub fn without_configured(peers: Vec<Peer>, configured: &[String]) -> Vec<Peer> {
    let known: Vec<String> = configured
        .iter()
        .flat_map(|h| {
            let h = crate::hosts::short(h).to_lowercase();
            let first = h.split('.').next().unwrap_or_default().to_string();
            [h, first]
        })
        .collect();
    peers.into_iter().filter(|p| !known.contains(&p.name.to_lowercase())).collect()
}

pub fn read_status() -> Option<String> {
    let cmd = crate::tailnet::command()?;
    let mut c = Command::new(cmd);
    c.args(["status", "--json"]);
    crate::hosts::output_within(c, STATUS_WITHIN)
}

pub fn screen_text(outcome: &Outcome, name: &str, me: &str) -> Option<String> {
    match outcome {
        Outcome::NotAllowed => {
            Some(format!("not allowed · on {name}: haetty tailnet allow {me}").trim_end().to_string())
        }
        Outcome::Version(said) => {
            let remote = said.strip_prefix("remote ").unwrap_or(said);
            let remote = remote.split_once(", here ").map_or(remote, |(r, _)| r);
            Some(format!("{remote} · update haetty on {name}"))
        }
        Outcome::NoAnswer(_) => Some("no haetty answered on the tailnet".into()),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub peer: Peer,
    pub outcome: Outcome,
    pub shown: bool,
}

#[derive(Default)]
pub struct Found {
    pub devices: Vec<Device>,
    pub me: String,
    reading: Option<Receiver<Option<String>>>,
}

impl Found {
    pub fn start_read(&mut self) -> bool {
        if self.reading.is_some() {
            return false;
        }
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new().name("haetty-ts-status".into()).spawn(move || {
            let _ = tx.send(read_status());
        });
        if spawned.is_ok() {
            self.reading = Some(rx);
        }
        spawned.is_ok()
    }

    pub fn reading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn poll(&mut self) -> Option<Option<String>> {
        let got = match self.reading.as_ref()?.try_recv() {
            Ok(text) => Some(text),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Some(None),
        };
        self.reading = None;
        got
    }

    pub fn begin(&mut self, peers: Vec<Peer>) {
        let old = std::mem::take(&mut self.devices);
        self.devices = peers
            .into_iter()
            .map(|peer| {
                let shown = old.iter().any(|d| d.peer.name == peer.name && d.shown);
                Device { peer, outcome: Outcome::Waiting, shown }
            })
            .collect();
    }

    pub fn busy(&self) -> usize {
        self.devices.iter().filter(|d| d.outcome == Outcome::Dialing).count()
    }

    pub fn next_batch(&mut self, wanted: bool) -> Vec<Peer> {
        if !wanted {
            return vec![];
        }
        let room = AT_ONCE.saturating_sub(self.busy());
        let mut out = vec![];
        for d in self.devices.iter_mut().filter(|d| d.outcome == Outcome::Waiting).take(room) {
            d.outcome = Outcome::Dialing;
            out.push(d.peer.clone());
        }
        out
    }

    pub fn finish(&mut self, name: &str, outcome: Outcome) -> bool {
        let Some(d) = self.devices.iter_mut().find(|d| d.peer.name == name) else { return false };
        if d.outcome == outcome {
            return false;
        }
        d.shown |= outcome == Outcome::Answered;
        d.outcome = outcome;
        true
    }

    pub fn dialing(&self) -> Vec<String> {
        self.devices.iter().filter(|d| d.outcome == Outcome::Dialing).map(|d| d.peer.name.clone()).collect()
    }

    pub fn shows(&self, host: &str) -> bool {
        self.devices.iter().any(|d| d.shown && d.peer.name == host)
    }

    pub fn shown_hosts(&self) -> Vec<String> {
        self.devices.iter().filter(|d| d.shown).map(|d| d.peer.name.clone()).collect()
    }

    pub fn keeps(&self) -> Vec<String> {
        self.devices.iter().filter(|d| d.shown || d.outcome == Outcome::Dialing).map(|d| d.peer.name.clone()).collect()
    }

    pub fn os(&self, host: &str) -> Option<&str> {
        self.devices.iter().find(|d| d.peer.name == host).map(|d| d.peer.os.as_str())
    }

    pub fn addr_text(&self, host: &str) -> String {
        self.devices.iter().find(|d| d.peer.name == host).map(|d| d.peer.addr.to_string()).unwrap_or_default()
    }

    pub fn unreached_lines(&self) -> Vec<(String, String)> {
        self.devices
            .iter()
            .filter_map(|d| screen_text(&d.outcome, &d.peer.name, &self.me).map(|t| (d.peer.name.clone(), t)))
            .collect()
    }

    pub fn entries(&self, at: u64) -> Vec<Entry> {
        self.devices
            .iter()
            .filter_map(|d| {
                let o = match &d.outcome {
                    o if o.unreached() => o.clone(),
                    Outcome::Answered => Outcome::Answered,
                    _ if d.shown => Outcome::Answered,
                    _ => return None,
                };
                Some(Entry { name: d.peer.name.clone(), state: o.state().into(), reason: o.reason(), as_of: at })
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub state: String,
    pub reason: String,
    pub as_of: u64,
}

pub fn file() -> PathBuf {
    haetty_proto::paths::state_dir().join("tailnet-found.json")
}

pub fn entries_text(entries: &[Entry]) -> String {
    let items: Vec<String> = entries
        .iter()
        .map(|e| {
            format!(
                r#"{{"name":{},"state":"{}","reason":{},"as_of":{}}}"#,
                crate::cli::json_str(&e.name),
                e.state,
                crate::cli::json_str(&e.reason),
                e.as_of
            )
        })
        .collect();
    format!(r#"{{"devices":[{}]}}"#, items.join(","))
}

pub fn parse_entries(text: &str) -> Vec<Entry> {
    let Ok(j) = Json::parse(text) else { return vec![] };
    let Some(list) = j.get("devices").and_then(Json::arr) else { return vec![] };
    let s = |e: &Json, k: &str| e.get(k).and_then(Json::str).unwrap_or_default().to_string();
    list.iter()
        .filter_map(|e| {
            let (name, state, reason) = (s(e, "name"), s(e, "state"), s(e, "reason"));
            Outcome::from_state(&state, &reason)?;
            let as_of = e.get("as_of").and_then(Json::num).unwrap_or(0.0) as u64;
            (!name.is_empty()).then_some(Entry { name, state, reason, as_of })
        })
        .collect()
}

pub fn save(entries: &[Entry]) -> std::io::Result<()> {
    let path = file();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, entries_text(entries))?;
    std::fs::rename(&tmp, &path)
}

pub fn load() -> Vec<Entry> {
    std::fs::read_to_string(file()).map(|t| parse_entries(&t)).unwrap_or_default()
}

pub fn unreached_json(entries: &[Entry]) -> String {
    let items: Vec<String> = entries
        .iter()
        .filter(|e| e.state != "answered")
        .map(|e| {
            format!(
                r#"{{"name":{},"state":"{}","reason":{},"as_of":{}}}"#,
                crate::cli::json_str(&e.name),
                e.state,
                crate::cli::json_str(&e.reason),
                e.as_of
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(name: &str, uid: u64, online: bool, tags: &str, ip: &str) -> String {
        format!(
            r#""n{name}":{{"HostName":"{name}","DNSName":"{name}.tail1.ts.net.","UserID":{uid},"Online":{online},"Tags":{tags},"TailscaleIPs":["{ip}","fd7a::1"]}}"#
        )
    }

    fn status(peers: &[String]) -> String {
        format!(
            r#"{{"BackendState":"Running","Self":{{"UserID":7,"TailscaleIPs":["100.64.0.1"]}},"Peer":{{{}}}}}"#,
            peers.join(",")
        )
    }

    fn names(peers: &[Peer]) -> Vec<&str> {
        peers.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn only_my_own_online_untagged_devices_are_asked() {
        let text = status(&[
            peer("kramers", 7, true, "null", "100.64.0.2"),
            peer("pauli", 7, true, "[]", "100.64.0.3"),
            peer("asleep", 7, false, "null", "100.64.0.4"),
            peer("server", 7, true, r#"["tag:server"]"#, "100.64.0.5"),
            peer("stranger", 8, true, "null", "100.64.0.6"),
            peer("shared", 9, true, "null", "100.64.0.7"),
            peer("notags-key", 7, true, "null", "fd7a::9"),
        ]);
        let got = own_peers(&text);
        assert_eq!(names(&got), ["kramers", "pauli"]);
        assert_eq!(got[0].addr, "100.64.0.2".parse::<Ipv4Addr>().unwrap());
    }

    #[test]
    fn the_screen_says_one_text_for_each_kind_of_device_that_did_not_answer() {
        let said = |t: &str| screen_text(&Outcome::from_said(t), "laptop", "winpc");
        assert_eq!(
            said("refused by laptop: not allowed").as_deref(),
            Some("not allowed · on laptop: haetty tailnet allow winpc")
        );
        assert_eq!(
            said("remote haetty 0.11.0 (protocol 31), here haetty 0.12.0 (protocol 32)").as_deref(),
            Some("haetty 0.11.0 (protocol 31) · update haetty on laptop")
        );
        assert_eq!(said("no answer from laptop (timed out)").as_deref(), Some("no haetty answered on the tailnet"));
        assert_eq!(said("refused by laptop: tagged"), None);
        assert_eq!(screen_text(&Outcome::Answered, "laptop", "winpc"), None);
        assert_eq!(screen_text(&Outcome::Dialing, "laptop", "winpc"), None);
    }

    #[test]
    fn this_machines_short_name_comes_from_the_status() {
        let text = r#"{"Self":{"UserID":7,"HostName":"WinPC","DNSName":"winpc.tail1.ts.net."}}"#;
        assert_eq!(self_name(text), "winpc");
        assert_eq!(self_name("not json"), "");
    }

    #[test]
    fn without_a_user_of_my_own_nobody_is_asked() {
        let no_self =
            r#"{"Peer":{"a":{"UserID":7,"Online":true,"DNSName":"a.t.ts.net.","TailscaleIPs":["100.64.0.2"]}}}"#;
        assert!(own_peers(no_self).is_empty());
        assert!(own_peers("not json").is_empty());
        assert!(own_peers(r#"{"Self":{"UserID":7}}"#).is_empty());
    }

    #[test]
    fn a_device_the_config_already_names_is_not_listed_twice() {
        let text =
            status(&[peer("kramers", 7, true, "null", "100.64.0.2"), peer("pauli", 7, true, "null", "100.64.0.3")]);
        let left = without_configured(own_peers(&text), &["kim@Kramers".to_string()]);
        assert_eq!(names(&left), ["pauli"]);
        let left = without_configured(own_peers(&text), &["pauli.tail1.ts.net".to_string()]);
        assert_eq!(names(&left), ["kramers"]);
    }

    fn many(n: usize) -> Vec<Peer> {
        (0..n)
            .map(|i| Peer {
                name: format!("d{i:02}"),
                addr: Ipv4Addr::new(100, 64, 0, 10 + i as u8),
                os: String::new(),
            })
            .collect()
    }

    #[test]
    fn at_most_eight_are_asked_at_once_and_each_exactly_once() {
        let mut f = Found::default();
        f.begin(many(20));
        let mut asked: Vec<String> = vec![];
        let mut most = 0;
        for _ in 0..40 {
            let batch = f.next_batch(true);
            asked.extend(batch.iter().map(|p| p.name.clone()));
            most = most.max(f.busy());
            assert!(f.busy() <= AT_ONCE);
            for name in f.dialing().into_iter().take(3) {
                f.finish(&name, Outcome::NoAnswer("timed out".into()));
            }
        }
        assert_eq!(most, AT_ONCE);
        assert_eq!(asked.len(), 20);
        let mut sorted = asked.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 20);
        assert!(f.next_batch(true).is_empty());
    }

    #[test]
    fn a_full_round_leaves_no_room_until_one_finishes() {
        let mut f = Found::default();
        f.begin(many(10));
        assert_eq!(f.next_batch(true).len(), 8);
        assert!(f.next_batch(true).is_empty());
        f.finish("d00", Outcome::Answered);
        assert_eq!(f.next_batch(true).len(), 1);
        assert!(f.next_batch(true).is_empty());
    }

    #[test]
    fn nothing_is_asked_unless_the_setting_is_on_and_a_screen_is_open() {
        for (discover, fleet, sessions, want) in [
            (false, true, true, false),
            (false, false, false, false),
            (true, false, false, false),
            (true, true, false, true),
            (true, false, true, true),
            (true, true, true, true),
        ] {
            assert_eq!(wanted(discover, fleet, sessions), want, "{discover} {fleet} {sessions}");
        }
        let mut f = Found::default();
        f.begin(many(5));
        assert!(f.next_batch(wanted(false, true, true)).is_empty());
        assert!(f.next_batch(wanted(true, false, false)).is_empty());
        assert_eq!(f.busy(), 0);
        assert_eq!(f.next_batch(wanted(true, true, false)).len(), 5);
    }

    #[test]
    fn a_whole_round_dials_only_the_own_untagged_online_devices() {
        let text = status(&[
            peer("kramers", 7, true, "null", "100.64.0.2"),
            peer("asleep", 7, false, "null", "100.64.0.4"),
            peer("server", 7, true, r#"["tag:server"]"#, "100.64.0.5"),
            peer("stranger", 8, true, "null", "100.64.0.6"),
            peer("pauli", 7, true, "null", "100.64.0.3"),
        ]);
        let mut f = Found::default();
        f.begin(without_configured(own_peers(&text), &[]));
        let dialled: Vec<Peer> = f.next_batch(true);
        assert_eq!(names(&dialled), ["kramers", "pauli"]);
        assert!(f.next_batch(true).is_empty());
    }

    #[test]
    fn a_refusal_is_remembered_by_its_kind_and_a_device_that_answered_stays_shown() {
        let said = |t: &str| Outcome::from_said(t);
        assert_eq!(said("refused by kramers: not allowed"), Outcome::NotAllowed);
        assert_eq!(said("refused by kramers: tagged"), Outcome::Refused("tagged".into()));
        assert_eq!(
            said("remote haetty 0.11.0 (protocol 31), here haetty 0.12.0 (protocol 32)"),
            Outcome::Version("remote haetty 0.11.0 (protocol 31), here haetty 0.12.0 (protocol 32)".into())
        );
        assert_eq!(said("no answer from kramers on the tailnet (timed out)"), Outcome::NoAnswer("timed out".into()));
        let mut f = Found::default();
        f.begin(many(3));
        f.next_batch(true);
        f.finish("d00", Outcome::Answered);
        f.finish("d01", Outcome::NotAllowed);
        f.finish("d02", Outcome::NoAnswer("timed out".into()));
        assert_eq!(f.shown_hosts(), ["d00"]);
        assert_eq!(f.keeps(), ["d00"]);
        f.begin(many(3));
        assert!(f.shows("d00") && !f.shows("d01"));
        assert_eq!(f.addr_text("d01"), "100.64.0.11");
        assert_eq!(f.addr_text("nobody"), "");
    }

    #[test]
    fn the_remembered_devices_read_back_and_the_json_names_only_the_unreached() {
        let mut f = Found::default();
        f.begin(many(4));
        f.next_batch(true);
        f.finish("d00", Outcome::Answered);
        f.finish("d01", Outcome::NotAllowed);
        f.finish(
            "d02",
            Outcome::Version("remote haetty 0.11.0 (protocol 31), here haetty 0.12.0 (protocol 32)".into()),
        );
        f.finish("d03", Outcome::NoAnswer("timed out".into()));
        let entries = f.entries(99);
        assert_eq!(parse_entries(&entries_text(&entries)), entries);
        let j = Json::parse(&unreached_json(&entries)).unwrap();
        let list = j.arr().unwrap();
        let states: Vec<&str> = list.iter().filter_map(|e| e.get("state").and_then(Json::str)).collect();
        assert_eq!(states, ["not_allowed", "version", "no_answer"]);
        assert_eq!(list[0].get("reason").and_then(Json::str), Some("not allowed"));
        assert_eq!(list[2].get("as_of").and_then(Json::num), Some(99.0));
        assert!(parse_entries("{").is_empty());
    }
}

use crate::hostrun::host_ok;

pub const MEM_FULL: u64 = 1 << 30;
pub const NOT_A_DISPATCH_HOST: &str = "not a dispatch host";

pub fn clean(text: &str, max: usize) -> String {
    let plain: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    plain.trim().chars().take(max).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Alive,
    Silent,
    Ended,
    Missing,
}

impl Phase {
    pub fn key(self) -> &'static str {
        match self {
            Phase::Alive => "alive",
            Phase::Silent => "silent",
            Phase::Ended => "ended",
            Phase::Missing => "missing",
        }
    }

    pub fn parse(key: &str) -> Option<Phase> {
        [Phase::Alive, Phase::Silent, Phase::Ended, Phase::Missing].into_iter().find(|p| p.key() == key)
    }
}

pub fn phase_of(s: Option<&haetty_proto::wire::SessionInfo>) -> Phase {
    use haetty_proto::wire::{Attention, SessionState};
    match s {
        None => Phase::Missing,
        Some(s) if !s.claude_session.is_empty() || s.attention != Attention::None || s.report.is_some() || s.busy => {
            Phase::Alive
        }
        Some(s) if s.state == SessionState::Running => Phase::Silent,
        Some(_) => Phase::Ended,
    }
}

pub fn observed(tasks: &[crate::tasks::Task], sessions: &[haetty_proto::wire::SessionInfo]) -> Vec<(String, Phase)> {
    tasks.iter().map(|t| (t.id.clone(), phase_of(crate::coord::task_session(t, sessions)))).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spec {
    One(String),
    Any(Vec<String>),
    Auto,
}

pub fn parse_spec(v: &str) -> Option<Spec> {
    match v.strip_prefix("any:") {
        Some(list) => {
            let mut names: Vec<String> = vec![];
            for n in list.split(',') {
                if !host_ok(n) || n.contains(':') || crate::config::reserved_host_name(n) {
                    return None;
                }
                if !names.iter().any(|x| x == n) {
                    names.push(n.to_string());
                }
            }
            Some(Spec::Any(names))
        }
        None if v == "auto" => Some(Spec::Auto),
        None if host_ok(v) && !crate::config::reserved_host_name(v) => Some(Spec::One(v.to_string())),
        None => None,
    }
}

pub fn chooses(v: &str) -> bool {
    pool(v).is_some()
}

pub fn pool(v: &str) -> Option<Option<Vec<String>>> {
    match parse_spec(v)? {
        Spec::Any(names) => Some(Some(names)),
        Spec::Auto => Some(None),
        Spec::One(_) => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Load {
    pub load1: Option<f64>,
    pub cpus: Option<u32>,
    pub mem_available: Option<u64>,
}

impl Load {
    pub fn per_cpu_tenths(&self) -> Option<u64> {
        let (l, c) = (self.load1?, self.cpus?);
        (l.is_finite() && l >= 0.0 && c > 0).then(|| (l / f64::from(c) * 10.0).round() as u64)
    }

    pub fn full(&self) -> bool {
        self.mem_available.is_some_and(|m| m < MEM_FULL)
    }

    pub fn text(&self) -> String {
        if self.full() {
            return "memory full".into();
        }
        match self.per_cpu_tenths() {
            Some(t) => format!("load {}.{}", t / 10, t % 10),
            None => "load unknown".into(),
        }
    }

    fn class(&self) -> u8 {
        if self.full() {
            1
        } else if self.per_cpu_tenths().is_some() {
            0
        } else {
            2
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Probe {
    Excluded(String),
    Ready { workers: usize, load: Load },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub name: String,
    pub priority: i32,
    pub max_workers: Option<u32>,
    pub probe: Probe,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ranked {
    pub name: String,
    pub workers: usize,
    pub load: Load,
}

impl Ranked {
    pub fn text(&self) -> String {
        format!("{}: {}, {}", self.name, workers_text(self.workers), self.load.text())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub eligible: Vec<Ranked>,
    pub excluded: Vec<(String, String)>,
}

pub fn workers_text(n: usize) -> String {
    format!("{n} worker{}", if n == 1 { "" } else { "s" })
}

type RankKey = (usize, u8, u64, i32, String);

pub fn choose(cands: Vec<Candidate>) -> Decision {
    let mut keyed: Vec<(RankKey, Ranked)> = vec![];
    let mut excluded = vec![];
    for c in cands {
        match c.probe {
            Probe::Excluded(why) => excluded.push((c.name, why)),
            Probe::Ready { workers, .. } if c.max_workers.is_some_and(|m| workers >= m as usize) => {
                let m = c.max_workers.unwrap_or(0);
                excluded.push((c.name, format!("max-workers {m} reached")));
            }
            Probe::Ready { workers, load } => {
                let class = load.class();
                let tenths = if class == 0 { load.per_cpu_tenths().unwrap_or(0) } else { 0 };
                let key = (workers, class, tenths, -c.priority, c.name.clone());
                keyed.push((key, Ranked { name: c.name, workers, load }));
            }
        }
    }
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Decision { eligible: keyed.into_iter().map(|(_, r)| r).collect(), excluded }
}

impl Decision {
    pub fn chosen(&self) -> Option<&Ranked> {
        self.eligible.first()
    }

    fn rest(&self) -> Vec<String> {
        let mut parts: Vec<String> = self.eligible.iter().skip(1).map(Ranked::text).collect();
        parts.extend(self.excluded.iter().map(|(n, why)| {
            if why == NOT_A_DISPATCH_HOST {
                format!("{n}: {why}")
            } else {
                format!("{n}: excluded ({why})")
            }
        }));
        parts
    }

    pub fn line(&self) -> String {
        let rest = self.rest().join("; ");
        match self.chosen() {
            Some(c) => {
                let head = format!("chose {}", c.text());
                if rest.is_empty() {
                    head
                } else {
                    format!("{head}; {rest}")
                }
            }
            None if rest.is_empty() => "no host to choose from".into(),
            None => format!("no host fits; {rest}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(l: f64, cpus: u32, mem_gib: u64) -> Load {
        Load { load1: Some(l), cpus: Some(cpus), mem_available: Some(mem_gib << 30) }
    }

    fn ready(name: &str, workers: usize, load: Load) -> Candidate {
        Candidate { name: name.into(), priority: 0, max_workers: None, probe: Probe::Ready { workers, load } }
    }

    fn names(d: &Decision) -> Vec<&str> {
        d.eligible.iter().map(|r| r.name.as_str()).collect()
    }

    #[test]
    fn the_spec_is_one_host_or_a_list_after_any() {
        assert_eq!(parse_spec("pauli"), Some(Spec::One("pauli".into())));
        assert_eq!(parse_spec("any:pauli,dirac"), Some(Spec::Any(vec!["pauli".into(), "dirac".into()])));
        assert_eq!(parse_spec("any:a,b,a"), Some(Spec::Any(vec!["a".into(), "b".into()])));
        assert_eq!(parse_spec("auto"), Some(Spec::Auto));
        for bad in ["", "any:", "any:a,", "any:,a", "any:a,-x", "any:auto", "any:a:b", "any:a b", "-x", "any"] {
            assert_eq!(parse_spec(bad), None, "{bad:?}");
        }
        assert_eq!(parse_spec("host:22"), Some(Spec::One("host:22".into())));
        assert_eq!(pool("auto"), Some(None));
        assert_eq!(pool("any:a"), Some(Some(vec!["a".to_string()])));
        assert_eq!(pool("a"), None);
        assert!(chooses("auto") && chooses("any:a,b") && !chooses("a"));
    }

    #[test]
    fn fewer_workers_come_first_whatever_the_load() {
        let d = choose(vec![ready("idle-but-two", 2, load(0.0, 8, 32)), ready("busy-but-one", 1, load(9.0, 2, 32))]);
        assert_eq!(names(&d), ["busy-but-one", "idle-but-two"]);
    }

    #[test]
    fn equal_workers_go_by_load_per_cpu_and_a_full_memory_counts_as_full() {
        let d = choose(vec![
            ready("a", 1, load(4.0, 8, 32)),
            ready("b", 1, load(1.0, 8, 32)),
            ready("c", 1, Load { mem_available: Some(1 << 29), ..load(0.0, 8, 0) }),
            ready("d", 1, load(1.0, 2, 32)),
        ]);
        assert_eq!(names(&d), ["b", "a", "d", "c"]);
        assert_eq!(d.eligible[0].load.text(), "load 0.1");
        assert_eq!(d.eligible[3].load.text(), "memory full");
    }

    #[test]
    fn an_unknown_load_ranks_after_every_known_one_and_after_a_full_one() {
        let unknown = Load { load1: None, cpus: Some(4), mem_available: None };
        let d = choose(vec![
            ready("win", 0, unknown.clone()),
            ready("full", 0, Load { mem_available: Some(1000), ..unknown.clone() }),
            ready("busy", 0, load(30.0, 2, 32)),
        ]);
        assert_eq!(names(&d), ["busy", "full", "win"]);
        assert_eq!(d.eligible[2].load.text(), "load unknown");
    }

    #[test]
    fn then_priority_higher_first_then_the_name() {
        let mut low = ready("a", 0, load(0.0, 4, 32));
        let mut high = ready("z", 0, load(0.0, 4, 32));
        let mid = ready("m", 0, load(0.04, 4, 32));
        low.priority = -1;
        high.priority = 5;
        assert_eq!(names(&choose(vec![low.clone(), mid.clone(), high.clone()])), ["z", "m", "a"]);
        let same = vec![ready("b", 0, load(0.0, 4, 32)), ready("a", 0, load(0.0, 4, 32))];
        assert_eq!(names(&choose(same)), ["a", "b"]);
    }

    #[test]
    fn the_same_input_in_any_order_gives_the_same_answer() {
        let list = vec![
            ready("a", 1, load(1.0, 4, 32)),
            ready("b", 1, load(1.0, 4, 32)),
            ready("c", 0, load(2.0, 4, 32)),
            ready("d", 1, load(0.1, 4, 32)),
        ];
        let want = choose(list.clone());
        for rot in 0..list.len() {
            let mut l = list.clone();
            l.rotate_left(rot);
            assert_eq!(choose(l), want);
            let mut r = list.clone();
            r.reverse();
            r.rotate_left(rot);
            assert_eq!(choose(r), want);
        }
    }

    #[test]
    fn a_host_at_its_max_workers_is_left_out_with_the_number() {
        let mut full = ready("dirac", 2, load(0.0, 4, 32));
        full.max_workers = Some(2);
        let mut room = ready("pauli", 1, load(0.2, 1, 32));
        room.max_workers = Some(2);
        let d = choose(vec![full, room]);
        assert_eq!(names(&d), ["pauli"]);
        assert_eq!(d.excluded, [("dirac".to_string(), "max-workers 2 reached".to_string())]);
        assert_eq!(d.line(), "chose pauli: 1 worker, load 0.2; dirac: excluded (max-workers 2 reached)");
    }

    #[test]
    fn text_from_another_machine_is_one_short_line_without_control_characters() {
        assert_eq!(clean("a\x1b[31mb\r\n\tc", 40), "a [31mb   c");
        assert_eq!(clean("  x  ", 40), "x");
        assert_eq!(clean(&"y".repeat(500), 10), "yyyyyyyyyy");
        assert!(!clean("\x07\x00ok\u{9b}", 40).chars().any(char::is_control));
    }

    #[test]
    fn the_phase_of_a_worker_is_what_its_session_shows() {
        use haetty_proto::wire::{Attention, SessionInfo, SessionState};
        let running = SessionInfo::reduced("s".into());
        let base = SessionInfo { state: SessionState::Exited { code: Some(0) }, ..running.clone() };
        assert_eq!(phase_of(None), Phase::Missing);
        assert_eq!(phase_of(Some(&running)), Phase::Silent, "a running session that never spoke");
        assert_eq!(phase_of(Some(&base)), Phase::Ended, "ended at once, nothing seen");
        let spoke = SessionInfo { claude_session: "c".into(), ..running.clone() };
        assert_eq!(phase_of(Some(&spoke)), Phase::Alive);
        let ended_after = SessionInfo { state: SessionState::Exited { code: Some(0) }, ..spoke };
        assert_eq!(phase_of(Some(&ended_after)), Phase::Alive, "it worked, so it did start");
        assert_eq!(phase_of(Some(&SessionInfo { attention: Attention::Ask, ..running.clone() })), Phase::Alive);
        assert_eq!(phase_of(Some(&SessionInfo { busy: true, ..running })), Phase::Alive);
        for p in [Phase::Alive, Phase::Silent, Phase::Ended, Phase::Missing] {
            assert_eq!(Phase::parse(p.key()), Some(p));
        }
        assert_eq!(Phase::parse("x"), None);
    }

    #[test]
    fn the_line_names_the_choice_the_others_and_every_exclusion() {
        let d = choose(vec![
            ready("pauli", 1, load(0.2, 1, 32)),
            ready("dirac", 3, load(0.4, 2, 32)),
            Candidate {
                name: "hpc1".into(),
                priority: 0,
                max_workers: None,
                probe: Probe::Excluded(NOT_A_DISPATCH_HOST.into()),
            },
        ]);
        assert_eq!(d.line(), "chose pauli: 1 worker, load 0.2; dirac: 3 workers, load 0.2; hpc1: not a dispatch host");
        assert_eq!(d.chosen().map(|c| c.name.as_str()), Some("pauli"));
    }

    #[test]
    fn with_no_fitting_host_nothing_is_chosen_and_every_reason_is_listed() {
        let x = |n: &str, why: &str| Candidate {
            name: n.into(),
            priority: 0,
            max_workers: None,
            probe: Probe::Excluded(why.into()),
        };
        let d = choose(vec![x("a", "ssh needs a question (BatchMode)"), x("b", "version differs")]);
        assert_eq!(d.chosen(), None);
        assert_eq!(
            d.line(),
            "no host fits; a: excluded (ssh needs a question (BatchMode)); b: excluded (version differs)"
        );
        assert_eq!(choose(vec![]).line(), "no host to choose from");
    }
}

use crate::ui::width;

pub const RECENT_DAYS: u64 = 14;
pub const RECENT_DEFAULT: usize = 3;
pub const RECENT_MAX: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceState {
    Asks,
    Dropped,
    Connected,
    Online,
    Offline,
    Unknown,
}

impl DeviceState {
    pub const ORDER: [DeviceState; 6] = [
        DeviceState::Asks,
        DeviceState::Dropped,
        DeviceState::Connected,
        DeviceState::Online,
        DeviceState::Offline,
        DeviceState::Unknown,
    ];

    fn holds(self, f: &Facts) -> bool {
        match self {
            DeviceState::Asks => f.asks > 0,
            DeviceState::Dropped => f.dropped.is_some(),
            DeviceState::Connected => f.live(),
            DeviceState::Online => f.online == Some(true),
            DeviceState::Offline => f.online == Some(false),
            DeviceState::Unknown => true,
        }
    }

    pub fn of(f: &Facts) -> DeviceState {
        DeviceState::ORDER.into_iter().find(|s| s.holds(f)).unwrap_or(DeviceState::Unknown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accent {
    P2,
    P9,
}

#[cfg(test)]
impl Accent {
    pub const ALL: [Accent; 2] = [Accent::P2, Accent::P9];

    pub const fn index(self) -> usize {
        match self {
            Accent::P2 => 2,
            Accent::P9 => 9,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Palette(Accent),
    Normal,
    Dim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub glyph: &'static str,
    pub tone: Tone,
    pub word: &'static str,
}

const fn look(glyph: &'static str, tone: Tone, word: &'static str) -> Look {
    Look { glyph, tone, word }
}

pub const LOOK: [(DeviceState, Look); 6] = [
    (DeviceState::Asks, look("●", Tone::Palette(Accent::P9), "asks")),
    (DeviceState::Dropped, look("●", Tone::Palette(Accent::P9), "lost")),
    (DeviceState::Connected, look("●", Tone::Palette(Accent::P2), "connected")),
    (DeviceState::Online, look("●", Tone::Normal, "online")),
    (DeviceState::Offline, look("●", Tone::Dim, "offline")),
    (DeviceState::Unknown, look("●", Tone::Dim, "")),
];

pub const LOOK_GREY: [(DeviceState, Look); 6] = [
    (DeviceState::Asks, look("●", Tone::Palette(Accent::P9), "asks")),
    (DeviceState::Dropped, look("✗", Tone::Normal, "lost")),
    (DeviceState::Connected, look("●", Tone::Normal, "connected")),
    (DeviceState::Online, look("·", Tone::Dim, "online")),
    (DeviceState::Offline, look("·", Tone::Dim, "offline")),
    (DeviceState::Unknown, look("·", Tone::Dim, "")),
];

pub fn look_of(table: &[(DeviceState, Look)], s: DeviceState) -> Look {
    table.iter().find(|(k, _)| *k == s).map_or(look("·", Tone::Dim, ""), |(_, l)| *l)
}

pub fn key(name: &str) -> String {
    crate::hosts::short(name).trim().to_lowercase()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    pub key: String,
    pub name: String,
    pub label: String,
    pub tabs: usize,
    pub present: bool,
    pub link_up: bool,
    pub by_ts: bool,
    pub asks: usize,
    pub dropped: Option<String>,
    pub online: Option<bool>,
    pub last_seen: Option<String>,
}

impl Facts {
    pub fn named(name: &str) -> Facts {
        Facts { key: key(name), name: name.to_string(), label: key(name), ..Facts::default() }
    }

    pub fn live(&self) -> bool {
        self.link_up || self.tabs > 0
    }

    pub fn now(&self) -> bool {
        self.present || self.live() || self.asks > 0 || self.dropped.is_some()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Favourite,
    Now,
    Recent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub key: String,
    pub name: String,
    pub label: String,
    pub state: DeviceState,
    pub look: Look,
    pub right: Vec<String>,
    pub kind: Kind,
    pub live: bool,
}

fn tabs_word(n: usize) -> String {
    format!("{n} tab{}", if n == 1 { "" } else { "s" })
}

pub fn right(f: &Facts, state: DeviceState, word: &str) -> Vec<String> {
    let mut out = match state {
        DeviceState::Asks if f.tabs > 0 => vec![format!("{word} · {}", tabs_word(f.tabs)), word.to_string()],
        DeviceState::Asks => vec![word.to_string()],
        DeviceState::Dropped => vec![f.dropped.clone().unwrap_or_default(), word.to_string()],
        DeviceState::Connected => {
            let base = if f.tabs > 0 { tabs_word(f.tabs) } else { word.to_string() };
            if f.by_ts {
                vec![format!("{base} · ts"), base]
            } else {
                vec![base]
            }
        }
        DeviceState::Offline => match f.last_seen.as_deref().and_then(|d| d.get(5..10)) {
            Some(md) => vec![format!("{word} · seen {md}"), word.to_string()],
            None => vec![word.to_string()],
        },
        DeviceState::Online | DeviceState::Unknown => vec![word.to_string()],
    };
    out.retain(|t| !t.is_empty());
    out.dedup();
    out
}

pub fn device(f: &Facts, kind: Kind, table: &[(DeviceState, Look)]) -> Device {
    let state = DeviceState::of(f);
    let look = look_of(table, state);
    Device {
        key: f.key.clone(),
        name: f.name.clone(),
        label: f.label.clone(),
        state,
        look,
        right: right(f, state, look.word),
        kind,
        live: f.live(),
    }
}

pub struct Input<'a> {
    pub favourites: &'a [String],
    pub recent: &'a [(String, u64)],
    pub recent_max: usize,
    pub now_s: u64,
    pub facts: &'a [Facts],
}

pub fn select(i: &Input, table: &[(DeviceState, Look)]) -> Vec<Device> {
    let find = |k: &str| i.facts.iter().find(|f| f.key == k).cloned().unwrap_or_else(|| Facts::named(k));
    let mut out: Vec<Device> = vec![];
    let mut seen: Vec<String> = vec![];
    for k in i.favourites.iter().map(|f| key(f.as_str())) {
        if !k.is_empty() && !seen.contains(&k) {
            out.push(device(&find(&k), Kind::Favourite, table));
            seen.push(k);
        }
    }
    let mut now: Vec<&Facts> = i.facts.iter().filter(|f| f.now() && !seen.contains(&f.key)).collect();
    now.sort_by(|a, b| a.label.cmp(&b.label).then(a.key.cmp(&b.key)));
    now.dedup_by(|a, b| a.key == b.key);
    for f in now {
        out.push(device(f, Kind::Now, table));
        seen.push(f.key.clone());
    }
    let since = i.now_s.saturating_sub(RECENT_DAYS * 86_400);
    let mut recent: Vec<&(String, u64)> = i.recent.iter().filter(|(_, t)| *t >= since).collect();
    recent.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let mut taken = 0;
    for (name, _) in recent {
        let k = key(name);
        if taken >= i.recent_max.min(RECENT_MAX) || k.is_empty() || seen.contains(&k) {
            continue;
        }
        out.push(device(&find(&k), Kind::Recent, table));
        seen.push(k);
        taken += 1;
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    Nothing,
    Title { folded: bool },
    Rows(Vec<usize>),
}

impl Fit {
    pub fn height(&self) -> usize {
        match self {
            Fit::Nothing => 0,
            Fit::Title { .. } => 2,
            Fit::Rows(r) => 2 + r.len(),
        }
    }
}

fn keeps(d: &Device) -> bool {
    d.kind == Kind::Favourite || d.live || d.state == DeviceState::Asks
}

pub fn fit(devices: &[Device], room: usize, folded: bool) -> Fit {
    if devices.is_empty() || room < 2 {
        return Fit::Nothing;
    }
    if folded {
        return Fit::Title { folded: true };
    }
    let mut shown: Vec<usize> = (0..devices.len()).collect();
    let drops: [&dyn Fn(&Device) -> bool; 2] =
        [&|d: &Device| d.kind == Kind::Recent, &|d: &Device| d.kind == Kind::Now && !keeps(d)];
    for drop in drops {
        while 2 + shown.len() > room {
            match shown.iter().rposition(|&i| drop(&devices[i])) {
                Some(p) => {
                    shown.remove(p);
                }
                None => break,
            }
        }
    }
    if 2 + shown.len() > room || shown.is_empty() {
        return Fit::Title { folded: false };
    }
    Fit::Rows(shown)
}

pub fn counts(devices: &[Device]) -> String {
    let live = devices.iter().filter(|d| d.live).count();
    let asks = devices.iter().filter(|d| d.state == DeviceState::Asks).count();
    let mut t = devices.len().to_string();
    if live > 0 {
        t.push_str(&format!(" · {live} connected"));
    }
    if asks > 0 {
        t.push_str(&format!(" · {asks} asks"));
    }
    t
}

pub fn fit_row(label: &str, right: &[String], room: usize) -> (String, Option<String>) {
    for r in right {
        if width(label) + 1 + width(r) <= room {
            return (label.to_string(), Some(r.clone()));
        }
    }
    (crate::ui::fit(label, room), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(k: &str) -> Facts {
        Facts::named(k)
    }

    #[test]
    fn the_first_state_that_holds_wins_in_the_table_order() {
        let mut f = facts("pauli");
        assert_eq!(DeviceState::of(&f), DeviceState::Unknown);
        f.online = Some(false);
        assert_eq!(DeviceState::of(&f), DeviceState::Offline);
        f.online = Some(true);
        assert_eq!(DeviceState::of(&f), DeviceState::Online);
        f.tabs = 2;
        assert_eq!(DeviceState::of(&f), DeviceState::Connected);
        f.tabs = 0;
        f.link_up = true;
        assert_eq!(DeviceState::of(&f), DeviceState::Connected, "an up link alone is connected");
        f.dropped = Some("lost".into());
        assert_eq!(DeviceState::of(&f), DeviceState::Dropped, "dropped wins over connected");
        f.asks = 1;
        assert_eq!(DeviceState::of(&f), DeviceState::Asks, "asks wins over everything");
        assert_eq!(DeviceState::ORDER.len(), LOOK.len());
        for (n, s) in DeviceState::ORDER.iter().enumerate() {
            assert_eq!(LOOK[n].0, *s, "LOOK lists the states in their order");
            assert_eq!(LOOK_GREY[n].0, *s, "LOOK_GREY lists the states in their order");
        }
    }

    #[test]
    fn today_s_table_is_red_for_asks_and_dropped_green_for_connected_and_grey_otherwise() {
        let l = |s| look_of(&LOOK, s);
        assert_eq!(l(DeviceState::Asks).tone, Tone::Palette(Accent::P9));
        assert_eq!(l(DeviceState::Dropped).tone, Tone::Palette(Accent::P9));
        assert_eq!(l(DeviceState::Connected).tone, Tone::Palette(Accent::P2));
        assert_eq!(l(DeviceState::Online).tone, Tone::Normal);
        assert_eq!(l(DeviceState::Offline).tone, Tone::Dim);
        assert_eq!(l(DeviceState::Unknown).tone, Tone::Dim);
        assert!(LOOK.iter().all(|(_, l)| l.glyph == "●"));
        let g = |s| look_of(&LOOK_GREY, s);
        assert_eq!((g(DeviceState::Connected).glyph, g(DeviceState::Connected).tone), ("●", Tone::Normal));
        assert_eq!((g(DeviceState::Asks).glyph, g(DeviceState::Asks).tone), ("●", Tone::Palette(Accent::P9)));
        assert_eq!((g(DeviceState::Dropped).glyph, g(DeviceState::Dropped).tone), ("✗", Tone::Normal));
        for s in [DeviceState::Online, DeviceState::Offline, DeviceState::Unknown] {
            assert_eq!((g(s).glyph, g(s).tone), ("·", Tone::Dim), "{s:?}");
        }
        let accents = LOOK_GREY.iter().filter(|(_, l)| matches!(l.tone, Tone::Palette(_))).count();
        assert_eq!(accents, 1, "the grey table's only colour is the question's");
    }

    #[test]
    fn the_right_hand_text_comes_from_the_state_and_the_table_s_word() {
        let mut f = facts("planck");
        f.tabs = 2;
        assert_eq!(device(&f, Kind::Now, &LOOK).right, ["2 tabs"]);
        f.tabs = 1;
        f.by_ts = true;
        assert_eq!(device(&f, Kind::Now, &LOOK).right, ["1 tab · ts", "1 tab"]);
        f.asks = 1;
        assert_eq!(device(&f, Kind::Now, &LOOK).right, ["asks · 1 tab", "asks"]);
        let mut d = facts("dirac");
        d.online = Some(false);
        d.last_seen = Some("2026-12-24".into());
        assert_eq!(device(&d, Kind::Now, &LOOK).right, ["offline · seen 12-24", "offline"]);
        d.online = Some(true);
        assert_eq!(device(&d, Kind::Now, &LOOK).right, ["online"]);
        d.online = None;
        assert!(device(&d, Kind::Now, &LOOK).right.is_empty(), "unknown says nothing");
        d.dropped = Some("lost".into());
        assert_eq!(device(&d, Kind::Now, &LOOK).right, ["lost"]);
        d.dropped = Some("host key changed".into());
        assert_eq!(device(&d, Kind::Now, &LOOK).right, ["host key changed", "lost"]);
        let mut up = facts("kdh02");
        up.link_up = true;
        assert_eq!(device(&up, Kind::Now, &LOOK).right, ["connected"]);
    }

    fn now_facts(k: &str) -> Facts {
        Facts { tabs: 1, ..facts(k) }
    }

    #[test]
    fn favourites_first_in_order_then_devices_in_use_then_the_newest_recent_ones() {
        let favourites = vec!["Pauli".to_string(), "kim@dirac".to_string(), "pauli".to_string()];
        let day = 86_400;
        let now = 100 * day;
        let recent = vec![
            ("old".to_string(), now - 15 * day),
            ("r1".to_string(), now - 3 * day),
            ("r2".to_string(), now - day),
            ("r3".to_string(), now - 2 * day),
            ("r4".to_string(), now - 4 * day),
            ("planck".to_string(), now),
            ("dirac".to_string(), now),
        ];
        let f = vec![now_facts("zeta"), now_facts("planck"), Facts { online: Some(false), ..facts("dirac") }];
        let i = Input { favourites: &favourites, recent: &recent, recent_max: 3, now_s: now, facts: &f };
        let rows = select(&i, &LOOK);
        let keys: Vec<&str> = rows.iter().map(|d| d.key.as_str()).collect();
        assert_eq!(keys, ["pauli", "dirac", "planck", "zeta", "r2", "r3", "r1"]);
        assert_eq!(rows[0].kind, Kind::Favourite);
        assert_eq!(rows[1].state, DeviceState::Offline, "a favourite takes its facts");
        assert_eq!(rows[0].state, DeviceState::Unknown, "a favourite with no facts is still shown");
        assert_eq!(rows[2].kind, Kind::Now);
        assert_eq!(rows[4].kind, Kind::Recent);
        let none = Input { recent_max: 0, ..i };
        assert_eq!(select(&none, &LOOK).len(), 4, "sidebar-devices-recent = 0 turns the suggestion off");
        let empty = Input { favourites: &[], recent: &[], recent_max: 3, now_s: now, facts: &[facts("idle")] };
        assert!(select(&empty, &LOOK).is_empty(), "a known device without a tab, link or ask is not listed");
    }

    fn row(k: &str, kind: Kind, live: bool, state: DeviceState) -> Device {
        Device {
            key: k.into(),
            name: k.into(),
            label: k.into(),
            state,
            look: look_of(&LOOK, state),
            right: vec![],
            kind,
            live,
        }
    }

    fn sample() -> Vec<Device> {
        vec![
            row("fav", Kind::Favourite, false, DeviceState::Offline),
            row("up", Kind::Now, true, DeviceState::Connected),
            row("asks", Kind::Now, false, DeviceState::Asks),
            row("lost", Kind::Now, false, DeviceState::Dropped),
            row("r1", Kind::Recent, false, DeviceState::Online),
            row("r2", Kind::Recent, false, DeviceState::Unknown),
        ]
    }

    #[test]
    fn when_space_is_short_recent_go_first_then_the_unconnected_then_the_title_then_nothing() {
        let d = sample();
        assert_eq!(fit(&d, 20, false), Fit::Rows(vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(fit(&d, 8, false), Fit::Rows(vec![0, 1, 2, 3, 4, 5]));
        assert_eq!(fit(&d, 7, false), Fit::Rows(vec![0, 1, 2, 3, 4]), "the last recent one goes first");
        assert_eq!(fit(&d, 6, false), Fit::Rows(vec![0, 1, 2, 3]));
        assert_eq!(fit(&d, 5, false), Fit::Rows(vec![0, 1, 2]), "then the dropped one, not connected");
        assert_eq!(fit(&d, 4, false), Fit::Title { folded: false }, "favourites and connected do not fit");
        assert_eq!(fit(&d, 2, false), Fit::Title { folded: false });
        assert_eq!(fit(&d, 1, false), Fit::Nothing);
        assert_eq!(fit(&d, 0, false), Fit::Nothing);
        assert_eq!(fit(&d, 20, true), Fit::Title { folded: true }, "folding keeps the title");
        assert_eq!(fit(&[], 20, false), Fit::Nothing, "no device: nothing");
        assert_eq!(Fit::Rows(vec![0, 1]).height(), 4);
        assert_eq!(Fit::Title { folded: true }.height(), 2);
        let only_recent = vec![row("r", Kind::Recent, false, DeviceState::Online); 3];
        assert_eq!(fit(&only_recent, 3, false), Fit::Rows(vec![0]));
        assert_eq!(fit(&only_recent, 2, false), Fit::Title { folded: false });
        assert_eq!(counts(&d), "6 · 1 connected · 1 asks");
        assert_eq!(counts(&d[..1]), "1");
    }

    #[test]
    fn the_right_hand_text_goes_before_the_name_is_cut() {
        let r = vec!["offline · seen 12-24".to_string(), "offline".to_string()];
        assert_eq!(fit_row("dirac", &r, 40), ("dirac".into(), Some("offline · seen 12-24".into())));
        assert_eq!(fit_row("dirac", &r, 20), ("dirac".into(), Some("offline".into())));
        assert_eq!(fit_row("dirac", &r, 12), ("dirac".into(), None));
        assert_eq!(fit_row("a-very-long-device", &r, 8), ("a-very-…".into(), None));
        assert_eq!(fit_row("dirac", &[], 8), ("dirac".into(), None));
    }

    #[test]
    fn names_are_matched_as_the_hosts_screen_matches_them() {
        assert_eq!(key("kim@Pauli"), "pauli");
        assert_eq!(key(" Dirac "), "dirac");
        assert_eq!(Facts::named("kim@pauli").name, "kim@pauli");
    }
}

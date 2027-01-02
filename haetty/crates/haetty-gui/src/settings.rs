use haetty_core::{Cell, Rgb};

use crate::config::{fmt_num, Group, Kind, Setting, When, SETTINGS};
use crate::ui::{fit, put, width, Greys};

pub trait Source {
    fn value(&self, key: &str) -> String;
    fn on_command_line(&self, key: &str) -> bool;
    fn themes(&self) -> Vec<String>;
    fn fonts(&mut self) -> Vec<String>;
    fn path(&self) -> String;
    fn shells(&self) -> Vec<String> {
        vec![]
    }
    fn shell_label(&self, name: &str) -> String {
        name.to_string()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    None,
    Close,
    Set { key: &'static str, value: Option<String> },
    Preview(String),
    EndPreview,
    OpenConfigFile,
    ReloadConfig,
    Update(UpdateCmd),
    Keychain(KcCmd),
}

#[derive(Clone, PartialEq)]
pub enum KcCmd {
    Make,
    Add(String),
    Scan(String),
    Bind { label: String, line: String, fresh: bool },
    Remove(String),
    Delete,
    Cancel,
}

impl std::fmt::Debug for KcCmd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            KcCmd::Make => "Make",
            KcCmd::Add(_) => "Add",
            KcCmd::Scan(_) => "Scan",
            KcCmd::Bind { .. } => "Bind",
            KcCmd::Remove(_) => "Remove",
            KcCmd::Delete => "Delete",
            KcCmd::Cancel => "Cancel",
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KcView {
    pub available: bool,
    pub made: bool,
    pub labels: Vec<String>,
    pub unbound: Vec<String>,
    pub busy: Option<String>,
    pub broken: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kc {
    State,
    Make,
    Entry(usize),
    Add,
    Delete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateCmd {
    CheckNow,
    Download,
    Restart,
    Later,
    RollBack,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateView {
    pub current: String,
    pub latest: Option<String>,
    pub notes: Vec<String>,
    pub blocked: Option<String>,
    pub progress: Option<String>,
    pub ready: Option<String>,
    pub rollback: Option<String>,
    pub last_check: String,
    pub warn: Option<String>,
    pub tabs: usize,
    pub note: Option<String>,
    pub remains: Option<String>,
    pub daemon: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Up {
    Current,
    Latest,
    Blocked,
    Notes,
    Download,
    Progress,
    Restart,
    Later,
    RollBack,
    CheckNow,
    LastCheck,
    Note,
    Remains,
    Daemon,
}

#[derive(Clone, Copy)]
pub enum Item {
    Setting(&'static Setting),
    OpenFile,
    Reload,
    Update(Up),
    Kc(Kc),
}

impl PartialEq for Item {
    fn eq(&self, other: &Item) -> bool {
        match (self, other) {
            (Item::Setting(a), Item::Setting(b)) => a.key == b.key,
            (Item::OpenFile, Item::OpenFile) | (Item::Reload, Item::Reload) => true,
            (Item::Update(a), Item::Update(b)) => a == b,
            (Item::Kc(a), Item::Kc(b)) => a == b,
            _ => false,
        }
    }
}

impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Item::Setting(s) => write!(f, "Setting({})", s.key),
            Item::OpenFile => f.write_str("OpenFile"),
            Item::Reload => f.write_str("Reload"),
            Item::Update(u) => write!(f, "Update({u:?})"),
            Item::Kc(k) => write!(f, "Kc({k:?})"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Mode {
    Browse,
    Edit { buf: String },
    List { entries: Vec<String>, filter: String, sel: usize },
    Search,
    KcLabel { buf: String },
    KcSecret { label: String },
    KcBind { label: String, fresh: bool, scan: Scan },
}

#[derive(Clone, Debug, PartialEq)]
enum Scan {
    Asking,
    Got(String),
    Failed(String),
}

const ACCOUNT: [&str; 2] = [
    "Store no password for an account in which a program you do not trust works.",
    "Use a separate account for sudo there.",
];

fn with_host(label: &str) -> bool {
    label.starts_with("sudo ") || label.starts_with("ssh ")
}

fn wrap(text: &str, room: usize) -> Vec<String> {
    let room = room.max(8);
    let mut lines = Vec::new();
    let mut line = String::new();
    for mut word in text.split_inclusive(' ') {
        while width(&line) + width(word.trim_end()) > room {
            if line.is_empty() {
                let cut = word.char_indices().nth(room).map_or(word.len(), |(i, _)| i);
                lines.push(word[..cut].to_string());
                word = &word[cut..];
            } else {
                lines.push(std::mem::take(&mut line).trim_end().to_string());
            }
        }
        line.push_str(word);
    }
    lines.push(line.trim_end().to_string());
    lines
}

fn bind_page(label: &str, scan: &Scan, room: usize) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut say = |strong: bool, text: &str| out.extend(wrap(text, room).into_iter().map(|l| (strong, l)));
    say(false, &format!("Bind {label} to its host's key"));
    say(false, "");
    match scan {
        Scan::Asking => say(false, "Asking the host for its key (ssh-keyscan, no login) ..."),
        Scan::Failed(why) => {
            say(false, why);
            say(false, "");
            say(false, "Enter asks again, Esc stops. Nothing is stored.");
        }
        Scan::Got(line) => {
            let (place, print) = line.rsplit_once(" · ").unwrap_or((line.as_str(), ""));
            let file = if place.ends_with("ECDSA") { "ssh_host_ecdsa_key.pub" } else { "ssh_host_ed25519_key.pub" };
            say(false, place);
            say(true, print);
            say(false, "");
            say(false, "This must print the same fingerprint on the host itself:");
            say(false, &format!("  ssh-keygen -lf /etc/ssh/{file}"));
            say(false, "Read it at the host's own console, or in a session you already trust.");
            say(false, "known_hosts on this PC is no proof: a program can write it.");
            say(false, "");
            say(false, ACCOUNT[0]);
            say(false, ACCOUNT[1]);
            say(false, "");
            say(false, "The same: Enter, then the YubiKey's PIN and touch. Not the same: Esc, and nothing is stored.");
        }
    }
    out
}

pub struct SettingsPanel {
    group: usize,
    sel: usize,
    scroll: usize,
    mode: Mode,
    search: String,
    errors: Vec<(&'static str, String)>,
    note: Option<String>,
    order: [Group; 8],
    update: UpdateView,
    confirm: Option<Up>,
    kc: KcView,
    kc_confirm: Option<Kc>,
    bind_fits: bool,
    typed: Option<crate::keychain::Typed>,
}

struct Layout {
    two: bool,
    gw: usize,
    x0: usize,
    lw: usize,
    y0: usize,
    y1: usize,
}

const TWO_COLUMNS: usize = 64;

fn layout(cols: usize, rows: usize) -> Layout {
    let two = cols >= TWO_COLUMNS;
    let gw = if two { 15 } else { 0 };
    let x0 = if two { gw + 2 } else { 1 };
    let lw = ((cols.saturating_sub(x0)) / 2).clamp(10, 24);
    let y0 = if two { 2 } else { 3 };
    Layout { two, gw, x0, lw, y0, y1: rows.saturating_sub(2).max(y0) }
}

pub fn label(key: &str) -> String {
    let s = key.replace('-', " ");
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

use crate::ui::blank;

fn mix(a: Rgb, b: Rgb, t: u8) -> Rgb {
    let m = |x: u8, y: u8| ((x as u16 * (255 - t as u16) + y as u16 * t as u16) / 255) as u8;
    Rgb { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b) }
}

fn words_match(q: &str, text: &str) -> bool {
    let l = text.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| l.contains(w))
}

impl Default for SettingsPanel {
    fn default() -> Self {
        SettingsPanel {
            group: 0,
            sel: 0,
            scroll: 0,
            mode: Mode::Browse,
            search: String::new(),
            errors: vec![],
            note: None,
            order: Group::ALL,
            update: UpdateView::default(),
            confirm: None,
            kc: KcView::default(),
            kc_confirm: None,
            bind_fits: true,
            typed: None,
        }
    }
}

impl SettingsPanel {
    pub fn new(update_first: bool) -> SettingsPanel {
        let mut p = SettingsPanel::default();
        if update_first {
            p.order = [
                Group::Updates,
                Group::Appearance,
                Group::Font,
                Group::Window,
                Group::Terminal,
                Group::Claude,
                Group::Sidebar,
                Group::Advanced,
            ];
        }
        p
    }

    pub fn show_updates(&mut self) {
        let i = self.order.iter().position(|g| *g == Group::Updates).unwrap_or(0);
        self.set_group(i);
    }

    pub fn set_update(&mut self, v: UpdateView) {
        self.update = v;
    }

    pub fn set_keychain(&mut self, v: KcView) {
        self.kc = v;
    }

    pub fn set_scan(&mut self, label: &str, found: Result<String, String>) -> bool {
        match &mut self.mode {
            Mode::KcBind { label: l, scan, .. } if l == label && *scan == Scan::Asking => {
                *scan = match found {
                    Ok(line) => Scan::Got(line),
                    Err(why) => Scan::Failed(why),
                };
                true
            }
            _ => false,
        }
    }

    pub fn take_secret(&mut self) -> Option<crate::keychain::Secret> {
        self.typed.take().map(|t| t.into_secret())
    }

    fn kc_rows(&self) -> Vec<Item> {
        let k = &self.kc;
        let mut v = vec![Kc::State];
        if k.available && k.busy.is_none() {
            if k.made {
                v.extend((0..k.labels.len()).map(Kc::Entry));
                v.push(Kc::Add);
            } else if k.broken.is_none() {
                v.push(Kc::Make);
            }
            if k.made || k.broken.is_some() {
                v.push(Kc::Delete);
            }
        }
        v.into_iter().map(Item::Kc).collect()
    }

    fn kc_action(&mut self, k: Kc) -> Effect {
        if self.kc.busy.is_some() {
            return Effect::Keychain(KcCmd::Cancel);
        }
        match k {
            Kc::State => Effect::None,
            Kc::Make => Effect::Keychain(KcCmd::Make),
            Kc::Add => {
                self.mode = Mode::KcLabel { buf: String::new() };
                self.note = Some("Type what it is for: sudo USER@HOST, ssh USER@HOST or passphrase KEYFILE; Enter goes on, Esc stops.".into());
                Effect::None
            }
            Kc::Entry(_) | Kc::Delete if self.kc_confirm != Some(k) => {
                self.kc_confirm = Some(k);
                self.note = Some(match k {
                    Kc::Entry(i) => format!(
                        "Remove {}: the YubiKey asks for its PIN and a touch. Enter again to go on.",
                        self.kc.labels.get(i).cloned().unwrap_or_default()
                    ),
                    _ => {
                        "Delete the store: every stored password is lost (for a lost key). Enter again to go on.".into()
                    }
                });
                Effect::None
            }
            Kc::Entry(i) => {
                self.kc_confirm = None;
                self.note = None;
                match self.kc.labels.get(i) {
                    Some(l) => Effect::Keychain(KcCmd::Remove(l.clone())),
                    None => Effect::None,
                }
            }
            Kc::Delete => {
                self.kc_confirm = None;
                self.note = None;
                Effect::Keychain(KcCmd::Delete)
            }
        }
    }

    fn kc_key(&mut self, mode: Mode, key: &str, text: Option<&str>) -> Effect {
        match mode {
            Mode::KcLabel { mut buf } => match key {
                "escape" => {
                    self.note = None;
                    Effect::None
                }
                "enter" => match crate::keychain::Label::parse(buf.trim()) {
                    Ok(l) if !l.storable(false) => {
                        self.note = Some(
                            "A sudo or ssh item is named USER@HOST or USER@HOST:PORT, with the name or address ssh is given."
                                .into(),
                        );
                        self.mode = Mode::KcLabel { buf };
                        Effect::None
                    }
                    Ok(l) => {
                        let label = l.canonical().unwrap_or(l).to_string();
                        self.typed = Some(crate::keychain::Typed::default());
                        self.note = Some(if with_host(&label) {
                            "Type the password; it is not shown. Enter asks the host for its key, Esc stops.".into()
                        } else {
                            "Type the password; it is not shown. Enter saves with the YubiKey's PIN and touch, Esc stops.".into()
                        });
                        self.mode = Mode::KcSecret { label };
                        Effect::None
                    }
                    Err(e) => {
                        self.note = Some(e.to_string());
                        self.mode = Mode::KcLabel { buf };
                        Effect::None
                    }
                },
                "backspace" => {
                    buf.pop();
                    self.mode = Mode::KcLabel { buf };
                    Effect::None
                }
                _ => {
                    if let Some(t) = text {
                        buf.push_str(t);
                    }
                    self.mode = Mode::KcLabel { buf };
                    Effect::None
                }
            },
            Mode::KcSecret { label } => match key {
                "escape" => {
                    self.typed = None;
                    self.note = None;
                    Effect::None
                }
                "enter" if self.typed.as_ref().is_some_and(|t| !t.is_empty()) => {
                    self.note = None;
                    if with_host(&label) {
                        self.mode = Mode::KcBind { label: label.clone(), fresh: true, scan: Scan::Asking };
                        return Effect::Keychain(KcCmd::Scan(label));
                    }
                    Effect::Keychain(KcCmd::Add(label))
                }
                "enter" => {
                    self.note = Some("Nothing typed: type the password, or Esc stops.".into());
                    self.mode = Mode::KcSecret { label };
                    Effect::None
                }
                "backspace" => {
                    if let Some(t) = self.typed.as_mut() {
                        t.pop();
                    }
                    self.mode = Mode::KcSecret { label };
                    Effect::None
                }
                _ => {
                    if let (Some(t), Some(x)) = (self.typed.as_mut(), text) {
                        t.push_str(x);
                    }
                    self.mode = Mode::KcSecret { label };
                    Effect::None
                }
            },
            Mode::KcBind { label, fresh, scan } => match (key, scan) {
                ("escape", _) => {
                    self.typed = None;
                    self.note = None;
                    Effect::None
                }
                ("enter", Scan::Got(line)) if self.bind_fits => {
                    self.note = None;
                    Effect::Keychain(KcCmd::Bind { label, line, fresh })
                }
                ("enter", Scan::Got(line)) => {
                    self.note = Some("The window is too small to show the whole fingerprint: make it larger.".into());
                    self.mode = Mode::KcBind { label, fresh, scan: Scan::Got(line) };
                    Effect::None
                }
                ("enter", Scan::Failed(_)) => {
                    self.mode = Mode::KcBind { label: label.clone(), fresh, scan: Scan::Asking };
                    Effect::Keychain(KcCmd::Scan(label))
                }
                (_, scan) => {
                    self.mode = Mode::KcBind { label, fresh, scan };
                    Effect::None
                }
            },
            other => {
                self.mode = other;
                Effect::None
            }
        }
    }

    pub fn group(&self) -> Group {
        self.order[self.group]
    }

    fn update_rows(&self) -> Vec<Item> {
        let u = &self.update;
        let mut v = vec![Up::Current];
        if u.note.is_some() {
            v.push(Up::Note);
        }
        if u.latest.is_some() {
            v.push(Up::Latest);
            if u.remains.is_some() {
                v.push(Up::Remains);
            }
            if u.blocked.is_some() {
                v.push(Up::Blocked);
            }
            if !u.notes.is_empty() {
                v.push(Up::Notes);
            }
            if u.blocked.is_none() && u.ready.is_none() {
                v.push(Up::Download);
            }
        }
        if u.progress.is_some() {
            v.push(Up::Progress);
        }
        if u.ready.is_some() {
            v.extend([Up::Restart, Up::Later]);
        }
        if u.rollback.is_some() {
            v.push(Up::RollBack);
        }
        let mut items: Vec<Item> = v.into_iter().map(Item::Update).collect();
        items.extend(SETTINGS.iter().filter(|s| s.panel && s.group == Group::Updates).map(Item::Setting));
        items.extend([Item::Update(Up::CheckNow), Item::Update(Up::LastCheck)]);
        if u.daemon.is_some() {
            items.push(Item::Update(Up::Daemon));
        }
        items
    }

    pub fn items(&self) -> Vec<Item> {
        let shown = SETTINGS.iter().filter(|s| s.panel);
        if !self.search.trim().is_empty() {
            return shown
                .filter(|s| words_match(&self.search, &format!("{} {} {}", s.key, label(s.key), s.line)))
                .map(Item::Setting)
                .collect();
        }
        let g = self.group();
        if g == Group::Updates {
            return self.update_rows();
        }
        let mut v: Vec<Item> = shown.filter(|s| s.group == g).map(Item::Setting).collect();
        if g == Group::Advanced {
            v.extend(self.kc_rows());
        }
        v.extend([Item::OpenFile, Item::Reload]);
        v
    }

    pub fn selected(&self) -> Option<Item> {
        self.items().get(self.sel).copied()
    }

    pub fn typing_secret(&self) -> bool {
        matches!(self.mode, Mode::KcSecret { .. })
    }

    #[cfg(test)]
    pub fn typing(&self) -> bool {
        !matches!(self.mode, Mode::Browse)
    }

    pub fn set_error(&mut self, key: &'static str, why: String) {
        self.errors.retain(|(k, _)| *k != key);
        self.errors.push((key, why));
    }

    pub fn clear_error(&mut self, key: &str) {
        self.errors.retain(|(k, _)| *k != key);
    }

    pub fn note(&mut self, text: String) {
        self.note = Some(text);
    }

    fn leave_list(&mut self) -> Effect {
        let theme = matches!(self.selected(), Some(Item::Setting(s)) if s.kind == Kind::Theme);
        self.mode = Mode::Browse;
        if theme {
            Effect::EndPreview
        } else {
            Effect::None
        }
    }

    fn move_sel(&mut self, d: isize) {
        let n = self.items().len();
        if n == 0 {
            return;
        }
        self.sel = (self.sel as isize + d).clamp(0, n as isize - 1) as usize;
        self.note = None;
        self.kc_confirm = None;
    }

    fn set_group(&mut self, i: usize) {
        self.group = i % self.order.len();
        self.confirm = None;
        self.kc_confirm = None;
        self.sel = 0;
        self.scroll = 0;
        self.search.clear();
        self.note = None;
    }

    fn entries(s: &Setting, src: &mut dyn Source) -> Vec<String> {
        match s.kind {
            Kind::Choice(list) => list.iter().map(|x| x.to_string()).collect(),
            Kind::Theme => src.themes(),
            Kind::Shell => {
                let mut v = vec![String::new()];
                v.extend(src.shells());
                v
            }
            Kind::Font => {
                let mut v = vec![String::new()];
                v.extend(src.fonts());
                v
            }
            _ => vec![],
        }
    }

    fn shown_entries(entries: &[String], filter: &str) -> Vec<String> {
        entries.iter().filter(|e| filter.is_empty() || words_match(filter, e)).cloned().collect()
    }

    fn step(s: &'static Setting, now: &str, dir: f64) -> Effect {
        let Kind::Number { min, max, step, .. } = s.kind else { return Effect::None };
        let v: f64 = now.replace('_', "").parse().unwrap_or(min);
        let next = ((v / step).round() * step + dir * step).clamp(min, max);
        if next == v {
            return Effect::None;
        }
        Effect::Set { key: s.key, value: Some(fmt_num(next)) }
    }

    fn cycle(s: &'static Setting, now: &str, dir: isize) -> Effect {
        match s.kind {
            Kind::Bool => Effect::Set { key: s.key, value: Some((now != "true").to_string()) },
            Kind::Choice(list) => {
                let i = list.iter().position(|x| *x == now).unwrap_or(0) as isize;
                let n = list.len() as isize;
                Effect::Set { key: s.key, value: Some(list[((i + dir).rem_euclid(n)) as usize].to_string()) }
            }
            _ => Effect::None,
        }
    }

    fn update_action(&mut self, u: Up) -> Effect {
        let cmd = match u {
            Up::CheckNow => return Effect::Update(UpdateCmd::CheckNow),
            Up::Download => {
                let Some(r) = self.update.remains.clone() else { return Effect::Update(UpdateCmd::Download) };
                if self.confirm == Some(u) {
                    self.confirm = None;
                    return Effect::Update(UpdateCmd::Download);
                }
                self.confirm = Some(u);
                self.note = Some(format!("{r} — Download: Enter again to install it beside this one."));
                return Effect::None;
            }
            Up::Later => {
                self.confirm = None;
                return Effect::Update(UpdateCmd::Later);
            }
            Up::Notes => {
                let entries = self.update.notes.clone();
                self.mode = Mode::List { entries, filter: String::new(), sel: 0 };
                return Effect::None;
            }
            Up::Restart => UpdateCmd::Restart,
            Up::RollBack => UpdateCmd::RollBack,
            _ => return Effect::None,
        };
        if self.confirm == Some(u) {
            self.confirm = None;
            return Effect::Update(cmd);
        }
        self.confirm = Some(u);
        let what = if u == Up::Restart { "Restart" } else { "Roll back" };
        let mut text = format!(
            "{what}: {} tab(s) close and open again (Claude Code tabs resume); programs in shell tabs end. Enter again to go on.",
            self.update.tabs
        );
        let remains = if u == Up::Restart { self.update.remains.as_deref() } else { None };
        let warn = [remains, self.update.warn.as_deref()].into_iter().flatten().collect::<Vec<_>>();
        if !warn.is_empty() {
            text = format!("{} — {text}", warn.join(" · "));
            let items = self.items();
            if let Some(i) = items
                .iter()
                .position(|i| *i == Item::Update(Up::Later))
                .or_else(|| items.iter().position(|i| *i == Item::Update(Up::Current)))
            {
                self.sel = i;
            }
        }
        self.note = Some(text);
        Effect::None
    }

    fn activate(&mut self, src: &mut dyn Source) -> Effect {
        let Some(item) = self.selected() else { return Effect::None };
        let s = match item {
            Item::OpenFile => return Effect::OpenConfigFile,
            Item::Reload => return Effect::ReloadConfig,
            Item::Update(u) => return self.update_action(u),
            Item::Kc(k) => return self.kc_action(k),
            Item::Setting(s) => s,
        };
        if src.on_command_line(s.key) {
            self.set_error(s.key, "set on the command line: change it there".into());
            return Effect::None;
        }
        let now = src.value(s.key);
        match s.kind {
            Kind::Bool => Self::cycle(s, &now, 1),
            Kind::Choice(_) | Kind::Theme | Kind::Font | Kind::Shell => {
                let entries = Self::entries(s, src);
                let sel = entries.iter().position(|e| *e == now).unwrap_or(0);
                self.mode = Mode::List { entries, filter: String::new(), sel };
                Effect::None
            }
            Kind::Number { .. } | Kind::Text { .. } | Kind::Color => {
                self.mode = Mode::Edit { buf: now };
                Effect::None
            }
            Kind::Repeat => Effect::None,
        }
    }

    pub fn key(&mut self, key: &str, shift: bool, text: Option<&str>, src: &mut dyn Source) -> Effect {
        let item = self.selected();
        let setting = match item {
            Some(Item::Setting(s)) => Some(s),
            _ => None,
        };
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            m @ (Mode::KcLabel { .. } | Mode::KcSecret { .. } | Mode::KcBind { .. }) => self.kc_key(m, key, text),
            Mode::Edit { mut buf } => {
                let s = setting.expect("an edit has a setting");
                match key {
                    "escape" => {
                        self.clear_error(s.key);
                        return Effect::None;
                    }
                    "enter" => {
                        let v = buf.trim().to_string();
                        if v.is_empty() && !matches!(s.kind, Kind::Color | Kind::Font) {
                            self.set_error(s.key, "empty: r puts the default back".into());
                            self.mode = Mode::Edit { buf };
                            return Effect::None;
                        }
                        if v.is_empty() {
                            return Effect::Set { key: s.key, value: None };
                        }
                        return match s.check_strict(&v) {
                            Ok(_) => Effect::Set { key: s.key, value: Some(v) },
                            Err(e) => {
                                self.set_error(s.key, e);
                                self.mode = Mode::Edit { buf };
                                Effect::None
                            }
                        };
                    }
                    "backspace" => {
                        buf.pop();
                    }
                    _ => {
                        if let Some(t) = text {
                            buf.push_str(t);
                        }
                    }
                }
                self.mode = Mode::Edit { buf };
                Effect::None
            }
            Mode::List { entries, filter, sel } if setting.is_none() => {
                let n = entries.len().max(1);
                let sel = match key {
                    "up" => sel.saturating_sub(1),
                    "down" => (sel + 1).min(n - 1),
                    "pageup" => sel.saturating_sub(10),
                    "pagedown" => (sel + 10).min(n - 1),
                    _ => return Effect::None,
                };
                self.mode = Mode::List { entries, filter, sel };
                Effect::None
            }
            Mode::List { entries, mut filter, mut sel } => {
                let s = setting.expect("a list has a setting");
                let shown = Self::shown_entries(&entries, &filter);
                match key {
                    "escape" => {
                        self.mode = Mode::List { entries, filter, sel };
                        return self.leave_list();
                    }
                    "enter" => {
                        let pick = shown.get(sel).cloned().or_else(|| {
                            (matches!(s.kind, Kind::Font | Kind::Theme | Kind::Shell) && !filter.trim().is_empty())
                                .then(|| filter.trim().to_string())
                        });
                        return match pick {
                            Some(p) if p.is_empty() => Effect::Set { key: s.key, value: None },
                            Some(p) => Effect::Set { key: s.key, value: Some(p) },
                            None => {
                                self.mode = Mode::List { entries, filter, sel };
                                Effect::None
                            }
                        };
                    }
                    "up" | "down" => {
                        let n = shown.len().max(1);
                        sel = if key == "up" { sel.saturating_sub(1) } else { (sel + 1).min(n - 1) };
                        let preview = (s.kind == Kind::Theme).then(|| shown.get(sel).cloned()).flatten();
                        self.mode = Mode::List { entries, filter, sel };
                        return preview.map_or(Effect::None, Effect::Preview);
                    }
                    "backspace" => {
                        filter.pop();
                        sel = 0;
                    }
                    _ => {
                        if let Some(t) = text {
                            filter.push_str(t);
                            sel = 0;
                        }
                    }
                }
                self.mode = Mode::List { entries, filter, sel };
                Effect::None
            }
            Mode::Search => {
                match key {
                    "escape" => {
                        self.search.clear();
                        self.sel = 0;
                        return Effect::None;
                    }
                    "enter" | "down" | "tab" => return Effect::None,
                    "backspace" => {
                        self.search.pop();
                    }
                    _ => {
                        if let Some(t) = text {
                            self.search.push_str(t);
                        }
                    }
                }
                self.sel = 0;
                self.scroll = 0;
                self.mode = Mode::Search;
                Effect::None
            }
            Mode::Browse => match key {
                "escape" if !self.search.is_empty() => {
                    self.search.clear();
                    self.sel = 0;
                    Effect::None
                }
                "escape" => Effect::Close,
                "up" => {
                    self.move_sel(-1);
                    Effect::None
                }
                "down" => {
                    self.move_sel(1);
                    Effect::None
                }
                "tab" => {
                    let n = self.order.len();
                    self.set_group(if shift { self.group + n - 1 } else { self.group + 1 });
                    Effect::None
                }
                "/" => {
                    self.mode = Mode::Search;
                    Effect::None
                }
                "enter" => self.activate(src),
                "space" | "left" | "right" => {
                    let Some(s) = setting else {
                        return if key == "space" { self.activate(src) } else { Effect::None };
                    };
                    if src.on_command_line(s.key) {
                        self.set_error(s.key, "set on the command line: change it there".into());
                        return Effect::None;
                    }
                    let now = src.value(s.key);
                    let dir = if key == "left" { -1 } else { 1 };
                    match s.kind {
                        Kind::Bool | Kind::Choice(_) => Self::cycle(s, &now, dir),
                        Kind::Number { .. } if key != "space" => Self::step(s, &now, dir as f64),
                        _ if key == "space" => self.activate(src),
                        _ => Effect::None,
                    }
                }
                "b" if matches!(item, Some(Item::Kc(Kc::Entry(_)))) => {
                    let Some(Item::Kc(Kc::Entry(i))) = item else { return Effect::None };
                    match self.kc.labels.get(i).filter(|l| with_host(l)).cloned() {
                        Some(label) => {
                            self.kc_confirm = None;
                            self.note = None;
                            self.mode = Mode::KcBind { label: label.clone(), fresh: false, scan: Scan::Asking };
                            Effect::Keychain(KcCmd::Scan(label))
                        }
                        None => Effect::None,
                    }
                }
                "r" => match setting {
                    Some(s) if src.on_command_line(s.key) => {
                        self.set_error(s.key, "set on the command line: change it there".into());
                        Effect::None
                    }
                    Some(s) => Effect::Set { key: s.key, value: None },
                    None => Effect::None,
                },
                _ => {
                    if let (Some(s), Some(t)) = (setting, text) {
                        if matches!(s.kind, Kind::Number { .. })
                            && t.chars().all(|c| c.is_ascii_digit() || c == '.')
                            && !src.on_command_line(s.key)
                        {
                            self.mode = Mode::Edit { buf: t.to_string() };
                        }
                    }
                    Effect::None
                }
            },
        }
    }

    pub fn commit(&mut self, text: &str) {
        match &mut self.mode {
            Mode::Edit { buf } | Mode::KcLabel { buf } => buf.push_str(text),
            Mode::KcSecret { .. } => {
                if let Some(t) = self.typed.as_mut() {
                    t.push_str(text);
                }
            }
            Mode::List { filter, sel, .. } => {
                filter.push_str(text);
                *sel = 0;
            }
            Mode::Search => {
                self.search.push_str(text);
                self.sel = 0;
            }
            Mode::Browse | Mode::KcBind { .. } => {}
        }
    }

    pub fn wheel(&mut self, notches: i32) {
        self.move_sel(-notches as isize);
    }

    pub fn click(&mut self, col: usize, row: usize, cols: usize, rows: usize, src: &mut dyn Source) -> Effect {
        let l = layout(cols, rows);
        if let Mode::List { entries, filter, .. } = &self.mode {
            let shown = Self::shown_entries(entries, filter);
            let (top, _) = self.list_place(&l, shown.len());
            if row > top && row <= top + shown.len() && col >= l.x0 + l.lw {
                let i = row - top - 1;
                if let Mode::List { sel, .. } = &mut self.mode {
                    *sel = i;
                }
                return self.key("enter", false, None, src);
            }
            return self.leave_list();
        }
        if matches!(
            self.mode,
            Mode::Edit { .. } | Mode::Search | Mode::KcLabel { .. } | Mode::KcSecret { .. } | Mode::KcBind { .. }
        ) {
            self.mode = Mode::Browse;
            self.typed = None;
        }
        if l.two && col < l.gw {
            if row >= 2 && row - 2 < self.order.len() {
                self.set_group(row - 2);
            }
            return Effect::None;
        }
        if !l.two && row == 1 {
            let (first, mut x) = group_line(&self.order, self.group, cols);
            for (i, g) in self.order.iter().enumerate().skip(first) {
                let w = width(g.label());
                if col >= x && col < x + w {
                    self.set_group(i);
                    return Effect::None;
                }
                x += w + 2;
            }
            return Effect::None;
        }
        if row < l.y0 || row >= l.y1 {
            return Effect::None;
        }
        let i = self.scroll + row - l.y0;
        if i >= self.items().len() {
            return Effect::None;
        }
        let was = self.sel;
        self.sel = i;
        self.note = None;
        if col >= l.x0 + l.lw || was == i {
            if let Some(Item::Setting(s)) = self.selected() {
                if matches!(s.kind, Kind::Bool | Kind::Choice(_)) {
                    return self.key("space", false, None, src);
                }
            }
            return self.activate(src);
        }
        Effect::None
    }

    fn list_place(&self, l: &Layout, n: usize) -> (usize, usize) {
        let row = l.y0 + self.sel.saturating_sub(self.scroll);
        let h = n.min(l.y1.saturating_sub(l.y0 + 1)).max(1);
        if row + 1 + h <= l.y1 {
            (row, h)
        } else {
            (row.saturating_sub(h + 1).max(l.y0.saturating_sub(1)), h)
        }
    }

    pub fn draw(&mut self, grid: &mut [Vec<Cell>], g: Greys, src: &mut dyn Source) -> Option<(u16, u16)> {
        let rows = grid.len();
        let cols = grid.first().map_or(0, |r| r.len());
        if rows < 4 || cols < 20 {
            return None;
        }
        let l = layout(cols, rows);
        let bg = g.bar;
        let sel_bg = mix(bg, g.strong, 40);
        for r in grid.iter_mut() {
            for c in r.iter_mut() {
                *c = blank(g.normal, bg);
            }
        }
        let mut cursor = None;
        put(&mut grid[0], 1, "Settings", g.strong, bg, true);
        if matches!(self.mode, Mode::Search) || !self.search.is_empty() {
            let x = put(&mut grid[0], 11, "/ ", g.dim, bg, false);
            let end = put(&mut grid[0], x, &fit(&self.search, cols.saturating_sub(x + 2)), g.strong, bg, false);
            if matches!(self.mode, Mode::Search) {
                cursor = Some((end as u16, 0));
            }
        } else {
            let room = cols.saturating_sub(12);
            let keys = [
                "↑↓ move · Tab group · / search · r default · Esc close",
                "/ search · r default · Esc close",
                "Esc close",
            ]
            .into_iter()
            .find(|k| width(k) <= room)
            .unwrap_or("");
            let k = keys.to_string();
            put(&mut grid[0], cols.saturating_sub(width(&k) + 1), &k, g.dim, bg, false);
        }
        let searching = !self.search.trim().is_empty();
        if l.two {
            for (i, gr) in self.order.iter().enumerate() {
                let y = 2 + i;
                if y >= rows - 1 {
                    break;
                }
                let on = i == self.group && !searching;
                if on {
                    for c in &mut grid[y][..l.gw] {
                        *c = blank(g.normal, sel_bg);
                    }
                }
                put(
                    &mut grid[y],
                    1,
                    &fit(gr.label(), l.gw - 2),
                    if on { g.strong } else { g.normal },
                    if on { sel_bg } else { bg },
                    on,
                );
            }
            for r in grid.iter_mut().take(rows - 1).skip(1) {
                r[l.gw] = Cell { text: "│".into(), ..blank(g.dim, bg) };
            }
        } else {
            let (first, _) = group_line(&self.order, self.group, cols);
            let mut x = 1;
            if first > 0 {
                x = put(&mut grid[1], x, "‹ ", g.dim, bg, false);
            }
            for (i, gr) in self.order.iter().enumerate().skip(first) {
                let on = i == self.group && !searching;
                if x + width(gr.label()) + 2 >= cols {
                    put(&mut grid[1], cols - 2, "›", g.dim, bg, false);
                    break;
                }
                x = put(&mut grid[1], x, gr.label(), if on { g.strong } else { g.dim }, bg, on) + 2;
            }
        }
        let items = self.items();
        self.sel = self.sel.min(items.len().saturating_sub(1));
        let h = l.y1 - l.y0;
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if h > 0 && self.sel >= self.scroll + h {
            self.scroll = self.sel + 1 - h;
        }
        let right = cols - 1;
        for (i, item) in items.iter().enumerate().skip(self.scroll).take(h) {
            let y = l.y0 + i - self.scroll;
            let on = i == self.sel;
            let rbg = if on { sel_bg } else { bg };
            if on {
                for c in &mut grid[y][l.x0 - 1..right] {
                    *c = blank(g.normal, rbg);
                }
            }
            let fg = if on { g.strong } else { g.normal };
            match item {
                Item::OpenFile => {
                    let x = put(&mut grid[y], l.x0, "Open config file", fg, rbg, on);
                    let p = src.path();
                    put(&mut grid[y], x + 2, &crate::ui::fit_left(&p, right.saturating_sub(x + 3)), g.dim, rbg, false);
                }
                Item::Reload => {
                    put(&mut grid[y], l.x0, "Reload config", fg, rbg, on);
                }
                Item::Kc(k) => {
                    let kv = &self.kc;
                    let n = kv.labels.len();
                    let (label, value): (String, String) = match k {
                        Kc::State => (
                            "Password store".into(),
                            if !kv.available {
                                "not on this system yet (design/22)".into()
                            } else if let Some(b) = &kv.busy {
                                format!("{b} · Enter cancels")
                            } else if let Some(b) = &kv.broken {
                                b.clone()
                            } else if kv.made {
                                format!("{n} item{} · opened by the YubiKey", if n == 1 { "" } else { "s" })
                            } else {
                                "not made".into()
                            },
                        ),
                        Kc::Make => ("Make the store".into(), "with the YubiKey: PIN and touch, twice".into()),
                        Kc::Entry(i) => {
                            let label = kv.labels.get(*i).cloned().unwrap_or_default();
                            let open = kv.unbound.contains(&label);
                            (label, if open { "stored · not bound".into() } else { "stored".into() })
                        }
                        Kc::Add => ("Add a password".into(), String::new()),
                        Kc::Delete => ("Delete the store".into(), "if the YubiKey is lost".into()),
                    };
                    let typing_label = on && *k == Kc::Add && matches!(self.mode, Mode::KcLabel { .. });
                    let typing_secret = on && *k == Kc::Add && matches!(self.mode, Mode::KcSecret { .. });
                    let x = put(&mut grid[y], l.x0, &fit(&label, l.lw - 1), fg, rbg, on);
                    let vx = (l.x0 + l.lw).max(x + 2);
                    let room = right.saturating_sub(vx + 1);
                    if let (true, Mode::KcLabel { buf }) = (typing_label, &self.mode) {
                        let end = put(&mut grid[y], vx, &crate::ui::fit_left(buf, room), fg, rbg, false);
                        cursor = Some((end as u16, y as u16));
                    } else if let (true, Mode::KcSecret { label }) = (typing_secret, &self.mode) {
                        let end =
                            put(&mut grid[y], vx, &fit(&format!("{label}: typed, not shown"), room), g.dim, rbg, false);
                        cursor = Some((end as u16, y as u16));
                    } else {
                        let mut end = put(&mut grid[y], vx, &fit(&value, room), g.dim, rbg, false);
                        if self.kc_confirm == Some(*k) && end + 2 < right {
                            end = put(&mut grid[y], end + 2, &fit("press again", right - end - 2), g.dim, rbg, false);
                        }
                        let _ = end;
                    }
                }
                Item::Update(u) => {
                    let v = &self.update;
                    let (label, value): (String, String) = match u {
                        Up::Current => ("Version".into(), v.current.clone()),
                        Up::Note => ("Last update".into(), v.note.clone().unwrap_or_default()),
                        Up::Latest => ("New version".into(), v.latest.clone().unwrap_or_default()),
                        Up::Remains => ("Still running".into(), v.remains.clone().unwrap_or_default()),
                        Up::Daemon => ("Daemon".into(), v.daemon.clone().unwrap_or_default()),
                        Up::Blocked => ("Can't install here".into(), v.blocked.clone().unwrap_or_default()),
                        Up::Notes => ("What's new".into(), first_note(&v.notes)),
                        Up::Download => ("Download and install".into(), String::new()),
                        Up::Progress => ("Progress".into(), v.progress.clone().unwrap_or_default()),
                        Up::Restart => ("Restart now".into(), format!("into {}", v.ready.clone().unwrap_or_default())),
                        Up::Later => ("Later".into(), "the new version starts with haetty's next start".into()),
                        Up::RollBack => {
                            (format!("Roll back to {}", v.rollback.clone().unwrap_or_default()), String::new())
                        }
                        Up::CheckNow => ("Check now".into(), String::new()),
                        Up::LastCheck => ("Last check".into(), v.last_check.clone()),
                    };
                    let x = put(&mut grid[y], l.x0, &fit(&label, right.saturating_sub(l.x0 + 1)), fg, rbg, on);
                    let vx = (l.x0 + l.lw).max(x + 2);
                    let dim_value = matches!(
                        u,
                        Up::Blocked | Up::Notes | Up::Later | Up::Note | Up::LastCheck | Up::Remains | Up::Daemon
                    );
                    let mut end = put(
                        &mut grid[y],
                        vx,
                        &fit(&value, right.saturating_sub(vx + 1)),
                        if dim_value { g.dim } else { fg },
                        rbg,
                        false,
                    );
                    if self.confirm == Some(*u) && end + 2 < right {
                        end = put(&mut grid[y], end + 2, &fit("press again", right - end - 2), g.dim, rbg, false);
                    }
                    let _ = end;
                }
                Item::Setting(s) => {
                    put(&mut grid[y], l.x0, &fit(&label(s.key), l.lw - 1), fg, rbg, on);
                    let vx = l.x0 + l.lw;
                    let room = right.saturating_sub(vx + 1);
                    let now = src.value(s.key);
                    let editing = on && matches!(self.mode, Mode::Edit { .. });
                    let shown = if let (true, Mode::Edit { buf }) = (editing, &self.mode) {
                        buf.clone()
                    } else {
                        shown_value(s, &now)
                    };
                    let dim_value = now.is_empty() && !editing;
                    let mut x = put(
                        &mut grid[y],
                        vx,
                        &if editing { crate::ui::fit_left(&shown, room) } else { fit(&shown, room / 2 + 4) },
                        if dim_value { g.dim } else { fg },
                        rbg,
                        false,
                    );
                    if editing {
                        cursor = Some((x as u16, y as u16));
                    }
                    let default = s.default;
                    let error = self.errors.iter().find(|(k, _)| *k == s.key).map(|(_, e)| e.as_str());
                    let mut marks: Vec<String> = vec![];
                    if !editing && now != default && !(now.is_empty() && default.is_empty()) {
                        marks.push("•".into());
                    }
                    if src.on_command_line(s.key) {
                        marks.push("command line".into());
                    } else if s.when == When::NextStart {
                        marks.push("next start".into());
                    }
                    if let Some(e) = error {
                        marks = vec![e.to_string()];
                    }
                    for m in marks {
                        if x + 2 >= right {
                            break;
                        }
                        x = put(&mut grid[y], x + 2, &fit(&m, right - x - 2), g.dim, rbg, false);
                    }
                }
            }
        }
        if let (Mode::List { entries, sel, .. }, Some(Item::Update(Up::Notes))) = (&self.mode, self.selected()) {
            let lbg = mix(bg, g.strong, 20);
            for (k, y) in (l.y0..l.y1).enumerate() {
                for c in &mut grid[y][l.x0 - 1..right] {
                    *c = blank(g.normal, lbg);
                }
                if let Some(line) = entries.get(sel + k) {
                    put(&mut grid[y], l.x0, &fit(line, right.saturating_sub(l.x0 + 1)), g.normal, lbg, false);
                }
            }
        }
        let page = match &self.mode {
            Mode::KcBind { label, scan, .. } => Some(bind_page(label, scan, right.saturating_sub(l.x0 + 1))),
            _ => None,
        };
        self.bind_fits = page.as_ref().is_none_or(|p| p.len() <= l.y1.saturating_sub(l.y0));
        if let Some(lines) = page {
            let lbg = mix(bg, g.strong, 20);
            for (k, y) in (l.y0..l.y1).enumerate() {
                for c in &mut grid[y][l.x0 - 1..right] {
                    *c = blank(g.normal, lbg);
                }
                if let Some((strong, line)) = lines.get(k) {
                    put(&mut grid[y], l.x0, line, if *strong { g.strong } else { g.normal }, lbg, false);
                }
            }
        }
        if let (Mode::List { entries, filter, sel }, Some(Item::Setting(s))) = (&self.mode, self.selected()) {
            let shown = Self::shown_entries(entries, filter);
            let (top, n) = self.list_place(&l, shown.len().max(1));
            let x0 = l.x0 + l.lw - 1;
            let w = right.saturating_sub(x0).min(48);
            let lbg = mix(bg, g.strong, 20);
            for c in &mut grid[top][x0..x0 + w] {
                *c = blank(g.normal, lbg);
            }
            let x =
                put(&mut grid[top], x0 + 1, if filter.is_empty() { "type to filter: " } else { "" }, g.dim, lbg, false);
            let end = put(
                &mut grid[top],
                x,
                &crate::ui::fit_left(filter, w.saturating_sub(x - x0 + 2)),
                g.strong,
                lbg,
                false,
            );
            cursor = Some((end as u16, top as u16));
            let first = sel.saturating_sub(n.saturating_sub(1));
            for (k, e) in shown.iter().enumerate().skip(first).take(n) {
                let y = top + 1 + k - first;
                if y >= rows - 1 {
                    break;
                }
                let on = k == *sel;
                let ebg = if on { sel_bg } else { lbg };
                for c in &mut grid[y][x0..x0 + w] {
                    *c = blank(g.normal, ebg);
                }
                let text = if e.is_empty() {
                    default_name(s)
                } else if s.kind == Kind::Shell {
                    src.shell_label(e)
                } else {
                    e.clone()
                };
                put(&mut grid[y], x0 + 1, &fit(&text, w - 2), if on { g.strong } else { g.normal }, ebg, on);
            }
            if shown.is_empty() {
                let y = (top + 1).min(rows - 2);
                for c in &mut grid[y][x0..x0 + w] {
                    *c = blank(g.dim, lbg);
                }
                let t = if matches!(s.kind, Kind::Font | Kind::Theme | Kind::Shell) {
                    "Enter uses the typed name"
                } else {
                    "no match"
                };
                put(&mut grid[y], x0 + 1, t, g.dim, lbg, false);
            }
        }
        let y = rows - 1;
        let key = match (&self.note, self.selected()) {
            (None, Some(Item::Setting(s))) => s.key,
            _ => "",
        };
        let kx = cols.saturating_sub(width(key) + 1);
        put(&mut grid[y], kx, key, g.dim, bg, false);
        let room = if key.is_empty() { cols - 2 } else { kx.saturating_sub(3) };
        let text = match (&self.note, self.selected()) {
            (Some(n), _) => n.clone(),
            (None, Some(Item::Setting(s))) if s.key == "mac-keys" => s.line.to_string(),
            (None, Some(Item::Setting(s))) => crate::keymap::shown(s.line).into_owned(),
            (None, Some(Item::OpenFile)) => "Opens the file in a new tab with $EDITOR (none: only the path).".into(),
            (None, Some(Item::Reload)) => "Reads the config file again.".into(),
            (None, Some(Item::Kc(k))) => match k {
                Kc::State => "sudo and ssh passwords, opened only by the YubiKey's PIN and touch (design/22); nothing is filled yet.".into(),
                Kc::Make => "Makes a key on the YubiKey for haetty alone; Windows' window asks for the PIN and a touch.".into(),
                Kc::Entry(i) if self.kc.labels.get(i).is_some_and(|l| with_host(l)) => {
                    "b binds it to its host's key (again, if the host's key changed); Enter removes it (press again).".into()
                }
                Kc::Entry(_) => "Enter removes it (press again); the YubiKey asks for its PIN and a touch.".into(),
                Kc::Add => "Enter: what it is for, then the password (not shown); sudo and ssh items are bound to the host's key first.".into(),
                Kc::Delete => "Deletes the store file without the key (press again); the passwords in it are lost.".into(),
            },
            (None, Some(Item::Update(u))) => match u {
                Up::Download => {
                    "Downloads the release, checks its signature and sha256, installs it beside this one.".into()
                }
                Up::Notes => "Enter shows the release notes; ↑/↓ scroll, Esc goes back.".into(),
                Up::Restart => "Saves the tabs, ends this window and its sessions, starts the new version.".into(),
                Up::RollBack => "Points haetty at the version before; then the same restart as Restart now.".into(),
                Up::CheckNow => "Asks the release server once (only haetty's version is sent).".into(),
                Up::Daemon => "This version's own daemon starts once that one has exited, 10 s after its last window and session are closed; haetty ends none of them.".into(),
                Up::Remains => "The new version starts once this daemon has ended: close those first, or choose Later; haetty ends none of them.".into(),
                _ => "Updates: one request a day, signed releases only (README, \"Updates\").".into(),
            },
            (None, None) => "No setting matches.".into(),
        };
        put(&mut grid[y], 1, &fit(&text, room), g.dim, bg, false);
        cursor
    }
}

fn group_line(order: &[Group], current: usize, cols: usize) -> (usize, usize) {
    let w = |i: usize| width(order[i].label()) + 2;
    let mut first = 0;
    while first < current && 1 + 2 + (first..=current).map(w).sum::<usize>() + 2 > cols {
        first += 1;
    }
    (first, if first > 0 { 3 } else { 1 })
}

fn default_name(s: &Setting) -> String {
    match s.kind {
        Kind::Font => "default (the platform's monospaced font)".into(),
        Kind::Shell => "default (the platform's shell)".into(),
        _ => "default".into(),
    }
}

fn first_note(notes: &[String]) -> String {
    let first = notes.iter().find(|l| !l.trim().is_empty() && !l.starts_with('#'));
    first.map(|l| l.replace("**", "").replace('`', "")).unwrap_or_default()
}

pub fn shown_value(s: &Setting, now: &str) -> String {
    match s.kind {
        Kind::Bool => if now == "true" { "on" } else { "off" }.into(),
        Kind::Choice(_) => format!("‹ {now} ›"),
        Kind::Color if now.is_empty() => "the theme's".into(),
        Kind::Font if now.is_empty() => "default".into(),
        _ => now.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        values: Vec<(String, String)>,
        cli: Vec<&'static str>,
    }

    impl Source for Fake {
        fn value(&self, key: &str) -> String {
            self.values
                .iter()
                .rev()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| crate::config::Config::default().value(key).unwrap_or_default())
        }
        fn on_command_line(&self, key: &str) -> bool {
            self.cli.contains(&key)
        }
        fn themes(&self) -> Vec<String> {
            vec!["IBM 5153 CGA".into(), "IBM 5153 CGA (Black)".into(), "haetty classic".into()]
        }
        fn fonts(&mut self) -> Vec<String> {
            vec!["DejaVu Sans Mono".into(), "Noto Sans Mono".into()]
        }
        fn path(&self) -> String {
            "/x/haetty-dev/config".into()
        }
        fn shells(&self) -> Vec<String> {
            vec!["zsh".into(), "bash".into()]
        }
        fn shell_label(&self, name: &str) -> String {
            format!("<{name}>")
        }
    }

    fn fake() -> Fake {
        Fake { values: vec![], cli: vec![] }
    }

    #[test]
    fn whats_new_is_the_first_line_of_the_notes_without_its_marks() {
        let of = |lines: &[&str]| first_note(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        let released = [
            (
                "**Protocol 31** (R8 raised it from 29 to 30, D1 from 30 to 31; FL, AD and the rest left it where it was).",
                "Protocol 31 (R8 raised it from 29 to 30, D1 from 30 to 31; FL, AD and the rest left it where it was).",
            ),
            (
                "**Protocol 32** (DF3 raised it from 31: read-only additions, `GitScope::Base` and `WirePatch.turn`).",
                "Protocol 32 (DF3 raised it from 31: read-only additions, GitScope::Base and WirePatch.turn).",
            ),
            (
                "**Protocol 34** (`VERSION` in `crates/haetty-proto/src/wire.rs`; 0.12.3 speaks 32).",
                "Protocol 34 (VERSION in crates/haetty-proto/src/wire.rs; 0.12.3 speaks 32).",
            ),
            (
                "**Protocol 41** (`VERSION` in `crates/haetty-proto/src/wire.rs`; 0.13.0 speaks 34). **The number is the rule's**",
                "Protocol 41 (VERSION in crates/haetty-proto/src/wire.rs; 0.13.0 speaks 34). The number is the rule's",
            ),
        ];
        for (written, shown) in released {
            assert_eq!(of(&["", written, "the next line"]), shown);
        }
        assert_eq!(of(&["### Fixed", " ", "- 2 * 3 and a_b stay"]), "- 2 * 3 and a_b stay");
        assert_eq!(of(&["## Only a title"]), "");
        assert_eq!(of(&[]), "");
    }

    fn select(p: &mut SettingsPanel, key: &str) {
        let gi = Group::ALL.iter().position(|g| *g == Setting::find(key).unwrap().group).unwrap();
        p.set_group(gi);
        p.sel = p.items().iter().position(|i| matches!(i, Item::Setting(s) if s.key == key)).unwrap();
    }

    fn set(key: &'static str, v: &str) -> Effect {
        Effect::Set { key, value: Some(v.into()) }
    }

    #[test]
    fn every_panel_setting_is_in_a_group_and_the_actions_end_each_group() {
        let mut p = SettingsPanel::default();
        let mut n = 0;
        for i in 0..Group::ALL.len() {
            p.set_group(i);
            let items = p.items();
            let end = if p.group() == Group::Updates {
                [Item::Update(Up::CheckNow), Item::Update(Up::LastCheck)]
            } else {
                [Item::OpenFile, Item::Reload]
            };
            assert_eq!(&items[items.len() - 2..], &end);
            n += items.iter().filter(|i| matches!(i, Item::Setting(_))).count();
        }
        assert_eq!(n, SETTINGS.iter().filter(|s| s.panel).count());
        for k in ["saving-mode", "worker-command", "palette", "keybind", "window-padding"] {
            assert!(!Setting::find(k).unwrap().panel, "{k} is not in the panel");
        }
    }

    #[test]
    fn the_diff_settings_are_listed_in_the_sidebar_group() {
        let mut p = SettingsPanel::default();
        p.set_group(Group::ALL.iter().position(|g| *g == Group::Sidebar).unwrap());
        let keys: Vec<&str> = p
            .items()
            .iter()
            .filter_map(|i| match i {
                Item::Setting(s) => Some(s.key),
                _ => None,
            })
            .collect();
        for k in ["diff-view", "diff-split-cols", "diff-after-edit"] {
            assert!(keys.contains(&k), "{k} is in the Sidebar group");
        }
    }

    #[test]
    fn keys_change_values_through_effects() {
        let mut src = fake();
        let mut p = SettingsPanel::default();
        select(&mut p, "notifications");
        assert_eq!(p.key("space", false, None, &mut src), set("notifications", "false"));
        select(&mut p, "window-padding-color");
        assert_eq!(p.key("right", false, None, &mut src), set("window-padding-color", "extend-always"));
        assert_eq!(p.key("left", false, None, &mut src), set("window-padding-color", "background"));
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None);
        assert!(p.typing());
        assert_eq!(p.key("down", false, None, &mut src), Effect::None);
        assert_eq!(p.key("enter", false, None, &mut src), set("window-padding-color", "extend-always"));
        select(&mut p, "font-size");
        assert_eq!(p.key("right", false, None, &mut src), set("font-size", "12"));
        assert_eq!(p.key("1", false, Some("1"), &mut src), Effect::None);
        p.key("0", false, Some("0"), &mut src);
        p.key("0", false, Some("0"), &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None, "100 is out of range");
        assert_eq!(p.errors, vec![("font-size", "a number from 4 to 96".to_string())]);
        assert!(p.typing(), "the input stays open");
        p.key("backspace", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), set("font-size", "10"));
        assert_eq!(p.key("r", false, Some("r"), &mut src), Effect::Set { key: "font-size", value: None });
        assert_eq!(p.key("escape", false, None, &mut src), Effect::Close);
    }

    #[test]
    fn the_theme_list_previews_and_esc_ends_the_preview() {
        let mut src = fake();
        let mut p = SettingsPanel::default();
        select(&mut p, "theme");
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None);
        assert_eq!(p.key("down", false, None, &mut src), Effect::Preview("IBM 5153 CGA (Black)".into()));
        assert_eq!(p.key("down", false, None, &mut src), Effect::Preview("haetty classic".into()));
        assert_eq!(p.key("escape", false, None, &mut src), Effect::EndPreview);
        assert!(!p.typing());
        p.key("enter", false, None, &mut src);
        p.commit("classic");
        assert_eq!(p.key("enter", false, None, &mut src), set("theme", "haetty classic"));
    }

    #[test]
    fn a_font_name_can_be_typed_with_an_ime_or_picked() {
        let mut src = fake();
        let mut p = SettingsPanel::default();
        select(&mut p, "font-family");
        p.key("enter", false, None, &mut src);
        p.commit("나눔고딕코딩");
        assert_eq!(p.key("enter", false, None, &mut src), set("font-family", "나눔고딕코딩"));
        p.key("enter", false, None, &mut src);
        p.key("down", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), set("font-family", "DejaVu Sans Mono"));
        p.key("enter", false, None, &mut src);
        p.key("up", false, None, &mut src);
        p.key("up", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Set { key: "font-family", value: None });
    }

    #[test]
    fn the_default_shell_is_picked_from_the_profiles_or_typed() {
        let mut src = fake();
        let mut p = SettingsPanel::default();
        select(&mut p, "new-tab-program");
        p.key("enter", false, None, &mut src);
        p.key("down", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), set("new-tab-program", "zsh"));
        p.key("enter", false, None, &mut src);
        p.key("down", false, None, &mut src);
        p.key("down", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), set("new-tab-program", "bash"));
        p.key("enter", false, None, &mut src);
        for c in "pwsh -NoLogo".chars() {
            p.key(&c.to_string(), false, Some(&c.to_string()), &mut src);
        }
        assert_eq!(p.key("enter", false, None, &mut src), set("new-tab-program", "pwsh -NoLogo"));
        p.key("enter", false, None, &mut src);
        assert_eq!(
            p.key("enter", false, None, &mut src),
            Effect::Set { key: "new-tab-program", value: None },
            "the first entry is the platform's default"
        );
    }

    #[test]
    fn search_lists_matches_of_every_group_and_command_line_keys_are_not_changed() {
        let mut src = Fake { values: vec![], cli: vec!["font-size"] };
        let mut p = SettingsPanel::default();
        p.key("/", false, Some("/"), &mut src);
        for c in "padding".chars() {
            p.key(&c.to_string(), false, Some(&c.to_string()), &mut src);
        }
        let keys: Vec<&str> =
            p.items().iter().filter_map(|i| if let Item::Setting(s) = i { Some(s.key) } else { None }).collect();
        assert_eq!(keys, ["window-padding-x", "window-padding-y", "window-padding-balance", "window-padding-color"]);
        p.key("escape", false, None, &mut src);
        assert!(!p.typing() && p.items().len() > 4);
        select(&mut p, "font-size");
        assert_eq!(p.key("right", false, None, &mut src), Effect::None);
        assert!(p.errors[0].1.contains("command line"));
    }

    #[test]
    fn drawing_fits_wide_and_narrow_and_uses_greys_only() {
        let g = Greys::from(Rgb { r: 200, g: 200, b: 200 }, Rgb { r: 20, g: 20, b: 20 });
        for (cols, rows) in [(100, 30), (40, 12), (20, 4)] {
            let mut grid = vec![vec![Cell::default(); cols]; rows];
            let mut p = SettingsPanel::default();
            p.set_group(6);
            p.draw(&mut grid, g, &mut fake());
            let text: String =
                grid.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect::<String>() + "\n").collect();
            assert!(text.contains("Settings"), "{text}");
            if (40..TWO_COLUMNS).contains(&cols) {
                assert!(text.contains("‹ ") && text.contains("Advanced"), "the current group in view: {text}");
            }
            if cols >= TWO_COLUMNS {
                assert!(text.contains("Claude Code") && text.contains("│"), "{text}");
                assert!(text.contains("Engine") && text.contains("next start"), "{text}");
            }
            for c in grid.iter().flatten() {
                for col in [c.fg, c.bg].into_iter().flatten() {
                    assert!(col.r == col.g && col.g == col.b, "a grey only: {col:?}");
                }
            }
        }
    }

    fn update_panel(warn: Option<&str>) -> SettingsPanel {
        let mut p = SettingsPanel::new(true);
        p.set_update(UpdateView {
            current: "0.4.0 (aaaaaaaaaaaa)".into(),
            latest: Some("0.4.1 · 2026-11-20".into()),
            notes: vec!["### Fixed".into(), "- a thing".into()],
            ready: Some("0.4.1-bbbbbbbbbbbb".into()),
            rollback: Some("0.4.0-aaaaaaaaaaaa".into()),
            warn: warn.map(str::to_string),
            tabs: 3,
            ..Default::default()
        });
        p
    }

    fn select_up(p: &mut SettingsPanel, u: Up) {
        p.sel = p.items().iter().position(|i| *i == Item::Update(u)).unwrap();
    }

    fn panel_text(p: &mut SettingsPanel, cols: usize) -> String {
        let g = Greys::from(Rgb { r: 200, g: 200, b: 200 }, Rgb { r: 20, g: 20, b: 20 });
        let mut grid = vec![vec![Cell::default(); cols]; 30];
        p.draw(&mut grid, g, &mut fake());
        grid.iter().map(|r| r.iter().map(|c| c.text.as_str()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn the_note_of_a_failed_rollback_does_not_say_that_it_rolled_back() {
        let mut p = update_panel(None);
        let mut v = p.update.clone();
        v.note =
            Some("the rollback failed: use the \"Roll back to\" row below; the new version did not stay up".into());
        v.rollback = Some("0.4.0-aaaaaaaaaaaa".into());
        p.set_update(v);
        let shown = panel_text(&mut p, 120);
        let at = |what: &str| shown.lines().position(|l| l.contains(what)).unwrap_or_else(|| panic!("{what}: {shown}"));
        let line = shown.lines().nth(at("the rollback failed")).unwrap();
        assert!(line.contains("Last update") && !line.contains("Rolled back"), "{line}");
        assert!(line.contains("use the \"Roll back to\" row below"), "{line}");
        assert!(at("Roll back to 0.4.0-aaaaaaaaaaaa") > at("the rollback failed"), "the row is below: {shown}");
    }

    #[test]
    fn updates_come_first_and_restart_takes_two_presses() {
        let mut src = fake();
        let mut p = update_panel(None);
        assert_eq!(p.group(), Group::Updates, "first while a newer version is out");
        assert_eq!(SettingsPanel::new(false).group(), Group::Appearance);
        select_up(&mut p, Up::Restart);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None, "the first press only asks");
        assert!(p.note.as_deref().unwrap().contains("3 tab(s) close"), "{:?}", p.note);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::Restart));
        select_up(&mut p, Up::RollBack);
        p.key("enter", false, None, &mut src);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::RollBack));
        select_up(&mut p, Up::CheckNow);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::CheckNow));
        select_up(&mut p, Up::Notes);
        p.key("enter", false, None, &mut src);
        assert!(p.typing());
        p.key("escape", false, None, &mut src);
        assert!(!p.typing());
    }

    #[test]
    fn with_a_permission_wait_open_the_first_press_moves_to_later() {
        let mut src = fake();
        let mut p = update_panel(Some("1 tab(s) wait for a permission answer"));
        select_up(&mut p, Up::Restart);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None);
        assert_eq!(p.selected(), Some(Item::Update(Up::Later)), "the safe choice is selected");
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::Later), "Enter now means Later");
    }

    #[test]
    fn a_daemon_of_another_build_is_the_last_row_and_moves_no_other() {
        assert!(!update_panel(None).items().contains(&Item::Update(Up::Daemon)));
        let mut p = update_panel(None);
        let mut v = p.update.clone();
        v.daemon = Some("still the build of 0.4.0-aaaaaaaaaaaa; kept by 1 session(s) in other windows".into());
        p.set_update(v);
        let before = update_panel(None).items();
        let items = p.items();
        assert!(items[..before.len()] == before[..], "the rows above keep their places");
        assert!(items[before.len()..] == [Item::Update(Up::Daemon)]);
    }

    fn remains_panel(ready: bool) -> SettingsPanel {
        let mut p = update_panel(None);
        let mut v = p.update.clone();
        v.remains = Some("1 session(s) in other windows keep this daemon up".into());
        if !ready {
            v.ready = None;
        }
        p.set_update(v);
        p
    }

    #[test]
    fn what_still_runs_is_a_row_of_its_own_before_the_update_starts() {
        assert!(!update_panel(None).items().contains(&Item::Update(Up::Remains)));
        let p = remains_panel(false);
        let items = p.items();
        let at = |u| items.iter().position(|i| *i == Item::Update(u)).unwrap();
        assert!(at(Up::Latest) < at(Up::Remains) && at(Up::Remains) < at(Up::Download), "named before Download");
    }

    #[test]
    fn download_names_what_still_runs_and_takes_a_second_press() {
        let mut src = fake();
        let mut p = remains_panel(false);
        select_up(&mut p, Up::Download);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None, "the first press only names them");
        assert!(p.note.as_deref().unwrap().starts_with("1 session(s) in other windows"), "{:?}", p.note);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::Download));
        let mut plain = update_panel(None);
        let mut v = plain.update.clone();
        v.ready = None;
        plain.set_update(v);
        select_up(&mut plain, Up::Download);
        assert_eq!(
            plain.key("enter", false, None, &mut src),
            Effect::Update(UpdateCmd::Download),
            "nothing left: one press"
        );
    }

    #[test]
    fn restart_with_something_still_running_names_it_and_moves_to_later() {
        let mut src = fake();
        let mut p = remains_panel(true);
        select_up(&mut p, Up::Restart);
        assert_eq!(p.key("enter", false, None, &mut src), Effect::None);
        assert!(p.note.as_deref().unwrap().starts_with("1 session(s) in other windows"), "{:?}", p.note);
        assert_eq!(p.selected(), Some(Item::Update(Up::Later)), "the safe choice is selected");
        assert_eq!(p.key("enter", false, None, &mut src), Effect::Update(UpdateCmd::Later));
        select_up(&mut p, Up::RollBack);
        p.key("enter", false, None, &mut src);
        assert!(!p.note.as_deref().unwrap().contains("other windows"), "a rollback is not named for the new version");
    }
}

#[cfg(test)]
mod kc_tests {
    use super::*;

    struct Src;

    impl Source for Src {
        fn value(&self, _: &str) -> String {
            String::new()
        }
        fn on_command_line(&self, _: &str) -> bool {
            false
        }
        fn themes(&self) -> Vec<String> {
            vec![]
        }
        fn fonts(&mut self) -> Vec<String> {
            vec![]
        }
        fn path(&self) -> String {
            String::new()
        }
    }

    fn made() -> KcView {
        KcView { available: true, made: true, labels: vec!["sudo alice@build-box".into()], ..Default::default() }
    }

    fn at(view: KcView, k: Kc) -> SettingsPanel {
        let mut p = SettingsPanel::default();
        p.set_group(Group::ALL.iter().position(|g| *g == Group::Advanced).unwrap());
        p.set_keychain(view);
        p.sel = p.items().iter().position(|i| *i == Item::Kc(k)).expect("the row is shown");
        p
    }

    fn typed(p: &mut SettingsPanel, text: &str) -> Effect {
        let mut e = Effect::None;
        for ch in text.chars() {
            let t = ch.to_string();
            e = p.key(&t, false, Some(&t), &mut Src);
        }
        e
    }

    fn shown(p: &mut SettingsPanel) -> String {
        let g = Greys::from(Rgb { r: 200, g: 200, b: 200 }, Rgb { r: 20, g: 20, b: 20 });
        let mut grid = vec![vec![Cell::default(); 120]; 30];
        p.draw(&mut grid, g, &mut Src);
        grid.iter().map(|r| r.iter().map(|c| c.text.to_string()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn keychain_rows_follow_the_store_and_only_the_state_shows_where_it_is_not_available() {
        let rows =
            |v: KcView| at(v, Kc::State).items().into_iter().filter(|i| matches!(i, Item::Kc(_))).collect::<Vec<_>>();
        assert_eq!(rows(KcView::default()), vec![Item::Kc(Kc::State)]);
        assert_eq!(
            rows(KcView { available: true, ..Default::default() }),
            vec![Item::Kc(Kc::State), Item::Kc(Kc::Make)]
        );
        assert_eq!(
            rows(made()),
            vec![Item::Kc(Kc::State), Item::Kc(Kc::Entry(0)), Item::Kc(Kc::Add), Item::Kc(Kc::Delete)]
        );
        assert_eq!(rows(KcView { busy: Some("waiting".into()), ..made() }), vec![Item::Kc(Kc::State)]);
        assert_eq!(
            rows(KcView { available: true, broken: Some("can't be read".into()), ..Default::default() }),
            vec![Item::Kc(Kc::State), Item::Kc(Kc::Delete)]
        );
        let mut p = at(KcView::default(), Kc::State);
        assert!(shown(&mut p).contains("not on this system yet"));
    }

    #[test]
    fn a_typed_password_is_never_drawn_and_goes_out_only_through_take_secret() {
        let mut p = at(made(), Kc::Add);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None);
        typed(&mut p, "passphrase id_ed25519");
        assert!(!p.typing_secret(), "the label is typed with the IME");
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None);
        assert!(p.typing_secret(), "the window turns the IME off for the password");
        typed(&mut p, "hunter2-secret");
        p.commit("-more");
        let screen = shown(&mut p);
        assert!(!screen.contains("hunter2") && !screen.contains("more"), "{screen}");
        assert!(screen.contains("typed, not shown"));
        assert!(!screen.contains("••"), "no length shown");
        let e = p.key("enter", false, None, &mut Src);
        assert_eq!(e, Effect::Keychain(KcCmd::Add("passphrase id_ed25519".into())));
        assert_eq!(format!("{e:?}"), "Keychain(Add)");
        assert!(!p.typing_secret());
        let s = p.take_secret().expect("the typed password");
        assert_eq!(s.expose(), b"hunter2-secret-more");
        assert!(p.take_secret().is_none());
    }

    #[test]
    fn escape_or_a_click_drops_the_typed_password_and_a_bad_label_stays_for_correction() {
        let mut p = at(made(), Kc::Add);
        p.key("enter", false, None, &mut Src);
        typed(&mut p, "sudo nohost");
        p.key("enter", false, None, &mut Src);
        assert!(matches!(p.mode, Mode::KcLabel { .. }), "a bad label stays");
        for _ in 0.."nohost".len() {
            p.key("backspace", false, None, &mut Src);
        }
        typed(&mut p, "bob@lab");
        p.key("enter", false, None, &mut Src);
        typed(&mut p, "pw");
        p.key("escape", false, None, &mut Src);
        assert!(p.take_secret().is_none());
        assert_eq!(p.mode, Mode::Browse);
        let mut p = at(made(), Kc::Add);
        p.key("enter", false, None, &mut Src);
        typed(&mut p, "ssh bob@lab");
        p.key("enter", false, None, &mut Src);
        typed(&mut p, "pw");
        p.click(1, 29, 120, 30, &mut Src);
        assert!(p.take_secret().is_none());
    }

    const PRINT: &str = "SHA256:SQfC+vTbLURn9cTkVxIS8fGQ3FKNAJWeB0o139+gV4M";

    fn found() -> String {
        format!("lab · port 2222 · ED25519 · {PRINT}")
    }

    #[test]
    fn a_sudo_item_is_saved_only_after_its_host_s_fingerprint_was_shown_whole_and_enter_was_pressed() {
        let mut p = at(made(), Kc::Add);
        p.key("enter", false, None, &mut Src);
        typed(&mut p, "sudo bob@a,b");
        p.key("enter", false, None, &mut Src);
        assert!(matches!(p.mode, Mode::KcLabel { .. }), "a name ssh is not given stays for correction");
        assert!(p.note.as_deref().unwrap().starts_with("A sudo or ssh item is named USER@HOST or USER@HOST:PORT"));
        for _ in 0.."a,b".len() {
            p.key("backspace", false, None, &mut Src);
        }
        typed(&mut p, "lab:22");
        p.key("enter", false, None, &mut Src);
        assert_eq!(p.mode, Mode::KcSecret { label: "sudo bob@lab".into() }, "port 22 is not written");
        typed(&mut p, "hunter2-secret");
        let e = p.key("enter", false, None, &mut Src);
        assert_eq!(e, Effect::Keychain(KcCmd::Scan("sudo bob@lab".into())));
        assert_eq!(format!("{e:?}"), "Keychain(Scan)");
        let screen = shown(&mut p);
        assert!(screen.contains("Asking the host for its key") && !screen.contains("hunter2"), "{screen}");
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None, "nothing to confirm before the answer");

        assert!(!p.set_scan("sudo bob@elsewhere", Ok(found())), "an answer for another item is not taken");
        assert!(p.set_scan("sudo bob@lab", Ok(found())));
        assert!(!p.set_scan("sudo bob@lab", Ok("lab · port 22 · ED25519 · SHA256:other".into())), "one answer a scan");
        let screen = shown(&mut p);
        for part in [
            "Bind sudo bob@lab to its host's key",
            "lab · port 2222 · ED25519",
            PRINT,
            "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub",
            "known_hosts on this PC is no proof",
            "Store no password for an account in which a program you do not trust works",
            "Use a separate account for sudo there.",
            "The same: Enter, then the YubiKey's PIN and touch. Not the same: Esc",
        ] {
            assert!(screen.contains(part), "{part}\n{screen}");
        }
        assert!(!screen.contains("hunter2"));
        typed(&mut p, "x");
        let e = p.key("enter", false, None, &mut Src);
        assert_eq!(e, Effect::Keychain(KcCmd::Bind { label: "sudo bob@lab".into(), line: found(), fresh: true }));
        assert_eq!(format!("{e:?}"), "Keychain(Bind)");
        assert_eq!(p.mode, Mode::Browse);
        assert_eq!(p.take_secret().expect("the typed password").expose(), b"hunter2-secret");
    }

    #[test]
    fn a_fingerprint_that_does_not_fit_is_wrapped_and_a_page_that_does_not_fit_cannot_be_confirmed() {
        let page = bind_page("sudo bob@lab", &Scan::Got(found()), 24);
        let text: String = page.iter().map(|(_, l)| l.as_str()).collect();
        assert!(page.iter().all(|(_, l)| l.chars().count() <= 24), "{page:?}");
        assert!(text.contains(PRINT), "wrapped by letters, nothing dropped: {page:?}");
        assert_eq!(wrap("  ssh-keygen -lf file", 40), ["  ssh-keygen -lf file"]);
        assert_eq!(wrap("one two three", 8), ["one two", "three"]);
        assert_eq!(wrap("", 8), [""]);

        let mut p = at(made(), Kc::Entry(0));
        assert_eq!(
            p.key("b", false, Some("b"), &mut Src),
            Effect::Keychain(KcCmd::Scan("sudo alice@build-box".into()))
        );
        assert!(p.set_scan("sudo alice@build-box", Ok(found())));
        let g = Greys::from(Rgb { r: 200, g: 200, b: 200 }, Rgb { r: 20, g: 20, b: 20 });
        let mut small = vec![vec![Cell::default(); 60]; 8];
        p.draw(&mut small, g, &mut Src);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None);
        assert!(p.note.as_deref().unwrap().starts_with("The window is too small to show the whole fingerprint"));
        shown(&mut p);
        assert_eq!(
            p.key("enter", false, None, &mut Src),
            Effect::Keychain(KcCmd::Bind { label: "sudo alice@build-box".into(), line: found(), fresh: false })
        );
    }

    #[test]
    fn b_binds_a_stored_item_a_failed_scan_can_be_asked_again_and_esc_stores_nothing() {
        let view = KcView {
            labels: vec!["sudo alice@build-box".into(), "passphrase id_ed25519".into()],
            unbound: vec!["sudo alice@build-box".into()],
            ..made()
        };
        let mut p = at(view.clone(), Kc::Entry(1));
        assert_eq!(p.key("b", false, Some("b"), &mut Src), Effect::None, "a key file has no host");
        let mut p = at(view, Kc::Entry(0));
        let screen = shown(&mut p);
        assert!(screen.contains("stored · not bound") && screen.contains("b binds it to its host's key"), "{screen}");
        let scan = Effect::Keychain(KcCmd::Scan("sudo alice@build-box".into()));
        assert_eq!(p.key("b", false, Some("b"), &mut Src), scan);
        assert!(p.set_scan("sudo alice@build-box", Err("the host gave no key".into())));
        let screen = shown(&mut p);
        assert!(screen.contains("the host gave no key") && screen.contains("Enter asks again, Esc stops"), "{screen}");
        assert_eq!(p.key("enter", false, None, &mut Src), scan, "asked again");
        p.key("escape", false, None, &mut Src);
        assert_eq!(p.mode, Mode::Browse);
        assert!(!p.set_scan("sudo alice@build-box", Ok(found())), "an answer after Esc is not taken");
        assert_eq!(p.key("b", false, Some("b"), &mut Src), scan);
        assert!(p.set_scan("sudo alice@build-box", Ok(found())));
        p.click(1, 29, 120, 30, &mut Src);
        assert_eq!(p.mode, Mode::Browse, "a click leaves the page and confirms nothing");
    }

    #[test]
    fn removing_an_item_and_deleting_the_store_need_a_second_enter_and_a_wait_can_be_cancelled() {
        let mut p = at(made(), Kc::Entry(0));
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None);
        assert_eq!(
            p.key("enter", false, None, &mut Src),
            Effect::Keychain(KcCmd::Remove("sudo alice@build-box".into()))
        );
        let mut p = at(made(), Kc::Delete);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None);
        p.key("down", false, None, &mut Src);
        p.key("up", false, None, &mut Src);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::None, "moving away asks again");
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::Keychain(KcCmd::Delete));
        let mut p = at(KcView { available: true, ..Default::default() }, Kc::Make);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::Keychain(KcCmd::Make));
        let mut p = at(KcView { busy: Some("waiting".into()), ..made() }, Kc::State);
        assert_eq!(p.key("enter", false, None, &mut Src), Effect::Keychain(KcCmd::Cancel));
    }
}

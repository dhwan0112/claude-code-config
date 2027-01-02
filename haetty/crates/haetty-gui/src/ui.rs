use std::ops::DerefMut;

use haetty_core::{Cell, CellFlags, Cursor, Rgb, Snapshot, Width};
use haetty_proto::wire::{Attention, ClaudeInfo};

use crate::config::ProgramColour;
use crate::keymap::{Action, Keymap};

pub fn mix(a: Rgb, b: Rgb, t: u8) -> Rgb {
    let m = |x: u8, y: u8| ((x as u16 * (255 - t as u16) + y as u16 * t as u16) / 255) as u8;
    Rgb { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b) }
}

#[derive(Clone, Copy, Debug)]
pub struct Greys {
    pub bg: Rgb,
    pub bar: Rgb,
    pub dim: Rgb,
    pub normal: Rgb,
    pub strong: Rgb,
    pub wait: Rgb,
    pub ask: Rgb,
    pub added: Rgb,
    pub removed: Rgb,
    pub keyword: Rgb,
    pub number: Rgb,
    pub colour_mark: ProgramColour,
}

impl Greys {
    pub fn new(fg: Rgb, bg: Rgb, palette: &[Rgb; 16]) -> Greys {
        Greys {
            bg,
            bar: mix(bg, fg, 18),
            dim: mix(fg, bg, 120),
            normal: mix(fg, bg, 40),
            strong: fg,
            wait: palette[3],
            ask: palette[9],
            added: palette[2],
            removed: palette[1],
            keyword: palette[3],
            number: palette[6],
            colour_mark: ProgramColour::Off,
        }
    }

    pub fn with_colour_mark(self, colour_mark: ProgramColour) -> Greys {
        Greys { colour_mark, ..self }
    }

    pub fn syntax(&self, class: crate::syntax::Class) -> Rgb {
        use crate::syntax::Class;
        match class {
            Class::Keyword => self.keyword,
            Class::Str => self.added,
            Class::Num => self.number,
            Class::Comment => self.dim,
            Class::Type => self.strong,
        }
    }

    #[cfg(test)]
    pub fn from(fg: Rgb, bg: Rgb) -> Greys {
        Greys::new(fg, bg, &haetty_core::theme::Theme::base().palette)
    }
}

fn without_state_glyph(title: &str) -> &str {
    let t = title.trim();
    let mut chars = t.chars();
    match (chars.next(), chars.next()) {
        (Some(c), Some(' ')) if is_state_glyph(c) => chars.as_str().trim(),
        (Some(c), None) if is_state_glyph(c) => "",
        _ => t,
    }
}

pub fn tab_name(title: &str, program: &str) -> String {
    let stripped = without_state_glyph(title);
    if !stripped.is_empty() && !exe_title(stripped) {
        return stripped.to_string();
    }
    let p = program.rsplit(['/', '\\']).next().unwrap_or(program);
    p.strip_suffix(".exe").unwrap_or(p).to_string()
}

pub fn absolute(path: &str) -> bool {
    let b = path.as_bytes();
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

pub fn exe_title(title: &str) -> bool {
    let t = title.trim();
    let lower = t.to_ascii_lowercase();
    let end = match lower.find(".exe - ") {
        Some(i) if !t[i + 7..].trim().is_empty() => i + 4,
        _ => t.len(),
    };
    absolute(t) && lower[..end].ends_with(".exe")
}

const SHELLS: [&str; 15] = [
    "bash",
    "zsh",
    "fish",
    "sh",
    "dash",
    "ksh",
    "tcsh",
    "csh",
    "nu",
    "pwsh",
    "powershell",
    "cmd",
    "elvish",
    "xonsh",
    "wsl",
];

pub fn path_title(title: &str, program: &str) -> bool {
    let t = without_state_glyph(title);
    if t.is_empty() || exe_title(t) {
        return true;
    }
    if !absolute(t) {
        return false;
    }
    let base = t.rsplit(['/', '\\']).next().unwrap_or(t).to_ascii_lowercase();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    SHELLS.contains(&base) || (!program.is_empty() && t.eq_ignore_ascii_case(program))
}

fn is_state_glyph(c: char) -> bool {
    matches!(c as u32, 0x2800..=0x28FF)
        || matches!(
            c,
            '✳' | '✻'
                | '✽'
                | '✶'
                | '✢'
                | '✷'
                | '✸'
                | '✹'
                | '✺'
                | '*'
                | '·'
                | '•'
                | '●'
                | '○'
                | '◐'
                | '◓'
                | '◑'
                | '◒'
        )
}

pub fn cell_width(c: char) -> usize {
    crate::text_width(c).max(1)
}

pub fn width(s: &str) -> usize {
    s.chars().map(cell_width).sum()
}

pub fn fit_left(s: &str, w: usize) -> String {
    if width(s) <= w {
        return s.to_string();
    }
    let mut out: Vec<char> = vec![];
    let mut used = 0;
    for c in s.chars().rev() {
        let cw = cell_width(c);
        if used + cw + 1 > w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('…');
    out.iter().rev().collect()
}

pub fn fit(s: &str, w: usize) -> String {
    if width(s) <= w {
        return s.to_string();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        let cw = cell_width(c);
        if used + cw + 1 > w {
            break;
        }
        out.push(c);
        used += cw;
    }
    out.push('…');
    out
}

pub fn put(row: &mut [Cell], x: usize, text: &str, fg: Rgb, bg: Rgb, bold: bool) -> usize {
    let mut x = x;
    for c in text.chars() {
        let w = cell_width(c);
        if x + w > row.len() {
            break;
        }
        let flags = CellFlags(if bold { CellFlags::BOLD } else { 0 });
        row[x] = Cell {
            text: c.to_string(),
            fg: Some(fg),
            bg: Some(bg),
            flags,
            width: if w == 2 { Width::Wide } else { Width::Narrow },
            ..Default::default()
        };
        if w == 2 {
            row[x + 1] = Cell {
                text: String::new(),
                fg: Some(fg),
                bg: Some(bg),
                flags,
                width: Width::Spacer,
                ..Default::default()
            };
        }
        x += w;
    }
    x
}

pub fn blank(fg: Rgb, bg: Rgb) -> Cell {
    Cell {
        text: String::new(),
        fg: Some(fg),
        bg: Some(bg),
        flags: CellFlags(0),
        width: Width::Narrow,
        ..Default::default()
    }
}

#[derive(Clone)]
pub struct TabView<'a> {
    pub name: &'a str,
    pub exited: bool,
    pub attention: Attention,
    pub observed: bool,
    pub clear: bool,
    pub mail: bool,
    pub console_host: bool,
    pub host: Option<String>,
    pub program: Option<&'static str>,
    pub program_colour: Option<Rgb>,
}

#[derive(Clone)]
pub struct Bar<'a> {
    pub tabs: &'a [TabView<'a>],
    pub widths: Vec<usize>,
    pub active: usize,
}

impl<'a> Bar<'a> {
    #[cfg(test)]
    pub fn auto(tabs: &'a [TabView<'a>], active: usize, cols: usize) -> Bar<'a> {
        Bar { tabs, widths: crate::tabwidth::auto(tabs, active, cols), active }
    }
}

pub fn tab_bar(bar: &Bar, cols: usize, g: Greys) -> Vec<Cell> {
    tab_bar_in(bar, cols, g, true)
}

pub fn tab_bar_dim(bar: &Bar, cols: usize, g: Greys) -> Vec<Cell> {
    tab_bar_in(bar, cols, g, false)
}

fn tab_bar_in(bar: &Bar, cols: usize, g: Greys, focused: bool) -> Vec<Cell> {
    use crate::tabwidth::{attention_shown, cells, host_cells, lead, HINT, MIN};
    let mut row = vec![blank(g.dim, g.bg); cols];
    if bar.tabs.is_empty() || cols == 0 {
        return row;
    }
    let mut x = 0;
    for (i, t) in bar.tabs.iter().enumerate() {
        if x >= cols {
            break;
        }
        let end = (x + bar.widths.get(i).copied().unwrap_or(MIN)).min(cols);
        let is_active = i == bar.active;
        let bg = g.bg;
        let fg = if focused && is_active && !t.exited { g.strong } else { g.dim };
        let bold = focused && is_active;
        for c in &mut row[x..end] {
            *c = blank(fg, bg);
        }
        let mark = match (attention_shown(t.attention, is_active), t.attention) {
            (true, Attention::Wait) => Some(("● ", g.wait)),
            (true, _) => Some(("? ", g.ask)),
            _ => None,
        };
        let num = format!("{} ", i + 1);
        let mut first = x + 1;
        if let Some(colour) = t.program_colour {
            match g.colour_mark {
                ProgramColour::Off => {}
                ProgramColour::Dot => {
                    put(&mut row[..end], x, "•", colour, bg, false);
                    first = x + 2;
                }
                ProgramColour::Line => {
                    row[x].flags.0 |= CellFlags::PROGRAM_BAR;
                    row[x].underline_color = Some(colour);
                }
            }
        }
        let mut cx = put(&mut row[..end], first, &num, fg, bg, bold);
        if t.observed {
            cx = put(&mut row[..end], cx, "◦ ", g.dim, bg, false);
        }
        if t.mail {
            cx = put(&mut row[..end], cx, "✉ ", g.dim, bg, false);
        }
        if t.console_host {
            cx = put(&mut row[..end], cx, "† ", g.dim, bg, false);
        }
        if let Some((m, color)) = mark {
            cx = put(&mut row[..end], cx, m, color, bg, true);
        }
        let name_w = cells(t.name);
        let hint = if t.clear && end.saturating_sub(cx) >= cells(HINT) + 1 + name_w.clamp(1, 3) { HINT } else { "" };
        let mut room = end.saturating_sub(cx + 1 + hint.len());
        if let Some(lead) = lead(t) {
            let width = cells(&lead);
            if room >= width + name_w.min(6) {
                cx = put(&mut row[..end], cx, &lead, g.dim, bg, false);
                room -= width;
            }
        }
        let host = t.host.as_deref().map(|h| format!(" {h}")).unwrap_or_default();
        let hw = host_cells(cells(&host), room.saturating_sub(name_w.min(4)));
        cx = put(&mut row[..end], cx, &fit(t.name, room - hw), fg, bg, bold);
        if hw > 0 {
            put(&mut row[..end], cx, &fit(&host, hw), g.dim, bg, false);
        }
        if !hint.is_empty() {
            put(&mut row[..end], end - hint.len() - 1, hint, g.dim, bg, false);
        }
        if is_active {
            for c in &mut row[x..end] {
                c.flags.0 |= CellFlags::TAB_ACTIVE;
            }
        }
        x = end;
    }
    row
}

#[derive(Default, Debug)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    pub mode: PaletteMode,
}

#[derive(Default, Debug)]
pub enum PaletteMode {
    #[default]
    Actions,
    Rename {
        now: String,
    },
    Closed(Vec<(String, String)>),
    NewTask {
        step: u8,
        answers: Vec<String>,
        prefill: String,
    },
    HostTask {
        hosts: Vec<String>,
        host: Option<String>,
    },
    Message,
    Answer {
        session: String,
        question: String,
    },
    Tasks(Vec<(String, String)>),
    Agents(Vec<(String, String)>),
    Views(Vec<(String, String)>),
    MessageHosts(Vec<(String, String)>, bool),
    Dispatch(Vec<(String, String)>),
    Note {
        step: u8,
        note: String,
        about: String,
        groups: Vec<String>,
        incident: bool,
    },
    Group {
        id: String,
        groups: Vec<String>,
    },
    NameConversation {
        id: String,
        now: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Action(Action),
    Closed(usize),
    Rename(String),
    NewTask(crate::tasks::Draft, String),
    HostTask(String, String),
    Message(String),
    Answer(String, String),
    Task(usize),
    Agent(usize),
    View(usize),
    MessageHost(usize, bool),
    Dispatch(usize),
    Note(String, String, bool),
    Group(String, String),
    NameConversation(String, String),
}

fn draft(a: &[String]) -> crate::tasks::Draft {
    let g = |i: usize| a.get(i).cloned().unwrap_or_default();
    crate::tasks::Draft { title: g(0), description: g(1), scope: g(2), related: g(3), model: g(4), effort: g(5) }
}

fn group_rows(items: &[String], known: &[String]) -> Vec<(String, String, bool)> {
    items
        .iter()
        .map(|g| match g.as_str() {
            "" => ("(no group)".to_string(), String::new(), true),
            g if known.iter().any(|k| k == g) => (g.to_string(), String::new(), true),
            g => (format!("new group: {g}"), String::new(), true),
        })
        .collect()
}

fn words_match(q: &str, text: &str) -> bool {
    let l = text.to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| l.contains(w))
}

impl Palette {
    pub fn rename(now: String, custom: Option<String>) -> Palette {
        Palette { query: custom.unwrap_or_default(), selected: 0, mode: PaletteMode::Rename { now } }
    }

    pub fn closed(items: Vec<(String, String)>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Closed(items) }
    }

    pub fn new_task(prefill: String) -> Palette {
        let mode = PaletteMode::NewTask { step: 0, answers: Vec::new(), prefill };
        Palette { query: String::new(), selected: 0, mode }
    }

    pub fn host_task(hosts: Vec<String>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::HostTask { hosts, host: None } }
    }

    fn host_matches(&self) -> Vec<String> {
        let PaletteMode::HostTask { hosts, host: None, .. } = &self.mode else { return vec![] };
        hosts.iter().filter(|h| words_match(&self.query, h)).cloned().collect()
    }

    pub fn host_step(&mut self) -> bool {
        let PaletteMode::HostTask { host: None, .. } = &self.mode else { return false };
        if let Some(h) = self.host_matches().get(self.selected).cloned() {
            if let PaletteMode::HostTask { host, .. } = &mut self.mode {
                *host = Some(h);
            }
            self.query.clear();
            self.selected = 0;
        }
        true
    }

    pub fn message() -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Message }
    }

    pub fn answer(session: String, question: String) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Answer { session, question } }
    }

    pub fn views(items: Vec<(String, String)>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Views(items) }
    }

    pub fn agents(items: Vec<(String, String)>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Agents(items) }
    }

    pub fn message_hosts(items: Vec<(String, String)>, stop: bool) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::MessageHosts(items, stop) }
    }

    pub fn dispatch(items: Vec<(String, String)>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Dispatch(items) }
    }

    pub fn tasks(items: Vec<(String, String)>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Tasks(items) }
    }

    pub fn note(about: String, groups: Vec<String>) -> Palette {
        let mode = PaletteMode::Note { step: 0, note: String::new(), about, groups, incident: false };
        Palette { query: String::new(), selected: 0, mode }
    }

    pub fn move_lesson(id: String, groups: Vec<String>) -> Palette {
        Palette { query: String::new(), selected: 0, mode: PaletteMode::Group { id, groups } }
    }

    pub fn note_step(&mut self) -> bool {
        let PaletteMode::Note { step: step @ 0, note, .. } = &mut self.mode else { return false };
        if !self.query.trim().is_empty() {
            *note = std::mem::take(&mut self.query);
            *step = 1;
            self.selected = 0;
        }
        true
    }

    pub fn toggle_incident(&mut self) -> bool {
        let PaletteMode::Note { step: 1, incident, .. } = &mut self.mode else { return false };
        *incident = !*incident;
        true
    }

    fn group_items(&self) -> Vec<String> {
        let (PaletteMode::Note { groups, .. } | PaletteMode::Group { groups, .. }) = &self.mode else { return vec![] };
        let q = self.query.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut v: Vec<String> = groups.iter().filter(|g| words_match(&q, g)).cloned().collect();
        if !q.is_empty() && !groups.contains(&q) {
            v.push(q.clone());
        }
        if v.is_empty() {
            v.push(String::new());
        }
        v
    }

    pub fn task_step(&mut self) -> bool {
        let PaletteMode::NewTask { step, answers, prefill } = &mut self.mode else { return false };
        match *step {
            0 if self.query.trim().is_empty() => true,
            0..=5 => {
                answers.push(std::mem::take(&mut self.query));
                *step += 1;
                if *step == 6 {
                    self.query = prefill.clone();
                }
                true
            }
            _ => false,
        }
    }

    pub fn matches(&self) -> Vec<Action> {
        if !matches!(self.mode, PaletteMode::Actions) {
            return vec![];
        }
        Action::all().into_iter().filter(|a| words_match(&self.query, &a.label())).collect()
    }

    fn closed_matches(&self) -> Vec<usize> {
        let (PaletteMode::Closed(items)
        | PaletteMode::Tasks(items)
        | PaletteMode::Agents(items)
        | PaletteMode::Views(items)
        | PaletteMode::MessageHosts(items, _)
        | PaletteMode::Dispatch(items)) = &self.mode
        else {
            return vec![];
        };
        (0..items.len()).filter(|&i| words_match(&self.query, &format!("{} {}", items[i].0, items[i].1))).collect()
    }

    pub fn current(&self) -> Option<Pick> {
        match &self.mode {
            PaletteMode::Actions => self.matches().get(self.selected).copied().map(Pick::Action),
            PaletteMode::Rename { .. } => Some(Pick::Rename(self.query.clone())),
            PaletteMode::NameConversation { id, .. } => Some(Pick::NameConversation(id.clone(), self.query.clone())),
            PaletteMode::Closed(_) => self.closed_matches().get(self.selected).copied().map(Pick::Closed),
            PaletteMode::Tasks(_) => self.closed_matches().get(self.selected).copied().map(Pick::Task),
            PaletteMode::Agents(_) => self.closed_matches().get(self.selected).copied().map(Pick::Agent),
            PaletteMode::Views(_) => self.closed_matches().get(self.selected).copied().map(Pick::View),
            PaletteMode::MessageHosts(_, stop) => {
                self.closed_matches().get(self.selected).copied().map(|i| Pick::MessageHost(i, *stop))
            }
            PaletteMode::Dispatch(_) => self.closed_matches().get(self.selected).copied().map(Pick::Dispatch),
            PaletteMode::NewTask { step: 6, answers, .. } => Some(Pick::NewTask(draft(answers), self.query.clone())),
            PaletteMode::NewTask { .. } => None,
            PaletteMode::HostTask { host: Some(h), .. } if !self.query.trim().is_empty() => {
                Some(Pick::HostTask(h.clone(), self.query.trim().to_string()))
            }
            PaletteMode::HostTask { .. } => None,
            PaletteMode::Message => Some(Pick::Message(self.query.clone())),
            PaletteMode::Note { step: 0, .. } => None,
            PaletteMode::Note { note, incident, .. } => {
                self.group_items().get(self.selected).map(|g| Pick::Note(note.clone(), g.clone(), *incident))
            }
            PaletteMode::Group { id, .. } => {
                self.group_items().get(self.selected).map(|g| Pick::Group(id.clone(), g.clone()))
            }
            PaletteMode::Answer { session, .. } => Some(Pick::Answer(session.clone(), self.query.clone())),
        }
    }

    pub fn move_by(&mut self, d: isize) {
        let n = match self.mode {
            PaletteMode::Actions => self.matches().len(),
            PaletteMode::Rename { .. }
            | PaletteMode::NameConversation { .. }
            | PaletteMode::NewTask { .. }
            | PaletteMode::HostTask { host: Some(_), .. }
            | PaletteMode::Message
            | PaletteMode::Answer { .. } => 0,
            PaletteMode::Closed(_)
            | PaletteMode::Tasks(_)
            | PaletteMode::Agents(_)
            | PaletteMode::Views(_)
            | PaletteMode::MessageHosts(..)
            | PaletteMode::Dispatch(_) => self.closed_matches().len(),
            PaletteMode::HostTask { host: None, .. } => self.host_matches().len(),
            PaletteMode::Note { step: 0, .. } => 0,
            PaletteMode::Note { .. } | PaletteMode::Group { .. } => self.group_items().len(),
        };
        if n == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as isize + d).rem_euclid(n as isize) as usize;
    }

    pub fn draw(&self, grid: &mut [Vec<Cell>], top: usize, keys: &Keymap, g: Greys) -> Option<(u16, u16)> {
        let cols = grid.first().map_or(0, |r| r.len());
        let rows = grid.len().saturating_sub(top);
        if cols < 12 || rows < 3 {
            return None;
        }
        let w = (cols - 4).min(64);
        let x0 = (cols - w) / 2;
        let items: Vec<(String, String, bool)> = match &self.mode {
            PaletteMode::Actions => self
                .matches()
                .into_iter()
                .map(|a| (a.label(), keys.chord_for(a).map(|c| c.to_string()).unwrap_or_default(), true))
                .collect(),
            PaletteMode::Rename { now } => {
                vec![(format!("Enter renames · empty: automatic name · now: {now}"), String::new(), false)]
            }
            PaletteMode::NameConversation { now, .. } => vec![(
                format!("Enter names it in haetty only · empty: Claude Code's name · now: {now}"),
                String::new(),
                false,
            )],
            PaletteMode::Closed(list)
            | PaletteMode::Tasks(list)
            | PaletteMode::Agents(list)
            | PaletteMode::Views(list)
            | PaletteMode::MessageHosts(list, _)
            | PaletteMode::Dispatch(list) => {
                let m = self.closed_matches();
                if list.is_empty() {
                    let none = match self.mode {
                        PaletteMode::Closed(_) => "No closed tabs.",
                        PaletteMode::Agents(_) => "No agents in any tab.",
                        PaletteMode::Views(_) => "No panel view is shown.",
                        PaletteMode::MessageHosts(..) => "No machine has messages switched on (ssh-host.NAME.messages).",
                        PaletteMode::Dispatch(_) => "No host has a \"not now\" mark.",
                        _ => "No tasks.",
                    };
                    vec![(none.into(), String::new(), false)]
                } else {
                    m.into_iter().map(|i| (list[i].0.clone(), list[i].1.clone(), true)).collect()
                }
            }
            PaletteMode::NewTask { step, .. } => vec![(
                match step {
                    0 => "1/7 Enter: next · Esc: cancel".to_string(),
                    1 => "2/7 one line (more later with \"Message the worker\") · Enter: next".to_string(),
                    2 => "3/7 optional: the worker may touch only this · Enter skips".to_string(),
                    3 => "4/7 optional: comma-separated files to start from · Enter skips".to_string(),
                    4 => "5/7 optional: e.g. opus · Enter skips (Claude Code's default)".to_string(),
                    5 => "6/7 optional: e.g. high · Enter skips (Claude Code's default)".to_string(),
                    _ => "7/7 folder and base branch · Enter: worktree on a new branch task/…, beside the repository"
                        .to_string(),
                },
                String::new(),
                false,
            )],
            PaletteMode::HostTask { host: None, hosts, .. } if hosts.is_empty() => vec![(
                "No host with `ssh-host.NAME.daemon = yes` in the config file.".to_string(),
                String::new(),
                false,
            )],
            PaletteMode::HostTask { host: None, .. } => {
                self.host_matches().into_iter().map(|h| (h, "daemon".to_string(), true)).collect()
            }
            PaletteMode::HostTask { host: Some(h), .. } => vec![(
                format!("Enter: a tab runs `haetty task new --host {h}` here (its repository there: ~/projects/NAME) · Esc: cancel"),
                String::new(),
                false,
            )],
            PaletteMode::Message => {
                vec![("Enter sends it as a program, only when the worker is ready".to_string(), String::new(), false)]
            }
            PaletteMode::Answer { question, .. } => {
                vec![(format!("asks: {question} · Enter answers it"), String::new(), false)]
            }
            PaletteMode::Note { step: 0, about, .. } => vec![
                (about.clone(), String::new(), false),
                ("Enter: its group · Esc: nothing is kept".to_string(), String::new(), false),
            ],
            PaletteMode::Note { incident, groups, .. } => {
                let mut v = group_rows(&self.group_items(), groups);
                let mark = if *incident { "yes" } else { "no" };
                v.push((
                    format!("Tab: incident (irreversible or real environment): {mark} · Enter: keep"),
                    String::new(),
                    false,
                ));
                v
            }
            PaletteMode::Group { groups, .. } => group_rows(&self.group_items(), groups),
        };
        let prompt = match self.mode {
            PaletteMode::Actions => "> ",
            PaletteMode::Rename { .. } => "Rename tab: ",
            PaletteMode::NameConversation { .. } => "Name the conversation: ",
            PaletteMode::Closed(_) => "Reopen: ",
            PaletteMode::Tasks(_) => "Remove worktree: ",
            PaletteMode::Agents(_) => "Go to agent: ",
            PaletteMode::Views(_) => "Panel view: ",
            PaletteMode::MessageHosts(_, true) => "Stop messages from: ",
            PaletteMode::MessageHosts(_, false) => "Receive messages from: ",
            PaletteMode::Dispatch(_) => "Dispatch again to: ",
            PaletteMode::NewTask { step: 0, .. } => "Task title: ",
            PaletteMode::NewTask { step: 1, .. } => "Description: ",
            PaletteMode::NewTask { step: 2, .. } => "Scope (optional, blank: the whole repository): ",
            PaletteMode::NewTask { step: 3, .. } => "Related files (optional, comma-separated): ",
            PaletteMode::NewTask { step: 4, .. } => "Model (optional, blank: Claude Code's default): ",
            PaletteMode::NewTask { step: 5, .. } => "Effort (optional, blank: Claude Code's default): ",
            PaletteMode::NewTask { .. } => "Repository and base: ",
            PaletteMode::HostTask { host: None, .. } => "Host: ",
            PaletteMode::HostTask { .. } => "Task title: ",
            PaletteMode::Message => "To the worker: ",
            PaletteMode::Answer { .. } => "Answer: ",
            PaletteMode::Note { step: 0, .. } => "Correction: ",
            PaletteMode::Note { .. } => "Group: ",
            PaletteMode::Group { .. } => "Move to group: ",
        };
        let h = (items.len() + 1).min(rows.saturating_sub(1)).max(2);
        let panel = g.bar;
        let r = &mut grid[top];
        for c in &mut r[x0..x0 + w] {
            *c = blank(g.strong, panel);
        }
        let end = put(r, x0 + 1, prompt, g.dim, panel, false);
        let cursor_x = put(r, end, &fit_left(&self.query, w.saturating_sub(end - x0 + 2)), g.strong, panel, false);
        for (i, (label, key, pickable)) in items.iter().take(h - 1).enumerate() {
            let sel = *pickable && i == self.selected;
            let bg = if sel { mix(panel, g.strong, 40) } else { panel };
            let row = &mut grid[top + 1 + i];
            for c in &mut row[x0..x0 + w] {
                *c = blank(g.normal, bg);
            }
            let key = &fit_left(key, (w / 2).saturating_sub(2));
            let kw = width(key);
            put(
                row,
                x0 + 2,
                &fit(label, w.saturating_sub(kw + 5)),
                if sel {
                    g.strong
                } else if *pickable {
                    g.normal
                } else {
                    g.dim
                },
                bg,
                sel,
            );
            put(row, x0 + w - 1 - kw, key, g.dim, bg, false);
        }
        Some((cursor_x as u16, top as u16))
    }
}

pub(crate) fn pct(v: f32) -> String {
    format!("{:>3.0}%", v.clamp(0.0, 999.0))
}

pub(crate) fn level_color(v: f32, g: Greys) -> Rgb {
    if v >= 95.0 {
        g.ask
    } else if v >= 80.0 {
        g.wait
    } else {
        g.normal
    }
}

fn has_status(i: &ClaudeInfo) -> bool {
    i.context_pct.is_some() || !i.limits.is_empty() || i.cost_usd.is_some() || i.files_changed > 0 || i.busy
}

pub fn status_row_with(info: Option<&ClaudeInfo>, cols: usize, g: Greys, diff_key: &str, saving: bool) -> Vec<Cell> {
    let Some(i) = info.filter(|i| has_status(i)) else {
        return vec![blank(g.bg, g.bg); cols];
    };
    let bg = g.bar;
    let mut row = vec![blank(g.dim, bg); cols];
    let mut x = 1;
    let sep = |row: &mut Vec<Cell>, x: usize| put(row, x, "  ", g.dim, bg, false);
    let item = |row: &mut Vec<Cell>, x: &mut usize, label: &str, value: String, color: Rgb| {
        if *x > 1 {
            *x = sep(row, *x);
        }
        *x = put(row, *x, label, g.dim, bg, false);
        *x = put(row, *x, &value, color, bg, false);
    };
    match i.context_pct {
        Some(c) => item(&mut row, &mut x, "ctx ", pct(c), level_color(c, g)),
        None => item(&mut row, &mut x, "ctx ", "   –".into(), g.dim),
    }
    for l in &i.limits {
        let label = match l.name.as_str() {
            "five_hour" => "5h ".to_string(),
            "seven_day" => "7d ".to_string(),
            "spend_limit" => "spend ".to_string(),
            other => format!("{} ", other.replace('_', " ")),
        };
        item(&mut row, &mut x, &label, pct(l.used_pct), level_color(l.used_pct, g));
    }
    if let Some(c) = i.cost_usd {
        item(&mut row, &mut x, "", format!("${c:>6.2}"), g.normal);
    }
    if i.files_changed > 0 {
        let n = i.files_changed;
        let text = format!("{n} file{} changed", if n == 1 { "" } else { "s" });
        item(&mut row, &mut x, "", text, g.normal);
        if !diff_key.is_empty() {
            x = put(&mut row, x, &format!(" · {diff_key}"), g.dim, bg, false);
        }
    }
    if saving {
        if x > 1 {
            x = sep(&mut row, x);
        }
        x = put(&mut row, x, "◆ saving", g.dim, bg, false);
    }
    let _ = x;
    if i.busy {
        let t = "esc to interrupt";
        let at = cols.saturating_sub(width(t) + 1);
        put(&mut row, at, t, g.dim, bg, false);
    }
    row
}

pub const GEAR: &str = "\u{2699}\u{fe0e}";
pub const GEAR_FALLBACK: &str = "\u{2261}";

pub const NARROW_MARK: &str = "\u{2590}";

pub fn status_row_gear(
    info: Option<&ClaudeInfo>,
    cols: usize,
    g: Greys,
    diff_key: &str,
    saving: bool,
    gear: bool,
    narrow: bool,
) -> Vec<Cell> {
    let tail = 2 * usize::from(gear) + 2 * usize::from(narrow);
    if tail == 0 || cols < tail + 2 {
        return status_row_with(info, cols, g, diff_key, saving);
    }
    let mut row = status_row_with(info, cols - tail, g, diff_key, saving);
    let bg = row.last().and_then(|c| c.bg).unwrap_or(g.bg);
    if narrow {
        let mut mark = blank(g.dim, bg);
        mark.text = NARROW_MARK.into();
        row.extend([mark, blank(g.dim, bg)]);
    }
    if gear {
        row.extend([blank(g.dim, bg), blank(g.dim, bg)]);
    }
    row
}

pub fn gear_row(cols: usize, g: Greys, narrow: bool) -> Vec<Cell> {
    let mut row = vec![blank(g.dim, g.bg); cols];
    if narrow && cols >= 6 {
        row[cols - 4].text = NARROW_MARK.into();
    }
    row
}

pub type PanelGrid = (Vec<Vec<Cell>>, Option<(u16, u16)>);

#[derive(Clone, Copy, Debug)]
pub struct Gear<'a> {
    pub col: usize,
    pub row: usize,
    pub text: &'a str,
    pub hover: bool,
}

#[cfg(test)]
pub fn status_row(info: Option<&ClaudeInfo>, cols: usize, g: Greys, diff_key: &str) -> Vec<Cell> {
    status_row_with(info, cols, g, diff_key, false)
}

pub(crate) fn human(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1e6),
        n if n >= 10_000 => format!("{}k", n / 1000),
        n if n >= 1000 => format!("{:.1}k", n as f64 / 1e3),
        n => n.to_string(),
    }
}

pub(crate) fn when(unix_s: i64) -> String {
    let days = unix_s.div_euclid(86_400);
    let secs = unix_s.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{m:02}-{d:02} {:02}:{:02} UTC", secs / 3600, secs % 3600 / 60)
}

#[derive(Clone, Debug, Default)]
pub struct WorkerLine {
    pub text: String,
    pub blockers: Option<String>,
    pub next: Option<String>,
    pub tokens: Option<String>,
    pub held: Option<(String, String)>,
}

pub fn fit_link(uri: &str, w: usize) -> String {
    let uri: String = uri.chars().map(|c| if c.is_control() { '\u{fffd}' } else { c }).collect();
    if width(&uri) <= w {
        return uri;
    }
    let auth_end = match uri.find("//") {
        Some(i) => uri[i + 2..].find(['/', '?', '#']).map_or(uri.len(), |j| i + 2 + j),
        None => uri.find(':').map_or(0, |i| i + 1),
    };
    let (head, rest) = uri.split_at(auth_end);
    let hw = width(head);
    if hw + 2 > w {
        return fit(head, w);
    }
    format!("{head}{}", fit_left(rest, w - hw))
}

pub fn link_row(row: &mut [Cell], uri: &str, note: Option<&str>, g: Greys) {
    for c in row.iter_mut() {
        *c = blank(g.dim, g.bar);
    }
    let w = row.len().saturating_sub(2);
    let note = note.map(|n| format!("  · {n}")).unwrap_or_default();
    let nw = width(&note).min(w - width(uri).min(w / 2));
    let t = fit_link(uri, w - nw);
    let x = put(row, 1, &t, g.dim, g.bar, false);
    put(row, x, &fit(&note, nw), g.normal, g.bar, false);
}

pub fn hint(grid: &mut [Vec<Cell>], text: &str, g: Greys) {
    let Some(row) = grid.last_mut() else { return };
    let cols = row.len();
    let t = fit(text, cols.saturating_sub(2));
    let w = width(&t) + 2;
    let x0 = cols.saturating_sub(w);
    for c in &mut row[x0..] {
        *c = blank(g.normal, g.bar);
    }
    put(row, x0 + 1, &t, g.normal, g.bar, false);
}

pub struct Compose<'a> {
    pub screen: &'a Snapshot,
    pub accents: &'a [Rgb; 16],
    pub cols: u16,
    pub rows: u16,
    pub tab_bar: Option<Vec<Cell>>,
    pub status: Option<Vec<Cell>>,
    pub panel: Option<Vec<Vec<Cell>>>,
    pub diff: Option<&'a crate::diffview::DiffView>,
    pub dock: usize,
    pub palette: Option<(&'a Palette, &'a Keymap)>,
    pub hint: Option<&'a str>,
    pub link: Option<(&'a str, usize, Option<&'a str>)>,
    pub settings: Option<PanelGrid>,
    pub gear: Option<Gear<'a>>,
    pub panes: Vec<PaneArea<'a>>,
    pub seps: Vec<crate::panes::Sep>,
    pub outline: Option<Outline>,
    pub strip: Option<StripDraw>,
}

pub struct StripDraw {
    pub cols: usize,
    pub rows: Vec<Vec<Cell>>,
    pub outline: Option<usize>,
}

pub struct PaneArea<'a> {
    pub rect: crate::panes::Rect,
    pub bar: Option<Vec<Cell>>,
    pub more: Option<String>,
    pub screen: Option<&'a Snapshot>,
    pub status: Option<Vec<Cell>>,
    pub focused: bool,
    pub dock: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outline {
    Lines(Vec<crate::panes::Sep>),
    Box(crate::panes::Rect),
}

fn sep_cells(s: crate::panes::Sep, cols: usize, rows: usize) -> Vec<(usize, usize, &'static str)> {
    match s {
        crate::panes::Sep::Col { x, y, rows: n } if (x as usize) < cols => {
            (y as usize..(y as usize + n as usize).min(rows)).map(|yy| (x as usize, yy, "│")).collect()
        }
        crate::panes::Sep::Row { x, y, cols: n } if (y as usize) < rows => {
            (x as usize..(x as usize + n as usize).min(cols)).map(|xx| (xx, y as usize, "─")).collect()
        }
        _ => vec![],
    }
}

fn joint(up: bool, down: bool, left: bool, right: bool) -> Option<&'static str> {
    Some(match (up, down, left, right) {
        (true, true, true, true) => "┼",
        (true, true, false, true) => "├",
        (true, true, true, false) => "┤",
        (false, true, true, true) => "┬",
        (true, false, true, true) => "┴",
        (true, true, false, false) => "│",
        (false, false, true, true) => "─",
        _ => return None,
    })
}

fn around(r: crate::panes::Rect, x: usize, y: usize) -> bool {
    let (x0, y0) = (r.x as usize, r.y as usize);
    let (x1, y1) = (x0 + r.cols as usize, y0 + r.rows as usize);
    let on_col = (x + 1 == x0 || x == x1) && y + 1 >= y0 && y <= y1;
    let on_row = (y + 1 == y0 || y == y1) && x + 1 >= x0 && x <= x1;
    on_col || on_row
}

pub fn draw_seps<R: DerefMut<Target = [Cell]>>(
    grid: &mut [R],
    program: &mut [Vec<bool>],
    seps: &[crate::panes::Sep],
    focused: Option<crate::panes::Rect>,
    g: Greys,
) {
    let rows = grid.len();
    let cols = grid.first().map_or(0, |r| r.len());
    let mut on = vec![vec![false; cols]; rows];
    let cells: Vec<(usize, usize, &str)> = seps.iter().flat_map(|s| sep_cells(*s, cols, rows)).collect();
    for (x, y, _) in &cells {
        on[*y][*x] = true;
    }
    let at = |x: usize, y: usize, dx: isize, dy: isize| {
        let (Some(xx), Some(yy)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) else { return false };
        on.get(yy).and_then(|r| r.get(xx)).copied().unwrap_or(false)
    };
    for (x, y, own) in cells {
        let glyph = joint(at(x, y, 0, -1), at(x, y, 0, 1), at(x, y, -1, 0), at(x, y, 1, 0)).unwrap_or(own);
        let fg = if focused.is_some_and(|r| around(r, x, y)) { g.normal } else { g.dim };
        grid[y][x] = Cell { text: glyph.into(), ..blank(fg, g.bg) };
        program[y][x] = false;
    }
}

pub fn draw_outline<R: DerefMut<Target = [Cell]>>(grid: &mut [R], program: &mut [Vec<bool>], o: &Outline, g: Greys) {
    let rows = grid.len();
    let cols = grid.first().map_or(0, |r| r.len());
    let mut put_at = |x: usize, y: usize, t: &str| {
        if y < rows && x < cols {
            grid[y][x] = Cell { text: t.into(), ..blank(g.normal, g.bg) };
            program[y][x] = false;
        }
    };
    match o {
        Outline::Lines(seps) => {
            for (x, y, t) in seps.iter().flat_map(|s| sep_cells(*s, cols, rows)) {
                put_at(x, y, t);
            }
        }
        Outline::Box(r) => {
            let (x0, y0) = (r.x as usize, r.y as usize);
            let (w, h) = (r.cols as usize, r.rows as usize);
            if w == 0 || h == 0 {
                return;
            }
            let (x1, y1) = (x0 + w - 1, y0 + h - 1);
            for x in x0..=x1 {
                let (top, bottom) = match (x == x0, x == x1) {
                    _ if w == 1 => ("│", "│"),
                    (true, _) => ("┌", "└"),
                    (_, true) => ("┐", "┘"),
                    _ => ("─", "─"),
                };
                if h == 1 {
                    put_at(x, y0, if w == 1 { "│" } else { "─" });
                    continue;
                }
                put_at(x, y0, top);
                put_at(x, y1, bottom);
            }
            if h > 2 {
                for y in y0 + 1..y1 {
                    put_at(x0, y, "│");
                    put_at(x1, y, "│");
                }
            }
        }
    }
}

pub fn pane_body(rect: crate::panes::Rect, bar: bool, status: bool) -> crate::panes::Rect {
    let top = u16::from(bar);
    let rows = rect.rows.saturating_sub(top + u16::from(status && rect.rows > top));
    crate::panes::Rect { x: rect.x, y: rect.y + top.min(rect.rows), cols: rect.cols, rows }
}

pub fn pane_dock_rect(p: &PaneArea) -> crate::panes::Rect {
    let b = pane_body(p.rect, p.bar.is_some(), p.status.is_some());
    let dock = p.dock.min(b.cols);
    crate::panes::Rect { x: b.x + b.cols - dock, cols: dock, ..b }
}

pub const EMPTY_PANE: &str = "empty · Ctrl+Shift+T new tab · Ctrl+Shift+X close pane";

impl Compose<'_> {
    fn draw_panes(&self, grid: &mut [&mut [Cell]], program: &mut [Vec<bool>], g: Greys) -> Option<Cursor> {
        let mut out = None;
        let (cols, rows) = (self.cols as usize, self.rows as usize);
        for p in &self.panes {
            let (rx, ry) = (p.rect.x as usize, p.rect.y as usize);
            let (rc, rr) = (p.rect.cols as usize, p.rect.rows as usize);
            if rc == 0 || rr == 0 || ry >= rows || rx >= cols {
                continue;
            }
            let w = rc.min(cols - rx);
            let h = rr.min(rows - ry);
            let top = usize::from(p.bar.is_some());
            let bottom = usize::from(p.status.is_some() && h > top);
            if let Some(bar) = &p.bar {
                for (dst, c) in grid[ry][rx..rx + w].iter_mut().zip(bar) {
                    copy_cell(dst, c);
                }
                if let Some(more) = &p.more {
                    let n = width(more);
                    if n <= w {
                        put(&mut grid[ry][rx..rx + w], w - n, more, g.dim, g.bg, false);
                    }
                }
            }
            if let (Some(st), true) = (&p.status, bottom == 1) {
                for (dst, c) in grid[ry + h - 1][rx..rx + w].iter_mut().zip(st) {
                    copy_cell(dst, c);
                }
            }
            let body = h.saturating_sub(top + bottom);
            let Some(s) = p.screen else {
                if body > 0 {
                    let line = &mut grid[ry + top][rx..rx + w];
                    for c in line.iter_mut() {
                        *c = blank(g.dim, g.bg);
                    }
                    put(line, 0, &fit(&crate::keymap::shown(EMPTY_PANE), w), g.dim, g.bg, false);
                }
                continue;
            };
            for y in 0..body.min(s.rows as usize) {
                let src = &s.cells[y * s.cols as usize..(y + 1) * s.cols as usize];
                let at = ry + top + y;
                for ((dst, c), pg) in grid[at][rx..rx + w].iter_mut().zip(src).zip(program[at][rx..rx + w].iter_mut()) {
                    copy_cell(dst, c);
                    *pg = true;
                }
            }
            let Some(c) = s.cursor else { continue };
            let (cx, cy) = (c.x as usize, c.y as usize);
            if cx >= w || cy >= body || cy >= s.rows as usize {
                continue;
            }
            if p.focused {
                out = Some(Cursor { x: (rx + cx) as u16, y: (ry + top + cy) as u16, ..c });
            } else {
                grid[ry + top + cy][rx + cx].flags.0 |= CellFlags::HOLLOW_CURSOR;
            }
        }
        let lit = self.panes.len() > 1 && self.outline.is_none();
        let focused = if lit { self.panes.iter().find(|p| p.focused).map(|p| p.rect) } else { None };
        draw_seps(grid, program, &self.seps, focused, g);
        out
    }
}

fn copy_cell(to: &mut Cell, from: &Cell) {
    let Cell { text, fg, bg, flags, width, underline, underline_color, link } = from;
    to.text.clone_from(text);
    if to.link.is_some() || link.is_some() {
        to.link.clone_from(link);
    }
    (to.fg, to.bg, to.flags, to.width) = (*fg, *bg, *flags, *width);
    (to.underline, to.underline_color) = (*underline, *underline_color);
}

fn emptied(mut cells: Vec<Cell>, n: usize) -> Vec<Cell> {
    let empty = Cell::default();
    cells.truncate(n);
    for c in &mut cells {
        copy_cell(c, &empty);
    }
    cells.resize(n, empty);
    cells
}

fn rows_of(cells: &mut [Cell], cols: usize, rows: usize) -> Vec<&mut [Cell]> {
    if cols == 0 {
        return (0..rows).map(|_| Default::default()).collect();
    }
    cells.chunks_mut(cols).collect()
}

#[cfg(test)]
fn used_cell() -> Cell {
    Cell {
        text: "old text".into(),
        fg: Some(Rgb { r: 1, g: 2, b: 3 }),
        bg: Some(Rgb { r: 4, g: 5, b: 6 }),
        flags: CellFlags(u16::MAX),
        width: Width::Wide,
        underline: haetty_core::Underline::Curly,
        underline_color: Some(Rgb { r: 7, g: 8, b: 9 }),
        link: Some("https://old/".into()),
    }
}

impl Compose<'_> {
    #[cfg(test)]
    pub fn build(&self) -> Snapshot {
        let fresh = self.build_in(Vec::new());
        for n in [fresh.cells.len() / 2, fresh.cells.len() + 3] {
            let again = self.build_in(vec![used_cell(); n]);
            assert!(again.cells == fresh.cells && again.cursor == fresh.cursor, "a cell of an older frame shows");
        }
        fresh
    }

    pub fn build_in(&self, old: Vec<Cell>) -> Snapshot {
        let s = self.screen;
        let g = Greys::new(s.default_fg, s.default_bg, self.accents);
        let (cols, rows) = (self.cols as usize, self.rows as usize);
        let top = usize::from(self.tab_bar.is_some());
        let mut cells = emptied(old, cols * rows);
        let mut grid = rows_of(&mut cells, cols, rows);
        let mut program = vec![vec![false; cols]; rows];
        if let Some(bar) = &self.tab_bar {
            for (i, c) in bar.iter().take(cols).enumerate() {
                copy_cell(&mut grid[0][i], c);
            }
        }
        let bottom = usize::from(self.status.is_some());
        let left = self.strip.as_ref().map_or(0, |s| s.cols).min(cols);
        if let (Some(st), Some(last)) = (&self.status, grid.last_mut()) {
            for (dst, c) in last[left..].iter_mut().zip(st) {
                copy_cell(dst, c);
            }
        }
        let pane_cursor = if self.panes.is_empty() { None } else { self.draw_panes(&mut grid, &mut program, g) };
        let rows_to_copy =
            if self.panes.is_empty() { rows.saturating_sub(top + bottom).min(s.rows as usize) } else { 0 };
        for y in 0..rows_to_copy {
            let src = &s.cells[y * s.cols as usize..(y + 1) * s.cols as usize];
            let (cells, flags) = (&mut grid[top + y][left..], &mut program[top + y][left..]);
            for ((dst, c), p) in cells.iter_mut().zip(src).zip(flags.iter_mut()) {
                copy_cell(dst, c);
                *p = true;
            }
        }
        let area = rows.saturating_sub(top + bottom);
        if let Some(p) = &self.panel {
            let pw = p.first().map_or(0, |r| r.len()).min(cols);
            for (y, prow) in p.iter().take(area).enumerate() {
                for (x, c) in prow.iter().take(pw).enumerate() {
                    copy_cell(&mut grid[top + y][cols - pw + x], c);
                    program[top + y][cols - pw + x] = false;
                }
            }
        }
        if let Some(sd) = &self.strip {
            let h = rows.saturating_sub(top).min(sd.rows.len());
            for (y, srow) in sd.rows.iter().take(h).enumerate() {
                for (x, c) in srow.iter().take(left).enumerate() {
                    copy_cell(&mut grid[top + y][x], c);
                    program[top + y][x] = false;
                }
            }
            if let Some(x) = sd.outline.filter(|x| *x < cols) {
                for y in top..rows {
                    grid[y][x] = Cell { text: "┃".into(), ..blank(g.normal, g.bg) };
                    program[y][x] = false;
                }
            }
        }
        let mut cursor = if self.panes.is_empty() {
            s.cursor.map(|c| Cursor { x: c.x + left as u16, y: c.y + top as u16, ..c })
        } else {
            pane_cursor
        };
        if let Some(o) = &self.outline {
            draw_outline(&mut grid, &mut program, o, g);
        }
        if let Some(d) = self.diff {
            let pw = self.panel.as_ref().and_then(|p| p.first()).map_or(0, |r| r.len()).min(cols);
            let x0 = if self.dock > 0 { (cols - pw).saturating_sub(self.dock) } else { left };
            let focused = self.panes.iter().find(|p| p.focused);
            let docked = focused.filter(|p| p.dock > 0);
            let (x0, x1, y0, h) = match (docked, focused.filter(|_| self.dock == 0)) {
                (Some(p), _) => {
                    let b = pane_dock_rect(p);
                    let x = (b.x as usize).min(cols);
                    let y = (b.y as usize).min(rows);
                    (x, (x + b.cols as usize).min(cols), y, (b.rows as usize).min(rows - y))
                }
                (None, Some(p)) => {
                    let b = pane_body(p.rect, p.bar.is_some(), p.status.is_some());
                    let x = (b.x as usize).min(cols);
                    let y = (b.y as usize).min(rows);
                    (x, (x + b.cols as usize).min(cols), y, (b.rows as usize).min(rows - y))
                }
                (None, None) => (x0, cols - pw, top, area),
            };
            let mut area_grid: Vec<Vec<Cell>> = grid[y0..y0 + h].iter().map(|r| r[x0..x1].to_vec()).collect();
            let rect = crate::diffview::Rect { x: 0, y: 0, w: x1 - x0, h };
            d.draw(&mut area_grid, rect, g, d.layout_pref(), d.split_cols());
            for (y, r) in area_grid.into_iter().enumerate() {
                grid[y0 + y][x0..x1].clone_from_slice(&r);
                program[y0 + y][x0..x1].fill(false);
            }
            if docked.is_none() && (self.dock == 0 || !self.panes.is_empty()) {
                cursor = None;
            }
        }
        if let Some((rows_of, at)) = &self.settings {
            for (y, r) in rows_of.iter().take(area).enumerate() {
                let w = r.len().min(cols - left);
                grid[top + y][left..left + w].clone_from_slice(&r[..w]);
                program[top + y][left..left + w].fill(false);
            }
            cursor = at.map(|(x, y)| Cursor {
                x: x + left as u16,
                y: y + top as u16,
                shape: haetty_core::CursorShape::Bar,
                blinking: false,
            });
        }
        if let Some(gr) = self.gear {
            if let (Some(row), Some(prow)) = (grid.get_mut(gr.row), program.get_mut(gr.row)) {
                if let (Some(c), Some(p)) = (row.get_mut(gr.col), prow.get_mut(gr.col)) {
                    let bg = c.bg;
                    let fg = if gr.hover { g.normal } else { g.dim };
                    *c = Cell { text: gr.text.into(), bg, ..blank(fg, g.bg) };
                    *p = false;
                }
            }
        }
        let overlay =
            |grid: &mut [&mut [Cell]], program: &mut Vec<Vec<bool>>, f: &mut dyn FnMut(&mut Vec<Vec<Cell>>)| {
                let mut drawn: Vec<Vec<Cell>> = grid.iter().map(|r| r.to_vec()).collect();
                f(&mut drawn);
                for ((row, new), prow) in grid.iter_mut().zip(drawn).zip(program.iter_mut()) {
                    for ((c, n), p) in row.iter_mut().zip(new).zip(prow.iter_mut()) {
                        if *c != n {
                            *c = n;
                            *p = false;
                        }
                    }
                }
            };
        if let Some((p, keys)) = self.palette {
            overlay(&mut grid, &mut program, &mut |grid| {
                if let Some((x, y)) = p.draw(grid, top, keys, g) {
                    cursor = Some(Cursor { x, y, shape: haetty_core::CursorShape::Bar, blinking: false });
                }
            });
        }
        if let Some((uri, y, note)) = self.link {
            if let (Some(row), Some(prow)) = (grid.get_mut(y), program.get_mut(y)) {
                link_row(row, uri, note, g);
                prow.fill(false);
            }
        }
        if let Some(h) = self.hint {
            overlay(&mut grid, &mut program, &mut |grid| hint(grid, h, g));
        }
        for (row, prow) in grid.iter_mut().zip(&program) {
            for (c, &p) in row.iter_mut().zip(prow) {
                if !p {
                    c.flags.0 |= CellFlags::HAETTY_UI;
                }
            }
        }
        let cursor = cursor.filter(|c| (c.x as usize) < cols && (c.y as usize) < rows.saturating_sub(bottom));
        Snapshot {
            cols: self.cols,
            rows: self.rows,
            cells,
            cursor,
            default_fg: s.default_fg,
            default_bg: s.default_bg,
            cursor_color: s.cursor_color,
            title: s.title.clone(),
            pwd: s.pwd.clone(),
            modes: s.modes,
            scrollbar: s.scrollbar,
            wrapped: Vec::new(),
            seq: s.seq,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even_bar(tabs: &[TabView], active: usize, cols: usize, g: Greys) -> Vec<Cell> {
        let share = (cols / tabs.len().max(1)).clamp(6, 32);
        tab_bar(&Bar { tabs, widths: vec![share; tabs.len()], active }, cols, g)
    }

    const FG: Rgb = Rgb { r: 220, g: 220, b: 220 };
    const BG: Rgb = Rgb { r: 30, g: 30, b: 30 };

    #[test]
    fn tab_names_drop_claude_state_glyphs() {
        assert_eq!(tab_name("✳ Claude Code", "claude"), "Claude Code");
        assert_eq!(tab_name("⠐ Fix the parser", "claude"), "Fix the parser");
        assert_eq!(tab_name("✻ ", "claude"), "claude");
        assert_eq!(tab_name("", "/usr/bin/bash"), "bash");
        assert_eq!(tab_name("", r"C:\Windows\System32\cmd.exe"), "cmd");
        assert_eq!(tab_name("vim main.rs", "vim"), "vim main.rs");
        assert_eq!(tab_name("* not a glyph?", "x"), "not a glyph?");
        assert_eq!(tab_name("한글 제목", "x"), "한글 제목");
    }

    #[test]
    fn fit_and_put_respect_wide_characters() {
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("한글한글", 5), "한글…");
        assert_eq!(fit("ab", 4), "ab");
        let mut row = vec![Cell::default(); 5];
        let end = put(&mut row, 0, "a한글", FG, BG, false);
        assert_eq!(end, 5);
        assert_eq!((row[1].width, row[2].width), (Width::Wide, Width::Spacer));
    }

    #[test]
    fn fit_counts_a_zero_width_character_as_the_cell_put_draws_it_in() {
        let marks = "e\u{301}".repeat(6);
        assert_eq!(width(&marks), 12);
        assert_eq!(width(&marks), crate::tabwidth::cells(&marks));
        let cut = fit(&marks, 8);
        assert_eq!(cut, format!("{}e…", "e\u{301}".repeat(3)));
        let mut row = vec![Cell::default(); 9];
        assert_eq!(put(&mut row, 0, &cut, FG, BG, false), 8);
        assert_eq!(width(&fit_left(&marks, 8)), 8);
    }

    #[test]
    fn a_squeezed_tab_with_combining_marks_ends_in_an_ellipsis_before_its_pad() {
        let g = Greys::from(FG, BG);
        let name = "e\u{301}".repeat(6);
        let tab = TabView {
            name: &name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: Some("pauli".into()),
            program: None,
            program_colour: None,
        };
        let tabs = [tab];
        assert!(crate::tabwidth::needs(&tabs, 0)[0] > 12);
        let row = tab_bar(&Bar { tabs: &tabs, widths: vec![12], active: 0 }, 20, g);
        assert_eq!(row[10].text, "…", "{:?}", row.iter().map(|c| c.text.as_str()).collect::<Vec<_>>());
        assert_eq!(row[11].text, "", "the trailing pad stays blank");
        assert!(row[12..].iter().all(|c| c.text.is_empty()), "nothing past the tab");
    }

    #[test]
    fn observable_tab_has_one_dim_mark() {
        let g = Greys::new(
            Rgb { r: 200, g: 200, b: 200 },
            Rgb { r: 20, g: 20, b: 20 },
            &haetty_core::theme::Theme::base().palette,
        );
        let tabs = [
            TabView {
                name: "one",
                exited: false,
                attention: Attention::None,
                observed: true,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "two",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        let row = tab_bar(&Bar::auto(&tabs, 0, 40), 40, g);
        let text: String = row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
        assert!(text.starts_with(" 1 ◦ one"), "{text:?}");
        assert_eq!(text.matches('◦').count(), 1, "only the observable tab: {text:?}");
        let mark = row.iter().find(|c| c.text == "◦").unwrap();
        assert_eq!(mark.fg, Some(g.dim), "dim, not an accent colour, even on the active tab");
    }

    #[test]
    fn a_tab_reached_through_the_tailnet_has_a_dim_ts_after_its_host() {
        let g = Greys::from(FG, BG);
        let tab = |ts, view| TabView {
            name: "kim@pauli: ~/src",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: Some(crate::tsway::host_mark("pauli", ts, view)),
            program: None,
            program_colour: None,
        };
        let text = |row: &[Cell]| -> String {
            row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
        };
        let plain = tab_bar(&Bar::auto(&[tab(false, false)], 0, 50), 50, g);
        let marked = tab_bar(&Bar::auto(&[tab(true, false)], 0, 50), 50, g);
        assert!(text(&plain).contains("kim@pauli: ~/src pauli") && !text(&plain).contains(" ts"), "{:?}", text(&plain));
        assert!(text(&marked).contains("kim@pauli: ~/src pauli ts"), "{:?}", text(&marked));
        let at = text(&marked).find("pauli ts").unwrap() + "pauli ".len();
        let ts: Vec<&Cell> = marked.iter().skip(at).take(2).collect();
        assert_eq!(ts.iter().map(|c| c.text.as_str()).collect::<String>(), "ts");
        assert!(ts.iter().all(|c| c.fg == Some(g.dim)), "dim, not an accent colour");
    }

    #[test]
    fn a_program_tab_has_its_dim_short_name_before_the_name_and_none_without() {
        let g = Greys::from(FG, BG);
        let tab = |program, attention| TabView {
            name: "build",
            exited: false,
            attention,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program,
            program_colour: None,
        };
        let text = |row: &[Cell]| -> String {
            row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
        };
        let plain = even_bar(&[tab(None, Attention::None)], 0, 30, g);
        assert!(text(&plain).starts_with(" 1 build"), "{:?}", text(&plain));
        let row = even_bar(&[tab(Some("cx"), Attention::None), tab(Some("oc"), Attention::Ask)], 1, 40, g);
        let t = text(&row);
        assert!(t.starts_with(" 1 cx build"), "{t:?}");
        assert!(t.contains("2 ? oc build") || t.contains("oc build"), "{t:?}");
        let at = t.find("cx").unwrap();
        assert!(row.iter().skip(at).take(2).all(|c| c.fg == Some(g.dim)), "dim, not an accent colour");
        let short = TabView { name: "api", ..tab(Some("agy"), Attention::None) };
        let same = TabView { name: "agy", ..tab(Some("agy"), Attention::None) };
        let tabs = [short, same];
        let own = tab_bar(&Bar::auto(&tabs, 0, 40), 40, g);
        assert_eq!(
            text(&own).trim_end(),
            " 1 agy api    2 agy",
            "whole at its own width, room for a mark, the name only once"
        );
        let narrow = even_bar(&[tab(Some("agy"), Attention::None)], 0, 8, g);
        assert!(!text(&narrow).contains("agy"), "no room for the label: {:?}", text(&narrow));
    }

    #[test]
    fn a_title_that_is_only_an_executable_path_falls_back_to_the_program_name() {
        let ps = r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe";
        assert_eq!(tab_name(ps, "powershell.exe"), "powershell");
        assert_eq!(tab_name(&format!("{ps} - agy"), "powershell.exe"), "powershell");
        assert_eq!(tab_name(&format!("⠋ {ps}"), r"C:\Windows\System32\cmd.exe"), "cmd");
        assert_eq!(tab_name(r"c:\tools\AGY.EXE - x", "cmd.exe"), "cmd");
        assert_eq!(tab_name("", "/usr/bin/zsh"), "zsh");
        assert_eq!(tab_name("/usr/bin/agy.exe", "agy"), "agy");
        assert_eq!(tab_name("build agy.exe", "cmd.exe"), "build agy.exe");
        assert_eq!(tab_name("agy.exe - x", "cmd.exe"), "agy.exe - x", "only an absolute path is taken for a path");
        assert_eq!(tab_name("fix the bug", "powershell.exe"), "fix the bug");
        assert_eq!(tab_name("~/src/app", "zsh"), "~/src/app");
        assert_eq!(tab_name("日本語.exe - ü", "cmd.exe"), "日本語.exe - ü");
    }

    #[test]
    fn path_titles_are_empty_executable_paths_shell_paths_or_the_program_s_own_path() {
        let ps = r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe";
        for t in [
            "",
            "  ",
            ps,
            "C:\\x\\agy.exe - agy",
            "/bin/zsh",
            "/usr/bin/fish",
            r"C:\Windows\system32\CMD.EXE",
            "● /bin/bash",
        ] {
            assert!(path_title(t, "powershell.exe"), "{t:?}");
        }
        assert!(path_title("/home/u/.local/bin/agy", "/home/u/.local/bin/agy"), "the program's own path");
        for t in ["agy", "zsh", "fix the bug", "~/src/app", "/home/u/src/app", "/home/u/.local/bin/agy"] {
            assert!(!path_title(t, "powershell.exe"), "{t:?}");
        }
    }

    fn coloured(colour: Option<Rgb>, name: &'static str, attention: Attention) -> TabView<'static> {
        TabView {
            name,
            exited: false,
            attention,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: colour,
        }
    }

    const ORANGE: Rgb = Rgb { r: 0xd9, g: 0x77, b: 0x57 };
    const BLUE: Rgb = Rgb { r: 0x4e, g: 0x8f, b: 0xf8 };

    fn plain_text(row: &[Cell]) -> String {
        row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
    }

    #[test]
    fn the_colour_dot_comes_first_in_the_tab_then_a_space_and_never_the_wait_glyph() {
        let g = Greys::from(FG, BG).with_colour_mark(ProgramColour::Dot);
        let tabs = [
            coloured(Some(ORANGE), "claude", Attention::None),
            coloured(Some(BLUE), "agy", Attention::Wait),
            coloured(None, "zsh", Attention::None),
        ];
        let row = even_bar(&tabs, 0, 60, g);
        let t = plain_text(&row);
        assert!(t.starts_with("• 1 claude"), "{t:?}");
        assert_eq!((row[0].fg, row[0].bg), (Some(ORANGE), Some(g.bg)));
        assert!(!row[0].flags.has(CellFlags::BOLD));
        assert_eq!(row[1].text, "");
        assert_eq!(row[20].text, "•", "the second tab starts at 20");
        assert_eq!(row[20].fg, Some(BLUE));
        assert_eq!(t.chars().nth(22), Some('2'));
        let wait: Vec<usize> = (0..row.len()).filter(|i| row[*i].text == "●").collect();
        assert_eq!(wait.len(), 1, "one wait mark: {t:?}");
        assert_eq!(row[wait[0]].fg, Some(g.wait), "the state mark keeps its place and colour");
        assert!(wait[0] > 22, "after the number, not before: {t:?}");
        assert!(t.contains("● agy"), "{t:?}");
        let shell = &row[40..];
        assert!(plain_text(shell).starts_with(" 3 zsh"), "a tab without a colour keeps its layout: {t:?}");
        assert!(row.iter().all(|c| !c.flags.has(CellFlags::PROGRAM_BAR)));
    }

    #[test]
    fn the_colour_line_marks_the_left_edge_of_a_tab_without_taking_width() {
        let g = Greys::from(FG, BG).with_colour_mark(ProgramColour::Line);
        let tabs = [
            coloured(Some(ORANGE), "claude", Attention::None),
            coloured(Some(BLUE), "agy", Attention::Ask),
            coloured(None, "zsh", Attention::None),
        ];
        let row = even_bar(&tabs, 0, 60, g);
        let plain = even_bar(
            &[
                coloured(None, "claude", Attention::None),
                coloured(None, "agy", Attention::Ask),
                coloured(None, "zsh", Attention::None),
            ],
            0,
            60,
            g,
        );
        assert_eq!(plain_text(&row), plain_text(&plain), "no glyph and no width");
        let bars: Vec<usize> = (0..row.len()).filter(|i| row[*i].flags.has(CellFlags::PROGRAM_BAR)).collect();
        assert_eq!(bars, vec![0, 20]);
        assert_eq!(row[0].underline_color, Some(ORANGE));
        assert_eq!(row[20].underline_color, Some(BLUE));
        assert!(row[0].flags.has(CellFlags::TAB_ACTIVE), "the active tab keeps its rule");
        assert!(!row[20].flags.has(CellFlags::TAB_ACTIVE));
        assert!(row.iter().any(|c| c.text == "?" && c.fg == Some(g.ask)), "the ask mark is as before");
        for (a, b) in row.iter().zip(&plain) {
            assert_eq!((a.fg, a.bg, &a.text), (b.fg, b.bg, &b.text));
        }
    }

    #[test]
    fn with_the_setting_off_or_without_a_colour_the_bar_is_what_it_was() {
        let off = Greys::from(FG, BG);
        let with = [coloured(Some(ORANGE), "claude", Attention::Wait), coloured(Some(BLUE), "agy", Attention::None)];
        let without = [coloured(None, "claude", Attention::Wait), coloured(None, "agy", Attention::None)];
        assert_eq!(even_bar(&with, 1, 50, off), even_bar(&without, 1, 50, off));
        for style in [ProgramColour::Dot, ProgramColour::Line] {
            assert_eq!(even_bar(&without, 1, 50, off.with_colour_mark(style)), even_bar(&without, 1, 50, off));
        }
    }

    #[test]
    fn a_narrow_tab_keeps_the_colour_mark_before_anything_else_is_cut() {
        let tabs: Vec<TabView> = (0..9).map(|_| coloured(Some(ORANGE), "claude-code", Attention::Wait)).collect();
        for style in [ProgramColour::Dot, ProgramColour::Line] {
            let g = Greys::from(FG, BG).with_colour_mark(style);
            let row = even_bar(&tabs, 8, 54, g);
            for k in 0..9 {
                let c = &row[k * 6];
                match style {
                    ProgramColour::Dot => assert_eq!((c.text.as_str(), c.fg), ("•", Some(ORANGE)), "tab {k}"),
                    _ => assert_eq!(
                        (c.flags.has(CellFlags::PROGRAM_BAR), c.underline_color),
                        (true, Some(ORANGE)),
                        "tab {k}"
                    ),
                }
            }
            let t = plain_text(&row[..6]);
            if style == ProgramColour::Dot {
                assert!(t.starts_with("• 1 "), "number stays after the dot: {t:?}");
            }
            let last = even_bar(&tabs[..1], 0, 3, g);
            match style {
                ProgramColour::Dot => assert_eq!(last[0].text, "•"),
                _ => assert!(last[0].flags.has(CellFlags::PROGRAM_BAR)),
            }
        }
    }

    #[test]
    fn a_view_only_tab_has_a_dim_view_after_ts() {
        let g = Greys::from(FG, BG);
        let tab = TabView {
            name: "~/src",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: Some(crate::tsway::host_mark("pauli", true, true)),
            program: None,
            program_colour: None,
        };
        let bar = tab_bar(&Bar::auto(&[tab], 0, 60), 60, g);
        let text: String = bar.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect();
        assert!(text.contains("~/src pauli ts view"), "{text:?}");
        let at = text.find("ts view").unwrap();
        let word: Vec<&Cell> = bar.iter().skip(at).take(7).collect();
        assert_eq!(word.iter().map(|c| c.text.as_str()).collect::<String>(), "ts view");
        assert!(word.iter().all(|c| c.fg == Some(g.dim)), "dim, not an accent colour");
    }

    #[test]
    fn a_host_that_does_not_fit_with_three_cells_gives_its_room_to_the_name() {
        let g = Greys::from(FG, BG);
        let tab = |host: &str| TabView {
            name: "kim@pauli: ~/src",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: Some(host.into()),
            program: None,
            program_colour: None,
        };
        let text = |row: &[Cell]| -> String {
            row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
        };
        let drawn = |t: TabView, w: usize| text(&tab_bar(&Bar { tabs: &[t], widths: vec![w], active: 1 }, w, g));
        assert_eq!(drawn(tab("pauli"), 10), " 1 kim@p… ", "no bare ellipsis for the host");
        assert_eq!(drawn(tab("pauli-gpu-box"), 13), " 1 kim… pau… ", "three cells of the host and the ellipsis");
        assert_eq!(drawn(tab("pauli-gpu-box"), 12), " 1 kim@pau… ", "one cell less: the host is left out");
        assert_eq!(drawn(tab("pauli"), 26), " 1 kim@pauli: ~/src pauli ", "whole when it fits");
    }

    #[test]
    fn a_tab_at_its_natural_width_draws_everything_whole_whichever_tab_is_active() {
        let g = Greys::from(FG, BG);
        let tv = |name| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        };
        let mut tabs = vec![tv("zsh"), tv("Claude Code"), tv("회귀 시험"), tv("vim notes.md"), tv("kim@pauli: ~/src")];
        tabs[1].attention = Attention::Wait;
        tabs[2].attention = Attention::Ask;
        tabs[2].clear = true;
        tabs[3].observed = true;
        tabs[3].mail = true;
        tabs[4].host = Some("pauli".into());
        tabs[4].console_host = true;
        let text = |row: &[Cell]| -> String {
            row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
        };
        for active in 0..tabs.len() {
            let widths = crate::tabwidth::needs(&tabs, active);
            let cols: usize = widths.iter().sum();
            let row = tab_bar(&Bar { tabs: &tabs, widths: widths.clone(), active }, cols, g);
            let t = text(&row);
            assert!(!t.contains('…'), "active {active}: {t:?}");
            let mut x = 0;
            for w in &widths {
                assert_eq!(row[x].text, "", "active {active}: a leading pad at {x}: {t:?}");
                assert_eq!(row[x + w - 1].text, "", "active {active}: a trailing pad: {t:?}");
                x += w;
            }
            assert_eq!(t.matches(['●', '?']).count(), usize::from(active != 1) + usize::from(active != 2), "{t:?}");
        }
    }

    #[test]
    fn a_tab_in_windows_own_console_host_has_one_dim_mark_and_other_tabs_none() {
        let g = Greys::from(FG, BG);
        let tab = |name, console_host| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host,
            host: None,
            program: None,
            program_colour: None,
        };
        let plain = tab_bar(&Bar::auto(&[tab("one", false), tab("two", false)], 0, 40), 40, g);
        let marked = tab_bar(&Bar::auto(&[tab("one", false), tab("two", true)], 0, 40), 40, g);
        let text = |row: &[Cell]| -> String {
            row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
        };
        assert!(!text(&plain).contains('†'), "no mark without the fact: {:?}", text(&plain));
        assert_eq!(text(&marked).matches('†').count(), 1, "{:?}", text(&marked));
        assert!(text(&marked).contains(" 2 † two"), "after the tab's number: {:?}", text(&marked));
        let mark = marked.iter().find(|c| c.text == "†").unwrap();
        assert_eq!(mark.fg, Some(g.dim), "dim, not an accent colour");
        assert_eq!(plain[..7], marked[..7], "the other tab keeps its cells");
        assert_eq!(plain.len(), marked.len());
    }

    #[test]
    fn tab_bar_marks_active_tab_without_accent_colours() {
        let g = Greys::from(FG, BG);
        let tabs = [
            TabView {
                name: "one",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "two",
                exited: true,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        let row = tab_bar(&Bar::auto(&tabs, 0, 40), 40, g);
        let text: String = row.iter().map(|c| if c.text.is_empty() { " ".into() } else { c.text.clone() }).collect();
        assert!(text.starts_with(" 1 one") && text.contains("2 two"), "{text}");
        assert_eq!(row[1].bg, Some(BG));
        assert!(row[1].flags.has(CellFlags::BOLD));
        for c in &row {
            for col in [c.fg.unwrap(), c.bg.unwrap()] {
                assert!(col.r == col.g && col.g == col.b, "{col:?} is not grey");
            }
        }
    }

    #[test]
    fn the_note_line_takes_a_note_then_a_group_and_an_incident_mark() {
        let mut p = Palette::note("no candidate: the note alone".into(), vec!["names".into(), "stable".into()]);
        assert_eq!(p.current(), None);
        p.query = "  ".into();
        assert!(p.note_step());
        assert!(matches!(p.mode, PaletteMode::Note { step: 0, .. }), "an empty note asks again");
        p.query = "the loop bound again".into();
        assert!(p.note_step() && !p.task_step());
        assert_eq!(p.current(), Some(Pick::Note("the loop bound again".into(), "names".into(), false)));
        p.query = "na".into();
        assert_eq!(p.group_items(), ["names", "na"]);
        p.move_by(1);
        assert!(p.toggle_incident());
        assert_eq!(p.current(), Some(Pick::Note("the loop bound again".into(), "na".into(), true)));
        p.query = "stable".into();
        p.selected = 0;
        assert_eq!(p.group_items(), ["stable"]);
        let mut e = Palette::note(String::new(), vec![]);
        e.query = "x".into();
        e.note_step();
        assert_eq!(e.current(), Some(Pick::Note("x".into(), String::new(), false)));
        let mut m = Palette::move_lesson("L2".into(), vec!["names".into()]);
        assert!(!m.toggle_incident());
        m.query = "gate".into();
        assert_eq!(m.current(), Some(Pick::Group("L2".into(), "gate".into())));
    }

    #[test]
    fn palette_filters_and_wraps() {
        let mut p = Palette::default();
        assert_eq!(p.matches().len(), Action::all().len());
        p.query = "tab go 3".into();
        assert_eq!(p.matches(), vec![Action::GotoTab(3)]);
        p.query = "message".into();
        assert_eq!(p.current(), Some(Pick::Action(Action::MessageWorker)));
        p.query = "TAB".into();
        let n = p.matches().len();
        p.move_by(-1);
        assert_eq!(p.selected, n - 1);
        p.query = "zzz".into();
        assert_eq!(p.current(), None);
        p.query = "rename".into();
        p.selected = 0;
        assert_eq!(p.current(), Some(Pick::Action(Action::RenameTab)));
        let mut r = Palette::rename("repo:main".into(), Some("mine".into()));
        assert_eq!(r.current(), Some(Pick::Rename("mine".into())));
        r.move_by(1);
        assert_eq!(r.selected, 0);
        let mut c =
            Palette::closed(vec![("a".into(), "~/x · claude · resume".into()), ("b".into(), "~/y · bash".into())]);
        assert_eq!(c.current(), Some(Pick::Closed(0)));
        c.query = "bash".into();
        assert_eq!(c.current(), Some(Pick::Closed(1)));
        let g = Greys::from(FG, BG);
        let mut grid = vec![vec![Cell::default(); 70]; 6];
        c.query.clear();
        c.draw(&mut grid, 0, &Keymap::default(), g);
        let line = |r: &Vec<Cell>| r.iter().map(|c| c.text.clone()).collect::<String>();
        assert!(line(&grid[0]).contains("Reopen:"), "{}", line(&grid[0]));
        assert!(line(&grid[2]).contains("~/y · bash"), "{}", line(&grid[2]));
        let mut c = Palette::closed(vec![("my tab".into(), format!("/{} · claude · resume", "deep/".repeat(30)))]);
        c.query.clear();
        let mut grid = vec![vec![Cell::default(); 70]; 4];
        c.draw(&mut grid, 0, &Keymap::default(), g);
        let l = line(&grid[1]);
        assert!(l.contains("my tab") && l.contains("…") && l.contains("claude · resume"), "{l}");
        assert_eq!(fit_left("abcdef", 4), "…def");
    }

    #[test]
    fn the_dispatch_entry_lists_the_marked_hosts_and_an_empty_list_says_so() {
        let a = Palette { query: "dispatch".into(), ..Palette::default() };
        assert_eq!(a.current(), Some(Pick::Action(Action::DispatchAgain)));
        assert_eq!(Action::DispatchAgain.label(), "Dispatch to HOST again");
        assert_eq!(Action::parse("dispatch_again"), Some(Action::DispatchAgain));
        let mut d = Palette::dispatch(vec![
            ("pauli".into(), "not now (a worker did not start: t7)".into()),
            ("dirac".into(), "not now (a worker did not start: t2)".into()),
        ]);
        assert_eq!(d.current(), Some(Pick::Dispatch(0)));
        d.move_by(1);
        assert_eq!(d.current(), Some(Pick::Dispatch(1)));
        d.query = "pauli".into();
        d.selected = 0;
        assert_eq!(d.current(), Some(Pick::Dispatch(0)));
        let g = Greys::from(FG, BG);
        let line = |r: &Vec<Cell>| r.iter().map(|c| c.text.clone()).collect::<String>();
        d.query.clear();
        let mut grid = vec![vec![Cell::default(); 80]; 5];
        d.draw(&mut grid, 0, &Keymap::default(), g);
        assert!(line(&grid[0]).contains("Dispatch again to:"), "{}", line(&grid[0]));
        assert!(
            line(&grid[1]).contains("pauli") && line(&grid[1]).contains("a worker did not start: t7"),
            "{}",
            line(&grid[1])
        );
        let none = Palette::dispatch(vec![]);
        assert_eq!(none.current(), None);
        let mut grid = vec![vec![Cell::default(); 80]; 4];
        none.draw(&mut grid, 0, &Keymap::default(), g);
        assert!(line(&grid[1]).contains("No host has a \"not now\" mark."), "{}", line(&grid[1]));
    }

    #[test]
    fn closing_the_diff_leaves_the_screen_as_it_was() {
        let mut s = Snapshot { cols: 6, rows: 4, default_fg: FG, default_bg: BG, ..Default::default() };
        s.cells =
            (0..24).map(|i| Cell { text: char::from(b'a' + i as u8).to_string(), ..Default::default() }).collect();
        s.cursor = Some(Cursor { x: 2, y: 1, shape: haetty_core::CursorShape::Block, blinking: false });
        let acc = haetty_core::theme::Theme::base().palette;
        let compose = |diff: Option<&crate::diffview::DiffView>| {
            Compose {
                dock: 0,
                screen: &s,
                accents: &acc,
                cols: 6,
                rows: 4,
                tab_bar: None,
                status: None,
                panel: None,
                diff,
                palette: None,
                hint: None,
                link: None,
                settings: None,
                gear: None,
                panes: vec![],
                seps: vec![],
                outline: None,
                strip: None,
            }
            .build()
        };
        let before = compose(None);
        let view = crate::diffview::DiffView::note_only(crate::diffview::Mode::Edit, "h".into(), "n".into());
        let open = compose(Some(&view));
        assert!(open.cursor.is_none());
        assert!(open.cells != before.cells);
        let after = compose(None);
        assert_eq!((after.cols, after.rows), (before.cols, before.rows));
        assert_eq!(after.cells, before.cells);
        assert_eq!(after.cursor, before.cursor);
        assert_eq!((s.cols, s.rows), (6, 4));
    }

    fn shown(session: (u16, u16), window: (u16, u16), cursor: (u16, u16)) -> Snapshot {
        let mut s = Snapshot { cols: session.0, rows: session.1, default_fg: FG, default_bg: BG, ..Default::default() };
        s.cells = (0..usize::from(session.0) * usize::from(session.1))
            .map(|i| Cell { text: char::from(b'a' + (i % 26) as u8).to_string(), ..Default::default() })
            .collect();
        s.cursor = Some(Cursor { x: cursor.0, y: cursor.1, shape: haetty_core::CursorShape::Block, blinking: false });
        Compose {
            dock: 0,
            screen: &s,
            accents: &haetty_core::theme::Theme::base().palette,
            cols: window.0,
            rows: window.1,
            tab_bar: None,
            strip: None,
            status: None,
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes: vec![],
            seps: vec![],
            outline: None,
        }
        .build()
    }

    #[test]
    fn a_session_larger_than_the_window_is_clipped_at_the_right_and_bottom() {
        let out = shown((12, 6), (8, 4), (3, 2));
        assert_eq!((out.cols, out.rows, out.cells.len()), (8, 4, 32));
        for y in 0..4usize {
            for x in 0..8usize {
                let want = char::from(b'a' + ((y * 12 + x) % 26) as u8).to_string();
                assert_eq!(out.cells[y * 8 + x].text, want, "{x},{y}");
                assert!(out.cells[y * 8 + x].flags.0 & CellFlags::HAETTY_UI == 0, "program cell {x},{y}");
            }
        }
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((3, 2)), "a cursor inside the window stays");
    }

    #[test]
    fn a_cursor_outside_the_clipped_window_is_not_drawn() {
        assert!(shown((12, 6), (8, 4), (9, 1)).cursor.is_none(), "right of the window");
        assert!(shown((12, 6), (8, 4), (2, 5)).cursor.is_none(), "below the window");
        assert!(shown((12, 6), (8, 4), (8, 3)).cursor.is_none(), "the first column outside");
        assert!(shown((12, 6), (8, 4), (7, 3)).cursor.is_some(), "the last cell inside");
    }

    #[test]
    fn a_session_smaller_than_the_window_is_padded_with_blank_cells_at_the_right_and_bottom() {
        let out = shown((6, 3), (10, 6), (5, 2));
        assert_eq!((out.cols, out.rows, out.cells.len()), (10, 6, 60));
        for y in 0..6usize {
            for x in 0..10usize {
                let cell = &out.cells[y * 10 + x];
                if x < 6 && y < 3 {
                    assert_eq!(cell.text, char::from(b'a' + ((y * 6 + x) % 26) as u8).to_string(), "{x},{y}");
                } else {
                    assert!(cell.text.is_empty(), "padding {x},{y} is blank");
                    assert!(cell.flags.0 & CellFlags::HAETTY_UI != 0, "padding {x},{y} is not the program's");
                }
            }
        }
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((5, 2)));
    }

    #[test]
    fn a_session_of_the_windows_size_is_shown_as_it_is() {
        let out = shown((8, 4), (8, 4), (0, 0));
        assert_eq!((out.cols, out.rows), (8, 4));
        assert!(out.cells.iter().all(|c| c.flags.0 & CellFlags::HAETTY_UI == 0));
    }

    #[test]
    fn a_strip_takes_the_left_columns_and_every_overlay_starts_after_it() {
        let mut s = Snapshot { cols: 6, rows: 3, default_fg: FG, default_bg: BG, ..Default::default() };
        s.cells =
            (0..18).map(|i| Cell { text: char::from(b'a' + i as u8).to_string(), ..Default::default() }).collect();
        s.cursor = Some(Cursor { x: 2, y: 1, shape: haetty_core::CursorShape::Block, blinking: false });
        let acc = haetty_core::theme::Theme::base().palette;
        let g = Greys::from(FG, BG);
        let strip = |outline| StripDraw {
            cols: 3,
            rows: vec![vec![Cell { text: "s".into(), ..Default::default() }; 3]; 2],
            outline,
        };
        let line = |row: usize, f: &Snapshot| -> String {
            f.cells[row * f.cols as usize..(row + 1) * f.cols as usize]
                .iter()
                .map(|c| if c.text.is_empty() { " " } else { c.text.as_str() })
                .collect()
        };
        let base = |strip, status, settings| Compose {
            dock: 0,
            screen: &s,
            accents: &acc,
            cols: 9,
            rows: 4,
            tab_bar: None,
            status,
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings,
            gear: None,
            panes: vec![],
            seps: vec![],
            outline: None,
            strip,
        };
        let plain = base(None, None, None).build();
        assert_eq!(line(0, &plain), "abcdef   ");
        let with = base(Some(strip(None)), None, None).build();
        assert_eq!(line(0, &with), "sssabcdef");
        assert_eq!(line(1, &with), "sssghijkl");
        assert_eq!(line(2, &with), "   mnopqr", "the strip has the rows it was given and no more");
        assert_eq!(line(3, &with), "         ");
        assert_eq!(with.cursor.map(|c| (c.x, c.y)), Some((5, 1)), "the cursor moves with the screen");
        let status = vec![Cell { text: "t".into(), ..Default::default() }; 6];
        let st = base(Some(strip(None)), Some(status), None).build();
        assert_eq!(line(3, &st), "   tttttt", "the status row is under the chat column only");
        let rows = vec![vec![Cell { text: "o".into(), ..Default::default() }; 6]; 2];
        let over = base(Some(strip(None)), None, Some((rows, Some((1, 0))))).build();
        assert_eq!(line(0, &over), "sssoooooo");
        assert_eq!(line(1, &over), "sssoooooo");
        assert_eq!(line(2, &over), "   mnopqr");
        assert_eq!(over.cursor.map(|c| (c.x, c.y)), Some((4, 0)));
        let drag = base(Some(strip(Some(5))), None, None).build();
        for y in 0..4 {
            assert_eq!(drag.cells[y * 9 + 5].text, "┃", "row {y}");
            assert_eq!(drag.cells[y * 9 + 5].fg, Some(g.normal));
        }
        assert_eq!(drag.cells[2].text, "s");
        assert!(drag.cells[5].flags.has(CellFlags::HAETTY_UI) && drag.cells[0].flags.has(CellFlags::HAETTY_UI));
        assert!(!with.cells[3].flags.has(CellFlags::HAETTY_UI), "the program's cells stay the program's");
    }

    #[test]
    fn compose_puts_screen_below_the_tab_bar_and_moves_the_cursor() {
        let mut s = Snapshot { cols: 4, rows: 2, default_fg: FG, default_bg: BG, ..Default::default() };
        s.cells = vec![Cell { text: "x".into(), ..Default::default() }; 8];
        s.cursor = Some(Cursor { x: 1, y: 1, shape: haetty_core::CursorShape::Block, blinking: false });
        let g = Greys::from(FG, BG);
        let tv = |name| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        };
        let bar = tab_bar(&Bar::auto(&[tv("a"), tv("b")], 1, 4), 4, g);
        let out = Compose {
            dock: 0,
            screen: &s,
            accents: &haetty_core::theme::Theme::base().palette,
            cols: 4,
            rows: 3,
            tab_bar: Some(bar),
            status: None,
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes: vec![],
            seps: vec![],
            outline: None,
            strip: None,
        }
        .build();
        assert_eq!(out.rows, 3);
        assert_eq!(out.cells[4].text, "x");
        assert_eq!(out.cursor.unwrap().y, 2);
        let plain = Compose {
            dock: 0,
            screen: &s,
            accents: &haetty_core::theme::Theme::base().palette,
            cols: 4,
            rows: 2,
            tab_bar: None,
            status: None,
            panel: None,
            diff: None,
            palette: None,
            hint: Some("hi"),
            link: None,
            settings: None,
            gear: None,
            panes: vec![],
            seps: vec![],
            outline: None,
            strip: None,
        }
        .build();
        assert_eq!(plain.cursor.unwrap().y, 1);
        assert_eq!(plain.cells[5].text, "h");
        let st = vec![Cell { text: "S".into(), ..Default::default() }; 4];
        let with = Compose {
            dock: 0,
            screen: &s,
            accents: &haetty_core::theme::Theme::base().palette,
            cols: 4,
            rows: 3,
            tab_bar: None,
            status: Some(st),
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes: vec![],
            seps: vec![],
            outline: None,
            strip: None,
        }
        .build();
        assert_eq!((with.cells[0].text.as_str(), with.cells[8].text.as_str()), ("x", "S"));
        let ui = |c: &Cell| c.flags.has(CellFlags::HAETTY_UI);
        assert!(!ui(&with.cells[0]) && ui(&with.cells[8]), "screen vs status row");
        assert!(out.cells[..4].iter().all(ui) && !out.cells[4..].iter().any(ui), "tab bar vs screen");
        assert!(plain.cells[5..].iter().filter(|c| ui(c)).count() >= 2 && !ui(&plain.cells[0]), "hint");
    }

    fn filled(cols: u16, rows: u16, ch: &str, cursor: Option<(u16, u16)>) -> Snapshot {
        Snapshot {
            cols,
            rows,
            cells: vec![Cell { text: ch.into(), ..Default::default() }; cols as usize * rows as usize],
            cursor: cursor.map(|(x, y)| Cursor { x, y, shape: haetty_core::CursorShape::Block, blinking: false }),
            default_fg: FG,
            default_bg: BG,
            ..Default::default()
        }
    }

    fn pane_bar(label: &str, cols: u16, focused: bool) -> Vec<Cell> {
        let g = Greys::from(FG, BG);
        let tv = |name| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        };
        let tabs = [tv(label), tv("z")];
        if focused {
            tab_bar(&Bar::auto(&tabs, 0, cols as usize), cols as usize, g)
        } else {
            tab_bar_dim(&Bar::auto(&tabs, 0, cols as usize), cols as usize, g)
        }
    }

    fn area<'a>(
        rect: crate::panes::Rect,
        screen: Option<&'a Snapshot>,
        bar: Option<Vec<Cell>>,
        focused: bool,
    ) -> PaneArea<'a> {
        PaneArea { rect, bar, more: None, screen, status: None, focused, dock: 0 }
    }

    fn panes_frame<'a>(
        main: &'a Snapshot,
        accents: &'a [Rgb; 16],
        cols: u16,
        rows: u16,
        panes: Vec<PaneArea<'a>>,
        sep: Option<crate::panes::Sep>,
    ) -> Compose<'a> {
        Compose {
            dock: 0,
            screen: main,
            accents,
            cols,
            rows,
            tab_bar: None,
            status: None,
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes,
            seps: sep.into_iter().collect(),
            outline: None,
            strip: None,
        }
    }

    fn panes_compose<'a>(
        main: &'a Snapshot,
        cols: u16,
        rows: u16,
        panes: Vec<PaneArea<'a>>,
        sep: Option<crate::panes::Sep>,
    ) -> Snapshot {
        panes_frame(main, &haetty_core::theme::Theme::base().palette, cols, rows, panes, sep).build()
    }

    fn at(s: &Snapshot, x: u16, y: u16) -> &Cell {
        &s.cells[y as usize * s.cols as usize + x as usize]
    }

    #[test]
    fn side_by_side_panes_sit_at_their_origins_with_a_separator_and_one_hollow_cursor() {
        use crate::panes::{Rect, Sep};
        let (l, r) = (filled(10, 5, "L", Some((2, 1))), filled(10, 5, "R", Some((3, 2))));
        let panes = vec![
            area(Rect { x: 0, y: 0, cols: 10, rows: 6 }, Some(&l), Some(pane_bar("a", 10, true)), true),
            area(Rect { x: 11, y: 0, cols: 10, rows: 6 }, Some(&r), Some(pane_bar("b", 10, false)), false),
        ];
        let out = panes_compose(&l, 21, 6, panes, Some(Sep::Col { x: 10, y: 0, rows: 6 }));
        assert_eq!((at(&out, 0, 1).text.as_str(), at(&out, 9, 5).text.as_str()), ("L", "L"));
        assert_eq!((at(&out, 11, 1).text.as_str(), at(&out, 20, 5).text.as_str()), ("R", "R"));
        for y in 0..6 {
            let c = at(&out, 10, y);
            assert_eq!((c.text.as_str(), c.fg), ("│", Some(Greys::from(FG, BG).normal)), "it borders the focused pane");
            assert!(c.flags.has(CellFlags::HAETTY_UI));
        }
        assert!(!at(&out, 0, 1).flags.has(CellFlags::HAETTY_UI) && !at(&out, 11, 1).flags.has(CellFlags::HAETTY_UI));
        let c = out.cursor.expect("focused cursor");
        assert_eq!((c.x, c.y), (2, 2));
        let hollow: Vec<(u16, u16)> = (0..6)
            .flat_map(|y| (0..21).map(move |x| (x, y)))
            .filter(|&(x, y)| at(&out, x, y).flags.has(CellFlags::HOLLOW_CURSOR))
            .collect();
        assert_eq!(hollow, vec![(14, 3)]);
        assert!(text(&out.cells[..10]).starts_with(" 1 a"));
        assert!(text(&out.cells[11..21]).starts_with(" 1 b"));
    }

    #[test]
    fn a_focused_right_pane_translates_its_cursor_and_hollows_the_left_one() {
        use crate::panes::{Rect, Sep};
        let (l, r) = (filled(10, 5, "L", Some((0, 0))), filled(10, 5, "R", Some((3, 2))));
        let panes = vec![
            area(Rect { x: 0, y: 0, cols: 10, rows: 6 }, Some(&l), Some(pane_bar("a", 10, false)), false),
            area(Rect { x: 11, y: 0, cols: 10, rows: 6 }, Some(&r), Some(pane_bar("b", 10, true)), true),
        ];
        let out = panes_compose(&r, 21, 6, panes, Some(Sep::Col { x: 10, y: 0, rows: 6 }));
        let c = out.cursor.expect("focused cursor");
        assert_eq!((c.x, c.y), (14, 3));
        assert!(at(&out, 0, 1).flags.has(CellFlags::HOLLOW_CURSOR));
        assert_eq!(
            (at(&out, 14, 3).flags.0 & CellFlags::HOLLOW_CURSOR, at(&out, 0, 0).flags.0 & CellFlags::HOLLOW_CURSOR),
            (0, 0)
        );
    }

    #[test]
    fn stacked_panes_sit_at_their_origins_with_a_row_separator() {
        use crate::panes::{Rect, Sep};
        let (t, b) = (filled(8, 3, "T", Some((1, 1))), filled(8, 3, "B", Some((4, 0))));
        let panes = vec![
            area(Rect { x: 0, y: 0, cols: 8, rows: 4 }, Some(&t), Some(pane_bar("a", 8, true)), true),
            area(Rect { x: 0, y: 5, cols: 8, rows: 4 }, Some(&b), Some(pane_bar("b", 8, false)), false),
        ];
        let out = panes_compose(&t, 8, 9, panes, Some(Sep::Row { x: 0, y: 4, cols: 8 }));
        assert_eq!((at(&out, 0, 1).text.as_str(), at(&out, 7, 3).text.as_str()), ("T", "T"));
        assert_eq!((at(&out, 0, 6).text.as_str(), at(&out, 7, 8).text.as_str()), ("B", "B"));
        assert!(out.cells[4 * 8..5 * 8].iter().all(|c| c.text == "─" && c.flags.has(CellFlags::HAETTY_UI)));
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((1, 2)));
        assert!(at(&out, 4, 6).flags.has(CellFlags::HOLLOW_CURSOR));
        assert!(text(&out.cells[5 * 8..6 * 8]).starts_with(" 1 b"));
    }

    #[test]
    fn a_pane_without_screen_shows_the_empty_text_in_dim_and_no_cursor() {
        use crate::panes::{Rect, Sep};
        let l = filled(30, 4, "L", Some((1, 1)));
        let panes = vec![
            area(Rect { x: 0, y: 0, cols: 30, rows: 4 }, Some(&l), None, false),
            area(Rect { x: 31, y: 0, cols: 30, rows: 4 }, None, None, true),
        ];
        let out = panes_compose(&l, 61, 4, panes, Some(Sep::Col { x: 30, y: 0, rows: 4 }));
        assert_eq!(text(&out.cells[31..61]), fit(EMPTY_PANE, 30) + &" ".repeat(30 - width(&fit(EMPTY_PANE, 30))));
        assert!(fit(EMPTY_PANE, 30).ends_with('…'));
        assert_eq!(at(&out, 31, 0).fg, Some(Greys::from(FG, BG).dim));
        assert!(at(&out, 31, 0).flags.has(CellFlags::HAETTY_UI));
        assert!(text(&out.cells[61 + 31..122]).trim().is_empty());
        assert!(out.cursor.is_none(), "an empty focused pane has no cursor");
        assert!(at(&out, 1, 1).flags.has(CellFlags::HOLLOW_CURSOR));
        let wide = Snapshot { cols: 61, ..filled(61, 2, "x", None) };
        let one =
            panes_compose(&wide, 61, 2, vec![area(Rect { x: 0, y: 0, cols: 61, rows: 2 }, None, None, true)], None);
        assert_eq!(text(&one.cells[..61]).trim_end(), EMPTY_PANE);
    }

    fn seps_grid(cols: usize, rows: usize, seps: &[crate::panes::Sep]) -> (Vec<Vec<Cell>>, Vec<Vec<bool>>) {
        let mut grid = vec![vec![Cell::default(); cols]; rows];
        let mut program = vec![vec![true; cols]; rows];
        draw_seps(&mut grid, &mut program, seps, None, Greys::from(FG, BG));
        (grid, program)
    }

    #[test]
    fn only_the_separator_cells_around_the_focused_pane_are_drawn_brighter() {
        use crate::panes::{Rect, Sep};
        let g = Greys::from(FG, BG);
        let mut grid = vec![vec![Cell::default(); 21]; 6];
        let mut program = vec![vec![true; 21]; 6];
        let seps = [Sep::Col { x: 10, y: 0, rows: 6 }, Sep::Row { x: 11, y: 3, cols: 10 }];
        let focused = Rect { x: 11, y: 0, cols: 10, rows: 3 };
        draw_seps(&mut grid, &mut program, &seps, Some(focused), g);
        let fg = |x: usize, y: usize| grid[y][x].fg;
        for y in 0..=3 {
            assert_eq!(fg(10, y), Some(g.normal), "the column beside the focused pane, row {y}");
        }
        for y in 4..6 {
            assert_eq!(fg(10, y), Some(g.dim), "the column beside another pane, row {y}");
        }
        for x in 11..21 {
            assert_eq!(fg(x, 3), Some(g.normal), "the row under the focused pane, column {x}");
        }
        assert_eq!(grid[3][10].text.as_str(), "├");
        let mut plain = vec![vec![Cell::default(); 21]; 6];
        draw_seps(&mut plain, &mut program, &seps, None, g);
        assert!(plain
            .iter()
            .flatten()
            .filter(|c| c.text.as_str() != " " && !c.text.is_empty())
            .all(|c| c.fg == Some(g.dim)));
    }

    #[test]
    fn separators_join_in_a_cross_in_the_grid_and_in_a_tee() {
        use crate::panes::Sep;
        let (g, prog) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 0, rows: 7 }, Sep::Row { x: 0, y: 3, cols: 9 }]);
        assert_eq!(g[3][4].text, "┼");
        assert_eq!((g[2][4].text.as_str(), g[0][4].text.as_str(), g[6][4].text.as_str()), ("│", "│", "│"));
        assert_eq!((g[3][3].text.as_str(), g[3][0].text.as_str(), g[3][8].text.as_str()), ("─", "─", "─"));
        assert_eq!(g[3][4].fg, Some(Greys::from(FG, BG).dim));
        assert!(!prog[3][4] && prog[0][0]);
        let (t, _) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 0, rows: 7 }, Sep::Row { x: 5, y: 3, cols: 4 }]);
        assert_eq!((t[3][4].text.as_str(), t[3][5].text.as_str(), t[3][3].text.as_str()), ("├", "─", ""));
        let (l, _) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 0, rows: 7 }, Sep::Row { x: 0, y: 3, cols: 4 }]);
        assert_eq!(l[3][4].text, "┤");
        let (d, _) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 4, rows: 3 }, Sep::Row { x: 0, y: 3, cols: 9 }]);
        assert_eq!(d[3][4].text, "┬");
        let (u, _) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 0, rows: 3 }, Sep::Row { x: 0, y: 3, cols: 9 }]);
        assert_eq!(u[3][4].text, "┴");
        let (two, _) = seps_grid(9, 7, &[Sep::Col { x: 4, y: 0, rows: 7 }]);
        assert!((0..7).all(|y| two[y][4].text == "│"));
        let (rows, _) = seps_grid(9, 7, &[Sep::Row { x: 0, y: 3, cols: 9 }]);
        assert!((0..9).all(|x| rows[3][x].text == "─"));
    }

    #[test]
    fn an_outline_box_and_lines_are_drawn_in_the_normal_grey_and_are_not_program_cells() {
        use crate::panes::{Rect, Sep};
        let g = Greys::from(FG, BG);
        let mut grid = vec![vec![Cell::default(); 10]; 6];
        let mut program = vec![vec![true; 10]; 6];
        draw_outline(&mut grid, &mut program, &Outline::Box(Rect { x: 2, y: 1, cols: 5, rows: 4 }), g);
        let t = |x: usize, y: usize| grid[y][x].text.clone();
        assert_eq!((t(2, 1), t(6, 1), t(2, 4), t(6, 4)), ("┌".into(), "┐".into(), "└".into(), "┘".into()));
        assert_eq!((t(3, 1), t(4, 4), t(2, 2), t(6, 3)), ("─".into(), "─".into(), "│".into(), "│".into()));
        assert_eq!(t(4, 2), "");
        assert_eq!(grid[1][2].fg, Some(g.normal));
        assert!(!program[1][2] && program[2][4]);
        let mut grid = vec![vec![Cell::default(); 10]; 6];
        let mut program = vec![vec![true; 10]; 6];
        draw_outline(&mut grid, &mut program, &Outline::Lines(vec![Sep::Col { x: 7, y: 0, rows: 6 }]), g);
        assert!((0..6).all(|y| grid[y][7].text == "│" && grid[y][7].fg == Some(g.normal) && !program[y][7]));
        let s = filled(10, 6, "x", None);
        let acc = haetty_core::theme::Theme::base().palette;
        let out = Compose {
            outline: Some(Outline::Box(Rect { x: 0, y: 0, cols: 10, rows: 6 })),
            ..compose_of(&s, &acc, 10, 6, vec![area(Rect { x: 0, y: 0, cols: 10, rows: 6 }, Some(&s), None, true)])
        }
        .build();
        assert_eq!(at(&out, 0, 0).text, "┌");
        assert!(at(&out, 0, 0).flags.has(CellFlags::HAETTY_UI) && !at(&out, 4, 3).flags.has(CellFlags::HAETTY_UI));
    }

    fn compose_of<'a>(
        main: &'a Snapshot,
        accents: &'a [Rgb; 16],
        cols: u16,
        rows: u16,
        panes: Vec<PaneArea<'a>>,
    ) -> Compose<'a> {
        Compose {
            dock: 0,
            strip: None,
            screen: main,
            accents,
            cols,
            rows,
            tab_bar: None,
            status: None,
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes,
            seps: vec![],
            outline: None,
        }
    }

    #[test]
    fn the_diff_docks_in_the_right_columns_of_the_focused_pane_body() {
        use crate::panes::{Rect, Sep};
        let mut a = area(Rect { x: 0, y: 5, cols: 30, rows: 5 }, None, Some(pane_bar("a", 30, true)), true);
        a.dock = 12;
        assert_eq!(pane_dock_rect(&a), Rect { x: 18, y: 6, cols: 12, rows: 4 });
        let top = filled(30, 4, "T", None);
        let bottom = filled(18, 4, "B", Some((1, 1)));
        let mut low = area(Rect { x: 0, y: 5, cols: 30, rows: 5 }, Some(&bottom), Some(pane_bar("b", 30, true)), true);
        low.dock = 12;
        let view = crate::diffview::DiffView::note_only(crate::diffview::Mode::Edit, "h".into(), "n".into());
        let acc = haetty_core::theme::Theme::base().palette;
        let out = Compose {
            seps: vec![Sep::Row { x: 0, y: 4, cols: 30 }],
            diff: Some(&view),
            ..compose_of(
                &top,
                &acc,
                30,
                10,
                vec![area(Rect { x: 0, y: 0, cols: 30, rows: 4 }, Some(&top), None, false), low],
            )
        }
        .build();
        assert_eq!(at(&out, 17, 6).text, "B");
        assert!(!at(&out, 17, 6).flags.has(CellFlags::HAETTY_UI));
        assert!((6..10).all(|y| at(&out, 18, y).flags.has(CellFlags::HAETTY_UI)));
        assert!(at(&out, 29, 0).text == "T" && !at(&out, 29, 0).flags.has(CellFlags::HAETTY_UI));
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((1, 7)), "the program keeps its cursor beside the dock");
        assert!(text(&out.cells[5 * 30..6 * 30]).starts_with(" 1 b"), "the tab row keeps the full width");
    }

    #[test]
    fn the_folded_mark_sits_dim_at_the_right_end_of_the_bar() {
        use crate::panes::Rect;
        let s = filled(20, 3, "x", Some((0, 0)));
        let mut a = area(Rect { x: 0, y: 0, cols: 20, rows: 4 }, Some(&s), Some(pane_bar("a", 20, true)), true);
        a.more = Some("2/2".into());
        let out = panes_compose(&s, 20, 4, vec![a], None);
        assert_eq!(text(&out.cells[17..20]), "2/2");
        assert_eq!(at(&out, 17, 0).fg, Some(Greys::from(FG, BG).dim));
        assert!(text(&out.cells[..20]).starts_with(" 1 a"));
        assert!(out.cells[..20].iter().all(|c| c.flags.has(CellFlags::HAETTY_UI)));
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((0, 1)));
    }

    #[test]
    fn the_bar_of_the_unfocused_pane_has_only_dim_labels() {
        let g = Greys::from(FG, BG);
        let focused = pane_bar("one", 20, true);
        let dim = pane_bar("one", 20, false);
        assert_eq!(focused[2].fg, Some(g.strong));
        assert!(dim.iter().filter(|c| !c.text.is_empty()).all(|c| c.fg == Some(g.dim)));
        assert_eq!(text(&focused), text(&dim));
    }

    #[test]
    fn panes_empty_keeps_the_single_screen_path_cells() {
        let s = filled(4, 2, "x", Some((1, 1)));
        let st = vec![Cell { text: "S".into(), ..Default::default() }; 4];
        let out = Compose {
            dock: 0,
            screen: &s,
            accents: &haetty_core::theme::Theme::base().palette,
            cols: 4,
            rows: 3,
            tab_bar: None,
            status: Some(st),
            panel: None,
            diff: None,
            palette: None,
            hint: None,
            link: None,
            settings: None,
            gear: None,
            panes: vec![],
            seps: vec![crate::panes::Sep::Col { x: 1, y: 0, rows: 3 }],
            outline: None,
            strip: None,
        }
        .build();
        assert_eq!(text(&out.cells[..4]), "xxxx");
        assert_eq!(text(&out.cells[8..]), "SSSS");
        assert_eq!(out.cursor.map(|c| (c.x, c.y)), Some((1, 1)));
        assert!(out.cells.iter().all(|c| !c.flags.has(CellFlags::HOLLOW_CURSOR)));
    }

    fn text(row: &[Cell]) -> String {
        row.iter().map(|c| if c.text.is_empty() { " ".into() } else { c.text.clone() }).collect()
    }

    #[test]
    fn a_worker_past_its_context_share_shows_a_dim_clear_mark() {
        let g = Greys::from(FG, BG);
        let mut tab = TabView {
            name: "t1 Fix",
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: true,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        };
        let marked = text(&tab_bar(&Bar::auto(std::slice::from_ref(&tab), 0, 40), 40, g));
        assert!(marked.contains("/clear"), "{marked}");
        tab.clear = false;
        assert!(!text(&tab_bar(&Bar::auto(std::slice::from_ref(&tab), 0, 40), 40, g)).contains("/clear"));
    }

    #[test]
    fn tab_bar_on_the_body_background_with_the_active_tab_underlined() {
        let g = Greys::from(FG, BG);
        let tv = |name| TabView {
            name,
            exited: false,
            attention: Attention::None,
            observed: false,
            clear: false,
            mail: false,
            console_host: false,
            host: None,
            program: None,
            program_colour: None,
        };
        let row = tab_bar(&Bar::auto(&[tv("one"), tv("two"), tv("three")], 1, 60), 60, g);
        assert!(row.iter().all(|c| c.bg == Some(g.bg)), "no band: the terminal's background everywhere");
        let line = |c: &Cell| c.flags.has(CellFlags::TAB_ACTIVE);
        let t = text(&row);
        let (a, b) = (t.find("2 two").unwrap(), t.find("3 three").unwrap());
        assert!(row[a..a + 5].iter().all(|c| c.fg == Some(g.strong) && line(c)), "active: foreground + rule");
        assert!(row[b..b + 7].iter().all(|c| c.fg == Some(g.dim) && !line(c)), "inactive: dim, no rule");
        assert!(row.iter().filter(|c| line(c)).count() >= 5 && row.iter().filter(|c| line(c)).count() <= 20);
    }

    #[test]
    fn attention_marks_only_on_other_tabs() {
        let g = Greys::from(FG, BG);
        let tabs = [
            TabView {
                name: "a",
                exited: false,
                attention: Attention::Wait,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "b",
                exited: false,
                attention: Attention::Wait,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "c",
                exited: false,
                attention: Attention::Ask,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        let row = tab_bar(&Bar::auto(&tabs, 0, 60), 60, g);
        let t = text(&row);
        assert!(t.contains("1 a") && t.contains("2 ● b") && t.contains("3 ? c"), "{t}");
        assert!(row.iter().any(|c| c.text == "●" && c.fg == Some(g.wait)));
        assert!(row.iter().any(|c| c.text == "?" && c.fg == Some(g.ask)));
    }

    #[test]
    fn ui_colours_follow_the_theme() {
        use haetty_core::theme::Theme;
        let tabs = [
            TabView {
                name: "a",
                exited: false,
                attention: Attention::None,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "b",
                exited: false,
                attention: Attention::Wait,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
            TabView {
                name: "c",
                exited: false,
                attention: Attention::Ask,
                observed: false,
                clear: false,
                mail: false,
                console_host: false,
                host: None,
                program: None,
                program_colour: None,
            },
        ];
        let mut seen = vec![];
        for name in ["IBM 5153 CGA", "IBM 5153 CGA (Black)", "haetty classic"] {
            let t = Theme::builtin(name).unwrap();
            let g = Greys::new(t.foreground, t.background, &t.palette);
            assert_eq!((g.bg, g.strong, g.wait, g.ask), (t.background, t.foreground, t.palette[3], t.palette[9]));
            let row = tab_bar(&Bar::auto(&tabs, 0, 60), 60, g);
            assert!(row.iter().any(|c| c.text == "●" && c.fg == Some(t.palette[3])), "{name}");
            assert!(row.iter().any(|c| c.text == "?" && c.fg == Some(t.palette[9])), "{name}");
            let mut i = ClaudeInfo { context_pct: Some(97.0), ..Default::default() };
            let st = status_row(Some(&i), 60, g, "");
            assert!(st.iter().any(|c| c.fg == Some(t.palette[9])), "{name}: ≥ 95 % = colour 9");
            i.context_pct = Some(10.0);
            for c in status_row(Some(&i), 60, g, "").iter().chain(&row) {
                let (f, b) = (c.fg.unwrap(), c.bg.unwrap());
                let mark = f == g.wait || f == g.ask;
                assert!(mark || f.r == f.g && f.g == f.b, "{name}: text {f:?} is not grey");
                assert!(b.r == b.g && b.g == b.b, "{name}: background {b:?} is not grey");
            }
            seen.push((g.bar, g.dim, g.wait));
        }
        let cga = Theme::builtin("IBM 5153 CGA").unwrap();
        assert_eq!(seen[0].2, Rgb { r: 0xd0, g: 0x8c, b: 0x1b }, "CGA brown");
        assert_eq!(cga.palette[9], Rgb { r: 0xdc, g: 0x4e, b: 0x4e });
        assert!(seen[0] != seen[1] && seen[0] != seen[2], "another theme, other UI colours");
    }

    #[test]
    fn the_saving_mark_is_dim_and_only_in_saving_mode() {
        let g = Greys::from(FG, BG);
        let info = ClaudeInfo { context_pct: Some(40.0), ..ClaudeInfo::default() };
        let on = text(&status_row_with(Some(&info), 60, g, "", true));
        assert!(on.contains("◆ saving"), "{on}");
        assert!(!text(&status_row_with(Some(&info), 60, g, "", false)).contains("saving"));
    }

    #[test]
    fn the_narrow_mark_sits_dim_beside_the_gear_and_changes_no_width() {
        let g = Greys::from(FG, BG);
        let info = ClaudeInfo { context_pct: Some(40.0), busy: true, ..ClaudeInfo::default() };
        let plain = status_row_gear(Some(&info), 60, g, "", false, true, false);
        let narrow = status_row_gear(Some(&info), 60, g, "", false, true, true);
        assert_eq!(plain.len(), 60);
        assert_eq!(narrow.len(), 60, "the row keeps its width");
        assert!(!text(&plain).contains(NARROW_MARK));
        assert_eq!(narrow[56].text, NARROW_MARK, "two cells left of the gear's two");
        assert_eq!(narrow[56].fg, Some(g.dim), "the existing dim grey");
        assert!(narrow[57..].iter().all(|c| c.text.is_empty()), "the gear's own cells stay empty");
        assert_eq!(narrow.iter().filter(|c| c.text == NARROW_MARK).count(), 1);
        assert!(text(&narrow).contains("ctx"), "the status text stays");
        let no_gear = status_row_gear(Some(&info), 60, g, "", false, false, true);
        assert_eq!(no_gear[58].text, NARROW_MARK, "without the gear the mark is at the right edge");
        assert_eq!(status_row_gear(Some(&info), 5, g, "", false, true, true).len(), 5, "too narrow: no mark");
    }

    #[test]
    fn status_row_has_fixed_width_numbers_and_greys_when_low() {
        let g = Greys::from(FG, BG);
        let mut i = ClaudeInfo { context_pct: Some(7.0), cost_usd: Some(0.5), files_changed: 3, ..Default::default() };
        i.limits.push(haetty_proto::wire::Limit { name: "five_hour".into(), used_pct: 12.0, resets_at: None });
        let a = text(&status_row(Some(&i), 80, g, "Ctrl+Shift+D"));
        assert!(a.starts_with(" ctx   7%  5h  12%  $  0.50  3 files changed · Ctrl+Shift+D"), "{a}");
        i.context_pct = Some(42.0);
        let b = text(&status_row(Some(&i), 80, g, "Ctrl+Shift+D"));
        assert_eq!(a.len(), b.len());
        assert_eq!(a.find("5h"), b.find("5h"), "numbers keep their width");
        let row = status_row(Some(&i), 80, g, "");
        assert!(row.iter().all(|c| c.fg.is_some_and(|f| f.r == f.g && f.g == f.b)), "greys only when low");
        i.context_pct = Some(85.0);
        i.busy = true;
        let row = status_row(Some(&i), 80, g, "");
        assert!(row.iter().any(|c| c.fg == Some(g.wait)));
        assert!(text(&row).trim_end().ends_with("esc to interrupt"));
        let none = status_row(None, 40, g, "");
        assert!(none.iter().all(|c| c.text.is_empty() && c.bg == Some(g.bg)), "reserved but empty");
        let empty = status_row(Some(&ClaudeInfo::default()), 40, g, "");
        assert!(empty.iter().all(|c| c.text.is_empty() && c.bg == Some(g.bg)), "{}", text(&empty));
    }

    #[test]
    fn times_and_sizes() {
        assert_eq!(when(0), "01-01 00:00 UTC");
        assert_eq!(human(1_234_567), "1.2M");
    }

    #[test]
    fn link_targets_keep_scheme_host_and_end() {
        let u = "https://example.com/a/very/long/path/to/some/file-name.html";
        assert_eq!(fit_link(u, 80), u);
        let f = fit_link(u, 40);
        assert!(f.starts_with("https://example.com") && f.ends_with("file-name.html") && f.contains('…'), "{f}");
        assert_eq!(width(&f), 40);
        assert!(fit_link("https://a.example/x\u{1b}[2Jy", 80).contains('\u{fffd}'));
        let g = Greys::from(Rgb { r: 200, g: 200, b: 200 }, Rgb { r: 20, g: 20, b: 20 });
        let mut row = vec![Cell::default(); 60];
        link_row(&mut row, "ssh://host/x", Some("not opened (only http, https, file)"), g);
        let t: String = row.iter().map(|c| if c.text.is_empty() { " ".to_string() } else { c.text.clone() }).collect();
        assert!(t.contains("ssh://host/x") && t.contains("not opened (only http, https, file)"), "{t}");
    }

    #[test]
    fn a_frame_is_built_in_the_cells_and_the_texts_of_an_older_one() {
        let s = filled(6, 3, "x", None);
        let old = vec![used_cell(); 18];
        let (cells, text) = (old.as_ptr(), old[7].text.as_ptr());
        let out = panes_frame(&s, &haetty_core::theme::Theme::base().palette, 6, 3, vec![], None).build_in(old);
        assert_eq!((out.cells.as_ptr(), out.cells[7].text.as_ptr()), (cells, text), "nothing is allocated again");
        assert!(out.cells == s.cells, "only the screen shows");
    }

    #[test]
    fn a_frame_without_columns_or_rows_is_empty() {
        let s = filled(0, 0, "", None);
        for (cols, rows) in [(0, 0), (0, 3), (4, 0)] {
            assert!(
                panes_frame(&s, &haetty_core::theme::Theme::base().palette, cols, rows, vec![], None)
                    .build()
                    .cells
                    .is_empty(),
                "{cols}x{rows}"
            );
        }
    }
}

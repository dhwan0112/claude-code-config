use haetty_cc::similar::{ChangeTag, TextDiff};
use haetty_core::{Cell, Rgb};
use haetty_proto::wire::{EditView, SnapStatus, WirePatch};

use crate::gitview::Collected;
use crate::syntax::{colour_of, line_states, Lang, State};
use crate::ui::{fit, put, Greys};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Edit,
    Turn,
    Head,
    Tree,
    Base,
}

impl Mode {
    pub fn next(self) -> Mode {
        match self {
            Mode::Edit => Mode::Turn,
            Mode::Turn => Mode::Head,
            Mode::Head => Mode::Tree,
            Mode::Tree => Mode::Base,
            Mode::Base => Mode::Edit,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Edit => "last edit",
            Mode::Turn => "this turn",
            Mode::Head => "vs HEAD",
            Mode::Tree => "working tree",
            Mode::Base => "since base",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Stay,
    Close,
    Next,
    Refresh,
    NextFile,
    PrevFile,
    ToggleLayout,
    Accept,
    Reject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Split,
    Stacked,
}

impl Layout {
    pub fn label(self) -> &'static str {
        match self {
            Layout::Split => "split",
            Layout::Stacked => "stacked",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLayoutPref {
    Auto,
    Split,
    Stacked,
}

impl From<crate::config::DiffViewSetting> for DiffLayoutPref {
    fn from(s: crate::config::DiffViewSetting) -> DiffLayoutPref {
        match s {
            crate::config::DiffViewSetting::Auto => DiffLayoutPref::Auto,
            crate::config::DiffViewSetting::Split => DiffLayoutPref::Split,
            crate::config::DiffViewSetting::Stacked => DiffLayoutPref::Stacked,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffFile {
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Same,
    Del,
    Add,
    Change,
    Hunk,
    File,
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    kind: Kind,
    old: Option<(usize, String)>,
    new: Option<(usize, String)>,
    syn: Syn,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Syn {
    lang: Lang,
    old: State,
    new: State,
}

#[derive(Default)]
struct Built {
    unified: Vec<Row>,
    split: Vec<Row>,
    hunks_u: Vec<usize>,
    hunks_s: Vec<usize>,
}

pub struct DiffView {
    pub mode: Mode,
    header: String,
    elapsed: Option<std::time::Duration>,
    note: Option<String>,
    unified: Vec<Row>,
    split: Vec<Row>,
    hunks_u: Vec<usize>,
    hunks_s: Vec<usize>,
    files: Vec<DiffFile>,
    current: usize,
    pref: DiffLayoutPref,
    split_cols: usize,
    root: String,
    proposal: Option<u64>,
    syntax: bool,
    label: Option<String>,
    keys: Option<&'static str>,
    flash: Option<String>,
    stageable: bool,
    sel: usize,
    pub scroll: usize,
}

pub const KEPT_EDITS: usize = haetty_cc::patch::KEEP;

fn clean(s: &str) -> String {
    s.trim_end_matches(['\n', '\r']).replace('\t', "    ").chars().filter(|c| !c.is_control()).collect()
}

impl DiffView {
    pub fn new(edit: Option<&EditView>) -> DiffView {
        let Some(e) = edit else {
            return DiffView::note_only(
                Mode::Edit,
                "[last edit] none yet".into(),
                "Claude Code has not edited a file in this tab yet (m: the working tree).".into(),
            );
        };
        let m = &e.meta;
        let header = format!("[last edit] {} · +{} -{} · by {}", m.path, m.added, m.removed, m.agent);
        let file = DiffFile { path: m.path.clone(), added: m.added as usize, removed: m.removed as usize };
        if !m.diffable {
            let why = match e.status {
                SnapStatus::TooLarge => "the file is larger than 2 MiB",
                SnapStatus::Binary => "the file is not text",
                SnapStatus::Skipped => "credential-like files are never read",
                SnapStatus::New | SnapStatus::Copied => "the edit could not be rebuilt",
                SnapStatus::Error => "the file could not be read before the edit",
            };
            let mut v = DiffView::note_only(Mode::Edit, header, format!("No diff: {why}."));
            v.files = vec![file];
            return v;
        }
        let mut b = Built::default();
        diff_rows(&m.path, &e.before.0, &e.after.0, &mut b);
        let note = b.unified.is_empty().then(|| "The edit changed nothing.".to_string());
        DiffView {
            mode: Mode::Edit,
            header,
            elapsed: None,
            note,
            unified: b.unified,
            split: b.split,
            hunks_u: b.hunks_u,
            hunks_s: b.hunks_s,
            files: vec![file],
            current: 0,
            pref: DiffLayoutPref::Auto,
            split_cols: DEFAULT_SPLIT_COLS,
            root: String::new(),
            proposal: None,
            syntax: false,
            label: None,
            keys: None,
            flash: None,
            stageable: false,
            sel: 0,
            scroll: 0,
        }
    }

    pub fn proposal(id: u64, path: &str, before: &str, after: &str) -> DiffView {
        let mut b = Built::default();
        diff_rows(path, before, after, &mut b);
        let (added, removed) = haetty_cc::edit::line_counts(before, after);
        let note = b.unified.is_empty().then(|| "The proposal changes nothing.".to_string());
        DiffView {
            mode: Mode::Edit,
            header: "proposed edit".into(),
            elapsed: None,
            note,
            unified: b.unified,
            split: b.split,
            hunks_u: b.hunks_u,
            hunks_s: b.hunks_s,
            files: vec![DiffFile { path: path.to_string(), added: added as usize, removed: removed as usize }],
            current: 0,
            pref: DiffLayoutPref::Auto,
            split_cols: DEFAULT_SPLIT_COLS,
            root: String::new(),
            proposal: Some(id),
            syntax: false,
            label: None,
            keys: None,
            flash: None,
            stageable: false,
            sel: 0,
            scroll: 0,
        }
    }

    pub fn proposal_id(&self) -> Option<u64> {
        self.proposal
    }

    pub fn note_only(mode: Mode, header: String, note: String) -> DiffView {
        DiffView {
            mode,
            header,
            elapsed: None,
            note: Some(note),
            unified: vec![],
            split: vec![],
            hunks_u: vec![],
            hunks_s: vec![],
            files: vec![],
            current: 0,
            pref: DiffLayoutPref::Auto,
            split_cols: DEFAULT_SPLIT_COLS,
            root: String::new(),
            proposal: None,
            syntax: false,
            label: None,
            keys: None,
            flash: None,
            stageable: false,
            sel: 0,
            scroll: 0,
        }
    }

    pub fn git(mode: Mode, c: Result<Collected, String>) -> DiffView {
        let c = match c {
            Ok(c) => c,
            Err(e) => return DiffView::note_only(mode, format!("[{}]", mode.label()), format!("No diff: {e}.")),
        };
        let mut b = Built::default();
        for n in &c.notes {
            let r = Row { kind: Kind::Hunk, old: Some((0, format!("({n})"))), new: None, syn: Syn::default() };
            b.unified.push(r.clone());
            b.split.push(r);
        }
        let (mut added, mut removed) = (0, 0);
        let mut files = vec![];
        for f in &c.files {
            let at = b.unified.len();
            let sat = b.split.len();
            let (hu, hs) = (b.hunks_u.len(), b.hunks_s.len());
            let (mut fa, mut fd) = (0, 0);
            let title = match (&f.before, &f.after, f.why.as_deref()) {
                (Some(bf), Some(af), _) => {
                    diff_rows(&f.path, &lf(bf), &lf(af), &mut b);
                    fa = b.unified[at..].iter().filter(|r| r.kind == Kind::Add).count();
                    fd = b.unified[at..].iter().filter(|r| r.kind == Kind::Del).count();
                    added += fa;
                    removed += fd;
                    if fa + fd == 0 {
                        format!("{} · no text change", f.path)
                    } else {
                        format!("{} · +{fa} -{fd}", f.path)
                    }
                }
                (_, _, why) => format!("{} · {}", f.path, why.unwrap_or("not read")),
            };
            let top = c.top.to_string_lossy();
            let full = if top.contains('\\') {
                c.top.join(&f.path).to_string_lossy().into_owned()
            } else {
                format!("{}/{}", top.trim_end_matches('/'), f.path)
            };
            files.push(DiffFile { path: full, added: fa, removed: fd });
            if matches!(mode, Mode::Tree | Mode::Base) {
                let r = Row { kind: Kind::File, old: Some((0, title)), new: None, syn: Syn::default() };
                b.unified.insert(at, r.clone());
                b.split.insert(sat, r);
                b.hunks_u[hu..].iter_mut().for_each(|h| *h += 1);
                b.hunks_s[hs..].iter_mut().for_each(|h| *h += 1);
                if let Some(h) = b.hunks_u.get_mut(hu) {
                    *h = at;
                }
                if let Some(h) = b.hunks_s.get_mut(hs) {
                    *h = sat;
                }
            }
        }
        let top = c.top.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let header = match mode {
            Mode::Head => {
                let p = c.files.first().map_or("", |f| f.path.as_str());
                match c.files.first().and_then(|f| f.why.as_deref()) {
                    Some(w) => format!("[vs HEAD] {top}/{p} · {w}"),
                    None => format!("[vs HEAD] {top}/{p} · +{added} -{removed}"),
                }
            }
            Mode::Base => format!("[since base] {top} · {} file(s) · +{added} -{removed}", c.changed),
            _ => format!("[working tree] {top} · {} file(s) · +{added} -{removed}", c.changed),
        };
        let note = if c.files.is_empty() && mode == Mode::Base {
            Some("No changes since the base branch.".to_string())
        } else if c.files.is_empty() {
            Some("No changes against HEAD.".to_string())
        } else if mode == Mode::Head && b.unified.is_empty() {
            Some(match c.files[0].why.as_deref() {
                Some(w) => format!("No diff: {w}."),
                None if c.files[0].before != c.files[0].after => "Only its line ends differ from HEAD.".to_string(),
                None => "The file is as in HEAD.".to_string(),
            })
        } else {
            None
        };
        DiffView {
            mode,
            header,
            elapsed: Some(c.elapsed),
            note,
            unified: b.unified,
            split: b.split,
            hunks_u: b.hunks_u,
            hunks_s: b.hunks_s,
            files,
            current: 0,
            pref: DiffLayoutPref::Auto,
            split_cols: DEFAULT_SPLIT_COLS,
            proposal: None,
            root: c.top.to_string_lossy().into_owned(),
            syntax: false,
            label: None,
            keys: None,
            flash: None,
            stageable: false,
            sel: 0,
            scroll: 0,
        }
    }

    pub fn turn(patches: &[WirePatch], turn: u32, full: bool) -> DiffView {
        let mine: Vec<&WirePatch> = patches.iter().filter(|p| p.turn == turn).collect();
        if mine.is_empty() {
            return DiffView::note_only(
                Mode::Turn,
                "[this turn] no edits yet".into(),
                "Claude Code has not edited a file in this turn yet (m: vs HEAD).".into(),
            );
        }
        let mut b = Built::default();
        if full && patches.first().is_some_and(|p| p.turn == turn) {
            let r = Row {
                kind: Kind::Hunk,
                old: Some((0, format!("(more than {KEPT_EDITS} edits this turn: the first ones are no longer kept)"))),
                new: None,
                syn: Syn::default(),
            };
            b.unified.push(r.clone());
            b.split.push(r);
        }
        let (mut added, mut removed) = (0, 0);
        let mut files = vec![];
        for p in mine {
            let lang = Lang::of(&p.path);
            let (at, sat) = (b.unified.len(), b.split.len());
            for h in &p.hunks {
                b.hunks_u.push(b.unified.len());
                b.hunks_s.push(b.split.len());
                let head = Row {
                    kind: Kind::Hunk,
                    old: Some((0, format!("@@ -{} +{} @@", h.old_start, h.new_start))),
                    new: None,
                    syn: Syn::default(),
                };
                b.unified.push(head.clone());
                b.split.push(head);
                let (mut o, mut n) = (h.old_start as usize, h.new_start as usize);
                let (mut dels, mut adds): (Vec<Row>, Vec<Row>) = (vec![], vec![]);
                let syn = Syn { lang, old: State::Code, new: State::Code };
                for line in &h.lines {
                    let (mark, text) = line.split_at(line.chars().next().map_or(0, char::len_utf8));
                    let text = clean(text);
                    match mark {
                        "-" => {
                            dels.push(Row { kind: Kind::Del, old: Some((o, text)), new: None, syn });
                            o += 1;
                        }
                        "+" => {
                            adds.push(Row { kind: Kind::Add, old: None, new: Some((n, text)), syn });
                            n += 1;
                        }
                        _ => {
                            pair_split(&mut b, &dels, &adds);
                            push_changes(&mut b, &mut dels, &mut adds);
                            let row = Row { kind: Kind::Same, old: Some((o, text.clone())), new: Some((n, text)), syn };
                            b.unified.push(row.clone());
                            b.split.push(row);
                            o += 1;
                            n += 1;
                        }
                    }
                }
                pair_split(&mut b, &dels, &adds);
                push_changes(&mut b, &mut dels, &mut adds);
            }
            let fa = b.unified[at..].iter().filter(|r| r.kind == Kind::Add).count();
            let fd = b.unified[at..].iter().filter(|r| r.kind == Kind::Del).count();
            added += fa;
            removed += fd;
            let title = Row {
                kind: Kind::File,
                old: Some((0, format!("{} · +{fa} -{fd}", p.path))),
                new: None,
                syn: Syn::default(),
            };
            b.unified.insert(at, title.clone());
            b.split.insert(sat, title);
            files.push(DiffFile { path: p.path.clone(), added: fa, removed: fd });
        }
        let mut hu = vec![];
        let mut hs = vec![];
        for (i, r) in b.unified.iter().enumerate() {
            if r.kind == Kind::File {
                hu.push(i);
            }
        }
        for (i, r) in b.split.iter().enumerate() {
            if r.kind == Kind::File {
                hs.push(i);
            }
        }
        DiffView {
            mode: Mode::Turn,
            header: format!("[this turn] {} edit(s) · +{added} -{removed}", files.len()),
            elapsed: None,
            note: None,
            unified: b.unified,
            split: b.split,
            hunks_u: hu,
            hunks_s: hs,
            files,
            current: 0,
            pref: DiffLayoutPref::Auto,
            split_cols: DEFAULT_SPLIT_COLS,
            root: String::new(),
            proposal: None,
            syntax: false,
            label: None,
            keys: None,
            flash: None,
            stageable: false,
            sel: 0,
            scroll: 0,
        }
    }

    pub fn same_content(&self, other: &DiffView) -> bool {
        self.mode == other.mode
            && self.header == other.header
            && self.note == other.note
            && self.unified == other.unified
            && self.files == other.files
    }

    pub fn mark_unseen(&mut self, seen: impl Fn(&str) -> bool) {
        let unseen: Vec<bool> = self.files.iter().map(|f| !seen(&f.path)).collect();
        for rows in [&mut self.unified, &mut self.split] {
            for (k, r) in rows.iter_mut().filter(|r| r.kind == Kind::File).enumerate() {
                if unseen.get(k).copied().unwrap_or(false) {
                    if let Some((_, t)) = r.old.as_mut() {
                        t.push_str(" · not seen by the hooks");
                    }
                }
            }
        }
    }

    pub fn collect_time(&self) -> Option<std::time::Duration> {
        self.elapsed
    }

    pub fn row_count(&self, cols: usize) -> usize {
        self.rows(self.layout(cols, DiffLayoutPref::Auto, DEFAULT_SPLIT_COLS)).len()
    }

    pub fn set_layout(&mut self, pref: DiffLayoutPref, split_cols: usize) {
        self.pref = pref;
        self.split_cols = split_cols;
    }

    pub fn set_syntax(&mut self, on: bool) {
        self.syntax = on;
    }

    pub fn layout_pref(&self) -> DiffLayoutPref {
        self.pref
    }

    pub fn split_cols(&self) -> usize {
        self.split_cols
    }

    pub fn files(&self) -> &[DiffFile] {
        &self.files
    }

    pub fn current_file(&self) -> usize {
        self.current
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn set_current(&mut self, i: usize) {
        self.current = i.min(self.files.len().saturating_sub(1));
    }

    pub fn root(&self) -> &str {
        &self.root
    }

    pub fn set_header(&mut self, header: String) {
        self.header = header;
    }

    pub fn set_label(&mut self, label: String) {
        self.label = Some(label);
    }

    pub fn set_keys(&mut self, keys: &'static str) {
        self.keys = Some(keys);
    }

    pub fn set_flash(&mut self, flash: Option<String>) {
        self.flash = flash;
    }

    pub fn hunk_count(&self, layout: Layout) -> usize {
        self.hunks(layout).len()
    }

    pub fn set_stageable(&mut self, on: bool) {
        self.stageable = on;
    }

    pub fn select_hunk(&mut self, k: usize) {
        self.sel = k;
    }

    pub fn selected_hunk(&self) -> Option<usize> {
        let n = self.hunks_u.len();
        (self.stageable && n > 0).then(|| self.sel.min(n - 1))
    }

    fn hunk_at_top(&self, layout: Layout) -> Option<usize> {
        let starts = self.hunks(layout);
        if starts.is_empty() {
            return None;
        }
        Some(starts.iter().rposition(|s| *s <= self.scroll).unwrap_or(0))
    }

    fn selected_in_view(&self, layout: Layout, page: usize) -> bool {
        self.selected_hunk()
            .and_then(|k| self.hunks(layout).get(k))
            .is_none_or(|start| (self.scroll..self.scroll + page).contains(start))
    }

    pub fn set_root(&mut self, root: &str) {
        self.root = root.trim_end_matches(['/', '\\']).to_string();
    }

    pub fn set_files(&mut self, files: Vec<DiffFile>, current: usize) {
        self.files = files;
        self.set_current(current);
    }

    pub fn show_file(&mut self, i: usize, layout: Layout, height: usize) {
        self.set_current(i);
        let at = self.rows(layout).iter().enumerate().filter(|(_, r)| r.kind == Kind::File).nth(self.current);
        if let Some((y, _)) = at {
            self.scroll = y;
        }
        self.scroll = self.scroll.min(self.rows(layout).len().saturating_sub(body_rows(height)));
    }

    pub fn layout(&self, cols: usize, setting: DiffLayoutPref, split_cols: usize) -> Layout {
        match setting {
            DiffLayoutPref::Split => Layout::Split,
            DiffLayoutPref::Stacked => Layout::Stacked,
            DiffLayoutPref::Auto if cols >= split_cols => Layout::Split,
            DiffLayoutPref::Auto => Layout::Stacked,
        }
    }
}

pub const DEFAULT_SPLIT_COLS: usize = 100;

fn pair_split(b: &mut Built, dels: &[Row], adds: &[Row]) {
    for k in 0..dels.len().max(adds.len()) {
        let (d, a) = (dels.get(k), adds.get(k));
        let kind = match (d, a) {
            (Some(_), Some(_)) => Kind::Change,
            (Some(_), None) => Kind::Del,
            _ => Kind::Add,
        };
        let syn = d.or(a).map_or_else(Syn::default, |r| r.syn);
        b.split.push(Row { kind, old: d.and_then(|r| r.old.clone()), new: a.and_then(|r| r.new.clone()), syn });
    }
}

fn push_changes(b: &mut Built, dels: &mut Vec<Row>, adds: &mut Vec<Row>) {
    b.unified.append(dels);
    b.unified.append(adds);
}

fn lf(s: &str) -> std::borrow::Cow<'_, str> {
    if s.contains('\r') {
        s.replace("\r\n", "\n").into()
    } else {
        s.into()
    }
}

fn diff_rows(path: &str, before: &str, after: &str, b: &mut Built) {
    let lang = Lang::of(path);
    let (ost, nst) = (line_states(lang, before), line_states(lang, after));
    let at = |v: &[State], i: Option<usize>| i.and_then(|i| v.get(i)).copied().unwrap_or_default();
    let diff = TextDiff::configure().timeout(std::time::Duration::from_millis(500)).diff_lines(before, after);
    for (gi, group) in diff.grouped_ops(3).iter().enumerate() {
        b.hunks_u.push(b.unified.len());
        b.hunks_s.push(b.split.len());
        if let (Some(f), Some(l)) = (group.first(), group.last()) {
            let (o, n) = (f.old_range().start, f.new_range().start);
            let (oe, ne) = (l.old_range().end, l.new_range().end);
            let h = Row {
                kind: Kind::Hunk,
                old: Some((0, format!("@@ -{},{} +{},{} @@", o + 1, oe - o, n + 1, ne - n))),
                new: None,
                syn: Syn::default(),
            };
            if gi > 0 || o > 0 {
                b.unified.push(h.clone());
                b.split.push(h);
            }
        }
        for op in group {
            let mut dels = vec![];
            let mut adds = vec![];
            for c in diff.iter_changes(op) {
                let text = clean(c.value());
                match c.tag() {
                    ChangeTag::Equal => {
                        push_changes(b, &mut dels, &mut adds);
                        let row = Row {
                            kind: Kind::Same,
                            old: c.old_index().map(|i| (i + 1, text.clone())),
                            new: c.new_index().map(|i| (i + 1, text)),
                            syn: Syn { lang, old: at(&ost, c.old_index()), new: at(&nst, c.new_index()) },
                        };
                        b.unified.push(row.clone());
                        b.split.push(row);
                    }
                    ChangeTag::Delete => {
                        dels.push(Row {
                            kind: Kind::Del,
                            old: c.old_index().map(|i| (i + 1, text)),
                            new: None,
                            syn: Syn { lang, old: at(&ost, c.old_index()), new: State::Code },
                        });
                    }
                    ChangeTag::Insert => {
                        adds.push(Row {
                            kind: Kind::Add,
                            old: None,
                            new: c.new_index().map(|i| (i + 1, text)),
                            syn: Syn { lang, old: State::Code, new: at(&nst, c.new_index()) },
                        });
                    }
                }
            }
            for k in 0..dels.len().max(adds.len()) {
                let (d, a) = (dels.get(k), adds.get(k));
                let kind = match (d, a) {
                    (Some(_), Some(_)) => Kind::Change,
                    (Some(_), None) => Kind::Del,
                    _ => Kind::Add,
                };
                b.split.push(Row {
                    kind,
                    old: d.and_then(|r| r.old.clone()),
                    new: a.and_then(|r| r.new.clone()),
                    syn: Syn {
                        lang,
                        old: d.map_or(State::Code, |r| r.syn.old),
                        new: a.map_or(State::Code, |r| r.syn.new),
                    },
                });
            }
            push_changes(b, &mut dels, &mut adds);
        }
    }
}

fn body_rows(height: usize) -> usize {
    height.saturating_sub(2).max(1)
}

impl DiffView {
    fn rows(&self, layout: Layout) -> &[Row] {
        match layout {
            Layout::Split => &self.split,
            Layout::Stacked => &self.unified,
        }
    }

    fn hunks(&self, layout: Layout) -> &[usize] {
        match layout {
            Layout::Split => &self.hunks_s,
            Layout::Stacked => &self.hunks_u,
        }
    }

    pub fn key(&mut self, key: &str, shift: bool, height: usize, layout: Layout) -> Key {
        let n = self.rows(layout).len();
        let page = body_rows(height);
        let max = n.saturating_sub(page);
        match (key, shift, self.proposal.is_some()) {
            ("a", false, true) => return Key::Accept,
            ("d", false, true) => return Key::Reject,
            ("m" | "tab" | "r" | "n" | "p", false, true) => return Key::Stay,
            _ => {}
        }
        if self.stageable && matches!(key, "]" | "[") {
            if let Some(k) = self.selected_hunk() {
                self.sel = if key == "]" { (k + 1).min(self.hunks_u.len() - 1) } else { k.saturating_sub(1) };
                if !self.selected_in_view(layout, page) {
                    self.scroll = self.hunks(layout).get(self.sel).copied().unwrap_or(self.scroll);
                }
            }
            self.scroll = self.scroll.min(max);
            return Key::Stay;
        }
        let before = self.scroll;
        match (key, shift) {
            ("escape", _) | ("q", false) => return Key::Close,
            ("m", false) | ("tab", false) => return Key::Next,
            ("r", false) => return Key::Refresh,
            ("n", false) => return Key::NextFile,
            ("p", false) => return Key::PrevFile,
            ("v", false) => return Key::ToggleLayout,
            ("]", _) => {
                if let Some(h) = self.hunks(layout).iter().find(|h| **h > self.scroll) {
                    self.scroll = *h;
                }
            }
            ("[", _) => {
                if let Some(h) = self.hunks(layout).iter().rev().find(|h| **h < self.scroll) {
                    self.scroll = *h;
                }
            }
            ("j", false) | ("down", _) | ("enter", _) => self.scroll += 1,
            ("k", false) | ("up", _) => self.scroll = self.scroll.saturating_sub(1),
            ("space", false) | ("pagedown", _) | ("f", false) => self.scroll += page,
            ("b", false) | ("pageup", _) => self.scroll = self.scroll.saturating_sub(page),
            ("g", false) | ("home", _) => self.scroll = 0,
            ("g", true) | ("end", _) => self.scroll = max,
            _ => {}
        }
        self.scroll = self.scroll.min(max);
        if self.stageable && self.scroll != before && !self.selected_in_view(layout, page) {
            if let Some(top) = self.hunk_at_top(layout) {
                self.sel = top;
            }
        }
        Key::Stay
    }

    pub fn keep_scroll(&mut self, old: &DiffView, height: usize, layout: Layout) {
        self.scroll = old.scroll.min(self.rows(layout).len().saturating_sub(body_rows(height)));
    }

    pub fn draw(&self, grid: &mut [Vec<Cell>], area: Rect, g: Greys, pref: DiffLayoutPref, split_cols: usize) {
        let Some(first) = grid.get(area.y) else { return };
        let x = area.x.min(first.len());
        let cols = area.w.min(first.len() - x);
        let height = area.h.min(grid.len() - area.y);
        if cols < 10 || height < 2 {
            return;
        }
        let layout = self.layout(cols, pref, split_cols);
        let blank = Cell { fg: Some(g.normal), bg: Some(g.bg), ..Default::default() };
        let bar = g.bar;
        for row in grid.iter_mut().skip(area.y).take(height) {
            row[x..x + cols].fill(blank.clone());
        }
        let hdr = &mut grid[area.y][x..x + cols];
        hdr.fill(Cell { fg: Some(g.strong), bg: Some(bar), ..Default::default() });
        let title = match self.files.get(self.current) {
            Some(f) if self.proposal.is_some() => {
                format!(
                    "{}  {}  +{} -{}  {}",
                    self.header,
                    shown(&f.path, &self.root),
                    f.added,
                    f.removed,
                    layout.label()
                )
            }
            Some(f) => format!(
                "{}/{} {}  +{} -{}  {} {}",
                self.current + 1,
                self.files.len(),
                shown(&f.path, &self.root),
                f.added,
                f.removed,
                self.label.as_deref().unwrap_or(self.mode.label()),
                layout.label()
            ),
            None => format!("{}  {}", self.header, layout.label()),
        };
        put(hdr, 1, &fit(&title, cols - 2), g.strong, bar, true);
        let foot = &mut grid[area.y + height - 1][x..x + cols];
        foot.fill(Cell { fg: Some(g.dim), bg: Some(bar), ..Default::default() });
        let marked = self.selected_hunk().map(|k| format!("hunk {} of {}", k + 1, self.hunks_u.len()));
        let with_hunk = match (self.keys, &marked) {
            (Some(k), Some(m)) => Some(format!("{m} · {k}")),
            _ => None,
        };
        let keys = if let Some(f) = &self.flash {
            f.as_str()
        } else if let Some(k) = &with_hunk {
            k.as_str()
        } else if let Some(k) = self.keys {
            k
        } else if self.proposal.is_some() {
            "a accept · d reject · esc keep asking · j/k · space/b · ]/[ hunk · v layout"
        } else {
            "j/k · space/b · g/G · n/p file · ]/[ hunk · v layout · m view · r · esc"
        };
        put(foot, 1, &fit(keys, cols - 2), g.dim, bar, false);
        if let Some(n) = &self.note {
            put(&mut grid[area.y + 2.min(height - 2)][x..x + cols], 2, &fit(n, cols - 4), g.dim, g.bg, false);
            return;
        }
        let add_bg = mix(g.bg, g.added, 55);
        let del_bg = mix(g.bg, g.removed, 55);
        let rows = self.rows(layout);
        let split = layout == Layout::Split;
        let nw = 5;
        let marked = self.selected_hunk().and_then(|k| self.hunks(layout).get(k).copied());
        for (y, r) in rows.iter().skip(self.scroll).take(height - 2).enumerate() {
            let line = &mut grid[area.y + 1 + y][x..x + cols];
            let mark = marked == Some(self.scroll + y);
            if r.kind == Kind::Hunk {
                let t = r.old.as_ref().map_or("", |(_, t)| t.as_str());
                if mark {
                    put(line, 0, "›", g.strong, g.bg, false);
                    put(line, 1, &fit(t, cols - 2), g.strong, g.bg, true);
                } else {
                    put(line, 1, &fit(t, cols - 2), g.dim, g.bg, false);
                }
                continue;
            }
            if r.kind == Kind::File {
                let t = r.old.as_ref().map_or("", |(_, t)| t.as_str());
                line.fill(Cell { fg: Some(g.strong), bg: Some(bar), ..Default::default() });
                put(line, 1, &fit(t, cols - 2), g.strong, bar, true);
                continue;
            }
            let paint = |st: State| (self.syntax && r.syn.lang != Lang::None).then_some((r.syn.lang, st));
            if split {
                let half = cols / 2;
                let lbg = if r.old.is_some() && matches!(r.kind, Kind::Del | Kind::Change) { del_bg } else { g.bg };
                let rbg = if r.new.is_some() && matches!(r.kind, Kind::Add | Kind::Change) { add_bg } else { g.bg };
                side(&mut line[..half], r.old.as_ref(), nw, lbg, g, paint(r.syn.old));
                put(line, half, "│", g.dim, g.bg, false);
                side(&mut line[half + 1..], r.new.as_ref(), nw, rbg, g, paint(r.syn.new));
            } else {
                let (mark, bg, num) = match r.kind {
                    Kind::Del => ("-", del_bg, r.old.as_ref().map(|(n, _)| *n)),
                    Kind::Add => ("+", add_bg, r.new.as_ref().map(|(n, _)| *n)),
                    _ => (" ", g.bg, r.new.as_ref().map(|(n, _)| *n)),
                };
                let text = r.new.as_ref().or(r.old.as_ref()).map_or("", |(_, t)| t.as_str());
                line.fill(Cell { fg: Some(g.normal), bg: Some(bg), ..Default::default() });
                let x = put(
                    line,
                    0,
                    &format!("{:>w$} ", num.map(|n| n.to_string()).unwrap_or_default(), w = nw),
                    g.dim,
                    bg,
                    false,
                );
                let x = put(line, x, mark, g.strong, bg, false);
                let shown = fit(text, cols.saturating_sub(x + 2));
                put(line, x + 1, &shown, g.normal, bg, false);
                let st = if r.new.is_some() { r.syn.new } else { r.syn.old };
                if let Some((lang, st)) = paint(st) {
                    tint(&mut line[x + 1..], text, &shown, lang, st, g);
                }
            }
            if mark {
                let bg = line[0].bg.unwrap_or(g.bg);
                put(line, 0, "›", g.strong, bg, true);
            }
        }
    }
}

fn side(
    cells: &mut [Cell],
    line: Option<&(usize, String)>,
    nw: usize,
    bg: Rgb,
    g: Greys,
    paint: Option<(Lang, State)>,
) {
    cells.fill(Cell { fg: Some(g.normal), bg: Some(bg), ..Default::default() });
    let Some((n, text)) = line else { return };
    let w = cells.len();
    let x = put(cells, 0, &format!("{n:>nw$} "), g.dim, bg, false);
    let shown = fit(text, w.saturating_sub(x + 1));
    put(cells, x, &shown, g.normal, bg, false);
    if let Some((lang, st)) = paint {
        tint(&mut cells[x..], text, &shown, lang, st, g);
    }
}

fn tint(cells: &mut [Cell], text: &str, shown: &str, lang: Lang, st: State, g: Greys) {
    let spans = colour_of(lang, st, text).0;
    if spans.is_empty() {
        return;
    }
    let cut = shown != text;
    let n = shown.chars().count();
    let (mut col, mut si) = (0, 0);
    for (ci, c) in shown.chars().enumerate() {
        let w = crate::text_width(c).max(1);
        if col + w > cells.len() || (cut && ci + 1 == n) {
            break;
        }
        while spans.get(si).is_some_and(|s| s.end <= ci) {
            si += 1;
        }
        if let Some(s) = spans.get(si).filter(|s| s.start <= ci) {
            let fg = g.syntax(s.class);
            cells[col].fg = Some(fg);
            if w == 2 {
                if let Some(next) = cells.get_mut(col + 1) {
                    next.fg = Some(fg);
                }
            }
        }
        col += w;
    }
}

fn shown<'a>(path: &'a str, root: &str) -> &'a str {
    haetty_proto::paths::below_folder(path, root).unwrap_or(path)
}

fn mix(a: Rgb, b: Rgb, t: u8) -> Rgb {
    let m = |x: u8, y: u8| ((x as u16 * (255 - t as u16) + y as u16 * t as u16) / 255) as u8;
    Rgb { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_proto::wire::{EditMeta, Secret};

    #[test]
    fn the_header_names_files_from_the_tabs_folder() {
        assert_eq!(shown("/w/proj/src/app.rs", "/w/proj"), "src/app.rs");
        assert_eq!(shown("/w/project/src/app.rs", "/w/proj"), "/w/project/src/app.rs");
        assert_eq!(shown("/other/x.rs", "/w/proj"), "/other/x.rs");
        assert_eq!(shown("src/x.rs", ""), "src/x.rs");
    }

    #[cfg(windows)]
    #[test]
    fn the_header_names_files_from_the_tabs_folder_in_any_windows_spelling() {
        let root = r"C:\w\proj 폴더";
        assert_eq!(shown(r"C:\w\proj 폴더\src\app.rs", root), r"src\app.rs");
        assert_eq!(shown(r"c:\W\Proj 폴더\src\app.rs", root), r"src\app.rs", "another case");
        assert_eq!(shown("C:/w/proj 폴더/src/app.rs", root), "src/app.rs", "Claude Code's forward slashes");
        assert_eq!(shown(r"C:\w\proj 폴더\src\app.rs", "c:/w/proj 폴더/"), r"src\app.rs", "a separator at the end");
        assert_eq!(shown(r"\\server\share\p\a.rs", r"\\SERVER\share\p"), "a.rs");
        assert_eq!(shown(r"C:\w\proj 폴더2\src\app.rs", root), r"C:\w\proj 폴더2\src\app.rs");
        assert_eq!(shown(r"D:\w\proj 폴더\src\app.rs", root), r"D:\w\proj 폴더\src\app.rs");
    }

    #[test]
    fn a_proposal_answers_with_a_or_d_and_has_no_other_views() {
        let mut v = DiffView::proposal(5, "/w/a.txt", "one\ntwo\n", "one\n2\n");
        assert_eq!(v.proposal_id(), Some(5));
        assert_eq!(v.files()[0], DiffFile { path: "/w/a.txt".into(), added: 1, removed: 1 });
        let layout = Layout::Stacked;
        assert_eq!(v.key("a", false, 10, layout), Key::Accept);
        assert_eq!(v.key("d", false, 10, layout), Key::Reject);
        for k in ["m", "tab", "r", "n", "p"] {
            assert_eq!(v.key(k, false, 10, layout), Key::Stay, "{k}");
        }
        assert_eq!(v.key("a", true, 10, layout), Key::Stay, "Shift+A is not an answer");
        assert_eq!(v.key("escape", false, 10, layout), Key::Close);
        assert_eq!(v.key("v", false, 10, layout), Key::ToggleLayout);
        let mut plain = view("one\n", "two\n");
        assert_eq!(plain.proposal_id(), None);
        assert_eq!(plain.key("a", false, 10, layout), Key::Stay);
        assert_eq!(plain.key("d", false, 10, layout), Key::Stay);
    }

    fn view(before: &str, after: &str) -> DiffView {
        let e = EditView {
            meta: EditMeta {
                path: "/p/a.rs".into(),
                agent: "main".into(),
                at_ms: 0,
                added: 1,
                removed: 1,
                diffable: true,
            },
            status: SnapStatus::Copied,
            before: Secret(before.into()),
            after: Secret(after.into()),
        };
        DiffView::new(Some(&e))
    }

    fn text(row: &[Cell]) -> String {
        row.iter().map(|c| if c.text.is_empty() { " ".into() } else { c.text.clone() }).collect()
    }

    fn greys() -> Greys {
        Greys::from(Rgb { r: 220, g: 220, b: 220 }, Rgb { r: 30, g: 30, b: 30 })
    }

    fn full(w: usize, h: usize) -> Rect {
        Rect { x: 0, y: 0, w, h }
    }

    fn numbered(n: usize) -> String {
        (0..n).map(|i| format!("{i}\n")).collect()
    }

    #[test]
    fn unified_and_side_by_side() {
        let v = view("a\nb\nc\n", "a\nB\tx\nc\n");
        assert_eq!(
            v.unified.iter().map(|r| r.kind).collect::<Vec<_>>(),
            [Kind::Same, Kind::Del, Kind::Add, Kind::Same]
        );
        assert_eq!(v.split.iter().map(|r| r.kind).collect::<Vec<_>>(), [Kind::Same, Kind::Change, Kind::Same]);
        let g = greys();
        let mut grid = vec![vec![Cell::default(); 80]; 7];
        v.draw(&mut grid, full(80, 7), g, DiffLayoutPref::Auto, 100);
        assert!(text(&grid[0]).contains("1/1 /p/a.rs  +1 -1  last edit stacked"), "{}", text(&grid[0]));
        assert!(text(&grid[2]).contains("    2 - b"), "{}", text(&grid[2]));
        assert!(text(&grid[3]).contains("    2 + B    x"), "{}", text(&grid[3]));
        assert!(text(&grid[6]).contains("n/p file") && text(&grid[6]).contains("esc"), "{}", text(&grid[6]));
        let mut wide = vec![vec![Cell::default(); 120]; 7];
        v.draw(&mut wide, full(120, 7), g, DiffLayoutPref::Auto, 100);
        let t = text(&wide[2]);
        assert!(t.contains("    2 b") && t.contains("│") && t.contains("    2 B"), "{t}");
        assert!(text(&wide[0]).contains("last edit split"));
        assert!(DiffView::new(None).note.is_some());
    }

    #[test]
    fn layout_switches_by_width() {
        let v = view("a\n", "b\n");
        let l = |cols, pref| v.layout(cols, pref, 100);
        assert_eq!(l(99, DiffLayoutPref::Auto), Layout::Stacked);
        assert_eq!(l(100, DiffLayoutPref::Auto), Layout::Split);
        assert_eq!(l(101, DiffLayoutPref::Auto), Layout::Split);
        for cols in [40, 99, 100, 400] {
            assert_eq!(l(cols, DiffLayoutPref::Split), Layout::Split);
            assert_eq!(l(cols, DiffLayoutPref::Stacked), Layout::Stacked);
        }
        assert_eq!(v.layout(139, DiffLayoutPref::Auto, 140), Layout::Stacked);
        assert_eq!(v.layout(140, DiffLayoutPref::Auto, 140), Layout::Split);
    }

    #[test]
    fn stacked_puts_removed_above_added() {
        let v = view("a\nb\nc\nd\ne\n", "a\nX\nY\nd\nE\n");
        let kinds: Vec<Kind> = v.unified.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::Same, Kind::Del, Kind::Del, Kind::Add, Kind::Add, Kind::Same, Kind::Del, Kind::Add]);
        let texts: Vec<&str> =
            v.unified.iter().map(|r| r.new.as_ref().or(r.old.as_ref()).unwrap().1.as_str()).collect();
        assert_eq!(texts, ["a", "b", "c", "X", "Y", "d", "e", "E"]);
    }

    #[test]
    fn scrolling_stays_in_range() {
        let before = numbered(100);
        let after = before.replace("50\n", "fifty\n");
        let mut v = view(&before, &after);
        let st = Layout::Stacked;
        assert_eq!(v.key("end", false, 5, st), Key::Stay);
        let max = v.scroll;
        assert_eq!(max, v.unified.len() - 3);
        v.key("j", false, 5, st);
        assert_eq!(v.scroll, max);
        v.key("space", false, 5, st);
        assert_eq!(v.scroll, max);
        v.key("g", false, 5, st);
        assert_eq!(v.scroll, 0);
        v.key("k", false, 5, st);
        v.key("pageup", false, 5, st);
        assert_eq!(v.scroll, 0);
        v.key("space", false, 5, st);
        assert_eq!(v.scroll, 3);
        v.key("b", false, 5, st);
        assert_eq!(v.scroll, 0);
        assert_eq!(v.key("escape", false, 5, st), Key::Close);
        assert_eq!(v.key("q", false, 5, st), Key::Close);
        assert_eq!((v.key("m", false, 5, st), v.key("tab", false, 5, st)), (Key::Next, Key::Next));
        assert_eq!(v.key("r", false, 5, st), Key::Refresh);
        assert_eq!(Mode::Edit.next().next().next().next().next(), Mode::Edit);
        let mut short = view("a\n", "b\n");
        short.key("G", true, 30, st);
        assert_eq!(short.scroll, 0);
    }

    #[test]
    fn file_and_layout_keys_are_returned() {
        let mut v = view("a\n", "b\n");
        let st = Layout::Stacked;
        assert_eq!(v.key("n", false, 10, st), Key::NextFile);
        assert_eq!(v.key("p", false, 10, st), Key::PrevFile);
        assert_eq!(v.key("v", false, 10, st), Key::ToggleLayout);
        assert_eq!(v.scroll, 0);
    }

    #[test]
    fn hunk_moves_are_exact_and_stop_at_the_ends() {
        let before = numbered(100);
        let after = before.replace("10\n", "ten\n").replace("50\n", "fifty\n").replace("90\n", "ninety\n");
        let mut v = view(&before, &after);
        let st = Layout::Stacked;
        assert_eq!(v.hunks_u.len(), 3);
        let starts = v.hunks_u.clone();
        assert_eq!(starts[0], 0);
        for h in &starts[1..] {
            assert_eq!(v.unified[*h].kind, Kind::Hunk);
        }
        v.key("]", false, 10, st);
        assert_eq!(v.scroll, starts[1]);
        v.key("]", false, 10, st);
        assert_eq!(v.scroll, starts[2].min(v.unified.len() - 8));
        let last = v.scroll;
        v.key("]", false, 10, st);
        assert_eq!(v.scroll, last);
        v.key("[", false, 10, st);
        assert_eq!(v.scroll, starts[1]);
        v.key("[", false, 10, st);
        assert_eq!(v.scroll, 0);
        v.key("[", false, 10, st);
        assert_eq!(v.scroll, 0);
        let mut s = view(&before, &after);
        s.key("]", false, 10, Layout::Split);
        assert_eq!(s.scroll, s.hunks_s[1]);
    }

    #[test]
    fn draw_stays_inside_its_rectangle() {
        let before = numbered(30);
        let after = before.replace("5\n", "five\n");
        let v = view(&before, &after);
        let sentinel = Cell { text: "#".into(), ..Default::default() };
        for (x, w, pref) in
            [(5, 30, DiffLayoutPref::Auto), (20, 110, DiffLayoutPref::Auto), (3, 60, DiffLayoutPref::Split)]
        {
            let mut grid = vec![vec![sentinel.clone(); 140]; 12];
            let area = Rect { x, y: 2, w, h: 8 };
            v.draw(&mut grid, area, greys(), pref, 100);
            for (y, row) in grid.iter().enumerate() {
                for (cx, c) in row.iter().enumerate() {
                    let inside = (2..10).contains(&y) && (x..x + w).contains(&cx);
                    if !inside {
                        assert_eq!(c, &sentinel, "({cx},{y}) outside {area:?}");
                    }
                }
            }
            assert!(grid[2][x..x + w].iter().all(|c| c != &sentinel));
            assert!(text(&grid[9][x..x + w]).contains("j/k"));
        }
        let mut small = vec![vec![sentinel.clone(); 20]; 4];
        v.draw(&mut small, Rect { x: 10, y: 1, w: 50, h: 20 }, greys(), DiffLayoutPref::Auto, 100);
        assert!(small[0].iter().all(|c| c == &sentinel));
    }

    #[test]
    fn a_crlf_working_tree_against_an_lf_blob_shows_only_its_changed_line() {
        use crate::gitview::FileDiff;
        let f = |p: &str, b: &str, a: &str| FileDiff {
            path: p.into(),
            before: Some(b.into()),
            after: Some(a.into()),
            why: None,
        };
        let c = |files| Collected { top: "/w/proj".into(), files, changed: 1, ..Default::default() };
        let v = DiffView::git(Mode::Head, Ok(c(vec![f("a.txt", "one\ntwo\nthree\n", "one\r\nTWO\r\nthree\r\n")])));
        assert_eq!(v.header, "[vs HEAD] proj/a.txt · +1 -1");
        let v = DiffView::git(Mode::Head, Ok(c(vec![f("a.txt", "one\ntwo\n", "one\r\ntwo\r\n")])));
        assert_eq!(v.note.as_deref(), Some("Only its line ends differ from HEAD."));
        let v = DiffView::git(Mode::Head, Ok(c(vec![f("a.txt", "one\r\n", "one\r\n")])));
        assert_eq!(v.note.as_deref(), Some("The file is as in HEAD."));
        let v = DiffView::git(Mode::Tree, Ok(c(vec![f("b.txt", "a\nb\n", "a\r\nb\r\n")])));
        assert_eq!(v.header, "[working tree] proj · 1 file(s) · +0 -0");
        assert_eq!(v.unified[0].old.as_ref().map(|o| o.1.as_str()), Some("b.txt · no text change"));
    }

    #[test]
    fn a_last_line_without_a_line_break_is_compared_as_text_without_gits_marker() {
        use crate::gitview::FileDiff;
        let f = FileDiff {
            path: "a.txt".into(),
            before: Some("one\ntwo".into()),
            after: Some("one\nTWO".into()),
            why: None,
        };
        let c = Collected { top: "/w/proj".into(), files: vec![f], changed: 1, ..Default::default() };
        let v = DiffView::git(Mode::Head, Ok(c));
        assert_eq!(v.header, "[vs HEAD] proj/a.txt · +1 -1");
        let rows: Vec<(Kind, Option<&str>, Option<&str>)> = v
            .unified
            .iter()
            .map(|r| (r.kind, r.old.as_ref().map(|o| o.1.as_str()), r.new.as_ref().map(|n| n.1.as_str())))
            .collect();
        assert_eq!(
            rows,
            [(Kind::Same, Some("one"), Some("one")), (Kind::Del, Some("two"), None), (Kind::Add, None, Some("TWO"))]
        );
    }

    #[test]
    fn git_views_list_files_and_reasons() {
        use crate::gitview::FileDiff;
        let f = |p: &str, b: Option<&str>, a: Option<&str>, why: Option<&str>| FileDiff {
            path: p.into(),
            before: b.map(Into::into),
            after: a.map(Into::into),
            why: why.map(Into::into),
        };
        let c = Collected {
            top: "/w/proj".into(),
            files: vec![
                f("a.rs", Some("x\n"), Some("y\n"), None),
                f(".env", None, None, Some("credential-like: never read")),
            ],
            changed: 2,
            notes: vec!["2 changed files: the first 2 are shown".into()],
            ..Default::default()
        };
        let mut v = DiffView::git(Mode::Tree, Ok(c));
        assert_eq!(v.header, "[working tree] proj · 2 file(s) · +1 -1");
        assert_eq!(v.file_count(), 2);
        assert_eq!(v.files()[0], DiffFile { path: "/w/proj/a.rs".into(), added: 1, removed: 1 }, "the full path");
        assert_eq!(v.current_file(), 0);
        v.set_current(9);
        assert_eq!(v.current_file(), 1);
        v.set_current(0);
        let kinds: Vec<Kind> = v.unified.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, [Kind::Hunk, Kind::File, Kind::Del, Kind::Add, Kind::File]);
        assert_eq!(v.hunks_u, [1], "a file's first hunk starts at its title");
        let g = greys();
        let mut grid = vec![vec![Cell::default(); 80]; 9];
        v.draw(&mut grid, full(80, 9), g, DiffLayoutPref::Auto, 100);
        assert!(text(&grid[0]).starts_with(" 1/2 a.rs  +1 -1  working tree stacked"), "{}", text(&grid[0]));
        assert!(text(&grid[2]).contains("a.rs · +1 -1"), "{}", text(&grid[2]));
        assert!(text(&grid[5]).contains(".env · credential-like: never read"), "{}", text(&grid[5]));
        let none = DiffView::git(Mode::Tree, Ok(Collected { top: "/w/p".into(), ..Default::default() }));
        assert_eq!(none.note.as_deref(), Some("No changes against HEAD."));
        assert_eq!(none.file_count(), 0);
        let err = DiffView::git(Mode::Head, Err("not in a git repository".into()));
        assert_eq!(err.note.as_deref(), Some("No diff: not in a git repository."));
    }

    #[test]
    fn empty_and_binary_notes_still_draw() {
        let same = view("a\n", "a\n");
        assert_eq!(same.note.as_deref(), Some("The edit changed nothing."));
        let mut grid = vec![vec![Cell::default(); 60]; 6];
        same.draw(&mut grid, full(60, 6), greys(), DiffLayoutPref::Auto, 100);
        assert!(text(&grid[2]).contains("The edit changed nothing."));
        let mut e = EditView {
            meta: EditMeta {
                path: "/p/b.bin".into(),
                agent: "main".into(),
                at_ms: 0,
                added: 0,
                removed: 0,
                diffable: false,
            },
            status: SnapStatus::Binary,
            before: Secret(String::new()),
            after: Secret(String::new()),
        };
        let b = DiffView::new(Some(&e));
        assert_eq!(b.note.as_deref(), Some("No diff: the file is not text."));
        assert_eq!(b.file_count(), 1);
        e.status = SnapStatus::TooLarge;
        let mut g2 = vec![vec![Cell::default(); 60]; 6];
        DiffView::new(Some(&e)).draw(&mut g2, full(60, 6), greys(), DiffLayoutPref::Auto, 100);
        assert!(text(&g2[0]).contains("1/1 /p/b.bin"));
    }

    fn view_at(path: &str, before: &str, after: &str) -> DiffView {
        let mut v = view(before, after);
        let mut b = Built::default();
        diff_rows(path, before, after, &mut b);
        v.unified = b.unified;
        v.split = b.split;
        v
    }

    fn drawn(v: &DiffView, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut grid = vec![vec![Cell::default(); w]; h];
        v.draw(&mut grid, full(w, h), g, DiffLayoutPref::Auto, 100);
        grid
    }

    fn fg_of(row: &[Cell], text: &str, nth: usize) -> Option<Rgb> {
        let line: Vec<&str> = row.iter().map(|c| c.text.as_str()).collect();
        let first = text.chars().next()?.to_string();
        (0..line.len())
            .filter(|&i| line[i] == first && super::tests::text(&row[i..]).starts_with(text))
            .nth(nth)
            .and_then(|i| row[i].fg)
    }

    #[test]
    fn syntax_off_draws_exactly_what_it_drew_before() {
        let before = "fn main() {\n    let x = 1; // one\n}\n";
        let after = "fn main() {\n    let x = \"two\";\n}\n";
        let g = greys();
        let plain = view_at("/p/a.rs", before, after);
        let mut off = view_at("/p/a.rs", before, after);
        off.set_syntax(false);
        for (w, h) in [(80, 8), (120, 8)] {
            assert_eq!(drawn(&plain, w, h, g), drawn(&off, w, h, g));
        }
        let mut on = view_at("/p/notes.txt", before, after);
        on.set_syntax(true);
        let txt = view_at("/p/notes.txt", before, after);
        assert_eq!(drawn(&on, 120, 8, g), drawn(&txt, 120, 8, g), "a file of no listed language stays uncoloured");
    }

    #[test]
    fn syntax_on_colours_keywords_strings_numbers_and_comments_in_both_layouts() {
        let before = "fn main() {\n    let x = 1; // one\n}\n";
        let after = "fn main() {\n    let x = \"two\";\n}\n";
        let g = greys();
        let mut v = view_at("/p/a.rs", before, after);
        v.set_syntax(true);
        let stacked = drawn(&v, 80, 8, g);
        assert_eq!(fg_of(&stacked[1], "fn", 0), Some(g.keyword), "{}", text(&stacked[1]));
        assert_eq!(fg_of(&stacked[1], "main", 0), Some(g.normal));
        assert_eq!(fg_of(&stacked[2], "1", 0), Some(g.number), "{}", text(&stacked[2]));
        assert_eq!(fg_of(&stacked[2], "// one", 0), Some(g.dim));
        assert_eq!(fg_of(&stacked[3], "\"two\"", 0), Some(g.added), "{}", text(&stacked[3]));
        assert_eq!(fg_of(&stacked[2], "2", 0), Some(g.dim), "line numbers keep their grey");
        let split = drawn(&v, 120, 8, g);
        assert_eq!(fg_of(&split[2], "let", 0), Some(g.keyword), "{}", text(&split[2]));
        assert_eq!(fg_of(&split[2], "let", 1), Some(g.keyword));
        assert_eq!(fg_of(&split[2], "\"two\"", 0), Some(g.added));
        assert_eq!(
            split[2].iter().map(|c| c.bg).collect::<Vec<_>>(),
            drawn(&view_at("/p/a.rs", before, after), 120, 8, g)[2].iter().map(|c| c.bg).collect::<Vec<_>>(),
            "the add and remove tints stay the backgrounds"
        );
    }

    #[test]
    fn a_comment_opened_above_a_hunk_colours_the_changed_lines() {
        let before = "/* start\na\nb\nc\nd */\nfn x() {}\n";
        let after = "/* start\na\nB\nc\nd */\nfn x() {}\n";
        let g = greys();
        let mut v = view_at("/p/a.c", before, after);
        v.set_syntax(true);
        let grid = drawn(&v, 80, 10, g);
        let row = grid.iter().find(|r| text(r).contains("3 + B")).expect("the added row");
        assert_eq!(fg_of(row, "B", 0), Some(g.dim), "{}", text(row));
    }

    #[test]
    fn a_cut_line_keeps_its_ellipsis_grey() {
        let long = format!("let s = \"{}\";", "x".repeat(200));
        let g = greys();
        let mut v = view_at("/p/a.rs", "a\n", &format!("{long}\n"));
        v.set_syntax(true);
        let grid = drawn(&v, 60, 6, g);
        let row = grid.iter().find(|r| text(r).contains('…')).expect("a cut row");
        let at = row.iter().position(|c| c.text == "…").expect("ellipsis");
        assert_eq!(row[at].fg, Some(g.normal));
        assert_eq!(row[at - 1].fg, Some(g.added));
    }

    #[test]
    fn the_syntax_colours_are_readable_on_every_built_in_theme() {
        fn lum(c: Rgb) -> f64 {
            let f = |x: u8| {
                let x = x as f64 / 255.0;
                if x <= 0.03928 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        }
        fn ratio(a: Rgb, b: Rgb) -> f64 {
            let (x, y) = (lum(a), lum(b));
            (x.max(y) + 0.05) / (x.min(y) + 0.05)
        }
        use crate::syntax::Class;
        for name in haetty_core::theme::Theme::builtin_names() {
            let t = haetty_core::theme::Theme::builtin(name).expect("built in");
            let g = Greys::new(t.foreground, t.background, &t.palette);
            for bg in [g.bg, mix(g.bg, g.added, 55), mix(g.bg, g.removed, 55)] {
                for class in [Class::Keyword, Class::Str, Class::Num, Class::Type] {
                    let r = ratio(g.syntax(class), bg);
                    assert!(r >= 4.0, "{name}: {class:?} has {r:.1}:1");
                }
                assert!(
                    ratio(g.syntax(Class::Comment), bg) >= ratio(g.dim, bg) - 0.01,
                    "{name}: comments use the dim grey"
                );
            }
        }
    }

    fn wp(id: &str, path: &str, turn: u32, lines: &[&str]) -> WirePatch {
        WirePatch {
            id: id.into(),
            path: path.into(),
            done: true,
            hunks: vec![haetty_proto::wire::WireHunk {
                old_start: 3,
                new_start: 3,
                lines: lines.iter().map(|l| l.to_string()).collect(),
            }],
            turn,
        }
    }

    #[test]
    fn this_turn_shows_only_the_edits_of_the_turn_with_their_line_numbers() {
        let list = [
            wp("a", "/w/old.rs", 0, &["-x", "+y"]),
            wp("b", "/w/a.rs", 1, &[" keep", "-gone", "+came", "+more"]),
            wp("c", "/w/b.py", 1, &["-z"]),
        ];
        let v = DiffView::turn(&list, 1, false);
        assert_eq!(v.mode, Mode::Turn);
        assert_eq!(
            v.files().iter().map(|f| (f.path.as_str(), f.added, f.removed)).collect::<Vec<_>>(),
            [("/w/a.rs", 2, 1), ("/w/b.py", 0, 1)]
        );
        let mut grid = vec![vec![Cell::default(); 80]; 12];
        v.draw(&mut grid, full(80, 12), greys(), DiffLayoutPref::Stacked, 100);
        let all: Vec<String> = grid.iter().map(|r| text(r)).collect();
        assert!(all[0].contains("[this turn]") || all[0].contains("/w/a.rs"), "{all:?}");
        assert!(all.iter().any(|l| l.contains("    3   keep")), "{all:?}");
        assert!(all.iter().any(|l| l.contains("    4 - gone")), "{all:?}");
        assert!(all.iter().any(|l| l.contains("    5 + more")), "{all:?}");
        assert!(!all.iter().any(|l| l.contains("old.rs")), "an earlier turn's edit is not shown");
        assert!(DiffView::turn(&list, 2, false).note.is_some(), "a turn without edits says so");
    }

    #[test]
    fn a_turn_with_more_edits_than_are_kept_says_so() {
        let list: Vec<WirePatch> = (0..KEPT_EDITS).map(|i| wp(&i.to_string(), "/w/a.rs", 4, &["-a", "+b"])).collect();
        let v = DiffView::turn(&list, 4, true);
        assert!(v.unified[0].old.as_ref().is_some_and(|(_, t)| t.contains("more than 64 edits")), "{:?}", v.unified[0]);
        let older =
            [wp("x", "/w/a.rs", 3, &["-a"])].into_iter().chain(list.iter().skip(1).cloned()).collect::<Vec<_>>();
        let v = DiffView::turn(&older, 4, true);
        assert!(
            !v.unified[0].old.as_ref().is_some_and(|(_, t)| t.contains("more than")),
            "the oldest kept edit is of an earlier turn"
        );
    }

    #[test]
    fn files_the_hooks_did_not_report_are_marked() {
        let c = Collected {
            top: std::path::PathBuf::from("/w"),
            changed: 2,
            files: vec![
                crate::gitview::FileDiff {
                    path: "a.rs".into(),
                    before: Some("a\n".into()),
                    after: Some("b\n".into()),
                    why: None,
                },
                crate::gitview::FileDiff {
                    path: "fmt.rs".into(),
                    before: Some("x\n".into()),
                    after: Some("y\n".into()),
                    why: None,
                },
            ],
            ..Default::default()
        };
        let mut v = DiffView::git(Mode::Tree, Ok(c));
        v.mark_unseen(|p| p.ends_with("/a.rs"));
        let titles: Vec<String> = v
            .unified
            .iter()
            .filter(|r| r.kind == Kind::File)
            .filter_map(|r| r.old.as_ref().map(|(_, t)| t.clone()))
            .collect();
        assert_eq!(titles.len(), 2);
        assert!(!titles[0].contains("not seen"), "{titles:?}");
        assert!(titles[1].ends_with("· not seen by the hooks"), "{titles:?}");
    }

    #[test]
    fn the_views_cycle_through_turn_and_base() {
        let mut m = Mode::Edit;
        let mut seen = vec![];
        for _ in 0..5 {
            seen.push(m.label());
            m = m.next();
        }
        assert_eq!(seen, ["last edit", "this turn", "vs HEAD", "working tree", "since base"]);
        assert_eq!(m, Mode::Edit);
    }
}

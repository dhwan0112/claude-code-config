use std::cell::Cell as Mut;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use haetty_cc::edit::looks_secret;
use haetty_cc::gitview::run_git;
use haetty_core::{Cell, Rgb};

use crate::diffview::Rect;
use crate::ui::{blank, fit, put, Greys};

const MAX_BYTES: u64 = 2 << 20;
const CONTEXT: usize = 3;
const NARROW: usize = 60;
const GIT: Duration = Duration::from_secs(30);
const OPEN: &str = "<<<<<<<";
const BASE: &str = "|||||||";
const SEP: &str = "=======";
const CLOSE: &str = ">>>>>>>";
const MALFORMED: &str = "malformed conflict markers";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ours,
    Theirs,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub ours: Vec<String>,
    pub base: Option<Vec<String>>,
    pub theirs: Vec<String>,
    pub choice: Option<Side>,
    pub marks: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    Same(Vec<String>),
    Conflict(Region),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    pub parts: Vec<Part>,
}

impl ConflictFile {
    pub fn regions(&self) -> usize {
        self.parts.iter().filter(|p| matches!(p, Part::Conflict(_))).count()
    }
}

fn is_mark(line: &str, mark: &str) -> bool {
    let t = line.trim_end_matches(['\n', '\r']);
    t == mark || t.strip_prefix(mark).is_some_and(|r| r.starts_with(' '))
}

pub fn parse(path: &str, text: &str) -> Result<ConflictFile, String> {
    let mut parts: Vec<Part> = vec![];
    let mut same: Vec<String> = vec![];
    let mut lines = text.split_inclusive('\n');
    let mut found = false;
    while let Some(line) = lines.next() {
        if !is_mark(line, OPEN) {
            same.push(line.to_string());
            continue;
        }
        found = true;
        if !same.is_empty() {
            parts.push(Part::Same(std::mem::take(&mut same)));
        }
        let mut r = Region { marks: vec![line.to_string()], ..Region::default() };
        let mut stage = 0;
        loop {
            let Some(l) = lines.next() else { return Err(MALFORMED.into()) };
            if is_mark(l, OPEN) {
                return Err(MALFORMED.into());
            }
            if is_mark(l, BASE) {
                if stage != 0 {
                    return Err(MALFORMED.into());
                }
                r.marks.push(l.to_string());
                r.base = Some(vec![]);
                stage = 1;
            } else if is_mark(l, SEP) {
                if stage == 2 {
                    return Err(MALFORMED.into());
                }
                r.marks.push(l.to_string());
                stage = 2;
            } else if is_mark(l, CLOSE) {
                if stage != 2 {
                    return Err(MALFORMED.into());
                }
                r.marks.push(l.to_string());
                break;
            } else if stage == 0 {
                r.ours.push(l.to_string());
            } else if stage == 1 {
                if let Some(b) = r.base.as_mut() {
                    b.push(l.to_string());
                }
            } else {
                r.theirs.push(l.to_string());
            }
        }
        parts.push(Part::Conflict(r));
    }
    if !found {
        return Err("no conflict markers".into());
    }
    if !same.is_empty() {
        parts.push(Part::Same(same));
    }
    Ok(ConflictFile { path: path.to_string(), parts })
}

fn marks_of(r: &Region) -> Vec<String> {
    let want = if r.base.is_some() { 4 } else { 3 };
    if r.marks.len() == want {
        return r.marks.clone();
    }
    let mut m = vec!["<<<<<<< ours\n".to_string()];
    if r.base.is_some() {
        m.push("||||||| base\n".into());
    }
    m.push("=======\n".into());
    m.push(">>>>>>> theirs\n".into());
    m
}

pub fn render(f: &ConflictFile) -> String {
    let mut out = String::new();
    for p in &f.parts {
        match p {
            Part::Same(lines) => lines.iter().for_each(|l| out.push_str(l)),
            Part::Conflict(r) => match r.choice {
                Some(Side::Ours) => r.ours.iter().for_each(|l| out.push_str(l)),
                Some(Side::Theirs) => r.theirs.iter().for_each(|l| out.push_str(l)),
                None => {
                    let m = marks_of(r);
                    let mut at = m.iter();
                    out.push_str(at.next().map_or("", |s| s));
                    r.ours.iter().for_each(|l| out.push_str(l));
                    if let Some(b) = &r.base {
                        out.push_str(at.next().map_or("", |s| s));
                        b.iter().for_each(|l| out.push_str(l));
                    }
                    out.push_str(at.next().map_or("", |s| s));
                    r.theirs.iter().for_each(|l| out.push_str(l));
                    out.push_str(at.next().map_or("", |s| s));
                }
            },
        }
    }
    out
}

fn inside(top: &Path, path: &str) -> Result<PathBuf, String> {
    if path.is_empty() || looks_secret(path) {
        return Err("this path is not opened here".into());
    }
    let rel = Path::new(path);
    if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err("the path leaves the repository".into());
    }
    let root = top.canonicalize().map_err(|e| format!("repository: {e}"))?;
    let full = root.join(rel);
    let real = full.canonicalize().map_err(|e| format!("{e}"))?;
    if !real.starts_with(&root) {
        return Err("the path leaves the repository".into());
    }
    if looks_secret(&real.to_string_lossy()) {
        return Err("this path is not opened here".into());
    }
    Ok(real)
}

pub fn read(top: &Path, path: &str) -> Result<ConflictFile, String> {
    let full = inside(top, path)?;
    let md = std::fs::metadata(&full).map_err(|e| format!("{e}"))?;
    if !md.is_file() {
        return Err("not a file".into());
    }
    if md.len() > MAX_BYTES {
        return Err("larger than 2 MiB".into());
    }
    let bytes = std::fs::read(&full).map_err(|e| format!("{e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| "not UTF-8 text".to_string())?;
    parse(path, &text)
}

pub fn write(top: &Path, f: &ConflictFile) -> Result<(), String> {
    let full = inside(top, &f.path)?;
    let md = std::fs::metadata(&full).map_err(|e| format!("{e}"))?;
    let dir = full.parent().ok_or("no folder")?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let tmp = dir.join(format!(".{}.{stamp:x}.tmp", std::process::id()));
    let save = || -> Result<(), String> {
        let mut out =
            std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| format!("{e}"))?;
        std::io::Write::write_all(&mut out, render(f).as_bytes()).map_err(|e| format!("{e}"))?;
        out.sync_all().map_err(|e| format!("{e}"))?;
        drop(out);
        std::fs::set_permissions(&tmp, md.permissions()).map_err(|e| format!("{e}"))?;
        std::fs::rename(&tmp, &full).map_err(|e| format!("{e}"))
    };
    let r = save();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

pub fn disk_text(top: &Path, path: &str) -> Result<String, String> {
    let full = inside(top, path)?;
    let bytes = std::fs::read(&full).map_err(|e| format!("{e}"))?;
    String::from_utf8(bytes).map_err(|_| "not UTF-8 text".to_string())
}

pub fn contained(top: &Path, path: &str) -> Result<PathBuf, String> {
    inside(top, path)
}

pub fn mark_resolved(top: &Path, path: &str) -> Result<(), String> {
    let full = inside(top, path)?;
    let bytes = std::fs::read(&full).map_err(|e| format!("{e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    match parse(path, &text) {
        Ok(f) => return Err(format!("{} conflict(s) left", f.regions())),
        Err(e) if e == "no conflict markers" => {}
        Err(e) => return Err(e),
    }
    if text.lines().any(|l| [OPEN, BASE, SEP, CLOSE].iter().any(|m| is_mark(l, m))) {
        return Err("a conflict marker is left".into());
    }
    let spec = format!(":(literal){path}");
    run_git(top, &["add", "--", &spec], Instant::now() + GIT).map(|_| ())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKey {
    Stay,
    Close,
    Chose,
    Resolve,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tone {
    Dim,
    Normal,
    Strong,
}

#[derive(Clone)]
struct Piece {
    text: String,
    tone: Tone,
    bold: bool,
}

enum Line {
    Full(Piece),
    Pair(Piece, Piece),
    Triple(Piece, Piece, Piece),
}

pub struct ConflictView {
    file: ConflictFile,
    sel: usize,
    scroll: usize,
    note: Option<String>,
    cols: Mut<usize>,
    base: bool,
}

fn piece(text: &str, tone: Tone, bold: bool) -> Piece {
    let body: String = text
        .trim_end_matches(['\n', '\r'])
        .chars()
        .flat_map(|c| match c {
            '\t' => vec![' '; 4],
            c if c.is_control() => vec!['·'],
            c => vec![c],
        })
        .collect();
    Piece { text: body, tone, bold }
}

fn body_rows(height: usize) -> usize {
    height.saturating_sub(2).max(1)
}

impl ConflictView {
    pub fn new(f: ConflictFile) -> ConflictView {
        ConflictView { file: f, sel: 0, scroll: 0, note: None, cols: Mut::new(120), base: false }
    }

    pub fn file(&self) -> &ConflictFile {
        &self.file
    }

    pub fn set_note(&mut self, note: Option<String>) {
        self.note = note;
    }

    fn layout(&self, cols: usize) -> (Vec<Line>, Vec<usize>) {
        let wide = cols >= NARROW;
        let three = wide && self.base;
        let n = self.file.regions();
        let mut out: Vec<Line> = vec![];
        let mut starts = vec![];
        let ctx = |out: &mut Vec<Line>, l: &str| {
            let p = piece(l, Tone::Dim, false);
            out.push(match (wide, three) {
                (true, true) => Line::Triple(p.clone(), p.clone(), p),
                (true, false) => Line::Pair(p.clone(), p),
                _ => Line::Full(p),
            });
        };
        let gap = |out: &mut Vec<Line>| {
            let p = piece("⋯", Tone::Dim, false);
            out.push(match (wide, three) {
                (true, true) => Line::Triple(p.clone(), p.clone(), p),
                (true, false) => Line::Pair(p.clone(), p),
                _ => Line::Full(p),
            });
        };
        let mut k = 0;
        for (i, part) in self.file.parts.iter().enumerate() {
            match part {
                Part::Same(lines) => {
                    let first = i == 0;
                    let last = i + 1 == self.file.parts.len();
                    if first {
                        let from = lines.len().saturating_sub(CONTEXT);
                        if from > 0 {
                            gap(&mut out);
                        }
                        lines[from..].iter().for_each(|l| ctx(&mut out, l));
                    } else if last {
                        lines.iter().take(CONTEXT).for_each(|l| ctx(&mut out, l));
                        if lines.len() > CONTEXT {
                            gap(&mut out);
                        }
                    } else if lines.len() <= 2 * CONTEXT {
                        lines.iter().for_each(|l| ctx(&mut out, l));
                    } else {
                        lines.iter().take(CONTEXT).for_each(|l| ctx(&mut out, l));
                        gap(&mut out);
                        lines[lines.len() - CONTEXT..].iter().for_each(|l| ctx(&mut out, l));
                    }
                }
                Part::Conflict(r) => {
                    starts.push(out.len());
                    let selected = k == self.sel;
                    let mark = if selected { "› " } else { "  " };
                    let head_tone = if selected { Tone::Strong } else { Tone::Normal };
                    let (lt, rt) = match r.choice {
                        None => (Tone::Normal, Tone::Normal),
                        Some(Side::Ours) => (Tone::Normal, Tone::Dim),
                        Some(Side::Theirs) => (Tone::Dim, Tone::Normal),
                    };
                    let tick = |s: Side| if r.choice == Some(s) { " ✓" } else { "" };
                    let (ln, rn) = (format!("ours{}", tick(Side::Ours)), format!("theirs{}", tick(Side::Theirs)));
                    let tone_of = |t: Tone| if t == Tone::Dim { t } else { head_tone };
                    if three {
                        let none = Vec::new();
                        let base = r.base.as_ref().unwrap_or(&none);
                        let head = format!("{mark}{ln} · conflict {} of {n}", k + 1);
                        let bh = if r.base.is_some() { "base" } else { "base: none" };
                        out.push(Line::Triple(
                            piece(&head, tone_of(lt), selected),
                            piece(&rn, tone_of(rt), selected),
                            piece(bh, Tone::Dim, false),
                        ));
                        for j in 0..r.ours.len().max(r.theirs.len()).max(base.len()) {
                            let side = |v: &Vec<String>, t: Tone| piece(v.get(j).map_or("", |s| s.as_str()), t, false);
                            out.push(Line::Triple(side(&r.ours, lt), side(&r.theirs, rt), side(base, Tone::Dim)));
                        }
                    } else if wide {
                        out.push(Line::Pair(
                            piece(&format!("{mark}{ln} · conflict {} of {n}", k + 1), tone_of(lt), selected),
                            piece(&rn, tone_of(rt), selected),
                        ));
                        for j in 0..r.ours.len().max(r.theirs.len()) {
                            let side = |v: &Vec<String>, t: Tone| piece(v.get(j).map_or("", |s| s.as_str()), t, false);
                            out.push(Line::Pair(side(&r.ours, lt), side(&r.theirs, rt)));
                        }
                    } else {
                        out.push(Line::Full(piece(&format!("{mark}conflict {} of {n}", k + 1), head_tone, selected)));
                        out.push(Line::Full(piece(&ln, tone_of(lt), false)));
                        r.ours.iter().for_each(|l| out.push(Line::Full(piece(l, lt, false))));
                        out.push(Line::Full(piece(&rn, tone_of(rt), false)));
                        r.theirs.iter().for_each(|l| out.push(Line::Full(piece(l, rt, false))));
                        if let (true, Some(b)) = (self.base, r.base.as_ref()) {
                            out.push(Line::Full(piece("base", Tone::Dim, false)));
                            b.iter().for_each(|l| out.push(Line::Full(piece(l, Tone::Dim, false))));
                        }
                    }
                    k += 1;
                }
            }
        }
        (out, starts)
    }

    fn follow(&mut self, page: usize) {
        let (_, starts) = self.layout(self.cols.get());
        if let Some(&s) = starts.get(self.sel) {
            if s < self.scroll || s >= self.scroll + page {
                self.scroll = s.saturating_sub(1);
            }
        }
    }

    pub fn key(&mut self, key: &str, shift: bool, height: usize) -> ConflictKey {
        let page = body_rows(height);
        let (lines, _) = self.layout(self.cols.get());
        let max = lines.len().saturating_sub(page);
        let count = self.file.regions();
        match (key, shift) {
            ("escape" | "esc", _) | ("q", false) => return ConflictKey::Close,
            ("a", false) => return ConflictKey::Resolve,
            ("e", false) => return ConflictKey::Edit,
            ("o" | "t", false) => {
                let side = if key == "o" { Side::Ours } else { Side::Theirs };
                let mut k = 0;
                for p in self.file.parts.iter_mut() {
                    if let Part::Conflict(r) = p {
                        if k == self.sel {
                            r.choice = Some(side);
                            return ConflictKey::Chose;
                        }
                        k += 1;
                    }
                }
                return ConflictKey::Stay;
            }
            ("]", _) => {
                self.sel = (self.sel + 1).min(count.saturating_sub(1));
                self.follow(page);
            }
            ("[", _) => {
                self.sel = self.sel.saturating_sub(1);
                self.follow(page);
            }
            ("j", false) | ("down", _) | ("enter", _) => self.scroll += 1,
            ("k", false) | ("up", _) => self.scroll = self.scroll.saturating_sub(1),
            ("space", false) | ("pagedown", _) | ("f", false) => self.scroll += page,
            ("b", false) => {
                let any = self.file.parts.iter().any(|p| matches!(p, Part::Conflict(r) if r.base.is_some()));
                if any {
                    self.base = !self.base;
                    self.note = None;
                    self.follow(page);
                } else {
                    self.note = Some("no base in this file (merge.conflictStyle diff3 writes one)".into());
                }
            }
            ("pageup", _) => self.scroll = self.scroll.saturating_sub(page),
            ("g", false) | ("home", _) => self.scroll = 0,
            ("g" | "G", true) | ("G", false) | ("end", _) => self.scroll = max,
            _ => {}
        }
        self.scroll = self.scroll.min(max);
        ConflictKey::Stay
    }

    pub fn draw(&self, grid: &mut [Vec<Cell>], area: Rect, g: Greys) {
        let Some(first) = grid.get(area.y) else { return };
        let x = area.x.min(first.len());
        let cols = area.w.min(first.len() - x);
        let height = area.h.min(grid.len() - area.y);
        if cols < 10 || height < 3 {
            return;
        }
        self.cols.set(cols);
        let tone = |t: Tone| match t {
            Tone::Dim => g.dim,
            Tone::Normal => g.normal,
            Tone::Strong => g.strong,
        };
        for row in grid.iter_mut().skip(area.y).take(height) {
            row[x..x + cols].fill(blank(g.normal, g.bg));
        }
        let n = self.file.regions();
        let sel = self.sel.min(n.saturating_sub(1));
        let hdr = &mut grid[area.y][x..x + cols];
        hdr.fill(blank(g.strong, g.bar));
        let sides = if self.base && cols >= NARROW { "ours | theirs | base" } else { "ours | theirs" };
        let title = format!("{} · conflict {} of {} · {sides}", self.file.path, sel + 1, n);
        put(hdr, 1, &fit(&title, cols - 2), g.strong, g.bar, true);
        let foot = &mut grid[area.y + height - 1][x..x + cols];
        foot.fill(blank(g.dim, g.bar));
        let keys = self.note.as_deref().unwrap_or(
            "]/[ conflict · o: ours · t: theirs · a: mark resolved · e: edit in a tab · b: base · j/k · esc: back",
        );
        put(foot, 1, &fit(keys, cols - 2), g.dim, g.bar, false);
        let (lines, _) = self.layout(cols);
        let page = body_rows(height);
        let scroll = self.scroll.min(lines.len().saturating_sub(page));
        let lw = (cols - 1) / 2;
        let paint = |row: &mut [Cell], at: usize, w: usize, p: &Piece, bg: Rgb| {
            put(row, at, &fit(&p.text, w), tone(p.tone), bg, p.bold);
        };
        for (i, line) in lines.iter().skip(scroll).take(page).enumerate() {
            let row = &mut grid[area.y + 1 + i][x..x + cols];
            match line {
                Line::Full(p) => paint(row, 1, cols - 2, p, g.bg),
                Line::Triple(a, b, c) => {
                    let w = (cols - 3) / 3;
                    paint(row, 1, w.saturating_sub(1), a, g.bg);
                    put(row, w + 1, "│", g.dim, g.bg, false);
                    paint(row, w + 3, w.saturating_sub(1), b, g.bg);
                    put(row, 2 * w + 2, "│", g.dim, g.bg, false);
                    paint(row, 2 * w + 4, (cols - 2 * w - 4).saturating_sub(1), c, g.bg);
                }
                Line::Pair(l, r) => {
                    paint(row, 1, lw.saturating_sub(2), l, g.bg);
                    put(row, lw, "│", g.dim, g.bg, false);
                    paint(row, lw + 2, (cols - lw - 2).saturating_sub(1), r, g.bg);
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::gitview::tests::{repo, sh};

    pub fn sample() -> ConflictView {
        let text = "title\nfirst\nsecond\nthird\nfourth\nfifth\n<<<<<<< HEAD\nlet width = 80;\nlet height = 24;\n=======\nlet width = 120;\n>>>>>>> topic\nmiddle\nmore\n<<<<<<< HEAD\nnamed = \"ours\"\n=======\nnamed = \"theirs\"\nextra = true\n>>>>>>> topic\nend\n";
        let mut f = parse("src/config.rs", text).unwrap();
        if let Some(Part::Conflict(r)) = f.parts.get_mut(3) {
            r.choice = Some(Side::Theirs);
        }
        ConflictView::new(f)
    }

    fn greys() -> Greys {
        let mut p = [Rgb { r: 0, g: 0, b: 0 }; 16];
        p[1] = Rgb { r: 200, g: 0, b: 0 };
        p[2] = Rgb { r: 0, g: 200, b: 0 };
        Greys::new(Rgb { r: 206, g: 206, b: 206 }, Rgb { r: 20, g: 20, b: 20 }, &p)
    }

    fn rows(v: &ConflictView, w: usize, h: usize) -> Vec<Vec<Cell>> {
        let g = greys();
        let mut grid = vec![vec![blank(g.normal, g.bg); w]; h];
        v.draw(&mut grid, Rect { x: 0, y: 0, w, h }, g);
        grid
    }

    fn text(row: &[Cell]) -> String {
        row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
    }

    const PLAIN: &str = "a\n<<<<<<< HEAD\nmine\n=======\nyours\n>>>>>>> topic\nz\n";
    const WITH_BASE: &str =
        "a\n<<<<<<< HEAD\nmine\n||||||| merged common ancestors\nold\n=======\nyours\n>>>>>>> topic\nz\n";

    #[test]
    fn markers_round_trip_with_and_without_a_base_section() {
        for t in [PLAIN, WITH_BASE] {
            let f = parse("f.txt", t).unwrap();
            assert_eq!(render(&f), t);
            assert_eq!(f.regions(), 1);
        }
        let f = parse("f.txt", WITH_BASE).unwrap();
        let Part::Conflict(r) = &f.parts[1] else { panic!("no region") };
        assert_eq!(r.ours, ["mine\n"]);
        assert_eq!(r.base.as_deref(), Some(&["old\n".to_string()][..]));
        assert_eq!(r.theirs, ["yours\n"]);
        assert_eq!(f.parts[0], Part::Same(vec!["a\n".into()]));
    }

    #[test]
    fn crlf_lines_and_a_missing_final_newline_come_back_byte_for_byte() {
        let crlf = "a\r\n<<<<<<< HEAD\r\nmine\r\n=======\r\nyours\r\n>>>>>>> topic\r\nz\r\n";
        let f = parse("f.txt", crlf).unwrap();
        assert_eq!(render(&f), crlf);
        let Part::Conflict(r) = &f.parts[1] else { panic!("no region") };
        assert_eq!(r.ours, ["mine\r\n"]);
        let cut = "a\n<<<<<<< HEAD\nmine\n=======\nyours\n>>>>>>> topic";
        let f = parse("f.txt", cut).unwrap();
        assert_eq!(render(&f), cut);
        let tail = "<<<<<<< HEAD\nm\n=======\ny\n>>>>>>> t\nlast";
        assert_eq!(render(&parse("f", tail).unwrap()), tail);
    }

    #[test]
    fn a_choice_renders_its_side_and_choosing_again_replaces_it() {
        let mut f = parse("f.txt", WITH_BASE).unwrap();
        let set = |f: &mut ConflictFile, s| {
            if let Part::Conflict(r) = &mut f.parts[1] {
                r.choice = s;
            }
        };
        set(&mut f, Some(Side::Ours));
        assert_eq!(render(&f), "a\nmine\nz\n");
        set(&mut f, Some(Side::Theirs));
        assert_eq!(render(&f), "a\nyours\nz\n");
        set(&mut f, None);
        assert_eq!(render(&f), WITH_BASE);
    }

    #[test]
    fn a_hand_built_region_gets_default_markers_and_empty_sides_render_nothing() {
        let r = Region { ours: vec!["x\n".into()], theirs: vec![], ..Region::default() };
        let f = ConflictFile { path: "f".into(), parts: vec![Part::Conflict(r)] };
        assert_eq!(render(&f), "<<<<<<< ours\nx\n=======\n>>>>>>> theirs\n");
        let again = parse("f", &render(&f)).unwrap();
        let Part::Conflict(r) = &again.parts[0] else { panic!("no region") };
        assert!(r.theirs.is_empty());
    }

    #[test]
    fn text_without_markers_or_with_broken_ones_is_refused() {
        assert_eq!(parse("f", "plain\n=======\ntext\n").unwrap_err(), "no conflict markers");
        assert_eq!(parse("f", "").unwrap_err(), "no conflict markers");
        assert!(parse("f", "<<<<<<< a\nx\n=======\ny\n").is_err());
        assert!(parse("f", "<<<<<<< a\n<<<<<<< b\n").is_err());
    }

    fn conflicted(name: &str) -> Option<PathBuf> {
        let r = repo(name)?;
        let w = |s: &str| std::fs::write(r.join("f.txt"), s).unwrap();
        w("one\ntwo\nthree\n");
        assert!(sh(&r, &["add", "f.txt"]) && sh(&r, &["commit", "-qm", "base"]));
        assert!(sh(&r, &["checkout", "-qb", "topic"]));
        w("one\nTWO topic\nthree\n");
        assert!(sh(&r, &["commit", "-qam", "topic"]));
        assert!(sh(&r, &["checkout", "-q", "main"]));
        w("one\nTWO main\nthree\n");
        assert!(sh(&r, &["commit", "-qam", "main"]));
        assert!(!sh(&r, &["merge", "--no-edit", "topic"]));
        Some(r)
    }

    #[test]
    fn mark_resolved_refuses_while_markers_remain_and_adds_the_file_after() {
        let Some(r) = conflicted("gc-resolve") else { return };
        assert_eq!(mark_resolved(&r, "f.txt").unwrap_err(), "1 conflict(s) left");
        let mut f = read(&r, "f.txt").unwrap();
        assert_eq!(f.regions(), 1);
        let Part::Conflict(c) = &mut f.parts[1] else { panic!("no region") };
        c.choice = Some(Side::Theirs);
        write(&r, &f).unwrap();
        assert_eq!(std::fs::read_to_string(r.join("f.txt")).unwrap(), "one\nTWO topic\nthree\n");
        assert_eq!(read(&r, "f.txt").unwrap_err(), "no conflict markers");
        mark_resolved(&r, "f.txt").unwrap();
        let out = run_git(&r, &["diff", "--name-only", "--diff-filter=U"], Instant::now() + GIT).unwrap();
        assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
        assert!(sh(&r, &["commit", "--no-edit", "-q"]));
    }

    #[test]
    fn paths_that_leave_the_repository_or_look_secret_are_refused() {
        let Some(r) = conflicted("gc-escape") else { return };
        let outside = r.parent().unwrap().join("outside.txt");
        std::fs::write(&outside, PLAIN).unwrap();
        std::fs::write(r.join(".env"), PLAIN).unwrap();
        for p in ["../outside.txt", "/etc/passwd", "sub/../../outside.txt", ".env", "", "id_rsa"] {
            assert!(read(&r, p).is_err(), "{p}");
            assert!(mark_resolved(&r, p).is_err(), "{p}");
            let f = ConflictFile { path: p.into(), parts: vec![Part::Same(vec!["x\n".into()])] };
            assert!(write(&r, &f).is_err(), "{p}");
        }
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), PLAIN);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, r.join("link.txt")).unwrap();
            assert_eq!(read(&r, "link.txt").unwrap_err(), "the path leaves the repository");
        }
    }

    #[test]
    fn the_keys_select_choose_and_report_what_the_screen_must_do() {
        let mut v = sample();
        assert_eq!(v.key("o", false, 14), ConflictKey::Chose);
        assert_eq!(v.file().parts[1], {
            let Part::Conflict(r) = &v.file().parts[1] else { panic!("no region") };
            Part::Conflict(r.clone())
        });
        let choice = |v: &ConflictView, i: usize| match &v.file().parts[i] {
            Part::Conflict(r) => r.choice,
            Part::Same(_) => None,
        };
        assert_eq!(choice(&v, 1), Some(Side::Ours));
        assert_eq!(v.key("t", false, 14), ConflictKey::Chose);
        assert_eq!(choice(&v, 1), Some(Side::Theirs));
        assert_eq!(v.key("]", false, 14), ConflictKey::Stay);
        assert_eq!(v.key("o", false, 14), ConflictKey::Chose);
        assert_eq!(choice(&v, 3), Some(Side::Ours));
        assert_eq!(v.key("]", false, 14), ConflictKey::Stay);
        assert_eq!(v.key("[", false, 14), ConflictKey::Stay);
        assert_eq!(v.key("[", false, 14), ConflictKey::Stay);
        assert_eq!(v.key("t", false, 14), ConflictKey::Chose);
        assert_eq!(choice(&v, 1), Some(Side::Theirs));
        assert_eq!(v.key("a", false, 14), ConflictKey::Resolve);
        assert_eq!(v.key("e", false, 14), ConflictKey::Edit);
        assert_eq!(v.key("escape", false, 14), ConflictKey::Close);
        assert_eq!(v.key("q", false, 14), ConflictKey::Close);
        for k in ["j", "k", "space", "b", "g", "x"] {
            assert_eq!(v.key(k, false, 14), ConflictKey::Stay);
        }
        assert_eq!(v.key("g", true, 14), ConflictKey::Stay);
    }

    #[test]
    fn scrolling_moves_by_lines_and_pages_and_stops_at_the_ends() {
        let mut v = sample();
        let _ = rows(&v, 120, 8);
        v.key("j", false, 8);
        assert_eq!(v.scroll, 1);
        v.key("k", false, 8);
        v.key("k", false, 8);
        assert_eq!(v.scroll, 0);
        v.key("space", false, 8);
        assert_eq!(v.scroll, 6);
        v.key("g", true, 8);
        let (lines, _) = v.layout(120);
        assert_eq!(v.scroll, lines.len() - 6);
        v.key("space", false, 8);
        assert_eq!(v.scroll, lines.len() - 6);
        v.key("g", false, 8);
        assert_eq!(v.scroll, 0);
        v.key("]", false, 8);
        assert!(v.scroll > 0);
    }

    #[test]
    fn the_wide_view_puts_ours_left_and_theirs_right_and_marks_the_selection() {
        let v = sample();
        let g = rows(&v, 120, 24);
        assert_eq!(text(&g[0]).trim(), "src/config.rs · conflict 1 of 2 · ours | theirs");
        let all: Vec<String> = g.iter().map(|r| text(r)).collect();
        let head = all.iter().find(|l| l.contains("conflict 1 of 2") && l.contains('›')).unwrap();
        assert!(head.find("› ours").unwrap() < head.find("theirs").unwrap(), "{head}");
        let pair = all.iter().find(|l| l.contains("let width = 80;")).unwrap();
        assert!(pair.find("let width = 80;").unwrap() < pair.find('│').unwrap());
        assert!(pair.find('│').unwrap() < pair.find("let width = 120;").unwrap());
        let second = all.iter().find(|l| l.contains("conflict 2 of 2")).unwrap();
        assert!(second.contains("theirs ✓") && !second.contains('›'), "{second}");
        assert!(all.iter().any(|l| l.contains("fifth")) && !all.iter().any(|l| l.contains("second")));
        assert!(text(&g[23]).contains("]/[ conflict · o: ours · t: theirs · a: mark resolved · e: edit in a tab"));
        let strong = g.iter().flatten().filter(|c| c.fg == Some(greys().strong) && (c.text == "›")).count();
        assert_eq!(strong, 1);
    }

    #[test]
    fn a_chosen_region_shows_its_choice_and_dims_the_other_side() {
        let v = sample();
        let g = rows(&v, 120, 24);
        let theirs_row = g.iter().find(|r| text(r).contains("named = \"theirs\"")).unwrap();
        let t = text(theirs_row);
        let (l, r) = (t.find("named = \"ours\"").unwrap(), t.find("named = \"theirs\"").unwrap());
        assert_eq!(theirs_row[l].fg, Some(greys().dim));
        assert_eq!(theirs_row[r].fg, Some(greys().normal));
    }

    #[test]
    fn a_note_replaces_the_keys_line() {
        let mut v = sample();
        v.set_note(Some("saved".into()));
        assert!(text(&rows(&v, 120, 14)[13]).contains("saved"));
        v.set_note(None);
        assert!(text(&rows(&v, 120, 14)[13]).contains("esc: back"));
    }

    #[test]
    fn a_narrow_view_stacks_ours_over_theirs() {
        let v = sample();
        let g = rows(&v, 50, 24);
        let all: Vec<String> = g.iter().skip(1).map(|r| text(r)).collect();
        let at = |s: &str| all.iter().position(|l| l.contains(s)).unwrap();
        assert!(at("ours") < at("let width = 80;"));
        assert!(at("let width = 80;") < at("theirs"));
        assert!(at("theirs") < at("let width = 120;"));
        assert!(!all.iter().any(|l| l.contains('│')));
    }

    #[test]
    fn drawing_uses_greys_only_and_stays_inside_the_rectangle() {
        let g = greys();
        let v = sample();
        let sentinel = Cell { text: "#".into(), ..Default::default() };
        for (x, w, h) in [(0, 120, 14), (5, 50, 20), (3, 80, 6)] {
            let mut grid = vec![vec![sentinel.clone(); 130]; 24];
            v.draw(&mut grid, Rect { x, y: 2, w, h }, g);
            let greys = [g.bg, g.bar, g.dim, g.normal, g.strong];
            for (y, row) in grid.iter().enumerate() {
                for (cx, c) in row.iter().enumerate() {
                    let in_area = (2..2 + h).contains(&y) && (x..x + w).contains(&cx);
                    if in_area {
                        assert!(
                            c.fg.is_none_or(|f| greys.contains(&f)) && c.bg.is_none_or(|b| greys.contains(&b)),
                            "{c:?}"
                        );
                    } else {
                        assert_eq!(c, &sentinel, "({cx},{y})");
                    }
                }
            }
        }
        let mut tiny = vec![vec![sentinel.clone(); 8]; 2];
        v.draw(&mut tiny, Rect { x: 0, y: 0, w: 8, h: 2 }, g);
        assert!(tiny.iter().flatten().all(|c| c == &sentinel));
    }

    #[test]
    fn the_sample_is_a_two_region_file_for_the_reference_frame() {
        let v = sample();
        assert_eq!(v.file().regions(), 2);
        assert_eq!(v.file().parts.iter().filter(|p| matches!(p, Part::Conflict(r) if r.choice.is_none())).count(), 1);
        assert!(text(&rows(&v, 120, 14)[2]).contains("third"));
    }

    #[test]
    fn markers_out_of_order_or_unclosed_are_malformed() {
        let cases = [
            "a\n<<<<<<< H\nx\n=======\ny\n=======\nz\n>>>>>>> t\n",
            "a\n<<<<<<< H\nx\n||||||| b\no\n||||||| b\n=======\ny\n>>>>>>> t\n",
            "a\n<<<<<<< H\nx\n>>>>>>> t\n=======\ny\n",
            "a\n<<<<<<< H\nx\n=======\ny\n||||||| b\n>>>>>>> t\n",
            "a\n<<<<<<< H\nx\n<<<<<<< H\ny\n=======\nz\n>>>>>>> t\n",
            "a\n<<<<<<< H\nx\n=======\ny\n",
            "a\n<<<<<<< H\nx\n",
            "a\n<<<<<<< H\nx\n||||||| b\no\n>>>>>>> t\n",
        ];
        for c in cases {
            assert_eq!(parse("f.txt", c).unwrap_err(), "malformed conflict markers", "{c:?}");
        }
    }

    #[test]
    fn a_leftover_marker_of_any_kind_refuses_mark_resolved() {
        let Some(r) = conflicted("gc-leftover") else { return };
        for (text, why) in [
            ("one\n=======\nthree\n", "a conflict marker is left"),
            ("one\n>>>>>>> topic\nthree\n", "a conflict marker is left"),
            ("one\n||||||| base\nthree\n", "a conflict marker is left"),
        ] {
            std::fs::write(r.join("f.txt"), text).unwrap();
            assert_eq!(mark_resolved(&r, "f.txt").unwrap_err(), why, "{text:?}");
        }
        std::fs::write(r.join("f.txt"), "one\nok\nthree\n").unwrap();
        assert!(mark_resolved(&r, "f.txt").is_ok());
    }

    #[test]
    fn write_replaces_the_file_keeping_its_mode_and_leaves_no_temporary_file() {
        let Some(r) = conflicted("gc-atomic") else { return };
        let mut f = read(&r, "f.txt").unwrap();
        let Part::Conflict(c) = &mut f.parts[1] else { panic!("no region") };
        c.choice = Some(Side::Ours);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(r.join("f.txt"), std::fs::Permissions::from_mode(0o640)).unwrap();
        }
        write(&r, &f).unwrap();
        assert!(std::fs::read_to_string(r.join("f.txt")).unwrap().contains("TWO main"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(r.join("f.txt")).unwrap().permissions().mode() & 0o777, 0o640);
        }
        let stray: Vec<_> = std::fs::read_dir(&r)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(stray.is_empty());
    }

    fn with_base() -> ConflictView {
        let t = "top\n<<<<<<< HEAD\nmine\n||||||| merged common ancestors\nthe old text\n=======\nyours\n>>>>>>> topic\nend\n";
        ConflictView::new(parse("f.txt", t).unwrap())
    }

    #[test]
    fn b_toggles_the_base_and_says_so_when_the_file_has_none() {
        let mut v = with_base();
        let _ = rows(&v, 120, 14);
        assert!(!text(&rows(&v, 120, 14)[1]).contains("base"));
        assert_eq!(v.key("b", false, 14), ConflictKey::Stay);
        assert!(v.base);
        let r = rows(&v, 120, 14);
        assert!(text(&r[0]).contains("ours | theirs | base"), "{}", text(&r[0]));
        assert!(r.iter().any(|row| text(row).contains("the old text")));
        assert!(text(&r[13]).contains("b: base"));
        v.key("b", false, 14);
        assert!(!v.base);
        assert!(!rows(&v, 120, 14).iter().any(|row| text(row).contains("the old text")));
        let mut none = sample();
        none.key("b", false, 14);
        assert!(!none.base);
        let r = rows(&none, 120, 14);
        assert!(text(&r[13]).contains("no base in this file (merge.conflictStyle diff3 writes one)"));
    }

    #[test]
    fn the_base_is_drawn_wide_and_narrow_in_greys_only() {
        let g = greys();
        let mut v = with_base();
        v.key("b", false, 14);
        for w in [120, 80, 60, 59, 40] {
            let r = rows(&v, w, 14);
            assert!(r.iter().any(|row| text(row).contains("the old text")), "{w}");
            assert!(r.iter().all(|row| row.len() == w));
            let ok = [g.bg, g.bar, g.dim, g.normal, g.strong];
            for c in r.iter().flatten() {
                assert!(c.fg.is_none_or(|f| ok.contains(&f)) && c.bg.is_none_or(|b| ok.contains(&b)), "{c:?}");
            }
        }
        let narrow = rows(&v, 50, 14);
        assert!(narrow.iter().any(|row| text(row).trim() == "base"));
    }
}

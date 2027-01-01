use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use haetty_core::Snapshot;

use super::{UserEvent, Win};
use crate::bashdiff::Reader;
use crate::inline_diff::{self, Drawn, Patch};
use crate::panes::TabId;
use crate::selection::{self, Point};
use crate::ui;
use haetty_core::TextRow;

const BUDGET: Duration = Duration::from_millis(1);
const SETTLE: Duration = Duration::from_millis(400);
const TRIES: u8 = 4;

pub(super) struct Inline {
    key: u64,
    blocks: Vec<(inline_diff::Found, Patch)>,
    pub drawn: Vec<Drawn>,
}

#[derive(Default)]
pub(super) struct TabPatches {
    pub gen: u64,
    pub list: Vec<Patch>,
    pub off: std::collections::HashSet<(String, usize)>,
    edits: Vec<Patch>,
    bash: Vec<Patch>,
    bash_gen: u64,
    reader: Option<Box<Reader>>,
    reading: bool,
    tries: u8,
}

impl TabPatches {
    fn join(&mut self) {
        self.list = self.edits.iter().chain(&self.bash).cloned().collect();
    }
}

#[derive(Debug)]
pub struct BashRead {
    uid: TabId,
    reader: Box<Reader>,
    changed: bool,
}

impl Win {
    fn inline_fetch(&mut self) {
        let i = self.active;
        let Some(gen) = self.tabs[i].claude.as_ref().map(|c| c.patch_gen) else { return };
        if gen == self.tabs[i].patches.gen {
            return;
        }
        let Some(c) = self.client_of(i) else { return };
        if let Ok((gen, list)) = c.patches(&self.tabs[i].session.id) {
            let p = &mut self.tabs[i].patches;
            p.gen = gen;
            p.edits = list.iter().map(Patch::from_wire).collect();
            p.join();
        }
    }

    fn inline_key(&self, s: &Snapshot) -> u64 {
        let t = self.tab();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (s.cols, s.rows, t.patches.gen, t.patches.bash_gen, t.patches.off.len(), self.cfg.inline_min_cols).hash(&mut h);
        t.session.id.hash(&mut h);
        for c in &s.cells {
            c.text.hash(&mut h);
            c.bg.map(|b| (b.r, b.g, b.b)).hash(&mut h);
        }
        for (id, k) in &t.patches.off {
            (id, k).hash(&mut h);
        }
        h.finish()
    }

    pub(super) fn inline_update(&mut self) {
        let on = self.cfg.inline_split && self.tab().claude.is_some();
        if !on {
            return self.inline_off();
        }
        self.inline_fetch();
        let Some(s) = self.tab().snap.as_ref() else { return self.inline_off() };
        if s.cols < self.cfg.inline_min_cols {
            return self.inline_off();
        }
        let key = self.inline_key(s);
        if self.inline.as_ref().is_some_and(|c| c.key == key) {
            return;
        }
        let t0 = Instant::now();
        let t = self.tab();
        let blocks = inline_diff::candidates(s);
        let seen = blocks.len();
        let all = inline_diff::find_in(blocks, &t.patches.list);
        let unknown = seen > all.len();
        let found: Vec<_> = all
            .into_iter()
            .filter(|f| !t.patches.off.contains(&(t.patches.list[f.patch].id.clone(), f.hunk)))
            .filter_map(|f| inline_diff::layout(s, &f, &t.patches.list[f.patch]).map(|d| (f, d)))
            .collect();
        if t0.elapsed() > BUDGET || found.is_empty() {
            if self.inline.as_ref().is_some_and(|c| !c.drawn.is_empty()) {
                log::debug!("inline diff: 0 block(s) redrawn");
            }
            if t0.elapsed() > BUDGET {
                log::debug!("inline diff: over the frame budget ({} us)", t0.elapsed().as_micros());
            }
            self.inline = Some(Inline { key, blocks: vec![], drawn: vec![] });
            self.bash_look(unknown);
            return;
        }
        log::trace!("inline diff: {} block(s) in {} us", found.len(), t0.elapsed().as_micros());
        if self.inline.as_ref().is_none_or(|c| c.drawn.len() != found.len()) {
            log::debug!("inline diff: {} block(s) redrawn", found.len());
        }
        let list = &t.patches.list;
        let blocks = found.iter().map(|(f, _)| (f.clone(), list[f.patch].clone())).collect();
        let drawn = found.into_iter().map(|(_, d)| d).collect();
        self.inline = Some(Inline { key, blocks, drawn });
        self.bash_look(unknown);
    }

    fn bash_look(&mut self, unknown: bool) {
        if !unknown {
            return;
        }
        let i = self.active;
        self.tabs[i].patches.tries = 0;
        self.bash_read(i);
    }

    fn bash_read(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        if t.remote.is_some() || t.patches.reading {
            return;
        }
        let Some(path) = t.claude.as_ref().map(|c| c.transcript.as_str()).filter(|p| !p.is_empty()) else { return };
        let path = std::path::PathBuf::from(path);
        let reader = match t.patches.reader.take() {
            Some(r) if r.path() == path => r,
            _ => Box::new(Reader::new(path)),
        };
        t.patches.tries += 1;
        t.patches.reading = true;
        let (uid, proxy) = (t.uid, self.proxy.clone());
        let spawned = std::thread::Builder::new().name("haetty-bash-edits".into()).spawn(move || {
            let mut reader = reader;
            std::thread::sleep(SETTLE);
            let changed = reader.read();
            let _ = proxy.send_event(UserEvent::BashEdits(BashRead { uid, reader, changed }));
        });
        if spawned.is_err() {
            self.tabs[i].patches.reading = false;
        }
    }

    pub(super) fn bash_got(&mut self, read: BashRead) {
        let Some(i) = self.tabs.iter().position(|t| t.uid == read.uid) else { return };
        let p = &mut self.tabs[i].patches;
        p.reading = false;
        if read.changed {
            p.bash = read.reader.list().map(Patch::from_wire).collect();
            p.bash_gen += 1;
            p.join();
        }
        p.reader = Some(read.reader);
        if i != self.active {
            return;
        }
        if read.changed {
            self.recompose();
        } else if self.tabs[i].patches.tries < TRIES {
            self.bash_read(i);
        }
    }

    fn inline_off(&mut self) {
        if self.inline.take().is_some_and(|c| !c.drawn.is_empty()) {
            log::debug!("inline diff: 0 block(s) redrawn");
        }
    }

    pub(super) fn inline_paint(&self, frame: &mut Snapshot) {
        let Some(c) = self.inline.as_ref().filter(|c| !c.drawn.is_empty()) else { return };
        if self.overlay_open() || self.palette.is_some() || self.settings_panel.is_some() {
            return;
        }
        let Some(s) = self.tab().snap.as_ref() else { return };
        let Some(at) = self.focused_body().filter(|_| !self.focused_empty()) else { return };
        let g = ui::Greys::new(s.default_fg, s.default_bg, &self.theme.palette);
        for ((f, p), d) in c.blocks.iter().zip(&c.drawn) {
            if at.x == 0 {
                inline_diff::paint(frame, at.y, d, f, p, g);
                continue;
            }
            let mut d = d.clone();
            d.x0 += at.x;
            d.x1 += at.x;
            d.mark = d.mark.map(|(x, y)| (x + at.x, y));
            inline_diff::paint(frame, at.y, &d, f, p, g);
        }
    }

    pub(super) fn inline_click(&mut self, x: u16, y: u16) -> bool {
        let Some(c) = self.inline.as_ref() else { return false };
        if let Some(d) = c.drawn.iter().find(|d| d.mark == Some((x, y))) {
            let key = (d.id.clone(), d.hunk);
            let i = self.active;
            self.tabs[i].patches.off.insert(key);
            self.recompose();
            return true;
        }
        if let Some(d) = c.drawn.iter().find(|d| d.file.is_some_and(|(fy, a, b)| fy == y && x >= a && x < b)) {
            let path = d.path.clone();
            self.open_file_diff(&path);
            return true;
        }
        false
    }

    pub(super) fn inline_copy(&self, b: (Point, Point), rect: bool, top: u64, rows: &[TextRow]) -> Option<String> {
        let c = self.inline.as_ref()?;
        let r0 = u16::try_from(b.0.row.checked_sub(top)?).ok()?;
        let r1 = u16::try_from(b.1.row.checked_sub(top)?).ok()?;
        let block = |y: u16| c.drawn.iter().find(|d| y >= d.y0 && y < d.y1);
        if !(r0..=r1).any(|y| block(y).is_some()) {
            return None;
        }
        let x = if block(r0).is_some() { b.0.col } else { b.1.col };
        let mut out = vec![];
        for y in r0..=r1 {
            if let Some(d) = block(y) {
                let (l, r) = d.lines.get((y - d.y0) as usize)?;
                if let Some(t) = if x < d.x0 + d.half { l } else { r } {
                    out.push(t.clone());
                }
                continue;
            }
            let n = top + y as u64;
            let s = Point { row: n, col: if n == b.0.row || rect { b.0.col } else { 0 } };
            let e = Point { row: n, col: if n == b.1.row || rect { b.1.col } else { u16::MAX } };
            out.push(selection::text((s, e), rect, top, rows));
        }
        Some(out.join("\n"))
    }
}

impl Win {
    pub(super) fn inline_press(&mut self) -> bool {
        let ((col, row), inside) = self.pointer_cell();
        if !inside || self.overlay_open() || self.palette.is_some() || self.settings_panel.is_some() {
            return false;
        }
        let (x, top, _, _) = self.term_area();
        self.inline_click(col - x, row - top)
    }
}

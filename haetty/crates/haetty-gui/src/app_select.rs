use std::sync::Arc;
use std::time::{Duration, Instant};

use haetty_core::{CellFlags, ScrollTo, Snapshot, TextRow};
use haetty_proto::paths::Endpoint;
use haetty_proto::{Client, Role};
use winit::event_loop::EventLoopProxy;

use crate::bridges::Link;
use crate::config::{CopyOnSelect, SelectionEsc};
use crate::panes::TabId;
use crate::selection::{self, Point, Rows, Selection, Unit};

use super::{Tab, UserEvent, Win};

const MULTI_CLICK: Duration = Duration::from_millis(400);
const AUTOSCROLL: Duration = Duration::from_millis(50);
pub(super) const COPY_LIMIT: usize = 16 << 20;
const ROWS_AT_ONCE: u32 = 2000;
const ONE_ANSWER: Duration = Duration::from_secs(10);
const WHOLE_COPY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Clipboard,
    Primary,
    Both,
}

const HAS_PRIMARY: bool = cfg!(not(windows));

pub(super) fn select_target(mode: CopyOnSelect, has_primary: bool) -> Option<Target> {
    match (mode, has_primary) {
        (CopyOnSelect::Off, _) => None,
        (CopyOnSelect::Primary, true) => Some(Target::Primary),
        (CopyOnSelect::Both, true) => Some(Target::Both),
        (CopyOnSelect::Primary | CopyOnSelect::Both, false) => Some(Target::Clipboard),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Over {
    Term { tab: TabId, session: String, cols: u16, alt: bool },
    Overlay,
}

#[derive(Clone, Debug)]
pub(super) struct Sel {
    pub over: Over,
    pub sel: Selection,
    pub dragging: bool,
    seen: Vec<(u64, String)>,
    bounds: (Point, Point),
    span: (u16, u16),
}

struct ScreenRows<'a> {
    snap: &'a Snapshot,
    top: u64,
    client: &'a Client,
    session: &'a str,
    cache: Vec<(u64, Option<TextRow>)>,
}

impl Rows for ScreenRows<'_> {
    fn row(&mut self, n: u64) -> Option<TextRow> {
        if n >= self.top && n < self.top + self.snap.rows as u64 {
            return Some(self.snap.text_row((n - self.top) as u16));
        }
        if let Some((_, r)) = self.cache.iter().find(|(k, _)| *k == n) {
            return r.clone();
        }
        let r =
            self.client.rows(self.session, n, 1).ok().filter(|r| r.first == n).and_then(|r| r.rows.into_iter().next());
        self.cache.push((n, r.clone()));
        r
    }
}

struct DrawnRows<'a>(&'a Snapshot, (u16, u16));

fn drawn_row(frame: &Snapshot, y: u16, span: (u16, u16)) -> TextRow {
    let mut r = frame.text_row(y);
    let end = (span.1 as usize).min(r.cells.len());
    r.cells = r.cells.drain(..end).skip(span.0 as usize).collect();
    TextRow { wrapped: false, ..r }
}

impl Rows for DrawnRows<'_> {
    fn row(&mut self, n: u64) -> Option<TextRow> {
        u16::try_from(n).ok().filter(|&y| y < self.0.rows).map(|y| drawn_row(self.0, y, self.1))
    }
}

fn over_of(tab: &Tab) -> Over {
    let s = tab.snap.as_ref();
    Over::Term {
        tab: tab.uid,
        session: tab.session.id.clone(),
        cols: s.map_or(0, |s| s.cols),
        alt: s.is_some_and(|s| s.modes.alt_screen),
    }
}

fn selected_tab(tabs: &[Tab], over: &Over) -> Option<usize> {
    let Over::Term { tab, session, .. } = over else { return None };
    tabs.iter().position(|t| t.uid == *tab && t.session.id == *session)
}

fn top_of(s: &Snapshot) -> u64 {
    s.scrollbar.dropped + s.scrollbar.offset
}

impl Win {
    pub(super) fn term_area(&self) -> (u16, u16, u16, u16) {
        let b = self.focused_body().unwrap_or_default();
        let rows = if self.focused_empty() { 0 } else { self.tab().snap.as_ref().map_or(0, |s| s.rows) };
        let rows = if self.panes.is_split() { rows.min(b.rows) } else { rows };
        (b.x, b.y, rows, b.cols)
    }

    pub(super) fn pointer_cell(&self) -> ((u16, u16), bool) {
        let (col, row) = self.pointer();
        let (x, top, rows, cols) = self.term_area();
        let (_, y) = self.layout.grid_px(self.origin(), self.mouse.x, self.mouse.y);
        let inside = y >= 0.0 && row >= top && row < top + rows && col >= x && col < x + cols;
        ((col, row), inside)
    }

    fn sel_tab(&self) -> Option<usize> {
        selected_tab(&self.tabs, &self.sel.as_ref()?.over)
    }

    fn sel_snap(&self) -> Option<&Snapshot> {
        self.tabs.get(self.sel_tab()?)?.snap.as_ref()
    }

    pub(super) fn overlay_open(&self) -> bool {
        (self.diff.is_some() && !self.dock_open()) || self.over_terminal()
    }

    fn word_chars(&self) -> String {
        self.cfg.selection_word_chars.clone()
    }

    pub(super) fn select_press(&mut self, b: haetty_core::MouseButton) -> bool {
        use haetty_core::MouseButton as B;
        let ((col, row), inside) = self.pointer_cell();
        if !inside || self.palette.is_some() || self.settings_panel.is_some() {
            return false;
        }
        let bypass = self.mods.shift_key();
        let overlay = self.overlay_open();
        if !overlay && self.mouse_tracking() && !bypass {
            if b == B::Left {
                self.clear_selection();
            }
            return false;
        }
        match b {
            B::Middle if !overlay => {
                self.paste_primary();
                true
            }
            B::Left => {
                let count = self.click_count(col, row);
                let unit = match count {
                    2 => Unit::Word,
                    3 => Unit::Line,
                    _ => Unit::Cell,
                };
                let rect = self.mods.alt_key();
                let extend = bypass && count == 1 && self.sel.as_ref().is_some_and(|s| s.over == self.over_now());
                if overlay {
                    self.start_overlay(col, row, unit, rect, extend);
                } else {
                    self.start_term(col, row, unit, rect, extend);
                }
                true
            }
            _ => false,
        }
    }

    fn over_now(&self) -> Over {
        if self.overlay_open() {
            return Over::Overlay;
        }
        over_of(self.tab())
    }

    fn click_count(&mut self, col: u16, row: u16) -> u8 {
        let now = Instant::now();
        let n = match self.last_click {
            Some((t, at, n)) if at == (col, row) && now.duration_since(t) <= MULTI_CLICK => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((now, (col, row), n));
        n
    }

    fn term_point(&self, col: u16, row: u16) -> Option<Point> {
        let s = self.tab().snap.as_ref()?;
        let (x, top, _, _) = self.term_area();
        let y = row.checked_sub(top)?.min(s.rows.saturating_sub(1));
        Some(Point { row: top_of(s) + y as u64, col: col.saturating_sub(x).min(s.cols.saturating_sub(1)) })
    }

    fn start_term(&mut self, col: u16, row: u16, unit: Unit, rect: bool, extend: bool) {
        let Some(at) = self.term_point(col, row) else { return };
        if extend {
            if let Some(s) = self.sel.as_mut() {
                s.sel.extend(at);
                s.dragging = true;
                self.sel_changed();
                return;
            }
        }
        let wc = self.word_chars();
        let Some(snap) = self.tab().snap.as_ref() else { return };
        let mut src = ScreenRows {
            snap,
            top: top_of(snap),
            client: self.client_of(self.active).unwrap_or(&self.client),
            session: &self.tab().session.id,
            cache: vec![],
        };
        let sel = Selection::new(at, unit, rect, &mut src, &wc);
        self.sel =
            Some(Sel { over: self.over_now(), bounds: (at, at), sel, dragging: true, seen: vec![], span: (0, 0) });
        self.sel_changed();
    }

    fn start_overlay(&mut self, col: u16, row: u16, unit: Unit, rect: bool, extend: bool) {
        let span = self.overlay_span();
        let at = Point { row: row as u64, col: col.clamp(span.0, span.1.saturating_sub(1).max(span.0)) - span.0 };
        if extend {
            if let Some(s) = self.sel.as_mut() {
                s.sel.extend(at);
                s.dragging = true;
                self.sel_changed();
                return;
            }
        }
        let wc = self.word_chars();
        let Some(drawn) = self.composed.as_ref() else { return };
        let sel = Selection::new(at, unit, rect, &mut DrawnRows(drawn, span), &wc);
        self.sel = Some(Sel { over: Over::Overlay, bounds: (at, at), sel, dragging: true, seen: vec![], span });
        self.sel_changed();
    }

    pub(super) fn select_motion(&mut self) -> bool {
        if !self.sel.as_ref().is_some_and(|s| s.dragging) {
            return false;
        }
        if self.drop_stale_selection() {
            return false;
        }
        let (col, row) = self.pointer();
        let (x, top, rows, cols) = self.term_area();
        let (_, py) = self.layout.grid_px(self.origin(), self.mouse.x, self.mouse.y);
        let term = matches!(self.sel.as_ref().map(|s| &s.over), Some(Over::Term { .. }));
        let last = (top + rows).saturating_sub(1).max(top);
        if term {
            let col = col.clamp(x, (x + cols).saturating_sub(1).max(x));
            let above = py < (top as u32 * self.layout.cell.height) as f32;
            let below = row >= top + rows;
            self.sel_scroll = (above || below).then(|| self.sel_scroll.unwrap_or_else(Instant::now));
            if let Some(at) = self.term_point(col, row.clamp(top, last)) {
                if let Some(s) = self.sel.as_mut() {
                    s.sel.extend(at);
                }
            }
        } else if let Some(s) = self.sel.as_mut() {
            let (a, b) = s.span;
            let col = col.clamp(a, b.saturating_sub(1).max(a)) - a;
            s.sel.extend(Point { row: row.clamp(top, last) as u64, col });
        }
        self.sel_changed();
        true
    }

    pub(super) fn select_release(&mut self) -> bool {
        let Some(s) = self.sel.as_mut().filter(|s| s.dragging) else { return false };
        s.dragging = false;
        self.sel_scroll = None;
        if s.sel.is_empty() {
            self.clear_selection();
            return true;
        }
        if let Some(to) = select_target(self.cfg.copy_on_select, HAS_PRIMARY) {
            self.copy_selection(to);
        }
        true
    }

    pub(super) fn select_tick(&mut self, now: Instant) -> Option<Instant> {
        let since = self.sel_scroll?;
        if self.drop_stale_selection() {
            return None;
        }
        if now.duration_since(since) < AUTOSCROLL {
            return Some(since + AUTOSCROLL);
        }
        let (_, py) = self.layout.grid_px(self.origin(), self.mouse.x, self.mouse.y);
        let (_, top, _, _) = self.term_area();
        let up = py < (top as u32 * self.layout.cell.height) as f32;
        if let Some(h) = self.tab().input_handle() {
            h.scroll(ScrollTo::Delta(if up { -1 } else { 1 }));
        }
        self.sel_scroll = Some(now);
        Some(now + AUTOSCROLL)
    }

    pub(super) fn drop_stale_selection(&mut self) -> bool {
        let Some(s) = self.sel.as_ref() else { return false };
        let stale = match s.over {
            Over::Term { .. } => self.focused_empty() || self.sel_tab() != Some(self.active),
            Over::Overlay => false,
        };
        if stale {
            self.sel = None;
            self.sel_scroll = None;
            self.recompose();
        }
        stale
    }

    pub(super) fn clear_selection(&mut self) {
        if self.sel.take().is_some() {
            self.sel_scroll = None;
            self.recompose();
        }
    }

    fn sel_changed(&mut self) {
        if let Some(s) = self.sel.as_mut() {
            s.seen.clear();
        }
        self.rebound();
        self.remember_rows();
        self.recompose();
    }

    fn rebound(&mut self) {
        let wc = self.word_chars();
        let Some(s) = self.sel.as_ref() else { return };
        let b = match &s.over {
            Over::Overlay => match self.composed.as_ref() {
                Some(frame) => s.sel.bounds(&mut DrawnRows(frame, s.span), &wc),
                None => return,
            },
            Over::Term { session, .. } => {
                let Some(i) = self.sel_tab() else { return };
                let Some(snap) = self.tabs[i].snap.as_ref() else { return };
                let client = self.client_of(i).unwrap_or(&self.client);
                let mut src = ScreenRows { snap, top: top_of(snap), client, session, cache: vec![] };
                s.sel.bounds(&mut src, &wc)
            }
        };
        if let Some(s) = self.sel.as_mut() {
            s.bounds = b;
        }
    }

    pub(super) fn select_follow(&mut self) {
        if self.sel.as_ref().is_some_and(|s| s.over == Over::Overlay) && !self.overlay_open() {
            self.sel = None;
        }
        let Some(s) = self.sel.as_ref() else { return };
        let Over::Term { cols, alt, .. } = &s.over else { return };
        let Some(snap) = self.sel_tab().filter(|&i| i == self.active).and_then(|i| self.tabs[i].snap.as_ref()) else {
            self.sel = None;
            return;
        };
        if *cols != snap.cols || *alt != snap.modes.alt_screen {
            self.sel = None;
            return;
        }
        let top = top_of(snap);
        let dropped = snap.scrollbar.dropped;
        let changed = s
            .seen
            .iter()
            .any(|(n, text)| *n >= top && *n < top + snap.rows as u64 && snap.row_text((*n - top) as u16) != *text);
        let dragging = s.dragging;
        let Some(s) = self.sel.as_mut() else { return };
        if changed || !s.sel.drop_before(dropped) {
            self.sel = None;
            self.sel_scroll = None;
            return;
        }
        if dragging {
            let (col, row) = self.pointer();
            let (x, t, rows, cols) = self.term_area();
            let row = row.clamp(t, (t + rows).saturating_sub(1).max(t));
            if let Some(at) = self.term_point(col.clamp(x, (x + cols).saturating_sub(1).max(x)), row) {
                if let Some(s) = self.sel.as_mut() {
                    s.sel.extend(at);
                }
            }
        }
        self.rebound();
        self.remember_rows();
    }

    fn remember_rows(&mut self) {
        let Some(i) = self.sel_tab() else { return };
        let Some(snap) = self.tabs[i].snap.as_ref() else { return };
        let top = top_of(snap);
        let Some(s) = self.sel.as_mut() else { return };
        if s.over == Over::Overlay {
            return;
        }
        let (lo, hi) = s.sel.rows();
        s.seen = (lo.max(top)..=hi.min(top + snap.rows as u64).saturating_sub(0))
            .filter(|n| *n < top + snap.rows as u64)
            .map(|n| (n, snap.row_text((n - top) as u16)))
            .collect();
    }

    pub(super) fn mark_selection(&self, frame: &mut Snapshot) {
        let Some(s) = self.sel.as_ref() else { return };
        let b = s.bounds;
        match &s.over {
            Over::Term { .. } => {
                let Some(snap) = self.sel_snap() else { return };
                let top = top_of(snap);
                let (px, t, rows, cols) = self.term_area();
                for y in 0..rows {
                    let n = top + y as u64;
                    if n < b.0.row || n > b.1.row {
                        continue;
                    }
                    for x in 0..cols.min(snap.cols) {
                        if selection::contains(b, s.sel.rect, Point { row: n, col: x }) {
                            mark(frame, px + x, t + y, false);
                        }
                    }
                }
            }
            Over::Overlay if !self.overlay_open() => {}
            Over::Overlay => {
                let (a, e) = (s.span.0, s.span.1.min(frame.cols));
                for y in b.0.row..=b.1.row.min(frame.rows.saturating_sub(1) as u64) {
                    for x in 0..e.saturating_sub(a) {
                        if selection::contains(b, s.sel.rect, Point { row: y, col: x }) {
                            mark(frame, a + x, y as u16, true);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn copy_selection(&mut self, to: Target) {
        let Some(s) = self.sel.as_ref() else { return };
        let b = s.bounds;
        match &s.over {
            Over::Overlay => {
                let Some(frame) = self.composed.as_ref() else { return };
                let rows: Vec<TextRow> = (0..frame.rows).map(|y| drawn_row(frame, y, s.span)).collect();
                let text = selection::text(b, s.sel.rect, 0, &rows);
                self.put(to, text, None);
            }
            Over::Term { session, .. } => {
                let Some(snap) = self.sel_snap() else { return };
                let top = top_of(snap);
                let rect = s.sel.rect;
                if b.0.row >= top && b.1.row < top + snap.rows as u64 {
                    let rows: Vec<TextRow> = (0..snap.rows).map(|y| snap.text_row(y)).collect();
                    let text =
                        self.inline_copy(b, rect, top, &rows).unwrap_or_else(|| selection::text(b, rect, top, &rows));
                    let part = if text.len() > COPY_LIMIT { Part::First } else { Part::Whole };
                    self.put(to, cap(text), part.hint(""));
                    return;
                }
                let (session, proxy) = (session.clone(), self.proxy.clone());
                let Some(tab) = self.sel_tab().map(|i| &self.tabs[i]) else { return };
                match copy_client(tab, &self.links) {
                    Ok(client) => {
                        let from = tab.remote.as_ref().map_or("haetty's daemon", |r| crate::hosts::short(&r.host));
                        let from = from.to_string();
                        std::thread::Builder::new()
                            .name("copy".into())
                            .spawn(move || copy_in_background(client, session, b, rect, to, from, proxy))
                            .map_err(|e| log::warn!("copy thread: {e}"))
                            .ok();
                    }
                    Err(e) => self.show_hint(e),
                }
            }
        }
    }

    pub(super) fn put(&mut self, to: Target, text: String, hint: Option<String>) {
        log::debug!("copied {} bytes to {to:?}", text.len());
        match to {
            Target::Clipboard => self.clipboard.set(text),
            Target::Primary => self.clipboard.set_primary(text),
            Target::Both => {
                self.clipboard.set_primary(text.clone());
                self.clipboard.set(text);
            }
        }
        if let Some(hint) = hint {
            log::info!("copy: {hint}");
            self.show_hint(hint);
        }
    }

    fn paste_primary(&mut self) {
        let Some(text) = self.clipboard.get_primary() else { return };
        if self.tab().exited.is_some() || text.is_empty() || self.focused_empty() || self.view_blocks(true) {
            return;
        }
        self.handle().paste(haetty_proto::wire::Origin::Human, text);
    }
}

pub(super) fn esc_with_selection(mode: SelectionEsc) -> (bool, bool) {
    (true, mode == SelectionEsc::ClearAndSend)
}

fn mark(frame: &mut Snapshot, x: u16, y: u16, overlay: bool) {
    let cols = frame.cols as usize;
    if let Some(c) = frame.cells.get_mut(y as usize * cols + x as usize) {
        if overlay || !c.flags.has(CellFlags::HAETTY_UI) {
            c.flags.0 |= CellFlags::SELECTED;
        }
    }
}

fn cap(mut text: String) -> String {
    if text.len() > COPY_LIMIT {
        let mut end = COPY_LIMIT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

fn copy_client(tab: &Tab, links: &[Link]) -> Result<Option<Arc<Client>>, String> {
    let Some(r) = &tab.remote else { return Ok(None) };
    let up = links.iter().find(|l| l.host == r.host).and_then(Link::shared);
    up.map(Some).ok_or_else(|| format!("not copied: {} is not connected", crate::hosts::short(&r.host)))
}

fn own_client() -> Result<Arc<Client>, String> {
    let ep = Endpoint::default_for_user().map_err(|e| e.to_string())?;
    Client::connect(&ep, Role::Control, "copy").map(Arc::new).map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    First,
    StillThere,
}

impl Part {
    fn hint(self, from: &str) -> Option<String> {
        match self {
            Part::Whole => None,
            Part::First => Some(format!("copied the first {} MiB of the selection", COPY_LIMIT >> 20)),
            Part::StillThere => Some(format!("copied only a part: {from} no longer has all the selected rows")),
        }
    }
}

#[derive(Debug, PartialEq)]
enum NotCopied {
    Slow,
    Unasked(&'static str),
    Lost,
    Gone,
    Refused(String),
}

impl NotCopied {
    fn hint(&self, from: &str) -> String {
        match self {
            NotCopied::Slow => format!("not copied: {from} took too long"),
            NotCopied::Unasked(_) => format!("not copied: {from} sent rows that were not asked for"),
            NotCopied::Lost => format!("not copied: the connection to {from} was lost"),
            NotCopied::Gone => format!("not copied: {from} no longer has the selected rows"),
            NotCopied::Refused(_) => format!("not copied: {from} did not give the rows"),
        }
    }
}

fn rows_as_text(
    client: &Client,
    session: &str,
    b: (Point, Point),
    rect: bool,
    limit: Duration,
) -> Result<(String, Part), NotCopied> {
    let end = Instant::now() + limit;
    let mut out = String::new();
    let mut next = b.0.row;
    let mut bytes = 0usize;
    let mut any = false;
    let mut missing = false;
    while next <= b.1.row && bytes <= COPY_LIMIT {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(NotCopied::Slow);
        }
        let want = (b.1.row - next).saturating_add(1).min(ROWS_AT_ONCE as u64) as u32;
        let got = client.rows_within(session, next, want, left.min(ONE_ANSWER)).map_err(|e| match e.kind() {
            _ if client.is_lost() => NotCopied::Lost,
            std::io::ErrorKind::TimedOut => NotCopied::Slow,
            _ => NotCopied::Refused(e.to_string()),
        })?;
        if got.rows.is_empty() {
            break;
        }
        if got.rows.len() > want as usize {
            return Err(NotCopied::Unasked("more rows than asked for"));
        }
        if got.first < next {
            return Err(NotCopied::Unasked("rows from before the place asked for"));
        }
        if got.first > b.1.row {
            break;
        }
        any = true;
        missing |= got.first > next;
        let after =
            got.first.checked_add(got.rows.len() as u64).ok_or(NotCopied::Unasked("rows past the last number"))?;
        let col = if got.first == b.0.row || rect { b.0.col } else { 0 };
        let text = selection::text((Point { row: got.first, col }, b.1), rect, got.first, &got.rows);
        bytes += text.len().max(got.rows.len());
        out.push_str(&text);
        next = after;
    }
    if !any {
        return Err(NotCopied::Gone);
    }
    let part = if out.len() > COPY_LIMIT || bytes > COPY_LIMIT && next <= b.1.row {
        Part::First
    } else if missing || next <= b.1.row {
        Part::StillThere
    } else {
        Part::Whole
    };
    Ok((cap(out), part))
}

fn copy_in_background(
    client: Option<Arc<Client>>,
    session: String,
    b: (Point, Point),
    rect: bool,
    to: Target,
    from: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    let result = client
        .map_or_else(|| own_client().map_err(NotCopied::Refused), Ok)
        .and_then(|c| rows_as_text(&c, &session, b, rect, WHOLE_COPY));
    let ev = match result {
        Ok((text, part)) => UserEvent::Copied { to, text: haetty_proto::wire::Secret(text), hint: part.hint(&from) },
        Err(e) => {
            log::warn!("copy: {e:?}");
            UserEvent::NotCopied(e.hint(&from))
        }
    };
    let _ = proxy.send_event(ev);
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::app) fn tab_on(host: Option<&str>, id: &str) -> Tab {
        let remote = host.map(|h| super::super::app_remote::Remote {
            host: h.into(),
            live: true,
            known: true,
            ts: false,
            view: false,
            refused: None,
        });
        Tab::new(
            haetty_proto::RemoteSession::unreachable(id),
            super::super::TabSpec::default(),
            haetty_core::GridSize::new(80, 24),
            false,
            remote,
        )
    }

    #[test]
    fn a_selection_belongs_to_its_own_tab_when_two_hosts_give_the_same_session_id() {
        for hosts in [[None, Some("pauli")], [Some("pauli"), None], [Some("pauli"), Some("pauli-lan")]] {
            let mut tabs = hosts.map(|h| tab_on(h, "s1"));
            (tabs[0].uid, tabs[1].uid) = (4, 7);
            for (i, tab) in tabs.iter().enumerate() {
                assert_eq!(selected_tab(&tabs, &over_of(tab)), Some(i), "{hosts:?}");
            }
            let over = over_of(&tabs[1]);
            tabs[1].session.id = "s2".into();
            assert_eq!(selected_tab(&tabs, &over), None, "another session in the same tab");
        }
    }

    fn daemon(name: &str) -> Arc<Client> {
        let dir = haetty_testkit::run_dir(name);
        let endpoint = Endpoint(haetty_testkit::platform::endpoint_path(&dir));
        drop(haetty_daemon::spawn(haetty_daemon::Config {
            endpoint: endpoint.clone(),
            state_dir: dir.join("state"),
            run_dir: dir.join("rt"),
            idle_exit: None,
            health_every: haetty_daemon::HEALTH_EVERY,
        }));
        haetty_testkit::wait_for("the daemon", Duration::from_secs(10), || {
            Client::connect(&endpoint, Role::Control, "test").ok().map(Arc::new)
        })
    }

    fn a_hundred_lines(client: &Client) -> String {
        let (program, args) = if cfg!(windows) {
            ("cmd.exe", ["/d", "/k", "for /l %i in (101,1,200) do @echo line-%i"])
        } else {
            ("/bin/sh", ["-c", "i=101; while [ $i -le 200 ]; do echo line-$i; i=$((i+1)); done; read x", "sh"])
        };
        client
            .create(haetty_proto::wire::CreateSpec {
                program: program.into(),
                args: args.map(String::from).to_vec(),
                cwd: None,
                env: vec![],
                size: haetty_core::GridSize::new(80, 24).into(),
                scrollback_limit: 1_000_000,
                default_fg: [208, 208, 208],
                default_bg: [16, 16, 16],
                palette: vec![],
                cursor_color: None,
                claude_integration: false,
                shell_integration: false,
                ide_integration: false,
                engine: String::new(),
                program_status: false,
            })
            .unwrap()
    }

    #[test]
    fn a_selection_longer_than_the_screen_is_copied_from_the_daemon_of_its_tab() {
        let (here, there) = (daemon("copy-here"), daemon("copy-there"));
        let id = a_hundred_lines(&there);
        let whole = (Point { row: 0, col: 0 }, Point { row: 99, col: 79 });
        let lines = |r: Result<(String, Part), NotCopied>| {
            r.as_ref()
                .map(|(t, part)| (t.lines().filter(|l| l.starts_with("line-")).count(), *part))
                .map_err(|_| "error")
        };
        haetty_testkit::wait_until("the lines are there", Duration::from_secs(20), || {
            lines(rows_as_text(&there, &id, whole, false, WHOLE_COPY)) == Ok((100, Part::Whole))
        });
        let mut link = Link::new("pauli");
        link.client = Some(there.clone());
        link.state = crate::bridges::State::Up;
        let links = [Link::new("other"), link];
        let copied = |host: Option<&str>| {
            let client = copy_client(&tab_on(host, &id), &links).unwrap().unwrap_or_else(|| here.clone());
            rows_as_text(&client, &id, whole, false, WHOLE_COPY)
        };
        assert_eq!(lines(copied(Some("pauli"))), Ok((100, Part::Whole)), "from the remote tab's own daemon");
        assert_eq!(lines(copied(None)), Err("error"), "a local tab asks the local daemon, which has no such session");
        let lost = copy_client(&tab_on(Some("other"), &id), &links).map(|_| ()).unwrap_err();
        assert!(lost.contains("other is not connected"), "{lost}");
        there.close(&id).unwrap();
    }

    type Answer = Option<(u64, Vec<TextRow>)>;

    fn odd_host(answer: impl Fn(u64, u32) -> Answer + Send + 'static) -> Client {
        use haetty_proto::wire::{read_msg, rows_to_wire, write_msg, ClientMsg, DaemonMsg, Secret, VERSION};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let to = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            assert!(matches!(read_msg::<ClientMsg>(&mut s), Ok(ClientMsg::Hello { .. })));
            write_msg(&mut s, &DaemonMsg::Welcome { version: VERSION, daemon_pid: 1 }).unwrap();
            while let Ok(m) = read_msg::<ClientMsg>(&mut s) {
                let (session, from, count) = match m {
                    ClientMsg::GetRows { session, from, count } => (session, from, count),
                    ClientMsg::Sync if write_msg(&mut s, &DaemonMsg::Synced).is_ok() => continue,
                    _ => break,
                };
                let Some((first, rows)) = answer(from, count) else { break };
                let rows = Secret(rows_to_wire(&haetty_core::TextRows { first, rows }));
                if write_msg(&mut s, &DaemonMsg::Rows { session, rows }).is_err() {
                    break;
                }
            }
            let _ = s.shutdown(std::net::Shutdown::Both);
        });
        let s = std::net::TcpStream::connect(to).unwrap();
        Client::over(haetty_proto::transport::Stream::pipes(s.try_clone().unwrap(), s), Role::Control, "test").unwrap()
    }

    fn line(text: &str) -> TextRow {
        TextRow { cells: text.chars().map(|c| (c.to_string(), haetty_core::Width::Narrow)).collect(), wrapped: false }
    }

    fn copied(c: &Client, last: u64, limit: Duration) -> Result<(String, Part), NotCopied> {
        rows_as_text(c, "s1", (Point { row: 0, col: 0 }, Point { row: last, col: 79 }), false, limit)
    }

    const SOON: Duration = Duration::from_secs(3);

    #[test]
    fn a_host_that_sends_the_same_place_again_and_again_ends_the_copy() {
        let c = odd_host(|_, n| Some((0, vec![line("x"); n as usize])));
        assert_eq!(copied(&c, 9_999, SOON), Err(NotCopied::Unasked("rows from before the place asked for")));
    }

    #[test]
    fn a_host_that_sends_more_rows_than_asked_for_ends_the_copy() {
        let c = odd_host(|from, n| Some((from, vec![line("x"); n as usize + 1])));
        assert_eq!(copied(&c, 9, SOON), Err(NotCopied::Unasked("more rows than asked for")));
    }

    #[test]
    fn row_numbers_at_the_end_of_what_can_be_counted_are_refused_not_added() {
        let c = odd_host(|_, _| Some((u64::MAX, vec![line("x")])));
        assert_eq!(copied(&c, u64::MAX, SOON), Err(NotCopied::Unasked("rows past the last number")));
    }

    #[test]
    fn blank_rows_without_an_end_stop_at_the_copy_limit() {
        let blank = TextRow { cells: vec![], wrapped: true };
        let c = odd_host(move |from, _| Some((from, vec![blank.clone(); 2000])));
        let asked = Instant::now();
        assert_eq!(copied(&c, u64::MAX, Duration::from_secs(300)), Ok((String::new(), Part::First)));
        println!("MEASURED {COPY_LIMIT} blank rows in {:?}", asked.elapsed());
    }

    #[test]
    fn a_slow_host_ends_the_copy_at_the_limit_of_the_whole_copy() {
        let c = odd_host(|from, _| {
            std::thread::sleep(Duration::from_millis(100));
            Some((from, vec![line("x")]))
        });
        let asked = Instant::now();
        assert_eq!(copied(&c, 199, Duration::from_secs(1)), Err(NotCopied::Slow));
        assert!(asked.elapsed() < Duration::from_secs(15), "{:?}", asked.elapsed());
    }

    #[test]
    fn an_answer_that_came_too_late_for_one_copy_is_not_taken_by_the_next() {
        let asked = std::sync::atomic::AtomicUsize::new(0);
        let c = odd_host(move |from, n| {
            if asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
                std::thread::sleep(Duration::from_millis(700));
            }
            Some((from, (0..n as u64).map(|i| line(&format!("row-{}", from + i))).collect()))
        });
        let of = |from: u64, limit: u64| {
            let b = (Point { row: from, col: 0 }, Point { row: from + 1, col: 79 });
            rows_as_text(&c, "s1", b, false, Duration::from_millis(limit))
        };
        assert_eq!(of(50, 200), Err(NotCopied::Slow));
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(of(40, 200), Err(NotCopied::Slow), "the rows of the first copy came as the second one's");
        std::thread::sleep(Duration::from_millis(800));
        assert_eq!(of(10, 10_000), Ok(("row-10\nrow-11".into(), Part::Whole)));
        assert_eq!(of(20, 10_000), Ok(("row-20\nrow-21".into(), Part::Whole)));
    }

    #[test]
    fn rows_that_are_gone_are_not_copied_as_an_empty_text() {
        let c = odd_host(|_, _| Some((0, vec![])));
        assert_eq!(copied(&c, 9, SOON), Err(NotCopied::Gone));
        let c = odd_host(|_, n| Some((500, vec![line("x"); n as usize])));
        assert_eq!(copied(&c, 9, SOON), Err(NotCopied::Gone));
        assert_eq!(NotCopied::Gone.hint("pauli"), "not copied: pauli no longer has the selected rows");
    }

    #[test]
    fn rows_that_go_in_the_middle_of_a_copy_are_told_apart_from_a_copy_cut_at_its_limit() {
        let c = odd_host(|from, n| Some((from, if from == 0 { vec![line("x"); n as usize] } else { vec![] })));
        let (text, part) = copied(&c, 9_999, SOON).unwrap();
        assert_eq!((text.lines().count(), part), (ROWS_AT_ONCE as usize, Part::StillThere), "its end is gone");
        let c = odd_host(|from, n| Some((if from == 0 { 0 } else { from.max(5_000) }, vec![line("x"); n as usize])));
        let (_, part) = copied(&c, 9_999, SOON).unwrap();
        assert_eq!(part, Part::StillThere, "rows between two answers are gone");
        let hint = Part::StillThere.hint("pauli").unwrap();
        assert_eq!(hint, "copied only a part: pauli no longer has all the selected rows");
        assert_eq!(Part::First.hint("pauli").unwrap(), "copied the first 16 MiB of the selection");
        assert_eq!(Part::Whole.hint("pauli"), None);
    }

    #[test]
    fn a_connection_lost_in_the_copy_is_said_with_the_name_of_the_host() {
        let c = odd_host(|from, n| (from == 0).then(|| (from, vec![line("x"); n as usize])));
        let e = copied(&c, 9_999, Duration::from_secs(20)).unwrap_err();
        assert_eq!(e, NotCopied::Lost);
        assert_eq!(e.hint("pauli"), "not copied: the connection to pauli was lost");
    }

    #[test]
    fn a_copy_in_pieces_is_the_text_of_the_whole_and_starts_where_the_rows_still_are() {
        let all: Vec<TextRow> =
            (0..5_000).map(|i| TextRow { wrapped: i % 3 == 0, ..line(&format!("ab{i:05}  ")) }).collect();
        for (gone, rect) in [(0, false), (0, true), (30, false), (30, true)] {
            let rows = all.clone();
            let c = odd_host(move |from, n| {
                let first = from.max(gone);
                Some((first, rows.iter().skip(first as usize).take(n as usize).cloned().collect()))
            });
            let b = (Point { row: 7, col: 3 }, Point { row: 4_321, col: 5 });
            let start = if gone > 7 { Point { row: gone, col: if rect { 3 } else { 0 } } } else { b.0 };
            let whole = selection::text((start, b.1), rect, 0, &all);
            let part = if gone > 7 { Part::StillThere } else { Part::Whole };
            assert_eq!(rows_as_text(&c, "s1", b, rect, SOON * 5), Ok((whole, part)), "gone {gone}, rect {rect}");
        }
    }

    #[test]
    fn with_a_primary_selection_each_value_goes_where_it_says() {
        assert_eq!(select_target(CopyOnSelect::Off, true), None);
        assert_eq!(select_target(CopyOnSelect::Primary, true), Some(Target::Primary));
        assert_eq!(select_target(CopyOnSelect::Both, true), Some(Target::Both));
    }

    #[test]
    fn without_one_the_primary_selection_goes_to_the_clipboard() {
        assert_eq!(select_target(CopyOnSelect::Off, false), None);
        assert_eq!(select_target(CopyOnSelect::Primary, false), Some(Target::Clipboard));
        assert_eq!(select_target(CopyOnSelect::Both, false), Some(Target::Clipboard));
    }

    #[test]
    fn the_default_value_copies_on_every_platform() {
        let default = crate::config::Config::default().copy_on_select;
        assert!(select_target(default, true).is_some() && select_target(default, false).is_some());
    }

    #[test]
    fn esc_with_a_selection_clears_only_by_default() {
        let default = crate::config::Config::default().selection_esc;
        assert_eq!(esc_with_selection(default), (true, false));
    }

    #[test]
    fn clear_and_send_clears_and_lets_the_key_through() {
        assert_eq!(esc_with_selection(SelectionEsc::ClearAndSend), (true, true));
    }
}

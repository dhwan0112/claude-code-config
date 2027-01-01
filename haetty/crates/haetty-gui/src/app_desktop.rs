use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_core::Snapshot;
use haetty_proto::desktop::{Rect as SourceRect, Source};
use haetty_proto::{Desktop, DesktopState, Taken};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};

use super::{now_ms, Tab, TabSpec, UserEvent, Win};
use crate::bridges::{Link, State};
use crate::deskinput::{Context, DeskInput, Geometry, Out, Scroll};
use crate::deskview::{DeskView, State as ViewState};
use crate::hosts::{self, Host};
use crate::input::RawKey;
use crate::panes;
use crate::render::canvas::Rect;
use crate::render::image::{Image, Scaler};
use crate::tsway::{self, First};
use crate::ui::Greys;

const CONSENT_AFTER: Duration = Duration::from_secs(4);
const LOG_EVERY: Duration = Duration::from_secs(10);
const MAX_DIRTY: usize = 512;

pub(super) struct DeskTab {
    pub view: DeskView,
    pub handle: Option<Desktop>,
    started: bool,
    since: Instant,
    shown: bool,
    pending: Option<(u64, u64)>,
    dirty: Vec<SourceRect>,
    full: bool,
    latency: Vec<u64>,
    logged: Instant,
    snapped: Option<DeskView>,
    input: Option<DeskInput>,
    geo: Option<(Rect, (u16, u16), Geometry)>,
}

impl DeskTab {
    pub fn new(host: &str) -> DeskTab {
        let now = Instant::now();
        DeskTab {
            view: DeskView::new(host),
            handle: None,
            started: false,
            since: now,
            shown: false,
            pending: None,
            dirty: Vec::new(),
            full: true,
            latency: Vec::new(),
            logged: now,
            snapped: None,
            input: None,
            geo: None,
        }
    }

    fn input_for(&mut self) -> Option<&mut DeskInput> {
        if self.input.is_none() {
            let id = self.handle.as_ref()?.id()?;
            self.input = Some(DeskInput::new(&id, cfg!(windows), Instant::now()));
        }
        self.input.as_mut()
    }

    fn send(&self, outs: Vec<Out>) {
        if let Some(h) = &self.handle {
            for o in outs {
                h.send_input(o.message());
            }
        }
    }

    fn armed(&self) -> bool {
        self.input.as_ref().is_some_and(DeskInput::armed)
    }

    fn arrived(&mut self, t: Taken) {
        self.pending = Some((t.seq, t.stamp_ms));
        self.full |= t.full;
        if !self.full {
            self.dirty.extend(t.dirty);
            if self.dirty.len() > MAX_DIRTY {
                self.full = true;
            }
        }
        if self.full {
            self.dirty.clear();
        }
        self.view.state = ViewState::Showing;
    }

    fn finish_frame(&mut self, now: u64) {
        self.dirty.clear();
        self.full = false;
        self.shown = true;
        if let Some((seq, stamp)) = self.pending.take() {
            self.latency.push(now.saturating_sub(stamp));
            if let Some(h) = &self.handle {
                h.drawn(seq);
            }
        }
    }

    fn report(&mut self, now: Instant) {
        self.logged = now;
        if self.latency.is_empty() {
            return;
        }
        log::info!("{}", latency_line(std::mem::take(&mut self.latency)));
    }

    pub fn dirty(&self) -> &[SourceRect] {
        &self.dirty
    }

    pub fn full(&self) -> bool {
        self.full
    }

    pub fn shown(&self) -> bool {
        self.shown
    }

    fn live(&self) -> bool {
        self.handle.is_some()
    }
}

fn latency_line(mut v: Vec<u64>) -> String {
    v.sort_unstable();
    let last = v.len().saturating_sub(1);
    let at = |p: usize| v.get((v.len() * p / 100).min(last)).copied().unwrap_or(0);
    format!(
        "desktop latency n={} p50_ms={} p95_ms={} max_ms={}",
        v.len(),
        at(50),
        at(95),
        v.last().copied().unwrap_or(0)
    )
}

fn desk_room(mut body: panes::Rect, reserved: u16, grid_rows: u16, bottom: u16) -> panes::Rect {
    let above = grid_rows.saturating_sub(bottom).saturating_sub(body.y);
    body.rows = body.rows.saturating_sub(reserved).min(above);
    body
}

pub(super) struct Placed<'a> {
    pub desk: &'a Desktop,
    pub rect: Rect,
    pub dirty: &'a [SourceRect],
    pub full: bool,
}

pub(super) fn nest(list: &[Placed<'_>], built: Vec<Image<'_>>, run: &mut dyn FnMut(&[Image<'_>])) {
    match list.split_first() {
        None => run(&built),
        Some((p, rest)) => p.desk.with_canvas(|picture| {
            let mut next: Vec<Image<'_>> = built;
            next.push(Image { rect: p.rect, picture, dirty: p.dirty, full: p.full });
            nest(rest, next, run);
        }),
    }
}

impl Tab {
    pub(super) fn is_desktop(&self) -> bool {
        self.desktop.is_some()
    }

    pub(super) fn input_handle(&self) -> Option<&haetty_proto::RemoteHandle> {
        if self.is_desktop() {
            None
        } else {
            Some(&self.session.handle)
        }
    }
}

impl Win {
    pub(super) fn open_desktop(&mut self, host: &Host) -> Result<(), String> {
        let set = self.cfg.ssh_host(&host.name);
        let short = hosts::short(&host.name).to_string();
        let addr = host.ts_ip.as_deref().and_then(|a| a.parse().ok());
        let first = tsway::first(host.online, addr, self.cfg.tailnet.port, set.daemon);
        if first == First::Plain {
            return Err(format!("{short} needs ssh-host.{short}.daemon = yes for its desktop"));
        }
        let there = self
            .tabs
            .iter()
            .position(|t| t.desktop.is_some() && t.remote.as_ref().is_some_and(|r| r.host == host.name));
        if let Some(i) = there {
            self.select(i);
            return Ok(());
        }
        self.remote_seq += 1;
        let id = format!("desktop-{}", self.remote_seq);
        let size = self.grid_for_new(false);
        let spec = TabSpec { program: "desktop".into(), plain: true, ..TabSpec::default() };
        let remote = super::app_remote::Remote {
            host: host.name.clone(),
            live: false,
            known: false,
            ts: false,
            view: false,
            refused: None,
        };
        self.push_tab(haetty_proto::RemoteSession::unreachable(&id), spec, size, false, Some(remote))?;
        if let Some(t) = self.tabs.last_mut() {
            t.desktop = Some(DeskTab::new(&host.name));
        }
        log::info!("desktop {short}: a new tab");
        let k = self.link_at(&host.name);
        if let First::Ts(target) = first {
            self.links[k].ts = Some(target);
        }
        self.links[k].ssh = set.daemon;
        if self.links[k].up().is_some() {
            self.start_desktops(&host.name);
        } else if !matches!(self.links[k].state, State::Connecting) {
            self.connect_link(k);
        }
        self.full = true;
        self.recompose();
        Ok(())
    }

    pub(super) fn start_desktops(&mut self, host: &str) {
        let wake = self.desk_wake();
        for i in 0..self.tabs.len() {
            let t = &self.tabs[i];
            let mine = t.remote.as_ref().is_some_and(|r| r.host == host);
            if !mine || !t.desktop.as_ref().is_some_and(|d| !d.started) {
                continue;
            }
            let opened = match self.link_of(host).and_then(Link::up) {
                Some(c) => c.open_desktop(Source::Auto, wake.clone()),
                None => continue,
            };
            let short = hosts::short(host).to_string();
            let t = &mut self.tabs[i];
            if let Some(r) = t.remote.as_mut() {
                r.live = true;
            }
            let Some(d) = t.desktop.as_mut() else { continue };
            d.started = true;
            d.since = Instant::now();
            d.logged = d.since;
            match opened {
                Ok(h) => {
                    log::info!("desktop {short}: asked the daemon for the desktop");
                    d.handle = Some(h);
                    d.input = None;
                }
                Err(e) => {
                    log::info!("desktop {short}: refused: {e}");
                    d.view.state = ViewState::Closed(e);
                }
            }
        }
    }

    fn desk_wake(&self) -> Arc<dyn Fn() + Send + Sync> {
        let proxy = Mutex::new(self.proxy.clone());
        Arc::new(move || {
            if let Ok(p) = proxy.lock() {
                let _ = p.send_event(UserEvent::Desktop);
            }
        })
    }

    fn desk_covered(&self) -> bool {
        self.settings_panel.is_some()
            || self.palette.is_some()
            || self.over_terminal()
            || (self.diff.is_some() && !self.dock_open())
            || self.overlay_cols() > 0
    }

    fn desk_keys_elsewhere(&self) -> bool {
        self.sidebar_keys() || (self.diff_focus && self.dock_open())
    }

    fn desk_slots(&self) -> Vec<(usize, panes::Rect)> {
        if self.desk_covered() {
            return vec![];
        }
        let geo = self.geo();
        let bottom = u16::from(self.hint.is_some()).max(self.sudo_rows);
        let mut out = vec![];
        for placed in &geo.shown.panes {
            let Some(i) = self.panes.active_of(placed.pane).and_then(|u| self.index_of(u)) else { continue };
            let Some(d) = self.tabs[i].desktop.as_ref() else { continue };
            let Some(body) = self.body_in(&geo, placed.pane) else { continue };
            let body = desk_room(body, d.view.reserved_rows(), self.grid.rows, bottom);
            if body.cols > 0 && body.rows > 0 {
                out.push((i, body));
            }
        }
        out
    }

    pub(super) fn desk_places(&self) -> Vec<(usize, Rect)> {
        let origin = self.origin();
        let cell = self.layout.cell;
        self.desk_slots()
            .into_iter()
            .filter(|(i, _)| self.tabs[*i].desktop.as_ref().is_some_and(|d| d.view.status().is_none()))
            .map(|(i, b)| {
                let (x, y) = self.layout.cell_origin(origin, b.x, b.y);
                let rect = Rect::new(
                    x as i32,
                    y as i32,
                    (u32::from(b.cols) * cell.width) as i32,
                    (u32::from(b.rows) * cell.height) as i32,
                );
                (i, rect)
            })
            .collect()
    }

    pub(super) fn desk_poll(&mut self) -> bool {
        let visible: Vec<usize> = self.desk_slots().into_iter().map(|(i, _)| i).collect();
        let mut changed = false;
        for i in 0..self.tabs.len() {
            let shown = visible.contains(&i);
            let host = self.tabs[i].remote.as_ref().map(|r| r.host.clone()).unwrap_or_default();
            let Some(d) = self.tabs[i].desktop.as_mut() else { continue };
            let Some(h) = d.handle.as_ref() else { continue };
            match h.state() {
                DesktopState::Opening => {}
                DesktopState::Closed(reason) => {
                    d.report(Instant::now());
                    log::info!(
                        "desktop {}: closed: {}",
                        hosts::short(&host),
                        reason.chars().take(200).collect::<String>()
                    );
                    d.handle = None;
                    d.pending = None;
                    d.shown = false;
                    d.view.state = ViewState::Closed(reason);
                    changed = true;
                }
                DesktopState::Open if shown => {
                    if let Some(t) = h.take() {
                        let first = !matches!(d.view.state, ViewState::Showing);
                        d.arrived(t);
                        changed |= first;
                        self.asked_redraw = true;
                        self.window.request_redraw();
                    }
                }
                DesktopState::Open => d.shown = false,
            }
        }
        self.desk_input_sync();
        changed
    }

    pub(super) fn desk_snaps(&mut self) {
        let (fg, bg) = (self.theme.foreground, self.theme.background);
        for i in 0..self.tabs.len() {
            if self.tabs[i].desktop.is_none() {
                continue;
            }
            let grid = self.grid_for_tab(i);
            let g = Greys::new(fg, bg, &self.theme.palette);
            let cursor_color = self.theme.cursor_color;
            let t = &mut self.tabs[i];
            let Some(d) = t.desktop.as_mut() else { continue };
            let fresh = t.snap.as_ref().is_some_and(|s| {
                s.cols == grid.cols && s.rows == grid.rows && s.default_fg == fg && s.default_bg == bg
            }) && d.snapped.as_ref() == Some(&d.view);
            if fresh {
                continue;
            }
            let cells = d.view.draw(usize::from(grid.cols), usize::from(grid.rows), g).into_iter().flatten().collect();
            d.snapped = Some(d.view.clone());
            t.snap = Some(Snapshot {
                cols: grid.cols,
                rows: grid.rows,
                cells,
                default_fg: fg,
                default_bg: bg,
                cursor_color,
                ..Default::default()
            });
        }
    }

    pub(super) fn desk_key(&mut self) -> bool {
        let Some(d) = self.tabs.get_mut(self.active).and_then(|t| t.desktop.as_mut()) else { return false };
        if d.view.key_pressed() {
            self.recompose();
        }
        true
    }

    pub(super) fn desk_after_draw(&mut self, drawn: &[usize]) {
        let now = now_ms();
        for (i, t) in self.tabs.iter_mut().enumerate() {
            let Some(d) = t.desktop.as_mut() else { continue };
            if drawn.contains(&i) {
                d.finish_frame(now);
            } else {
                d.shown = false;
            }
        }
    }

    pub(super) fn desk_tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut redo = false;
        for i in 0..self.tabs.len() {
            let Some(d) = self.tabs[i].desktop.as_mut() else { continue };
            if !d.live() {
                continue;
            }
            if d.view.state == ViewState::Opening && now.duration_since(d.since) >= CONSENT_AFTER {
                d.view.state = ViewState::Consent;
                redo = true;
            } else if d.view.state == ViewState::Opening {
                next = next.min_or(d.since + CONSENT_AFTER);
            }
            if now.duration_since(d.logged) >= LOG_EVERY {
                d.report(now);
            }
            next = next.min_or(d.logged + LOG_EVERY);
            if let Some(inp) = d.input.as_ref() {
                for at in [inp.idle_at(), inp.flush_at()].into_iter().flatten() {
                    next = next.min_or(at);
                }
            }
        }
        self.desk_input_sync();
        if redo {
            self.recompose();
        }
        next
    }

    fn desk_place(&self, i: usize) -> Place {
        let host = self.tabs[i].remote.as_ref().map(|r| r.host.clone()).unwrap_or_default();
        Place {
            open: self.tabs[i]
                .desktop
                .as_ref()
                .and_then(|d| d.handle.as_ref())
                .is_some_and(|h| h.state() == DesktopState::Open),
            setting: self.cfg.ssh_host(&host).desktop_input,
            focused: self.focused,
            active: i == self.active,
            empty_pane: self.focused_empty(),
            split: self.panes.is_split(),
            covered: self.desk_covered(),
            keys_elsewhere: self.desk_keys_elsewhere(),
        }
    }

    fn desk_drive(&mut self, i: usize, f: impl FnOnce(&mut DeskInput, &Context, Instant) -> Vec<Out>) -> bool {
        let ctx = self.desk_place(i).context();
        let now = Instant::now();
        let Some(d) = self.tabs.get_mut(i).and_then(|t| t.desktop.as_mut()) else { return false };
        let Some(inp) = d.input_for() else { return false };
        let (was_asked, was_armed) = (inp.asked(), inp.armed());
        let outs = f(inp, &ctx, now);
        let sent = !outs.is_empty();
        let note = if inp.armed() && !was_armed {
            Some("input on · Ctrl+Shift+I to stop".to_string())
        } else if !inp.asked() && was_asked {
            Some(inp.strip().unwrap_or_else(|| "input off".to_string()))
        } else {
            None
        };
        d.send(outs);
        if let Some(text) = note {
            self.show_hint(text);
        }
        sent
    }

    pub(super) fn desk_raw_key(&mut self, raw: &RawKey) -> bool {
        let i = self.active;
        if !self.tabs[i].is_desktop() {
            return false;
        }
        let mut consumed = false;
        self.desk_drive(i, |inp, ctx, now| {
            let r = inp.key(ctx, raw, false, now);
            consumed = r.consumed;
            r.out
        });
        consumed
    }

    pub(super) fn desk_commit(&mut self, text: &str) -> bool {
        let i = self.active;
        if !self.tabs[i].desktop.as_ref().is_some_and(DeskTab::armed) {
            return false;
        }
        self.desk_drive(i, |inp, _, now| inp.commit(text, now));
        true
    }

    fn desk_geometry(&mut self, i: usize) -> Option<Geometry> {
        let rect = self.desk_places().into_iter().find(|(j, _)| *j == i)?.1;
        let d = self.tabs[i].desktop.as_mut()?;
        let size = d.handle.as_ref()?.size();
        if let Some((r, s, g)) = d.geo {
            if r == rect && s == size {
                return Some(g);
            }
        }
        let scaler = Scaler::new(
            u32::from(size.0),
            u32::from(size.1),
            u32::try_from(rect.w).ok()?,
            u32::try_from(rect.h).ok()?,
        )?;
        let g = Geometry { origin: (rect.x, rect.y), area: scaler.area(), picture: size };
        d.geo = Some((rect, size, g));
        Some(g)
    }

    fn desk_armed_here(&self) -> Option<usize> {
        let i = self.active;
        self.tabs.get(i)?.desktop.as_ref().is_some_and(DeskTab::armed).then_some(i)
    }

    pub(super) fn desk_moved(&mut self) {
        let Some(i) = self.desk_armed_here() else { return };
        let Some(g) = self.desk_geometry(i) else { return };
        let (x, y) = (self.mouse.x, self.mouse.y);
        self.desk_drive(i, |inp, _, now| inp.moved(&g, x, y, now));
    }

    pub(super) fn desk_button(&mut self, button: MouseButton, state: ElementState) -> bool {
        let Some(i) = self.desk_armed_here() else { return false };
        let Some(g) = self.desk_geometry(i) else { return false };
        let at = (self.mouse.x, self.mouse.y);
        self.desk_drive(i, |inp, _, now| inp.button(&g, button, state, at, now))
    }

    pub(super) fn desk_wheel(&mut self, delta: MouseScrollDelta) -> bool {
        let Some(i) = self.desk_armed_here() else { return false };
        let Some(g) = self.desk_geometry(i) else { return false };
        let at = (self.mouse.x, self.mouse.y);
        let scroll = match delta {
            MouseScrollDelta::LineDelta(x, y) => Scroll::Lines(x, y),
            MouseScrollDelta::PixelDelta(p) => Scroll::Pixels(p.x, p.y),
        };
        self.desk_drive(i, |inp, _, now| inp.wheel(&g, scroll, at, now))
    }

    pub(super) fn desk_input_sync(&mut self) {
        for i in 0..self.tabs.len() {
            if !self.tabs[i].desktop.as_ref().and_then(|d| d.input.as_ref()).is_some_and(DeskInput::asked) {
                continue;
            }
            let place = self.desk_place(i);
            self.desk_drive(i, |inp, _, now| place.sync(inp, now));
            self.desk_answers(i);
        }
    }

    fn desk_answers(&mut self, i: usize) {
        let Some(st) =
            self.tabs[i].desktop.as_ref().and_then(|d| d.handle.as_ref()).and_then(Desktop::take_input_state)
        else {
            return;
        };
        self.desk_drive(i, |inp, _, now| inp.answer(&st, now));
    }

    pub(super) fn desk_close(&mut self, i: usize) {
        let host = self.tabs[i].remote.as_ref().map(|r| r.host.clone()).unwrap_or_default();
        if let Some(d) = self.tabs[i].desktop.as_mut() {
            d.report(Instant::now());
            log::info!("desktop {}: the tab was closed", hosts::short(&host));
            d.handle = None;
        }
    }
}

#[derive(Clone, Copy)]
struct Place {
    open: bool,
    setting: bool,
    focused: bool,
    active: bool,
    empty_pane: bool,
    split: bool,
    covered: bool,
    keys_elsewhere: bool,
}

impl Place {
    fn here(self) -> bool {
        self.active && !self.empty_pane
    }

    fn context(self) -> Context {
        Context {
            enabled: self.open && self.setting,
            focused: self.focused && self.here() && !self.covered && !self.keys_elsewhere,
        }
    }

    fn sync(self, inp: &mut DeskInput, now: Instant) -> Vec<Out> {
        let mut outs = inp.tick(now);
        outs.extend(if !self.open {
            inp.link_changed()
        } else if !self.setting {
            inp.setting_off()
        } else if !self.focused {
            inp.focus_lost()
        } else if !self.here() && !self.split {
            inp.tab_changed()
        } else if !self.here() || self.covered || self.keys_elsewhere {
            inp.pane_changed()
        } else {
            Vec::new()
        });
        outs
    }
}

trait MinOr {
    fn min_or(self, other: Instant) -> Option<Instant>;
}

impl MinOr for Option<Instant> {
    fn min_or(self, other: Instant) -> Option<Instant> {
        Some(self.map_or(other, |t| t.min(other)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_core::GridSize;
    use haetty_proto::RemoteSession;

    fn tab(desktop: bool) -> Tab {
        let size = GridSize { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };
        let mut t = Tab::new(RemoteSession::unreachable("x"), TabSpec::default(), size, false, None);
        t.desktop = desktop.then(|| DeskTab::new("pauli"));
        t
    }

    fn body<'a>(src: &'a str, head: &str) -> &'a str {
        let f = &src[src.find(head).unwrap()..];
        &f[..f.find("\n    }").unwrap()]
    }

    const AT_DESK: Place = Place {
        open: true,
        setting: true,
        focused: true,
        active: true,
        empty_pane: false,
        split: false,
        covered: false,
        keys_elsewhere: false,
    };

    fn goes_off(place: Place) {
        let now = Instant::now();
        let mut inp = DeskInput::new("d1", false, now);
        assert_eq!(inp.toggle(&AT_DESK.context(), now).len(), 1);
        assert!(AT_DESK.sync(&mut inp, now).is_empty() && inp.asked(), "the desktop has the keyboard");
        let mut same = DeskInput::new("d1", false, now);
        same.toggle(&AT_DESK.context(), now);
        assert_eq!(place.sync(&mut inp, now), same.pane_changed());
        assert!(!inp.asked(), "input is off");
        assert!(inp.toggle(&place.context(), now).is_empty() && !inp.asked(), "and cannot be turned on there");
    }

    #[test]
    fn input_goes_off_when_the_sidebar_or_the_docked_diff_takes_the_keyboard() {
        goes_off(Place { keys_elsewhere: true, ..AT_DESK });
        let src = include_str!("app_desktop.rs").replace("\r\n", "\n");
        assert!(body(&src, "    fn desk_place").contains("keys_elsewhere: self.desk_keys_elsewhere()"));
        let keys = body(&src, "    fn desk_keys_elsewhere");
        assert!(keys.contains("self.sidebar_keys()") && keys.contains("self.diff_focus && self.dock_open()"));
    }

    #[test]
    fn input_goes_off_when_an_empty_pane_takes_the_keyboard() {
        goes_off(Place { empty_pane: true, split: true, ..AT_DESK });
        let src = include_str!("app_desktop.rs").replace("\r\n", "\n");
        assert!(body(&src, "    fn desk_place").contains("empty_pane: self.focused_empty()"));
        assert!(body(&src, "    pub(super) fn desk_input_sync").contains("self.desk_place(i)"));
    }

    #[test]
    fn every_screen_over_the_terminal_covers_the_desktop() {
        let src = include_str!("app_desktop.rs").replace("\r\n", "\n");
        assert!(body(&src, "    fn desk_covered").contains("self.over_terminal()"));
        let src = include_str!("app_lessons.rs").replace("\r\n", "\n");
        let over = body(&src, "    pub(super) fn over_terminal");
        assert!(over.contains("self.transfers.view.is_some()") && over.contains("self.graph_view.is_some()"));
    }

    const COLS: u16 = 70;
    const ROWS: u16 = 12;

    fn pane(x: u16, y: u16) -> panes::Rect {
        panes::Rect { x, y, cols: 34, rows: ROWS - y }
    }

    fn picture_over(line: &[crate::sudo::plan::Row], room: panes::Rect) -> Vec<(u16, u16)> {
        let cell = haetty_core::Cell { text: "x".into(), ..Default::default() };
        let mut f = Snapshot { cols: COLS, rows: ROWS, cells: vec![cell; 70 * 12], ..Default::default() };
        let rgb = |v| haetty_core::Rgb { r: v, g: v, b: v };
        assert!(crate::sudo::window::paint(&mut f, line, Greys::new(rgb(220), rgb(10), &[rgb(1); 16])));
        let mut at = vec![];
        for y in room.y..room.y + room.rows {
            for x in room.x..room.x + room.cols {
                let c = &f.cells[usize::from(y) * usize::from(COLS) + usize::from(x)];
                if c.flags.has(haetty_core::CellFlags::HAETTY_UI) {
                    at.push((x, y));
                }
            }
        }
        at
    }

    #[test]
    fn no_pixel_of_a_desktop_beside_the_sudo_tab_is_over_a_cell_of_the_sudo_line() {
        let plan = crate::sudo::plan::tests::plan("testhost", &["systemctl", "restart", "nginx"]);
        let two = plan.waiting(usize::from(COLS)).unwrap();
        let dim = crate::sudo::plan::Tone::Dim;
        let one = plan.with("ok", dim, dim, usize::from(COLS));
        assert_eq!((one.len(), two.len()), (1, 2), "the longer line has the command on a row of its own, the last");
        let mut hidden = vec![];
        for line in [&one, &two] {
            for (name, body) in
                [("left", pane(0, 1)), ("right", pane(36, 1)), ("low", pane(0, 7)), ("two rows", pane(0, 10))]
            {
                for hint in [false, true] {
                    let over = picture_over(line, desk_room(body, 0, ROWS, u16::from(hint).max(line.len() as u16)));
                    if !over.is_empty() {
                        hidden.push((name, line.len(), hint, over.len()));
                    }
                }
            }
        }
        assert_eq!(hidden, vec![], "(pane, rows of the line, hint, cells of the line under the picture)");
    }

    #[test]
    fn the_sudo_line_keeps_its_rows_from_a_desktop_and_never_stands_on_a_desktop_tab() {
        let src = include_str!("app_desktop.rs").replace("\r\n", "\n");
        let slots = body(&src, "    fn desk_slots");
        assert!(slots.contains("u16::from(self.hint.is_some()).max(self.sudo_rows)"));
        assert!(slots.contains("self.grid.rows, bottom)"));
        let src = include_str!("app_sudo.rs").replace("\r\n", "\n");
        assert!(body(&src, "    fn sudo_shown_tab").contains("!tab.is_desktop()"));
    }

    #[test]
    fn a_window_too_small_for_a_whole_row_shows_no_sudo_line_and_a_change_of_that_composes_again() {
        let src = include_str!("app_sudo.rs").replace("\r\n", "\n");
        let paint = body(&src, "    pub(super) fn sudo_paint");
        let test = paint.find("!self.layout.holds(self.size.width, self.size.height, self.grid)").unwrap();
        assert!(test < paint.find("window::paint(").unwrap());
        let src = include_str!("app.rs").replace("\r\n", "\n");
        let resized = body(&src, "    fn resized(");
        assert!(resized.contains("size.height == 0 {\n            self.recompose();\n            return;"));
        assert!(resized.contains(
            "} else if held != self.layout.holds(size.width, size.height, grid) {\n            self.recompose();"
        ));
    }

    #[test]
    fn a_program_that_sets_its_text_and_background_alike_does_not_hide_the_sudo_line() {
        let plan = crate::sudo::plan::tests::plan("testhost", &["systemctl", "restart", "nginx"]);
        let line = plan.waiting(usize::from(COLS)).unwrap();
        let same = haetty_core::Rgb { r: 40, g: 40, b: 40 };
        let theme = haetty_core::theme::Theme::base();
        let unseen = |g: Greys| {
            let cells = vec![haetty_core::Cell::default(); usize::from(COLS) * usize::from(ROWS)];
            let (default_fg, default_bg) = (same, same);
            let mut f = Snapshot { cols: COLS, rows: ROWS, cells, default_fg, default_bg, ..Default::default() };
            assert!(crate::sudo::window::paint(&mut f, &line, g));
            f.cells.iter().filter(|c| !c.text.trim().is_empty() && c.fg == c.bg).count()
        };
        assert!(unseen(Greys::new(same, same, &theme.palette)) > 0, "the program's colours hide the command");
        assert_eq!(unseen(Greys::new(theme.foreground, theme.background, &theme.palette)), 0);
        let src = include_str!("app_sudo.rs").replace("\r\n", "\n");
        let paint = body(&src, "    pub(super) fn sudo_paint");
        assert!(paint.contains("Greys::new(self.theme.foreground, self.theme.background, &self.theme.palette)"));
        assert!(!paint.contains("default_fg") && !paint.contains("default_bg"));
    }

    fn taken(seq: u64, stamp_ms: u64, full: bool, dirty: Vec<SourceRect>) -> Taken {
        Taken { seq, stamp_ms, width: 128, height: 64, full, dirty, cursor: None }
    }

    #[test]
    fn a_desktop_tab_has_no_input_target_and_a_terminal_tab_has_one() {
        assert!(tab(true).input_handle().is_none());
        assert!(tab(false).input_handle().is_some());
        assert!(tab(true).is_desktop() && !tab(false).is_desktop());
        assert_eq!(tab(true).name(), "pauli desktop");
        assert_eq!(tab(true).bar_host(), None);
    }

    fn desktop_tab_as_opened() -> Tab {
        let size = GridSize { cols: 80, rows: 24, cell_width: 8, cell_height: 16 };
        let spec = TabSpec { program: "desktop".into(), plain: true, ..TabSpec::default() };
        let remote = super::super::app_remote::Remote {
            host: "pauli".into(),
            live: false,
            known: false,
            ts: false,
            view: false,
            refused: None,
        };
        let mut t = Tab::new(RemoteSession::unreachable("desktop-1"), spec, size, false, Some(remote));
        t.desktop = Some(DeskTab::new("pauli"));
        t
    }

    #[test]
    fn a_window_never_saves_its_desktop_tabs() {
        let tabs = vec![tab(false), desktop_tab_as_opened(), tab(true), tab(false)];
        assert_eq!(super::super::app_windows::saved_tab_indices(&tabs), vec![0, 3]);
    }

    #[test]
    fn closing_a_window_treats_a_desktop_tab_as_remote_and_ends_no_session_of_this_machine() {
        let t = desktop_tab_as_opened();
        let tabs = vec![(t.session.id.clone(), t.remote.is_some())];
        let plan = super::super::app_windows::close_plan(&tabs, Some(&[]));
        assert_eq!(plan, vec![super::super::app_windows::CloseAct::Remote]);
    }

    #[test]
    fn arriving_frames_merge_their_damage_until_one_is_drawn() {
        let mut d = DeskTab::new("pauli");
        d.finish_frame(10);
        assert!(!d.full() && d.dirty().is_empty() && d.shown());
        let r = |x| SourceRect { x, y: 0, w: 64, h: 64 };
        d.arrived(taken(1, 100, false, vec![r(0)]));
        d.arrived(taken(2, 110, false, vec![r(64)]));
        assert_eq!((d.pending, d.dirty().len(), d.full()), (Some((2, 110)), 2, false));
        assert_eq!(d.view.state, ViewState::Showing);
        d.arrived(taken(3, 120, true, vec![]));
        assert!(d.full() && d.dirty().is_empty());
        d.finish_frame(150);
        assert_eq!((d.pending, d.latency.clone(), d.full()), (None, vec![30], false));
    }

    #[test]
    fn too_much_damage_means_a_full_redraw() {
        let mut d = DeskTab::new("pauli");
        d.finish_frame(0);
        let many = vec![SourceRect { x: 0, y: 0, w: 1, h: 1 }; MAX_DIRTY + 1];
        d.arrived(taken(1, 0, false, many));
        assert!(d.full() && d.dirty().is_empty());
    }

    #[test]
    fn the_latency_line_has_the_count_the_median_the_95th_and_the_maximum() {
        let line = latency_line((1..=100).rev().collect());
        assert_eq!(line, "desktop latency n=100 p50_ms=51 p95_ms=96 max_ms=100");
        assert_eq!(latency_line(vec![]), "desktop latency n=0 p50_ms=0 p95_ms=0 max_ms=0");
        assert_eq!(latency_line(vec![7]), "desktop latency n=1 p50_ms=7 p95_ms=7 max_ms=7");
    }
}

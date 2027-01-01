use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use haetty_desktop::canvas::Canvas;
use haetty_desktop::input::InputState;

use crate::client::Shared;
use crate::desktop::{CursorPos, DeskId, Opened, Rect, Source, Update};
use crate::wire::{ClientMsg, Role};

const MAX_DIRTY: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesktopState {
    Opening,
    Open,
    Closed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub seq: u64,
    pub stamp_ms: u64,
    pub width: u16,
    pub height: u16,
    pub full: bool,
    pub dirty: Vec<Rect>,
    pub cursor: Option<CursorPos>,
}

struct Inner {
    state: DesktopState,
    id: Option<DeskId>,
    canvas: Canvas,
    dirty: Vec<Rect>,
    full: bool,
    complete: Option<(u64, u64)>,
    taken: bool,
    cursor: Option<CursorPos>,
    gone: bool,
    input: Option<InputState>,
}

pub(crate) struct DeskShared {
    inner: Mutex<Inner>,
    wake: Arc<dyn Fn() + Send + Sync>,
    link: Weak<Shared>,
}

#[derive(Default)]
pub(crate) struct Desks {
    next: AtomicU64,
    opening: Mutex<HashMap<u64, Arc<DeskShared>>>,
    open: Mutex<HashMap<DeskId, Arc<DeskShared>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Desks {
    pub(crate) fn open(
        &self,
        link: &Arc<Shared>,
        role: Role,
        source: Source,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Desktop, String> {
        match role {
            Role::Control => {}
            Role::View => return Err("view only".into()),
            _ => return Err("only a Control client can show a desktop".into()),
        }
        let req = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let shared = Arc::new(DeskShared {
            inner: Mutex::new(Inner {
                state: DesktopState::Opening,
                id: None,
                canvas: Canvas::new(0, 0),
                dirty: Vec::new(),
                full: false,
                complete: None,
                taken: true,
                cursor: None,
                gone: false,
                input: None,
            }),
            wake,
            link: Arc::downgrade(link),
        });
        lock(&self.opening).insert(req, shared.clone());
        if let Err(e) = link.send(&ClientMsg::DesktopOpen { req, source }) {
            lock(&self.opening).remove(&req);
            return Err(format!("could not ask the daemon for the desktop: {e}"));
        }
        Ok(Desktop { shared, link: Arc::downgrade(link), req })
    }

    pub(crate) fn opened(&self, req: u64, opened: Opened) {
        let Some(d) = lock(&self.opening).remove(&req) else { return };
        match opened {
            Opened::Ready { desk, width, height, .. } => {
                let Some(canvas) = Canvas::try_new(width, height) else {
                    lock(&d.inner).state =
                        DesktopState::Closed("the daemon announced a picture size that is not allowed".into());
                    if let Some(l) = d.link.upgrade() {
                        let _ = l.send(&ClientMsg::DesktopClose { desk });
                    }
                    (d.wake)();
                    return;
                };
                let mut i = lock(&d.inner);
                if i.gone {
                    drop(i);
                    if let Some(l) = d.link.upgrade() {
                        let _ = l.send(&ClientMsg::DesktopClose { desk });
                    }
                    return;
                }
                i.canvas = canvas;
                i.id = Some(desk.clone());
                i.state = DesktopState::Open;
                drop(i);
                lock(&self.open).insert(desk, d.clone());
            }
            Opened::Refused { reason } => {
                lock(&d.inner).state = DesktopState::Closed(reason);
            }
        }
        (d.wake)();
    }

    pub(crate) fn update(&self, u: Update) {
        let Some(d) = lock(&self.open).get(&u.desk).cloned() else { return };
        let mut i = lock(&d.inner);
        if i.state != DesktopState::Open {
            return;
        }
        let dirty = match i.canvas.apply(&u) {
            Ok(d) => d,
            Err(e) => return d.fail(i, &format!("could not decode the picture: {e}")),
        };
        if u.reset {
            i.full = true;
            i.dirty.clear();
        }
        if !i.full {
            i.dirty.extend(dirty);
            if i.dirty.len() > MAX_DIRTY {
                i.full = true;
                i.dirty.clear();
            }
        }
        if u.cursor.is_some() {
            i.cursor = u.cursor.clone();
        }
        if !u.more {
            i.complete = Some((u.seq, u.stamp_ms));
            i.taken = false;
            drop(i);
            (d.wake)();
        }
    }

    pub(crate) fn input_state(&self, desk: &str, state: InputState) {
        let Some(d) = lock(&self.open).get(desk).cloned() else { return };
        lock(&d.inner).input = Some(state);
        (d.wake)();
    }

    pub(crate) fn closed(&self, desk: &str, reason: String) {
        let Some(d) = lock(&self.open).remove(desk) else { return };
        lock(&d.inner).state = DesktopState::Closed(reason);
        (d.wake)();
    }

    pub(crate) fn lost(&self) {
        let opening: Vec<Arc<DeskShared>> = lock(&self.opening).drain().map(|(_, d)| d).collect();
        let open: Vec<Arc<DeskShared>> = lock(&self.open).drain().map(|(_, d)| d).collect();
        for d in opening.into_iter().chain(open) {
            let mut i = lock(&d.inner);
            if !matches!(i.state, DesktopState::Closed(_)) {
                i.state = DesktopState::Closed("lost the connection to the daemon".into());
            }
            drop(i);
            (d.wake)();
        }
    }
}

impl DeskShared {
    fn fail(&self, mut i: std::sync::MutexGuard<'_, Inner>, reason: &str) {
        i.state = DesktopState::Closed(reason.to_string());
        let id = i.id.clone();
        drop(i);
        if let (Some(id), Some(l)) = (id, self.link.upgrade()) {
            lock(&l.desks.open).remove(&id);
            let _ = l.send(&ClientMsg::DesktopClose { desk: id });
        }
        (self.wake)();
    }
}

pub struct Desktop {
    shared: Arc<DeskShared>,
    link: Weak<Shared>,
    req: u64,
}

impl Desktop {
    pub fn id(&self) -> Option<DeskId> {
        lock(&self.shared.inner).id.clone()
    }

    pub fn size(&self) -> (u16, u16) {
        let i = lock(&self.shared.inner);
        (i.canvas.width, i.canvas.height)
    }

    pub fn state(&self) -> DesktopState {
        lock(&self.shared.inner).state.clone()
    }

    pub fn take(&self) -> Option<Taken> {
        let mut i = lock(&self.shared.inner);
        if i.taken || i.state != DesktopState::Open {
            return None;
        }
        let (seq, stamp_ms) = i.complete?;
        i.taken = true;
        let full = std::mem::take(&mut i.full);
        let dirty = std::mem::take(&mut i.dirty);
        Some(Taken {
            seq,
            stamp_ms,
            width: i.canvas.width,
            height: i.canvas.height,
            full,
            dirty,
            cursor: i.cursor.clone(),
        })
    }

    pub fn with_canvas<R>(&self, f: impl FnOnce(&Canvas) -> R) -> R {
        f(&lock(&self.shared.inner).canvas)
    }

    pub fn take_input_state(&self) -> Option<InputState> {
        lock(&self.shared.inner).input.take()
    }

    pub fn send_input(&self, msg: ClientMsg) -> bool {
        let is_input = matches!(
            msg,
            ClientMsg::DesktopInput(_)
                | ClientMsg::DesktopKey(_)
                | ClientMsg::DesktopPointer(_)
                | ClientMsg::DesktopButton(_)
                | ClientMsg::DesktopWheel(_)
        );
        match (is_input, self.shared.link.upgrade()) {
            (true, Some(l)) => l.send(&msg).is_ok(),
            _ => false,
        }
    }

    pub fn drawn(&self, seq: u64) {
        let Some(id) = self.id() else { return };
        if let Some(l) = self.shared.link.upgrade() {
            let _ = l.send(&ClientMsg::DesktopNext { desk: id, seq });
        }
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        let Some(l) = self.link.upgrade() else { return };
        let id = {
            let mut i = lock(&self.shared.inner);
            i.gone = true;
            i.id.clone()
        };
        match id {
            Some(id) => {
                lock(&l.desks.opening).remove(&self.req);
                lock(&l.desks.open).remove(&id);
                let _ = l.send(&ClientMsg::DesktopClose { desk: id });
            }
            None => {
                if lock(&l.desks.opening).remove(&self.req).is_some() {
                    let _ = l.send(&ClientMsg::DesktopClose { desk: format!("req-{}", self.req) });
                }
            }
        }
    }
}

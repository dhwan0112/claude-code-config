use std::time::Instant;

use haetty_core::Snapshot;
use haetty_proto::Client;
use winit::event_loop::EventLoopProxy;
use winit::keyboard::KeyCode;

use super::{UserEvent, Win};
use crate::config::RemoteShell;
use crate::keychain::{self, Store, Worker};
use crate::sudo::line::{Effect, Seen};
use crate::sudo::window::{self, Desk, In, KEY_MARGIN};
use crate::ui;

#[derive(Default)]
pub(super) struct SudoState {
    desk: Desk,
    painted: bool,
    focus_drawn: bool,
}

pub(super) fn asks_to(client: &Client, proxy: &EventLoopProxy<UserEvent>, host: Option<String>) {
    let proxy = proxy.clone();
    window::asks_to(client, host, move |e| {
        let _ = proxy.send_event(UserEvent::Sudo(e));
    });
}

impl Win {
    fn sudo_shown_tab(&self) -> bool {
        let Some((session, link)) = self.sudo.desk.session() else { return false };
        let tab = self.tab();
        !self.focused_empty()
            && !tab.is_desktop()
            && tab.session.id == session
            && tab.remote.as_ref().map(|r| r.host.as_str()) == link
    }

    fn sudo_seen(&self) -> Seen {
        Seen { focused: self.focused, shown: self.sudo.painted, cols: self.grid.cols as usize }
    }

    pub(super) fn sudo_event(&mut self, input: In) {
        let cfg = &self.cfg;
        let windows_host = |host: &str| cfg.ssh_host(host).shell != RemoteShell::Posix;
        let shown = self.sudo.painted && self.focused;
        let (store, machine) = (Store::path(), window::machine());
        let effects = self.sudo.desk.handle(Instant::now(), input, shown, &windows_host, &store, machine);
        self.sudo_do(effects);
        self.recompose();
    }

    pub(super) fn sudo_tick(&mut self, now: Instant) -> Option<Instant> {
        let seen = self.sudo_seen();
        let (moved, effects) = self.sudo.desk.tick(now, seen);
        let changed = moved || (self.sudo.painted && self.sudo.focus_drawn != self.focused);
        self.sudo_do(effects);
        if changed {
            self.recompose();
        }
        self.sudo.desk.next_wake(now)
    }

    pub(super) fn sudo_key(&mut self, code: Option<KeyCode>, esc: bool) -> bool {
        let modifier = matches!(
            code,
            Some(
                KeyCode::ShiftLeft
                    | KeyCode::ShiftRight
                    | KeyCode::ControlLeft
                    | KeyCode::ControlRight
                    | KeyCode::AltLeft
                    | KeyCode::AltRight
                    | KeyCode::SuperLeft
                    | KeyCode::SuperRight
            )
        );
        if self.sudo.desk.session().is_none() || !self.sudo.painted || modifier {
            return false;
        }
        let (eaten, effects) = self.sudo.desk.key(esc);
        self.sudo_do(effects);
        self.recompose();
        eaten
    }

    pub(super) fn sudo_paint(&mut self, frame: &mut Snapshot) -> u16 {
        self.sudo.painted = false;
        if !self.sudo_shown_tab()
            || self.overlay_open()
            || self.palette.is_some()
            || self.settings_panel.is_some()
            || !self.layout.holds(self.size.width, self.size.height, self.grid)
        {
            return 0;
        }
        let Some(rows) = self.sudo.desk.rows(self.focused, frame.cols as usize) else { return 0 };
        let g = ui::Greys::new(self.theme.foreground, self.theme.background, &self.theme.palette);
        self.sudo.painted = window::paint(frame, &rows, g);
        self.sudo.focus_drawn = self.focused;
        if self.sudo.painted {
            rows.len() as u16
        } else {
            0
        }
    }

    fn sudo_do(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Open { id, turn, label, left } => {
                    let job = window::key_job(&label.0, |value, key| drop((value, key)));
                    let (Some(job), false) = (job, self.kc_busy() || self.sudo.desk.key_busy()) else {
                        self.sudo.desk.unopened(id, turn);
                        continue;
                    };
                    let proxy = self.proxy.clone();
                    let hwnd = super::app_keychain::window_handle(&self.window);
                    let worker =
                        Worker::start(job, keychain::platform(), hwnd, Store::path(), left + KEY_MARGIN, move |o| {
                            let _ = proxy.send_event(UserEvent::Sudo(In::Key { id, turn, given: o.result.is_ok() }));
                        });
                    self.sudo.desk.opening(turn, worker);
                }
                Effect::Run { id, .. } => self.sudo.desk.not_run(id),
                Effect::Answer(..) | Effect::CancelOpen | Effect::Stop => {}
            }
        }
    }
}

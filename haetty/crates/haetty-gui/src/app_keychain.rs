use std::time::Duration;

use crate::keychain::{self, Job, Label, Outcome, Store, Worker};
use crate::settings::{KcCmd, KcView};

use super::{UserEvent, Win};

const WAIT: Duration = Duration::from_secs(120);

#[derive(Default)]
pub(super) struct KcState {
    worker: Option<Worker>,
    view: KcView,
}

pub struct KcDone(pub Outcome);

impl std::fmt::Debug for KcDone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KcDone")
    }
}

impl Win {
    pub(super) fn kc_refresh(&mut self) {
        let available = keychain::platform().available();
        let (made, labels, broken) = match Store::load(&Store::path()) {
            Ok(Some(s)) => (true, s.labels().iter().map(|l| l.to_string()).collect(), None),
            Ok(None) => (false, vec![], None),
            Err(e) => (false, vec![], Some(format!("can't be read: {e}"))),
        };
        let busy = self.kc.worker.as_ref().map(|_| "waiting for the YubiKey in Windows' window".to_string());
        self.kc.view = KcView { available, made, labels, busy, broken };
        if let Some(p) = self.settings_panel.as_mut() {
            p.set_keychain(self.kc.view.clone());
        }
    }

    fn kc_note(&mut self, text: String) {
        if let Some(p) = self.settings_panel.as_mut() {
            p.note(text);
        }
    }

    pub(super) fn kc_effect(&mut self, cmd: KcCmd) {
        let job = match cmd {
            KcCmd::Cancel => {
                if let Some(w) = &self.kc.worker {
                    w.cancel();
                }
                return;
            }
            KcCmd::Delete => {
                let note = match Store::delete(&Store::path()) {
                    Ok(()) => "the store is deleted".to_string(),
                    Err(e) => format!("not deleted: {e}"),
                };
                log::info!("keychain: the store was deleted from the settings panel");
                self.kc_refresh();
                self.kc_note(note);
                return;
            }
            _ if self.kc.worker.is_some() => return,
            KcCmd::Make => Job::Make,
            KcCmd::Add(text) => {
                let Ok(label) = Label::parse(&text) else { return };
                let Some(secret) = self.settings_panel.as_mut().and_then(|p| p.take_secret()) else { return };
                Job::Add { label, secret }
            }
            KcCmd::Remove(text) => {
                let Ok(label) = Label::parse(&text) else { return };
                Job::Remove { label }
            }
        };
        let kind = match &job {
            Job::Make => "make",
            Job::Add { .. } => "add",
            Job::Remove { .. } => "remove",
        };
        let hwnd = window_handle(&self.window);
        let proxy = self.proxy.clone();
        let worker = Worker::start(job, keychain::platform(), hwnd, Store::path(), WAIT, move |o| {
            let _ = proxy.send_event(UserEvent::Keychain(KcDone(o)));
        });
        self.kc.worker = Some(worker);
        log::info!("keychain: a request to the security key started ({kind})");
        self.kc_refresh();
    }

    pub(super) fn kc_done(&mut self, d: KcDone) {
        self.kc.worker = None;
        let ok = d.0.result.is_ok();
        let word = d.0.result.as_ref().map_or("not done", |w| w);
        let labels: Vec<String> = d.0.labels.iter().map(|l| l.to_string()).collect();
        let note = match d.0.result {
            Ok("made") => "the store is made".to_string(),
            Ok("removed") => "removed from the store".to_string(),
            Ok(_) => "saved in the store".to_string(),
            Err(e) => e,
        };
        log::info!("keychain: the request ended ({word})");
        self.kc_refresh();
        if ok && self.kc.view.labels != labels {
            log::warn!("keychain: the store file changed while a request ran");
        }
        self.kc_note(note);
        self.recompose();
    }
}

#[cfg(windows)]
fn window_handle(w: &winit::window::Window) -> isize {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

#[cfg(not(windows))]
fn window_handle(_: &winit::window::Window) -> isize {
    0
}

use std::time::Duration;

use crate::keychain::scan::{self, ScanError};
use crate::keychain::{self, HostKey, Job, Label, Outcome, Store, Worker};
use crate::settings::{KcCmd, KcView};

use super::{UserEvent, Win};

const WAIT: Duration = Duration::from_secs(120);

struct Scanned {
    label: String,
    line: String,
    key: HostKey,
}

#[derive(Default)]
pub(super) struct KcState {
    worker: Option<Worker>,
    view: KcView,
    scans: u64,
    scanned: Option<Scanned>,
}

pub enum KcDone {
    Job(Outcome),
    Scan { turn: u64, label: String, found: Result<HostKey, ScanError> },
}

impl std::fmt::Debug for KcDone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KcDone")
    }
}

impl Win {
    pub(super) fn kc_busy(&self) -> bool {
        self.kc.worker.is_some()
    }

    pub(super) fn kc_refresh(&mut self) {
        let available = keychain::platform().available();
        let (made, items, broken) = match Store::load(&Store::path()) {
            Ok(Some(s)) => (true, s.items(), None),
            Ok(None) => (false, vec![], None),
            Err(e) => (false, vec![], Some(format!("can't be read: {e}"))),
        };
        let labels = items.iter().map(|(l, _)| l.to_string()).collect();
        let unbound = items.iter().filter(|(l, bound)| l.has_host() && !bound).map(|(l, _)| l.to_string()).collect();
        let busy = self.kc.worker.as_ref().map(|_| "waiting for the YubiKey in Windows' window".to_string());
        self.kc.view = KcView { available, made, labels, unbound, busy, broken };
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
                Job::Add { label, secret, key: None }
            }
            KcCmd::Scan(text) => {
                self.kc.scans += 1;
                self.kc.scanned = None;
                let turn = self.kc.scans;
                let place = Label::parse(&text).ok().and_then(|l| l.place().map(|p| (p.host.to_string(), p.port)));
                let Some((host, port)) = place else {
                    let why =
                        "this name cannot be bound: remove the item and add it again as USER@HOST or USER@HOST:PORT";
                    if let Some(p) = self.settings_panel.as_mut() {
                        p.set_scan(&text, Err(why.into()));
                    }
                    self.recompose();
                    return;
                };
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let found = scan::scan(&host, port);
                    let _ = proxy.send_event(UserEvent::Keychain(KcDone::Scan { turn, label: text, found }));
                });
                log::info!("keychain: a host was asked for its key");
                return;
            }
            KcCmd::Bind { label: text, line, fresh } => {
                let typed = if fresh { self.settings_panel.as_mut().and_then(|p| p.take_secret()) } else { None };
                let Some(s) = self.kc.scanned.take().filter(|s| s.label == text && s.line == line) else { return };
                let Ok(label) = Label::parse(&text) else { return };
                match (fresh, typed) {
                    (false, _) => Job::Bind { label, key: s.key },
                    (true, Some(secret)) => Job::Add { label, secret, key: Some(s.key) },
                    (true, None) => return,
                }
            }
            KcCmd::Remove(text) => {
                let Ok(label) = Label::parse(&text) else { return };
                Job::Remove { label }
            }
        };
        let kind = match &job {
            Job::Make => "make",
            Job::Add { .. } => "add",
            Job::Bind { .. } => "bind",
            Job::Remove { .. } => "remove",
            Job::Use { .. } => "use",
        };
        let hwnd = window_handle(&self.window);
        let proxy = self.proxy.clone();
        let worker = Worker::start(job, keychain::platform(), hwnd, Store::path(), WAIT, move |o| {
            let _ = proxy.send_event(UserEvent::Keychain(KcDone::Job(o)));
        });
        self.kc.worker = Some(worker);
        log::info!("keychain: a request to the security key started ({kind})");
        self.kc_refresh();
    }

    fn kc_scanned(&mut self, turn: u64, label: String, found: Result<HostKey, ScanError>) {
        if turn != self.kc.scans {
            return;
        }
        let place = Label::parse(&label).ok().and_then(|l| l.place().map(|p| (p.host.to_string(), p.port)));
        let Some((host, port)) = place else { return };
        log::info!("keychain: the host's answer came ({})", if found.is_ok() { "a key" } else { "no key" });
        let line = found.as_ref().map(|key| scan::shown(&host, port, key)).map_err(|e| e.to_string());
        let taken = self.settings_panel.as_mut().is_some_and(|p| p.set_scan(&label, line.clone()));
        self.kc.scanned = match (taken, line, found) {
            (true, Ok(line), Ok(key)) => Some(Scanned { label, line, key }),
            _ => None,
        };
        self.recompose();
    }

    pub(super) fn kc_done(&mut self, d: KcDone) {
        let d = match d {
            KcDone::Job(o) => o,
            KcDone::Scan { turn, label, found } => return self.kc_scanned(turn, label, found),
        };
        self.kc.worker = None;
        let ok = d.result.is_ok();
        let word = d.result.as_ref().map_or("not done", |w| w);
        let labels: Vec<String> = d.labels.iter().map(|l| l.to_string()).collect();
        let note = match d.result {
            Ok("made") => "the store is made".to_string(),
            Ok("removed") => "removed from the store".to_string(),
            Ok("bound") => "bound to the host's key".to_string(),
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
pub(super) fn window_handle(w: &winit::window::Window) -> isize {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match w.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}

#[cfg(not(windows))]
pub(super) fn window_handle(_: &winit::window::Window) -> isize {
    0
}

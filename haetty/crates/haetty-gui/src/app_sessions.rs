//! The session browser in the window (stage P4): opened from the palette, Ctrl+Shift+O or the sidebar's top line;
//! the saved index shows at once, a background read brings it up to the transcripts (`UserEvent::Sessions`).

use super::{now_ms, Chord, Pick, SavedTab, TabSpec, UserEvent, Win};
use crate::convos::{self, TabLook};
use crate::sessionview::{self, Item, Place, SessionView};
use crate::ui::Palette;
use haetty_cc::convo::{Index, Marks, Refresh};
use haetty_proto::wire::{EditMeta, EditView, Secret, SnapStatus};
use std::time::Duration;

impl Win {
    fn tab_looks(&self, live: &[haetty_proto::SessionInfo]) -> Vec<TabLook> {
        self.tabs
            .iter()
            .map(|t| TabLook {
                session: t.session.id.clone(),
                claude_session: t
                    .claude
                    .as_ref()
                    .filter(|_| t.exited.is_none())
                    .map(|c| c.claude_session.clone())
                    .unwrap_or_default(),
                cwd: t.folder().unwrap_or_default(),
                unintegrated: t.exited.is_none()
                    && t.claude.is_none()
                    && !haetty_cc::settings::is_claude(&t.spec.program)
                    && live
                        .iter()
                        .find(|s| s.id == t.session.id)
                        .and_then(|s| s.pid)
                        .is_some_and(crate::fgproc::claude_in_foreground),
            })
            .collect()
    }

    fn session_items(&self, idx: &Index) -> Vec<Item> {
        let live = self.client.list_sessions().unwrap_or_default();
        let tasks = crate::tasks::load_all(&crate::tasks::dir());
        convos::items(idx, &Marks::load(&convos::marks_file()), &live, &self.tab_looks(&live), &tasks)
    }

    pub(super) fn open_sessions(&mut self) {
        let t = std::time::Instant::now();
        let idx = Index::load(&convos::index_file());
        let items = self.session_items(&idx);
        log::info!("sessions: {} shown from the saved index in {} ms", items.len(), t.elapsed().as_millis());
        self.sessions_index = idx;
        self.session_view = Some(SessionView::new(items, now_ms(), "reading the transcripts…".into()));
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.host_view = None;
        self.sidebar_focus = false;
        self.read_sessions();
        self.full = true;
        self.recompose();
    }

    fn read_sessions(&mut self) {
        if self.sessions_reading {
            return;
        }
        self.sessions_reading = true;
        let proxy = self.proxy.clone();
        let _ = std::thread::Builder::new().name("haetty-sessions".into()).spawn(move || {
            let (idx, st, took) = convos::read_index();
            let _ = proxy.send_event(UserEvent::Sessions(Box::new(idx), st, took));
        });
    }

    pub(super) fn sessions_read(&mut self, idx: Index, st: Refresh, took: Duration) {
        self.sessions_reading = false;
        log::info!(
            "sessions: {} transcripts, {} read ({} bytes, {} read again) in {} ms",
            st.files,
            st.read,
            st.bytes,
            st.reread,
            took.as_millis()
        );
        let items = self.session_items(&idx);
        self.sessions_index = idx;
        if let Some(v) = self.session_view.as_mut() {
            v.now_ms = now_ms();
            v.status = String::new();
            v.set_items(items);
            self.full = true;
            self.recompose();
        }
    }

    fn sessions_again(&mut self) {
        let items = self.session_items(&self.sessions_index);
        if let Some(v) = self.session_view.as_mut() {
            v.set_items(items);
        }
    }

    fn sessions_note(&mut self, note: String) {
        if let Some(v) = self.session_view.as_mut() {
            v.note = Some(note);
        }
    }

    /// A key while the session browser is shown: nothing reaches the program. True when taken.
    pub(super) fn session_key(&mut self, chord: &Chord, text: Option<&str>) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.session_view.as_mut() else { return false };
        v.note = None;
        let key = match text {
            Some(t @ ("/" | ".")) if !v.typing => t.to_string(),
            _ => chord.key.clone(),
        };
        match v.key(&key, chord.shift, text, area.saturating_sub(2)) {
            sessionview::Key::Close => self.session_view = None,
            sessionview::Key::Stay => {}
            sessionview::Key::Open(id) => self.open_conversation(&id),
            sessionview::Key::Fork(id) => self.fork_conversation(&id),
            sessionview::Key::Rename(id) => {
                let now = self.session_view.as_ref().and_then(|v| v.current()).map(Item::name).unwrap_or_default();
                let custom = Marks::load(&convos::marks_file()).get(&id).name;
                self.palette = Some(Palette::name_conversation(id, now, custom));
            }
            sessionview::Key::Pin(id) => self.mark_conversation(&id, |m| m.pinned = !m.pinned),
            sessionview::Key::Hide(id) => self.mark_conversation(&id, |m| m.hidden = !m.hidden),
            sessionview::Key::Diff(id) => self.conversation_change(&id),
        }
        self.full = true;
        self.recompose();
        true
    }

    fn mark_conversation(&mut self, id: &str, f: impl FnOnce(&mut haetty_cc::convo::Mark)) {
        match Marks::update(&convos::marks_file(), id, f) {
            Ok(_) => self.sessions_again(),
            Err(e) => self.sessions_note(format!("not saved: {e}")),
        }
    }

    pub(super) fn name_conversation(&mut self, id: &str, name: &str) {
        let name = name.trim().to_string();
        self.mark_conversation(id, |m| m.name = name);
        self.full = true;
        self.recompose();
    }

    /// Enter: the conversation's tab, or the conversation continued in a new tab (never a second tab for it).
    fn open_conversation(&mut self, id: &str) {
        let Some(item) = self.session_view.as_ref().and_then(|v| v.items().iter().find(|i| i.conv.id == id).cloned())
        else {
            return;
        };
        match item.place {
            Place::Open(Some(i)) | Place::Unintegrated(Some(i)) if i < self.tabs.len() => {
                self.session_view = None;
                self.select(i);
            }
            Place::Open(_) | Place::Unintegrated(_) => {
                self.sessions_note("open in another window".into());
            }
            Place::Detached(sid) => {
                let live = self.client.list_sessions().unwrap_or_default();
                match live.iter().find(|s| s.id == sid).map(|s| self.reattach(s)) {
                    Some(Ok(())) => {
                        self.session_view = None;
                        self.select(self.tabs.len() - 1);
                    }
                    Some(Err(e)) => self.sessions_note(format!("not attached: {e}")),
                    None => self.sessions_note("the session ended".into()),
                }
            }
            Place::Closed => {
                let tab = self.saved_for(&item);
                let before = self.tabs.len();
                if self.open_saved(&[tab]) > 0 {
                    self.session_view = None;
                    self.select(before);
                } else if !std::path::Path::new(&item.conv.cwd).is_dir() {
                    self.sessions_note(format!("not continued: the folder {} is gone", item.conv.cwd));
                } else {
                    self.sessions_note("not continued: it is open already, or the tab did not start (log)".into());
                }
            }
        }
    }

    /// The tab that continues a closed conversation: a Claude Code tab with the closed tab's `claude` and start
    /// arguments when haetty kept them (PK), else the configured `worker-command`'s program and no arguments.
    fn saved_for(&self, item: &Item) -> SavedTab {
        let closed = crate::tabsets::load(&crate::tabsets::dir(), crate::tabsets::CLOSED).unwrap_or_default();
        let saved = closed.into_iter().find(|t| t.claude_session == item.conv.id);
        let args = match &saved {
            Some(t) if haetty_cc::settings::is_claude(&t.program) => t.args.clone(),
            Some(t) if self.restore_claude_args => t.claude_args.clone(),
            _ => vec![],
        };
        let program = saved
            .as_ref()
            .map(|t| t.program.clone())
            .filter(|p| haetty_cc::settings::is_claude(p))
            .or_else(|| self.worker_command.first().cloned())
            .unwrap_or_else(|| "claude".into());
        SavedTab {
            name: item.mark.name.clone(),
            custom: !item.mark.name.is_empty(),
            cwd: item.conv.cwd.clone(),
            program,
            args,
            claude_session: item.conv.id.clone(),
            active: false,
            claude_args: vec![],
            host: String::new(),
            remote_id: String::new(),
        }
    }

    /// `d`: the conversation's last file change (Claude Code's own record of it in the transcript) in the diff screen.
    fn conversation_change(&mut self, id: &str) {
        let Some(item) = self.session_view.as_ref().and_then(|v| v.items().iter().find(|i| i.conv.id == id).cloned())
        else {
            return;
        };
        let change = haetty_cc::convo::last_change(&item.conv.path);
        let Some(c) = change else {
            self.sessions_note("no file change in its transcript".into());
            return;
        };
        if haetty_cc::edit::looks_secret(&c.path) {
            self.sessions_note("its last change is to a file that looks like a credential: not shown".into());
            return;
        }
        let (added, removed) = haetty_cc::edit::line_counts(&c.before, &c.after);
        let e = EditView {
            meta: EditMeta { path: c.path, agent: "main".into(), at_ms: c.at_ms, added, removed, diffable: true },
            status: if c.before.is_empty() { SnapStatus::New } else { SnapStatus::Copied },
            before: Secret(c.before),
            after: Secret(c.after),
        };
        let mut v = crate::diffview::DiffView::new(Some(&e));
        v.set_root(&item.conv.cwd);
        log::info!("sessions: last change shown (+{added} -{removed})");
        self.session_view = None;
        self.diff = Some(v);
    }

    /// `f`: Claude Code's own fork (`--resume ID --fork-session`, documented in `claude --help`): a new conversation
    /// with the old one's history, in a new tab; the old one is left as it is.
    fn fork_conversation(&mut self, id: &str) {
        let Some(item) = self.session_view.as_ref().and_then(|v| v.items().iter().find(|i| i.conv.id == id).cloned())
        else {
            return;
        };
        if !std::path::Path::new(&item.conv.cwd).is_dir() {
            self.sessions_note(format!("not forked: the folder {} is gone", item.conv.cwd));
            return;
        }
        let saved = self.saved_for(&item);
        let mut args = haetty_cc::resume::resume_args(&saved.args, id);
        args.push("--fork-session".into());
        let spec = TabSpec {
            program: saved.program,
            args,
            cwd: Some(item.conv.cwd.clone()),
            name: None,
            custom: false,
            once: vec![],
            plain: false,
        };
        match self.open_spec(spec) {
            Ok(()) => self.session_view = None,
            Err(e) => self.sessions_note(format!("not forked: {e}")),
        }
    }
}

impl Palette {
    pub fn name_conversation(id: String, now: String, custom: String) -> Palette {
        Palette { query: custom, selected: 0, mode: crate::ui::PaletteMode::NameConversation { id, now } }
    }
}

pub(super) fn pick_name(w: &mut Win, p: &Pick) -> bool {
    if let Pick::NameConversation(id, name) = p {
        w.name_conversation(id, name);
        return true;
    }
    false
}

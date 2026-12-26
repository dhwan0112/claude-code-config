use super::{now_ms, Chord, Pick, SavedTab, TabSpec, Win};
use crate::convos::{self, TabLook};
use crate::sessionview::{self, Item, Place, SessionView};
use crate::ui::Palette;
use haetty_cc::convo::{Index, Marks, Refresh};
use haetty_proto::wire::{EditMeta, EditView, Secret, SnapStatus};
use std::time::Duration;

impl Win {
    fn tab_looks(&self, live: &[haetty_proto::SessionInfo], host: Option<&str>) -> Vec<TabLook> {
        self.tabs
            .iter()
            .map(|t| {
                if t.remote.as_ref().map(|r| r.host.as_str()) != host {
                    return TabLook::default();
                }
                TabLook {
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
                        && !haetty_agy::settings::is_agent_program(&t.spec.program)
                        && live
                            .iter()
                            .find(|s| s.id == t.session.id)
                            .and_then(|s| s.pid)
                            .is_some_and(crate::fgproc::claude_in_foreground),
                }
            })
            .collect()
    }

    fn session_items(&mut self, idx: &Index) -> Vec<Item> {
        let live = self.client.list_sessions().unwrap_or_default();
        let marks = Marks::load(&convos::marks_file());
        let mut out = convos::items(idx, &marks, &live, &self.tab_looks(&live, None), &self.tasks);
        for (h, hidx, at) in self.host_convos() {
            let up = self.link_of(&h).and_then(|l| l.up());
            let live = up.and_then(|c| c.list_sessions().ok()).unwrap_or_default();
            let as_of = up.is_none().then_some(at);
            let tasks = self.host_tasks.get(&h).cloned().unwrap_or_default();
            let mut items = convos::items(&hidx, &marks, &live, &self.tab_looks(&live, Some(&h)), &tasks);
            for it in &mut items {
                it.host = Some(h.clone());
                it.as_of = as_of;
            }
            out.extend(items);
        }
        out
    }

    pub(super) fn open_sessions(&mut self) {
        if self.sessions_index.items.is_empty() {
            self.sessions_index = Index::load(&convos::index_file());
        }
        let items = self.session_items(&self.sessions_index.clone());
        let old = items.iter().filter(|i| i.as_of.is_some()).count();
        log::info!("sessions: {} shown from the last answer, {old} of them from a list not refreshed", items.len());
        self.session_view = Some(SessionView::new(items, now_ms(), "reading the transcripts…".into()));
        self.lesson_view = None;
        self.agent_view = None;
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.proc_view = None;
        self.fleet_view = None;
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
        for l in &self.links {
            if let Some(c) = l.up() {
                let _ = c.query(haetty_proto::query::Query::ListConversations { since: 0 });
            }
        }
        self.sessions_reading = self.client.query(haetty_proto::query::Query::ListConversations { since: 0 }).is_ok();
        if !self.sessions_reading {
            if let Some(v) = self.session_view.as_mut() {
                v.status = "the daemon did not take the question".into();
            }
        }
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

    pub(super) fn host_sessions_read(&mut self, host: &str, idx: Index) {
        log::info!("sessions: {} conversation(s) on {}", idx.items.len(), crate::hosts::short(host));
        self.keep_host_convos(host, idx);
        if self.session_view.is_some() {
            self.sessions_again();
            self.full = true;
            self.recompose();
        }
    }

    fn sessions_again(&mut self) {
        let items = self.session_items(&self.sessions_index.clone());
        if let Some(v) = self.session_view.as_mut() {
            v.set_items(items);
        }
    }

    fn sessions_note(&mut self, note: String) {
        if let Some(v) = self.session_view.as_mut() {
            v.note = Some(note);
        }
    }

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

    fn picked(&self, id: &str) -> Option<Item> {
        let v = self.session_view.as_ref()?;
        v.current().filter(|i| i.conv.id == id).or_else(|| v.items().iter().find(|i| i.conv.id == id)).cloned()
    }

    fn open_host_conversation(&mut self, host: &str, item: &Item) {
        let agy = haetty_agy::resume::is_agy_transcript(&item.conv.path);
        let r = match &item.place {
            Place::Open(Some(i)) | Place::Unintegrated(Some(i)) if *i < self.tabs.len() => {
                self.select(*i);
                Ok(())
            }
            Place::Open(_) | Place::Unintegrated(_) => Err("open in another window".to_string()),
            Place::Detached(sid) => {
                let t = SavedTab {
                    name: item.mark.name.clone(),
                    custom: !item.mark.name.is_empty(),
                    cwd: item.conv.cwd.clone(),
                    program: if agy { "agy".into() } else { "claude".into() },
                    args: vec![],
                    claude_session: item.conv.id.clone(),
                    active: false,
                    claude_args: vec![],
                    host: host.to_string(),
                    remote_id: sid.clone(),
                    ts: String::new(),
                    pane: 0,
                };
                if self.open_saved_remote(&t) {
                    Ok(())
                } else {
                    Err("not attached (log)".into())
                }
            }
            Place::Closed => self.resume_remote_program(host, &item.conv.cwd, &item.conv.id, false, agy),
        };
        match r {
            Ok(()) => self.session_view = None,
            Err(e) => self.sessions_note(format!("not continued on {}: {e}", crate::hosts::short(host))),
        }
    }

    fn open_conversation(&mut self, id: &str) {
        let Some(item) = self.picked(id) else {
            return;
        };
        if let Some(h) = item.host.clone() {
            self.open_host_conversation(&h, &item);
            return;
        }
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

    fn saved_for(&self, item: &Item) -> SavedTab {
        let closed = crate::tabsets::load(&crate::tabsets::dir(), crate::tabsets::CLOSED).unwrap_or_default();
        let saved = closed.into_iter().find(|t| t.claude_session == item.conv.id);
        saved_tab_for(item, saved.as_ref(), &self.worker_command, self.restore_claude_args)
    }

    fn conversation_change(&mut self, id: &str) {
        let Some(item) = self.picked(id) else {
            return;
        };
        if let Some(h) = &item.host {
            self.sessions_note(format!("its transcript is on {}: not read from here", crate::hosts::short(h)));
            return;
        }
        let change = if haetty_agy::resume::is_agy_transcript(&item.conv.path) {
            haetty_agy::convo::last_change(&item.conv.path)
        } else {
            haetty_cc::convo::last_change(&item.conv.path)
        };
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

    fn fork_conversation(&mut self, id: &str) {
        let Some(item) = self.picked(id) else {
            return;
        };
        if haetty_agy::resume::is_agy_transcript(&item.conv.path) {
            self.sessions_note("agy has no --fork-session flag: press Enter to continue it".into());
            return;
        }
        if let Some(h) = item.host.clone() {
            match self.resume_remote(&h, &item.conv.cwd, id, true) {
                Ok(()) => self.session_view = None,
                Err(e) => self.sessions_note(format!("not forked on {}: {e}", crate::hosts::short(&h))),
            }
            return;
        }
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

fn saved_tab_for(item: &Item, saved: Option<&SavedTab>, worker_command: &[String], restore_args: bool) -> SavedTab {
    let agy = haetty_agy::resume::is_agy_transcript(&item.conv.path);
    let matches_kind = |p: &str| {
        if agy {
            haetty_agy::settings::is_agy(p)
        } else {
            haetty_cc::settings::is_claude(p)
        }
    };
    let args = match saved {
        Some(t) if matches_kind(&t.program) => t.args.clone(),
        Some(t) if restore_args => t.claude_args.clone(),
        _ => vec![],
    };
    let program = saved
        .map(|t| t.program.clone())
        .filter(|p| matches_kind(p))
        .or_else(|| worker_command.first().filter(|p| matches_kind(p)).cloned())
        .unwrap_or_else(|| if agy { "agy".into() } else { "claude".into() });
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
        ts: String::new(),
        pane: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_cc::convo::{Conversation, Mark};
    use std::path::PathBuf;

    fn sample_item(path: &str) -> Item {
        Item {
            conv: Conversation {
                id: "c5d87e54-3006-41f0-9c6e-23e9f12a4379".into(),
                cwd: "/w/haetty".into(),
                path: PathBuf::from(path),
                ..Default::default()
            },
            mark: Mark::default(),
            place: Place::Closed,
            parent: None,
            host: None,
            as_of: None,
        }
    }

    #[test]
    fn saved_tab_for_matches_agy_vs_claude_transcript_family() {
        let agy_item =
            sample_item("/home/u/.gemini/antigravity-cli/brain/c5d87e54-3006-41f0-9c6e-23e9f12a4379/.system_generated/logs/transcript.jsonl");
        let cc_item = sample_item("/home/u/.claude/projects/-w-haetty/c5d87e54-3006-41f0-9c6e-23e9f12a4379.jsonl");

        let t_agy = saved_tab_for(&agy_item, None, &["claude".into()], true);
        assert_eq!(t_agy.program, "agy");

        let t_agy_custom = saved_tab_for(&agy_item, None, &["/opt/bin/agy".into()], true);
        assert_eq!(t_agy_custom.program, "/opt/bin/agy");

        let t_cc_with_agy_worker = saved_tab_for(&cc_item, None, &["agy".into()], true);
        assert_eq!(t_cc_with_agy_worker.program, "claude");
    }
}

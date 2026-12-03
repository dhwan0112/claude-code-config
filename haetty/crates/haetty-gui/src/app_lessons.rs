//! The window's side of the lessons (stage PL, DESIGN.md §13): the active tab's lessons file read when it changes, the
//! correction mark, the note line, the Lessons overlay and its keys, a worker's report turning its group encoded. A
//! child of `app.rs` (it reaches `Win`'s fields); the files are `haetty_cc::lessons`, the drawing `crate::lessonview`.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use haetty_cc::lessons::{self, Book, Rules, State};
use haetty_proto::wire::{Correction, EditMeta, EditView, Secret, SnapStatus};

use crate::keymap::Chord;
use crate::lessoncli;
use crate::lessonview::{self, LessonView};
use crate::sidebar::LessonsModel;
use crate::ui::Palette;

use super::{now_ms, Win};

/// The largest text file the read-only view shows.
const MAX_VIEW: u64 = 1 << 20;

/// The active tab's lessons: its file, the repository and `docs/RULES.md`'s counts, read again when a file changes.
#[derive(Default)]
pub(super) struct LessonsState {
    dir: String,
    pub(super) path: PathBuf,
    pub(super) root: Option<PathBuf>,
    pub(super) book: Book,
    pub(super) rules: Option<Rules>,
    pub(super) reasons: Vec<(String, String)>,
    stamp: Option<(Option<SystemTime>, Option<SystemTime>)>,
    mark: bool,
    waiting: usize,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn git_text(root: &Path, spec: &str) -> Option<String> {
    let out = std::process::Command::new("git").arg("-C").arg(root).args(["show", spec]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

impl Win {
    /// An overlay over the terminal has the keyboard: an agent's record, the Lessons or a summary.
    pub(super) fn over_terminal(&self) -> bool {
        self.agent_view.is_some()
            || self.lesson_view.is_some()
            || self.session_view.is_some()
            || self.conn_view.is_some()
            || self.host_view.is_some()
    }

    /// Reads the active tab's lessons again when its folder or a file changed; true when anything shown changed.
    pub(super) fn refresh_lessons(&mut self) -> bool {
        let dir = self.tab().folder().unwrap_or_default();
        if dir.is_empty() {
            let had = self.lessons.book != Book::default() || self.lessons.rules.is_some();
            self.lessons = LessonsState::default();
            return had;
        }
        let (path, root) = lessoncli::place(Path::new(&dir));
        let rules_path = lessoncli::rules_file(Path::new(&dir), root.as_deref());
        let stamp = (mtime(&path), rules_path.as_deref().and_then(mtime));
        if dir == self.lessons.dir && self.lessons.stamp == Some(stamp) {
            return false;
        }
        let l = &mut self.lessons;
        l.book = lessons::read(&path).unwrap_or_default();
        l.rules = rules_path.and_then(|p| std::fs::read_to_string(p).ok()).map(|t| lessons::rules_summary(&t));
        l.dir = dir;
        l.path = path;
        l.root = root;
        l.stamp = Some(stamp);
        if let Some(v) = self.lesson_view.as_mut().filter(|v| matches!(v.mode, lessonview::Mode::List)) {
            v.fill(&self.lessons.book, self.lessons.rules.as_ref(), &self.lessons.reasons);
        }
        true
    }

    /// The sidebar's timer: the files again, and a line in the log when the mark or the waiting groups change (ids and
    /// counts only). True when anything shown changed.
    pub(super) fn lessons_tick(&mut self) -> bool {
        let mut changed = self.refresh_lessons();
        let mark = self.open_candidate().is_some();
        if mark != self.lessons.mark {
            log::info!("lessons: correction mark {}", if mark { "shown" } else { "gone" });
            self.lessons.mark = mark;
            changed = true;
        }
        let waiting = self.lessons_model().map_or(0, |m| m.waiting.len());
        if waiting != self.lessons.waiting {
            log::info!("lessons: {waiting} group(s) waiting to be encoded");
            self.lessons.waiting = waiting;
        }
        changed
    }

    /// The workers that encode a group (L3): a verified report turns it encoded; the others' reasons are shown.
    pub(super) fn sync_lessons(&mut self, list: &[haetty_proto::SessionInfo]) -> bool {
        if self.lessons.path.as_os_str().is_empty() || !self.tasks.iter().any(|t| !t.lesson.is_empty()) {
            return false;
        }
        let reasons = lessoncli::sync(&self.lessons.path, &self.tasks, list);
        let changed = reasons != self.lessons.reasons;
        self.lessons.reasons = reasons;
        self.lessons.stamp = None;
        self.refresh_lessons() || changed
    }

    /// The sidebar's Lessons section: shown when the repository has lessons or a `docs/RULES.md`.
    pub(super) fn lessons_model(&self) -> Option<LessonsModel> {
        let l = &self.lessons;
        if l.book.lessons().next().is_none() && l.rules.is_none() {
            return None;
        }
        let open = l.book.lessons().filter(|x| x.state == State::Open).count();
        let mut summary = format!("{open} open");
        if let Some(r) = &l.rules {
            summary.push_str(&format!(" · rules {}, {} none", r.total, r.none));
        }
        let groups = l.book.groups();
        let waiting = groups.iter().filter(|g| g.waiting() && !g.name.is_empty()).map(|g| g.name.clone()).collect();
        Some(LessonsModel { summary, waiting, reasons: l.reasons.clone() })
    }

    /// The active tab's correction candidate, when no note was written since it appeared.
    pub(super) fn open_candidate(&self) -> Option<Correction> {
        let c = self.tab().claude.as_ref()?.correction.clone()?;
        lessoncli::candidate_open(&c, &self.lessons.book).then_some(c)
    }

    /// The note line (L1): Ctrl+Shift+N, the palette's "Note a correction", or the mark in the sidebar.
    pub(super) fn open_note(&mut self) {
        self.refresh_lessons();
        let desc = match self.open_candidate() {
            Some(c) => {
                let (at, kind, _) = lessoncli::from_candidate(Some(&c), "", self.lessons.root.as_deref());
                let at = if at.is_empty() { String::new() } else { format!(" · {at}") };
                format!("{kind}{at} is attached")
            }
            None => "no candidate: the note alone".into(),
        };
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.host_view = None;
        self.sidebar_focus = false;
        self.palette = Some(Palette::note(desc, lessoncli::group_names(&self.lessons.book)));
        self.full = true;
        self.recompose();
    }

    pub(super) fn save_note(&mut self, text: String, group: String, incident: bool) {
        self.refresh_lessons();
        let sid = self.tab().session.id.clone();
        let cand = self.open_candidate();
        let (location, signal, evidence) = lessoncli::from_candidate(cand.as_ref(), &sid, self.lessons.root.as_deref());
        let n = lessoncli::Note { text, group, incident, location, signal, evidence };
        let hint = match lessoncli::add(&self.lessons.path, &n, now_ms()) {
            Ok((l, open)) => {
                log::info!("lessons: {} noted ({})", l.id, l.signal);
                if open >= 2 || (l.incident && !l.group.is_empty()) {
                    format!(
                        "{} noted · {open} open in \"{}\": the sidebar's Lessons, e hands it to a worker",
                        l.id, l.group
                    )
                } else {
                    format!("{} noted", l.id)
                }
            }
            Err(e) => format!("not noted: {e}"),
        };
        self.lessons.stamp = None;
        self.refresh_lessons();
        self.show_hint(hint);
    }

    pub(super) fn open_lessons(&mut self) {
        self.lessons.stamp = None;
        self.refresh_lessons();
        let l = &self.lessons;
        self.lesson_view = Some(LessonView::list(&l.book, l.rules.as_ref(), &l.reasons));
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.host_view = None;
        self.sidebar_focus = false;
        self.full = true;
        self.recompose();
    }

    /// A text file read-only over the terminal: a hand-over's or an encode's summary (PT's proposal, built in PL).
    pub(super) fn open_text_file(&mut self, path: &str) {
        let text = match std::fs::metadata(path) {
            Ok(m) if m.len() > MAX_VIEW => format!("({} bytes: too large to show here)", m.len()),
            Ok(_) => std::fs::read_to_string(path).unwrap_or_else(|e| format!("(not read: {e})")),
            Err(e) => format!("(not read: {e})"),
        };
        self.lesson_view = Some(LessonView::text(path.to_string(), &text));
        self.sidebar_overlay = false;
        self.conn_view = None;
        self.host_view = None;
        self.sidebar_focus = false;
        self.full = true;
        self.recompose();
    }

    fn view_note(&mut self, note: String) {
        if let Some(v) = self.lesson_view.as_mut() {
            v.note = Some(note);
        }
    }

    /// A key while the Lessons overlay is shown: nothing reaches the program. True when taken.
    pub(super) fn lesson_key(&mut self, chord: &Chord) -> bool {
        let area = self.grid.rows.saturating_sub(self.top() + self.status_rows()) as usize;
        let Some(v) = self.lesson_view.as_mut() else { return false };
        v.note = None;
        match v.key(&chord.key, chord.shift, area) {
            lessonview::Key::Close => self.lesson_view = None,
            lessonview::Key::Stay => {}
            lessonview::Key::Refresh => {
                self.lessons.stamp = None;
                self.refresh_lessons();
            }
            lessonview::Key::Evidence(id) => self.open_evidence(&id),
            lessonview::Key::Encode(group) => self.encode_group(&group),
            lessonview::Key::Drop(id) => {
                let r =
                    lessons::update(&self.lessons.path, |b| b.get_mut(&id).map(|l| l.state = State::Dropped).is_some());
                if let Err(e) = r {
                    self.view_note(format!("not dropped: {e}"));
                }
                self.lessons.stamp = None;
                self.refresh_lessons();
            }
            lessonview::Key::Move(id) => {
                self.palette = Some(Palette::move_lesson(id, lessoncli::group_names(&self.lessons.book)));
            }
        }
        self.full = true;
        self.recompose();
        true
    }

    pub(super) fn move_lesson(&mut self, id: &str, group: &str) {
        let r = lessons::update(&self.lessons.path, |b| b.move_to(id, group));
        self.show_hint(match r {
            Ok(true) => format!("{id} moved"),
            Ok(false) => format!("no lesson {id}"),
            Err(e) => format!("not moved: {e}"),
        });
        self.lessons.stamp = None;
        self.refresh_lessons();
    }

    /// Enter on a lesson: its evidence in the diff overlay — an edit snapshot the daemon still keeps, or a commit.
    fn open_evidence(&mut self, id: &str) {
        let Some(l) = self.lessons.book.get(id).cloned() else { return };
        let file = l.location.rsplit_once(':').map_or(l.location.as_str(), |(f, _)| f).to_string();
        let edit: Option<EditView> =
            if let Some((tool, sid)) = l.evidence.strip_prefix("edit:").and_then(|r| r.split_once('@')) {
                self.client.get_edit_by(sid, Some(tool)).ok().flatten().map(|b| *b)
            } else if let (Some(h), Some(root)) = (l.evidence.strip_prefix("commit:"), self.lessons.root.clone()) {
                let after = git_text(&root, &format!("{h}:{file}"));
                let before = git_text(&root, &format!("{h}^:{file}")).unwrap_or_default();
                after.map(|after| EditView {
                    meta: EditMeta {
                        path: root.join(&file).to_string_lossy().into_owned(),
                        agent: format!("commit {h}"),
                        at_ms: 0,
                        added: 0,
                        removed: 0,
                        diffable: true,
                    },
                    status: SnapStatus::Copied,
                    before: Secret(before),
                    after: Secret(after),
                })
            } else {
                None
            };
        match edit {
            Some(e) => {
                self.lesson_view = None;
                let mut v = crate::diffview::DiffView::new(Some(&e));
                v.set_root(&self.lessons.root.as_deref().map(|r| r.to_string_lossy().into_owned()).unwrap_or_default());
                self.diff = Some(v);
            }
            None if l.evidence.is_empty() => self.view_note(format!("{id}: no evidence (a note without an edit)")),
            None => self.view_note(format!("{id}: no evidence (the snapshot or commit is gone)")),
        }
    }

    fn encode_group(&mut self, group: &str) {
        let Some(root) = self.lessons.root.clone() else {
            self.view_note("not in a git repository: a worker needs one".into());
            return;
        };
        let parent = Some(self.tab().session.id.clone());
        let dir = PathBuf::from(&self.lessons.dir);
        match lessoncli::encode(&self.lessons.path, &dir, &root, group, "", parent) {
            Ok((t, _)) => {
                self.lesson_view = None;
                self.show_hint(format!(
                    "{} encodes \"{group}\" on {}: open it from the sidebar's Workers",
                    t.id, t.branch
                ));
                self.refresh_workers();
            }
            Err(e) => self.view_note(format!("not started: {e}")),
        }
    }
}

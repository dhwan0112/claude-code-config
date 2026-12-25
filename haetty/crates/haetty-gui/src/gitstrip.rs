use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use haetty_core::Cell;

use crate::gitgraph;
use crate::gitrepos::{self, Commit};
use crate::gitview;
use crate::outer_layout::{StripWidths, STRIP_SUBJECTS_FROM};
use crate::ui::{blank, fit, put, width, Greys};

pub const EVERY: Duration = Duration::from_secs(10);
pub const NOT_REPO: &str = "not a repository";
pub const REMOTE: &str = "remote: not read here";
pub const FAILED: &str = "git: could not read";
const WIDE_LANES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub session: String,
    pub folder: Option<String>,
    pub remote: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Commits { top: PathBuf, rows: Vec<Commit> },
    NotRepo,
    Remote,
    Failed,
}

#[derive(Debug)]
pub struct Read {
    pub gen: u64,
    pub target: Target,
    pub content: Content,
}

#[derive(Default)]
pub struct Reader {
    visible: bool,
    gen: u64,
    started: Option<(Target, Instant)>,
    content: Option<(Target, Content)>,
    due: Option<Instant>,
}

pub struct StripState {
    pub shown: bool,
    pub widths: StripWidths,
    pub drag: Option<u16>,
    pub drag_from: u16,
    pub armed: bool,
    pub reader: Reader,
}

impl StripState {
    pub fn drag_start(&mut self, width: u16) {
        self.drag = Some(width);
        self.drag_from = width;
    }

    pub fn drag_end(&mut self) -> Option<u16> {
        self.drag.take().filter(|w| *w != self.drag_from)
    }

    pub fn new(shown: bool, widths: StripWidths) -> StripState {
        StripState { shown, widths, drag: None, drag_from: 0, armed: false, reader: Reader::default() }
    }
}

impl Reader {
    fn begin(&mut self, now: Instant, target: &Target) -> Option<u64> {
        self.gen += 1;
        self.started = Some((target.clone(), now));
        self.due = None;
        Some(self.gen)
    }

    fn same(&self, target: &Target) -> Option<Instant> {
        self.started.as_ref().filter(|(t, _)| t == target).map(|(_, at)| *at)
    }

    pub fn visibility(&mut self, shown: bool) -> bool {
        let becoming = shown && !self.visible;
        self.visible = shown;
        if !shown {
            self.due = None;
        }
        becoming
    }

    pub fn follow(&mut self, now: Instant, target: &Target, shown: bool) -> Option<u64> {
        if !shown {
            self.due = None;
            return None;
        }
        match self.same(target) {
            Some(_) => None,
            None => self.begin(now, target),
        }
    }

    pub fn event(&mut self, now: Instant, target: &Target, shown: bool) -> Option<u64> {
        if !shown {
            self.due = None;
            return None;
        }
        match self.same(target) {
            Some(at) if now.duration_since(at) < EVERY => {
                self.due = Some(at + EVERY);
                None
            }
            _ => self.begin(now, target),
        }
    }

    pub fn tick(&mut self, now: Instant, target: &Target, shown: bool) -> Option<u64> {
        let due = self.due?;
        if !shown {
            self.due = None;
            return None;
        }
        if now < due {
            return None;
        }
        self.due = None;
        self.same(target).and_then(|_| self.begin(now, target))
    }

    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    pub fn done(&mut self, r: Read) -> bool {
        if r.gen != self.gen {
            return false;
        }
        let same = self.content.as_ref().is_some_and(|(t, c)| *t == r.target && *c == r.content);
        self.content = Some((r.target, r.content));
        !same
    }

    pub fn content_for(&self, target: &Target) -> Option<&Content> {
        self.content.as_ref().filter(|(t, _)| t == target).map(|(_, c)| c)
    }
}

pub fn read(t: &Target) -> Content {
    if t.remote {
        return Content::Remote;
    }
    let Some(folder) = t.folder.as_deref() else { return Content::NotRepo };
    let Some((top, _)) = gitview::find_top(Path::new(folder)) else { return Content::NotRepo };
    match gitrepos::log(&top) {
        Ok(rows) => Content::Commits { top, rows },
        Err(_) => Content::Failed,
    }
}

pub fn commit_at(content: Option<&Content>, y: usize) -> Option<(&Path, &str)> {
    match content {
        Some(Content::Commits { top, rows }) => rows.get(y).map(|c| (top.as_path(), c.id.as_str())),
        _ => None,
    }
}

fn lane_cut(row: &str, cols: usize) -> Vec<char> {
    let chars: Vec<char> = row.chars().collect();
    if chars.len() <= cols {
        let mut out = chars;
        out.resize(cols, ' ');
        return out;
    }
    let keep = cols.saturating_sub(1);
    let more = chars[keep..].iter().any(|c| *c != ' ');
    let mut out: Vec<char> = chars[..keep].to_vec();
    if cols > 0 {
        out.push(if more { '…' } else { ' ' });
    }
    out
}

fn put_lanes(row: &mut [Cell], lanes: &[char], head: bool, g: Greys) {
    for (x, ch) in lanes.iter().enumerate() {
        if *ch == ' ' {
            continue;
        }
        let fg = if head && matches!(ch, '●' | '○') { g.normal } else { g.dim };
        put(row, x, &ch.to_string(), fg, g.bg, false);
    }
}

fn put_text(row: &mut [Cell], from: usize, c: &Commit, g: Greys) {
    let mut segs = vec![(c.short.clone(), g.dim), (format!(" {}", c.subject), g.normal)];
    if !c.refs.is_empty() {
        segs.push((format!("  [{}]", c.refs), g.dim));
    }
    let mut x = from;
    for (text, fg) in segs {
        let budget = row.len().saturating_sub(x);
        if budget == 0 {
            break;
        }
        if width(&text) <= budget {
            x = put(row, x, &text, fg, g.bg, false);
        } else {
            put(row, x, &fit(&text, budget), fg, g.bg, false);
            break;
        }
    }
}

fn commit_rows(out: &mut [Vec<Cell>], commits: &[Commit], avail: usize, wide: bool, g: Greys) {
    let lanes = gitgraph::graph(commits);
    for (y, ((row, c), lane)) in out.iter_mut().zip(commits).zip(&lanes).enumerate() {
        let body = &mut row[..avail];
        let cols = if wide { lane.chars().count().min(WIDE_LANES.min(avail / 2)) } else { avail };
        let cut = lane_cut(lane, cols);
        put_lanes(body, &cut, y == 0, g);
        if wide {
            put_text(body, cols + 1, c, g);
        }
    }
}

pub fn draw(content: Option<&Content>, cols: usize, rows: usize, g: Greys) -> Vec<Vec<Cell>> {
    let mut out = vec![vec![blank(g.dim, g.bg); cols]; rows];
    let avail = cols.saturating_sub(1);
    for row in out.iter_mut() {
        if let Some(c) = row.get_mut(avail) {
            *c = Cell { text: "│".into(), ..blank(g.bar, g.bg) };
        }
    }
    let note = |out: &mut Vec<Vec<Cell>>, text: &str| {
        if let Some(row) = out.first_mut() {
            put(&mut row[..avail], 0, &fit(text, avail), g.dim, g.bg, false);
        }
    };
    match content {
        None => {}
        Some(Content::NotRepo) => note(&mut out, NOT_REPO),
        Some(Content::Remote) => note(&mut out, REMOTE),
        Some(Content::Failed) => note(&mut out, FAILED),
        Some(Content::Commits { rows: commits, .. }) => {
            commit_rows(&mut out, commits, avail, cols >= STRIP_SUBJECTS_FROM as usize, g)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use haetty_core::Rgb;

    #[test]
    fn a_click_on_the_line_without_a_move_keeps_the_selection() {
        let mut st = StripState::new(true, StripWidths::default());
        st.widths.select_wide();
        st.drag_start(12);
        assert_eq!(st.drag_end(), None);
        assert!(st.widths.wide_on);
        st.drag_start(12);
        st.drag = Some(30);
        assert_eq!(st.drag_end(), Some(30));
    }

    const FG: Rgb = Rgb { r: 220, g: 220, b: 220 };
    const BG: Rgb = Rgb { r: 30, g: 30, b: 30 };

    fn commit(id: &str, parents: &[&str], subject: &str, refs: &str) -> Commit {
        Commit {
            id: id.into(),
            short: id.chars().take(7).collect(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            date: "2026-12-25".into(),
            author: "t".into(),
            refs: refs.into(),
            subject: subject.into(),
        }
    }

    fn target(session: &str) -> Target {
        Target { session: session.into(), folder: Some("/work".into()), remote: false }
    }

    fn text(row: &[Cell]) -> String {
        row.iter().map(|c| if c.text.is_empty() { " " } else { c.text.as_str() }).collect()
    }

    #[test]
    fn a_target_is_read_when_it_changes_and_never_for_the_same_one_again() {
        let mut r = Reader::default();
        let t0 = Instant::now();
        let a = target("a");
        assert_eq!(r.follow(t0, &a, false), None, "never while hidden");
        assert_eq!(r.follow(t0, &a, true), Some(1));
        assert_eq!(r.follow(t0 + Duration::from_secs(60), &a, true), None, "output and folder polls do not read");
        assert_eq!(r.follow(t0, &target("b"), true), Some(2), "a tab switch reads at once");
        assert_eq!(r.follow(t0, &a, true), Some(3), "and so does the way back");
    }

    #[test]
    fn events_read_at_most_once_in_ten_seconds_and_the_rest_waits_for_the_limit() {
        let mut r = Reader::default();
        let t0 = Instant::now();
        let a = target("a");
        assert_eq!(r.event(t0, &a, true), Some(1));
        let soon = t0 + Duration::from_secs(3);
        assert_eq!(r.event(soon, &a, true), None);
        assert_eq!(r.due(), Some(t0 + EVERY));
        assert_eq!(r.tick(soon, &a, true), None);
        assert_eq!(r.tick(t0 + EVERY, &a, true), Some(2));
        assert_eq!(r.due(), None);
        assert_eq!(r.tick(t0 + EVERY * 3, &a, true), None, "no timer without an event");
        assert_eq!(r.event(t0 + EVERY * 3, &a, true), Some(3));
    }

    #[test]
    fn hiding_cancels_the_wait_and_reading_stays_off_while_hidden() {
        let mut r = Reader::default();
        let t0 = Instant::now();
        let a = target("a");
        assert!(r.visibility(true));
        assert_eq!(r.event(t0, &a, true), Some(1));
        assert_eq!(r.event(t0 + Duration::from_secs(1), &a, true), None);
        assert!(r.due().is_some());
        assert!(!r.visibility(false));
        assert_eq!(r.due(), None);
        assert_eq!(r.event(t0 + EVERY * 2, &a, false), None);
        assert_eq!(r.tick(t0 + EVERY * 2, &a, false), None);
        assert!(r.visibility(true));
        assert!(!r.visibility(true));
    }

    #[test]
    fn a_late_answer_for_an_older_read_is_dropped() {
        let mut r = Reader::default();
        let t0 = Instant::now();
        let (a, b) = (target("a"), target("b"));
        let g1 = r.follow(t0, &a, true).unwrap();
        let g2 = r.follow(t0, &b, true).unwrap();
        assert!(!r.done(Read { gen: g1, target: a.clone(), content: Content::NotRepo }));
        assert_eq!(r.content_for(&a), None);
        assert!(r.done(Read { gen: g2, target: b.clone(), content: Content::Failed }));
        assert_eq!(r.content_for(&b), Some(&Content::Failed));
        assert_eq!(r.content_for(&a), None, "another tab's graph is never drawn");
        assert!(r.event(t0 + EVERY, &b, true).is_some());
        assert!(!r.done(Read { gen: 99, target: b.clone(), content: Content::NotRepo }));
    }

    #[test]
    fn the_same_answer_again_changes_nothing() {
        let mut r = Reader::default();
        let t0 = Instant::now();
        let a = target("a");
        let g = r.follow(t0, &a, true).unwrap();
        assert!(r.done(Read { gen: g, target: a.clone(), content: Content::NotRepo }));
        let g = r.event(t0 + EVERY, &a, true).unwrap();
        assert!(!r.done(Read { gen: g, target: a, content: Content::NotRepo }));
    }

    #[test]
    fn one_dim_line_says_why_nothing_is_drawn() {
        let g = Greys::from(FG, BG);
        for (c, want) in [(Content::NotRepo, NOT_REPO), (Content::Remote, REMOTE), (Content::Failed, FAILED)] {
            let rows = draw(Some(&c), 40, 5, g);
            assert_eq!(rows.len(), 5);
            assert!(text(&rows[0]).starts_with(want), "{:?}", text(&rows[0]));
            assert!(rows[0][..want.len()].iter().all(|c| c.text.is_empty() || c.fg == Some(g.dim)));
            assert!(rows[1..].iter().all(|r| text(&r[..39]).trim().is_empty()));
            assert!(rows.iter().all(|r| r.len() == 40 && r[39].text == "│" && r[39].fg == Some(g.bar)));
        }
        let narrow = draw(Some(&Content::NotRepo), 12, 3, g);
        assert_eq!(text(&narrow[0][..11]), "not a repo…");
        assert_eq!(narrow[0].len(), 12);
        assert!(text(&draw(None, 12, 2, g)[0][..11]).trim().is_empty());
    }

    fn many(n: usize) -> Vec<Commit> {
        let ids: Vec<String> = (0..n).map(|i| format!("tip{i:04}")).collect();
        let parents: Vec<String> = (0..n).map(|i| format!("par{i:04}")).collect();
        (0..n).map(|i| commit(&ids[i], &[parents[i].as_str()], &format!("subject {i}"), "")).collect()
    }

    #[test]
    fn a_narrow_strip_cuts_the_lanes_with_a_dim_ellipsis_and_marks_head() {
        let g = Greys::from(FG, BG);
        let content = Content::Commits { top: "/work".into(), rows: many(8) };
        let rows = draw(Some(&content), 12, 8, g);
        assert_eq!(rows[0][0].text, "●");
        assert_eq!(rows[0][0].fg, Some(g.normal), "HEAD is the normal grey");
        assert_eq!(rows[1][0].fg, Some(g.dim));
        assert_eq!(text(&rows[0][..11]), "●          ");
        assert_eq!(text(&rows[7][..11]), "│ │ │ │ │ …");
        assert_eq!(rows[7][10].fg, Some(g.dim));
        assert_eq!(text(&rows[6][..11]), "│ │ │ │ │ …");
        assert_eq!(rows[7][11].text, "│");
        for row in &rows {
            assert!(row[..11].iter().all(|c| c.fg == Some(g.dim) || c.fg == Some(g.normal) || c.text.is_empty()));
            assert!(row.iter().all(|c| c.fg != Some(g.wait) && c.fg != Some(g.ask)));
        }
    }

    #[test]
    fn a_narrow_strip_without_extra_lanes_shows_them_all() {
        let g = Greys::from(FG, BG);
        let rows = vec![commit("aaa", &["bbb"], "x", ""), commit("bbb", &[], "y", "")];
        let drawn = draw(Some(&Content::Commits { top: "/w".into(), rows }), 12, 4, g);
        assert_eq!(text(&drawn[0][..11]).trim_end(), "●");
        assert_eq!(text(&drawn[1][..11]).trim_end(), "●");
        assert!(text(&drawn[2][..11]).trim().is_empty());
    }

    #[test]
    fn a_wide_strip_adds_the_id_the_subject_and_the_refs_cut_to_the_width() {
        let g = Greys::from(FG, BG);
        let rows = vec![
            commit("abcdef0123", &["bbbbbbb111"], "Fix the parser", "HEAD -> main"),
            commit("bbbbbbb111", &[], "Initial commit with a rather long subject line", ""),
        ];
        let drawn = draw(Some(&Content::Commits { top: "/w".into(), rows }), 40, 3, g);
        assert_eq!(text(&drawn[0][..39]), "●  abcdef0 Fix the parser  [HEAD -> ma…");
        assert_eq!(text(&drawn[1][..39]), "●  bbbbbbb Initial commit with a rathe…");
        let at = |y: usize, x: usize| drawn[y][x].fg;
        assert_eq!((at(0, 3), at(0, 10), at(0, 11)), (Some(g.dim), Some(g.normal), Some(g.normal)));
        assert_eq!(at(0, 26), Some(g.dim), "refs are dim");
        assert_eq!(drawn[0][39].text, "│");
        assert_eq!(drawn[2][3].text, "");
    }

    #[test]
    fn a_wide_strip_keeps_room_for_the_text_at_the_smallest_width() {
        let g = Greys::from(FG, BG);
        let rows = many(8);
        let drawn = draw(Some(&Content::Commits { top: "/w".into(), rows }), 20, 8, g);
        for row in &drawn {
            assert_eq!(row.len(), 20);
            assert_eq!(row[19].text, "│");
            assert!(text(&row[..19]).contains("tip00"), "{:?}", text(row));
        }
        assert_eq!(drawn[7][8].text, "…");
    }

    #[test]
    fn a_click_finds_the_repository_and_the_commit_only_on_a_commit_row() {
        let rows = vec![commit("a", &[], "x", ""), commit("b", &[], "y", "")];
        let c = Content::Commits { top: "/w".into(), rows };
        assert_eq!(commit_at(Some(&c), 0), Some((Path::new("/w"), "a")));
        assert_eq!(commit_at(Some(&c), 1), Some((Path::new("/w"), "b")));
        assert_eq!(commit_at(Some(&c), 2), None);
        assert_eq!(commit_at(Some(&Content::NotRepo), 0), None);
        assert_eq!(commit_at(None, 0), None);
    }

    #[test]
    fn reading_tells_a_repository_from_a_plain_folder_and_a_remote_tab() {
        let Some(repo) = crate::gitview::tests::repo("gitstrip-read") else { return };
        let sh = |args: &[&str]| assert!(crate::gitview::tests::sh(&repo, args), "{args:?}");
        std::fs::write(repo.join("a.txt"), "a").unwrap();
        sh(&["add", "."]);
        sh(&["commit", "-qm", "first"]);
        std::fs::write(repo.join("a.txt"), "b").unwrap();
        sh(&["commit", "-qam", "second"]);
        let t = |folder: &Path| Target {
            session: "s".into(),
            folder: Some(folder.to_string_lossy().into_owned()),
            remote: false,
        };
        match read(&t(&repo)) {
            Content::Commits { top, rows } => {
                assert_eq!(top, repo);
                assert_eq!(rows.iter().map(|c| c.subject.as_str()).collect::<Vec<_>>(), ["second", "first"]);
            }
            other => panic!("{other:?}"),
        }
        let plain = haetty_testkit::run_dir("gitstrip-plain").join("plain");
        std::fs::create_dir_all(&plain).unwrap();
        assert_eq!(read(&t(&plain)), Content::NotRepo);
        let nowhere = Target { session: "s".into(), folder: None, remote: false };
        assert_eq!(read(&nowhere), Content::NotRepo);
        let remote = Target { session: "s".into(), folder: Some("/x".into()), remote: true };
        assert_eq!(read(&remote), Content::Remote);
        let empty = haetty_testkit::run_dir("gitstrip-empty").join("repo");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(crate::gitview::tests::sh(&empty, &["init", "-q", "-b", "main"]));
        assert_eq!(read(&t(&empty)), Content::Commits { top: empty, rows: vec![] });
    }
}

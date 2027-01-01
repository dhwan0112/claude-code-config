use std::path::Path;
use std::time::{Duration, Instant};

use haetty_core::{CellFlags, Snapshot};
use haetty_proto::client::{SudoEvent, SudoPort};
use haetty_proto::wire::SudoAsk;
use haetty_proto::Client;

use super::line::{Effect, Here, Line, Seen};
use super::plan::{drawn, Row, Tone, Unfit};
use crate::keychain::{scan, HostKey, Job, Label, Secret, Store, Worker};
use crate::ui::{self, Greys};

pub const KEY_MARGIN: Duration = Duration::from_secs(5);

pub enum In {
    Asked { ask: Box<SudoAsk>, link: Option<String>, port: SudoPort },
    Gone { id: u64, link: Option<String> },
    Grant { id: u64, link: Option<String> },
    Key { id: u64, turn: u32, given: bool },
}

impl std::fmt::Debug for In {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            In::Asked { .. } => "sudo asked",
            In::Gone { .. } => "sudo gone",
            In::Grant { .. } => "sudo grant",
            In::Key { .. } => "sudo key",
        })
    }
}

pub fn asks_to(client: &Client, link: Option<String>, tell: impl Fn(In) + Send + 'static) {
    let port = client.sudo_port();
    client.on_sudo(move |e| {
        tell(match e {
            SudoEvent::Ask(ask) => In::Asked { ask, link: link.clone(), port: port.clone() },
            SudoEvent::Gone { id } => In::Gone { id, link: link.clone() },
            SudoEvent::Grant { id } => In::Grant { id, link: link.clone() },
        });
    });
}

pub fn items(store: &Path) -> Option<Vec<(String, bool)>> {
    let store = Store::load(store).ok().flatten()?;
    Some(store.items().into_iter().map(|(label, bound)| (label.to_string(), bound)).collect())
}

pub fn machine() -> Option<Unfit> {
    if !cfg!(windows) {
        Some(Unfit::NotWindows)
    } else if scan::program(scan::SSH).is_none() {
        Some(Unfit::NoSsh)
    } else {
        None
    }
}

pub fn key_job(label: &str, with: impl FnOnce(Secret, Option<HostKey>) + Send + 'static) -> Option<Job> {
    Some(Job::Use { label: Label::parse(label).ok()?, with: Box::new(with) })
}

pub struct Desk {
    line: Line,
    link: Option<String>,
    port: Option<SudoPort>,
    key: Option<(u32, Worker)>,
    taken_back: Vec<Worker>,
}

impl Default for Desk {
    fn default() -> Desk {
        Desk::with(Line::closed())
    }
}

impl Desk {
    pub fn with(line: Line) -> Desk {
        Desk { line, link: None, port: None, key: None, taken_back: vec![] }
    }

    pub fn session(&self) -> Option<(&str, Option<&str>)> {
        self.line.session().map(|s| (s, self.link.as_deref()))
    }

    pub fn rows(&self, focused: bool, cols: usize) -> Option<Vec<Row>> {
        self.line.rows(focused, cols)
    }

    pub fn next_wake(&self, now: Instant) -> Option<Instant> {
        self.line.next_wake(now)
    }

    pub fn key_busy(&mut self) -> bool {
        self.taken_back.retain(Worker::is_running);
        !self.taken_back.is_empty() || self.key.is_some()
    }

    pub fn opening(&mut self, turn: u32, worker: Worker) {
        self.key = Some((turn, worker));
    }

    pub fn unopened(&mut self, id: u64, turn: u32) {
        self.line.unopened(id, turn);
    }

    pub fn not_run(&mut self, id: u64) {
        let effects = self.line.not_run(id);
        self.act(effects);
    }

    #[cfg(test)]
    pub fn ended(&mut self, id: u64, ended: super::line::Ended) -> Vec<Effect> {
        let effects = self.line.ended(id, ended);
        self.act(effects)
    }

    pub fn tick(&mut self, now: Instant, seen: Seen) -> (bool, Vec<Effect>) {
        let counted = self.line.counts();
        let effects = self.line.tick(now, seen);
        (!effects.is_empty() || self.line.counts() != counted, self.act(effects))
    }

    pub fn key(&mut self, esc: bool) -> (bool, Vec<Effect>) {
        let (eaten, effects) = self.line.key(Instant::now(), esc);
        (eaten, self.act(effects))
    }

    pub fn handle(
        &mut self,
        now: Instant,
        input: In,
        shown: bool,
        windows_host: &dyn Fn(&str) -> bool,
        store: &Path,
        machine: Option<Unfit>,
    ) -> Vec<Effect> {
        let effects = match input {
            In::Asked { ask, link, port } => {
                let named = ask.host.0.as_deref().or(link.as_deref());
                let windows = named.and_then(|n| super::target(n).ok()).is_some_and(|(_, host)| windows_host(host));
                let stored = items(store);
                let here = Here { link: link.as_deref(), windows_host: windows, items: stored.as_deref(), machine };
                let passed = self.line.ask(now, &ask, &here);
                let accepted = passed.is_empty();
                send(&port, passed);
                if accepted || self.line.noted() == Some(ask.id) {
                    self.link = link;
                }
                if accepted {
                    self.port = Some(port);
                }
                vec![]
            }
            In::Gone { id, link } if link == self.link => self.line.gone(now, id),
            In::Grant { id, link } if link == self.link => self.line.granted(id),
            In::Gone { .. } | In::Grant { .. } => vec![],
            In::Key { id, turn, given } => {
                if self.key.as_ref().is_some_and(|(t, _)| *t == turn) {
                    self.key = None;
                }
                self.line.opened(now, id, turn, given, shown)
            }
        };
        self.act(effects)
    }

    fn act(&mut self, effects: Vec<Effect>) -> Vec<Effect> {
        let mut left = vec![];
        for effect in effects {
            match effect {
                Effect::Answer(..) => {
                    if let Some(port) = &self.port {
                        send(port, vec![effect]);
                    }
                }
                Effect::CancelOpen => {
                    if let Some((_, worker)) = self.key.take() {
                        worker.cancel();
                        self.taken_back.push(worker);
                    }
                }
                Effect::Open { .. } | Effect::Run { .. } | Effect::Stop => left.push(effect),
            }
        }
        left
    }
}

fn send(port: &SudoPort, effects: Vec<Effect>) {
    for effect in effects {
        if let Effect::Answer(id, step) = effect {
            if let Err(e) = port.answer(id, step) {
                log::warn!("sudo: an answer was not sent: {e}");
            }
        }
    }
}

pub fn paint(frame: &mut Snapshot, rows: &[Row], g: Greys) -> bool {
    let (cols, all) = (frame.cols as usize, frame.rows as usize);
    let fits = rows.iter().all(|r| drawn(&r.text()) + 2 <= cols);
    if rows.is_empty() || rows.len() > all || !fits || frame.cells.len() < cols * all {
        return false;
    }
    for (k, row) in rows.iter().enumerate() {
        let y = all - rows.len() + k;
        let cells = &mut frame.cells[y * cols..(y + 1) * cols];
        let from = if row.from_left { 0 } else { cols - drawn(&row.text()) - 2 };
        cells[from..].fill(ui::blank(g.normal, g.bar));
        let mut x = from + 1;
        for (tone, text) in &row.parts {
            let fg = match tone {
                Tone::Ask => g.ask,
                Tone::Strong => g.strong,
                Tone::Normal => g.normal,
                Tone::Dim => g.dim,
            };
            x = ui::put(cells, x, text, fg, g.bar, false);
        }
        for c in &mut cells[from..] {
            c.flags.0 |= CellFlags::HAETTY_UI;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::plan::tests::plan;
    use super::super::plan::Notice;
    use super::*;

    fn frame(cols: u16, rows: u16) -> Snapshot {
        let cell = haetty_core::Cell { text: "x".into(), ..Default::default() };
        Snapshot { cols, rows, cells: vec![cell; cols as usize * rows as usize], ..Default::default() }
    }

    fn text(f: &Snapshot, y: usize) -> String {
        let cols = f.cols as usize;
        f.cells[y * cols..(y + 1) * cols]
            .iter()
            .map(|c| if c.text.is_empty() { " " } else { c.text.as_str() })
            .collect()
    }

    fn greys() -> Greys {
        Greys::new(
            haetty_core::Rgb { r: 220, g: 220, b: 220 },
            haetty_core::Rgb { r: 10, g: 10, b: 10 },
            &[haetty_core::Rgb { r: 1, g: 2, b: 3 }; 16],
        )
    }

    #[test]
    fn the_line_is_painted_on_the_last_rows_whole_or_not_at_all() {
        let p = plan("testhost", &["systemctl", "restart", "nginx"]);
        let g = greys();
        let one = p.waiting(100).unwrap();
        let mut f = frame(100, 4);
        assert!(paint(&mut f, &one, g));
        let shown = " sudo on testhost as tester: systemctl restart nginx · touch the key to run · Esc: refuse ";
        let x0 = 100 - shown.chars().count();
        assert_eq!(text(&f, 3), format!("{}{shown}", "x".repeat(x0)));
        assert_eq!(text(&f, 2), "x".repeat(100), "one row, the row above is the program's");
        let at = |f: &Snapshot, y: usize, x: usize| f.cells[y * f.cols as usize + x].clone();
        assert_eq!((at(&f, 3, x0 + 1).fg, at(&f, 3, x0).bg), (Some(g.ask), Some(g.bar)));
        assert_eq!(at(&f, 3, x0 + 29).fg, Some(g.strong), "the command");
        assert_eq!(at(&f, 3, 98).fg, Some(g.normal), "the keys");
        assert!(at(&f, 3, x0).flags.has(CellFlags::HAETTY_UI) && !at(&f, 3, x0 - 1).flags.has(CellFlags::HAETTY_UI));

        let two = p.waiting(70).unwrap();
        let mut f = frame(70, 4);
        assert!(paint(&mut f, &two, g));
        let top = " sudo on testhost as tester · touch the key to run · Esc: refuse ";
        assert_eq!(text(&f, 2).trim_start_matches('x'), top);
        assert_eq!(text(&f, 3), format!(" systemctl restart nginx{}", " ".repeat(46)));
        assert_eq!(text(&f, 1), "x".repeat(70));

        let before = frame(64, 4);
        let mut f = before.clone();
        assert!(!paint(&mut f, &two, g), "a row that does not fit is not cut");
        assert!(f.cells == before.cells, "and nothing of it is painted");
        let mut f = frame(100, 1);
        assert!(!paint(&mut f, &p.with("running", Tone::Normal, Tone::Normal, 20), g), "two rows on a one-row window");
        assert!(!paint(&mut frame(100, 4), &[], g));
    }

    #[test]
    fn a_notice_is_one_dim_row_at_the_right_of_the_last_row_whole_or_not_at_all() {
        let g = greys();
        let said = "the password store has not been made";
        let cols = said.chars().count() + 24;
        let rows = Notice::only(said).rows(cols).unwrap();
        assert_eq!(rows.len(), 1);
        let mut f = frame(cols as u16, 3);
        assert!(paint(&mut f, &rows, g));
        assert_eq!(text(&f, 2), format!("{} {said} ", "x".repeat(22)));
        assert_eq!(text(&f, 1), "x".repeat(cols), "no row is added, the row above is the program's");
        let at = |x: usize| f.cells[2 * cols + x].clone();
        assert_eq!((at(23).fg, at(cols - 2).fg, at(22).bg), (Some(g.dim), Some(g.dim), Some(g.bar)));
        assert!(at(22).flags.has(CellFlags::HAETTY_UI) && !at(21).flags.has(CellFlags::HAETTY_UI));
        assert!(Notice::only(said).rows(said.chars().count() + 2).is_some());
        assert!(Notice::only(said).rows(said.chars().count() + 1).is_none(), "a sentence is never cut");
    }

    #[test]
    fn a_row_is_measured_as_it_is_drawn_so_nothing_is_cut_at_the_row_s_end() {
        let g = greys();
        let said = "a\u{301}".repeat(10);
        let row = || vec![Row { from_left: false, parts: vec![(Tone::Dim, said.clone())] }];
        let mut f = frame(14, 3);
        assert!(!paint(&mut f, &row(), g), "20 cells and the two at the sides do not fit 14 columns");
        assert_eq!(text(&f, 2), "x".repeat(14), "and nothing was drawn");
        let mut f = frame(21, 3);
        assert!(!paint(&mut f, &row(), g));
        let mut f = frame(22, 3);
        assert!(paint(&mut f, &row(), g));
        assert_eq!(text(&f, 2), format!(" {said} "), "every character has its cell");
        let wide = || vec![Row { from_left: false, parts: vec![(Tone::Dim, "\u{d55c}\u{ae00}".to_string())] }];
        let mut f = frame(6, 3);
        assert!(paint(&mut f, &wide(), g));
        assert_eq!(text(&f, 2), " \u{d55c} \u{ae00}  ", "a wide character has two cells");
        let mut f = frame(5, 3);
        assert!(!paint(&mut f, &wide(), g));
    }

    #[test]
    fn an_event_of_the_line_shows_nothing_of_the_request() {
        let shown = format!("{:?}", In::Key { id: 7, turn: 1, given: true });
        assert_eq!(shown, "sudo key");
        assert_eq!(format!("{:?}", In::Gone { id: 7, link: Some("testhost".into()) }), "sudo gone");
    }
}

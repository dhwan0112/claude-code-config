use haetty_core::Cell;

use crate::ui::{blank, fit, put, Greys};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Opening,
    Consent,
    Showing,
    Closed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeskView {
    host: String,
    pub state: State,
    hint: bool,
}

fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

impl DeskView {
    pub fn new(host: &str) -> DeskView {
        DeskView { host: plain(host), state: State::Opening, hint: false }
    }

    pub fn title(&self) -> String {
        format!("{} desktop", self.host)
    }

    pub fn status(&self) -> Option<String> {
        let host = &self.host;
        match &self.state {
            State::Opening => Some(format!("opening the desktop of {host}")),
            State::Consent => Some(format!("waiting for the screen-sharing consent on {host}")),
            State::Showing => None,
            State::Closed(reason) => {
                let reason = plain(reason);
                Some(if reason.is_empty() {
                    format!("the desktop of {host} closed")
                } else {
                    format!("the desktop of {host} closed: {reason}")
                })
            }
        }
    }

    pub fn hint(&self) -> Option<String> {
        self.hint.then(|| format!("view only · RD1 sends no keys or mouse to {}", self.host))
    }

    pub fn reserved_rows(&self) -> u16 {
        u16::from(self.hint)
    }

    pub fn key_pressed(&mut self) -> bool {
        !std::mem::replace(&mut self.hint, true)
    }

    pub fn draw(&self, w: usize, h: usize, g: Greys) -> Vec<Vec<Cell>> {
        let mut rows = vec![vec![blank(g.dim, g.bg); w]; h];
        if let (Some(text), true) = (self.status(), h > 0) {
            put(&mut rows[0], 2, &fit(&text, w.saturating_sub(4)), g.dim, g.bg, false);
        }
        if let (Some(text), true) = (self.hint(), h > 0) {
            put(&mut rows[h - 1], 2, &fit(&text, w.saturating_sub(4)), g.dim, g.bg, false);
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(rows: &[Vec<Cell>], y: usize) -> String {
        rows[y]
            .iter()
            .map(|c| if c.text.is_empty() { " " } else { c.text.as_str() })
            .collect::<String>()
            .trim()
            .to_string()
    }

    fn greys() -> Greys {
        let t = haetty_core::theme::Theme::default();
        Greys::new(t.foreground, t.background, &t.palette)
    }

    #[test]
    fn each_state_says_what_the_tab_waits_for() {
        let mut v = DeskView::new("pauli");
        assert_eq!(v.title(), "pauli desktop");
        assert_eq!(v.status().as_deref(), Some("opening the desktop of pauli"));
        v.state = State::Consent;
        assert_eq!(v.status().as_deref(), Some("waiting for the screen-sharing consent on pauli"));
        v.state = State::Showing;
        assert_eq!(v.status(), None);
        v.state = State::Closed("the machine has no desktop".into());
        assert_eq!(v.status().as_deref(), Some("the desktop of pauli closed: the machine has no desktop"));
        v.state = State::Closed("a\nb\u{1b}[31m".into());
        assert_eq!(v.status().as_deref(), Some("the desktop of pauli closed: a b [31m"));
    }

    #[test]
    fn a_key_shows_the_view_only_hint_once_and_nothing_else_changes() {
        let mut v = DeskView::new("pauli");
        assert_eq!((v.hint(), v.reserved_rows()), (None, 0));
        assert!(v.key_pressed(), "the first key asks for a redraw");
        assert!(!v.key_pressed(), "the hint is shown once");
        assert_eq!(v.hint().as_deref(), Some("view only · RD1 sends no keys or mouse to pauli"));
        assert_eq!(v.reserved_rows(), 1);
        assert_eq!(v.state, State::Opening);
    }

    #[test]
    fn the_body_is_dim_text_on_the_background_and_the_hint_is_the_last_row() {
        let mut v = DeskView::new("pauli");
        v.key_pressed();
        let g = greys();
        let rows = v.draw(60, 6, g);
        assert_eq!(line(&rows, 0), "opening the desktop of pauli");
        assert_eq!(line(&rows, 5), "view only · RD1 sends no keys or mouse to pauli");
        for r in [0, 5] {
            assert!(rows[r].iter().filter(|c| !c.text.is_empty()).all(|c| c.fg == Some(g.dim) && c.bg == Some(g.bg)));
        }
        v.state = State::Showing;
        assert_eq!(line(&v.draw(60, 6, g), 0), "");
        assert!(v.draw(60, 0, g).is_empty());
        assert_eq!(line(&v.draw(12, 3, g), 2), "view on…");
    }
}

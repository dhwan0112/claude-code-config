use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::tasks::is_format;

pub const CAP: u64 = 1 << 20;
pub const TAB: usize = 4;
const REPLACEMENT: char = '\u{fffd}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Unreadable,
    TooBig,
    NotUtf8,
}

impl Problem {
    pub fn line(self) -> &'static str {
        match self {
            Problem::Unreadable => "the file could not be read",
            Problem::TooBig => "the file is over 1 MiB",
            Problem::NotUtf8 => "the file is not UTF-8 text",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileText {
    Lines(Vec<String>),
    Problem(Problem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Switch,
    Focus,
    Enter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Open,
    Done,
    Plain,
}

pub fn wants_read(trigger: Option<Trigger>, names_file: bool, folded: bool) -> bool {
    trigger.is_some() && names_file && !folded
}

fn line(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut col = 0;
    for c in raw.chars() {
        if c == '\t' {
            let n = TAB - col % TAB;
            out.extend(std::iter::repeat_n(' ', n));
            col += n;
            continue;
        }
        let c = if c.is_control() || is_format(c) || matches!(c, '\u{2028}' | '\u{2029}') { REPLACEMENT } else { c };
        col += crate::text_width(c);
        out.push(c);
    }
    out
}

pub fn lines(text: &str) -> Vec<String> {
    text.strip_prefix('\u{feff}').unwrap_or(text).lines().map(line).collect()
}

pub fn from_bytes(bytes: &[u8]) -> FileText {
    if bytes.len() as u64 > CAP {
        return FileText::Problem(Problem::TooBig);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => FileText::Lines(lines(text)),
        Err(_) => FileText::Problem(Problem::NotUtf8),
    }
}

pub fn read(path: &Path) -> FileText {
    let regular = std::fs::metadata(path).map(|m| m.is_file()).unwrap_or(false);
    let Some(file) = regular.then(|| File::open(path).ok()).flatten() else {
        return FileText::Problem(Problem::Unreadable);
    };
    let mut buf = Vec::new();
    match file.take(CAP + 1).read_to_end(&mut buf) {
        Ok(_) => from_bytes(&buf),
        Err(_) => FileText::Problem(Problem::Unreadable),
    }
}

pub fn mark_of(line: &str) -> Mark {
    let Some(rest) = line.trim_start().strip_prefix("- [") else { return Mark::Plain };
    let mut it = rest.chars();
    let state = it.next();
    let tail = it.as_str();
    let boxed = tail.strip_prefix(']').is_some_and(|t| t.is_empty() || t.starts_with(' '));
    match (state, boxed) {
        (Some(' '), true) => Mark::Open,
        (Some('x' | 'X'), true) => Mark::Done,
        _ => Mark::Plain,
    }
}

pub fn count(lines: &[String]) -> (usize, usize) {
    lines.iter().fold((0, 0), |(done, all), l| match mark_of(l) {
        Mark::Open => (done, all + 1),
        Mark::Done => (done + 1, all + 1),
        Mark::Plain => (done, all),
    })
}

pub fn max_scroll(total: usize, room: usize) -> usize {
    total.saturating_sub(room)
}

pub fn scrolled(scroll: usize, delta: isize, total: usize, room: usize) -> usize {
    scroll.saturating_add_signed(delta).min(max_scroll(total, room))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Vec<String> {
        lines(t)
    }

    #[test]
    fn control_and_format_characters_are_replaced_and_nothing_is_interpreted() {
        let out = text("a\x1b[31mred\x07\u{202e}b\u{200b}c\u{85}d\ré\u{2028}e");
        assert_eq!(out, ["a\u{fffd}[31mred\u{fffd}\u{fffd}b\u{fffd}c\u{fffd}d\u{fffd}é\u{fffd}e"]);
        for l in &out {
            assert!(!l.chars().any(|c| c.is_control() || is_format(c)), "{l:?}");
        }
    }

    #[test]
    fn lines_split_on_newlines_and_a_leading_byte_order_mark_goes() {
        assert_eq!(text("\u{feff}one\r\ntwo\n\nthree\n"), ["one", "two", "", "three"]);
        assert!(text("").is_empty());
    }

    #[test]
    fn tabs_expand_to_the_next_stop_counting_wide_characters() {
        assert_eq!(text("\tx"), ["    x"]);
        assert_eq!(text("ab\tx"), ["ab  x"]);
        assert_eq!(text("abcd\tx"), ["abcd    x"]);
        assert_eq!(text("日\tx"), ["日  x"]);
    }

    #[test]
    fn the_cap_is_one_mebibyte_exactly() {
        let at = vec![b'a'; CAP as usize];
        assert!(matches!(from_bytes(&at), FileText::Lines(l) if l.len() == 1 && l[0].len() == CAP as usize));
        let over = vec![b'a'; CAP as usize + 1];
        assert_eq!(from_bytes(&over), FileText::Problem(Problem::TooBig));
    }

    #[test]
    fn text_that_is_not_utf8_is_refused_with_its_own_line() {
        assert_eq!(from_bytes(&[b'o', b'k', 0xff, 0xfe]), FileText::Problem(Problem::NotUtf8));
        assert_eq!(from_bytes(b"fine"), FileText::Lines(vec!["fine".into()]));
        assert_eq!(Problem::NotUtf8.line(), "the file is not UTF-8 text");
        assert_eq!(Problem::TooBig.line(), "the file is over 1 MiB");
        assert_eq!(Problem::Unreadable.line(), "the file could not be read");
    }

    #[test]
    fn a_file_on_disk_is_read_up_to_the_cap_and_a_missing_or_special_one_is_unreadable() {
        let dir = haetty_testkit::run_dir("paneltext-read");
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("ok.txt");
        std::fs::write(&ok, "- [ ] a\n- [x] b\n").unwrap();
        assert_eq!(read(&ok), FileText::Lines(vec!["- [ ] a".into(), "- [x] b".into()]));
        let big = dir.join("big.txt");
        std::fs::write(&big, vec![b'x'; CAP as usize + 10]).unwrap();
        assert_eq!(read(&big), FileText::Problem(Problem::TooBig));
        let bin = dir.join("bin.txt");
        std::fs::write(&bin, [0x80u8, 0x81]).unwrap();
        assert_eq!(read(&bin), FileText::Problem(Problem::NotUtf8));
        assert_eq!(read(&dir.join("missing.txt")), FileText::Problem(Problem::Unreadable));
        assert_eq!(read(&dir), FileText::Problem(Problem::Unreadable));
    }

    #[test]
    fn nothing_is_read_without_a_trigger_a_named_file_and_an_open_panel() {
        for trigger in [Trigger::Switch, Trigger::Focus, Trigger::Enter] {
            assert!(wants_read(Some(trigger), true, false), "{trigger:?}");
            assert!(!wants_read(Some(trigger), false, false), "{trigger:?} without a file");
            assert!(!wants_read(Some(trigger), true, true), "{trigger:?} while folded");
        }
        assert!(!wants_read(None, true, false));
        assert!(!wants_read(None, false, true));
    }

    #[test]
    fn checkbox_lines_are_open_or_done_and_everything_else_is_plain() {
        let l = |s: &str| mark_of(s);
        assert_eq!(l("- [ ] a"), Mark::Open);
        assert_eq!(l("- [x] a"), Mark::Done);
        assert_eq!(l("- [X] a"), Mark::Done);
        assert_eq!(l("  - [ ] nested"), Mark::Open);
        assert_eq!(l("- [ ]"), Mark::Open);
        for plain in ["- [] a", "- [y] a", "- [x]a", "[ ] a", "* [ ] a", "- a", "", "Notes"] {
            assert_eq!(l(plain), Mark::Plain, "{plain:?}");
        }
        let all: Vec<String> = ["# plan", "- [ ] a", "- [x] b", "- [x] c", "", "- [ ] d", "- [ ] e", "- [ ] f"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(count(&all), (2, 6));
    }

    #[test]
    fn scrolling_stays_between_the_top_and_the_last_full_page() {
        assert_eq!(max_scroll(10, 4), 6);
        assert_eq!(max_scroll(3, 4), 0);
        assert_eq!(scrolled(0, -3, 10, 4), 0);
        assert_eq!(scrolled(5, 3, 10, 4), 6);
        assert_eq!(scrolled(2, 1, 10, 4), 3);
        assert_eq!(scrolled(2, -1, 10, 4), 1);
    }
}

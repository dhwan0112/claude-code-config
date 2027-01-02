use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::Path;

use crate::panelnotes::Notes;
use crate::tasks::is_format;

pub const CAP: u64 = 1 << 20;
pub const TAIL_CAP: u64 = 64 << 10;
pub const TAB: usize = 4;
const REPLACEMENT: char = '\u{fffd}';
const UTF16_MARKS: [[u8; 2]; 2] = [[0xff, 0xfe], [0xfe, 0xff]];
const CUT: &str = "…";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Missing,
    NotRegular,
    Unreadable,
    TooBig,
    NotUtf8,
}

impl Problem {
    pub fn line(self) -> &'static str {
        match self {
            Problem::Missing => "file not found",
            Problem::NotRegular => "not a regular file",
            Problem::Unreadable => "the file could not be read",
            Problem::TooBig => "the file is over 1 MiB",
            Problem::NotUtf8 => "the file is not UTF-8 text",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileText {
    Lines(Vec<String>),
    Notes(Notes),
    Problem(Problem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    Switch,
    Focus,
    Enter,
    TurnEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Open,
    Done,
    Plain,
}

pub fn takes(trigger: Trigger, tail: bool, scrolled_up: bool) -> bool {
    match trigger {
        Trigger::Switch | Trigger::Enter => true,
        Trigger::Focus => !(tail && scrolled_up),
        Trigger::TurnEnd => tail && !scrolled_up,
    }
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

fn open(path: &Path) -> Result<File, Problem> {
    let found = |e: std::io::Error| match e.kind() {
        ErrorKind::NotFound => Problem::Missing,
        _ => Problem::Unreadable,
    };
    if !std::fs::metadata(path).map_err(found)?.is_file() {
        return Err(Problem::NotRegular);
    }
    File::open(path).map_err(found)
}

pub fn read(path: &Path) -> FileText {
    let file = match open(path) {
        Ok(file) => file,
        Err(p) => return FileText::Problem(p),
    };
    let mut buf = Vec::new();
    match file.take(CAP + 1).read_to_end(&mut buf) {
        Ok(_) => from_bytes(&buf),
        Err(_) => FileText::Problem(Problem::Unreadable),
    }
}

fn colour_code(rest: &str) -> Option<usize> {
    let body = rest.strip_prefix("\u{1b}[")?;
    let end = body.find(|c: char| !(c.is_ascii_digit() || matches!(c, ';' | ':')))?;
    matches!(body.as_bytes()[end], b'm' | b'K').then_some(2 + end + 1)
}

fn without_colours(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        let skip = colour_code(rest).unwrap_or_else(|| {
            out.push(c);
            c.len_utf8()
        });
        rest = &rest[skip..];
    }
    out
}

fn tail_line(raw: &str) -> String {
    let plain = without_colours(raw);
    line(plain.rsplit('\r').find(|part| !part.is_empty()).unwrap_or_default())
}

pub fn tail_from_bytes(bytes: &[u8], cut: bool, most: usize) -> Vec<String> {
    let first_end = bytes.iter().position(|b| *b == b'\n').map(|at| at + 1).filter(|at| *at < bytes.len());
    let (from, mark) = match (cut, first_end) {
        (false, _) => (0, ""),
        (true, Some(at)) => (at, ""),
        (true, None) => (bytes.iter().take_while(|b| **b & 0xc0 == 0x80).count(), CUT),
    };
    let text = String::from_utf8_lossy(&bytes[from..]);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.strip_suffix('\n').unwrap_or(text);
    if text.is_empty() {
        return vec![];
    }
    let mut out: Vec<String> = text.rsplit('\n').take(most).map(tail_line).collect();
    out.reverse();
    if let Some(first) = out.first_mut() {
        first.insert_str(0, mark);
    }
    out
}

fn end_of(mut file: File, most: usize) -> std::io::Result<FileText> {
    let len = file.metadata()?.len();
    let mut head = Vec::new();
    file.by_ref().take(2).read_to_end(&mut head)?;
    if UTF16_MARKS.iter().any(|m| head == m) {
        return Ok(FileText::Problem(Problem::NotUtf8));
    }
    let from = len.saturating_sub(TAIL_CAP);
    file.seek(SeekFrom::Start(from))?;
    let mut buf = Vec::new();
    file.take(len - from).read_to_end(&mut buf)?;
    Ok(FileText::Lines(tail_from_bytes(&buf, from > 0, most)))
}

pub fn read_tail(path: &Path, most: usize) -> FileText {
    match open(path) {
        Ok(file) => end_of(file, most).unwrap_or(FileText::Problem(Problem::Unreadable)),
        Err(p) => FileText::Problem(p),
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

pub fn tail_room(room: usize) -> usize {
    if room > 1 {
        room - 1
    } else {
        room
    }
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
        assert_eq!(Problem::Missing.line(), "file not found");
        assert_eq!(Problem::NotRegular.line(), "not a regular file");
    }

    #[test]
    fn a_file_on_disk_is_read_up_to_the_cap_and_a_missing_or_special_one_is_named() {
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
        assert_eq!(read(&dir.join("missing.txt")), FileText::Problem(Problem::Missing));
        assert_eq!(read(&dir), FileText::Problem(Problem::NotRegular));
    }

    fn tail(t: &str) -> Vec<String> {
        tail_from_bytes(t.as_bytes(), false, 40)
    }

    #[test]
    fn a_tail_is_the_last_lines_in_their_order() {
        assert_eq!(tail_from_bytes(b"1\n2\n3\n4\n", false, 2), ["3", "4"]);
        assert_eq!(tail("1\r\n\n2"), ["1", "", "2"]);
        assert_eq!(tail("\u{feff}one\n"), ["one"]);
        assert!(tail("").is_empty());
        assert!(tail("\n").is_empty());
    }

    #[test]
    fn a_tail_drops_colour_codes_and_keeps_other_control_characters_visible() {
        assert_eq!(tail("\u{1b}[1;31mFAILED\u{1b}[0m x"), ["FAILED x"]);
        assert_eq!(tail("\u{1b}[01;35m\u{1b}[Kwarning:\u{1b}[m\u{1b}[K a"), ["warning: a"]);
        assert_eq!(tail("a\u{1b}[2Jb\u{7}c\u{1b}[31"), ["a\u{fffd}[2Jb\u{fffd}c\u{fffd}[31"]);
        assert_eq!(text("\u{1b}[31mred"), ["\u{fffd}[31mred"]);
    }

    #[test]
    fn a_line_drawn_over_itself_shows_its_last_state() {
        assert_eq!(tail("10%\r50%\r100%\r\nnext"), ["100%", "next"]);
        assert_eq!(tail("50%\r"), ["50%"]);
        assert_eq!(tail("50%\r\u{1b}[K"), ["50%"]);
        assert_eq!(tail("\r\r\n"), [""]);
    }

    #[test]
    fn a_tail_cut_inside_a_line_starts_at_the_next_one() {
        assert_eq!(tail_from_bytes(b"half\nwhole\n", true, 40), ["whole"]);
        assert_eq!(tail_from_bytes(b"one long line\n", true, 40), ["…one long line"]);
        assert_eq!(tail_from_bytes(&"한글".as_bytes()[1..], true, 40), ["…글"]);
    }

    #[test]
    fn a_tail_replaces_only_the_bytes_that_are_not_utf8() {
        assert_eq!(tail_from_bytes(b"ok \xc7 end\nnext", false, 40), ["ok \u{fffd} end", "next"]);
    }

    #[test]
    fn a_tail_reads_the_end_of_a_file_over_any_cap_and_names_what_it_cannot_read() {
        let dir = haetty_testkit::run_dir("paneltext-tail");
        std::fs::create_dir_all(&dir).unwrap();
        let big = dir.join("big.log");
        let all: String = (0..200_000).map(|i| format!("line {i}\n")).collect();
        assert!(all.len() as u64 > CAP);
        std::fs::write(&big, &all).unwrap();
        assert_eq!(read_tail(&big, 2), FileText::Lines(vec!["line 199998".into(), "line 199999".into()]));
        let edge = dir.join("edge.log");
        std::fs::write(&edge, vec![b'x'; TAIL_CAP as usize]).unwrap();
        assert!(matches!(read_tail(&edge, 40), FileText::Lines(l) if l[0].len() == TAIL_CAP as usize));
        std::fs::write(&edge, vec![b'x'; TAIL_CAP as usize + 1]).unwrap();
        assert!(matches!(read_tail(&edge, 40), FileText::Lines(l) if l.len() == 1 && l[0].starts_with(CUT)));
        let wide = dir.join("wide.log");
        let utf16 = |text: &str| -> Vec<u8> {
            "\u{feff}".encode_utf16().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect()
        };
        for body in ["short\n".to_string(), "long\n".repeat(20_000)] {
            std::fs::write(&wide, utf16(&body)).unwrap();
            assert_eq!(read_tail(&wide, 40), FileText::Problem(Problem::NotUtf8));
        }
        assert_eq!(read_tail(&dir.join("missing.log"), 40), FileText::Problem(Problem::Missing));
        assert_eq!(read_tail(&dir, 40), FileText::Problem(Problem::NotRegular));
    }

    #[test]
    fn nothing_is_read_without_a_trigger_a_named_file_and_an_open_panel() {
        for trigger in [Trigger::Switch, Trigger::Focus, Trigger::Enter, Trigger::TurnEnd] {
            assert!(wants_read(Some(trigger), true, false), "{trigger:?}");
            assert!(!wants_read(Some(trigger), false, false), "{trigger:?} without a file");
            assert!(!wants_read(Some(trigger), true, true), "{trigger:?} while folded");
        }
        assert!(!wants_read(None, true, false));
        assert!(!wants_read(None, false, true));
    }

    #[test]
    fn a_turn_end_reads_only_a_tail_and_nothing_moves_a_tail_that_is_scrolled_up() {
        for up in [false, true] {
            assert!(!takes(Trigger::TurnEnd, false, up));
            assert_eq!(takes(Trigger::TurnEnd, true, up), !up);
            assert!(takes(Trigger::Focus, false, up));
            assert_eq!(takes(Trigger::Focus, true, up), !up);
            for tail in [false, true] {
                assert!(takes(Trigger::Switch, tail, up) && takes(Trigger::Enter, tail, up));
            }
        }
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

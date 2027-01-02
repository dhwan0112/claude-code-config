use std::ops::Range;
use std::path::Path;

use crate::paneltext::{self, FileText, Mark};
use crate::ui::cell_width;

const REACH: usize = 1024;
const NESTED: usize = 4;
const LEAST: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    Dim,
    Heading,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    text: String,
    look: Look,
    hang: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    line: usize,
    pad: usize,
    part: Range<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notes {
    lines: Vec<Line>,
    rows: Vec<Row>,
    laid: Option<(usize, bool)>,
}

impl Notes {
    pub fn of(lines: &[String]) -> Notes {
        let mut fence = None;
        Notes { lines: lines.iter().map(|l| line_of(l.trim_end(), &mut fence)).collect(), ..Notes::default() }
    }

    pub fn lay(&mut self, cols: usize, wrap: bool) {
        let cols = cols.max(LEAST);
        if self.laid == Some((cols, wrap)) {
            return;
        }
        self.laid = Some((cols, wrap));
        self.rows.clear();
        for (at, line) in self.lines.iter().enumerate() {
            if wrap {
                let hang = line.hang.min(cols / 2);
                self.rows.extend(wrapped(&line.text, hang, cols).map(|(pad, part)| Row { line: at, pad, part }));
            } else {
                self.rows.push(Row { line: at, pad: 0, part: 0..line.text.len() });
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn rows_from(&self, at: usize) -> impl Iterator<Item = (usize, &str, Look)> {
        self.rows.iter().skip(at).map(|r| {
            let line = &self.lines[r.line];
            (r.pad, &line.text[r.part.clone()], line.look)
        })
    }
}

pub fn read(path: &Path) -> FileText {
    match paneltext::read(path) {
        FileText::Lines(lines) => FileText::Notes(Notes::of(&lines)),
        other => other,
    }
}

fn run(text: &str, c: char) -> usize {
    text.len() - text.trim_start_matches(c).len()
}

fn fence_of(text: &str) -> Option<(char, usize)> {
    let c = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = run(text, c);
    (n >= 3 && !(c == '`' && text[n..].contains('`'))).then_some((c, n))
}

fn is_heading(text: &str) -> bool {
    let n = run(text, '#');
    (1..=6).contains(&n) && (text.len() == n || text[n..].starts_with(' '))
}

fn line_of(raw: &str, fence: &mut Option<(char, usize)>) -> Line {
    let body = raw.trim_start_matches(' ');
    let indent = raw.len() - body.len();
    let as_is = |look| Line { text: raw.to_string(), look, hang: indent };
    if let Some((c, n)) = *fence {
        let close = run(body, c);
        if close >= n && close == body.len() {
            *fence = None;
        }
        return as_is(Look::Dim);
    }
    if let Some(open) = fence_of(body) {
        *fence = Some(open);
        return as_is(Look::Dim);
    }
    let with = |look, hang| Line { text: inline(raw, NESTED), look, hang };
    if body.starts_with('>') {
        return with(Look::Dim, indent + 2);
    }
    if is_heading(body) {
        return with(Look::Heading, indent);
    }
    match paneltext::mark_of(raw) {
        Mark::Done => return with(Look::Dim, indent + 6),
        Mark::Open => return with(Look::Plain, indent + 6),
        Mark::Plain => {}
    }
    match body.strip_prefix("- ").or_else(|| body.strip_prefix("* ")) {
        Some(item) => Line {
            text: format!("{}· {}", " ".repeat(indent), inline(item, NESTED)),
            look: Look::Plain,
            hang: indent + 2,
        },
        None => with(Look::Plain, indent),
    }
}

fn closing(text: &str, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut skip = false;
    for (at, b) in text.bytes().enumerate().take(REACH) {
        if std::mem::take(&mut skip) {
            continue;
        }
        if b == b'\\' {
            skip = true;
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

fn link_at(text: &str) -> Option<(&str, usize)> {
    let end = closing(text, b'[', b']')?;
    let target = text[end + 1..].starts_with('(').then(|| closing(&text[end + 1..], b'(', b')'))??;
    let label = &text[1..end];
    (!label.trim().is_empty()).then_some((label, end + 1 + target + 1))
}

fn code_span(text: &str) -> usize {
    let n = run(text, '`');
    let mut at = n;
    while at < text.len().min(REACH) {
        let Some(next) = text[at..].find('`') else { break };
        at += next;
        let close = run(&text[at..], '`');
        at += close;
        if close == n {
            return at;
        }
    }
    n
}

fn inline(text: &str, nested: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        let rest = &text[at..];
        let image = usize::from(rest.starts_with("!["));
        let link = (nested > 0 && (c == '[' || image == 1)).then(|| link_at(&rest[image..])).flatten();
        if let Some((label, n)) = link {
            out.push_str(&inline(label, nested - 1));
            at += image + n;
            continue;
        }
        let n = match c {
            '`' => code_span(rest),
            '\\' => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            _ => c.len_utf8(),
        };
        out.push_str(&rest[..n]);
        at += n;
    }
    out
}

fn head_of(text: &str) -> usize {
    let indent = run(text, ' ');
    let body = &text[indent..];
    let marker = match paneltext::mark_of(text) {
        Mark::Plain if body.starts_with("· ") => "· ".len(),
        Mark::Plain if body.starts_with("> ") => 2,
        Mark::Plain => 0,
        Mark::Open | Mark::Done => 6,
    };
    (indent + marker).min(text.len())
}

fn wrapped(text: &str, hang: usize, cols: usize) -> impl Iterator<Item = (usize, Range<usize>)> + '_ {
    let mut next = Some((0, 0, head_of(text)));
    std::iter::from_fn(move || {
        let (pad, from, floor) = next.take()?;
        let mut used = pad;
        let mut space = None;
        for (i, c) in text[from..].char_indices() {
            let at = from + i;
            if used + cell_width(c) > cols {
                let cut = if c == ' ' { at } else { space.unwrap_or(at) };
                let start = cut + run(&text[cut..], ' ');
                next = (start < text.len()).then_some((hang, start, start));
                return Some((pad, from..from + text[from..cut].trim_end_matches(' ').len()));
            }
            if c == ' ' && at >= floor {
                space = Some(at);
            }
            used += cell_width(c);
        }
        Some((pad, from..text.len()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::width;

    fn laid(text: &str, cols: usize, wrap: bool) -> Vec<(String, Look)> {
        let mut n = Notes::of(&paneltext::lines(text));
        n.lay(cols, wrap);
        let rows: Vec<_> = n.rows_from(0).map(|(pad, t, look)| (format!("{}{t}", " ".repeat(pad)), look)).collect();
        assert_eq!(rows.len(), n.len());
        rows
    }

    fn rows(text: &str, cols: usize) -> Vec<String> {
        laid(text, cols, true).into_iter().map(|(t, _)| t).collect()
    }

    fn one(text: &str) -> (String, Look) {
        let all = laid(text, 200, true);
        assert_eq!(all.len(), 1, "{all:?}");
        all[0].clone()
    }

    #[test]
    fn headings_lists_checkboxes_and_quotes_have_their_look() {
        for (written, shown, look) in [
            ("# Plan", "# Plan", Look::Heading),
            ("###### six", "###### six", Look::Heading),
            ("####### seven", "####### seven", Look::Plain),
            ("#tag", "#tag", Look::Plain),
            ("- item", "· item", Look::Plain),
            ("  * item", "  · item", Look::Plain),
            ("-item", "-item", Look::Plain),
            ("---", "---", Look::Plain),
            ("- [ ] open", "- [ ] open", Look::Plain),
            ("- [x] done", "- [x] done", Look::Dim),
            ("> said", "> said", Look::Dim),
            ("**bold** and _thin_", "**bold** and _thin_", Look::Plain),
            ("<b>html</b>", "<b>html</b>", Look::Plain),
        ] {
            assert_eq!(one(written), (shown.to_string(), look), "{written:?}");
        }
    }

    #[test]
    fn a_fence_is_dim_and_as_written_until_it_closes() {
        let text = "```rust\n# no heading\n- [a](b)\n~~~\n``\n````\n# heading";
        let all = laid(text, 80, true);
        assert!(all[..6].iter().all(|(_, look)| *look == Look::Dim), "{all:?}");
        assert_eq!((all[1].0.as_str(), all[2].0.as_str()), ("# no heading", "- [a](b)"));
        assert_eq!(all[6].1, Look::Heading);
        assert_eq!(laid("```a``` b\n# heading", 80, true)[1].1, Look::Heading);
        assert_eq!(laid("~~~\nopen to the end", 80, true)[1].1, Look::Dim);
    }

    #[test]
    fn links_and_images_show_their_text_only() {
        for (written, shown) in [
            ("see [the docs](https://a.example/x_(y)) now", "see the docs now"),
            ("![a chart](c.png)", "a chart"),
            ("[![badge](b.svg)](https://a.example)", "badge"),
            ("- [name](x)", "· name"),
            ("`[a](b)` [c](d)", "`[a](b)` c"),
            ("``a ` [a](b)`` [c](d)", "``a ` [a](b)`` c"),
            ("\\[a](b)", "\\[a](b)"),
            ("![](c.png) []( d)", "![](c.png) []( d)"),
            ("[a] (b) [c][d] [e](f", "[a] (b) [c][d] [e](f"),
            ("a ` b [c](d)", "a ` b c"),
            ("[한글](u) 끝\\", "한글 끝\\"),
        ] {
            assert_eq!(one(written).0, shown, "{written:?}");
        }
    }

    #[test]
    fn text_wraps_at_spaces_and_a_list_item_hangs_under_its_text() {
        assert_eq!(rows("one two three", 8), ["one two", "three"]);
        assert_eq!(rows("one  two   three", 8), ["one  two", "three"]);
        assert_eq!(rows("- one two three", 9), ["· one two", "  three"]);
        assert_eq!(rows("- [ ] one two", 12), ["- [ ] one", "      two"]);
        assert_eq!(rows("> one two", 6), ["> one", "  two"]);
        assert_eq!(rows("- abcdefghij", 8), ["· abcdef", "  ghij"]);
        assert_eq!(rows("abcdefghij kl", 4), ["abcd", "efgh", "ij", "kl"]);
        assert_eq!(rows("한글 문장", 5), ["한글", "문장"]);
        assert_eq!(rows("한글문장", 5), ["한글", "문장"]);
        assert_eq!(rows("a\n\nb  ", 8), ["a", "", "b"]);
    }

    #[test]
    fn every_row_fits_and_no_word_is_lost_at_any_width() {
        let text = "# A heading of words\n- a list item 한글 문장 with-a-very-long-word-in-it\n      - [x] deep done\n> quote quote\n                    far\nplain";
        let words = |s: &str| s.chars().filter(|c| *c != ' ').collect::<String>();
        let whole = words(&laid(text, 500, true).into_iter().map(|(t, _)| t).collect::<String>());
        for cols in 0..60 {
            let all = rows(text, cols);
            assert!(all.iter().all(|r| width(r) <= cols.max(LEAST)), "{cols}: {all:?}");
            assert_eq!(words(&all.concat()), whole, "{cols}");
        }
    }

    #[test]
    fn without_wrap_a_line_is_one_row() {
        let all = laid("- one two three four\n\nb", 6, false);
        assert_eq!(all.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>(), ["· one two three four", "", "b"]);
    }

    #[test]
    fn a_new_width_lays_the_rows_again() {
        let mut n = Notes::of(&["one two".to_string()]);
        assert_eq!((n.len(), n.is_empty()), (0, false));
        n.lay(20, true);
        assert_eq!(n.len(), 1);
        n.lay(4, true);
        assert_eq!(n.len(), 2);
        n.lay(4, false);
        assert_eq!(n.len(), 1);
        assert!(Notes::of(&[]).is_empty());
    }

    #[test]
    fn a_line_of_open_marks_as_long_as_the_cap_is_read_in_bounded_steps() {
        for mark in ["[", "![", "`a``", "[[a](b)", "\\"] {
            let text = mark.repeat(50_000 / mark.len());
            assert!(!inline(&text, NESTED).is_empty());
        }
    }

    #[test]
    fn a_file_is_read_as_notes_and_its_problems_stay() {
        let dir = haetty_testkit::run_dir("panelnotes-read");
        std::fs::create_dir_all(&dir).unwrap();
        let ok = dir.join("ok.md");
        std::fs::write(&ok, "# a\u{1b}[31m\n").unwrap();
        let FileText::Notes(mut n) = read(&ok) else { panic!("not notes") };
        n.lay(40, true);
        assert_eq!(n.rows_from(0).next(), Some((0, "# a\u{fffd}[31m", Look::Heading)));
        assert_eq!(read(&dir.join("missing.md")), FileText::Problem(paneltext::Problem::Missing));
        assert_eq!(read(&dir), FileText::Problem(paneltext::Problem::NotRegular));
    }
}

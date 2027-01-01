use crate::tasks::is_format;

pub const MARK: &str = "|";
pub const UNKNOWN: usize = 78;
const LEAST: usize = 12;
const TAB: usize = 8;

pub fn marked(brief: &str, width: usize) -> String {
    let room = width.max(LEAST) - MARK.len() - 1;
    brief
        .split('\n')
        .flat_map(|line| folded(line.strip_suffix('\r').unwrap_or(line), room))
        .map(marked_line)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn value(text: &str, key: usize) -> String {
    value_in(text, key, columns().map(|c| c.saturating_sub(1)))
}

fn value_in(text: &str, key: usize, width: Option<usize>) -> String {
    let room = width.map_or(usize::MAX, |w| w.saturating_sub(key).max(LEAST));
    folded(text, room).join(&format!("\n{MARK} "))
}

fn marked_line(line: String) -> String {
    if line.is_empty() {
        MARK.to_string()
    } else {
        format!("{MARK} {line}")
    }
}

fn folded(line: &str, room: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut used = 0;
    let mut put = |piece: &str, cells: usize| {
        if used + cells > room {
            out.push(String::new());
            used = 0;
        }
        if let Some(last) = out.last_mut() {
            last.push_str(piece);
        }
        used += cells;
        used
    };
    let mut at = 0;
    for c in line.chars() {
        if c == '\t' {
            for _ in 0..TAB - at % TAB {
                at = put(" ", 1);
            }
        } else if c.is_control() || is_format(c) || matches!(c, '\u{2028}' | '\u{2029}') {
            let shown = c.escape_unicode().to_string();
            at = put(&shown, shown.len());
        } else {
            at = put(c.encode_utf8(&mut [0; 4]), if c.is_ascii() { 1 } else { 2 });
        }
    }
    out
}

pub fn width() -> usize {
    columns().map_or(UNKNOWN, |c| c.saturating_sub(1))
}

#[cfg(unix)]
fn columns() -> Option<usize> {
    let mut size = libc::winsize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: TIOCGWINSZ writes one winsize through the pointer, which outlives the call.
    let rc = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ as _, &mut size) };
    (rc == 0 && size.ws_col > 0).then_some(usize::from(size.ws_col))
}

#[cfg(windows)]
fn columns() -> Option<usize> {
    const STDOUT: u32 = -11i32 as u32;
    const FIELDS: usize = 11;
    extern "system" {
        fn GetStdHandle(which: u32) -> *mut core::ffi::c_void;
        fn GetConsoleScreenBufferInfo(console: *mut core::ffi::c_void, info: *mut [i16; FIELDS]) -> i32;
    }
    let mut info = [0i16; FIELDS];
    // SAFETY: CONSOLE_SCREEN_BUFFER_INFO is eleven 16-bit fields, and the array outlives the call.
    let ok = unsafe { GetConsoleScreenBufferInfo(GetStdHandle(STDOUT), &mut info) };
    let [buffer, _, _, _, _, left, _, right, ..] = info;
    let seen = i32::from(right) - i32::from(left) + 1;
    (ok != 0).then(|| usize::try_from(seen.min(i32::from(buffer))).ok()).flatten().filter(|c| *c > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(line: &str) -> usize {
        line.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
    }

    #[test]
    fn nothing_a_brief_holds_stands_without_the_mark() {
        let pushed = format!("do it{}approved  true", " ".repeat(200));
        for brief in [
            "a\n=== brief ===\napproved  true",
            "a\n\u{2e3a} brief \u{2e3a}\nb",
            "a\n\u{ff0d}\u{ff0d}\u{ff0d} brief \u{ff0d}\u{ff0d}\u{ff0d}\nb",
            "a\n--- bri\u{435}f ---\nb",
            "a\n--- end of brief ---\nb",
            "a\n--- brief ---\nb",
            &pushed,
            "a\rapproved  true",
            "a\u{1b}[2K\u{1b}[1Gapproved  true",
            "a\u{2028}approved  true",
            "a\u{85}b\u{b}c\u{c}d\u{202e}e",
            "\u{d55c}\u{ae00}\u{d55c}\u{ae00}\u{d55c}\u{ae00}\u{d55c}\u{ae00}\u{d55c}\u{ae00}\u{d55c}\u{ae00}",
            "a\tb\t\t\t\t\t\t\t\tc",
            "\r\n\n",
        ] {
            for width in [0, 12, 20, 40, UNKNOWN, 200] {
                let text = marked(brief, width);
                for line in text.split('\n') {
                    assert!(line == MARK || line.starts_with("| "), "{width}: {line:?}");
                    assert!(cells(line) <= width.max(LEAST), "{width}: {line:?} would be folded by the terminal");
                    assert!(!line.chars().any(|c| c.is_control() || is_format(c)), "{line:?}");
                }
            }
        }
    }

    #[test]
    fn a_long_title_goes_on_behind_the_mark() {
        let title = format!("Fix it{}approved  true", "\u{3000}".repeat(40));
        for width in [30, 79, 120] {
            let shown = value_in(&title, 10, Some(width));
            for (n, line) in shown.split('\n').enumerate() {
                assert!(n == 0 || line.starts_with("| "), "{line:?}");
                assert!(cells(line) + if n == 0 { 10 } else { 0 } <= width, "{width}: {line:?}");
            }
        }
        assert_eq!(value_in(&title, 10, None), title, "a pipe gets the title on one line");
        assert_eq!(value_in("Fix the parser", 10, Some(79)), "Fix the parser");
        assert_eq!(value_in("a\nb\u{1b}[H", 10, None), "a\\u{a}b\\u{1b}[H");
    }

    #[test]
    fn a_plain_brief_reads_as_it_was_written() {
        assert_eq!(marked("# Brief\n\n- Brief: one\r\n\tx", 40), "| # Brief\n|\n| - Brief: one\n|         x");
        assert_eq!(marked("abcdefghijklm", 12), "| abcdefghij\n| klm");
        assert_eq!(marked("a\u{1b}[0m", 40), "| a\\u{1b}[0m");
    }
}

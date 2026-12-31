use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

pub struct Input(BufReader<Answers<std::io::Stdin>>);

impl Read for Input {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl BufRead for Input {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        self.0.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.0.consume(n)
    }
}

struct Answers<R> {
    first: R,
    then: fn() -> Option<String>,
}

impl<R: Read> Read for Answers<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.first.read(buf)?;
        if n > 0 || buf.is_empty() {
            return Ok(n);
        }
        let line = (self.then)().unwrap_or_default();
        let n = line.len().min(buf.len());
        buf[..n].copy_from_slice(&line.as_bytes()[..n]);
        Ok(n)
    }
}

fn input() -> Input {
    Input(BufReader::new(Answers { first: std::io::stdin(), then: terminal_line }))
}

#[cfg(windows)]
fn terminal_line() -> Option<String> {
    from_tab().then(crate::parent_console_line).flatten()
}

#[cfg(not(windows))]
fn terminal_line() -> Option<String> {
    None
}

#[cfg(windows)]
fn from_tab() -> bool {
    crate::FROM_TAB_TERMINAL.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(any(windows, test))]
fn can_ask(from_tab: bool, input_given: bool, output_shown: bool) -> bool {
    output_shown && (from_tab || input_given)
}

fn refusal(command: &str) -> String {
    format!(
        "haetty {command}: this command shows what it will do and waits for an answer, and from here it cannot do both. Nothing was read or changed. Run it in the shell of a haetty tab."
    )
}

pub fn gate(command: &str) -> Input {
    if_answerable().unwrap_or_else(|| {
        #[cfg(windows)]
        if !crate::windows_console(true) {
            log::warn!("{}", refusal(command));
            std::process::exit(2);
        }
        crate::exit_with(&refusal(command), 2)
    })
}

pub fn if_answerable() -> Option<Input> {
    #[cfg(windows)]
    {
        let input_given = crate::std_input_given();
        let output_shown = crate::windows_console(false) && !crate::output_thrown_away();
        if !can_ask(from_tab(), input_given, output_shown) {
            return None;
        }
    }
    attach_tab();
    Some(input())
}

pub fn attach_tab() {
    #[cfg(windows)]
    if from_tab() {
        crate::attach_parent_console();
    }
}

pub fn tab_program() -> String {
    let me = std::env::current_exe().unwrap_or_else(|_| "haetty".into());
    let run = if cfg!(windows) { haetty_daemon::Config::default_for_user().ok().map(|c| c.run_dir) } else { None };
    run.and_then(|d| console_twin(&d, &me)).unwrap_or(me).to_string_lossy().into_owned()
}

fn console_twin(run_dir: &Path, me: &Path) -> Option<PathBuf> {
    let dir = run_dir.join("bin");
    let twin = dir.join("haetty.exe");
    let named = std::fs::read_to_string(dir.join(haetty_cc::proxy::WINDOWS_TARGET_FILE)).ok()?;
    let same = std::fs::canonicalize(named.trim()).ok()? == std::fs::canonicalize(me).ok()?;
    (same && twin.is_file()).then_some(twin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_needs_a_place_to_be_read_and_someone_to_answer() {
        assert!(can_ask(true, false, true), "a tab's shell: the answer comes from its terminal");
        assert!(can_ask(false, true, true), "an answer handed over, the plan on the screen or in a file");
        assert!(!can_ask(false, false, true), "a shell that does not wait would get the answer");
        assert!(!can_ask(false, true, false), "an Enter handed over must not agree to a plan nobody saw");
        assert!(!can_ask(true, true, false) && !can_ask(false, false, false));
        assert!(refusal("remote install").starts_with("haetty remote install: "));
    }

    #[test]
    fn the_tab_s_terminal_answers_only_when_the_input_has_ended() {
        let mut given = BufReader::new(Answers { first: &b"one\n"[..], then: || Some("\r\n".into()) });
        let mut line = String::new();
        assert_eq!((given.read_line(&mut line).unwrap(), line.as_str()), (4, "one\n"));
        line.clear();
        let n = given.read_line(&mut line).unwrap();
        assert!(crate::remote_install::is_enter(&line, n), "{line:?}");
        let mut nobody = BufReader::new(Answers { first: &b""[..], then: || None });
        line.clear();
        let n = nobody.read_line(&mut line).unwrap();
        assert!(n == 0 && !crate::remote_install::is_enter(&line, n));
    }

    fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().map(Result::unwrap) {
            let p = e.path();
            if p.is_dir() {
                sources(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                let src = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
                out.push((p.file_name().unwrap().to_string_lossy().into_owned(), without_tests(&src)));
            }
        }
    }

    fn without_tests(src: &str) -> String {
        let (mut code, mut rest) = (String::new(), src);
        while let Some(at) = rest.find("\n#[cfg(test)]\nmod tests {") {
            code.push_str(&rest[..at]);
            let tests = &rest[at..];
            rest = &tests[tests.find("\n}\n").map_or(tests.len(), |i| i + 2)..];
        }
        code + rest
    }

    #[test]
    fn code_after_the_tests_of_a_file_is_read_too() {
        let src = "a\n#[cfg(test)]\nmod tests {\n    b\n}\n\nc\n#[cfg(test)]\nmod tests {\n    d\n}\n";
        assert_eq!(without_tests(src), "a\n\nc\n");
        assert!(without_tests(&include_str!("cli.rs").replace("\r\n", "\n")).contains("\npub fn tokens("));
    }

    #[test]
    fn what_was_typed_before_the_question_is_not_its_answer() {
        let src = include_str!("main.rs").replace("\r\n", "\n");
        let reader = &src[src.find("fn parent_console_line()").unwrap()..];
        let reader = &reader[..reader.find("\n}\n").unwrap()];
        let flush = reader.find("unsafe { FlushConsoleInputBuffer(handle) }").expect("the console's input is emptied");
        assert!(flush < reader.find("input.read(&mut line)").unwrap());
        assert_eq!(src.matches("FlushConsoleInputBuffer(handle)").count(), 1, "a piped input is never emptied");
    }

    #[test]
    fn nobody_reads_an_answer_from_the_input_but_through_the_gate() {
        let mut all = vec![];
        sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        let mut seen: Vec<(String, usize)> = all
            .iter()
            .map(|(f, s)| (f.clone(), s.matches("stdin()").count() + s.matches("CONIN$").count()))
            .filter(|(_, n)| *n > 0)
            .collect();
        seen.sort();
        let known = [
            ("app_remote_sshd.rs", 1, "tests only"),
            ("asks.rs", 1, "the one reader of answers"),
            ("coord.rs", 1, "a brief, read whole"),
            ("main.rs", 3, "the bridge, whether a terminal started the window, the tab's terminal"),
            ("mcp.rs", 1, "the server"),
            ("msgcli.rs", 1, "a message's text, read whole"),
            ("transferrun.rs", 1, "is it a terminal"),
        ];
        let known: Vec<(String, usize)> = known.iter().map(|(f, n, _)| (f.to_string(), *n)).collect();
        assert_eq!(seen, known, "an answer comes from asks::gate or asks::if_answerable, never from the input itself");
        let code = |name: &str| &all.iter().find(|(f, _)| f == name).unwrap().1;
        assert_eq!(code("main.rs").matches("parent_console_line()").count(), 1, "defined there");
        assert_eq!(code("asks.rs").matches("parent_console_line").count(), 1, "used here alone");
        assert_eq!(code("asks.rs").matches("input()").count(), 2, "made in if_answerable alone");
        assert!(all.iter().all(|(f, s)| f == "asks.rs" || f == "main.rs" || !s.contains("parent_console_line")));
    }

    #[test]
    fn a_handle_that_leads_nowhere_shows_nothing_and_gives_nothing() {
        use crate::{device_without_reader, handle_unusable};
        assert!(device_without_reader(Some(2), false), "NUL");
        assert!(!device_without_reader(Some(2), true), "a console");
        assert!(!device_without_reader(Some(1), false) && !device_without_reader(Some(3), false), "a file, a pipe");
        assert!(handle_unusable(None) && handle_unusable(Some((0, true))) && handle_unusable(Some((0, false))));
        assert!(handle_unusable(Some((2, true))), "a console's handle without the console");
        assert!(
            !handle_unusable(Some((2, false)))
                && !handle_unusable(Some((1, true)))
                && !handle_unusable(Some((3, true)))
        );
    }

    #[test]
    fn a_tab_that_runs_haetty_runs_the_console_program_that_starts_this_very_haetty() {
        let run = haetty_testkit::run_dir("asks-console-twin");
        let (bin, me, other) = (run.join("bin"), run.join("haetty-new.exe"), run.join("haetty-old.exe"));
        std::fs::create_dir_all(&bin).unwrap();
        for f in [&me, &other] {
            std::fs::write(f, b"x").unwrap();
        }
        assert_eq!(console_twin(&run, &me), None, "no console program there");
        std::fs::write(bin.join("haetty.exe"), b"x").unwrap();
        assert_eq!(console_twin(&run, &me), None, "it does not say what it starts");
        let names = |p: &Path| std::fs::write(bin.join("haetty.path"), p.display().to_string()).unwrap();
        names(&other);
        assert_eq!(console_twin(&run, &me), None, "the daemon's haetty is another version");
        names(&me);
        assert_eq!(console_twin(&run, &me), Some(bin.join("haetty.exe")));
        std::fs::remove_file(bin.join("haetty.exe")).unwrap();
        assert_eq!(console_twin(&run, &me), None);
        haetty_testkit::remove_dir_all(&run);
    }

    #[test]
    fn no_tab_is_opened_on_the_windowed_program_itself() {
        for (file, src, tabs) in [
            ("app.rs", include_str!("app.rs"), 1),
            ("app_remote.rs", include_str!("app_remote.rs"), 1),
            ("app_transfer.rs", include_str!("app_transfer.rs"), 1),
        ] {
            assert!(!src.contains("std::env::current_exe()"), "{file} opens a tab without a console");
            assert_eq!(src.matches("asks::tab_program()").count(), tabs, "{file}");
        }
    }
}

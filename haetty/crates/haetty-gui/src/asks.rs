use std::io::{BufReader, Read};

pub struct Answers<R> {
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

pub fn input() -> BufReader<Answers<std::io::Stdin>> {
    BufReader::new(Answers { first: std::io::stdin(), then: terminal_line })
}

#[cfg(windows)]
pub fn terminal_line() -> Option<String> {
    from_tab().then(crate::parent_console_line).flatten()
}

#[cfg(not(windows))]
pub fn terminal_line() -> Option<String> {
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

#[cfg(any(windows, test))]
fn refusal(command: &str) -> String {
    format!(
        "haetty {command}: this command shows what it will do and waits for an answer, and from here it cannot do both. Nothing was read or changed. Run it in the shell of a haetty tab."
    )
}

#[cfg(windows)]
pub fn gate(command: &str) {
    let input_given = crate::std_input_given();
    let output_shown = crate::windows_console(false);
    if !can_ask(from_tab(), input_given, output_shown) {
        crate::exit_with(&refusal(command), 2);
    }
}

#[cfg(not(windows))]
pub fn gate(_command: &str) {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::BufRead as _;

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

    #[test]
    fn every_command_that_asks_goes_through_the_gate() {
        let src = include_str!("main.rs").replace("\r\n", "\n");
        let main = &src[src.find("\nfn main() {").unwrap()..src.find("\n#[cfg(test)]\nmod tests {").unwrap()];
        let arm = |name: &str| {
            let from = main.find(&format!("\n        Command::{name}")).unwrap_or_else(|| panic!("{name}"));
            let rest = &main[from + 1..];
            &rest[..rest.find("\n        }\n").unwrap()]
        };
        for name in ["RemoteInstall {", "Tailnet(a)", "McpAdmin(a)"] {
            assert!(arm(name).contains("asks::gate("), "{name} asks without the gate");
        }
        for name in ["RemoteInstall {", "Tailnet(a)", "RemoteTailnetSetup", "Transfer(t)"] {
            assert!(arm(name).contains("asks::input()"), "{name} cannot read an answer in a tab");
        }
        for name in ["RemoteTailnetSetup", "Transfer(t)"] {
            assert!(arm(name).contains("windows_console(false)"), "{name} prints where nobody sees it");
        }
        assert_eq!(main.matches("std::io::stdin()").count(), 1, "the bridge alone reads the bare input");
        assert!(arm("Bridge {").contains("std::io::stdin()"));
    }
}

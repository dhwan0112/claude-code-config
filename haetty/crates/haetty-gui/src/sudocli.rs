use haetty_proto::client::ConnectError;
use haetty_proto::paths::Endpoint;
use haetty_proto::wire::{Secret as Hidden, SudoOutcome};
use haetty_proto::{Client, Role};

pub const USAGE: &str = "usage: haetty sudo [--host HOST] -- COMMAND WORDS…";

#[derive(Debug, PartialEq, Eq)]
pub struct Sudo {
    pub host: Hidden<Option<String>>,
    pub words: Hidden<Vec<String>>,
}

pub fn parse(args: &[String]) -> Result<Sudo, String> {
    let (host, rest) = match args {
        [flag, host, rest @ ..] if flag == "--host" => (Some(host), rest),
        rest => (None, rest),
    };
    if let Some(h) = host {
        crate::sudo::target(h).map_err(|why| format!("haetty sudo: --host {why}\n{USAGE}"))?;
    }
    match rest {
        [dashes, words @ ..] if dashes == "--" && words.first().is_some_and(|w| !w.is_empty()) => {
            Ok(Sudo { host: Hidden(host.cloned()), words: Hidden(words.to_vec()) })
        }
        _ => Err(USAGE.into()),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Done {
    pub out: Vec<u8>,
    pub err: Vec<u8>,
    pub code: i32,
}

fn said(text: &str) -> Done {
    Done { out: vec![], err: format!("haetty sudo: {text}\n").into_bytes(), code: 1 }
}

fn plain(reason: &str) -> String {
    reason.chars().filter(|c| !c.is_control()).take(300).collect()
}

pub fn done(outcome: SudoOutcome) -> Done {
    match outcome {
        SudoOutcome::Ran { code, stdout, mut stderr, cut } => {
            if cut {
                stderr.0.extend_from_slice(b"haetty sudo: the output was cut\n");
            }
            Done { out: stdout.0, err: stderr.0, code: code.unwrap_or(1) }
        }
        SudoOutcome::Refused { reason } => said(&format!("refused: {}", plain(&reason))),
        SudoOutcome::Failed { reason } => said(&format!("failed: {}", plain(&reason))),
        SudoOutcome::TimedOut => said("refused: not confirmed in 2 minutes"),
        SudoOutcome::PasswordRefused => said("the stored password was refused"),
        SudoOutcome::Interrupted => said("interrupted: the command may have started and its end was not seen"),
    }
}

pub fn ask(ep: &Endpoint, cmd: &Sudo, session: Option<&str>, cwd: Option<String>) -> Done {
    let client = match Client::connect(ep, Role::Control, "sudo") {
        Ok(c) => c,
        Err(ConnectError::NotRunning) => return said("no haetty daemon runs"),
        Err(e) => return said(&e.to_string()),
    };
    match client.sudo(session, cmd.host.0.as_deref(), cmd.words.0.clone(), cwd) {
        Ok(outcome) => done(outcome),
        Err(e) => said(&e.to_string()),
    }
}

pub fn run(cmd: &Sudo) -> ! {
    use std::io::Write as _;
    let d = match Endpoint::default_for_user() {
        Ok(ep) => {
            let session = std::env::var(haetty_proto::product::SESSION_ENV).ok().filter(|s| !s.is_empty());
            let cwd = std::env::current_dir().ok().map(|p| p.to_string_lossy().into_owned());
            ask(&ep, cmd, session.as_deref(), cwd)
        }
        Err(e) => said(&e.to_string()),
    };
    #[cfg(windows)]
    crate::windows_console(d.code != 0);
    let _ = std::io::stdout().write_all(&d.out);
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().write_all(&d.err);
    std::process::exit(d.code)
}

#[cfg(test)]
mod tests {
    use haetty_proto::wire::Secret;

    use super::*;

    fn v(s: &[&str]) -> Vec<String> {
        s.iter().map(|s| s.to_string()).collect()
    }

    fn sudo(host: Option<&str>, words: &[&str]) -> Sudo {
        Sudo { host: Secret(host.map(str::to_string)), words: Secret(v(words)) }
    }

    #[test]
    fn the_words_after_the_two_dashes_are_taken_as_they_are() {
        assert_eq!(parse(&v(&["--", "id"])), Ok(sudo(None, &["id"])));
        assert_eq!(
            parse(&v(&["--host", "tester@testhost", "--", "ls", "-la", "--", "--host", "x", "a b", "", "$(id)"])),
            Ok(sudo(Some("tester@testhost"), &["ls", "-la", "--", "--host", "x", "a b", "", "$(id)"]))
        );
        assert_eq!(parse(&v(&["--", "--host", "x"])).map(|s| (s.host.0, s.words.0)), Ok((None, v(&["--host", "x"]))));
        let shown = format!("{:?}", sudo(Some("tester@testhost"), &["word-marker-71"]));
        assert!(!shown.contains("tester") && !shown.contains("word-marker-71"), "{shown}");
    }

    #[test]
    fn a_line_without_the_two_dashes_or_with_a_host_that_looks_like_an_option_is_refused() {
        for bad in [
            &[][..],
            &["id"],
            &["--"],
            &["--", ""],
            &["--host"],
            &["--host", "testhost"],
            &["--host", "testhost", "id"],
            &["--host", "--", "id"],
            &["--host", "--", "--", "id"],
            &["--host", "-oProxyCommand=id", "--", "id"],
            &["--host", "-", "--", "id"],
            &["--host", "", "--", "id"],
            &["--host", "a b", "--", "id"],
            &["--host", "a;b", "--", "id"],
            &["--host=testhost", "--", "id"],
            &["-h", "testhost", "--", "id"],
            &["--yes", "--", "id"],
            &["id", "--", "id"],
            &["--host", "a", "--host", "b", "--", "id"],
        ] {
            let e = parse(&v(bad)).expect_err(&format!("{bad:?}"));
            assert!(e.ends_with(USAGE), "{bad:?}: {e}");
        }
        let e = parse(&v(&["--host", "-oProxyCommand=id\u{1b}[31m", "--", "id"])).unwrap_err();
        assert!(!e.contains("ProxyCommand") && !e.contains('\u{1b}'), "{e}");
    }

    #[test]
    fn each_outcome_is_a_code_and_text_for_the_two_streams() {
        let ran = SudoOutcome::Ran {
            code: Some(3),
            stdout: Secret(b"out\n".to_vec()),
            stderr: Secret(b"err\n".to_vec()),
            cut: false,
        };
        assert_eq!(done(ran), Done { out: b"out\n".to_vec(), err: b"err\n".to_vec(), code: 3 });
        let cut = SudoOutcome::Ran { code: None, stdout: Secret(vec![]), stderr: Secret(b"e\n".to_vec()), cut: true };
        assert_eq!(done(cut), Done { out: vec![], err: b"e\nhaetty sudo: the output was cut\n".to_vec(), code: 1 });
        let refused = done(SudoOutcome::refused("no window shows\u{1b}[2J the tab that asked"));
        assert_eq!(
            refused,
            Done {
                out: vec![],
                err: b"haetty sudo: refused: no window shows[2J the tab that asked\n".to_vec(),
                code: 1
            }
        );
        let failed = done(SudoOutcome::failed("testhost cannot\u{1b}[2J be reached"));
        assert_eq!(
            failed,
            Done { out: vec![], err: b"haetty sudo: failed: testhost cannot[2J be reached\n".to_vec(), code: 1 }
        );
        assert_eq!(done(SudoOutcome::TimedOut).err, b"haetty sudo: refused: not confirmed in 2 minutes\n");
        assert_eq!(done(SudoOutcome::PasswordRefused).err, b"haetty sudo: the stored password was refused\n");
        assert_eq!(done(SudoOutcome::PasswordRefused).code, 1);
        let cut_short = done(SudoOutcome::Interrupted);
        assert_eq!(cut_short.err, b"haetty sudo: interrupted: the command may have started and its end was not seen\n");
        assert_eq!((cut_short.code, cut_short.out), (1, vec![]));
    }
}

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::procs;

const LIMIT: Duration = Duration::from_millis(200);
const ANSWER_WAIT: Duration = Duration::from_millis(50);
const READY: &str = "#{&&:#{&&:#{==:#{pane_in_mode},0},#{==:#{pane_synchronized},0}},#{==:#{pane_dead},0}}";
const MAX_ANSWER: usize = 64;
const MAX_VALUE: usize = 4096;
const MAX_PANE_DIGITS: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pane {
    pub server: (u32, u64),
    pub socket: String,
    pub pane: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Code(i32),
    Signal,
    Limit,
}

impl End {
    pub(crate) fn word(self) -> String {
        match self {
            End::Code(n) => n.to_string(),
            End::Signal => "signal".into(),
            End::Limit => "limit".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Pasted,
    Unsure(End, usize),
    NotReady,
    Failed,
}

impl Sent {
    pub(crate) fn waits(self) -> Option<&'static str> {
        match self {
            Sent::NotReady => Some("pane_not_ready"),
            Sent::Failed => Some("tmux_failed"),
            Sent::Pasted | Sent::Unsure(..) => None,
        }
    }

    pub(crate) fn fields(self) -> Vec<(&'static str, String)> {
        match self {
            Sent::Unsure(end, answer) => {
                vec![("via", "tmux".into()), ("sure", "no".into()), ("end", end.word()), ("answer", answer.to_string())]
            }
            Sent::Pasted | Sent::NotReady | Sent::Failed => vec![("via", "tmux".into())],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Done {
    pub sent: Sent,
    pub buffer_unsure: bool,
}

#[derive(Debug, PartialEq, Eq)]
struct Env {
    socket: String,
    server: u32,
    pane: String,
}

struct Ran {
    end: End,
    out: Vec<u8>,
}

fn number(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 10 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn pane_id(s: &str) -> Option<&str> {
    let digits = s.strip_prefix('%')?;
    (!digits.is_empty() && digits.len() <= MAX_PANE_DIGITS && digits.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

fn one<'a>(environ: &'a [u8], name: &str) -> Option<&'a str> {
    let mut found = environ.split(|b| *b == 0).filter_map(|e| e.strip_prefix(name.as_bytes())?.strip_prefix(b"="));
    let value = found.next()?;
    if found.next().is_some() || value.len() > MAX_VALUE {
        return None;
    }
    std::str::from_utf8(value).ok()
}

fn from_environ(environ: &[u8]) -> Option<Env> {
    let tmux = one(environ, "TMUX")?;
    let pane = pane_id(one(environ, "TMUX_PANE")?)?;
    let mut parts = tmux.rsplitn(3, ',');
    number(parts.next()?)?;
    let server = number(parts.next()?).filter(|p| *p > 1)?;
    let socket = parts.next()?;
    if !socket.starts_with('/') || socket.len() < 2 || socket.chars().any(char::is_control) {
        return None;
    }
    Some(Env { socket: socket.to_string(), server, pane: pane.to_string() })
}

fn buffer_name(daemon: u32, message: u64) -> String {
    format!("haetty-{daemon}-{message}")
}

fn buffer_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn paste_words(socket: &str, buffer: &str, pane: &str) -> Option<Vec<String>> {
    if !buffer_ok(buffer) || pane_id(pane).is_none() {
        return None;
    }
    let ready =
        format!("paste-buffer -p -r -d -b {buffer} -t {pane} ; send-keys -t {pane} Enter ; display-message -p pasted");
    let busy = format!("delete-buffer -b {buffer} ; display-message -p busy");
    let words =
        ["-S", socket, "load-buffer", "-b", buffer, "-", ";", "if-shell", "-F", "-t", pane, READY, &ready, &busy];
    Some(words.iter().map(|w| w.to_string()).collect())
}

fn delete_words(socket: &str, buffer: &str) -> Option<Vec<String>> {
    buffer_ok(buffer).then(|| ["-S", socket, "delete-buffer", "-b", buffer].iter().map(|w| w.to_string()).collect())
}

fn sendable(text: &str) -> bool {
    !text.is_empty() && !text.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

fn removed(link_target: &str) -> bool {
    link_target.ends_with(" (deleted)")
}

fn judge(end: End, out: &[u8]) -> Sent {
    match (end, out) {
        (End::Code(0), b"pasted\n") => Sent::Pasted,
        (End::Code(0), b"busy\n") => Sent::NotReady,
        (End::Code(0) | End::Signal | End::Limit, _) => Sent::Unsure(end, out.len()),
        (End::Code(_), _) => Sent::Failed,
    }
}

fn run(program: &Path, words: &[String], text: Vec<u8>, limit: Duration) -> Option<Ran> {
    let (give_in, take_in) = mpsc::channel::<ChildStdin>();
    let (give_out, take_out) = mpsc::channel::<ChildStdout>();
    let (tell, told) = mpsc::channel::<Vec<u8>>();
    std::thread::Builder::new()
        .name("haetty-tmux-in".into())
        .spawn(move || {
            if let Ok(mut to) = take_in.recv() {
                let _ = to.write_all(&text);
            }
        })
        .ok()?;
    std::thread::Builder::new()
        .name("haetty-tmux-out".into())
        .spawn(move || {
            if let Ok(from) = take_out.recv() {
                let mut out = Vec::new();
                let _ = from.take(MAX_ANSWER as u64 + 1).read_to_end(&mut out);
                let _ = tell.send(out);
            }
        })
        .ok()?;
    let mut child = Command::new(program)
        .args(words)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = Instant::now();
    let handed = match (child.stdin.take(), child.stdout.take()) {
        (Some(to), Some(from)) => match give_out.send(from) {
            Ok(()) => match give_in.send(to) {
                Ok(()) => true,
                Err(back) => {
                    let _ = child.kill();
                    drop(back);
                    false
                }
            },
            Err(_) => {
                let _ = child.kill();
                drop(to);
                false
            }
        },
        (held, _) => {
            let _ = child.kill();
            drop(held);
            false
        }
    };
    let (end, answer_wait) = loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let rest = limit.saturating_sub(started.elapsed());
                break (status.code().map_or(End::Signal, End::Code), rest.max(ANSWER_WAIT));
            }
            Ok(None) if handed && started.elapsed() < limit => std::thread::sleep(Duration::from_millis(1)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break (End::Limit, ANSWER_WAIT);
            }
        }
    };
    Some(Ran { end, out: told.recv_timeout(answer_wait).unwrap_or_default() })
}

fn server_exe(pane: &Pane) -> Option<PathBuf> {
    if sys::own_start(pane.server.0)? != pane.server.1 {
        return None;
    }
    let link = PathBuf::from(format!("/proc/{}/exe", pane.server.0));
    let target = sys::link_target(&link)?;
    (!removed(&target)).then_some(link)
}

pub(crate) fn found(session: &str, pid: u32) -> Option<((u32, u64), Pane)> {
    let start = sys::own_start(pid)?;
    let environ = sys::own_environ(pid)?;
    if one(&environ, haetty_proto::product::SESSION_ENV) != Some(session) {
        return None;
    }
    let env = from_environ(&environ)?;
    let server = sys::own_start(env.server)?;
    let same = sys::own_start(pid) == Some(start);
    (same && procs::in_tree(env.server, pid, start) && sys::own_socket(Path::new(&env.socket)))
        .then_some(((pid, start), Pane { server: (env.server, server), socket: env.socket, pane: env.pane }))
}

pub(crate) fn paste(pane: &Pane, message: u64, text: &str) -> Done {
    let failed = Done { sent: Sent::Failed, buffer_unsure: false };
    if !sendable(text) {
        return failed;
    }
    let name = buffer_name(std::process::id(), message);
    let (Some(words), Some(delete)) = (paste_words(&pane.socket, &name, &pane.pane), delete_words(&pane.socket, &name))
    else {
        return failed;
    };
    let Some(exe) = server_exe(pane) else { return failed };
    let Some(ran) = run(&exe, &words, text.as_bytes().to_vec(), LIMIT) else { return failed };
    let sent = judge(ran.end, &ran.out);
    let buffer_unsure = match sent {
        Sent::Pasted | Sent::NotReady => false,
        Sent::Unsure(..) | Sent::Failed => {
            !run(&exe, &delete, Vec::new(), LIMIT).is_some_and(|r| matches!(r.end, End::Code(_)))
        }
    };
    Done { sent, buffer_unsure }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::path::Path;

    pub fn own_start(pid: u32) -> Option<u64> {
        crate::procs::own_start(pid)
    }

    pub fn own_environ(pid: u32) -> Option<Vec<u8>> {
        crate::procs::own_environ(pid)
    }

    pub fn own_socket(path: &Path) -> bool {
        let (Ok(me), Ok(it)) = (std::fs::metadata("/proc/self"), std::fs::metadata(path)) else { return false };
        it.file_type().is_socket() && it.uid() == me.uid()
    }

    pub fn link_target(link: &Path) -> Option<String> {
        std::fs::read_link(link).ok()?.into_os_string().into_string().ok()
    }
}

#[cfg(not(target_os = "linux"))]
mod sys {
    use std::path::Path;

    pub fn own_start(_: u32) -> Option<u64> {
        None
    }

    pub fn own_environ(_: u32) -> Option<Vec<u8>> {
        None
    }

    pub fn own_socket(_: &Path) -> bool {
        false
    }

    pub fn link_target(_: &Path) -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[&str]) -> Vec<u8> {
        let mut v = Vec::new();
        for p in pairs {
            v.extend_from_slice(p.as_bytes());
            v.push(0);
        }
        v
    }

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_two_values_tmux_gives_a_pane_are_read_as_socket_server_and_pane() {
        let e = env(&["HOME=/home/u", "TMUX=/tmp/tmux-1000/default,4242,0", "TMUX_PANE=%3", "TERM=tmux-256color"]);
        assert_eq!(
            from_environ(&e),
            Some(Env { socket: "/tmp/tmux-1000/default".into(), server: 4242, pane: "%3".into() })
        );
        let comma = env(&["TMUX=/tmp/a,b/sock,77,12", "TMUX_PANE=%0"]);
        assert_eq!(from_environ(&comma), Some(Env { socket: "/tmp/a,b/sock".into(), server: 77, pane: "%0".into() }));
        assert_eq!(one(&e, "HOME"), Some("/home/u"));
        assert_eq!(one(&e, "TMUX_PAN"), None, "a name is matched whole");
        assert_eq!(one(&e, "TERM"), Some("tmux-256color"));
    }

    #[test]
    fn a_value_of_any_other_shape_is_no_tmux() {
        let long = format!("TMUX=/{},1234,0", "a".repeat(MAX_VALUE));
        for (pairs, why) in [
            (vec!["TMUX_PANE=%3"], "no TMUX"),
            (vec!["TMUX=/tmp/s,4242,0"], "no TMUX_PANE"),
            (vec!["TMUX=tmp/s,4242,0", "TMUX_PANE=%3"], "a relative socket path"),
            (vec!["TMUX=/,4242,0", "TMUX_PANE=%3"], "a socket path of one sign"),
            (vec!["TMUX=/tmp/s,4242", "TMUX_PANE=%3"], "a missing field"),
            (vec!["TMUX=/tmp/s,42x2,0", "TMUX_PANE=%3"], "letters in the pid"),
            (vec!["TMUX=/tmp/s,-42,0", "TMUX_PANE=%3"], "a sign in the pid"),
            (vec!["TMUX=/tmp/s,1,0", "TMUX_PANE=%3"], "pid 1"),
            (vec!["TMUX=/tmp/s,0,0", "TMUX_PANE=%3"], "pid 0"),
            (vec!["TMUX=/tmp/s,99999999999,0", "TMUX_PANE=%3"], "a pid past 32 bits"),
            (vec!["TMUX=/tmp/s,4242,x", "TMUX_PANE=%3"], "letters in the last number"),
            (vec!["TMUX=/tmp/s,4242,0", "TMUX_PANE=3"], "a pane without %"),
            (vec!["TMUX=/tmp/s,4242,0", "TMUX_PANE=%"], "a pane without digits"),
            (vec!["TMUX=/tmp/s,4242,0", "TMUX_PANE=%3;x"], "more than digits in the pane"),
            (vec!["TMUX=/tmp/s,4242,0", "TMUX_PANE=%12345678901"], "an over-long pane"),
            (vec!["TMUX=/tmp/s\n,4242,0", "TMUX_PANE=%3"], "a control character in the socket path"),
            (vec!["TMUX=/tmp/s,4242,0", "TMUX=/tmp/t,4243,0", "TMUX_PANE=%3"], "TMUX twice"),
            (vec![long.as_str(), "TMUX_PANE=%3"], "an over-long value"),
        ] {
            assert_eq!(from_environ(&env(&pairs)), None, "{why}");
        }
        let mut bad = b"TMUX=/tmp/\xff,4242,0\0".to_vec();
        bad.extend_from_slice(b"TMUX_PANE=%3\0");
        assert_eq!(from_environ(&bad), None, "a value that is no UTF-8");
    }

    #[test]
    fn the_words_given_to_tmux_are_the_measured_ones_with_only_the_socket_the_pane_and_a_name_of_two_numbers() {
        assert_eq!(buffer_name(4242, 17), "haetty-4242-17");
        assert_eq!(
            paste_words("/tmp/tmux-1000/default", "haetty-4242-17", "%0"),
            Some(words(&[
                "-S",
                "/tmp/tmux-1000/default",
                "load-buffer",
                "-b",
                "haetty-4242-17",
                "-",
                ";",
                "if-shell",
                "-F",
                "-t",
                "%0",
                "#{&&:#{&&:#{==:#{pane_in_mode},0},#{==:#{pane_synchronized},0}},#{==:#{pane_dead},0}}",
                "paste-buffer -p -r -d -b haetty-4242-17 -t %0 ; send-keys -t %0 Enter ; display-message -p pasted",
                "delete-buffer -b haetty-4242-17 ; display-message -p busy",
            ]))
        );
        assert_eq!(
            delete_words("/tmp/s", "haetty-4242-17"),
            Some(words(&["-S", "/tmp/s", "delete-buffer", "-b", "haetty-4242-17"]))
        );
        let name = buffer_name(u32::MAX, u64::MAX);
        assert!(buffer_ok(&name), "{name}");
        let built = paste_words("/tmp/s", &name, "%4294967295").expect("the longest name and pane");
        let free = |w: &str| w.replace(&name, "").replace("%4294967295", "");
        assert_eq!(free(&built[12]), "paste-buffer -p -r -d -b  -t  ; send-keys -t  Enter ; display-message -p pasted");
        assert_eq!(free(&built[13]), "delete-buffer -b  ; display-message -p busy");
        for (buffer, pane, why) in [
            ("haetty-1-2 ; kill-server", "%0", "a buffer name with more than letters, digits and -"),
            ("haetty-1-2", "%0 ; kill-server", "a pane that is more than % and digits"),
            ("haetty-1-2", "0", "a pane without %"),
            ("", "%0", "an empty buffer name"),
            ("haetty-1-2\"", "%0", "a quote in the buffer name"),
        ] {
            assert_eq!(paste_words("/tmp/s", buffer, pane), None, "{why}");
        }
        assert_eq!(delete_words("/tmp/s", "a b"), None);
    }

    #[test]
    fn only_the_word_pasted_after_a_clean_end_counts_as_sure_and_no_unknown_end_is_tried_again() {
        assert_eq!(judge(End::Code(0), b"pasted\n"), Sent::Pasted);
        assert_eq!(judge(End::Code(0), b"busy\n"), Sent::NotReady);
        for (out, why) in [
            (&b""[..], "no answer"),
            (b"pasted", "no line end"),
            (b"pasted\n\n", "a line more"),
            (b"Pasted\n", "another spelling"),
            (b"busy\npasted\n", "both words"),
            (b"pasted\r\n", "a carriage return"),
        ] {
            assert_eq!(judge(End::Code(0), out), Sent::Unsure(End::Code(0), out.len()), "{why}");
        }
        for out in [&b"pasted\n"[..], b"busy\n", b""] {
            assert_eq!(judge(End::Limit, out), Sent::Unsure(End::Limit, out.len()), "ended by the limit");
            assert_eq!(judge(End::Signal, out), Sent::Unsure(End::Signal, out.len()), "ended by a signal");
            assert_eq!(judge(End::Code(1), out), Sent::Failed, "tmux runs nothing after a command that failed");
        }
    }

    #[test]
    fn the_event_of_a_delivery_through_tmux_says_so_and_an_unsure_one_says_how_the_call_ended_without_its_answer() {
        let field = |sent: Sent| -> Vec<String> { sent.fields().iter().map(|(k, v)| format!("{k}={v}")).collect() };
        assert_eq!(field(Sent::Pasted), ["via=tmux"]);
        assert_eq!(field(Sent::Unsure(End::Limit, 0)), ["via=tmux", "sure=no", "end=limit", "answer=0"]);
        assert_eq!(field(Sent::Unsure(End::Signal, 3)), ["via=tmux", "sure=no", "end=signal", "answer=3"]);
        assert_eq!(field(Sent::Unsure(End::Code(0), 65)), ["via=tmux", "sure=no", "end=0", "answer=65"]);
        assert_eq!(Sent::Pasted.waits(), None);
        assert_eq!(Sent::Unsure(End::Limit, 0).waits(), None, "what cannot be known is not tried again");
        assert_eq!(Sent::NotReady.waits(), Some("pane_not_ready"));
        assert_eq!(Sent::Failed.waits(), Some("tmux_failed"));
    }

    #[test]
    fn a_text_goes_to_tmux_only_when_it_is_not_empty_and_has_no_control_character_but_line_feed_and_tab() {
        assert!(sendable("[haetty: message 4 from tab-c]\nline one\n\tline two"));
        assert!(!sendable(""), "an empty paste and an Enter would send what the person was typing");
        for bad in ["a\x1b[201~b", "a\rb", "a\0b", "a\x7fb", "a\x03b", "a\u{9b}b", "a\x08b"] {
            assert!(!sendable(bad), "{bad:?}");
        }
    }

    #[test]
    fn every_text_the_daemon_delivers_may_go_to_tmux() {
        use haetty_proto::wire::{MessageState, RemoteMark, Secret, WireMessage};
        let body = "one\r\ntwo\x1b[201~\x00\x03\u{9b}\x7f\tthree\n\n";
        let mut m = WireMessage {
            id: 7,
            from: Some("s1".into()),
            from_name: "t3".into(),
            to: Some("s2".into()),
            ask: false,
            state: MessageState::Queued,
            at_ms: 0,
            text: Secret(body.into()),
            answer: None,
            depth: 0,
            remote: None,
        };
        let here = haetty_cc::msg::delivery_text(&m);
        assert!(sendable(&here), "{here:?}");
        assert!(here.ends_with("one\ntwo[201~\tthree"), "{here:?}");
        m.ask = true;
        assert!(sendable(&haetty_cc::msg::delivery_text(&m)));
        m.from = None;
        m.from_name = haetty_cc::msg::remote_label("pauli", "t3");
        m.remote = Some(RemoteMark { host: "pauli".into(), tab: "t3".into(), out: false, note: String::new() });
        let far = haetty_cc::msg::delivery_text(&m);
        assert!(sendable(&far), "{far:?}");
        m.text = Secret(String::new());
        assert!(sendable(&haetty_cc::msg::delivery_text(&m)), "a message without a text still has its header");
    }

    #[test]
    fn an_executable_that_was_removed_is_told_by_its_link() {
        assert!(removed("/usr/bin/tmux (deleted)"));
        assert!(!removed("/usr/bin/tmux"));
        assert!(!removed("/usr/bin/tmux (deleted) "));
        assert!(!removed(""));
    }

    fn system(name: &str) -> PathBuf {
        let root = std::env::var_os("SystemRoot").filter(|v| !v.is_empty());
        root.map_or_else(|| r"C:\Windows".into(), PathBuf::from).join("System32").join(name)
    }

    fn sh(script: &str) -> (PathBuf, Vec<String>) {
        (PathBuf::from("/bin/sh"), words(&["-c", script]))
    }

    fn echo() -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (system("findstr.exe"), words(&["^"]))
        } else {
            sh("exec cat")
        }
    }

    fn ending_with(code: &str) -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (system("cmd.exe"), words(&["/c", "exit", code]))
        } else {
            sh(&format!("exit {code}"))
        }
    }

    fn staying() -> (PathBuf, Vec<String>) {
        if cfg!(windows) {
            (system("cmd.exe"), words(&["/c", "for", "/l", "%i", "in", "(0,0,1)", "do", "@rem"]))
        } else {
            sh("exec sleep 60")
        }
    }

    #[test]
    fn a_program_gets_the_text_on_its_input_and_its_answer_and_exit_code_are_read() {
        let long = Duration::from_secs(30);
        let (cat, args) = echo();
        let ran = run(&cat, &args, b"pasted\n".to_vec(), long).expect("the stand-in starts");
        assert_eq!(ran.end, End::Code(0));
        assert_eq!(String::from_utf8_lossy(&ran.out).replace("\r\n", "\n"), "pasted\n");
        let (exit, args) = ending_with("3");
        let ran = run(&exit, &args, b"text".to_vec(), long).expect("the stand-in starts");
        assert_eq!((ran.end, ran.out.len()), (End::Code(3), 0));
        let (cat, args) = echo();
        let ran = run(&cat, &args, "line\n".repeat(4000).into_bytes(), long).expect("the stand-in starts");
        assert_eq!(ran.out.len(), MAX_ANSWER + 1, "an answer is read up to its limit and one byte more");
        assert!(run(Path::new("no-such-program-of-haetty-tests"), &[], Vec::new(), long).is_none());
    }

    #[test]
    fn a_program_that_stays_is_ended_at_the_limit_even_with_a_text_it_never_reads() {
        let (stay, args) = staying();
        let before = Instant::now();
        let ran = run(&stay, &args, vec![b'x'; 4 << 20], Duration::from_millis(300)).expect("the stand-in starts");
        assert_eq!(ran.end, End::Limit);
        assert!(before.elapsed() < Duration::from_secs(20), "{:?}", before.elapsed());
        assert_eq!(judge(ran.end, &ran.out), Sent::Unsure(End::Limit, ran.out.len()));
    }

    #[test]
    fn no_tab_has_a_tmux_pane_where_the_process_list_cannot_be_read_as_on_linux() {
        if cfg!(target_os = "linux") {
            return;
        }
        assert_eq!(found("s1", std::process::id()), None);
        let pane = Pane { server: (std::process::id(), 1), socket: "/tmp/s".into(), pane: "%0".into() };
        assert_eq!(paste(&pane, 1, "text"), Done { sent: Sent::Failed, buffer_unsure: false });
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_process_is_inside_tmux_only_with_the_tabs_marker_its_server_above_it_and_a_socket_of_the_user() {
        use std::os::unix::net::UnixListener;
        let dir = haetty_testkit::run_dir("tmux-found");
        let socket = dir.join("s");
        let _listener = UnixListener::bind(&socket).expect("a socket in the test's folder");
        let file = dir.join("f");
        std::fs::write(&file, b"").unwrap();
        let me = std::process::id();
        let mine = sys::own_start(me).expect("the test's own start time");
        let session = format!("s-unit-tmux-{me}");
        let sleeper = |tmux: String, pane: &str, marker: &str| {
            Command::new("/bin/sh")
                .args(["-c", "exec sleep 61"])
                .env("TMUX", tmux)
                .env("TMUX_PANE", pane)
                .env(haetty_proto::product::SESSION_ENV, marker)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("a sleeping child")
        };
        let at = |path: &Path, server: u32| format!("{},{server},0", path.display());
        let mut good = sleeper(at(&socket, me), "%7", &session);
        let start = sys::own_start(good.id()).expect("the child's start time");
        let pane = Pane { server: (me, mine), socket: socket.display().to_string(), pane: "%7".into() };
        assert_eq!(found(&session, good.id()), Some(((good.id(), start), pane.clone())));
        assert_eq!(found("another-tab", good.id()), None, "the marker of another tab");
        assert_eq!(server_exe(&pane), Some(PathBuf::from(format!("/proc/{me}/exe"))));
        assert_eq!(server_exe(&Pane { server: (me, mine + 1), ..pane.clone() }), None, "another start time");
        let mut other = sleeper(at(&socket, good.id()), "%7", &session);
        assert_eq!(found(&session, other.id()), None, "the named server is not above the process");
        let mut no_socket = sleeper(at(&file, me), "%7", &session);
        assert_eq!(found(&session, no_socket.id()), None, "the socket path is a plain file");
        let mut missing = sleeper(at(&dir.join("none"), me), "%7", &session);
        assert_eq!(found(&session, missing.id()), None, "no file at the socket path");
        let mut bad_pane = sleeper(at(&socket, me), "7", &session);
        assert_eq!(found(&session, bad_pane.id()), None, "a pane id of another shape");
        for child in [&mut good, &mut other, &mut no_socket, &mut missing, &mut bad_pane] {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert_eq!(found(&session, good.id()), None, "a process that ended");
    }
}

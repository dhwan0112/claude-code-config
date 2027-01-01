use std::io::{BufRead, Write};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use haetty_update::exact::{self, Exact};
use haetty_update::flow::Origin;
use haetty_update::layout::{self, Installed};
use haetty_update::manifest::plain_name;

use crate::config::{RemoteShell, SshHost};
use crate::remote_install_win as win;

pub const TARGET: &str = "x86_64-linux";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Posix,
    Windows,
}

impl Kind {
    pub fn of(shell: RemoteShell) -> Kind {
        match shell {
            RemoteShell::Posix => Kind::Posix,
            RemoteShell::Cmd | RemoteShell::PowerShell => Kind::Windows,
        }
    }

    pub fn target(self) -> &'static str {
        match self {
            Kind::Posix => TARGET,
            Kind::Windows => win::TARGET,
        }
    }

    pub fn shown(self, name: &str) -> String {
        match self {
            Kind::Posix => format!("~/.local/opt/haetty/{name}/"),
            Kind::Windows => format!("{}\\{name}\\", win::ROOT_SHOWN),
        }
    }

    pub fn link_shown(self) -> String {
        match self {
            Kind::Posix => "~/.local/bin/haetty".into(),
            Kind::Windows => format!("{}\\current", win::ROOT_SHOWN),
        }
    }

    pub fn exists(self, name: &str) -> String {
        match self {
            Kind::Posix => cmd_exists(name),
            Kind::Windows => win::command(&win::exists(name)),
        }
    }

    pub fn prepare(self, name: &str) -> String {
        match self {
            Kind::Posix => cmd_prepare(name),
            Kind::Windows => win::command(&win::prepare(name)),
        }
    }

    pub fn put(self, name: &str, file: &str) -> String {
        match self {
            Kind::Posix => cmd_put(name, file),
            Kind::Windows => win::command(&win::put(name, file)),
        }
    }

    pub fn executable(self, name: &str, files: &[String]) -> Option<String> {
        match self {
            Kind::Posix => Some(cmd_executable(name, files)),
            Kind::Windows => None,
        }
    }

    pub fn sums(self, name: &str, files: &[String]) -> String {
        match self {
            Kind::Posix => cmd_sums(name, files),
            Kind::Windows => win::command(&win::sums(name, files)),
        }
    }

    pub fn finish(self, name: &str, files: &[String]) -> String {
        match self {
            Kind::Posix => cmd_finish(name, files),
            Kind::Windows => win::command(&win::finish(name, files)),
        }
    }

    pub fn discard(self, name: &str) -> String {
        match self {
            Kind::Posix => cmd_discard(name),
            Kind::Windows => win::command(&win::discard(name)),
        }
    }

    pub fn link(self, name: &str, activate: bool) -> String {
        match self {
            Kind::Posix => cmd_link(name, activate),
            Kind::Windows => win::command(&win::link(name, activate)),
        }
    }

    fn not_a_link(self) -> &'static str {
        match self {
            Kind::Posix => "is a folder",
            Kind::Windows => "is a folder, not a junction",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Uname {
    LinuxX86,
    Windows,
    Other(String),
}

pub fn parse_uname(out: &str) -> Uname {
    let line = out.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut w = line.split_whitespace();
    let (sys, arch) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    let lower = sys.to_ascii_lowercase();
    if ["mingw", "msys", "cygwin", "windows"].iter().any(|p| lower.starts_with(p)) {
        return Uname::Windows;
    }
    if sys == "Linux" && arch == "x86_64" && w.next().is_none() {
        return Uname::LinuxX86;
    }
    Uname::Other(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn refusal(host: &str, u: &Uname) -> Option<String> {
    match u {
        Uname::LinuxX86 => None,
        Uname::Windows => Some(format!(
            "{host}: a Windows host behind a POSIX sshd (MSYS, Cygwin) is not served; Windows' own OpenSSH is, with ssh-host.{host}.shell = cmd or powershell"
        )),
        Uname::Other(s) if s.is_empty() => Some(format!("{host}: `uname -sm` printed nothing: nothing is installed")),
        Uname::Other(s) => Some(format!("{host}: {s}: only Linux x86_64 is installed")),
    }
}

pub type Ver = [u32; 3];

pub fn parse_ver(s: &str) -> Option<Ver> {
    let mut v = [0; 3];
    for (n, part) in s.trim().split('.').enumerate() {
        if n == 3 || part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        v[n] = part.parse().ok()?;
    }
    Some(v)
}

pub fn ver_text(v: &Ver) -> String {
    if v[2] == 0 {
        format!("{}.{}", v[0], v[1])
    } else {
        format!("{}.{}.{}", v[0], v[1], v[2])
    }
}

pub fn parse_glibc(out: &str) -> Option<Ver> {
    let line = out.lines().map(str::trim).filter(|l| !l.is_empty()).nth(1)?;
    if let Some(v) = line.strip_prefix("glibc ") {
        return parse_ver(v);
    }
    let lower = line.to_ascii_lowercase();
    if lower.contains("musl") || !(lower.contains("glibc") || lower.contains("gnu libc")) {
        return None;
    }
    line.split_whitespace().last().and_then(parse_ver)
}

fn le(b: &[u8], at: u64, n: usize) -> Option<u64> {
    let at = usize::try_from(at).ok()?;
    let s = b.get(at..at.checked_add(n)?)?;
    Some(s.iter().rev().fold(0, |v, x| (v << 8) | u64::from(*x)))
}

fn glibc_name(b: &[u8], start: u64, size: u64, name: u64) -> Option<Ver> {
    let from = usize::try_from(start.checked_add(name)?).ok()?;
    let to = usize::try_from(start.checked_add(size)?).ok()?.min(b.len());
    let s = b.get(from..to)?;
    let s = &s[..s.iter().position(|c| *c == 0)?];
    parse_ver(std::str::from_utf8(s).ok()?.strip_prefix("GLIBC_")?)
}

fn scan_verneed(b: &[u8]) -> Option<Option<Ver>> {
    let (shoff, shent, shnum) = (le(b, 0x28, 8)?, le(b, 0x3a, 2)?, le(b, 0x3c, 2)?);
    if shent < 64 || shoff > b.len() as u64 {
        return None;
    }
    let mut budget = b.len() / 16;
    let mut best: Option<Ver> = None;
    for i in 0..shnum {
        let h = shoff + i * shent;
        if le(b, h + 4, 4)? != 0x6fff_fffe {
            continue;
        }
        let (off, link, count) = (le(b, h + 24, 8)?, le(b, h + 40, 4)?, le(b, h + 44, 4)?);
        if link >= shnum {
            return None;
        }
        let st = shoff + link * shent;
        let (stroff, strsize) = (le(b, st + 24, 8)?, le(b, st + 32, 8)?);
        let mut vn = off;
        for _ in 0..count {
            let (cnt, aux, next) =
                (le(b, vn.saturating_add(2), 2)?, le(b, vn.saturating_add(8), 4)?, le(b, vn.saturating_add(12), 4)?);
            let mut va = vn.saturating_add(aux);
            for _ in 0..cnt {
                budget = budget.checked_sub(1)?;
                let (name, vnext) = (le(b, va.saturating_add(8), 4)?, le(b, va.saturating_add(12), 4)?);
                if let Some(v) = glibc_name(b, stroff, strsize, name) {
                    best = best.max(Some(v));
                }
                va = va.saturating_add(vnext);
            }
            vn = vn.saturating_add(next);
        }
    }
    Some(best)
}

pub fn glibc_needed(bytes: &[u8]) -> Result<Option<Ver>, String> {
    if bytes.get(..4) != Some(b"\x7fELF") || bytes.get(4) != Some(&2) || bytes.get(5) != Some(&1) {
        return Err("not an ELF64 little-endian file".into());
    }
    scan_verneed(bytes).ok_or_else(|| "the version table of the ELF file cannot be read".into())
}

pub fn release_glibc(files: &[(String, Vec<u8>)]) -> Result<Option<Ver>, String> {
    let mut best = None;
    let mut main = false;
    for (n, bytes) in files {
        if n == "haetty" || bytes.starts_with(b"\x7fELF") {
            best = best.max(glibc_needed(bytes).map_err(|e| format!("{n}: {e}"))?);
            main |= n == "haetty";
        }
    }
    if main {
        Ok(best)
    } else {
        Err("the release has no haetty file".into())
    }
}

pub fn glibc_line(host: Option<Ver>, needs: Option<Ver>) -> String {
    let t = |v: Option<Ver>, none: &str| v.map_or(none.to_string(), |v| ver_text(&v));
    format!("host {}, needs {}", t(host, "unknown"), t(needs, "none"))
}

pub fn glibc_refusal(host_name: &str, host: Option<Ver>, needs: Option<Ver>) -> Option<String> {
    let needs = needs?;
    match host {
        Some(h) if h >= needs => None,
        Some(h) => Some(format!(
            "{host_name}: glibc {} on the host, this haetty needs {}: nothing is installed",
            ver_text(&h),
            ver_text(&needs)
        )),
        None => Some(format!(
            "{host_name}: no glibc found on the host (musl or unknown), this haetty needs glibc {}: nothing is installed",
            ver_text(&needs)
        )),
    }
}

pub fn folder_name(e: &Exact) -> String {
    layout::version_name(&e.manifest.version.to_string(), &e.manifest.commit)
}

pub fn plan_text(host: &str, e: &Exact, activate: bool, glibc: &str) -> String {
    let name = folder_name(e);
    let files = e.asset.files.join(", ");
    let link = if activate {
        "~/.local/bin/haetty will point there (--activate)"
    } else {
        "~/.local/bin/haetty is set only if no haetty is there yet (--activate moves it)"
    };
    format!(
        "haetty remote install {host}\n  host:    {host} (Linux x86_64)\n  release: {name} (this haetty's own, signature checked here)\n  glibc:   {glibc}\n  copies:  {files} ({} bytes, sha256 checked on {host})\n  into:    ~/.local/opt/haetty/{name}/\n  link:    {link}\n  No sudo; no daemon on {host} is stopped.\n",
        e.asset.size
    )
}

const SYSTEM: &str = "uname -sm && { getconf GNU_LIBC_VERSION 2>/dev/null || ldd --version 2>&1 | head -n 1; }";

const OPT: &str = "$HOME/.local/opt/haetty";
const LINK: &str = "$HOME/.local/bin/haetty";

fn safe_word(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

pub fn cmd_exists(name: &str) -> String {
    format!("test -d \"{OPT}/{name}\"")
}

pub fn cmd_prepare(name: &str) -> String {
    format!(
        "p=\"{OPT}/{name}.part\"; mkdir -p \"{OPT}\" && {{ chmod -R u+w \"$p\" 2>/dev/null; rm -rf \"$p\"; }} && mkdir \"$p\""
    )
}

pub fn cmd_put(name: &str, file: &str) -> String {
    format!("cat > \"{OPT}/{name}.part/{file}\"")
}

pub fn cmd_executable(name: &str, files: &[String]) -> String {
    format!("cd \"{OPT}/{name}.part\" && chmod 755 -- {}", files.join(" "))
}

pub fn cmd_sums(name: &str, files: &[String]) -> String {
    format!("cd \"{OPT}/{name}.part\" && sha256sum -- {}", files.join(" "))
}

pub fn cmd_finish(name: &str, files: &[String]) -> String {
    format!(
        "d=\"{OPT}/{name}\"; p=\"$d.part\"; cd \"$p\" && chmod 555 -- {} INSTALLED && cd .. && chmod 555 \"$p\" && [ ! -e \"$d\" ] && mv \"$p\" \"$d\"",
        files.join(" ")
    )
}

pub fn cmd_discard(name: &str) -> String {
    format!("p=\"{OPT}/{name}.part\"; chmod -R u+w \"$p\" 2>/dev/null; rm -rf \"$p\"")
}

pub fn cmd_link(name: &str, activate: bool) -> String {
    let t = format!("d=\"{OPT}/{name}\"; l=\"{LINK}\"");
    if activate {
        format!(
            "{t}; if [ -d \"$l\" ] && [ ! -L \"$l\" ]; then echo notfile; else mkdir -p \"$HOME/.local/bin\" && ln -sfn \"$d/haetty\" \"$l.new\" && mv -fT \"$l.new\" \"$l\" && echo set; fi"
        )
    } else {
        format!(
            "{t}; if [ -e \"$l\" ] || [ -L \"$l\" ]; then echo kept; else mkdir -p \"$HOME/.local/bin\" && ln -s \"$d/haetty\" \"$l\" && echo set; fi"
        )
    }
}

pub fn installed_file(e: &Exact) -> String {
    let name = folder_name(e);
    layout::installed_text(&Installed {
        version: &name,
        reference: &format!("haetty-v{}", e.manifest.version),
        commit: &e.manifest.commit,
        source: "remote-install",
    })
}

pub fn parse_sums(out: &str) -> Vec<(String, String)> {
    out.lines()
        .filter_map(|l| {
            let (h, f) = l.split_once(' ')?;
            Some((f.trim_start_matches(['*', ' ']).trim_end().to_string(), h.to_string()))
        })
        .collect()
}

#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) code: i32,
    pub(crate) out: String,
    pub(crate) err: String,
    pub(crate) unasked: bool,
}

pub(crate) const FIRST_LIMIT: Duration = Duration::from_secs(60);

pub(crate) static SSH_COULD_NOT_ASK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn ssh(host: &str, cmd: &str, input: Option<&[u8]>) -> Result<Answer, String> {
    ssh_with(host, cmd, input, Questions::WhereSeen { first: None })
}

pub(crate) fn ssh_first(host: &str, cmd: &str, limit: Duration) -> Result<Answer, String> {
    ssh_with(host, cmd, None, Questions::WhereSeen { first: Some(limit) })
}

pub(crate) fn ssh_batch(host: &str, cmd: &str, input: Option<&[u8]>, seconds: u64) -> Result<Answer, String> {
    ssh_with(host, cmd, input, Questions::Never { seconds })
}

#[derive(Clone, Copy)]
enum Questions {
    Never { seconds: u64 },
    WhereSeen { first: Option<Duration> },
}

impl Questions {
    fn options(self, unasked: bool) -> (Vec<String>, Option<Duration>) {
        let batch = || "-oBatchMode=yes".to_string();
        match self {
            Questions::Never { seconds } => (
                vec![batch(), format!("-oConnectTimeout={}", seconds.min(30))],
                Some(Duration::from_secs(seconds.saturating_mul(3))),
            ),
            Questions::WhereSeen { first } if unasked => (vec![batch()], first),
            Questions::WhereSeen { .. } => (vec![], None),
        }
    }
}

fn askpass_answers(var: impl Fn(&str) -> Option<String>) -> bool {
    let set = |name| var(name).filter(|v| !v.is_empty());
    let require = set("SSH_ASKPASS_REQUIRE").unwrap_or_default();
    set("SSH_ASKPASS").is_some()
        && (require.eq_ignore_ascii_case("force") || require.eq_ignore_ascii_case("prefer") && set("DISPLAY").is_some())
}

pub(crate) fn unseen_question(host: &str, limit: Duration) -> String {
    format!(
        "{host}: no answer within {:.0} s. ssh may be asking where nobody sees it (a jump host?). Try `ssh {host}` in a \
         tab.",
        limit.as_secs_f64()
    )
}

fn could_not_ask(a: Option<&Answer>) -> bool {
    a.is_none_or(|a| crate::hostrun::unasked_line(a).is_some())
}

fn note_unasked(a: Option<&Answer>) {
    SSH_COULD_NOT_ASK.store(could_not_ask(a), std::sync::atomic::Ordering::Relaxed);
}

fn ssh_with(host: &str, cmd: &str, input: Option<&[u8]>, questions: Questions) -> Result<Answer, String> {
    if cfg!(test) {
        panic!("a unit test reached the real ssh");
    }
    let mut c = Command::new("ssh");
    let hidden = crate::hosts::without_console_window(&mut c);
    let asks_unseen = matches!(questions, Questions::WhereSeen { .. }) && hidden;
    let unasked = asks_unseen && !askpass_answers(|name| std::env::var(name).ok());
    let (options, limit) = questions.options(unasked);
    c.args(crate::hosts::config_args()).args(options).args(["-T", "--", host]).arg(cmd);
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    match limit {
        Some(limit) if unasked => {
            let a = run_until(c, host, input, limit)?.map(|a| Answer { unasked, ..a });
            note_unasked(a.as_ref());
            a.ok_or_else(|| unseen_question(host, limit))
        }
        Some(limit) => run_limited(c, host, input, limit),
        None => {
            let mut child = c.spawn().map_err(|e| format!("{host}: ssh: {e}"))?;
            if let (Some(bytes), Some(mut si)) = (input, child.stdin.take()) {
                let _ = si.write_all(bytes);
            }
            let o = child.wait_with_output().map_err(|e| format!("{host}: ssh: {e}"))?;
            let a = Answer {
                code: o.status.code().unwrap_or(-1),
                out: String::from_utf8_lossy(&o.stdout).into_owned(),
                err: String::from_utf8_lossy(&o.stderr).into_owned(),
                unasked,
            };
            note_unasked(Some(&a));
            Ok(a)
        }
    }
}

pub(crate) const MAX_READ: u64 = 1 << 20;
const DRAIN_WAIT: Duration = Duration::from_secs(2);

fn drain(which: usize, r: Option<impl std::io::Read + Send + 'static>, tx: std::sync::mpsc::Sender<(usize, Vec<u8>)>) {
    use std::io::Read as _;
    let Some(mut r) = r else { return };
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let _ = r.by_ref().take(MAX_READ).read_to_end(&mut kept);
        let _ = std::io::copy(&mut r, &mut std::io::sink());
        let _ = tx.send((which, kept));
    });
}

pub(crate) fn run_limited(c: Command, who: &str, input: Option<&[u8]>, limit: Duration) -> Result<Answer, String> {
    run_until(c, who, input, limit)?.ok_or_else(|| format!("{who}: no answer in {:.0} s", limit.as_secs_f64()))
}

fn run_until(mut c: Command, who: &str, input: Option<&[u8]>, limit: Duration) -> Result<Option<Answer>, String> {
    let mut child = c.spawn().map_err(|e| format!("{who}: {e}"))?;
    #[cfg(windows)]
    let tree = crate::githubs::Tree::of(&child);
    if let (Some(bytes), Some(mut si)) = (input, child.stdin.take()) {
        let _ = si.write_all(bytes);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    drain(0, child.stdout.take(), tx.clone());
    drain(1, child.stderr.take(), tx);
    let t0 = Instant::now();
    let code = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st.code().unwrap_or(-1),
            Ok(None) if t0.elapsed() >= limit => {
                #[cfg(windows)]
                tree.end();
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("{who}: {e}")),
        }
    };
    let mut parts = [Vec::new(), Vec::new()];
    let until = Instant::now() + DRAIN_WAIT;
    for _ in 0..2 {
        match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok((i, b)) => parts[i] = b,
            Err(_) => break,
        }
    }
    let [out, err] = parts;
    Ok(Some(Answer {
        code,
        out: String::from_utf8_lossy(&out).into_owned(),
        err: String::from_utf8_lossy(&err).into_owned(),
        unasked: false,
    }))
}

pub fn ssh_own_failure(code: i32, err: &str) -> bool {
    code == 255
        && err.lines().map(str::trim).filter(|l| !l.is_empty()).any(|l| {
            l.starts_with("ssh: ")
                || l.starts_with("kex_")
                || l.starts_with("Connection ")
                || l.starts_with("Permission denied")
                || l.starts_with("Host key verification failed")
                || l.starts_with("Received disconnect")
                || l.starts_with("Bad owner or permissions")
                || l.contains("Connection refused")
                || l.contains("Connection timed out")
                || l.contains("Connection closed by")
                || l.contains("Connection reset by")
                || l.contains("Could not resolve hostname")
                || l.contains("No route to host")
                || l.contains("Network is unreachable")
                || l.contains("Operation timed out")
                || l.contains("REMOTE HOST IDENTIFICATION HAS CHANGED")
        })
}

pub const ERROR_SHOWN: usize = 500;

fn unxml(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("_x") {
        out.push_str(&rest[..i]);
        let code = rest.get(i + 2..i + 6).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        match (code, rest.get(i + 6..i + 7)) {
            (Some(h), Some("_")) => {
                if let Some(c) = u32::from_str_radix(h, 16).ok().and_then(char::from_u32) {
                    out.push(c);
                }
                rest = &rest[i + 7..];
            }
            _ => {
                out.push_str("_x");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    let out = out
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let mut plain = String::new();
    let mut chars = out.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for d in chars.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            plain.push(c);
        }
    }
    plain
}

fn is_location(line: &str) -> bool {
    let w: Vec<&str> = line.split_whitespace().collect();
    let numbered = |s: &str| {
        s.rsplit_once(':').is_some_and(|(a, n)| !a.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    w.len() >= 2 && numbered(w[1]) && (w.len() == 2 || numbered(w[2]))
}

pub fn clixml_error(xml: &str) -> String {
    let mut pieces = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<S S=\"Error\">") {
        let after = &rest[i + "<S S=\"Error\">".len()..];
        let Some(j) = after.find("</S>") else { break };
        pieces.push(unxml(&after[..j]));
        rest = &after[j + "</S>".len()..];
    }
    let mut msg = String::new();
    for p in &pieces {
        let piece = p.trim_end_matches(['\r', '\n']);
        let head = piece.trim_start();
        if !msg.is_empty() && (is_location(head) || head.starts_with('+')) {
            break;
        }
        if msg.is_empty() && head.is_empty() {
            continue;
        }
        msg.push_str(piece);
    }
    msg.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn first_error_line(err: &str) -> String {
    let text = match err.find("#< CLIXML").map(|i| &err[i + "#< CLIXML".len()..]) {
        Some(xml) => clixml_error(xml),
        None => err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string(),
    };
    text.chars().take(ERROR_SHOWN).collect()
}

fn failed(host: &str, what: &str, a: &Answer) -> String {
    let why = first_error_line(&a.err);
    let why = if why.is_empty() { String::new() } else { format!(": {why}") };
    format!("{host}: {what} failed (exit {}){why}{}", a.code, crate::hostrun::unasked_advice(host, a, ""))
}

fn step(host: &str, what: &str, cmd: &str, input: Option<&[u8]>) -> Result<Answer, String> {
    let a = ssh(host, cmd, input)?;
    if a.code == 0 {
        Ok(a)
    } else {
        Err(failed(host, what, &a))
    }
}

pub fn is_enter(line: &str, bytes_read: usize) -> bool {
    bytes_read > 0 && (line == "\n" || line == "\r\n")
}

fn copy(k: Kind, host: &str, e: &Exact, files: &[(String, Vec<u8>)], out: &mut dyn Write) -> Result<(), String> {
    let name = folder_name(e);
    let names: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
    if !safe_word(&name) || !names.iter().all(|n| plain_name(n)) {
        return Err(format!("{host}: the release names a file that cannot be copied safely"));
    }
    let shown = k.shown(&name);
    match ssh(host, &k.exists(&name), None)? {
        a if a.code == 0 => {
            let _ = writeln!(out, "{host}: {shown} exists already: left alone");
            return Ok(());
        }
        a if a.code != 1 => return Err(failed(host, "the check of the folder", &a)),
        _ => {}
    }
    step(host, "making the folder", &k.prepare(&name), None)?;
    let res = (|| {
        for (n, bytes) in files {
            step(host, &format!("copying {n}"), &k.put(&name, n), Some(bytes))?;
        }
        step(host, "copying INSTALLED", &k.put(&name, "INSTALLED"), Some(installed_file(e).as_bytes()))?;
        if let Some(c) = k.executable(&name, &names) {
            step(host, "making the files executable", &c, None)?;
        }
        let sums = parse_sums(&step(host, "sha256sum", &k.sums(&name, &names), None)?.out);
        for (n, bytes) in files {
            let want = haetty_update::hash::sha256_hex(bytes);
            if !sums.iter().any(|(f, h)| f == n && *h == want) {
                return Err(format!("{host}: {n} does not match its sha256 after the copy"));
            }
        }
        step(host, "moving the folder into place", &k.finish(&name, &names), None)?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = ssh(host, &k.discard(&name), None);
        return Err(e);
    }
    let _ = writeln!(out, "{host}: copied {} files into {shown} (sha256 checked there)", files.len());
    Ok(())
}

fn link(k: Kind, host: &str, e: &Exact, activate: bool, out: &mut dyn Write) -> Result<(), String> {
    let name = folder_name(e);
    let l = k.link_shown();
    let a = step(host, "the link", &k.link(&name, activate), None)?;
    let msg = match a.out.trim() {
        "set" => format!("{host}: {l} now points at {name}"),
        "kept" => format!(
            "{host}: {l} is there already and stays; `haetty remote install {host} --activate` moves it to {name}"
        ),
        "notfile" => return Err(format!("{host}: {l} {}: not touched", k.not_a_link())),
        other => {
            return Err(format!("{host}: the link step answered {:?}", other.chars().take(40).collect::<String>()))
        }
    };
    let _ = writeln!(out, "{msg}");
    Ok(())
}

pub fn run(
    host: &str,
    set: &SshHost,
    update_url: &str,
    activate: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> i32 {
    let fail = |out: &mut dyn Write, code: i32, msg: String| {
        let _ = writeln!(out, "{msg}");
        code
    };
    if let Err(m) = crate::remote::bridge_command(host, set, false, false) {
        return fail(out, 2, m);
    }
    if crate::hosts::resolve(host).is_some_and(|r| r.remote_command) {
        return fail(out, 2, format!("{host}: its ssh config sets a RemoteCommand, so ssh cannot run commands there"));
    }
    let k = Kind::of(set.login_shell());
    let probed = match k {
        Kind::Posix => match ssh_first(host, SYSTEM, FIRST_LIMIT) {
            Ok(a) if a.code == 0 => {
                let u = parse_uname(&a.out);
                if let Some(r) = refusal(host, &u) {
                    return fail(out, 2, r);
                }
                Probed::Linux(parse_glibc(&a.out))
            }
            Ok(a) if win::looks_like_windows(&a.out, &a.err) => return fail(out, 2, win::shell_hint(host)),
            Ok(a) if ssh_own_failure(a.code, &a.err) => return fail(out, 1, failed(host, "uname -sm", &a)),
            Ok(a) => return fail(out, 1, format!("{}; {}", failed(host, "uname -sm", &a), win::shell_maybe(host))),
            Err(e) => return fail(out, 1, e),
        },
        Kind::Windows => match ssh_first(host, &win::command(&win::probe()), FIRST_LIMIT) {
            Ok(a) if a.code == 0 => {
                let p = win::parse_probe(&a.out);
                if let Some(r) = win::refusal(host, &p) {
                    return fail(out, 2, r);
                }
                Probed::Windows(p)
            }
            Ok(a) => return fail(out, 1, failed(host, "the Windows probe", &a)),
            Err(e) => return fail(out, 1, e),
        },
    };
    let version = crate::updater::current();
    let origin = Origin::of(update_url);
    let https = haetty_update::net::Https::new(origin.hosts(), haetty_update::net::TIMEOUT);
    let keys = haetty_update::sign::trusted();
    let e = match exact::fetch(&https, &origin, &version, env!("HAETTY_BUILD_COMMIT"), k.target(), &keys) {
        Ok(e) => e,
        Err(m) => return fail(out, 1, format!("{host}: no release to install: {}", haetty_update::flow::loggable(&m))),
    };
    let dir = haetty_update::flow::dir(&haetty_proto::paths::state_dir());
    let files = match exact::download(&https, &e, &dir, &mut |_, _| {}) {
        Ok(f) => f,
        Err(m) => {
            return fail(out, 1, format!("{host}: the release did not download: {}", haetty_update::flow::loggable(&m)))
        }
    };
    let plan = match &probed {
        Probed::Linux(host_glibc) => {
            let needs = match release_glibc(&files) {
                Ok(v) => v,
                Err(m) => return fail(out, 1, format!("{host}: {m}")),
            };
            if let Some(r) = glibc_refusal(host, *host_glibc, needs) {
                return fail(out, 1, r);
            }
            plan_text(host, &e, activate, &glibc_line(*host_glibc, needs))
        }
        Probed::Windows(p) => {
            if !files.iter().any(|(n, _)| n == "haetty.exe") {
                return fail(out, 1, format!("{host}: the release has no haetty.exe"));
            }
            win::plan_text(host, &folder_name(&e), &e.asset.files.join(", "), e.asset.size, p, activate)
        }
    };
    let _ = write!(out, "{plan}");
    let _ = write!(out, "Enter installs; anything else cancels: ");
    let _ = out.flush();
    let mut line = String::new();
    let n = input.read_line(&mut line).unwrap_or(0);
    if !is_enter(&line, n) {
        let read = match k {
            Kind::Posix => "its system and glibc",
            Kind::Windows => "its system",
        };
        return fail(out, 1, format!("\n{host}: cancelled; nothing was run on the host beyond reading {read}"));
    }
    if let Err(m) = copy(k, host, &e, &files, out).and_then(|_| link(k, host, &e, activate, out)) {
        return fail(out, 1, m);
    }
    0
}

enum Probed {
    Linux(Option<Ver>),
    Windows(win::Probe),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_ssh_that_could_not_ask_ends_without_a_box() {
        let a = |code, unasked, err: &str| Answer { code, out: String::new(), err: err.into(), unasked };
        assert!(could_not_ask(None), "the limit was reached");
        assert!(could_not_ask(Some(&a(255, true, "me@p: Permission denied (publickey).\n"))));
        assert!(could_not_ask(Some(&a(255, true, "Host key verification failed.\n"))));
        assert!(!could_not_ask(Some(&a(255, true, "ssh: connect to host p port 22: Connection refused\n"))));
        assert!(!could_not_ask(Some(&a(0, true, ""))), "a later ssh that worked");
        assert!(!could_not_ask(Some(&a(255, false, "me@p: Permission denied (publickey).\n"))), "it could ask");
    }

    fn piped(program: &str, args: &[&str]) -> Command {
        let mut c = Command::new(program);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }

    fn sh(unix: &str, windows: &str) -> Command {
        let (program, args) = haetty_testkit::platform::shell(haetty_testkit::platform::os(unix, windows));
        piped(&program, &args.iter().map(String::as_str).collect::<Vec<_>>())
    }

    #[test]
    fn a_program_that_hangs_is_killed_at_the_limit_and_nothing_waits_for_its_pipes() {
        let hanging = if cfg!(windows) {
            piped("cmd.exe", &["/d", "/c", "start /b ping -n 9 127.0.0.1 & ping -n 9 127.0.0.1"])
        } else {
            piped("sh", &["-c", "sleep 5 & sleep 5"])
        };
        let t0 = Instant::now();
        let e = run_limited(hanging, "p", None, Duration::from_millis(300)).unwrap_err();
        assert!(e.starts_with("p: no answer in"), "{e}");
        assert!(t0.elapsed() < Duration::from_secs(5), "returned at the limit, not when the pipes closed");
    }

    #[cfg(windows)]
    #[test]
    fn the_limit_ends_the_ssh_of_a_jump_too() {
        let dir = haetty_testkit::run_dir("remote-install-jump-limit");
        let mark = dir.join("later");
        let line = format!("ping -n 3 127.0.0.1 >nul & echo x>\"{}\"", mark.display());
        let mut c = Command::new("cmd.exe");
        std::os::windows::process::CommandExt::raw_arg(
            &mut c,
            format!("/d /s /c \"cmd.exe /d /s /c \"{line}\" & rem\""),
        );
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        assert!(run_until(c, "p", None, Duration::from_millis(700)).unwrap().is_none());
        std::thread::sleep(Duration::from_secs(4));
        let ran_on = mark.exists();
        haetty_testkit::remove_dir_all(&dir);
        assert!(!ran_on, "the program that the ended one had started ran on");
    }

    #[test]
    fn an_ssh_whose_questions_nobody_sees_is_told_to_ask_nothing() {
        let first = Questions::WhereSeen { first: Some(FIRST_LIMIT) };
        let later = Questions::WhereSeen { first: None };
        assert_eq!(first.options(true), (vec!["-oBatchMode=yes".into()], Some(FIRST_LIMIT)));
        assert_eq!(later.options(true), (vec!["-oBatchMode=yes".into()], None), "a long command has no limit");
        assert_eq!(first.options(false), (vec![], None), "a tab, or a system with /dev/tty: ssh asks and waits");
        let probe = (vec!["-oBatchMode=yes".into(), "-oConnectTimeout=8".into()], Some(Duration::from_secs(24)));
        assert_eq!(Questions::Never { seconds: 8 }.options(false), probe);
    }

    #[test]
    fn a_dialog_of_the_person_s_own_still_answers() {
        let env = |set: &[(&str, &str)]| {
            let set: Vec<(String, String)> = set.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
            askpass_answers(move |name| set.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()))
        };
        let (dialog, shown) = (("SSH_ASKPASS", "ask.exe"), ("DISPLAY", ":0"));
        assert!(env(&[dialog, ("SSH_ASKPASS_REQUIRE", "force")]));
        assert!(env(&[dialog, ("SSH_ASKPASS_REQUIRE", "Prefer"), shown]));
        assert!(!env(&[dialog, ("SSH_ASKPASS_REQUIRE", "prefer")]), "ssh asks on the console without DISPLAY");
        assert!(!env(&[dialog, ("SSH_ASKPASS_REQUIRE", "never"), shown]));
        assert!(!env(&[dialog]) && !env(&[]) && !env(&[("SSH_ASKPASS_REQUIRE", "force")]));
        assert!(!env(&[("SSH_ASKPASS", ""), ("SSH_ASKPASS_REQUIRE", "force")]));
    }

    #[test]
    fn what_is_read_from_the_remote_is_capped_and_the_rest_is_drained() {
        let c = sh(
            "head -c 3000000 /dev/zero; echo oops >&2; exit 3",
            "[Console]::Out.Write('0' * 3000000); [Console]::Error.WriteLine('oops'); exit 3",
        );
        let a = run_limited(c, "p", None, Duration::from_secs(20)).unwrap();
        assert_eq!(a.code, 3);
        assert_eq!(a.out.len() as u64, MAX_READ);
        assert_eq!(a.err.trim(), "oops");
    }

    #[test]
    fn an_answer_in_time_is_returned_whole() {
        let c = sh("echo hi; echo bad >&2", "[Console]::Out.Write(\"hi`n\"); [Console]::Error.Write(\"bad`n\")");
        let a = run_limited(c, "p", Some(b"x"), Duration::from_secs(10)).unwrap();
        assert_eq!((a.code, a.out.as_str(), a.err.as_str()), (0, "hi\n", "bad\n"));
    }

    #[test]
    #[should_panic(expected = "a unit test reached the real ssh")]
    fn no_unit_test_starts_ssh() {
        let _ = ssh("nowhere", "true", None);
    }

    use haetty_update::manifest::{Asset, Manifest};
    use haetty_update::version::Version;

    fn exact() -> Exact {
        let asset = Asset {
            target: TARGET.into(),
            file: "haetty-0.8.0-x86_64-linux.tar.gz".into(),
            size: 1234,
            sha256: "a".repeat(64),
            files: vec!["haetty".into(), "haetty-headless".into(), "LICENSE".into()],
        };
        let manifest = Manifest {
            version: Version::parse("0.8.0").unwrap(),
            commit: "1a2b3c4d5e6f0000000000000000000000000000".into(),
            built: String::new(),
            protocol: 27,
            min_update_from: Version::parse("0.0.0").unwrap(),
            assets: vec![asset.clone()],
            notes: String::new(),
            next_keys: vec![],
        };
        Exact { manifest, asset, base: "https://x/".into() }
    }

    #[test]
    fn uname_is_read_from_its_first_line() {
        assert_eq!(parse_uname("Linux x86_64\n"), Uname::LinuxX86);
        assert_eq!(parse_uname("\n  Linux   x86_64  \n"), Uname::LinuxX86);
        assert_eq!(parse_uname("Linux aarch64\n"), Uname::Other("Linux aarch64".into()));
        assert_eq!(parse_uname("Darwin arm64"), Uname::Other("Darwin arm64".into()));
        assert_eq!(parse_uname("Linux x86_64 extra"), Uname::Other("Linux x86_64 extra".into()));
        assert_eq!(parse_uname("MINGW64_NT-10.0-22631 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("MSYS_NT-10.0 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("CYGWIN_NT-10.0 x86_64"), Uname::Windows);
        assert_eq!(parse_uname("Windows_NT x86_64"), Uname::Windows);
        assert_eq!(parse_uname(""), Uname::Other(String::new()));
    }

    #[test]
    fn the_refusals_say_why() {
        assert_eq!(refusal("h", &Uname::LinuxX86), None);
        assert_eq!(
            refusal("h", &Uname::Windows).unwrap(),
            "h: a Windows host behind a POSIX sshd (MSYS, Cygwin) is not served; Windows' own OpenSSH is, with ssh-host.h.shell = cmd or powershell"
        );
        let a = refusal("h", &parse_uname("Linux aarch64")).unwrap();
        assert!(a.contains("aarch64") && a.contains("only Linux x86_64"), "{a}");
        assert!(refusal("h", &parse_uname("")).unwrap().contains("printed nothing"));
    }

    #[test]
    fn a_host_without_daemon_yes_is_refused_before_anything_runs() {
        let mut out = vec![];
        let code = run("hpc", &SshHost::default(), "", false, &mut std::io::empty(), &mut out);
        assert_eq!(code, 2);
        assert!(String::from_utf8(out).unwrap().contains("ssh-host.hpc.daemon = yes"));
    }

    #[test]
    fn the_plan_names_host_release_folder_and_link() {
        let p = plan_text("pauli", &exact(), false, "host 2.43, needs 2.43");
        for want in [
            "haetty remote install pauli",
            "Linux x86_64",
            "0.8.0-1a2b3c4d5e6f",
            "~/.local/opt/haetty/0.8.0-1a2b3c4d5e6f/",
            "haetty, haetty-headless, LICENSE",
            "only if no haetty is there yet",
            "No sudo",
            "glibc:   host 2.43, needs 2.43",
        ] {
            assert!(p.contains(want), "{want}: {p}");
        }
        let a = plan_text("pauli", &exact(), true, "host 2.43, needs 2.43");
        assert!(a.contains("will point there (--activate)") && !a.contains("only if no haetty"), "{a}");
    }

    #[test]
    fn only_a_bare_enter_goes_on() {
        assert!(is_enter("\n", 1));
        assert!(is_enter("\r\n", 2));
        assert!(!is_enter("", 0));
        assert!(!is_enter("y\n", 2));
        assert!(!is_enter(" \n", 2));
        assert!(!is_enter("\n\n", 2));
    }

    #[test]
    fn the_remote_commands_touch_only_the_haetty_folder_and_its_link() {
        let n = "0.8.0-1a2b3c4d5e6f";
        let files = vec!["haetty".to_string(), "LICENSE".to_string()];
        let all = [
            cmd_exists(n),
            cmd_prepare(n),
            cmd_put(n, "haetty"),
            cmd_executable(n, &files),
            cmd_sums(n, &files),
            cmd_finish(n, &files),
            cmd_discard(n),
            cmd_link(n, false),
            cmd_link(n, true),
        ];
        for c in &all {
            assert!(!c.contains("sudo") && !c.contains("kill"), "{c}");
            assert!(c.contains(".local/opt/haetty/0.8.0-1a2b3c4d5e6f") || c.contains("$HOME/.local/bin"), "{c}");
        }
        assert!(cmd_link(n, false).contains("echo kept") && !cmd_link(n, false).contains("mv "));
        assert!(cmd_link(n, true).contains("mv -fT"));
        assert!(cmd_finish(n, &files).contains("[ ! -e \"$d\" ] && mv"));
    }

    #[test]
    fn the_installed_file_is_the_layouts() {
        let t = installed_file(&exact());
        assert!(t.starts_with("version=0.8.0-1a2b3c4d5e6f\nref=haetty-v0.8.0\ncommit=1a2b3c4d5e6f0000"), "{t}");
        assert!(t.contains("\nsource=remote-install\n") && t.contains("installed=20"), "{t}");
    }

    #[test]
    fn sha256sum_lines_are_read() {
        let s = parse_sums("abc123  haetty\ndef456 *LICENSE\n");
        assert_eq!(s, [("haetty".into(), "abc123".into()), ("LICENSE".into(), "def456".into())]);
        let w = parse_sums("abc123  haetty.exe\r\ndef456  LICENSE\r\n");
        assert_eq!(w, [("haetty.exe".into(), "abc123".into()), ("LICENSE".into(), "def456".into())]);
    }

    #[test]
    fn only_ssh_s_own_words_make_a_255_ssh_s_failure() {
        for own in [
            "ssh: connect to host w port 22: Connection refused",
            "ssh: Could not resolve hostname w: Name or service not known",
            "kex_exchange_identification: read: Connection reset by peer",
            "Connection closed by 192.168.0.9 port 22",
            "Permission denied (publickey,password).",
            "Host key verification failed.",
            "Warning: something\nssh: connect to host w port 22: No route to host",
        ] {
            assert!(ssh_own_failure(255, own), "{own}");
            assert!(!ssh_own_failure(1, own), "{own}");
        }
        let cmd =
            "'uname' is not recognized as an internal or external command,\r\noperable program or batch file.\r\n";
        assert!(!ssh_own_failure(255, cmd));
        let cp949 = String::from_utf8_lossy(
            b"'uname'\xc0\xba(\xb4\xc2) \xb3\xbb\xba\xce \xb6\xc7\xb4\xc2 \xbf\xdc\xba\xce \xb8\xed\xb7\xc9\r\n",
        )
        .into_owned();
        assert!(!ssh_own_failure(255, &cp949));
        assert!(!ssh_own_failure(255, ""));
    }

    #[test]
    fn the_first_error_line_is_read_through_powershell_s_clixml() {
        assert_eq!(first_error_line("\n\nfirst\nsecond\n"), "first");
        assert_eq!(first_error_line(""), "");
        let clixml = "#< CLIXML\r\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><S S=\"Error\">Access to the path &apos;C:\\x&apos; is denied._x000D__x000A_</S><S S=\"Error\">At line:9 char:1_x000D__x000A_</S></Objs>";
        assert_eq!(first_error_line(clixml), "Access to the path 'C:\\x' is denied.");
        assert_eq!(first_error_line("#< CLIXML\r\n<Objs></Objs>"), "");
        let warned = format!("Warning: Permanently added 'w' (ED25519) to the list of known hosts.\r\n{clixml}");
        assert_eq!(first_error_line(&warned), "Access to the path 'C:\\x' is denied.");
        let long = "x".repeat(ERROR_SHOWN + 100);
        assert_eq!(first_error_line(&long).len(), ERROR_SHOWN);
    }

    #[test]
    fn a_windows_powershell_error_wrapped_at_120_columns_is_joined_up_to_its_location() {
        let piece = |t: &str| format!("<S S=\"Error\">{t}_x000D__x000A_</S>");
        let path = "C:\\Users\\kim\\AppData\\Local\\Programs\\haetty\\.0.8.0-1a2b3c4d";
        let xml = format!(
            "#< CLIXML\r\n<Objs Version=\"1.1.0.1\">{}{}{}{}{}</Objs>",
            piece(&format!("Exception calling &quot;Move&quot; with &quot;2&quot; argument(s): &quot;Access to the path &apos;{path}")),
            piece("5e6f.partial&apos; is denied.&quot;"),
            piece("At line:12 char:11"),
            piece("+     try { [IO.Directory]::Move($from, $to); return }"),
            piece("    + CategoryInfo          : NotSpecified: (:) [], MethodInvocationException"),
        );
        assert_eq!(
            first_error_line(&xml),
            format!("Exception calling \"Move\" with \"2\" argument(s): \"Access to the path '{path}5e6f.partial' is denied.\"")
        );
        let resolve = format!(
            "#< CLIXML\r\n<Objs>{}{}{}</Objs>",
            piece("Resolve-Path : Cannot find path &apos;C:\\x\\haetty.exe&apos; because it does not"),
            piece(" exist."),
            piece("\u{c704}\u{ce58} \u{c904}:3 \u{bb38}\u{c790}:1"),
        );
        assert_eq!(
            first_error_line(&resolve),
            "Resolve-Path : Cannot find path 'C:\\x\\haetty.exe' because it does not exist."
        );
        let ps7 =
            format!("#< CLIXML\r\n<Objs>{}</Objs>", piece("_x001B_[31;1mCannot find path &apos;x&apos;._x001B_[0m"));
        assert_eq!(first_error_line(&ps7), "Cannot find path 'x'.");
        assert_eq!(first_error_line("#< CLIXML\r\n<Objs><S S=\"Error\">a_x00ZZ_b</S></Objs>"), "a_x00ZZ_b");
        let module = format!(
            "#< CLIXML\r\n<Objs>{}{}{}</Objs>",
            piece("Get-Item : Cannot find path &apos;C:\\x&apos; because it does not exist."),
            piece("At C:\\Windows\\system32\\WindowsPowerShell\\v1.0\\Modules\\M\\M.psm1:10"),
            piece("6 char:36"),
        );
        assert_eq!(first_error_line(&module), "Get-Item : Cannot find path 'C:\\x' because it does not exist.");
        let ko_module = format!(
            "#< CLIXML\r\n<Objs>{}{}</Objs>",
            piece("cause"),
            piece("\u{c704}\u{ce58} C:\\m\\M.psm1:106 \u{bb38}\u{c790}:36")
        );
        assert_eq!(first_error_line(&ko_module), "cause");
        let long = format!("Access to the path &apos;C:\\{}&apos; is denied.", "d\\".repeat(108));
        let whole = first_error_line(&format!("#< CLIXML\r\n<Objs>{}</Objs>", piece(&long)));
        assert!(whole.ends_with("is denied."), "{whole}");
    }

    #[test]
    fn the_shell_setting_chooses_the_command_set() {
        assert_eq!(Kind::of(RemoteShell::Posix), Kind::Posix);
        assert_eq!(Kind::of(RemoteShell::Cmd), Kind::Windows);
        assert_eq!(Kind::of(RemoteShell::PowerShell), Kind::Windows);
        assert_eq!((Kind::Posix.target(), Kind::Windows.target()), ("x86_64-linux", "x86_64-windows"));
        let n = "0.8.0-1a2b3c4d5e6f";
        let files = vec!["haetty.exe".to_string()];
        assert_eq!(Kind::Posix.exists(n), cmd_exists(n));
        assert_eq!(Kind::Posix.link(n, true), cmd_link(n, true));
        assert!(Kind::Posix.executable(n, &files).is_some() && Kind::Windows.executable(n, &files).is_none());
        for c in [
            Kind::Windows.exists(n),
            Kind::Windows.prepare(n),
            Kind::Windows.put(n, "haetty.exe"),
            Kind::Windows.sums(n, &files),
            Kind::Windows.finish(n, &files),
            Kind::Windows.discard(n),
            Kind::Windows.link(n, false),
            Kind::Windows.link(n, true),
        ] {
            assert!(c.starts_with("powershell -NoProfile -NonInteractive -EncodedCommand "), "{c}");
            assert!(!c.contains('"') && !c.contains('\'') && !c.contains('$'), "{c}");
        }
        assert_eq!(Kind::Windows.shown(n), "%LOCALAPPDATA%\\Programs\\haetty\\0.8.0-1a2b3c4d5e6f\\");
        assert_eq!(Kind::Windows.link_shown(), "%LOCALAPPDATA%\\Programs\\haetty\\current");
        assert_eq!(Kind::Posix.shown(n), "~/.local/opt/haetty/0.8.0-1a2b3c4d5e6f/");
    }

    #[test]
    fn a_windows_host_without_daemon_yes_is_refused_before_anything_runs() {
        let mut out = vec![];
        let set = SshHost { shell: Some(RemoteShell::Cmd), ..SshHost::default() };
        assert_eq!(run("kdh02", &set, "", false, &mut std::io::empty(), &mut out), 2);
        assert!(String::from_utf8(out).unwrap().contains("ssh-host.kdh02.daemon = yes"));
    }

    #[test]
    fn a_folder_name_with_a_shell_word_is_not_safe() {
        assert!(safe_word("0.8.0-1a2b3c4d5e6f"));
        assert!(!safe_word("0.8.0; rm -rf ~"));
        assert!(!safe_word("-x"));
        assert!(!safe_word(""));
    }

    fn elf(entries: &[&[&str]]) -> Vec<u8> {
        let mut strtab = vec![0u8];
        let mut at = |s: &str| {
            let o = strtab.len() as u32;
            strtab.extend(s.as_bytes());
            strtab.push(0);
            o
        };
        let file = at("libc.so.6");
        let mut need = vec![];
        for (i, auxes) in entries.iter().enumerate() {
            let last = i + 1 == entries.len();
            need.extend(1u16.to_le_bytes());
            need.extend((auxes.len() as u16).to_le_bytes());
            need.extend(file.to_le_bytes());
            need.extend(16u32.to_le_bytes());
            let size = 16 + 16 * auxes.len() as u32;
            need.extend(if last { 0 } else { size }.to_le_bytes());
            for (j, a) in auxes.iter().enumerate() {
                need.extend([0u8; 4]);
                need.extend([0u8; 4]);
                need.extend(at(a).to_le_bytes());
                need.extend(if j + 1 == auxes.len() { 0u32 } else { 16 }.to_le_bytes());
            }
        }
        let (need_off, str_off) = (64u64, 64 + need.len() as u64);
        let sh_off = str_off + strtab.len() as u64;
        let mut b = vec![0u8; 64];
        b[..6].copy_from_slice(b"\x7fELF\x02\x01");
        b[0x28..0x30].copy_from_slice(&sh_off.to_le_bytes());
        b[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
        b[0x3c..0x3e].copy_from_slice(&3u16.to_le_bytes());
        b.extend(&need);
        b.extend(&strtab);
        b.extend([0u8; 64]);
        for (ty, off, size, link, info) in [
            (0x6fff_fffeu32, need_off, need.len() as u64, 2u32, entries.len() as u32),
            (3, str_off, strtab.len() as u64, 0, 0),
        ] {
            let mut h = [0u8; 64];
            h[4..8].copy_from_slice(&ty.to_le_bytes());
            h[24..32].copy_from_slice(&off.to_le_bytes());
            h[32..40].copy_from_slice(&size.to_le_bytes());
            h[40..44].copy_from_slice(&link.to_le_bytes());
            h[44..48].copy_from_slice(&info.to_le_bytes());
            b.extend(h);
        }
        b
    }

    #[test]
    fn versions_compare_as_numbers_and_private_is_not_one() {
        assert_eq!(parse_ver("2.39"), Some([2, 39, 0]));
        assert_eq!(parse_ver("2.2.5"), Some([2, 2, 5]));
        for bad in ["", "PRIVATE", "2.", ".2", "2.x", "1.2.3.4", "-1"] {
            assert_eq!(parse_ver(bad), None, "{bad}");
        }
        assert!(parse_ver("2.9") < parse_ver("2.39") && parse_ver("2.2.5") < parse_ver("2.34"));
        assert_eq!(ver_text(&[2, 43, 0]), "2.43");
        assert_eq!(ver_text(&[2, 2, 5]), "2.2.5");
    }

    #[test]
    fn the_host_s_libc_is_read_from_getconf_or_ldd() {
        assert_eq!(parse_glibc("Linux x86_64\nglibc 2.39\n"), Some([2, 39, 0]));
        assert_eq!(parse_glibc("Linux x86_64\nldd (Ubuntu GLIBC 2.35-0ubuntu3.8) 2.35\n"), Some([2, 35, 0]));
        assert_eq!(parse_glibc("Linux x86_64\nldd (GNU libc) 2.17\n"), Some([2, 17, 0]));
        assert_eq!(parse_glibc("Linux x86_64\nmusl libc (x86_64)\n"), None);
        assert_eq!(parse_glibc("Linux x86_64\n"), None);
        assert_eq!(parse_glibc("Linux x86_64\nsh: ldd: not found\n"), None);
        assert_eq!(parse_glibc(""), None);
    }

    #[test]
    fn a_host_below_what_the_binary_needs_is_refused_with_both_numbers() {
        let need = Some([2, 43, 0]);
        assert_eq!(
            glibc_refusal("pauli", Some([2, 39, 0]), need).unwrap(),
            "pauli: glibc 2.39 on the host, this haetty needs 2.43: nothing is installed"
        );
        assert_eq!(glibc_refusal("pauli", Some([2, 43, 0]), need), None);
        assert_eq!(glibc_refusal("pauli", Some([2, 44, 0]), need), None);
        assert!(glibc_refusal("alpine", None, need).unwrap().contains("musl or unknown"));
        assert_eq!(glibc_refusal("alpine", None, None), None);
        assert_eq!(glibc_line(Some([2, 43, 0]), need), "host 2.43, needs 2.43");
        assert_eq!(glibc_line(None, None), "host unknown, needs none");
    }

    #[test]
    fn the_elf_reader_takes_the_highest_glibc_and_ignores_private() {
        let b = elf(&[&["GLIBC_2.2.5", "GLIBC_PRIVATE"], &["GLIBC_2.34", "GLIBC_2.9"]]);
        assert_eq!(glibc_needed(&b), Ok(Some([2, 34, 0])));
        assert_eq!(glibc_needed(&elf(&[&["GLIBC_PRIVATE"]])), Ok(None));
        assert_eq!(glibc_needed(&elf(&[&["GLIBC_2.43"]])), Ok(Some([2, 43, 0])));
        let files = vec![("haetty".to_string(), b), ("LICENSE".to_string(), b"MIT".to_vec())];
        assert_eq!(release_glibc(&files), Ok(Some([2, 34, 0])));
        assert!(release_glibc(&files[1..]).is_err());
        assert!(release_glibc(&[("haetty".to_string(), b"#!/bin/sh".to_vec())]).is_err());
    }

    #[test]
    fn malformed_elf_bytes_are_errors_and_never_panic() {
        for b in [&b""[..], b"\x7fELF", b"MZ\x90\0", b"\x7fELF\x01\x01", b"\x7fELF\x02\x02"] {
            assert!(glibc_needed(b).is_err());
        }
        let good = elf(&[&["GLIBC_2.2.5"], &["GLIBC_2.34"]]);
        for n in 0..good.len() {
            let _ = glibc_needed(&good[..n]);
        }
        for i in 0..good.len() {
            for v in [0xffu8, 0, 1] {
                let mut b = good.clone();
                b[i] = v;
                let _ = glibc_needed(&b);
            }
        }
        let mut loops = good.clone();
        let sh = loops.len() - 128;
        loops[sh + 44..sh + 48].copy_from_slice(&u32::MAX.to_le_bytes());
        let aux = 64 + 12;
        loops[aux..aux + 4].copy_from_slice(&0u32.to_le_bytes());
        assert!(glibc_needed(&loops).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_test_binary_itself_needs_some_glibc() {
        let b = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let v = glibc_needed(&b).unwrap().expect("a glibc version");
        assert!(v >= [2, 2, 5], "{v:?}");
    }
}

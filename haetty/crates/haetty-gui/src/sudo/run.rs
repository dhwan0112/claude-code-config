use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use haetty_proto::wire::Secret as Hidden;

use super::line::Ended;
use super::plan::{word, Plan};
use crate::keychain::scan;
use crate::keychain::{HostKey, Label, Secret};

pub const UP: &str = "haetty-sudo-up:";
pub const ASK: &str = "haetty-sudo-ask:";
pub const GO: &str = "haetty-sudo-go:";
pub const END: &str = "haetty-sudo-end:";
pub const NOT_AUTHENTICATED: i32 = 251;
pub const NO_FOLDER: i32 = 252;
pub const NO_STAMP: i32 = 253;
pub const NOT_ALLOWED: i32 = 254;
const SSH_FAILED: i32 = 255;

pub struct Names<'a> {
    pub sh: &'a str,
    pub sudo: &'a str,
}

pub const REMOTE: Names<'static> = Names { sh: "/bin/sh", sudo: "/usr/bin/sudo" };

pub fn script(s: &str) -> String {
    [
        format!("echo {UP} >&2"),
        format!("{s} -k </dev/null"),
        format!("{s} -S -p {ASK} -v || {{ {s} -k </dev/null; exit {NOT_AUTHENTICATED}; }}"),
        format!("echo {GO} >&2"),
        format!("{s} -n -v </dev/null || {{ {s} -k </dev/null; exit {NO_STAMP}; }}"),
        format!("if [ -n \"$1\" ]; then cd -- \"$1\" || {{ {s} -k </dev/null; exit {NO_FOLDER}; }}; fi"),
        "shift".to_string(),
        format!("{s} -n -l -- \"$@\" </dev/null >/dev/null 2>&1 || {{ {s} -k </dev/null; exit {NOT_ALLOWED}; }}"),
        format!("{s} -n -- \"$@\" </dev/null"),
        "code=$?".to_string(),
        format!("echo {END}$code >&2"),
        format!("{s} -k </dev/null 2>/dev/null"),
        "exit $code".to_string(),
    ]
    .join("; ")
}

pub const MAX_OUT: usize = 1 << 20;
const EVERY: Duration = Duration::from_millis(40);
const DRAIN: Duration = Duration::from_secs(2);

pub const NOT_TYPED: &str = "the stored password cannot be typed to sudo as one line";
pub const NO_SSH: &str = "ssh could not be started";
pub const NO_PIN: &str = "the file that names the host's key could not be written and held";
pub const PIN_PATH: &str = "haetty's folder on this machine has a % in its path, which ssh cannot be given";
pub const NOT_STARTED: &str = "the host did not start the request";
pub const SUDO_SILENT: &str = "sudo on that host did not answer in time";
pub const UNASKED: &str = "sudo on that host refused without asking for the password";
pub const LOST: &str = "the connection ended before sudo answered";
pub const NO_FOLDER_THERE: &str = "the folder of the request cannot be entered on that host";
pub const NO_STAMP_THERE: &str =
    "that host keeps no sudo time stamp, so the command cannot run without typing the password to it";
pub const NOT_ALLOWED_THERE: &str = "sudo on that host does not allow this command";

pub struct Waits {
    pub connect: Duration,
    pub sudo: Duration,
    pub run: Duration,
}

pub const WAITS: Waits = Waits {
    connect: haetty_proto::sudo_time::LOGIN,
    sudo: haetty_proto::sudo_time::ASK,
    run: haetty_proto::sudo_time::RUN,
};

pub fn remote(plan: &Plan, names: &Names<'_>) -> String {
    let dir = plan.cwd.0.as_deref().map_or_else(|| "''".to_string(), word);
    format!("exec {} -c '{}' haetty-sudo {dir} {}", names.sh, script(names.sudo), plan.command())
}

fn place(plan: &Plan) -> Option<(String, String, u16)> {
    let label = Label::parse(&plan.label()).ok()?;
    let at = label.place()?;
    Some((at.user.to_string(), at.host.to_string(), at.port))
}

pub fn pin_line(name: &str, port: u16, key: &HostKey) -> String {
    format!("{} {} {}\n", scan::known_name(name, port), key.kind(), scan::b64(key.blob(), true))
}

pub fn pin_value(pin: &Path) -> Option<String> {
    let text = pin.to_str()?.replace('\\', "/");
    (!text.contains(['%', '"'])).then(|| format!("\"{text}\""))
}

pub fn ssh_args(plan: &Plan, key: &HostKey, pin: &Path, line: &str) -> Option<Vec<String>> {
    let (user, name, port) = place(plan)?;
    let pin = pin_value(pin)?;
    let options = [
        format!("UserKnownHostsFile={pin}"),
        format!("GlobalKnownHostsFile={pin}"),
        "StrictHostKeyChecking=yes".to_string(),
        format!("HostKeyAlgorithms={}", key.kind()),
        "UpdateHostKeys=no".to_string(),
        "VerifyHostKeyDNS=no".to_string(),
        "CheckHostIP=no".to_string(),
        "ControlMaster=no".to_string(),
        "ControlPath=none".to_string(),
        "ProxyCommand=none".to_string(),
        "ProxyJump=none".to_string(),
        "BatchMode=yes".to_string(),
        "PasswordAuthentication=no".to_string(),
        "KbdInteractiveAuthentication=no".to_string(),
        "ForwardAgent=no".to_string(),
        "ForwardX11=no".to_string(),
        "PermitLocalCommand=no".to_string(),
    ];
    let mut args = vec!["-F".to_string(), "none".to_string()];
    args.extend(options.into_iter().flat_map(|o| ["-o".to_string(), o]));
    args.extend(["-T", "-l", &user, "-p", &port.to_string(), "--", &name, line].map(str::to_string));
    Some(args)
}

#[cfg(windows)]
pub fn system_ssh(args: &[String]) -> Option<Command> {
    let mut cmd = Command::new(scan::program(scan::SSH)?);
    cmd.args(args);
    scan::environment(&mut cmd);
    scan::hidden(&mut cmd);
    Some(cmd)
}

#[cfg(windows)]
fn held(path: &Path) -> std::io::Result<File> {
    const SHARE_READ: u32 = 1;
    std::os::windows::fs::OpenOptionsExt::share_mode(OpenOptions::new().read(true), SHARE_READ).open(path)
}

#[cfg(not(windows))]
fn held(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

pub struct Pin {
    dir: PathBuf,
    pub file: PathBuf,
    hold: Option<File>,
}

impl Pin {
    pub fn make(parent: &Path, line: &str) -> Option<Pin> {
        let mut name = [0u8; 12];
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut name).ok()?;
        let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
        let dir = parent.join(format!("pin-{name}"));
        std::fs::create_dir_all(parent).ok()?;
        std::fs::create_dir(&dir).ok()?;
        let mut pin = Pin { file: dir.join("known_hosts"), dir, hold: None };
        OpenOptions::new().write(true).create_new(true).open(&pin.file).ok()?.write_all(line.as_bytes()).ok()?;
        let mut hold = held(&pin.file).ok()?;
        let mut back = String::new();
        hold.read_to_string(&mut back).ok()?;
        pin.hold = Some(hold);
        (back == line).then_some(pin)
    }
}

impl Drop for Pin {
    fn drop(&mut self) {
        self.hold = None;
        let _ = std::fs::remove_file(&self.file);
        let _ = std::fs::remove_dir(&self.dir);
    }
}

fn failed(text: String, alarm: bool) -> Ended {
    Ended::Failed { text, alarm }
}

pub fn no_key(host: &str) -> Ended {
    Ended::Told { text: format!("no host key is stored for {host} yet") }
}

fn before_login(host: &str, stderr: &[u8], in_time: bool) -> Ended {
    let text = String::from_utf8_lossy(stderr);
    let other_key = ["Host key verification failed", "HOST IDENTIFICATION HAS CHANGED", "no matching host key type"];
    if other_key.iter().any(|sign| text.contains(sign)) {
        failed(format!("the host key of {host} is not the stored one"), true)
    } else if !in_time {
        let secs = haetty_proto::sudo_time::LOGIN.as_secs();
        failed(
            format!("the login to {host} was not finished in {secs} seconds (touch the security key when it blinks)"),
            false,
        )
    } else if text.contains("Permission denied") {
        failed(format!("cannot log in to {host} without a question"), false)
    } else {
        failed(format!("{host} cannot be reached"), false)
    }
}

pub struct Run<'a> {
    pub plan: &'a Plan,
    pub key: Option<&'a HostKey>,
    pub pins: &'a Path,
    pub names: &'a Names<'a>,
    pub waits: &'a Waits,
}

pub fn run_pinned(
    r: &Run<'_>,
    start: impl FnOnce(&[String]) -> Option<Command>,
    secret: Secret,
    stop: &AtomicBool,
) -> Ended {
    let Some(key) = r.key else { return no_key(&r.plan.host) };
    let Some((_, name, port)) = place(r.plan) else { return no_key(&r.plan.host) };
    if pin_value(r.pins).is_none() {
        return Ended::Refused(PIN_PATH);
    }
    let Some(pin) = Pin::make(r.pins, &pin_line(&name, port, key)) else { return Ended::Refused(NO_PIN) };
    let Some(args) = ssh_args(r.plan, key, &pin.file, &remote(r.plan, r.names)) else {
        return Ended::Refused(PIN_PATH);
    };
    let Some(cmd) = start(&args) else { return Ended::Refused(NO_SSH) };
    let ended = run(cmd, &r.plan.host, secret, stop, r.waits);
    drop(pin);
    ended
}

#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

impl Kept {
    fn push(&mut self, more: &[u8]) {
        let room = MAX_OUT.saturating_sub(self.bytes.len());
        self.bytes.extend_from_slice(&more[..more.len().min(room)]);
        self.cut |= more.len() > room;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    Up,
    Ask,
    Go,
}

#[derive(Default)]
struct Watch {
    up: bool,
    go: bool,
    held: Vec<u8>,
    line_end: bool,
    out: Kept,
    tail: Vec<u8>,
}

const TAIL: usize = 64;

fn end_mark(tail: &[u8]) -> Option<(usize, i32)> {
    let body = tail.strip_suffix(b"\n")?;
    let body = body.strip_suffix(b"\r").unwrap_or(body);
    let digits = body.iter().rev().take_while(|b| b.is_ascii_digit()).count();
    let (head, code) = body.split_at(body.len() - digits);
    if !(1..=3).contains(&digits) || !head.ends_with(END.as_bytes()) {
        return None;
    }
    let code = std::str::from_utf8(code).ok()?.parse().ok()?;
    Some((tail.len() - head.len() + END.len(), code))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn partial(held: &[u8], wanted: &[(Mark, &str)]) -> usize {
    wanted
        .iter()
        .flat_map(|(_, text)| (1..text.len()).filter(move |k| held.ends_with(&text.as_bytes()[..*k])))
        .max()
        .unwrap_or(0)
}

impl Watch {
    fn wanted(&self) -> &'static [(Mark, &'static str)] {
        match (self.up, self.go) {
            (false, _) => &[(Mark::Up, UP)],
            (true, false) => &[(Mark::Ask, ASK), (Mark::Go, GO)],
            (true, true) => &[],
        }
    }

    fn feed(&mut self, chunk: &[u8]) -> Vec<Mark> {
        self.held.extend_from_slice(chunk);
        let mut seen = vec![];
        loop {
            if self.line_end && !self.held.is_empty() {
                if self.held[0] == b'\n' {
                    self.held.remove(0);
                }
                self.line_end = false;
            }
            let wanted = self.wanted();
            let first = wanted
                .iter()
                .filter_map(|(mark, text)| find(&self.held, text.as_bytes()).map(|at| (at, *mark, text.len())))
                .min_by_key(|(at, ..)| *at);
            let Some((at, mark, len)) = first else {
                let pass = self.held.len() - partial(&self.held, wanted);
                let passed: Vec<u8> = self.held.drain(..pass).collect();
                self.pass(&passed);
                return seen;
            };
            self.out.push(&self.held[..at]);
            self.held.drain(..at + len);
            match mark {
                Mark::Up => (self.up, self.line_end) = (true, true),
                Mark::Go => (self.go, self.line_end) = (true, true),
                Mark::Ask => {}
            }
            seen.push(mark);
        }
    }

    fn pass(&mut self, bytes: &[u8]) {
        self.out.push(bytes);
        if self.go {
            self.tail.extend_from_slice(bytes);
            let over = self.tail.len().saturating_sub(TAIL);
            self.tail.drain(..over);
        }
    }

    fn rest(mut self) -> (Kept, Option<i32>) {
        let held = std::mem::take(&mut self.held);
        self.pass(&held);
        let end = end_mark(&self.tail);
        if let Some((len, _)) = end {
            if !self.out.cut && self.out.bytes.len() >= len {
                let keep = self.out.bytes.len() - len;
                self.out.bytes.truncate(keep);
            }
        }
        (self.out, end.map(|(_, code)| code))
    }
}

fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn typed(value: &[u8]) -> bool {
    !value.is_empty() && !value.iter().any(|b| matches!(b, b'\n' | b'\r' | 0))
}

fn outcome(
    host: &str,
    (up, go, asked): (bool, bool, u32),
    code: Option<i32>,
    end: Option<i32>,
    stdout: Kept,
    stderr: Kept,
) -> Ended {
    if let (true, true, Some(code)) = (up, go, end) {
        return Ended::Ran {
            code: Some(code),
            cut: stdout.cut || stderr.cut,
            stdout: Hidden(stdout.bytes),
            stderr: Hidden(stderr.bytes),
        };
    }
    match (up, go, code) {
        (false, _, Some(SSH_FAILED)) => before_login(host, &stderr.bytes, true),
        (false, ..) => Ended::Refused(NOT_STARTED),
        (true, false, _) if asked > 1 => Ended::PasswordRefused,
        (true, false, Some(NOT_AUTHENTICATED)) if asked == 1 => Ended::PasswordRefused,
        (true, false, Some(NOT_AUTHENTICATED)) => Ended::Refused(UNASKED),
        (true, false, _) => Ended::Refused(LOST),
        (true, true, Some(NO_FOLDER)) => Ended::Refused(NO_FOLDER_THERE),
        (true, true, Some(NO_STAMP)) => Ended::Refused(NO_STAMP_THERE),
        (true, true, Some(NOT_ALLOWED)) => Ended::Refused(NOT_ALLOWED_THERE),
        (true, true, _) => Ended::Interrupted,
    }
}

pub fn run(mut cmd: Command, host: &str, secret: Secret, stop: &AtomicBool, waits: &Waits) -> Ended {
    if !typed(secret.expose()) {
        return Ended::Refused(NOT_TYPED);
    }
    let mut secret = Some(secret);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let Ok(mut child) = cmd.spawn() else { return Ended::Refused(NO_SSH) };
    let mut input = child.stdin.take();
    let (Some(mut out), Some(mut err)) = (child.stdout.take(), child.stderr.take()) else {
        end(&mut child);
        return Ended::Refused(NO_SSH);
    };
    let stdout = Arc::new(Mutex::new(Kept::default()));
    let (kept, (out_done, out_end)) = (stdout.clone(), mpsc::channel::<()>());
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n @ 1..) = out.read(&mut buf) {
            kept.lock().unwrap_or_else(|p| p.into_inner()).push(&buf[..n]);
        }
        let _ = out_done.send(());
    });
    let (chunks, from_err) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n @ 1..) = err.read(&mut buf) {
            if chunks.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let taken = |kept: &Arc<Mutex<Kept>>| std::mem::take(&mut *kept.lock().unwrap_or_else(|p| p.into_inner()));
    let mut watch = Watch::default();
    let (mut since, mut limit, mut asked) = (Instant::now(), waits.connect, 0u32);
    loop {
        if stop.load(Ordering::SeqCst) {
            end(&mut child);
            return if watch.go { Ended::Interrupted } else { Ended::Stopped };
        }
        let left = limit.saturating_sub(since.elapsed());
        if left.is_zero() {
            end(&mut child);
            return match (watch.up, watch.go) {
                (false, _) => before_login(host, &watch.rest().0.bytes, false),
                (true, false) => Ended::Refused(SUDO_SILENT),
                (true, true) => Ended::Interrupted,
            };
        }
        let chunk = match from_err.recv_timeout(left.min(EVERY)) {
            Ok(chunk) => chunk,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        for mark in watch.feed(&chunk) {
            match mark {
                Mark::Up => (since, limit) = (Instant::now(), waits.sudo),
                Mark::Ask => {
                    asked += 1;
                    if let (Some(value), Some(mut pipe)) = (secret.take(), input.take()) {
                        let _ = pipe.write_all(value.expose()).and_then(|()| pipe.write_all(b"\n"));
                        let _ = pipe.flush();
                    }
                }
                Mark::Go => {
                    (secret, input) = (None, None);
                    (since, limit) = (Instant::now(), waits.run);
                }
            }
        }
    }
    drop((secret, input));
    let code = child.wait().ok().and_then(|s| s.code());
    let drained = out_end.recv_timeout(DRAIN).is_ok();
    let seen = (watch.up, watch.go, asked);
    let mut out = taken(&stdout);
    out.cut |= !drained;
    let (err, end) = watch.rest();
    outcome(host, seen, code, end, out, err)
}

#[cfg(test)]
pub mod tests {
    use super::super::plan::tests::{bound, shell_words, v, AWKWARD};
    use super::super::plan::Asked;
    use super::*;

    pub const FAKE_SSH: &str = r##"set -u
set --
i=1
while [ "$i" -le "$FAKE_ARGC" ]; do
  eval "set -- \"\$@\" \"\$FAKE_ARG_$i\""
  i=$((i + 1))
done
if [ "$#" -ne 44 ]; then
  echo "fake ssh: unexpected number of arguments" >&2
  exit 98
fi
fixed="$1 $2 $8 ${12} ${14} ${16} ${18} ${20} ${22} ${24} ${26} ${28} ${30} ${32} ${34} ${36} ${37} ${38} ${40} ${42}"
want="-F none StrictHostKeyChecking=yes UpdateHostKeys=no VerifyHostKeyDNS=no CheckHostIP=no ControlMaster=no"
want="$want ControlPath=none ProxyCommand=none ProxyJump=none BatchMode=yes PasswordAuthentication=no"
want="$want KbdInteractiveAuthentication=no ForwardAgent=no ForwardX11=no PermitLocalCommand=no -T -l -p --"
dashes="$3$5$7$9${11}${13}${15}${17}${19}${21}${23}${25}${27}${29}${31}${33}${35}"
if [ "$fixed" != "$want" ] || [ "$dashes" != "-o-o-o-o-o-o-o-o-o-o-o-o-o-o-o-o-o" ]; then
  echo "fake ssh: unexpected arguments" >&2
  exit 98
fi
pin=${4#UserKnownHostsFile=}
if [ "$pin" = "$4" ] || [ "$6" != "GlobalKnownHostsFile=$pin" ]; then
  echo "fake ssh: the two known-hosts options do not name one file" >&2
  exit 98
fi
pin=${pin#\"}
pin=${pin%\"}
user=${39}
port=${41}
name=${43}
line=${44}
target="$user@$name"
printf '%s\n' "$target" >> "$FAKE_DIR/targets"
printf '%s\n' "$@" > "$FAKE_DIR/ssh.args"
env > "$FAKE_DIR/ssh.env"
known=$name
[ "$port" = 22 ] || known="[$name]:$port"
if [ "$(cat "$pin")" != "$known $(cat "$FAKE_DIR/hostkey")" ] ||
  [ "${10}" != "HostKeyAlgorithms=$(cut -d' ' -f1 "$FAKE_DIR/hostkey")" ]; then
  echo "Host key verification failed." >&2
  exit 255
fi
if (echo changed >> "$pin") 2> /dev/null; then
  echo written > "$FAKE_DIR/pin.write"
else
  echo blocked > "$FAKE_DIR/pin.write"
fi
fake=$FAKE_DIR/bin/sudo
rest=${line//"$fake"/}
case "$rest" in
*"sudo -"*)
  echo "fake ssh: the line names a sudo that is not the fake" >&2
  exit 97
  ;;
esac
case "$target" in
*@downhost)
  echo "ssh: connect to host downhost port 22: Connection refused" >&2
  exit 255
  ;;
*@nologinhost)
  echo "tester@nologinhost: Permission denied (publickey)." >&2
  exit 255
  ;;
*@slowhost)
  sleep 4
  exit 255
  ;;
*@mutehost)
  echo "haetty-sudo-up:" >&2
  sleep 4
  exit 0
  ;;
*@bannerhost)
  echo "a banner that says haetty-sudo-ask: and haetty-sudo-go: before anything ran" >&2
  ;;
esac
cut=no
case "$target" in *@cuthost) cut=yes ;; esac
PATH="$FAKE_DIR/bin:/usr/bin:/bin:/sbin"
export PATH
if [ "$(command -v sudo)" != "$FAKE_DIR/bin/sudo" ]; then
  echo "fake ssh: sudo is not the fake" >&2
  exit 97
fi
if [ "$cut" = yes ]; then
  sh -c "$line" 2> "$FAKE_DIR/err.all"
  grep -v '^haetty-sudo-end:' "$FAKE_DIR/err.all" >&2
  exit 255
fi
exec sh -c "$line"
"##;

    pub const FAKE_SUDO: &str = r##"#!/bin/sh
dir=$FAKE_DIR
mode=$(cat "$dir/mode")
stamp="$dir/stamp.$PPID"
env > "$dir/sudo.env"
printf '%s\n' "$#" "$@" >> "$dir/sudo.args"
if [ -e "$dir/noisy" ]; then
  echo "sudo: unable to resolve host testhost: Name or service not known" >&2
fi
log() {
  printf '%s\n' "$*" >> "$dir/calls"
}
may() {
  [ "$mode" != not-allowed ] || return 1
  [ "$mode" = nopasswd-all ] && return 0
  [ "$mode" = nopasswd-cmd ] && [ "$1" = "$(cat "$dir/free")" ] && return 0
  [ -e "$stamp" ]
}
if [ "$mode" = absent ]; then
  log "absent"
  echo "haetty-sudo: line 1: sudo: command not found" >&2
  exit 127
fi
case "${1-}" in
-k)
  [ "$#" -eq 1 ] || exit 96
  rm -f "$stamp"
  log "-k"
  exit 0
  ;;
-S)
  [ "$#" -eq 4 ] && [ "$2" = -p ] && [ "$4" = -v ] || exit 96
  if [ "$mode" = nopasswd-all ]; then
    log "-S -v unasked"
    exit 0
  fi
  n=0
  while [ "$n" -lt 3 ]; do
    n=$((n + 1))
    printf '%s' "$3" >&2
    if ! IFS= read -r line; then
      log "-S -v end of input"
      exit 1
    fi
    sum=$(printf '%s' "$line" | sha256sum | cut -d ' ' -f 1)
    if [ "$sum" = "$(cat "$dir/sha256")" ]; then
      [ "$mode" = no-stamp ] || : > "$stamp"
      log "-S -v right"
      exit 0
    fi
    log "-S -v wrong"
    echo "Sorry, try again." >&2
  done
  exit 1
  ;;
-n)
  shift
  case "${1-}" in
  -v)
    [ "$#" -eq 1 ] || exit 96
    if [ "$mode" = nopasswd-all ] || [ -e "$stamp" ]; then
      log "-n -v yes"
      exit 0
    fi
    log "-n -v no"
    echo "sudo: a password is required" >&2
    exit 1
    ;;
  -l)
    [ "${2-}" = -- ] && [ "$#" -ge 3 ] || exit 96
    shift 2
    if may "$1"; then
      log "-n -l yes"
      command -v "$1"
      exit 0
    fi
    log "-n -l no"
    exit 1
    ;;
  --)
    [ "$#" -ge 2 ] || exit 96
    shift
    if may "$1"; then
      log "-n run"
      exec "$@"
    fi
    log "-n run no"
    echo "sudo: a password is required" >&2
    exit 1
    ;;
  esac
  exit 96
  ;;
esac
exit 96
"##;

    fn bash() -> Option<PathBuf> {
        #[cfg(windows)]
        {
            let launcher = haetty_testkit::fake::git_bash()?;
            let real = launcher.parent()?.parent()?.join("usr").join("bin").join("bash.exe");
            real.is_file().then_some(real)
        }
        #[cfg(not(windows))]
        {
            ["/bin/bash", "/usr/bin/bash"].iter().map(PathBuf::from).find(|p| p.is_file())
        }
    }

    pub fn posix(p: &Path) -> String {
        let s = p.to_string_lossy().replace('\\', "/");
        match s.as_bytes() {
            [drive, b':', b'/', ..] => format!("/{}{}", (*drive as char).to_ascii_lowercase(), &s[2..]),
            _ => s,
        }
    }

    pub fn sha256_hex(bytes: &[u8]) -> String {
        ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn host_key(fill: u8) -> HostKey {
        let mut blob = vec![0, 0, 0, 11];
        blob.extend_from_slice(b"ssh-ed25519");
        blob.extend_from_slice(&[0, 0, 0, 32]);
        blob.extend_from_slice(&[fill; 32]);
        HostKey::new("ssh-ed25519", blob).expect("a host key")
    }

    pub struct Fakes {
        pub dir: PathBuf,
        pub key: HostKey,
        sudo: String,
        bash: PathBuf,
    }

    impl Fakes {
        pub fn new(name: &str, mode: &str, right: &[u8]) -> Option<Fakes> {
            let Some(bash) = bash() else {
                println!("SKIP {name}: no bash on this machine for the fake ssh and the fake sudo");
                return None;
            };
            let dir = haetty_testkit::run_dir(name);
            std::fs::create_dir_all(haetty_testkit::check(&dir.join("bin"))).unwrap();
            let sudo = posix(&dir.join("bin").join("sudo"));
            if sudo != word(&sudo) {
                println!("SKIP {name}: the run folder's path would need quoting in the fixed line");
                return None;
            }
            let f = Fakes { dir, key: host_key(0x5b), sudo, bash };
            f.put("fake-ssh.sh", FAKE_SSH);
            f.put("bin/sudo", FAKE_SUDO);
            f.serves(&f.key);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(f.dir.join("bin/sudo"), std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            f.put("mode", mode);
            f.put("sha256", &sha256_hex(right));
            Some(f)
        }

        pub fn put(&self, file: &str, text: &str) {
            std::fs::write(haetty_testkit::check(&self.dir.join(file)), text).unwrap();
        }

        pub fn lines(&self, file: &str) -> Vec<String> {
            let text = std::fs::read_to_string(self.dir.join(file)).unwrap_or_default();
            text.lines().map(str::to_string).collect()
        }

        pub fn stamps(&self) -> usize {
            let names = std::fs::read_dir(&self.dir).unwrap().flatten().map(|e| e.file_name());
            names.filter(|n| n.to_string_lossy().starts_with("stamp.")).count()
        }

        pub fn holds(&self, value: &[u8]) -> bool {
            fn any(dir: &Path, value: &[u8]) -> bool {
                std::fs::read_dir(dir).unwrap().flatten().any(|e| {
                    let path = e.path();
                    if path.is_dir() {
                        return any(&path, value);
                    }
                    std::fs::read(&path).is_ok_and(|bytes| find(&bytes, value).is_some())
                })
            }
            any(&self.dir, value)
        }

        pub fn serves(&self, key: &HostKey) {
            self.put("hostkey", &format!("{} {}\n", key.kind(), scan::b64(key.blob(), true)));
        }

        pub fn names(&self) -> Names<'_> {
            Names { sh: REMOTE.sh, sudo: &self.sudo }
        }

        pub fn pins(&self) -> PathBuf {
            self.dir.join("pins")
        }

        pub fn go(&self, plan: &Plan, key: Option<&HostKey>, given: Secret, stop: &AtomicBool, waits: &Waits) -> Ended {
            let (pins, names) = (self.pins(), self.names());
            let r = Run { plan, key, pins: &pins, names: &names, waits };
            run_pinned(&r, |args| Some(self.ssh(args)), given, stop)
        }

        pub fn ssh(&self, args: &[String]) -> Command {
            let mut c = Command::new(&self.bash);
            c.arg(posix(&self.dir.join("fake-ssh.sh")));
            haetty_testkit::isolated(&mut c, &self.dir);
            c.current_dir(&self.dir);
            c.env("FAKE_DIR", posix(&self.dir)).env("FAKE_ARGC", args.len().to_string());
            for (i, arg) in args.iter().enumerate() {
                c.env(format!("FAKE_ARG_{}", i + 1), arg);
            }
            if let Some(bin) = self.bash.parent() {
                c.env("PATH", if cfg!(unix) { Path::new("/usr/bin:/bin") } else { bin });
            }
            c
        }
    }

    pub fn plan_at(host: &str, cwd: Option<&str>, words: &[String]) -> Plan {
        let items = bound(&[
            "sudo tester@testhost",
            "sudo tester@testhost:2222",
            "sudo tester@downhost",
            "sudo tester@slowhost",
            "sudo tester@mutehost",
            "sudo tester@bannerhost",
            "sudo tester@cuthost",
            "sudo tester@nologinhost",
        ]);
        let asked =
            Asked { host: None, link: Some(host), windows_host: false, words, cwd, items: Some(&items), machine: None };
        Plan::resolve(&asked).unwrap()
    }

    pub fn plan(words: &[String]) -> Plan {
        plan_at("testhost", None, words)
    }

    pub const RIGHT: &[u8] = b"fake-sudo-value-5b1e";
    const WRONG: &[u8] = b"not-the-fake-value";
    const ALL: [&str; 6] = ["-k", "-S -v right", "-n -v yes", "-n -l yes", "-n run", "-k"];
    const SHORT: Waits =
        Waits { connect: Duration::from_millis(1500), sudo: Duration::from_millis(1500), run: Duration::from_secs(60) };

    fn go_with(f: &Fakes, plan: &Plan, given: &[u8], waits: &Waits) -> Ended {
        f.go(plan, Some(&f.key), Secret::new(given.to_vec()), &AtomicBool::new(false), waits)
    }

    fn host_said(text: &str, alarm: bool) -> Ended {
        Ended::Failed { text: text.to_string(), alarm }
    }

    fn go(f: &Fakes, words: &[&str], given: &[u8]) -> Ended {
        go_with(f, &plan(&v(words)), given, &WAITS)
    }

    fn ran(ended: Ended) -> (Option<i32>, String, String, bool) {
        let Ended::Ran { code, stdout, stderr, cut } = ended else { panic!("a run: {ended:?}") };
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).replace("\r\n", "\n");
        (code, text(stdout.0), text(stderr.0), cut)
    }

    fn marks(parts: &[&[u8]]) -> (Vec<Mark>, String, Watch) {
        let mut w = Watch::default();
        let seen = parts.iter().flat_map(|p| w.feed(p)).collect();
        let out = String::from_utf8_lossy(&w.out.bytes).into_owned();
        (seen, out, w)
    }

    #[test]
    fn the_script_is_one_fixed_line_that_a_login_shell_passes_on_unread() {
        const PROVEN: &str = r##"echo haetty-sudo-up: >&2; /usr/bin/sudo -k </dev/null; /usr/bin/sudo -S -p haetty-sudo-ask: -v || { /usr/bin/sudo -k </dev/null; exit 251; }; echo haetty-sudo-go: >&2; /usr/bin/sudo -n -v </dev/null || { /usr/bin/sudo -k </dev/null; exit 253; }; if [ -n "$1" ]; then cd -- "$1" || { /usr/bin/sudo -k </dev/null; exit 252; }; fi; shift; /usr/bin/sudo -n -l -- "$@" </dev/null >/dev/null 2>&1 || { /usr/bin/sudo -k </dev/null; exit 254; }; /usr/bin/sudo -n -- "$@" </dev/null; code=$?; echo haetty-sudo-end:$code >&2; /usr/bin/sudo -k </dev/null 2>/dev/null; exit $code"##;
        let script = script(REMOTE.sudo);
        assert_eq!(script, PROVEN, "the text that was run by hand under a real sh, with the fake's path for sudo's");
        assert_eq!((REMOTE.sh, REMOTE.sudo), ("/bin/sh", "/usr/bin/sudo"), "programs the host's root owns, by path");
        assert!(!script.contains(['\'', '\\', '\n', '!', '`']), "{script}");
        assert_eq!(script.matches("/usr/bin/sudo -").count(), 10, "sudo is started by its path and by nothing else");
        assert_eq!(script.matches("sudo ").count(), 10, "and under no other name");
        assert!(script.find(GO) < script.find("cd --") && script.find("cd --") < script.find("sudo -n -- "));
        assert!(script.ends_with("echo haetty-sudo-end:$code >&2; /usr/bin/sudo -k </dev/null 2>/dev/null; exit $code"));
        let own = [NOT_AUTHENTICATED, NO_FOLDER, NO_STAMP, NOT_ALLOWED];
        assert!(own.iter().all(|code| script.contains(&format!("exit {code};")) && *code != SSH_FAILED));
        for mark in [UP, ASK, GO, END] {
            assert!(!mark.starts_with("haetty-sudo:"), "{mark} is not what a shell says before its own messages");
        }
        let mut words = v(AWKWARD);
        words.insert(0, "echo".to_string());
        for cwd in [None, Some("/srv/a b"), Some("/srv/it's"), Some("/srv/end\\"), Some("/srv/haetty-sudo-ask:")] {
            let p = plan_at("testhost", cwd, &words);
            let line = remote(&p, &REMOTE);
            let mut expected = v(&["exec", "/bin/sh", "-c", &script, "haetty-sudo", cwd.unwrap_or("")]);
            expected.extend(words.iter().cloned());
            assert_eq!(shell_words(&line, false), expected, "a posix login shell");
            assert_eq!(shell_words(&line, true), expected, "fish as the login shell");
            let args = ssh_args(&p, &host_key(1), Path::new("/run/pin-1/known_hosts"), &line).expect("arguments");
            assert_eq!(args.last(), Some(&line), "the line is one argument, the last");
        }
    }

    const OPTIONS: [&str; 15] = [
        "StrictHostKeyChecking=yes",
        "HostKeyAlgorithms=ssh-ed25519",
        "UpdateHostKeys=no",
        "VerifyHostKeyDNS=no",
        "CheckHostIP=no",
        "ControlMaster=no",
        "ControlPath=none",
        "ProxyCommand=none",
        "ProxyJump=none",
        "BatchMode=yes",
        "PasswordAuthentication=no",
        "KbdInteractiveAuthentication=no",
        "ForwardAgent=no",
        "ForwardX11=no",
        "PermitLocalCommand=no",
    ];

    #[test]
    fn ssh_is_told_everything_on_its_command_line_and_takes_name_port_and_user_from_the_label() {
        let p = plan_at("testhost:2222", None, &v(&["id"]));
        let args =
            ssh_args(&p, &host_key(1), Path::new("C:\\state dir\\pin-1\\known_hosts"), "LINE").expect("arguments");
        let pin = "\"C:/state dir/pin-1/known_hosts\"";
        let mut expected = v(&["-F", "none", "-o", &format!("UserKnownHostsFile={pin}")]);
        expected.extend(v(&["-o", &format!("GlobalKnownHostsFile={pin}")]));
        expected.extend(OPTIONS.iter().flat_map(|o| v(&["-o", o])));
        expected.extend(v(&["-T", "-l", "tester", "-p", "2222", "--", "testhost", "LINE"]));
        assert_eq!(args, expected);
        let plain = ssh_args(&plan(&v(&["id"])), &host_key(1), Path::new("/p/known_hosts"), "LINE").expect("arguments");
        assert_eq!(plain[plain.len() - 7..], ["-l", "tester", "-p", "22", "--", "testhost", "LINE"]);
        assert!(!args.iter().any(|a| a.contains("ConnectTimeout") || a.contains('@')), "{args:?}");

        assert_eq!(
            pin_value(Path::new("/run/with space/known_hosts")).as_deref(),
            Some("\"/run/with space/known_hosts\"")
        );
        for bad in ["/run/per%cent/known_hosts", "/run/quo\"te/known_hosts"] {
            assert_eq!(pin_value(Path::new(bad)), None, "{bad}");
            assert_eq!(ssh_args(&p, &host_key(1), Path::new(bad), "LINE"), None);
        }
        let key = host_key(0x11);
        let text = "AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER";
        assert_eq!(pin_line("testhost", 22, &key), format!("testhost ssh-ed25519 {text}\n"));
        assert_eq!(pin_line("testhost", 2222, &key), format!("[testhost]:2222 ssh-ed25519 {text}\n"));
        assert_eq!(pin_line("fe80::1", 22, &key), format!("fe80::1 ssh-ed25519 {text}\n"));
    }

    #[test]
    fn the_pin_file_is_new_holds_one_line_and_is_gone_when_the_run_is_over() {
        let d = haetty_testkit::run_dir("sudo-run-pin");
        let line = pin_line("testhost", 22, &host_key(7));
        let (a, b) = (Pin::make(&d, &line).expect("a pin"), Pin::make(&d, &line).expect("another"));
        assert!(a.file != b.file && a.file.parent() != b.file.parent(), "a new folder each time");
        assert_eq!(std::fs::read_to_string(&a.file).expect("readable by another reader"), line);
        #[cfg(windows)]
        {
            let moved = a.file.with_extension("moved");
            assert!(OpenOptions::new().append(true).open(&a.file).is_err(), "no writer while it is held");
            assert!(std::fs::write(&a.file, "testhost ssh-ed25519 AAAA\n").is_err(), "nor a rewrite");
            assert!(std::fs::rename(&a.file, &moved).is_err() && std::fs::remove_file(&a.file).is_err());
            assert!(std::fs::rename(&b.file, &a.file).is_err(), "nor another file in its place");
            assert!(std::fs::rename(a.file.parent().unwrap(), d.join("elsewhere")).is_err(), "nor its folder moved");
            assert_eq!(std::fs::read_to_string(&a.file).expect("still readable"), line);
        }
        let (file, dir) = (a.file.clone(), a.file.parent().unwrap().to_path_buf());
        drop(a);
        assert!(!file.exists() && !dir.exists());
        drop(b);
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "nothing is left behind");
        haetty_testkit::remove_dir_all(&d);
    }

    #[test]
    fn what_ssh_says_before_the_login_names_one_of_four_outcomes() {
        let said = |text: &str, in_time| before_login("testhost:2222", text.as_bytes(), in_time);
        let other_key = host_said("the host key of testhost:2222 is not the stored one", true);
        let no_login = host_said("cannot log in to testhost:2222 without a question", false);
        let no_route = host_said("testhost:2222 cannot be reached", false);
        assert_eq!(said("No ED25519 host key is known for [testhost]:2222 and you have requested strict checking.\r\nHost key verification failed.\r\n", true), other_key);
        assert_eq!(said("@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\n", true), other_key);
        assert_eq!(
            said(
                "Unable to negotiate with 127.0.0.1 port 2222: no matching host key type found. Their offer: ssh-rsa\n",
                true
            ),
            other_key
        );
        assert_eq!(said("tester@testhost: Permission denied (publickey).\n", true), no_login);
        let not_in_time = host_said(
            "the login to testhost:2222 was not finished in 60 seconds (touch the security key when it blinks)",
            false,
        );
        assert_eq!(said("", false), not_in_time, "ssh still ran when the time was over: a key that waits for a touch");
        assert_eq!(said("tester@testhost: Permission denied (publickey).\n", false), not_in_time);
        assert_eq!(WAITS.connect.as_secs(), 60, "the number in the sentence is the wait of a shipped run");
        assert_eq!(said("ssh: connect to host testhost port 2222: Connection refused\n", true), no_route);
        assert_eq!(said("ssh: Could not resolve hostname testhost: No such host is known.\n", true), no_route);
        assert_eq!(said("", true), no_route);
        assert_eq!(said("Host key verification failed.\n", false), other_key, "the worst reading wins");
        assert_eq!(no_key("testhost"), Ended::Told { text: "no host key is stored for testhost yet".to_string() });
    }

    #[test]
    fn the_watch_counts_a_prompt_only_between_the_two_marks_of_the_script() {
        let (seen, out, _) = marks(&[b"banner haetty-sudo-ask: haetty-sudo-go:\nhaetty-sudo-up:\nhaetty-sudo-ask:"]);
        assert_eq!((seen, out.as_str()), (vec![Mark::Up, Mark::Ask], "banner haetty-sudo-ask: haetty-sudo-go:\n"));
        let all =
            b"haetty-sudo-up:\nhaetty-sudo-ask:Sorry, try again.\nhaetty-sudo-ask:haetty-sudo-go:\nhaetty-sudo-ask:x\n";
        let whole = marks(&[all]);
        assert_eq!(whole.0, [Mark::Up, Mark::Ask, Mark::Ask, Mark::Go]);
        assert_eq!(whole.1, "Sorry, try again.\nhaetty-sudo-ask:x\n", "after the second mark nothing is a prompt");
        let bytes: Vec<&[u8]> = all.chunks(1).collect();
        let split = marks(&bytes);
        assert_eq!((split.0, split.1), (whole.0, whole.1), "byte by byte");
        let (seen, out, w) = marks(&[b"haetty-sudo-up:\nhaetty-sudo: line 1: sudo: command not found\nhaetty-sudo-as"]);
        assert_eq!((seen, out.as_str()), (vec![Mark::Up], "haetty-sudo: line 1: sudo: command not found\n"));
        assert_eq!(w.rest().0.bytes, b"haetty-sudo: line 1: sudo: command not found\nhaetty-sudo-as");
        let (seen, out, _) = marks(&[b"haetty-sudo-up:haetty-sudo-go:tail"]);
        assert_eq!((seen, out.as_str()), (vec![Mark::Up, Mark::Go], "tail"));
    }

    #[test]
    fn the_end_mark_counts_only_as_the_last_line_after_the_second_mark_and_is_taken_out() {
        let end = |parts: &[&[u8]]| {
            let (kept, code) = marks(parts).2.rest();
            (String::from_utf8_lossy(&kept.bytes).into_owned(), code)
        };
        let started: &[u8] = b"haetty-sudo-up:\nhaetty-sudo-go:\n";
        assert_eq!(end(&[started, b"warn\nhaetty-sudo-end:0\n"]), ("warn\n".to_string(), Some(0)));
        assert_eq!(end(&[started, b"no newline", b"haetty-sudo-end:255\r\n"]), ("no newline".to_string(), Some(255)));
        let whole = [started, &b"x\nhaetty-sudo-end:7\n"[..]].concat();
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(end(&bytes), ("x\n".to_string(), Some(7)), "byte by byte");
        assert_eq!(end(&[started, b"haetty-sudo-end:0\nmore\n"]).1, None, "not the last line");
        assert_eq!(end(&[started, b"haetty-sudo-end:\n"]).1, None, "no code");
        assert_eq!(end(&[started, b"haetty-sudo-end:1234\n"]).1, None, "no exit code has four digits");
        assert_eq!(end(&[started, b"haetty-sudo-end:0"]).1, None, "a line that did not end");
        assert_eq!(end(&[b"haetty-sudo-up:\nhaetty-sudo-end:0\n"]).1, None, "before the second mark");
        let long = vec![b'e'; MAX_OUT + 10];
        let (kept, code) = marks(&[started, &long, b"\nhaetty-sudo-end:3\n"]).2.rest();
        assert_eq!((kept.cut, code), (true, Some(3)), "the end is seen past the limit of what is kept");
    }

    #[test]
    fn output_past_the_limit_is_dropped_and_said() {
        let mut k = Kept::default();
        k.push(&vec![b'a'; MAX_OUT - 1]);
        assert!(!k.cut);
        k.push(b"bc");
        assert_eq!((k.bytes.len(), k.cut, k.bytes.last()), (MAX_OUT, true, Some(&b'b')));
        k.push(b"d");
        assert_eq!(k.bytes.len(), MAX_OUT);
        let full = |cut| Kept { bytes: vec![], cut };
        let ended = |out, err| outcome("testhost", (true, true, 1), Some(0), Some(0), full(out), full(err));
        assert!(matches!(ended(false, true), Ended::Ran { cut: true, .. }));
        assert!(matches!(ended(true, false), Ended::Ran { cut: true, .. }));
        assert!(matches!(ended(false, false), Ended::Ran { cut: false, .. }));
    }

    #[test]
    fn each_way_a_run_ends_is_told_apart_by_the_marks_seen_and_then_by_the_code() {
        let o =
            |up, go, asked, code| outcome("testhost", (up, go, asked), code, None, Kept::default(), Kept::default());
        assert_eq!(o(false, false, 0, Some(255)), host_said("testhost cannot be reached", false));
        assert_eq!(o(false, false, 0, Some(127)), Ended::Refused(NOT_STARTED));
        assert_eq!(o(false, false, 0, None), Ended::Refused(NOT_STARTED));
        assert_eq!(o(true, false, 1, Some(251)), Ended::PasswordRefused);
        assert_eq!(o(true, false, 2, Some(251)), Ended::PasswordRefused);
        assert_eq!(o(true, false, 2, Some(255)), Ended::PasswordRefused);
        assert_eq!(o(true, false, 0, Some(251)), Ended::Refused(UNASKED));
        assert_eq!(o(true, false, 1, Some(255)), Ended::Refused(LOST));
        assert_eq!(o(true, false, 0, Some(0)), Ended::Refused(LOST));
        assert_eq!(o(true, true, 1, Some(252)), Ended::Refused(NO_FOLDER_THERE));
        assert_eq!(o(true, true, 1, Some(253)), Ended::Refused(NO_STAMP_THERE));
        assert_eq!(o(true, true, 0, Some(254)), Ended::Refused(NOT_ALLOWED_THERE));
        for code in [Some(0), Some(1), Some(251), Some(255), None] {
            assert_eq!(o(true, true, 1, code), Ended::Interrupted, "started, and no end mark came");
        }
        for (ssh, end) in [(Some(0), 0), (Some(255), 255), (Some(252), 252), (None, 7), (Some(255), 0)] {
            let empty = || Hidden(vec![]);
            assert_eq!(
                outcome("testhost", (true, true, 1), ssh, Some(end), Kept::default(), Kept::default()),
                Ended::Ran { code: Some(end), stdout: empty(), stderr: empty(), cut: false },
                "the end mark's code is the command's, whatever ssh's own was"
            );
        }
        assert_eq!(
            outcome("testhost", (true, false, 1), Some(0), Some(0), Kept::default(), Kept::default()),
            Ended::Refused(LOST)
        );
        let shown = format!(
            "{:?}",
            outcome(
                "testhost",
                (true, true, 1),
                Some(0),
                Some(0),
                Kept { bytes: b"out-marker".to_vec(), cut: false },
                Kept::default()
            )
        );
        assert!(!shown.contains("out-marker") && shown.contains("bytes"), "{shown}");
    }

    #[test]
    fn a_value_that_is_not_one_line_or_a_program_that_does_not_start_writes_nothing() {
        let stop = AtomicBool::new(false);
        let nowhere = || Command::new(haetty_testkit::run_dir("sudo-run-none").join("no-such-program"));
        for bad in [&b"two\nlines"[..], b"cr\rhere", b"nul\0", b""] {
            assert_eq!(run(nowhere(), "testhost", Secret::new(bad.to_vec()), &stop, &WAITS), Ended::Refused(NOT_TYPED));
        }
        assert_eq!(run(nowhere(), "testhost", Secret::new(RIGHT.to_vec()), &stop, &WAITS), Ended::Refused(NO_SSH));
    }

    #[test]
    fn the_value_is_typed_once_to_the_step_that_only_authenticates_and_the_command_s_output_and_code_come_back() {
        let Some(f) = Fakes::new("sudo-run-once", "normal", RIGHT) else { return };
        let ended = go(&f, &["sh", "-c", "echo out; echo err >&2; exit 7"], RIGHT);
        assert_eq!(ran(ended), (Some(7), "out\n".to_string(), "err\n".to_string(), false));
        assert_eq!(f.lines("calls"), ALL);
        assert_eq!(f.lines("targets"), ["tester@testhost"]);
        assert_eq!(f.stamps(), 0, "the last sudo -k dropped the time stamp");
        assert!(!f.holds(RIGHT), "the value is in no file of the run");
    }

    #[test]
    fn a_real_shell_gives_sudo_the_words_that_were_shown() {
        let Some(f) = Fakes::new("sudo-run-words", "normal", RIGHT) else { return };
        let words: Vec<&str> = ["printf", "%s\\n"].into_iter().chain(AWKWARD.iter().copied()).collect();
        let (code, out, err, _) = ran(go(&f, &words, RIGHT));
        assert_eq!((code, err.as_str()), (Some(0), ""));
        assert_eq!(out.lines().collect::<Vec<_>>(), AWKWARD);
        let (code, out, ..) = ran(go(&f, &["printf", "%s|", "a\\", "\\", "it's", "", "\\'"], RIGHT));
        assert_eq!((code, out.as_str()), (Some(0), "a\\|\\|it's||\\'|"));
    }

    #[test]
    fn a_command_that_prints_the_mark_and_reads_its_input_gets_nothing() {
        let Some(f) = Fakes::new("sudo-run-forged", "normal", RIGHT) else { return };
        let forged = ["sh", "-c", "printf haetty-sudo-ask: >&2; read x; echo \"got=[$x]\""];
        assert_eq!(
            ran(go(&f, &forged, RIGHT)),
            (Some(0), "got=[]\n".to_string(), "haetty-sudo-ask:".to_string(), false)
        );
        assert_eq!(f.lines("calls"), ALL);
        let (code, out, ..) = ran(go(&f, &["cat"], RIGHT));
        assert_eq!((code, out.as_str()), (Some(0), ""), "the command's input is empty");
    }

    #[test]
    fn a_host_where_sudo_asks_nothing_is_typed_nothing() {
        let Some(f) = Fakes::new("sudo-run-nopasswd", "nopasswd-all", RIGHT) else { return };
        let forged = ["sh", "-c", "printf haetty-sudo-ask: >&2; read x; echo \"got=[$x]\""];
        assert_eq!(
            ran(go(&f, &forged, RIGHT)),
            (Some(0), "got=[]\n".to_string(), "haetty-sudo-ask:".to_string(), false)
        );
        assert_eq!(f.lines("calls"), ["-k", "-S -v unasked", "-n -v yes", "-n -l yes", "-n run", "-k"]);
    }

    #[test]
    fn a_command_that_alone_needs_no_password_still_has_the_account_authenticated_first() {
        let Some(f) = Fakes::new("sudo-run-free-command", "nopasswd-cmd", RIGHT) else { return };
        f.put("free", "echo");
        assert_eq!(ran(go(&f, &["echo", "ran"], RIGHT)).1, "ran\n");
        assert_eq!(f.lines("calls"), ALL);
        assert_eq!(go(&f, &["echo", "ran"], WRONG), Ended::PasswordRefused);
    }

    #[test]
    fn a_host_that_keeps_no_time_stamp_is_refused_with_its_own_sentence() {
        let Some(f) = Fakes::new("sudo-run-no-stamp", "no-stamp", RIGHT) else { return };
        assert_eq!(go(&f, &["echo", "ran"], RIGHT), Ended::Refused(NO_STAMP_THERE));
        assert_eq!(f.lines("calls"), ["-k", "-S -v right", "-n -v no", "-k"]);
    }

    #[test]
    fn a_second_prompt_means_the_password_was_refused_and_nothing_more_is_typed() {
        let Some(f) = Fakes::new("sudo-run-wrong", "normal", RIGHT) else { return };
        assert_eq!(go(&f, &["echo", "ran"], WRONG), Ended::PasswordRefused);
        assert_eq!(f.lines("calls"), ["-k", "-S -v wrong", "-S -v end of input", "-k"]);
        assert!(!f.holds(WRONG));
    }

    #[test]
    fn the_folder_of_a_remote_tab_s_request_is_where_the_command_runs_and_its_name_is_never_a_prompt() {
        let Some(f) = Fakes::new("sudo-run-folder", "normal", RIGHT) else { return };
        let here = posix(&f.dir.join("bin"));
        let ended = go_with(&f, &plan_at("testhost", Some(&here), &v(&["pwd"])), RIGHT, &WAITS);
        assert_eq!(ran(ended).1.trim_end(), here);
        for missing in ["no haetty-sudo-ask: here", "none\\", "it's not"] {
            let dir = format!("{}/{missing}", posix(&f.dir));
            let ended = go_with(&f, &plan_at("testhost", Some(&dir), &v(&["echo", "ran"])), RIGHT, &WAITS);
            assert_eq!(ended, Ended::Refused(NO_FOLDER_THERE), "{missing}");
        }
        let calls = f.lines("calls");
        assert_eq!(calls.iter().filter(|c| c.starts_with("-S")).count(), 4, "one prompt answered for each run");
        assert_eq!(
            calls.iter().filter(|c| *c == "-n run").count(),
            1,
            "the command ran only in the folder that exists"
        );
        assert_eq!(f.stamps(), 0);
    }

    #[test]
    fn a_command_sudo_does_not_allow_and_a_host_without_sudo_are_each_said() {
        let Some(f) = Fakes::new("sudo-run-not-allowed", "not-allowed", RIGHT) else { return };
        assert_eq!(go(&f, &["echo", "ran"], RIGHT), Ended::Refused(NOT_ALLOWED_THERE));
        assert_eq!(f.lines("calls"), ["-k", "-S -v right", "-n -v yes", "-n -l no", "-k"]);
        let Some(f) = Fakes::new("sudo-run-absent", "absent", RIGHT) else { return };
        assert_eq!(go(&f, &["echo", "ran"], RIGHT), Ended::Refused(UNASKED), "the shell's own message is no prompt");
        assert!(f.lines("calls").iter().all(|c| c == "absent"));
    }

    #[test]
    fn a_host_that_cannot_be_reached_one_that_is_slow_and_one_where_sudo_is_silent_are_told_apart() {
        let Some(f) = Fakes::new("sudo-run-hosts", "normal", RIGHT) else { return };
        let at = |host: &str| go_with(&f, &plan_at(host, None, &v(&["echo", "ran"])), RIGHT, &SHORT);
        assert_eq!(at("downhost"), host_said("downhost cannot be reached", false));
        assert_eq!(
            at("slowhost"),
            host_said(
                "the login to slowhost was not finished in 60 seconds (touch the security key when it blinks)",
                false
            )
        );
        assert_eq!(at("nologinhost"), host_said("cannot log in to nologinhost without a question", false));
        assert_eq!(at("mutehost"), Ended::Refused(SUDO_SILENT));
        assert_eq!(f.lines("calls"), Vec::<String>::new(), "sudo was never reached");
        let (code, out, err, _) = ran(at("bannerhost"));
        assert_eq!((code, out.as_str()), (Some(0), "ran\n"));
        assert_eq!(err, "a banner that says haetty-sudo-ask: and haetty-sudo-go: before anything ran\n");
        assert_eq!(f.lines("calls"), ALL);
    }

    #[test]
    fn a_stop_ends_the_program_and_a_run_past_its_limit_is_cut() {
        let Some(f) = Fakes::new("sudo-run-stop", "normal", RIGHT) else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let setter = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::SeqCst);
        });
        let slow = plan_at("slowhost", None, &v(&["echo", "ran"]));
        assert_eq!(f.go(&slow, Some(&f.key), Secret::new(RIGHT.to_vec()), &stop, &WAITS), Ended::Stopped);
        assert_eq!(std::fs::read_dir(f.pins()).unwrap().count(), 0, "a stopped run leaves no pin file");
        setter.join().unwrap();
        let brief = Waits { run: Duration::from_millis(700), ..WAITS };
        let ended = go_with(&f, &plan(&v(&["sh", "-c", "echo begun; sleep 4"])), RIGHT, &brief);
        assert_eq!(ended, Ended::Interrupted, "past the limit the end was not seen");
    }

    #[test]
    fn a_run_whose_end_mark_did_not_come_is_interrupted_and_one_that_came_carries_the_command_s_code() {
        let Some(f) = Fakes::new("sudo-run-end", "normal", RIGHT) else { return };
        let (code, out, err, cut) = ran(go(&f, &["sh", "-c", "echo out; echo err >&2; exit 255"], RIGHT));
        assert_eq!((code, out.as_str(), err.as_str(), cut), (Some(255), "out\n", "err\n", false));
        let (code, _, err, _) = ran(go(&f, &["sh", "-c", "echo haetty-sudo-end:0 >&2; exit 3"], RIGHT));
        assert_eq!((code, err.as_str()), (Some(3), "haetty-sudo-end:0\n"), "a command's own mark is not the last line");
        f.put("mode", "nopasswd-all");
        let cut_off = plan_at("cuthost", None, &v(&["sh", "-c", "echo begun; exit 0"]));
        assert_eq!(go_with(&f, &cut_off, RIGHT, &WAITS), Ended::Interrupted, "the connection was lost after the start");
        assert!(f.lines("calls").contains(&"-n run".to_string()), "the command did start");
    }

    #[test]
    fn a_host_with_another_key_gets_no_value_and_a_run_without_a_stored_key_starts_nothing() {
        let Some(f) = Fakes::new("sudo-run-key", "normal", RIGHT) else { return };
        let p = plan(&v(&["echo", "ran"]));
        f.serves(&host_key(0x66));
        assert_eq!(go_with(&f, &p, RIGHT, &WAITS), host_said("the host key of testhost is not the stored one", true));
        assert_eq!(f.lines("calls"), Vec::<String>::new(), "sudo was never reached");
        assert!(!f.holds(RIGHT), "and the value was written nowhere");
        assert_eq!(std::fs::read_dir(f.pins()).unwrap().count(), 0);
        f.serves(&f.key);

        let stop = AtomicBool::new(false);
        let before = f.lines("targets").len();
        assert_eq!(f.go(&p, None, Secret::new(RIGHT.to_vec()), &stop, &WAITS), no_key("testhost"));
        let (odd, names) = (f.dir.join("per%cent"), f.names());
        let r = Run { plan: &p, key: Some(&f.key), pins: &odd, names: &names, waits: &WAITS };
        let started = |args: &[String]| Some(f.ssh(args));
        assert_eq!(run_pinned(&r, started, Secret::new(RIGHT.to_vec()), &stop), Ended::Refused(PIN_PATH));
        assert!(!odd.exists(), "nothing is made at a path ssh cannot be given");
        let none = |_: &[String]| None;
        let r = Run { pins: &f.dir, ..r };
        assert_eq!(run_pinned(&r, none, Secret::new(RIGHT.to_vec()), &stop), Ended::Refused(NO_SSH));
        assert_eq!(f.lines("targets").len(), before, "ssh was started for none of the three");

        let far = plan_at("testhost:2222", Some("/"), &v(&["echo", "ran"]));
        let (code, out, _, _) = ran(go_with(&f, &far, RIGHT, &WAITS));
        assert_eq!((code, out.as_str()), (Some(0), "ran\n"), "the pin line carries the port");
        let args = f.lines("ssh.args");
        assert_eq!(args[36..43], ["-T", "-l", "tester", "-p", "2222", "--", "testhost"]);
        assert!(args[3].starts_with("UserKnownHostsFile=\"") && args[3].ends_with("/known_hosts\""), "{}", args[3]);
        #[cfg(windows)]
        assert_eq!(f.lines("pin.write"), ["blocked"], "a second program cannot write the pin file while ssh runs");
    }

    #[test]
    fn a_host_whose_sudo_warns_on_every_call_still_ends_with_the_end_mark() {
        let Some(f) = Fakes::new("sudo-run-noisy", "normal", RIGHT) else { return };
        f.put("noisy", "");
        let (code, out, err, cut) = ran(go(&f, &["sh", "-c", "echo out; exit 4"], RIGHT));
        assert_eq!((code, out.as_str(), cut), (Some(4), "out\n", false));
        assert!(err.contains("unable to resolve host") && !err.contains(END), "{err}");
        assert_eq!(f.lines("calls"), ALL);
    }

    #[cfg(windows)]
    #[test]
    fn the_system_ssh_reads_the_arguments_as_they_are_meant() {
        let d = haetty_testkit::run_dir("sudo-run-dash-g");
        let pin = d.join("with space").join("pin-1").join("known_hosts");
        let p = plan_at("testhost:2222", None, &v(&["id"]));
        let mut args = ssh_args(&p, &host_key(1), &pin, "LINE").expect("arguments");
        args.insert(0, "-G".to_string());
        let Some(mut ssh) = system_ssh(&args) else {
            println!("SKIP: this machine has no system ssh");
            return;
        };
        let out = ssh.stdin(Stdio::null()).output().expect("ssh -G, which connects nowhere");
        let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
        let file = pin.to_string_lossy().replace('\\', "/").to_lowercase();
        for line in [
            "user tester".to_string(),
            "hostname testhost".to_string(),
            "port 2222".to_string(),
            format!("userknownhostsfile {file}"),
            format!("globalknownhostsfile {file}"),
            "stricthostkeychecking true".to_string(),
            "hostkeyalgorithms ssh-ed25519".to_string(),
            "updatehostkeys false".to_string(),
            "verifyhostkeydns false".to_string(),
            "checkhostip no".to_string(),
            "controlmaster false".to_string(),
            "batchmode yes".to_string(),
            "passwordauthentication no".to_string(),
            "kbdinteractiveauthentication no".to_string(),
            "forwardagent no".to_string(),
            "forwardx11 no".to_string(),
            "permitlocalcommand no".to_string(),
            "requesttty false".to_string(),
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        for absent in ["proxycommand", "proxyjump", "controlpath", "knownhostscommand", "hostkeyalias", "identityagent"]
        {
            assert!(!text.lines().any(|l| l.starts_with(absent)), "{absent}\n{text}");
        }
        let mut names: Vec<String> = ssh.get_envs().map(|(k, _)| k.to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["ProgramData", "SSH_ASKPASS_REQUIRE", "SystemRoot"], "nothing else is passed on");
        haetty_testkit::remove_dir_all(&d);
    }

    #[cfg(windows)]
    #[test]
    fn a_native_program_receives_every_argument_as_it_was_built() {
        let d = haetty_testkit::run_dir("sudo-run-native");
        let exe = d.join("echo").join("ssh.exe");
        let record = haetty_testkit::fake::args_recording(&exe);
        let mut words = v(AWKWARD);
        words.insert(0, "echo".to_string());
        let p = plan_at("testhost", Some("/srv/end\\"), &words);
        let pin = d.join("with space").join("known_hosts");
        let args = ssh_args(&p, &host_key(1), &pin, &remote(&p, &REMOTE)).expect("arguments");
        let status = Command::new(&exe).args(&args).status().expect("the echo program");
        assert!(status.success());
        let got = std::fs::read_to_string(record).expect("what it received");
        assert_eq!(got.lines().collect::<Vec<_>>(), args, "argument by argument, backslashes and quotes included");
        haetty_testkit::remove_dir_all(&d);
    }
}

use std::collections::HashMap;
use std::time::{Duration, Instant};

pub const MAX_PROCS: usize = 500;
pub const END_WINDOW: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub start: u64,
    pub name: String,
    pub command: Option<String>,
    pub cpu_ms: u64,
    pub rss_kb: u64,
    pub left: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sig {
    Term,
    Kill,
}

pub fn list(root: u32, session: &str, commands: bool) -> Vec<Proc> {
    let mut v = sys::list(root, session, commands, std::process::id());
    v.truncate(MAX_PROCS);
    v
}

pub fn tree(root: u32) -> Vec<Proc> {
    list(root, "", false)
}

const MAX_LINE: usize = 256;

pub fn line(pid: u32) -> Vec<u32> {
    let mut line = Vec::new();
    let mut at = pid;
    while at != 0 && line.len() < MAX_LINE && !line.contains(&at) {
        let Some(up) = sys::parent(at) else { break };
        line.push(at);
        at = up;
    }
    line
}

pub fn exe(pid: u32) -> Option<std::path::PathBuf> {
    sys::exe(pid).map(haetty_proto::product::live_path)
}

pub fn argv(pid: u32, start: u64) -> Option<Vec<String>> {
    if pid == 0 || pid > i32::MAX as u32 {
        return None;
    }
    sys::argv(pid, start)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
const MAX_COMMAND: usize = 4096;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn parse_nul_argv(bytes: &[u8]) -> Vec<String> {
    if bytes.is_empty() || bytes.iter().all(|&b| b == 0) {
        return Vec::new();
    }
    let trimmed = bytes.strip_suffix(b"\0").unwrap_or(bytes);
    trimmed.split(|&b| b == 0).map(|w| String::from_utf8_lossy(w).into_owned()).collect()
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn shown_command(mut raw: Vec<u8>) -> Option<String> {
    while raw.last() == Some(&0) {
        raw.pop();
    }
    let s = String::from_utf8_lossy(&raw).replace('\0', " ");
    Some(s).filter(|s| !s.is_empty())
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn words_of(raw: &[u8]) -> Vec<String> {
    whole_words(parse_nul_argv(raw), cut_in_a_word(raw, MAX_COMMAND))
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
fn whole_words(mut words: Vec<String>, cut: bool) -> Vec<String> {
    if cut {
        words.pop();
    }
    words
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn cut_in_a_word(raw: &[u8], cap: usize) -> bool {
    raw.len() >= cap && raw.last() != Some(&0)
}

pub fn check(root: u32, session: &str, pid: u32, start: u64, daemon: u32) -> Result<(), String> {
    if pid == 0 || pid > i32::MAX as u32 {
        return Err("not a process id".into());
    }
    if pid == daemon {
        return Err("the daemon itself is never ended".into());
    }
    if pid == root {
        return Err("the session's own program is ended by closing the session".into());
    }
    sys::check(root, session, pid, start)
}

pub fn signal(pid: u32, start: u64, sig: Sig) -> Result<Sig, String> {
    sys::signal(pid, start, sig)
}

#[derive(Default)]
pub struct Escalation {
    sent: HashMap<(u32, u64), Instant>,
}

impl Escalation {
    pub fn next(&mut self, pid: u32, start: u64, now: Instant) -> Sig {
        self.sent.retain(|_, t| now.duration_since(*t) < END_WINDOW);
        match self.sent.remove(&(pid, start)) {
            Some(_) => Sig::Kill,
            None => {
                self.sent.insert((pid, start), now);
                Sig::Term
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use std::collections::{HashMap, HashSet};
    use std::fs;
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;

    use super::{Proc, Sig, MAX_COMMAND};

    const MAX_ENVIRON: u64 = 1 << 20;
    const MAX_DEPTH: usize = 256;

    #[derive(Debug, PartialEq, Eq)]
    pub struct Stat {
        pub state: char,
        pub ppid: u32,
        pub cpu_ticks: u64,
        pub start: u64,
        pub rss_pages: u64,
        pub name: String,
    }

    pub fn parse_stat(text: &str) -> Option<Stat> {
        let open = text.find('(')?;
        let close = text.rfind(')')?;
        let name = text.get(open + 1..close)?.to_string();
        let rest: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
        let field = |n: usize| rest.get(n - 3).copied();
        Some(Stat {
            state: field(3)?.chars().next()?,
            ppid: field(4)?.parse().ok()?,
            cpu_ticks: field(14)?.parse::<u64>().ok()?.saturating_add(field(15)?.parse().ok()?),
            start: field(22)?.parse().ok()?,
            rss_pages: field(24)?.parse::<i64>().ok()?.max(0) as u64,
            name,
        })
    }

    pub fn has_marker(environ: &[u8], session: &str) -> bool {
        let want = format!("{}={session}", haetty_proto::product::SESSION_ENV);
        environ.split(|b| *b == 0).any(|e| e == want.as_bytes())
    }

    fn read_stat(pid: u32) -> Option<Stat> {
        parse_stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)
    }

    fn marked(pid: u32, session: &str) -> bool {
        let Ok(f) = fs::File::open(format!("/proc/{pid}/environ")) else { return false };
        let mut buf = Vec::new();
        f.take(MAX_ENVIRON).read_to_end(&mut buf).is_ok() && has_marker(&buf, session)
    }

    fn own_uid() -> Option<u32> {
        fs::metadata("/proc/self").ok().map(|m| m.uid())
    }

    fn owned(pid: u32, uid: u32) -> bool {
        fs::metadata(format!("/proc/{pid}")).is_ok_and(|m| m.uid() == uid)
    }

    fn raw_cmdline(pid: u32) -> Option<Vec<u8>> {
        let mut buf = Vec::new();
        fs::File::open(format!("/proc/{pid}/cmdline")).ok()?.take(MAX_COMMAND as u64).read_to_end(&mut buf).ok()?;
        Some(buf)
    }

    fn command_of(pid: u32) -> Option<String> {
        super::shown_command(raw_cmdline(pid)?)
    }

    pub fn argv(pid: u32, start: u64) -> Option<Vec<String>> {
        let uid = own_uid()?;
        if !owned(pid, uid) {
            return None;
        }
        let st = read_stat(pid)?;
        if st.start != start || matches!(st.state, 'Z' | 'X') {
            return None;
        }
        let words = super::words_of(&raw_cmdline(pid)?);
        if words.is_empty() || read_stat(pid)?.start != start {
            return None;
        }
        Some(words)
    }

    fn pids() -> Vec<u32> {
        fs::read_dir("/proc")
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.parse().ok())
            .collect()
    }

    pub fn parent(pid: u32) -> Option<u32> {
        read_stat(pid).map(|s| s.ppid)
    }

    pub fn exe(pid: u32) -> Option<std::path::PathBuf> {
        fs::read_link(format!("/proc/{pid}/exe")).ok()
    }

    pub fn list(root: u32, session: &str, commands: bool, daemon: u32) -> Vec<Proc> {
        let Some(uid) = own_uid() else { return Vec::new() };
        let all: HashMap<u32, Stat> =
            pids().into_iter().filter(|p| owned(*p, uid)).filter_map(|p| Some((p, read_stat(p)?))).collect();
        if !all.contains_key(&root) {
            return Vec::new();
        }
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, s) in &all {
            children.entry(s.ppid).or_default().push(*pid);
        }
        let mut tree: HashSet<u32> = HashSet::from([root]);
        let mut todo = vec![root];
        while let Some(p) = todo.pop() {
            for c in children.get(&p).into_iter().flatten() {
                if tree.insert(*c) {
                    todo.push(*c);
                }
            }
        }
        let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as u64;
        let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
        let mut out: Vec<Proc> = all
            .iter()
            .filter(|(pid, s)| **pid != daemon && s.state != 'Z' && s.state != 'X')
            .filter_map(|(pid, s)| {
                let left = !tree.contains(pid);
                if left && (session.is_empty() || !marked(*pid, session)) {
                    return None;
                }
                Some(Proc {
                    pid: *pid,
                    ppid: s.ppid,
                    start: s.start,
                    name: s.name.clone(),
                    command: if commands { command_of(*pid) } else { None },
                    cpu_ms: s.cpu_ticks.saturating_mul(1000) / ticks,
                    rss_kb: s.rss_pages.saturating_mul(page) / 1024,
                    left,
                })
            })
            .collect();
        out.sort_by_key(|p| (p.left, p.pid));
        out
    }

    pub fn check(root: u32, session: &str, pid: u32, start: u64) -> Result<(), String> {
        let uid = own_uid().ok_or("cannot read /proc")?;
        let st = read_stat(pid).filter(|_| owned(pid, uid)).ok_or("no such process")?;
        if st.start != start {
            return Err("that process id belongs to another process now".into());
        }
        if matches!(st.state, 'Z' | 'X') {
            return Err("that process has already ended".into());
        }
        let mut at = st;
        for _ in 0..MAX_DEPTH {
            if at.ppid == root {
                return Ok(());
            }
            if at.ppid <= 1 {
                break;
            }
            match read_stat(at.ppid) {
                Some(up) => at = up,
                None => break,
            }
        }
        if marked(pid, session) {
            Ok(())
        } else {
            Err("not a process of this session".into())
        }
    }

    pub fn signal(pid: u32, start: u64, sig: Sig) -> Result<Sig, String> {
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
        if fd < 0 {
            return Err(format!("no such process ({})", std::io::Error::last_os_error()));
        }
        let fd = fd as libc::c_int;
        let result = if read_stat(pid).is_none_or(|s| s.start != start) {
            Err("that process id belongs to another process now".to_string())
        } else {
            let n = if sig == Sig::Kill { libc::SIGKILL } else { libc::SIGTERM };
            let r = unsafe { libc::syscall(libc::SYS_pidfd_send_signal, fd, n, std::ptr::null::<libc::c_void>(), 0) };
            if r == 0 {
                Ok(sig)
            } else {
                Err(format!("not signalled ({})", std::io::Error::last_os_error()))
            }
        };
        unsafe { libc::close(fd) };
        result
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_stat_line_with_spaces_and_brackets_in_the_name_is_read() {
            let line = "123 (a b) c)) S 77 123 123 0 -1 4194560 100 0 0 0 7 5 0 0 20 0 1 0 98765 1000 25 18446744073709551615 0 0 0";
            let s = parse_stat(line).unwrap();
            assert_eq!(
                s,
                Stat { state: 'S', ppid: 77, cpu_ticks: 12, start: 98765, rss_pages: 25, name: "a b) c)".into() }
            );
        }

        #[test]
        fn a_short_or_broken_line_is_not_read() {
            assert!(parse_stat("").is_none());
            assert!(parse_stat("1 (x) S 2").is_none());
            assert!(parse_stat("1 (x) S notapid 3").is_none());
        }

        #[test]
        fn the_marker_must_match_the_whole_entry() {
            let env = b"A=1\0HAETTY_SESSION_ID=s-12\0B=2\0";
            assert!(has_marker(env, "s-12"));
            assert!(!has_marker(env, "s-1"));
            assert!(!has_marker(b"XHAETTY_SESSION_ID=s-12\0", "s-12"));
            assert!(!has_marker(b"", "s-12"));
        }
    }
}

#[cfg(windows)]
mod sys {
    use std::mem::{size_of, zeroed};

    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    };

    use super::{Proc, Sig};

    const MAX_COMMAND: usize = 4096;
    const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;

    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(
            process: windows_sys::Win32::Foundation::HANDLE,
            class: u32,
            info: *mut std::ffi::c_void,
            length: u32,
            returned: *mut u32,
        ) -> i32;
    }

    #[repr(C)]
    struct UnicodeString {
        length: u16,
        maximum_length: u16,
        buffer: *const u16,
    }

    fn command_of(h: windows_sys::Win32::Foundation::HANDLE) -> Option<String> {
        let mut size = (size_of::<UnicodeString>() + 2 * MAX_COMMAND) as u32;
        for _ in 0..2 {
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let mut got = 0u32;
            let status = unsafe {
                NtQueryInformationProcess(h, PROCESS_COMMAND_LINE_INFORMATION, buf.as_mut_ptr().cast(), size, &mut got)
            };
            if status < 0 && got > size {
                size = got;
                continue;
            }
            if status < 0 {
                return None;
            }
            let us = unsafe { &*buf.as_ptr().cast::<UnicodeString>() };
            if us.buffer.is_null() || us.length == 0 {
                return None;
            }
            let units = (us.length as usize / 2).min(MAX_COMMAND);
            let wide = unsafe { std::slice::from_raw_parts(us.buffer, units) };
            let s = String::from_utf16_lossy(wide);
            return Some(s.trim().to_string()).filter(|s| !s.is_empty());
        }
        None
    }

    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }

    struct Times {
        start: u64,
        cpu_ms: u64,
    }

    fn times_of(pid: u32, access: u32) -> Option<(Times, windows_sys::Win32::Foundation::HANDLE)> {
        unsafe {
            let h = OpenProcess(access | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
            if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) == 0 {
                CloseHandle(h);
                return None;
            }
            Some((Times { start: ticks(c), cpu_ms: (ticks(k) + ticks(u)) / 10_000 }, h))
        }
    }

    fn working_set_kb(h: windows_sys::Win32::Foundation::HANDLE) -> u64 {
        unsafe {
            let mut m: PROCESS_MEMORY_COUNTERS = zeroed();
            m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if K32GetProcessMemoryInfo(h, &mut m, m.cb) == 0 {
                return 0;
            }
            m.WorkingSetSize as u64 / 1024
        }
    }

    fn entries() -> Vec<(u32, u32, String)> {
        let mut out = Vec::new();
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE || snap.is_null() {
                return out;
            }
            let mut e: PROCESSENTRY32W = zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                out.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
        }
        out
    }

    pub fn parent(_pid: u32) -> Option<u32> {
        None
    }

    pub fn exe(_pid: u32) -> Option<std::path::PathBuf> {
        None
    }

    pub fn list(root: u32, _session: &str, commands: bool, daemon: u32) -> Vec<Proc> {
        let Some(ids) = haetty_pty::job_processes(root) else { return Vec::new() };
        let names = entries();
        let mut out = Vec::new();
        for pid in ids.into_iter().filter(|p| *p != daemon) {
            let Some((t, h)) = times_of(pid, 0) else { continue };
            let rss_kb = working_set_kb(h);
            let command = if commands { command_of(h) } else { None };
            unsafe { CloseHandle(h) };
            let (ppid, name) =
                names.iter().find(|(p, _, _)| *p == pid).map(|(_, pp, n)| (*pp, n.clone())).unwrap_or_default();
            out.push(Proc { pid, ppid, start: t.start, name, command, cpu_ms: t.cpu_ms, rss_kb, left: false });
        }
        out.sort_by_key(|p| p.pid);
        out
    }

    fn command_line(pid: u32, start: u64) -> Option<String> {
        let (t, h) = times_of(pid, 0)?;
        let cmd = if t.start == start { command_of(h) } else { None };
        unsafe { CloseHandle(h) };
        cmd
    }

    pub fn argv(pid: u32, start: u64) -> Option<Vec<String>> {
        let cmd = command_line(pid, start)?;
        let cut = cmd.encode_utf16().count() >= MAX_COMMAND;
        let words = super::whole_words(haetty_cc::programs::activity::split_windows_command_words(&cmd), cut);
        (!words.is_empty()).then_some(words)
    }

    pub fn check(root: u32, _session: &str, pid: u32, start: u64) -> Result<(), String> {
        if !haetty_pty::job_processes(root).is_some_and(|ids| ids.contains(&pid)) {
            return Err("not a process of this session".into());
        }
        match times_of(pid, 0) {
            Some((t, h)) => {
                unsafe { CloseHandle(h) };
                if t.start == start {
                    Ok(())
                } else {
                    Err("that process id belongs to another process now".into())
                }
            }
            None => Err("no such process".into()),
        }
    }

    pub fn signal(pid: u32, start: u64, _sig: Sig) -> Result<Sig, String> {
        let Some((t, h)) = times_of(pid, PROCESS_TERMINATE) else { return Err("no such process".into()) };
        let result = if t.start != start {
            Err("that process id belongs to another process now".to_string())
        } else if unsafe { TerminateProcess(h, 1) } == 0 {
            Err(format!("not ended ({})", std::io::Error::last_os_error()))
        } else {
            Ok(Sig::Kill)
        };
        unsafe { CloseHandle(h) };
        result
    }
}

#[cfg(target_os = "macos")]
mod sys {
    use std::collections::{HashMap, HashSet};

    use haetty_pty::macproc::{self, Info};

    use super::{Proc, Sig, MAX_COMMAND};

    const MAX_DEPTH: usize = 256;

    fn mine(pid: u32) -> Option<Info> {
        // SAFETY: geteuid has no arguments and cannot fail.
        macproc::info(pid).filter(|i| i.uid == unsafe { libc::geteuid() })
    }

    fn marked(pid: u32, session: &str) -> bool {
        let want = format!("{}={session}", haetty_proto::product::SESSION_ENV);
        macproc::args(pid).is_some_and(|a| a.env.iter().any(|e| e == want.as_bytes()))
    }

    fn raw_cmdline(pid: u32) -> Option<Vec<u8>> {
        let mut raw: Vec<u8> = macproc::args(pid)?.argv.into_iter().flat_map(|w| w.into_iter().chain([0])).collect();
        raw.truncate(MAX_COMMAND);
        Some(raw)
    }

    pub fn argv(pid: u32, start: u64) -> Option<Vec<String>> {
        let same = || mine(pid).is_some_and(|i| i.start == start);
        if !same() {
            return None;
        }
        let words = super::words_of(&raw_cmdline(pid)?);
        (!words.is_empty() && same()).then_some(words)
    }

    pub fn parent(pid: u32) -> Option<u32> {
        macproc::parent(pid)
    }

    pub fn exe(pid: u32) -> Option<std::path::PathBuf> {
        macproc::exe(pid)
    }

    pub fn list(root: u32, session: &str, commands: bool, daemon: u32) -> Vec<Proc> {
        let all: HashMap<u32, Info> = macproc::pids().into_iter().filter_map(|p| Some((p, mine(p)?))).collect();
        if !all.contains_key(&root) {
            return Vec::new();
        }
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, i) in &all {
            children.entry(i.ppid).or_default().push(*pid);
        }
        let mut tree: HashSet<u32> = HashSet::from([root]);
        let mut todo = vec![root];
        while let Some(p) = todo.pop() {
            for c in children.get(&p).into_iter().flatten() {
                if tree.insert(*c) {
                    todo.push(*c);
                }
            }
        }
        let mut out: Vec<Proc> = all
            .iter()
            .filter(|(pid, _)| **pid != daemon)
            .filter_map(|(pid, i)| {
                let left = !tree.contains(pid);
                if left && (session.is_empty() || !marked(*pid, session)) {
                    return None;
                }
                let usage = macproc::usage(*pid);
                Some(Proc {
                    pid: *pid,
                    ppid: i.ppid,
                    start: i.start,
                    name: macproc::name(i),
                    command: if commands { raw_cmdline(*pid).and_then(super::shown_command) } else { None },
                    cpu_ms: usage.cpu_ms,
                    rss_kb: usage.rss_kb,
                    left,
                })
            })
            .collect();
        out.sort_by_key(|p| (p.left, p.pid));
        out
    }

    pub fn check(root: u32, session: &str, pid: u32, start: u64) -> Result<(), String> {
        let Some(found) = mine(pid) else {
            // SAFETY: signal 0 only asks whether the process id is taken.
            let kept = macproc::ended(pid) && unsafe { libc::kill(pid as libc::pid_t, 0) } == 0;
            return Err(if kept { "that process has already ended" } else { "no such process" }.into());
        };
        if found.start != start {
            return Err("that process id belongs to another process now".into());
        }
        let mut parent = found.ppid;
        for _ in 0..MAX_DEPTH {
            if parent == root {
                return Ok(());
            }
            if parent <= 1 {
                break;
            }
            match mine(parent) {
                Some(up) => parent = up.ppid,
                None => break,
            }
        }
        if marked(pid, session) {
            Ok(())
        } else {
            Err("not a process of this session".into())
        }
    }

    pub fn signal(pid: u32, start: u64, sig: Sig) -> Result<Sig, String> {
        let found = mine(pid).ok_or("no such process")?;
        if found.start != start {
            return Err("that process id belongs to another process now".into());
        }
        let n = if sig == Sig::Kill { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY: a plain signal to one process of this user whose start time was just read.
        if unsafe { libc::kill(pid as libc::pid_t, n) } == 0 {
            Ok(sig)
        } else {
            Err(format!("not signalled ({})", std::io::Error::last_os_error()))
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod sys {
    use super::{Proc, Sig};

    pub fn parent(_pid: u32) -> Option<u32> {
        None
    }

    pub fn exe(_pid: u32) -> Option<std::path::PathBuf> {
        None
    }

    pub fn list(_: u32, _: &str, _: bool, _: u32) -> Vec<Proc> {
        Vec::new()
    }

    pub fn argv(_: u32, _: u64) -> Option<Vec<String>> {
        None
    }

    pub fn check(_: u32, _: &str, _: u32, _: u64) -> Result<(), String> {
        Err("not supported on this system".into())
    }

    pub fn signal(_: u32, _: u64, _: Sig) -> Result<Sig, String> {
        Err("not supported on this system".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    use std::process::{Child, Command};

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    const APART: &str = if cfg!(target_os = "macos") { "" } else { "setsid " };

    #[test]
    fn a_second_request_within_five_seconds_kills() {
        let mut e = Escalation::default();
        let t = Instant::now();
        assert_eq!(e.next(5, 9, t), Sig::Term);
        assert_eq!(e.next(5, 9, t + Duration::from_secs(4)), Sig::Kill);
        assert_eq!(e.next(5, 9, t + Duration::from_secs(5)), Sig::Term);
    }

    #[test]
    fn a_late_request_and_another_process_start_again() {
        let mut e = Escalation::default();
        let t = Instant::now();
        assert_eq!(e.next(5, 9, t), Sig::Term);
        assert_eq!(e.next(5, 9, t + END_WINDOW), Sig::Term);
        assert_eq!(e.next(6, 9, t + END_WINDOW), Sig::Term);
        assert_eq!(e.next(5, 10, t + END_WINDOW), Sig::Term);
    }

    #[test]
    fn the_daemon_the_top_program_and_nonsense_are_refused_before_anything_is_read() {
        assert!(check(10, "s-1", 0, 1, 99).unwrap_err().contains("not a process id"));
        assert!(check(10, "s-1", u32::MAX, 1, 99).unwrap_err().contains("not a process id"));
        assert!(check(10, "s-1", 99, 1, 99).unwrap_err().contains("daemon"));
        assert!(check(10, "s-1", 10, 1, 99).unwrap_err().contains("own program"));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn reap(mut c: Child) {
        let _ = c.kill();
        let _ = c.wait();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_child_is_listed_and_checked_and_a_wrong_start_time_is_refused() {
        let child = Command::new("sleep").arg("60").spawn().unwrap();
        let me = std::process::id();
        let rows = list(me, "s-unit-a", true);
        let row = rows.iter().find(|r| r.pid == child.id()).expect("the child is listed");
        assert!(!row.left);
        assert_eq!(row.name, "sleep");
        assert_eq!(row.command.as_deref(), Some("sleep 60"));
        assert_eq!(check(me, "s-unit-a", row.pid, row.start, 0), Ok(()));
        assert!(check(me, "s-unit-a", row.pid, row.start + 1, 0).unwrap_err().contains("another process"));
        assert!(check(me, "s-unit-a", 1, 1, 0).is_err());
        let without_cmds = tree(me);
        assert!(without_cmds.iter().all(|r| r.command.is_none()));
        assert_eq!(argv(row.pid, row.start), Some(vec!["sleep".to_string(), "60".to_string()]));
        assert_eq!(argv(row.pid, row.start + 1), None);
        assert_eq!(argv(0, row.start), None);
        reap(child);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn nul_separated_cmdline_splits_into_argv_for_all_three_agy_cases() {
        use haetty_cc::programs::activity::agy_cli_from_args;

        let a1 = parse_nul_argv(b"agy\0--model\0Gemini Carbon\0--effort\0high\0");
        assert_eq!(a1, ["agy", "--model", "Gemini Carbon", "--effort", "high"]);
        let c1 = agy_cli_from_args(&a1[1..]);
        assert_eq!((c1.model.as_deref(), c1.effort.as_deref(), c1.mode), (Some("Gemini Carbon"), Some("high"), None));

        let a2 = parse_nul_argv(b"agy\0don't stop\0--model\0X\0");
        assert_eq!(a2, ["agy", "don't stop", "--model", "X"]);
        let c2 = agy_cli_from_args(&a2[1..]);
        assert_eq!((c2.model.as_deref(), c2.mode), (Some("X"), None));

        let a3 = parse_nul_argv(b"agy\0-p\0use --mode=foo\0");
        assert_eq!(a3, ["agy", "-p", "use --mode=foo"]);
        let c3 = agy_cli_from_args(&a3[1..]);
        assert_eq!((c3.model, c3.mode), (None, None));
        assert!(parse_nul_argv(b"").is_empty() && parse_nul_argv(b"\0").is_empty());
    }

    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    #[test]
    fn a_command_line_cut_at_the_cap_loses_its_cut_last_word() {
        let words = |cut| {
            let all = ["agy", "-p", "long words", "--effort", "hi"].map(String::from).to_vec();
            whole_words(all, cut)
        };
        assert_eq!(words(false).len(), 5);
        assert_eq!(words(true), ["agy", "-p", "long words", "--effort"]);
        let cli = haetty_cc::programs::activity::agy_cli_from_args(&words(true)[1..]);
        assert_eq!(cli.effort, None);
        assert!(whole_words(Vec::new(), true).is_empty());
    }

    #[test]
    fn a_nul_separated_line_is_cut_in_a_word_only_when_it_fills_the_cap_without_a_closing_nul() {
        let cap = 4096;
        let mut line = b"agy\0--effort\0".to_vec();
        line.resize(cap - 1, b'x');
        assert!(!cut_in_a_word(&line, cap), "one byte short of the cap");
        line.push(0);
        assert_eq!(line.len(), cap);
        assert!(!cut_in_a_word(&line, cap), "the cap, and the last word closed by its NUL");
        line[cap - 1] = b'x';
        assert!(cut_in_a_word(&line, cap), "the cap, and the last word still open");
        assert!(!cut_in_a_word(b"agy\0--effort\0high\0", cap));
        assert!(!cut_in_a_word(b"", cap));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_command_line_of_exactly_the_cap_keeps_its_last_word_and_one_byte_more_loses_it() {
        let me = std::process::id();
        let zeros = |n: usize| std::iter::repeat_n("0", n);
        let exact = Command::new("sleep").args(["66", "00"]).args(zeros(2042)).spawn().unwrap();
        let row = tree(me).into_iter().find(|r| r.pid == exact.id()).expect("the child is listed");
        let words = argv(row.pid, row.start).expect("its argument vector");
        assert_eq!(words.len(), 2045, "sleep, 66, 00 and 2042 zeros fill 4096 bytes with the closing NUL");
        assert_eq!(words.last().map(String::as_str), Some("0"));
        reap(exact);

        let over = Command::new("sleep").args(["67", "00"]).args(zeros(2041)).arg("00").spawn().unwrap();
        let row = tree(me).into_iter().find(|r| r.pid == over.id()).expect("the child is listed");
        let words = argv(row.pid, row.start).expect("its argument vector");
        assert_eq!(words.len(), 2044, "the 4096th byte is inside the last word, which is dropped");
        reap(over);
    }

    #[cfg(windows)]
    #[test]
    fn argv_reads_only_the_matching_process_after_a_commandless_tree() {
        let dir = haetty_testkit::run_dir("procs-one-cmdline");
        let agy = dir.join(r"bin\agy.exe");
        haetty_testkit::fake::recording(&agy);
        let cmd = format!(
            "& '{}' --model 'Gemini Carbon' \"don't stop\" -p 'use --mode=foo'",
            agy.display().to_string().replace('\'', "''")
        );
        let spec = haetty_pty::CommandSpec::new(haetty_testkit::fake::powershell())
            .args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command", &cmd])
            .env(haetty_testkit::fake::STAY_MS, "60000");
        let opts = haetty_pty::PtyOptions { conpty_dir: Some(dir.join("conpty")), ..haetty_pty::PtyOptions::default() };
        let mut spawned = haetty_pty::spawn(&spec, haetty_pty::PtySize::cells(80, 24), &opts).unwrap();
        let root = spawned.child.pid().expect("conpty root pid");
        haetty_testkit::wait_until("agy.exe to start inside the session job", Duration::from_secs(30), || {
            haetty_testkit::fake::started(&agy).is_some()
        });
        let rows = tree(root);
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.command.is_none()), "tree() must leave every command unread");
        let row = rows.iter().find(|r| r.name.eq_ignore_ascii_case("agy.exe")).expect("agy.exe listed by name");
        let words = argv(row.pid, row.start).expect("single pid argv");
        let parsed = haetty_cc::programs::activity::agy_cli_from_args(&words[1..]);
        assert_eq!(parsed.model.as_deref(), Some("Gemini Carbon"), "{words:?}");
        assert_eq!(parsed.mode, None, "{words:?}");
        assert_eq!(argv(row.pid, row.start + 1), None);
        assert_eq!(argv(0, row.start), None);
        let _ = spawned.child.kill();
        let _ = spawned.child.wait();
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_child_that_ended_but_is_not_reaped_yet_is_refused() {
        let mut child = Command::new("sleep").arg("62").spawn().unwrap();
        let me = std::process::id();
        let row = list(me, "s-unit-z", false).into_iter().find(|r| r.pid == child.id()).expect("the child is listed");
        child.kill().unwrap();
        #[cfg(target_os = "linux")]
        let zombie = || {
            std::fs::read_to_string(format!("/proc/{}/stat", row.pid))
                .is_ok_and(|s| s.rsplit(')').next().is_some_and(|r| r.trim_start().starts_with('Z')))
        };
        #[cfg(target_os = "macos")]
        let zombie = || haetty_pty::macproc::ended(row.pid);
        haetty_testkit::wait_until("the killed child to wait to be reaped", Duration::from_secs(30), zombie);
        assert!(check(me, "s-unit-z", row.pid, row.start, 0).unwrap_err().contains("already ended"));
        assert!(list(me, "s-unit-z", false).iter().all(|r| r.pid != row.pid));
        child.wait().unwrap();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_process_that_left_the_tree_is_found_by_the_marker_only() {
        let session = format!("s-unit-{}", std::process::id());
        let sh = Command::new("sh")
            .args(["-c", &format!("{APART}sleep 61 >/dev/null 2>&1 &")])
            .env(haetty_proto::product::SESSION_ENV, &session)
            .status()
            .unwrap();
        assert!(sh.success());
        let me = std::process::id();
        let row =
            haetty_testkit::wait_for("the escaped sleep to be listed by its marker", Duration::from_secs(30), || {
                list(me, &session, false).into_iter().find(|r| r.name == "sleep" && r.left)
            });
        assert!(list(me, "s-unit-other", false).iter().all(|r| r.pid != row.pid));
        assert_eq!(check(me, &session, row.pid, row.start, 0), Ok(()));
        assert!(check(me, "s-unit-other", row.pid, row.start, 0).unwrap_err().contains("not a process"));
        assert_eq!(signal(row.pid, row.start, Sig::Kill), Ok(Sig::Kill));
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn the_tree_listing_reads_no_environment_and_leaves_out_what_left_the_tree() {
        let session = format!("s-unit-tree-{}", std::process::id());
        let sh = Command::new("sh")
            .args(["-c", &format!("{APART}sleep 63 >/dev/null 2>&1 &")])
            .env(haetty_proto::product::SESSION_ENV, &session)
            .status()
            .unwrap();
        assert!(sh.success());
        let me = std::process::id();
        let escaped =
            haetty_testkit::wait_for("the escaped sleep to be listed by its marker", Duration::from_secs(30), || {
                list(me, &session, false).into_iter().find(|r| r.name == "sleep" && r.left)
            });
        let child = Command::new("sleep").arg("64").spawn().unwrap();
        let rows = tree(me);
        assert!(rows.iter().any(|r| r.pid == child.id() && !r.left));
        assert!(rows.iter().all(|r| !r.left && r.pid != escaped.pid));
        assert_eq!(signal(escaped.pid, escaped.start, Sig::Kill), Ok(Sig::Kill));
        reap(child);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn term_then_kill_reach_a_process_that_ignores_term() {
        let dir = haetty_testkit::run_dir("procs-ignores-term");
        let trapped = dir.join("trapped");
        let child = Command::new("sh")
            .args(["-c", &format!("trap '' TERM; echo > '{}'; while :; do sleep 1; done", trapped.display())])
            .spawn()
            .unwrap();
        let me = std::process::id();
        let pid = child.id();
        haetty_testkit::wait_until("the shell to have set its trap", Duration::from_secs(60), || trapped.exists());
        let start = list(me, "s-unit-t", false).into_iter().find(|r| r.pid == pid).unwrap().start;
        assert_eq!(signal(pid, start, Sig::Term), Ok(Sig::Term));
        std::thread::sleep(Duration::from_millis(300));
        assert!(list(me, "s-unit-t", false).iter().any(|r| r.pid == pid));
        assert_eq!(signal(pid, start, Sig::Kill), Ok(Sig::Kill));
        reap(child);
        assert!(signal(pid, start, Sig::Kill).is_err());
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    fn spawn_job_session(cmdline: &str) -> (u32, haetty_pty::Spawned) {
        use std::io::Read;
        let opts = haetty_pty::PtyOptions {
            conpty_sideload: false,
            conpty_embedded: false,
            ..haetty_pty::PtyOptions::default()
        };
        let spec = haetty_pty::CommandSpec::new("cmd.exe").arg("/c").arg(cmdline);
        let mut s = haetty_pty::spawn(&spec, haetty_pty::PtySize::cells(80, 24), &opts).unwrap();
        let root = s.child.pid().expect("session root pid");
        let mut reader = std::mem::replace(&mut s.reader, Box::new(std::io::empty()));
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(1..) = reader.read(&mut buf) {}
        });
        (root, s)
    }

    #[cfg(windows)]
    fn close_job_session(mut s: haetty_pty::Spawned) {
        let _ = s.child.kill();
        let _ = s.child.wait();
        drop(s.control);
    }

    #[cfg(windows)]
    #[test]
    fn windows_job_lists_the_session_tree_and_commands_and_checks_start_time() {
        let (root, s) = spawn_job_session("ping -n 60 127.0.0.1 > nul");
        let row = haetty_testkit::wait_for("ping.exe in the session job", Duration::from_secs(30), || {
            list(root, "s-win-a", true).into_iter().find(|r| r.name.eq_ignore_ascii_case("ping.exe"))
        });
        let rows = list(root, "s-win-a", true);
        assert!(rows.iter().any(|r| r.pid == root));
        assert!(rows.windows(2).all(|w| w[0].pid <= w[1].pid));
        assert!(!row.left);
        assert!(row.start > 0);
        assert!(row.command.as_deref().is_some_and(|c| c.contains("127.0.0.1")), "{:?}", row.command);
        assert!(list(root, "s-win-a", false).iter().all(|r| r.command.is_none()));
        let tree_rows = tree(root);
        assert!(tree_rows.iter().any(|r| r.pid == row.pid && !r.left && r.command.is_none()));
        assert_eq!(check(root, "s-win-a", row.pid, row.start, 0), Ok(()));
        assert!(check(root, "s-win-a", row.pid, row.start.wrapping_add(1), 0).unwrap_err().contains("another process"));
        assert!(check(root, "s-win-a", std::process::id(), row.start, 0)
            .unwrap_err()
            .contains("not a process of this"));
        assert!(list(u32::MAX - 1, "s-win-a", false).is_empty());
        close_job_session(s);
    }

    #[cfg(windows)]
    #[test]
    fn windows_signal_refuses_wrong_start_time_and_terminates_a_child_in_the_job() {
        let (root, s) = spawn_job_session("ping -n 60 127.0.0.1 > nul");
        let row = haetty_testkit::wait_for("ping.exe in the session job", Duration::from_secs(30), || {
            tree(root).into_iter().find(|r| r.name.eq_ignore_ascii_case("ping.exe"))
        });
        assert!(signal(row.pid, row.start.wrapping_add(1), Sig::Term).unwrap_err().contains("another process"));
        assert!(tree(root).iter().any(|r| r.pid == row.pid));
        assert_eq!(signal(row.pid, row.start, Sig::Term), Ok(Sig::Kill));
        haetty_testkit::wait_until("terminated ping.exe to leave the job", Duration::from_secs(30), || {
            tree(root).iter().all(|r| r.pid != row.pid)
        });
        assert!(signal(row.pid, row.start, Sig::Kill).is_err());
        close_job_session(s);
    }
}

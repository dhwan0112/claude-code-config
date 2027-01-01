use std::mem::{size_of, zeroed};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::fgwalk::{below, is_node_image, unintegrated_claude, Proc};

const MAX_COMMAND: usize = 4096;
const MAX_IMAGE: usize = 32768;
const PROCESS_COMMAND_LINE_INFORMATION: u32 = 60;

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        process: HANDLE,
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

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn links() -> Option<Vec<(u32, u32)>> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let snap = Owned(snap);
        let mut out = Vec::new();
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap.0, &mut e) != 0;
        while ok {
            out.push((e.th32ProcessID, e.th32ParentProcessID));
            ok = Process32NextW(snap.0, &mut e) != 0;
        }
        Some(out)
    }
}

fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}

fn start_of(h: HANDLE) -> Option<u64> {
    unsafe {
        let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = zeroed();
        (GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) != 0).then(|| ticks(c))
    }
}

fn image_of(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; MAX_IMAGE];
    let mut size = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) };
    (ok != 0).then(|| String::from_utf16_lossy(&buf[..size as usize]))
}

fn command_of(h: HANDLE) -> Option<String> {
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
        return Some(String::from_utf16_lossy(wide)).filter(|s| !s.trim().is_empty());
    }
    None
}

pub fn born_of_pid(pid: u32) -> Option<u64> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let h = Owned(h);
    start_of(h.0)
}

pub fn image_of_pid(pid: u32) -> Option<String> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return None;
    }
    let h = Owned(h);
    image_of(h.0)
}

fn proc_of(pid: u32, ppid: u32) -> Proc {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if h.is_null() {
        return Proc { pid, ppid, start: None, image: String::new(), command: None };
    }
    let h = Owned(h);
    let image = image_of(h.0).unwrap_or_default();
    let command = if is_node_image(&image) { command_of(h.0) } else { None };
    Proc { pid, ppid, start: start_of(h.0), image, command }
}

fn proxy_dir() -> Option<String> {
    static DIR: OnceLock<Option<String>> = OnceLock::new();
    DIR.get_or_init(|| {
        haetty_daemon::Config::default_for_user().ok().map(|c| c.run_dir.join("bin").to_string_lossy().into_owned())
    })
    .clone()
}

pub fn unintegrated_of(shells: &[u32]) -> Vec<bool> {
    let Some(links) = links() else {
        log::debug!("integration off: no process snapshot, shown as nothing");
        return vec![false; shells.len()];
    };
    let ppid_of = |pid: u32| links.iter().find(|(p, _)| *p == pid).map_or(0, |(_, pp)| *pp);
    let mut want = below(&links, shells);
    want.extend(shells.iter().copied());
    let procs: Vec<Proc> = want.into_iter().map(|pid| proc_of(pid, ppid_of(pid))).collect();
    let proxy = proxy_dir();
    shells
        .iter()
        .map(|s| unintegrated_claude(&procs, *s, proxy.as_deref(), haetty_cc::settings::is_claude).is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    use super::*;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[test]
    fn a_claude_below_a_shell_is_seen_while_it_runs_and_only_for_that_shell() {
        let dir = haetty_testkit::run_dir("fgwin");
        let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let claude = dir.join("claude.exe");
        std::fs::copy(system.join("cmd.exe"), haetty_testkit::check(&claude)).unwrap();
        let shell = || {
            Command::new(system.join("cmd.exe"))
                .args(["/d", "/q"])
                .current_dir(&dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .unwrap()
        };
        let (mut one, mut other) = (shell(), shell());
        let pids = [one.id(), other.id()];
        assert_eq!(unintegrated_of(&pids), [false, false], "two plain shells");
        let mut keys = one.stdin.take().unwrap();
        keys.write_all(b".\\claude.exe /d /q\r\n").unwrap();
        haetty_testkit::wait_until("the claude below the first shell", Duration::from_secs(20), || {
            unintegrated_of(&pids) == [true, false]
        });
        let t = Instant::now();
        unintegrated_of(&pids);
        println!("one scan of two shells: {:?}", t.elapsed());
        keys.write_all(b"exit\r\n").unwrap();
        haetty_testkit::wait_until("the claude gone, its shell still there", Duration::from_secs(20), || {
            unintegrated_of(&pids) == [false, false]
        });
        assert!(one.try_wait().unwrap().is_none(), "the shell itself runs on");
        keys.write_all(b"exit\r\n").unwrap();
        drop(keys);
        drop(other.stdin.take());
        one.wait().unwrap();
        other.wait().unwrap();
        haetty_testkit::remove_dir_all(&dir);
    }
}

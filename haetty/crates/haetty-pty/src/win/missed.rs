use std::ffi::c_void;
use std::ops::RangeInclusive;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use windows_sys::Win32::Foundation::{FILETIME, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::JobObjects::IsProcessInJob;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

use super::{last_error, Job, OwnedH};

const PROCESS_BASIC_INFORMATION: u32 = 0;
const PROCESS_CONSOLE_HOST_PROCESS: u32 = 49;
const IS_A_CONSOLE_HOST: usize = 1;
const LOW_BITS: usize = 3;
const CONSOLE_HOSTS: [&str; 2] = ["conhost.exe", "OpenConsole.exe"];
const LONGEST_PATH: usize = 1024;
const LOOK_EVERY: Duration = Duration::from_millis(100);
const ROUNDS: usize = 5;
const FROM_1601_TO_1970: Duration = Duration::from_secs(11_644_473_600);

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        process: HANDLE,
        class: u32,
        info: *mut c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
}

fn told<T>(process: HANDLE, class: u32, mut answer: T) -> Option<T> {
    let size = std::mem::size_of::<T>() as u32;
    let status =
        unsafe { NtQueryInformationProcess(process, class, (&raw mut answer).cast(), size, std::ptr::null_mut()) };
    (status >= 0).then_some(answer)
}

pub(super) fn console_host(process: HANDLE) -> Option<u32> {
    let answer = told(process, PROCESS_CONSOLE_HOST_PROCESS, 0usize)?;
    let pid = u32::try_from(answer & !LOW_BITS).ok()?;
    (answer & IS_A_CONSOLE_HOST != 0 && pid != 0).then_some(pid)
}

fn parent(process: HANDLE) -> Option<u32> {
    u32::try_from(told(process, PROCESS_BASIC_INFORMATION, [0usize; 6])?[5]).ok()
}

fn is_a_console_host(process: HANDLE) -> bool {
    let mut path = [0u16; LONGEST_PATH];
    let mut n = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut n) } == 0 {
        return false;
    }
    let path = String::from_utf16_lossy(&path[..n as usize]);
    let name = path.rsplit('\\').next().unwrap_or_default();
    CONSOLE_HOSTS.iter().any(|host| name.eq_ignore_ascii_case(host))
}

fn started(process: HANDLE) -> Option<u64> {
    let mut times: [FILETIME; 4] = unsafe { std::mem::zeroed() };
    let [begun, ended, kernel, user] = &mut times;
    if unsafe { GetProcessTimes(process, begun, ended, kernel, user) } == 0 {
        return None;
    }
    Some(u64::from(begun.dwHighDateTime) << 32 | u64::from(begun.dwLowDateTime))
}

fn now() -> Option<u64> {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()? + FROM_1601_TO_1970;
    u64::try_from(since.as_nanos() / 100).ok()
}

static ONE_OPENING_AT_A_TIME: Mutex<()> = Mutex::new(());

pub(super) struct Host {
    started_within: RangeInclusive<u64>,
}

impl Host {
    pub(super) fn of_what_is_opened<T>(open: impl FnOnce() -> T) -> (T, Option<Host>) {
        let _alone = ONE_OPENING_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
        let before = now();
        let opened = open();
        let host = before.zip(now()).map(|(before, after)| Host { started_within: before..=after });
        (opened, host)
    }

    #[cfg(test)]
    pub(super) fn of_any_time(self) -> Host {
        Host { started_within: 0..=u64::MAX }
    }

    pub(super) fn is(&self, process: HANDLE) -> bool {
        started(process).is_some_and(|at| self.started_within.contains(&at))
            && parent(process) == Some(unsafe { GetCurrentProcessId() })
            && is_a_console_host(process)
    }

    pub(super) fn is_named_by(&self, process: HANDLE) -> bool {
        let host = || {
            let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, console_host(process)?) };
            (!h.is_null()).then_some(OwnedH(h))
        };
        runs(process) && host().is_some_and(|h| self.is(h.0))
    }

    pub(super) fn programs(&self, job: &Job) -> Vec<(u32, OwnedH)> {
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | PROCESS_TERMINATE;
        job.ids()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|pid| {
                let h = unsafe { OpenProcess(rights, 0, pid) };
                (!h.is_null()).then_some((pid, OwnedH(h)))
            })
            .filter(|(_, h)| in_job(h.0, job) && self.is_named_by(h.0))
            .collect()
    }
}

fn runs(process: HANDLE) -> bool {
    unsafe { WaitForSingleObject(process, 0) != WAIT_OBJECT_0 }
}

fn in_job(process: HANDLE, job: &Job) -> bool {
    let mut inside = 0;
    unsafe { IsProcessInJob(process, job.0, &mut inside) != 0 && inside != 0 }
}

pub(super) fn end_what_names(host: &Host, job: &Job) -> usize {
    let mut ended = 0;
    for _ in 0..ROUNDS {
        let mut now = 0;
        for (_, program) in host.programs(job) {
            if unsafe { TerminateProcess(program.0, 1) } == 0 {
                log::warn!("conpty: a program that missed its console's close: {}", last_error("TerminateProcess"));
            } else {
                now += 1;
            }
        }
        if now == 0 {
            break;
        }
        ended += now;
    }
    ended
}

pub(super) struct Closing {
    pub host: Host,
    pub job: Job,
    pub at_the_close: Vec<(u32, OwnedH)>,
    pub quiet: Duration,
}

impl Closing {
    fn wait_and_end(mut self) {
        for (pid, program) in self.host.programs(&self.job) {
            if !self.at_the_close.iter().any(|(known, _)| *known == pid) {
                self.at_the_close.push((pid, program));
            }
        }
        let mut until = Instant::now() + self.quiet;
        while !self.job.processes().is_ok_and(|n| n == 0) {
            let before = self.at_the_close.len();
            self.at_the_close.retain(|(_, program)| runs(program.0));
            if self.at_the_close.len() < before {
                until = Instant::now() + self.quiet;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let n = end_what_names(&self.host, &self.job);
                if n > 0 {
                    log::info!("conpty: {n} program(s) of a closed session had missed the close: ended");
                }
                return;
            }
            std::thread::sleep(left.min(LOOK_EVERY));
        }
    }

    pub(super) fn look_after(self) {
        self.job.give_up();
        let look = move || self.wait_and_end();
        if let Err(e) = std::thread::Builder::new().name("haetty-after-close".into()).spawn(look) {
            log::warn!("conpty: what missed a session's close is not looked for: {e}");
        }
    }
}

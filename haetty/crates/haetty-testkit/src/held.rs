use std::path::Path;
use std::time::{Duration, SystemTime};

const A_FILE_S_TIME_LAGS_AT_MOST: Duration = Duration::from_millis(20);

pub use system::{runs, Held};

impl Held {
    pub fn told_in(file: &Path) -> Option<Held> {
        let pid = std::fs::read_to_string(file).ok()?.split_whitespace().next()?.parse().ok()?;
        Held::of(pid, std::fs::metadata(file).ok()?.modified().ok()? + A_FILE_S_TIME_LAGS_AT_MOST)
    }
}

#[cfg(unix)]
mod system {
    use super::SystemTime;

    pub struct Held(u32);

    impl Held {
        pub fn of(pid: u32, _seen: SystemTime) -> Option<Held> {
            Some(Held(pid))
        }

        pub fn pid(&self) -> u32 {
            self.0
        }

        pub fn runs(&self) -> bool {
            runs(self.0)
        }
    }

    pub fn runs(pid: u32) -> bool {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .is_ok_and(|s| s.rsplit_once(')').is_some_and(|(_, r)| !r.trim_start().starts_with(['Z', 'X'])))
    }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;
    use std::time::{Duration, UNIX_EPOCH};

    use super::SystemTime;

    type Handle = *mut c_void;

    const TERMINATE: u32 = 0x0001;
    const QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_OBJECT_0: u32 = 0;
    const ERROR_ACCESS_DENIED: i32 = 5;
    const FILETIME_OF_THE_UNIX_EPOCH: u128 = 116_444_736_000_000_000;

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetProcessTimes(process: Handle, start: *mut u64, end: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        fn TerminateProcess(process: Handle, code: u32) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    }

    struct Opened(Handle);

    impl Opened {
        fn with(access: u32, pid: u32) -> std::io::Result<Opened> {
            // SAFETY: a plain Win32 call; the handle it returns is checked below.
            let process = unsafe { OpenProcess(access, 0, pid) };
            if process.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            Ok(Opened(process))
        }

        fn start(&self) -> Option<u64> {
            let (mut start, mut end, mut kernel, mut user) = (0, 0, 0, 0);
            // SAFETY: the handle is open and the four times, each of a FILETIME's size, outlive the call.
            let asked = unsafe { GetProcessTimes(self.0, &mut start, &mut end, &mut kernel, &mut user) };
            (asked != 0).then_some(start)
        }

        fn ended_within(&self, limit: Duration) -> bool {
            // SAFETY: the handle is open.
            unsafe { WaitForSingleObject(self.0, limit.as_millis().min(0xffff_fffe) as u32) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Opened {
        fn drop(&mut self) {
            // SAFETY: the handle is this value's own and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub struct Held {
        process: Opened,
        pid: u32,
    }

    impl Held {
        pub fn of(pid: u32, seen: SystemTime) -> Option<Held> {
            Held::that(pid, |start| u128::from(start) <= filetime(seen))
        }

        pub fn started_at(pid: u32, filetime: u64) -> Option<Held> {
            Held::that(pid, |start| start == filetime)
        }

        fn that(pid: u32, is_it: impl Fn(u64) -> bool) -> Option<Held> {
            let process = Opened::with(TERMINATE | QUERY_LIMITED_INFORMATION | SYNCHRONIZE, pid).ok()?;
            is_it(process.start()?).then_some(Held { process, pid })
        }

        pub fn pid(&self) -> u32 {
            self.pid
        }

        pub fn runs(&self) -> bool {
            !self.ended_within(Duration::ZERO)
        }

        pub fn ended_within(&self, limit: Duration) -> bool {
            self.process.ended_within(limit)
        }

        pub fn end(&self) -> bool {
            // SAFETY: the handle is open.
            self.runs() && unsafe { TerminateProcess(self.process.0, 9) } != 0
        }
    }

    pub fn runs(pid: u32) -> bool {
        match Opened::with(SYNCHRONIZE, pid) {
            Ok(process) => !process.ended_within(Duration::ZERO),
            Err(e) => e.raw_os_error() == Some(ERROR_ACCESS_DENIED),
        }
    }

    fn filetime(time: SystemTime) -> u128 {
        time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100 + FILETIME_OF_THE_UNIX_EPOCH)
    }
}

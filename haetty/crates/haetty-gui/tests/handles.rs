//! Windows: sessions leave no handles behind in a real `haetty daemon` process. Each session has a job object for
//! its programs and the daemon holds its only handle: while sessions are open the daemon has one job object more
//! per session, and after hundreds of sessions opened and closed — a third waiting, a third printing, a third
//! already ended — its handle count is back near where it was and it holds no job object more than before.
//! `three_thousand_sessions_leave_no_handles` is the long form (`-- --ignored`; `HAETTY_TEST_SESSION_ROUNDS` rounds
//! of three sessions, default 1000).
#![cfg(windows)]

mod common;

use std::ffi::c_void;
use std::os::windows::io::AsRawHandle;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::{connect, daemon, endpoint, spec};

type Handle = *mut c_void;

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Handle;
    fn GetProcessHandleCount(process: Handle, count: *mut u32) -> i32;
    fn DuplicateHandle(
        from_process: Handle,
        from: Handle,
        to_process: Handle,
        to: *mut Handle,
        access: u32,
        inherit: i32,
        options: u32,
    ) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryObject(handle: Handle, class: u32, info: *mut c_void, len: u32, returned: *mut u32) -> i32;
}

const OBJECT_TYPE_INFORMATION: u32 = 2;
const DUPLICATE_SAME_ACCESS: u32 = 2;
const HIGHEST_HANDLE_VALUE: usize = 0x1_0000;
const HANDLE_SLACK: u32 = 20;

static ONE_DAEMON_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The kernel's name for the type of object `handle` is ("Job", "File", "Event", …).
fn type_name(handle: Handle) -> Option<String> {
    let mut info = [0u64; 64];
    let mut returned = 0u32;
    // SAFETY: `info` is 512 writable bytes, aligned for the UNICODE_STRING the call puts at its start.
    let status =
        unsafe { NtQueryObject(handle, OBJECT_TYPE_INFORMATION, info.as_mut_ptr().cast(), 512, &mut returned) };
    if status < 0 {
        return None;
    }
    let bytes = info.as_ptr().cast::<u8>();
    // SAFETY: on success the buffer starts with UNICODE_STRING { Length: u16, MaximumLength: u16, Buffer: *u16 } on
    // 64-bit Windows, and Buffer points at Length bytes of UTF-16 inside `info`.
    unsafe {
        let units = usize::from(*bytes.cast::<u16>()) / 2;
        let text = *bytes.add(8).cast::<*const u16>();
        (!text.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(text, units)))
    }
}

/// (every handle, the job objects among them) of `process`, which this process may duplicate handles from.
fn handles(process: Handle) -> (u32, usize) {
    let mut all = 0u32;
    // SAFETY: `process` is the daemon's handle, owned by the test's `Child`.
    assert_ne!(unsafe { GetProcessHandleCount(process, &mut all) }, 0, "GetProcessHandleCount");
    let mut jobs = 0;
    for value in (4..HIGHEST_HANDLE_VALUE).step_by(4) {
        let mut copy: Handle = std::ptr::null_mut();
        // SAFETY: a value that is no handle of `process` makes the call fail; a copy made is closed below.
        let made = unsafe {
            DuplicateHandle(process, value as Handle, GetCurrentProcess(), &mut copy, 0, 0, DUPLICATE_SAME_ACCESS)
        };
        if made == 0 {
            continue;
        }
        if type_name(copy).as_deref() == Some("Job") {
            jobs += 1;
        }
        // SAFETY: `copy` is this process's own handle from the call above.
        unsafe { CloseHandle(copy) };
    }
    (all, jobs)
}

fn waiting() -> (&'static str, Vec<&'static str>) {
    ("cmd.exe", vec!["/c", "ping -n 120 127.0.0.1 > nul"])
}

fn programs() -> [(&'static str, Vec<&'static str>); 3] {
    [waiting(), ("cmd.exe", vec!["/c", "for /L %i in (1,0,2) do @echo out"]), ("cmd.exe", vec!["/c", "exit 0"])]
}

fn wait_for(what: &str, seconds: u64, mut reached: impl FnMut() -> Result<(), String>) {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        match reached() {
            Ok(()) => return,
            Err(now) => assert!(Instant::now() < end, "{what}: {now}"),
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn sessions_leave_no_handles(name: &str, rounds: usize) {
    let _alone = ONE_DAEMON_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = haetty_testkit::run_dir(name);
    let ep = endpoint(&dir, name);
    let mut d = daemon(&dir, &ep);
    let client = connect(&ep, name);
    let process = d.as_raw_handle() as Handle;
    let listed = || client.list_sessions().map_or(usize::MAX, |v| v.len());

    for (p, a) in programs() {
        let id = client.create(spec(p, &a)).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        client.close(&id).unwrap();
    }
    wait_for("the first sessions are closed", 30, || match listed() {
        0 => Ok(()),
        n => Err(format!("{n} still listed")),
    });
    std::thread::sleep(Duration::from_millis(1500));
    let (base, base_jobs) = handles(process);

    let (p, a) = waiting();
    let open: Vec<String> = (0..3).map(|_| client.create(spec(p, &a)).unwrap()).collect();
    wait_for("each open session has a job object in the daemon", 20, || match handles(process).1 {
        n if n == base_jobs + 3 => Ok(()),
        n => Err(format!("{n} job objects with three sessions open, {base_jobs} before")),
    });
    for id in &open {
        client.close(id).unwrap();
    }
    wait_for("a closed session's job object is closed", 30, || match (listed(), handles(process).1) {
        (0, n) if n == base_jobs => Ok(()),
        (l, n) => Err(format!("{n} job objects after closing ({l} sessions listed), {base_jobs} before")),
    });

    let started = Instant::now();
    for round in 0..rounds {
        let ids: Vec<String> = programs().iter().map(|(p, a)| client.create(spec(p, a)).unwrap()).collect();
        std::thread::sleep(Duration::from_millis(if round % 10 == 0 { 200 } else { 20 }));
        for id in &ids {
            let _ = client.close(id);
        }
    }
    let opened = rounds * 3;
    wait_for("the daemon's handles are back", 120, || match (listed(), handles(process)) {
        (0, (all, jobs)) if all <= base + HANDLE_SLACK && jobs == base_jobs => {
            println!(
                "handles: {opened} sessions in {:.0} s; daemon handles {base} -> {all}, job objects {base_jobs} -> {jobs}",
                started.elapsed().as_secs_f32()
            );
            Ok(())
        }
        (l, (all, jobs)) => Err(format!(
            "after {opened} sessions: daemon handles {base} -> {all} (allowed {HANDLE_SLACK} more), job objects \
             {base_jobs} -> {jobs}, {l} sessions listed"
        )),
    });
    let _ = d.kill();
    let _ = d.wait();
    haetty_testkit::remove_dir_all(&dir);
}

#[test]
fn closed_sessions_leave_no_handles_and_no_job_object() {
    sessions_leave_no_handles("handles", 100);
}

#[test]
#[ignore = "several minutes: cargo test -p haetty-gui --test handles -- --ignored --nocapture"]
fn three_thousand_sessions_leave_no_handles() {
    let rounds = std::env::var("HAETTY_TEST_SESSION_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(1000);
    sessions_leave_no_handles("handles-many", rounds);
}

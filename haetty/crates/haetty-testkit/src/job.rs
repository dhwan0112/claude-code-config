use std::ffi::c_void;
use std::io;

type Handle = *mut c_void;

const EXTENDED_LIMIT_INFORMATION: i32 = 9;
const LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;

const KEEP: &str = "HAETTY_TEST_KEEP_LEFT";

#[repr(C)]
#[derive(Default)]
struct BasicLimits {
    process_time: i64,
    job_time: i64,
    flags: u32,
    working_set_min: usize,
    working_set_max: usize,
    active_processes: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct ExtendedLimits {
    basic: BasicLimits,
    io_counters: [u64; 6],
    memory: [usize; 4],
}

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
}

pub fn end_with_this_process() {
    if std::env::var_os(KEEP).is_some_and(|v| !v.is_empty()) {
        return;
    }
    if let Err(e) = join() {
        eprintln!("test isolation: what this test process starts may outlive it: {e}");
    }
}

fn join() -> io::Result<()> {
    let limits = ExtendedLimits {
        basic: BasicLimits { flags: LIMIT_KILL_ON_JOB_CLOSE, ..Default::default() },
        ..Default::default()
    };
    let len = std::mem::size_of::<ExtendedLimits>() as u32;
    // SAFETY: `limits` has the layout and length Windows expects for this class and outlives the call.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null()
            || SetInformationJobObject(job, EXTENDED_LIMIT_INFORMATION, (&raw const limits).cast(), len) == 0
            || AssignProcessToJobObject(job, GetCurrentProcess()) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

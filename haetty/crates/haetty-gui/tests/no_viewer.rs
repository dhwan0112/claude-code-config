#![cfg(windows)]

mod common;

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, TerminateProcess, WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW,
};

const ALONE: &str = "HAETTY_TEST_NO_VIEWER";
const DETACHED_PROCESS: u32 = 0x0000_0008;
const GENERIC_ALL: u32 = 0x1000_0000;
const STATION_ALL: u32 = 0x37f;
const UOI_NAME: i32 = 2;

#[link(name = "user32")]
extern "system" {
    fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, security: *const c_void) -> *mut c_void;
    fn GetProcessWindowStation() -> *mut c_void;
    fn SetProcessWindowStation(station: *mut c_void) -> i32;
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const c_void,
        flags: u32,
        access: u32,
        security: *const c_void,
    ) -> *mut c_void;
    fn GetUserObjectInformationW(object: *mut c_void, which: i32, to: *mut c_void, size: u32, needed: *mut u32) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

fn name_of(object: *mut c_void) -> String {
    let mut name = [0u16; 256];
    let mut needed = 0;
    let size = std::mem::size_of_val(&name) as u32;
    assert_ne!(unsafe { GetUserObjectInformationW(object, UOI_NAME, name.as_mut_ptr().cast(), size, &mut needed) }, 0);
    String::from_utf16_lossy(&name[..name.iter().position(|c| *c == 0).unwrap()])
}

fn desktop(station: Option<*mut c_void>, name: &str) -> String {
    unsafe {
        let mine = GetProcessWindowStation();
        let on = station.unwrap_or(mine);
        assert_ne!(SetProcessWindowStation(on), 0, "{}", std::io::Error::last_os_error());
        let made = CreateDesktopW(wide(name).as_ptr(), null(), null(), 0, GENERIC_ALL, null());
        let error = std::io::Error::last_os_error();
        assert_ne!(SetProcessWindowStation(mine), 0);
        assert!(!made.is_null(), "a desktop: {error}");
        format!("{}\\{name}", name_of(on))
    }
}

fn ended_on(exe: &Path, args: &str, desktop: &str, wait: Duration) -> Option<u32> {
    let mut line = wide(&format!("\"{}\" {args}", exe.display()));
    let mut on = wide(desktop);
    unsafe {
        let mut start: STARTUPINFOW = std::mem::zeroed();
        start.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        start.lpDesktop = on.as_mut_ptr();
        let mut made: PROCESS_INFORMATION = std::mem::zeroed();
        let started = CreateProcessW(
            null(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            DETACHED_PROCESS,
            null_mut(),
            null(),
            &start,
            &mut made,
        );
        assert_ne!(started, 0, "{}: {}", exe.display(), std::io::Error::last_os_error());
        let ended = WaitForSingleObject(made.hProcess, wait.as_millis() as u32) == WAIT_OBJECT_0;
        let mut code = 0;
        if ended {
            GetExitCodeProcess(made.hProcess, &mut code);
        } else {
            TerminateProcess(made.hProcess, 1);
            WaitForSingleObject(made.hProcess, 10_000);
        }
        CloseHandle(made.hThread);
        CloseHandle(made.hProcess);
        ended.then_some(code)
    }
}

#[test]
fn runs_without_a_console_on_both_stations() {
    let Some(exe) = std::env::var_os(ALONE) else { return };
    let exe = Path::new(&exe);
    let station = unsafe { CreateWindowStationW(null(), 0, STATION_ALL, null()) };
    assert!(!station.is_null(), "a window station: {}", std::io::Error::last_os_error());
    let unseen = desktop(Some(station), "haetty-test-unseen");
    let hidden = desktop(None, &format!("haetty-test-hidden-{}", std::process::id()));
    let wait = Duration::from_secs(30);
    println!("SAID unseen version {:?}", ended_on(exe, "--version", &unseen, wait));
    println!("SAID unseen error {:?}", ended_on(exe, "--no-such-option", &unseen, wait));
    println!("SAID seen version {:?}", ended_on(exe, "--version", &hidden, Duration::from_secs(5)));
}

#[test]
fn a_command_that_no_one_can_see_ends_without_a_message_box_and_one_that_can_be_seen_shows_it() {
    let dir = haetty_testkit::run_dir("no-viewer");
    let exe = common::windowed_at(&dir.join("app").join("haetty.exe"));
    let mut alone = Command::new(std::env::current_exe().unwrap());
    alone
        .args(["--exact", "runs_without_a_console_on_both_stations", "--nocapture", "--test-threads", "1"])
        .env(ALONE, &exe)
        .env("HAETTY_INSTANCE", "dev")
        .env("HAETTY_STATE_DIR", dir.join("state"))
        .env("HAETTY_CONFIG_DIR", dir.join("config"))
        .creation_flags(DETACHED_PROCESS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let out = haetty_testkit::output_within(alone.spawn().unwrap(), Duration::from_secs(120), "both stations");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{said}");
    let lines: Vec<&str> = said.lines().filter_map(|l| l.split_once("SAID ").map(|(_, s)| s)).collect();
    assert_eq!(
        lines,
        ["unseen version Some(0)", "unseen error Some(2)", "seen version None"],
        "None: a message box held the command until the test ended it: {said}"
    );
    haetty_testkit::remove_dir_all(&dir);
}

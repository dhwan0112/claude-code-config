//! Windows: `haetty.exe` in a shell tab's proxy folder is a link or copy of this console program. It runs the GUI-
//! subsystem `haetty.exe` the folder belongs to (named in `haetty.path` beside it) with the same arguments, and gives
//! the tab what a console program would: its output on the tab's console, its exit code, and an end on Ctrl+C. A
//! GUI-subsystem program cannot write to a console it was handed without being attached to it, so output meant for
//! the console goes through pipes this program copies; pipes and files are passed on as they are. A terminal as input
//! cannot be passed on either: the program gets no input and is told so (`haetty_cc::proxy::CONSOLE_INPUT_ENV`), so
//! the one command that asks the person (`haetty mcp install`) can read the answer from this console.

use std::io::{IsTerminal as _, Read, Write};
use std::process::{Command, Stdio};

pub fn main(args: Vec<String>) -> ! {
    let own = std::env::current_exe().unwrap_or_default();
    let named = own.with_file_name(haetty_cc::proxy::WINDOWS_TARGET_FILE);
    let target = match std::fs::read_to_string(&named) {
        Ok(t) if !t.trim().is_empty() => std::path::PathBuf::from(t.trim()),
        _ => {
            eprintln!("haetty: {} names no haetty.exe", named.display());
            std::process::exit(127);
        }
    };
    let in_tty = std::io::stdin().is_terminal();
    let out_tty = std::io::stdout().is_terminal();
    let err_tty = std::io::stderr().is_terminal();
    let mut cmd = Command::new(&target);
    if in_tty {
        cmd.env(haetty_cc::proxy::CONSOLE_INPUT_ENV, "1");
    } else {
        cmd.env_remove(haetty_cc::proxy::CONSOLE_INPUT_ENV);
    }
    cmd.args(&args)
        .stdin(if in_tty { Stdio::null() } else { Stdio::inherit() })
        .stdout(if out_tty { Stdio::piped() } else { Stdio::inherit() })
        .stderr(if err_tty { Stdio::piped() } else { Stdio::inherit() });
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("haetty: {}: {e}", target.display());
            std::process::exit(126);
        }
    };
    job::contain(&child);
    let copy_out = child.stdout.take().map(|mut r| std::thread::spawn(move || copy(&mut r, &mut std::io::stdout())));
    let copy_err = child.stderr.take().map(|mut r| std::thread::spawn(move || copy(&mut r, &mut std::io::stderr())));
    let status = child.wait();
    for t in [copy_out, copy_err].into_iter().flatten() {
        let _ = t.join();
    }
    match status {
        Ok(s) => std::process::exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("haetty: {}: {e}", target.display());
            std::process::exit(126);
        }
    }
}

fn copy(from: &mut impl Read, to: &mut impl Write) {
    let mut buf = [0u8; 8192];
    while let Ok(n) = from.read(&mut buf) {
        if n == 0 || to.write_all(&buf[..n]).and_then(|_| to.flush()).is_err() {
            break;
        }
    }
}

mod job {
    use std::os::windows::io::AsRawHandle as _;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    pub fn contain(child: &std::process::Child) {
        // SAFETY: plain Win32 calls; the job handle stays open for the life of this process on purpose.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size,
            ) != 0
            {
                AssignProcessToJobObject(job, child.as_raw_handle());
            }
        }
    }
}

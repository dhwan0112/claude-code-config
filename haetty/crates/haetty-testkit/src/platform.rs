//! What a test that runs on Linux and Windows writes once: the script of this platform, the shell that runs it, and
//! where its daemon listens.

use std::path::{Path, PathBuf};

/// The script for this platform: a sh script, or a Windows PowerShell one.
pub fn os<'a>(unix: &'a str, windows: &'a str) -> &'a str {
    if cfg!(windows) {
        windows
    } else {
        unix
    }
}

/// The program and arguments that run `script` (see [`os`]): `sh -c`, or Windows PowerShell 5.1 with `-Command`.
pub fn shell(script: &str) -> (String, Vec<String>) {
    #[cfg(unix)]
    {
        ("sh".into(), vec!["-c".into(), script.into()])
    }
    #[cfg(windows)]
    {
        let ps = crate::fake::powershell().to_string_lossy().into_owned();
        (ps, vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), script.into()])
    }
}

/// Runs `start`, which starts a program, while no other `start` of this test process runs. On Windows a program
/// started with inherited handles (every `std::process::Command`) gets each handle of this process that is
/// inheritable in that moment, and `haetty_pty::Console::start` holds its program's three pipe ends inheritable while
/// it starts that program: a program started then keeps those pipes open after their program has ended, as long as
/// it lives itself. Tests start both kinds of program through here, so one never starts inside the other's moment.
pub fn starting<T>(start: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    start()
}

/// Where the daemon of the test whose run directory is `dir` listens: the socket `<dir>/rt/daemon.sock` on Unix
/// (nothing is created here), on Windows a pipe named after `dir`'s last component and this process, so no two tests
/// and no two test runs share one.
pub fn endpoint_path(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        format!(r"\\.\pipe\haetty-test-{name}-{}", std::process::id()).into()
    } else {
        dir.join("rt").join("daemon.sock")
    }
}

/// The running processes that process `pid` started, as process ids and names; without the PowerShell that reads
/// them (one `Win32_Process` query, about a second). A process created before `pid` was is none of them: its parent
/// was an earlier process with the same id.
#[cfg(windows)]
pub fn started_by(pid: u32) -> Vec<(u32, String)> {
    let script = format!(
        "$p = Get-CimInstance Win32_Process -Filter 'ProcessId={pid}'; if ($p) {{ Get-CimInstance Win32_Process \
         -Filter 'ParentProcessId={pid}' | Where-Object {{ $_.CreationDate -ge $p.CreationDate -and $_.ProcessId -ne \
         $PID }} | ForEach-Object {{ \"$($_.ProcessId) $($_.Name)\" }} }}"
    );
    powershell(&script)
        .lines()
        .filter_map(|l| {
            let (id, name) = l.trim().split_once(' ')?;
            Some((id.parse().ok()?, name.to_string()))
        })
        .collect()
}

/// How many threads process `pid` has now (0 when it does not run); one PowerShell call.
#[cfg(windows)]
pub fn threads_of(pid: u32) -> usize {
    powershell(&format!("(Get-Process -Id {pid}).Threads.Count")).trim().parse().unwrap_or(0)
}

#[cfg(windows)]
fn powershell(script: &str) -> String {
    let child = starting(|| {
        std::process::Command::new(crate::fake::powershell())
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
    });
    let out = child.and_then(|c| c.wait_with_output()).expect("powershell.exe");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

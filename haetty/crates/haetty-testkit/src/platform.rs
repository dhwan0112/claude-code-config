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
    let out = std::process::Command::new(crate::fake::powershell())
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .expect("powershell.exe");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

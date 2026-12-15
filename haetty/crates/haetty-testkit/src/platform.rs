use std::path::{Path, PathBuf};

pub fn os<'a>(unix: &'a str, windows: &'a str) -> &'a str {
    if cfg!(windows) {
        windows
    } else {
        unix
    }
}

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

pub fn starting<T>(start: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(|p| p.into_inner());
    start()
}

pub fn endpoint_path(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        format!(r"\\.\pipe\haetty-test-{name}-{}", std::process::id()).into()
    } else {
        dir.join("rt").join("daemon.sock")
    }
}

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

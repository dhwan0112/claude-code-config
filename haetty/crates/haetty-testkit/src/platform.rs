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

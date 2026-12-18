use std::io;

pub const SCHEMES: [&str; 3] = ["http", "https", "file"];

pub fn scheme(uri: &str) -> Option<String> {
    let (s, _) = uri.split_once(':')?;
    let mut cs = s.chars();
    let first = cs.next()?;
    (first.is_ascii_alphabetic() && cs.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        .then(|| s.to_ascii_lowercase())
}

pub fn check(uri: &str) -> Result<(), String> {
    match scheme(uri) {
        Some(s) if SCHEMES.contains(&s.as_str()) => {
            if uri.chars().any(|c| c.is_control()) {
                Err("not opened (control characters in it)".into())
            } else {
                Ok(())
            }
        }
        Some(_) | None => Err("not opened (only http, https, file)".into()),
    }
}

pub fn open(uri: &str) -> io::Result<()> {
    check(uri).map_err(io::Error::other)?;
    if let Some(p) = std::env::var_os("HAETTY_LINK_OPENER").filter(|p| !p.is_empty()) {
        return spawn(std::process::Command::new(p).arg(uri));
    }
    open_default(uri)
}

fn spawn(cmd: &mut std::process::Command) -> io::Result<()> {
    use std::process::Stdio;
    let mut child =
        haetty_core::SpawnSerial::spawn_serial(cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(not(windows))]
fn open_default(uri: &str) -> io::Result<()> {
    spawn(std::process::Command::new("xdg-open").arg(uri))
}

#[cfg(windows)]
fn open_default(uri: &str) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            op: *const u16,
            file: *const u16,
            params: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let w = |s: &str| std::ffi::OsStr::new(s).encode_wide().chain([0]).collect::<Vec<u16>>();
    let (op, file) = (w("open"), w(uri));
    let r = unsafe {
        ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1)
    };
    if r > 32 {
        Ok(())
    } else {
        Err(io::Error::other(format!("ShellExecuteW: {r}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_https_and_file_open() {
        for ok in ["http://example.com", "HTTPS://example.com/a?b#c", "file:///tmp/x.txt", "File://host/share"] {
            assert_eq!(check(ok), Ok(()), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            "ssh://host",
            "mailto:a@b",
            "/etc/passwd",
            "example.com",
            "1http://x",
            "http://a\u{7}b",
            "",
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert_eq!(scheme("vscode-insiders+x://a").as_deref(), Some("vscode-insiders+x"));
    }

    #[test]
    fn refused_targets_are_not_run() {
        assert!(open("ssh://host").is_err());
        assert!(open("javascript:alert(1)").is_err());
    }
}

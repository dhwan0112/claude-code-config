//! Where the daemon listens and where state and configuration live
//! (DESIGN.md §3.5, §3.8).

use std::io;
use std::path::PathBuf;

use crate::product;

/// A daemon endpoint: a Unix socket path, or a Windows pipe name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint(pub PathBuf);

impl Endpoint {
    /// The default endpoint for this user.
    pub fn default_for_user() -> io::Result<Endpoint> {
        if let Some(p) = product::env_os("SOCKET") {
            return Ok(Endpoint(p.into()));
        }
        #[cfg(unix)]
        {
            Ok(Endpoint(runtime_dir()?.join("daemon.sock")))
        }
        #[cfg(windows)]
        {
            let sid = crate::transport::current_user_sid()?;
            Ok(Endpoint(format!(r"\\.\pipe\{}-{}", product::dir(), sid).into()))
        }
    }
}

/// Linux: `$XDG_RUNTIME_DIR/<app>`, else `/tmp/<app>-<uid>`; created 0700 and
/// checked (real directory, owned by us, no group/other permissions).
#[cfg(unix)]
pub fn runtime_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty());
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    let dir = match base {
        Some(b) => PathBuf::from(b).join(product::dir()),
        None => std::env::temp_dir().join(format!("{}-{uid}", product::dir())),
    };
    ensure_private_dir(&dir)?;
    Ok(dir)
}

/// Creates `dir` (mode 0700) or checks an existing one: it must be a real
/// directory owned by the current user without group or other permissions.
#[cfg(unix)]
pub fn ensure_private_dir(dir: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    match std::fs::DirBuilder::new().mode(0o700).recursive(false).create(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if let Some(parent) = dir.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        Err(e) => return Err(e),
    }
    let md = std::fs::symlink_metadata(dir)?;
    // SAFETY: getuid has no preconditions.
    let uid = unsafe { libc::getuid() };
    if !md.is_dir() || md.uid() != uid || md.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: not a private directory of this user (owner, mode or symlink)", dir.display()),
        ));
    }
    Ok(())
}

/// A directory only this user can read, for per-session files (the
/// settings file of a Claude Code tab): Linux the runtime directory,
/// Windows `<state dir>\run` (under the user's profile).
pub fn private_dir() -> io::Result<PathBuf> {
    #[cfg(unix)]
    {
        runtime_dir()
    }
    #[cfg(windows)]
    {
        let d = state_dir().join("run");
        std::fs::create_dir_all(&d)?;
        Ok(d)
    }
}

/// The state directory base (without the product directory).
fn state_base() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))
            .unwrap_or_else(std::env::temp_dir)
    }
}

/// The config directory base (without the product directory).
fn config_base() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(std::env::temp_dir)
    }
}

/// The former name's state directory (`~/.local/state/ccterm`), for the
/// migration; `None` when the state directory is overridden.
pub fn legacy_state_dir() -> Option<PathBuf> {
    product::env_os("STATE_DIR").is_none().then(|| state_base().join(product::legacy_dir()))
}

/// The former name's config directory; `None` when overridden.
pub fn legacy_config_dir() -> Option<PathBuf> {
    product::env_os("CONFIG_DIR").is_none().then(|| config_base().join(product::legacy_dir()))
}

/// Where a daemon of the former name would listen (never created here);
/// `None` when the socket is overridden.
pub fn legacy_endpoint() -> Option<Endpoint> {
    if product::env_os("SOCKET").is_some() {
        return None;
    }
    #[cfg(unix)]
    {
        let base = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty());
        // SAFETY: getuid has no preconditions.
        let uid = unsafe { libc::getuid() };
        let dir = match base {
            Some(b) => PathBuf::from(b).join(product::legacy_dir()),
            None => std::env::temp_dir().join(format!("{}-{uid}", product::legacy_dir())),
        };
        Some(Endpoint(dir.join("daemon.sock")))
    }
    #[cfg(windows)]
    {
        let sid = crate::transport::current_user_sid().ok()?;
        Some(Endpoint(format!(r"\\.\pipe\{}-{}", product::legacy_dir(), sid).into()))
    }
}

/// State directory: Linux `$XDG_STATE_HOME/<app>` (`~/.local/state/<app>`),
/// Windows `%LOCALAPPDATA%\<app>`. `HAETTY_STATE_DIR` overrides (tests).
pub fn state_dir() -> PathBuf {
    if let Some(p) = product::env_os("STATE_DIR") {
        return p.into();
    }
    state_base().join(product::dir())
}

/// Config directory: Linux `$XDG_CONFIG_HOME/<app>` (`~/.config/<app>`),
/// Windows `%APPDATA%\<app>`. `HAETTY_CONFIG_DIR` overrides (tests).
pub fn config_dir() -> PathBuf {
    if let Some(p) = product::env_os("CONFIG_DIR") {
        return p.into();
    }
    config_base().join(product::dir())
}

/// A Windows folder path as two spellings of one folder are compared: ASCII lower case, `\` for every `/`, no
/// separator at its end. Every byte keeps its place, so a position in the key is the same position in `path`.
pub fn windows_folder_key(path: &str) -> String {
    path.trim_end_matches(['/', '\\']).replace('/', "\\").to_ascii_lowercase()
}

/// Whether `a` and `b` spell the same folder on this platform: the same text; on Windows also in another case, with
/// `/` for `\` or with a separator at its end. Nothing is asked of the file system (a short 8.3 name, a link and a
/// `\\?\` prefix are other spellings).
pub fn same_folder_spelling(a: impl AsRef<std::ffi::OsStr>, b: impl AsRef<std::ffi::OsStr>) -> bool {
    same_spelling(a.as_ref(), b.as_ref(), cfg!(windows))
}

fn same_spelling(a: &std::ffi::OsStr, b: &std::ffi::OsStr, windows: bool) -> bool {
    if !windows {
        return a == b;
    }
    windows_folder_key(&a.to_string_lossy()) == windows_folder_key(&b.to_string_lossy())
}

/// The part of `path` below the folder `root`, without the separator between them; `None` when `path` is not below
/// `root`, which is matched as [`same_folder_spelling`] matches on this platform.
pub fn below_folder<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    below(path, root, cfg!(windows))
}

fn below<'a>(path: &'a str, root: &str, windows: bool) -> Option<&'a str> {
    if root.is_empty() {
        return None;
    }
    let rest = if windows {
        let key = windows_folder_key(root);
        let whole = path.replace('/', "\\").to_ascii_lowercase();
        (!key.is_empty() && whole.starts_with(&key)).then(|| &path[key.len()..])?
    } else {
        path.strip_prefix(root)?
    };
    rest.starts_with(['/', '\\']).then(|| &rest[1..])
}

/// The folder of an OSC 7 report from a session of this machine (`file://host/path`, its bytes escaped as `%XX` the
/// way shells send it), or `p` as it is when it is a plain path. On Windows a drive keeps no `/` before its letter:
/// `file://host/C:/x` is `C:/x` (elsewhere `/C:/x` is a folder of its own), and MSYS's spelling of a drive (Git Bash's
/// `$PWD`) is that drive: `/c/x` is `C:/x`, `/c` is `C:/`; MSYS's own folders (`/home`, `/tmp`), Cygwin's
/// `/cygdrive/c` and WSL's `/mnt/c` stay as written. An escape that does not decode to UTF-8 leaves the path as
/// written. A report from another machine's session: [`osc7_remote_folder`].
pub fn osc7_folder(p: &str) -> String {
    osc7_folder_on(p, cfg!(windows), true)
}

/// The folder of an OSC 7 report from a session of another machine (a remote tab), whose platform is not known here:
/// as [`osc7_folder`] without MSYS's spelling of a drive, so that a Linux folder `/w/proj` stays `/w/proj`; a Windows
/// host's `file://host/C:/x` is still `C:/x` on Windows.
pub fn osc7_remote_folder(p: &str) -> String {
    osc7_folder_on(p, cfg!(windows), false)
}

fn osc7_folder_on(p: &str, windows: bool, here: bool) -> String {
    let Some(rest) = p.strip_prefix("file://") else { return p.to_string() };
    let path = rest.find('/').map_or(rest, |i| &rest[i..]);
    let path = unescaped(path).unwrap_or_else(|| path.to_string());
    let b = path.as_bytes();
    let drive = windows
        && b.len() >= 3
        && b[0] == b'/'
        && b[1].is_ascii_alphabetic()
        && b[2] == b':'
        && b.get(3).is_none_or(|c| *c == b'/');
    let msys_drive = windows
        && here
        && b.len() >= 2
        && b[0] == b'/'
        && b[1].is_ascii_alphabetic()
        && b.get(2).is_none_or(|c| *c == b'/');
    if drive {
        path[1..].to_string()
    } else if msys_drive {
        format!("{}:/{}", b[1].to_ascii_uppercase() as char, path.get(3..).unwrap_or(""))
    } else {
        path
    }
}

fn unescaped(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod folder_tests {
    #[test]
    fn an_osc7_folder_on_windows_and_with_escaped_bytes() {
        for (report, windows, elsewhere) in [
            ("file://host/C:/Users/u/proj", "C:/Users/u/proj", "/C:/Users/u/proj"),
            ("file://host/c:/", "c:/", "/c:/"),
            ("file:///D:/w%20x", "D:/w x", "/D:/w x"),
            ("file://host/C:", "C:", "/C:"),
            ("file://host/home/u/my%20dir/%ED%95%9C", "/home/u/my dir/한", "/home/u/my dir/한"),
            ("file://host/home/u/proj", "/home/u/proj", "/home/u/proj"),
            ("file://host/Cx:/a", "/Cx:/a", "/Cx:/a"),
            ("file://host/C:x", "/C:x", "/C:x"),
            ("file://host/a%2", "/a%2", "/a%2"),
            ("file://host/a%zz/%FF", "/a%zz/%FF", "/a%zz/%FF"),
            ("file://host", "host", "host"),
            ("/plain/path", "/plain/path", "/plain/path"),
            (r"C:\plain", r"C:\plain", r"C:\plain"),
            ("file://host/c/Users/u/my%20dir/%ED%95%9C", "C:/Users/u/my dir/한", "/c/Users/u/my dir/한"),
            ("file://host/c/Users/u/proj", "C:/Users/u/proj", "/c/Users/u/proj"),
            ("file:///d/w", "D:/w", "/d/w"),
            ("file://host/c", "C:/", "/c"),
            ("file://host/c/", "C:/", "/c/"),
            ("file://host/cd/a", "/cd/a", "/cd/a"),
            ("file://host/home/u", "/home/u", "/home/u"),
            ("file://host/1/a", "/1/a", "/1/a"),
        ] {
            assert_eq!(osc7_folder_on(report, true, true), windows, "{report} on Windows");
            assert_eq!(osc7_folder_on(report, false, true), elsewhere, "{report} elsewhere");
            assert_eq!(osc7_folder_on(report, false, false), elsewhere, "{report} from another machine, elsewhere");
        }
        assert_eq!(osc7_folder("file://h/C:/x"), if cfg!(windows) { "C:/x" } else { "/C:/x" });
    }

    #[test]
    fn an_osc7_folder_of_another_machine_keeps_a_one_letter_folder() {
        for (report, windows, elsewhere) in [
            ("file://kramers/w/proj", "/w/proj", "/w/proj"),
            ("file://host/c/Users/u/my%20dir/%ED%95%9C", "/c/Users/u/my dir/한", "/c/Users/u/my dir/한"),
            ("file:///d/w", "/d/w", "/d/w"),
            ("file://host/c", "/c", "/c"),
            ("file://host/c/", "/c/", "/c/"),
            ("file://host/C:/Users/u/proj", "C:/Users/u/proj", "/C:/Users/u/proj"),
            ("file://host/c:/", "c:/", "/c:/"),
            ("file:///D:/w%20x", "D:/w x", "/D:/w x"),
            ("file://host/home/u/proj", "/home/u/proj", "/home/u/proj"),
            ("/plain/path", "/plain/path", "/plain/path"),
        ] {
            assert_eq!(osc7_folder_on(report, true, false), windows, "{report} from another machine, on Windows");
            assert_eq!(osc7_folder_on(report, false, false), elsewhere, "{report} from another machine, elsewhere");
        }
        assert_eq!(osc7_remote_folder("file://kramers/w/proj"), "/w/proj");
        assert_eq!(osc7_remote_folder("file://h/C:/x"), if cfg!(windows) { "C:/x" } else { "/C:/x" });
    }

    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn two_spellings_of_a_folder_are_one_on_windows_and_two_elsewhere() {
        let same = |a: &str, b: &str, windows: bool| same_spelling(OsStr::new(a), OsStr::new(b), windows);
        for (a, b) in [
            (r"C:\w\proj", r"c:\W\Proj"),
            (r"C:\w\proj", "C:/w/proj"),
            (r"C:\w\proj", r"C:\w\proj\"),
            (r"C:\w\새 폴더", "c:/w/새 폴더/"),
            (r"\\Server\Share\p", "//server/share/p/"),
            (r"\\?\C:\w\proj", r"\\?\c:\w\proj\"),
            ("rel/dir", r"REL\dir"),
        ] {
            assert!(same(a, b, true), "{a} {b}");
            assert!(!same(a, b, false), "{a} {b}: elsewhere only the same text is the same folder");
            assert!(same(a, a, true) && same(a, a, false));
        }
        for (a, b) in [(r"C:\w\proj", r"C:\w\proj2"), (r"C:\w\proj", r"D:\w\proj"), (r"C:\w\proj", r"\\?\C:\w\proj")] {
            assert!(!same(a, b, true) && !same(a, b, false), "{a} {b}");
        }
        assert!(!same("/w/proj", "/w/proj/", false) && !same("/w/proj", "/w/Proj", false));
        assert_eq!(same_folder_spelling("/w/Proj/", "/w/proj"), cfg!(windows));
    }

    #[test]
    fn the_part_below_a_folder_in_any_windows_spelling() {
        for (path, root, rest) in [
            (r"C:\w\proj\src\app.rs", r"C:\w\proj", Some(r"src\app.rs")),
            (r"c:\W\Proj\src\app.rs", r"C:\w\proj", Some(r"src\app.rs")),
            ("C:/w/proj/src/app.rs", r"C:\w\proj", Some("src/app.rs")),
            (r"C:\w\proj\src\app.rs", "c:/w/proj/", Some(r"src\app.rs")),
            (r"C:\w\새 폴더\src\앱.rs", "c:/w/새 폴더", Some(r"src\앱.rs")),
            (r"\\server\share\p\a.rs", r"\\SERVER\share\p\", Some("a.rs")),
            (r"C:\w\project\src\app.rs", r"C:\w\proj", None),
            (r"C:\w\proj", r"C:\w\proj", None),
            (r"D:\w\proj\a.rs", r"C:\w\proj", None),
            (r"src\x.rs", "", None),
            (r"C:\a.rs", r"C:\", Some("a.rs")),
            ("/w/proj/a.rs", "/", None),
        ] {
            assert_eq!(below(path, root, true), rest, "{path} below {root}");
        }
        for (path, root, rest) in [
            ("/w/proj/src/app.rs", "/w/proj", Some("src/app.rs")),
            ("/w/Proj/src/app.rs", "/w/proj", None),
            ("/w/proj/src/app.rs", "/w/proj/", None),
            ("/w/project/src/app.rs", "/w/proj", None),
            ("/other/x.rs", "/w/proj", None),
            ("src/x.rs", "", None),
            (r"C:\w\proj\a.rs", r"C:\w\proj", Some("a.rs")),
            (r"c:\w\proj\a.rs", r"C:\w\proj", None),
        ] {
            assert_eq!(below(path, root, false), rest, "{path} below {root}");
        }
        assert_eq!(below_folder("/w/proj/a.rs", "/w/proj"), Some("a.rs"));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_dir_is_created_0700_and_checked() {
        let base = haetty_testkit::run_dir("paths");
        let d = base.join("rt");
        ensure_private_dir(&d).unwrap();
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        ensure_private_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(ensure_private_dir(&d).is_err(), "group/other bits must be refused");
        let link = base.join("link");
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&d, &link).unwrap();
        assert!(ensure_private_dir(&link).is_err(), "a symlink must be refused");
        haetty_testkit::remove_dir_all(&base);
    }
}

use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

#[cfg(windows)]
pub mod fake;
pub mod picture;
pub mod platform;

struct Guard {
    root: PathBuf,
    protected: Vec<PathBuf>,
}

static GUARD: OnceLock<Guard> = OnceLock::new();

fn norm(p: &Path) -> PathBuf {
    let abs = if p.is_absolute() { p.to_path_buf() } else { std::env::current_dir().unwrap_or_default().join(p) };
    let mut out = PathBuf::new();
    for c in abs.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    if cfg!(windows) {
        PathBuf::from(out.to_string_lossy().replace('/', "\\").to_lowercase())
    } else {
        out
    }
}

fn inside(p: &Path, dir: &Path) -> bool {
    let (p, dir) = (norm(p), norm(dir));
    p == dir || p.starts_with(&dir)
}

pub fn protected_dirs() -> Vec<PathBuf> {
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut v = vec![];
    for home in
        [var("HOME"), var("USERPROFILE"), var("HAETTY_REAL_HOME"), var("HAETTY_REAL_HOMEVAR")].into_iter().flatten()
    {
        for sub in ["", ".config", ".local", ".claude"] {
            v.push(if sub.is_empty() { home.clone() } else { home.join(sub) });
        }
    }
    for k in [
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_STATE_HOME",
        "APPDATA",
        "LOCALAPPDATA",
        "HAETTY_REAL_XDG_CONFIG_HOME",
        "HAETTY_REAL_XDG_DATA_HOME",
        "HAETTY_REAL_XDG_STATE_HOME",
        "HAETTY_REAL_APPDATA",
        "HAETTY_REAL_LOCALAPPDATA",
    ] {
        v.extend(var(k));
    }
    v
}

pub fn refusal(path: &Path, root: &Path, protected: &[PathBuf]) -> Option<String> {
    if path.as_os_str().is_empty() {
        return Some("empty path".into());
    }
    if let Some(p) = protected.iter().find(|d| inside(path, d) || inside(root, d)) {
        return Some(format!("{} is (inside) the real {}", path.display(), p.display()));
    }
    if !inside(path, root) {
        return Some(format!("{} is outside this test run's directory {}", path.display(), root.display()));
    }
    None
}

pub fn base_refusal(base: &Path) -> Option<String> {
    if base.as_os_str().is_empty() {
        return Some("HAETTY_TEST_TMP is set but empty".into());
    }
    if !base.is_absolute() {
        return Some(format!("HAETTY_TEST_TMP={} is not an absolute path", base.display()));
    }
    None
}

fn forget_git_settings_from_outside() {
    for name in ["GIT_CONFIG_PARAMETERS", "GIT_CONFIG_COUNT"] {
        std::env::remove_var(name);
    }
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(|n| n.starts_with("GIT_CONFIG_KEY_") || n.starts_with("GIT_CONFIG_VALUE_")) {
            std::env::remove_var(name);
        }
    }
}

fn guard() -> &'static Guard {
    GUARD.get_or_init(|| {
        forget_git_settings_from_outside();
        let protected = protected_dirs();
        let base = match std::env::var_os("HAETTY_TEST_TMP") {
            Some(v) => {
                let v = PathBuf::from(v);
                if let Some(why) = base_refusal(&v) {
                    panic!("test isolation: {why} — refusing to run");
                }
                v
            }
            None if cfg!(windows) => {
                PathBuf::from(std::env::var_os("PUBLIC").expect("test isolation: %PUBLIC% unset")).join("haetty-test")
            }
            None => std::env::temp_dir(),
        };
        #[cfg(target_os = "macos")]
        let base = std::fs::create_dir_all(&base).and_then(|()| std::fs::canonicalize(&base)).unwrap_or(base);
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| {
            if cfg!(target_os = "macos") {
                d.as_secs().into()
            } else {
                d.as_nanos()
            }
        });
        let root = base.join(format!("haetty-test-{}-{stamp}", std::process::id()));
        if let Some(p) = protected.iter().find(|d| inside(&root, d)) {
            panic!(
                "test isolation: the test directory {} is inside the real {} — set HAETTY_TEST_TMP elsewhere",
                root.display(),
                p.display()
            );
        }
        std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("test isolation: {}: {e}", root.display()));
        Guard { root, protected }
    })
}

pub fn root() -> &'static Path {
    &guard().root
}

pub fn run_dir(name: &str) -> PathBuf {
    let d = check(&guard().root.join(name)).to_path_buf();
    if d.exists() {
        std::fs::remove_dir_all(&d).expect("test isolation: clearing the test directory");
    }
    std::fs::create_dir_all(&d).expect("test isolation: creating the test directory");
    d
}

pub fn check(path: &Path) -> &Path {
    let g = guard();
    if let Some(why) = refusal(path, &g.root, &g.protected) {
        panic!("test isolation: refusing to write {}: {why}", path.display());
    }
    path
}

pub fn remove_dir_all(path: &Path) {
    let _ = std::fs::remove_dir_all(check(path));
}

pub fn isolated<'a>(c: &'a mut std::process::Command, dir: &Path) -> &'a mut std::process::Command {
    let home = check(&dir.join("home")).to_path_buf();
    std::fs::create_dir_all(&home).expect("test isolation: creating the isolated home");
    c.env("HOME", &home)
        .env("ZDOTDIR", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("CLAUDE_CONFIG_DIR", dir.join("claude-config"))
        .env_remove("ENV")
        .env_remove("BASH_ENV");
    if cfg!(windows) {
        c.env("USERPROFILE", &home);
    } else {
        c.env("SHELL", "/bin/sh");
    }
    c
}

#[cfg(unix)]
pub fn executable_script(path: impl AsRef<Path>, text: impl AsRef<[u8]>) {
    let path = path.as_ref();
    let side = check(&path.with_extension("src")).to_path_buf();
    std::fs::write(&side, text).expect("writing a test script's text");
    let made = std::process::Command::new(if Path::new("/usr/bin/install").exists() {
        "/usr/bin/install"
    } else {
        "/bin/install"
    })
    .arg("-m")
    .arg("755")
    .arg(&side)
    .arg(check(path))
    .status()
    .expect("running install for a test script");
    assert!(made.success(), "install of {} failed: {made}", path.display());
    let _ = std::fs::remove_file(&side);
}

pub fn wait_for<T>(what: &str, limit: std::time::Duration, mut poll: impl FnMut() -> Option<T>) -> T {
    let started = std::time::Instant::now();
    loop {
        if let Some(found) = poll() {
            eprintln!("waited {} ms for {what} (limit {} ms)", started.elapsed().as_millis(), limit.as_millis());
            return found;
        }
        assert!(started.elapsed() < limit, "timed out after {limit:?} waiting for {what}");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn wait_until(what: &str, limit: std::time::Duration, mut ready: impl FnMut() -> bool) {
    wait_for(what, limit, || ready().then_some(()));
}

pub fn output_within(child: std::process::Child, limit: std::time::Duration, what: &str) -> std::process::Output {
    let id = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(limit) {
        Ok(out) => out.expect("waiting for a test's program"),
        Err(_) => {
            #[cfg(unix)]
            let _ = std::process::Command::new("kill").args(["-9", &id.to_string()]).status();
            #[cfg(windows)]
            let _ = std::process::Command::new("taskkill").args(["/F", "/T", "/PID", &id.to_string()]).status();
            panic!("{what}: still running after {limit:?} (pid {id}, killed); did a real program start in place of the test's fake?");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_real_home_config_and_outside_paths() {
        let home = PathBuf::from(if cfg!(windows) { r"C:\Users\someone" } else { "/home/someone" });
        let protected: Vec<PathBuf> = ["", ".config", ".local", ".claude"]
            .iter()
            .map(|s| if s.is_empty() { home.clone() } else { home.join(s) })
            .collect();
        let root = PathBuf::from(if cfg!(windows) { r"C:\Users\Public\haetty-test\run-1" } else { "/tmp/run-1" });
        assert_eq!(refusal(&root.join("a/b.txt"), &root, &protected), None);
        assert!(refusal(&root.join("../escape"), &root, &protected).is_some(), "`..` out of the run");
        assert!(refusal(&home, &root, &protected).is_some());
        assert!(refusal(&home.join(".local/share/applications/x.desktop"), &root, &protected).is_some());
        assert!(refusal(&home.join(".claude/settings.json"), &root, &protected).is_some());
        assert!(refusal(Path::new(""), &root, &protected).is_some(), "empty variable");
        assert!(base_refusal(Path::new("")).is_some());
        assert!(base_refusal(Path::new("C:UserssomeoneAppDataLocalTempx")).is_some());
        assert!(base_refusal(Path::new("haetty-test")).is_some());
        assert!(base_refusal(&root).is_none());
        let bad_root = home.join("tmp/run");
        assert!(refusal(&bad_root.join("x"), &bad_root, &protected).is_some());
        let d = run_dir("self-test");
        std::fs::write(d.join("f"), "x").unwrap();
        assert!(protected_dirs().iter().all(|p| !inside(&d, p)));
        remove_dir_all(&d);
        assert!(!d.exists());
    }
}

use std::ffi::OsString;

pub const EXE: &str = "haetty";
pub const APP_ID: &str = "io.github.dhwan0112.haetty";
pub const DISPLAY_NAME: &str = "haetty";
pub const DIR: &str = "haetty";
pub const LEGACY_DIR: &str = "ccterm";
pub const ENV_PREFIX: &str = "HAETTY_";
pub const SESSION_ENV: &str = "HAETTY_SESSION_ID";
pub const INSTANCE_ENV: &str = "HAETTY_INSTANCE";

pub fn env_os(name: &str) -> Option<OsString> {
    std::env::var_os(format!("{ENV_PREFIX}{name}"))
}

pub fn env(name: &str) -> Option<String> {
    env_os(name).and_then(|v| v.into_string().ok())
}

pub fn instance() -> String {
    let raw = env("INSTANCE").unwrap_or_default();
    raw.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(16).collect()
}

fn with_instance(base: &str) -> String {
    match instance() {
        i if i.is_empty() => base.to_string(),
        i => format!("{base}-{i}"),
    }
}

pub fn dir() -> String {
    with_instance(DIR)
}

pub fn legacy_dir() -> String {
    with_instance(LEGACY_DIR)
}

pub fn app_id() -> String {
    match instance() {
        i if i.is_empty() => APP_ID.to_string(),
        i => format!("{APP_ID}.{i}"),
    }
}

pub fn display_name() -> String {
    match instance() {
        i if i.is_empty() => DISPLAY_NAME.to_string(),
        i => format!("{DISPLAY_NAME} ({i})"),
    }
}

pub fn title_prefix() -> String {
    match instance() {
        i if i.is_empty() => String::new(),
        i => format!("[{i}] "),
    }
}

pub fn exe_path() -> std::path::PathBuf {
    live_path(std::env::current_exe().unwrap_or_else(|_| EXE.into()))
}

pub fn live_path(p: std::path::PathBuf) -> std::path::PathBuf {
    match p.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(base) if std::path::Path::new(base).is_file() => base.into(),
        _ => p,
    }
}

pub fn exe_gone(p: &std::path::Path) -> bool {
    p.is_absolute() && !p.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_installer_gives_the_start_menu_shortcut_the_stable_windows_app_id() {
        let installer = include_str!("../../../tools/install-stable.ps1");
        let check = include_str!("../../../tools/test-install-stable.ps1");
        let id = format!("\"{APP_ID}\"");
        assert!(
            installer.contains(&format!("Set-HaettyShortcutAppId $lnk {id}")),
            "install-stable.ps1 sets the stable window's AppUserModelID ({APP_ID}) on haetty.lnk"
        );
        assert!(check.contains(&format!("$id -eq {id}")), "test-install-stable.ps1 checks the same id");
    }

    #[test]
    fn a_replaced_executable_is_named_by_the_file_there_now() {
        let dir = std::env::temp_dir().join(format!("haetty-live-path-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("haetty");
        let deleted = dir.join("haetty (deleted)");
        assert_eq!(live_path(deleted.clone()), deleted, "nothing there: the path as it is");
        assert!(exe_gone(&deleted));
        std::fs::write(&exe, b"x").unwrap();
        assert_eq!(live_path(deleted), exe);
        assert!(!exe_gone(&exe));
        assert!(!exe_gone(std::path::Path::new(EXE)), "the bare name is looked up on PATH");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

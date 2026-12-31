use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    Versioned { opt: PathBuf, link: PathBuf, current: String },
    Single { exe: PathBuf },
    Dev(String),
    NoWrite(String),
}

impl Form {
    pub fn refusal(&self) -> Option<String> {
        match self {
            Form::Versioned { .. } | Form::Single { .. } => None,
            Form::Dev(why) => Some(format!("{why}: not updated (build or install it yourself)")),
            Form::NoWrite(why) => Some(format!("{why}: install the new version by hand (README, \"Updates\")")),
        }
    }
}

pub fn exe_name() -> &'static str {
    if cfg!(windows) {
        "haetty.exe"
    } else {
        "haetty"
    }
}

pub fn headless_name() -> &'static str {
    if cfg!(windows) {
        "haetty-headless.exe"
    } else {
        "haetty-headless"
    }
}

pub fn version_name(version: &str, commit: &str) -> String {
    format!("{version}-{}", &commit[..commit.len().min(12)])
}

fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".haetty-write-probe-{}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn link_of(opt: &Path) -> Option<PathBuf> {
    if cfg!(windows) {
        Some(opt.join("current"))
    } else {
        Some(opt.parent()?.parent()?.join("bin").join("haetty"))
    }
}

pub fn active(link: &Path) -> Option<String> {
    let t = std::fs::read_link(link).ok()?;
    let t = if cfg!(windows) { t } else { t.parent()?.to_path_buf() };
    let name = t.file_name()?.to_string_lossy().into_owned();
    Some(name)
}

fn cargo_build(parts: &[String]) -> bool {
    let dirs = &parts[..parts.len().saturating_sub(1)];
    let build = |p: &String| {
        matches!(p.as_str(), "debug" | "release" | "dist") || p.contains("-unknown-") || p.contains("-pc-")
    };
    dirs.iter().enumerate().any(|(i, p)| (p == "target" || p.starts_with("target-")) && dirs[i + 1..].iter().any(build))
}

fn cargo_deps_copy(exe: &Path) -> bool {
    let in_deps = exe.parent().and_then(Path::file_name).is_some_and(|n| n == "deps");
    let stem = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let hashed = stem.rsplit_once('-').is_some_and(|(_, h)| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()));
    in_deps && hashed
}

pub fn detect(exe: &Path, instance: &str) -> Form {
    if !instance.is_empty() {
        return Form::Dev(format!("the {instance} instance"));
    }
    let exe = std::fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let parts: Vec<String> = exe.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if cargo_build(&parts) || cargo_deps_copy(&exe) {
        return Form::Dev("a cargo build".into());
    }
    let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let opt = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    let in_layout = dir.join("INSTALLED").is_file()
        && opt.file_name().is_some_and(|n| n == "haetty")
        && opt.parent().and_then(|p| p.file_name()).is_some_and(|n| n == "opt" || n == "Programs");
    if in_layout {
        let Some(link) = link_of(&opt) else { return Form::NoWrite("no link".into()) };
        let current = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let link_dir = link.parent().map(Path::to_path_buf).unwrap_or_default();
        if !writable(&opt) || !writable(&link_dir) {
            return Form::NoWrite(format!("{} or {} is not writable", opt.display(), link_dir.display()));
        }
        return Form::Versioned { opt, link, current };
    }
    if !writable(&dir) {
        return Form::NoWrite(format!("{} is not writable", dir.display()));
    }
    Form::Single { exe }
}

pub struct Installed<'a> {
    pub version: &'a str,
    pub reference: &'a str,
    pub commit: &'a str,
    pub source: &'a str,
}

fn set_read_only(p: &Path, ro: bool) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if p.is_dir() {
            if ro {
                0o555
            } else {
                0o755
            }
        } else if ro {
            0o555
        } else {
            0o755
        };
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        if p.is_dir() {
            return Ok(());
        }
        let mut perm = std::fs::metadata(p)?.permissions();
        perm.set_readonly(ro);
        std::fs::set_permissions(p, perm)
    }
}

const REMOVED: &str = ".removed";

pub fn remove_version(opt: &Path, name: &str) -> std::io::Result<()> {
    let dir = opt.join(name);
    if !dir.exists() {
        return Ok(());
    }
    if name.starts_with('.') {
        return remove_folder(&dir);
    }
    if in_use(&dir) {
        return Err(std::io::Error::new(std::io::ErrorKind::ResourceBusy, format!("{name} is running")));
    }
    let gone = opt.join(format!(".{name}{REMOVED}"));
    if gone.exists() {
        remove_folder(&gone)?;
    }
    rename_version(&dir, &gone)?;
    remove_folder(&gone)
}

fn remove_folder(dir: &Path) -> std::io::Result<()> {
    let _ = set_read_only(dir, false);
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        let _ = set_read_only(&p, false);
    }
    std::fs::remove_dir_all(dir)
}

fn finish_removals(opt: &Path) {
    let Ok(rd) = std::fs::read_dir(opt) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let left = e.file_name().to_str().is_some_and(|n| n.starts_with('.') && n.ends_with(REMOVED));
        if left && e.file_type().is_ok_and(|k| k.is_dir()) {
            if let Err(e) = remove_folder(&e.path()) {
                log::info!("update: {}: not removed yet: {e}", opt.display());
            }
        }
    }
}

#[cfg(windows)]
fn in_use(dir: &Path) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    [exe_name(), headless_name()].iter().map(|n| dir.join(n)).filter(|p| p.is_file()).any(|p| {
        let _ = set_read_only(&p, false);
        let opened = std::fs::OpenOptions::new().write(true).open(&p);
        let _ = set_read_only(&p, true);
        opened.is_err_and(|e| e.raw_os_error() == Some(SHARING_VIOLATION))
    })
}

#[cfg(target_os = "linux")]
fn in_use(dir: &Path) -> bool {
    let Ok(dir) = std::fs::canonicalize(dir) else { return false };
    std::fs::read_dir("/proc").is_ok_and(|procs| {
        procs
            .filter_map(|p| p.ok())
            .any(|p| std::fs::read_link(p.path().join("exe")).is_ok_and(|e| e.starts_with(&dir)))
    })
}

#[cfg(target_os = "macos")]
fn in_use(dir: &Path) -> bool {
    let Ok(dir) = std::fs::canonicalize(dir) else { return false };
    haetty_pty::macproc::pids().into_iter().any(|p| haetty_pty::macproc::exe(p).is_some_and(|e| e.starts_with(&dir)))
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn in_use(_: &Path) -> bool {
    false
}

pub fn installed_text(info: &Installed) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    format!(
        "version={}\nref={}\ncommit={}\ninstalled={}\nsource={}\n",
        info.version,
        info.reference,
        info.commit,
        crate::rfc3339_s(now),
        info.source
    )
}

pub fn put_version(opt: &Path, name: &str, files: &[(String, Vec<u8>)], info: &Installed) -> Result<PathBuf, String> {
    if !crate::manifest::plain_name(name.trim_start_matches('.')) || name.contains('/') {
        return Err(format!("bad version name {name:?}"));
    }
    let dest = opt.join(name);
    if dest.exists() {
        return Err(format!("{} exists already", dest.display()));
    }
    std::fs::create_dir_all(opt).map_err(|e| format!("{}: {e}", opt.display()))?;
    let stage = opt.join(format!(".{name}.partial"));
    if stage.exists() {
        remove_version(opt, &format!(".{name}.partial")).map_err(|e| format!("{}: {e}", stage.display()))?;
    }
    let res = (|| -> std::io::Result<()> {
        std::fs::create_dir(&stage)?;
        for (n, data) in files {
            if !crate::manifest::plain_name(n) {
                return Err(std::io::Error::other(format!("bad file name {n:?}")));
            }
            let p = stage.join(n);
            std::fs::write(&p, data)?;
        }
        std::fs::write(stage.join("INSTALLED"), installed_text(info))?;
        for e in std::fs::read_dir(&stage)? {
            set_read_only(&e?.path(), true)?;
        }
        set_read_only(&stage, true)?;
        rename_into_place(&stage, &dest)
    })();
    if let Err(e) = res {
        let _ = remove_version(opt, &format!(".{name}.partial"));
        return Err(format!("installing {name}: {e}"));
    }
    Ok(dest)
}

#[cfg(windows)]
fn rename_into_place(stage: &Path, dest: &Path) -> std::io::Result<()> {
    rename_patiently(stage, dest, |from, to| std::fs::rename(from, to))
}

#[cfg(windows)]
fn rename_patiently(
    stage: &Path,
    dest: &Path,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    const ACCESS_DENIED: i32 = 5;
    const SHARING_VIOLATION: i32 = 32;
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    loop {
        match rename(stage, dest) {
            Err(e)
                if matches!(e.raw_os_error(), Some(ACCESS_DENIED | SHARING_VIOLATION))
                    && std::time::Instant::now() < end =>
            {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            r => return r,
        }
    }
}

#[cfg(not(windows))]
fn rename_into_place(stage: &Path, dest: &Path) -> std::io::Result<()> {
    rename_version(stage, dest)
}

#[cfg(not(target_os = "macos"))]
fn rename_version(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

#[cfg(target_os = "macos")]
fn rename_version(from: &Path, to: &Path) -> std::io::Result<()> {
    set_read_only(from, false)?;
    let renamed = std::fs::rename(from, to);
    let locked = set_read_only(if renamed.is_ok() { to } else { from }, true);
    renamed.and(locked)
}

pub fn activate(opt: &Path, link: &Path, name: &str) -> Result<Option<String>, String> {
    let target_dir = opt.join(name);
    if !target_dir.join(exe_name()).is_file() {
        return Err(format!("version {name} is not installed"));
    }
    let prev = active(link);
    if let Ok(m) = std::fs::symlink_metadata(link) {
        let is_link = m.file_type().is_symlink() || cfg!(windows) && junction::is_junction(link);
        if !is_link {
            return Err(format!("{} exists and is not a link (another haetty?); move it away first", link.display()));
        }
    }
    if let Some(d) = link.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let tmp =
        link.with_file_name(format!("{}.new.{}", link.file_name().unwrap().to_string_lossy(), std::process::id()));
    #[cfg(unix)]
    {
        let _ = std::fs::remove_file(&tmp);
        std::os::unix::fs::symlink(target_dir.join(exe_name()), &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, link).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("{}: {e}", link.display())
        })?;
    }
    #[cfg(windows)]
    {
        drop_junction(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        junction::create(&target_dir, &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        switch_junction(&tmp, link, |from, to| std::fs::rename(from, to))?;
    }
    Ok(prev.filter(|p| p != name))
}

#[cfg(windows)]
fn switch_junction(
    tmp: &Path,
    link: &Path,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", link.display());
    let old =
        link.with_file_name(format!("{}.old.{}", link.file_name().unwrap().to_string_lossy(), std::process::id()));
    drop_junction(&old).map_err(failed)?;
    let had = std::fs::symlink_metadata(link).is_ok();
    let moved = if had { rename_patiently(link, &old, &rename) } else { Ok(()) };
    let res = moved.map_err(failed).and_then(|()| {
        rename_patiently(tmp, link, &rename).map_err(|e| match had.then(|| rename_patiently(&old, link, &rename)) {
            Some(Err(back)) => format!("{}; {} was not put back: {back}", failed(e), old.display()),
            _ => failed(e),
        })
    });
    let left = if res.is_ok() { &old } else { tmp };
    if let Err(e) = drop_junction(left) {
        log::warn!("update: {}: {e}", left.display());
    }
    res
}

#[cfg(windows)]
fn drop_junction(p: &Path) -> std::io::Result<()> {
    if junction::is_junction(p) {
        std::fs::remove_dir(p)?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    name: String,
    active: bool,
    installed: String,
}

impl Version {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn installed(&self) -> &str {
        &self.installed
    }

    fn of(e: &std::fs::DirEntry, active: Option<&str>) -> Option<Version> {
        let name = e.file_name().into_string().ok().filter(|n| !n.starts_with('.'))?;
        let kind = e.file_type().ok()?;
        if !kind.is_dir() || kind.is_symlink() || junction::is_junction(&e.path()) {
            return None;
        }
        let info = std::fs::read_to_string(e.path().join("INSTALLED")).ok()?;
        let installed = info.lines().find_map(|l| l.strip_prefix("installed=")).unwrap_or("").to_string();
        Some(Version { active: active == Some(name.as_str()), name, installed })
    }
}

pub fn list(opt: &Path, link: &Path) -> Vec<Version> {
    let cur = active(link);
    let mut v: Vec<Version> = std::fs::read_dir(opt)
        .map(|rd| rd.filter_map(|e| e.ok()).filter_map(|e| Version::of(&e, cur.as_deref())).collect())
        .unwrap_or_default();
    v.sort_by(|a, b| b.installed.cmp(&a.installed).then(b.name.cmp(&a.name)));
    v
}

pub fn prune(opt: &Path, link: &Path, keep: usize, also: &[&str]) -> Vec<String> {
    finish_removals(opt);
    let mut removed = vec![];
    let mut kept = 0;
    for v in list(opt, link) {
        if v.active || also.contains(&v.name.as_str()) {
            continue;
        }
        if kept < keep {
            kept += 1;
            continue;
        }
        match remove_version(opt, &v.name) {
            Ok(()) => removed.push(v.name),
            Err(e) => log::info!("update: {} stays: {e}", v.name),
        }
    }
    removed
}

pub fn replace_single(exe: &Path, new: &[u8]) -> Result<(), String> {
    let old = exe.with_file_name(format!("{}.old", exe.file_name().unwrap_or_default().to_string_lossy()));
    let fresh = exe.with_file_name(format!("{}.new", exe.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&fresh, new).map_err(|e| format!("{}: {e}", fresh.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&fresh);
        return Err(format!("{}: {e}", exe.display()));
    }
    if let Err(e) = std::fs::rename(&fresh, exe) {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&fresh);
        return Err(format!("{}: {e}", exe.display()));
    }
    Ok(())
}

pub fn clean_old(exe: &Path) {
    let old = exe.with_file_name(format!("{}.old", exe.file_name().unwrap_or_default().to_string_lossy()));
    let _ = std::fs::remove_file(old);
}

pub fn rollback_single(exe: &Path) -> Result<(), String> {
    let name = exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let old = exe.with_file_name(format!("{name}.old"));
    if !old.is_file() {
        return Err("no earlier version beside the executable".into());
    }
    let newer = exe.with_file_name(format!("{name}.new"));
    let _ = std::fs::remove_file(&newer);
    std::fs::rename(exe, &newer).map_err(|e| format!("{}: {e}", exe.display()))?;
    if let Err(e) = std::fs::rename(&old, exe) {
        let _ = std::fs::rename(&newer, exe);
        return Err(format!("{}: {e}", exe.display()));
    }
    Ok(())
}

#[cfg(windows)]
pub mod junction {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    pub fn is_junction(p: &Path) -> bool {
        use std::os::windows::fs::MetadataExt;
        std::fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    }

    pub fn create(target: &Path, link: &Path) -> std::io::Result<()> {
        let target = std::fs::canonicalize(target)?;
        let t = target.as_os_str().to_string_lossy().into_owned();
        let t = t.strip_prefix(r"\\?\").unwrap_or(&t).to_string();
        let subst: Vec<u16> = format!(r"\??\{t}").encode_utf16().collect();
        let print: Vec<u16> = t.encode_utf16().collect();
        std::fs::create_dir(link)?;
        let path = wide(link.as_os_str());
        // SAFETY: plain Win32 calls with buffers that outlive them; the handle is closed below.
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                let e = std::io::Error::last_os_error();
                let _ = std::fs::remove_dir(link);
                return Err(e);
            }
            let path_bytes = (subst.len() + 1 + print.len() + 1) * 2;
            let mut buf: Vec<u8> = vec![];
            buf.extend(IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
            buf.extend(((8 + path_bytes) as u16).to_le_bytes());
            buf.extend(0u16.to_le_bytes());
            buf.extend(0u16.to_le_bytes());
            buf.extend(((subst.len() * 2) as u16).to_le_bytes());
            buf.extend((((subst.len() + 1) * 2) as u16).to_le_bytes());
            buf.extend(((print.len() * 2) as u16).to_le_bytes());
            for c in subst.iter().chain([0u16].iter()).chain(print.iter()).chain([0u16].iter()) {
                buf.extend(c.to_le_bytes());
            }
            let mut ret = 0u32;
            let ok = DeviceIoControl(
                h,
                FSCTL_SET_REPARSE_POINT,
                buf.as_ptr() as *const _,
                buf.len() as u32,
                std::ptr::null_mut(),
                0,
                &mut ret,
                std::ptr::null_mut(),
            );
            let e = std::io::Error::last_os_error();
            CloseHandle(h);
            if ok == 0 {
                let _ = std::fs::remove_dir(link);
                return Err(e);
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod junction {
    pub fn is_junction(_: &std::path::Path) -> bool {
        false
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn files(tag: &str) -> Vec<(String, Vec<u8>)> {
        vec![("haetty".into(), format!("#!/bin/sh\necho {tag}\n").into_bytes()), ("LICENSE".into(), b"MIT".to_vec())]
    }

    fn info<'a>(v: &'a str) -> Installed<'a> {
        Installed { version: v, reference: "test", commit: "0123456789ab", source: "test" }
    }

    #[test]
    fn versions_link_prune_and_detect() {
        let base = haetty_testkit::run_dir("layout");
        let opt = base.join("p/.local/opt/haetty");
        let link = link_of(&opt).unwrap();
        assert_eq!(link, base.join("p/.local/bin/haetty"));
        let a = put_version(&opt, "0.3.2-aaaaaaaaaaaa", &files("a"), &info("0.3.2-aaaaaaaaaaaa")).unwrap();
        assert!(put_version(&opt, "0.3.2-aaaaaaaaaaaa", &files("a"), &info("x")).is_err(), "never overwritten");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&a).unwrap().permissions().mode() & 0o777, 0o555);
        assert_eq!(std::fs::metadata(a.join("haetty")).unwrap().permissions().mode() & 0o777, 0o555);
        assert!(!opt.join(".0.3.2-aaaaaaaaaaaa.partial").exists());
        assert_eq!(activate(&opt, &link, "0.3.2-aaaaaaaaaaaa").unwrap(), None);
        assert_eq!(active(&link).as_deref(), Some("0.3.2-aaaaaaaaaaaa"));
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        for (i, n) in ["0.3.3-bbbbbbbbbbbb", "0.3.4-cccccccccccc", "0.3.5-dddddddddddd"].iter().enumerate() {
            put_version(&opt, n, &files(n), &info(n)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1100 * (i == 0) as u64));
        }
        assert_eq!(activate(&opt, &link, "0.3.5-dddddddddddd").unwrap().as_deref(), Some("0.3.2-aaaaaaaaaaaa"));
        assert!(activate(&opt, &link, "9.9.9-none").is_err());
        let exe = opt.join("0.3.5-dddddddddddd/haetty");
        assert_eq!(
            detect(&exe, ""),
            Form::Versioned { opt: opt.clone(), link: link.clone(), current: "0.3.5-dddddddddddd".into() }
        );
        assert!(matches!(detect(&exe, "dev"), Form::Dev(_)));
        let single = base.join("single/haetty");
        std::fs::create_dir_all(single.parent().unwrap()).unwrap();
        std::fs::write(&single, b"x").unwrap();
        assert_eq!(detect(&single, ""), Form::Single { exe: std::fs::canonicalize(&single).unwrap() });
        let cargo = base.join("w/target/release/haetty");
        std::fs::create_dir_all(cargo.parent().unwrap()).unwrap();
        std::fs::write(&cargo, b"x").unwrap();
        assert!(matches!(detect(&cargo, ""), Form::Dev(_)));
        let ro = base.join("ro");
        std::fs::create_dir_all(&ro).unwrap();
        std::fs::write(ro.join("haetty"), b"x").unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        if !writable(&ro) {
            assert!(matches!(detect(&ro.join("haetty"), ""), Form::NoWrite(_)));
        }
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();
        let removed = prune(&opt, &link, 1, &["0.3.2-aaaaaaaaaaaa"]);
        let left: Vec<String> = list(&opt, &link).into_iter().map(|v| v.name).collect();
        assert!(left.contains(&"0.3.5-dddddddddddd".to_string()) && left.contains(&"0.3.2-aaaaaaaaaaaa".to_string()));
        assert_eq!(left.len(), 3, "{left:?} (removed {removed:?})");
        std::fs::remove_file(&link).unwrap();
        std::fs::write(&link, b"mine").unwrap();
        assert!(activate(&opt, &link, "0.3.5-dddddddddddd").is_err());
        assert_eq!(std::fs::read(&link).unwrap(), b"mine");
        for v in list(&opt, &link) {
            remove_version(&opt, &v.name).unwrap();
        }
        haetty_testkit::remove_dir_all(&base);
    }

    #[test]
    fn single_file_replace_and_roll_back() {
        let base = haetty_testkit::run_dir("layout-single");
        let exe = base.join("haetty");
        std::fs::write(&exe, b"old").unwrap();
        replace_single(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(base.join("haetty.old")).unwrap(), b"old");
        rollback_single(&exe).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        clean_old(&exe);
        assert!(!base.join("haetty.old").exists());
        let missing = base.join("nope/haetty");
        assert!(replace_single(&missing, b"x").is_err());
        haetty_testkit::remove_dir_all(&base);
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    fn files(tag: &str) -> Vec<(String, Vec<u8>)> {
        vec![(exe_name().into(), format!("not a program: {tag}").into_bytes()), ("LICENSE".into(), b"MIT".to_vec())]
    }

    fn info<'a>(v: &'a str) -> Installed<'a> {
        Installed { version: v, reference: "test", commit: "0123456789ab", source: "test" }
    }

    #[test]
    fn the_junction_is_not_a_version() {
        let dir = haetty_testkit::run_dir("layout-junction");
        let opt = dir.join("Programs").join("haetty");
        let link = link_of(&opt).unwrap();
        for v in ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb", "0.3.0-cccccccccccc"] {
            put_version(&opt, v, &files(v), &info(v)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        activate(&opt, &link, "0.3.0-cccccccccccc").unwrap();
        let names = |o: &Path, l: &Path| list(o, l).into_iter().map(|v| v.name).collect::<Vec<_>>();
        assert_eq!(names(&opt, &link), ["0.3.0-cccccccccccc", "0.2.0-bbbbbbbbbbbb", "0.1.0-aaaaaaaaaaaa"]);
        activate(&opt, &link, "0.1.0-aaaaaaaaaaaa").unwrap();
        assert_eq!(names(&opt, &link), ["0.3.0-cccccccccccc", "0.2.0-bbbbbbbbbbbb", "0.1.0-aaaaaaaaaaaa"]);
        assert_eq!(prune(&opt, &link, 1, &[]), ["0.2.0-bbbbbbbbbbbb"]);
        assert!(junction::is_junction(&link), "the junction is still there");
        assert_eq!(active(&link).as_deref(), Some("0.1.0-aaaaaaaaaaaa"));
        let exe = opt.join("0.1.0-aaaaaaaaaaaa").join(exe_name());
        assert!(std::fs::metadata(&exe).unwrap().permissions().readonly(), "the active version keeps its attribute");
        for v in ["0.1.0-aaaaaaaaaaaa", "0.3.0-cccccccccccc"] {
            remove_version(&opt, v).unwrap();
        }
    }

    fn two_versions(tag: &str) -> (PathBuf, PathBuf) {
        let opt = haetty_testkit::run_dir(tag).join("Programs").join("haetty");
        let link = link_of(&opt).unwrap();
        for v in ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb"] {
            put_version(&opt, v, &files(v), &info(v)).unwrap();
        }
        activate(&opt, &link, "0.1.0-aaaaaaaaaaaa").unwrap();
        (opt, link)
    }

    fn beside(opt: &Path) -> Vec<String> {
        let mut v: Vec<String> =
            std::fs::read_dir(opt).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    }

    #[test]
    fn a_switch_whose_rename_fails_leaves_current_on_the_version_before() {
        let (opt, link) = two_versions("layout-switch-fails");
        let tmp = opt.join("current.new.test");
        junction::create(&opt.join("0.2.0-bbbbbbbbbbbb"), &tmp).unwrap();
        let refused = |from: &Path, to: &Path| {
            if from == tmp {
                Err(std::io::Error::other("held by another program"))
            } else {
                std::fs::rename(from, to)
            }
        };
        let e = switch_junction(&tmp, &link, refused).unwrap_err();
        assert!(e.contains("held by another program"), "{e}");
        assert_eq!(active(&link).as_deref(), Some("0.1.0-aaaaaaaaaaaa"), "{:?}", beside(&opt));
        assert_eq!(beside(&opt), ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb", "current"]);
    }

    #[test]
    fn a_switch_that_windows_refuses_after_the_old_junction_moved_puts_it_back() {
        use std::os::windows::fs::OpenOptionsExt;
        const LIST: u32 = 1;
        const SHARE_READ: u32 = 1;
        const OPEN_THE_JUNCTION_ITSELF: u32 = 0x0220_0000;
        let (opt, link) = two_versions("layout-switch-refused");
        let tmp = opt.join("current.new.test");
        junction::create(&opt.join("0.2.0-bbbbbbbbbbbb"), &tmp).unwrap();
        let mut open = std::fs::OpenOptions::new();
        let held =
            open.access_mode(LIST).share_mode(SHARE_READ).custom_flags(OPEN_THE_JUNCTION_ITSELF).open(&tmp).unwrap();
        let moved = std::cell::RefCell::new(vec![]);
        let rename = |from: &Path, to: &Path| {
            let r = std::fs::rename(from, to);
            if r.is_ok() {
                moved.borrow_mut().push((from == link, to == link));
            }
            r
        };
        switch_junction(&tmp, &link, rename).unwrap_err();
        assert_eq!(*moved.borrow(), [(true, false), (false, true)], "the old one went aside and came back");
        assert_eq!(active(&link).as_deref(), Some("0.1.0-aaaaaaaaaaaa"), "{:?}", beside(&opt));
        drop(held);
        assert_eq!(switch_junction(&tmp, &link, |a, b| std::fs::rename(a, b)), Ok(()));
        assert_eq!(active(&link).as_deref(), Some("0.2.0-bbbbbbbbbbbb"));
        assert_eq!(beside(&opt), ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb", "current"]);
    }

    #[test]
    fn a_switch_waits_for_a_reader_that_holds_the_new_junction_for_a_moment() {
        let (opt, link) = two_versions("layout-switch-waits");
        let tmp = opt.join("current.new.test");
        junction::create(&opt.join("0.2.0-bbbbbbbbbbbb"), &tmp).unwrap();
        let left = std::cell::Cell::new(3);
        let held = |from: &Path, to: &Path| {
            if from == tmp && left.get() > 0 {
                left.set(left.get() - 1);
                return Err(std::io::Error::from_raw_os_error(32));
            }
            std::fs::rename(from, to)
        };
        assert_eq!(switch_junction(&tmp, &link, held), Ok(()));
        assert_eq!(active(&link).as_deref(), Some("0.2.0-bbbbbbbbbbbb"));
        assert_eq!(beside(&opt), ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb", "current"]);
    }

    #[test]
    fn a_junction_left_by_a_failed_switch_does_not_stop_the_next_one() {
        let (opt, link) = two_versions("layout-switch-again");
        for left in ["new", "old"] {
            let left = opt.join(format!("current.{left}.{}", std::process::id()));
            junction::create(&opt.join("0.1.0-aaaaaaaaaaaa"), &left).unwrap();
        }
        assert_eq!(activate(&opt, &link, "0.2.0-bbbbbbbbbbbb"), Ok(Some("0.1.0-aaaaaaaaaaaa".into())));
        assert_eq!(active(&link).as_deref(), Some("0.2.0-bbbbbbbbbbbb"));
        assert_eq!(beside(&opt), ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb", "current"]);
    }

    #[test]
    fn a_version_is_put_while_the_folder_is_read() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let dir = haetty_testkit::run_dir("layout-readers");
        let opt = dir.join("Programs").join("haetty");
        let link = link_of(&opt).unwrap();
        put_version(&opt, "0.0.1-base", &files("base"), &info("0.0.1-base")).unwrap();
        activate(&opt, &link, "0.0.1-base").unwrap();
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let readers: Vec<_> = (0..4)
            .map(|_| {
                let (opt, link, stop) = (opt.clone(), link.clone(), stop.clone());
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = list(&opt, &link);
                    }
                })
            })
            .collect();
        let mut failed = vec![];
        for i in 0..150 {
            let v = format!("0.1.{i}-test");
            if let Err(e) = put_version(&opt, &v, &files(&v), &info(&v)) {
                failed.push(e);
            }
        }
        stop.store(true, Ordering::Relaxed);
        for r in readers {
            r.join().unwrap();
        }
        assert!(failed.is_empty(), "{} of 150 failed: {:?}", failed.len(), failed.first());
        for v in list(&opt, &link) {
            remove_version(&opt, &v.name).unwrap();
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_version_whose_program_runs_is_left_whole_and_goes_once_it_has_ended() {
        let opt = haetty_testkit::run_dir("layout-in-use").join("opt").join("haetty");
        let link = link_of(&opt).unwrap();
        let (shell, args) = if cfg!(windows) {
            (PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe"), ["/d", "/k"])
        } else {
            (
                PathBuf::from(if cfg!(target_os = "macos") { "/bin/bash" } else { "/bin/sh" }),
                ["-c", "read line; exit 0"],
            )
        };
        let files = vec![
            (exe_name().to_string(), std::fs::read(shell).unwrap()),
            (headless_name().to_string(), b"not a program".to_vec()),
            ("LICENSE".to_string(), b"MIT".to_vec()),
        ];
        let (old, new) = ("0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb");
        let info = Installed { version: old, reference: "test", commit: "0123456789ab", source: "test" };
        let dir = put_version(&opt, old, &files, &info).unwrap();
        put(&opt, new);
        activate(&opt, &link, new).unwrap();
        let names = |p: &Path| {
            let mut v: Vec<String> =
                std::fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        };
        let whole = names(&dir);
        assert_eq!(whole.len(), 4, "{whole:?}");
        let mut child = haetty_testkit::wait_for("the old version starts", std::time::Duration::from_secs(5), || {
            std::process::Command::new(dir.join(exe_name()))
                .args(args)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok()
        });
        let removed = prune(&opt, &link, 0, &[]);
        let left = dir.is_dir().then(|| names(&dir));
        let locked = std::fs::metadata(dir.join(exe_name())).is_ok_and(|m| m.permissions().readonly());
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!((removed, left), (vec![], Some(whole)), "nothing goes while the program runs");
        assert!(locked, "still read-only");
        haetty_testkit::wait_until("the old version goes", std::time::Duration::from_secs(5), || {
            prune(&opt, &link, 0, &[]);
            !names(&opt).iter().any(|n| n.contains("0.1.0"))
        });
        assert_eq!(active(&link).as_deref(), Some(new));
    }

    #[test]
    fn what_a_stopped_removal_left_goes_with_the_next_prune() {
        let opt = haetty_testkit::run_dir("layout-left").join("opt").join("haetty");
        let link = link_of(&opt).unwrap();
        put(&opt, "0.2.0-bbbbbbbbbbbb");
        activate(&opt, &link, "0.2.0-bbbbbbbbbbbb").unwrap();
        let (left, staged) = (opt.join(".0.1.0-aaaaaaaaaaaa.removed"), opt.join(".0.3.0-cccccccccccc.partial"));
        for d in [&left, &staged] {
            std::fs::create_dir(d).unwrap();
            std::fs::write(d.join("LICENSE"), b"MIT").unwrap();
        }
        assert!(prune(&opt, &link, 2, &[]).is_empty(), "not a version");
        assert!(!left.exists());
        assert!(staged.is_dir(), "another install may be writing it");
    }

    fn put(opt: &Path, v: &str) {
        let files = vec![(exe_name().to_string(), format!("not a program: {v}").into_bytes())];
        let info = Installed { version: v, reference: "test", commit: "0123456789ab", source: "test" };
        put_version(opt, v, &files, &info).unwrap();
    }

    fn link_inside(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        junction::create(target, link).unwrap();
    }

    #[test]
    fn a_cargo_artifact_in_any_target_folder_or_in_deps_is_a_dev_build() {
        let dir = haetty_testkit::run_dir("layout-cargo");
        let at = |rel: &str| {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"x").unwrap();
            p
        };
        let (name, ext) = (exe_name(), if cfg!(windows) { ".exe" } else { "" });
        for rel in [
            format!("target-win/stable-install/x86_64-pc-windows-gnu/dist/deps/haetty-1221ca881bb7652d{ext}"),
            format!("target-win/stable-install/x86_64-pc-windows-gnu/dist/{name}"),
            format!("target-native/release/{name}"),
            format!("target/release/{name}"),
            format!("out/deps/haetty-0123456789abcdef{ext}"),
        ] {
            assert!(matches!(detect(&at(&rel), ""), Form::Dev(_)), "{rel}");
        }
        for rel in [
            format!("single/{name}"),
            format!("targets/release/{name}"),
            format!("target-win/{name}"),
            format!("deps/{name}"),
            format!("deps/haetty-0.11.0{ext}"),
        ] {
            let exe = at(&rel);
            assert_eq!(detect(&exe, ""), Form::Single { exe: std::fs::canonicalize(&exe).unwrap() }, "{rel}");
        }
        haetty_testkit::remove_dir_all(&dir);
    }

    #[test]
    fn only_version_folders_are_listed_pruned_or_rolled_back_to() {
        let dir = haetty_testkit::run_dir("layout-versions");
        let opt = dir.join("opt").join("haetty");
        let link = opt.parent().unwrap().parent().unwrap().join("bin").join("haetty");
        let link = if cfg!(windows) { opt.join("current") } else { link };
        for v in ["0.1.0-aaaaaaaaaaaa", "0.2.0-bbbbbbbbbbbb"] {
            put(&opt, v);
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        activate(&opt, &link, "0.1.0-aaaaaaaaaaaa").unwrap();
        let staging = opt.join(".0.3.0-cccccccccccc.partial");
        std::fs::create_dir_all(&staging).unwrap();
        std::fs::write(staging.join("INSTALLED"), "version=0.3.0-cccccccccccc\ninstalled=2999-01-01T00:00:00Z\n")
            .unwrap();
        link_inside(&opt.join("0.2.0-bbbbbbbbbbbb"), &opt.join("zz-link"));
        let names: Vec<String> = list(&opt, &link).iter().map(|v| v.name().to_string()).collect();
        assert_eq!(names, ["0.2.0-bbbbbbbbbbbb", "0.1.0-aaaaaaaaaaaa"]);
        assert!(list(&opt, &link).iter().any(|v| v.is_active() && v.name() == "0.1.0-aaaaaaaaaaaa"));
        assert_eq!(prune(&opt, &link, 0, &[]), ["0.2.0-bbbbbbbbbbbb"]);
        assert!(staging.is_dir(), "a staging folder is not a version to prune");
        assert_eq!(active(&link).as_deref(), Some("0.1.0-aaaaaaaaaaaa"));
        assert_eq!(list(&opt, &link).len(), 1);
        remove_version(&opt, "0.1.0-aaaaaaaaaaaa").unwrap();
        haetty_testkit::remove_dir_all(&dir);
    }
}

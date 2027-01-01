use std::io::Write as _;
use std::path::{Path, PathBuf};

use crate::layout::{self, Form, Installed};
use crate::manifest::{Asset, Manifest};
use crate::version::Version;

pub const GITHUB_API: &str = "https://api.github.com/repos/dhwan0112/claude-code-config/releases/latest";
pub const GITHUB_HOSTS: &[&str] =
    &["api.github.com", "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];

pub trait Fetch {
    fn get(&self, url: &str, max: usize) -> Result<Vec<u8>, String>;
    fn get_to(
        &self,
        url: &str,
        from: u64,
        out: &mut std::fs::File,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
    GitHub,
    Url(String),
}

impl Origin {
    pub fn of(update_url: &str) -> Origin {
        if update_url.trim().is_empty() {
            Origin::GitHub
        } else {
            Origin::Url(update_url.trim().trim_end_matches('/').to_string())
        }
    }

    pub fn hosts(&self) -> Vec<String> {
        match self {
            Origin::GitHub => GITHUB_HOSTS.iter().map(|h| h.to_string()).collect(),
            Origin::Url(u) => host_of(u).into_iter().collect(),
        }
    }
}

pub fn host_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty() && !host.contains('@')).then(|| host.to_ascii_lowercase())
}

pub fn loggable(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub manifest: Manifest,
    pub base: String,
    pub blocked: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    UpToDate(Version),
    Newer(Box<Release>),
}

pub fn fetch_signed(f: &dyn Fetch, origin: &Origin, api: &str) -> Result<(Vec<u8>, Vec<u8>, String), String> {
    Ok(match origin {
        Origin::Url(u) => {
            let m = f.get(&format!("{u}/manifest.json"), 64 * 1024)?;
            let s = f.get(&format!("{u}/manifest.json.minisig"), 4096)?;
            (m, s, format!("{u}/"))
        }
        Origin::GitHub => {
            let api = f.get(api, 1024 * 1024)?;
            let j =
                haetty_json::Json::parse(&String::from_utf8_lossy(&api)).map_err(|e| format!("release list: {e}"))?;
            let tag = j.get("tag_name").and_then(|t| t.str()).ok_or("release list: no tag")?.to_string();
            let url_of = |name: &str| {
                j.get("assets")
                    .and_then(|a| a.arr())
                    .and_then(|a| a.iter().find(|x| x.get("name").and_then(|n| n.str()) == Some(name)))
                    .and_then(|x| x.get("browser_download_url").and_then(|u| u.str()))
                    .map(str::to_string)
            };
            let m = url_of("manifest.json").ok_or(format!("release {tag} has no manifest.json"))?;
            let s = url_of("manifest.json.minisig").ok_or(format!("release {tag} has no signature"))?;
            let base = m.strip_suffix("manifest.json").unwrap_or(&m).to_string();
            (f.get(&m, 64 * 1024)?, f.get(&s, 4096)?, base)
        }
    })
}

pub fn check(f: &dyn Fetch, origin: &Origin, current: &Version, keys: &[String]) -> Result<Found, String> {
    let (mtext, sig, base) = fetch_signed(f, origin, GITHUB_API)?;
    let sig = String::from_utf8(sig).map_err(|_| "signature unreadable".to_string())?;
    crate::sign::verify(&mtext, &sig, keys)?;
    let text = String::from_utf8(mtext).map_err(|_| "manifest is not UTF-8".to_string())?;
    let manifest = Manifest::parse(&text)?;
    if manifest.version <= *current {
        return Ok(Found::UpToDate(manifest.version));
    }
    let blocked = (*current < manifest.min_update_from).then(|| {
        format!(
            "{} cannot be installed from {current} in the app (it needs {} or newer): manual install needed (README, \"Updates\")",
            manifest.version, manifest.min_update_from
        )
    });
    if manifest.asset().is_none() {
        return Err(format!("{} has no asset for {}", manifest.version, crate::manifest::this_target()));
    }
    Ok(Found::Newer(Box::new(Release { manifest, base, blocked })))
}

pub fn download(
    f: &dyn Fetch,
    rel: &Release,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<(String, Vec<u8>)>, String> {
    if let Some(b) = &rel.blocked {
        return Err(b.clone());
    }
    let a = rel.manifest.asset().ok_or("no asset for this platform")?;
    download_asset(f, &rel.base, a, dir, progress)
}

pub fn download_asset(
    f: &dyn Fetch,
    base: &str,
    a: &Asset,
    dir: &Path,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Vec<(String, Vec<u8>)>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let part = dir.join(format!("{}.part", a.file));
    let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
    let have = if have > a.size { 0 } else { have };
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(have > 0)
        .write(true)
        .truncate(have == 0)
        .open(&part)
        .map_err(|e| format!("{}: {e}", part.display()))?;
    if have < a.size {
        if let Err(e) = f.get_to(&format!("{base}{}", a.file), have, &mut out, progress) {
            drop(out);
            if e.contains("refused") || std::fs::metadata(&part).map_or(true, |m| m.len() == 0) {
                let _ = std::fs::remove_file(&part);
            }
            return Err(e);
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    drop(out);
    let bytes = std::fs::read(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    let wrong = |why: String| {
        let _ = std::fs::remove_file(&part);
        Err(why)
    };
    if bytes.len() as u64 != a.size {
        return wrong(format!("{}: {} bytes, the manifest says {}", a.file, bytes.len(), a.size));
    }
    if crate::hash::sha256_hex(&bytes) != a.sha256 {
        return wrong(format!("{}: sha256 does not match the manifest", a.file));
    }
    let files = crate::archive::extract(&a.file, &bytes, &a.files);
    let _ = std::fs::remove_file(&part);
    files
}

#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    pub new: String,
    pub previous: String,
}

pub fn install(
    form: &Form,
    rel: &Release,
    files: &[(String, Vec<u8>)],
    state: &Path,
    keep: usize,
) -> Result<Done, String> {
    if let Some(why) = form.refusal() {
        return Err(why);
    }
    let m = &rel.manifest;
    let exe_name = layout::exe_name();
    let exe = files.iter().find(|(n, _)| n == exe_name).ok_or(format!("the release has no {exe_name}"))?;
    match form {
        Form::Versioned { opt, link, current } => {
            let name = layout::version_name(&m.version.to_string(), &m.commit);
            if !opt.join(&name).exists() {
                let info = Installed {
                    version: &name,
                    reference: &format!("haetty-v{}", m.version),
                    commit: &m.commit,
                    source: "update",
                };
                layout::put_version(opt, &name, files, &info)?;
            }
            self_check(&opt.join(&name).join(exe_name), &m.commit)?;
            crate::state::set_pending(state, &name, current).map_err(|e| e.to_string())?;
            let prev = layout::activate(opt, link, &name)?;
            let previous = prev.unwrap_or_else(|| current.clone());
            layout::prune(opt, link, keep, &[&previous, current]);
            Ok(Done { new: name, previous })
        }
        Form::Single { exe: path } => {
            let probe = path.with_file_name(format!(".{exe_name}.check"));
            std::fs::write(&probe, &exe.1).map_err(|e| format!("{}: {e}", probe.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o755));
            }
            let checked = self_check(&probe, &m.commit);
            let _ = std::fs::remove_file(&probe);
            checked?;
            crate::state::set_pending(state, "single", "single").map_err(|e| e.to_string())?;
            layout::replace_single(path, &exe.1)?;
            replace_headless_beside(path, files)?;
            Ok(Done { new: "single".into(), previous: "single".into() })
        }
        _ => unreachable!("refused above"),
    }
}

fn replace_headless_beside(exe: &Path, files: &[(String, Vec<u8>)]) -> Result<(), String> {
    let beside = exe.with_file_name(layout::headless_name());
    match files.iter().find(|(n, _)| n == layout::headless_name()) {
        Some((_, bytes)) if beside.is_file() => layout::replace_single(&beside, bytes),
        _ => Ok(()),
    }
}

pub fn self_check(exe: &Path, commit: &str) -> Result<(), String> {
    let out = run_version(exe).map_err(|e| format!("the new version does not start: {e}"))?;
    let v = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if !v.contains(&commit[..commit.len().min(12)]) {
        return Err(format!("the new version reports {:?}, not commit {}", v.trim(), &commit[..commit.len().min(12)]));
    }
    Ok(())
}

const BUSY_TRIES: u32 = 8;
const BUSY_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

fn run_version(exe: &Path) -> std::io::Result<std::process::Output> {
    let mut tries = 1;
    loop {
        let mut c = std::process::Command::new(exe);
        c.arg("--version").env_remove("HAETTY_INSTANCE");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        match c.output() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < BUSY_TRIES => {
                tries += 1;
                std::thread::sleep(BUSY_PAUSE);
            }
            other => return other,
        }
    }
}

pub fn dir(state_dir: &Path) -> PathBuf {
    state_dir.join("update")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_file_update_also_replaces_the_headless_program_beside_it() {
        let dir = haetty_testkit::run_dir("flow-single-headless");
        let exe = dir.join(layout::exe_name());
        let headless = dir.join(layout::headless_name());
        std::fs::write(&exe, b"new haetty").unwrap();
        std::fs::write(&headless, b"old headless").unwrap();
        let files = vec![(layout::headless_name().to_string(), b"new headless".to_vec())];
        replace_headless_beside(&exe, &files).unwrap();
        assert_eq!(std::fs::read(&headless).unwrap(), b"new headless");
        layout::clean_old(&headless);
        assert!(!headless.with_file_name(format!("{}.old", layout::headless_name())).exists());
        let lone = haetty_testkit::run_dir("flow-single-alone");
        replace_headless_beside(&lone.join(layout::exe_name()), &files).unwrap();
        assert!(!lone.join(layout::headless_name()).exists(), "nothing is added where there was none");
        haetty_testkit::remove_dir_all(&dir);
        haetty_testkit::remove_dir_all(&lone);
    }

    #[cfg(unix)]
    #[test]
    fn the_self_check_starts_a_program_that_another_thread_still_holds_open_for_writing() {
        let dir = haetty_testkit::run_dir("flow-self-check-busy");
        let exe = dir.join("probe");
        haetty_testkit::executable_script(&exe, "#!/bin/sh\necho haetty 0.0.0 0123456789ab\n");
        let held = std::fs::OpenOptions::new().append(true).open(&exe).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            drop(held);
        });
        let checked = self_check(&exe, "0123456789abcdef");
        release.join().unwrap();
        assert_eq!(checked, Ok(()));
        haetty_testkit::remove_dir_all(&dir);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn the_self_check_gives_up_on_a_program_that_stays_busy_and_keeps_its_message() {
        let dir = haetty_testkit::run_dir("flow-self-check-stays-busy");
        let exe = dir.join("probe");
        haetty_testkit::executable_script(&exe, "#!/bin/sh\necho haetty 0.0.0 0123456789ab\n");
        let _held = std::fs::OpenOptions::new().append(true).open(&exe).unwrap();
        let err = self_check(&exe, "0123456789abcdef").unwrap_err();
        assert!(err.starts_with("the new version does not start: "), "{err}");
        assert!(err.contains("os error 26"), "{err}");
        let gone = self_check(&dir.join("nope"), "0123456789ab").unwrap_err();
        assert!(gone.starts_with("the new version does not start: "), "{gone}");
        haetty_testkit::remove_dir_all(&dir);
    }
}
